//! The local soldier, predicted. Mirrors `client/src/sim/predict.ts`, stepping `sim` directly.
//!
//! Every tick the input is stepped at once and kept until the server acknowledges it. When a snapshot
//! arrives, the server's state replaces ours, the acknowledged inputs are dropped and the rest are
//! stepped again on top. What difference remains is not snapped but kept as an offset to draw with,
//! which decays, so small corrections never pop.

use shared::consts::TICK_DT;
use shared::protocol::InputFrame;
use sim::{Character, Physics};
use std::collections::VecDeque;

/// Inputs older than this are dropped even if never acknowledged (the server dropped them).
const MAX_PENDING: usize = 120;
/// A correction larger than this, metres, is a teleport (a spawn, a respawn), not a misprediction: snap.
pub const SNAP_DISTANCE: f32 = 3.0;
/// How fast the offset a correction leaves decays, per second.
const ERROR_DECAY: f32 = 15.0;

/// What steps the soldier: the world's physics, as the server's.
pub trait Stepper {
    /// Sets the sim's clock: the waves a swimmer floats on run on the server's tick.
    fn set_tick(&mut self, tick: u32);
    /// One tick of `character` under `input`, at `speed_scale` of walking speed and with or without a
    /// gun in hand (`armed`, which leaves skis no poles).
    fn step(&mut self, character: &mut Character, input: &InputFrame, speed_scale: f32, armed: bool);
}

impl Stepper for Physics {
    fn set_tick(&mut self, tick: u32) {
        Physics::set_tick(self, tick);
    }

    fn step(&mut self, character: &mut Character, input: &InputFrame, speed_scale: f32, armed: bool) {
        let ride = if character.ride == 0 { None } else { self.obstacle_velocity(character.ride) };
        self.step_character(character, input, TICK_DT, speed_scale, armed, ride);
        // Which vehicle is under it is the next snapshot's to say once it leaves the ground.
        if !character.grounded {
            character.ride = 0;
        }
    }
}

/// One input not yet acknowledged, with what it was stepped with.
#[derive(Clone, Copy)]
struct Pending {
    input: InputFrame,
    /// The server tick it was first stepped at, if known.
    tick: Option<u32>,
    speed_scale: f32,
    armed: bool,
}

pub struct Predictor {
    /// State after the newest input.
    pub state: Character,
    /// State one tick earlier, so drawing can blend between ticks.
    pub previous: Character,
    pending: VecDeque<Pending>,
    /// Offset left by corrections, metres, decaying to zero: drawn, never simulated.
    pub error: [f32; 3],
    /// Size of the last correction, metres.
    pub last_correction: f32,
}

impl Predictor {
    pub fn new(initial: Character) -> Self {
        Self { state: initial, previous: initial, pending: VecDeque::new(), error: [0.0; 3], last_correction: 0.0 }
    }

    /// Steps one new input now, at server tick `tick` if known.
    pub fn apply(&mut self, stepper: &mut impl Stepper, input: InputFrame, tick: Option<u32>, speed_scale: f32, armed: bool) {
        self.previous = self.state;
        if let Some(tick) = tick {
            stepper.set_tick(tick);
        }
        stepper.step(&mut self.state, &input, speed_scale, armed);
        self.remember(Pending { input, tick, speed_scale, armed });
    }

    /// Remembers an input without stepping it, while the soldier does not move (seated, dead): if they
    /// get out before the server's acknowledgement catches up, it is stepped over the state it reports.
    pub fn record(&mut self, input: InputFrame, tick: Option<u32>, speed_scale: f32, armed: bool) {
        self.remember(Pending { input, tick, speed_scale, armed });
    }

    fn remember(&mut self, pending: Pending) {
        self.pending.push_back(pending);
        if self.pending.len() > MAX_PENDING {
            self.pending.pop_front();
        }
    }

    /// Drops the inputs the server has applied, without touching the state.
    pub fn acknowledge(&mut self, ack: u32) {
        self.pending.retain(|pending| pending.input.seq > ack);
    }

    /// Forgets the inputs not yet acknowledged: a new session never had them, and they must not be
    /// stepped again over what it reports.
    pub fn clear_pending(&mut self) {
        self.pending.clear();
    }

    pub fn pending(&self) -> usize {
        self.pending.len()
    }

    /// Rewinds to the server's state as of input `ack`, at server tick `tick`, then steps everything
    /// newer again, each input at the tick it was first stepped at.
    pub fn reconcile(&mut self, stepper: &mut impl Stepper, ack: u32, authoritative: Character, tick: u32) {
        self.acknowledge(ack);
        let before = self.state.position;
        let mut state = authoritative;
        let mut previous = state;
        for pending in &self.pending {
            previous = state;
            stepper.set_tick(pending.tick.unwrap_or(tick));
            stepper.step(&mut state, &pending.input, pending.speed_scale, pending.armed);
        }
        let delta = [before[0] - state.position[0], before[1] - state.position[1], before[2] - state.position[2]];
        self.last_correction = delta.iter().map(|d| d * d).sum::<f32>().sqrt();
        if self.last_correction > SNAP_DISTANCE {
            self.error = [0.0; 3];
            previous = state;
        } else {
            for (error, d) in self.error.iter_mut().zip(delta) {
                *error += d;
            }
        }
        self.state = state;
        self.previous = previous;
    }

    /// Where to draw the soldier, `alpha` of the way from the previous tick to the newest, with the
    /// correction offset, which decays over the `dt` seconds since the last frame.
    pub fn render_position(&mut self, alpha: f32, dt: f32) -> [f32; 3] {
        let decay = (-ERROR_DECAY * dt).exp();
        let (a, b) = (self.previous.position, self.state.position);
        std::array::from_fn(|i| {
            self.error[i] *= decay;
            a[i] + (b[i] - a[i]) * alpha + self.error[i]
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Moves a soldier a metre along x for each step forward, as a stand-in for the physics.
    struct Line;

    impl Stepper for Line {
        fn set_tick(&mut self, _: u32) {}
        fn step(&mut self, character: &mut Character, input: &InputFrame, speed_scale: f32, _: bool) {
            character.position[0] += f32::from(input.forward.signum()) * speed_scale;
        }
    }

    fn forward(seq: u32) -> InputFrame {
        InputFrame { seq, forward: 127, ..Default::default() }
    }

    #[test]
    fn a_snapshot_that_agrees_leaves_no_correction() {
        let mut predictor = Predictor::new(Character::default());
        for seq in 1..=5 {
            predictor.apply(&mut Line, forward(seq), None, 1.0, false);
        }
        // The server has applied the first three.
        let server = Character { position: [3.0, 0.0, 0.0], ..Default::default() };
        predictor.reconcile(&mut Line, 3, server, 100);
        assert_eq!(predictor.state.position, [5.0, 0.0, 0.0]);
        assert_eq!(predictor.last_correction, 0.0);
        assert_eq!(predictor.pending(), 2);
    }

    #[test]
    fn a_small_disagreement_is_drawn_away_and_a_big_one_snaps() {
        let mut predictor = Predictor::new(Character::default());
        predictor.apply(&mut Line, forward(1), None, 1.0, false);
        predictor.reconcile(&mut Line, 1, Character { position: [1.5, 0.0, 0.0], ..Default::default() }, 10);
        assert!((predictor.error[0] + 0.5).abs() < 1e-6, "kept as an offset to draw");
        let drawn = predictor.render_position(1.0, 0.0);
        assert!((drawn[0] - 1.0).abs() < 1e-6, "still drawn where it was");
        predictor.reconcile(&mut Line, 1, Character { position: [40.0, 0.0, 0.0], ..Default::default() }, 11);
        assert_eq!(predictor.error, [0.0; 3]);
        assert_eq!(predictor.previous.position, predictor.state.position);
    }

    #[test]
    fn replayed_inputs_keep_the_speed_they_were_stepped_at() {
        let mut predictor = Predictor::new(Character::default());
        predictor.apply(&mut Line, forward(1), None, 0.5, false);
        predictor.apply(&mut Line, forward(2), None, 2.0, false);
        predictor.reconcile(&mut Line, 0, Character::default(), 5);
        assert_eq!(predictor.state.position[0], 2.5);
    }
}
