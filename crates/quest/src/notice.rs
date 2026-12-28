//! A word to the player hung in front of their eyes for a moment, such as that the ape's height
//! has been measured again (APE.md), or what is called out to their side of a front. It is a panel of the HUD's, as the
//! one on the wrist is.

use vkengine::hud::{Align, Line, Sheet, rgb};

/// How long a notice is shown, seconds, and what is called out to a side, which is more to read.
pub const NOTICE: f64 = 1.5;
const CALL: f64 = 3.5;
/// How many lines that have come one after the other are shown at once.
const MOST: usize = 4;
/// How long before its end it starts to fade, seconds.
const FADE: f64 = 0.5;
/// How far ahead of the eyes it hangs, level with the ground, metres.
const AHEAD: f32 = 0.7;
/// How far under the eyes it hangs, metres.
const UNDER: f32 = 0.12;
/// How tall its letters are, metres.
const LETTER: f32 = 0.022;
/// The plate's colour and the letters', as 0xRRGGBB.
const PLATE: u32 = 0x10_14_18;
/// The plate's colour under what is told of the enemy.
const ALARM: u32 = 0xb7_1c_1c;
const INK: u32 = 0xE8_F0_F4;

/// The notice being shown, if any.
#[derive(Default)]
pub struct Notice {
    sheet: Sheet,
    /// What it says, a line each.
    lines: Vec<String>,
    /// Its plate's colour.
    plate: u32,
    /// When it is gone, seconds of the app's clock.
    until: Option<f64>,
}

/// Where a notice hangs and how much of it shows: its middle, metres, how it is turned (a unit
/// quaternion x, y, z, w), 0 to 1, and its lines.
pub type Hung<'a> = ([f32; 3], [f32; 4], f32, &'a [Line]);

impl Notice {
    /// Shows `text` from `now` on, in place of whatever was shown.
    pub fn show(&mut self, text: &str, now: f64) {
        self.lines.clear();
        self.add(text, now);
    }

    /// Shows `text` from `now` on, under whatever still is.
    pub fn add(&mut self, text: &str, now: f64) {
        self.put(&[text], None, now + NOTICE, now);
    }

    /// Shows what is called out to the player's side, in place of whatever was shown, on red if it is about the enemy: what it is on
    /// one line, and what comes after its colon on the next.
    pub fn call(&mut self, text: &str, alarm: bool, now: f64) {
        self.lines.clear();
        let lines: Vec<&str> = text.split(": ").collect();
        self.put(&lines, Some(if alarm { ALARM } else { PLATE }), now + CALL, now);
    }

    /// Shows `lines` under whatever still is, on a plate of the colour `plate` or the one there is, all of it until `until` at the least.
    fn put(&mut self, lines: &[&str], plate: Option<u32>, until: f64, now: f64) {
        let shown = self.until.filter(|&until| now < until);
        if shown.is_none() {
            self.lines.clear();
        }
        self.plate = plate.or(shown.map(|_| self.plate)).unwrap_or(PLATE);
        self.lines.extend(lines.iter().map(|&line| line.to_owned()));
        let surplus = self.lines.len().saturating_sub(MOST);
        self.lines.drain(..surplus);
        let width = self.lines.iter().map(|line| vkengine::hud::width_of(line, LETTER)).fold(0.0, f32::max);
        let (row, rows) = (LETTER * 1.6, self.lines.len() as f32);
        self.sheet.clear();
        self.sheet.plate([0.0, 0.0], [width + 0.05, LETTER + row * rows], LETTER, 0.0, rgb(self.plate, 0.8));
        for (n, line) in self.lines.iter().enumerate() {
            let middle = row * ((rows - 1.0) * 0.5 - n as f32);
            self.sheet.text([0.0, middle - LETTER * 0.5], LETTER, rgb(INK, 1.0), line, Align::Centre);
        }
        self.until = Some(shown.map_or(until, |shown| shown.max(until)));
    }

    /// What it says while it is shown.
    pub fn said(&self) -> &str {
        self.sheet.said()
    }

    /// The notice at `now` for eyes at `eye` that look along `ahead`, about the same origin; `None`
    /// once it has been shown for long enough. It stays upright and ahead of the eyes as the
    /// head turns, and faces them.
    pub fn hung(&mut self, eye: [f32; 3], ahead: [f32; 3], now: f64) -> Option<Hung<'_>> {
        let left = self.until? - now;
        if left <= 0.0 {
            self.until = None;
            return None;
        }
        let length = ahead[0].hypot(ahead[2]).max(1e-3);
        let (x, z) = (ahead[0] / length, ahead[2] / length);
        // Turned about the vertical so that its face, its own +z, looks back at the eyes.
        let half = (-x).atan2(-z) * 0.5;
        let fade = (left / FADE).min(1.0) as f32;
        Some(([eye[0] + x * AHEAD, eye[1] - UNDER, eye[2] + z * AHEAD], [0.0, half.sin(), 0.0, half.cos()], fade, &self.sheet.lines))
    }
}

/// When the ape's height is next measured, and whether it is time.
#[derive(Default)]
pub struct Measuring {
    /// The time it is due at, seconds of the app's clock.
    at: Option<f64>,
}

impl Measuring {
    /// How long after the headset is put on the height is measured, seconds: the session comes
    /// into focus while the headset is still being pulled onto the head.
    pub const SETTLE: f64 = 1.5;

    /// The headset has just been put on at `now`.
    pub fn worn(&mut self, now: f64) {
        self.at = Some(now + Self::SETTLE);
    }

    /// The player asks for it at `now`.
    pub fn asked(&mut self, now: f64) {
        self.at = Some(now);
    }

    /// Whether to measure at `now`; said once for each time it was due.
    pub fn due(&mut self, now: f64) -> bool {
        let due = self.at.is_some_and(|at| now >= at);
        if due {
            self.at = None;
        }
        due
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vkengine::maths::rotate;

    #[test]
    fn a_notice_hangs_ahead_of_the_eyes_and_faces_them_whichever_way_the_head_is_turned() {
        for ahead in [[0.0, 0.0, -1.0], [1.0, -0.4, 0.0], [-0.6, 0.3, 0.8]] {
            let mut notice = Notice::default();
            notice.show("HEIGHT SET", 10.0);
            let eye = [2.0, 1.5, -3.0];
            let (middle, orientation, fade, lines) = notice.hung(eye, ahead, 10.1).unwrap();
            assert!(!lines.is_empty());
            assert_eq!(fade, 1.0);
            let to_eye = [eye[0] - middle[0], 0.0, eye[2] - middle[2]];
            assert!((to_eye[0].hypot(to_eye[2]) - AHEAD).abs() < 1e-4);
            assert!((eye[1] - middle[1] - UNDER).abs() < 1e-6);
            // It lies the way the eyes look, and its face is turned back to them.
            assert!(-(to_eye[0] * ahead[0] + to_eye[2] * ahead[2]) > 0.0);
            let face = rotate(orientation, [0.0, 0.0, 1.0]);
            assert!((face[0] * to_eye[0] + face[2] * to_eye[2]) / AHEAD > 0.999, "{face:?} {to_eye:?}");
        }
    }

    #[test]
    fn a_notice_says_what_it_was_given_fades_and_is_gone_after_its_time() {
        let mut notice = Notice::default();
        assert!(notice.hung([0.0; 3], [0.0, 0.0, -1.0], 1.0).is_none());
        notice.show("HEIGHT SET", 1.0);
        assert_eq!(notice.said().trim(), "HEIGHT SET");
        let fade = notice.hung([0.0; 3], [0.0, 0.0, -1.0], 1.0 + NOTICE - FADE * 0.5).unwrap().2;
        assert!((fade - 0.5).abs() < 1e-3);
        assert!(notice.hung([0.0; 3], [0.0, 0.0, -1.0], 1.0 + NOTICE).is_none());
    }

    #[test]
    fn what_comes_while_a_notice_is_shown_goes_under_it() {
        let mut notice = Notice::default();
        notice.add("+10 Tank destroyed", 1.0);
        notice.add("+5 Junction taken", 1.2);
        assert!(notice.said().contains("Tank") && notice.said().contains("Junction"), "{}", notice.said());
        notice.add("+3 Junction held", 1.2 + NOTICE);
        assert_eq!(notice.said().trim(), "+3 Junction held");
    }

    #[test]
    fn a_call_stands_longer_and_what_it_asks_of_the_player_on_a_line_of_its_own() {
        let mut notice = Notice::default();
        notice.add("+10 Tank destroyed", 1.0);
        notice.call("Attack on The works: climb aboard at Grubbe airfield", false, 1.2);
        assert_eq!(notice.lines, ["Attack on The works", "climb aboard at Grubbe airfield"]);
        notice.add("+5 Junction taken", 2.0);
        assert!(notice.hung([0.0; 3], [0.0, 0.0, -1.0], 1.2 + CALL - 0.1).is_some() && notice.said().contains("works"));
        assert!(notice.hung([0.0; 3], [0.0, 0.0, -1.0], 1.2 + CALL).is_none());
    }

    #[test]
    fn the_apes_height_is_measured_again_once_the_headset_has_settled_on_a_head() {
        let mut measuring = Measuring::default();
        assert!(!measuring.due(0.0));
        measuring.worn(5.0);
        assert!(!measuring.due(5.0 + Measuring::SETTLE - 0.1));
        assert!(measuring.due(5.0 + Measuring::SETTLE));
        assert!(!measuring.due(5.0 + Measuring::SETTLE + 0.1), "measured once");
    }

    #[test]
    fn a_press_measures_it_at_once() {
        let mut measuring = Measuring::default();
        measuring.worn(5.0);
        measuring.asked(5.2);
        assert!(measuring.due(5.2));
        assert!(!measuring.due(9.0));
    }
}
