//! What a blast, a gun's muzzle, a round that lands, a rocket's motor and a vehicle's tyres throw
//! out, as particles: the browser's `explosion.ts`, `gunfire.ts`, `trails.ts` and `tyres.ts`, with fewer and cheaper layers. The
//! headset pays for every pixel of smoke laid over another, so a layer has about two thirds of the
//! browser's particles, and a crowded pool thins what is added to it. What both clients draw alike (a
//! blast's layers and lights, a gun's flash and its light, the ground's colours, halos and splashes) is
//! read from `looks`; how each lays it out in particles is its own.

use crate::lamps::Lamp;
use crate::particles::{Particle, Pool, Shape};
use looks::blasts::{AFTERGLOW, BlastLight, FLASH, Fire, STRUCK_HIGH, VARY, facing};
use looks::effects::{BARE, BLOOD, BLOOD_THIN, DUST, HALO, HAZE_SHARE, MIST, SNOW_THROWN, SPLASH_DROPS, SPLASH_RANGE, SPRAY, STRUCK, Soil, WATER_THROWN, WRECK_HAZE, WRECK_THROWN, blend, soil_of};
use looks::footfall::STEP_DUST;
use looks::muzzles::Muzzle;
use looks::tracers::Ribbon;
use looks::tyres::{CLODS, STONES};
use worldmesh::ground::surface::SURFACE_ASPHALT;
use std::f32::consts::TAU;

pub use looks::blasts::Blast;
pub use looks::effects::EARTH;

/// What a blast goes off on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Under {
    /// The ground: what it throws up, which way it faces (a unit vector), and whether snow lies on it.
    Ground { soil: Soil, normal: [f32; 3], snow: bool },
    Water,
    /// Something standing over the ground: a wall, a roof, a hull.
    Struck,
}

impl Under {
    /// Bare, level earth.
    pub const EARTH: Self = Self::Ground { soil: BARE, normal: [0.0, 1.0, 0.0], snow: false };

    /// What a blast at `at` goes off on, where the ground is `surface` (`SURFACE_*`, if known) in a
    /// world of `winter` or not, and `ground` high at x and z, metres, if known.
    pub fn of(at: [f64; 3], surface: Option<u8>, winter: bool, ground: impl Fn(f64, f64) -> Option<f64>) -> Self {
        let Some(soil) = soil_of(surface) else { return Self::Water };
        let level = ground(at[0], at[2]).unwrap_or(at[1]);
        if at[1] - level > f64::from(STRUCK_HIGH) {
            return Self::Struck;
        }
        // Over a couple of metres, as the browser's `normalAt`, so that no single stone tips a blast.
        let height = |x: f64, z: f64| ground(at[0] + x, at[2] + z).unwrap_or(level);
        let slope = [height(-SLOPE, 0.0) - height(SLOPE, 0.0), SLOPE * 2.0, height(0.0, -SLOPE) - height(0.0, SLOPE)].map(|c| c as f32);
        Self::Ground { soil, normal: unit(slope), snow: winter && surface != Some(SURFACE_ASPHALT) }
    }
}

/// How far to each side of a blast the ground is read for its slope, metres.
const SLOPE: f64 = 1.5;

fn unit(v: [f32; 3]) -> [f32; 3] {
    let length = v.iter().map(|c| c * c).sum::<f32>().sqrt().max(1e-6);
    v.map(|c| c / length)
}

/// The share of what is asked for that is added to a pool holding `alive` particles: the Quest's
/// `looks::effects::CROWD`, which thins later than the browser's.
pub fn room(alive: usize) -> f32 {
    looks::effects::room(looks::effects::CROWD.quest, alive)
}

/// `position` moved by `by`, metres.
fn moved(position: [f64; 3], by: [f32; 3]) -> [f64; 3] {
    std::array::from_fn(|k| position[k] + f64::from(by[k]))
}

/// The glow round a light `size` metres across at `at`, of that `colour` and `glow`, gone in
/// `life` seconds (`looks::effects::HALO`).
pub fn halo(pool: &mut Pool, at: [f64; 3], size: f32, life: f32, colour: u32, glow: f32) {
    let across = (size * HALO.spread).min(size + HALO.reach * 2.0);
    let born = Particle { position: at, life: life * HALO.linger, size: [across * 0.8, across], colour, colour_end: colour, glow: glow * HALO.strength, added: true, shape: Shape::Glare, ..Particle::PLAIN };
    pool.spawn(&born);
}

/// A blast's light `light` at `at`, the blast `radius` metres with `profile`'s layers.
fn blast_light(pool: &mut Pool, at: [f64; 3], radius: f32, profile: &Blast, light: &BlastLight) {
    let lit = light.of(radius, profile);
    pool.flash(Lamp::browser(moved(at, [0.0, lit.rise, 0.0]), lit.colour, lit.strength, lit.reach), lit.life);
}

/// The most fire a blast's roll can give it, as a weight, as the browser's `MOST_FIRE`: what the widest of
/// them may cover of the eyes' view.
const MOST_FIRE: f32 = 1.5;

/// One blast, as each of its layers is told of it (the browser's `Blast` in `explosion.ts`).
struct Burst {
    at: [f64; 3],
    radius: f32,
    profile: Blast,
    /// The share of its particles a crowded pool takes (`room`).
    budget: f32,
    /// The root of its radius against 5 m: how much faster what it throws goes, and how much longer it takes.
    root: f32,
    /// Which way it goes (`facing`), and two ways across what it went off on.
    way: [f32; 3],
    across: [[f32; 3]; 2],
    /// The way its shell flew over the ground; nothing off a wall, which throws all of it back.
    lean: [f32; 2],
    soil: Soil,
    /// The colour of what it throws up, and whether snow goes up with it.
    earth: u32,
    snow: bool,
    /// What was rolled for this one alone (`VARY`), and the way it is thrown further than another.
    fire: f32,
    height: f32,
    spread: f32,
    tint: f32,
    side: [f32; 3],
}

impl Burst {
    /// `n` of something the profile has `weight` of, thinned in a crowded pool: one at the least.
    fn count(&self, n: f32, weight: f32) -> usize {
        ((n * weight * self.budget).round() as usize).max(1)
    }

    /// A way out of it: `out` of the way across what it went off on, at `heading` round it, and `up`
    /// of the way it goes.
    fn thrown(&self, heading: f32, out: f32, up: f32) -> [f32; 3] {
        let [u, v] = self.across;
        std::array::from_fn(|k| (u[k] * heading.cos() + v[k] * heading.sin()) * out + self.way[k] * up)
    }

    /// `radius` metres of the way it goes, and of the way it is thrown further, from where it is.
    fn along(&self, way: f32, side: f32) -> [f64; 3] {
        moved(self.at, std::array::from_fn(|k| (self.way[k] * way + self.side[k] * side) * self.radius))
    }
}

/// `colour` made `by` times as bright.
fn shade(colour: u32, by: f32) -> u32 {
    let channel = |shift: u32| (((colour >> shift) & 255) as f32 * by).round().min(255.0) as u32;
    channel(16) << 16 | channel(8) << 8 | channel(0)
}

/// Two unit vectors square to `n` and to each other.
fn square_to(n: [f32; 3]) -> [[f32; 3]; 2] {
    let cross = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let u = unit(cross(if n[1].abs() > 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] }, n));
    [u, cross(n, u)]
}

/// A blast of `radius` metres at `at`, on what is `under` it, whose shell flew `lean` over the ground
/// (x, z, as long as the share of its flight that lay along it): a fireball, for some a jet of fire
/// through it, sparks and embers on arcs, a fan of earth in fingers, a skirt of dust along the ground
/// (spray on water), clods, smoke that climbs after the fire is gone, and dust that hangs low after
/// that. How much of each and in what shape is its `profile`'s, and how far it differs from the last
/// of its kind is rolled here once for all of it.
pub fn blast(pool: &mut Pool, at: [f64; 3], radius: f32, profile: &Blast, under: Under, lean: [f32; 2]) {
    // Its flash, and the fire burning on after it.
    blast_light(pool, at, radius, profile, &FLASH);
    blast_light(pool, at, radius, profile, &AFTERGLOW);

    let (soil, normal, snow) = match under {
        Under::Ground { soil, normal, snow } => (soil, Some(normal), snow && !profile.wreck),
        Under::Water => (BARE, Some([0.0, 1.0, 0.0]), false),
        Under::Struck => (STRUCK, None, false),
    };
    let way = facing(normal, lean);
    let mut roll = |[low, high]: [f32; 2]| pool.roll(low, high);
    let mut b = Burst {
        at,
        radius,
        profile: *profile,
        budget: 0.0,
        root: Blast::slowed(radius),
        way,
        across: square_to(normal.unwrap_or(way)),
        lean: if normal.is_some() { lean } else { [0.0; 2] },
        soil,
        // Soot and metal from a wreck, spray off water, or the ground's own earth.
        earth: if profile.wreck { WRECK_THROWN } else if under == Under::Water { WATER_THROWN } else { soil.colour },
        snow,
        fire: roll(VARY.fire),
        height: roll(VARY.height),
        spread: roll(VARY.spread),
        tint: roll(VARY.tint),
        side: [0.0; 3],
    };
    let (heading, aside) = (roll([0.0, TAU]), roll(VARY.lopsided));
    b.side = b.thrown(heading, aside, 0.0);
    b.budget = room(pool.alive());

    fireball(pool, &b);
    if profile.jet > 0.0 {
        jet(pool, &b);
    }
    sparks(pool, &b);
    if profile.fingers > 0.0 {
        fan(pool, &b);
    }
    let water = under == Under::Water;
    skirt(pool, &b, water);
    clods(pool, &b);
    // Not after a rapid-fire gun's rounds, nor on water.
    if profile.ring && !water {
        haze(pool, &b);
    }
    column(pool, &b);
}

/// The fireball: fat billows that swell fast and cool from yellow-white, with a white-hot heart and a
/// glow round it for as long as it burns. High explosive's is flung out and gone in a wink, a ball of
/// gas floats up to a dark ember red, and fuel's rolls up slowly, orange, and goes out in black smoke.
fn fireball(pool: &mut Pool, b: &Burst) {
    let (radius, burn) = (b.radius, b.profile.burn * b.root);
    // How long a billow burns, against its fire's whole time; how fast it is flung out and climbs, m/s
    // a metre of the radius; what stops it; and what it cools to.
    let (lasts, out, climb, drag, cold) = match b.profile.kind {
        Fire::Burst => ([0.2, 0.36], 3.2, [0.6, 2.2], 4.5, blend(b.profile.smoke_colour[0], 0x5a1a05, 0.4)),
        Fire::Ball => ([0.27, 0.48], 1.2, [0.3, 1.0], 2.5, 0x5a1a05),
        Fire::Fuel => ([0.34, 0.62], 0.8, [0.5, 1.3], 1.6, 0x2a0c04),
    };
    halo(pool, b.along(0.3, 0.0), radius * 1.2, 0.3 * burn, 0xff8a2a, 5.0 * (b.profile.fire * b.fire).min(1.5));
    for i in 0..b.count(9.0, (b.profile.fire * b.fire).min(MOST_FIRE)) {
        let heading = pool.roll(0.0, TAU);
        let far = pool.roll(0.0, 0.5) * b.spread;
        // Those furthest out climb the least, so that it stands as a dome.
        let [x, y, z] = b.thrown(heading, far * out, pool.roll(climb[0], climb[1]) * (1.0 - far));
        let born = Particle {
            position: b.along(pool.roll(0.05, 0.2), far * 0.5),
            velocity: [(x + b.lean[0] * 0.4 + b.side[0] * 0.4) * radius, (y + b.side[1] * 0.4) * radius, (z + b.lean[1] * 0.4 + b.side[2] * 0.4) * radius],
            life: burn * pool.roll(lasts[0], lasts[1]),
            size: [radius * 0.3, radius * pool.roll(0.85, 1.4)],
            colour: [0xffeaa0, 0xffb347, 0xff8a2a][i % 3],
            colour_end: cold,
            glow: 1.7,
            shape: Shape::Puff,
            spin: pool.roll(-2.0, 2.0),
            alpha: 0.95,
            gravity: -3.0,
            drag,
            ..Particle::PLAIN
        };
        pool.spawn(&born);
    }
    let core = if b.profile.kind == Fire::Ball { 0.8 } else { 0.55 };
    for i in 0..b.count(4.0, b.profile.fire) {
        let heading = pool.roll(0.0, TAU);
        let [x, y, z] = b.thrown(heading, pool.roll(0.0, 0.8), pool.roll(0.1, 0.6));
        let born = Particle {
            position: b.at,
            velocity: [x * radius, y * radius, z * radius],
            life: pool.roll(0.12, 0.28) * b.root,
            size: [radius * core * 0.6, radius * core],
            colour: [0xfff6d8, 0xffd27a][i % 2],
            colour_end: 0xff9a30,
            glow: 8.0,
            added: true,
            alpha: 0.9,
            drag: 3.0,
            ..Particle::PLAIN
        };
        pool.spawn(&born);
    }
}

/// A jet of white-hot fire out of a blast the way it goes, with grains of it flying on ahead.
fn jet(pool: &mut Pool, b: &Burst) {
    let reach = b.profile.jet * b.radius * pool.roll(0.8, 1.2);
    // The air stops it within a fifth of a second or so, so it goes as far as its speed over its drag.
    let drag = 7.0;
    let billows = b.count(5.0, 1.0);
    for i in 0..billows {
        let share = (i + 1) as f32 / billows as f32;
        let speed = reach * share * drag;
        let born = Particle {
            position: b.at,
            velocity: b.thrown(pool.roll(0.0, TAU), 0.12 * (1.2 - share), 1.0).map(|c| c * speed),
            life: pool.roll(0.22, 0.42) * b.root,
            size: [b.radius * 0.12, b.radius * (0.45 - 0.22 * share)],
            colour: 0xfff2d0,
            colour_end: 0xff7a1e,
            glow: 7.0,
            added: true,
            stretch: 0.03,
            alpha: 0.9,
            drag,
            ..Particle::PLAIN
        };
        pool.spawn(&born);
    }
    for _ in 0..b.count(10.0, 1.0) {
        let speed = pool.roll(18.0, 55.0) * b.root;
        let born = Particle {
            position: b.at,
            velocity: b.thrown(pool.roll(0.0, TAU), pool.roll(0.0, 0.4), 1.0).map(|c| c * speed),
            life: pool.roll(0.2, 0.7),
            size: [0.06, 0.03],
            colour: 0xfff0c0,
            colour_end: 0xff6a1a,
            glow: 7.0,
            added: true,
            stretch: 0.03,
            gravity: 9.8,
            drag: 1.6,
            ..Particle::PLAIN
        };
        pool.spawn(&born);
    }
}

/// Sparks, hot and falling in arcs, a third of which bounce off the ground and skitter, and a few
/// embers that drift up on the hot air.
fn sparks(pool: &mut Pool, b: &Burst) {
    for i in 0..b.count(22.0, b.profile.sparks * b.soil.sparks) {
        let (speed, lift) = (pool.roll(6.0, 22.0) * b.root, pool.roll(0.2, 1.0));
        let [x, y, z] = b.thrown(pool.roll(0.0, TAU), 1.0 - lift * 0.5, lift);
        let born = Particle {
            position: b.at,
            // Carried on the way the shell was going, so most of them shower ahead of it.
            velocity: [(x + b.lean[0] * 0.9) * speed, y * speed, (z + b.lean[1] * 0.9) * speed],
            life: pool.roll(0.4, 1.3),
            size: [pool.roll(0.07, 0.13), 0.02],
            colour: [0xffffff, 0xffe08a, 0xffa23a, 0xff6a1a][i % 4],
            colour_end: 0xff3a05,
            glow: 6.0,
            added: true,
            stretch: 0.045,
            gravity: 9.8,
            drag: 0.5,
            floor: (i % 3 == 0).then_some(b.at[1]),
            ..Particle::PLAIN
        };
        pool.spawn(&born);
    }
    for _ in 0..b.count(4.0, b.profile.fire) {
        let born = Particle {
            position: moved(b.at, [pool.roll(-1.0, 1.0), pool.roll(0.0, 1.0), pool.roll(-1.0, 1.0)]),
            velocity: [pool.roll(-2.0, 2.0), pool.roll(2.0, 6.0) * b.radius / 5.0, pool.roll(-2.0, 2.0)],
            life: pool.roll(1.2, 2.4) * b.root,
            size: [0.12, 0.03],
            colour: 0xffb04a,
            colour_end: 0xff2a00,
            glow: 4.0,
            added: true,
            alpha: 0.9,
            gravity: -0.6,
            drag: 1.0,
            turbulence: 0.6,
            ..Particle::PLAIN
        };
        pool.spawn(&born);
    }
}

/// What pulls the fan's earth down, m/s², as the browser's `FAN_FALL`: more than its weight, so that it
/// is thrown up hard and is soon down again.
const FAN_FALL: f32 = 13.0;
/// The places along a finger its puffs are thrown to, as shares of its height.
const FINGER: [f32; 2] = [0.5, 0.92];

/// The fan of earth: fingers of it thrown up the way the blast goes, each a couple of puffs along one
/// line, drawn out along their way while they are fast. They slow, thin away as they stand, and what is
/// left of them falls back.
fn fan(pool: &mut Pool, b: &Burst) {
    let [reach, open] = b.profile.fan;
    let fingers = b.count(b.profile.fingers * 0.67, b.soil.clods * pool.roll(0.8, 1.2));
    let turn = pool.roll(0.0, TAU);
    for i in 0..fingers {
        let heading = turn + (i as f32 + pool.roll(-0.4, 0.4)) / fingers as f32 * TAU;
        // Anywhere from the middle of the fan to its rim, more of them near the rim.
        let tilt = (open * b.spread * pool.roll(0.0, 1.0).sqrt() * 1.5).min(1.35);
        let way = b.thrown(heading, tilt.sin(), tilt.cos());
        let sided: f32 = (0..3).map(|k| way[k] * b.side[k]).sum();
        let height = (reach * b.radius * b.height * pool.roll(0.6, 1.15) * (1.0 + 0.8 * sided)).max(0.5);
        let speed = (2.0 * FAN_FALL * height).sqrt() * 1.25;
        let colour = if b.snow && i % 3 > 0 { SNOW_THROWN.colour } else { shade(b.earth, pool.roll(0.65, 1.1)) };
        for share in FINGER {
            let wide = b.radius * (0.55 - 0.27 * share) * pool.roll(0.85, 1.2);
            let born = Particle {
                position: b.at,
                velocity: way.map(|c| c * speed * share),
                life: 1.5 * speed * share / FAN_FALL * pool.roll(0.85, 1.2) + 0.4,
                size: [wide * 0.35, wide],
                colour,
                colour_end: blend(colour, DUST, 0.35),
                shape: Shape::Puff,
                stretch: 0.2,
                gravity: FAN_FALL,
                drag: 0.35,
                ..Particle::PLAIN
            };
            pool.spawn(&born);
        }
    }
}

/// The skirt: low billows thrown out across what the blast went off on. Without a ring they go out at
/// random headings, slower and unevenly, so rounds landing one after another never draw the same shape.
fn skirt(pool: &mut Pool, b: &Burst, water: bool) {
    let dust = b.soil.dust;
    let count = b.count(8.0, b.profile.dirt * dust.min(1.2));
    let ring = b.profile.ring;
    for i in 0..count {
        let heading = if ring { i as f32 / count as f32 * TAU + pool.roll(-0.2, 0.2) } else { pool.roll(0.0, TAU) };
        let [x, y, z] = b.thrown(heading, 1.0, 0.0);
        // It is pushed out furthest ahead of the shell and hardly at all behind it.
        let ahead = x * b.lean[0] + z * b.lean[1] + (x * b.side[0] + y * b.side[1] + z * b.side[2]) * 0.8;
        let speed = if ring { pool.roll(1.1, 2.1) * b.radius } else { pool.roll(1.0, 6.0) * b.root } * (1.0 + 0.9 * ahead).max(0.1);
        let colour = if b.profile.wreck {
            0x4a4540
        } else if water {
            0xffffff
        } else if b.snow && i % 2 > 0 {
            SNOW_THROWN.colour
        } else {
            b.earth
        };
        let born = Particle {
            position: moved(b.at, [0.0, 0.3, 0.0]),
            velocity: [x * speed, y * speed + pool.roll(0.2, 1.2), z * speed],
            life: pool.roll(1.2, 2.2) * b.root,
            size: [b.radius * 0.2, b.radius * pool.roll(0.45, 0.75) * dust.sqrt()],
            colour,
            colour_end: colour,
            shape: Shape::Puff,
            spin: pool.roll(-0.8, 0.8),
            alpha: (0.5 * dust).min(0.8),
            drag: 1.8,
            gravity: -0.15,
            ..Particle::PLAIN
        };
        pool.spawn(&born);
    }
}

/// Clods (or a wreck's bits) thrown up and landing: small, hard, bouncing.
fn clods(pool: &mut Pool, b: &Burst) {
    let low = b.lean[0].hypot(b.lean[1]);
    for i in 0..b.count(10.0, b.profile.dirt * b.soil.clods) {
        // A shell from above throws them high; one skimming in sprays them low and far ahead.
        let [x, y, z] = b.thrown(pool.roll(0.0, TAU), pool.roll(1.0, 7.0) * b.root, pool.roll(5.0, 14.0) * b.root * (1.0 - 0.45 * low));
        let on = pool.roll(4.0, 12.0) * b.root;
        let colour = if i % 3 == 0 && !b.profile.wreck { shade(b.earth, 0.65) } else { b.earth };
        let born = Particle {
            position: b.at,
            velocity: [x + b.lean[0] * on, y, z + b.lean[1] * on],
            life: pool.roll(1.5, 3.0),
            size: [pool.roll(0.12, 0.28), 0.1],
            colour,
            colour_end: colour,
            hold: true,
            gravity: 9.8,
            floor: Some(b.at[1]),
            ..Particle::PLAIN
        };
        pool.spawn(&born);
    }
}

/// The dust that hangs when the rest is gone: wide, faint and low, drifting off on the wind, the
/// ground's colour paled by the light it scatters.
fn haze(pool: &mut Pool, b: &Burst) {
    let colour = if b.profile.wreck {
        WRECK_HAZE
    } else if b.snow {
        SNOW_THROWN.colour
    } else {
        blend(b.earth, DUST, HAZE_SHARE)
    };
    for _ in 0..b.count(1.3, b.profile.dirt * b.soil.dust.min(1.2)) {
        let born = Particle {
            position: moved(b.at, [pool.roll(-0.5, 0.5) * b.radius, b.radius * pool.roll(0.15, 0.3), pool.roll(-0.5, 0.5) * b.radius]),
            velocity: [pool.roll(-0.5, 0.5), pool.roll(0.1, 0.35), pool.roll(-0.5, 0.5)],
            life: pool.roll(5.0, 8.0),
            size: [b.radius * 1.1, b.radius * pool.roll(1.6, 2.2)],
            colour,
            colour_end: colour,
            shape: Shape::Puff,
            spin: pool.roll(-0.15, 0.15),
            alpha: (0.3 * b.soil.dust).min(0.5),
            hold: true,
            wind: 1.0,
            drag: 0.6,
            gravity: -0.04,
            ..Particle::PLAIN
        };
        pool.spawn(&born);
    }
}

/// The smoke: climbing out of the fireball one cloud over another, the widest at the top, and standing
/// well after the flash has gone.
fn column(pool: &mut Pool, b: &Burst) {
    let (radius, drag) = (b.radius, 0.45);
    let count = b.count(4.5, b.profile.smoke);
    let [near, far] = b.profile.smoke_colour;
    for i in 0..count {
        // How far up the column this cloud ends: spread evenly, so a tall one has no gap in it.
        let share = (i as f32 + pool.roll(0.6, 1.0)) / count as f32;
        let climb = b.profile.column * b.height * radius * share;
        // It leaves the way the blast goes and leans on that way as it climbs.
        let on = climb * 0.35;
        let level = |k: usize| (b.way[k] * on + b.side[k] * radius * 0.3) * drag;
        let born = Particle {
            position: moved(b.at, [b.way[0] * radius * 0.4 + pool.roll(-0.2, 0.2) * radius, radius * pool.roll(0.1, 0.4), b.way[2] * radius * 0.4 + pool.roll(-0.2, 0.2) * radius]),
            velocity: [level(0) + pool.roll(-0.8, 0.8), climb * drag * 1.1, level(2) + pool.roll(-0.8, 0.8)],
            life: pool.roll(2.5, 4.0) * b.root * (0.85 + 0.3 * share),
            size: [radius * 0.4, radius * (0.9 + 0.5 * share) * pool.roll(0.85, 1.15)],
            colour: shade(near, b.tint * if i % 2 > 0 { 0.88 } else { 1.08 }),
            colour_end: shade(far, 0.5 + 0.5 * b.tint),
            shape: Shape::Puff,
            spin: pool.roll(-0.6, 0.6),
            turbulence: 1.0,
            wind: 1.0,
            alpha: 0.6,
            hold: true,
            gravity: -0.5,
            drag,
            ..Particle::PLAIN
        };
        pool.spawn(&born);
    }
}

/// A gun that goes off as `gun` fires: its flash's light, and at its muzzle `at`, pointing `along`
/// (a unit vector), a flash, a few sparks out of it and a wisp of smoke, as big and as far out as
/// its flash is against a rifle's, the smoke lasting a little longer. A gun of light (a walker's
/// beam, a blaster) throws its light and a glow of its colour, no more.
pub fn muzzle(pool: &mut Pool, at: [f64; 3], along: [f32; 3], gun: &Muzzle) {
    let size = gun.size();
    let ahead = |by: f32| moved(at, along.map(|c| c * by * size));
    let light = gun.light;
    pool.flash(Lamp::browser(ahead(0.15), light.colour, light.strength, light.reach), light.life);
    if gun.of_light() {
        halo(pool, ahead(0.15), 0.3 * size, 0.06, light.colour, 5.0);
        return;
    }
    let born = Particle { position: ahead(0.1), velocity: along.map(|c| c * 4.0 * size), life: 0.06, size: [0.16 * size, 0.34 * size], colour: 0xfff0c0, colour_end: 0xffa040, glow: 7.0, added: true, spin: 0.0, ..Particle::PLAIN };
    pool.spawn(&born);
    let born = Particle { position: ahead(0.3), velocity: along.map(|c| c * 9.0 * size), life: 0.05, size: [0.1 * size, 0.2 * size], colour: 0xffd27a, colour_end: 0xff8a2a, glow: 5.0, added: true, stretch: 0.03, ..Particle::PLAIN };
    pool.spawn(&born);
    halo(pool, ahead(0.15), 0.3 * size, 0.06, 0xffb060, 5.0);
    for _ in 0..3 {
        let speed = pool.roll(8.0, 20.0) * size.sqrt();
        let spray: [f32; 3] = std::array::from_fn(|k| along[k] * speed + pool.roll(-3.0, 3.0));
        let born = Particle { position: ahead(0.1), velocity: spray, life: pool.roll(0.08, 0.2), size: [0.03, 0.01], colour: 0xffe08a, colour_end: 0xff6a1a, glow: 5.0, added: true, stretch: 0.02, gravity: 9.8, drag: 3.0, ..Particle::PLAIN };
        pool.spawn(&born);
    }
    let born = Particle {
        position: ahead(0.2),
        velocity: along.map(|c| c * 1.5 * size.sqrt()),
        life: pool.roll(0.5, 0.9) * size.sqrt(),
        size: [0.06 * size, 0.3 * size],
        colour: 0xb8b8b8,
        colour_end: 0x9a9a9a,
        alpha: 0.25,
        shape: Shape::Puff,
        spin: pool.roll(-1.0, 1.0),
        gravity: -0.5,
        drag: 3.0,
        turbulence: 0.2,
        wind: 1.0,
        ..Particle::PLAIN
    };
    pool.spawn(&born);
}

/// Someone is struck at `at`, the harm going `along` (a unit vector) and costing them `amount` of
/// their health, 0 to 1 and more: drops of blood thrown on past them that fall and lie on `floor`,
/// the height of the ground under them, and a thin red mist where they were struck.
pub fn blood(pool: &mut Pool, at: [f64; 3], along: [f32; 3], amount: f32, floor: f64) {
    let budget = room(pool.alive());
    let amount = amount.clamp(0.15, 1.5);
    for _ in 0..((6.0 + 14.0 * amount) * budget).round() as usize {
        // Most of it goes on the way the round was going, some of it anywhere.
        let (heading, lift, speed) = (pool.roll(0.0, TAU), pool.roll(-0.3, 1.0), pool.roll(1.0, 3.5 + 2.5 * amount));
        let spread = pool.roll(0.2, 0.9);
        let born = Particle {
            position: at,
            velocity: [(along[0] + heading.cos() * spread) * speed, (along[1] + lift) * speed * 0.7 + 0.8, (along[2] + heading.sin() * spread) * speed],
            life: pool.roll(0.7, 1.6),
            size: [pool.roll(0.025, 0.06), 0.03],
            colour: BLOOD,
            colour_end: BLOOD_THIN,
            alpha: 1.0,
            hold: true,
            gravity: 9.8,
            floor: Some(floor),
            stretch: 0.012,
            ..Particle::PLAIN
        };
        pool.spawn(&born);
    }
    for _ in 0..(3.0 * budget).round() as usize {
        let heading = pool.roll(0.0, TAU);
        let born = Particle {
            position: at,
            velocity: [along[0] * 1.2 + heading.cos() * 0.4, pool.roll(0.1, 0.6), along[2] * 1.2 + heading.sin() * 0.4],
            life: pool.roll(0.35, 0.7),
            size: [0.1, pool.roll(0.3, 0.5) * amount.max(0.5)],
            colour: BLOOD,
            colour_end: BLOOD_THIN,
            alpha: 0.45,
            shape: Shape::Puff,
            spin: pool.roll(-1.0, 1.0),
            drag: 2.5,
            turbulence: 0.2,
            wind: 1.0,
            ..Particle::PLAIN
        };
        pool.spawn(&born);
    }
}

/// A wound at `at` bleeds a moment more: `drops` drops, flung out at up to `force` m/s, that fall
/// and lie on `floor`, the height of the ground under it. No mist: that is for the moment of the hit.
pub fn drip(pool: &mut Pool, at: [f64; 3], drops: usize, force: f32, floor: f64) {
    let budget = room(pool.alive());
    for _ in 0..(drops as f32 * budget).round() as usize {
        let (heading, speed) = (pool.roll(0.0, TAU), pool.roll(0.1, force.max(0.1)));
        let born = Particle {
            position: at,
            velocity: [heading.cos() * speed, pool.roll(-0.2, 0.4) * speed, heading.sin() * speed],
            life: pool.roll(0.6, 1.2),
            size: [pool.roll(0.02, 0.045), 0.025],
            colour: BLOOD,
            colour_end: BLOOD_THIN,
            alpha: 1.0,
            hold: true,
            gravity: 9.8,
            floor: Some(floor),
            stretch: 0.012,
            ..Particle::PLAIN
        };
        pool.spawn(&born);
    }
}

/// A round lands in soft ground at `at`, earth of the colour `earth`: clods thrown up to fall back
/// on it, and a low puff of its dust. No spark: nothing there is hard enough.
pub fn strike_dirt(pool: &mut Pool, at: [f64; 3], earth: u32) {
    let budget = room(pool.alive());
    for _ in 0..(5.0 * budget).round() as usize {
        let (heading, speed) = (pool.roll(0.0, TAU), pool.roll(1.5, 4.5));
        let born = Particle {
            position: at,
            velocity: [heading.cos() * speed * 0.45, speed, heading.sin() * speed * 0.45],
            life: pool.roll(0.5, 1.0),
            size: [pool.roll(0.03, 0.07), 0.04],
            colour: earth,
            colour_end: earth,
            alpha: 1.0,
            hold: true,
            gravity: 9.8,
            floor: Some(at[1]),
            ..Particle::PLAIN
        };
        pool.spawn(&born);
    }
    for _ in 0..(3.0 * budget).round() as usize {
        let heading = pool.roll(0.0, TAU);
        let born = Particle {
            position: at,
            velocity: [heading.cos() * pool.roll(0.2, 0.8), pool.roll(0.5, 1.6), heading.sin() * pool.roll(0.2, 0.8)],
            life: pool.roll(0.7, 1.4),
            size: [0.1, pool.roll(0.4, 0.7)],
            colour: earth,
            colour_end: 0x9a8a70,
            alpha: 0.45,
            shape: Shape::Puff,
            spin: pool.roll(-0.5, 0.5),
            gravity: -0.1,
            drag: 1.6,
            turbulence: 0.3,
            wind: 1.0,
            ..Particle::PLAIN
        };
        pool.spawn(&born);
    }
}

/// A round lands on something hard at `at` (a wall, a road, a hull): a spark or two where it
/// struck, chips thrown off, and a puff of dust.
pub fn strike(pool: &mut Pool, at: [f64; 3]) {
    let budget = room(pool.alive());
    let born = Particle { position: at, life: 0.08, size: [0.1, 0.22], colour: 0xfff0c0, colour_end: 0xffa040, glow: 6.0, added: true, ..Particle::PLAIN };
    pool.spawn(&born);
    for _ in 0..(4.0 * budget).round() as usize {
        let (heading, speed) = (pool.roll(0.0, TAU), pool.roll(2.0, 7.0));
        let born = Particle {
            position: at,
            velocity: [heading.cos() * speed * 0.6, speed, heading.sin() * speed * 0.6],
            life: pool.roll(0.15, 0.45),
            size: [0.04, 0.012],
            colour: 0xffe08a,
            colour_end: 0xff5a10,
            glow: 5.0,
            added: true,
            stretch: 0.03,
            gravity: 9.8,
            drag: 1.0,
            ..Particle::PLAIN
        };
        pool.spawn(&born);
    }
    for _ in 0..(3.0 * budget).round() as usize {
        let heading = pool.roll(0.0, TAU);
        let born = Particle {
            position: at,
            velocity: [heading.cos() * pool.roll(0.2, 1.0), pool.roll(0.4, 1.4), heading.sin() * pool.roll(0.2, 1.0)],
            life: pool.roll(0.6, 1.3),
            size: [0.08, pool.roll(0.35, 0.6)],
            colour: 0xb5a88c,
            colour_end: 0x9a9080,
            alpha: 0.4,
            shape: Shape::Puff,
            spin: pool.roll(-0.5, 0.5),
            gravity: -0.15,
            drag: 1.4,
            turbulence: 0.3,
            wind: 1.0,
            ..Particle::PLAIN
        };
        pool.spawn(&born);
    }
}

/// Water thrown up where something went into it (the browser's `splash.ts`): a crown of droplets,
/// and mist for a big one. `at` is on the water's surface, `size` about the radius of what went in,
/// metres (0.3 for a bullet, 0.5 for a boot, 5 for a shell), and `speed` how hard it came down,
/// m/s, which throws the crown higher. Nothing past `SPLASH_RANGE` from `eye`.
pub fn splash(pool: &mut Pool, at: [f64; 3], size: f32, speed: f32, eye: [f64; 3]) {
    if (0..3).map(|k| (at[k] - eye[k]).powi(2)).sum::<f64>() > f64::from(SPLASH_RANGE * SPLASH_RANGE) {
        return;
    }
    let budget = room(pool.alive());
    let rise = 2.5 + size * 2.5 + speed.min(20.0) * 0.3;
    let drops = (((5.0 + size * 9.0) * budget).round() as usize).clamp(2, SPLASH_DROPS);
    for _ in 0..drops {
        // Most of the crown goes up and a little out, the rest is a low skirt.
        let (heading, out) = (pool.roll(0.0, TAU), pool.roll(0.2, 1.0) * (0.6 + size * 0.9));
        let born = Particle {
            position: moved(at, [heading.cos() * size * 0.3, 0.05, heading.sin() * size * 0.3]),
            velocity: [heading.cos() * out, rise * pool.roll(0.45, 1.0), heading.sin() * out],
            life: pool.roll(0.5, 0.5 + rise * 0.1),
            size: [0.07 + size * 0.03, 0.04],
            colour: SPRAY,
            colour_end: SPRAY,
            alpha: 0.85,
            gravity: 9.8,
            ..Particle::PLAIN
        };
        pool.spawn(&born);
    }
    // Mist and spume that hang after the droplets fall: one now and then for a small splash.
    let mist = if size < 0.6 { usize::from(pool.roll(0.0, 1.0) < 0.5) } else { ((2.0 + size) * budget).round() as usize };
    for _ in 0..mist {
        let (heading, out) = (pool.roll(0.0, TAU), pool.roll(0.0, size * 0.6));
        let born = Particle {
            position: moved(at, [heading.cos() * out * 0.4, 0.1, heading.sin() * out * 0.4]),
            velocity: [heading.cos() * out, rise * pool.roll(0.2, 0.5), heading.sin() * out],
            life: pool.roll(0.7, 1.2),
            size: [size * 0.3 + 0.2, size * pool.roll(0.8, 1.3) + 0.4],
            colour: MIST,
            colour_end: MIST,
            alpha: 0.35,
            shape: Shape::Puff,
            spin: pool.roll(-1.0, 1.0),
            gravity: -0.4,
            drag: 2.0,
            ..Particle::PLAIN
        };
        pool.spawn(&born);
    }
}

/// A wall breaks at `at`, a hole about `radius` metres across: dust that billows out of it and hangs,
/// and chips of it thrown out to fall.
pub fn crumble(pool: &mut Pool, at: [f64; 3], radius: f32) {
    let budget = room(pool.alive());
    for _ in 0..((6.0 + radius * 4.0) * budget).round() as usize {
        let (heading, out) = (pool.roll(0.0, TAU), pool.roll(0.0, radius));
        let born = Particle {
            position: moved(at, [heading.cos() * out * 0.5, pool.roll(-0.3, 0.6) * radius, heading.sin() * out * 0.5]),
            velocity: [heading.cos() * pool.roll(0.5, 2.5), pool.roll(0.2, 1.6), heading.sin() * pool.roll(0.5, 2.5)],
            life: pool.roll(2.0, 4.5),
            size: [radius * 0.5, radius * pool.roll(1.4, 2.4)],
            colour: 0xb9ae9a,
            colour_end: 0x8f887c,
            alpha: 0.5,
            shape: Shape::Puff,
            spin: pool.roll(-0.4, 0.4),
            gravity: 0.1,
            drag: 1.6,
            turbulence: 0.4,
            wind: 1.0,
            ..Particle::PLAIN
        };
        pool.spawn(&born);
    }
    for _ in 0..((10.0 + radius * 6.0) * budget).round() as usize {
        let (heading, speed) = (pool.roll(0.0, TAU), pool.roll(1.0, 6.0));
        let born = Particle {
            position: moved(at, [0.0, pool.roll(-0.3, 0.3) * radius, 0.0]),
            velocity: [heading.cos() * speed, pool.roll(0.0, 5.0), heading.sin() * speed],
            life: pool.roll(0.8, 1.8),
            size: [pool.roll(0.06, 0.2), 0.05],
            colour: 0x6f675c,
            colour_end: 0x4c463f,
            spin: pool.roll(-6.0, 6.0),
            gravity: 9.8,
            drag: 0.3,
            ..Particle::PLAIN
        };
        pool.spawn(&born);
    }
}

/// A rocket's motor burns at `at` for a frame: its flame's light, and puffs of the `smoke` ribbon
/// of its tracer (`looks::tracers::ROCKET`) left behind. `owed` is the rocket's own count of smoke
/// not yet left, which `seconds` of flight add to.
pub fn trail(pool: &mut Pool, at: [f64; 3], seconds: f32, smoke: &Ribbon, owed: &mut f32) {
    /// Puffs of smoke a second of flight leaves.
    const RATE: f32 = 40.0;
    let born = Particle { position: at, life: seconds.max(1.0 / 240.0) * 2.0, size: [0.5, 0.6], colour: 0xffd27a, colour_end: 0xff8a2a, glow: 6.0, added: true, shape: Shape::Glare, ..Particle::PLAIN };
    pool.spawn(&born);
    *owed += seconds * RATE * room(pool.alive());
    while *owed >= 1.0 {
        *owed -= 1.0;
        let born = Particle {
            position: moved(at, [pool.roll(-0.1, 0.1), pool.roll(-0.1, 0.1), pool.roll(-0.1, 0.1)]),
            velocity: [pool.roll(-0.4, 0.4), pool.roll(-0.1, 0.5), pool.roll(-0.4, 0.4)],
            life: smoke.life * pool.roll(0.5, 1.0),
            size: puffed(smoke, pool.roll(0.8, 1.3)),
            colour: smoke.colour,
            colour_end: smoke.colour_end,
            alpha: smoke.alpha,
            hold: true,
            shape: Shape::Puff,
            spin: pool.roll(-0.6, 0.6),
            gravity: -0.3,
            drag: 1.0,
            turbulence: 0.5,
            wind: smoke.drift,
            ..Particle::PLAIN
        };
        pool.spawn(&born);
    }
}

/// How big a puff of a `smoke` ribbon is when left and when it dies, metres: half the ribbon's
/// width, spreading as the ribbon does by its tail, `spread` times that.
fn puffed(smoke: &Ribbon, spread: f32) -> [f32; 2] {
    [smoke.width * 0.5, smoke.width * smoke.taper.max(1.0) * 0.5 * spread]
}

/// A round flew from `from` to `to` in a frame, metres: the puffs of its tracer's `smoke` ribbon
/// (`looks::tracers`) it leaves along the way, a tank's shell's thick and long in the air, an
/// autocannon's thin and soon gone, a grenade's faint. `owed` is the round's own count of smoke not
/// yet left.
pub fn wake(pool: &mut Pool, from: [f64; 3], to: [f64; 3], smoke: &Ribbon, owed: &mut f32) {
    /// How far apart its puffs are left, metres.
    const APART: f32 = 2.0;
    let flown = (0..3).map(|k| (to[k] - from[k]).powi(2)).sum::<f64>().sqrt() as f32;
    *owed += flown / APART * room(pool.alive());
    let puffs = owed.floor();
    for puff in 0..puffs as u32 {
        let along = f64::from((puff as f32 + pool.roll(0.0, 1.0)) / puffs);
        let born = Particle {
            position: std::array::from_fn(|k| from[k] + (to[k] - from[k]) * along),
            velocity: [pool.roll(-0.3, 0.3), pool.roll(-0.1, 0.4), pool.roll(-0.3, 0.3)],
            life: smoke.life * pool.roll(0.7, 1.0),
            size: puffed(smoke, 1.0),
            colour: smoke.colour,
            colour_end: smoke.colour_end,
            alpha: smoke.alpha,
            shape: Shape::Puff,
            spin: pool.roll(-0.6, 0.6),
            gravity: -0.2,
            drag: 1.0,
            turbulence: 0.5,
            wind: smoke.drift,
            ..Particle::PLAIN
        };
        pool.spawn(&born);
    }
    *owed -= puffs;
}

/// Flames a second out of each of a Titan's thrusters while they fire (`looks::effects::THRUSTER_RATE`,
/// two thirds of the browser's), and how high over the ground they still blow its dust out along it,
/// metres.
const THRUSTER_RATE: f32 = looks::effects::THRUSTER_RATE.quest;
const THRUSTER_WASH: f64 = 30.0;

/// A Titan's thrusters for the `seconds` just passed, the browser's `thrusterFlame`: a jet of flame
/// and smoke out of each nozzle in `nozzles` (the middle of its mouth, and the way it blows), carried
/// on with the Titan's `velocity`, and near the ground (`ground`, the height under each, metres) dust
/// blown out along it. `owed` is the Titan's own count of flames not yet made.
pub fn thrusters(pool: &mut Pool, nozzles: &[([f64; 3], [f32; 3])], ground: &[f64], velocity: [f32; 3], seconds: f32, owed: &mut f32) {
    *owed += seconds * THRUSTER_RATE * room(pool.alive());
    while *owed >= 1.0 {
        *owed -= 1.0;
        for (&(at, way), &floor) in nozzles.iter().zip(ground) {
            let speed = pool.roll(35.0, 55.0);
            let from = moved(at, [pool.roll(-0.8, 0.8), 0.0, pool.roll(-0.8, 0.8)]);
            let out = std::array::from_fn(|k| velocity[k] + way[k] * speed + pool.roll(-2.5, 2.5));
            let flame = Particle {
                position: from,
                velocity: out,
                life: pool.roll(0.25, 0.5),
                size: [pool.roll(2.4, 3.4), 1.2],
                colour: 0xffd9a0,
                colour_end: 0xff5a14,
                alpha: 0.9,
                glow: 3.0,
                added: true,
                drag: 1.5,
                shape: Shape::Puff,
                ..Particle::PLAIN
            };
            pool.spawn(&flame);
            if pool.roll(0.0, 1.0) < 0.5 {
                let smoke = Particle {
                    position: from,
                    velocity: out.map(|v| v * 0.6),
                    life: pool.roll(1.0, 1.8),
                    size: [2.6, pool.roll(8.0, 12.0)],
                    colour: 0x8a8580,
                    colour_end: 0xbdb8b0,
                    alpha: 0.3,
                    drag: 2.5,
                    gravity: -1.0,
                    turbulence: 0.6,
                    wind: 1.0,
                    shape: Shape::Puff,
                    ..Particle::PLAIN
                };
                pool.spawn(&smoke);
            }
            if at[1] - floor < THRUSTER_WASH {
                let heading = pool.roll(0.0, TAU);
                let (sin, cos) = heading.sin_cos();
                let dust = Particle {
                    position: [at[0] + f64::from(cos * 2.0), floor + 0.4, at[2] + f64::from(sin * 2.0)],
                    velocity: [cos * pool.roll(14.0, 24.0), pool.roll(0.5, 2.5), sin * pool.roll(14.0, 24.0)],
                    life: pool.roll(1.0, 1.8),
                    size: [1.5, pool.roll(6.0, 10.0)],
                    colour: 0xc9bfa8,
                    colour_end: 0xc9bfa8,
                    alpha: 0.35,
                    drag: 1.8,
                    wind: 1.0,
                    shape: Shape::Puff,
                    ..Particle::PLAIN
                };
                pool.spawn(&dust);
            }
        }
    }
}

/// The ground thrown up where a Titan comes down hard at `at` (on the ground, metres), the
/// browser's `slamDust`: a ring of dust running out to `radius` metres along the ground and a column
/// of it over the spot, two thirds as many as the browser's.
pub fn slam(pool: &mut Pool, at: [f64; 3], radius: f32) {
    let budget = room(pool.alive());
    let ring = ((40.0 + radius * 2.0) * budget).round() as usize;
    for i in 0..ring {
        let heading = i as f32 / ring as f32 * TAU + pool.roll(-0.05, 0.05);
        let (sin, cos) = heading.sin_cos();
        let start = pool.roll(4.0, 9.0);
        // Fast enough to reach the edge before the drag has stopped it.
        let speed = radius * pool.roll(1.6, 2.4);
        let born = Particle {
            position: moved(at, [cos * start, pool.roll(0.3, 1.5), sin * start]),
            velocity: [cos * speed, pool.roll(1.0, 6.0), sin * speed],
            life: pool.roll(1.6, 2.8),
            size: [3.0, pool.roll(9.0, 15.0)],
            colour: 0xb8ad96,
            colour_end: 0xd6cfbf,
            alpha: 0.45,
            drag: 2.0,
            gravity: -0.6,
            turbulence: 0.6,
            wind: 1.0,
            shape: Shape::Puff,
            ..Particle::PLAIN
        };
        pool.spawn(&born);
    }
    for _ in 0..(26.0 * budget).round() as usize {
        let (heading, out) = (pool.roll(0.0, TAU), pool.roll(0.0, 7.0));
        let (sin, cos) = heading.sin_cos();
        let born = Particle {
            position: moved(at, [cos * out, pool.roll(0.0, 2.0), sin * out]),
            velocity: [cos * pool.roll(2.0, 8.0), pool.roll(10.0, 28.0), sin * pool.roll(2.0, 8.0)],
            life: pool.roll(1.5, 3.0),
            size: [3.0, pool.roll(8.0, 14.0)],
            colour: 0xa89d88,
            colour_end: 0xcfc8b8,
            alpha: 0.5,
            drag: 1.6,
            gravity: 2.0,
            wind: 1.0,
            shape: Shape::Puff,
            ..Particle::PLAIN
        };
        pool.spawn(&born);
    }
}

/// The dust a Titan's foot drives out from under it as it comes down at `at` (its underside, metres),
/// the browser's `stepDust`: a low ring rolling out along the ground, in `colour`
/// (`looks::footfall::step_dust`).
pub fn tread(pool: &mut Pool, at: [f64; 3], colour: u32) {
    let puffs = (STEP_DUST.puffs.quest as f32 * room(pool.alive())).round() as usize;
    let within = |pool: &mut Pool, [least, most]: [f32; 2]| pool.roll(least, most);
    for i in 0..puffs {
        let heading = (i as f32 + pool.roll(-0.4, 0.4)) / puffs as f32 * TAU;
        let (sin, cos) = heading.sin_cos();
        let start = within(pool, STEP_DUST.from);
        let speed = within(pool, STEP_DUST.out);
        let born = Particle {
            position: moved(at, [cos * start, pool.roll(0.2, 0.9), sin * start]),
            velocity: [cos * speed, within(pool, STEP_DUST.up), sin * speed],
            life: within(pool, STEP_DUST.life),
            size: [STEP_DUST.size[0], pool.roll(STEP_DUST.size[1], STEP_DUST.size[2])],
            colour,
            colour_end: colour,
            alpha: STEP_DUST.alpha,
            drag: STEP_DUST.drag,
            gravity: -0.3,
            turbulence: 0.6,
            wind: 1.0,
            shape: Shape::Puff,
            ..Particle::PLAIN
        };
        pool.spawn(&born);
    }
}

/// How far from the eye a hurt vehicle's plume is drawn, metres; past `PLUME_HALF` it is thinned.
const PLUME_RANGE: f64 = 140.0;
const PLUME_HALF: f64 = 70.0;

/// The plume of a hurt vehicle for the `seconds` just passed, out of `at` (its engine, metres in the
/// world), the browser's `damageSmoke`: `severity` runs 0..1 from the first wisp of steam to a thick
/// black column, and `burning` adds licks of flame and embers thrown out on arcs, hard for a few
/// seconds after it caught (`fresh`, 1 just caught to 0). Puffs leave a moving vehicle behind
/// (`velocity`, m/s), rise, swell and grey out. `owed` is the vehicle's own count of puffs not yet
/// made, and `eye` where they are seen from.
#[allow(clippy::too_many_arguments)]
pub fn plume(pool: &mut Pool, at: [f64; 3], velocity: [f32; 3], severity: f32, burning: bool, fresh: f32, seconds: f32, owed: &mut f32, eye: [f64; 3]) {
    const WHITE: [u32; 3] = [0xd8d8d4, 0xc4c4c0, 0xb0b0ac];
    const GREY: [u32; 3] = [0x8a8885, 0x777572, 0x686663];
    const DARK: [u32; 3] = [0x3a3836, 0x2a2928, 0x1c1b1a];
    const SOOT: [u32; 3] = [0x161514, 0x0f0e0e, 0x1f1c1a];
    let far = (0..3).map(|k| (at[k] - eye[k]).powi(2)).sum::<f64>().sqrt();
    if far > PLUME_RANGE {
        *owed = 0.0;
        return;
    }
    let level = if burning { 1.0 } else { severity.clamp(0.0, 1.0) };
    let thin = if far > PLUME_HALF { 0.5 } else { 1.0 } * room(pool.alive());
    // A trickle when scuffed, a rolling column when ablaze.
    *owed += seconds * (6.0 + level * 26.0) * thin;
    let palette = if burning { SOOT } else if level > 0.65 { DARK } else if level > 0.3 { GREY } else { WHITE };
    let speed = velocity[0].hypot(velocity[2]);
    while *owed >= 1.0 {
        *owed -= 1.0;
        // Spread along this frame's travel, so a fast car lays a line, not a clump.
        let lag = pool.roll(0.0, seconds);
        let colour = palette[(pool.roll(0.0, 2.99)) as usize];
        let born = Particle {
            position: moved(at, [pool.roll(-0.12, 0.12) - velocity[0] * lag, 0.15 + pool.roll(-0.05, 0.12), pool.roll(-0.12, 0.12) - velocity[2] * lag]),
            velocity: [velocity[0] * 0.35 + pool.roll(-0.5, 0.5), 0.8 + pool.roll(1.4, 2.6) + level * 1.8, velocity[2] * 0.35 + pool.roll(-0.5, 0.5)],
            life: pool.roll(2.2, 3.2) + level * 1.6,
            size: [pool.roll(0.25, 0.4), pool.roll(1.6, 2.4) + level * 1.8 + (speed / 15.0).min(1.0) * 0.4],
            colour,
            colour_end: colour,
            alpha: 0.32 + level * 0.3,
            gravity: -0.9,
            drag: 0.55,
            turbulence: 0.8,
            wind: 1.0,
            shape: Shape::Puff,
            spin: pool.roll(-0.6, 0.6),
            ..Particle::PLAIN
        };
        pool.spawn(&born);
    }
    if !burning {
        return;
    }
    let fresh = fresh.clamp(0.0, 1.0).powi(2);
    let due = |pool: &mut Pool, rate: f32| (rate * seconds + pool.roll(0.0, 1.0)) as u32;
    // Licks of flame that cool from yellow to a dark ember red as they rise.
    for i in 0..due(pool, (9.0 + 18.0 * fresh) * 1.4 * thin) {
        let born = Particle {
            position: moved(at, [pool.roll(-0.1, 0.1), 0.08 + pool.roll(-0.05, 0.1), pool.roll(-0.1, 0.1)]),
            velocity: [velocity[0] * 0.2 + pool.roll(-0.3, 0.3), 1.0 + pool.roll(1.2, 2.8), velocity[2] * 0.2 + pool.roll(-0.3, 0.3)],
            life: pool.roll(0.3, 0.6),
            size: [pool.roll(0.12, 0.2), pool.roll(0.45, 0.8) * 1.4],
            colour: [0xffeaa0, 0xffb347, 0xff8a2a][i as usize % 3],
            colour_end: 0x4a1405,
            glow: 3.0,
            added: true,
            shape: Shape::Puff,
            spin: pool.roll(-2.0, 2.0),
            alpha: 0.9,
            gravity: -2.5,
            drag: 2.0,
            ..Particle::PLAIN
        };
        pool.spawn(&born);
    }
    // Embers tossed out, white-hot to orange, on arcs.
    for i in 0..due(pool, (10.0 + 110.0 * fresh) * thin) {
        let throw = pool.roll(2.0, 7.0) + fresh * pool.roll(0.0, 6.0);
        let turn = pool.roll(0.0, TAU);
        let born = Particle {
            position: at,
            velocity: [velocity[0] * 0.3 + turn.cos() * throw * 0.4 + pool.roll(-2.0, 2.0), throw * 0.6 + pool.roll(1.0, 4.0), velocity[2] * 0.3 + turn.sin() * throw * 0.4 + pool.roll(-2.0, 2.0)],
            life: pool.roll(0.5, 1.3),
            size: [pool.roll(0.035, 0.07), 0.012],
            colour: [0xffffff, 0xffe08a, 0xffa23a, 0xff6a1a][i as usize % 4],
            colour_end: 0xff3a05,
            glow: 6.0,
            added: true,
            stretch: 0.03,
            alpha: 1.0,
            gravity: 9.8,
            drag: 0.5,
            shape: Shape::Round,
            ..Particle::PLAIN
        };
        pool.spawn(&born);
    }
    // The fire's glow on what is round it, which lives two frames.
    let flicker = 0.7 + 0.3 * pool.roll(-1.0, 1.0);
    halo(pool, moved(at, [0.0, 0.5, 0.0]), 1.1 * flicker, seconds.max(1.0 / 240.0) * 2.0, 0xff7a24, 5.0);
}

/// A puff of tyre smoke or of dust off a wheel at `at`, on the ground, of a vehicle going at
/// `velocity`, m/s (the browser's `cloud` in `tyres.ts`): of `colour`, hiding `alpha`, growing from
/// `size`'s first width to its second, metres, over about `life` seconds.
pub fn tyre_cloud(pool: &mut Pool, at: [f64; 3], velocity: [f32; 3], colour: u32, alpha: f32, size: [f32; 2], life: f32) {
    let born = Particle {
        position: moved(at, [pool.roll(-0.2, 0.2), 0.15, pool.roll(-0.2, 0.2)]),
        velocity: [velocity[0] * 0.15 + pool.roll(-0.6, 0.6), pool.roll(0.3, 1.0), velocity[2] * 0.15 + pool.roll(-0.6, 0.6)],
        life: life * pool.roll(0.7, 1.2),
        size,
        colour,
        colour_end: colour,
        alpha,
        gravity: -0.3,
        drag: 1.2,
        shape: Shape::Puff,
        spin: pool.roll(-0.6, 0.6),
        turbulence: 0.3,
        wind: 1.0,
        ..Particle::PLAIN
    };
    pool.spawn(&born);
}

/// A stone, or a clod of `mud`, flung back off a spinning or sliding tyre at `at`, on the ground
/// (the browser's `gravel`): `ahead` is the unit vector along the vehicle's nose and `velocity` how
/// fast it goes, m/s. It falls back and bounces.
pub fn gravel(pool: &mut Pool, at: [f64; 3], ahead: [f32; 3], velocity: [f32; 3], mud: bool) {
    let speed = velocity[0].hypot(velocity[2]);
    let back = -pool.roll(2.0, 5.0) - speed * 0.15;
    let pick = pool.roll(0.0, 1.0) < 0.5;
    let colour = (if mud { CLODS } else { STONES })[usize::from(pick)];
    let born = Particle {
        position: moved(at, [0.0, 0.1, 0.0]),
        velocity: [ahead[0] * back + velocity[0] * 0.5 + pool.roll(-1.2, 1.2), pool.roll(1.5, 4.5), ahead[2] * back + velocity[2] * 0.5 + pool.roll(-1.2, 1.2)],
        life: pool.roll(0.8, 1.6),
        size: if mud { [0.14, 0.1] } else { [0.09, 0.07] },
        colour,
        colour_end: colour,
        alpha: 1.0,
        hold: true,
        gravity: 9.8,
        floor: Some(at[1]),
        ..Particle::PLAIN
    };
    pool.spawn(&born);
}

/// Water thrown up by a wheel driving through it (the browser's `spray`): from `at`, on the water's
/// surface, out to both sides along `side` (a unit vector across the wheel) of a vehicle going at
/// `velocity`, m/s.
pub fn wheel_spray(pool: &mut Pool, at: [f64; 3], side: [f32; 3], velocity: [f32; 3]) {
    let out = pool.roll(-2.5, 2.5);
    let born = Particle {
        position: moved(at, [0.0, 0.1, 0.0]),
        velocity: [side[0] * out + velocity[0] * 0.3, pool.roll(2.0, 4.5), side[2] * out + velocity[2] * 0.3],
        life: pool.roll(0.5, 0.9),
        size: [0.25, 1.1],
        colour: SPRAY,
        colour_end: SPRAY,
        alpha: 0.7,
        gravity: 9.8,
        shape: Shape::Puff,
        ..Particle::PLAIN
    };
    pool.spawn(&born);
}

/// A low helicopter's rotor blows a ring of dust out from under it (the browser's `downwash`), for
/// the `seconds` just passed: `at` is the ground under it, `colour` the dust's (the ground's own, or
/// spray over water) and `strength` runs from 0, too high to stir anything, to 1 on the ground.
pub fn downwash(pool: &mut Pool, at: [f64; 3], colour: u32, strength: f32, seconds: f32) {
    let budget = room(pool.alive());
    for _ in 0..3 {
        if pool.roll(0.0, 1.0) > seconds * 40.0 * strength * budget {
            continue;
        }
        let (heading, radius, out) = (pool.roll(0.0, TAU), pool.roll(1.0, 4.0), pool.roll(4.0, 8.0) * strength);
        let born = Particle {
            position: moved(at, [heading.cos() * radius, 0.2, heading.sin() * radius]),
            velocity: [heading.cos() * out, pool.roll(0.2, 0.8), heading.sin() * out],
            life: pool.roll(1.0, 1.8),
            size: [0.8, 3.2],
            colour,
            colour_end: colour,
            alpha: 0.3 * strength,
            gravity: -0.2,
            drag: 1.4,
            shape: Shape::Puff,
            spin: pool.roll(-0.6, 0.6),
            turbulence: 0.4,
            ..Particle::PLAIN
        };
        pool.spawn(&born);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hurt_vehicle_smokes_more_the_worse_it_is_and_a_burning_one_throws_flames_and_embers_but_not_far_away() {
        let made = |severity: f32, burning: bool, eye: [f64; 3]| {
            let (mut pool, mut owed) = (Pool::default(), 0.0);
            for _ in 0..90 {
                plume(&mut pool, [0.0; 3], [0.0; 3], severity, burning, 1.0, 1.0 / 90.0, &mut owed, eye);
            }
            pool.written().count()
        };
        let near = [5.0, 0.0, 0.0];
        assert!(made(0.1, false, near) >= 6 && made(0.1, false, near) < made(0.9, false, near));
        assert!(made(1.0, true, near) > made(1.0, false, near) * 3, "flames and embers: {}", made(1.0, true, near));
        assert_eq!(made(1.0, true, [500.0, 0.0, 0.0]), 0);
    }

    #[test]
    fn a_crowded_pool_takes_fewer_of_a_blasts_particles() {
        let mut pool = Pool::default();
        blast(&mut pool, [0.0; 3], 5.0, &Blast::GRENADE, Under::EARTH, [0.0; 2]);
        let alone = pool.written().count();
        assert!((40..90).contains(&alone), "a grenade's blast is some sixty particles: {alone}");
        for _ in 0..2600 {
            let born = Particle { life: 9.0, ..Particle::PLAIN };
            pool.spawn(&born);
        }
        let mut drawn = Vec::new();
        pool.order([0.0; 3], &mut drawn);
        pool.written().count();
        blast(&mut pool, [0.0; 3], 5.0, &Blast::GRENADE, Under::EARTH, [0.0; 2]);
        let crowded = pool.written().count();
        assert!(crowded * 2 < alone, "{crowded} against {alone}");
    }

    #[test]
    fn a_shell_goes_off_back_the_way_it_came_from_a_wall_and_with_the_slope_on_the_ground() {
        let hill = |x: f64, _: f64| Some(x * 0.5);
        let Under::Ground { normal, snow, .. } = Under::of([4.0, 2.2, 0.0], None, true, hill) else { panic!("2.2 m up a slope 2 m high there is on the ground") };
        assert!(normal[0] < -0.4 && normal[1] > 0.8 && snow, "{normal:?}");
        assert_eq!(Under::of([4.0, 4.0, 0.0], None, true, hill), Under::Struck);
        // What flies off a wall goes back toward the gun, and off the ground on ahead of the shell.
        let clods = |under| {
            let mut pool = Pool::default();
            blast(&mut pool, [0.0; 3], 5.0, &Blast::SHELL, under, [1.0, 0.0]);
            // The clods alone fall as stones and stay whole.
            pool.written().filter(|(_, p)| p[6][1] == 1.0 && p[2][2] == 9.8).map(|(_, p)| p[1][0]).sum::<f32>()
        };
        assert!(clods(Under::Struck) < 0.0 && clods(Under::EARTH) > 0.0);
    }

    #[test]
    fn a_rocket_leaves_as_much_smoke_a_second_whatever_the_frame_rate() {
        let left = |frames: usize| {
            let (mut pool, mut owed) = (Pool::default(), 0.0);
            for _ in 0..frames {
                trail(&mut pool, [0.0; 3], 1.0 / frames as f32, looks::tracers::ROCKET.smoke().unwrap(), &mut owed);
            }
            // Each frame's flame is a particle too.
            pool.written().count() - frames
        };
        assert_eq!(left(30), 40);
        assert!((39..=40).contains(&left(90)), "{}", left(90));
    }
}
