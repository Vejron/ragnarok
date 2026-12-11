//! Sounds that last while what makes them does: a rocket's motor roaring, a shell's whistle, a
//! falling bomb's whistle dropping with it, and a siren's hi-lo. The browser's `FlightVoice` and
//! `SirenVoice` (`client/src/vehicleaudio.ts`): the game thread follows each and says how it should
//! sound (`Flights::hear`); the mixer makes it ([`Held`]).

use std::collections::HashMap;

use shared::protocol::*;

use crate::hum::{Svf, tuning};
use crate::sound::{Ear, RATE, Sound, placed_as};

/// How far a projectile in flight is heard, metres, and how many at once, the nearest.
pub const FLIGHT_HEARING: f32 = 200.0;
const MOST_FLIGHTS: usize = 4;
/// How far a siren is heard, metres, and how many at once.
pub const SIREN_HEARING: f32 = 250.0;
const MOST_SIRENS: usize = 3;
/// The two tones of a hi-lo siren, Hz, a fourth apart, and how long each is held, seconds.
const SIREN_TONES: [f32; 2] = [435.0, 580.0];
const SIREN_TONE_TIME: f64 = 0.55;
/// How loud a siren is at the vehicle, where an engine's level is 0.4 or so.
const SIREN_LEVEL: f32 = 0.3;
/// A siren's square wave has its edge taken off by a low-pass at this, Hz.
const SIREN_EDGE: f32 = 1800.0;
const SPEED_OF_SOUND: f64 = 343.0;
/// Seconds over which what is seen of a thing's speed is smoothed, and a speed past which a change
/// of place is taken as a jump, not a move, m/s.
const SMOOTHING: f64 = 0.1;
const JUMP: f64 = 1500.0;
/// Seconds a held sound takes to fade once let go, as a time constant, and until it is dropped.
const FADE: f32 = 0.04;
const FADE_GONE: f32 = 0.3;

/// How a held sound sounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A rocket's or a torpedo's motor: wide noise.
    Motor,
    /// A shell's whistle as it comes, little once past.
    Whistle,
    /// A dropped bomb's whistle, falling as it does.
    Bomb,
    /// A siren's hi-lo.
    Siren,
}

/// How a `PROJECTILE_*` is heard in flight, or nothing for one that is silent (a grenade, a golf
/// ball): the browser's `flightOf`.
pub fn of(projectile: u8) -> Option<Kind> {
    match projectile {
        PROJECTILE_ROCKET | PROJECTILE_TORPEDO => Some(Kind::Motor),
        PROJECTILE_BOMB => Some(Kind::Bomb),
        PROJECTILE_SHELL | PROJECTILE_CANNON | PROJECTILE_CANNON_AP | PROJECTILE_HE | PROJECTILE_ROTARY | PROJECTILE_MORTAR | PROJECTILE_AMV_BOMB | PROJECTILE_BALL => Some(Kind::Whistle),
        _ => None,
    }
}

/// The tone a hi-lo siren sounds at `t` seconds, Hz: the low one first.
fn siren_tone(t: f64) -> f32 {
    SIREN_TONES[(t / SIREN_TONE_TIME).floor() as usize % 2]
}

/// Something heard this frame: a projectile or a vehicle with its siren on.
#[derive(Clone, Copy, Debug)]
pub struct Source {
    pub id: u32,
    pub kind: Kind,
    /// Where it is, metres.
    pub at: [f64; 3],
}

/// How a held sound should sound now: where it is, its pitch, Hz, and how loud at its source.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Told {
    pub at: [f64; 3],
    pub hz: f32,
    pub level: f32,
}

/// How `kind` sounds `distance` metres off, closing on the listener at `closing` m/s and `above`
/// metres over them, `flicker` 0 to 1 a draw of chance; at `now` seconds, for a siren's tone.
fn told(kind: Kind, at: [f64; 3], distance: f64, closing: f64, above: f64, flicker: f32, now: f64) -> Told {
    let near = (1.0 - distance as f32 / FLIGHT_HEARING).max(0.0);
    let doppler = |most: f64, low: f64, high: f64| (SPEED_OF_SOUND / (SPEED_OF_SOUND - closing.min(most))).clamp(low, high) as f32;
    let (hz, level) = match kind {
        Kind::Motor => (1400.0 * doppler(300.0, 0.6, 1.6), 0.45 * near * (0.85 + 0.15 * flicker)),
        Kind::Bomb => ((500.0 + above.clamp(0.0, 120.0) as f32 * 14.0) * doppler(300.0, 0.6, 1.6), 0.3 * near),
        Kind::Whistle => (1100.0 * doppler(300.0, 0.6, 1.6), 0.28 * near * near * if closing > 0.0 { 1.0 } else { 0.4 }),
        Kind::Siren => (siren_tone(now) * doppler(250.0, 0.8, 1.25), SIREN_LEVEL),
    };
    Told { at, hz, level }
}

/// What the game thread follows of the held sounds.
#[derive(Default)]
pub struct Flights {
    /// Where each thing was last frame, and how fast it moves, m/s.
    followed: HashMap<u32, ([f64; 3], [f64; 3])>,
    listener: Option<([f64; 3], [f64; 3])>,
    /// The ones the mixer holds now.
    holding: Vec<u32>,
    clock: f64,
    seed: u32,
}

impl Flights {
    /// The next of the chance, 0 to 1.
    fn chance(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.seed >> 8) as f32 / (1u32 << 24) as f32
    }

    /// Hears what is in flight and the sirens on this frame, `seconds` after the frame before: the
    /// nearest few of each are held, how they sound told, and the rest let go.
    pub fn hear(&mut self, sound: &mut Sound, sources: &[Source], seconds: f32) {
        let dt = f64::from(seconds).max(1e-4);
        self.clock += dt;
        let blend = (dt / SMOOTHING).min(1.0);
        let ear = sound.ear().position;
        let followed = |last: Option<([f64; 3], [f64; 3])>, at: [f64; 3]| -> ([f64; 3], [f64; 3]) {
            let Some((was, velocity)) = last else { return (at, [0.0; 3]) };
            let raw: [f64; 3] = std::array::from_fn(|k| (at[k] - was[k]) / dt);
            if raw.iter().map(|v| v * v).sum::<f64>().sqrt() > JUMP {
                return (at, velocity);
            }
            (at, std::array::from_fn(|k| velocity[k] + (raw[k] - velocity[k]) * blend))
        };
        self.listener = Some(followed(self.listener, ear));
        let listener_velocity = self.listener.map_or([0.0; 3], |(_, velocity)| velocity);
        self.followed.retain(|id, _| sources.iter().any(|source| source.id == *id));
        let mut heard: Vec<(f64, Source, [f64; 3])> = Vec::new();
        for source in sources {
            let now = followed(self.followed.get(&source.id).copied(), source.at);
            self.followed.insert(source.id, now);
            let distance = (0..3).map(|k| (source.at[k] - ear[k]).powi(2)).sum::<f64>().sqrt();
            let reach = if source.kind == Kind::Siren { SIREN_HEARING } else { FLIGHT_HEARING };
            if distance <= f64::from(reach) {
                heard.push((distance, *source, now.1));
            }
        }
        heard.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (mut flights, mut sirens) = (0, 0);
        let mut kept = Vec::with_capacity(MOST_FLIGHTS + MOST_SIRENS);
        for (distance, source, velocity) in heard {
            let count = if source.kind == Kind::Siren { &mut sirens } else { &mut flights };
            if *count >= if source.kind == Kind::Siren { MOST_SIRENS } else { MOST_FLIGHTS } {
                continue;
            }
            *count += 1;
            let away: [f64; 3] = if distance > 0.5 { std::array::from_fn(|k| (ear[k] - source.at[k]) / distance) } else { [0.0; 3] };
            let closing: f64 = (0..3).map(|k| (velocity[k] - listener_velocity[k]) * away[k]).sum();
            let flicker = self.chance();
            sound.hold(source.id, source.kind, told(source.kind, source.at, distance, closing, source.at[1] - ear[1], flicker, self.clock));
            kept.push(source.id);
        }
        for id in self.holding.drain(..) {
            if !kept.contains(&id) {
                sound.release(id);
            }
        }
        self.holding = kept;
    }
}

/// A held sound in the mixer.
pub struct Held {
    pub id: u32,
    kind: Kind,
    pub told: Told,
    /// Its pitch and level now, eased towards what it is told.
    hz: f32,
    level: f32,
    /// How loud in each ear, now and as the head is now, and each ear's air low-pass.
    gain: [f32; 2],
    aim: [f32; 2],
    pole: f32,
    air: [f32; 2],
    filter: Svf,
    phase: f32,
    seed: u32,
    /// Seconds since it was let go, once it has been.
    pub fading: Option<f32>,
}

impl Held {
    pub fn new(id: u32, kind: Kind, told: Told, ear: &Ear) -> Self {
        let mut held = Self { id, kind, told, hz: told.hz, level: 0.0, gain: [0.0; 2], aim: [0.0; 2], pole: 1.0, air: [0.0; 2], filter: Svf::default(), phase: 0.0, seed: id.wrapping_mul(2_654_435_761) | 1, fading: None };
        held.place(ear);
        held.gain = held.aim;
        held
    }

    /// Whether it has faded away.
    pub fn done(&self) -> bool {
        self.fading.is_some_and(|faded| faded > FADE_GONE)
    }

    fn place(&mut self, ear: &Ear) {
        let reach = if self.kind == Kind::Siren { SIREN_HEARING } else { FLIGHT_HEARING };
        match placed_as(ear, self.told.at, reach * 1.1, false) {
            Some(heard) => {
                self.aim = heard.gain;
                self.pole = 1.0 - (-std::f32::consts::TAU * heard.cut.min(20_000.0) / RATE as f32).exp();
            }
            None => self.aim = [0.0; 2],
        }
    }

    /// Adds the next of it to `out`, left and right in turn, for the head at `ear`.
    pub fn add(&mut self, ear: &Ear, out: &mut [f32]) {
        self.place(ear);
        let frames = out.len() / 2;
        let block = frames as f32 / RATE as f32;
        let share = |seconds: f32| 1.0 - (-block / seconds).exp();
        let (hz_ease, level_to) = match self.fading.as_mut() {
            Some(faded) => {
                *faded += block;
                (0.03, 0.0)
            }
            None => (if self.kind == Kind::Siren { 0.01 } else { 0.03 }, self.told.level),
        };
        self.hz += (self.told.hz - self.hz) * share(hz_ease);
        let from = self.level;
        self.level += (level_to - self.level) * share(if self.fading.is_some() { FADE } else { 0.05 });
        let glide = 1.0 - (-1.0 / (0.005 * RATE as f32)).exp();
        let (f, q) = match self.kind {
            Kind::Siren => (tuning(SIREN_EDGE, RATE as f32), std::f32::consts::SQRT_2),
            Kind::Motor => (tuning(self.hz, RATE as f32), 1.0 / 0.8),
            Kind::Whistle | Kind::Bomb => (tuning(self.hz, RATE as f32), 1.0 / 6.0),
        };
        let step = self.hz / RATE as f32;
        for (n, frame) in out.chunks_exact_mut(2).enumerate() {
            let source = if self.kind == Kind::Siren {
                self.phase = (self.phase + step).fract();
                if self.phase < 0.5 { 1.0 } else { -1.0 }
            } else {
                self.seed ^= self.seed << 13;
                self.seed ^= self.seed >> 17;
                self.seed ^= self.seed << 5;
                self.seed as f32 / u32::MAX as f32 * 2.0 - 1.0
            };
            let (low, band, _) = self.filter.run(source, f, q);
            // The band-pass is taken at its peak as loud as what goes in, as the browser's is.
            let shaped = if self.kind == Kind::Siren { low } else { band * q };
            let level = from + (self.level - from) * (n as f32 / frames as f32);
            for (ear, sample) in frame.iter_mut().enumerate() {
                self.gain[ear] += (self.aim[ear] - self.gain[ear]) * glide;
                self.air[ear] += self.pole * (shaped - self.air[ear]);
                *sample += self.air[ear] * level * self.gain[ear];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shell_whistles_higher_and_louder_coming_than_going_and_a_bomb_drops_in_pitch_as_it_falls() {
        let at = [0.0, 0.0, -50.0];
        let coming = told(Kind::Whistle, at, 50.0, 250.0, 0.0, 0.5, 0.0);
        let going = told(Kind::Whistle, at, 50.0, -250.0, 0.0, 0.5, 0.0);
        assert!(coming.hz > going.hz && coming.level > going.level * 2.0, "{coming:?} {going:?}");
        assert_eq!(told(Kind::Whistle, at, 250.0, 0.0, 0.0, 0.5, 0.0).level, 0.0, "past its hearing");
        let high = told(Kind::Bomb, at, 50.0, 0.0, 100.0, 0.5, 0.0);
        let low = told(Kind::Bomb, at, 50.0, 0.0, 10.0, 0.5, 0.0);
        assert!(high.hz > low.hz * 2.0);
        assert_eq!(of(PROJECTILE_GRENADE), None);
        assert_eq!(of(PROJECTILE_ROCKET), Some(Kind::Motor));
    }

    #[test]
    fn a_siren_goes_hi_and_lo_and_is_heard_from_where_it_is_until_it_fades_once_let_go() {
        assert_eq!([siren_tone(0.1), siren_tone(0.6), siren_tone(1.2)], [435.0, 580.0, 435.0]);
        let ear = Ear { position: [0.0; 3], right: [1.0, 0.0, 0.0], ahead: [0.0, 0.0, -1.0] };
        let mut siren = Held::new(7, Kind::Siren, told(Kind::Siren, [20.0, 0.0, 0.0], 20.0, 0.0, 0.0, 0.5, 0.0), &ear);
        let mut out = vec![0.0f32; 9600];
        siren.add(&ear, &mut out);
        let ears = |out: &[f32]| [0, 1].map(|ear| out.iter().skip(ear).step_by(2).map(|s| s * s).sum::<f32>());
        let [left, right] = ears(&out);
        assert!(right > left * 4.0 && right > 1.0, "from the right: {left} {right}");
        siren.fading = Some(0.0);
        for _ in 0..10 {
            out.fill(0.0);
            siren.add(&ear, &mut out);
        }
        assert!(siren.done() && ears(&out)[1] < 1e-4);
    }
}
