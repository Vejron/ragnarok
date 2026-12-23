//! Trees that fall: the browser's `falling.ts`. A felled tree is taken out of its tile's grove and
//! falls by itself, a grove of one remade each frame with the tree leant further over about its
//! foot: it gives a moment under a soft blow, comes down slowly at first and then fast, bounces on
//! its crown and lies. Chips fly off its foot as it cracks, leaves come off its crown, and dust rolls
//! out where it lands. Once it lies, the streamer draws it lying in its tile's grove, and the fall
//! is let go when that grove is drawn (`world::Streamer`). A log sinks into the ground in the same way: by
//! itself, out of its grove, until it is under.

use crate::effects::room;
use crate::engine::{Engine, GroveId, Tree};
use crate::particles::{Particle, Pool, Shape};
use anyhow::Result;
use shared::consts::TREE_SINK_SECONDS;
use std::f32::consts::{FRAC_PI_2, TAU};

/// How far a fallen tree lies over from upright, radians: a little short of flat, since its crown
/// props it up.
pub const LANDED: f32 = FRAC_PI_2 - 0.08;
/// Seconds a tree takes to stop bouncing once it is down.
const SETTLE: f32 = 0.6;
/// The most trees falling and sinking at once: past this, more lie down or are gone at once, so a barrage into a forest
/// stays cheap.
pub const MAX_FALLING: usize = 24;
/// Above this force (0 to 1) a trunk snaps instead of tipping over, and is thrown clear.
const SNAP: f32 = 0.5;
/// How far a trunk bends before it lets go, radians.
const GIVE_ANGLE: f32 = 0.12;

/// What is heard of a falling tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// The blow that felled it lands.
    Hit,
    /// It splits at its foot.
    Crack,
    /// Its crown hits the ground.
    Thud,
}

/// A sound of a falling tree: what, where in the world (metres) and how big, metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Noise {
    pub phase: Phase,
    pub at: [f64; 3],
    pub size: f32,
}

/// One tree coming down, or sinking into the ground where it lies.
pub struct Fall {
    /// The tile it stands in and its number there.
    pub tile: (u16, u16),
    pub index: u32,
    /// The shape it is drawn as (`trees::shape_of`), and the tree as it stood.
    kind: u8,
    tree: Tree,
    /// The way it falls, radians (the server's `yaw`), and that as a unit step on the ground.
    heading: f32,
    along: [f32; 2],
    /// How hard it was hit, 0 to 1.
    force: f32,
    /// Seconds it gives before it lets go, and then takes to come down.
    give: f32,
    duration: f32,
    /// How fast it is thrown along its fall and up, m/s: nought unless it snapped.
    throw: f32,
    /// Seconds since it let go, under nought while it gives.
    elapsed: f32,
    cracked: bool,
    /// Seconds since it landed, while it bounces.
    settled: Option<f32>,
    /// Seconds since it began to sink into the ground, if it does.
    sunk: Option<f32>,
    /// It is to be let go: grown back, or forgotten.
    pub gone: bool,
    /// The grove of one it is drawn as this frame.
    grove: Option<GroveId>,
}

impl Fall {
    /// Tree `index` of `tile`, drawn as shape `kind` and standing as `tree`, is felled toward
    /// `heading` as hard as `force` (0 to 1). Its blow is heard at once.
    pub fn new(tile: (u16, u16), index: u32, kind: u8, tree: Tree, heading: f32, force: f32) -> (Self, Noise) {
        let force = force.clamp(0.0, 1.0);
        // A soft blow is felt first, and the trunk gives for a moment; a hard one does not wait.
        let give = 0.3 * (1.0 - force).powi(2);
        let fall = Self {
            tile,
            index,
            kind,
            tree,
            heading,
            along: [-heading.sin(), -heading.cos()],
            force,
            give,
            // Taller trees take longer to come down, and a harder blow brings them down faster.
            duration: ((0.6 + tree.height * 0.025) / (1.0 + 4.0 * force)).max(0.3),
            throw: if force > SNAP { (force - SNAP) * 2.0 * 9.0 } else { 0.0 },
            elapsed: -give,
            cracked: false,
            settled: None,
            sunk: None,
            gone: false,
            grove: None,
        };
        let noise = Noise { phase: Phase::Hit, at: fall.foot(), size: tree.height * (0.5 + force) };
        (fall, noise)
    }

    /// Tree `index` of `tile`, drawn as shape `kind`, stood as `tree` and lies toward `heading`, its foot thrown
    /// `thrown` metres that way: it sinks into the ground, unheard.
    pub fn sinking(tile: (u16, u16), index: u32, kind: u8, mut tree: Tree, heading: f32, thrown: f32) -> Self {
        let along = [-heading.sin(), -heading.cos()];
        tree.position = [tree.position[0] + along[0] * thrown, tree.position[1], tree.position[2] + along[1] * thrown];
        Self { throw: 0.0, elapsed: 0.0, cracked: true, settled: Some(SETTLE), sunk: Some(0.0), ..Self::new(tile, index, kind, tree, heading, 0.0).0 }
    }

    /// Whether it has come down and stopped bouncing, or has sunk out of sight.
    pub fn done(&self) -> bool {
        match self.sunk {
            Some(sunk) => sunk >= TREE_SINK_SECONDS,
            None => self.settled.is_some_and(|settled| settled >= SETTLE),
        }
    }

    /// How far along its fall it was thrown, metres: where its foot lies from where it stood.
    pub fn thrown(&self) -> f32 {
        self.throw * self.duration
    }

    /// The way it fell, radians.
    pub fn heading(&self) -> f32 {
        self.heading
    }

    /// Where its foot stood, metres in the world.
    fn foot(&self) -> [f64; 3] {
        self.tree.position.map(f64::from)
    }

    /// How far over it leans and how far its foot has been thrown along and up, metres, at this
    /// moment.
    fn pose(&self) -> (f32, f32, f32) {
        if self.elapsed < 0.0 {
            // Giving: it strains away from the blow, a little more as the breaking point nears.
            let strain = 1.0 + self.elapsed / self.give;
            return (GIVE_ANGLE * strain * strain, 0.0, 0.0);
        }
        if let Some(settled) = self.settled {
            // It bounces on its crown and settles: a quick, shrinking rebound.
            let k = (settled / SETTLE).min(1.0);
            let bounce = 0.09 * (-7.0 * k).exp() * (k * 14.0).sin().abs();
            // It lies propped up on its crown, so its top end is a little higher than the crown is thick.
            let depth = self.tree.crown + self.tree.height * LANDED.cos();
            let under = self.sunk.map_or(0.0, |sunk| depth * (sunk / TREE_SINK_SECONDS).min(1.0));
            return (LANDED - bounce * (1.0 - k), self.thrown(), -under);
        }
        let t = (self.elapsed / self.duration).min(1.0);
        // Gravity on a tipping rod: nearly still at first, then quick; a hard blow has it moving already.
        let start = (self.force * 1.2).min(0.9);
        let angle = GIVE_ANGLE * (1.0 - t) + LANDED * (start * t + (1.0 - start) * t * t);
        let s = self.elapsed;
        (angle, self.throw * s, (self.throw * 0.5 * s - 6.0 * s * s).max(0.0))
    }

    /// Time passes, `seconds` of it: what it throws out goes into `pool`, and what is heard of it
    /// into `heard`.
    fn advance(&mut self, seconds: f32, pool: &mut Pool, heard: &mut Vec<Noise>) {
        self.elapsed += seconds;
        if let Some(sunk) = &mut self.sunk {
            *sunk += seconds;
            return;
        }
        if !self.cracked && self.elapsed >= 0.0 {
            self.cracked = true;
            crack(pool, self.foot(), self.along, self.tree.height, self.tree.crown, self.force);
            heard.push(Noise { phase: Phase::Crack, at: self.foot(), size: self.tree.height * (1.0 + self.force) });
        }
        if self.elapsed >= self.duration && self.settled.is_none() {
            self.settled = Some(0.0);
            let reach = f64::from(self.thrown() + self.tree.height * 0.85);
            let foot = self.foot();
            let crown = [foot[0] + f64::from(self.along[0]) * reach, foot[1], foot[2] + f64::from(self.along[1]) * reach];
            land(pool, crown, self.along, self.tree.height, self.tree.crown, self.force);
            heard.push(Noise { phase: Phase::Thud, at: crown, size: self.tree.height });
        } else if let Some(settled) = &mut self.settled {
            *settled += seconds;
        }
    }

    /// The tree as it is drawn now.
    fn drawn(&self) -> Tree {
        let (angle, along, up) = self.pose();
        let mut tree = self.tree;
        tree.position = [tree.position[0] + self.along[0] * along, tree.position[1] + up, tree.position[2] + self.along[1] * along];
        tree.lean = Tree::leant(self.heading, angle);
        tree
    }
}

/// The trees coming down and sinking now.
#[derive(Default)]
pub struct Falls {
    pub falls: Vec<Fall>,
}

impl Falls {
    /// Whether there is room for one more to fall.
    pub fn room(&self) -> bool {
        self.falls.len() < MAX_FALLING
    }

    /// Time passes, `seconds` of it: each tree is drawn where it has got to. What they throw out goes
    /// into the engine's particles; returns what is heard.
    ///
    /// # Errors
    ///
    /// Fails when the engine has no room for a tree.
    pub fn advance(&mut self, engine: &mut Engine, seconds: f32) -> Result<Vec<Noise>> {
        let mut heard = Vec::new();
        self.falls.retain_mut(|fall| {
            if let Some(grove) = fall.grove.take() {
                engine.remove_grove(grove);
            }
            !fall.gone
        });
        for fall in &mut self.falls {
            fall.advance(seconds, &mut engine.particles, &mut heard);
            fall.grove = engine.add_grove(fall.kind, &[fall.drawn()])?;
        }
        Ok(heard)
    }
}

/// A number from `low` up to `high` by the pool's dice.
fn roll(pool: &mut Pool, low: f32, high: f32) -> f32 {
    pool.roll(low, high)
}

/// One of `items`, by the pool's dice.
fn pick(pool: &mut Pool, items: &[u32]) -> u32 {
    items[(pool.roll(0.0, items.len() as f32) as usize).min(items.len() - 1)]
}

/// `at` moved by `by`, metres.
fn moved(at: [f64; 3], by: [f32; 3]) -> [f64; 3] {
    std::array::from_fn(|k| at[k] + f64::from(by[k]))
}

/// The colours of wood and bark split off a trunk.
const WOOD: [u32; 4] = [0xd2ad74, 0xb98d55, 0x8a5a2b, 0x5a3b22];
/// The colours of leaves shaken off a crown.
const LEAVES: [u32; 5] = [0x4f7f2a, 0x6a9a35, 0x3d6b22, 0x8aa63a, 0x2f5a1c];

/// A chip of wood `size` metres long: it tumbles, stretched along its flight, and bounces where it
/// lands on the ground at `floor`.
fn chip(pool: &mut Pool, at: [f64; 3], velocity: [f32; 3], size: f32, floor: f64) {
    let colour = pick(pool, &WOOD);
    let particle = Particle {
        position: at,
        velocity,
        life: roll(pool, 1.2, 2.4),
        size: [size, size * 0.8],
        colour,
        colour_end: colour,
        gravity: 12.0,
        floor: Some(floor),
        spin: roll(pool, -14.0, 14.0),
        stretch: 0.05,
        ..Particle::PLAIN
    };
    pool.spawn(&particle);
}

/// A leaf: small and light, falling slowly and sideways, browning, and lying where it lands.
fn leaf(pool: &mut Pool, at: [f64; 3], velocity: [f32; 3], floor: f64) {
    let particle = Particle {
        position: at,
        velocity,
        life: roll(pool, 2.2, 4.2),
        size: [roll(pool, 0.14, 0.26), 0.12],
        colour: pick(pool, &LEAVES),
        colour_end: 0x6b5a2a,
        gravity: 1.6,
        floor: Some(floor),
        spin: roll(pool, -6.0, 6.0),
        ..Particle::PLAIN
    };
    pool.spawn(&particle);
}

/// A billow of dust `size` metres across at its widest.
fn dust(pool: &mut Pool, at: [f64; 3], velocity: [f32; 3], size: f32, alpha: f32) {
    let particle = Particle {
        position: at,
        velocity,
        life: roll(pool, 1.4, 2.6),
        size: [size * 0.3, size],
        colour: 0xb5a88c,
        colour_end: 0xb5a88c,
        alpha,
        gravity: -0.15,
        drag: 1.4,
        wind: 1.0,
        shape: Shape::Puff,
        ..Particle::PLAIN
    };
    pool.spawn(&particle);
}

/// How much bigger what a tree `height` metres tall throws is, hit as hard as `force`.
fn scale(height: f32, force: f32) -> f32 {
    (0.6 + height / 14.0).min(2.0) * (1.0 + force * 0.5)
}

/// The trunk splits at `foot`: chips and bark thrown the way it falls (`along`), a cloud at its
/// foot, and leaves shaken loose from its crown.
fn crack(pool: &mut Pool, foot: [f64; 3], along: [f32; 2], height: f32, crown: f32, force: f32) {
    let (budget, scale) = (room(pool.alive()), scale(height, force));
    let at = moved(foot, [0.0, 0.5, 0.0]);
    let [dx, dz] = along;
    for _ in 0..((16.0 + height + force * 36.0).min(70.0) * budget).round() as usize {
        let out = roll(pool, 3.0, 8.0 + force * 8.0);
        let velocity = [dx * out + roll(pool, -2.0, 2.0), roll(pool, 2.0, 6.0 + force * 4.0), dz * out + roll(pool, -2.0, 2.0)];
        let size = roll(pool, 0.1, 0.22) * scale;
        chip(pool, at, velocity, size, foot[1]);
    }
    for _ in 0..(5.0 * budget).round() as usize {
        let velocity = [dx * roll(pool, 0.5, 2.0) + roll(pool, -1.0, 1.0), roll(pool, 0.3, 1.2), dz * roll(pool, 0.5, 2.0) + roll(pool, -1.0, 1.0)];
        let size = roll(pool, 1.5, 3.0) * scale;
        dust(pool, at, velocity, size, 0.45);
    }
    // The crown shudders: a first rain of leaves.
    for _ in 0..((18.0 + crown * 5.0 + force * 20.0).min(60.0) * budget).round() as usize {
        let at = moved(foot, [roll(pool, -crown, crown) * 0.5, height * 0.8 + roll(pool, -1.5, 1.5), roll(pool, -crown, crown) * 0.5]);
        let velocity = [roll(pool, -1.5, 1.5) + dx * force * 3.0, roll(pool, -0.5, 1.5), roll(pool, -1.5, 1.5) + dz * force * 3.0];
        leaf(pool, at, velocity, foot[1]);
    }
}

/// The crown hits the ground at `crown`: dust rolls out along the ground, chips jump, and the
/// leaves along the last stretch of the trunk are thrown up and come down round it.
fn land(pool: &mut Pool, crown: [f64; 3], along: [f32; 2], height: f32, width: f32, force: f32) {
    let (budget, scale) = (room(pool.alive()), scale(height, force));
    let ground = moved(crown, [0.0, 0.3, 0.0]);
    let puffs = ((10.0 + scale * 4.0) * budget).round() as usize;
    for i in 0..puffs {
        let angle = i as f32 / puffs as f32 * TAU + roll(pool, -0.2, 0.2);
        let speed = roll(pool, 2.0, 5.0) * scale;
        let velocity = [angle.cos() * speed, roll(pool, 0.2, 0.8), angle.sin() * speed];
        let size = roll(pool, 1.5, 3.2) * scale;
        dust(pool, ground, velocity, size, 0.5);
    }
    for _ in 0..(14.0 * budget).round() as usize {
        let velocity = [roll(pool, -4.0, 4.0), roll(pool, 2.0, 6.0), roll(pool, -4.0, 4.0)];
        let size = roll(pool, 0.08, 0.16) * scale;
        chip(pool, ground, velocity, size, crown[1]);
    }
    let [dx, dz] = along;
    for _ in 0..((30.0 + width * 8.0 + force * 20.0).min(80.0) * budget).round() as usize {
        let back = height * 0.85 - roll(pool, 0.55, 0.98) * height;
        let at = moved(crown, [-dx * back, roll(pool, 0.3, 1.6), -dz * back]);
        let velocity = [roll(pool, -2.5, 2.5), roll(pool, 2.0, 6.0), roll(pool, -2.5, 2.5)];
        leaf(pool, at, velocity, crown[1]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree() -> Tree {
        Tree { position: [10.0, 2.0, -5.0], turn_cos: 1.0, crown: 3.0, height: 16.0, ..Tree::default() }
    }

    /// The angle a tree's lean turns it by, radians.
    fn angle(tree: &Tree) -> f32 {
        let along = tree.lean.iter().map(|v| v * v).sum::<f32>().sqrt();
        2.0 * along.asin()
    }

    #[test]
    fn a_softly_pushed_tree_gives_then_comes_down_slowly_and_lies_where_it_stood() {
        let (mut fall, noise) = Fall::new((0, 0), 7, 1, tree(), 0.0, 0.0);
        assert_eq!(noise.phase, Phase::Hit);
        let (mut pool, mut heard) = (Pool::default(), Vec::new());
        fall.advance(0.15, &mut pool, &mut heard);
        assert!(heard.is_empty(), "it gives before it cracks");
        assert!(angle(&fall.drawn()) < GIVE_ANGLE + 1e-4);
        let mut seconds = 0.15;
        while !fall.done() && seconds < 5.0 {
            fall.advance(1.0 / 90.0, &mut pool, &mut heard);
            seconds += 1.0 / 90.0;
        }
        assert!(fall.done(), "down within five seconds");
        assert!(seconds > 1.0, "a 16 m tree pushed softly takes over a second, took {seconds}");
        assert_eq!(heard.iter().map(|noise| noise.phase).collect::<Vec<_>>(), [Phase::Crack, Phase::Thud]);
        let lying = fall.drawn();
        assert!((angle(&lying) - LANDED).abs() < 1e-3);
        assert_eq!(lying.position, tree().position, "a tree pushed over stays at its foot");
    }

    #[test]
    fn a_log_sinks_from_where_it_lay_until_all_of_it_is_under() {
        let mut fall = Fall::sinking((0, 0), 7, 1, tree(), 0.0, 2.0);
        let (mut pool, mut heard) = (Pool::default(), Vec::new());
        let lay = fall.drawn();
        assert_eq!(lay.position, [10.0, 2.0, -7.0], "thrown 2 m toward -z");
        assert!((angle(&lay) - LANDED).abs() < 1e-3 && !fall.done());
        fall.advance(TREE_SINK_SECONDS + 0.01, &mut pool, &mut heard);
        assert!(fall.done() && heard.is_empty());
        assert!(fall.drawn().position[1] < lay.position[1] - tree().crown);
    }

    #[test]
    fn a_tree_falls_the_way_it_was_felled() {
        // Felled toward -x: a quarter turn of yaw.
        let (mut fall, _) = Fall::new((0, 0), 7, 1, tree(), FRAC_PI_2, 0.3);
        let (mut pool, mut heard) = (Pool::default(), Vec::new());
        while !fall.done() {
            fall.advance(1.0 / 90.0, &mut pool, &mut heard);
        }
        let lying = fall.drawn();
        let w = (1.0 - lying.lean.iter().map(|v| v * v).sum::<f32>()).sqrt();
        // The tree's top, straight up before, spun by the lean's quaternion.
        let [x, y, z] = lying.lean;
        let top = [2.0 * (x * y - w * z), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z + w * x)];
        assert!(top[0] < -0.9 && top[1].abs() < 0.2 && top[2].abs() < 0.05, "{top:?}");
    }

    #[test]
    fn a_tree_hit_hard_snaps_and_is_thrown_along_its_fall() {
        let (mut fall, _) = Fall::new((0, 0), 7, 1, tree(), 0.0, 1.0);
        let (mut pool, mut heard) = (Pool::default(), Vec::new());
        let mut highest: f32 = 0.0;
        while !fall.done() {
            fall.advance(1.0 / 90.0, &mut pool, &mut heard);
            highest = highest.max(fall.drawn().position[1] - tree().position[1]);
        }
        assert!(fall.thrown() > 1.0, "thrown {} m", fall.thrown());
        assert!(highest > 0.0, "it leaves the ground");
        let lying = fall.drawn();
        assert!((lying.position[2] - (tree().position[2] - fall.thrown())).abs() < 1e-3, "it lies thrown toward -z");
        assert!((lying.position[1] - tree().position[1]).abs() < 1e-3, "and on the ground");
    }
}
