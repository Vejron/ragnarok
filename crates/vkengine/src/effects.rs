//! What a blast, a gun's muzzle, a round that lands and a rocket's motor throw out, as particles:
//! the browser's `explosion.ts`, `gunfire.ts` and `trails.ts`, with fewer and cheaper layers. The
//! headset pays for every pixel of smoke laid over another, so a layer has about two thirds of the
//! browser's particles, and a crowded pool thins what is added to it.

use crate::lamps::Lamp;
use crate::particles::{Particle, Pool, Shape};
use std::f32::consts::TAU;

/// How much of each layer a kind of blast has; 1 is a grenade's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blast {
    /// Fireball and flame.
    pub fire: f32,
    /// Sparks and embers thrown out.
    pub sparks: f32,
    /// The smoke that rises and stands after the fire.
    pub smoke: f32,
    /// Dirt thrown up, and the ring of dust along the ground.
    pub dirt: f32,
}

impl Blast {
    pub const GRENADE: Self = Self { fire: 1.0, sparks: 1.0, smoke: 1.0, dirt: 0.8 };
    pub const ROCKET: Self = Self { fire: 1.0, sparks: 1.2, smoke: 1.2, dirt: 1.0 };
    pub const SHELL: Self = Self { fire: 1.3, sparks: 1.3, smoke: 1.5, dirt: 1.6 };
    /// An autocannon's small rounds, several a second: sparks and a puff of earth.
    pub const CANNON: Self = Self { fire: 0.5, sparks: 1.4, smoke: 0.5, dirt: 0.45 };
    pub const BOMB: Self = Self { fire: 1.5, sparks: 1.4, smoke: 1.8, dirt: 1.8 };
}

/// The colour of bare earth thrown up, where nothing says what the ground is.
pub const EARTH: u32 = 0x5a4a30;

/// A glow is this many times as wide as the light it is round, but reaches no more than
/// `HALO_REACH` metres past it; it is this bright against its light, and lasts this many times as
/// long, so that a flash dies away and does not blink (`halo` in the browser's `particles.ts`).
const HALO_SPREAD: f32 = 4.0;
const HALO_REACH: f32 = 3.5;
const HALO_STRENGTH: f32 = 0.16;
const HALO_LINGER: f32 = 1.6;

/// A blast's flash, which lights the ground and what stands on it (the browser's `explosion` in
/// `events.ts`): its colour, sRGB; its strength, times the blast's radius over 5 m kept between the
/// two bounds; how far it reaches, metres a metre of the blast's radius; how long it lasts, seconds;
/// and how high over the blast it is, metres.
const BLAST_LIGHT: u32 = 0xffa040;
const BLAST_STRENGTH: f32 = 5.0;
const BLAST_STRENGTH_SCALE: (f32, f32) = (0.6, 2.0);
const BLAST_LIGHT_REACH: f32 = 8.0;
const BLAST_LIGHT_LIFE: f32 = 0.6;
const BLAST_LIGHT_RISE: f32 = 1.5;
/// A rifle's muzzle flash as light (`SMALL_ARMS` profiles in the browser's `gunfire.ts`): its colour,
/// strength, reach (metres) and life (seconds), each growing with the gun's size up to a cannon's.
const MUZZLE_LIGHT: u32 = 0xffd890;
const MUZZLE_STRENGTH: (f32, f32) = (1.6, 7.0);
const MUZZLE_REACH: (f32, f32) = (6.0, 24.0);
const MUZZLE_LIFE: (f32, f32) = (0.07, 0.15);

/// The share of what is asked for that is added to a pool holding `alive` particles.
pub(crate) fn room(alive: usize) -> f32 {
    match alive {
        0..1500 => 1.0,
        1500..2500 => 0.65,
        _ => 0.4,
    }
}

/// `position` moved by `by`, metres.
fn moved(position: [f64; 3], by: [f32; 3]) -> [f64; 3] {
    std::array::from_fn(|k| position[k] + f64::from(by[k]))
}

/// The glow round a light `size` metres across at `at`, of that `colour` and `glow`, gone in
/// `life` seconds.
pub fn halo(pool: &mut Pool, at: [f64; 3], size: f32, life: f32, colour: u32, glow: f32) {
    let across = (size * HALO_SPREAD).min(size + HALO_REACH * 2.0);
    let born = Particle { position: at, life: life * HALO_LINGER, size: [across * 0.8, across], colour, colour_end: colour, glow: glow * HALO_STRENGTH, added: true, shape: Shape::Glare, ..Particle::PLAIN };
    pool.spawn(&born);
}

/// A blast of `radius` metres at `at`, on ground of the colour `earth`: a fireball, sparks and
/// embers on arcs, a ring of dust along the ground, dirt thrown up, and smoke that stands after
/// the fire is gone.
pub fn blast(pool: &mut Pool, at: [f64; 3], radius: f32, profile: &Blast, earth: u32) {
    let budget = room(pool.alive());
    let count = |n: f32, weight: f32| ((n * weight * budget).round() as usize).max(1);
    let scale = radius / 5.0;
    let root = scale.sqrt();
    let strength = BLAST_STRENGTH * scale.clamp(BLAST_STRENGTH_SCALE.0, BLAST_STRENGTH_SCALE.1);
    pool.flash(Lamp::browser(moved(at, [0.0, BLAST_LIGHT_RISE, 0.0]), BLAST_LIGHT, strength, radius * BLAST_LIGHT_REACH), BLAST_LIGHT_LIFE);

    // The fireball: fat billows that swell fast and float up, cooling from yellow-white to a dark
    // ember red, with a white-hot heart and a glow round it for as long as it burns.
    halo(pool, moved(at, [0.0, radius * 0.3, 0.0]), radius * 1.2, 0.6, 0xff8a2a, 5.0 * profile.fire.min(1.5));
    for i in 0..count(9.0, profile.fire) {
        let (heading, out) = (pool.roll(0.0, TAU), pool.roll(0.0, radius * 0.5));
        let (x, z) = (heading.cos() * out, heading.sin() * out);
        let born = Particle {
            position: moved(at, [x * 0.4, pool.roll(0.0, 0.5), z * 0.4]),
            velocity: [x * 1.2, pool.roll(1.5, 5.0) * scale, z * 1.2],
            life: pool.roll(0.5, 0.95),
            size: [radius * 0.3, radius * pool.roll(0.9, 1.5)],
            colour: [0xffeaa0, 0xffb347, 0xff8a2a][i % 3],
            colour_end: 0x5a1a05,
            glow: 1.7,
            shape: Shape::Puff,
            spin: pool.roll(-2.0, 2.0),
            alpha: 0.95,
            gravity: -3.0,
            drag: 2.5,
            ..Particle::PLAIN
        };
        pool.spawn(&born);
    }
    for i in 0..count(5.0, profile.fire) {
        let born = Particle {
            position: at,
            velocity: [pool.roll(-1.0, 1.0) * radius * 0.6, pool.roll(0.5, 3.0) * scale, pool.roll(-1.0, 1.0) * radius * 0.6],
            life: pool.roll(0.18, 0.4),
            size: [radius * 0.45, radius * 0.9],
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

    // Sparks: fast, hot, falling in arcs; a third of them bounce off the ground and skitter.
    for i in 0..count(22.0, profile.sparks) {
        let (heading, speed, lift) = (pool.roll(0.0, TAU), pool.roll(6.0, 22.0) * root, pool.roll(0.2, 1.0));
        let level = speed * (1.0 - lift * 0.5);
        let born = Particle {
            position: at,
            velocity: [heading.cos() * level, speed * lift, heading.sin() * level],
            life: pool.roll(0.4, 1.3),
            size: [pool.roll(0.07, 0.13), 0.02],
            colour: [0xffffff, 0xffe08a, 0xffa23a, 0xff6a1a][i % 4],
            colour_end: 0xff3a05,
            glow: 6.0,
            added: true,
            stretch: 0.045,
            gravity: 9.8,
            drag: 0.5,
            floor: (i % 3 == 0).then_some(at[1]),
            ..Particle::PLAIN
        };
        pool.spawn(&born);
    }
    // A few embers that drift on the hot air instead of falling.
    for _ in 0..count(4.0, profile.fire) {
        let born = Particle {
            position: moved(at, [pool.roll(-1.0, 1.0), pool.roll(0.0, 1.0), pool.roll(-1.0, 1.0)]),
            velocity: [pool.roll(-2.0, 2.0), pool.roll(2.0, 6.0) * scale, pool.roll(-2.0, 2.0)],
            life: pool.roll(1.2, 2.4),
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

    // The dust ring: low billows thrown out along the ground, of the ground's own colour.
    let ring = count(9.0, profile.dirt);
    for i in 0..ring {
        let heading = i as f32 / ring as f32 * TAU + pool.roll(-0.2, 0.2);
        let speed = pool.roll(4.0, 9.0) * root;
        let born = Particle {
            position: moved(at, [0.0, 0.3, 0.0]),
            velocity: [heading.cos() * speed, pool.roll(0.2, 1.2), heading.sin() * speed],
            life: pool.roll(1.2, 2.2),
            size: [radius * 0.2, radius * pool.roll(0.5, 0.8)],
            colour: earth,
            colour_end: earth,
            shape: Shape::Puff,
            spin: pool.roll(-0.8, 0.8),
            alpha: 0.5,
            drag: 1.8,
            gravity: -0.15,
            ..Particle::PLAIN
        };
        pool.spawn(&born);
    }
    // Dirt thrown up and landing: small, hard, bouncing.
    for i in 0..count(10.0, profile.dirt) {
        let (heading, out) = (pool.roll(0.0, TAU), pool.roll(1.0, 7.0) * root);
        let colour = if i % 3 == 0 { 0x4a3b28 } else { earth };
        let born = Particle {
            position: at,
            velocity: [heading.cos() * out, pool.roll(5.0, 14.0) * root, heading.sin() * out],
            life: pool.roll(1.5, 3.0),
            size: [pool.roll(0.12, 0.28), 0.1],
            colour,
            colour_end: colour,
            hold: true,
            gravity: 9.8,
            floor: Some(at[1]),
            ..Particle::PLAIN
        };
        pool.spawn(&born);
    }

    // The smoke: dark, slow, standing well after the flash has gone; sooty while hot, greying as
    // it spreads and cools.
    for i in 0..count(7.0, profile.smoke) {
        let born = Particle {
            position: moved(at, [pool.roll(-1.0, 1.0) * scale, pool.roll(0.0, 1.5), pool.roll(-1.0, 1.0) * scale]),
            velocity: [pool.roll(-0.8, 0.8), pool.roll(2.0, 4.5) * root, pool.roll(-0.8, 0.8)],
            life: pool.roll(2.5, 4.5),
            size: [radius * 0.4, radius * pool.roll(1.0, 1.5)],
            colour: [0x3a3a3a, 0x2a2a2a][i % 2],
            colour_end: 0x7a7a7a,
            shape: Shape::Puff,
            spin: pool.roll(-0.6, 0.6),
            turbulence: 1.0,
            wind: 1.0,
            alpha: 0.6,
            hold: true,
            gravity: -0.8,
            drag: 0.8,
            ..Particle::PLAIN
        };
        pool.spawn(&born);
    }
}

/// A gun fires: a flash at its muzzle `at`, pointing `along` (a unit vector), a few sparks out of
/// it, and a wisp of smoke.
pub fn muzzle(pool: &mut Pool, at: [f64; 3], along: [f32; 3]) {
    muzzle_sized(pool, at, along, 1.0);
}

/// A gun `size` times a rifle's fires: its flash, sparks and smoke as `muzzle`'s, that many times
/// as big and as far out, and its smoke lasting a little longer.
pub fn muzzle_sized(pool: &mut Pool, at: [f64; 3], along: [f32; 3], size: f32) {
    let ahead = |by: f32| moved(at, along.map(|c| c * by * size));
    let born = Particle { position: ahead(0.1), velocity: along.map(|c| c * 4.0 * size), life: 0.06, size: [0.16 * size, 0.34 * size], colour: 0xfff0c0, colour_end: 0xffa040, glow: 7.0, added: true, spin: 0.0, ..Particle::PLAIN };
    pool.spawn(&born);
    let born = Particle { position: ahead(0.3), velocity: along.map(|c| c * 9.0 * size), life: 0.05, size: [0.1 * size, 0.2 * size], colour: 0xffd27a, colour_end: 0xff8a2a, glow: 5.0, added: true, stretch: 0.03, ..Particle::PLAIN };
    pool.spawn(&born);
    halo(pool, ahead(0.15), 0.3 * size, 0.06, 0xffb060, 5.0);
    let grown = |(least, most): (f32, f32)| (least * size).min(most);
    pool.flash(Lamp::browser(ahead(0.15), MUZZLE_LIGHT, grown(MUZZLE_STRENGTH), grown(MUZZLE_REACH)), grown(MUZZLE_LIFE));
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

/// The colour of blood as it leaves the body, and as it thins in the air.
const BLOOD: u32 = 0x8a0606;
const BLOOD_THIN: u32 = 0x4a0303;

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

/// A rocket's motor burns at `at` for a frame: its flame's light, and the smoke it leaves behind.
/// `owed` is the rocket's own count of smoke not yet left, which `seconds` of flight add to.
pub fn trail(pool: &mut Pool, at: [f64; 3], seconds: f32, owed: &mut f32) {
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
            life: pool.roll(1.2, 2.4),
            size: [0.25, pool.roll(0.9, 1.5)],
            colour: 0xd8d8d8,
            colour_end: 0x9a9a9a,
            alpha: 0.45,
            hold: true,
            shape: Shape::Puff,
            spin: pool.roll(-0.6, 0.6),
            gravity: -0.3,
            drag: 1.0,
            turbulence: 0.5,
            wind: 1.0,
            ..Particle::PLAIN
        };
        pool.spawn(&born);
    }
}

/// Flames a second out of each of a Titan's foot thrusters while they fire (two thirds of the
/// browser's `THRUSTER_RATE`), and how high over the ground they still blow its dust out along it,
/// metres.
const THRUSTER_RATE: f32 = 46.0;
const THRUSTER_WASH: f64 = 30.0;

/// A Titan's foot thrusters for the `seconds` just passed, the browser's `thrusterFlame`: a jet of
/// flame and smoke straight down out of each sole in `soles`, carried on with the Titan's
/// `velocity`, and near the ground (`ground`, the height under each, metres) dust blown out along
/// it. `owed` is the Titan's own count of flames not yet made.
pub fn thrusters(pool: &mut Pool, soles: &[[f64; 3]], ground: &[f64], velocity: [f32; 3], seconds: f32, owed: &mut f32) {
    *owed += seconds * THRUSTER_RATE * room(pool.alive());
    while *owed >= 1.0 {
        *owed -= 1.0;
        for (&at, &floor) in soles.iter().zip(ground) {
            let speed = pool.roll(35.0, 55.0);
            let from = moved(at, [pool.roll(-2.0, 2.0), 0.0, pool.roll(-2.0, 2.0)]);
            let out = [velocity[0] + pool.roll(-4.0, 4.0), velocity[1] - speed + pool.roll(-4.0, 4.0), velocity[2] + pool.roll(-4.0, 4.0)];
            let flame = Particle {
                position: from,
                velocity: out,
                life: pool.roll(0.25, 0.5),
                size: [pool.roll(4.5, 6.5), 1.2],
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
                    size: [4.0, pool.roll(10.0, 15.0)],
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
    fn a_titans_thrusters_burn_under_both_feet_and_blow_dust_only_near_the_ground_and_a_bigger_slam_throws_more() {
        let burnt = |height: f64| {
            let (mut pool, mut owed) = (Pool::default(), 0.0);
            for _ in 0..90 {
                thrusters(&mut pool, &[[0.0, height, 0.0], [8.0, height, 0.0]], &[0.0, 0.0], [0.0; 3], 1.0 / 90.0, &mut owed);
            }
            pool.written().count()
        };
        // A second of flame and about half as much smoke, from each foot, and the dust near the ground.
        let (low, high) = (burnt(5.0), burnt(200.0));
        assert!((110..200).contains(&high), "{high}");
        assert!(low > high + 60, "{low} against {high}");
        let thrown = |radius: f32| {
            let mut pool = Pool::default();
            slam(&mut pool, [0.0; 3], radius);
            pool.written().count()
        };
        assert!(thrown(20.0) >= 100 && thrown(50.0) > thrown(20.0) + 50, "{} {}", thrown(20.0), thrown(50.0));
    }

    #[test]
    fn a_crowded_pool_takes_fewer_of_a_blasts_particles() {
        let mut pool = Pool::default();
        blast(&mut pool, [0.0; 3], 5.0, &Blast::GRENADE, EARTH);
        let alone = pool.written().count();
        assert!((40..90).contains(&alone), "a grenade's blast is some sixty particles: {alone}");
        for _ in 0..2600 {
            let born = Particle { life: 9.0, ..Particle::PLAIN };
            pool.spawn(&born);
        }
        let mut drawn = Vec::new();
        pool.order([0.0; 3], &mut drawn);
        pool.written().count();
        blast(&mut pool, [0.0; 3], 5.0, &Blast::GRENADE, EARTH);
        let crowded = pool.written().count();
        assert!(crowded * 2 < alone, "{crowded} against {alone}");
    }

    #[test]
    fn a_rocket_leaves_as_much_smoke_a_second_whatever_the_frame_rate() {
        let left = |frames: usize| {
            let (mut pool, mut owed) = (Pool::default(), 0.0);
            for _ in 0..frames {
                trail(&mut pool, [0.0; 3], 1.0 / frames as f32, &mut owed);
            }
            // Each frame's flame is a particle too.
            pool.written().count() - frames
        };
        assert_eq!(left(30), 40);
        assert!((39..=40).contains(&left(90)), "{}", left(90));
    }
}
