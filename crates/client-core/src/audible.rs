//! What is heard of the vehicles and of what flies, decided once for both clients: which engines,
//! projectiles and sirens are heard, the nearest few of each, and how each layer of each should sound
//! this frame. Each client makes the sound itself from what this says: the browser's Web Audio nodes in
//! `vehicleaudio.ts` (through `sim-wasm`'s `Audible`), and the Quest's mixer (`quest/engines.rs` and
//! `flights.rs`). Each keeps its own motion tracker and hands in what it measured of each vehicle
//! (`Vehicle`), its projectiles and its sirens, then calls `hear` once a frame with where the ear is
//! and how the listener moves: the browser the seat's vehicle's velocity, or none on foot, since its
//! ear is a camera that swings round the player; the Quest its head's, followed by `Follow`.
//!
//! - `revs`: each kind's engine (`looks::engines`), the revs it turns at and the mix of its layers.
//! - `engines`: the vehicles heard, each a `Voice` record a frame.
//! - `flights`: rockets, shells and bombs in flight, and sirens, each a `HeldSound` record a frame.

use std::collections::HashMap;

pub mod engines;
pub mod flights;
pub mod revs;
#[cfg(test)]
mod tests;

pub use flights::{HeldSound, Sound, Told};
pub use revs::{Ground, Grit, KindSound, Motor, motor_of, sound_of};

/// How far off a vehicle is heard, metres (the browser's `HEARING`, which its one-shots also use).
pub const HEARING: f64 = 160.0;
/// The most vehicles heard at once, the listener's own first and then the nearest.
pub const MAX_VOICES: usize = 6;
/// The speed of sound, m/s.
pub const SPEED_OF_SOUND: f64 = 343.0;
/// How quickly a `Follow`'s smoothed velocity follows the ear, per second.
const SMOOTHING: f64 = 12.0;
/// Faster than this between two frames is a jump (a respawn, a seat changed), not speed, m/s.
const JUMP: f64 = 150.0;
/// What of a plane's engine is let through while its blip switch cuts it.
pub const CUT_LEVEL: f32 = 0.05;
/// How often a plane's engine fires a cylinder or two through its cut all the same, seconds, and the
/// most it is late by, seconds.
pub const BLIP_EVERY: f64 = 0.2;
const BLIP_LATE: f64 = 0.12;
/// What of the engine a blip lets through.
pub const BLIP_LEVEL: f32 = 0.75;
/// What of a hurt engine is let through the instant it drops out, and how long it takes to catch
/// again, seconds.
pub const DROP_LEVEL: f32 = 0.1;
pub const CATCH: f64 = 0.15;
/// How long a scrape grinds after it was last reported, seconds, and how loud.
pub const SCRAPE: f64 = 0.22;
const SCRAPE_GRIND: f64 = 0.35;
/// Crackles a second of a burning wreck, on average, and the level each settles to and how quickly,
/// a time constant in seconds.
const CRACKLES: f64 = 26.0;
pub const FIRE_SETTLE: f32 = 0.03;
const FIRE_EASE: f64 = 0.025;
/// How quickly a fire put out dies away, a time constant in seconds.
const FIRE_OUT: f64 = 0.1;
/// A hull's underside no higher than this over the ground under it is down, metres: the clearance
/// under which a kind with no wheels counts as on the ground.
pub const DOWN: f64 = 0.6;

/// What is known of a vehicle reported to `Audible::vehicle`.
pub mod flag {
    /// The listener sits in it: heard in their seat, with no distance or Doppler.
    pub const OWN: u32 = 1;
    /// Someone drives it and it is not wrecked.
    pub const POWERED: u32 = 2;
    /// It has wheels or tracks to touch the ground with.
    pub const WHEELED: u32 = 4;
    /// One of its wheels or tracks touches the ground, or it lies upturned.
    pub const TOUCHING: u32 = 8;
    /// It is wholly under the water.
    pub const SUBMERGED: u32 = 16;
    /// A plane's blip switch cuts its engine.
    pub const CUT: u32 = 32;
}

/// What a `Voice` or a `HeldSound` record says to do this frame.
pub mod heard {
    /// Make its sound anew, stopping any there is of it: newly heard, or got into or out of.
    pub const START: u32 = 1;
    /// Fade it out and forget it: no longer heard.
    pub const STOP: u32 = 2;
    /// The listener's own, heard in their seat.
    pub const OWN: u32 = 4;
    /// A plane's blip switch cuts its engine, and whether that changed this frame.
    pub const CUT: u32 = 8;
    pub const CUT_CHANGED: u32 = 16;
    /// The cut engine fires a cylinder or two (`BLIP_LEVEL`), and a hurt one drops out for an instant
    /// (`DROP_LEVEL`, catching over `CATCH`).
    pub const BLIP: u32 = 32;
    pub const DROP: u32 = 64;
    /// A wreck burns, and crackles this frame at `Voice::crackle`.
    pub const BURNING: u32 = 128;
    pub const CRACKLE: u32 = 256;
}

/// One vehicle as its client draws it this frame: what its own motion tracker measured of it and what
/// the server says of it.
#[derive(Clone, Copy, Debug)]
pub struct Vehicle {
    pub id: u32,
    pub kind: u8,
    /// Where it is drawn, metres, and how fast it goes, m/s, smoothed by the tracker.
    pub at: [f64; 3],
    pub velocity: [f64; 3],
    /// Speed along its nose, m/s, signed; acceleration along it, m/s²; rate of climb, m/s; how fast it
    /// turns about the vertical, rad/s.
    pub speed: f64,
    pub accel: f64,
    pub climb: f64,
    pub yaw_rate: f64,
    /// How hard its driver works the engine, -1..1 (`Steer.throttle`), and its tyres' worst slip, 0..1.
    pub throttle: f64,
    pub slip: f64,
    pub hp: f64,
    pub max_hp: f64,
    /// Its wheels' wear, FL FR RL RR, while any is worn.
    pub wheels: Option<[u8; 4]>,
    /// What is known of it (`flag`).
    pub flags: u32,
    /// A Sentinel's nozzles firing (`THRUST_*`).
    pub jets: u8,
    /// A helicopter's rotor speed, a share of its governed speed.
    pub rotor: Option<f64>,
    /// What it rolls on, or the water its hull is in.
    pub ground: Ground,
    /// Its hull's underside over the ground under it, metres; infinite with no ground under it.
    pub clearance: f64,
}

impl Vehicle {
    /// Whether it is on the ground, not flying: its wheels touching, or for a kind with none its hull
    /// within `DOWN` of the ground, or afloat.
    pub fn grounded(&self) -> bool {
        let down = if self.flags & flag::WHEELED != 0 { self.flags & flag::TOUCHING != 0 } else { self.clearance < DOWN };
        down || self.ground == Ground::Water
    }

    /// How it moves and what state it is in, for its revs and mix.
    pub fn input(&self) -> revs::SoundInput {
        revs::SoundInput {
            speed: self.speed,
            accel: self.accel,
            climb: self.climb,
            throttle: self.throttle,
            powered: self.flags & flag::POWERED != 0,
            hp: self.hp,
            max_hp: self.max_hp,
            slip: self.slip,
            ground: self.ground,
            grounded: self.grounded(),
            submerged: self.flags & flag::SUBMERGED != 0,
            yaw_rate: self.yaw_rate,
            wheels: self.wheels.map(|wheels| wheels.map(f64::from)),
            cut: self.flags & flag::CUT != 0,
            jets: self.jets,
            rotor: self.rotor,
        }
    }
}

/// How a running voice should sound now: what `revs::mix_of` gave, with the Doppler shift on its revs
/// and beat, and where it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tune {
    /// The engine's revs, rpm, how hard it pulls, 0..1, and its layer's level.
    pub rpm: f32,
    pub load: f32,
    pub engine: f32,
    /// What of the engine is let through: 1, or less while it cuts out or stutters (the Quest's level
    /// for the events the browser draws as envelopes of its own).
    pub stutter: f32,
    /// Beats a second of the blades or the tracks, how loud, and their tone as a share of the kind's.
    pub chop: f32,
    pub chop_level: f32,
    pub chop_tone: f32,
    /// Tyre squeal, level and Hz; the ground's roll, level and cut-off, Hz.
    pub squeal: f32,
    pub squeal_hz: f32,
    pub ground: f32,
    pub ground_hz: f32,
    /// The crunch under it.
    pub grit: Grit,
    /// A dying engine's hiss, the grind of a bad wheel or a scrape, and a fire's crackle (the Quest's
    /// level), levels.
    pub hiss: f32,
    pub grind: f32,
    pub fire: f32,
    /// Where it is, metres, or nothing for the listener's own, heard in their seat.
    pub at: Option<[f64; 3]>,
}

impl Tune {
    /// Silent, as a voice starts before its first tune.
    pub const QUIET: Tune = Tune {
        rpm: 0.0,
        load: 0.0,
        engine: 0.0,
        stutter: 1.0,
        chop: 0.0,
        chop_level: 0.0,
        chop_tone: 1.0,
        squeal: 0.0,
        squeal_hz: 1200.0,
        ground: 0.0,
        ground_hz: 600.0,
        grit: Grit::SILENT,
        hiss: 0.0,
        grind: 0.0,
        fire: 0.0,
        at: None,
    };
}

/// One vehicle's voice this frame.
#[derive(Clone, Copy, Debug)]
pub struct Voice {
    pub id: u32,
    pub kind: u8,
    /// What to do with it (`heard`).
    pub flags: u32,
    pub tune: Tune,
    /// The level a crackle starts at, with `heard::CRACKLE`.
    pub crackle: f32,
}

/// What was heard in a frame.
pub struct Heard<'a> {
    pub voices: &'a [Voice],
    pub held: &'a [HeldSound],
}

/// A voice kept running from frame to frame: how it was made, and its engine's cuts and fire.
#[derive(Clone, Copy, Debug)]
struct Running {
    own: bool,
    /// The kind it was made as: a machine that folds into another kind has that kind's engine.
    kind: u8,
    /// The blip switch's state, and when it next fires through.
    cut: bool,
    next_blip: f64,
    /// When a hurt engine last dropped out, to catch again from.
    dropped: Option<f64>,
    /// The Quest's levels of the engine let through and of the fire.
    stutter: f32,
    fire: f32,
}

impl Running {
    fn new(own: bool, kind: u8) -> Self {
        Self { own, kind, cut: false, next_blip: 0.0, dropped: None, stutter: 1.0, fire: 0.0 }
    }
}

/// A projectile in flight reported this frame.
#[derive(Clone, Copy, Debug)]
struct Flying {
    id: u32,
    sound: Sound,
    at: [f64; 3],
    velocity: [f64; 3],
}

/// How a head carried about moves, followed from where it is each frame: the velocity to hear it
/// by, m/s, smoothed, with a jump (a respawn, a seat changed) taken as no speed at all. For an ear
/// that is the head itself, as the Quest's is, not a camera swung round the player.
#[derive(Clone, Copy, Debug, Default)]
pub struct Follow {
    /// Where it was last frame, metres.
    last: Option<[f64; 3]>,
    /// Its velocity, m/s, smoothed.
    velocity: [f64; 3],
}

impl Follow {
    /// Follows it to `at`, `dt` seconds on, and gives its velocity, m/s.
    pub fn follow(&mut self, at: [f64; 3], dt: f64) -> [f64; 3] {
        let dt = dt.max(1e-4);
        if let Some(last) = self.last {
            let raw: [f64; 3] = std::array::from_fn(|k| (at[k] - last[k]) / dt);
            if dot(raw, raw).sqrt() < JUMP {
                let blend = (dt * SMOOTHING).min(1.0);
                self.velocity = std::array::from_fn(|k| self.velocity[k] + (raw[k] - self.velocity[k]) * blend);
            }
        }
        self.last = Some(at);
        self.velocity
    }
}

/// Everything heard of the vehicles and of what flies, followed from frame to frame.
pub struct Audible {
    /// What was reported since the last `hear`.
    vehicles: Vec<Vehicle>,
    flying: Vec<Flying>,
    sirens: Vec<u32>,
    raids: Vec<(u8, [f64; 3])>,
    scraped: Vec<u32>,
    /// The places bombers are on their way to, and since when, on `clock`.
    raided: Vec<(u8, f64)>,
    /// Each heard engine's revs, until it is out of earshot.
    revs: HashMap<u32, revs::Revs>,
    /// Until when each vehicle that scraped something grinds, on `clock`.
    scrapes: HashMap<u32, f64>,
    /// The voices running.
    running: HashMap<u32, Running>,
    /// The held sounds running, and how each sounds.
    holding: Vec<(u32, Sound)>,
    /// Seconds since it was made, the sum of every `hear`'s `dt`.
    clock: f64,
    seed: u32,
    /// The listener's velocity this frame, m/s, as its client told it.
    listener_velocity: [f64; 3],
    /// What the last `hear` made, kept for the next so it makes no garbage.
    voices: Vec<Voice>,
    held: Vec<HeldSound>,
    order: Vec<(f64, usize)>,
    chosen: Vec<u32>,
    kept: Vec<(u32, Sound)>,
}

impl Default for Audible {
    fn default() -> Self {
        Self::new()
    }
}

/// The dot product.
fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

impl Audible {
    pub fn new() -> Self {
        Self {
            vehicles: Vec::new(),
            flying: Vec::new(),
            sirens: Vec::new(),
            raids: Vec::new(),
            scraped: Vec::new(),
            raided: Vec::new(),
            revs: HashMap::new(),
            scrapes: HashMap::new(),
            running: HashMap::new(),
            holding: Vec::new(),
            clock: 0.0,
            seed: 0x9e37_79b9,
            listener_velocity: [0.0; 3],
            voices: Vec::new(),
            held: Vec::new(),
            order: Vec::new(),
            chosen: Vec::new(),
            kept: Vec::new(),
        }
    }

    /// Reports `vehicle` for this frame.
    pub fn vehicle(&mut self, vehicle: Vehicle) {
        self.vehicles.push(vehicle);
    }

    /// Reports projectile `id` of `kind` (`PROJECTILE_*`) at `at` going `velocity`, m/s, this frame.
    pub fn projectile(&mut self, id: u32, kind: u8, at: [f64; 3], velocity: [f64; 3]) {
        if let Some(sound) = flights::of(kind) {
            self.flying.push(Flying { id, sound, at, velocity });
        }
    }

    /// Vehicle `id`, reported this frame, has its siren on: heard from it, at its velocity.
    pub fn siren(&mut self, id: u32) {
        self.sirens.push(id);
    }

    /// Bombers are on their way to place `n` of the battle this frame, whose siren is up on the flagpole that stands at `foot`: it
    /// wails for `AIR_RAID_LASTS` seconds from when it was first so.
    pub fn air_raid(&mut self, n: u8, foot: [f64; 3]) {
        self.raids.push((n, [foot[0], foot[1] + f64::from(crate::flag::POLE), foot[2]]));
    }

    /// Vehicle `id` scrapes something: it grinds, running or not, for `SCRAPE` seconds from this frame.
    pub fn scrape(&mut self, id: u32) {
        self.scraped.push(id);
    }

    /// Vehicle `id` is gone: its client has stopped its voice, and nothing of it is kept. A siren of
    /// it, no longer reported, is let go by the next `hear`.
    pub fn forget(&mut self, id: u32) {
        self.revs.remove(&id);
        self.scrapes.remove(&id);
        self.running.remove(&id);
    }

    /// Forgets everything: its client has stopped every sound.
    pub fn clear(&mut self) {
        self.vehicles.clear();
        self.flying.clear();
        self.sirens.clear();
        self.raids.clear();
        self.raided.clear();
        self.scraped.clear();
        self.revs.clear();
        self.scrapes.clear();
        self.running.clear();
        self.holding.clear();
        self.listener_velocity = [0.0; 3];
    }

    /// Seconds since it was made.
    pub fn clock(&self) -> f64 {
        self.clock
    }

    /// The next of the chance, 0 to 1.
    fn chance(&mut self) -> f64 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        f64::from(self.seed) / f64::from(u32::MAX)
    }

    /// Hears what was reported since the last `hear`, `dt` seconds on, by a head at `ear` going
    /// `velocity`, m/s, for the Doppler shift: the vehicles' voices and the held sounds, each to
    /// start, go on as told, or stop. The velocity is what carries the listener (their seat's
    /// vehicle, their body, or a head followed by `Follow`), never how a camera swung round them
    /// moves, or every sound heard would rise and fall as the view turns.
    pub fn hear(&mut self, ear: [f64; 3], velocity: [f64; 3], dt: f64) -> Heard<'_> {
        let dt = dt.max(1e-4);
        self.clock += dt;
        self.listener_velocity = velocity;
        for id in std::mem::take(&mut self.scraped) {
            self.scrapes.insert(id, self.clock + SCRAPE);
        }
        self.voices.clear();
        self.held.clear();
        self.engines(ear, dt);
        self.flights(ear);
        self.vehicles.clear();
        self.flying.clear();
        self.sirens.clear();
        self.raids.clear();
        let clock = self.clock;
        self.scrapes.retain(|_, until| *until > clock);
        Heard { voices: &self.voices, held: &self.held }
    }

    /// How fast a sound at `at` going `velocity`, `distance` metres from `ear`, closes on the
    /// listener, m/s.
    fn closing(&self, ear: [f64; 3], at: [f64; 3], velocity: [f64; 3], distance: f64) -> f64 {
        let away: [f64; 3] = std::array::from_fn(|k| (ear[k] - at[k]) / distance);
        dot(std::array::from_fn(|k| velocity[k] - self.listener_velocity[k]), away)
    }
}
