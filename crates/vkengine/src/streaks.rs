//! Streaks: the light a round draws behind it as it flies, a tracer (the browser's `trails.ts` and
//! its engine's `ribbons.ts`).
//!
//! A round in the air says each frame where it is and where its light ends behind it
//! ([`Streaks::add`], or [`Streaks::behind`] from the way it is going), and the frame draws a strip
//! between the two that faces each eye: white-hot at the round, its colour cooling and its light
//! falling away towards the tail, inside a soft sheath of the tail's colour five times as wide. What each kind of round's
//! streak looks like is the hot ribbon of its tracer (`looks::tracers`), the browser's own.
//! Nothing is kept between frames: the list is drawn once and emptied.
//!
//! They are drawn in the eyes' pass after the particles, their light added to what is behind them,
//! hidden by what is in front and writing no depth (`streak_vs` and `streak_fs` in `shaders/effects.slang`).

use looks::tracers::{LEAST_PIXELS, Ribbon};

/// The streaks a frame draws at most: more are left out.
pub const CAPACITY: usize = 1024;

/// A streak as the GPU reads it (`Streak` in `shaders/frame.slang`), four rows of four floats: the round's
/// end, metres about the frame's origin, and the core's width there up close, metres; the tail's end
/// and the least width the core is drawn, pixels; the light at the round, linear and as bright as
/// its glow, and the most the core is drawn wide however far off, metres; the light at the tail,
/// and how much of the streak's light is left.
pub type Record = [[f32; 4]; 4];

/// The widest a core with no true width of its own is drawn, metres: one is never narrowed, so
/// nothing caps it.
const UNCAPPED: f32 = 1.0e6;

/// A streak in the world.
struct Streak {
    /// Where the round is and where its light ends, metres.
    head: [f64; 3],
    tail: [f64; 3],
    hot: Ribbon,
    /// How much of its light is left, 0 to 1.
    left: f32,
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
    /// tracer, with `left` of its light, 0 to 1.
    pub fn add(&mut self, head: [f64; 3], tail: [f64; 3], hot: &Ribbon, left: f32) {
        if self.list.len() < CAPACITY {
            self.list.push(Streak { head, tail, hot: *hot, left });
        }
    }

    /// The streak behind a round at `head` going along `heading` (a unit vector) at `speed`, m/s,
    /// that has flown `flown` metres: as far back as it came in the ribbon's life, where the
    /// browser's ribbon has faded, and no further than it has come.
    pub fn behind(&mut self, head: [f64; 3], heading: [f32; 3], speed: f32, flown: f32, hot: &Ribbon) {
        let length = (hot.life * speed).min(flown);
        if length > 0.0 {
            self.add(head, std::array::from_fn(|k| head[k] - f64::from(heading[k] * length)), hot, 1.0);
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
            out.push([about(streak.head, hot.near()), about(streak.tail, least), [r, g, b, widest], [er, eg, eb, streak.left]]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use looks::tracers::{BULLET, SHEATH_GLOW, SHEATH_WIDTH, SHELL};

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
        assert!(out[1][1][2].abs() < 1e-4, "the second ends at its muzzle: {:?}", out[1][1]);
        assert_eq!([out[0][1][3], out[0][2][3]], [hot.least.unwrap(), hot.width], "never under its least pixels, and no wider than its ribbon far off");
    }

    #[test]
    fn a_shells_streak_is_its_true_width_up_close_and_no_wider_than_its_ribbon_far_off() {
        let hot = SHELL.hot().unwrap();
        let mut streaks = Streaks::default();
        streaks.add([0.0; 3], [0.0, 0.0, 1.0], hot, 1.0);
        let mut out = Vec::new();
        streaks.written([0.0; 3], &mut out);
        assert_eq!([out[0][0][3], out[0][1][3], out[0][2][3]], [0.12, 6.0, 0.55]);
    }

    #[test]
    fn a_frames_streaks_are_drawn_once_and_no_more_than_fit() {
        let hot = SHELL.hot().unwrap();
        let mut streaks = Streaks::default();
        for i in 0..CAPACITY + 10 {
            streaks.add([i as f64, 0.0, 0.0], [i as f64, 0.0, 1.0], hot, 1.0);
        }
        let mut out = Vec::new();
        streaks.written([0.0; 3], &mut out);
        assert_eq!(out.len(), CAPACITY);
        assert!((out[0][2][0] - linear(hot.colour)[0] * hot.glow).abs() < 1e-5, "as bright as its glow: {:?}", out[0]);
        assert!(out[0][2][0] > out[0][3][0] - 1e-6 && out[0][2][2] > out[0][3][2], "it cools from yellow to orange: {:?}", out[0]);
        streaks.written([0.0; 3], &mut out);
        assert!(out.is_empty(), "the next frame starts with none");
    }

    #[test]
    fn the_shaders_sheath_is_the_browsers() {
        let shader = include_str!("shaders/effects.slang");
        let value = |name: &str| -> f32 {
            let line = shader.lines().find(|line| line.starts_with(&format!("static const float {name} = "))).unwrap_or_else(|| panic!("{name} in effects.slang"));
            line.trim_start_matches(&format!("static const float {name} = ")).trim_end_matches(';').parse().unwrap()
        };
        assert_eq!(value("SHEATH_WIDTH"), SHEATH_WIDTH);
        assert_eq!(value("SHEATH_GLOW"), SHEATH_GLOW);
    }
}
