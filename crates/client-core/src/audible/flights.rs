//! Sounds that last while what makes them does: a rocket's motor roaring, a shell's whistle, a falling
//! bomb's whistle dropping with it, and a siren's hi-lo. The nearest few of each are held, each told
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
}

impl Sound {
    /// Its number in a record: 0 motor, 1 whistle, 2 bomb, 3 siren.
    pub fn index(self) -> u8 {
        match self {
            Sound::Motor => 0,
            Sound::Whistle => 1,
            Sound::Bomb => 2,
            Sound::Siren => 3,
        }
    }
}

/// How a `PROJECTILE_*` is heard in flight, or nothing for one that is silent (a grenade, a golf
/// ball).
pub fn of(projectile: u8) -> Option<Sound> {
    match projectile {
        PROJECTILE_ROCKET | PROJECTILE_TORPEDO => Some(Sound::Motor),
        PROJECTILE_BOMB => Some(Sound::Bomb),
        PROJECTILE_SHELL | PROJECTILE_CANNON | PROJECTILE_CANNON_AP | PROJECTILE_HE | PROJECTILE_ROTARY | PROJECTILE_MORTAR | PROJECTILE_AMV_BOMB | PROJECTILE_BALL => Some(Sound::Whistle),
        _ => None,
    }
}

/// The tone a hi-lo siren sounds at `t` seconds, Hz: the low one first.
pub fn siren_tone(t: f64) -> f32 {
    SIREN_TONES[(t / SIREN_TONE_TIME).floor() as usize % 2]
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
/// metres over them, `flicker` 0 to 1 a draw of chance; at `now` seconds, for a siren's tone.
pub fn told(sound: Sound, at: [f64; 3], distance: f64, closing: f64, above: f64, flicker: f64, now: f64) -> Told {
    let near = (1.0 - distance / FLIGHT_HEARING).max(0.0);
    let doppler = |most: f64, low: f64, high: f64| (SPEED_OF_SOUND / (SPEED_OF_SOUND - closing.min(most))).clamp(low, high);
    let (hz, level) = match sound {
        Sound::Motor => (1400.0 * doppler(300.0, 0.6, 1.6), 0.45 * near * (0.85 + 0.15 * flicker)),
        Sound::Bomb => ((500.0 + above.clamp(0.0, 120.0) * 14.0) * doppler(300.0, 0.6, 1.6), 0.3 * near),
        Sound::Whistle => (1100.0 * doppler(300.0, 0.6, 1.6), 0.28 * near * near * if closing > 0.0 { 1.0 } else { 0.4 }),
        Sound::Siren => (f64::from(siren_tone(now)) * doppler(250.0, 0.8, 1.25), f64::from(SIREN_LEVEL)),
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
