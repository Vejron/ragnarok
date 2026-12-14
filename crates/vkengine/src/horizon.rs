//! The far shadows: the sun's horizon over a height map of the world round the eyes, the browser's
//! far shadows ([docs/RENDERING.md#far-shadows](../../../docs/RENDERING.md#far-shadows)) made on the CPU.
//!
//! The browser draws what holds still from straight above into a depth map once a second and marches
//! it toward the sun on the GPU. Here each tile's tops (the height of the highest thing at each texel:
//! the ground, a building's roof, a tree's crown) are worked out by the tile worker as the tile is
//! made ([`Tops::of`]), and a thread of its own lays them side by side round the eyes and marches
//! toward the sun ([`march`]) when the sun has turned or the eyes have gone far. The engine only copies
//! what the thread made into a texture ([`crate::engine::Engine::set_horizon`]), so no frame pays for
//! the work: a frame that cost more would be a dropped frame in the headset.
//!
//! Each texel of what is made says how high a point there must stand to see the sun past everything
//! between it and the sun, and how far off what would hide it stands: the shader compares a point's
//! height with the first, and softens the shadow's edge by the second, as a penumbra widens with
//! distance from what casts it.

use shared::world::Tile;
use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

/// The side of a texel of the height map and of the horizon, metres.
pub const TEXEL: f64 = 2.0;
/// The texels along a side of the horizon: 2048 m, nearly as far as the ground is drawn.
pub const SIDE: u32 = 1024;
/// The horizon's side, metres.
pub const SPAN: f64 = TEXEL * SIDE as f64;
/// How much each step toward the sun grows with the distance already gone, as the browser's: near
/// steps are a texel, far ones wider, where only hills are tall enough to cast and a texel's detail
/// would not show.
const GROWTH: f64 = 0.06;
/// The most that anything stands over what it shades, metres: how far toward the sun the march need
/// go, by the sun's height.
const RELIEF: f64 = 400.0;
/// The least a line to the sun climbs per metre along the ground: a sun on the horizon casts no
/// further than this lets it.
const LEAST_CLIMB: f64 = 0.01;
/// How far the eyes may go from the middle of the horizon before it is made again round them, metres:
/// its fade to light at the edge begins 15% of the way in from it, and the near map's at 50 m.
const RECENTRE: f64 = SPAN / 8.0;
/// How far the sun turns before the horizon is made again, radians: about 2.3 seconds of the game's
/// hour-long day. Shadows step on by as much rather than creep every frame.
const SUN_STEP: f32 = 0.004;
/// How long tiles coming in or being made again wait before the horizon is made again with them: a
/// tile coming in while the player moves on is one of many.
const TILES_SETTLE: Duration = Duration::from_secs(2);
/// A height of the horizon's red channel that says nothing hides the sun there.
pub const OPEN: u16 = 0;
/// What a step of the horizon's red channel is worth, metres.
pub const LIT_STEP: f64 = 0.1;

/// One tile's tops: the height of the highest thing standing at each texel, metres, as it was when
/// the tile was last made.
#[derive(Clone, Debug, PartialEq)]
pub struct Tops {
    /// Where the tile's first corner is in the world, metres x and z.
    pub corner: [f64; 2],
    /// The texels along its side, and how wide each is, metres: a tile's side split as evenly as it goes
    /// into texels near `TEXEL`, so a tile's texels fill it.
    pub side: usize,
    pub texel: f64,
    /// Row by row along z, each along x.
    pub heights: Vec<f32>,
}

impl Tops {
    /// The tops of `tile`, `size` metres a side with its first corner at `corner`, over its ground
    /// `heights` (metres, `samples` a side `cell` apart): its buildings but those `razed` and its trees but
    /// those `felled`, each by its index in the tile.
    #[allow(clippy::too_many_arguments)]
    pub fn of(corner: [f64; 2], size: f64, cell: f64, samples: usize, heights: &[f32], tile: &Tile, razed: &BTreeSet<u32>, felled: impl Fn(u32) -> bool) -> Self {
        let side = (size / TEXEL).round().max(1.0) as usize;
        let texel = size / side as f64;
        let ground = |x: f64, z: f64| {
            let last = samples.saturating_sub(1).max(1);
            let (u, v) = (((x - corner[0]) / cell).clamp(0.0, last as f64), ((z - corner[1]) / cell).clamp(0.0, last as f64));
            let (i, j) = ((u.floor() as usize).min(last - 1), (v.floor() as usize).min(last - 1));
            let (fu, fv) = ((u - i as f64) as f32, (v - j as f64) as f32);
            let at = |i: usize, j: usize| heights.get(j * samples + i).copied().unwrap_or(0.0);
            let near = at(i, j) + (at(i + 1, j) - at(i, j)) * fu;
            let far = at(i, j + 1) + (at(i + 1, j + 1) - at(i, j + 1)) * fu;
            near + (far - near) * fv
        };
        let mut tops = Self { corner, side, texel, heights: Vec::with_capacity(side * side) };
        for j in 0..side {
            for i in 0..side {
                let [x, z] = tops.middle(i, j);
                tops.heights.push(ground(x, z));
            }
        }
        for (index, building) in tile.buildings.iter().enumerate() {
            if razed.contains(&(index as u32)) || building.footprint.len() < 3 {
                continue;
            }
            let roof = (building.base + building.height) as f32 / 100.0;
            let ring: Vec<[f64; 2]> = building.footprint.iter().map(|p| [f64::from(p[0]) / 100.0, f64::from(p[1]) / 100.0]).collect();
            let (low, high) = ring.iter().fold(([f64::MAX; 2], [f64::MIN; 2]), |(low, high), p| ([low[0].min(p[0]), low[1].min(p[1])], [high[0].max(p[0]), high[1].max(p[1])]));
            let mut any = false;
            for (i, j) in tops.texels_over(low, high) {
                if inside(&ring, tops.middle(i, j)) {
                    tops.raise(i, j, roof);
                    any = true;
                }
            }
            // A building smaller than a texel still stands in the one its middle is in.
            if !any && let Some((i, j)) = tops.texel_of([(low[0] + high[0]) * 0.5, (low[1] + high[1]) * 0.5]) {
                tops.raise(i, j, roof);
            }
        }
        for (index, tree) in tile.trees.iter().enumerate() {
            if felled(index as u32) {
                continue;
            }
            let (foot, height, crown) = (f64::from(tree.base) / 100.0, f64::from(tree.height) / 100.0, (f64::from(tree.crown) / 100.0).max(0.1));
            let at = [f64::from(tree.x) / 100.0, f64::from(tree.z) / 100.0];
            let mut any = false;
            for (i, j) in tops.texels_over([at[0] - crown, at[1] - crown], [at[0] + crown, at[1] + crown]) {
                let [x, z] = tops.middle(i, j);
                let r = (x - at[0]).hypot(z - at[1]) / crown;
                if r <= 1.0 {
                    // A crown seen from above: its top over the trunk, lower toward its rim, as a cone
                    // and a dome are both near enough to at a texel this wide.
                    tops.raise(i, j, (foot + height * (1.0 - CROWN_FALL * r * r)) as f32);
                    any = true;
                }
            }
            if !any && let Some((i, j)) = tops.texel_of(at) {
                tops.raise(i, j, (foot + height) as f32);
            }
        }
        tops
    }

    /// The middle of texel `(i, j)` in the world, metres.
    fn middle(&self, i: usize, j: usize) -> [f64; 2] {
        [self.corner[0] + (i as f64 + 0.5) * self.texel, self.corner[1] + (j as f64 + 0.5) * self.texel]
    }

    /// The texel `at` is in, if it is in the tile.
    fn texel_of(&self, at: [f64; 2]) -> Option<(usize, usize)> {
        let (u, v) = ((at[0] - self.corner[0]) / self.texel, (at[1] - self.corner[1]) / self.texel);
        (u >= 0.0 && v >= 0.0 && u < self.side as f64 && v < self.side as f64).then_some((u as usize, v as usize))
    }

    /// The texels whose middles may lie between `low` and `high`, metres.
    fn texels_over(&self, low: [f64; 2], high: [f64; 2]) -> impl Iterator<Item = (usize, usize)> + use<> {
        let range = |low: f64, high: f64, from: f64| {
            let first = ((low - from) / self.texel - 0.5).ceil().max(0.0) as usize;
            let last = (((high - from) / self.texel - 0.5).floor() + 1.0).clamp(0.0, self.side as f64) as usize;
            first..last.max(first)
        };
        let (along, across) = (range(low[0], high[0], self.corner[0]), range(low[1], high[1], self.corner[1]));
        across.flat_map(move |j| along.clone().map(move |i| (i, j)))
    }

    fn raise(&mut self, i: usize, j: usize, height: f32) {
        let at = &mut self.heights[j * self.side + i];
        *at = at.max(height);
    }
}

/// How far below a tree's top its crown's rim is seen from above, a share of its height.
const CROWN_FALL: f64 = 0.6;

/// Whether `p` is inside the ring `ring`.
fn inside(ring: &[[f64; 2]], p: [f64; 2]) -> bool {
    let mut odd = false;
    let mut j = ring.len() - 1;
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[j]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            odd = !odd;
        }
        j = i;
    }
    odd
}

/// A horizon as the engine is handed it.
#[derive(Clone, Debug, PartialEq)]
pub struct Made {
    /// Where its middle is in the world, metres x and z.
    pub centre: [f64; 2],
    /// The height its red channel counts up from, metres.
    pub floor: f64,
    /// `SIDE` × `SIDE` texels, row by row along z, each along x: the height a point must stand at to
    /// see the sun, as `LIT_STEP`s over `floor` (`OPEN` where nothing hides it at any height worth
    /// counting), and how far off what hides it is, metres. Two `u16`s a texel, as `R16G16_UINT`.
    pub texels: Vec<[u16; 2]>,
}

impl Made {
    /// The texels as bytes.
    pub fn bytes(&self) -> Vec<u8> {
        self.texels.iter().flat_map(|[lit, off]| [lit.to_le_bytes(), off.to_le_bytes()]).flatten().collect()
    }
}

/// Lays `tiles` side by side round `centre` into a height map `SIDE` texels a side: `NEG_INFINITY`
/// where no tile is.
pub fn heights_round(centre: [f64; 2], tiles: &[Arc<Tops>]) -> Vec<f32> {
    let side = SIDE as usize;
    let mut heights = vec![f32::NEG_INFINITY; side * side];
    let low = [centre[0] - SPAN * 0.5, centre[1] - SPAN * 0.5];
    for tops in tiles {
        let reach = tops.texel * tops.side as f64;
        // The map's texels whose middles fall in this tile, each read from the tile's texel there.
        let range = |from: f64, corner: f64| {
            let first = ((corner - from) / TEXEL - 0.5).ceil().clamp(0.0, side as f64) as usize;
            let last = ((corner + reach - from) / TEXEL - 0.5).ceil().clamp(0.0, side as f64) as usize;
            first..last
        };
        let (along, across) = (range(low[0], tops.corner[0]), range(low[1], tops.corner[1]));
        for j in across {
            let z = low[1] + (j as f64 + 0.5) * TEXEL;
            let tj = (((z - tops.corner[1]) / tops.texel) as usize).min(tops.side - 1);
            let row = &tops.heights[tj * tops.side..(tj + 1) * tops.side];
            for i in along.clone() {
                let x = low[0] + (i as f64 + 0.5) * TEXEL;
                let ti = (((x - tops.corner[0]) / tops.texel) as usize).min(tops.side - 1);
                heights[j * side + i] = row[ti];
            }
        }
    }
    heights
}

/// The horizon over `heights` (`SIDE` a side, `TEXEL` metres a texel, its middle at `centre`) for the
/// sun along `sun`, a unit vector toward it: for each texel, the height a point there must stand at to
/// see it, and how far toward it, along the ground, what sets that height stands, metres.
pub fn march(centre: [f64; 2], heights: &[f32], sun: [f32; 3]) -> Made {
    let side = SIDE as usize;
    let across = f64::from(sun[0]).hypot(f64::from(sun[2]));
    let toward = if across > 1e-4 { [f64::from(sun[0]) / across, f64::from(sun[2]) / across] } else { [1.0, 0.0] };
    let climb = (f64::from(sun[1]).max(0.0) / across.max(1e-4)).max(LEAST_CLIMB);
    let reach = SPAN.min(RELIEF / climb);
    let (lowest, highest) = heights.iter().filter(|h| h.is_finite()).fold((f32::MAX, f32::MIN), |(low, high), &h| (low.min(h), high.max(h)));
    let (lowest, highest) = if lowest <= highest { (f64::from(lowest), f64::from(highest)) } else { (0.0, 0.0) };
    // Nothing stands lower than the lowest of the map: a height under it hides nothing a point there
    // could be, so it is counted as open, and so is all of a map with nothing on it.
    let floor = lowest - 1.0;
    let mut texels = vec![[OPEN, 0u16]; side * side];
    // The steps along the way, the same from every texel, in texels.
    let mut steps = Vec::new();
    let mut t = TEXEL;
    while t <= reach {
        steps.push((t, toward[0] * t / TEXEL, toward[1] * t / TEXEL, t * climb));
        t += TEXEL + t * GROWTH;
    }
    for j in 0..side {
        for i in 0..side {
            let (x, z) = (i as f64 + 0.5, j as f64 + 0.5);
            let (mut lit, mut off) = (f64::NEG_INFINITY, 0.0);
            for &(t, dx, dz, fall) in &steps {
                // Nothing further can stand higher over the line than the highest of the map.
                if lit >= highest - fall {
                    break;
                }
                let (qx, qz) = ((x + dx).floor(), (z + dz).floor());
                if qx < 0.0 || qz < 0.0 || qx >= side as f64 || qz >= side as f64 {
                    break;
                }
                let h = f64::from(heights[qz as usize * side + qx as usize]) - fall;
                if h > lit {
                    (lit, off) = (h, t);
                }
            }
            if lit > floor {
                texels[j * side + i] = [((lit - floor) / LIT_STEP).round().clamp(1.0, f64::from(u16::MAX)) as u16, off.round().min(f64::from(u16::MAX)) as u16];
            }
        }
    }
    Made { centre, floor, texels }
}

/// What the thread is asked to make: the horizon round `centre` for the sun along `sun`, over `tiles`.
struct Ask {
    centre: [f64; 2],
    sun: [f32; 3],
    tiles: Vec<Arc<Tops>>,
}

/// Keeps the horizon round the eyes made, on a thread of its own.
pub struct Horizon {
    asks: Sender<Ask>,
    made: Receiver<Made>,
    /// Whether the thread is making one now.
    busy: bool,
    /// What the last one asked for was made round and for, and the tiles' version it was made with.
    centre: Option<[f64; 2]>,
    sun: [f32; 3],
    version: u64,
    /// When the tiles last changed after what was last asked for was made with them.
    changed: Option<Instant>,
}

impl Default for Horizon {
    fn default() -> Self {
        Self::new()
    }
}

impl Horizon {
    pub fn new() -> Self {
        let (asks, asked) = channel::<Ask>();
        let (made_tx, made) = channel();
        std::thread::Builder::new()
            .name("horizon".into())
            .spawn(move || {
                while let Ok(mut ask) = asked.recv() {
                    // Only the newest ask is worth making.
                    while let Ok(newer) = asked.try_recv() {
                        ask = newer;
                    }
                    let began = Instant::now();
                    let heights = heights_round(ask.centre, &ask.tiles);
                    let made = march(ask.centre, &heights, ask.sun);
                    log::info!("far shadows made round {:.0},{:.0} from {} tiles in {} ms", ask.centre[0], ask.centre[1], ask.tiles.len(), began.elapsed().as_millis());
                    if made_tx.send(made).is_err() {
                        break;
                    }
                }
            })
            .expect("the horizon's thread starts");
        Self { asks, made, busy: false, centre: None, sun: [0.0; 3], version: 0, changed: None }
    }

    /// The horizon the thread has finished, if it has.
    pub fn take(&mut self) -> Option<Made> {
        let made = self.made.try_recv().ok()?;
        self.busy = false;
        Some(made)
    }

    /// Whether the horizon is made for the eyes at `eye` and the sun along `sun` with the tiles at
    /// `version`, or is being made.
    pub fn settled(&self) -> bool {
        !self.busy && self.changed.is_none() && self.centre.is_some()
    }

    /// Asks for the horizon round `eye` (metres x and z) for the sun along `sun` again, if the eyes
    /// have gone far, the sun has turned, or the tiles (at `version`, from `tiles`) have changed and
    /// settled since it was last asked for.
    pub fn follow(&mut self, eye: [f64; 2], sun: [f32; 3], version: u64, tiles: impl FnOnce([f64; 2]) -> Vec<Arc<Tops>>) {
        if version != self.version && self.changed.is_none() {
            self.changed = Some(Instant::now());
        }
        if self.busy || sun == [0.0; 3] {
            return;
        }
        let turned = {
            let dot = sun[0] * self.sun[0] + sun[1] * self.sun[1] + sun[2] * self.sun[2];
            dot.clamp(-1.0, 1.0).acos() > SUN_STEP
        };
        let gone = self.centre.is_none_or(|c| (c[0] - eye[0]).abs().max((c[1] - eye[1]).abs()) > RECENTRE);
        let tiles_in = self.changed.is_some_and(|at| at.elapsed() >= TILES_SETTLE) || (self.centre.is_none() && self.changed.is_some());
        if !(turned || gone || tiles_in) {
            return;
        }
        let centre = if gone { eye.map(|c| (c / TEXEL).round() * TEXEL) } else { self.centre.unwrap_or(eye) };
        let tiles = tiles(centre);
        if tiles.is_empty() {
            return;
        }
        if self.asks.send(Ask { centre, sun, tiles }).is_ok() {
            self.busy = true;
            (self.centre, self.sun, self.version, self.changed) = (Some(centre), sun, version, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::world::{Building, Tree};

    /// A flat tile 256 m a side with its corner at `corner`, on ground at `ground` metres.
    fn flat(corner: [f64; 2], ground: f32, tile: &Tile) -> Tops {
        Tops::of(corner, 256.0, 2.0, 129, &vec![ground; 129 * 129], tile, &BTreeSet::new(), |_| false)
    }

    fn block(x: i32, z: i32, half: i32, height: i32) -> Building {
        Building { height, footprint: vec![[x - half, z - half], [x + half, z - half], [x + half, z + half], [x - half, z + half]], ..Default::default() }
    }

    /// The texel of `made` over `(x, z)`.
    fn texel(made: &Made, x: f64, z: f64) -> [u16; 2] {
        let i = ((x - made.centre[0] + SPAN * 0.5) / TEXEL).floor() as usize;
        let j = ((z - made.centre[1] + SPAN * 0.5) / TEXEL).floor() as usize;
        made.texels[j * SIDE as usize + i]
    }

    /// Whether a point at height `y` over `(x, z)` sees the sun past what `made` holds.
    fn sees(made: &Made, x: f64, z: f64, y: f64) -> bool {
        let [lit, _] = texel(made, x, z);
        lit == OPEN || y > made.floor + f64::from(lit) * LIT_STEP
    }

    #[test]
    fn a_tiles_tops_are_its_ground_raised_by_its_roofs_and_crowns_but_not_by_what_is_gone() {
        let mut tile = Tile::default();
        tile.buildings.push(block(5000, 5000, 1000, 1200));
        tile.buildings.push(block(15000, 5000, 1000, 2000));
        tile.trees.push(Tree { x: 10000, z: 20000, base: 300, height: 1500, crown: 400, ..Default::default() });
        tile.trees.push(Tree { x: 20000, z: 20000, base: 300, height: 1500, crown: 400, ..Default::default() });
        let razed = BTreeSet::from([1]);
        let tops = Tops::of([0.0, 0.0], 256.0, 2.0, 129, &vec![3.0; 129 * 129], &tile, &razed, |index| index == 1);
        let at = |x: f64, z: f64| tops.heights[tops.texel_of([x, z]).map(|(i, j)| j * tops.side + i).unwrap()];
        assert_eq!((tops.side, tops.texel), (128, 2.0));
        assert_eq!(at(50.0, 50.0), 12.0, "a roof over the middle of its building");
        assert_eq!(at(50.0, 62.0), 3.0, "the ground beside it");
        assert_eq!(at(150.0, 50.0), 3.0, "a razed building stands no more");
        assert!((at(100.0, 200.0) - 18.0).abs() < 1.5, "a crown's top by its trunk, a texel's middle 1 m off it: {}", at(100.0, 200.0));
        assert!(at(103.0, 200.0) < at(100.0, 200.0) && at(103.0, 200.0) > 3.0, "lower toward its rim");
        assert_eq!(at(200.0, 200.0), 3.0, "a felled tree stands no more");
    }

    #[test]
    fn a_tall_block_shades_the_ground_away_from_the_sun_as_far_as_its_height_lets_it() {
        let mut tile = Tile::default();
        tile.buildings.push(block(12800, 12800, 1000, 2000));
        let tops = Arc::new(flat([0.0, 0.0], 0.0, &tile));
        let centre = [128.0, 128.0];
        let heights = heights_round(centre, &[tops]);
        // The sun from +x, 45° up: the block's 20 m cast 20 m toward -x from its far wall at x = 118.
        let s = std::f32::consts::FRAC_1_SQRT_2;
        let made = march(centre, &heights, [s, s, 0.0]);
        assert!(!sees(&made, 110.0, 128.0, 0.0), "the ground behind it is in its shadow");
        assert!(!sees(&made, 100.0, 128.0, 0.0), "most of the way to its tip");
        assert!(sees(&made, 94.0, 128.0, 0.0), "past its tip the sun shines");
        assert!(sees(&made, 110.0, 128.0, 15.0), "and over its line, up a wall behind it");
        assert!(sees(&made, 140.0, 128.0, 0.0), "the side toward the sun is lit");
        assert!(sees(&made, 110.0, 150.0, 0.0), "and so is the ground beside it");
        let [_, off] = texel(&made, 108.0, 128.0);
        assert!((8..=13).contains(&off), "what hides a point 10 m behind the block is its far wall, about 10 m off: {off}");
    }

    #[test]
    fn a_hill_shades_the_valley_behind_it_and_the_map_holds_heights_from_every_tile() {
        // Two tiles: a high one toward the sun, a low one away from it.
        let high = Arc::new(flat([0.0, 0.0], 40.0, &Tile::default()));
        let low = Arc::new(flat([-256.0, 0.0], 0.0, &Tile::default()));
        let centre = [0.0, 128.0];
        let heights = heights_round(centre, &[high, low]);
        // A low sun from +x: 10° up, so 40 m casts some 227 m.
        let up = 10f32.to_radians();
        let made = march(centre, &heights, [up.cos(), up.sin(), 0.0]);
        assert!(!sees(&made, -20.0, 128.0, 0.0), "just under the hill");
        assert!(!sees(&made, -200.0, 128.0, 0.0), "far under it");
        assert!(sees(&made, -240.0, 128.0, 0.0), "past the shadow's tip");
        assert!(sees(&made, 100.0, 128.0, 40.0), "the hill's top");
        assert!(sees(&made, -600.0, 128.0, 0.0), "where no tile is, nothing casts");
    }

    #[test]
    fn a_map_with_nothing_to_hide_the_sun_is_open_everywhere() {
        let tops = Arc::new(flat([0.0, 0.0], 12.0, &Tile::default()));
        let made = march([0.0, 0.0], &heights_round([0.0, 0.0], &[tops]), [0.3, 0.9, 0.3]);
        assert!(made.texels.iter().all(|&[lit, _]| lit == OPEN));
        assert_eq!(made.bytes().len(), (SIDE * SIDE * 4) as usize);
    }
}

#[cfg(test)]
mod timing {
    use super::*;

    /// `cargo test --release -p vkengine -- --ignored far_shadows_cost`: what making the far shadows
    /// costs at their worst, a sun near the horizon over rough ground, so every march goes the whole way.
    #[test]
    #[ignore]
    fn far_shadows_cost() {
        let side = SIDE as usize;
        let heights: Vec<f32> = (0..side * side).map(|k| ((k % side) as f32 * 0.05).sin() * 30.0 + ((k / side) as f32 * 0.031).cos() * 25.0 + (k % 7) as f32).collect();
        for degrees in [3.0f32, 10.0, 30.0] {
            let up = degrees.to_radians();
            let began = Instant::now();
            let made = march([0.0, 0.0], &heights, [up.cos() * 0.8, up.sin(), up.cos() * 0.6]);
            println!("sun {degrees}° up: {:.0} ms, {} texels shaded", began.elapsed().as_secs_f64() * 1000.0, made.texels.iter().filter(|t| t[0] != OPEN).count());
        }
    }
}
