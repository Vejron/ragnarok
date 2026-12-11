//! An engine's sound and the crunch of what it rolls over, sample by sample: the browser's
//! `sound/enginesynth.ts` and `sound/gritsynth.ts`, ported as they are (in `f64`, as the browser's
//! numbers are) and held to them by what the browser renders for the same inputs
//! (`engines.checks.generated.json`). Nothing here allocates once it is made, so the mixer runs it on
//! the audio thread.

use serde::Deserialize;
use std::f64::consts::PI;

/// How an engine is built, for the sound it makes (`SynthSpec` in the browser, each kind's in
/// `kinds/engines.ts`).
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SynthSpec {
    /// Cylinders that fire, 0 for an engine with no pistons (a turbine, a motor, a rocket).
    pub cylinders: f64,
    /// A four-stroke fires each cylinder every other turn of the crank; a two-stroke every turn.
    pub stroke: u8,
    /// Where in its cycle each cylinder fires, as fractions 0..1 of the cycle; evenly spaced when
    /// left out.
    #[serde(default)]
    pub firing: Option<Vec<f64>>,
    /// How unevenly the cylinders burn, 0..1, and how much each firing differs from the last.
    pub imbalance: f64,
    pub jitter: f64,
    /// How long a firing's pulse rings in the pipe, milliseconds.
    pub pulse: f64,
    /// A diesel's hard knock on top of each firing, 0..1.
    pub knock: f64,
    /// The exhaust pipe's length, metres, and how strongly it rings, 0..0.95.
    pub pipe: f64,
    pub resonance: f64,
    /// Cutoff of the exhaust's muffling at idle, Hz.
    pub body: f64,
    /// The roar of air drawn in, the valve train's ticking, and pops off the throttle, 0..1.
    pub intake: f64,
    pub mech: f64,
    pub crackle: f64,
    /// A whine at `whine_ratio` times the crank's turns a second, 0..1.
    pub whine: f64,
    pub whine_ratio: f64,
    /// Broadband roar, 0..1, low-passed at `roar_hz` at full power.
    pub roar: f64,
    pub roar_hz: f64,
    /// Overall loudness before the voice's own level.
    pub gain: f64,
    /// A howl over everything else: an Ion's scream.
    #[serde(default)]
    pub howl: Option<Howl>,
}

/// Two sawtooth voices a little apart in pitch, with a breath of noise, sung through two resonant
/// formants, their pitch wavering and following the revs (`Howl` in the browser).
#[derive(Clone, Debug, Deserialize)]
pub struct Howl {
    pub level: f64,
    /// Its pitch, as times the crank's turns a second, and the second voice's above the first.
    pub ratio: f64,
    pub detune: f64,
    /// The two formants' middles at the redline, Hz, and how sharply they ring.
    pub formants: [f64; 2],
    pub q: f64,
    pub breath: f64,
    /// How fast its pitch wavers, Hz, and how far, as a share of its pitch.
    pub waver: f64,
    pub depth: f64,
}

/// The speed of sound in an exhaust pipe's hot gas, m/s.
const EXHAUST_SOUND: f64 = 480.0;
/// Below this share of full throttle the engine is on the overrun.
const OVERRUN: f64 = 0.04;

/// The browser's small seeded xorshift (`Noise` in `enginesynth.ts`), bit for bit.
#[derive(Clone)]
struct Noise(u32);

impl Noise {
    fn new(seed: u32) -> Self {
        let state = (u64::from(seed) * 2_654_435_761) as u32;
        Self(if state == 0 { 0x9e37_79b9 } else { state })
    }

    /// -1..1.
    fn next(&mut self) -> f64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        f64::from(x) / 2_147_483_648.0 - 1.0
    }

    /// 0..1.
    fn unit(&mut self) -> f64 {
        (self.next() + 1.0) / 2.0
    }
}

/// The coefficient of a one-pole low-pass at `hz`.
fn one_pole(hz: f64, rate: f64) -> f64 {
    1.0 - (-2.0 * PI * hz.min(rate * 0.45) / rate).exp()
}

/// A two-pole band-pass, a state-variable filter.
#[derive(Clone, Copy, Default)]
struct BandPass {
    low: f64,
    band: f64,
}

impl BandPass {
    fn run(&mut self, input: f64, f: f64, damping: f64) -> f64 {
        self.low += f * self.band;
        let high = input - self.low - damping * self.band;
        self.band += f * high;
        self.band
    }
}

/// One engine's sound generator (`EngineSynth`): `render` fills a block with the engine easing to
/// `rpm` (crank turns a minute) and `load` (0 off the throttle, 1 flat out).
pub struct EngineSynth {
    spec: SynthSpec,
    redline: f64,
    rate: f64,
    noise: Noise,
    firing: Vec<f64>,
    strength: Vec<f64>,
    delay: Vec<f64>,
    delay_at: usize,
    reflected: f64,
    phase: f64,
    next: usize,
    pulse: f64,
    shaped: f64,
    knock: f64,
    tick: f64,
    pop: f64,
    muffled: f64,
    dc_in: f64,
    dc_out: f64,
    whine_phase: f64,
    roar_low: f64,
    last_noise: f64,
    intake: BandPass,
    howl_a: f64,
    howl_b: f64,
    howl_waver: f64,
    howl_low: BandPass,
    howl_high: BandPass,
    rpm: f64,
    load: f64,
    pulse_decay: f64,
    attack: f64,
    knock_decay: f64,
    tick_decay: f64,
    pop_decay: f64,
    dc: f64,
}

impl EngineSynth {
    /// An engine built as `spec`, at its loudest at `redline` rpm, making `rate` samples a second;
    /// `seed` sets its unevenness, so two of a kind side by side do not sound alike.
    pub fn new(spec: &SynthSpec, redline: f64, rate: f64, seed: u32) -> Self {
        let mut noise = Noise::new(seed);
        let cylinders = spec.cylinders.round().max(0.0) as usize;
        let mut firing = spec.firing.clone().unwrap_or_else(|| (0..cylinders).map(|i| i as f64 / cylinders.max(1) as f64).collect());
        firing.sort_by(f64::total_cmp);
        let strength = firing.iter().map(|_| 1.0 + spec.imbalance * 0.6 * noise.next()).collect();
        let samples = ((2.0 * spec.pipe / EXHAUST_SOUND) * rate).round().max(2.0) as usize;
        Self {
            spec: spec.clone(),
            redline,
            rate,
            noise,
            firing,
            strength,
            delay: vec![0.0; samples],
            delay_at: 0,
            reflected: 0.0,
            phase: 0.0,
            next: 0,
            pulse: 0.0,
            shaped: 0.0,
            knock: 0.0,
            tick: 0.0,
            pop: 0.0,
            muffled: 0.0,
            dc_in: 0.0,
            dc_out: 0.0,
            whine_phase: 0.0,
            roar_low: 0.0,
            last_noise: 0.0,
            intake: BandPass::default(),
            howl_a: 0.0,
            howl_b: 0.0,
            howl_waver: 0.0,
            howl_low: BandPass::default(),
            howl_high: BandPass::default(),
            rpm: 0.0,
            load: 0.0,
            pulse_decay: (-1.0 / ((spec.pulse.max(0.2) / 1000.0) * rate)).exp(),
            attack: one_pole(2500.0, rate),
            knock_decay: (-1.0 / (0.0007 * rate)).exp(),
            tick_decay: (-1.0 / (0.0005 * rate)).exp(),
            pop_decay: (-1.0 / (0.012 * rate)).exp(),
            dc: (-2.0 * PI * 25.0 / rate).exp(),
        }
    }

    /// Fills `out` with the engine easing from its last revs and load to these.
    pub fn render(&mut self, out: &mut [f32], rpm: f64, load: f64) {
        let n = out.len();
        let (start_rpm, start_load) = (self.rpm, self.load);
        let cylinders = self.firing.len();
        let cycle_turns = if self.spec.stroke == 4 { 2.0 } else { 1.0 };
        let redline_hz = self.redline / 60.0;
        for (i, slot) in out.iter_mut().enumerate() {
            let along = (i + 1) as f64 / n as f64;
            let r = (start_rpm + (rpm - start_rpm) * along).max(0.0);
            let l = (start_load + (load - start_load) * along).clamp(0.0, 1.0);
            let crank_hz = r / 60.0;
            let white = self.noise.next();
            let mut sample = 0.0;

            if cylinders > 0 && crank_hz > 0.0 {
                self.phase += crank_hz / cycle_turns / self.rate;
                loop {
                    if self.next < cylinders && self.phase >= self.firing[self.next] {
                        self.fire(self.next, l, r);
                        self.next += 1;
                    } else if self.next >= cylinders && self.phase >= 1.0 {
                        self.phase -= 1.0;
                        self.next = 0;
                    } else {
                        break;
                    }
                }
                self.pulse *= self.pulse_decay;
                self.shaped += (self.pulse - self.shaped) * self.attack;
                let mut excite = self.shaped * (0.85 + 0.3 * white);
                self.knock *= self.knock_decay;
                excite += self.knock * (white - self.last_noise);
                self.pop *= self.pop_decay;
                excite += self.pop * white;
                let back = self.delay[self.delay_at];
                self.reflected += (back - self.reflected) * 0.55;
                let piped = excite - self.spec.resonance * self.reflected;
                self.delay[self.delay_at] = piped;
                self.delay_at = (self.delay_at + 1) % self.delay.len();
                let firing_hz = crank_hz / cycle_turns * cylinders as f64;
                let open = self.spec.body + firing_hz * (1.5 + 4.0 * l);
                self.muffled += (piped - self.muffled) * one_pole(open, self.rate);
                let dc = self.muffled - self.dc_in + self.dc * self.dc_out;
                self.dc_in = self.muffled;
                self.dc_out = dc;
                sample += dc * 2.2;
                let intake = self.intake.run(white, one_pole(900.0 + firing_hz * 3.0, self.rate), 0.7);
                sample += intake * self.spec.intake * (0.15 + 0.85 * l) * (0.3 + self.shaped * 2.0) * 0.6;
                self.tick *= self.tick_decay;
                sample += self.tick * (white - self.last_noise) * 0.5;
            }

            if self.spec.whine > 0.0 && crank_hz > 0.0 {
                self.whine_phase = (self.whine_phase + crank_hz * self.spec.whine_ratio / self.rate) % 1.0;
                let angle = 2.0 * PI * self.whine_phase;
                let share = (crank_hz / redline_hz).min(1.0);
                sample += self.spec.whine * share * (0.4 + 0.6 * l) * (angle.sin() * 0.7 + (angle * 2.01).sin() * 0.2 + (angle * 3.0).sin() * 0.1) * 0.4;
            }

            if self.spec.roar > 0.0 && crank_hz > 0.0 {
                let share = (crank_hz / redline_hz).min(1.0);
                self.roar_low += (white - self.roar_low) * one_pole(self.spec.roar_hz * (0.35 + 0.65 * l) * (0.5 + 0.5 * share), self.rate);
                sample += self.roar_low * self.spec.roar * share * (0.3 + 0.7 * l) * 1.6;
            }

            if crank_hz > 0.0 && self.spec.howl.is_some() {
                sample += self.howl(crank_hz, redline_hz, l, white);
            }

            self.last_noise = white;
            let x = sample * self.spec.gain;
            *slot = (x / (1.0 + x.abs())) as f32;
        }
        self.rpm = rpm;
        self.load = load;
    }

    /// One sample of the howl at `crank_hz` and `load`, with this sample's `white` noise.
    fn howl(&mut self, crank_hz: f64, redline_hz: f64, load: f64, white: f64) -> f64 {
        let Some(howl) = &self.spec.howl else { return 0.0 };
        let rate = self.rate;
        let share = (crank_hz / redline_hz).min(1.0);
        self.howl_waver = (self.howl_waver + howl.waver / rate) % 1.0;
        let angle = 2.0 * PI * self.howl_waver;
        let pitch = crank_hz * howl.ratio * (1.0 + howl.depth * (angle.sin() + 0.5 * (angle * 2.7 + 1.0).sin()));
        self.howl_a = (self.howl_a + pitch / rate) % 1.0;
        self.howl_b = (self.howl_b + pitch * howl.detune / rate) % 1.0;
        let voice = (self.howl_a * 2.0 - 1.0) + 0.8 * (self.howl_b * 2.0 - 1.0) + howl.breath * 2.0 * white;
        let tune = |hz: f64| 2.0 * (PI * (hz * (0.6 + 0.4 * share)).min(rate / 6.0) / rate).sin();
        let damping = 1.0 / howl.q.max(0.5);
        let sung = self.howl_low.run(voice, tune(howl.formants[0]), damping) * 0.8 + self.howl_high.run(voice, tune(howl.formants[1]), damping) * 0.6;
        sung * howl.level * share * (0.45 + 0.55 * load) * 0.35
    }

    /// Cylinder `index` fires: a pulse as strong as the throttle, or on the overrun maybe a miss or a pop.
    fn fire(&mut self, index: usize, load: f64, rpm: f64) {
        let spec = &self.spec;
        let mut strength = self.strength[index] * (1.0 + spec.jitter * 0.5 * self.noise.next());
        if load < OVERRUN && rpm > self.redline * 0.35 {
            if self.noise.unit() < 0.45 {
                strength = 0.0;
            }
            if spec.crackle > 0.0 && self.noise.unit() < spec.crackle * 0.12 {
                self.pop = (self.pop + 0.8 + self.noise.unit()).min(2.0);
            }
        }
        let level = strength * (0.2 + 0.8 * load);
        let turns = if spec.stroke == 4 { 2.0 } else { 1.0 };
        let overlap = 1.0 / (1.0 + (rpm / 60.0) * self.firing.len() as f64 * spec.pulse / 1000.0 / turns).sqrt();
        self.pulse = (self.pulse + level * overlap).min(3.0);
        self.knock = (self.knock + level * spec.knock).min(2.0);
        self.tick = (self.tick + spec.mech * 0.5).min(1.0);
    }
}

/// The crunch under a wheel, a track or a hull (`Grit` in the browser): grains a second, how loud,
/// where their tone sits, Hz, how sharp it is and how long each lasts, milliseconds.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
pub struct Grit {
    pub rate: f64,
    pub level: f64,
    pub hz: f64,
    pub ring: f64,
    pub length: f64,
}

impl Grit {
    /// None at all (`SILENT_GRIT`).
    pub const SILENT: Grit = Grit { rate: 0.0, level: 0.0, hz: 1000.0, ring: 0.6, length: 4.0 };
}

/// Short grains of filtered noise at random moments (`GritSynth`).
pub struct GritSynth {
    rate: f64,
    state: u32,
    envelope: f64,
    low: f64,
    band: f64,
}

impl GritSynth {
    pub fn new(rate: f64, seed: u32) -> Self {
        let state = (u64::from(seed) * 2_246_822_519) as u32;
        Self { rate, state: if state == 0 { 0x2545_f491 } else { state }, envelope: 0.0, low: 0.0, band: 0.0 }
    }

    /// 0..1, the browser's `random`.
    fn random(&mut self) -> f64 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.state = x;
        f64::from(x) / 4_294_967_296.0
    }

    /// Fills `out` with grains as `grit` has them.
    pub fn render(&mut self, out: &mut [f32], grit: &Grit) {
        let chance = grit.rate / self.rate;
        let decay = (-1.0 / ((grit.length.max(0.3) / 1000.0) * self.rate)).exp();
        let f = 2.0 * (PI * grit.hz.min(self.rate * 0.12) / self.rate).sin();
        let damping = (2.0 - grit.ring).max(0.12);
        for slot in out.iter_mut() {
            if chance > 0.0 && self.random() < chance {
                self.envelope = self.envelope.max(0.25 + 0.75 * self.random());
            }
            self.envelope *= decay;
            let white = self.random() * 2.0 - 1.0;
            self.low += f * self.band;
            let high = white - self.low - damping * self.band;
            self.band += f * high;
            let x = self.band * self.envelope * grit.level * 1.5;
            *slot = (x / (1.0 + x.abs())) as f32;
        }
    }
}

/// What the browser's synths, revs and mix give for the inputs `quest-engines.spec.ts` chose.
#[cfg(test)]
pub(crate) fn tests_checks() -> serde_json::Value {
    serde_json::from_str(include_str!("engines.checks.generated.json")).expect("the browser's checks")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn checks() -> Value {
        tests_checks()
    }

    /// The largest difference between what was made and what the browser made.
    fn worst(made: &[f32], want: &Value) -> f64 {
        let want = want.as_array().unwrap();
        assert_eq!(made.len(), want.len());
        made.iter().zip(want).map(|(a, b)| (f64::from(*a) - b.as_f64().unwrap()).abs()).fold(0.0, f64::max)
    }

    #[test]
    fn every_engine_sounds_as_the_browsers_does_sample_for_sample() {
        let table = crate::revs::Table::read();
        for check in checks()["synths"].as_array().unwrap() {
            let kind = check["kind"].as_u64().unwrap() as u8;
            let motor = table.motor(kind).expect("an engine");
            let mut synth = EngineSynth::new(&motor.synth, motor.redline, 48_000.0, check["seed"].as_u64().unwrap() as u32);
            let block = check["block"].as_u64().unwrap() as usize;
            let mut made = Vec::new();
            for step in check["steps"].as_array().unwrap() {
                let mut out = vec![0.0; block];
                synth.render(&mut out, step[0].as_f64().unwrap(), step[1].as_f64().unwrap());
                made.extend(out);
            }
            let worst = worst(&made, &check["out"]);
            assert!(worst < 1e-4, "kind {kind}: off by {worst}");
            assert!(made.iter().any(|s| s.abs() > 0.01), "kind {kind} is heard");
        }
    }

    #[test]
    fn the_crunch_under_a_wheel_is_the_browsers_grain_for_grain() {
        for check in checks()["grits"].as_array().unwrap() {
            let mut synth = GritSynth::new(48_000.0, check["seed"].as_u64().unwrap() as u32);
            let block = check["block"].as_u64().unwrap() as usize;
            let mut made = Vec::new();
            for step in check["steps"].as_array().unwrap() {
                let grit: Grit = serde_json::from_value(step.clone()).unwrap();
                let mut out = vec![0.0; block];
                synth.render(&mut out, &grit);
                made.extend(out);
            }
            let worst = worst(&made, &check["out"]);
            assert!(worst < 1e-4, "off by {worst}");
        }
    }
}
