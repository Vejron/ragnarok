//! What a blast throws out of a building and what falls off it: the browser's pieces in `damage.ts`.
//! Each piece is a body. A shard is one of a few shapes made for each of a building's colours and
//! kept; a section that lost its hold is a shape of its own, cut out of the building's look
//! (`worldmesh::buildings::fracture::Hurt::chunk`), and let go once it has sunk. Pieces fly and
//! tumble until their lowest corner meets the ground. A section that lands on its edge then topples
//! onto its broad side. They lie for `LIE_SECONDS`, then sink out of sight over `SINK_SECONDS`.
//! Dust rises where they break away and where they land, and a building that was just hit smoulders.

use crate::effects::room;
use crate::engine::{Body, Engine, Finish, MeshData, ShapeId};
use crate::particles::{Particle, Pool, Shape};
use anyhow::Result;
use shared::quat::{blended, rotate, times};
use std::collections::HashMap;
use std::sync::Arc;

/// Most pieces moving at once; past this a blast throws fewer.
const MAX_MOVING: usize = 96;
/// Pieces left lying about; past that the oldest start sinking at once.
const KEEP_LYING: usize = 120;
/// How long a piece lies where it landed, then how long it takes to sink out of sight, seconds.
const LIE_SECONDS: f32 = 10.0;
const SINK_SECONDS: f32 = 20.0;
/// The longest anything flies before it is put on the ground, seconds, so nothing hangs for ever.
const MAX_AIR_SECONDS: f32 = 8.0;
const GRAVITY: f32 = 9.8;
/// How hard a broken piece is thrown from the blast, m/s.
const THROW: f32 = 3.0;
/// How fast a section that lost its hold slides toward the gap, m/s.
const LEAN_SPEED: f32 = 0.7;
/// A section turned no further than this from lying flat lies where it lands, radians.
const FLAT_ENOUGH: f32 = 0.3;
/// Cells in a falling section from which it raises a heavy cloud.
const BIG_FALL: usize = 12;
/// Shard shapes made for each colour.
const SHAPES: u32 = 4;
/// Loose shingles thrown off a tiled roof where it is hit, at most, and a shingle's size, metres.
const PLATES: usize = 6;
const PLATE: [f32; 3] = [0.22, 0.02, 0.33];
/// How long a building that was just hit smoulders, easing out, seconds; only this near the eye,
/// metres. The gap between puffs when it burns hottest, seconds, and how much longer it grows as it
/// dies away.
pub const SMOULDER_SECONDS: f32 = 60.0;
const SMOULDER_RANGE: f64 = 160.0;
const PUFF_SECONDS: f32 = 0.5;
const PUFF_STRETCH: f32 = 6.0;
/// Most buildings smouldering at once: the newest are kept.
const MOST_SMOULDERING: usize = 24;
/// Shards of glass thrown from one pane, and the shapes they are drawn as (`glazing.ts`).
pub const SHARDS_PER_PANE: usize = 7;
const GLASS_SHAPES: usize = 4;
/// The colour of a shard of glass, linear: pale and a little blue, and how it shines in the sun.
const GLASS: [f32; 3] = [0.62, 0.74, 0.82];
const GLASS_GLOSS: f32 = 1.0;

/// Distinct corners up to which they are all kept, and the directions the outermost are looked
/// for along past that (`reach.ts`).
const KEPT_CORNERS: usize = 64;
const DIRECTIONS: usize = 256;

/// How far a rigid piece reaches, from a few of its corners rather than every vertex.
#[derive(Clone, Debug, PartialEq)]
pub struct Reach {
    /// The corners a piece turned any way can rest on, metres about its pivot.
    pub corners: Vec<[f32; 3]>,
    /// The unit direction it spreads least along: a slab's face normal.
    pub thin: [f32; 3],
}

impl Reach {
    /// The reach of a piece whose vertices are at `positions` (`cornersOf` and `thinnest`).
    pub fn of(positions: &[[f32; 3]]) -> Self {
        let mut seen = std::collections::HashSet::new();
        let distinct: Vec<[f32; 3]> = positions.iter().copied().filter(|p| seen.insert(p.map(|k| (k * 1000.0).round() as i32))).collect();
        let corners = if distinct.len() <= KEPT_CORNERS {
            distinct.clone()
        } else {
            // The outermost along each of a few hundred directions spread over the sphere.
            let golden = std::f32::consts::PI * (3.0 - 5f32.sqrt());
            let mut kept = std::collections::BTreeSet::new();
            for i in 0..DIRECTIONS {
                let y = 1.0 - 2.0 * (i as f32 + 0.5) / DIRECTIONS as f32;
                let r = (1.0 - y * y).sqrt();
                let d = [(golden * i as f32).cos() * r, y, (golden * i as f32).sin() * r];
                let along = |p: &[f32; 3]| p[0] * d[0] + p[1] * d[1] + p[2] * d[2];
                if let Some((at, _)) = distinct.iter().enumerate().max_by(|a, b| along(a.1).total_cmp(&along(b.1))) {
                    kept.insert(at);
                }
            }
            kept.into_iter().map(|at| distinct[at]).collect()
        };
        Self { corners, thin: thinnest(positions) }
    }
}

/// The unit direction `positions` spread least along, by repeated multiplying of what is left of
/// their spread.
fn thinnest(positions: &[[f32; 3]]) -> [f32; 3] {
    if positions.len() < 3 {
        return [0.0, 1.0, 0.0];
    }
    let n = positions.len() as f64;
    let mut m = [0.0f64; 3];
    for p in positions {
        for a in 0..3 {
            m[a] += f64::from(p[a]) / n;
        }
    }
    let mut c = [[0.0f64; 3]; 3];
    for p in positions {
        let d: [f64; 3] = std::array::from_fn(|a| f64::from(p[a]) - m[a]);
        for a in 0..3 {
            for b in 0..3 {
                c[a][b] += d[a] * d[b];
            }
        }
    }
    let trace = c[0][0] + c[1][1] + c[2][2];
    let k: [[f64; 3]; 3] = std::array::from_fn(|a| std::array::from_fn(|b| if a == b { trace - c[a][b] } else { -c[a][b] }));
    let mut v = [0.3, 0.5, 0.8];
    for _ in 0..32 {
        let w: [f64; 3] = std::array::from_fn(|a| k[a][0] * v[0] + k[a][1] * v[1] + k[a][2] * v[2]);
        let l = (w[0] * w[0] + w[1] * w[1] + w[2] * w[2]).sqrt();
        v = if l > 0.0 { w.map(|x| x / l) } else { w };
    }
    v.map(|x| x as f32)
}

/// A piece of cells that broke away together, as the tile's worker cut it out.
#[derive(Clone, Debug)]
pub struct Broken {
    /// The middle of its cells, metres in the world, and the ground under it.
    pub pivot: [f64; 3],
    pub ground: f64,
    /// How many cells it was, and how many of them roof.
    pub cells: usize,
    pub roofs: usize,
    /// The way it leans as it falls: toward the cells gone from round it, which held it. `None` for
    /// one blasted out, or one gone from all round.
    pub lean: Option<[f32; 2]>,
    /// For a section that lost its hold, its walls and roof cut out about its pivot and how far
    /// they reach; `None` for one blasted out.
    pub section: Option<(MeshData, Arc<Reach>)>,
    /// The middles of its roof cells, metres in the world, for the shingles a tiled roof sheds.
    pub roof_cells: Vec<[f64; 3]>,
}

/// What a blast did to one building: where it burst, the building's colours (linear), whether its
/// roof is laid in loose pieces, and the pieces blasted out and those that fell.
#[derive(Clone, Debug)]
pub struct Blasted {
    pub point: [f64; 3],
    pub wall: [f32; 3],
    pub roof: [f32; 3],
    pub plated: bool,
    pub blasted: Vec<Broken>,
    pub fell: Vec<Broken>,
}

/// What pieces come down on: the height of the bare ground at an x and z, metres, and of the
/// water's surface there, each `None` where it is not known or there is none.
pub type Lookups<'a> = (&'a dyn Fn(f64, f64) -> Option<f64>, &'a dyn Fn(f64, f64) -> Option<f64>);

/// A piece landed, or went into the water: where in the world, metres, and how big across,
/// metres, for the sound of it; and for one that went into the water, how fast it came down, m/s,
/// for its splash. One that landed in the water after it is not heard again.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Landed {
    pub at: [f64; 3],
    pub size: f32,
    pub splash: Option<f32>,
}

/// What a piece is doing.
#[derive(Clone, Copy, Debug)]
enum State {
    Flying,
    /// A section tipping over about its lowest corner (`foot`, about its pivot) from one turn to the
    /// other, slowly at first, in `time` seconds.
    Toppling { from: [f32; 4], to: [f32; 4], time: f32, spent: f32, foot: [f32; 3] },
    /// Seconds it has lain still.
    Lying(f32),
    /// Seconds it has been sinking, and how far it goes down, metres.
    Sinking(f32, f32),
}

struct Piece {
    shape: ShapeId,
    /// Whether its shape is its own, to be let go with it.
    own: bool,
    reach: Arc<Reach>,
    position: [f64; 3],
    turn: [f32; 4],
    scale: f32,
    velocity: [f32; 3],
    /// How fast it tumbles about each axis, radians a second.
    spin: [f32; 3],
    age: f32,
    /// The ground it comes down on, metres: where it is, for one that `follows` it.
    ground: f64,
    /// Whether it comes down on the ground where it falls, not on the ground it was thrown over:
    /// anything thrown far. A shard of glass keeps to the floor under its window.
    follows: bool,
    /// Whether it has gone into the water, and splashed doing it.
    wet: bool,
    section: bool,
    state: State,
    /// How it takes the light: a building's pieces are plain, a car's in its own paint.
    finish: Finish,
    /// Whether it is heard landing: a shard of glass is too light to be.
    heard: bool,
}

impl Piece {
    /// Takes the ground under it from `ground`, if it follows the ground and `ground` knows it there.
    fn under(&mut self, ground: &dyn Fn(f64, f64) -> Option<f64>) {
        if self.follows
            && let Some(height) = ground(self.position[0], self.position[2])
        {
            self.ground = height;
        }
    }

    /// Flies on through `seconds`, falling and tumbling, onto the ground and into the water the
    /// `lookups` say are under it: a splash, and its landing, are added to `landed`.
    fn fly(&mut self, seconds: f32, (ground, water): Lookups, landed: &mut Vec<Landed>) {
        self.velocity[1] -= GRAVITY * seconds;
        for k in 0..3 {
            self.position[k] += f64::from(self.velocity[k] * seconds);
        }
        self.turn = normalised(times(tumbled(self.spin.map(|k| k * seconds)), self.turn));
        self.under(ground);
        let (low, _, wide) = self.span();
        // Into the water over the ground there: a bridge's deck into the river under it.
        if !self.wet
            && let Some(level) = water(self.position[0], self.position[2]).filter(|&level| level > self.ground && low <= level)
        {
            self.wet = true;
            if self.heard {
                landed.push(Landed { at: [self.position[0], level, self.position[2]], size: wide.max(0.4), splash: Some(-self.velocity[1]) });
            }
        }
        if low > self.ground && self.age < MAX_AIR_SECONDS {
            return;
        }
        // Its lowest corner on the ground, not under it.
        self.position[1] += self.ground - low;
        // A section of wall standing on its edge topples onto its broad side; anything else lies
        // where it lands.
        if let Some(topple) = self.topple().filter(|_| self.section) {
            self.state = topple;
            self.velocity = [self.velocity[0] * 0.3, 0.0, self.velocity[2] * 0.3];
            return;
        }
        self.state = State::Lying(0.0);
        if self.heard && !self.wet {
            landed.push(Landed { at: self.position, size: wide, splash: None });
        }
    }

    /// Its lowest corner in the world, how tall it stands and how wide it is across, metres.
    fn span(&self) -> (f64, f32, f32) {
        let (mut low, mut high, mut x0, mut x1, mut z0, mut z1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        for corner in &self.reach.corners {
            let p = rotate(self.turn, corner.map(|k| k * self.scale));
            (low, high, x0, x1, z0, z1) = (low.min(p[1]), high.max(p[1]), x0.min(p[0]), x1.max(p[0]), z0.min(p[2]), z1.max(p[2]));
        }
        (self.position[1] + f64::from(low), high - low, (x1 - x0).max(z1 - z0))
    }

    /// How a section with its lowest corner on the ground topples over: from its turn now to one
    /// that lays its broad side flat, about its lowest corner, longer the taller it stands. `None`
    /// when it lies about flat already (`toppleOf`).
    fn topple(&self) -> Option<State> {
        let across = rotate(self.turn, self.reach.thin);
        let up = [0.0, across[1].signum(), 0.0];
        let angle = across[1].abs().min(1.0).acos();
        if angle < FLAT_ENOUGH {
            return None;
        }
        let to = times(between(across, up), self.turn);
        let foot = self.reach.corners.iter().copied().min_by(|a, b| rotate(self.turn, *a)[1].total_cmp(&rotate(self.turn, *b)[1]))?;
        let (_, height, _) = self.span();
        Some(State::Toppling { from: self.turn, to, time: (0.35 + 0.45 * height.sqrt()) * (angle / std::f32::consts::FRAC_PI_2).sqrt(), spent: 0.0, foot })
    }
}

/// The turn that takes unit vector `from` to unit vector `to`.
fn between(from: [f32; 3], to: [f32; 3]) -> [f32; 4] {
    let d = from[0] * to[0] + from[1] * to[1] + from[2] * to[2];
    if d < -0.999_999 {
        // Opposite: half a turn about any axis across them.
        let axis = if from[0].abs() < 0.9 { [0.0, -from[2], from[1]] } else { [from[2], 0.0, -from[0]] };
        let l = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt();
        return [axis[0] / l, axis[1] / l, axis[2] / l, 0.0];
    }
    let c = [from[1] * to[2] - from[2] * to[1], from[2] * to[0] - from[0] * to[2], from[0] * to[1] - from[1] * to[0]];
    let q = [c[0], c[1], c[2], 1.0 + d];
    let l = q.iter().map(|k| k * k).sum::<f32>().sqrt();
    q.map(|k| k / l)
}

/// A building smouldering: where its smoke rises, metres in the world, and seconds of heat left.
struct Smoulder {
    at: [f64; 3],
    heat: f32,
    /// Seconds to its next puff.
    puff: f32,
}

/// A shard shape's colour (its bytes), flatness (0 wall, 1 roof, 2 shingle) and which of `SHAPES`.
type ShardKey = ([u8; 3], u8, u32);

/// The pieces of buildings broken now, and the buildings smouldering.
#[derive(Default)]
pub struct Debris {
    pieces: Vec<Piece>,
    /// Shard shapes, made the first time each is wanted.
    shards: HashMap<ShardKey, (ShapeId, Arc<Reach>)>,
    smoulders: Vec<Smoulder>,
    /// The shapes shards of glass are drawn as, made the first time a pane breaks.
    glass: Vec<(ShapeId, Arc<Reach>)>,
    /// The dice pieces are thrown by: the same every run.
    dice: u32,
}

impl Debris {
    fn roll(&mut self, low: f32, high: f32) -> f32 {
        self.dice = self.dice.wrapping_add(0x6d2b_79f5);
        let mut t = (self.dice ^ (self.dice >> 15)).wrapping_mul(self.dice | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        low + (t ^ (t >> 14)) as f32 / 4_294_967_296.0 * (high - low)
    }

    /// A turn any way at all.
    fn any_turn(&mut self) -> [f32; 4] {
        let tau = std::f32::consts::TAU;
        tumbled([self.roll(0.0, tau), self.roll(0.0, tau), self.roll(0.0, tau)])
    }

    /// How many pieces are moving, not lying or sinking.
    fn moving(&self) -> usize {
        self.pieces.iter().filter(|piece| matches!(piece.state, State::Flying | State::Toppling { .. })).count()
    }

    /// Shard shape `variant` of `colour` at flatness `kind` (0 wall, 1 roof, 2 shingle), made the first
    /// time it is asked for.
    fn shard(&mut self, engine: &mut Engine, colour: [f32; 3], kind: u8, variant: u32) -> Result<(ShapeId, Arc<Reach>)> {
        let bytes = colour.map(|k| (k.clamp(0.0, 1.0) * 255.0).round() as u8);
        let key = (bytes, kind, variant);
        if let Some(found) = self.shards.get(&key) {
            return Ok(found.clone());
        }
        let seed = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], kind]) ^ variant.wrapping_mul(7919);
        let soup = worldmesh::buildings::rubble::shard(seed, colour, [0.32, 0.18, 0.06][usize::from(kind)]);
        // A shingle is a thin plate: its proportions are made in, and it is thrown scaled evenly.
        let squash = if kind == 2 { PLATE } else { [1.0; 3] };
        let points: Vec<[f32; 3]> = soup.positions.chunks_exact(3).map(|p| [p[0] * squash[0], p[1] * squash[1], p[2] * squash[2]]).collect();
        let made = (engine.add_shape(&faceted(&points, &soup.colours))?, Arc::new(Reach::of(&points)));
        self.shards.insert(key, made.clone());
        Ok(made)
    }

    /// A blast broke a building: what it threw out flies from where it burst, and what lost its hold
    /// falls, each piece with dust where it broke away. The building smoulders from then on.
    ///
    /// # Errors
    ///
    /// Fails when the engine has no room for a piece's shape.
    pub fn blasted(&mut self, engine: &mut Engine, blasted: Blasted) -> Result<()> {
        let top = blasted.fell.iter().chain(&blasted.blasted).map(|broken| broken.pivot).max_by(|a, b| a[1].total_cmp(&b[1]));
        self.smoulders.push(Smoulder { at: top.unwrap_or(blasted.point), heat: SMOULDER_SECONDS, puff: 0.0 });
        if self.smoulders.len() > MOST_SMOULDERING {
            self.smoulders.remove(0);
        }
        for broken in &blasted.fell {
            self.throw(engine, &blasted, broken, true)?;
        }
        for broken in &blasted.blasted {
            self.throw(engine, &blasted, broken, false)?;
        }
        Ok(())
    }

    /// Sets building smoke rising from `at` (metres in the world) for `SMOULDER_SECONDS`: one about to
    /// come down.
    pub fn smoulder(&mut self, at: [f64; 3]) {
        if let Some(found) = self.smoulders.iter_mut().find(|smoulder| (0..3).all(|k| (smoulder.at[k] - at[k]).abs() < 1.0)) {
            found.heat = SMOULDER_SECONDS;
            return;
        }
        self.smoulders.push(Smoulder { at, heat: SMOULDER_SECONDS, puff: 0.0 });
        if self.smoulders.len() > MOST_SMOULDERING {
            self.smoulders.remove(0);
        }
    }

    /// Throws `broken` out of a building: a section that lost its hold falls whole with a few bits
    /// round it; one blasted out flies apart into a spray of shards.
    fn throw(&mut self, engine: &mut Engine, blasted: &Blasted, broken: &Broken, falls: bool) -> Result<()> {
        let pool = &mut engine.particles;
        let budget = room(pool.alive());
        dust(pool, broken.pivot, if falls { 3.0 + self.roll(0.0, 2.0) } else { 1.4 + self.roll(0.0, 1.4) }, 1.0, budget);
        // A fall throws up a cloud where it lands, too, that hides the heap coming, and a big one a
        // heavy cloud that rolls out round it and hangs.
        if falls {
            let size = 4.0 + self.roll(0.0, 2.0) + (broken.cells as f32 / 20.0).min(4.0);
            dust(pool, [broken.pivot[0], broken.ground + 0.6, broken.pivot[2]], size, 1.0, budget);
            if broken.cells >= BIG_FALL {
                let reach = 1.0 + (broken.cells as f32).sqrt() * 0.3;
                for i in 0..3 {
                    let angle = (i as f32 / 3.0 + self.roll(0.0, 0.3)) * std::f32::consts::TAU;
                    let at = [broken.pivot[0] + f64::from(angle.cos() * reach), broken.ground + 0.8, broken.pivot[2] + f64::from(angle.sin() * reach)];
                    let size = 5.0 + self.roll(0.0, 3.0);
                    dust(&mut engine.particles, at, size, 2.6, budget);
                }
            }
        }
        let lean = broken.lean.unwrap_or([0.0; 2]);
        let mut first = 0;
        if let (true, Some((mesh, reach))) = (falls, &broken.section) {
            // The section falls whole, its edge the hole's edge, and tips over toward the gap.
            let mut spin = [self.roll(-0.2, 0.2), self.roll(-0.1, 0.1), self.roll(-0.2, 0.2)];
            let mut velocity = [0.0; 3];
            if broken.lean.is_some() {
                let rate = self.roll(0.5, 1.0);
                spin[0] += lean[1] * rate;
                spin[2] -= lean[0] * rate;
                velocity[0] += lean[0] * LEAN_SPEED * self.roll(0.6, 1.4);
                velocity[2] += lean[1] * LEAN_SPEED * self.roll(0.6, 1.4);
            }
            let shape = engine.add_shape(mesh)?;
            self.pieces.push(Piece { shape, own: true, reach: reach.clone(), position: broken.pivot, turn: [0.0, 0.0, 0.0, 1.0], scale: 1.0, velocity, spin, age: 0.0, ground: broken.ground, follows: true, wet: false, section: true, state: State::Flying, finish: Finish::PLAIN, heard: true });
            first = 1;
        }
        // What the cells held, as a volume: a cell is 72 cm a side, but the wall in it is thinner.
        let volume = broken.cells as f32 * 0.1;
        let count = if falls { (2 + broken.cells / 6).min(5) } else { (3 + broken.cells / 2).min(8) };
        for i in first..count {
            if self.moving() >= MAX_MOVING {
                return Ok(());
            }
            // The first piece of a fall is most of it; the rest are bits.
            let share = if falls { if i == 0 { 0.7 } else { 0.3 / (count - 1).max(1) as f32 } } else { 1.0 / count as f32 };
            let most = if falls && i == 0 { 1.8 } else { 0.8 };
            let size = ((volume * share / 0.12).cbrt() * self.roll(0.5, 1.2)).clamp(0.15, most);
            let roof = self.roll(0.0, broken.cells as f32) < broken.roofs as f32;
            let variant = self.roll(0.0, SHAPES as f32) as u32;
            let (shape, reach) = self.shard(engine, if roof { blasted.roof } else { blasted.wall }, u8::from(roof), variant.min(SHAPES - 1))?;
            let position = std::array::from_fn(|k| broken.pivot[k] + f64::from(self.roll(-0.3, 0.3)));
            let turn = self.any_turn();
            let mut velocity = [0.0f32; 3];
            if !falls {
                let away: [f32; 3] = std::array::from_fn(|k| (position[k] - blasted.point[k]) as f32);
                let length = away.iter().map(|k| k * k).sum::<f32>().sqrt();
                let away = if length < 1e-2 { [0.0, 1.0, 0.0] } else { away.map(|k| k / length) };
                let speed = THROW * self.roll(0.6, 1.8);
                velocity = away.map(|k| k * speed);
                velocity[1] += self.roll(1.0, 3.5);
            }
            let tumble = if falls { 0.6 } else { 3.5 };
            let spin = [self.roll(-tumble, tumble), self.roll(-tumble, tumble), self.roll(-tumble, tumble)];
            velocity[0] += lean[0] * LEAN_SPEED * self.roll(0.6, 1.4);
            velocity[2] += lean[1] * LEAN_SPEED * self.roll(0.6, 1.4);
            self.pieces.push(Piece { shape, own: false, reach, position, turn, scale: size, velocity, spin, age: 0.0, ground: broken.ground, follows: true, wet: false, section: false, state: State::Flying, finish: Finish::PLAIN, heard: true });
        }
        // A tiled roof sheds loose shingles too: thin plates off the roof cells hit, tumbling fast.
        if blasted.plated && !broken.roof_cells.is_empty() {
            for _ in 0..PLATES.min(1 + broken.roofs) {
                if self.moving() >= MAX_MOVING {
                    return Ok(());
                }
                let cell = broken.roof_cells[(self.roll(0.0, broken.roof_cells.len() as f32) as usize).min(broken.roof_cells.len() - 1)];
                let variant = self.roll(0.0, SHAPES as f32) as u32;
                let (shape, reach) = self.shard(engine, blasted.roof, 2, variant.min(SHAPES - 1))?;
                let position = [cell[0] + f64::from(self.roll(-0.25, 0.25)), cell[1] + f64::from(self.roll(0.2, 0.5)), cell[2] + f64::from(self.roll(-0.25, 0.25))];
                let mut velocity = [0.0, self.roll(2.0, 4.0), 0.0];
                let away = [(position[0] - blasted.point[0]) as f32, (position[2] - blasted.point[2]) as f32];
                let length = away[0].hypot(away[1]);
                if length > 1e-2 {
                    let speed = self.roll(2.0, 4.0);
                    velocity[0] += away[0] / length * speed;
                    velocity[2] += away[1] / length * speed;
                }
                let turn = self.any_turn();
                let spin = [self.roll(-5.0, 5.0), self.roll(-5.0, 5.0), self.roll(-5.0, 5.0)];
                let scale = self.roll(0.8, 1.2);
                self.pieces.push(Piece { shape, own: false, reach, position, turn, scale, velocity, spin, age: 0.0, ground: broken.ground, follows: true, wet: false, section: false, state: State::Flying, finish: Finish::PLAIN, heard: true });
            }
        }
        Ok(())
    }

    /// Throws a piece that came off something, a car's bumper, door or wheel: `shape` about its own
    /// middle, reaching as far as `reach`, at `position` (metres in the world) turned by `turn`, going
    /// at `velocity` (m/s) and tumbling, to come down on `ground` and lie there, drawn with `finish`.
    /// The shape is the caller's and is kept.
    #[allow(clippy::too_many_arguments)]
    pub fn toss(&mut self, shape: ShapeId, reach: Arc<Reach>, position: [f64; 3], turn: [f32; 4], velocity: [f32; 3], ground: f64, finish: Finish) {
        let spin = [self.roll(-5.0, 5.0), self.roll(-5.0, 5.0), self.roll(-5.0, 5.0)];
        self.pieces.push(Piece { shape, own: false, reach, position, turn, scale: 1.0, velocity, spin, age: 0.0, ground, follows: true, wet: false, section: false, state: State::Flying, finish, heard: true });
    }

    /// A pane of glass broke: shards of it fly from `shards` (where each starts, metres in the world,
    /// and its size, metres), out of the wall along `normal` (`towards` it, 1, or against it, -1:
    /// away from whatever broke it), to come down on `ground` and lie there. Its frame keeps its
    /// teeth (`worldmesh::buildings::glass::teeth_of`); this is what fell out of it (`shatter` in
    /// `glazing.ts`).
    ///
    /// # Errors
    ///
    /// Fails when the engine has no room for the shapes, the first time.
    pub fn shatter(&mut self, engine: &mut Engine, shards: &[([f64; 3], f32)], normal: [f32; 3], towards: f32, ground: f64) -> Result<()> {
        if self.glass.is_empty() {
            for variant in 0..GLASS_SHAPES {
                let points = self.shard_of_glass(variant);
                self.glass.push((engine.add_shape(&faceted(&points, &[GLASS; 6].concat()))?, Arc::new(Reach::of(&points))));
            }
        }
        for (k, &(at, size)) in shards.iter().enumerate() {
            if self.moving() >= MAX_MOVING {
                break;
            }
            let (shape, reach) = self.glass[k % GLASS_SHAPES].clone();
            let speed = self.roll(1.5, 3.0);
            let velocity = [normal[0] * towards * speed + self.roll(-0.4, 0.4), self.roll(0.5, 1.5), normal[2] * towards * speed + self.roll(-0.4, 0.4)];
            let spin = [self.roll(-6.0, 6.0), self.roll(-6.0, 6.0), self.roll(-6.0, 6.0)];
            let turn = self.any_turn();
            let finish = Finish { paint: None, rim: true, gloss: GLASS_GLOSS, scars: crate::engine::Scars::NONE, clear: None };
            self.pieces.push(Piece { shape, own: false, reach, position: at, turn, scale: size, velocity, spin, age: 0.0, ground, follows: false, wet: false, section: false, state: State::Flying, finish, heard: false });
        }
        Ok(())
    }

    /// A flat jagged triangle about a metre across, to be scaled down for each shard, seen from
    /// either side: its two faces, one wound each way.
    fn shard_of_glass(&mut self, variant: usize) -> Vec<[f32; 3]> {
        let mut corners = [[0.0; 3]; 3];
        for (i, corner) in corners.iter_mut().enumerate() {
            let angle = (i as f32 / 3.0 + self.roll(0.0, 0.2) + variant as f32 * 0.05) * std::f32::consts::TAU;
            let r = self.roll(0.3, 0.6);
            *corner = [angle.cos() * r, self.roll(-0.01, 0.01), angle.sin() * r];
        }
        vec![corners[0], corners[1], corners[2], corners[0], corners[2], corners[1]]
    }

    /// Time passes, `seconds` of it: pieces fly, topple, lie and sink, and buildings smoulder within
    /// sight of `eye` (metres in the world). A piece that follows the ground comes down on what
    /// `ground` says is at its x and z, and splashes into the water `water` says is there.
    /// Returns what landed or splashed, to be heard.
    pub fn advance(&mut self, engine: &mut Engine, seconds: f32, eye: [f64; 3], (ground, water): Lookups) -> Vec<Landed> {
        let mut landed = Vec::new();
        // Too many lying about: the oldest bits start sinking, and only then sections.
        let mut lying = self.pieces.iter().filter(|piece| matches!(piece.state, State::Lying(_))).count();
        for sections in [false, true] {
            for piece in &mut self.pieces {
                if lying <= KEEP_LYING {
                    break;
                }
                if matches!(piece.state, State::Lying(_)) && piece.section == sections {
                    piece.state = State::Sinking(0.0, piece.span().1 + 0.3);
                    lying -= 1;
                }
            }
        }
        for piece in &mut self.pieces {
            piece.age += seconds;
            match piece.state {
                State::Sinking(spent, depth) => {
                    piece.position[1] -= f64::from(seconds / SINK_SECONDS * depth);
                    piece.state = State::Sinking(spent + seconds, depth);
                }
                State::Lying(lain) => {
                    piece.state = if lain + seconds >= LIE_SECONDS { State::Sinking(0.0, piece.span().1 + 0.3) } else { State::Lying(lain + seconds) };
                }
                State::Toppling { from, to, time, spent, foot } => {
                    piece.under(ground);
                    let spent = (spent + seconds).min(time);
                    // Where the corner it turns about is now, to keep it there.
                    let held = rotate(piece.turn, foot);
                    piece.turn = blended(from, to, (spent / time).powi(2));
                    let moved = rotate(piece.turn, foot);
                    piece.position[0] += f64::from(held[0] - moved[0] + piece.velocity[0] * seconds);
                    piece.position[2] += f64::from(held[2] - moved[2] + piece.velocity[2] * seconds);
                    piece.velocity = piece.velocity.map(|k| k * (1.0 - 4.0 * seconds).max(0.0));
                    let (low, _, wide) = piece.span();
                    piece.position[1] += piece.ground - low;
                    piece.state = State::Toppling { from, to, time, spent, foot };
                    if spent >= time {
                        // The slab slams down flat.
                        piece.state = State::Lying(0.0);
                        if piece.heard && !piece.wet {
                            landed.push(Landed { at: piece.position, size: wide.max(2.0), splash: None });
                        }
                    }
                }
                State::Flying => piece.fly(seconds, (ground, water), &mut landed),
            }
        }
        self.pieces.retain(|piece| {
            let gone = matches!(piece.state, State::Sinking(spent, _) if spent >= SINK_SECONDS);
            if gone && piece.own {
                engine.remove_shape(piece.shape);
            }
            !gone
        });
        self.smoulder_on(&mut engine.particles, seconds, eye);
        landed
    }

    /// Buildings that were just hit puff smoke from their tops, thick and dark at first, easing out.
    fn smoulder_on(&mut self, pool: &mut Pool, seconds: f32, eye: [f64; 3]) {
        let mut dice = std::mem::take(&mut self.dice);
        let mut roll = |low: f32, high: f32| {
            dice = dice.wrapping_add(0x9e37_79b9);
            let t = (dice ^ (dice >> 16)).wrapping_mul(0x045d_9f3b);
            low + (t ^ (t >> 16)) as f32 / 4_294_967_296.0 * (high - low)
        };
        for smoulder in &mut self.smoulders {
            smoulder.heat = (smoulder.heat - seconds).max(0.0);
            let heat = (smoulder.heat / SMOULDER_SECONDS).powi(2);
            smoulder.puff -= seconds;
            if smoulder.puff > 0.0 {
                continue;
            }
            smoulder.puff = PUFF_SECONDS * roll(0.7, 1.3) * (1.0 + PUFF_STRETCH * (1.0 - heat));
            if (0..3).map(|k| (smoulder.at[k] - eye[k]).powi(2)).sum::<f64>() > SMOULDER_RANGE * SMOULDER_RANGE {
                continue;
            }
            let grey = |level: f32| {
                let g = level.round() as u32;
                g << 16 | g << 8 | g
            };
            pool.spawn(&Particle {
                position: smoulder.at,
                velocity: [roll(-0.4, 0.4), roll(1.2, 2.2), roll(-0.4, 0.4)],
                life: roll(4.0, 7.0),
                size: [0.6 + heat * 0.6, 1.8 + heat * 2.4],
                colour: grey(48.0 + 32.0 * (1.0 - heat)),
                colour_end: grey(138.0),
                alpha: 0.12 + 0.38 * heat,
                gravity: -0.6,
                drag: 0.7,
                spin: roll(-0.4, 0.4),
                turbulence: 0.3,
                wind: 1.0,
                shape: Shape::Puff,
                ..Particle::PLAIN
            });
        }
        self.dice = dice;
        self.smoulders.retain(|smoulder| smoulder.heat > 0.0);
    }

    /// The pieces as bodies to draw this frame.
    pub fn bodies(&self, out: &mut Vec<Body>) {
        out.extend(self.pieces.iter().map(|piece| Body { shape: piece.shape, position: piece.position, orientation: piece.turn, scale: piece.scale, glow: 0.0, finish: piece.finish }));
    }

    /// Lets every piece and smoulder go, for a new session.
    pub fn forget(&mut self, engine: &mut Engine) {
        for piece in self.pieces.drain(..) {
            if piece.own {
                engine.remove_shape(piece.shape);
            }
        }
        self.smoulders.clear();
    }
}

/// A unit quaternion turned `angles` radians about x, y and z in turn.
fn tumbled(angles: [f32; 3]) -> [f32; 4] {
    let about = |axis: usize, angle: f32| {
        let mut q = [0.0, 0.0, 0.0, (angle * 0.5).cos()];
        q[axis] = (angle * 0.5).sin();
        q
    };
    times(about(2, angles[2]), times(about(1, angles[1]), about(0, angles[0])))
}

/// `q` made unit again, after many small turns.
fn normalised(q: [f32; 4]) -> [f32; 4] {
    let l = q.iter().map(|k| k * k).sum::<f32>().sqrt();
    if l > 0.0 { q.map(|k| k / l) } else { [0.0, 0.0, 0.0, 1.0] }
}

/// A cloud of the dust a wall breaks into, `size` metres across at its widest, hanging `linger`
/// times as long as a short one.
fn dust(pool: &mut Pool, at: [f64; 3], size: f32, linger: f32, budget: f32) {
    let count = (4.0 * budget).round() as usize;
    for _ in 0..count {
        let heading = pool.roll(0.0, std::f32::consts::TAU);
        let out = pool.roll(0.0, size * 0.3);
        let particle = Particle {
            position: [at[0] + f64::from(heading.cos() * out), at[1] + f64::from(pool.roll(-0.3, 0.3)), at[2] + f64::from(heading.sin() * out)],
            velocity: [heading.cos() * pool.roll(0.3, 1.2), pool.roll(0.1, 0.8), heading.sin() * pool.roll(0.3, 1.2)],
            life: pool.roll(1.6, 3.0) * linger,
            size: [size * 0.35, size * pool.roll(0.8, 1.1)],
            colour: 0xb9ae9a,
            colour_end: 0x8f887c,
            alpha: 0.45,
            hold: linger > 1.0,
            gravity: 0.05,
            drag: 1.6,
            spin: pool.roll(-0.4, 0.4),
            turbulence: 0.4,
            wind: 1.0,
            shape: Shape::Puff,
            ..Particle::PLAIN
        };
        pool.spawn(&particle);
    }
}

/// A shape of loose triangles `points` (three a triangle, metres) with a linear colour a corner,
/// each triangle lit by its own face.
pub fn faceted(points: &[[f32; 3]], colours: &[f32]) -> MeshData {
    use crate::arena::Vertex;
    let mut vertices = Vec::with_capacity(points.len());
    for (corners, colour) in points.chunks_exact(3).zip(colours.chunks_exact(9)) {
        let (u, v): ([f32; 3], [f32; 3]) = (std::array::from_fn(|k| corners[1][k] - corners[0][k]), std::array::from_fn(|k| corners[2][k] - corners[0][k]));
        let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if length == 0.0 {
            continue;
        }
        let normal = [n[0] / length, n[1] / length, n[2] / length, 0.0].map(|k| (k * 127.0).round() as i8);
        for (k, &position) in corners.iter().enumerate() {
            let c = &colour[k * 3..k * 3 + 3];
            let byte = |linear: f32| (linear.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0).round() as u8;
            vertices.push(Vertex { position, normal, colour: [byte(c[0]), byte(c[1]), byte(c[2]), 255], extra: [0; 4] });
        }
    }
    let (mut low, mut high) = ([f32::MAX; 3], [f32::MIN; 3]);
    for v in &vertices {
        for k in 0..3 {
            low[k] = low[k].min(v.position[k]);
            high[k] = high[k].max(v.position[k]);
        }
    }
    let centre: [f32; 3] = std::array::from_fn(|k| if vertices.is_empty() { 0.0 } else { (low[k] + high[k]) * 0.5 });
    let radius = if vertices.is_empty() { 0.0 } else { (0..3).map(|k| (high[k] - centre[k]).powi(2)).sum::<f32>().sqrt() };
    MeshData { indices: (0..vertices.len() as u32).collect(), vertices, centre, radius }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A slab 2 m wide, 3 m tall and 0.2 m thick about its middle, standing upright along x.
    fn slab() -> Vec<[f32; 3]> {
        let mut out = Vec::new();
        for x in [-1.0, 1.0] {
            for y in [-1.5, 1.5] {
                for z in [-0.1, 0.1] {
                    out.push([x, y, z]);
                }
            }
        }
        out
    }

    #[test]
    fn a_slab_is_thinnest_through_its_face() {
        let thin = Reach::of(&slab()).thin;
        assert!(thin[2].abs() > 0.99, "{thin:?}");
    }

    #[test]
    fn a_section_landing_on_its_edge_topples_flat_onto_its_broad_side_and_lies_there() {
        let reach = Arc::new(Reach::of(&slab()));
        let mut piece = Piece { shape: ShapeId::default(), own: false, reach, position: [0.0, 1.6, 0.0], turn: [0.0, 0.0, 0.0, 1.0], scale: 1.0, velocity: [0.0; 3], spin: [0.0; 3], age: 0.0, ground: 0.0, follows: true, wet: false, section: true, state: State::Flying, finish: Finish::PLAIN, heard: true };
        let topple = piece.topple().expect("standing on its edge, it topples");
        let State::Toppling { to, time, .. } = topple else { panic!("{topple:?}") };
        assert!(time > 0.5 && time < 2.0, "a 3 m slab takes about a second: {time}");
        let face = rotate(to, Reach::of(&slab()).thin);
        assert!(face[1].abs() > 0.99, "it lies on its broad side: {face:?}");
        piece.turn = to;
        assert!(piece.topple().is_none(), "lying flat, it stays");
    }

    /// A small stone 2 m up, thrown sideways at 6 m/s, and the frames it falls through.
    fn thrown(follows: bool, heard: bool) -> Piece {
        let stone: Vec<[f32; 3]> = [[-0.1, -0.1, -0.1], [0.1, -0.1, -0.1], [0.1, 0.1, -0.1], [-0.1, 0.1, 0.1], [0.1, 0.1, 0.1], [-0.1, -0.1, 0.1]].to_vec();
        Piece { shape: ShapeId::default(), own: false, reach: Arc::new(Reach::of(&stone)), position: [0.0, 2.0, 0.0], turn: [0.0, 0.0, 0.0, 1.0], scale: 1.0, velocity: [6.0, 0.0, 0.0], spin: [0.0; 3], age: 0.0, ground: 0.0, follows, wet: false, section: false, state: State::Flying, finish: Finish::PLAIN, heard }
    }

    fn fall(piece: &mut Piece, lookups: Lookups) -> Vec<Landed> {
        let mut landed = Vec::new();
        for _ in 0..400 {
            if !matches!(piece.state, State::Flying) {
                break;
            }
            piece.age += 1.0 / 90.0;
            piece.fly(1.0 / 90.0, lookups, &mut landed);
        }
        landed
    }

    #[test]
    fn a_piece_comes_down_on_the_ground_where_it_falls_and_a_shard_of_glass_on_its_own_floor() {
        // The ground drops away a metre for each metre out.
        let slope = |x: f64, _: f64| Some(-x);
        let dry = |_: f64, _: f64| None;
        let mut piece = thrown(true, true);
        let landed = fall(&mut piece, (&slope, &dry));
        assert!(matches!(piece.state, State::Lying(_)), "{:?}", piece.state);
        assert!((piece.ground + piece.position[0]).abs() < 0.05 && piece.position[0] > 2.0, "on the slope where it fell: {:?} over {}", piece.position, piece.ground);
        assert_eq!(landed.len(), 1);
        assert_eq!(landed[0].splash, None);
        let mut shard = thrown(false, true);
        fall(&mut shard, (&slope, &dry));
        assert_eq!(shard.ground, 0.0, "a shard keeps to the floor it was thrown over");
    }

    #[test]
    fn a_piece_into_the_water_splashes_once_and_is_not_heard_landing() {
        let bed = |_: f64, _: f64| Some(-2.0);
        let river = |_: f64, _: f64| Some(0.0);
        let mut piece = thrown(true, true);
        let landed = fall(&mut piece, (&bed, &river));
        assert!(matches!(piece.state, State::Lying(_)) && piece.wet, "{:?}", piece.state);
        assert_eq!(landed.len(), 1, "{landed:?}");
        let speed = landed[0].splash.expect("a splash");
        assert!(speed > 5.0 && landed[0].at[1] == 0.0, "on the surface, coming down hard: {:?}", landed[0]);
        // A puddle under where it lands is only ground.
        let shallow = |_: f64, _: f64| Some(-2.5);
        let mut piece = thrown(true, true);
        assert_eq!(fall(&mut piece, (&bed, &shallow))[0].splash, None);
    }

    #[test]
    fn many_corners_are_cut_to_the_outermost() {
        let points: Vec<[f32; 3]> = (0..2000).map(|i| {
            let t = i as f32 * 0.37;
            [t.sin() * (i % 7) as f32, (t * 1.3).cos() * 2.0, (i % 11) as f32 * 0.1]
        }).collect();
        let reach = Reach::of(&points);
        assert!(reach.corners.len() <= DIRECTIONS && reach.corners.len() > 8);
        let lowest = |points: &[[f32; 3]]| points.iter().map(|p| p[1]).fold(f32::MAX, f32::min);
        assert!((lowest(&reach.corners) - lowest(&points)).abs() < 1e-3, "the lowest is kept");
    }
}
