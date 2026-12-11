//! A vehicle's sound as it runs, on the audio thread: its engine (`synth::EngineSynth`), the crunch
//! under it (`synth::GritSynth`) and the layers of noise round them, as the browser's `Voice` in
//! `vehicleaudio.ts` wires them: the blades' or the tracks' beat, the tyres' squeal, the ground's roll,
//! a dying engine's hiss, a burning wreck's crackle and a bad wheel's grind. The game tunes it each
//! frame (`Tune`) and the mixer eases it there, so nothing steps. Made on the game thread and handed
//! over whole, so the audio thread never allocates.

use crate::revs::{ChopFilter, KindSound};
use crate::synth::{EngineSynth, Grit, GritSynth};

/// The samples rendered at once; the mixer's longer bursts are made in pieces this long.
pub const BLOCK: usize = 256;
/// How long a voice takes to fade out once it is no longer heard, seconds (`FADE`).
const FADE: f32 = 0.25;

/// How a running voice should sound now, from the game: what `revs::mix_of` gave, with the Doppler
/// shift on its revs and beat, and where it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tune {
    /// The engine's revs, rpm, how hard it pulls, 0..1, and its layer's level.
    pub rpm: f32,
    pub load: f32,
    pub engine: f32,
    /// What of the engine is let through: 1, or less while it cuts out or stutters.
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
    /// A dying engine's hiss, a bad wheel's grind and a fire's crackle, levels.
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

/// A state-variable filter (Chamberlin's), its low, band and high outputs.
#[derive(Clone, Copy, Default)]
pub(crate) struct Svf {
    low: f32,
    band: f32,
}

impl Svf {
    /// Runs one sample at a cut-off of `f` (`tuning`) and a damping of `q` (1 / Q); returns low, band, high.
    pub(crate) fn run(&mut self, input: f32, f: f32, q: f32) -> (f32, f32, f32) {
        self.low += f * self.band;
        let high = input - self.low - q * self.band;
        self.band += f * high;
        (self.low, self.band, high)
    }
}

/// An SVF's tuning for `hz`, kept where the filter is stable.
pub(crate) fn tuning(hz: f32, rate: f32) -> f32 {
    2.0 * (std::f32::consts::PI * hz.clamp(20.0, rate * 0.12) / rate).sin()
}

/// `now` eased towards `to` by `share` of the way.
fn ease(now: &mut f32, to: f32, share: f32) {
    *now += (to - *now) * share;
}

/// A vehicle's sound in the mixer.
pub struct Running {
    pub id: u32,
    rate: f32,
    engine: Option<EngineSynth>,
    grit: GritSynth,
    chop_filter: ChopFilter,
    chop_hz: f32,
    /// What it is told and what it plays now, eased towards that.
    pub told: Tune,
    now: Tune,
    /// How loud it is in each ear now and should be, and the cut-off of the air's low-pass, Hz.
    pub gain: [f32; 2],
    pub aim: [f32; 2],
    pub cut: f32,
    held: [f32; 2],
    /// From 1 down to 0 as it fades out, once it is stopped.
    pub fading: Option<f32>,
    noise: u32,
    beat: f32,
    grind_phase: f32,
    chop: Svf,
    squeal: Svf,
    ground: Svf,
    hiss: Svf,
    fire: Svf,
    grind: Svf,
    engine_out: [f32; BLOCK],
    grit_out: [f32; BLOCK],
}

impl Running {
    /// The voice of vehicle `id` of the kind heard as `sound`, at `rate` samples a second.
    pub fn new(id: u32, sound: &KindSound, rate: f32) -> Box<Self> {
        Box::new(Self {
            id,
            rate,
            engine: sound.engine.as_ref().map(|motor| EngineSynth::new(&motor.synth, motor.redline, f64::from(rate), id)),
            grit: GritSynth::new(f64::from(rate), id.wrapping_add(1)),
            chop_filter: sound.chop.kind,
            chop_hz: sound.chop.hz as f32,
            told: Tune::QUIET,
            now: Tune::QUIET,
            gain: [0.0; 2],
            aim: [0.0; 2],
            cut: 20_000.0,
            held: [0.0; 2],
            fading: None,
            noise: id.wrapping_mul(2_654_435_761) | 1,
            beat: 0.0,
            grind_phase: 0.0,
            chop: Svf::default(),
            squeal: Svf::default(),
            ground: Svf::default(),
            hiss: Svf::default(),
            fire: Svf::default(),
            grind: Svf::default(),
            engine_out: [0.0; BLOCK],
            grit_out: [0.0; BLOCK],
        })
    }

    fn white(&mut self) -> f32 {
        let mut x = self.noise;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.noise = x;
        x as f32 / 2_147_483_648.0 - 1.0
    }

    /// Whether it has faded out and can go.
    pub fn done(&self) -> bool {
        // A step a sample adds up to a hair over nothing by the end.
        self.fading.is_some_and(|fade| fade < 1e-4)
    }

    /// Adds the next `out.len() / 2` frames of it to `out`, left and right in turn.
    pub fn add(&mut self, out: &mut [f32]) {
        for chunk in out.chunks_mut(BLOCK * 2) {
            self.add_block(chunk);
        }
    }

    fn add_block(&mut self, out: &mut [f32]) {
        let frames = out.len() / 2;
        let rate = self.rate;
        let seconds = frames as f32 / rate;
        // The browser's time constants: revs in 30 ms, levels in 40 to 200 ms, a cut-out at once.
        let share = |tau: f32| 1.0 - (-seconds / tau).exp();
        let told = self.told;
        let now = &mut self.now;
        ease(&mut now.rpm, told.rpm, share(0.03));
        ease(&mut now.load, told.load, share(0.04));
        ease(&mut now.engine, told.engine, share(0.08));
        ease(&mut now.stutter, told.stutter, share(0.01));
        ease(&mut now.chop, told.chop, share(0.1));
        ease(&mut now.chop_level, told.chop_level, share(0.1));
        ease(&mut now.chop_tone, told.chop_tone, share(0.2));
        ease(&mut now.squeal, told.squeal, share(0.04));
        ease(&mut now.squeal_hz, told.squeal_hz, share(0.05));
        ease(&mut now.ground, told.ground, share(0.1));
        ease(&mut now.ground_hz, told.ground_hz, share(0.1));
        ease(&mut now.hiss, told.hiss, share(0.2));
        ease(&mut now.grind, told.grind, share(0.03));
        ease(&mut now.fire, told.fire, share(0.01));
        let mut grit = now.grit;
        for (value, to) in [(&mut grit.rate, told.grit.rate), (&mut grit.level, told.grit.level), (&mut grit.hz, told.grit.hz), (&mut grit.ring, told.grit.ring), (&mut grit.length, told.grit.length)] {
            *value += (to - *value) * f64::from(share(0.08));
        }
        now.grit = grit;
        let now = self.now;

        let engine = &mut self.engine_out[..frames];
        match &mut self.engine {
            Some(synth) => synth.render(engine, f64::from(now.rpm), f64::from(now.load)),
            None => engine.fill(0.0),
        }
        self.grit.render(&mut self.grit_out[..frames], &now.grit);

        let chop_f = tuning(self.chop_hz * now.chop_tone, rate);
        let squeal_f = tuning(now.squeal_hz, rate);
        let ground_f = tuning(now.ground_hz, rate);
        let (hiss_f, fire_f, grind_f) = (tuning(3200.0, rate), tuning(1800.0, rate), tuning(900.0, rate));
        let pole = 1.0 - (-std::f32::consts::TAU * self.cut.min(20_000.0) / rate).exp();
        // Gains glide over about 5 ms, so a voice moving round the head does not click.
        let glide = 1.0 - (-1.0 / (0.005 * rate)).exp();
        let fade_step = 1.0 / (FADE * rate);
        for (i, frame) in out.chunks_exact_mut(2).enumerate() {
            let white = self.white();
            let (low, band, _) = self.chop.run(white, chop_f, if self.chop_filter == ChopFilter::Bandpass { 0.7 } else { 1.4 });
            let chopped = if self.chop_filter == ChopFilter::Bandpass { band } else { low };
            self.beat = (self.beat + now.chop.max(1.0) / rate) % 1.0;
            let mut sample = self.engine_out[i] * now.engine * now.stutter + self.grit_out[i];
            sample += chopped * (self.beat * std::f32::consts::TAU).sin() * now.chop_level * 0.5;
            sample += self.squeal.run(white, squeal_f, 1.0 / 9.0).1 * now.squeal * 0.35;
            sample += self.ground.run(white, ground_f, 1.4).0 * now.ground * 0.25;
            sample += self.hiss.run(white, hiss_f, 1.4).2 * now.hiss;
            sample += self.fire.run(white, fire_f, 1.4).2 * now.fire;
            // A rough low saw through a band round 900 Hz, with noise on it.
            self.grind_phase = (self.grind_phase + 62.0 / rate) % 1.0;
            sample += self.grind.run(self.grind_phase * 2.0 - 1.0 + white, grind_f, 0.5).1 * now.grind;
            if let Some(fade) = &mut self.fading {
                *fade = (*fade - fade_step).max(0.0);
                sample *= *fade;
            }
            for (ear, out) in frame.iter_mut().enumerate() {
                self.gain[ear] += (self.aim[ear] - self.gain[ear]) * glide;
                self.held[ear] += pole * (sample - self.held[ear]);
                *out += self.held[ear] * self.gain[ear];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::revs::Table;
    use shared::consts::{KIND_HELI, KIND_JEEP};

    fn heard(running: &mut Running, frames: usize) -> f32 {
        let mut out = vec![0.0; frames * 2];
        running.add(&mut out);
        out.iter().map(|s| s * s).sum::<f32>().sqrt() / (frames as f32).sqrt()
    }

    #[test]
    fn a_running_engine_is_heard_louder_as_it_revs_and_eases_there_without_a_step() {
        let mut jeep = Running::new(4, Table::get().of(KIND_JEEP).unwrap(), 48_000.0);
        jeep.aim = [1.0; 2];
        assert_eq!(heard(&mut jeep, 4800), 0.0, "silent until it is told how it runs");
        jeep.told = Tune { rpm: 800.0, load: 0.1, engine: 0.4, ..Tune::QUIET };
        heard(&mut jeep, 9600);
        let idle = heard(&mut jeep, 4800);
        jeep.told = Tune { rpm: 4200.0, load: 1.0, engine: 0.4, ..Tune::QUIET };
        heard(&mut jeep, 9600);
        let flat_out = heard(&mut jeep, 4800);
        assert!(idle > 0.005 && flat_out > idle * 1.5, "idle {idle}, flat out {flat_out}");
        // Stopped, it fades away in a quarter of a second and is done.
        jeep.fading = Some(1.0);
        heard(&mut jeep, 12_000);
        assert!(jeep.done() && heard(&mut jeep, 480) < 1e-4);
    }

    #[test]
    fn a_helicopters_blades_beat_as_fast_as_they_are_told() {
        let mut heli = Running::new(9, Table::get().of(KIND_HELI).unwrap(), 48_000.0);
        heli.aim = [1.0; 2];
        heli.told = Tune { chop: 12.0, chop_level: 1.0, ..Tune::QUIET };
        heard(&mut heli, 48_000);
        // Its loudness, a millisecond at a time over two seconds, swells 24 times a second (each beat
        // a swell either way): it is much the same 1/24 s on and the opposite 1/48 s on.
        let mut out = vec![0.0; 192_000];
        heli.add(&mut out);
        let loudness: Vec<f32> = out.chunks(96).map(|ms| ms.iter().map(|s| s.abs()).sum::<f32>()).collect();
        let middle = loudness.iter().sum::<f32>() / loudness.len() as f32;
        let swing: Vec<f32> = loudness.iter().map(|l| l - middle).collect();
        let alike = |lag: usize| swing.iter().zip(&swing[lag..]).map(|(a, b)| a * b).sum::<f32>() / swing.iter().map(|a| a * a).sum::<f32>();
        let (beat, half) = (alike(42), alike(21));
        assert!(beat > 0.2 && half < -0.1, "a beat on is {beat} alike, half a beat {half}");
    }
}
