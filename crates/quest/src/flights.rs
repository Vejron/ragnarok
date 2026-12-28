//! Sounds that last while what makes them does, in the mixer: a rocket's motor roaring, a shell's
//! whistle, a falling bomb's whistle dropping with it, a siren's hi-lo and an airfield's wail. Which are heard and how
//! each should sound is `client_core::audible`'s (`HeldSound`), as the browser's; the mixer makes each
//! as the browser's `FlightVoice` and `SirenVoice` do ([`Held`]).

use client_core::audible::flights::{AIR_RAID_HEARING, FLIGHT_HEARING, SIREN_HEARING};
use client_core::audible::{Sound as Kind, Told};

use crate::hum::{Svf, tuning};
use crate::sound::{Ear, RATE, placed_as};

/// A siren's square wave has its edge taken off by a low-pass at this, Hz, and an airfield's saw by one at this.
const SIREN_EDGE: f32 = 1800.0;
const AIR_RAID_EDGE: f32 = 1300.0;
/// Seconds a held sound takes to fade once let go, as a time constant, and until it is dropped.
const FADE: f32 = 0.04;
const FADE_GONE: f32 = 0.3;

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

    /// Whether it is a tone, and not noise.
    fn sings(&self) -> bool {
        matches!(self.kind, Kind::Siren | Kind::AirRaid)
    }

    fn place(&mut self, ear: &Ear) {
        let reach = match self.kind {
            Kind::Siren => SIREN_HEARING,
            Kind::AirRaid => AIR_RAID_HEARING,
            Kind::Motor | Kind::Whistle | Kind::Bomb => FLIGHT_HEARING,
        } as f32;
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
            None => (if self.sings() { 0.01 } else { 0.03 }, self.told.level),
        };
        self.hz += (self.told.hz - self.hz) * share(hz_ease);
        let from = self.level;
        self.level += (level_to - self.level) * share(if self.fading.is_some() { FADE } else { 0.05 });
        let glide = 1.0 - (-1.0 / (0.005 * RATE as f32)).exp();
        let (f, q) = match self.kind {
            Kind::Siren => (tuning(SIREN_EDGE, RATE as f32), std::f32::consts::SQRT_2),
            Kind::AirRaid => (tuning(AIR_RAID_EDGE, RATE as f32), std::f32::consts::SQRT_2),
            Kind::Motor => (tuning(self.hz, RATE as f32), 1.0 / 0.8),
            Kind::Whistle | Kind::Bomb => (tuning(self.hz, RATE as f32), 1.0 / 6.0),
        };
        let step = self.hz / RATE as f32;
        for (n, frame) in out.chunks_exact_mut(2).enumerate() {
            let source = if self.sings() {
                self.phase = (self.phase + step).fract();
                match self.kind {
                    Kind::AirRaid => self.phase * 2.0 - 1.0,
                    _ if self.phase < 0.5 => 1.0,
                    _ => -1.0,
                }
            } else {
                self.seed ^= self.seed << 13;
                self.seed ^= self.seed >> 17;
                self.seed ^= self.seed << 5;
                self.seed as f32 / u32::MAX as f32 * 2.0 - 1.0
            };
            let (low, band, _) = self.filter.run(source, f, q);
            // The band-pass is taken at its peak as loud as what goes in, as the browser's is.
            let shaped = if self.sings() { low } else { band * q };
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
    fn a_siren_is_heard_from_where_it_is_until_it_fades_once_let_go() {
        let ear = Ear { position: [0.0; 3], right: [1.0, 0.0, 0.0], ahead: [0.0, 0.0, -1.0] };
        let mut siren = Held::new(7, Kind::Siren, client_core::audible::flights::told(Kind::Siren, [20.0, 0.0, 0.0], 20.0, 0.0, 0.0, 0.5, 0.0), &ear);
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
