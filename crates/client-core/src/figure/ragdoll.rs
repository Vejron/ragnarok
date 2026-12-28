//! Bodies knocked down or falling as they die ([SOLDIER.md#knockdown](../../../../docs/SOLDIER.md#knockdown)), for
//! both clients: who gets a ragdoll and when, how a figure is laid on one and posed by it, and how it
//! eases out of one as it gets up. The ragdoll's physics, the sim's own small world of jointed capsules
//! (`sim::Ragdolls`, `crates/sim/src/ragdoll.rs`), is owned here; what each client keeps is only its
//! drawing: the browser puts the locals `drive` gives on its bones, the Quest skins them.
//!
//! A soldier knocked down is a ragdoll, thrown as the server throws them and pulled along to where it
//! has them, until they are up again, when they get up off their back or their belly, easing out of how
//! it left them (`ease`). Every death seen happen is one too: the body flies where the killing blow and
//! whatever threw it sent it, tethered to nothing, loses the limbs that come off on the way, and once it
//! lies still it is frozen as it lies, costing nothing until the soldier respawns. One first seen dead,
//! one whose ragdoll cannot be made, and one dying past the cap with no body to freeze instead, is laid
//! by the gait in the crawl's pose (`Figure::lay`) rather than left standing.
//!
//! Every matrix is worked out as the browser's engine works its nodes' out (`ik::Posing`, singles for
//! the nodes' matrices, double precision where the browser's ragdolls in TypeScript kept `Matrix4`s
//! before they moved here), so the browser draws what that copy drew (see the tests' module doc).

use super::ik::{Posing, Q, V3, back, hypot, rotate, slerp};
use looks::ragdolls::{CAP, DRIVEN, GETUP_BLEND, HEAD, SEGMENTS, SPIN_MOST, SPIN_PER_SPEED, throw_of};
pub use looks::ragdolls::{APE_HEAD_LENGTH, HEAD_LENGTH};
use rig::{Local, Rig};
use shared::consts::{CAPSULE_HALF_HEIGHT, CAPSULE_RADIUS, GETUP_TICKS, TICK_RATE};
use sim::{Physics, RAGDOLL_PARTS, RAGDOLL_POSE_FLOATS, RAGDOLL_SEGMENT_FLOATS, Ragdolls};
use std::collections::{HashMap, HashSet};

/// A 4 × 4 matrix, a column after the other, in double precision, as the engine's `Matrix4` keeps it.
pub type D = [f64; 16];

/// How many joints a ragdoll drives (`looks::ragdolls::DRIVEN`).
const DRIVEN_COUNT: usize = DRIVEN.len();

/// Where the middle of a standing body is over its feet, metres: the model's origin is this far under
/// a ragdoll's pelvis.
fn stand_centre() -> f64 {
    f64::from(CAPSULE_HALF_HEIGHT) + f64::from(CAPSULE_RADIUS)
}

// The engine's `Matrix4` (`engine/src/math/linear.ts`), each as it is written there.

/// `Matrix4.compose`: moved by `t`, turned by `q`, scaled by `s`.
pub fn compose_d(t: V3, q: Q, s: V3) -> D {
    let [x, y, z, w] = q;
    let (x2, y2, z2) = (x + x, y + y, z + z);
    let (xx, xy, xz) = (x * x2, x * y2, x * z2);
    let (yy, yz, zz) = (y * y2, y * z2, z * z2);
    let (wx, wy, wz) = (w * x2, w * y2, w * z2);
    let [sx, sy, sz] = s;
    [
        (1.0 - (yy + zz)) * sx,
        (xy + wz) * sx,
        (xz - wy) * sx,
        0.0,
        (xy - wz) * sy,
        (1.0 - (xx + zz)) * sy,
        (yz + wx) * sy,
        0.0,
        (xz + wy) * sz,
        (yz - wx) * sz,
        (1.0 - (xx + yy)) * sz,
        0.0,
        t[0],
        t[1],
        t[2],
        1.0,
    ]
}

/// `Matrix4.multiplyMatrices(a, b)`: `a` times `b`, `b` first, each sum in the engine's order.
pub fn multiply_d(a: &D, b: &D) -> D {
    let mut out = [0.0; 16];
    for c in 0..4 {
        for r in 0..4 {
            out[c * 4 + r] = a[r] * b[c * 4] + a[4 + r] * b[c * 4 + 1] + a[8 + r] * b[c * 4 + 2] + a[12 + r] * b[c * 4 + 3];
        }
    }
    out
}

/// `Matrix4.determinant`.
fn determinant_d(e: &D) -> f64 {
    let (n11, n12, n13, n14) = (e[0], e[4], e[8], e[12]);
    let (n21, n22, n23, n24) = (e[1], e[5], e[9], e[13]);
    let (n31, n32, n33, n34) = (e[2], e[6], e[10], e[14]);
    let (n41, n42, n43, n44) = (e[3], e[7], e[11], e[15]);
    n41 * (n14 * n23 * n32 - n13 * n24 * n32 - n14 * n22 * n33 + n12 * n24 * n33 + n13 * n22 * n34 - n12 * n23 * n34)
        + n42 * (n11 * n23 * n34 - n11 * n24 * n33 + n14 * n21 * n33 - n13 * n21 * n34 + n13 * n24 * n31 - n14 * n23 * n31)
        + n43 * (n11 * n24 * n32 - n11 * n22 * n34 - n14 * n21 * n32 + n12 * n21 * n34 + n14 * n22 * n31 - n12 * n24 * n31)
        + n44 * (-n13 * n22 * n31 - n11 * n23 * n32 + n11 * n22 * n33 + n13 * n21 * n32 - n12 * n21 * n33 + n12 * n23 * n31)
}

/// `Matrix4.invert`: a matrix with no inverse becomes all zeros.
pub fn invert_d(e: &D) -> D {
    let (n11, n21, n31, n41) = (e[0], e[1], e[2], e[3]);
    let (n12, n22, n32, n42) = (e[4], e[5], e[6], e[7]);
    let (n13, n23, n33, n43) = (e[8], e[9], e[10], e[11]);
    let (n14, n24, n34, n44) = (e[12], e[13], e[14], e[15]);
    let t11 = n23 * n34 * n42 - n24 * n33 * n42 + n24 * n32 * n43 - n22 * n34 * n43 - n23 * n32 * n44 + n22 * n33 * n44;
    let t12 = n14 * n33 * n42 - n13 * n34 * n42 - n14 * n32 * n43 + n12 * n34 * n43 + n13 * n32 * n44 - n12 * n33 * n44;
    let t13 = n13 * n24 * n42 - n14 * n23 * n42 + n14 * n22 * n43 - n12 * n24 * n43 - n13 * n22 * n44 + n12 * n23 * n44;
    let t14 = n14 * n23 * n32 - n13 * n24 * n32 - n14 * n22 * n33 + n12 * n24 * n33 + n13 * n22 * n34 - n12 * n23 * n34;
    let det = n11 * t11 + n21 * t12 + n31 * t13 + n41 * t14;
    if det == 0.0 {
        return [0.0; 16];
    }
    let d = 1.0 / det;
    [
        t11 * d,
        (n24 * n33 * n41 - n23 * n34 * n41 - n24 * n31 * n43 + n21 * n34 * n43 + n23 * n31 * n44 - n21 * n33 * n44) * d,
        (n22 * n34 * n41 - n24 * n32 * n41 + n24 * n31 * n42 - n21 * n34 * n42 - n22 * n31 * n44 + n21 * n32 * n44) * d,
        (n23 * n32 * n41 - n22 * n33 * n41 - n23 * n31 * n42 + n21 * n33 * n42 + n22 * n31 * n43 - n21 * n32 * n43) * d,
        t12 * d,
        (n13 * n34 * n41 - n14 * n33 * n41 + n14 * n31 * n43 - n11 * n34 * n43 - n13 * n31 * n44 + n11 * n33 * n44) * d,
        (n14 * n32 * n41 - n12 * n34 * n41 - n14 * n31 * n42 + n11 * n34 * n42 + n12 * n31 * n44 - n11 * n32 * n44) * d,
        (n12 * n33 * n41 - n13 * n32 * n41 + n13 * n31 * n42 - n11 * n33 * n42 - n12 * n31 * n43 + n11 * n32 * n43) * d,
        t13 * d,
        (n14 * n23 * n41 - n13 * n24 * n41 - n14 * n21 * n43 + n11 * n24 * n43 + n13 * n21 * n44 - n11 * n23 * n44) * d,
        (n12 * n24 * n41 - n14 * n22 * n41 + n14 * n21 * n42 - n11 * n24 * n42 - n12 * n21 * n44 + n11 * n22 * n44) * d,
        (n13 * n22 * n41 - n12 * n23 * n41 - n13 * n21 * n42 + n11 * n23 * n42 + n12 * n21 * n43 - n11 * n22 * n43) * d,
        t14 * d,
        (n13 * n24 * n31 - n14 * n23 * n31 + n14 * n21 * n33 - n11 * n24 * n33 - n13 * n21 * n34 + n11 * n23 * n34) * d,
        (n14 * n22 * n31 - n12 * n24 * n31 - n14 * n21 * n32 + n11 * n24 * n32 + n12 * n21 * n34 - n11 * n22 * n34) * d,
        (n12 * n23 * n31 - n13 * n22 * n31 + n13 * n21 * n32 - n11 * n23 * n32 - n12 * n21 * n33 + n11 * n22 * n33) * d,
    ]
}

/// `Quaternion.setFromRotationMatrix`: the turn of a matrix's upper 3 × 3, which must not be scaled.
fn rotation_d(e: &D) -> Q {
    let (m11, m12, m13) = (e[0], e[4], e[8]);
    let (m21, m22, m23) = (e[1], e[5], e[9]);
    let (m31, m32, m33) = (e[2], e[6], e[10]);
    let trace = m11 + m22 + m33;
    if trace > 0.0 {
        let s = 0.5 / (trace + 1.0).sqrt();
        return [(m32 - m23) * s, (m13 - m31) * s, (m21 - m12) * s, 0.25 / s];
    }
    if m11 > m22 && m11 > m33 {
        let s = 2.0 * (1.0 + m11 - m22 - m33).sqrt();
        return [0.25 * s, (m12 + m21) / s, (m13 + m31) / s, (m32 - m23) / s];
    }
    if m22 > m33 {
        let s = 2.0 * (1.0 + m22 - m11 - m33).sqrt();
        return [(m12 + m21) / s, 0.25 * s, (m23 + m32) / s, (m13 - m31) / s];
    }
    let s = 2.0 * (1.0 + m33 - m11 - m22).sqrt();
    [(m13 + m31) / s, (m23 + m32) / s, 0.25 * s, (m21 - m12) / s]
}

/// `Matrix4.decompose`: a matrix that moves, turns and scales, with no shear, taken back apart into its
/// move, its turn and its scale.
pub fn decompose_d(e: &D) -> (V3, Q, V3) {
    let mut sx = hypot(&[e[0], e[1], e[2]]);
    let sy = hypot(&[e[4], e[5], e[6]]);
    let sz = hypot(&[e[8], e[9], e[10]]);
    if determinant_d(e) < 0.0 {
        sx = -sx;
    }
    let (ix, iy, iz) = (1.0 / sx, 1.0 / sy, 1.0 / sz);
    let mut r = [0.0; 16];
    for k in 0..3 {
        r[k] = e[k] * ix;
        r[4 + k] = e[4 + k] * iy;
        r[8 + k] = e[8 + k] * iz;
    }
    ([e[12], e[13], e[14]], rotation_d(&r), [sx, sy, sz])
}

/// A matrix in singles (a node's `matrixWorld`) as a `Matrix4` (`fromArray`).
pub fn from_singles(m: &[f32; 16]) -> D {
    m.map(f64::from)
}

/// Where point `p` goes under `m` (`localToWorld`).
fn apply_d(m: &D, [x, y, z]: V3) -> V3 {
    [m[0] * x + m[4] * y + m[8] * z + m[12], m[1] * x + m[5] * y + m[9] * z + m[13], m[2] * x + m[6] * y + m[10] * z + m[14]]
}

/// `Vector3.lerp`: `t` of the way from `a` to `b`.
fn lerp(a: V3, b: V3, t: f64) -> V3 {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

/// Part `part` of ragdoll pose `pose` as a matrix (`partMatrix`), unscaled.
fn part_d(pose: &[f32], part: usize) -> D {
    let o = part * RAGDOLL_POSE_FLOATS;
    let p = |i: usize| f64::from(pose[o + i]);
    compose_d([p(0), p(1), p(2)], [p(3), p(4), p(5), p(6)], [1.0; 3])
}

/// How a rig is carried by a ragdoll: each part's two ends as joints, the joints a ragdoll drives with
/// the part each rides on, the joints that say how a body lies, and how far the head's part runs.
#[derive(Clone, Debug)]
pub struct Carriage {
    /// Each part's two ends (`looks::ragdolls::SEGMENTS`); the head's second is `head_length` up its own joint.
    ends: [(usize, Option<usize>); RAGDOLL_PARTS],
    /// The joints a ragdoll drives, parents first, each with its part (`looks::ragdolls::DRIVEN`).
    /// Every other joint keeps the place in its parent it had as the ragdoll was made.
    driven: [(usize, usize); DRIVEN_COUNT],
    /// The chest, which way the body faces, and the hips and head, which way it lies along the ground.
    chest: usize,
    hips: usize,
    head: usize,
    /// How far the head's part runs along the head's joint, metres.
    head_length: f64,
}

impl Carriage {
    /// How `rig` is carried, its head's part running `head_length` metres along its head (the
    /// soldier's `HEAD_LENGTH`, the ape's `APE_HEAD_LENGTH`), if it has every joint a part's segment, a
    /// driven joint, the chest, the hips and the head need.
    pub fn of(rig: &Rig, head_length: f32) -> Option<Self> {
        let mut ends = [(0, None); RAGDOLL_PARTS];
        for (end, (from, to)) in ends.iter_mut().zip(SEGMENTS) {
            *end = (rig.joint(from)?, match to {
                Some(to) => Some(rig.joint(to)?),
                None => None,
            });
        }
        let mut driven = [(0, 0); DRIVEN_COUNT];
        for (out, (name, part)) in driven.iter_mut().zip(DRIVEN) {
            *out = (rig.joint(name)?, part);
        }
        Some(Self { ends, driven, chest: rig.joint("chest")?, hips: rig.joint("hips")?, head: rig.joint("head")?, head_length: f64::from(head_length) })
    }
}

/// What is seen of a soldier or an ape this frame, as far as ragdolls go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fallen {
    /// Its key, as the caller names its figures.
    pub key: u32,
    /// Drawn and in one piece (shown, not gibbed): what a ragdoll can be made of.
    pub intact: bool,
    /// Knocked down (`STANCE_DOWN`).
    pub down: bool,
    pub dead: bool,
    /// Where the server (or the prediction) has them, the middle of the capsule, metres: a knocked-down
    /// ragdoll is pulled there.
    pub at: [f64; 3],
    /// How they are moving as a knockdown or death starts, m/s: `Motion`'s knock x, vy and knock z.
    pub velocity: [f64; 3],
    /// The limbs lost (`LIMB_*`): no part for them, and one lost while a ragdoll has them comes off.
    pub lost: u8,
}

/// A figure as it was last drawn, which a ragdoll is made from: its rig's carriage and the scratch to
/// pose it in, the locals of its last pose, and where its model stood, metres, turned by a unit
/// quaternion x, y, z, w.
pub struct Body<'a> {
    pub carriage: &'a Carriage,
    pub posing: &'a mut Posing,
    pub locals: &'a [Local],
    pub at: [f64; 3],
    pub turn: [f64; 4],
}

/// The figures a ragdoll may be made of, by key.
pub trait Bodies {
    /// Figure `key` as last drawn; none for one with no pose drawn.
    fn body(&mut self, key: u32) -> Option<Body<'_>>;
}

/// The killing blow's throw (`DEATH_*` `style`, the blow going towards `yaw` radians about +y, 0
/// facing -z, at `power` m/s): the body's velocity on top of how it moved and the head's on top of
/// that, m/s; none where a blast or a car has thrown the body already (`looks::ragdolls::THROWS`).
pub fn throw(style: u8, yaw: f64, power: f64) -> Option<([f64; 3], [f64; 3])> {
    let t = throw_of(style)?;
    let (x, z) = (-yaw.sin(), -yaw.cos());
    let (along, lift, per, head_along, head_lift) = (f64::from(t.along), f64::from(t.lift), f64::from(t.lift_per_power), f64::from(t.head_along), f64::from(t.head_lift));
    Some(([x * power * along, lift + power * per, z * power * along], [x * power * head_along, head_lift, z * power * head_along]))
}

/// What a ragdoll does with a figure this frame (`Dolls::drive`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Held {
    /// Nothing: its gait poses it.
    None,
    /// A ragdoll made this frame poses it, or (`Moving`) one made before: the locals are the pose to
    /// draw, the model stands at `at` turned by `turn`, and the pelvis (where the soldier is) is at `pelvis`.
    Made { at: [f64; 3], turn: [f64; 4], pelvis: [f64; 3] },
    Moving { at: [f64; 3], turn: [f64; 4], pelvis: [f64; 3] },
    /// Dead and lying still as its ragdoll left it, the model at `at` turned by `turn`.
    Lying { at: [f64; 3], turn: [f64; 4] },
}

/// Getting up off a ragdoll, told once (`Dolls::rises`): the figure's key, whether off its back (or its
/// belly), and the way to face as it does, radians about +y (0 faces -z), none when it lies on end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rise {
    pub key: u32,
    pub back: bool,
    pub yaw: Option<f64>,
}

/// What a ragdoll did to the physics, in order (`Dolls::log`), for the tests to read.
#[derive(Clone, Debug, PartialEq)]
pub enum Logged {
    /// A ragdoll made (or not): each part's segment, the body's right, how fast it set off, m/s, and
    /// turned, radians a second, and the limbs left out.
    Spawn { key: u32, segments: Vec<f32>, side: [f64; 3], velocity: [f64; 3], spin: [f64; 3], lost: u8, made: bool },
    Target { key: u32, at: [f64; 3] },
    Free { key: u32 },
    Push { key: u32, velocity: [f64; 3], part: Option<usize> },
    Sever { key: u32, limbs: u8 },
    Remove { key: u32 },
    Asleep { key: u32 },
    Step,
}

/// A body handed to a ragdoll.
#[derive(Clone, Debug)]
struct Doll {
    key: u32,
    /// Dead, and tethered to nothing; otherwise knocked down, and pulled to where the server has them.
    dead: bool,
    /// The limbs it was made or left without.
    lost: u8,
    /// The frame it died on: the one dead longest is frozen first. And the frame it was made on.
    since: u64,
    made: u64,
    /// Where its model stood when last drawn, and how it is turned (as it was when made).
    at: [f64; 3],
    turn: [f64; 4],
    /// The pose last drawn, the driven joints as the ragdoll last had them and the rest as when it was made.
    locals: Vec<Local>,
    /// Each driven joint's world matrix from its part's, as when it was made.
    offsets: [D; DRIVEN_COUNT],
    /// Which way the chest faced, in the chest's own frame: whether it lies on its back or its belly.
    front: [f64; 3],
}

/// Dead and lying still, as a ragdoll left it.
#[derive(Clone, Debug)]
struct Lying {
    at: [f64; 3],
    turn: [f64; 4],
    locals: Vec<Local>,
}

/// Just up from a ragdoll: each driven joint's world matrix as it was left, and seconds since; and how far
/// along the ground (`[x, z]`, metres) its hips lay from where its clip of getting up starts, once posed by it.
#[derive(Clone, Debug)]
struct Risen {
    from: [D; DRIVEN_COUNT],
    clock: f32,
    aside: Option<[f64; 2]>,
}

/// Every body knocked down or falling as it dies, and those lying dead.
pub struct Dolls {
    world: Ragdolls,
    /// In the order made: the one dead longest is the first of equals.
    dolls: Vec<Doll>,
    /// This frame's figures, in the order told.
    seen: Vec<Fallen>,
    /// Whether each figure seen last frame was alive (knocked down counts): a death gets a ragdoll only
    /// if it was seen to happen.
    alive: HashMap<u32, bool>,
    /// A killing blow's throw waiting for its body: the body's and the head's, m/s.
    throws: HashMap<u32, ([f64; 3], [f64; 3])>,
    lying: HashMap<u32, Lying>,
    /// Dead with no ragdoll to come, laid by the gait: and those still to be told so.
    laid: HashSet<u32>,
    to_lay: Vec<u32>,
    rises: Vec<Rise>,
    risen: HashMap<u32, Risen>,
    frame: u64,
    /// The most ragdolls moving at once.
    cap: usize,
    pose: [f32; RAGDOLL_PARTS * RAGDOLL_POSE_FLOATS],
    /// What was done to the physics, while it is kept (`keep_log`).
    log: Option<Vec<Logged>>,
    /// Scratch for the deaths and knockdowns of a frame, by their place in `seen`.
    dying: Vec<usize>,
    knocked: Vec<usize>,
}

impl Default for Dolls {
    fn default() -> Self {
        Self::new(CAP)
    }
}

impl Dolls {
    /// No ragdolls, at most `cap` of them moving at once.
    pub fn new(cap: usize) -> Self {
        Self {
            world: Ragdolls::new(),
            dolls: Vec::new(),
            seen: Vec::new(),
            alive: HashMap::new(),
            throws: HashMap::new(),
            lying: HashMap::new(),
            laid: HashSet::new(),
            to_lay: Vec::new(),
            rises: Vec::new(),
            risen: HashMap::new(),
            frame: 0,
            cap,
            pose: [0.0; RAGDOLL_PARTS * RAGDOLL_POSE_FLOATS],
            log: None,
            dying: Vec::new(),
            knocked: Vec::new(),
        }
    }

    /// How many ragdolls move.
    pub fn moving(&self) -> usize {
        self.dolls.len()
    }

    /// Whether a ragdoll has figure `key`, moving it or having left it lying dead: nothing else poses it.
    pub fn holds(&self, key: u32) -> bool {
        self.lying.contains_key(&key) || self.dolls.iter().any(|doll| doll.key == key)
    }

    /// Whether a ragdoll moves figure `key`.
    pub fn falling(&self, key: u32) -> bool {
        self.dolls.iter().any(|doll| doll.key == key)
    }

    /// Whether figure `key` lies dead as its ragdoll left it.
    pub fn frozen(&self, key: u32) -> bool {
        self.lying.contains_key(&key)
    }

    /// Figure `key` is seen this frame, as `fallen` says. Told for every figure drawn, after the gait
    /// has posed them and before `update`.
    pub fn see(&mut self, fallen: Fallen) {
        self.seen.push(fallen);
    }

    /// Figure `key` was killed in `style` (`DEATH_*`), the blow going towards `yaw` (0 faces -z) at
    /// `power` m/s: its ragdoll is thrown by it when it is made, or at once if it is already. A blow
    /// waiting replaces one before it.
    pub fn kill(&mut self, key: u32, style: u8, yaw: f64, power: f64) {
        if let Some(thrown) = throw(style, yaw, power) {
            self.throws.insert(key, thrown);
        }
    }

    /// Figure `key` respawned, whole again: its ragdoll, its body lying, a blow waiting and its getting
    /// up are forgotten.
    pub fn respawned(&mut self, key: u32) {
        self.remove_doll(key);
        self.lying.remove(&key);
        self.laid.remove(&key);
        self.throws.remove(&key);
        self.risen.remove(&key);
    }

    /// Forgets figure `key`: it is gone.
    pub fn forget(&mut self, key: u32) {
        self.respawned(key);
        self.alive.remove(&key);
        self.seen.retain(|fallen| fallen.key != key);
    }

    /// Lets every body go: the world is going away.
    pub fn clear(&mut self) {
        for doll in self.dolls.drain(..) {
            self.world.remove(doll.key);
        }
        self.seen.clear();
        self.alive.clear();
        self.throws.clear();
        self.lying.clear();
        self.laid.clear();
        self.to_lay.clear();
        self.rises.clear();
        self.risen.clear();
    }

    /// Keeps what is done to the physics from now on (`log`), or (false) stops.
    pub fn keep_log(&mut self, on: bool) {
        self.log = on.then(Vec::new);
    }

    /// What was done to the physics since last asked.
    pub fn log(&mut self) -> Vec<Logged> {
        self.log.as_mut().map(std::mem::take).unwrap_or_default()
    }

    fn note(&mut self, logged: Logged) {
        if let Some(log) = &mut self.log {
            log.push(logged);
        }
    }

    /// Those let go to get up this frame, to be told to their gaits (`Figure::rise`); told once.
    pub fn rises(&mut self) -> std::vec::Drain<'_, Rise> {
        self.rises.drain(..)
    }

    /// Those dead with no ragdoll to come this frame, to be laid by their gaits (`Figure::lay`); told once.
    pub fn laid(&mut self) -> std::vec::Drain<'_, u32> {
        self.to_lay.drain(..)
    }

    /// Seconds since figure `key` was let go to get up, as long as it eases out of how it lay: the
    /// clock of a figure with no gait to say how far into getting up it is (the ape).
    pub fn rise_clock(&self, key: u32) -> Option<f64> {
        self.risen.get(&key).map(|risen| f64::from(risen.clock)).filter(|&clock| clock < f64::from(GETUP_BLEND))
    }

    /// Figure `key` is up, or never got up: how it lay is forgotten. Its gait says when (no longer
    /// rising), for it may not be posed for a while (hidden) and eases by the gait's time.
    pub fn up(&mut self, key: u32) {
        if !self.risen.is_empty() {
            self.risen.remove(&key);
        }
    }

    /// Brings the ragdolls into line with the figures seen this frame (`see`), runs them on by `dt`
    /// seconds among the scenery of `physics` (none while it is not up: no ragdoll can be made) and
    /// forgets what was seen. A figure knocked down gets one while fewer than the cap move, the nearest
    /// `camera` first; a death seen happen gets one always, freezing the body dead longest to make room.
    pub fn update(&mut self, physics: Option<&Physics>, camera: [f64; 3], dt: f32, bodies: &mut dyn Bodies) {
        self.frame += 1;
        for risen in self.risen.values_mut() {
            risen.clock += dt;
        }
        let seen = std::mem::take(&mut self.seen);
        let (mut dying, mut knocked) = (std::mem::take(&mut self.dying), std::mem::take(&mut self.knocked));
        for (i, fallen) in seen.iter().enumerate() {
            let held = self.lying.contains_key(&fallen.key) || self.laid.contains(&fallen.key);
            let wants = fallen.intact && !held && (fallen.down || fallen.dead);
            match self.dolls.iter().position(|doll| doll.key == fallen.key) {
                Some(at) if !wants => self.drop(at, !fallen.dead, bodies),
                Some(at) => self.carry(at, fallen),
                None if wants => (if fallen.dead { &mut dying } else { &mut knocked }).push(i),
                None => {}
            }
        }
        // Those not drawn this frame are let go quietly.
        let mut at = 0;
        while at < self.dolls.len() {
            let key = self.dolls[at].key;
            if seen.iter().any(|fallen| fallen.key == key) {
                at += 1;
            } else {
                self.dolls.remove(at);
                self.remove_world(key);
            }
        }
        // A death gets a ragdoll if it was seen to happen, freezing the dead longest to make room; one
        // first seen dead, or with no room to be had, is laid.
        'deaths: for &i in &dying {
            let fallen = seen[i];
            if !self.alive.get(&fallen.key).copied().unwrap_or(false) {
                self.lay(fallen.key);
                continue;
            }
            while self.dolls.len() >= self.cap && self.dolls.iter().any(|doll| doll.dead) {
                let frame = self.frame;
                let mut oldest: Option<usize> = None;
                for (at, doll) in self.dolls.iter().enumerate() {
                    if doll.dead && doll.made < frame && oldest.is_none_or(|o| doll.since < self.dolls[o].since) {
                        oldest = Some(at);
                    }
                }
                match oldest {
                    Some(at) => self.freeze(at),
                    None => {
                        // Every body dead is still falling, made this frame: the newcomer is laid instead.
                        self.lay(fallen.key);
                        continue 'deaths;
                    }
                }
            }
            if !self.spawn(physics, &fallen, bodies) {
                self.lay(fallen.key);
            }
        }
        let away = |at: [f64; 3]| (at[0] - camera[0]).powi(2) + (at[2] - camera[2]).powi(2);
        knocked.sort_by(|&a, &b| away(seen[a].at).partial_cmp(&away(seen[b].at)).unwrap_or(std::cmp::Ordering::Equal));
        for &i in &knocked {
            if self.dolls.len() >= self.cap {
                break;
            }
            self.spawn(physics, &seen[i], bodies);
        }
        self.alive.clear();
        for fallen in &seen {
            self.alive.insert(fallen.key, !fallen.dead);
        }
        let mut seen = seen;
        seen.clear();
        self.seen = seen;
        dying.clear();
        knocked.clear();
        (self.dying, self.knocked) = (dying, knocked);
        if !self.dolls.is_empty()
            && let Some(physics) = physics
        {
            self.world.step(physics, dt);
            self.note(Logged::Step);
        }
    }

    /// Poses figure `key` as its ragdoll has it now, after `update`, into `out` (its rig's locals, as
    /// many as it has): `carriage` and `posing` are its rig's. What it holds of it.
    pub fn drive(&mut self, key: u32, carriage: &Carriage, posing: &mut Posing, out: &mut [Local]) -> Held {
        if let Some(lying) = self.lying.get(&key) {
            let count = out.len().min(lying.locals.len());
            out[..count].copy_from_slice(&lying.locals[..count]);
            return Held::Lying { at: lying.at, turn: lying.turn };
        }
        let Some(doll) = self.dolls.iter_mut().find(|doll| doll.key == key) else { return Held::None };
        if !self.world.pose(key, &mut self.pose) {
            return Held::None;
        }
        let pelvis = [0, 1, 2].map(|k| f64::from(self.pose[k]));
        // The model's root goes along over the pelvis, so it is drawn where the body is.
        let at = [pelvis[0], pelvis[1] - stand_centre(), pelvis[2]];
        posing.load(&doll.locals);
        posing.place(at, doll.turn);
        for ((joint, part), offset) in carriage.driven.iter().zip(&doll.offsets) {
            posing.set_world(*joint, &multiply_d(&part_d(&self.pose, *part), offset));
        }
        posing.store(&mut doll.locals);
        let count = out.len().min(doll.locals.len());
        out[..count].copy_from_slice(&doll.locals[..count]);
        doll.at = at;
        if doll.made == self.frame { Held::Made { at, turn: doll.turn, pelvis } } else { Held::Moving { at, turn: doll.turn, pelvis } }
    }

    /// Poses soldier `key`, `time` seconds into the clip of getting up that `locals` hold: the clip starts
    /// where the body lies, not where the server has the soldier, and is carried there over the whole of
    /// it, so the body does not slide along the ground as it begins; and it is eased out of how the
    /// ragdoll left it (`ease`, whose arguments these are).
    #[allow(clippy::too_many_arguments)]
    pub fn get_up(&mut self, key: u32, time: f64, carriage: &Carriage, posing: &mut Posing, at: [f64; 3], turn: [f64; 4], locals: &mut [Local]) {
        let Some(risen) = self.risen.get_mut(&key) else { return };
        let Some(lay) = carriage.driven.iter().position(|&(joint, _)| joint == carriage.hips).map(|k| &risen.from[k]) else { return };
        posing.load(locals);
        posing.place(at, turn);
        let mut hips = from_singles(&posing.world(carriage.hips));
        // One not drawn as it began is up where the server has it.
        let begun = time < f64::from(GETUP_BLEND);
        let [x, z] = *risen.aside.get_or_insert_with(|| if begun { [lay[12] - hips[12], lay[14] - hips[14]] } else { [0.0; 2] });
        let k = (time * f64::from(TICK_RATE) / f64::from(GETUP_TICKS)).min(1.0);
        let left = 1.0 - k * k * (3.0 - 2.0 * k);
        hips[12] += x * left;
        hips[14] += z * left;
        posing.set_world(carriage.hips, &hips);
        posing.store(locals);
        self.ease(key, time, carriage, posing, at, turn, locals);
    }

    /// Eases figure `key`, just up from a ragdoll and posed by its clips as `locals` with its model at
    /// `at` turned by `turn`, out of how the ragdoll left it, `time` seconds after it was let go: all of
    /// it at first, none of it `GETUP_BLEND` later. Each joint the ragdoll drove goes from where it was
    /// left towards where the clips put it in the world.
    #[allow(clippy::too_many_arguments)]
    pub fn ease(&self, key: u32, time: f64, carriage: &Carriage, posing: &mut Posing, at: [f64; 3], turn: [f64; 4], locals: &mut [Local]) {
        let Some(risen) = self.risen.get(&key) else { return };
        let blend = f64::from(GETUP_BLEND);
        if time >= blend {
            return;
        }
        let k = time / blend;
        let ease = k * k * (3.0 - 2.0 * k);
        posing.load(locals);
        posing.place(at, turn);
        for ((joint, _), left) in carriage.driven.iter().zip(&risen.from) {
            let (was_at, was_q, _) = decompose_d(left);
            let (to_at, to_q, to_size) = decompose_d(&from_singles(&posing.world(*joint)));
            posing.set_world(*joint, &compose_d(lerp(was_at, to_at, ease), slerp(was_q, to_q, ease), to_size));
        }
        posing.store(locals);
    }

    /// One frame of a ragdoll that stays one: tethered while alive, free once dead, losing limbs and
    /// taking blows, and frozen once it lies still dead.
    fn carry(&mut self, at: usize, fallen: &Fallen) {
        let key = fallen.key;
        let doll = &mut self.dolls[at];
        let died = fallen.dead && !doll.dead;
        if died {
            // Died down: let go, to fall as it will.
            doll.dead = true;
            doll.since = self.frame;
        }
        let severed = fallen.lost & !doll.lost;
        doll.lost |= severed;
        if died {
            self.world.clear_target(key);
            self.note(Logged::Free { key });
        }
        if !fallen.dead {
            let target = fallen.at.map(|c| c as f32);
            self.world.set_target(key, target, [fallen.velocity[0] as f32, fallen.velocity[2] as f32]);
            self.note(Logged::Target { key, at: target.map(f64::from) });
        }
        if severed != 0 {
            self.world.sever(key, severed);
            self.note(Logged::Sever { key, limbs: severed });
        }
        if let Some((body, head)) = self.throws.remove(&key) {
            self.push(key, body, None);
            if head != [0.0; 3] {
                self.push(key, head, Some(HEAD));
            }
        }
        // Lying still a while (the sim's `REST_AFTER`): frozen as it lies.
        if fallen.dead && self.world.asleep(key) {
            self.note(Logged::Asleep { key });
            self.freeze(at);
        }
    }

    fn push(&mut self, key: u32, velocity: [f64; 3], part: Option<usize>) {
        let velocity = velocity.map(|v| v as f32);
        self.world.push(key, velocity, part);
        self.note(Logged::Push { key, velocity: velocity.map(f64::from), part });
    }

    /// Makes figure `fallen`'s ragdoll from the pose it was last drawn in. Whether it was made.
    fn spawn(&mut self, physics: Option<&Physics>, fallen: &Fallen, bodies: &mut dyn Bodies) -> bool {
        let key = fallen.key;
        let thrown = self.throws.remove(&key);
        let Some(Body { carriage, posing, locals, at, turn }) = bodies.body(key) else { return false };
        let Some(physics) = physics else { return false };
        posing.load(locals);
        posing.place(at, turn);
        let mut segments = [0.0f32; RAGDOLL_PARTS * RAGDOLL_SEGMENT_FLOATS];
        for (out, (from, to)) in segments.chunks_exact_mut(RAGDOLL_SEGMENT_FLOATS).zip(carriage.ends) {
            let start = posing.world(from);
            let end = match to {
                Some(to) => {
                    let m = posing.world(to);
                    [m[12], m[13], m[14]]
                }
                None => apply_d(&from_singles(&start), [0.0, carriage.head_length, 0.0]).map(|c| c as f32),
            };
            out.copy_from_slice(&[start[12], start[13], start[14], end[0], end[1], end[2]]);
        }
        // The model's right is its -x, and it faces +z.
        let model = posing.model_rotation();
        let side = rotate([-1.0, 0.0, 0.0], model);
        let velocity = match thrown {
            Some((body, _)) => [fallen.velocity[0] + body[0], fallen.velocity[1] + body[1], fallen.velocity[2] + body[2]],
            None => fallen.velocity,
        };
        // Head over heels the way it was thrown: about the level line across the throw.
        let level = hypot(&[velocity[0], velocity[2]]);
        let spin_per = f64::from(SPIN_PER_SPEED).min(f64::from(SPIN_MOST) / level.max(1e-3));
        let spin = if level > 1e-3 { [velocity[2] * spin_per, 0.0, -velocity[0] * spin_per] } else { [0.0; 3] };
        let (side_f, velocity_f, spin_f) = (side.map(|c| c as f32), velocity.map(|c| c as f32), spin.map(|c| c as f32));
        let made = self.world.spawn(physics, key, &segments, side_f, velocity_f, spin_f, fallen.lost);
        let posed = made && self.world.pose(key, &mut self.pose);
        if self.log.is_some() {
            self.note(Logged::Spawn { key, segments: segments.to_vec(), side: side_f.map(f64::from), velocity: velocity_f.map(f64::from), spin: spin_f.map(f64::from), lost: fallen.lost, made });
        }
        if !made {
            return false;
        }
        if !posed {
            self.remove_world(key);
            return false;
        }
        if fallen.dead {
            self.world.clear_target(key);
            self.note(Logged::Free { key });
        } else {
            let target = fallen.at.map(|c| c as f32);
            self.world.set_target(key, target, [fallen.velocity[0] as f32, fallen.velocity[2] as f32]);
            self.note(Logged::Target { key, at: target.map(f64::from) });
        }
        if let Some((_, head)) = thrown {
            self.push(key, head, Some(HEAD));
        }
        let mut offsets = [[0.0; 16]; DRIVEN_COUNT];
        for (offset, (joint, part)) in offsets.iter_mut().zip(carriage.driven) {
            *offset = multiply_d(&invert_d(&part_d(&self.pose, part)), &from_singles(&posing.world(joint)));
        }
        // Which way the chest faces, as the chest sees it: whether it lands on its back or its belly.
        let chest = posing.world_rotation(carriage.chest);
        let front = rotate(rotate([0.0, 0.0, 1.0], model), back(chest));
        let frame = self.frame;
        self.dolls.push(Doll { key, dead: fallen.dead, lost: fallen.lost, since: frame, made: frame, at, turn, locals: locals.to_vec(), offsets, front });
        self.lying.remove(&key);
        self.risen.remove(&key);
        true
    }

    /// Freezes the body of doll `at` as it lies, as it was last drawn.
    fn freeze(&mut self, at: usize) {
        let doll = self.dolls.remove(at);
        self.remove_world(doll.key);
        self.lying.insert(doll.key, Lying { at: doll.at, turn: doll.turn, locals: doll.locals });
    }

    /// Lets doll `at` go: alive (`rise`), it gets up off its back or its belly, whichever it lies on,
    /// facing the way its body lies, easing out of the pose the ragdoll left.
    fn drop(&mut self, at: usize, rise: bool, bodies: &mut dyn Bodies) {
        let doll = self.dolls.remove(at);
        self.remove_world(doll.key);
        if !rise {
            return;
        }
        let Some(Body { carriage, posing, .. }) = bodies.body(doll.key) else { return };
        posing.load(&doll.locals);
        posing.place(doll.at, doll.turn);
        let from = carriage.driven.map(|(joint, _)| from_singles(&posing.world(joint)));
        let back = rotate(doll.front, posing.world_rotation(carriage.chest))[1] > 0.0;
        let (head, hips) = (posing.world_position(carriage.head), posing.world_position(carriage.hips));
        // On its back the clip starts with the head behind it; on its belly, ahead.
        let sign = if back { -1.0 } else { 1.0 };
        let along = [(head[0] - hips[0]) * sign, (head[2] - hips[2]) * sign];
        let yaw = (along[0] * along[0] + along[1] * along[1] > 1e-4).then(|| (-along[0]).atan2(-along[1]));
        self.risen.insert(doll.key, Risen { from, clock: 0.0, aside: None });
        self.rises.push(Rise { key: doll.key, back, yaw });
    }

    /// Figure `key` dead with no ragdoll to come: laid by its gait.
    fn lay(&mut self, key: u32) {
        if self.laid.insert(key) {
            self.to_lay.push(key);
        }
    }

    fn remove_doll(&mut self, key: u32) {
        if let Some(at) = self.dolls.iter().position(|doll| doll.key == key) {
            self.dolls.remove(at);
            self.remove_world(key);
        }
    }

    fn remove_world(&mut self, key: u32) {
        self.world.remove(key);
        self.note(Logged::Remove { key });
    }
}

#[cfg(test)]
mod tests;
