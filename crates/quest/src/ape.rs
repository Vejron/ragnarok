//! Apes on the headset (docs/APE.md): the ape's own model and rig, its body posed by its clips
//! (`idle` on the ground, `hang` held up by a hand, `air` off everything, `sit` in a seat) and each arm bent from its
//! shoulder to where the hand is, which the server tells of everyone (`reach`) and the controllers
//! say of the player. The player's own ape is its two arms alone, hung from under the eyes.

use shared::consts::{APE_CENTRE, APE_EASE, APE_ELBOW, APE_LAID, APE_STOOD, REACH_LEFT, REACH_RIGHT, STAND_CENTRE};
use shared::vehicles::titan::bend;
use std::collections::HashMap;
use std::f32::consts::PI;
use vkengine::engine::FigureId;
use vkengine::maths::rotate;
use vkengine::rig::{Affine, Mix, Rig, apply, mul};

/// How far the middle of an ape's head is from its joint, along the head, metres: what is put on
/// a seat's head point.
const HEAD_MIDDLE: f32 = 0.1;
/// How far the head's ragdoll part runs along the head's joint, metres: to the top of its crest.
pub const HEAD_LENGTH: f32 = 0.3;

/// Where the middle of the player's own shoulders is from their eyes, metres down and back.
const NECK: [f32; 2] = [0.2, 0.1];
/// How far a closed hand's fingers and its thumb fold in to the palm, radians.
const CURL: [f32; 2] = [1.6, 0.5];

/// One of the player's own hands: the middle of its palm from between the eyes along the world's
/// axes, metres, the controller's grip axes x, y and z along the world's, and how far it is closed,
/// 0 open to 1 a fist.
#[derive(Clone, Copy, Debug)]
pub struct Hand {
    pub at: [f32; 3],
    pub grip: [[f32; 3]; 3],
    pub closed: f32,
}

/// One arm's joints in the rig.
struct Arm {
    upper: usize,
    fore: usize,
    /// The wrist, the palm's middle, where a controller's grip is, the knuckles and the thumb's root.
    hand: usize,
    palm: usize,
    fingers: usize,
    thumb: usize,
    /// The hand and all that hangs off it, the fingers and the thumb.
    held: Vec<usize>,
    curled: [Vec<usize>; 2],
    /// The upper arm and everything that hangs off it, and the forearm and everything off that.
    whole: Vec<usize>,
    lower: Vec<usize>,
    /// The side of the model it is on: +1 its left, which is +x.
    side: f32,
}

/// What is seen of an ape: the way it faces (radians about +y, 0 faces -z), where its hands are
/// from the middle of its capsule along the world's axes, metres, if it is on them, which of them
/// are on something (`REACH_*`), how far its feet are over the ground, metres, whether it hangs
/// under a canopy, whether it sits in a seat, and whether it is dead.
#[derive(Clone, Copy, Debug)]
pub struct Seen {
    pub yaw: f32,
    pub reach: Option<[[f32; 3]; 2]>,
    pub touching: u8,
    pub height: f32,
    pub hung: bool,
    pub sitting: bool,
    pub dead: bool,
}

/// An ape as it is drawn: where its model's origin, at its feet, is from its place, how the model is
/// turned, and where its right palm and the middle of its head are from its place along the
/// world's axes, metres.
#[derive(Clone, Copy, Debug)]
pub struct Drawn {
    pub offset: [f32; 3],
    pub orientation: [f32; 4],
    /// The offset and turn it would have stood with, had it not been laid down dead: what its
    /// ragdoll is made from (`ragdoll::Dolls`), which lays it down instead.
    pub upright: ([f32; 3], [f32; 4]),
    pub palm: [f32; 3],
    pub head: [f32; 3],
}

/// An ape's body from the frame before: how much of each clip it is in, and the clips' time, seconds.
#[derive(Default)]
struct Body {
    weights: [f32; 4],
    clock: f32,
    frame: u64,
}

/// Every ape: the rig, the model in the engine, and each one's body from the frame before.
pub struct Apes {
    pub rig: Rig,
    pub figure: FigureId,
    /// `idle`, `air`, `hang` and `sit`.
    clips: [usize; 4],
    arms: [Arm; 2],
    head: usize,
    /// How its rig is carried by a ragdoll when it is knocked down or dies (KNOCKDOWN.md): its
    /// skeleton has the soldier's names, so it is the soldier's ragdoll with the ape's head.
    pub carriage: Option<crate::ragdoll::Carriage>,
    bodies: HashMap<u32, Body>,
    mix: Mix,
    frame: u64,
}

/// The matrix that turns by the unit quaternion `q` about the point `about`.
fn turned(q: [f32; 4], about: [f32; 3]) -> Affine {
    let columns = [rotate(q, [1.0, 0.0, 0.0]), rotate(q, [0.0, 1.0, 0.0]), rotate(q, [0.0, 0.0, 1.0])];
    let mut m = [0.0; 12];
    for row in 0..3 {
        for (column, axis) in columns.iter().enumerate() {
            m[row * 4 + column] = axis[row];
        }
        m[row * 4 + 3] = about[row] - (columns[0][row] * about[0] + columns[1][row] * about[1] + columns[2][row] * about[2]);
    }
    m
}

/// The least turn that takes the direction of `from` to that of `to`, a unit quaternion x, y, z, w.
fn arc(from: [f32; 3], to: [f32; 3]) -> [f32; 4] {
    let unit = |v: [f32; 3]| {
        let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-9);
        v.map(|c| c / length)
    };
    let (a, b) = (unit(from), unit(to));
    let w = 1.0 + a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    // Opposite ways: half a turn about anything across them.
    let q = if w < 1e-5 {
        let across = if a[0].abs() < 0.9 { [0.0, -a[2], a[1]] } else { [-a[2], 0.0, a[0]] };
        let across = unit(across);
        [across[0], across[1], across[2], 0.0]
    } else {
        [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0], w]
    };
    let length = q.iter().map(|c| c * c).sum::<f32>().sqrt();
    q.map(|c| c / length)
}

fn origin(m: &Affine) -> [f32; 3] {
    apply(m, [0.0; 3])
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn length(v: [f32; 3]) -> f32 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

/// The turn of a model that faces +z to face `yaw`, where a yaw of 0 looks along -z.
pub fn facing(yaw: f32) -> [f32; 4] {
    let half = (yaw + PI) * 0.5;
    [0.0, half.sin(), 0.0, half.cos()]
}

/// The point `v` of the world's axes in the axes of a model turned by `q`.
fn into_model(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    rotate([-q[0], -q[1], -q[2], q[3]], v)
}

impl Apes {
    /// The apes drawn by `rig` as `figure`. `None` if the rig is not the ape's: a joint or a clip
    /// is not there.
    pub fn new(rig: Rig, figure: FigureId) -> Option<Self> {
        let arm = |side: &str, sign: f32| -> Option<Arm> {
            let named = |name: &str| rig.joint(&format!("{name}_{side}"));
            let (upper, fore, palm) = (named("upper_arm")?, named("forearm")?, named("palm")?);
            let (hand, fingers, thumb) = (named("hand")?, named("fingers")?, named("thumb")?);
            // Parents come before their children, so one pass gathers all that hangs off a joint.
            let under = |top: usize| {
                let mut joints = vec![top];
                for (index, joint) in rig.joints.iter().enumerate() {
                    if joint.parent.is_some_and(|parent| joints.contains(&parent)) {
                        joints.push(index);
                    }
                }
                joints
            };
            Some(Arm { upper, fore, hand, palm, fingers, thumb, held: under(hand), curled: [under(fingers), under(thumb)], whole: under(upper), lower: under(fore), side: sign })
        };
        let clips = [rig.clip("idle")?, rig.clip("air")?, rig.clip("hang")?, rig.clip("sit")?];
        let arms = [arm("L", 1.0)?, arm("R", -1.0)?];
        let head = rig.joint("head")?;
        let carriage = crate::ragdoll::Carriage::of(&rig).map(|carriage| carriage.with_head_length(HEAD_LENGTH));
        Some(Self { rig, figure, clips, arms, head, carriage, bodies: HashMap::new(), mix: Mix::default(), frame: 0 })
    }

    /// Starts a frame: those not posed in the one before are forgotten.
    pub fn begin(&mut self) {
        let frame = self.frame;
        self.bodies.retain(|_, body| body.frame == frame);
        self.frame += 1;
    }

    /// Bends arm `side` of a body whose joints are at `placed` in the model so that its joint `tip`,
    /// the palm or the wrist, is at `target`, as near as the arm reaches.
    fn bent(&self, side: usize, placed: &mut [Affine], target: [f32; 3], tip: usize) {
        let arm = &self.arms[side];
        let shoulder = origin(&placed[arm.upper]);
        let elbow = origin(&placed[arm.fore]);
        let (upper, lower) = (length(sub(elbow, shoulder)), length(sub(origin(&placed[tip]), elbow)));
        let (joint, end) = bend(shoulder, target, upper, lower, [APE_ELBOW[0] * arm.side, APE_ELBOW[1], APE_ELBOW[2]]);
        let turn = turned(arc(sub(elbow, shoulder), sub(joint, shoulder)), shoulder);
        for &index in &arm.whole {
            placed[index] = mul(&turn, &placed[index]);
        }
        let elbow = origin(&placed[arm.fore]);
        let turn = turned(arc(sub(origin(&placed[tip]), elbow), sub(end, elbow)), elbow);
        for &index in &arm.lower {
            placed[index] = mul(&turn, &placed[index]);
        }
    }

    /// Moves ape `id`'s pose on by `dt` seconds to what is `seen` of it and adds its matrices to
    /// `joints`. On its hands its place is the middle of an ape's capsule, and off them (under a
    /// canopy, in water, dead) that of a soldier's. A dead one lies on its side. One that sits is
    /// placed by its head (`Drawn::head`).
    pub fn pose(&mut self, id: u32, seen: &Seen, dt: f32, joints: &mut Vec<Affine>) -> Drawn {
        let body = self.bodies.entry(id).or_default();
        let fresh = body.frame == 0;
        body.frame = self.frame;
        body.clock += dt;
        // Held up by a hand it hangs, near the ground it stands, and else it is in a leap.
        let held_up = seen.hung || seen.touching & (REACH_LEFT | REACH_RIGHT) != 0;
        let clip = if seen.sitting && !seen.dead {
            3
        } else if seen.dead || (seen.height < APE_STOOD && !seen.hung) {
            0
        } else if held_up {
            2
        } else {
            1
        };
        let share = if fresh { 1.0 } else { (APE_EASE * dt).min(1.0) };
        for (index, weight) in body.weights.iter_mut().enumerate() {
            *weight += (f32::from(u8::from(index == clip)) - *weight) * share;
        }
        self.mix.clear();
        for (&clip, &weight) in self.clips.iter().zip(&body.weights) {
            self.mix.add(&self.rig, clip, body.clock % self.rig.clips[clip].duration.max(1e-3), weight);
        }
        let mut placed = self.rig.placed(&self.mix.pose(&self.rig));
        let turn = facing(seen.yaw);
        let stood = if seen.reach.is_some() { APE_CENTRE } else { STAND_CENTRE };
        if let Some(reach) = seen.reach.filter(|_| !seen.dead) {
            for (side, hand) in reach.into_iter().enumerate() {
                let hand = into_model(turn, hand);
                self.bent(side, &mut placed, [hand[0], hand[1] + stood, hand[2]], self.arms[side].palm);
            }
        }
        joints.extend(placed.iter().zip(&self.rig.joints).map(|(placed, joint)| mul(placed, &joint.inverse_bind)));
        // Dead, it is rolled over about the way it faces and laid on the ground.
        let (offset, orientation) = if seen.dead {
            let half = std::f32::consts::FRAC_PI_4;
            ([0.0, APE_LAID - stood, 0.0], shared::quat::times(turn, [0.0, 0.0, half.sin(), half.cos()]))
        } else {
            ([0.0, -stood, 0.0], turn)
        };
        let from_place = |at: [f32; 3]| {
            let at = rotate(orientation, at);
            [at[0] + offset[0], at[1] + offset[1], at[2] + offset[2]]
        };
        // A joint runs along its own +y.
        Drawn { offset, orientation, upright: ([0.0, -stood, 0.0], turn), palm: from_place(origin(&placed[self.arms[1].palm])), head: from_place(apply(&placed[self.head], [0.0, HEAD_MIDDLE, 0.0])) }
    }

    /// Moves ape `id`'s pose on by `dt` seconds as it sits in a seat, and adds its matrices to
    /// `joints`. Says where the middle of its head and its right palm are in the model, which faces
    /// +z, metres from its origin: the head is what goes on the seat's head point.
    pub fn sit(&mut self, id: u32, dt: f32, joints: &mut Vec<Affine>) -> ([f32; 3], [f32; 3]) {
        let seen = Seen { yaw: PI, reach: None, touching: 0, height: 0.0, hung: false, sitting: true, dead: false };
        let drawn = self.pose(id, &seen, dt, joints);
        let model = |at: [f32; 3]| into_model(drawn.orientation, sub(at, drawn.offset));
        (model(drawn.head), model(drawn.palm))
    }

    /// Where joint `index` was when the model was bound, in the model.
    fn bound(&self, index: usize) -> [f32; 3] {
        let bind = &self.rig.joints[index].inverse_bind;
        std::array::from_fn(|k| -(bind[k] * bind[3] + bind[4 + k] * bind[7] + bind[8 + k] * bind[11]))
    }

    /// Adds to `joints` the matrices that draw the player's own arms, with their eyes facing `yaw`
    /// and each hand as `hands` has it: one that is not tracked has no arm. An arm too short to
    /// reach its hand is moved out from the shoulder until it does. Everything but the arms is
    /// drawn down to a point. Says where the model's origin is from between the eyes, and how it
    /// is turned.
    pub fn own(&mut self, yaw: f32, hands: [Option<Hand>; 2], joints: &mut Vec<Affine>) -> ([f32; 3], [f32; 4]) {
        self.mix.clear();
        self.mix.add(&self.rig, self.clips[1], 0.0, 1.0);
        let mut placed = self.rig.placed(&self.mix.pose(&self.rig));
        let shoulders = [0, 1].map(|side| origin(&placed[self.arms[side].upper]));
        let middle: [f32; 3] = std::array::from_fn(|k| (shoulders[0][k] + shoulders[1][k]) * 0.5);
        // Where the model's origin is from the eyes, in the model, which faces +z.
        let from_eyes = [-middle[0], -NECK[0] - middle[1], -NECK[1] - middle[2]];
        let turn = facing(yaw);
        // What draws each joint of the fingers and thumbs, which the clip's pose is not asked.
        let mut skins: Vec<(usize, Affine)> = Vec::new();
        for (side, hand) in hands.iter().enumerate() {
            let Some(hand) = hand else { continue };
            let arm = &self.arms[side];
            // The hand as the controller holds it, in the model: its fingers along the grip's -y,
            // its thumb along -z, and the way out of its palm +x for a left hand and -x for a right.
            let [x, y, z] = hand.grip.map(|axis| into_model(turn, axis));
            let (fingers, out, thumb) = (y.map(|c| -c), x.map(|c| c * arm.side), z.map(|c| -c));
            // Bound, the fingers lie along the model's x away from the body, the palm faces down
            // and the thumb is ahead, +z.
            let held = [fingers.map(|c| c * arm.side), out.map(|c| -c), thumb];
            let palm = sub(into_model(turn, hand.at), from_eyes);
            let offset = sub(self.bound(arm.palm), self.bound(arm.hand));
            let wrist: [f32; 3] = std::array::from_fn(|k| palm[k] - (held[0][k] * offset[0] + held[1][k] * offset[1] + held[2][k] * offset[2]));
            // An arm that cannot reach is moved out along the way to the wrist by what it lacks.
            let shoulder = origin(&placed[arm.upper]);
            let most = length(sub(origin(&placed[arm.fore]), shoulder)) + length(sub(origin(&placed[arm.hand]), origin(&placed[arm.fore]))) - 0.02;
            let far = length(sub(wrist, shoulder));
            if far > most {
                let lack = sub(wrist, shoulder).map(|c| c * (1.0 - most / far));
                for &index in &arm.whole {
                    for k in 0..3 {
                        placed[index][k * 4 + 3] += lack[k];
                    }
                }
            }
            self.bent(side, &mut placed, wrist, arm.hand);
            // The hand is turned about the wrist from how the arm left it to how it is held.
            let now = mul(&placed[arm.hand], &self.rig.joints[arm.hand].inverse_bind);
            let at = origin(&placed[arm.hand]);
            let mut to = [0.0; 12];
            for row in 0..3 {
                for column in 0..3 {
                    // `held` times the transpose of the turn the hand has now.
                    to[row * 4 + column] = (0..3).map(|k| held[k][row] * now[column * 4 + k]).sum();
                }
            }
            for row in 0..3 {
                to[row * 4 + 3] = at[row] - (to[row * 4] * at[0] + to[row * 4 + 1] * at[1] + to[row * 4 + 2] * at[2]);
            }
            for &index in &arm.held {
                placed[index] = mul(&to, &placed[index]);
            }
            // The fingers and the thumb lie as they were bound, whatever the clip has them do, and
            // a closed hand's fold in to the palm from there, about the way the thumb points.
            let flat = mul(&placed[arm.hand], &self.rig.joints[arm.hand].inverse_bind);
            for (curled, (root, most)) in arm.curled.iter().zip([(arm.fingers, CURL[0]), (arm.thumb, CURL[1])]) {
                let half = -arm.side * hand.closed.clamp(0.0, 1.0) * most * 0.5;
                let fold = turned([thumb[0] * half.sin(), thumb[1] * half.sin(), thumb[2] * half.sin(), half.cos()], apply(&flat, self.bound(root)));
                skins.extend(curled.iter().map(|&index| (index, mul(&fold, &flat))));
            }
        }
        let start = joints.len();
        // Whatever is not an arm is drawn down to a point between the shoulders.
        let point = [0.0, 0.0, 0.0, middle[0], 0.0, 0.0, 0.0, middle[1], 0.0, 0.0, 0.0, middle[2]];
        joints.resize(start + self.rig.joints.len(), point);
        for (arm, hand) in self.arms.iter().zip(&hands) {
            if hand.is_some() {
                for &index in &arm.whole {
                    joints[start + index] = mul(&placed[index], &self.rig.joints[index].inverse_bind);
                }
            }
        }
        for (index, skin) in skins {
            joints[start + index] = skin;
        }
        (rotate(turn, from_eyes), turn)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vkengine::models::Model;

    fn apes() -> Apes {
        let path = format!("{}/../../client/public/models/ape.glb", env!("CARGO_MANIFEST_DIR"));
        let bytes = std::fs::read(path).expect("the ape");
        let model = Model::read(&bytes).unwrap();
        Apes::new(model.rig().unwrap(), FigureId::default()).expect("the ape's rig")
    }

    #[test]
    fn an_ape_knocked_down_is_a_ragdoll_of_its_own_rig_thrown_and_lying_on_the_ground() {
        use crate::ragdoll::{Dolls, Fallen, Figure};
        use shared::world::{WORLD_VERSION, WorldFile};
        let physics = sim::Physics::new(&WorldFile { version: WORLD_VERSION, half_extent: 10_000, ..Default::default() }).unwrap();
        let mut apes = apes();
        let carriage = apes.carriage.clone().expect("the ape's rig has every joint a ragdoll needs");
        let seen = Seen { yaw: 0.0, reach: None, touching: 0, height: 0.0, hung: false, sitting: false, dead: false };
        let mut dolls = Dolls::default();
        // Thrown east at 8 m/s, as a blast throws it; the server has it come to rest 3 m east.
        let mut fallen = Fallen { id: 1, dead: false, down: true, lost: 0, at: [0.0, f64::from(STAND_CENTRE), 0.0], thrown: [8.0, 4.0, 0.0] };
        let mut at = [0.0; 3];
        for frame in 0..270 {
            fallen.at[0] = (f64::from(frame) / 30.0).min(3.0);
            dolls.step(&physics, 1.0 / 90.0);
            apes.begin();
            let mut joints = Vec::new();
            let drawn = apes.pose(1, &seen, 1.0 / 90.0, &mut joints);
            let (offset, turn) = drawn.upright;
            let figure = Figure { position: offset.map(f64::from), orientation: turn, palette: &mut joints };
            at = dolls.soldier(&physics, &carriage, fallen, None, figure).expect("a ragdoll has it while it is down");
            assert!(joints.iter().flatten().all(|c| c.is_finite()));
            fallen.thrown = [0.0; 3];
            dolls.sweep();
        }
        assert!((at[0] - 3.0).abs() < 0.6 && at[2].abs() < 0.6, "thrown along to where the server has it: {at:?}");
        assert!(at[1] < 0.5, "lying on the ground: {at:?}");
    }

    /// Where the joint `index` is, from a pose's matrices: each takes the model as it was bound.
    fn at(apes: &Apes, palette: &[Affine], index: usize) -> [f32; 3] {
        let bind = &apes.rig.joints[index].inverse_bind;
        // The joint's own place as it was bound is what its inverse takes to the origin.
        let turn: [[f32; 3]; 3] = std::array::from_fn(|column| std::array::from_fn(|row| bind[row * 4 + column]));
        let bound: [f32; 3] = std::array::from_fn(|k| -(turn[k][0] * bind[3] + turn[k][1] * bind[7] + turn[k][2] * bind[11]));
        apply(&palette[index], bound)
    }

    #[test]
    fn an_apes_palms_are_where_its_hands_are_said_to_be_whichever_way_it_faces() {
        let mut apes = apes();
        for yaw in [0.0, 1.2, -2.5] {
            // The left hand on the ground ahead and the right up over its shoulder, from the middle
            // of a capsule that faces `yaw`.
            let model = [[0.3, -0.55, 0.45], [-0.4, 0.75, 0.1]];
            let turn = facing(yaw);
            let reach = model.map(|hand| rotate(turn, hand));
            let seen = Seen { yaw, reach: Some(reach), touching: REACH_LEFT, height: 0.0, hung: false, sitting: false, dead: false };
            let mut joints = Vec::new();
            let Drawn { offset, orientation, palm: told, .. } = apes.pose(7, &seen, 1.0 / 72.0, &mut joints);
            assert!(length(sub(told, reach[1])) < 0.01, "the right palm it tells of: {told:?}");
            assert_eq!(joints.len(), apes.rig.joints.len());
            for (side, hand) in reach.into_iter().enumerate() {
                let palm = rotate(orientation, at(&apes, &joints, apes.arms[side].palm));
                let from_middle: [f32; 3] = std::array::from_fn(|k| palm[k] + offset[k]);
                assert!(length(sub(from_middle, hand)) < 0.01, "yaw {yaw}, hand {side}: {from_middle:?} for {hand:?}");
            }
        }
    }

    #[test]
    fn an_ape_off_its_hands_stands_on_a_soldiers_feet_and_a_dead_one_lies_on_its_side_on_the_ground() {
        let mut apes = apes();
        let head = apes.rig.joint("head").unwrap();
        // Under a canopy its place is the middle of a soldier's capsule, and nothing tells of its hands.
        let seen = Seen { yaw: 0.0, reach: None, touching: 0, height: 30.0, hung: true, sitting: false, dead: false };
        let mut joints = Vec::new();
        let drawn = apes.pose(3, &seen, 0.0, &mut joints);
        assert_eq!(drawn.offset, [0.0, -STAND_CENTRE, 0.0]);
        let up = rotate(drawn.orientation, at(&apes, &joints, head))[1] + drawn.offset[1];
        assert!(up > 0.0, "its head is over the middle of the capsule: {up}");
        let dead = Seen { height: 0.0, hung: false, dead: true, ..seen };
        let mut joints = Vec::new();
        let drawn = apes.pose(4, &dead, 0.0, &mut joints);
        let head = rotate(drawn.orientation, at(&apes, &joints, head));
        let over_ground = head[1] + drawn.offset[1] + STAND_CENTRE;
        assert!((0.0..0.6).contains(&over_ground), "its head is down by the ground: {over_ground}");
        assert!(head[0].abs() > 0.6, "out to its side: {head:?}");
    }

    #[test]
    fn an_ape_in_a_seat_sits_upright_with_its_knees_ahead_and_says_where_its_head_is() {
        let mut apes = apes();
        let (hips, knee) = (apes.rig.joint("hips").unwrap(), apes.rig.joint("shin_L").unwrap());
        // Facing +x, a quarter turn to the right of -z.
        let seen = Seen { yaw: -PI / 2.0, reach: None, touching: 0, height: 0.0, hung: false, sitting: true, dead: false };
        let mut joints = Vec::new();
        let drawn = apes.pose(5, &seen, 0.0, &mut joints);
        let placed = |index: usize| {
            let at = rotate(drawn.orientation, at(&apes, &joints, index));
            std::array::from_fn::<f32, 3, _>(|k| at[k] + drawn.offset[k])
        };
        let (hips, knee) = (placed(hips), placed(knee));
        let over = drawn.head[1] - hips[1];
        assert!((0.55..0.9).contains(&over), "the head's middle is {over} m over the hips");
        // The head juts forward of the spine and the trunk leans a little.
        assert!((0.0..0.25).contains(&(drawn.head[0] - hips[0])) && (drawn.head[2] - hips[2]).abs() < 0.1, "upright: {:?} over {hips:?}", drawn.head);
        assert!(knee[0] - hips[0] > 0.15, "the knee is ahead of the hips: {knee:?} from {hips:?}");
        assert!((knee[1] - hips[1]).abs() < 0.12, "the thigh lies along the seat: {knee:?} from {hips:?}");
    }

    #[test]
    fn a_hand_further_off_than_the_arm_is_long_is_reached_towards_with_a_straight_arm() {
        let mut apes = apes();
        let seen = Seen { yaw: PI, reach: Some([[0.3, 0.2, 3.0], [-0.3, -0.5, 0.3]]), touching: 0, height: 2.0, hung: false, sitting: false, dead: false };
        let mut joints = Vec::new();
        apes.pose(1, &seen, 0.0, &mut joints);
        let arm = &apes.arms[0];
        let (shoulder, elbow, palm) = (at(&apes, &joints, arm.upper), at(&apes, &joints, arm.fore), at(&apes, &joints, arm.palm));
        let along = |a: [f32; 3], b: [f32; 3]| sub(b, a).map(|c| c / length(sub(b, a)));
        let (upper, lower) = (along(shoulder, elbow), along(elbow, palm));
        assert!(upper[0] * lower[0] + upper[1] * lower[1] + upper[2] * lower[2] > 0.9, "{upper:?} then {lower:?}");
        assert!(lower[2] > 0.9, "ahead, where the hand is: {lower:?}");
    }

    #[test]
    fn the_players_own_arms_hang_from_under_their_eyes_and_nothing_else_of_the_ape_is_drawn() {
        let mut apes = apes();
        let hand = [0.25, -0.4, -0.45];
        let mut joints = Vec::new();
        // The right hand held thumb up with its fingers ahead, -z, and its palm to the left, open.
        let held = Hand { at: hand, grip: [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]], closed: 0.0 };
        let (offset, orientation) = apes.own(0.0, [None, Some(held)], &mut joints);
        let seen = |index: usize| -> [f32; 3] {
            let model = rotate(orientation, at(&apes, &joints, index));
            std::array::from_fn(|k| model[k] + offset[k])
        };
        let right = &apes.arms[1];
        assert!(length(sub(seen(right.palm), hand)) < 0.01, "{:?}", seen(right.palm));
        let (wrist, knuckles, thumb) = (seen(right.hand), seen(right.fingers), seen(right.thumb));
        assert!(knuckles[2] < wrist[2] - 0.05 && (knuckles[1] - wrist[1]).abs() < 0.03, "the fingers point ahead: {wrist:?} {knuckles:?}");
        assert!(thumb[1] > wrist[1], "the thumb is on top: {wrist:?} {thumb:?}");
        let shoulder = seen(right.upper);
        // A yaw of 0 looks along -z, so the right shoulder is at +x, under the eyes and behind them.
        assert!(shoulder[0] > 0.2 && shoulder[1] < -0.1 && shoulder[2] > 0.0, "{shoulder:?}");
        // The head and the untracked arm are drawn down to nothing.
        let head = apes.rig.joint("head").unwrap();
        for index in [head, apes.arms[0].upper, apes.arms[0].fore] {
            assert!(joints[index].iter().enumerate().all(|(k, c)| k % 4 == 3 || *c == 0.0), "joint {index}");
        }
        // Closed, the fingers' tips, 8 cm out from the knuckles, come round to the palm's side,
        // which is the left of a right hand.
        let knuckles = apes.arms[1].fingers;
        let bound = apes.bound(knuckles);
        let tip = |joints: &[Affine]| rotate(orientation, apply(&joints[knuckles], [bound[0] - 0.08, bound[1], bound[2]]));
        let mut fist = Vec::new();
        apes.own(0.0, [None, Some(Hand { closed: 1.0, ..held })], &mut fist);
        let (open, closed) = (tip(&joints), tip(&fist));
        assert!(closed[0] < open[0] - 0.04 && closed[2] > open[2] + 0.04, "the fingers fold in: {open:?} to {closed:?}");
    }
}
