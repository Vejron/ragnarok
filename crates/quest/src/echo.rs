//! The echo of a loud sound off the land, on the audio thread: what the browser's `echoImpulse`
//! convolves a gunshot, a blast or a cannon with (`client/src/vehicleaudio.ts`), made here from
//! parts that cost a few dozen operations a sample instead of a 2.2 s convolution.
//!
//! Its parts are the browser's: nothing for the first tenth of a second, then four separate dull
//! slaps off tree lines, houses and hills, each later one duller and a little apart between the ears,
//! smeared by foliage and uneven ground; and under them a low roll that darkens and dies. Each part
//! carries the share of the echo's energy it has in the browser's impulse, and the whole has unit
//! energy in each ear, so what is sent to it is how loud the echo is against the sound itself.

use crate::sound::RATE;

/// How much of a loud sound from `distance` metres off is heard as its echo, against 1 for the sound
/// itself up close (the browser's `echoLevel`).
pub fn level(distance: f32) -> f32 {
    let share = NEAR + (FAR - NEAR) * (distance / (distance + 250.0));
    share * (12.0 / distance.max(12.0)).powf(0.6)
}

/// How loud the echo is against the sound close by and far off, as a ratio of their energies'
/// square roots.
const NEAR: f32 = 0.3;
const FAR: f32 = 0.9;

/// The slaps: seconds after the sound, the share of the echo's energy each holds (as the browser's
/// `ECHO_SLAPS` and their smear hold it), and how dull, the low-pass Hz.
const SLAPS: [(f32, f32, f32); 4] = [(0.13, 0.486, 2200.0), (0.31, 0.18, 1500.0), (0.58, 0.152, 950.0), (1.02, 0.11, 600.0)];

/// How much later or sooner a slap reaches one ear than the other, as a share of `1 + its time`,
/// seconds: the browser draws each ear's slaps 0.04 × (1 + time) apart at most.
const EARS_APART: f32 = 0.01;

/// The roll: when it starts, seconds; the share of the echo's energy it holds; the low-pass it is
/// fed through, Hz, as the browser's starts; how fast it dies, per second (`exp(-2.4 t)`), and the
/// low-pass in its loop that darkens it as it goes on, Hz.
const ROLL_BEGIN: f32 = 0.1;
const ROLL_SHARE: f32 = 0.073;
const ROLL_HZ: f32 = 520.0;
const ROLL_DIES: f32 = 2.4;
const ROLL_DARKENS: f32 = 2500.0;

/// The roll's four lines, seconds: lengths with no common factor, so its repeats never line up.
const ROLL_LINES: [f32; 4] = [0.041, 0.059, 0.073, 0.097];

/// The smear of each ear's slaps: three all-passes of these lengths, seconds, and how much each
/// feeds back.
const SMEAR: [[f32; 3]; 2] = [[0.0043, 0.0071, 0.0113], [0.0047, 0.0067, 0.0107]];
const SMEAR_GAIN: f32 = 0.6;

/// Seconds of quiet sent to it after which the echo has died away and is left alone.
const RINGS: f32 = 3.0;

/// What a one-pole low-pass at `hz` keeps of the last output.
fn pole(hz: f32) -> f32 {
    (-std::f32::consts::TAU * hz / RATE as f32).exp()
}

/// An all-pass of `delay` samples: it smears a click over time and keeps its energy.
struct AllPass {
    line: Vec<f32>,
    at: usize,
}

impl AllPass {
    fn new(seconds: f32) -> Self {
        Self { line: vec![0.0; (seconds * RATE as f32) as usize], at: 0 }
    }

    fn pass(&mut self, x: f32) -> f32 {
        let held = self.line[self.at];
        let into = x + SMEAR_GAIN * held;
        self.line[self.at] = into;
        self.at = (self.at + 1) % self.line.len();
        held - SMEAR_GAIN * into
    }

    fn clear(&mut self) {
        self.line.fill(0.0);
    }
}

/// One slap as one ear hears it.
struct Slap {
    /// Samples after the sound.
    late: usize,
    /// How loud, with the low-pass's loss made up so that it holds its share of the energy.
    level: f32,
    pole: f32,
    held: f32,
}

/// The echo: what loud sounds send to it goes in, mono, and comes out in both ears.
pub struct Echo {
    /// What was sent to it, mono, the last second and more.
    sent: Vec<f32>,
    at: usize,
    slaps: [[Slap; 4]; 2],
    smear: [[AllPass; 3]; 2],
    /// The roll: its feed's low-pass, its lines and where each is, each line's loss a pass and its
    /// darkening low-pass, and how loud it comes out.
    feed: f32,
    feed_pole: f32,
    lines: [Vec<f32>; 4],
    line_at: [usize; 4],
    losses: [f32; 4],
    dark: [f32; 4],
    dark_pole: f32,
    roll: f32,
    /// Samples since anything was last sent to it.
    quiet: usize,
}

impl Default for Echo {
    fn default() -> Self {
        Self::new()
    }
}

impl Echo {
    pub fn new() -> Self {
        let longest = SLAPS.iter().map(|&(at, ..)| at + EARS_APART * (1.0 + at)).fold(ROLL_BEGIN, f32::max);
        let slaps = std::array::from_fn(|ear| {
            std::array::from_fn(|n| {
                let (at, share, hz) = SLAPS[n];
                // Each ear hears the slaps a little apart, the other way round in turn.
                let side = if (n + ear) % 2 == 0 { 1.0 } else { -1.0 };
                let late = ((at + side * EARS_APART * (1.0 + at)) * RATE as f32) as usize;
                let pole = pole(hz);
                // A one-pole's response to a click holds (1 - p) / (1 + p) of the click's energy.
                Slap { late, level: (share * (1.0 + pole) / (1.0 - pole)).sqrt(), pole, held: 0.0 }
            })
        });
        let lines = ROLL_LINES.map(|seconds| vec![0.0; (seconds * RATE as f32) as usize]);
        let losses = ROLL_LINES.map(|seconds| (-ROLL_DIES * seconds).exp());
        let mut echo = Self {
            sent: vec![0.0; (longest * RATE as f32) as usize + 2],
            at: 0,
            slaps,
            smear: SMEAR.map(|lengths| lengths.map(AllPass::new)),
            feed: 0.0,
            feed_pole: pole(ROLL_HZ),
            lines,
            line_at: [0; 4],
            losses,
            dark: [0.0; 4],
            dark_pole: pole(ROLL_DARKENS),
            roll: 1.0,
            quiet: usize::MAX,
        };
        // The roll is made as loud as its share, measured from a click through it alone.
        let mut energy = 0.0f64;
        for n in 0..(RINGS * RATE as f32) as usize {
            let out = echo.roll_next(if n == 0 { 1.0 } else { 0.0 });
            energy += f64::from(out[0]) * f64::from(out[0]);
        }
        echo.roll = (ROLL_SHARE / energy as f32).sqrt();
        echo.clear();
        echo
    }

    /// Empties it of everything sent to it.
    pub fn clear(&mut self) {
        self.sent.fill(0.0);
        for slap in self.slaps.iter_mut().flatten() {
            slap.held = 0.0;
        }
        self.smear.iter_mut().flatten().for_each(AllPass::clear);
        self.feed = 0.0;
        self.lines.iter_mut().for_each(|line| line.fill(0.0));
        self.dark = [0.0; 4];
        self.quiet = usize::MAX;
    }

    /// The roll's next sample in each ear, `x` fed to it (already `ROLL_BEGIN` late).
    fn roll_next(&mut self, x: f32) -> [f32; 2] {
        self.feed = x + (self.feed - x) * self.feed_pole;
        let out: [f32; 4] = std::array::from_fn(|k| self.lines[k][self.line_at[k]]);
        // Each line's end, darkened, is mixed into all four (a Hadamard matrix, which keeps energy).
        for (dark, &out) in self.dark.iter_mut().zip(&out) {
            *dark = out + (*dark - out) * self.dark_pole;
        }
        let d = self.dark;
        let mixed = [d[0] + d[1] + d[2] + d[3], d[0] - d[1] + d[2] - d[3], d[0] + d[1] - d[2] - d[3], d[0] - d[1] - d[2] + d[3]];
        for k in 0..4 {
            let line = &mut self.lines[k];
            line[self.line_at[k]] = self.feed + 0.5 * mixed[k] * self.losses[k];
            self.line_at[k] = (self.line_at[k] + 1) % line.len();
        }
        [(out[0] + out[2]) * self.roll, (out[1] + out[3]) * self.roll]
    }

    /// Takes in `sent`, one sample a frame, and adds the echo to `out`, left and right in turn.
    pub fn add(&mut self, sent: &[f32], out: &mut [f32]) {
        let ringing = (RINGS * RATE as f32) as usize;
        let roll_late = (ROLL_BEGIN * RATE as f32) as usize;
        let length = self.sent.len();
        for (&x, frame) in sent.iter().zip(out.chunks_exact_mut(2)) {
            self.quiet = if x != 0.0 { 0 } else { self.quiet.saturating_add(1) };
            if self.quiet > ringing {
                // Rung out: what is left in it is cleared once, then nothing is done till more comes.
                if self.quiet == ringing + 1 {
                    self.clear();
                }
                continue;
            }
            self.sent[self.at] = x;
            for (ear, sample) in frame.iter_mut().enumerate() {
                let mut slapped = 0.0;
                for slap in &mut self.slaps[ear] {
                    let x = self.sent[(self.at + length - slap.late) % length];
                    slap.held = x + (slap.held - x) * slap.pole;
                    slapped += slap.held * slap.level;
                }
                for pass in &mut self.smear[ear] {
                    slapped = pass.pass(slapped);
                }
                *sample += slapped;
            }
            let rolled = self.roll_next(self.sent[(self.at + length - roll_late) % length]);
            frame[0] += rolled[0];
            frame[1] += rolled[1];
            self.at = (self.at + 1) % length;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a click sent to a fresh echo gives back in each ear over `seconds`.
    fn heard(seconds: f32) -> Vec<f32> {
        let mut echo = Echo::new();
        let frames = (seconds * RATE as f32) as usize;
        let mut sent = vec![0.0; frames];
        sent[0] = 1.0;
        let mut out = vec![0.0; frames * 2];
        echo.add(&sent, &mut out);
        out
    }

    #[test]
    fn a_click_comes_back_after_a_tenth_of_a_second_with_unit_energy_in_each_ear_and_the_ears_differ() {
        let out = heard(RINGS);
        let first = out.iter().position(|&s| s.abs() > 1e-4).unwrap() / 2;
        assert!((first as f32 / RATE as f32 - 0.12).abs() < 0.01, "first heard {} s on", first as f32 / RATE as f32);
        for ear in 0..2 {
            let energy: f32 = out.iter().skip(ear).step_by(2).map(|s| s * s).sum();
            assert!((energy - 1.0).abs() < 0.1, "ear {ear} holds {energy}");
        }
        let apart: f32 = out.chunks_exact(2).map(|f| (f[0] - f[1]).powi(2)).sum();
        assert!(apart > 0.5, "the ears hear it apart: {apart}");
    }

    #[test]
    fn the_echo_dies_away_and_a_far_sound_is_more_echo_than_a_near_one_but_quieter() {
        let out = heard(RINGS);
        let late: f32 = out[(2.5 * RATE as f32) as usize * 2..].iter().map(|s| s * s).sum();
        assert!(late < 1e-3, "{late} left after 2.5 s");
        assert!(level(1000.0) < level(100.0) && level(100.0) < level(12.0));
        // Against the sound itself, which halves each time its distance doubles past 12 m, the echo of a far one is the larger share.
        assert!(level(800.0) / (12.0 / 800.0) > level(50.0) / (12.0 / 50.0));
    }
}
