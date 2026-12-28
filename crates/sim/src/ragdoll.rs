//! Ragdolls: soldiers knocked down by a blast (SOLDIER.md#knockdown), drawn as jointed bodies tumbling over the
//! scenery. Only the client has them, and only for show: where a soldier is stays the server's
//! (`Character`), and each ragdoll is pulled towards it horizontally so the two agree.
//!
//! They live in a small Rapier world of their own, stepped once a frame at a steady `TICK_DT`, apart
//! from the client's `Physics`, which car prediction steps whenever it replays. The static colliders
//! near each ragdoll (ground, buildings, trees, placed cubes, vehicles) are copied in from that world
//! as they are needed: their shapes are shared, so a copy is cheap. Vehicles are left out: they move,
//! and a copy refreshed now and then would be a car that is not there, or one a ragdoll thrown by it
//! starts inside.

use crate::Physics;
use rapier3d::prelude::*;
use shared::consts::{GRAVITY, TICK_DT};
use shared::protocol::{LIMB_ARM_L, LIMB_ARM_R, LIMB_LEG_L, LIMB_LEG_R};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::f32::consts::{PI, TAU};

/// The parts of a ragdoll, in this order: pelvis, torso, head, left upper arm and forearm, right
/// upper arm and forearm, left thigh and shin, right thigh and shin.
pub const PARTS: usize = 11;
/// Floats per part in a pose (`Ragdolls::pose`): position, then rotation as a quaternion (x, y, z, w).
pub const POSE_FLOATS: usize = 7;
/// Floats per part when spawning (`Ragdolls::spawn`): the segment it covers, from one joint to the next.
pub const SEGMENT_FLOATS: usize = 6;

const PELVIS: usize = 0;
const TORSO: usize = 1;
const UPPER_ARM_L: usize = 3;
const UPPER_ARM_R: usize = 5;
const THIGH_L: usize = 7;
/// Which part each hangs from.
const PARENT: [usize; PARTS] = [0, 0, 1, 1, 3, 1, 5, 0, 7, 0, 9];
/// Each part's thickness, metres.
const RADIUS: [f32; PARTS] = [0.12, 0.14, 0.11, 0.055, 0.05, 0.055, 0.05, 0.075, 0.06, 0.075, 0.06];
/// How far from its own line a part's mass lies as it turns, metres: a trunk is wider than its capsule, and a limb as
/// thin as its own spins up at a touch and shakes the body it hangs from.
const GYRATION: [f32; PARTS] = [0.15, 0.15, 0.15, 0.12, 0.12, 0.12, 0.12, 0.12, 0.12, 0.12, 0.12];
/// Each part's mass, kg: about 75 in all.
const MASS: [f32; PARTS] = [12.0, 22.0, 5.0, 2.5, 1.8, 2.5, 1.8, 9.0, 4.5, 9.0, 4.5];
/// The limb (`LIMB_*`) whose loss takes each part away, 0 for those that stay. A limb comes off at
/// the elbow or the knee: the forearm or the shin goes, and the upper arm or the thigh stays on as
/// its stump.
const LIMB: [u8; PARTS] = [0, 0, 0, 0, LIMB_ARM_L, 0, LIMB_ARM_R, 0, LIMB_LEG_L, 0, LIMB_LEG_R];

/// How each part is joined to its parent, angles in radians.
#[derive(Clone, Copy)]
enum Joint {
    /// The pelvis, which hangs from nothing.
    Root,
    /// Bends any way up to so far from straight: a waist, a neck.
    Spine(f32),
    /// Swings up to `cone` from the middle of its range, `middle` (out from the body, up and forward): a shoulder, a hip.
    Socket { middle: [f32; 3], cone: f32 },
    /// Bends only the way it is bent already, up to so far: an elbow (`way` 1), or a knee, which bends the other way (-1).
    Hinge { way: f32, most: f32 },
}

/// A hip: a thigh lifts to over a right angle ahead, 20° back, and out more than in.
const HIP: Joint = Joint::Socket { middle: [0.15, -0.72, 0.68], cone: 1.1 };
/// A shoulder: an arm reaches down to the side and up past the head, but not behind the back.
const SHOULDER: Joint = Joint::Socket { middle: [0.65, -0.3, 0.7], cone: 1.5 };
const ELBOW: Joint = Joint::Hinge { way: 1.0, most: 2.5 };
const KNEE: Joint = Joint::Hinge { way: -1.0, most: 2.5 };

const JOINT: [Joint; PARTS] = [Joint::Root, Joint::Spine(0.5), Joint::Spine(0.7), SHOULDER, ELBOW, SHOULDER, ELBOW, HIP, KNEE, HIP, KNEE];
/// How stiffly the joints hold, Hz and a share of critical damping: Rapier's own, all but rigid, throws light limbs about.
const HOLD: [f32; 2] = [60.0, 5.0];
/// Limp muscle: how hard an elbow or a knee resists turning, 1/s, so that it settles rather than flails.
const LIMP: f32 = 3.0;
/// What brings a twisted waist, neck, shoulder or hip back, 1/s² and 1/s. It is a spring and no limit: Rapier's limit
/// on twist turns over when a limb has swung far, and the body never lies still.
const UNTWIST: [f32; 2] = [30.0, 5.0];
/// A limb bent by less than this, the sine of the angle, is straight: it says nothing of which way it bends.
const STRAIGHT: f32 = 0.15;

/// Ragdoll parts never touch each other, of the same ragdoll or another: only the scenery.
const PART_GROUP: Group = Group::GROUP_4;
/// A body is pulled towards where the server has the soldier at this stiffness (1/s²), and towards going as fast as
/// they do at this damping (1/s), no harder than `TETHER_MOST` (m/s²), horizontally only: the ground decides the height.
const TETHER_STIFFNESS: f32 = 40.0;
const TETHER_DAMPING: f32 = 10.0;
const TETHER_MOST: f32 = 40.0;
/// Scenery within this many metres of a ragdoll's pelvis is copied in, and refreshed this often, seconds.
const SCENERY_REACH: f32 = 15.0;
const SCENERY_EVERY: f32 = 0.5;
/// A body none of whose parts has strayed further than this from where it was, metres, for this long,
/// seconds, has come to rest.
const REST_DRIFT: f32 = 0.04;
const REST_AFTER: f32 = 0.5;
/// A body at rest is left out of the step until something is done to it, or until the server has the soldier
/// further than this from where they were when it came to rest, metres.
const ROUSED_PAST: f32 = 0.2;
/// Now and then the solver does not settle a limb bent to its limit, and flings it off at metres a second out of a pose
/// it lay still in. Nothing here speeds a body's fastest part up by more than `JOLT` in a step, m/s, or one that all but
/// lies by more than `STIR` and its own speed: a step that does is taken only as far as leaves that part as fast as it
/// was, or as `SETTLES_AT`.
const JOLT: f32 = 2.5;
const STIR: f32 = 0.5;
const SETTLES_AT: f32 = 0.2;
/// The most substeps one call to `step` runs, so a long stall does not run away.
const MAX_SUBSTEPS: u32 = 4;

/// A turn whose y is along `up`, a unit vector, and whose x is as near `right` as that allows.
fn basis(right: Vector, up: Vector) -> Rotation {
    let x = (right - up * right.dot(up)).normalize_or(up.any_orthonormal_vector());
    Rotation::from_mat3(&rapier3d::glamx::Mat3::from_cols(x, up, x.cross(up)))
}

/// How far a part joined as `joint` is bent, radians, its own turn `own` and the one it is measured from `on`: the
/// angle a hinge is open, signed, or how far the part's line is from the middle of its range.
fn bend_of(joint: Joint, on: Rotation, own: Rotation) -> f32 {
    if let Joint::Hinge { .. } = joint {
        let turn = on.inverse() * own;
        let angle = 2.0 * turn.x.atan2(turn.w);
        return (angle + PI).rem_euclid(TAU) - PI;
    }
    (on * Vector::Y).dot(own * Vector::Y).clamp(-1.0, 1.0).acos()
}

/// How a body to be jointed is built: the line each part runs along, and the turns of its pelvis and its torso, x to
/// the body's right and y up.
struct Frames<'a> {
    directions: &'a [Vector; PARTS],
    pelvis: Rotation,
    torso: Rotation,
}

impl<'a> Frames<'a> {
    /// `shoulders` runs from the left one to the right, and `side` is the soldier's right.
    fn of(directions: &'a [Vector; PARTS], shoulders: Vector, side: Vector) -> Self {
        let up = directions[TORSO];
        // The pelvis's own line runs from the left hip to the right: its up is the torso's, square to that.
        let hips = directions[PELVIS];
        let over = (up - hips * up.dot(hips)).normalize_or(hips.any_orthonormal_vector());
        Self { directions, pelvis: basis(hips, over), torso: basis(shoulders.normalize_or(side), up) }
    }

    /// The turn of whichever of the pelvis and the torso `part` hangs from.
    fn trunk(&self, part: usize) -> Rotation {
        if part >= THIGH_L { self.pelvis } else { self.torso }
    }

    /// How part `part` hangs on its parent: the turn its bend is measured from, and its own, x across it and y along it.
    fn joint(&self, part: usize) -> (Rotation, Rotation) {
        let along = self.directions[part];
        let trunk = self.trunk(part);
        let right = trunk * Vector::X;
        // From lying along `from`, the shortest way round: it starts untwisted.
        let turned = |on: Rotation, from: Vector| (on, Rotation::from_rotation_arc(from, along) * on);
        match JOINT[part] {
            Joint::Root => (trunk, trunk),
            Joint::Spine(_) if part == TORSO => (self.pelvis, self.torso),
            Joint::Spine(_) => turned(self.torso, self.directions[TORSO]),
            Joint::Socket { middle: [out, up, forward], .. } => {
                let out = if part == UPPER_ARM_L || part == THIGH_L { -out } else { out };
                // The trunk's z is behind it.
                let middle = (trunk * Vector::new(out, up, -forward)).normalize_or(-Vector::Y);
                turned(basis(right, middle), middle)
            }
            Joint::Hinge { way, .. } => {
                let above = self.directions[PARENT[part]];
                let bend = above.cross(along) * way;
                // A straight limb bends as one hanging at the side does: about the body's right.
                let axis = if bend.length() > STRAIGHT { bend } else { Rotation::from_rotation_arc(trunk * -Vector::Y, above) * right };
                (basis(axis, above), basis(axis, along))
            }
        }
    }
}

struct Doll {
    parts: [Option<RigidBodyHandle>; PARTS],
    /// Where the server has the soldier, and how fast they go there along the ground (`[x, z]`, m/s): the
    /// body is pulled along until its pelvis is there.
    target: Option<([f32; 3], [f32; 2])>,
    /// Where each part was when it last moved more than `REST_DRIFT`, and how long it has stayed
    /// within that of there since, seconds: a body that only shivers in place has come to rest.
    rest: [Vector; PARTS],
    still: f32,
    /// Left out of the step since it came to rest, as someone unconscious lies for half a minute.
    idle: bool,
}

impl Doll {
    /// Whether every part of it has lain still for `REST_AFTER`.
    fn rests(&self) -> bool {
        self.still >= REST_AFTER
    }

    /// Something happens to it: it is stepped again, and has to come to rest anew.
    fn rouse(&mut self) {
        self.still = 0.0;
    }
}

pub struct Ragdolls {
    bodies: RigidBodySet,
    colliders: ColliderSet,
    joints: ImpulseJointSet,
    multibody: MultibodyJointSet,
    soft: SoftBodySet,
    islands: IslandManager,
    broad_phase: DefaultBroadPhase,
    narrow_phase: NarrowPhase,
    pipeline: PhysicsPipeline,
    ccd: CCDSolver,
    parameters: IntegrationParameters,
    dolls: BTreeMap<u32, Doll>,
    /// The copy of each static collider of the main world brought in, by its handle there.
    scenery: HashMap<ColliderHandle, ColliderHandle>,
    /// Time not yet stepped, seconds.
    owed: f32,
    /// Seconds since the scenery was last brought up to date.
    since_scenery: f32,
}

impl Default for Ragdolls {
    fn default() -> Self {
        Self::new()
    }
}

impl Ragdolls {
    pub fn new() -> Self {
        Self {
            bodies: RigidBodySet::new(),
            colliders: ColliderSet::new(),
            joints: ImpulseJointSet::new(),
            multibody: MultibodyJointSet::new(),
            soft: SoftBodySet::new(),
            islands: IslandManager::new(),
            broad_phase: DefaultBroadPhase::new(),
            narrow_phase: NarrowPhase::new(),
            pipeline: PhysicsPipeline::new(),
            ccd: CCDSolver::new(),
            parameters: IntegrationParameters { dt: TICK_DT, ..Default::default() },
            dolls: BTreeMap::new(),
            scenery: HashMap::new(),
            owed: 0.0,
            since_scenery: 0.0,
        }
    }

    /// How many ragdolls there are.
    pub fn len(&self) -> usize {
        self.dolls.len()
    }

    pub fn is_empty(&self) -> bool {
        self.dolls.is_empty()
    }

    /// Whether ragdoll `key` exists.
    pub fn has(&self, key: u32) -> bool {
        self.dolls.contains_key(&key)
    }

    /// Makes ragdoll `key` (replacing any it had) from `segments`: for each part, the world points it
    /// runs between (`SEGMENT_FLOATS` each), as the soldier stood when it was thrown. `side` is the
    /// soldier's right. The body sets off as one at `velocity` (m/s), turning at `spin` (rad/s, about
    /// world axes) about its middle. What the limbs in `lost` (`LIMB_*`) took, their forearms and shins, is left out.
    #[allow(clippy::too_many_arguments)]
    pub fn spawn(&mut self, physics: &Physics, key: u32, segments: &[f32], side: [f32; 3], velocity: [f32; 3], spin: [f32; 3], lost: u8) -> bool {
        if segments.len() < PARTS * SEGMENT_FLOATS {
            return false;
        }
        self.remove(key);
        let side = Vector::from(side).normalize_or(Vector::X);
        let segment = |part: usize| {
            let s = &segments[part * SEGMENT_FLOATS..(part + 1) * SEGMENT_FLOATS];
            (Vector::new(s[0], s[1], s[2]), Vector::new(s[3], s[4], s[5]))
        };
        let mut parts = [None; PARTS];
        let mut poses = [Pose::IDENTITY; PARTS];
        let mut directions = [Vector::Y; PARTS];
        for part in 0..PARTS {
            let (a, b) = segment(part);
            directions[part] = (b - a).normalize_or(Vector::Y);
            poses[part] = Pose::from_parts((a + b) * 0.5, Rotation::from_rotation_arc(Vector::Y, directions[part]));
        }
        let there = |part: &usize| LIMB[*part] & lost == 0;
        let mass: f32 = (0..PARTS).filter(there).map(|part| MASS[part]).sum();
        let middle = (0..PARTS).filter(there).map(|part| poses[part].translation * MASS[part]).sum::<Vector>() / mass;
        let (velocity, spin) = (Vector::from(velocity), Vector::from(spin));
        for part in (0..PARTS).filter(there) {
            let (a, b) = segment(part);
            let length = (b - a).length().max(0.05);
            let pose = poses[part];
            // What it takes to turn it about its own line, and end over end, kg m².
            let about = MASS[part] * GYRATION[part] * GYRATION[part];
            let across = about + MASS[part] * length * length / 12.0;
            let body = RigidBodyBuilder::dynamic()
                .pose(pose)
                .linvel(velocity + spin.cross(pose.translation - middle))
                .angvel(spin)
                .linear_damping(0.05)
                .angular_damping(0.8)
                .ccd_enabled(true)
                .build();
            let handle = self.bodies.insert(body);
            let half = (length * 0.5 - RADIUS[part]).max(0.01);
            let collider = ColliderBuilder::capsule_y(half, RADIUS[part])
                .mass_properties(MassProperties::new(Vector::ZERO, MASS[part], Vector::new(across, about, across)))
                .friction(0.9)
                .restitution(0.05)
                .collision_groups(InteractionGroups::new(PART_GROUP, Group::ALL.difference(PART_GROUP), InteractionTestMode::And))
                .build();
            self.colliders.insert_with_parent(collider, handle, &mut self.bodies);
            parts[part] = Some(handle);
        }
        if parts[PELVIS].is_none() {
            for handle in parts.into_iter().flatten() {
                self.bodies.remove(handle, &mut self.islands, &mut self.colliders, &mut self.joints, &mut self.multibody, &mut self.soft, true);
            }
            return false;
        }
        let frames = Frames::of(&directions, segment(UPPER_ARM_R).0 - segment(UPPER_ARM_L).0, side);
        for part in 1..PARTS {
            let parent = PARENT[part];
            let (Some(child), Some(above)) = (parts[part], parts[parent]) else { continue };
            let (anchor, _) = segment(part);
            let (on, own) = frames.joint(part);
            // Each frame as its body sees it.
            let frame = |pose: Pose, rotation: Rotation| Pose::from_parts(pose.inverse_transform_point(anchor), pose.rotation.inverse() * rotation);
            // One past its range already is let start there, not wrenched back.
            let bent = bend_of(JOINT[part], on, own);
            let range = |least: f32, most: f32| [least.min(bent), most.max(bent)];
            let joint = |locked| GenericJointBuilder::new(locked).local_frame1(frame(poses[parent], on)).local_frame2(frame(poses[part], own));
            let joint = match JOINT[part] {
                Joint::Root => continue,
                Joint::Hinge { way, most } => joint(JointAxesMask::LOCKED_REVOLUTE_AXES)
                    .limits(JointAxis::AngX, if way > 0.0 { range(0.0, most) } else { range(-most, 0.0) })
                    .motor_velocity(JointAxis::AngX, 0.0, LIMP),
                // The two swings are one: the angle between the part and the middle of its range.
                Joint::Spine(cone) | Joint::Socket { cone, .. } => joint(JointAxesMask::LOCKED_SPHERICAL_AXES)
                    .coupled_axes(JointAxesMask::ANG_X | JointAxesMask::ANG_Z)
                    .limits(JointAxis::AngX, range(0.0, cone))
                    .motor_position(JointAxis::AngY, 0.0, UNTWIST[0], UNTWIST[1]),
            };
            let joint = joint.softness(SpringCoefficients::new(HOLD[0], HOLD[1])).contacts_enabled(false);
            self.joints.insert(above, child, joint.build(), true);
        }
        self.dolls.insert(key, Doll { parts, target: None, rest: poses.map(|pose| pose.translation), still: 0.0, idle: false });
        self.bring_scenery(physics);
        true
    }

    /// Where the server has ragdoll `key`'s soldier now, and how fast they go along the ground (`[x, z]`,
    /// m/s): the body is pulled along until its pelvis is there.
    pub fn set_target(&mut self, key: u32, target: [f32; 3], velocity: [f32; 2]) {
        let Some(doll) = self.dolls.get_mut(&key) else { return };
        // At rest it keeps the place it came to rest by, so a slow drift adds up and rouses it.
        if doll.rests() {
            let moved = doll.target.is_none_or(|(was, _)| (Vector::from(target) - Vector::from(was)).length() > ROUSED_PAST);
            if !moved && velocity == [0.0; 2] {
                return;
            }
            doll.rouse();
        }
        doll.target = Some((target, velocity));
    }

    /// Lets ragdoll `key` go: a dead body flies where it was thrown, tethered to nothing.
    pub fn clear_target(&mut self, key: u32) {
        if let Some(doll) = self.dolls.get_mut(&key) {
            doll.target = None;
        }
    }

    /// Adds `velocity` (m/s) to every part of ragdoll `key`, or only to `part` (the head, for a round
    /// through it): a blow that lands after the ragdoll was made.
    pub fn push(&mut self, key: u32, velocity: [f32; 3], part: Option<usize>) {
        let Some(doll) = self.dolls.get_mut(&key) else { return };
        doll.rouse();
        for (i, handle) in doll.parts.iter().enumerate() {
            let Some(body) = handle.filter(|_| part.is_none_or(|part| part == i)).and_then(|handle| self.bodies.get_mut(handle)) else { continue };
            let moving = body.linvel();
            body.set_linvel(moving + Vector::from(velocity), true);
        }
    }

    /// Takes the limbs in `limbs` (`LIMB_*`) off ragdoll `key`: their parts and joints go, and the rest
    /// carries on without them.
    pub fn sever(&mut self, key: u32, limbs: u8) {
        let Some(doll) = self.dolls.get_mut(&key) else { return };
        doll.rouse();
        for (part, limb) in doll.parts.iter_mut().zip(LIMB) {
            if limb & limbs == 0 {
                continue;
            }
            if let Some(handle) = part.take() {
                self.bodies.remove(handle, &mut self.islands, &mut self.colliders, &mut self.joints, &mut self.multibody, &mut self.soft, true);
            }
        }
    }

    /// Whether ragdoll `key` has come to rest: no part of it has strayed from where it lies for a while
    /// (`REST_AFTER`), shiver as it may. A body that lies still, to be frozen as it is.
    pub fn asleep(&self, key: u32) -> bool {
        self.dolls.get(&key).is_some_and(Doll::rests)
    }

    /// Counts how long each ragdoll's parts have stayed where they lie.
    fn watch_rest(&mut self) {
        for doll in self.dolls.values_mut().filter(|doll| !doll.idle) {
            let mut moved = false;
            for (part, handle) in doll.parts.iter().enumerate() {
                let Some(body) = handle.and_then(|handle| self.bodies.get(handle)) else { continue };
                if (body.translation() - doll.rest[part]).length() > REST_DRIFT {
                    moved = true;
                    doll.rest[part] = body.translation();
                }
            }
            doll.still = if moved { 0.0 } else { doll.still + TICK_DT };
        }
    }

    /// Takes ragdoll `key` away.
    pub fn remove(&mut self, key: u32) {
        let Some(doll) = self.dolls.remove(&key) else { return };
        for handle in doll.parts.into_iter().flatten() {
            self.bodies.remove(handle, &mut self.islands, &mut self.colliders, &mut self.joints, &mut self.multibody, &mut self.soft, true);
        }
    }

    /// Writes ragdoll `key`'s parts into `out`, `POSE_FLOATS` each in `PARTS` order (a part left out,
    /// a lost limb, gets its parent's). Whether it exists.
    pub fn pose(&self, key: u32, out: &mut [f32]) -> bool {
        let Some(doll) = self.dolls.get(&key) else { return false };
        if out.len() < PARTS * POSE_FLOATS {
            return false;
        }
        for part in 0..PARTS {
            let mut from = part;
            while doll.parts[from].is_none() && from != PELVIS {
                from = PARENT[from];
            }
            let Some(body) = doll.parts[from].and_then(|handle| self.bodies.get(handle)) else { continue };
            let pose = body.position();
            let t = pose.translation;
            let r = pose.rotation;
            out[part * POSE_FLOATS..(part + 1) * POSE_FLOATS].copy_from_slice(&[t.x, t.y, t.z, r.x, r.y, r.z, r.w]);
        }
        true
    }

    /// Runs the ragdolls on by `dt` seconds, in steady `TICK_DT` steps, among the scenery of `physics`.
    pub fn step(&mut self, physics: &Physics, dt: f32) {
        if self.dolls.values().all(Doll::rests) {
            self.owed = 0.0;
            return;
        }
        self.since_scenery += dt;
        if self.since_scenery >= SCENERY_EVERY {
            self.bring_scenery(physics);
        }
        self.owed = (self.owed + dt).min(TICK_DT * MAX_SUBSTEPS as f32);
        while self.owed >= TICK_DT {
            self.owed -= TICK_DT;
            self.leave_out_resting();
            self.tether();
            let before = self.moving();
            self.pipeline.step(
                Vector::new(0.0, -GRAVITY, 0.0),
                &self.parameters,
                &mut self.islands,
                &mut self.broad_phase,
                &mut self.narrow_phase,
                &mut self.bodies,
                &mut self.colliders,
                &mut self.joints,
                &mut self.multibody,
                &mut self.soft,
                &mut self.ccd,
                &(),
                &(),
            );
            self.undo_jolts(&before);
            self.watch_rest();
        }
    }

    /// Takes the bodies that have come to rest out of the step, and puts the roused back in.
    fn leave_out_resting(&mut self) {
        for doll in self.dolls.values_mut().filter(|doll| doll.idle != doll.rests()) {
            doll.idle = !doll.idle;
            for &handle in doll.parts.iter().flatten() {
                if let Some(body) = self.bodies.get_mut(handle) {
                    body.set_enabled(!doll.idle);
                }
            }
        }
    }

    /// Where every part of every ragdoll is and how fast it goes, m/s, a ragdoll after the other.
    fn moving(&self) -> Vec<Option<(Pose, f32)>> {
        let parts = self.dolls.values().flat_map(|doll| doll.parts);
        parts.map(|part| self.bodies.get(part?).map(|body| (*body.position(), body.linvel().length()))).collect()
    }

    /// Takes the last step again, slower, for each ragdoll it flung off (`JOLT`) from where it was `before`.
    fn undo_jolts(&mut self, before: &[Option<(Pose, f32)>]) {
        for (doll, before) in self.dolls.values().zip(before.chunks(PARTS)) {
            let was = before.iter().flatten().map(|(_, speed)| *speed).fold(0.0, f32::max);
            let is = doll.parts.iter().flatten().filter_map(|part| self.bodies.get(*part)).map(|body| body.linvel().length()).fold(0.0, f32::max);
            if is <= was + JOLT.min(STIR + was) {
                continue;
            }
            let share = was.max(SETTLES_AT) / is;
            for (part, before) in doll.parts.iter().zip(before) {
                let (Some(body), Some((pose, _))) = (part.and_then(|part| self.bodies.get_mut(part)), before) else { continue };
                let (velocity, spin) = (body.linvel() * share, body.angvel() * share);
                body.set_position(Pose::from_parts(pose.translation + velocity * TICK_DT, Rotation::from_scaled_axis(spin * TICK_DT) * pose.rotation), true);
                body.set_linvel(velocity, true);
                body.set_angvel(spin, true);
            }
        }
    }

    /// Pulls each body towards its soldier, horizontally: a damped spring on where its pelvis is and how the whole of
    /// it moves, pulling every part alike so that it is carried along and not folded about its hips. One let go of is
    /// pulled no more.
    fn tether(&mut self) {
        for doll in self.dolls.values().filter(|doll| !doll.idle) {
            let mut pull = Vector::ZERO;
            if let (Some((target, [vx, vz])), Some(pelvis)) = (doll.target, doll.parts[PELVIS].and_then(|handle| self.bodies.get(handle))) {
                let bodies = || doll.parts.iter().flatten().filter_map(|&handle| self.bodies.get(handle));
                let mass: f32 = bodies().map(|body| body.mass()).sum();
                let velocity = bodies().map(|body| body.linvel() * body.mass()).sum::<Vector>() / mass.max(1.0);
                pull = (Vector::from(target) - pelvis.translation()) * TETHER_STIFFNESS + (Vector::new(vx, 0.0, vz) - velocity) * TETHER_DAMPING;
                pull.y = 0.0;
                pull = pull.clamp_length_max(TETHER_MOST);
            }
            for &handle in doll.parts.iter().flatten() {
                let Some(body) = self.bodies.get_mut(handle) else { continue };
                // A force stays on a body until it is taken off.
                body.reset_forces(false);
                if pull != Vector::ZERO {
                    let mass = body.mass();
                    body.add_force(pull * mass, true);
                }
            }
        }
    }

    /// Copies in the static colliders of `physics` near any ragdoll, moves the ones that have moved
    /// (vehicles), and drops the ones no ragdoll is near any more or that are gone.
    fn bring_scenery(&mut self, physics: &Physics) {
        self.since_scenery = 0.0;
        let mut near = HashSet::new();
        let centres: Vec<Vector> = self.dolls.values().filter_map(|doll| doll.parts[PELVIS]).filter_map(|handle| self.bodies.get(handle)).map(|body| body.translation()).collect();
        for centre in centres {
            let reach = Vector::splat(SCENERY_REACH);
            for (handle, shape, pose, groups) in physics.scenery_near(centre - reach, centre + reach) {
                near.insert(handle);
                match self.scenery.get(&handle).and_then(|copy| self.colliders.get_mut(*copy)) {
                    Some(copy) => {
                        if *copy.position() != pose {
                            copy.set_position(pose);
                        }
                    }
                    None => {
                        let copy = ColliderBuilder::new(shape).position(pose).collision_groups(groups).friction(0.9).build();
                        let copy = self.colliders.insert(copy);
                        self.scenery.insert(handle, copy);
                    }
                }
            }
        }
        let gone: Vec<ColliderHandle> = self.scenery.keys().filter(|handle| !near.contains(handle)).copied().collect();
        for handle in gone {
            if let Some(copy) = self.scenery.remove(&handle) {
                self.colliders.remove(copy, &mut self.islands, &mut self.bodies, &mut self.soft, true);
            }
        }
    }
}

impl Physics {
    /// The static scenery (ground, buildings, trees, placed cubes: everything not on a body, so no
    /// vehicle) whose bounds reach into the box from `min` to `max`: each collider's handle, shape,
    /// where it is and its collision groups.
    pub(crate) fn scenery_near(&self, min: Vector, max: Vector) -> Vec<(ColliderHandle, SharedShape, Pose, InteractionGroups)> {
        let queries = self.broad_phase.as_query_pipeline(self.narrow_phase.query_dispatcher(), &self.bodies, &self.colliders, QueryFilter::default());
        queries
            .intersect_aabb_conservative(Aabb::new(min, max))
            .filter(|(_, collider)| collider.parent().is_none())
            .map(|(handle, collider)| (handle, collider.shared_shape().clone(), *collider.position(), collider.collision_groups()))
            .collect()
    }
}

#[cfg(test)]
mod tests;
