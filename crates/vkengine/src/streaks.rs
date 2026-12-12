//! Streaks: the light a round draws behind it as it flies, a tracer (the browser's `trails.ts` and
//! its engine's `ribbons.ts`).
//!
//! A round in the air says each frame where it is and where its light ends behind it
//! ([`Streaks::add`], or [`Streaks::behind`] from the way it is going), and the frame draws a strip
//! between the two that faces each eye: white-hot at the round, its colour cooling and its light
//! falling away towards the tail, inside a soft sheath of the tail's colour five times as wide.
//! Nothing is kept between frames: the list is drawn once and emptied.
//!
//! They are drawn in the eyes' pass after the particles, their light added to what is behind them,
//! hidden by what is in front and writing no depth (`streak_vs` and `streak_fs` in `world.wgsl`).

/// The streaks a frame draws at most: more are left out.
pub const CAPACITY: usize = 1024;

/// A streak as the GPU reads it (`Streak` in `world.wgsl`), four rows of four floats: the round's
/// end, metres about the frame's origin, and the core's width there, metres; the tail's end and the
/// least width the core is drawn, pixels; the colour at the round, linear, and how many times
/// brighter than paint it is; the colour at the tail, and how much of the streak's light is left.
pub type Record = [[f32; 4]; 4];

/// What a kind of round's streak looks like.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// Its colour at the round and at its tail, 0xRRGGBB as painted.
    pub colour: u32,
    pub colour_end: u32,
    /// How many times brighter than paint its core is.
    pub glow: f32,
    /// How wide its core is at the round, metres.
    pub width: f32,
    /// The least its core is drawn wide however far off it is, pixels.
    pub least: f32,
    /// How far behind the round its light reaches, metres: what the round covers while the
    /// browser's ribbon lasts.
    pub length: f32,
}

impl Look {
    /// A gun's round: a rifle's, a machine gun's, a 20 or 25 mm cannon's.
    pub const BULLET: Look = Look { colour: 0xfff6d0, colour_end: 0xff8a20, glow: 7.0, width: 0.05, least: 2.0, length: 28.0 };
    /// A 40 mm round, and a Titan's.
    pub const CANNON: Look = Look { colour: 0xffe0a0, colour_end: 0xff5a10, glow: 5.0, width: 0.05, least: 4.0, length: 22.0 };
    /// A tank's shell, and a mortar's bomb.
    pub const SHELL: Look = Look { colour: 0xffd890, colour_end: 0xff4a10, glow: 4.0, width: 0.12, least: 6.0, length: 39.0 };
    /// A rocket's motor, and a torpedo's.
    pub const ROCKET: Look = Look { colour: 0xfff4c8, colour_end: 0xff5a10, glow: 6.0, width: 0.3, least: 4.0, length: 30.0 };
    /// An Ion's bolt.
    pub const BOLT: Look = Look { colour: 0xd8ffd0, colour_end: 0x3cff50, glow: 9.0, width: 0.12, least: 5.0, length: 17.0 };
}

/// A streak in the world.
struct Streak {
    /// Where the round is and where its light ends, metres.
    head: [f64; 3],
    tail: [f64; 3],
    look: Look,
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
    /// A streak from `head` to `tail`, metres in the world, with `left` of its light, 0 to 1.
    pub fn add(&mut self, head: [f64; 3], tail: [f64; 3], look: &Look, left: f32) {
        if self.list.len() < CAPACITY {
            self.list.push(Streak { head, tail, look: *look, left });
        }
    }

    /// The streak behind a round at `head` going along `heading` (a unit vector) that has flown
    /// `flown` metres: as long as its look says, and no longer than the round has come.
    pub fn behind(&mut self, head: [f64; 3], heading: [f32; 3], flown: f32, look: &Look) {
        let length = look.length.min(flown);
        if length > 0.0 {
            self.add(head, std::array::from_fn(|k| head[k] - f64::from(heading[k] * length)), look, 1.0);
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
            let [r, g, b] = linear(streak.look.colour);
            let [er, eg, eb] = linear(streak.look.colour_end);
            out.push([about(streak.head, streak.look.width), about(streak.tail, streak.look.least), [r, g, b, streak.look.glow], [er, eg, eb, streak.left]]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_streak_reaches_back_from_its_round_no_further_than_the_round_has_flown() {
        let mut streaks = Streaks::default();
        streaks.behind([10.0, 2.0, -50.0], [0.0, 0.0, -1.0], 100.0, &Look::BULLET);
        streaks.behind([10.0, 2.0, -5.0], [0.0, 0.0, -1.0], 5.0, &Look::BULLET);
        streaks.behind([10.0, 2.0, 0.0], [0.0, 0.0, -1.0], 0.0, &Look::BULLET);
        assert_eq!(streaks.count(), 2, "a round that has not left its gun draws nothing");
        let mut out = Vec::new();
        streaks.written([10.0, 0.0, 0.0], &mut out);
        assert_eq!(out[0][0], [0.0, 2.0, -50.0, Look::BULLET.width], "the round, about the origin");
        assert!((out[0][1][2] - (-50.0 + Look::BULLET.length)).abs() < 1e-4, "its whole length behind it: {:?}", out[0][1]);
        assert!(out[1][1][2].abs() < 1e-4, "the second ends at its muzzle: {:?}", out[1][1]);
    }

    #[test]
    fn a_frames_streaks_are_drawn_once_and_no_more_than_fit() {
        let mut streaks = Streaks::default();
        for i in 0..CAPACITY + 10 {
            streaks.add([i as f64, 0.0, 0.0], [i as f64, 0.0, 1.0], &Look::SHELL, 1.0);
        }
        let mut out = Vec::new();
        streaks.written([0.0; 3], &mut out);
        assert_eq!(out.len(), CAPACITY);
        assert_eq!(out[0][2][3], Look::SHELL.glow);
        assert!(out[0][2][0] > out[0][3][0] - 1e-6 && out[0][2][2] > out[0][3][2], "it cools from yellow to orange: {:?}", out[0]);
        streaks.written([0.0; 3], &mut out);
        assert!(out.is_empty(), "the next frame starts with none");
    }
}
