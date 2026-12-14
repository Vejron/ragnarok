//! Apes on the headset (docs/APE.md): the ape's own model and rig, its body posed by its clips
//! (`idle` on the ground, `hang` held up by a hand, `air` off everything, `sit` in a seat) and each arm bent from its
//! shoulder to where the hand is, which the server tells of everyone (`reach`) and the controllers
//! say of the player. The player's own ape is its two arms alone, hung from under the eyes. Knocked
//! down or seen to die, an ape is a ragdoll as a soldier is (`client_core::figure::ragdoll`), made from
//! how it stood: what is here is drawing what the ragdoll poses, and easing out of it once it is up.

use client_core::figure::ik::{Ik, Posing};
use client_core::figure::ragdoll::{self, APE_HEAD_LENGTH, Carriage, Dolls, Held};
use shared::consts::{APE_CENTRE, APE_EASE, APE_ELBOW, APE_LAID, APE_STOOD, REACH_LEFT, REACH_RIGHT, STAND_CENTRE};
use shared::vehicles::titan::bend;
use std::collections::HashMap;
use std::f32::consts::PI;
use vkengine::engine::FigureId;
use vkengine::maths::rotate;
use vkengine::rig::{Affine, Local, Mix, Rig, apply, mul};

/// Added to an ape's id for its ragdoll's key (`Dolls`), so it is never the same doll as a soldier's.
pub const DOLL: u32 = 0x4000_0000;

/// How far the middle of an ape's head is from its joint, along the head, metres: what is put on
/// a seat's head point.
const HEAD_MIDDLE: f32 = 0.1;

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
    /// ragdoll is made from (`Apes::ragdoll`), which lays it down instead.
    pub upright: ([f32; 3], [f32; 4]),
    pub palm: [f32; 3],
    pub head: [f32; 3],
}

/// An ape's body from the frame before: how much of each clip it is in, and the clips' time, seconds;
/// its last pose, each joint's place in the model, and where that model stood upright in the world,
/// metres, turned by a unit quaternion (none until it is drawn there): what a ragdoll is made from.
#[derive(Default)]
struct Body {
    weights: [f32; 4],
    clock: f32,
    frame: u64,
    placed: Vec<Affine>,
    stood: Option<([f64; 3], [f64; 4])>,
    /// Dead, and up again this frame from being dead.
    dead: bool,
    respawned: bool,
}

/// Every ape: the rig, the model in the engine, and each one's body from the frame before.
pub struct Apes {
    pub rig: Rig,
    pub figure: FigureId,
    /// `idle`, `air`, `hang` and `sit`.
    clips: [usize; 4],
    arms: [Arm; 2],
    head: usize,
    /// How its rig is carried by a ragdoll when it is knocked down or dies (SOLDIER.md#knockdown): its
    /// skeleton has the soldier's names, so it is the soldier's ragdoll with the ape's head. None for
    /// a rig without every joint one needs: its dead lie on their side.
    pub carriage: Option<Carriage>,
    /// The scratch a ragdoll works the rig's joints out in, and the pose it gives.
    posing: Posing,
    locals: Vec<Local>,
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

/// The inverse of `m`, which turns, scales and moves.
fn inverse(m: &Affine) -> Affine {
    let [a, b, c, x, d, e, f, y, g, h, i, z] = *m;
    let det = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g);
    if det.abs() < 1e-12 {
        return [0.0; 12];
    }
    let r = [[e * i - f * h, c * h - b * i, b * f - c * e], [f * g - d * i, a * i - c * g, c * d - a * f], [d * h - e * g, b * g - a * h, a * e - b * d]].map(|row| row.map(|v| v / det));
    let t = r.map(|row| -(row[0] * x + row[1] * y + row[2] * z));
    [r[0][0], r[0][1], r[0][2], t[0], r[1][0], r[1][1], r[1][2], t[1], r[2][0], r[2][1], r[2][2], t[2]]
}

/// `m`, which turns, scales along each of its own axes and moves, taken apart into a joint's place.
fn local_of(m: &Affine) -> Local {
    let column = |k: usize| [m[k], m[4 + k], m[8 + k]];
    let scale = [0, 1, 2].map(|k| length(column(k)));
    let [x, y, z] = [0, 1, 2].map(|k| column(k).map(|c| c / scale[k].max(1e-9)));
    Local { translation: [m[3], m[7], m[11]], rotation: shared::quat::from_axes(x, y, z), scale }
}

/// The places in their parents of the joints of `rig` placed in the model as `placed`
/// (`Rig::placed`), into `locals`: an arm bent where it reaches is bent in its locals too.
fn locals_of(rig: &Rig, placed: &[Affine], locals: &mut Vec<Local>) {
    locals.clear();
    locals.extend(rig.joints.iter().zip(placed).map(|(joint, at)| local_of(&mul(&inverse(&joint.parent.map_or(rig.base, |parent| placed[parent])), at))));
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
        let carriage = Carriage::of(&rig, APE_HEAD_LENGTH);
        let posing = Ik::new(&rig).posing();
        Some(Self { rig, figure, clips, arms, head, carriage, posing, locals: Vec::new(), bodies: HashMap::new(), mix: Mix::default(), frame: 0 })
    }

    /// Starts a frame: those not posed in the one before are forgotten, and so are their ragdolls.
    pub fn begin(&mut self, dolls: &mut Dolls) {
        let frame = self.frame;
        self.bodies.retain(|&id, body| {
            let kept = body.frame == frame;
            if !kept {
                dolls.forget(DOLL | id);
            }
            kept
        });
        self.frame += 1;
    }

    /// Ape `id` as last drawn standing, for a ragdoll to be made of: none for one not drawn so, or
    /// whose rig no ragdoll can carry.
    pub fn body(&mut self, id: u32) -> Option<ragdoll::Body<'_>> {
        let Self { rig, carriage, posing, locals, bodies, .. } = self;
        let body = bodies.get(&id).filter(|body| !body.placed.is_empty())?;
        let (at, turn) = body.stood?;
        locals_of(rig, &body.placed, locals);
        Some(ragdoll::Body { carriage: carriage.as_ref()?, posing, locals, at, turn })
    }

    /// Ape `id`, posed this frame (`pose`, as `drawn`, its matrices from `start` in `joints`) with the
    /// middle of its capsule at `place` in the world, metres, as far as ragdolls go. Kept as it stands
    /// for one to be made of; if a ragdoll of `dolls` has it (after `figures::ragdolls`), its matrices
    /// are the ragdoll's instead, and where its model stands in the world and how it is turned are
    /// given back; just up from one, it is eased out of how it was left. Told once a frame.
    pub fn ragdoll(&mut self, id: u32, place: [f64; 3], drawn: &Drawn, dolls: &mut Dolls, joints: &mut Vec<Affine>, start: usize) -> Option<([f64; 3], [f32; 4])> {
        let key = DOLL | id;
        let Self { rig, carriage, posing, locals, bodies, .. } = self;
        let body = bodies.get_mut(&id)?;
        // Up again: its ragdoll and its body lying are forgotten.
        if std::mem::take(&mut body.respawned) {
            dolls.respawned(key);
        }
        let carriage = carriage.as_ref()?;
        if dolls.holds(key) {
            locals.resize(rig.joints.len(), Local::REST);
            let (at, turn) = match dolls.drive(key, carriage, posing, locals) {
                Held::Made { at, turn, .. } | Held::Moving { at, turn, .. } | Held::Lying { at, turn } => (at, turn),
                Held::None => return None,
            };
            joints.truncate(start);
            rig.skin(locals, joints);
            return Some((at, turn.map(|q| q as f32)));
        }
        let (offset, turn) = drawn.upright;
        let stood = (std::array::from_fn(|k| place[k] + f64::from(offset[k])), turn.map(f64::from));
        body.stood = Some(stood);
        // There is no clip of an ape getting up: the ease alone carries it out of the ragdoll's pose,
        // on its own clock.
        match dolls.rise_clock(key).filter(|_| !body.dead) {
            Some(time) => {
                locals_of(rig, &body.placed, locals);
                dolls.ease(key, time, carriage, posing, stood.0, stood.1, locals);
                joints.truncate(start);
                rig.skin(locals, joints);
            }
            None => dolls.up(key),
        }
        None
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
        body.respawned = body.dead && !seen.dead;
        body.dead = seen.dead;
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
            self.mix.add(clip, body.clock % self.rig.clips[clip].duration.max(1e-3), weight);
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
        if let Some(body) = self.bodies.get_mut(&id) {
            body.placed.clone_from(&placed);
        }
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
        self.mix.add(self.clips[1], 0.0, 1.0);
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

    /// Ape 1 seen for a frame of `dt` as `seen`, as the headset sees it: told to the ragdolls, which are
    /// brought into line, then posed. Its matrices, where its model stands and how it is turned, and
    /// whether a ragdoll has it.
    fn frame(apes: &mut Apes, dolls: &mut Dolls, physics: &sim::Physics, fallen: ragdoll::Fallen, seen: &Seen, dt: f32) -> (Vec<Affine>, [f64; 3], [f32; 4], bool) {
        apes.begin(dolls);
        dolls.see(fallen);
        crate::figures::ragdolls(dolls, physics, [0.0; 3], dt, None, Some(apes));
        let mut joints = Vec::new();
        let drawn = apes.pose(1, seen, dt, &mut joints);
        let place = fallen.at;
        match apes.ragdoll(1, place, &drawn, dolls, &mut joints, 0) {
            Some((at, turn)) => (joints, at, turn, true),
            None => (joints, std::array::from_fn(|k| place[k] + f64::from(drawn.offset[k])), drawn.orientation, false),
        }
    }

    #[test]
    fn an_ape_knocked_down_is_a_ragdoll_of_its_own_rig_thrown_and_lying_on_the_ground_and_up_again_eases_out_of_it() {
        use shared::world::{WORLD_VERSION, WorldFile};
        let physics = sim::Physics::new(&WorldFile { version: WORLD_VERSION, half_extent: 10_000, ..Default::default() }).unwrap();
        let mut apes = apes();
        assert!(apes.carriage.is_some(), "the ape's rig has every joint a ragdoll needs");
        let seen = Seen { yaw: 0.0, reach: None, touching: 0, height: 0.0, hung: false, sitting: false, dead: false };
        let mut dolls = Dolls::default();
        let dt = 1.0 / 90.0;
        // Standing a frame first, so there is a pose to make a ragdoll of.
        let up = ragdoll::Fallen { key: DOLL | 1, intact: true, down: false, dead: false, at: [0.0, f64::from(STAND_CENTRE), 0.0], velocity: [0.0; 3], lost: 0 };
        frame(&mut apes, &mut dolls, &physics, up, &seen, dt);
        // Thrown east at 8 m/s, as a blast throws it; the server has it come to rest 3 m east.
        let mut fallen = ragdoll::Fallen { down: true, velocity: [8.0, 4.0, 0.0], ..up };
        let mut pelvis = [0.0; 3];
        let hips = apes.rig.joint("hips").unwrap();
        // Where the hips are in the world, drawn from a model at `at` turned by `turn`.
        let world = |apes: &Apes, joints: &[Affine], at: [f64; 3], turn: [f32; 4]| -> [f64; 3] {
            let model = rotate(turn, self::at(apes, joints, hips));
            std::array::from_fn(|k| at[k] + f64::from(model[k]))
        };
        let mut left = [0.0; 3];
        for step in 0..270 {
            fallen.at[0] = (f64::from(step) / 30.0).min(3.0);
            let (joints, at, turn, held) = frame(&mut apes, &mut dolls, &physics, fallen, &seen, dt);
            assert!(held, "a ragdoll has it while it is down");
            assert!(joints.iter().flatten().all(|c| c.is_finite()) && turn.iter().all(|c| c.is_finite()));
            pelvis = [at[0], at[1] + f64::from(STAND_CENTRE), at[2]];
            left = world(&apes, &joints, at, turn);
            fallen.velocity = [0.0; 3];
        }
        assert!((pelvis[0] - 3.0).abs() < 0.6 && pelvis[2].abs() < 0.6, "thrown along to where the server has it: {pelvis:?}");
        assert!(pelvis[1] < 0.5, "lying on the ground: {pelvis:?}");
        // Up again: no ragdoll, and at first it is drawn where the ragdoll left it, to ease into its clips.
        let up = ragdoll::Fallen { at: [3.0, f64::from(STAND_CENTRE), 0.0], ..up };
        let (eased, at, turn, held) = frame(&mut apes, &mut dolls, &physics, up, &seen, dt);
        assert!(!held && dolls.moving() == 0);
        let hips_now = world(&apes, &eased, at, turn);
        let apart = (0..3).map(|k| (hips_now[k] - left[k]).powi(2)).sum::<f64>().sqrt();
        assert!(apart < 0.01, "the hips start where the ragdoll left them: {hips_now:?} against {left:?}");
        assert!(hips_now[1] < 0.5, "lying, not standing: {hips_now:?}");
        for _ in 0..(f64::from(looks::ragdolls::GETUP_BLEND) / f64::from(dt)) as usize + 2 {
            frame(&mut apes, &mut dolls, &physics, up, &seen, dt);
        }
        // Eased all the way back into its clips: nothing more is done to how they pose it.
        assert!(dolls.rise_clock(DOLL | 1).is_none());
        apes.begin(&mut dolls);
        dolls.see(up);
        crate::figures::ragdolls(&mut dolls, &physics, [0.0; 3], dt, None, Some(&mut apes));
        let mut joints = Vec::new();
        let drawn = apes.pose(1, &seen, dt, &mut joints);
        let clips = joints.clone();
        assert_eq!(apes.ragdoll(1, up.at, &drawn, &mut dolls, &mut joints, 0), None);
        assert_eq!(joints, clips);
        assert!(dolls.rise_clock(DOLL | 1).is_none(), "eased all the way back into its clips");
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
