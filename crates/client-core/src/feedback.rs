//! What the player is shown of the hits they deal and take, and of their own death: a marker when
//! their shot lands, a flash at the edge of the view and arcs towards where harm came from, a
//! heartbeat when little health is left, and the count down to rising as a ghost. Fed `Hit`
//! messages and the soldier's own state, read each frame. For both clients: the browser's through
//! `sim-wasm` (PARITY.md).

use shared::consts::{PLAYER_MAX_HP, RESPAWN_TICKS, TICK_RATE};
use shared::protocol::{HIT_DEALT, HIT_KILL, HIT_TAKEN, Hit};
use shared::quant::{from_mrad, wrap_angle};

/// A hit marker lasts this long, seconds; the one that finishes someone lasts longer.
pub const MARKER: f64 = 0.17;
pub const KILL_MARKER: f64 = 0.48;
/// Hits dealt this close together, seconds, add up in the amount a marker carries.
const JOIN: f64 = 0.45;
/// How long the flash at the edge of the view takes to fade, seconds.
pub const VIGNETTE: f64 = 0.65;
/// How long an arc towards where harm came from is shown, seconds.
pub const ARC: f64 = 1.3;
/// The most arcs shown at once: the oldest gives way.
pub const ARCS: usize = 6;
/// How long one heartbeat is, seconds, and the share of it in which it rises.
const BEAT: f64 = 1.1;
const BEAT_RISE: f64 = 0.3;

/// The marker of a shot of one's own that landed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Marker {
    /// 0 as it appears, 1 as it ends.
    pub progress: f32,
    pub kill: bool,
    /// The health taken by the burst of hits it shows.
    pub amount: u32,
}

/// An arc towards where harm came from.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Arc {
    /// Clockwise from straight ahead, radians, seen from above: where to turn to face the harm.
    pub angle: f32,
    /// How strongly it is drawn, 0 to 1.
    pub alpha: f32,
}

/// What to draw of the hits.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HitView {
    pub marker: Option<Marker>,
    /// The strength of the red flash at the edge of the view, 0 to 1.
    pub vignette: f32,
    pub arcs: Vec<Arc>,
}

#[derive(Clone, Copy, Debug)]
struct Harm {
    at: f64,
    /// The yaw from the player towards where it came from (0 faces -Z, + turns left), radians.
    bearing: f32,
    strength: f32,
}

/// The hits dealt and taken lately, and when the soldier died.
#[derive(Clone, Debug)]
pub struct Feedback {
    dealt_at: f64,
    dealt_kill: bool,
    dealt_amount: u32,
    hurt_at: f64,
    hurt_strength: f32,
    harms: Vec<Harm>,
    /// When the soldier was first seen dead in this death, seconds.
    died_at: Option<f64>,
}

impl Default for Feedback {
    fn default() -> Self {
        Self { dealt_at: f64::NEG_INFINITY, dealt_kill: false, dealt_amount: 0, hurt_at: f64::NEG_INFINITY, hurt_strength: 0.0, harms: Vec::new(), died_at: None }
    }
}

impl Feedback {
    /// A `Hit` the server sent at `now`, seconds. Returns how hard a hit taken was, 0 to 1, for the
    /// hands to feel; 0 for a hit dealt.
    pub fn receive(&mut self, hit: &Hit, now: f64) -> f32 {
        self.take(hit.role, hit.kind, hit.amount, hit.bearing.map(from_mrad), now)
    }

    /// A hit of `role` and `kind` (`HIT_*`) for `amount` of health at `now`, seconds, from
    /// `bearing`, the yaw towards where it came from, radians, if it has one: `receive` taken apart,
    /// for a client that decodes the message itself (the browser). Returns how hard a hit taken was.
    pub fn take(&mut self, role: u8, kind: u8, amount: u8, bearing: Option<f32>, now: f64) -> f32 {
        if role == HIT_DEALT {
            let joined = now - self.dealt_at < JOIN;
            self.dealt_amount = if joined { self.dealt_amount } else { 0 } + u32::from(amount);
            self.dealt_kill = (joined && self.dealt_kill) || kind == HIT_KILL;
            self.dealt_at = now;
            0.0
        } else if role == HIT_TAKEN {
            let strength = (0.3 + f32::from(amount) / 60.0).min(1.0);
            // A new hit never weakens a flash still fading.
            self.hurt_strength = strength.max(self.vignette(now));
            self.hurt_at = now;
            if let Some(bearing) = bearing {
                self.harms.push(Harm { at: now, bearing, strength });
                if self.harms.len() > ARCS {
                    self.harms.remove(0);
                }
            }
            strength
        } else {
            0.0
        }
    }

    fn vignette(&self, now: f64) -> f32 {
        let left = (1.0 - (now - self.hurt_at) / VIGNETTE) as f32;
        if left > 0.0 { self.hurt_strength * left * left } else { 0.0 }
    }

    /// Forgets the hits, as on taking shape again or leaving the game.
    pub fn clear(&mut self) {
        *self = Self { died_at: self.died_at, ..Self::default() };
    }

    /// What to draw at `now`, with the head looking along `yaw` (0 faces -Z, + turns left).
    pub fn view(&mut self, now: f64, yaw: f32) -> HitView {
        let length = if self.dealt_kill { KILL_MARKER } else { MARKER };
        let progress = (now - self.dealt_at) / length;
        self.harms.retain(|harm| now - harm.at < ARC);
        HitView {
            marker: (0.0..1.0).contains(&progress).then_some(Marker { progress: progress as f32, kill: self.dealt_kill, amount: self.dealt_amount }),
            vignette: self.vignette(now),
            arcs: self.harms.iter().map(|harm| Arc { angle: wrap_angle(yaw - harm.bearing), alpha: harm.strength * (1.0 - (now - harm.at) / ARC) as f32 }).collect(),
        }
    }

    /// Tells it whether the soldier is dead at `now`, each frame. Returns true the moment they die.
    pub fn alive_or_dead(&mut self, dead: bool, now: f64) -> bool {
        match (dead, self.died_at) {
            (true, None) => {
                self.died_at = Some(now);
                true
            }
            (false, Some(_)) => {
                self.died_at = None;
                self.clear();
                false
            }
            _ => false,
        }
    }

    /// How long the soldier has been dead, seconds, if they are.
    pub fn dead_for(&self, now: f64) -> Option<f32> {
        self.died_at.map(|at| (now - at) as f32)
    }

    /// The whole seconds left until the dead soldier rises as a ghost, counted down from when they
    /// were seen to die; `None` when alive, 0 once the time is up.
    pub fn rising_in(&self, now: f64) -> Option<u32> {
        let left = f64::from(RESPAWN_TICKS) / f64::from(TICK_RATE) - (now - self.died_at?);
        Some(left.max(0.0).ceil() as u32)
    }
}

/// How strongly the heartbeat shows at `now`, seconds, with `hp` of health left: nothing above a
/// quarter of the whole or when dead, else 0.2 rising to 0.5 and falling back with each beat.
pub fn heartbeat(hp: u8, now: f64) -> f32 {
    if hp == 0 || hp > PLAYER_MAX_HP / 4 {
        return 0.0;
    }
    let t = now.rem_euclid(BEAT) / BEAT;
    let beat = if t < BEAT_RISE { t / BEAT_RISE } else { (1.0 - t) / (1.0 - BEAT_RISE) };
    (0.2 + 0.3 * beat) as f32
}

/// How loud a heartbeat that began after `before` and by `now`, seconds, is heard, 0 to 1, with `hp`
/// of health left; `None` if none began: one starts each time `heartbeat` begins to rise, louder the
/// nearer to death.
pub fn beat_heard(hp: u8, before: f64, now: f64) -> Option<f32> {
    let low = PLAYER_MAX_HP / 4;
    (hp > 0 && hp <= low && (now / BEAT).floor() > (before / BEAT).floor()).then(|| 0.5 + 0.5 * (1.0 - f32::from(hp) / f32::from(low)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::protocol::{HIT_BODY, S_HIT};
    use shared::quant::to_mrad;
    use std::f32::consts::FRAC_PI_2;

    fn hit(role: u8, kind: u8, amount: u8, bearing: Option<f32>) -> Hit {
        Hit { tag: S_HIT, role, kind, amount, weapon: 0, bearing: bearing.map(to_mrad), x: 0, y: 0, z: 0, target: 0 }
    }

    #[test]
    fn a_hit_taken_flashes_the_edge_of_the_view_and_fades() {
        let mut feedback = Feedback::default();
        let felt = feedback.receive(&hit(HIT_TAKEN, HIT_BODY, 30, None), 10.0);
        assert!((felt - 0.8).abs() < 1e-6);
        assert!((feedback.view(10.0, 0.0).vignette - 0.8).abs() < 1e-6);
        let half = feedback.view(10.0 + VIGNETTE / 2.0, 0.0).vignette;
        assert!(half > 0.0 && half < 0.8);
        assert_eq!(feedback.view(10.0 + VIGNETTE, 0.0).vignette, 0.0);
        // A light hit while a heavy one fades does not dim the flash.
        feedback.receive(&hit(HIT_TAKEN, HIT_BODY, 60, None), 20.0);
        let before = feedback.view(20.1, 0.0).vignette;
        feedback.receive(&hit(HIT_TAKEN, HIT_BODY, 1, None), 20.1);
        assert!(feedback.view(20.1, 0.0).vignette >= before);
    }

    #[test]
    fn an_arc_points_from_where_the_head_looks_to_where_the_harm_came_from() {
        let mut feedback = Feedback::default();
        // Harm from the west (a yaw of +90 degrees turns left from -Z to -X).
        feedback.receive(&hit(HIT_TAKEN, HIT_BODY, 20, Some(FRAC_PI_2)), 0.0);
        // Looking north it is to the left: a quarter turn anticlockwise.
        let north = feedback.view(0.0, 0.0);
        assert!((north.arcs[0].angle + FRAC_PI_2).abs() < 2e-3);
        // Looking west it is straight ahead.
        assert!(feedback.view(0.1, FRAC_PI_2).arcs[0].angle.abs() < 2e-3);
        assert!(feedback.view(ARC + 0.01, 0.0).arcs.is_empty());
    }

    #[test]
    fn no_more_than_six_arcs_are_kept_and_the_oldest_goes_first() {
        let mut feedback = Feedback::default();
        for k in 0..8 {
            feedback.receive(&hit(HIT_TAKEN, HIT_BODY, 5, Some(k as f32 * 0.1)), 0.0);
        }
        let view = feedback.view(0.0, 0.0);
        assert_eq!(view.arcs.len(), ARCS);
        assert!((view.arcs[0].angle + 0.2).abs() < 2e-3);
    }

    #[test]
    fn hits_dealt_close_together_are_one_marker_and_a_kill_keeps_it_longer() {
        let mut feedback = Feedback::default();
        feedback.receive(&hit(HIT_DEALT, HIT_BODY, 20, None), 0.0);
        feedback.receive(&hit(HIT_DEALT, HIT_KILL, 30, None), 0.1);
        let marker = feedback.view(0.1 + MARKER + 0.01, 0.0).marker.expect("a kill's marker outlasts a hit's");
        assert!(marker.kill);
        assert_eq!(marker.amount, 50);
        assert_eq!(feedback.view(0.1 + KILL_MARKER, 0.0).marker, None);
        feedback.receive(&hit(HIT_DEALT, HIT_BODY, 7, None), 5.0);
        let marker = feedback.view(5.0, 0.0).marker.expect("a marker");
        assert!(!marker.kill);
        assert_eq!(marker.amount, 7);
    }

    #[test]
    fn dying_starts_the_count_to_the_ghost_and_living_again_forgets_the_hits() {
        let mut feedback = Feedback::default();
        feedback.receive(&hit(HIT_TAKEN, HIT_BODY, 60, Some(0.0)), 1.0);
        assert!(!feedback.alive_or_dead(false, 1.0));
        assert_eq!(feedback.rising_in(1.0), None);
        assert!(feedback.alive_or_dead(true, 1.0));
        assert!(!feedback.alive_or_dead(true, 1.5));
        assert_eq!(feedback.rising_in(1.0), Some(3));
        assert_eq!(feedback.rising_in(2.5), Some(2));
        assert_eq!(feedback.rising_in(9.0), Some(0));
        assert_eq!(feedback.dead_for(1.5), Some(0.5));
        feedback.alive_or_dead(false, 9.0);
        assert_eq!(feedback.dead_for(9.0), None);
        assert_eq!(feedback.view(1.0, 0.0), HitView::default());
    }

    #[test]
    fn the_heart_beats_only_when_little_health_is_left() {
        assert_eq!(heartbeat(PLAYER_MAX_HP, 0.3), 0.0);
        assert_eq!(heartbeat(0, 0.3), 0.0);
        let low = PLAYER_MAX_HP / 4;
        assert!((heartbeat(low, 0.0) - 0.2).abs() < 1e-6);
        assert!((heartbeat(low, BEAT * BEAT_RISE) - 0.5).abs() < 1e-6);
        assert!(heartbeat(low, BEAT * 0.9) < 0.3);
    }

    #[test]
    fn a_heartbeat_is_heard_once_a_beat_as_the_pulse_begins_and_louder_nearer_death() {
        let low = PLAYER_MAX_HP / 4;
        assert_eq!(beat_heard(PLAYER_MAX_HP, BEAT * 0.9, BEAT * 1.1), None, "not while healthy");
        assert_eq!(beat_heard(low, BEAT * 0.2, BEAT * 0.8), None, "not within a beat");
        let heard = (0..100).filter(|&n| beat_heard(low, f64::from(n) * 0.05, f64::from(n + 1) * 0.05).is_some()).count();
        assert_eq!(heard, 4, "five seconds hold four beats of 1.1 s");
        assert!(beat_heard(1, BEAT * 0.9, BEAT * 1.1).unwrap() > beat_heard(low, BEAT * 0.9, BEAT * 1.1).unwrap());
    }
}
