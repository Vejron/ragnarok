//! What turns on a vehicle as it goes: its wheels, which roll as fast as the ground goes under them
//! and steer with the wheel, a tracked vehicle's road wheels, which roll each with its own track and
//! so turn against each other when it turns on the spot, a helicopter's rotors, which run up to the
//! speed the physics has them at, a car's steering wheel and a snowmobile's skis, which turn with
//! the steering, and a plane's propeller, a boat's screw and a loitering drone's prop (the browser's
//! `car.ts`, `tank.ts`, `rotor.ts`, `plane.ts`, `submarine.ts`, `raft.ts` and `loiter.ts`), each
//! kind's rotor and propeller by its own row (`KindLook::rotor` and `prop`, `looks::spin`).

use crate::models::{Spin, Spinner};
use crate::turret::Moved;
use shared::quat::{NO_TURN, rotate, times};
use std::f32::consts::{PI, TAU};

/// How many times further a steering wheel turns than the front wheels it steers (`STEERING_RATIO`
/// in the browser's `car.ts`).
pub const STEERING_RATIO: f32 = 4.0;
use looks::spin::{ROTOR_ACCEL, follow, prop_speed, rotor_speed};
/// How quickly a drawn wheel follows its spring, seconds (`WHEEL_FOLLOW` in the browser's `car.ts`).
const WHEEL_FOLLOW: f32 = 0.04;
/// The most wheels a vehicle has on springs: an eight-wheeler's.
pub const MOST_SPRUNG: usize = 8;

/// The most a hull may turn between two frames and still be counted a turn, radians: more is a jump
/// (a respawn, a snapshot after a gap), which turns no wheel.
const MOST_TURN: f32 = 0.5;

/// What one vehicle's turning parts have turned through since it was first seen.
#[derive(Clone, Copy, Debug, Default)]
pub struct Turning {
    /// How far the wheels on the left and the right have rolled since it was first seen, radians,
    /// never wrapped to a turn: a geared wheel (`Spin::Wheel`'s `gearing`) turns by its share of
    /// all of it.
    roll: [f64; 2],
    /// The hull's heading at the last frame, radians, if there was one.
    heading: Option<f32>,
    /// How far its rotor or propeller has turned, radians, and how fast it turns now, rad/s.
    rotor: f32,
    speed: f32,
    /// How far each wheel on a spring (`Spinner::sprung`) is drawn ridden up from where the model
    /// has it, metres.
    lifts: [f32; MOST_SPRUNG],
}

/// What a vehicle is doing this frame, as far as its turning parts care.
#[derive(Clone, Copy, Debug)]
pub struct Going {
    /// How it is turned, a unit quaternion.
    pub orientation: [f32; 4],
    /// How fast it moves over the ground, x and z, m/s.
    pub velocity: [f32; 2],
    /// Its wheels' radius, metres.
    pub radius: f32,
    /// Where the wheel is, -1 full left to 1 full right, and the lock at full, radians.
    pub steer: f32,
    pub lock: f32,
    /// How fast its rotor or propeller should turn, rad/s.
    pub rotor: f32,
    /// How fast the drawn speed of it runs up to that and winds down to it, rad/s².
    pub up: f32,
    pub down: f32,
}

impl Going {
    /// The rotor's or propeller's speed and how fast it runs up to it and winds down, for a vehicle
    /// of `kind`: a helicopter's told `air` (the share of its governed speed, `Thrust.air`), or else at
    /// its governed speed while `piloted`; a propeller or screw by its kind's rule while `piloted`,
    /// with its engine `cut` and going `ground` m/s over the ground; nothing for a kind with neither.
    pub fn rotor(kind: u8, air: Option<f32>, piloted: bool, cut: bool, ground: f32) -> (f32, f32, f32) {
        let look = looks::look(kind);
        match (look.and_then(|look| look.rotor), look.and_then(|look| look.prop)) {
            (Some(rotor), _) => (rotor_speed(rotor, air, piloted), ROTOR_ACCEL, ROTOR_ACCEL),
            (None, Some(prop)) => (prop_speed(prop, piloted, cut, ground), prop.up, prop.down),
            (None, None) => (0.0, ROTOR_ACCEL, ROTOR_ACCEL),
        }
    }
}

impl Turning {
    /// Moves on by `seconds`: each side's wheels roll by how far that side went forward, which on a
    /// turn is the hull's speed less or more its turn times how far out the wheels are (`half`,
    /// metres), and the rotor runs towards the speed it is told.
    pub fn advance(&mut self, going: &Going, half: f32, seconds: f32) {
        let ahead = rotate(going.orientation, [0.0, 0.0, -1.0]);
        let heading = (-ahead[0]).atan2(-ahead[2]);
        let forward = going.velocity[0] * ahead[0] + going.velocity[1] * ahead[2];
        // The heading's change since the last frame, + to the left (towards -x from -z).
        let turned = self.heading.map_or(0.0, |was| (heading - was + PI).rem_euclid(TAU) - PI);
        let turned = if turned.abs() > MOST_TURN { 0.0 } else { turned };
        self.heading = Some(heading);
        if going.radius > 0.0 {
            for (side, sign) in [(0, -1.0), (1, 1.0)] {
                // On a turn to the left the left side goes less far than the middle.
                let went = forward * seconds + sign * turned * half;
                self.roll[side] -= f64::from(went / going.radius);
            }
        }
        self.speed = follow(self.speed, going.rotor, going.up, going.down, seconds);
        self.rotor = (self.rotor + self.speed * seconds).rem_euclid(TAU);
    }

    /// Lets each wheel on a spring follow over `seconds` how far its spring has it up from where the
    /// model has it, settled on flat ground, metres (down, below 0), in `Spinner::sprung` order; none
    /// at all lets them back to where the model has them.
    pub fn ride(&mut self, wanted: &[f32], seconds: f32) {
        let follow = 1.0 - (-seconds / WHEEL_FOLLOW).exp();
        for (index, lift) in self.lifts.iter_mut().enumerate() {
            *lift += (wanted.get(index).copied().unwrap_or(0.0) - *lift) * follow;
        }
    }

    /// How `spinner` is moved on its model: a wheel steered and rolled and ridden up on its spring,
    /// a rotor turned.
    pub fn moved(&self, spinner: &Spinner, going: &Going) -> Moved {
        let turn = match spinner.spin {
            Spin::Wheel { side, steer, gearing, .. } => {
                let rolled = about(0, (self.roll[usize::from(side > 0.0)] * f64::from(gearing)).rem_euclid(f64::from(TAU)) as f32);
                if steer > 0.0 { times(about(1, -going.steer * going.lock * steer), rolled) } else { rolled }
            }
            Spin::Rotor { axis, share } => about(axis, self.rotor * share),
            // Turning right is a clockwise turn, seen from the driver's seat along the column.
            Spin::Steering => about(2, -going.steer * going.lock * STEERING_RATIO),
            Spin::Ski => about(1, -going.steer * going.lock),
        };
        let lift = spinner.sprung.and_then(|index| self.lifts.get(index)).copied().unwrap_or(0.0);
        Moved { turn, offset: [spinner.at[0], spinner.at[1] + lift, spinner.at[2]] }
    }
}

/// A turn of `angle` radians about the axis `axis` (0 x, 1 y, 2 z).
fn about(axis: usize, angle: f32) -> [f32; 4] {
    let (sin, cos) = (angle * 0.5).sin_cos();
    let mut turn = NO_TURN;
    turn[axis] = sin;
    turn[3] = cos;
    turn
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::consts::{KIND_HELI, KIND_LOITER, KIND_PLANE, KIND_POLICE_HELI, KIND_RAFT, KIND_SUBMARINE, KIND_VOLVO_240};
    use vkengine::engine::ShapeId;

    fn going(velocity: [f32; 2], orientation: [f32; 4]) -> Going {
        Going { orientation, velocity, radius: 0.4, steer: 0.0, lock: 0.5, rotor: 0.0, up: ROTOR_ACCEL, down: ROTOR_ACCEL }
    }

    fn wheel(side: f32, steer: f32) -> Spinner {
        Spinner { shape: ShapeId::default(), at: [side, 0.4, -1.2], spin: Spin::Wheel { side, out: 0.8, steer, gearing: 1.0 }, slot: None, sprung: None, reach: std::sync::Arc::new(vkengine::debris::Reach::of(&[])), piece: None, shed_by: None }
    }

    #[test]
    fn wheels_roll_forward_as_far_as_the_ground_goes_and_back_when_it_reverses() {
        let mut turning = Turning::default();
        // A second at 1 m/s along -z, the model's forward: 2.5 radians on a 0.4 m wheel.
        for _ in 0..90 {
            turning.advance(&going([0.0, -1.0], NO_TURN), 0.8, 1.0 / 90.0);
        }
        let rolled = -turning.roll[0];
        assert!((rolled - 2.5).abs() < 0.01, "{rolled}");
        assert_eq!(turning.roll[0], turning.roll[1], "both sides alike going straight");
        // Forward rolls the top of the wheel ahead, which is a turn about -x.
        let top = rotate(turning.moved(&wheel(-0.8, 0.0), &going([0.0, -1.0], NO_TURN)).turn, [0.0, 0.4, 0.0]);
        assert!(top[2] < -0.2, "the top went forward: {top:?}");
        for _ in 0..90 {
            turning.advance(&going([0.0, 1.0], NO_TURN), 0.8, 1.0 / 90.0);
        }
        assert!(turning.roll[0].abs() < 0.01, "back where it was: {}", turning.roll[0]);
    }

    #[test]
    fn a_wheel_on_a_spring_follows_it_up_quickly_and_back_down_to_where_it_is_modelled_and_a_track_wheel_never_rides() {
        let mut turning = Turning::default();
        let sprung = Spinner { sprung: Some(1), ..wheel(0.8, 0.0) };
        let still = going([0.0, 0.0], NO_TURN);
        // A tenth of a second over a 6 cm kerb under the second wheel: there, near enough.
        for _ in 0..9 {
            turning.ride(&[0.0, 0.06], 1.0 / 90.0);
        }
        let up = turning.moved(&sprung, &still).offset[1] - 0.4;
        assert!((up - 0.06).abs() < 0.006 && up <= 0.06, "{up}");
        assert_eq!(turning.moved(&wheel(-0.8, 0.0), &still).offset, [-0.8, 0.4, -1.2], "a wheel on no spring stays where it hangs");
        for _ in 0..90 {
            turning.ride(&[], 1.0 / 90.0);
        }
        assert!(turning.moved(&sprung, &still).offset[1] - 0.4 < 1e-4, "back down at rest");
    }

    #[test]
    fn a_sprocket_turns_by_its_gearing_of_what_the_road_wheels_roll_and_never_jumps_as_they_pass_a_whole_turn() {
        let mut turning = Turning::default();
        let forward = going([0.0, -1.0], NO_TURN);
        let sprocket = Spinner { spin: Spin::Wheel { side: -1.0, out: 0.8, steer: 0.0, gearing: 0.8 }, ..wheel(-0.8, 0.0) };
        // How far a turn is about -x, which is the way a wheel rolls going forward, radians.
        let angle = |turn: [f32; 4]| (2.0 * (-turn[0]).atan2(turn[3])).rem_euclid(TAU);
        let mut last = 0.0;
        // Four seconds at 1 m/s: the 0.4 m road wheels roll 10 radians, past a whole turn.
        for _ in 0..360 {
            turning.advance(&forward, 0.8, 1.0 / 90.0);
            let now = angle(turning.moved(&sprocket, &forward).turn);
            let step = (now - last).rem_euclid(TAU);
            assert!((step - 0.8 / 0.4 / 90.0).abs() < 1e-3, "a step of {step}");
            last = now;
        }
        let road = angle(turning.moved(&wheel(-0.8, 0.0), &forward).turn);
        assert!((road - 10.0_f32.rem_euclid(TAU)).abs() < 0.01 && (last - 8.0_f32.rem_euclid(TAU)).abs() < 0.01, "{road} {last}");
    }

    #[test]
    fn a_tank_turning_on_the_spot_rolls_its_tracks_against_each_other() {
        let mut turning = Turning::default();
        for step in 0..30 {
            turning.advance(&going([0.0, 0.0], shared::quat::about_y(step as f32 * 0.01)), 1.5, 1.0 / 90.0);
        }
        let (left, right) = (turning.roll[0] as f32, turning.roll[1] as f32);
        // Turned 0.29 rad to the left: the left track back and the right forward, 1.5 × 0.29 m.
        assert!((left - 1.5 * 0.29 / 0.4).abs() < 0.01 && (right + 1.5 * 0.29 / 0.4).abs() < 0.01, "{left} {right}");
    }

    #[test]
    fn a_steering_wheel_turns_four_times_the_lock_clockwise_to_the_right_and_a_ski_as_far_as_a_front_wheel() {
        let turning = Turning::default();
        let right = Going { steer: 1.0, ..going([0.0, 0.0], NO_TURN) };
        let part = |spin: Spin| Spinner { spin, ..wheel(0.0, 0.0) };
        // Its top goes right, seen from the seat behind it looking along -z.
        let top = rotate(turning.moved(&part(Spin::Steering), &right).turn, [0.0, 0.18, 0.0]);
        assert!(top[0] > 0.1, "{top:?}");
        let turned = (2.0 * turning.moved(&part(Spin::Steering), &right).turn[3].acos()).abs();
        assert!((turned - STEERING_RATIO * 0.5).abs() < 1e-4, "{turned}");
        // A ski's tip goes right, as a steered front wheel's does, and both stay put with the wheel straight.
        let ski = turning.moved(&part(Spin::Ski), &right).turn;
        assert_eq!(ski, turning.moved(&wheel(-0.5, 1.0), &right).turn);
        assert!(rotate(ski, [0.0, 0.0, -1.0])[0] > 0.3);
        assert_eq!(turning.moved(&part(Spin::Steering), &going([0.0, 0.0], NO_TURN)).turn, NO_TURN);
    }

    #[test]
    fn a_front_wheel_steers_with_the_wheel_and_a_rear_one_does_not() {
        let turning = Turning::default();
        let mut left = going([0.0, 0.0], NO_TURN);
        left.steer = -1.0;
        let ahead = |spinner: &Spinner| rotate(turning.moved(spinner, &left).turn, [0.0, 0.0, -1.0]);
        let front = ahead(&wheel(-0.8, 1.0));
        assert!(front[0] < -0.4, "steered to the left by the lock: {front:?}");
        assert_eq!(ahead(&wheel(-0.8, 0.0)), [0.0, 0.0, -1.0]);
    }

    #[test]
    fn a_rotor_runs_up_to_the_speed_it_is_told_and_no_faster() {
        let mut turning = Turning::default();
        let mut flying = going([0.0, 0.0], NO_TURN);
        (flying.rotor, flying.up, flying.down) = Going::rotor(KIND_POLICE_HELI, Some(1.0), true, false, 0.0);
        turning.advance(&flying, 0.0, 1.0);
        assert_eq!(turning.speed, ROTOR_ACCEL);
        for _ in 0..10 {
            turning.advance(&flying, 0.0, 1.0);
        }
        assert_eq!(turning.speed, 22.0, "the police helicopter's wide rotor turns slower than the others'");
        assert_eq!(Going::rotor(KIND_HELI, None, true, false, 0.0).0, 28.0, "piloted, before the server tells its speed");
        assert_eq!(Going::rotor(KIND_PLANE, None, true, false, 0.0).0, 45.0);
        assert_eq!(Going::rotor(KIND_PLANE, None, true, true, 0.0).0, 14.0, "gliding with its engine cut");
        assert_eq!(Going::rotor(KIND_PLANE, None, false, false, 0.0).0, 0.0, "an empty plane's propeller stands");
        assert_eq!(Going::rotor(KIND_VOLVO_240, None, true, false, 10.0).0, 0.0, "a car has no rotor");
    }

    #[test]
    fn a_boats_screw_and_a_loiters_prop_turn_by_their_own_rules_not_a_planes() {
        // At the helm with no way on, a submarine's screw turns at 9 rad/s at once, as the browser's.
        let mut turning = Turning::default();
        let mut helm = going([0.0, 0.0], NO_TURN);
        (helm.rotor, helm.up, helm.down) = Going::rotor(KIND_SUBMARINE, None, true, false, 0.0);
        turning.advance(&helm, 0.0, 1.0 / 90.0);
        assert_eq!(turning.speed, 9.0);
        // A raft's outboard turns six times a second at a standstill, and faster under way.
        let raft = |ground: f32| Going::rotor(KIND_RAFT, None, true, false, ground).0;
        assert!((raft(0.0) - 6.0 * TAU).abs() < 1e-3 && raft(5.0) > raft(0.0), "{} {}", raft(0.0), raft(5.0));
        // A loiter's prop is at 60 rad/s while flown and winds down over two seconds once the link is lost.
        let mut turning = Turning::default();
        let mut flown = going([0.0, 0.0], NO_TURN);
        (flown.rotor, flown.up, flown.down) = Going::rotor(KIND_LOITER, None, true, false, 40.0);
        turning.advance(&flown, 0.0, 1.0 / 90.0);
        assert_eq!(turning.speed, 60.0);
        (flown.rotor, flown.up, flown.down) = Going::rotor(KIND_LOITER, None, false, false, 40.0);
        for _ in 0..90 {
            turning.advance(&flown, 0.0, 1.0 / 90.0);
        }
        assert!((turning.speed - 30.0).abs() < 1e-3, "{}", turning.speed);
    }
}
