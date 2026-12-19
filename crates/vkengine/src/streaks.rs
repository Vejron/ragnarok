//! Streaks: the light a round draws behind it as it flies, a tracer (the browser's `trails.ts` and
//! its engine's `ribbons.ts`).
//!
//! A round in the air says each frame where it is and how it got there ([`Streaks::behind`]), and
//! the frame draws the light that hangs where it flew: a line from the round back as far as it came
//! in its ribbon's life, each point of it as old as the round's passing there, so it cools, narrows
//! and dies away towards its tail as the browser's ribbon does. One that has stopped says how long
//! ago ([`Streaks::hanging`]), and what is left of its light fades where it hangs. What each kind of
//! round's streak looks like is the hot ribbon of its tracer (`looks::tracers`), the browser's own:
//! a shell's hard core in a soft sheath, a bullet's soft light with a rounded head that fades out
//! near the eye. Nothing is kept between frames: the list is drawn once and emptied.
//!
//! They are drawn in the eyes' pass after the particles, their light added to what is behind them,
//! hidden by what is in front and writing no depth (`streak_vs` and `streak_fs` in
//! `shaders/effects.slang`). The line is laid on each eye's own screen and widened there, with round
//! ends, so one seen end on is a round spot of light and none turns about itself as it flies.

use looks::tracers::{LEAST_PIXELS, Ribbon};

/// The streaks a frame draws at most: more are left out.
pub const CAPACITY: usize = 1024;

/// A streak as the GPU reads it (`Streak` in `shaders/frame.slang`), five rows of four floats: the
/// round's end, metres about the frame's origin, and the core's width there up close, metres; the
/// tail's end and the least width the core is drawn, pixels; the light at the round, linear and as
/// bright as its glow, and the most the core is drawn wide however far off, metres; the light at the
/// tail, and how wide the tail is against the round's end; how old the light at each end is, as
/// shares of its life, how far from the eye it is whole, metres (0 for one that does not fade near
/// it), and the sum of what it is ([`SHEATH`], [`SOFT`], [`ROUND`]).
pub type Record = [[f32; 4]; 5];

/// What a streak is, summed into its record: it has a sheath round its core, it is soft light with
/// no edge, and it has a rounded head (`STREAK_*` in `shaders/effects.slang`).
pub const SHEATH: u32 = 1;
pub const SOFT: u32 = 2;
pub const ROUND: u32 = 4;

/// The widest a core with no true width of its own is drawn, metres: one is never narrowed, so
/// nothing caps it.
const UNCAPPED: f32 = 1.0e6;

/// A streak in the world.
struct Streak {
    /// Where its light begins, at the round, and where it ends, metres.
    head: [f64; 3],
    tail: [f64; 3],
    hot: Ribbon,
    /// How old the light at its head and at its tail is, as shares of the ribbon's life.
    ages: [f32; 2],
}

/// The streaks of the frame being made.
#[derive(Default)]
pub struct Streaks {
    list: Vec<Streak>,
}

/// A painted colour, 0xRRGGBB, as linear light: the shaders' own conversion.
fn linear(colour: u32) -> [f32; 3] {
    [16, 8, 0].map(|shift| (((colour >> shift) & 0xff) as f32 / 255.0).powf(2.2))
}

impl Streaks {
    /// A streak from `head` to `tail`, metres in the world, drawn as the `hot` ribbon of a round's
    /// tracer, its light as old at each end as `ages` says, shares of the ribbon's life.
    pub fn add(&mut self, head: [f64; 3], tail: [f64; 3], hot: &Ribbon, ages: [f32; 2]) {
        if self.list.len() < CAPACITY {
            self.list.push(Streak { head, tail, hot: *hot, ages });
        }
    }

    /// The streak behind a round at `head` going along `heading` (a unit vector) at `speed`, m/s,
    /// that has flown `flown` metres: as far back as it came in the ribbon's life, where the
    /// browser's ribbon has faded, and no further than it has come.
    pub fn behind(&mut self, head: [f64; 3], heading: [f32; 3], speed: f32, flown: f32, hot: &Ribbon) {
        self.hanging(head, heading, speed, flown, 0.0, hot);
    }

    /// What is left of the streak behind a round that stopped at `head` `since` seconds ago, having
    /// come along `heading` at `speed` for `flown` metres: the light hangs where it was laid and goes
    /// on ageing, so its tail end goes out first and the last of it is where the round stopped.
    pub fn hanging(&mut self, head: [f64; 3], heading: [f32; 3], speed: f32, flown: f32, since: f32, hot: &Ribbon) {
        if speed <= 0.0 || hot.life <= 0.0 {
            return;
        }
        // The oldest light still hanging was laid a ribbon's life ago, or where the round set out.
        let oldest = (flown / speed + since).min(hot.life);
        let length = (oldest - since) * speed;
        if length > 0.0 {
            self.add(head, std::array::from_fn(|k| head[k] - f64::from(heading[k] * length)), hot, [since / hot.life, oldest / hot.life]);
        }
    }

    /// How many streaks the frame has.
    pub fn count(&self) -> usize {
        self.list.len()
    }

    /// The frame's streaks about its `origin`, metres in the world, into `out`, and the list emptied
    /// for the next frame.
    pub fn written(&mut self, origin: [f64; 3], out: &mut Vec<Record>) {
        out.clear();
        for streak in self.list.drain(..) {
            let about = |at: [f64; 3], w: f32| [(at[0] - origin[0]) as f32, (at[1] - origin[1]) as f32, (at[2] - origin[2]) as f32, w];
            let hot = &streak.hot;
            let [r, g, b] = linear(hot.colour).map(|c| c * hot.glow);
            let [er, eg, eb] = linear(hot.colour_end).map(|c| c * hot.glow);
            let widest = if hot.true_width.is_some() { hot.width } else { UNCAPPED };
            let least = hot.least.unwrap_or(LEAST_PIXELS.quest);
            let what = if hot.sheath { SHEATH } else { 0 } | if hot.soft { SOFT } else { 0 } | if hot.round { ROUND } else { 0 };
            out.push([about(streak.head, hot.near()), about(streak.tail, least), [r, g, b, widest], [er, eg, eb, hot.taper], [streak.ages[0], streak.ages[1], hot.near_fade.unwrap_or(0.0), what as f32]]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use looks::tracers::{BULLET, ROCKET, SHEATH_GLOW, SHEATH_WIDTH, SHELL};

    #[test]
    fn a_streak_reaches_back_as_far_as_its_round_flies_in_the_ribbons_life_and_no_further_than_it_has_come() {
        let hot = BULLET.hot().unwrap();
        let mut streaks = Streaks::default();
        streaks.behind([10.0, 2.0, -50.0], [0.0, 0.0, -1.0], 280.0, 100.0, hot);
        streaks.behind([10.0, 2.0, -5.0], [0.0, 0.0, -1.0], 280.0, 5.0, hot);
        streaks.behind([10.0, 2.0, 0.0], [0.0, 0.0, -1.0], 280.0, 0.0, hot);
        assert_eq!(streaks.count(), 2, "a round that has not left its gun draws nothing");
        let mut out = Vec::new();
        streaks.written([10.0, 0.0, 0.0], &mut out);
        assert_eq!(out[0][0], [0.0, 2.0, -50.0, hot.near()], "the round, about the origin, its true width up close");
        assert!((out[0][1][2] - (-50.0 + 280.0 * hot.life)).abs() < 1e-4, "its ribbon's life of flight behind it: {:?}", out[0][1]);
        assert_eq!(out[0][4][..2], [0.0, 1.0], "new light at the round, and light at the end of its life at the tail");
        assert!(out[1][1][2].abs() < 1e-4, "the second ends at its muzzle: {:?}", out[1][1]);
        assert!((out[1][4][1] - 5.0 / 280.0 / hot.life).abs() < 1e-5, "where its light is as old as its flight, and bright yet: {:?}", out[1][4]);
        assert_eq!([out[0][1][3], out[0][2][3]], [hot.least.unwrap(), hot.width], "never under its least pixels, and no wider than its ribbon far off");
    }

    #[test]
    fn a_stopped_rounds_streak_hangs_where_it_was_laid_and_goes_out_from_its_tail() {
        let hot = BULLET.hot().unwrap();
        let mut streaks = Streaks::default();
        // It flew 14 m, a twentieth of a second at 280 m/s, and stopped 0.03 s ago and 0.08 s ago.
        streaks.hanging([0.0, 0.0, -14.0], [0.0, 0.0, -1.0], 280.0, 14.0, 0.03, hot);
        streaks.hanging([0.0, 0.0, -14.0], [0.0, 0.0, -1.0], 280.0, 14.0, 0.08, hot);
        streaks.hanging([0.0, 0.0, -14.0], [0.0, 0.0, -1.0], 280.0, 14.0, hot.life, hot);
        assert_eq!(streaks.count(), 2, "a ribbon's life after it stopped, nothing is left");
        let mut out = Vec::new();
        streaks.written([0.0; 3], &mut out);
        assert!(out[0][1][2].abs() < 1e-4, "all of it hangs yet, back to the muzzle: {:?}", out[0][1]);
        assert!((out[0][4][0] - 0.3).abs() < 1e-5 && (out[0][4][1] - 0.8).abs() < 1e-5, "each end as old as its laying: {:?}", out[0][4]);
        assert!((out[1][1][2] - (-14.0 + 0.02 * 280.0)).abs() < 1e-3, "its tail end has gone out: {:?}", out[1][1]);
        assert!((out[1][4][0] - 0.8).abs() < 1e-5 && (out[1][4][1] - 1.0).abs() < 1e-5, "{:?}", out[1][4]);
        assert_eq!(out[1][0][..3], [0.0, 0.0, -14.0], "and its head stays where the round stopped");
    }

    #[test]
    fn a_shells_streak_is_its_true_width_up_close_and_no_wider_than_its_ribbon_far_off() {
        let hot = SHELL.hot().unwrap();
        let mut streaks = Streaks::default();
        streaks.add([0.0; 3], [0.0, 0.0, 1.0], hot, [0.0, 1.0]);
        let mut out = Vec::new();
        streaks.written([0.0; 3], &mut out);
        assert_eq!([out[0][0][3], out[0][1][3], out[0][2][3]], [0.12, 6.0, 0.55]);
    }

    #[test]
    fn a_streak_is_shaped_as_its_ribbon_is_in_the_browser() {
        let mut streaks = Streaks::default();
        for tracer in [&SHELL, &BULLET, &ROCKET] {
            streaks.add([0.0; 3], [0.0, 0.0, 1.0], tracer.hot().unwrap(), [0.0, 1.0]);
        }
        let mut out = Vec::new();
        streaks.written([0.0; 3], &mut out);
        assert_eq!([out[0][3][3], out[0][4][2], out[0][4][3]], [0.1, 0.0, SHEATH as f32], "a shell's: a hard core in a sheath, narrowing to a tenth, whole however near");
        assert_eq!([out[1][3][3], out[1][4][2], out[1][4][3]], [0.3, 1.5, (SOFT | ROUND) as f32], "a bullet's: soft light with a rounded head, gone near the eye");
        assert_eq!([out[2][1][3], out[2][2][3]], [LEAST_PIXELS.quest, UNCAPPED], "a rocket's flame is never narrowed, and never under the headset's least");
    }

    #[test]
    fn a_frames_streaks_are_drawn_once_and_no_more_than_fit() {
        let hot = SHELL.hot().unwrap();
        let mut streaks = Streaks::default();
        for i in 0..CAPACITY + 10 {
            streaks.add([i as f64, 0.0, 0.0], [i as f64, 0.0, 1.0], hot, [0.0, 1.0]);
        }
        let mut out = Vec::new();
        streaks.written([0.0; 3], &mut out);
        assert_eq!(out.len(), CAPACITY);
        assert!((out[0][2][0] - linear(hot.colour)[0] * hot.glow).abs() < 1e-5, "as bright as its glow: {:?}", out[0]);
        assert!(out[0][2][0] > out[0][3][0] - 1e-6 && out[0][2][2] > out[0][3][2], "it cools from yellow to orange: {:?}", out[0]);
        streaks.written([0.0; 3], &mut out);
        assert!(out.is_empty(), "the next frame starts with none");
    }

    /// The value of the constant `name` on the line of `source` that starts with `before` and its name.
    fn constant(source: &str, before: &str, name: &str) -> f32 {
        let start = format!("{before}{name} = ");
        let line = source.lines().find(|line| line.starts_with(&start)).unwrap_or_else(|| panic!("{name} is not there"));
        line.trim_start_matches(&start).trim_end_matches(';').trim_end_matches('u').parse().unwrap()
    }

    #[test]
    fn the_shaders_sheath_is_the_browsers() {
        let shader = include_str!("shaders/effects.slang");
        assert_eq!(constant(shader, "static const float ", "SHEATH_WIDTH"), SHEATH_WIDTH);
        assert_eq!(constant(shader, "static const float ", "SHEATH_GLOW"), SHEATH_GLOW);
    }

    #[test]
    fn the_shader_rounds_a_head_and_fades_near_the_eye_as_the_browsers_ribbons_do() {
        let shader = include_str!("shaders/effects.slang");
        let ribbons = include_str!("../../../engine/src/fx/ribbons.ts");
        for name in ["ROUND_HEAD", "NEAR_GONE"] {
            assert_eq!(constant(shader, "static const float ", name), constant(ribbons, "const ", name), "{name}");
        }
        for (name, what) in [("STREAK_SHEATH", SHEATH), ("STREAK_SOFT", SOFT), ("STREAK_ROUND", ROUND)] {
            assert_eq!(constant(shader, "static const uint ", name), what as f32, "{name}");
        }
    }
}
