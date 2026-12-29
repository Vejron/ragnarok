//! A vehicle on its way down from an aeroplane (VEHICLES.md#dropped-by-parachute): carried in the hold of another, let go
//! of, and hung from canopies that brake its fall, keep it upright and glide it to where it is to stand.

use super::*;
use shared::consts::{CARGO_CHUTE_FILLS, CARGO_CHUTE_GLIDE, CARGO_CHUTE_OPENS, CARGO_CHUTE_SINK};

/// The most the canopies pull as they fill, m/s².
const JERK: f32 = 28.0;
/// How hard they right what hangs from them, 1/s, and how quickly it turns to do so, 1/s.
const RIGHTS: f32 = 2.2;
const SWINGS: f32 = 2.5;
/// They glide by this share of how far there is still to go, 1/s.
const GLIDES: f32 = 0.35;
/// Let go of, it is in nobody's way until it is clear of the aeroplane, seconds.
const CLEAR_AFTER: f32 = 1.2;

/// Where a vehicle is in the hold of another: whose, and its middle in that one's hull frame, metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Carried {
    by: u32,
    at: Vector,
}

/// The canopies a vehicle hangs from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Canopy {
    /// Seconds since it was let go of, and where it is to come down.
    time: f32,
    to: [f32; 2],
}

/// How far the canopies have filled, 0 to 1, `time` seconds after their load was let go of.
fn filled(time: f32) -> f32 {
    ((time - CARGO_CHUTE_OPENS) / CARGO_CHUTE_FILLS).clamp(0.0, 1.0)
}

/// How they change the `velocity` of what hangs from them, m/s², `fill` of the way open and gliding at `glide`.
fn pull(velocity: Vector, fill: f32, glide: Vector) -> Vector {
    let through = velocity - glide * fill;
    let speed = through.length();
    if speed < 1e-3 {
        return Vector::ZERO;
    }
    let drag = CAR_GRAVITY / (CARGO_CHUTE_SINK * CARGO_CHUTE_SINK) * speed * speed * fill * fill;
    -through / speed * drag.min(JERK)
}

/// How far on, metres, and how much later, seconds, a vehicle comes down that is let go of `height` metres over the ground
/// from an aeroplane that flies level at `speed` m/s, if its canopies only brake it: when to let go of it is worked out from this.
pub fn drop_drift(speed: f32, height: f32) -> (f32, f32) {
    const DT: f32 = 1.0 / 60.0;
    let (mut velocity, mut fallen, mut on, mut time) = (Vector::new(speed, 0.0, 0.0), 0.0, 0.0, 0.0);
    while fallen < height && time < 60.0 {
        velocity += (pull(velocity, filled(time), Vector::ZERO) - Vector::Y * CAR_GRAVITY) * DT;
        on += velocity.x * DT;
        fallen -= velocity.y * DT;
        time += DT;
    }
    (on, time)
}

impl Physics {
    /// Puts vehicle `id` in the hold of vehicle `by`, its middle `at` in that one's hull frame, or moves it there: it goes
    /// where that one goes, and meets nothing.
    pub fn carry_car(&mut self, id: u32, by: u32, at: [f32; 3]) {
        if !self.car_on_rails(id) {
            self.set_car_rails(id, true, [0.0; 3]);
            self.solid(id, false);
        }
        if let Some(car) = self.cars.get_mut(&id) {
            car.carried = Some(Carried { by, at: Vector::from(at) });
        }
        self.carry();
    }

    /// Lets go of vehicle `id` in the hold it is in, `slides` m/s faster astern than the aeroplane goes, to come down by
    /// parachute at `to`.
    pub fn drop_car(&mut self, id: u32, slides: f32, to: [f32; 2]) {
        let Some(carried) = self.cars.get_mut(&id).and_then(|car| car.carried.take()) else { return };
        let velocity = self.cars.get(&carried.by).and_then(|car| self.bodies.get(car.body)).map_or(Vector::ZERO, |body| body.linvel() + *body.rotation() * Vector::new(0.0, 0.0, slides));
        self.set_car_rails(id, false, velocity.into());
        if let Some(car) = self.cars.get_mut(&id) {
            car.canopy = Some(Canopy { time: 0.0, to });
        }
    }

    /// Whether vehicle `id` is in the hold of another.
    pub fn car_carried(&self, id: u32) -> bool {
        self.cars.get(&id).is_some_and(|car| car.carried.is_some())
    }

    /// How far the canopies vehicle `id` comes down under have filled, 0 to 1. `None` for one that is not dropped, or is down.
    pub fn car_canopy(&self, id: u32) -> Option<f32> {
        Some(filled(self.cars.get(&id)?.canopy?.time))
    }

    /// Whether vehicle `id` meets the world and other vehicles.
    fn solid(&mut self, id: u32, solid: bool) {
        let Some(car) = self.cars.get(&id) else { return };
        let groups = if solid { crate::vehicle_groups(car.heavy) } else { InteractionGroups::new(Group::NONE, Group::NONE, InteractionTestMode::And) };
        for handle in std::iter::once(car.collider).chain(car.extra.iter().copied()) {
            if let Some(collider) = self.colliders.get_mut(handle) {
                collider.set_collision_groups(groups);
            }
        }
    }

    /// Brakes, rights and steers what hangs from canopies, before the step. They let go of it as its wheels touch the ground.
    pub(super) fn canopies(&mut self, dt: f32) {
        let mut clear = Vec::new();
        for (&id, car) in &mut self.cars {
            let Some(canopy) = &mut car.canopy else { continue };
            let Some(body) = self.bodies.get_mut(car.body) else { continue };
            let before = canopy.time;
            canopy.time += dt;
            if before < CLEAR_AFTER && canopy.time >= CLEAR_AFTER {
                clear.push(id);
            }
            if canopy.time > CLEAR_AFTER && car.controller.wheels().iter().any(|wheel| wheel.raycast_info().is_in_contact) {
                car.canopy = None;
                continue;
            }
            let fill = filled(canopy.time);
            let at = body.translation();
            let off = Vector::new(canopy.to[0] - at.x, 0.0, canopy.to[1] - at.z) * GLIDES;
            let glide = off * (CARGO_CHUTE_GLIDE / off.length().max(CARGO_CHUTE_GLIDE));
            let velocity = body.linvel();
            body.set_linvel(velocity + pull(velocity, fill, glide) * dt, true);
            let up = *body.rotation() * Vector::Y;
            let turning = body.angvel();
            body.set_angvel(turning + (up.cross(Vector::Y) * RIGHTS - turning) * (SWINGS * fill * dt).min(1.0), true);
        }
        for id in clear {
            self.solid(id, true);
        }
    }

    /// Takes what is carried along to where its carrier is, after the step.
    pub(super) fn carry(&mut self) {
        let carried: Vec<(RigidBodyHandle, Carried)> = self.cars.values().filter_map(|car| Some((car.body, car.carried?))).collect();
        for (handle, Carried { by, at }) in carried {
            let Some(pose) = self.cars.get(&by).and_then(|car| self.bodies.get(car.body)).map(|body| Pose::from_parts(body.translation() + *body.rotation() * at, *body.rotation())) else { continue };
            if let Some(body) = self.bodies.get_mut(handle) {
                body.set_position(pose, true);
                body.set_next_kinematic_position(pose);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::consts::TICK_DT;
    use shared::protocol::{KIND_CARGO_PLANE, KIND_PBV, KIND_STRF};

    /// Where they are to come down, metres to the north of the foot of the hill.
    const TO: f32 = -45.0;

    /// Lets go of a `kind` in the hold of a transport that flies level 90 m up at 34 m/s over a hill of `deg` degrees, to come down
    /// `aside` metres to the side of where it would by itself: its poses until it has been down for two seconds, and the hardest knock it took
    /// from the ground, m/s.
    fn dropped(kind: u8, deg: f32, aside: f32) -> (Vec<CarPose>, f32) {
        let mut physics = Physics::new(&super::super::tests::hill(deg)).unwrap();
        let floor = -TO * deg.to_radians().tan();
        physics.add_car(1, KIND_CARGO_PLANE, [40.0, 50.0, 40.0], 0.0);
        physics.add_car(2, kind, [0.0, 2.0, 60.0], 0.0);
        physics.set_car_dive(1, [0.0, 90.0, TO + drop_drift(26.0, 89.4 - floor).0 - 9.5], 0.0, 0.0, 34.0);
        physics.carry_car(2, 1, [0.0, -0.6, 9.5]);
        physics.step_cars(TICK_DT);
        let (plane, load) = (physics.car_pose(1).unwrap(), physics.car_pose(2).unwrap());
        assert!((load.position[2] - plane.position[2] - 9.5).abs() < 0.05, "it goes where the aeroplane goes: {load:?} in {plane:?}");
        physics.drop_car(2, 8.0, [aside, TO]);
        let (mut poses, mut knock, mut down) = (Vec::new(), 0.0f32, 0);
        while down < 120 && poses.len() < 60 * 40 {
            physics.remove_car(1);
            // Its driver holds it where it lands.
            physics.drive_car(2, CarControls { handbrake: true, ..CarControls::IDLE }, TICK_DT);
            physics.step_cars(TICK_DT);
            knock = physics.car_impacts().iter().filter(|impact| impact.car == 2).map(|impact| impact.dv).fold(knock, f32::max);
            poses.push(physics.car_pose(2).unwrap());
            down += usize::from(physics.car_canopy(2).is_none());
        }
        (poses, knock)
    }

    #[test]
    fn a_strf_and_a_pbv_let_go_of_in_the_air_come_down_upright_and_slowly_where_they_are_to_on_a_hillside_too() {
        for kind in [KIND_STRF, KIND_PBV] {
            for (deg, aside) in [(0.0f32, 0.0), (0.0, 12.0), (8.0, 0.0)] {
                let (poses, knock) = dropped(kind, deg, aside);
                let last = poses.last().unwrap();
                let fastest = poses[60 * 5..].iter().map(|pose| -pose.velocity[1]).fold(0.0, f32::max);
                assert!(poses.len() < 60 * 25 && fastest < CARGO_CHUTE_SINK + 0.5, "kind {kind}: {fastest} m/s for {} ticks", poses.len());
                assert!(last.up_y > deg.to_radians().cos() - 0.02 && vec3::length(last.velocity) < 1.0, "kind {kind} stands on {deg} degrees: {last:?}");
                assert!((last.position[0] - aside).abs() < 3.0 && (last.position[2] - TO).abs() < 6.0, "kind {kind} glides to where it is to stand: {last:?}");
                assert!(knock < 6.0, "kind {kind} is set down softly enough on {deg} degrees: {knock} m/s");
            }
        }
    }
}
