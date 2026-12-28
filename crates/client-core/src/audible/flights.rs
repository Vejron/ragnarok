//! Sounds that last while what makes them does: a rocket's motor roaring, a shell's whistle, a falling
//! bomb's whistle dropping with it, a siren's hi-lo and the wail over an airfield that bombers are on their
//! way to. The nearest few of each are held, each told
//! every frame where it is, how high and how loud (`Told`); the browser's `FlightVoice` and
//! `SirenVoice` and the Quest's `flights::Held` make them.

use shared::protocol::*;

use super::{Audible, HeldSound as Held, SPEED_OF_SOUND, dot, heard};

/// How far a projectile in flight is heard, metres, and how many at once, the nearest.
pub const FLIGHT_HEARING: f64 = 200.0;
pub const MAX_FLIGHTS: usize = 4;
/// How far a siren is heard, metres, and how many at once.
pub const SIREN_HEARING: f64 = 250.0;
pub const MAX_SIRENS: usize = 3;
/// The two tones of a hi-lo siren, Hz, a fourth apart, and how long each is held, seconds.
pub const SIREN_TONES: [f32; 2] = [435.0, 580.0];
pub const SIREN_TONE_TIME: f64 = 0.55;
/// How loud a siren is at the vehicle, where an engine's level is 0.4 or so: it carries over one
/// without drowning it.
pub const SIREN_LEVEL: f32 = 0.3;

/// How far the siren of an airfield is heard, metres, and how loud it is, about the same all over the field.
pub const AIR_RAID_HEARING: f64 = 900.0;
const AIR_RAID_LEVEL: f64 = 0.17;
/// Its wail, the lowest and the highest tone, Hz, how long it takes to go up and down again, and how long it goes on
/// for once bombers are on their way, seconds: long enough to be told and to take cover.
pub const AIR_RAID_TONES: [f64; 2] = [190.0, 430.0];
const AIR_RAID_WAIL: f64 = 7.0;
pub const AIR_RAID_LASTS: f64 = 38.0;
/// The ids they are held by: those of the battle's places from here, past every vehicle's.
const AIR_RAID_IDS: u32 = u32::MAX - 255;

/// How a held sound sounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sound {
    /// A rocket's or a torpedo's motor: wide noise.
    Motor,
    /// A shell's whistle as it comes, little once past.
    Whistle,
    /// A dropped bomb's whistle, falling as it does.
    Bomb,
    /// A siren's hi-lo.
    Siren,
    /// The wail of an airfield's siren.
    AirRaid,
}

impl Sound {
    /// Its number in a record: 0 motor, 1 whistle, 2 bomb, 3 siren, 4 air raid.
    pub fn index(self) -> u8 {
        match self {
            Sound::Motor => 0,
            Sound::Whistle => 1,
            Sound::Bomb => 2,
            Sound::Siren => 3,
            Sound::AirRaid => 4,
        }
    }
}

/// How a `PROJECTILE_*` is heard in flight, or nothing for one that is silent (a grenade, a golf
/// ball).
pub fn of(projectile: u8) -> Option<Sound> {
    match projectile {
        PROJECTILE_ROCKET | PROJECTILE_TORPEDO => Some(Sound::Motor),
        PROJECTILE_BOMB => Some(Sound::Bomb),
        PROJECTILE_SHELL | PROJECTILE_CANNON | PROJECTILE_CANNON_AP | PROJECTILE_HE | PROJECTILE_ROTARY | PROJECTILE_MORTAR | PROJECTILE_AMV_BOMB => Some(Sound::Whistle),
        _ => None,
    }
}

/// The tone a hi-lo siren sounds at `t` seconds, Hz: the low one first.
pub fn siren_tone(t: f64) -> f32 {
    SIREN_TONES[(t / SIREN_TONE_TIME).floor() as usize % 2]
}

/// The tone an airfield's siren sounds `t` seconds into its wail, Hz: up, and down again.
pub fn wail(t: f64) -> f64 {
    let [low, high] = AIR_RAID_TONES;
    low + (high - low) * (0.5 - 0.5 * (t / AIR_RAID_WAIL * std::f64::consts::TAU).cos())
}

/// How a held sound should sound now: where it is, its pitch, Hz, and how loud at its source.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Told {
    pub at: [f64; 3],
    pub hz: f32,
    pub level: f32,
}

/// A held sound this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeldSound {
    pub id: u32,
    pub sound: Sound,
    /// `heard::START` or `heard::STOP`, or neither.
    pub flags: u32,
    pub told: Told,
}

/// How `sound` sounds `distance` metres off, closing on the listener at `closing` m/s and `above`
/// metres over them, `flicker` 0 to 1 a draw of chance; at `now` seconds, for a siren's tone: by the clock, or
/// for an airfield's since it began.
pub fn told(sound: Sound, at: [f64; 3], distance: f64, closing: f64, above: f64, flicker: f64, now: f64) -> Told {
    let near = (1.0 - distance / FLIGHT_HEARING).max(0.0);
    let doppler = |most: f64, low: f64, high: f64| (SPEED_OF_SOUND / (SPEED_OF_SOUND - closing.min(most))).clamp(low, high);
    let (hz, level) = match sound {
        Sound::Motor => (1400.0 * doppler(300.0, 0.6, 1.6), 0.45 * near * (0.85 + 0.15 * flicker)),
        Sound::Bomb => ((500.0 + above.clamp(0.0, 120.0) * 14.0) * doppler(300.0, 0.6, 1.6), 0.3 * near),
        Sound::Whistle => (1100.0 * doppler(300.0, 0.6, 1.6), 0.28 * near * near * if closing > 0.0 { 1.0 } else { 0.4 }),
        Sound::Siren => (f64::from(siren_tone(now)) * doppler(250.0, 0.8, 1.25), f64::from(SIREN_LEVEL)),
        // Its level makes up for what both clients take off for the distance (8 m halved at 13 m and so on, to 250 m), so
        // that it is heard all over the field, and dies away towards where it is no longer.
        Sound::AirRaid => (wail(now), AIR_RAID_LEVEL * (1.0 - distance / AIR_RAID_HEARING).max(0.0) * (1.0 + 0.2 * (distance.clamp(8.0, 250.0) - 8.0))),
    };
    Told { at, hz: hz as f32, level: level as f32 }
}

impl Audible {
    /// Hears what is in flight and the sirens on this frame: the nearest few of each held, how they
    /// sound told, and the rest let go.
    pub(super) fn flights(&mut self, ear: [f64; 3]) {
        self.kept.clear();
        // Projectiles first, then sirens, each the nearest few.
        self.order.clear();
        for (index, flying) in self.flying.iter().enumerate() {
            let to: [f64; 3] = std::array::from_fn(|k| flying.at[k] - ear[k]);
            let distance = dot(to, to).sqrt();
            if distance <= FLIGHT_HEARING {
                self.order.push((distance, index));
            }
        }
        self.order.sort_by(|a, b| a.0.total_cmp(&b.0));
        for rank in 0..self.order.len().min(MAX_FLIGHTS) {
            let (distance, index) = self.order[rank];
            let flying = self.flying[index];
            let closing = if distance > 0.5 { self.closing(ear, flying.at, flying.velocity, distance) } else { 0.0 };
            let flicker = if flying.sound == Sound::Motor { self.chance() } else { 0.5 };
            let told = told(flying.sound, flying.at, distance, closing, flying.at[1] - ear[1], flicker, self.clock);
            self.keep(flying.id, flying.sound, told);
        }
        self.order.clear();
        for (index, &id) in self.sirens.iter().enumerate() {
            let Some(vehicle) = self.vehicles.iter().find(|vehicle| vehicle.id == id) else { continue };
            let to: [f64; 3] = std::array::from_fn(|k| vehicle.at[k] - ear[k]);
            let distance = dot(to, to).sqrt();
            if distance <= SIREN_HEARING {
                self.order.push((distance, index));
            }
        }
        self.order.sort_by(|a, b| a.0.total_cmp(&b.0));
        for rank in 0..self.order.len().min(MAX_SIRENS) {
            let (distance, index) = self.order[rank];
            let id = self.sirens[index];
            let Some(vehicle) = self.vehicles.iter().find(|vehicle| vehicle.id == id).copied() else { continue };
            let closing = if distance > 0.5 { self.closing(ear, vehicle.at, vehicle.velocity, distance) } else { 0.0 };
            let told = told(Sound::Siren, vehicle.at, distance, closing, 0.0, 0.5, self.clock);
            self.keep(id, Sound::Siren, told);
        }
        // The airfields that bombers are on their way to, each until its siren has gone on for long enough.
        self.raided.retain(|(place, _)| self.raids.iter().any(|(told, _)| told == place));
        for index in 0..self.raids.len() {
            let (place, at) = self.raids[index];
            if self.raided.iter().all(|&(known, _)| known != place) {
                self.raided.push((place, self.clock));
            }
            let since = self.raided.iter().find(|&&(known, _)| known == place).map_or(0.0, |&(_, from)| self.clock - from);
            let to: [f64; 3] = std::array::from_fn(|k| at[k] - ear[k]);
            let distance = dot(to, to).sqrt();
            if since < AIR_RAID_LASTS && distance <= AIR_RAID_HEARING {
                self.keep(AIR_RAID_IDS + u32::from(place), Sound::AirRaid, told(Sound::AirRaid, at, distance, 0.0, 0.0, 0.5, since));
            }
        }
        // Those no longer held are let go.
        for &(id, sound) in &self.holding {
            if !self.kept.contains(&(id, sound)) {
                self.held.push(Held { id, sound, flags: heard::STOP, told: Told { at: [0.0; 3], hz: 0.0, level: 0.0 } });
            }
        }
        std::mem::swap(&mut self.holding, &mut self.kept);
    }

    /// Holds `id` this frame, sounding as `told`.
    fn keep(&mut self, id: u32, sound: Sound, told: Told) {
        let flags = if self.holding.contains(&(id, sound)) { 0 } else { heard::START };
        self.kept.push((id, sound));
        self.held.push(Held { id, sound, flags, told });
    }
}
