//! The sound of the world when nobody is shooting (the browser's `ambience.ts`, without its rain
//! and thunder: the headset has no weather): wind over open ground and through the trees, birds
//! by day with a chorus at dawn, gulls by still water, crickets and owls at night, and water
//! lapping at a shore or running in a stream. The beds run on the audio thread ([`Beds`]), eased to
//! what the game says ten times a second ([`Ambience`]); the calls are made once at the start and
//! placed round the listener. All of it is heard through the world outside, so a cabin or water
//! muffles it with everything else, and a roof overhead dulls it further.

use crate::hum::{Svf, tuning};
use std::sync::Arc;

/// Water farther than this is not heard, metres.
pub const WATER_REACH: f32 = 50.0;
/// Trees within this, metres, make a place wooded, and this many of them make it deep forest.
pub const FOREST_REACH: f64 = 30.0;
pub const FOREST_FULL: f32 = 25.0;
/// A ceiling this near over the head, metres, means the listener is indoors.
pub const CEILING_ABOVE: f32 = 12.0;
/// Seconds between looks round for what costs something to find: trees, water, a roof.
pub const SURROUND_PROBE: f32 = 0.25;
/// The rings, metres out, and how many points round each, that water is looked for in.
pub const WATER_RINGS: [f32; 5] = [6.0, 14.0, 26.0, 38.0, 50.0];
pub const WATER_POINTS: usize = 8;
/// A stream running this fast or faster, m/s, is heard running rather than lapping.
pub const RUNNING: f32 = 0.8;

/// Seconds a bed's level takes to follow what it should be, as a time constant, and the lapping
/// water's, which swells quicker.
const EASE: f32 = 0.8;
const EASE_WATER: f32 = 0.3;
/// How long a filter takes to follow, and the walls of a roof overhead, seconds.
const EASE_FILTER: f32 = 0.4;
const EASE_WALLS: f32 = 0.15;
/// A bed this quiet is not made at all.
const SILENT: f32 = 0.001;
/// Seconds between updates of the beds' levels and filters: they change slowly.
const STEP: f32 = 0.1;

/// Loudest level of each bed.
const WIND_LEVEL: f32 = 0.1;
const LEAVES_LEVEL: f32 = 0.07;
const WATER_LEVEL: f32 = 0.12;
const CRICKET_LEVEL: f32 = 0.045;

/// Calls a second at most: birds at the peak of the dawn chorus, gulls by water, owls in a wood at night.
const BIRD_RATE: f32 = 1.2;
const GULL_RATE: f32 = 0.06;
const OWL_RATE: f32 = 0.04;
/// How far off a call comes from, metres.
const CALL_NEAR: f32 = 12.0;
const CALL_FAR: f32 = 55.0;
/// How much louder a call is made than the browser makes it: its panner falls away more gently
/// with distance than the mixer's (`10 / d` against `sound::placed`'s), by about this much from
/// `CALL_NEAR` to `CALL_FAR`.
pub const CALL_LOUDER: f32 = 1.75;

/// The time of the dawn chorus and the evening song, as day phases, and how wide each is.
const DAWN: f32 = 0.27;
const DAWN_WIDTH: f32 = 0.04;
const DUSK: f32 = 0.74;
const DUSK_WIDTH: f32 = 0.03;
/// How high the sun stands at noon, radians (`NOON_ELEVATION` in `render/daynight.ts`).
const NOON_ELEVATION: f32 = 35.0 * std::f32::consts::PI / 180.0;

/// The beds of sound that run on: the wind's roar, the leaves' hiss, the water and the crickets.
const BEDS: usize = 4;
const WIND: usize = 0;
const LEAVES: usize = 1;
const WATER: usize = 2;
const CRICKETS: usize = 3;

fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How much it is night at day phase `phase`, 0 by day to 1 (`nightAt`).
pub fn night_at(phase: f32) -> f32 {
    let height = (std::f32::consts::TAU * (phase - 0.25)).sin() * NOON_ELEVATION.sin();
    1.0 - smoothstep(-0.02, 0.18, height)
}

/// How strong the wind is in gusts, 0 to 1, `t` seconds on: a few slow swells that never line up.
pub fn gust(t: f32) -> f32 {
    (0.5 + 0.5 * (0.55 * (t * 0.21 + 1.0).sin() + 0.3 * (t * 0.53 + 2.0).sin() + 0.15 * (t * 1.37).sin())).clamp(0.0, 1.0)
}

/// How much the birds are singing, 0 to 1, at day phase `phase`: by day, most at the dawn chorus,
/// again in the evening.
pub fn birdsong(phase: f32) -> f32 {
    let day = 1.0 - night_at(phase);
    let chorus = (-((phase - DAWN) / DAWN_WIDTH).powi(2)).exp() + 0.5 * (-((phase - DUSK) / DUSK_WIDTH).powi(2)).exp();
    (day * (0.35 + 0.65 * chorus)).clamp(0.0, 1.0)
}

/// What the listener has about them, which picks what they hear (the browser's `Surround`, with
/// no cloud or rain).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Surround {
    /// Where the listener's ears are.
    pub at: [f64; 3],
    /// The time of day: 0 midnight, 0.25 sunrise, 0.5 noon.
    pub phase: f32,
    /// A winter world: no crickets, few birds.
    pub winter: bool,
    /// How wooded it is about the listener, 0 (open ground) to 1 (deep forest).
    pub forest: f32,
    /// How near water is, 0 (none within `WATER_REACH`) to 1 (at its edge or on it), and how much
    /// of it is running, 0 (a lake) to 1 (a stream).
    pub water: f32,
    pub flowing: f32,
    /// Metres above the ground: the wind is stronger up on a roof or in the air.
    pub height: f32,
    /// Under a roof.
    pub indoors: bool,
}

/// Looks round `s.at` for what costs something to find, a few times a second: how many trees
/// stand near, the nearest water and how it runs, how high over the ground, and whether a roof is
/// overhead of one `on_foot`. Still water frozen over is silent where it is `iced`.
pub fn look_round(s: &mut Surround, physics: &sim::Physics, streamer: &vkengine::world::Streamer, on_foot: bool, iced: bool) {
    let [x, y, z] = s.at;
    s.forest = (streamer.trees_near(x, z, FOREST_REACH) as f32 / FOREST_FULL).min(1.0);
    let (fx, fy, fz) = (x as f32, y as f32, z as f32);
    let found = |px: f32, pz: f32, distance: f32| physics.water_level(px, pz).map(|_| (distance, { let [vx, vz] = physics.water_flow(px, pz); vx.hypot(vz) }));
    let nearest = found(fx, fz, 0.0).or_else(|| {
        WATER_RINGS.iter().find_map(|&ring| (0..WATER_POINTS).find_map(|k| {
            let angle = k as f32 / WATER_POINTS as f32 * std::f32::consts::TAU + ring;
            found(fx + angle.cos() * ring, fz + angle.sin() * ring, ring)
        }))
    });
    let running = nearest.map_or(0.0, |(_, flow)| smoothstep(RUNNING * 0.4, RUNNING, flow));
    s.water = match nearest {
        Some((distance, _)) if !(iced && running < 0.5) => 1.0 - smoothstep(4.0, WATER_REACH, distance),
        _ => 0.0,
    };
    s.flowing = running;
    s.height = physics.ground_under([fx, fy, fz]).map_or(0.0, |ground| fy - ground);
    s.indoors = on_foot && physics.cast_ray_static([fx, fy, fz], [0.0, 1.0, 0.0], CEILING_ABOVE).is_some();
}

/// The wind's strength for `s` at gust `g`, 0 to 1: stronger higher up (`windOf` under a sky with
/// some cloud and no rain).
pub fn wind_of(s: &Surround, g: f32) -> f32 {
    const COVER: f32 = 0.4;
    let base = 0.25 + 0.35 * COVER;
    (base * (0.55 + 0.45 * g) + (s.height.max(0.0) / 60.0).min(0.4)).clamp(0.0, 1.0)
}

/// What each bed should be at for `s`, with the wind at `wind` (0 to 1): wind, leaves, water and
/// crickets (`mix`).
pub fn mix(s: &Surround, wind: f32) -> [f32; BEDS] {
    let night = night_at(s.phase);
    let summer = if s.winter { 0.0 } else { 1.0 };
    let inside = |share: f32| if s.indoors { share } else { 1.0 };
    [
        WIND_LEVEL * wind * (1.0 - 0.4 * s.forest) * inside(0.35),
        LEAVES_LEVEL * wind * s.forest * if s.winter { 0.6 } else { 1.0 } * inside(0.2),
        WATER_LEVEL * s.water * inside(0.3),
        CRICKET_LEVEL * night * summer * (1.0 - 0.6 * s.forest) * inside(0.3),
    ]
}

/// A call heard about the listener.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Call {
    Bird,
    Gull,
    Owl,
}

impl Call {
    const ALL: [Call; 3] = [Call::Bird, Call::Gull, Call::Owl];

    /// The name of its calls in the sound bank.
    pub fn name(self) -> &'static str {
        match self {
            Call::Bird => "call_bird",
            Call::Gull => "call_gull",
            Call::Owl => "call_owl",
        }
    }
}

/// Calls a second of each of `Call::ALL` about `s` (`callRates`).
pub fn call_rates(s: &Surround) -> [f32; 3] {
    let night = night_at(s.phase);
    let inside = if s.indoors { 0.5 } else { 1.0 };
    [
        BIRD_RATE * birdsong(s.phase) * (0.15 + 0.85 * s.forest) * if s.winter { 0.15 } else { 1.0 } * inside,
        GULL_RATE * s.water * (1.0 - s.flowing) * (1.0 - night) * if s.winter { 0.3 } else { 1.0 } * inside,
        OWL_RATE * night * s.forest * inside,
    ]
}

/// What the game tells the beds: how loud each should be, where the wind's, the leaves' and the
/// water's filters should be, whether the water runs (heard through a band rather than a low-pass),
/// and whether there is a roof overhead.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Told {
    pub levels: [f32; BEDS],
    pub wind_hz: f32,
    pub leaves_hz: f32,
    pub water_hz: f32,
    pub running: bool,
    pub indoors: bool,
}

/// A call due to be heard: what, where, and how many seconds from now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Heard {
    pub call: Call,
    pub at: [f64; 3],
    pub delay: f32,
}

/// The ambience on the game's side: its clock, when it last told the beds, and when each call
/// comes next.
pub struct Ambience {
    clock: f32,
    since: f32,
    next: [f32; 3],
    seed: u32,
}

impl Default for Ambience {
    fn default() -> Self {
        // The first calls come no sooner than two seconds in.
        Self { clock: 0.0, since: STEP, next: [2.0; 3], seed: 0x6d2b_79f5 }
    }
}

impl Ambience {
    /// The next of the chance, 0 to 1.
    fn chance(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        self.seed as f32 / u32::MAX as f32
    }

    /// Moves on by `dt` seconds with the listener amid `s`: what to tell the beds, if it is time,
    /// and the calls that come now.
    pub fn update(&mut self, s: &Surround, dt: f32, heard: &mut Vec<Heard>) -> Option<Told> {
        self.clock += dt;
        self.since += dt;
        if self.since < STEP {
            return None;
        }
        self.since = 0.0;
        let g = gust(self.clock);
        let wind = wind_of(s, g);
        let mut levels = mix(s, wind);
        // A lake laps in slow swells; a stream runs on, steady.
        let swell = 0.65 + 0.35 * (self.clock * std::f32::consts::TAU / 6.5).sin() * (self.clock * std::f32::consts::TAU / 2.3).sin();
        levels[WATER] *= s.flowing + (1.0 - s.flowing) * swell;
        self.calls(s, heard);
        // The wind's roar opens up in a gust; the leaves hiss brighter; running water is brighter.
        Some(Told { levels, wind_hz: 220.0 + 520.0 * g * wind, leaves_hz: 1800.0 + 1600.0 * g, water_hz: 450.0 + 900.0 * s.flowing, running: s.flowing > 0.5, indoors: s.indoors })
    }

    /// The calls that are due, each from a point about the listener, and when each comes next.
    fn calls(&mut self, s: &Surround, heard: &mut Vec<Heard>) {
        let t = self.clock;
        for (k, (call, rate)) in Call::ALL.into_iter().zip(call_rates(s)).enumerate() {
            if rate <= 0.001 {
                self.next[k] = t + 1.0;
                continue;
            }
            if t < self.next[k] {
                // A rate that has risen (the dawn coming) is not left waiting on a call picked while it was low.
                self.next[k] = self.next[k].min(t + 3.0 / rate);
                continue;
            }
            self.next[k] = t - (1.0 - self.chance() * 0.999).ln() / rate;
            let up = if call == Call::Gull { 25.0 } else { 8.0 };
            let angle = self.chance() * std::f32::consts::TAU;
            let distance = CALL_NEAR + self.chance() * (CALL_FAR - CALL_NEAR);
            let rise = up * (0.5 + self.chance());
            let at = [s.at[0] + f64::from(angle.cos() * distance), s.at[1] + f64::from(rise), s.at[2] + f64::from(angle.sin() * distance)];
            heard.push(Heard { call, at, delay: 0.05 + self.chance() * 0.3 });
        }
    }
}

/// Four seconds of crickets, left and right in turn: in each ear a few of them, each chirping in
/// its own time, a chirp being three or four quick pulses of a high tone.
pub fn crickets(rate: u32) -> Arc<[f32]> {
    let length = rate as usize * 4;
    let mut out = vec![0.0f32; length * 2];
    let mut seed = 0x1234_5678u32;
    let mut chance = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as f32 / u32::MAX as f32
    };
    for ear in 0..2 {
        for _ in 0..3 {
            let pitch = 4200.0 + chance() * 900.0;
            // Each chirp repeats so the loop's four seconds hold a whole number of them.
            let chirps = 6 + (chance() * 5.0) as usize;
            let every = 4.0 / chirps as f32;
            let pulses = 3 + (chance() * 2.0) as usize;
            let level = 0.25 + chance() * 0.3;
            let offset = chance() * every;
            for c in 0..chirps {
                for p in 0..pulses {
                    let start = (((offset + c as f32 * every + p as f32 * 0.032) % 4.0) * rate as f32) as usize;
                    let pulse = (0.018 * rate as f32) as usize;
                    for i in 0..pulse {
                        let at = (start + i) % length;
                        let envelope = (std::f32::consts::PI * i as f32 / pulse as f32).sin();
                        out[at * 2 + ear] += level * envelope * (std::f32::consts::TAU * pitch * i as f32 / rate as f32).sin();
                    }
                }
            }
        }
    }
    out.into()
}

/// The beds on the audio thread: each one's level and filter now, and what makes them.
pub struct Beds {
    told: Told,
    levels: [f32; BEDS],
    hz: [f32; 3],
    /// Each bed's filter in each ear.
    filters: [[Svf; 2]; BEDS],
    /// The wind's brown noise in each ear, and the chance the noise is drawn from.
    brown: [f32; 2],
    seed: u32,
    crickets: Arc<[f32]>,
    cricket_at: usize,
    /// The roof overhead's low-pass in each ear, its cut-off, Hz, and how much of the beds it lets by.
    walls: [f32; 2],
    walls_hz: f32,
    walls_gain: f32,
    rate: f32,
}

impl Beds {
    pub fn new(rate: u32) -> Self {
        Self {
            told: Told { wind_hz: 400.0, leaves_hz: 2600.0, water_hz: 450.0, ..Told::default() },
            levels: [0.0; BEDS],
            hz: [400.0, 2600.0, 450.0],
            filters: [[Svf::default(); 2]; BEDS],
            brown: [0.0; 2],
            seed: 0x2f6b_1d3a,
            crickets: crickets(rate),
            cricket_at: 0,
            walls: [0.0; 2],
            walls_hz: 20_000.0,
            walls_gain: 1.0,
            rate: rate as f32,
        }
    }

    /// What the game says the beds should be now.
    pub fn tell(&mut self, told: Told) {
        self.told = told;
    }

    /// Whether any bed is heard, or is to be.
    pub fn heard(&self) -> bool {
        self.levels.iter().chain(&self.told.levels).any(|&level| level > SILENT)
    }

    /// The next of the white noise, -1 to 1.
    fn white(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        self.seed as f32 / u32::MAX as f32 * 2.0 - 1.0
    }

    /// Adds the next of the beds into `out`, left and right in turn.
    pub fn add(&mut self, out: &mut [f32]) {
        let frames = out.len() / 2;
        if frames == 0 || !self.heard() {
            self.cricket_at = (self.cricket_at + frames) % (self.crickets.len() / 2).max(1);
            return;
        }
        // Everything eases once a block: the blocks are a few milliseconds long.
        let seconds = frames as f32 / self.rate;
        let share = |time: f32| 1.0 - (-seconds / time).exp();
        for (bed, level) in self.levels.iter_mut().enumerate() {
            let aim = if self.told.levels[bed] > SILENT { self.told.levels[bed] } else { 0.0 };
            *level += (aim - *level) * share(if bed == WATER { EASE_WATER } else { EASE });
        }
        for (hz, aim) in self.hz.iter_mut().zip([self.told.wind_hz, self.told.leaves_hz, self.told.water_hz]) {
            *hz += (aim - *hz) * share(EASE_FILTER);
        }
        let (walls_hz, walls_gain) = if self.told.indoors { (1500.0, 0.7) } else { (20_000.0, 1.0) };
        self.walls_hz += (walls_hz - self.walls_hz) * share(EASE_WALLS);
        self.walls_gain += (walls_gain - self.walls_gain) * share(EASE_WALLS);
        let tune = [tuning(self.hz[0], self.rate), tuning(self.hz[1], self.rate), tuning(self.hz[2], self.rate), tuning(2500.0, self.rate)];
        // Damping is one over the browser's Q: the wind 0.9, the leaves 0.6, the water 0.8 and the crickets 0.7.
        let damping = [1.0 / 0.9, 1.0 / 0.6, 1.0 / 0.8, 1.0 / 0.7];
        let heard = self.levels.map(|level| level > SILENT);
        let pole = 1.0 - (-std::f32::consts::TAU * self.walls_hz.min(self.rate * 0.45) / self.rate).exp();
        let running = self.told.running;
        let loop_frames = self.crickets.len() / 2;
        for frame in out.chunks_exact_mut(2) {
            for (ear, sample) in frame.iter_mut().enumerate() {
                let white = self.white();
                let mut sum = 0.0;
                if heard[WIND] {
                    self.brown[ear] = (self.brown[ear] + 0.02 * white) / 1.02;
                    sum += self.filters[WIND][ear].run(self.brown[ear] * 3.5, tune[WIND], damping[WIND]).0 * self.levels[WIND];
                }
                if heard[LEAVES] {
                    // A band-pass's middle is let through whole, as the browser's is.
                    sum += self.filters[LEAVES][ear].run(white, tune[LEAVES], damping[LEAVES]).1 * damping[LEAVES] * self.levels[LEAVES];
                }
                if heard[WATER] {
                    let (low, band, _) = self.filters[WATER][ear].run(white, tune[WATER], damping[WATER]);
                    sum += if running { band * damping[WATER] } else { low } * self.levels[WATER];
                }
                if heard[CRICKETS] {
                    let chirp = self.crickets[self.cricket_at * 2 + ear];
                    sum += self.filters[CRICKETS][ear].run(chirp, tune[CRICKETS], damping[CRICKETS]).2 * self.levels[CRICKETS];
                }
                self.walls[ear] += pole * (sum - self.walls[ear]);
                *sample += self.walls[ear] * self.walls_gain;
            }
            self.cricket_at = (self.cricket_at + 1) % loop_frames;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOON: Surround = Surround { at: [0.0; 3], phase: 0.5, winter: false, forest: 0.0, water: 0.0, flowing: 0.0, height: 0.0, indoors: false };

    #[test]
    fn birds_sing_by_day_most_at_dawn_and_crickets_and_owls_are_heard_at_night() {
        assert!(birdsong(DAWN) > birdsong(0.5) && birdsong(0.5) > 0.3 && birdsong(0.0) < 0.01);
        let wood = Surround { forest: 1.0, ..NOON };
        let midnight = Surround { phase: 0.0, ..wood };
        assert!(call_rates(&wood)[0] > 0.3 && call_rates(&midnight)[0] < 0.01);
        assert!(call_rates(&midnight)[2] > 0.03 && call_rates(&wood)[2] < 0.001);
        assert!(mix(&midnight, 0.5)[CRICKETS] > 0.01 && mix(&wood, 0.5)[CRICKETS] < 0.001);
        assert_eq!(mix(&Surround { winter: true, ..midnight }, 0.5)[CRICKETS], 0.0, "no crickets in the snow");
    }

    #[test]
    fn the_wood_hisses_the_open_ground_roars_and_gulls_call_by_a_lake_but_not_a_stream() {
        let wood = mix(&Surround { forest: 1.0, ..NOON }, 0.5);
        let open = mix(&NOON, 0.5);
        assert!(wood[LEAVES] > 0.01 && open[LEAVES] == 0.0 && open[WIND] > wood[WIND]);
        let lake = Surround { water: 1.0, ..NOON };
        assert!(call_rates(&lake)[1] > 0.05 && call_rates(&Surround { flowing: 1.0, ..lake })[1] == 0.0);
        // Higher up the wind is stronger, and under a roof everything is quieter.
        assert!(wind_of(&Surround { height: 30.0, ..NOON }, 0.5) > wind_of(&NOON, 0.5));
        let inside = mix(&Surround { indoors: true, forest: 1.0, water: 1.0, ..NOON }, 0.5);
        let outside = mix(&Surround { forest: 1.0, water: 1.0, ..NOON }, 0.5);
        assert!((0..BEDS).all(|bed| inside[bed] < outside[bed] || outside[bed] == 0.0));
    }

    #[test]
    fn a_dawn_wood_is_full_of_birds_each_call_from_round_the_listener_and_a_bare_noon_has_few() {
        let count = |s: Surround| {
            let mut ambience = Ambience::default();
            let mut heard = Vec::new();
            for _ in 0..600 {
                ambience.update(&s, 0.1, &mut heard);
            }
            heard
        };
        let wood = Surround { phase: DAWN, forest: 1.0, ..NOON };
        let dawn = count(wood);
        let birds = dawn.iter().filter(|heard| heard.call == Call::Bird).count();
        // A minute at the rate the dawn chorus has.
        let expected = call_rates(&wood)[0] * 60.0;
        assert!(expected > 20.0 && (birds as f32 - expected).abs() < expected * 0.4, "{birds} birds, {expected} expected");
        for heard in &dawn {
            let off = (heard.at[0].powi(2) + heard.at[2].powi(2)).sqrt() as f32;
            assert!((CALL_NEAR..=CALL_FAR).contains(&off) && heard.at[1] > 0.0, "{heard:?}");
        }
        let bare = count(NOON).iter().filter(|heard| heard.call == Call::Bird).count();
        assert!(bare < birds / 3, "{bare} birds over open ground at noon");
    }

    #[test]
    fn the_beds_are_silent_until_told_then_ease_in_and_a_roof_dulls_them() {
        let mut beds = Beds::new(48_000);
        let mut out = vec![0.0f32; 960];
        beds.add(&mut out);
        assert!(out.iter().all(|&sample| sample == 0.0));
        let told = Told { levels: [WIND_LEVEL, LEAVES_LEVEL, WATER_LEVEL, CRICKET_LEVEL], wind_hz: 500.0, leaves_hz: 2600.0, water_hz: 450.0, running: false, indoors: false };
        beds.tell(told);
        // The loudness of the next second, and how much of it is in its quickest changes.
        let second = |beds: &mut Beds| {
            let mut loud = 0.0f32;
            let mut quick = 0.0f32;
            for _ in 0..50 {
                let mut out = vec![0.0f32; 1920];
                beds.add(&mut out);
                loud += out.iter().map(|s| s * s).sum::<f32>();
                quick += out.chunks_exact(2).collect::<Vec<_>>().windows(2).map(|w| (w[1][0] - w[0][0]).powi(2)).sum::<f32>();
            }
            (loud, quick / loud.max(1e-12))
        };
        let first = second(&mut beds);
        for _ in 0..3 {
            second(&mut beds);
        }
        let settled = second(&mut beds);
        assert!(settled.0 > first.0 * 1.3, "it eases in: {first:?} then {settled:?}");
        assert!(settled.0 > 0.0);
        beds.tell(Told { indoors: true, ..told });
        for _ in 0..2 {
            second(&mut beds);
        }
        let inside = second(&mut beds);
        assert!(inside.0 < settled.0 * 0.7 && inside.1 < settled.1 * 0.5, "outside {settled:?}, inside {inside:?}");
    }
}
