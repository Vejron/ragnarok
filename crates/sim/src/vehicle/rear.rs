//! The rear car of a vehicle built of two (`Spec::rear`, the Bv 206): a second dynamic body on driven
//! tracks of its own, held to the front one by a ball joint.
//!
//! Both cars' tracks push and brake alike. It steers by its rams, which bend it at the joint: as far as
//! the stick is held over, less the faster it goes, at the rate its spec gives. The two cars' yaw rates
//! are set from that directly, as a tank's is, to those at which neither car slides sideways: a bend
//! held still takes it round a curve, and bending while it stands turns the two cars against each other.
//!
//! The game knows it as one vehicle. Points on it are in the front car's frame with the vehicle straight
//! (`CarPose::world_point` bends them), and so are where it is touched and struck.

use super::*;
use shared::quat;
use shared::vehicles::Rear;

/// How hard the joint's own friction holds the two cars from nodding and twisting against each other,
/// per second.
const JOINT_DAMPING: f32 = 6.0;
/// How far past its steering the joint gives before it stops dead, radians: the rams stop it first.
const JOINT_SLACK: f32 = 0.05;
/// How quickly the rams close on the bend asked for, per second, and how quickly their rate changes, rad/s².
const RAM_GAIN: f32 = 6.0;
const RAM_ACCEL: f32 = 6.0;

/// How a vehicle built of two is bent: how its rear car is turned against the front one, about the joint.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bend {
    pub rear: &'static Rear,
    /// The rear car's turn in the front car's frame, a unit quaternion `[x, y, z, w]`.
    pub turn: [f32; 4],
}

impl Bend {
    /// Where `point` in the front car's frame would be were the vehicle straight (`Rear::bent` undone): a
    /// point is the rear car's when it is behind the joint as that car faces.
    fn straightened(&self, point: [f32; 3]) -> [f32; 3] {
        let joint = self.rear.joint;
        let behind = quat::rotate(quat::undone(self.turn), vec3::sub(point, joint));
        if behind[2] > 0.0 { vec3::add(joint, behind) } else { point }
    }

    /// How far it is bent sideways, radians: + is a right turn, the front car pointing right of the rear.
    pub fn yaw(&self) -> f32 {
        let [x, _, z] = quat::rotate(self.turn, [0.0, 0.0, -1.0]);
        (-x).atan2(-z)
    }
}

impl CarPose {
    /// Where `point` of the world is on the vehicle, `world_point` undone.
    pub fn local_point(&self, point: [f32; 3]) -> [f32; 3] {
        let local = self.local_dir(vec3::sub(point, self.position));
        self.bend.map_or(local, |bend| bend.straightened(local))
    }

    /// Where the rear car of a vehicle built of two is, and how it is turned, going as the vehicle goes;
    /// `None` for one that is all one body.
    pub fn rear(&self) -> Option<CarPose> {
        let bend = self.bend?;
        Some(CarPose { position: self.world_point(bend.rear.at), rotation: quat::times(self.rotation, bend.turn), bend: None, ..*self })
    }

    /// `local` as it is with the vehicle bent as it stands.
    pub(super) fn bent(&self, local: [f32; 3]) -> [f32; 3] {
        self.bend.map_or(local, |bend| bend.rear.bent(bend.turn, local))
    }
}

/// The rear car, as the sim keeps it.
pub(super) struct RearCar {
    pub rear: &'static Rear,
    pub body: RigidBodyHandle,
    pub collider: ColliderHandle,
    pub controller: DynamicRayCastVehicleController,
}

impl RearCar {
    /// Sets its wheels going as the front car's are: `engine` is the push the whole engine gives as a
    /// share of what its spec has, `brake` and `drag` the brakes as impulses per kilogram, `springs` how much
    /// of each spring is left under its left side and its right, by axle.
    pub fn drive(&mut self, mass: f32, engine: f32, brake: f32, sides: [f32; 2], springs: [[f32; 2]; 2]) {
        let spec = self.rear.spec;
        let push = engine * spec.engine_force / road_wheels(spec) as f32;
        let dragging = dragging(&self.controller, spec);
        for (index, wheel) in self.controller.wheels_mut().iter_mut().enumerate() {
            let side = sides[index % 2];
            wheel.engine_force = push * side;
            wheel.brake = mass * brake.max((1.0 - side) * BROKEN_TRACK_DRAG * BRAKE_PER_KG * dragging[index % 2]);
            // Not a track's end wheels, which come after the road wheels.
            if let Some(&left) = springs[index % 2].get(index / 2) {
                weaken(wheel, &spec.springs, left);
            }
        }
    }

    /// Whether any of its wheels is on the ground.
    pub fn grounded(&self) -> bool {
        self.controller.wheels().iter().any(|wheel| wheel.raycast_info().is_in_contact)
    }
}

/// The rear car's pose when the front one is at `front`, turned by `turn` against it.
pub(crate) fn rear_pose(rear: &Rear, front: &Pose, turn: [f32; 4]) -> Pose {
    let [x, y, z, w] = turn;
    let at = *front * Vector::from(rear.bent(turn, rear.at));
    Pose::from_parts(at, front.rotation * Rotation::from_xyzw(x, y, z, w).normalize())
}

/// The yaw rates (rad/s about +Y) of the front and the rear car at which neither slides sideways, when
/// the front goes at `speed` m/s, the vehicle is bent by `bend` radians and the bend grows by `rate` rad/s.
fn yaw_rates(rear: &Rear, speed: f32, bend: f32, rate: f32) -> [f32; 2] {
    let (ahead, behind) = (rear.joint[2], rear.at[2] - rear.joint[2]);
    let front = -(speed * bend.sin() + behind * rate) / (ahead * bend.cos() + behind);
    [front, front + rate]
}

impl Physics {
    /// Hangs vehicle `id`'s rear car on it, straight behind, if its kind has one.
    pub(super) fn add_rear(&mut self, id: u32, kind: u8) {
        let Some(car) = self.cars.get(&id) else { return };
        let (Some(rear), front) = (car.spec.rear.as_ref(), car.body) else { return };
        let Some(pose) = self.bodies.get(front).map(|body| *body.position()) else { return };
        let body = RigidBodyBuilder::dynamic().pose(rear_pose(rear, &pose, quat::NO_TURN)).linear_damping(rear.spec.linear_damping).angular_damping(ANGULAR_DAMPING).build();
        let body = self.bodies.insert(body);
        let collider = self.colliders.insert_with_parent(chassis(rear.spec, heavy(kind)).build(), body, &mut self.bodies);
        let controller = running_gear(rear.spec, heavy(kind), body);
        let mut joint = SphericalJointBuilder::new()
            .local_anchor1(Vector::from(rear.joint))
            .local_anchor2(Vector::from(vec3::sub(rear.joint, rear.at)))
            .contacts_enabled(false)
            .motor_velocity(JointAxis::AngX, 0.0, JOINT_DAMPING)
            .motor_velocity(JointAxis::AngZ, 0.0, JOINT_DAMPING);
        for (axis, limit) in [(JointAxis::AngX, rear.pitch), (JointAxis::AngY, rear.bend + JOINT_SLACK), (JointAxis::AngZ, rear.twist)] {
            joint = joint.limits(axis, [-limit, limit]);
        }
        self.impulse_joints.insert(front, body, joint.build(), true);
        if let Some(car) = self.cars.get_mut(&id) {
            car.rear = Some(RearCar { rear, body, collider, controller });
        }
    }

    /// How vehicle `id` is bent at its joint; `None` for one that is all one body.
    pub fn car_bend(&self, id: u32) -> Option<Bend> {
        let car = self.cars.get(&id)?;
        let rear = car.rear.as_ref()?;
        let turn = self.bodies.get(car.body)?.rotation().inverse() * *self.bodies.get(rear.body)?.rotation();
        Some(Bend { rear: rear.rear, turn: [turn.x, turn.y, turn.z, turn.w] })
    }

    /// How fast vehicle `id`'s rear car turns about the world's axes, rad/s.
    pub fn car_swing(&self, id: u32) -> Option<[f32; 3]> {
        Some(self.bodies.get(self.cars.get(&id)?.rear.as_ref()?.body)?.angvel().into())
    }

    /// Bends vehicle `id` at its joint, by the `turn` of its rear car against the front one, that car
    /// turning at `swing` rad/s about the world's axes: a vehicle simulated here, or its stand-in
    /// (`set_obstacle`). Its place and its speed follow from the front car's. Whatever puts a vehicle
    /// somewhere puts it there straight, so this comes after. Nothing for one that is all one body.
    pub fn bend_car(&mut self, id: u32, turn: [f32; 4], swing: [f32; 3]) {
        if let Some(obstacle) = self.obstacles.get(&id) {
            let Some((rear, handle)) = obstacle.rear else { return };
            let Some(front) = self.bodies.get(obstacle.body).map(|body| *body.position()) else { return };
            if let Some(body) = self.bodies.get_mut(handle) {
                body.set_position(rear_pose(rear, &front, turn), false);
            }
            return;
        }
        let Some(car) = self.cars.get(&id) else { return };
        let Some(RearCar { rear, body: handle, .. }) = car.rear.as_ref() else { return };
        let Some(front) = self.bodies.get(car.body) else { return };
        let pose = *front.position();
        let joint = pose * Vector::from(rear.joint);
        let velocity = front.velocity_at_point(joint);
        if let Some(body) = self.bodies.get_mut(*handle) {
            let swing = Vector::from(swing);
            body.set_position(rear_pose(rear, &pose, turn), true);
            body.set_linvel(velocity + swing.cross(body.center_of_mass() - joint), true);
            body.set_angvel(swing, true);
        }
    }

    /// Which body of vehicle `id` (`car`) a blow at `point` (world) lands on: its rear car's, if it is on that.
    pub(super) fn struck(&self, id: u32, car: &Car, point: [f32; 3]) -> RigidBodyHandle {
        match (&car.rear, self.car_pose(id)) {
            (Some(rear), Some(pose)) if pose.local_point(point)[2] > rear.rear.joint[2] => rear.body,
            _ => car.body,
        }
    }

    /// Puts vehicle `id`'s rear car straight behind the front one, moving with it.
    pub(super) fn straighten(&mut self, id: u32) {
        let Some(swing) = self.cars.get(&id).filter(|car| car.rear.is_some()).and_then(|car| self.bodies.get(car.body)).map(|body| body.angvel()) else { return };
        self.bend_car(id, quat::NO_TURN, swing.into());
    }
}

/// Turns the two cars of `car` as its rams bend it and it follows its own curve, on the ground or
/// afloat (`held`): in the air only the joint holds them.
pub(super) fn bend(car: &mut Car, bodies: &mut RigidBodySet, held: bool, dt: f32) {
    let Some(rear) = &car.rear else { return };
    if !held {
        car.spin = 0.0;
        return;
    }
    let (Some(front), Some(back)) = (bodies.get(car.body), bodies.get(rear.body)) else { return };
    let turn = front.rotation().inverse() * *back.rotation();
    let now = Bend { rear: rear.rear, turn: [turn.x, turn.y, turn.z, turn.w] }.yaw();
    let speed = front.linvel().dot(*front.rotation() * Vector::new(0.0, 0.0, -1.0));
    // `Car::turn` is the stick's share of the rate, less with a track broken.
    let most = car.spec.turn_rate;
    let asked = (car.turn / most).clamp(-1.0, 1.0) * rear.rear.bend_at(speed);
    let rate = ((asked - now) * RAM_GAIN).clamp(-most, most);
    car.spin += (rate - car.spin).clamp(-RAM_ACCEL * dt, RAM_ACCEL * dt);
    let rates = yaw_rates(rear.rear, speed, now, car.spin);
    for (handle, rate) in [car.body, rear.body].into_iter().zip(rates) {
        if let Some(body) = bodies.get_mut(handle) {
            let mut spin = body.angvel();
            spin.y = rate;
            body.set_angvel(spin, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::protocol::KIND_BV206;
    use shared::world::{WORLD_VERSION, WorldFile};

    fn flat() -> WorldFile {
        WorldFile { version: WORLD_VERSION, half_extent: 20_000, ..Default::default() }
    }

    fn go(physics: &mut Physics, throttle: f32, steer: f32, ticks: u32) -> CarPose {
        for _ in 0..ticks {
            physics.drive_car(1, CarControls { throttle, steer, ..CarControls::IDLE }, TICK_DT);
            physics.step_cars(TICK_DT);
        }
        physics.car_pose(1).unwrap()
    }

    /// A Bv 206 standing on the ground at the origin, facing -Z.
    fn standing(world: &WorldFile) -> Physics {
        let mut physics = Physics::new(world).unwrap();
        physics.add_car(1, KIND_BV206, [0.0, 1.3, 0.0], 0.0);
        go(&mut physics, 0.0, 0.0, 60);
        physics
    }

    /// How far it is bent, radians, + to the right.
    fn bent(physics: &Physics) -> f32 {
        physics.car_bend(1).unwrap().yaw()
    }

    #[test]
    fn a_bv206_bends_where_it_stands_and_turns_only_as_it_drives() {
        let mut physics = standing(&flat());
        let stood = go(&mut physics, 0.0, 1.0, 120);
        assert!((bent(&physics) - BV206_BEND).abs() < 0.03, "it bends as far as its rams go: {}", bent(&physics));
        let later = go(&mut physics, 0.0, 1.0, 120);
        assert!((later.yaw() - stood.yaw()).abs() < 0.02, "and then stands still: {} to {}", stood.yaw(), later.yaw());
        let driven = go(&mut physics, 0.4, 1.0, 120);
        assert!(driven.yaw() < later.yaw() - 0.5, "driving on, it turns right: {}", driven.yaw());
        assert!(driven.local_dir(driven.velocity)[0].abs() < 0.3, "without sliding sideways: {driven:?}");
        go(&mut physics, 0.4, 0.0, 120);
        assert!(bent(&physics).abs() < 0.02, "let go, it straightens: {}", bent(&physics));
    }

    #[test]
    fn a_bv206_reaches_its_top_speed_straight_and_stays_up_at_full_lock_both_ways() {
        let mut physics = standing(&flat());
        let fast = go(&mut physics, 1.0, 0.0, 60 * 7);
        let cruise = shared::vehicles::vehicle_def(KIND_BV206).spec.cruise_speed();
        assert!((fast.forward_speed - cruise).abs() < 1.0 && fast.position[0].abs() < 0.2, "flat out, straight on: {fast:?}");
        for steer in [1.0, -1.0] {
            for _ in 0..90 {
                let pose = go(&mut physics, 1.0, steer, 1);
                assert!(pose.up_y > 0.95, "steer {steer}: it stays on its tracks: {pose:?}");
            }
            assert!(bent(&physics) * steer > 0.05 && bent(&physics).abs() < 0.45, "it bends less at speed: {}", bent(&physics));
        }
    }

    #[test]
    fn a_bv206_climbs_a_step_with_one_car_after_the_other() {
        let mut physics = standing(&crate::vehicle::tests::world_with_step(0.5));
        let mut nodded = 0.0f32;
        for _ in 0..60 * 9 {
            let pose = go(&mut physics, 0.6, 0.0, 1);
            nodded = nodded.max(pose.world_dir([0.0, 0.0, -1.0])[1].asin());
            if pose.position[2] < -30.0 {
                break;
            }
        }
        let pose = physics.car_pose(1).unwrap();
        assert!(nodded > 0.05 && pose.up_y > 0.98, "its nose went up and it is level again: {nodded}, {pose:?}");
        assert!(pose.position[1] > 1.6 && pose.world_point(BV206_REAR_AT)[1] > 1.6, "both cars are up: {pose:?}");
    }

    /// Bent, the rear car is touched, shot and stood on where it is, and told of with the vehicle straight.
    #[test]
    fn a_bent_bv206_is_met_where_it_stands_and_told_of_straight() {
        let mut physics = standing(&flat());
        go(&mut physics, 0.0, 1.0, 120);
        let pose = physics.car_pose(1).unwrap();
        // Half way up the left side of the ward.
        let side = [-BV206_HALF_EXTENTS[0], 0.2, BV206_REAR_AT[2]];
        let at = pose.world_point(side);
        assert!(vec3::distance(pose.local_point(at), side) < 1e-3, "there and back: {:?}", pose.local_point(at));
        let aside = pose.local_dir(vec3::sub(at, pose.position))[0] - side[0];
        assert!(aside > 0.8, "bent to the right, the ward is on the inside of the bend: {aside}");
        let outside = pose.world_point([-6.0, 0.2, BV206_REAR_AT[2]]);
        let dir = vec3::sub(at, outside).map(|c| c / vec3::distance(at, outside));
        let strike = physics.armor_strike(outside, dir, 20.0, 1).expect("a round meets the ward");
        assert!(vec3::distance(strike.point, side) < 0.02 && strike.normal[0] < -0.99, "on its left side: {strike:?}");
        assert_eq!(physics.cast_ray_hit(outside, dir, 20.0, 0).and_then(|(_, hit)| hit), Some(1));
        assert_eq!(physics.cast_ray(outside, dir, 20.0, 1), None, "its own guns' rays pass both cars");
        // Someone on the ward's roof is carried round with it.
        let roof = [0.0, BV206_HALF_EXTENTS[1], BV206_REAR_AT[2]];
        let on = pose.world_point(roof);
        let moved = go(&mut physics, 0.5, -1.0, 60);
        assert!(vec3::distance(pose.carry(&moved, on), moved.world_point(roof)) < 0.01);
    }

    #[test]
    fn a_bv206_floats_level_and_steers_there_by_bending() {
        let mut physics = Physics::new(&water::tests::pond()).unwrap();
        physics.calm_waters();
        physics.add_car(1, KIND_BV206, [0.0, 0.9, -28.0], 0.0);
        let still = go(&mut physics, 0.0, 0.0, 240);
        let [front, rear] = [still.position, still.world_point(BV206_REAR_AT)].map(|at| at[1]);
        assert!((front - rear).abs() < 0.15 && (front - (BV206_HALF_EXTENTS[1] - BV206_DRAFT)).abs() < 0.15, "both cars float at their draft: {front}, {rear}");
        let swum = go(&mut physics, 1.0, 1.0, 60 * 5);
        assert!(swum.forward_speed > 1.0 && swum.forward_speed < BV206_SWIM_SPEED + 0.5, "paddling on: {swum:?}");
        assert!(swum.yaw() < -0.6 && swum.up_y > 0.95, "and round to the right: {swum:?}");
    }

    #[test]
    fn a_bv206_goes_with_both_its_cars() {
        let mut physics = standing(&flat());
        physics.set_obstacle(2, KIND_BV206, [20.0, 1.3, 0.0], quat::NO_TURN, [0.0; 3], true);
        physics.bend_car(2, quat::about_y(0.5), [0.0; 3]);
        assert_eq!(physics.bodies.len(), 4);
        go(&mut physics, 1.0, 1.0, 120);
        physics.reset_car(1, [0.0, 1.3, 0.0], 0.0);
        assert!(bent(&physics).abs() < 1e-4, "put back, it stands straight");
        physics.remove_car(1);
        physics.remove_obstacle(2);
        assert_eq!(physics.bodies.len(), 0);
    }
}
