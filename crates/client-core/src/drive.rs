//! The vehicle the local player drives, predicted, for both clients: the Quest steps `sim` with it
//! directly, and the browser through `crates/sim-wasm` (`client/src/sim/driver.ts` is a thin wrapper
//! round it).
//!
//! The server's own vehicle physics runs here in the same world as the soldier's, where the vehicle
//! stands in for its snapshot solid while it is predicted. Each input drives it at once and is kept
//! until the server acknowledges it; each snapshot puts the vehicle where the server has it and
//! drives the inputs it has not yet acknowledged again. What is left of a correction is kept as an
//! offset to draw with, which decays.
//!
//! The vehicles near it that stay on their wheels are simulated beside it, rewound to the snapshot
//! with it and driven on as their drivers last had them, so that one it rams gives way as on the
//! server. A wall it rams hard enough breaks as it will on the server, at once: the holes are handed
//! out to be drawn (`breaches`), a replay meets each already made, and they close again if the server
//! never confirms them (`forgotten`).
//!
//! The pose drawn blends its steering and its turn (a normalised lerp) between ticks. A Titan's fists
//! are predicted from what its pilot asks of them (`hands`); the browser still draws them where the
//! server has them.

use shared::consts::{SCANNER_AIR, TICK_DT};
use shared::protocol::{DAMAGE_SLOTS, InputFrame};
use shared::quat::{NO_TURN, blended, times, undone};
use shared::vehicles::{Step, vehicle_def};
use crate::titan::Limbs;
use sim::{CarCondition, CarControls, CarMotion, Hand, Physics, Ram};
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
/// A hole the vehicle was predicted to break in a wall is closed again when the server has stepped
/// this many inputs past the ram without confirming it: a second's worth.
const RAM_PATIENCE: u32 = 60;
/// Vehicles within this of the driven one are simulated beside it, metres: further than two closing
/// at full speed cover in a replay.
const NEIGHBOUR_REACH: f32 = 30.0;
/// One already simulated stays so out to this, metres, so that it does not flicker at the edge.
const NEIGHBOUR_KEEP: f32 = 40.0;
/// The most vehicles simulated beside the driven one: each is stepped in every replayed tick.
const NEIGHBOUR_MAX: usize = 6;

/// A Titan's feet as a snapshot has them: where each stands in the world (left, right), metres,
/// where it is in its walk, and the share of it the left foot carries.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Feet {
    pub at: [[f32; 3]; 2],
    pub step: Step,
    pub weight: f32,
}

/// How a driven vehicle built of two (`Spec::rear`) is bent, as the newest snapshot has it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bent {
    /// Its rear car's turn against its front one, a unit quaternion (x, y, z, w): its `bend` component.
    pub turn: [f32; 4],
    /// How fast that car turns about the world's axes, rad/s: its `swing` component.
    pub swing: [f32; 3],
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
    /// How one built of two is bent.
    pub bent: Option<Bent>,
}

/// Another vehicle of the same snapshot, which may be simulated beside the driven one: as the
/// browser's `Neighbour`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Neighbour {
    pub id: u32,
    /// Its `KIND_*`.
    pub kind: u8,
    /// Its chassis centre, metres, and how it is turned, a unit quaternion (x, y, z, w).
    pub position: [f32; 3],
    pub rotation: [f32; 4],
    /// How fast it goes over the ground along x and z, m/s, from the last two snapshots.
    pub velocity: [f32; 2],
    /// How far its front wheels are turned, as a share of their lock (+ right), and how hard its
    /// driver works its engine, -1..=1: its `steer` component.
    pub steer: f32,
    pub throttle: f32,
    /// Whether someone is in its driver's seat: with nobody it holds its handbrake.
    pub driven: bool,
    /// Its health and its parts' damage, as the snapshot carries them, and whether its fuel is out.
    pub hp: u8,
    pub damage: [u8; DAMAGE_SLOTS],
    pub dry: bool,
    /// Whether a tank still has its turret.
    pub turret: bool,
    /// The turn of its rear car against its front one, for one built of two.
    pub bend: Option<[f32; 4]>,
}

/// Where the predicted vehicle is: its chassis centre, metres, how it is turned, its velocity, m/s,
/// and how far its front wheels are turned, as a share of their lock (+ right): what its steering wheel
/// shows its driver before the server's word of it comes back. With them the air or stamina in its
/// tank, for a kind that has one, and its `THRUST_*` flags of the tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub position: [f32; 3],
    pub rotation: [f32; 4],
    pub velocity: [f32; 3],
    pub steer: f32,
    pub tank: Option<f32>,
    pub firing: u8,
    /// The turn of its rear car against its front one, for one built of two (`Spec::rear`).
    pub bend: Option<[f32; 4]>,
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
    /// The same of its bend, for one built of two.
    error_bend: Option<[f32; 4]>,
    /// Size of the last correction, metres.
    pub last_correction: f32,
    /// How hard the newest input works the engine, -1..=1 (the throttle, or a helicopter's
    /// collective), and its lift axis: what its engine is heard to do at once.
    worked: f32,
    lifted: f32,
    /// A Titan's limbs a tick ago and after the newest input.
    limbs: [Option<Limbs>; 2],
    /// Where a Titan's fists were predicted to be after each input not yet acknowledged, by its
    /// sequence number, metres in its hull's frame: what the server's are measured against.
    fist_history: VecDeque<(u32, [[f32; 3]; 2])>,
    /// The rams that broke through a wall which the server has not yet answered: the input each
    /// happened on, and the velocity the vehicle went on with, m/s. A replay meets the hole already
    /// made, so it is given that velocity at that input instead of ramming again.
    rams: Vec<(u32, [f32; 3])>,
    /// The input of the newest ram whose hole waits for the server's word.
    breached: Option<u32>,
    /// The vehicles simulated beside the predicted one since the last reconcile, nearest first.
    beside: Vec<u32>,
    /// The holes the predicted vehicle has broken in buildings, oldest first, for the caller to take
    /// and draw at once, ahead of the server's word. Those not yet taken when the holes are given up
    /// on are dropped.
    pub breaches: Vec<Ram>,
    /// How many times the holes the server never confirmed have been closed again. When it has
    /// changed, every hole drawn from `breaches` that the server has not since carved is to be
    /// mended, before the breaches waiting are drawn: a forget drops those made before it, so any
    /// still waiting came after it, and are open in the physics.
    pub forgotten: u32,
}

/// What a vehicle of `kind` can do as a snapshot shows it: its health and `damage`, and its fuel out (`dry`).
fn condition(kind: u8, hp: u8, damage: [u8; DAMAGE_SLOTS], dry: bool) -> CarCondition {
    let condition = CarCondition::of(kind, hp, damage);
    if dry { condition.dry() } else { condition }
}

impl Driver {
    /// The vehicle being predicted, if one is.
    pub fn driving(&self) -> Option<u32> {
        (self.id != 0).then_some(self.id)
    }

    /// The kind of the vehicle being predicted, if one is: the form a folding machine is predicted in,
    /// which is the newest snapshot's.
    pub fn kind(&self) -> Option<u8> {
        (self.id != 0).then_some(self.kind)
    }

    /// How fast the predicted vehicle goes, m/s; 0 when none is.
    pub fn speed(&self) -> f32 {
        self.current.filter(|_| self.id != 0).map_or(0.0, |pose| pose.velocity.iter().map(|v| v * v).sum::<f32>().sqrt())
    }

    /// How fast the predicted vehicle goes, m/s along each of the world's axes; `None` when none is.
    pub fn velocity(&self) -> Option<[f32; 3]> {
        self.current.filter(|_| self.id != 0).map(|pose| pose.velocity)
    }

    /// The predicted vehicle's air tank or stamina, a share of full, and its `THRUST_*` flags; `None`
    /// for a kind without a tank, or when none is predicted.
    pub fn thrust(&self) -> Option<(f32, u8)> {
        let pose = self.current.filter(|_| self.id != 0)?;
        Some((pose.tank? / SCANNER_AIR, pose.firing))
    }

    /// How hard the driver works the predicted vehicle's engine, -1..=1: the throttle, or a
    /// helicopter's collective. 0 when none is predicted.
    pub fn throttle(&self) -> f32 {
        if self.id != 0 { self.worked } else { 0.0 }
    }

    /// The lift axis of the newest input, -1..=1: an aeroplane's throttle, Space (+1, full) or Shift
    /// (-1, cut). 0 when none is predicted.
    pub fn lift(&self) -> f32 {
        if self.id != 0 { self.lifted } else { 0.0 }
    }

    /// The vehicles simulated beside the predicted one, nearest first.
    pub fn beside(&self) -> impl Iterator<Item = u32> + '_ {
        self.beside.iter().copied()
    }

    /// Forgets inputs that were never sent, or that a new session never had.
    pub fn clear_pending(&mut self) {
        self.pending.clear();
    }

    /// Drops the inputs the server has applied, and the rams it has stepped; once it is well past
    /// the newest ram without a word of its hole, gives up on the holes.
    pub fn acknowledge(&mut self, physics: &mut Physics, ack: u32) {
        self.pending.retain(|input| input.seq > ack);
        self.rams.retain(|&(seq, _)| seq > ack);
        if self.breached.is_some_and(|breached| ack >= breached.saturating_add(RAM_PATIENCE)) {
            self.forget(physics);
        }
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

    /// One tick of the vehicle under `input` and of those beside it under their drivers' controls:
    /// the server's `drive_car` then `step_cars`, and the walls it rammed breaking as they will there
    /// (`Physics::ram_buildings`).
    fn step(&mut self, physics: &mut Physics, input: &InputFrame) -> Option<Pose> {
        let controls = CarControls::driven(self.kind, input);
        self.worked = if vehicle_def(self.kind).spec.rotor.is_some() { controls.lift } else { controls.throttle };
        self.lifted = controls.lift;
        physics.drive_car(self.id, controls, TICK_DT);
        physics.drive_neighbours(TICK_DT);
        let before = physics.car_pose(self.id).map_or([0.0; 3], |pose| pose.velocity);
        physics.step_cars(TICK_DT);
        let broke = physics.ram_buildings(self.id, self.kind, before);
        // A replay drives through the hole this input first broke: it slows as it did then.
        let known = self.rams.iter().find(|(seq, _)| *seq == input.seq).map(|&(_, linvel)| linvel);
        if let (Some(linvel), false) = (known, broke) {
            physics.set_car_velocity(self.id, linvel);
        }
        let state = self.read(physics);
        if broke {
            self.breaches.extend(physics.take_rams());
            if let Some(state) = state {
                self.rams.retain(|(seq, _)| *seq != input.seq);
                self.rams.push((input.seq, state.velocity));
                self.breached = Some(input.seq);
            }
        }
        state
    }

    fn read(&self, physics: &Physics) -> Option<Pose> {
        let (pose, motion) = (physics.car_pose(self.id)?, physics.car_motion(self.id)?);
        let (tank, firing) = physics.car_thrust(self.id).map_or((None, 0), |(tank, firing)| (Some(tank), firing));
        Some(Pose { position: pose.position, rotation: pose.rotation, velocity: motion.linvel, steer: pose.steer, tank, firing, bend: pose.bend.map(|bend| bend.turn) })
    }

    /// The vehicles of a snapshot to simulate beside `vehicle`, the one driven, nearest first: those
    /// of `others` within reach of where the snapshot has it, and a little further for one that
    /// already is.
    pub fn near<'a>(&self, vehicle: &Driven, others: &'a [Neighbour]) -> Vec<&'a Neighbour> {
        let away = |other: &Neighbour| (0..3).map(|k| (other.position[k] - vehicle.position[k]).powi(2)).sum::<f32>().sqrt();
        let mut near: Vec<(f32, &Neighbour)> = others
            .iter()
            .filter(|other| other.id != vehicle.id)
            .map(|other| (away(other), other))
            .filter(|(away, other)| *away < if self.beside.contains(&other.id) { NEIGHBOUR_KEEP } else { NEIGHBOUR_REACH })
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        near.into_iter().map(|(_, other)| other).collect()
    }

    /// Simulates the first `NEIGHBOUR_MAX` of `near` that can be (a kind that stays on its wheels)
    /// beside the predicted vehicle, from where the snapshot has them, and stops simulating every
    /// other.
    fn set_neighbours(&mut self, physics: &mut Physics, near: &[&Neighbour]) {
        self.beside.clear();
        for other in near {
            if self.beside.len() >= NEIGHBOUR_MAX {
                break;
            }
            // With someone at the wheel it is held to what its `steer` component says; with nobody it
            // holds its handbrake, as on the server.
            let controls = if other.driven {
                CarControls { throttle: other.throttle, steer: other.steer, powered: true, ..CarControls::IDLE }
            } else {
                CarControls { handbrake: true, ..CarControls::IDLE }
            };
            let [vx, vz] = other.velocity;
            let condition = condition(other.kind, other.hp, other.damage, other.dry);
            if physics.set_neighbour(other.id, other.kind, other.position, other.rotation, [vx, 0.0, vz], other.steer, controls, condition, other.turret) {
                if let Some(turn) = other.bend {
                    physics.bend_car(other.id, turn, [0.0; 3]);
                }
                self.beside.push(other.id);
            }
        }
        for id in physics.neighbour_ids() {
            if !self.beside.contains(&id) {
                physics.remove_neighbour(id);
            }
        }
    }

    /// Rewinds to the server's state as of input `ack` and drives everything newer again. `tick` is
    /// the snapshot's, if known: the server's next step, which the first input driven again is, so
    /// the waves on open water are where the server has them. `others` are every other vehicle of the
    /// same snapshot: those near it (`near`) are rewound and driven on with it, so that what it rams
    /// gives way as it does on the server.
    pub fn reconcile(&mut self, physics: &mut Physics, ack: u32, vehicle: &Driven, tick: Option<u32>, others: &[Neighbour]) {
        self.acknowledge(physics, ack);
        if self.id != vehicle.id {
            // Leaving takes every neighbour away, so none holds the new vehicle's id.
            self.leave(physics);
            physics.remove_obstacle(vehicle.id);
            physics.add_car(vehicle.id, vehicle.kind, vehicle.position, 0.0);
            self.id = vehicle.id;
            self.kind = vehicle.kind;
        } else if self.kind != vehicle.kind {
            // The same vehicle in its other form (`VehicleDef::folds`): its body is swapped where it
            // is, and what is drawn eases onto the new form's pose as onto any other correction.
            physics.replace_car(self.id, vehicle.kind);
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
        let near = self.near(vehicle, others);
        self.set_neighbours(physics, &near);
        physics.set_car_state(self.id, vehicle.position, vehicle.rotation, vehicle.motion, vehicle.tank);
        if let Some(bent) = vehicle.bent {
            physics.bend_car(self.id, bent.turn, bent.swing);
        }
        physics.set_car_condition(self.id, condition(vehicle.kind, vehicle.hp, vehicle.damage, vehicle.dry));
        physics.set_turret(self.id, vehicle.turret);
        if let Some(feet) = vehicle.feet {
            physics.set_feet(self.id, feet.at, feet.step, feet.weight);
        }
        if let Some(tick) = tick {
            physics.set_tick(tick);
        }
        let mut state = self.read(physics);
        let mut previous = state;
        for at in 0..self.pending.len() {
            let input = self.pending[at];
            previous = state;
            state = self.step(physics, &input);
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
            self.error_bend = None;
            return;
        };
        let delta: [f32; 3] = std::array::from_fn(|k| before.position[k] - state.position[k]);
        self.last_correction = delta.iter().map(|d| d * d).sum::<f32>().sqrt();
        if self.last_correction > SNAP_DISTANCE.max(self.speed() * SNAP_TICKS * TICK_DT) {
            self.error_position = [0.0; 3];
            self.error_rotation = None;
            self.error_bend = None;
            return;
        }
        // What was drawn stays where it was, and eases onto the corrected pose.
        for (error, d) in self.error_position.iter_mut().zip(delta) {
            *error += d;
        }
        self.error_rotation = Some(times(self.error_rotation.unwrap_or(NO_TURN), times(before.rotation, undone(state.rotation))));
        self.error_bend = before.bend.zip(state.bend).map(|(before, now)| times(self.error_bend.unwrap_or(NO_TURN), times(before, undone(now))));
    }

    /// Stops predicting: the player left the driver's seat. The next snapshot makes the vehicle, and
    /// those simulated beside it, solids again. The holes it broke that the server has not confirmed
    /// close again.
    pub fn leave(&mut self, physics: &mut Physics) {
        if self.id != 0 {
            physics.remove_car(self.id);
        }
        // Nothing would step them now.
        for id in physics.neighbour_ids() {
            physics.remove_neighbour(id);
        }
        self.rams.clear();
        // With no vehicle left here, the refresh that closes the holes steps the world's queries.
        if self.breached.is_some() {
            self.forget(physics);
        }
        *self = Self {
            pending: std::mem::take(&mut self.pending),
            breaches: std::mem::take(&mut self.breaches),
            forgotten: self.forgotten,
            ..Self::default()
        };
    }

    /// Gives up on the holes the server has not confirmed: they close in the physics, those not yet
    /// taken are dropped, and `forgotten` tells whoever drew the others.
    fn forget(&mut self, physics: &mut Physics) {
        self.breached = None;
        self.breaches.clear();
        physics.forget_rams();
        physics.refresh();
        self.forgotten += 1;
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
        let left = blended(self.error_bend.unwrap_or(NO_TURN), NO_TURN, 1.0 - decay);
        self.error_bend = Some(left);
        Some(Pose {
            position: std::array::from_fn(|k| previous.position[k] + (current.position[k] - previous.position[k]) * alpha + self.error_position[k]),
            rotation,
            velocity: current.velocity,
            steer: previous.steer + (current.steer - previous.steer) * alpha,
            tank: current.tank,
            firing: current.firing,
            bend: current.bend.map(|bend| times(left, blended(previous.bend.unwrap_or(bend), bend, alpha))),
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

    /// A whole vehicle of `kind` at the origin, for a snapshot to fill in.
    fn snapshot_of(kind: u8) -> Driven {
        let motion = CarMotion { linvel: [0.0; 3], angvel: [0.0; 3], steer: 0.0, spin: 0.0 };
        Driven { id: 9, kind, position: [0.0; 3], rotation: NO_TURN, motion, tank: None, hp: 255, damage: [0; DAMAGE_SLOTS], dry: false, turret: true, feet: None, fists: None, bent: None }
    }

    /// The server's jeep as a snapshot would have it.
    fn snapshot(server: &Physics) -> Driven {
        let (pose, motion) = (server.car_pose(9).unwrap(), server.car_motion(9).unwrap());
        Driven { id: 9, kind: KIND_JEEP, position: pose.position, rotation: pose.rotation, motion, tank: None, hp: 255, damage: [0; DAMAGE_SLOTS], dry: false, turret: true, feet: None, fists: None, bent: None }
    }

    #[test]
    fn a_driven_jeep_answers_the_stick_before_the_server_does_and_the_servers_word_barely_moves_it() {
        let (mut server, at) = world();
        let (mut client, _) = world();
        server.physics.add_car(9, KIND_JEEP, at, 0.0);
        let mut driver = Driver::default();
        driver.reconcile(&mut client.physics, 0, &snapshot(&server.physics), Some(0), &[]);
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
                driver.reconcile(&mut client.physics, heard, &snapshot(&server.physics), Some(seq), &[]);
                // The first seconds are the jeep dropping onto its springs.
                if seq > 60 {
                    worst = worst.max(driver.last_correction);
                }
            }
        }
        assert!(driver.speed() > 5.0, "it got up to {} m/s", driver.speed());
        assert!(worst < 0.1, "put right by {worst} m");
    }

    /// Both cars of a vehicle built of two are predicted, and stay bent as the server has them.
    #[test]
    fn a_bv206_weaving_along_is_predicted_with_the_bend_the_server_gives_it() {
        use shared::protocol::KIND_BV206;
        let (mut server, at) = world();
        let (mut client, _) = world();
        server.physics.add_car(9, KIND_BV206, [at[0], at[1] + 0.5, at[2]], 0.0);
        let told = |server: &Physics| {
            let (pose, motion) = (server.car_pose(9).unwrap(), server.car_motion(9).unwrap());
            let bent = pose.bend.zip(server.car_swing(9)).map(|(bend, swing)| Bent { turn: bend.turn, swing });
            Driven { position: pose.position, rotation: pose.rotation, motion, tank: server.car_thrust(9).map(|(tank, _)| tank), bent, ..snapshot_of(KIND_BV206) }
        };
        let weaving = |seq: u32| InputFrame { seq, forward: 80, strafe: if seq % 120 < 60 { 127 } else { -127 }, ..Default::default() };
        let mut driver = Driver::default();
        driver.reconcile(&mut client.physics, 0, &told(&server.physics), Some(0), &[]);
        let (mut worst, mut most) = (0.0f32, 0.0f32);
        for seq in 1..=180u32 {
            driver.apply(&mut client.physics, weaving(seq));
            let heard = seq.saturating_sub(BEHIND);
            let controls = if heard > 0 { CarControls::driven(KIND_BV206, &weaving(heard)) } else { CarControls::IDLE };
            server.physics.drive_car(9, controls, TICK_DT);
            server.physics.step_cars(TICK_DT);
            if seq % 3 == 0 {
                driver.reconcile(&mut client.physics, heard, &told(&server.physics), Some(seq), &[]);
                if seq > 60 {
                    worst = worst.max(driver.last_correction);
                }
            }
            most = most.max(server.physics.car_bend(9).unwrap().yaw().abs());
        }
        assert!(most > 0.3 && driver.speed() > 2.0, "it wove along, bent by up to {most}");
        assert!(worst < 0.1, "put right by {worst} m");
        // Let go of the wheel, the two come to the same bend.
        for seq in 181..=380u32 {
            let idle = InputFrame { seq, ..Default::default() };
            driver.apply(&mut client.physics, idle);
            server.physics.drive_car(9, CarControls::driven(KIND_BV206, &idle), TICK_DT);
            server.physics.step_cars(TICK_DT);
        }
        let (ours, theirs) = (driver.pose(1.0, 10.0).unwrap().bend.unwrap(), server.physics.car_bend(9).unwrap().turn);
        assert!(ours.iter().zip(theirs).all(|(a, b)| (a - b).abs() < 0.02), "{ours:?} against {theirs:?}");
    }

    #[test]
    fn a_driven_vehicle_that_changes_kind_is_eased_not_snapped() {
        use shared::consts::{SKUA_LEG_LENGTH, SKUA_RIDE_HEIGHT};
        use shared::protocol::{KIND_SKUA, KIND_SKUA_ROBOT};
        let (mut server, at) = world();
        let (mut client, _) = world();
        server.physics.add_car(9, KIND_SKUA, [at[0], at[1] + SKUA_RIDE_HEIGHT, at[2]], 0.0);
        let told = |server: &Physics, kind: u8| {
            let (pose, motion) = (server.car_pose(9).unwrap(), server.car_motion(9).unwrap());
            Driven { kind, tank: server.car_thrust(9).map(|(tank, _)| tank), ..Driven { id: 9, position: pose.position, rotation: pose.rotation, motion, ..snapshot_of(KIND_SKUA) } }
        };
        let mut driver = Driver::default();
        let idle = |seq: u32| InputFrame { seq, ..Default::default() };
        let mut kind = KIND_SKUA;
        for seq in 1..=240u32 {
            driver.apply(&mut client.physics, idle(seq));
            let heard = seq.saturating_sub(BEHIND);
            // Two seconds in, settled on its skids, the server folds it; the client hears of it late.
            if seq == 120 {
                assert!(server.physics.shift_car(9, KIND_SKUA_ROBOT));
                kind = KIND_SKUA_ROBOT;
            }
            server.physics.drive_car(9, CarControls::driven(kind, &idle(heard.max(1))), TICK_DT);
            server.physics.step_cars(TICK_DT);
            if seq % 3 == 0 {
                driver.reconcile(&mut client.physics, heard, &told(&server.physics, kind), Some(seq), &[]);
                if seq == 120 {
                    assert_eq!(driver.kind(), Some(KIND_SKUA_ROBOT), "it is predicted in its new form from the snapshot that says so");
                    assert_eq!(driver.driving(), Some(9), "and is still the vehicle driven");
                }
                if seq >= 120 {
                    assert!(driver.last_correction < 0.5, "put right by {} m at input {seq}", driver.last_correction);
                }
            }
        }
        let (ours, theirs) = (driver.pose(1.0, 0.0).unwrap(), server.physics.car_pose(9).unwrap());
        assert!(theirs.position[1] - at[1] > SKUA_LEG_LENGTH - 1.0, "the server's stood up: {theirs:?}");
        assert!((0..3).all(|k| (ours.position[k] - theirs.position[k]).abs() < 0.3), "and the prediction with it: {:?} against {:?}", ours.position, theirs.position);
    }

    #[test]
    fn a_jet_folded_at_speed_is_predicted_slowing_on_its_feet_as_the_server_has_it() {
        use shared::consts::SKUA_JET_SPEED;
        use shared::protocol::{KIND_SKUA, KIND_SKUA_ROBOT, THRUST_BRAKE};
        let (mut server, at) = world();
        let (mut client, _) = world();
        // High up and fast, its throttle where its speed is.
        let high = [at[0], at[1] + 60.0, at[2]];
        server.physics.add_car(9, KIND_SKUA, high, 0.0);
        let rotation = server.physics.car_pose(9).unwrap().rotation;
        let nose = shared::quat::rotate(rotation, [0.0, 0.0, -1.0]);
        let fast = CarMotion { linvel: nose.map(|c| c * 60.0), angvel: [0.0; 3], steer: 0.0, spin: 0.0 };
        server.physics.set_car_state(9, high, rotation, fast, Some(60.0 / shared::consts::SKUA_TOP_SPEED));
        let told = |server: &Physics, kind: u8| {
            let (pose, motion) = (server.car_pose(9).unwrap(), server.car_motion(9).unwrap());
            Driven { kind, tank: server.car_thrust(9).map(|(tank, _)| tank), ..Driven { id: 9, position: pose.position, rotation: pose.rotation, motion, ..snapshot_of(KIND_SKUA) } }
        };
        let mut driver = Driver::default();
        let idle = |seq: u32| InputFrame { seq, ..Default::default() };
        driver.reconcile(&mut client.physics, 0, &told(&server.physics, KIND_SKUA), Some(0), &[]);
        let mut kind = KIND_SKUA;
        let (mut braked, mut worst) = (false, 0.0f32);
        for seq in 1..=180u32 {
            driver.apply(&mut client.physics, idle(seq));
            let heard = seq.saturating_sub(BEHIND);
            if seq == 30 {
                assert!(server.physics.shift_car(9, KIND_SKUA_ROBOT));
                kind = KIND_SKUA_ROBOT;
            }
            server.physics.drive_car(9, CarControls::driven(kind, &idle(heard.max(1))), TICK_DT);
            server.physics.step_cars(TICK_DT);
            braked |= client.physics.car_thrust(9).is_some_and(|(_, flags)| flags & THRUST_BRAKE != 0);
            if seq % 3 == 0 {
                driver.reconcile(&mut client.physics, heard, &told(&server.physics, kind), Some(seq), &[]);
                // The fold itself comes as a surprise; after it the prediction brakes as the server does.
                if seq > 36 {
                    worst = worst.max(driver.last_correction);
                }
            }
        }
        // The body predicted, rather than what is drawn, which is still easing the fold's surprise in.
        let (ours, theirs) = (client.physics.car_pose(9).unwrap(), server.physics.car_pose(9).unwrap());
        assert!(braked, "the prediction's own thrusters slowed it");
        assert!(theirs.forward_speed < SKUA_JET_SPEED + 0.5, "the server's has slowed: {theirs:?}");
        assert!(worst < 0.3, "put right by {worst} m");
        assert!((0..3).all(|k| (ours.position[k] - theirs.position[k]).abs() < 2.0), "the prediction is where the server's is, a few inputs ahead: {:?} against {:?}", ours.position, theirs.position);
    }

    #[test]
    fn a_driver_who_gets_out_predicts_nothing_and_the_inputs_made_meanwhile_are_kept() {
        let (mut client, at) = world();
        let (mut server, _) = world();
        server.physics.add_car(9, KIND_JEEP, at, 0.0);
        let mut driver = Driver::default();
        driver.apply(&mut client.physics, InputFrame { seq: 1, ..Default::default() });
        assert_eq!(driver.pose(1.0, 0.0), None);
        driver.reconcile(&mut client.physics, 0, &snapshot(&server.physics), Some(0), &[]);
        assert!(driver.pose(1.0, 0.0).is_some());
        driver.leave(&mut client.physics);
        assert_eq!((driver.driving(), driver.pose(1.0, 0.0)), (None, None));
        assert!(client.physics.car_pose(9).is_none());
        assert_eq!(driver.pending.len(), 1);
        driver.acknowledge(&mut client.physics, 1);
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
            Driven { id: 9, kind: KIND_TITAN, position: pose.position, rotation: pose.rotation, motion, tank: Some(1.0), hp: 255, damage: [0; DAMAGE_SLOTS], dry: false, turret: true, feet, fists: Some(limbs.fists), bent: None }
        };
        let mut driver = Driver::default();
        driver.reconcile(&mut client.physics, 0, &snapshot(&server.physics), Some(0), &[]);
        // The right fist is asked out ahead of its shoulder, closed.
        let asked = [Hand::default(), Hand { target: Some([10.0, 6.0, -20.0]), closed: true }];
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
                driver.reconcile(&mut client.physics, heard, &snapshot(&server.physics), Some(seq), &[]);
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
            Driven { id: 9, kind: KIND_TITAN, position: pose.position, rotation: pose.rotation, motion, tank: Some(1.0), hp: 255, damage: [0; DAMAGE_SLOTS], dry: false, turret: true, feet, fists: Some(limbs.fists), bent: None }
        };
        let mut driver = Driver::default();
        driver.reconcile(&mut client.physics, 0, &snapshot(&server.physics), Some(0), &[]);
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
                driver.reconcile(&mut client.physics, heard, &snapshot(&server.physics), Some(seq), &[]);
            }
            furthest = furthest.max(apart(&driver, &server.physics));
        }
        // It gets out ahead by no more than the inputs the server has not heard could take it, and
        // ends no further off than that.
        assert!(furthest < 4.0 + 6.0, "{furthest}");
        assert!(apart(&driver, &server.physics) < 4.0 + 6.0, "{}", apart(&driver, &server.physics));
    }

    /// A full-throttle input, straight ahead.
    fn floored(seq: u32) -> InputFrame {
        InputFrame { seq, forward: 127, ..Default::default() }
    }

    /// Vehicle `id` of `kind` as a snapshot would have it, standing at `at` facing -z.
    fn standing(id: u32, kind: u8, at: [f32; 3]) -> Driven {
        let motion = CarMotion { linvel: [0.0; 3], angvel: [0.0; 3], steer: 0.0, spin: 0.0 };
        Driven { id, kind, position: at, rotation: NO_TURN, motion, tank: None, hp: 255, damage: [0; DAMAGE_SLOTS], dry: false, turret: true, feet: None, fists: None, bent: None }
    }

    /// A vehicle of `kind` standing empty `ahead` metres along -z from `from` and `aside` along x, a
    /// metre over the ground there, as a snapshot shows it.
    fn parked(physics: &Physics, from: [f32; 3], id: u32, kind: u8, ahead: f32, aside: f32) -> Neighbour {
        let (x, z) = (from[0] + aside, from[2] - ahead);
        let y = physics.ground_under([x, 0.0, z]).map_or(from[1], |ground| ground + 1.0);
        Neighbour { id, kind, position: [x, y, z], rotation: NO_TURN, velocity: [0.0; 2], steer: 0.0, throttle: 0.0, driven: false, hp: 255, damage: [0; DAMAGE_SLOTS], dry: false, turret: true, bend: None }
    }

    fn ids(near: &[&Neighbour]) -> Vec<u32> {
        near.iter().map(|other| other.id).collect()
    }

    #[test]
    fn only_the_vehicles_near_it_that_stay_on_their_wheels_are_simulated_beside_it_and_they_go_when_the_player_leaves() {
        use shared::consts::KIND_HELI;
        let (mut client, at) = world();
        let physics = &mut client.physics;
        let vehicle = standing(9, KIND_JEEP, at);
        let close = parked(physics, at, 4, KIND_JEEP, 10.0, 0.0);
        let heli = parked(physics, at, 5, KIND_HELI, 20.0, 0.0);
        let edge = parked(physics, at, 6, KIND_JEEP, 25.0, 0.0);
        let far = parked(physics, at, 7, KIND_JEEP, 60.0, 0.0);
        let mut driver = Driver::default();
        // Nearest first, and not the driven one itself.
        assert_eq!(ids(&driver.near(&vehicle, &[far, edge, heli, close, Neighbour { id: 9, ..close }])), [4, 5, 6]);
        driver.reconcile(physics, 0, &vehicle, Some(0), &[far, edge, heli, close]);
        // A helicopter is offered but stays a stand-in.
        assert_eq!(driver.beside().collect::<Vec<_>>(), [4, 6]);
        assert!(physics.car_pose(4).is_some() && physics.car_pose(6).is_some());
        assert!(physics.car_pose(5).is_none() && physics.car_pose(7).is_none());
        // One already simulated is kept a little further out than a new one is taken.
        let edge = parked(physics, at, 6, KIND_JEEP, 35.0, 0.0);
        let new = parked(physics, at, 8, KIND_JEEP, 35.0, 6.0);
        driver.reconcile(physics, 0, &vehicle, Some(0), &[close, edge, new]);
        assert_eq!(driver.beside().collect::<Vec<_>>(), [4, 6]);
        assert!(physics.car_pose(8).is_none());
        let edge = parked(physics, at, 6, KIND_JEEP, 45.0, 0.0);
        driver.reconcile(physics, 0, &vehicle, Some(0), &[close, edge]);
        assert_eq!(driver.beside().collect::<Vec<_>>(), [4]);
        assert!(physics.car_pose(6).is_none());
        driver.leave(physics);
        assert!(physics.car_pose(4).is_none() && physics.neighbour_ids().is_empty());
        assert_eq!(driver.beside().count(), 0);
    }

    #[test]
    fn no_more_than_six_vehicles_are_simulated_beside_it_the_nearest_that_can_be() {
        use shared::consts::KIND_HELI;
        let (mut client, at) = world();
        let physics = &mut client.physics;
        let vehicle = standing(9, KIND_JEEP, at);
        // Eight jeeps round it, each further out than the last, and a helicopter nearer than all.
        let mut others: Vec<Neighbour> = (0..8u32)
            .map(|i| {
                let turn = i as f32 * std::f32::consts::FRAC_PI_4;
                let out = 8.0 + 2.0 * i as f32;
                parked(physics, at, 20 + i, KIND_JEEP, out * turn.cos(), out * turn.sin())
            })
            .collect();
        others.push(parked(physics, at, 30, KIND_HELI, 5.0, 0.0));
        let mut driver = Driver::default();
        driver.reconcile(physics, 0, &vehicle, Some(0), &others);
        assert_eq!(driver.beside().collect::<Vec<_>>(), [20, 21, 22, 23, 24, 25]);
        assert_eq!(physics.neighbour_ids(), [20, 21, 22, 23, 24, 25]);
    }

    #[test]
    fn a_parked_jeep_simulated_beside_the_driven_one_is_shoved_where_a_stand_in_stops_it_dead() {
        // Where the driven jeep and the parked one are along z after four seconds of full throttle.
        let ram = |beside: bool| {
            let (mut client, at) = world();
            let other = parked(&client.physics, at, 4, KIND_JEEP, 15.0, 0.0);
            // A snapshot leaves the parked jeep a stand-in.
            client.physics.set_obstacle(4, KIND_JEEP, other.position, other.rotation, [0.0; 3], true);
            client.physics.refresh();
            let mut driver = Driver::default();
            let others = if beside { vec![other] } else { Vec::new() };
            driver.reconcile(&mut client.physics, 0, &standing(9, KIND_JEEP, at), Some(0), &others);
            for seq in 1..=240 {
                driver.apply(&mut client.physics, floored(seq));
            }
            let ends = (client.physics.car_pose(9).unwrap().position[2], client.physics.car_pose(4).map_or(other.position[2], |pose| pose.position[2]));
            (ends, other.position[2])
        };
        let ((stopped, stood), parked_at) = ram(false);
        let ((pushing, pushed), _) = ram(true);
        assert_eq!(stood, parked_at);
        assert!(pushed < parked_at - 0.5, "the parked jeep was shoved from {parked_at} to {pushed}");
        assert!(pushing < stopped - 0.5, "the driven jeep got to {pushing}, and to {stopped} against a stand-in");
    }

    /// The fixture city streamed whole, every building solid, and a wall of it a jeep can drive
    /// straight at over open, nearly level ground: the building, a point 12 m out from the wall a
    /// metre over the ground, and the unit direction `[x, z]` from there to it. As `sim`'s own test
    /// of a predicted ram finds one.
    fn city() -> (Physics, shared::world::ObjId, [f32; 3], [f32; 2]) {
        use shared::world::{Manifest, Tile, WorldFile};
        let dir = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/world"));
        let manifest = Manifest::decode(&std::fs::read(dir.join("world.msgpack")).unwrap()).unwrap();
        let tiles: Vec<(u16, u16, Tile)> = manifest.tiles.iter().map(|entry| (entry.col, entry.row, Tile::decode(&std::fs::read(dir.join(entry.path())).unwrap()).unwrap())).collect();
        let mut physics = Physics::streamed(&manifest);
        for (col, row, tile) in &tiles {
            physics.add_tile(&manifest, *col, *row, tile.clone()).unwrap();
        }
        physics.build_pending(0.0, 0.0, f32::INFINITY, usize::MAX);
        physics.refresh();
        let world = WorldFile::assemble(&manifest, tiles);
        let ground = |x: f32, z: f32| physics.cast_ray_normal([x, 200.0, z], [0.0, -1.0, 0.0], 400.0).map(|(t, _)| 200.0 - t);
        for (index, building) in world.buildings.iter().enumerate() {
            if building.kind == shared::world::BUILDING_BRIDGE || sim::building_shell(&world, index).is_none() {
                continue;
            }
            let xs = building.footprint.iter().map(|p| from_cm(p[0]));
            let zs = building.footprint.iter().map(|p| from_cm(p[1]));
            let (x0, x1) = (xs.clone().fold(f32::MAX, f32::min), xs.fold(f32::MIN, f32::max));
            let (z0, z1) = (zs.clone().fold(f32::MAX, f32::min), zs.fold(f32::MIN, f32::max));
            let (cx, cz) = ((x0 + x1) / 2.0, (z0 + z1) / 2.0);
            for (at, dir) in [([x0 - 12.0, cz], [1.0, 0.0]), ([x1 + 12.0, cz], [-1.0, 0.0]), ([cx, z0 - 12.0], [0.0, 1.0]), ([cx, z1 + 12.0], [0.0, -1.0])] {
                let Some(floor) = ground(at[0], at[1]) else { continue };
                let from = [at[0], floor + 1.0, at[1]];
                // The wall is the first thing ahead, a hull's width either side, and the ground hardly rises or falls up to it.
                let side = [-dir[1], dir[0]];
                let clear = [-1.2f32, 0.0, 1.2].iter().all(|&off| {
                    let origin = [from[0] + side[0] * off, from[1], from[2] + side[1] * off];
                    let ahead = physics.cast_ray_normal(origin, [dir[0], 0.0, dir[1]], 20.0).is_some_and(|(t, _)| (t - 12.0).abs() < 0.3);
                    let level = (0..12).all(|step| ground(origin[0] + dir[0] * step as f32, origin[2] + dir[1] * step as f32).is_some_and(|y| (y - floor).abs() < 0.25));
                    ahead && level
                });
                if clear {
                    let id = world.building_ids[index];
                    return (physics, id, from, dir);
                }
            }
        }
        panic!("no wall of the city stands open on level ground");
    }

    /// The jeep as a snapshot has it at `from`, heading along `dir` for the wall at 15 m/s.
    fn charging(from: [f32; 3], dir: [f32; 2]) -> Driven {
        let half = (-dir[0]).atan2(-dir[1]) / 2.0;
        let motion = CarMotion { linvel: [dir[0] * 15.0, 0.0, dir[1] * 15.0], angvel: [0.0; 3], steer: 0.0, spin: 0.0 };
        Driven { rotation: [0.0, half.sin(), 0.0, half.cos()], motion, ..standing(9, KIND_JEEP, [from[0], from[1] + 0.2, from[2]]) }
    }

    /// Drives the jeep at the wall from a snapshot acknowledging input `ack` until it breaks through:
    /// the input it did, and how fast it came in, m/s.
    fn ram_the_wall(physics: &mut Physics, driver: &mut Driver, from: [f32; 3], dir: [f32; 2], ack: u32) -> (u32, f32) {
        driver.reconcile(physics, ack, &charging(from, dir), Some(0), &[]);
        for seq in ack + 1..ack + 90 {
            let came_in = driver.speed();
            driver.apply(physics, floored(seq));
            if !driver.breaches.is_empty() {
                return (seq, came_in);
            }
        }
        panic!("it never broke through the wall");
    }

    #[test]
    fn a_ram_breaks_the_wall_at_once_and_a_replay_drives_through_the_hole_slowed_as_it_was_then() {
        let (mut physics, building, from, dir) = city();
        let mut driver = Driver::default();
        let (ram, came_in) = ram_the_wall(&mut physics, &mut driver, from, dir, 0);
        // The hole is handed over once, for drawing.
        let holes = std::mem::take(&mut driver.breaches);
        assert!(holes.len() == 1 && holes[0].building == building && !holes[0].blasted.is_empty(), "{holes:?}");
        let slowed = driver.speed();
        assert!(slowed < came_in * 0.75, "it came in at {came_in} m/s and goes on at {slowed}");
        for seq in ram + 1..=ram + 10 {
            driver.apply(&mut physics, floored(seq));
        }
        let (drawn, speed) = (driver.pose(1.0, 0.0).unwrap().position, driver.speed());
        // The server has not heard of the ram yet: the replay meets the hole already made.
        driver.reconcile(&mut physics, 0, &charging(from, dir), Some(0), &[]);
        assert!(driver.breaches.is_empty(), "{:?}", driver.breaches);
        assert!(driver.last_correction < 0.5, "put right by {} m from {drawn:?}", driver.last_correction);
        assert!((driver.speed() - speed).abs() < 1.0, "{} m/s after the replay, {speed} before", driver.speed());
        // Once the server has stepped the ram, its own state carries the slowing.
        driver.acknowledge(&mut physics, ram);
        assert!(driver.rams.is_empty());
        assert_eq!(driver.forgotten, 0);
    }

    #[test]
    fn a_hole_the_server_never_confirms_closes_when_it_steps_well_past_the_ram_or_the_player_leaves() {
        let (mut physics, _, from, dir) = city();
        let wall = |physics: &Physics| physics.cast_ray_normal(from, [dir[0], 0.0, dir[1]], 30.0).map(|(t, _)| t);
        let mut driver = Driver::default();
        let (ram, _) = ram_the_wall(&mut physics, &mut driver, from, dir, 0);
        assert_eq!(driver.breaches.drain(..).count(), 1);
        driver.acknowledge(&mut physics, ram + 40);
        assert_eq!(driver.forgotten, 0);
        driver.acknowledge(&mut physics, ram + 60);
        assert_eq!(driver.forgotten, 1);
        driver.acknowledge(&mut physics, ram + 200);
        assert_eq!(driver.forgotten, 1);
        // Rammed again, and the player gets out before the server says a word: the hole closes, and
        // one never taken for drawing is dropped.
        ram_the_wall(&mut physics, &mut driver, from, dir, ram + 200);
        driver.leave(&mut physics);
        assert_eq!(driver.forgotten, 2);
        assert!(driver.breaches.is_empty());
        assert!(wall(&physics).is_some_and(|t| (t - 12.0).abs() < 0.3), "the wall stands whole again: {:?}", wall(&physics));
    }

    #[test]
    fn a_helicopters_throttle_is_its_collective_a_jeeps_its_pedal_and_neither_is_heard_once_the_player_leaves() {
        use shared::consts::KIND_HELI;
        let (mut client, at) = world();
        let mut driver = Driver::default();
        assert_eq!((driver.throttle(), driver.lift(), driver.thrust()), (0.0, 0.0, None));
        driver.reconcile(&mut client.physics, 0, &standing(9, KIND_JEEP, at), Some(0), &[]);
        driver.apply(&mut client.physics, floored(1));
        assert_eq!(driver.throttle(), 1.0);
        assert!(driver.thrust().is_some_and(|(tank, _)| tank > 0.0), "a jeep's boost: {:?}", driver.thrust());
        driver.reconcile(&mut client.physics, 1, &standing(10, KIND_HELI, [at[0], at[1] + 1.0, at[2]]), Some(1), &[]);
        // The collective raised three quarters, the stick pushed forward.
        let raised = InputFrame { seq: 2, forward: 127, collective: 192, ..Default::default() };
        driver.apply(&mut client.physics, raised);
        let controls = CarControls::driven(KIND_HELI, &raised);
        assert!(controls.lift > 0.5 && controls.throttle == 1.0, "{controls:?}");
        assert_eq!((driver.throttle(), driver.lift()), (controls.lift, controls.lift));
        driver.leave(&mut client.physics);
        assert_eq!((driver.throttle(), driver.lift()), (0.0, 0.0));
    }
}
