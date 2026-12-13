//! The local soldier, predicted, for both clients: the Quest steps `sim` with it directly, and the
//! browser through `crates/sim-wasm` (`client/src/sim/predict.ts` is a thin wrapper round it).
//!
//! Every tick the input is stepped at once and kept until the server acknowledges it. When a snapshot
//! arrives, the server's state replaces ours, the acknowledged inputs are dropped and the rest are
//! stepped again on top. What difference remains is not snapped but kept as an offset to draw with,
//! which decays, so small corrections never pop.

use shared::consts::{BACKPACK_SPEED, TICK_DT};
use shared::items::{HOTBAR_SLOTS, ITEM_NONE, aim_speed_scale, fills_hands, hotbar_index};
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

/// What the soldier has about them that changes how an input moves them: the item in each hotbar
/// slot (`ITEM_*`, as our own entity's hotbar has it) and whether they carry the backpack. The browser
/// gives it through `predictLoadout` (`loadout` in `client/src/sim/predict.ts`) before each input it
/// predicts and each reconcile, from the player's hotbar and backpack.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Loadout {
    pub items: [u8; HOTBAR_SLOTS],
    pub carrying: bool,
}

impl Loadout {
    /// The share of walking speed `input` moves the soldier at (slower aiming a gun, faster with the
    /// backpack, `BACKPACK_SPEED`), and whether the item it has in hand fills the hands, which leaves
    /// skis no poles.
    pub fn of(&self, input: &InputFrame) -> (f32, bool) {
        let item = hotbar_index(input.slot).map_or(ITEM_NONE, |slot| self.items[slot]);
        let carried = if self.carrying { BACKPACK_SPEED } else { 1.0 };
        (aim_speed_scale(item, input.buttons) * carried, fills_hands(item))
    }
}

/// One input not yet acknowledged.
#[derive(Clone, Copy)]
struct Pending {
    input: InputFrame,
    /// The server tick it was first stepped at, if known.
    tick: Option<u32>,
}

pub struct Predictor {
    /// State after the newest input.
    pub state: Character,
    /// State one tick earlier, so drawing can blend between ticks.
    pub previous: Character,
    /// The server tick `state` was stepped at, which the waves a swimmer floats on were at, if known.
    pub state_tick: Option<u32>,
    /// The same for `previous`.
    pub previous_tick: Option<u32>,
    /// What the soldier has about them, read each time an input is stepped, the first time and every
    /// replay alike: the newest hotbar is nearer what the server steps the input with than the one it
    /// was first stepped with. The caller keeps it up to date.
    pub loadout: Loadout,
    pending: VecDeque<Pending>,
    /// Offset left by corrections, metres, decaying to zero: drawn, never simulated.
    pub error: [f32; 3],
    /// Size of the last correction, metres.
    pub last_correction: f32,
}

impl Predictor {
    pub fn new(initial: Character) -> Self {
        Self {
            state: initial,
            previous: initial,
            state_tick: None,
            previous_tick: None,
            loadout: Loadout::default(),
            pending: VecDeque::new(),
            error: [0.0; 3],
            last_correction: 0.0,
        }
    }

    /// Steps one new input now, at server tick `tick` (the server's tick about now) if known.
    pub fn apply(&mut self, stepper: &mut impl Stepper, input: InputFrame, tick: Option<u32>) {
        self.previous = self.state;
        self.previous_tick = self.state_tick;
        if let Some(tick) = tick {
            stepper.set_tick(tick);
        }
        let (speed_scale, armed) = self.loadout.of(&input);
        stepper.step(&mut self.state, &input, speed_scale, armed);
        self.state_tick = tick;
        self.remember(Pending { input, tick });
    }

    /// Remembers an input without stepping it, while the soldier does not move (seated, dead): if they
    /// get out before the server's acknowledgement catches up, it is stepped over the state it reports.
    pub fn record(&mut self, input: InputFrame, tick: Option<u32>) {
        self.remember(Pending { input, tick });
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

    /// Rewinds to the server's state as of input `ack`, at server tick `tick` if known, then steps
    /// everything newer again, each input at the tick it was first stepped at (the snapshot's when
    /// that is not known), so a swimmer floats on the same waves as before rather than all on the
    /// snapshot's. With neither known the sim's clock is left as it is.
    pub fn reconcile(&mut self, stepper: &mut impl Stepper, ack: u32, authoritative: Character, tick: Option<u32>) {
        self.acknowledge(ack);
        let before = self.state.position;
        let mut state = authoritative;
        let mut previous = state;
        let (mut state_tick, mut previous_tick) = (tick, tick);
        for pending in &self.pending {
            previous = state;
            previous_tick = state_tick;
            let stepped = pending.tick.or(tick);
            if let Some(stepped) = stepped {
                stepper.set_tick(stepped);
            }
            let (speed_scale, armed) = self.loadout.of(&pending.input);
            stepper.step(&mut state, &pending.input, speed_scale, armed);
            state_tick = stepped;
        }
        let delta = [before[0] - state.position[0], before[1] - state.position[1], before[2] - state.position[2]];
        self.last_correction = delta.iter().map(|d| d * d).sum::<f32>().sqrt();
        // Nothing to blend from: a snap, or nothing stepped on top of the server's state.
        let snapped = self.last_correction > SNAP_DISTANCE;
        if snapped {
            self.error = [0.0; 3];
            previous = state;
        } else {
            for (error, d) in self.error.iter_mut().zip(delta) {
                *error += d;
            }
        }
        self.state = state;
        self.previous = previous;
        self.state_tick = state_tick;
        self.previous_tick = if snapped || self.pending.is_empty() { state_tick } else { previous_tick };
    }

    /// Puts the soldier at `position`, metres, at once: the tick before too, with no correction left
    /// to draw. For a dev or bench script that moves the player about; the next snapshot puts them
    /// where the server has them.
    pub fn place(&mut self, position: [f32; 3]) {
        self.state.position = position;
        self.previous.position = position;
        self.error = [0.0; 3];
    }

    /// The server tick of the position `render_position(alpha, ..)` draws, blended as it is; `None`
    /// before the clock is known. An `f64`: an `f32` holds no fraction of a tick once a server has been
    /// up for some 77 hours.
    pub fn render_tick(&self, alpha: f64) -> Option<f64> {
        let a = f64::from(self.previous_tick.or(self.state_tick)?);
        let b = self.state_tick.map_or(a, f64::from);
        Some(a + (b - a) * alpha)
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
    use shared::consts::BUTTON_ALT;
    use shared::items::{ITEM_AK5, ITEM_GRENADE, SLOT_NONE, def};

    /// Moves a soldier a metre along x for each step forward, at its speed scale, as a stand-in for
    /// the physics, and keeps what it was asked: each tick set, and whether each step had a gun in hand.
    #[derive(Default)]
    struct Line {
        ticks: Vec<u32>,
        armed: Vec<bool>,
    }

    impl Stepper for Line {
        fn set_tick(&mut self, tick: u32) {
            self.ticks.push(tick);
        }
        fn step(&mut self, character: &mut Character, input: &InputFrame, speed_scale: f32, armed: bool) {
            character.position[0] += f32::from(input.forward.signum()) * speed_scale;
            self.armed.push(armed);
        }
    }

    fn forward(seq: u32) -> InputFrame {
        InputFrame { seq, forward: 127, ..Default::default() }
    }

    #[test]
    fn a_snapshot_that_agrees_leaves_no_correction() {
        let mut predictor = Predictor::new(Character::default());
        for seq in 1..=5 {
            predictor.apply(&mut Line::default(), forward(seq), None);
        }
        // The server has applied the first three.
        let server = Character { position: [3.0, 0.0, 0.0], ..Default::default() };
        predictor.reconcile(&mut Line::default(), 3, server, Some(100));
        assert_eq!(predictor.state.position, [5.0, 0.0, 0.0]);
        assert_eq!(predictor.last_correction, 0.0);
        assert_eq!(predictor.pending(), 2);
    }

    #[test]
    fn a_small_disagreement_is_drawn_away_and_a_big_one_snaps() {
        let mut predictor = Predictor::new(Character::default());
        predictor.apply(&mut Line::default(), forward(1), None);
        predictor.reconcile(&mut Line::default(), 1, Character { position: [1.5, 0.0, 0.0], ..Default::default() }, Some(10));
        assert!((predictor.error[0] + 0.5).abs() < 1e-6, "kept as an offset to draw");
        let drawn = predictor.render_position(1.0, 0.0);
        assert!((drawn[0] - 1.0).abs() < 1e-6, "still drawn where it was");
        predictor.reconcile(&mut Line::default(), 1, Character { position: [40.0, 0.0, 0.0], ..Default::default() }, Some(11));
        assert_eq!(predictor.error, [0.0; 3]);
        assert_eq!(predictor.previous.position, predictor.state.position);
    }

    #[test]
    fn the_hotbar_is_asked_whether_a_gun_is_in_hand_tick_by_tick_and_on_replay() {
        let mut line = Line::default();
        let mut predictor = Predictor::new(Character::default());
        predictor.loadout.items[0] = ITEM_AK5;
        // The first input has nothing in hand, the second the rifle in slot 0.
        predictor.apply(&mut line, InputFrame { slot: SLOT_NONE, ..forward(1) }, None);
        predictor.apply(&mut line, InputFrame { slot: 0, ..forward(2) }, None);
        predictor.reconcile(&mut line, 1, Character { position: [1.0, 0.0, 0.0], ..Default::default() }, None);
        assert_eq!(line.armed, [false, true, true]);
    }

    #[test]
    fn a_replay_walks_at_the_speed_the_newest_hotbar_and_backpack_give() {
        let mut predictor = Predictor::new(Character::default());
        predictor.apply(&mut Line::default(), forward(1), None);
        // The backpack is picked up after the first input: the server, which has heard neither yet,
        // steps both with it on.
        predictor.loadout.carrying = true;
        predictor.apply(&mut Line::default(), forward(2), None);
        assert_eq!(predictor.state.position[0], 1.0 + BACKPACK_SPEED);
        predictor.reconcile(&mut Line::default(), 0, Character::default(), Some(5));
        assert_eq!(predictor.state.position[0], 2.0 * BACKPACK_SPEED);
    }

    #[test]
    fn the_loadout_slows_a_soldier_aiming_a_gun_speeds_one_with_the_backpack_and_fills_hands_that_shoot() {
        let loadout = Loadout { items: [ITEM_AK5, ITEM_GRENADE, 0, 0, 0], carrying: false };
        let aiming = def(ITEM_AK5).unwrap().aim_speed;
        assert!(aiming < 1.0);
        assert_eq!(loadout.of(&InputFrame { slot: 0, buttons: BUTTON_ALT, ..Default::default() }), (aiming, true));
        assert_eq!(loadout.of(&InputFrame { slot: 0, ..Default::default() }), (1.0, true));
        // A grenade is not aimed down, and leaves a hand for a pole.
        assert_eq!(loadout.of(&InputFrame { slot: 1, buttons: BUTTON_ALT, ..Default::default() }), (1.0, false));
        assert_eq!(loadout.of(&InputFrame { slot: SLOT_NONE, buttons: BUTTON_ALT, ..Default::default() }), (1.0, false));
        let carrying = Loadout { carrying: true, ..loadout };
        assert_eq!(carrying.of(&InputFrame { slot: 0, buttons: BUTTON_ALT, ..Default::default() }), (aiming * BACKPACK_SPEED, true));
    }

    #[test]
    fn each_input_is_stepped_on_the_waves_of_the_tick_it_was_made_at_and_replayed_on_the_same_tick() {
        let mut line = Line::default();
        let mut predictor = Predictor::new(Character::default());
        for (seq, tick) in [(1, 100), (2, 101), (3, 102)] {
            predictor.apply(&mut line, forward(seq), Some(tick));
        }
        assert!((predictor.render_tick(0.25).unwrap() - 101.25).abs() < 1e-4);
        line.ticks.clear();
        predictor.reconcile(&mut line, 1, Character { position: [1.0, 0.0, 0.0], ..Default::default() }, Some(103));
        assert_eq!(line.ticks, [101, 102]);
        assert_eq!((predictor.previous_tick, predictor.state_tick), (Some(101), Some(102)));
    }

    #[test]
    fn an_input_made_before_the_clock_was_known_is_replayed_on_the_snapshots_tick_or_on_none() {
        let mut line = Line::default();
        let mut predictor = Predictor::new(Character::default());
        predictor.apply(&mut line, forward(1), None);
        assert_eq!(predictor.render_tick(0.5), None, "no tick to show before the clock is known");
        predictor.reconcile(&mut line, 0, Character::default(), None);
        assert!(line.ticks.is_empty(), "the sim's clock is left alone: {:?}", line.ticks);
        assert_eq!(predictor.render_tick(0.5), None);
        predictor.reconcile(&mut line, 0, Character::default(), Some(40));
        assert_eq!(line.ticks, [40]);
        assert_eq!((predictor.previous_tick, predictor.state_tick), (Some(40), Some(40)));
        // With nothing to step again, both are the snapshot's.
        predictor.reconcile(&mut line, 1, Character::default(), Some(41));
        assert_eq!((predictor.previous_tick, predictor.state_tick), (Some(41), Some(41)));
    }

    #[test]
    fn inputs_recorded_in_a_seat_are_stepped_over_the_state_after_getting_out() {
        let mut predictor = Predictor::new(Character::default());
        predictor.apply(&mut Line::default(), forward(1), None);
        for seq in 2..=5 {
            predictor.record(forward(seq), None);
        }
        assert_eq!(predictor.state.position[0], 1.0, "a seated soldier does not walk");
        predictor.acknowledge(3);
        assert_eq!(predictor.pending(), 2);
        predictor.reconcile(&mut Line::default(), 3, Character { position: [20.0, 0.0, 0.0], ..Default::default() }, Some(9));
        assert_eq!(predictor.state.position[0], 22.0);
        assert!((predictor.render_position(1.0, 0.0)[0] - 22.0).abs() < 1e-6, "a teleport snaps");
    }

    #[test]
    fn a_soldier_placed_somewhere_is_drawn_there_at_once() {
        let mut predictor = Predictor::new(Character::default());
        predictor.apply(&mut Line::default(), forward(1), None);
        predictor.reconcile(&mut Line::default(), 0, Character { position: [1.5, 0.0, 0.0], ..Default::default() }, None);
        predictor.place([100.0, 5.0, -20.0]);
        assert_eq!(predictor.render_position(0.5, 0.0), [100.0, 5.0, -20.0]);
        predictor.apply(&mut Line::default(), forward(2), None);
        assert_eq!(predictor.state.position, [101.0, 5.0, -20.0]);
    }
}
