//! The vehicle the local player drives, predicted. Mirrors `client/src/sim/driver.ts`, stepping
//! `sim` directly.
//!
//! The server's own vehicle physics runs here in the same world as the soldier's, where the vehicle
//! stands in for its snapshot solid while it is predicted. Each input drives it at once and is kept
//! until the server acknowledges it; each snapshot puts the vehicle where the server has it and
//! drives the inputs it has not yet acknowledged again. What is left of a correction is kept as an
//! offset to draw with, which decays.
//!
//! Not as the browser's yet: the vehicles round it are not simulated beside it, so one it rams
//! stands like a wall until the server moves it, and a wall it rams does not break until the server
//! says it has.

use shared::consts::TICK_DT;
use shared::protocol::{DAMAGE_SLOTS, InputFrame};
use shared::quat::{NO_TURN, blended, times, undone};
use shared::vehicles::Step;
use crate::titan::Limbs;
use sim::{CarCondition, CarControls, CarMotion, Hand, Physics};
use std::collections::VecDeque;

/// Inputs older than this are dropped even if never acknowledged (the server dropped them).
const MAX_PENDING: usize = 120;
/// A correction larger than this, metres, or than `SNAP_TICKS` of the vehicle's travel when that is
/// more, is a teleport (a respawn, an unflip), not a misprediction: snap.
const SNAP_DISTANCE: f32 = 3.0;
const SNAP_TICKS: f32 = 6.0;
/// How fast the offset a correction leaves decays, per second.
const ERROR_DECAY: f32 = 10.0;
/// A predicted Titan's fist further than this from where the server has it, metres, as of the same
/// input, is put where the server has it: something the prediction did not have stopped it (another
/// Titan, a round's knock). The hands message is acted on as it arrives and the input a couple of ticks
/// later, so the two differ by a few ticks of a fist's travel in a hard swing even when nothing did.
const FIST_PUT_RIGHT: f32 = 4.0;

/// A Titan's feet as a snapshot has them: where each stands in the world (left, right), metres,
/// where it is in its walk, and the share of it the left foot carries.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Feet {
    pub at: [[f32; 3]; 2],
    pub step: Step,
    pub weight: f32,
}

/// The driven vehicle as the newest snapshot has it, which its prediction starts from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Driven {
    pub id: u32,
    /// Its `KIND_*`.
    pub kind: u8,
    /// Its chassis centre, metres, and how it is turned, a unit quaternion (x, y, z, w).
    pub position: [f32; 3],
    pub rotation: [f32; 4],
    /// Its exact motion (the `drive` component).
    pub motion: CarMotion,
    /// The air or stamina in its tank, for a kind that has one.
    pub tank: Option<f32>,
    /// Its health and its parts' damage, as the snapshot carries them, and whether its fuel is out.
    pub hp: u8,
    pub damage: [u8; DAMAGE_SLOTS],
    pub dry: bool,
    /// Whether a tank still has its turret.
    pub turret: bool,
    /// A Titan's feet.
    pub feet: Option<Feet>,
    /// Where a Titan's fists are (left, right), metres in its hull's frame.
    pub fists: Option<[[f32; 3]; 2]>,
}

/// Where the predicted vehicle is: its chassis centre, metres, how it is turned, its velocity, m/s,
/// and how far its front wheels are turned, as a share of its lock (+ right): what its steering wheel
/// shows its driver before the server's word of it comes back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub position: [f32; 3],
    pub rotation: [f32; 4],
    pub velocity: [f32; 3],
    pub steer: f32,
}

#[derive(Default)]
pub struct Driver {
    /// The vehicle predicted and its kind, or 0 for none.
    id: u32,
    kind: u8,
    pending: VecDeque<InputFrame>,
    /// Where it was a tick ago and where it is after the newest input.
    previous: Option<Pose>,
    current: Option<Pose>,
    /// What corrections have left to draw away: an offset, metres, and a turn.
    error_position: [f32; 3],
    error_rotation: Option<[f32; 4]>,
    /// Size of the last correction, metres.
    pub last_correction: f32,
    /// A Titan's limbs a tick ago and after the newest input.
    limbs: [Option<Limbs>; 2],
    /// Where a Titan's fists were predicted to be after each input not yet acknowledged, by its
    /// sequence number, metres in its hull's frame: what the server's are measured against.
    fist_history: VecDeque<(u32, [[f32; 3]; 2])>,
}

impl Driver {
    /// The vehicle being predicted, if one is.
    pub fn driving(&self) -> Option<u32> {
        (self.id != 0).then_some(self.id)
    }

    /// How fast the predicted vehicle goes, m/s; 0 when none is.
    pub fn speed(&self) -> f32 {
        self.current.filter(|_| self.id != 0).map_or(0.0, |pose| pose.velocity.iter().map(|v| v * v).sum::<f32>().sqrt())
    }

    /// Forgets inputs that were never sent, or that a new session never had.
    pub fn clear_pending(&mut self) {
        self.pending.clear();
    }

    /// Drops the inputs the server has applied.
    pub fn acknowledge(&mut self, ack: u32) {
        self.pending.retain(|input| input.seq > ack);
    }

    /// Drives the predicted vehicle, if there is one, by one new input, and remembers the input
    /// either way: the player may be at the wheel before the server's acknowledgement catches up.
    pub fn apply(&mut self, physics: &mut Physics, input: InputFrame) {
        self.pending.push_back(input);
        if self.pending.len() > MAX_PENDING {
            self.pending.pop_front();
        }
        if self.id != 0 {
            self.previous = self.current;
            self.current = self.step(physics, &input);
            self.limbs = [self.limbs[1], self.limbs_of(physics)];
            if let Some(fists) = physics.fists(self.id) {
                self.fist_history.push_back((input.seq, fists.map(|(at, _)| at)));
                if self.fist_history.len() > MAX_PENDING {
                    self.fist_history.pop_front();
                }
            }
        }
    }

    /// What the pilot asks of the fists of the Titan they drive from now on (left, right): they
    /// move here at once, by each new input, as the server will move them when it hears.
    pub fn hands(&self, physics: &mut Physics, hands: [Hand; 2]) {
        if self.id != 0 {
            physics.set_hands(self.id, hands);
        }
    }

    /// The limbs of the vehicle predicted, if it is a Titan.
    fn limbs_of(&self, physics: &Physics) -> Option<Limbs> {
        let (limbs, pose) = (physics.limbs(self.id)?, physics.car_pose(self.id)?);
        Some(Limbs {
            fists: limbs.fists,
            closed: limbs.closed,
            soles: limbs.feet.map(|foot| std::array::from_fn(|k| foot[k] - pose.position[k])),
            step: limbs.step,
            head: [0.0; 2],
        })
    }

    /// The predicted Titan's limbs, `alpha` of the way from the previous tick to the newest.
    pub fn limbs(&self, alpha: f32) -> Option<Limbs> {
        let current = self.limbs[1].filter(|_| self.id != 0)?;
        Some(self.limbs[0].unwrap_or(current).towards(&current, alpha))
    }

    /// One tick of the vehicle under `input`: the server's `drive_car` then `step_cars`.
    fn step(&self, physics: &mut Physics, input: &InputFrame) -> Option<Pose> {
        physics.drive_car(self.id, CarControls::driven(self.kind, input), TICK_DT);
        physics.step_cars(TICK_DT);
        self.read(physics)
    }

    fn read(&self, physics: &Physics) -> Option<Pose> {
        let (pose, motion) = (physics.car_pose(self.id)?, physics.car_motion(self.id)?);
        Some(Pose { position: pose.position, rotation: pose.rotation, velocity: motion.linvel, steer: pose.steer })
    }

    /// Rewinds to the server's state as of input `ack` and drives everything newer again. `tick` is
    /// the snapshot's: the server's next step, which the first input driven again is, so the waves
    /// on open water are where the server has them.
    pub fn reconcile(&mut self, physics: &mut Physics, ack: u32, vehicle: &Driven, tick: u32) {
        self.acknowledge(ack);
        if self.id != vehicle.id || self.kind != vehicle.kind {
            self.leave(physics);
            physics.remove_obstacle(vehicle.id);
            physics.add_car(vehicle.id, vehicle.kind, vehicle.position, 0.0);
            self.id = vehicle.id;
            self.kind = vehicle.kind;
        }
        let before = self.current;
        // A snapshot does not say how fast a Titan's fists go, so they are not put back to it: they
        // stay where the inputs so far have moved them, whatever the replay below does to them. A
        // fist the server has far from where it was predicted to be as of the same input is moved
        // by as much.
        let mut fists = physics.fists(self.id);
        let predicted = self.fist_history.iter().find(|(seq, _)| *seq == ack).map(|(_, at)| *at);
        self.fist_history.retain(|(seq, _)| *seq > ack);
        if let (Some(fists), Some(predicted), Some(told)) = (fists.as_mut(), predicted, vehicle.fists) {
            for (hand, (at, _)) in fists.iter_mut().enumerate() {
                let off: [f32; 3] = std::array::from_fn(|k| told[hand][k] - predicted[hand][k]);
                if off.iter().map(|d| d * d).sum::<f32>() > FIST_PUT_RIGHT * FIST_PUT_RIGHT {
                    // What was predicted after it moves with it, or the next snapshot would put it right again.
                    for (_, later) in &mut self.fist_history {
                        later[hand] = std::array::from_fn(|k| later[hand][k] + off[k]);
                    }
                    *at = std::array::from_fn(|k| at[k] + off[k]);
                }
            }
        }
        physics.set_car_state(self.id, vehicle.position, vehicle.rotation, vehicle.motion, vehicle.tank);
        let condition = CarCondition::of(vehicle.kind, vehicle.hp, vehicle.damage);
        physics.set_car_condition(self.id, if vehicle.dry { condition.dry() } else { condition });
        physics.set_turret(self.id, vehicle.turret);
        if let Some(feet) = vehicle.feet {
            physics.set_feet(self.id, feet.at, feet.step, feet.weight);
        }
        physics.set_tick(tick);
        let mut state = self.read(physics);
        let mut previous = state;
        for input in &self.pending {
            previous = state;
            state = self.step(physics, input);
        }
        self.previous = previous;
        self.current = state;
        if let Some(fists) = fists {
            physics.set_fists(self.id, fists);
        }
        // Its feet are where the replay left them.
        self.limbs[1] = self.limbs_of(physics);
        let (Some(before), Some(state)) = (before, state) else {
            self.last_correction = 0.0;
            self.error_position = [0.0; 3];
            self.error_rotation = None;
            return;
        };
        let delta: [f32; 3] = std::array::from_fn(|k| before.position[k] - state.position[k]);
        self.last_correction = delta.iter().map(|d| d * d).sum::<f32>().sqrt();
        if self.last_correction > SNAP_DISTANCE.max(self.speed() * SNAP_TICKS * TICK_DT) {
            self.error_position = [0.0; 3];
            self.error_rotation = None;
            return;
        }
        // What was drawn stays where it was, and eases onto the corrected pose.
        for (error, d) in self.error_position.iter_mut().zip(delta) {
            *error += d;
        }
        self.error_rotation = Some(times(self.error_rotation.unwrap_or(NO_TURN), times(before.rotation, undone(state.rotation))));
    }

    /// Stops predicting: the player left the driver's seat. The next snapshot makes the vehicle a
    /// solid again.
    pub fn leave(&mut self, physics: &mut Physics) {
        if self.id != 0 {
            physics.remove_car(self.id);
        }
        *self = Self { pending: std::mem::take(&mut self.pending), ..Self::default() };
    }

    /// Where to draw the vehicle, `alpha` of the way from the previous tick to the newest, with what
    /// is left of the corrections, which decays over the `dt` seconds since the last frame.
    pub fn pose(&mut self, alpha: f32, dt: f32) -> Option<Pose> {
        let current = self.current.filter(|_| self.id != 0)?;
        let previous = self.previous.unwrap_or(current);
        let decay = (-ERROR_DECAY * dt).exp();
        self.error_position = self.error_position.map(|e| e * decay);
        let error = blended(self.error_rotation.unwrap_or(NO_TURN), NO_TURN, 1.0 - decay);
        self.error_rotation = Some(error);
        let rotation = times(error, blended(previous.rotation, current.rotation, alpha));
        Some(Pose {
            position: std::array::from_fn(|k| previous.position[k] + (current.position[k] - previous.position[k]) * alpha + self.error_position[k]),
            rotation,
            velocity: current.velocity,
            steer: previous.steer + (current.steer - previous.steer) * alpha,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{DirSource, World};
    use shared::consts::KIND_JEEP;
    use shared::quant::from_cm;
    use std::path::PathBuf;

    /// How many ticks behind the client's inputs the server in these tests drives.
    const BEHIND: u32 = 6;

    /// The fixture world round its first spawn, and that spawn 1 m over the ground.
    fn world() -> (World, [f32; 3]) {
        let dir = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/world"));
        let mut world = World::open(Box::new(DirSource(dir))).expect("the fixture world");
        let [x, z] = world.manifest.spawns[0].map(from_cm);
        world.stream_around(x, z).expect("its tiles");
        let ground = world.physics.ground_under([x, 0.0, z]).expect("ground at the spawn");
        (world, [x, ground + 1.0, z])
    }

    /// The server's jeep as a snapshot would have it.
    fn snapshot(server: &Physics) -> Driven {
        let (pose, motion) = (server.car_pose(9).unwrap(), server.car_motion(9).unwrap());
        Driven { id: 9, kind: KIND_JEEP, position: pose.position, rotation: pose.rotation, motion, tank: None, hp: 255, damage: [0; DAMAGE_SLOTS], dry: false, turret: true, feet: None, fists: None }
    }

    #[test]
    fn a_driven_jeep_answers_the_stick_before_the_server_does_and_the_servers_word_barely_moves_it() {
        let (mut server, at) = world();
        let (mut client, _) = world();
        server.physics.add_car(9, KIND_JEEP, at, 0.0);
        let mut driver = Driver::default();
        driver.reconcile(&mut client.physics, 0, &snapshot(&server.physics), 0);
        assert_eq!(driver.driving(), Some(9));
        let floored = |seq: u32| InputFrame { seq, forward: 127, ..Default::default() };
        let mut worst = 0.0f32;
        for seq in 1..=150u32 {
            driver.apply(&mut client.physics, floored(seq));
            // The server drives each input `BEHIND` ticks after the client made it.
            let heard = seq.saturating_sub(BEHIND);
            let controls = if heard > 0 { CarControls::driven(KIND_JEEP, &floored(heard)) } else { CarControls::IDLE };
            server.physics.drive_car(9, controls, TICK_DT);
            server.physics.step_cars(TICK_DT);
            if seq == 30 {
                let (ours, theirs) = (driver.pose(1.0, 0.0).unwrap(), server.physics.car_pose(9).unwrap());
                let gone = |p: [f32; 3]| (p[0] - at[0]).hypot(p[2] - at[2]);
                assert!(gone(ours.position) > gone(theirs.position) + 0.2, "{:?} is not ahead of {:?}", ours.position, theirs.position);
            }
            if seq % 3 == 0 {
                driver.reconcile(&mut client.physics, heard, &snapshot(&server.physics), seq);
                // The first seconds are the jeep dropping onto its springs.
                if seq > 60 {
                    worst = worst.max(driver.last_correction);
                }
            }
        }
        assert!(driver.speed() > 5.0, "it got up to {} m/s", driver.speed());
        assert!(worst < 0.1, "put right by {worst} m");
    }

    #[test]
    fn a_driver_who_gets_out_predicts_nothing_and_the_inputs_made_meanwhile_are_kept() {
        let (mut client, at) = world();
        let (mut server, _) = world();
        server.physics.add_car(9, KIND_JEEP, at, 0.0);
        let mut driver = Driver::default();
        driver.apply(&mut client.physics, InputFrame { seq: 1, ..Default::default() });
        assert_eq!(driver.pose(1.0, 0.0), None);
        driver.reconcile(&mut client.physics, 0, &snapshot(&server.physics), 0);
        assert!(driver.pose(1.0, 0.0).is_some());
        driver.leave(&mut client.physics);
        assert_eq!((driver.driving(), driver.pose(1.0, 0.0)), (None, None));
        assert!(client.physics.car_pose(9).is_none());
        assert_eq!(driver.pending.len(), 1);
        driver.acknowledge(1);
        assert_eq!(driver.pending.len(), 0);
    }

    #[test]
    fn a_piloted_titans_fist_goes_where_it_is_asked_before_the_servers_does_and_no_faster_for_the_inputs_replayed() {
        use shared::consts::{KIND_TITAN, TITAN_FIST_SPEED, TITAN_RIDE_HEIGHT};
        let (mut server, at) = world();
        let (mut client, _) = world();
        server.physics.add_car(9, KIND_TITAN, [at[0], at[1] + TITAN_RIDE_HEIGHT, at[2]], 0.0);
        let snapshot = |server: &Physics| {
            let (pose, motion, limbs) = (server.car_pose(9).unwrap(), server.car_motion(9).unwrap(), server.limbs(9).unwrap());
            let feet = Some(Feet { at: limbs.planted, step: limbs.step, weight: limbs.weight });
            Driven { id: 9, kind: KIND_TITAN, position: pose.position, rotation: pose.rotation, motion, tank: Some(1.0), hp: 255, damage: [0; DAMAGE_SLOTS], dry: false, turret: true, feet, fists: Some(limbs.fists) }
        };
        let mut driver = Driver::default();
        driver.reconcile(&mut client.physics, 0, &snapshot(&server.physics), 0);
        // The right fist is asked out ahead of its shoulder, closed.
        let asked = [Hand::default(), Hand { target: Some([8.5, 6.0, -25.0]), closed: true }];
        let idle = |seq: u32| InputFrame { seq, ..Default::default() };
        let fist = |physics: &Physics| physics.limbs(9).unwrap().fists[1];
        let mut was = fist(&client.physics);
        for seq in 1..=150u32 {
            driver.hands(&mut client.physics, asked);
            driver.apply(&mut client.physics, idle(seq));
            let heard = seq.saturating_sub(BEHIND);
            if heard > 0 {
                server.physics.set_hands(9, asked);
            }
            server.physics.drive_car(9, CarControls::driven(KIND_TITAN, &idle(heard)), TICK_DT);
            server.physics.step_cars(TICK_DT);
            if seq % 3 == 0 {
                driver.reconcile(&mut client.physics, heard, &snapshot(&server.physics), seq);
            }
            // However many inputs a snapshot replays, the fist moves by one tick's travel a tick.
            let now = fist(&client.physics);
            let moved = (0..3).map(|k| (now[k] - was[k]).powi(2)).sum::<f32>().sqrt();
            assert!(moved <= TITAN_FIST_SPEED * TICK_DT + 1e-3, "{moved} m in tick {seq}");
            was = now;
            if seq == 30 {
                assert!(now[2] < fist(&server.physics)[2] - 2.0, "{now:?} is not ahead of {:?}", fist(&server.physics));
            }
        }
        let (ours, theirs) = (driver.limbs(1.0).unwrap(), server.physics.limbs(9).unwrap());
        for k in 0..3 {
            assert!((ours.fists[1][k] - asked[1].target.unwrap()[k]).abs() < 0.05 && (ours.fists[1][k] - theirs.fists[1][k]).abs() < 0.05, "{:?} and {:?}", ours.fists, theirs.fists);
        }
        assert_eq!(ours.closed, [false, true]);
        // Its feet are under it, where the server's are.
        for foot in 0..2 {
            assert!((ours.soles[foot][1] + TITAN_RIDE_HEIGHT).abs() < 1.5, "{:?}", ours.soles);
        }
    }

    #[test]
    fn a_piloted_titans_fist_the_server_stopped_is_put_back_where_the_server_has_it() {
        use shared::consts::{KIND_TITAN, TITAN_RIDE_HEIGHT};
        let (mut server, at) = world();
        let (mut client, _) = world();
        server.physics.add_car(9, KIND_TITAN, [at[0], at[1] + TITAN_RIDE_HEIGHT, at[2]], 0.0);
        let snapshot = |server: &Physics| {
            let (pose, motion, limbs) = (server.car_pose(9).unwrap(), server.car_motion(9).unwrap(), server.limbs(9).unwrap());
            let feet = Some(Feet { at: limbs.planted, step: limbs.step, weight: limbs.weight });
            Driven { id: 9, kind: KIND_TITAN, position: pose.position, rotation: pose.rotation, motion, tank: Some(1.0), hp: 255, damage: [0; DAMAGE_SLOTS], dry: false, turret: true, feet, fists: Some(limbs.fists) }
        };
        let mut driver = Driver::default();
        driver.reconcile(&mut client.physics, 0, &snapshot(&server.physics), 0);
        // The pilot reaches the right fist out ahead, and on the server something holds it where it hangs.
        let asked = [Hand::default(), Hand { target: Some([8.5, 6.0, -25.0]), closed: true }];
        let idle = |seq: u32| InputFrame { seq, ..Default::default() };
        let apart = |driver: &Driver, server: &Physics| {
            let (ours, theirs) = (driver.limbs(1.0).unwrap().fists[1], server.limbs(9).unwrap().fists[1]);
            (0..3).map(|k| (ours[k] - theirs[k]).powi(2)).sum::<f32>().sqrt()
        };
        let mut furthest = 0.0f32;
        for seq in 1..=150u32 {
            driver.hands(&mut client.physics, asked);
            driver.apply(&mut client.physics, idle(seq));
            let heard = seq.saturating_sub(BEHIND);
            server.physics.drive_car(9, CarControls::driven(KIND_TITAN, &idle(heard)), TICK_DT);
            server.physics.step_cars(TICK_DT);
            if seq % 3 == 0 {
                driver.reconcile(&mut client.physics, heard, &snapshot(&server.physics), seq);
            }
            furthest = furthest.max(apart(&driver, &server.physics));
        }
        // It gets out ahead by no more than the inputs the server has not heard could take it, and
        // ends no further off than that.
        assert!(furthest < 4.0 + 6.0, "{furthest}");
        assert!(apart(&driver, &server.physics) < 4.0 + 6.0, "{}", apart(&driver, &server.physics));
    }
}
