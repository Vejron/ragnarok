//! What makes a soldier near the camera move like a body rather than play its clips (PEOPLE.md),
//! laid on its gait's pose for its own bones. Both clients lay it: the browser through `sim-wasm`'s
//! `People`, the Quest through `quest/figures.rs`.
//!
//! - `Inertia` takes out a jump in the pose (a clip snapped in) by easing out of the pose last drawn.
//! - `Sway` is the head nodding as the hips start, stop and bob.
//! - `Feet` stands the feet on the ground under them, lowering the hips onto the lower planted foot,
//!   tips each planted foot to the slope, and holds a planted foot still until it lifts.
//! - The level (`level`) lays a gun held ready before its own eyes along the look.
//! - The kick (`kick`) drives the right hand back along the gun as it fires.
//! - The hold (`Hold`) brings both hands to the weapon, where the clips have it, and closes them on it.
//!
//! It is the port of the browser's layer in TypeScript (`render/ik.ts`'s `Feet`, `Grip`, `ArmKick`,
//! `Inertia` and `Sway`, laid by `Character.layOn`, `swayHead`, `fitFeet`, `kickArm` and `holdGrip`),
//! which a parity spec held it to frame by frame, every joint within 6e-8, before the TypeScript was
//! deleted; "the browser's" below names what each part followed there.
//!
//! Everything works on world rotations taken from the joints' world matrices (`Posing`), so it holds
//! whatever the joints' own axes are. It is worked as the browser worked it, to the bit where it can be:
//! in double precision, with each matrix kept in singles as the engine's `Float32Array`s keep them, and
//! the inertia's stores in singles as its own were. `Math.min`, `Math.max` and `Math.hypot` are the
//! browser's own (`jmin`, `jmax`, `hypot`), which keep a NaN where Rust's would drop it. The ground is
//! NaN where it is not known: under the body it fades the feet out, and under or round a foot it is
//! taken as level with where the clip stands it. Nothing here allocates once made.

use super::gait::{Figure, News, Op};
use looks::figure::WEAPONS;
use rig::{Local, Rig};
use shared::protocol::{LIMB_ARM_L, LIMB_ARM_R, LIMB_LEG_L, LIMB_LEG_R};

/// Within this far of the camera, metres (a scope's zoom counting as near), a soldier gets the layer:
/// as the browser's `LAYER_RANGE` in `character.ts`, which decides it.
pub const LAYER_RANGE: f64 = 40.0;

/// A point or a direction in the world, metres, in double precision, as the engine's `Vector3`.
pub(super) type V3 = [f64; 3];
/// A turn, x, y, z, w, in double precision, as the engine's `Quaternion`.
pub(super) type Q = [f64; 4];
/// A 4 × 4 matrix, a column after the other, in singles, as the engine's `mat4` (a node's `matrix`
/// and `matrixWorld`).
pub(super) type M = [f32; 16];

pub(super) const NONE: Q = [0.0, 0.0, 0.0, 1.0];
const UP: V3 = [0.0, 1.0, 0.0];
const M_IDENTITY: M = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
/// The model's x, y and z, which an op's turn is about.
const AXES: [V3; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
const EPS: f64 = 1e-6;

// The browser's sums, which keep a NaN.

/// `Math.min`: NaN if either is.
fn jmin(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a < b {
        a
    } else {
        b
    }
}

/// `Math.max`: NaN if either is.
fn jmax(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a > b {
        a
    } else {
        b
    }
}

/// `v` kept between `lo` and `hi`, as the browser's `clamp` in `ik.ts`: NaN stays NaN.
fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    jmin(hi, jmax(lo, v))
}

fn smoothstep(a: f64, b: f64, v: f64) -> f64 {
    let t = clamp((v - a) / (b - a), 0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Moves `value` towards `target`, `rate` of the way per second, frame-rate independent.
fn chase(value: f64, target: f64, rate: f64, dt: f64) -> f64 {
    value + (target - value) * (1.0 - (-rate * dt).exp())
}

/// The ground's height `h`, or `level` where it is not known (NaN: its tile not loaded yet).
fn known(h: f64, level: f64) -> f64 {
    if h.is_nan() { level } else { h }
}

/// `x || 1`: 1 for 0 and NaN.
fn or_one(x: f64) -> f64 {
    if x == 0.0 || x.is_nan() { 1.0 } else { x }
}

/// `Math.hypot` as V8 works it out (its `MathHypot` builtin): scaled by the largest, summed with Kahan's
/// compensation.
pub(super) fn hypot(values: &[f64]) -> f64 {
    let (mut max, mut nan) = (0.0f64, false);
    for &v in values {
        if v.is_nan() {
            nan = true;
        } else if v.abs() > max {
            max = v.abs();
        }
    }
    if max == f64::INFINITY {
        return f64::INFINITY;
    }
    if nan {
        return f64::NAN;
    }
    if max == 0.0 {
        return 0.0;
    }
    let (mut sum, mut compensation) = (0.0f64, 0.0f64);
    for &v in values {
        let n = v.abs() / max;
        let summand = n * n - compensation;
        let preliminary = sum + summand;
        compensation = (preliminary - sum) - summand;
        sum = preliminary;
    }
    sum.sqrt() * max
}

// The engine's `Vector3` and `Quaternion` (`engine/src/math/linear.ts`), each as it is written there.

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn length_sq(v: V3) -> f64 {
    v[0] * v[0] + v[1] * v[1] + v[2] * v[2]
}

fn length(v: V3) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

/// `a.distanceTo(b)`.
fn distance(a: V3, b: V3) -> f64 {
    let (dx, dy, dz) = (a[0] - b[0], a[1] - b[1], a[2] - b[2]);
    (dx * dx + dy * dy + dz * dz).sqrt()
}

/// `normalize()`: times one over its length, or as it is with none (a NaN stays NaN).
fn normalize(v: V3) -> V3 {
    let s = 1.0 / or_one(length(v));
    [v[0] * s, v[1] * s, v[2] * s]
}

/// `addScaledVector(by, s)`.
fn add_scaled(v: V3, by: V3, s: f64) -> V3 {
    [v[0] + by[0] * s, v[1] + by[1] * s, v[2] + by[2] * s]
}

fn cross(a: V3, b: V3) -> V3 {
    let ([ax, ay, az], [bx, by, bz]) = (a, b);
    [ay * bz - az * by, az * bx - ax * bz, ax * by - ay * bx]
}

/// `v.applyQuaternion(q)`.
pub(super) fn rotate(v: V3, [qx, qy, qz, qw]: Q) -> V3 {
    let [vx, vy, vz] = v;
    let tx = 2.0 * (qy * vz - qz * vy);
    let ty = 2.0 * (qz * vx - qx * vz);
    let tz = 2.0 * (qx * vy - qy * vx);
    [vx + qw * tx + qy * tz - qz * ty, vy + qw * ty + qz * tx - qx * tz, vz + qw * tz + qx * ty - qy * tx]
}

/// `a` times `b`: `b` first, as `multiplyQuaternions`.
fn times(a: Q, b: Q) -> Q {
    let [ax, ay, az, aw] = a;
    let [bx, by, bz, bw] = b;
    [
        ax * bw + aw * bx + ay * bz - az * by,
        ay * bw + aw * by + az * bx - ax * bz,
        az * bw + aw * bz + ax * by - ay * bx,
        aw * bw - ax * bx - ay * by - az * bz,
    ]
}

/// The turn back: the conjugate, as `invert`.
pub(super) fn back([x, y, z, w]: Q) -> Q {
    [-x, -y, -z, w]
}

fn dot4(a: Q, b: Q) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3]
}

/// `setFromAxisAngle(axis, angle)`.
fn about(axis: V3, angle: f64) -> Q {
    let half = angle / 2.0;
    let s = half.sin();
    [axis[0] * s, axis[1] * s, axis[2] * s, half.cos()]
}

/// `Quaternion.normalize()`: none for no length at all, times one over its length else.
fn normalize_q(q: Q) -> Q {
    let l = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if l == 0.0 {
        return NONE;
    }
    let s = 1.0 / l;
    [q[0] * s, q[1] * s, q[2] * s, q[3] * s]
}

/// `setFromUnitVectors(from, to)`: the shortest turn taking unit `from` to unit `to`.
fn between(from: V3, to: V3) -> Q {
    let r = from[0] * to[0] + from[1] * to[1] + from[2] * to[2] + 1.0;
    if r < f64::EPSILON {
        if from[0].abs() > from[2].abs() {
            return normalize_q([-from[1], from[0], 0.0, 0.0]);
        }
        return normalize_q([0.0, -from[2], from[1], 0.0]);
    }
    normalize_q([from[1] * to[2] - from[2] * to[1], from[2] * to[0] - from[0] * to[2], from[0] * to[1] - from[1] * to[0], r])
}

/// `a.slerp(b, t)`: `t` of the way from `a` to `b`, the short way round; nearly one turn, a normalised lerp.
pub(super) fn slerp(a: Q, b: Q, t: f64) -> Q {
    let [mut qx, mut qy, mut qz, mut qw] = b;
    let mut cos = dot4(a, b);
    if cos < 0.0 {
        qx = -qx;
        qy = -qy;
        qz = -qz;
        qw = -qw;
        cos = -cos;
    }
    let (mut ka, mut kb) = (1.0 - t, t);
    if cos < 0.9995 {
        let theta = cos.acos();
        let sin = theta.sin();
        ka = (ka * theta).sin() / sin;
        kb = (kb * theta).sin() / sin;
        return [a[0] * ka + qx * kb, a[1] * ka + qy * kb, a[2] * ka + qz * kb, a[3] * ka + qw * kb];
    }
    normalize_q([a[0] * ka + qx * kb, a[1] * ka + qy * kb, a[2] * ka + qz * kb, a[3] * ka + qw * kb])
}

// The engine's `mat4`, whose results are singles worked out in doubles.

/// `mat4.compose`: moved by `t`, turned by `q`, scaled by `s`.
fn compose(t: V3, q: Q, s: V3) -> M {
    let [qx, qy, qz, qw] = q;
    let (x2, y2, z2) = (qx + qx, qy + qy, qz + qz);
    let (xx, xy, xz) = (qx * x2, qx * y2, qx * z2);
    let (yy, yz, zz) = (qy * y2, qy * z2, qz * z2);
    let (wx, wy, wz) = (qw * x2, qw * y2, qw * z2);
    let [sx, sy, sz] = s;
    [
        ((1.0 - (yy + zz)) * sx) as f32,
        ((xy + wz) * sx) as f32,
        ((xz - wy) * sx) as f32,
        0.0,
        ((xy - wz) * sy) as f32,
        ((1.0 - (xx + zz)) * sy) as f32,
        ((yz + wx) * sy) as f32,
        0.0,
        ((xz + wy) * sz) as f32,
        ((yz - wx) * sz) as f32,
        ((1.0 - (xx + yy)) * sz) as f32,
        0.0,
        t[0] as f32,
        t[1] as f32,
        t[2] as f32,
        1.0,
    ]
}

/// `mat4.multiply`: `a` times `b`, `b` first, each sum in the engine's order.
fn multiply(a: &M, b: &M) -> M {
    let a = a.map(f64::from);
    let mut out = [0.0; 16];
    for c in 0..4 {
        let (b0, b1, b2, b3) = (f64::from(b[c * 4]), f64::from(b[c * 4 + 1]), f64::from(b[c * 4 + 2]), f64::from(b[c * 4 + 3]));
        for r in 0..4 {
            out[c * 4 + r] = (a[r] * b0 + a[4 + r] * b1 + a[8 + r] * b2 + a[12 + r] * b3) as f32;
        }
    }
    out
}

/// The turn of column-major matrix `m`, its scale taken out, as the browser's `rotationOf`.
fn rotation_of(m: &M) -> Q {
    let e = |i: usize| f64::from(m[i]);
    let sx = or_one(hypot(&[e(0), e(1), e(2)]));
    let sy = or_one(hypot(&[e(4), e(5), e(6)]));
    let sz = or_one(hypot(&[e(8), e(9), e(10)]));
    let (m00, m10, m20) = (e(0) / sx, e(1) / sx, e(2) / sx);
    let (m01, m11, m21) = (e(4) / sy, e(5) / sy, e(6) / sy);
    let (m02, m12, m22) = (e(8) / sz, e(9) / sz, e(10) / sz);
    let trace = m00 + m11 + m22;
    if trace > 0.0 {
        let s = 0.5 / (trace + 1.0).sqrt();
        return [(m21 - m12) * s, (m02 - m20) * s, (m10 - m01) * s, 0.25 / s];
    }
    if m00 > m11 && m00 > m22 {
        let s = 2.0 * (1.0 + m00 - m11 - m22).sqrt();
        return [0.25 * s, (m01 + m10) / s, (m02 + m20) / s, (m21 - m12) / s];
    }
    if m11 > m22 {
        let s = 2.0 * (1.0 + m11 - m00 - m22).sqrt();
        return [(m01 + m10) / s, 0.25 * s, (m12 + m21) / s, (m02 - m20) / s];
    }
    let s = 2.0 * (1.0 + m22 - m00 - m11).sqrt();
    [(m02 + m20) / s, (m12 + m21) / s, 0.25 * s, (m10 - m01) / s]
}

/// Solves a two-bone chain (thigh and shin, upper arm and forearm) through joints `a`, `b` and `c` so
/// its end reaches `target`, as far as the bones reach, as the browser's `twoBone`: the turns in world
/// axes that the root bone takes (about the root joint) and the middle one takes before it (about the
/// middle joint), root first. The chain bends the way it bends already, or towards `bend` when it is
/// straight. All points are in the world.
fn two_bone(a: V3, b: V3, c: V3, target: V3, bend: V3) -> (Q, Q) {
    let lab = distance(a, b);
    let lcb = distance(b, c);
    let lat = clamp(distance(a, target), EPS, lab + lcb - 1e-4);
    let ac = normalize(sub(c, a));
    let ab = normalize(sub(b, a));
    let ba = [-ab[0], -ab[1], -ab[2]];
    let bc = normalize(sub(c, b));
    let at = normalize(sub(target, a));
    let ac_ab0 = clamp(dot(ac, ab), -1.0, 1.0).acos();
    let ba_bc0 = clamp(dot(ba, bc), -1.0, 1.0).acos();
    let ac_at0 = clamp(dot(ac, at), -1.0, 1.0).acos();
    let ac_ab1 = clamp((lcb * lcb - lab * lab - lat * lat) / (-2.0 * lab * lat), -1.0, 1.0).acos();
    let ba_bc1 = clamp((lat * lat - lab * lab - lcb * lcb) / (-2.0 * lab * lcb), -1.0, 1.0).acos();
    // The plane the chain bends in, and the one that swings it onto the target.
    let mut axis0 = cross(ac, ab);
    if length_sq(axis0) < 1e-8 {
        axis0 = cross(ac, bend);
    }
    let axis0 = normalize(axis0);
    let mid = about(axis0, ba_bc1 - ba_bc0);
    let mut root = about(axis0, ac_ab1 - ac_ab0);
    let axis1 = cross(ac, at);
    if length_sq(axis1) > 1e-10 {
        root = times(about(normalize(axis1), ac_at0), root);
    }
    (root, mid)
}

/// A joint's place in its parent, in double precision, as the engine's node holds it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Bone {
    t: V3,
    q: Q,
    s: V3,
}

/// A pose being laid on, one soldier at a time, with each joint's place in the world worked out as the
/// engine's nodes work theirs out: the soldier's model (`object`, placed in the world, under the crowd's
/// root, which never moves) above what is above the skeleton in the file (`Rig::base`) above the
/// joints, each matrix composed and multiplied in singles (`compose`, `multiply`), and only again once
/// it, or something above it, has changed. Made once by `Ik::posing` and used for every soldier.
#[derive(Clone, Debug)]
pub struct Posing {
    parents: Vec<Option<usize>>,
    /// What is above the skeleton, as a matrix and as its turn (`turns::turn_of`).
    base: M,
    above: Q,
    bones: Vec<Bone>,
    local: Vec<M>,
    world: Vec<M>,
    /// When each joint was last written, when its `local` was made from it, and the newest write along
    /// its chain when its `world` was made: a clock that only goes up.
    changed: Vec<u64>,
    composed: Vec<u64>,
    computed: Vec<u64>,
    clock: u64,
    /// Where the model stands in the world, metres, and how it is turned; when it was last moved, and
    /// as of when `armature` was made from it.
    model_t: V3,
    model_q: Q,
    model_changed: u64,
    model_computed: u64,
    /// The world matrix of what is above the skeleton (`Armature.001`, its roots' parent).
    armature: M,
}

impl Posing {
    fn new(parents: &[Option<usize>], base: M, above: Q) -> Self {
        let n = parents.len();
        let rest = Bone { t: [0.0; 3], q: NONE, s: [1.0; 3] };
        Self {
            parents: parents.to_vec(),
            base,
            above,
            bones: vec![rest; n],
            local: vec![M_IDENTITY; n],
            world: vec![M_IDENTITY; n],
            changed: vec![1; n],
            composed: vec![0; n],
            computed: vec![0; n],
            clock: 1,
            model_t: [0.0; 3],
            model_q: NONE,
            model_changed: 1,
            model_computed: 0,
            armature: M_IDENTITY,
        }
    }

    fn tick(&mut self) -> u64 {
        self.clock += 1;
        self.clock
    }

    /// Puts `pose` on the joints, as the browser puts the WASM's locals on its bones.
    pub fn load(&mut self, pose: &[Local]) {
        let now = self.tick();
        for (j, local) in pose.iter().enumerate().take(self.bones.len()) {
            self.bones[j] = Bone { t: local.translation.map(f64::from), q: local.rotation.map(f64::from), s: local.scale.map(f64::from) };
            self.changed[j] = now;
        }
    }

    /// The joints' places, each kept as a single, into `pose`.
    pub fn store(&self, pose: &mut [Local]) {
        for (bone, local) in self.bones.iter().zip(pose.iter_mut()) {
            *local = Local { translation: bone.t.map(|x| x as f32), rotation: bone.q.map(|x| x as f32), scale: bone.s.map(|x| x as f32) };
        }
    }

    fn set_q(&mut self, j: usize, q: Q) {
        self.bones[j].q = q;
        self.changed[j] = self.tick();
    }

    fn set_t(&mut self, j: usize, t: V3) {
        self.bones[j].t = t;
        self.changed[j] = self.tick();
    }

    fn set_s(&mut self, j: usize, s: V3) {
        self.bones[j].s = s;
        self.changed[j] = self.tick();
    }

    /// Stands the model at `t` in the world, turned by `q`.
    pub fn place(&mut self, t: V3, q: Q) {
        self.model_t = t;
        self.model_q = q;
        self.model_changed = self.tick();
    }

    /// Raises the model by `dy`, metres (`object.position.y += dy`).
    fn raise(&mut self, dy: f64) {
        self.model_t[1] += dy;
        self.model_changed = self.tick();
    }

    /// Brings the armature's world matrix up to date; the newest write above the skeleton.
    fn refresh_model(&mut self) -> u64 {
        if self.model_computed != self.model_changed {
            // The crowd's root, under the scene, is where the world is: the model's world is its own matrix
            // times the identity, as the engine multiplies it.
            let model = multiply(&M_IDENTITY, &compose(self.model_t, self.model_q, [1.0; 3]));
            self.armature = multiply(&model, &self.base);
            self.model_computed = self.model_changed;
        }
        self.model_changed
    }

    /// Brings joint `j`'s world matrix up to date, and those above it; the newest write along its chain.
    fn refresh(&mut self, j: usize) -> u64 {
        let up = match self.parents[j] {
            Some(parent) => self.refresh(parent),
            None => self.refresh_model(),
        };
        let newest = up.max(self.changed[j]);
        if self.computed[j] != newest {
            if self.composed[j] != self.changed[j] {
                let bone = self.bones[j];
                self.local[j] = compose(bone.t, bone.q, bone.s);
                self.composed[j] = self.changed[j];
            }
            let parent = match self.parents[j] {
                Some(parent) => self.world[parent],
                None => self.armature,
            };
            self.world[j] = multiply(&parent, &self.local[j]);
            self.computed[j] = newest;
        }
        newest
    }

    /// Where joint `j` is in the world, metres (`getWorldPosition`): singles, as the engine keeps them.
    pub fn world_position(&mut self, j: usize) -> [f64; 3] {
        self.refresh(j);
        let m = &self.world[j];
        [f64::from(m[12]), f64::from(m[13]), f64::from(m[14])]
    }

    /// How joint `j` is turned in the world, x, y, z, w (`worldRotation`).
    pub fn world_rotation(&mut self, j: usize) -> [f64; 4] {
        self.refresh(j);
        rotation_of(&self.world[j])
    }

    /// Joint `j`'s matrix in the world (`matrixWorld`), in singles as the engine keeps it.
    pub fn world(&mut self, j: usize) -> M {
        self.refresh(j);
        self.world[j]
    }

    /// Where the model stands in the world, metres, and how it is turned, as last placed.
    pub fn model_place(&self) -> (V3, Q) {
        (self.model_t, self.model_q)
    }

    /// How the model itself is turned in the world (`worldRotation(object)`): from its matrix, in singles.
    pub fn model_rotation(&self) -> Q {
        rotation_of(&multiply(&M_IDENTITY, &compose(self.model_t, self.model_q, [1.0; 3])))
    }

    /// The world matrix of joint `j`'s parent, in singles: what is above the skeleton for a root.
    fn parent_world(&mut self, j: usize) -> M {
        match self.parents[j] {
            Some(parent) => {
                self.refresh(parent);
                self.world[parent]
            }
            None => {
                self.refresh_model();
                self.armature
            }
        }
    }

    /// Gives joint `j` the world matrix `world`, keeping its scale, as the browser's `setWorld` did: the
    /// parent's world inverted and times `world` in double precision (the engine's `Matrix4`), taken
    /// apart, and its place and turn set from that.
    pub fn set_world(&mut self, j: usize, world: &super::ragdoll::D) {
        use super::ragdoll::{decompose_d, from_singles, invert_d, multiply_d};
        let parent = invert_d(&from_singles(&self.parent_world(j)));
        let (t, q, _) = decompose_d(&multiply_d(&parent, world));
        self.set_t(j, t);
        self.set_q(j, q);
    }

    /// How the parent of joint `j` is turned in the world: what is above the skeleton for a root.
    fn parent_rotation(&mut self, j: usize) -> Q {
        match self.parents[j] {
            Some(parent) => self.world_rotation(parent),
            None => {
                self.refresh_model();
                rotation_of(&self.armature)
            }
        }
    }

    /// Turns joint `j` by `delta`, a turn in world axes about its own joint, as the browser's `turnWorld`.
    fn turn_world(&mut self, j: usize, delta: Q) {
        let parent = self.parent_rotation(j);
        // In the parent's axes the turn is P⁻¹ D P, and it goes on before the joint's own turn.
        let local = times(times(back(parent), delta), parent);
        self.set_q(j, times(local, self.bones[j].q));
    }

    /// Gives joint `j` the world turn `rotation`, whatever its parent's.
    fn set_world_rotation(&mut self, j: usize, rotation: Q) {
        let parent = self.parent_rotation(j);
        self.set_q(j, times(back(parent), rotation));
    }

    /// Turns joint `j` by `angle` radians about `axis` in the model's frame (x bends it forward and back,
    /// y turns it), as the browser's `turnBone` did: by the joints' turns alone, their scales and the
    /// matrices playing no part. `turns::turn` without keeping each turn as a single.
    fn turn(&mut self, j: usize, angle: f64, axis: V3) {
        let mut parent = NONE;
        let mut up = self.parents[j];
        while let Some(at) = up {
            parent = times(self.bones[at].q, parent);
            up = self.parents[at];
        }
        parent = times(self.above, parent);
        let axis = rotate(axis, back(parent));
        self.set_q(j, times(about(axis, angle), self.bones[j].q));
    }

    /// `turn`, unless the joint is missing or the angle too small to see, 1e-4 rad.
    fn turn_seen(&mut self, j: Option<usize>, angle: f64, axis: V3) {
        let Some(j) = j else { return };
        if angle.abs() < 1e-4 {
            return;
        }
        self.turn(j, angle, axis);
    }
}

/// A pose that turns a bone this far in a frame, radians, has jumped rather than moved (at least, or
/// this many radians a second).
const SNAP_ANGLE: f64 = 0.5;
const SNAP_SPEED: f64 = 14.0;
/// And one that moves the hips this far in a frame, metres.
const SNAP_MOVE: f64 = 0.12;
/// How quickly a jump eases out, per second: the critically damped ease `(1 + kt) e^(-kt)`, half gone
/// in about 0.1 s.
const EASE_RATE: f64 = 17.0;
/// The most joints the inertia smooths (`INERTIA_BONES`), and whose places it smooths too.
const SMOOTHED: usize = 20;
const MOVED: usize = 2;
/// The joints the clips' pose is smoothed over when it jumps (`Inertia`): the body, not the fingers.
const INERTIA_BONES: [&str; SMOOTHED] = [
    "hips",
    "pelvis",
    "spine",
    "chest",
    "neck",
    "head",
    "clavicle_L",
    "upper_arm_L",
    "forearm_L",
    "hand_L",
    "thigh_L",
    "shin_L",
    "foot_L",
    "clavicle_R",
    "upper_arm_R",
    "forearm_R",
    "hand_R",
    "thigh_R",
    "shin_R",
    "foot_R",
];

/// Takes the pops out of the clips: where the sampled pose jumps from one
/// frame to the next (a clip snapped in, getting up, climbing into a seat), the difference from the
/// pose last drawn is kept and eased away, so the body moves through it instead of teleporting. It
/// runs on the clips' pose, before anything is added to it.
#[derive(Clone, Debug)]
struct Inertia {
    /// The turns, and the places of the joints the clips move, that the clips last gave and that were
    /// last drawn; and the offsets being eased out. Singles, as the browser's `Float32Array`s.
    sampled: [f32; SMOOTHED * 4],
    last: [f32; SMOOTHED * 4],
    offset: [f32; SMOOTHED * 4],
    sampled_at: [f32; MOVED * 3],
    last_at: [f32; MOVED * 3],
    offset_at: [f32; MOVED * 3],
    has: bool,
    /// Told to ease the next pose out of the last, however little it jumps (`trigger`).
    forced: bool,
    /// Seconds since the last jump.
    age: f64,
}

impl Default for Inertia {
    fn default() -> Self {
        Self {
            sampled: [0.0; SMOOTHED * 4],
            last: [0.0; SMOOTHED * 4],
            offset: [0.0; SMOOTHED * 4],
            sampled_at: [0.0; MOVED * 3],
            last_at: [0.0; MOVED * 3],
            offset_at: [0.0; MOVED * 3],
            has: false,
            forced: false,
            age: f64::INFINITY,
        }
    }
}

impl Inertia {
    /// Whether it is easing out of a jump now.
    fn easing(&self) -> bool {
        self.age < 4.0 / EASE_RATE
    }

    /// The clips switched at once: the next pose is eased out of the last drawn, however little it jumps.
    fn trigger(&mut self) {
        self.forced = true;
    }

    /// Forgets the last pose: the next one is not a jump from it (a ragdoll had the bones, or it was not drawn).
    fn forget(&mut self) {
        self.has = false;
        self.age = f64::INFINITY;
    }

    /// Smooths the clips' pose just put on `posing` over joints `bones`, and the places of `moved`,
    /// `dt` seconds after the last.
    fn apply(&mut self, posing: &mut Posing, bones: &[usize], moved: &[usize], dt: f64) {
        let bones = &bones[..bones.len().min(SMOOTHED)];
        let moved = &moved[..moved.len().min(MOVED)];
        let f = |x: f32| f64::from(x);
        if self.has {
            // A jump is told from the clips' own pose frame to frame; what is eased out is the drawn pose's.
            let mut worst = 0.0;
            for (i, &b) in bones.iter().enumerate() {
                let q = posing.bones[b].q;
                let s = &self.sampled[i * 4..i * 4 + 4];
                let dot = (q[0] * f(s[0]) + q[1] * f(s[1]) + q[2] * f(s[2]) + q[3] * f(s[3])).abs();
                worst = jmax(worst, 2.0 * jmin(1.0, dot).acos());
            }
            let mut most = 0.0;
            for (i, &b) in moved.iter().enumerate() {
                let p = posing.bones[b].t;
                let s = &self.sampled_at[i * 3..i * 3 + 3];
                most = jmax(most, hypot(&[p[0] - f(s[0]), p[1] - f(s[1]), p[2] - f(s[2])]));
            }
            if self.forced || worst > jmax(SNAP_ANGLE, SNAP_SPEED * dt) || most > jmax(SNAP_MOVE, 2.0 * dt) {
                // A jump: keep what it jumped by, the drawn pose against the new one, to ease out.
                for (i, &b) in bones.iter().enumerate() {
                    let q = back(posing.bones[b].q);
                    let l = &self.last[i * 4..i * 4 + 4];
                    let mut o = times([f(l[0]), f(l[1]), f(l[2]), f(l[3])], q);
                    if o[3] < 0.0 {
                        o = [-o[0], -o[1], -o[2], -o[3]];
                    }
                    kept(&mut self.offset[i * 4..], &o);
                }
                for (i, &b) in moved.iter().enumerate() {
                    let p = posing.bones[b].t;
                    for ((out, &last), p) in self.offset_at[i * 3..i * 3 + 3].iter_mut().zip(&self.last_at[i * 3..]).zip(p) {
                        *out = (f(last) - p) as f32;
                    }
                }
                self.age = 0.0;
            } else {
                self.age += dt;
            }
        }
        for (i, &b) in bones.iter().enumerate() {
            kept(&mut self.sampled[i * 4..], &posing.bones[b].q);
        }
        for (i, &b) in moved.iter().enumerate() {
            kept(&mut self.sampled_at[i * 3..], &posing.bones[b].t);
        }
        if self.age < 4.0 / EASE_RATE {
            let k = EASE_RATE * self.age;
            let left = (1.0 + k) * (-k).exp();
            for (i, &b) in bones.iter().enumerate() {
                let o = &self.offset[i * 4..i * 4 + 4];
                let q = slerp(NONE, [f(o[0]), f(o[1]), f(o[2]), f(o[3])], left);
                posing.set_q(b, times(q, posing.bones[b].q));
            }
            for (i, &b) in moved.iter().enumerate() {
                let p = posing.bones[b].t;
                let o = &self.offset_at[i * 3..i * 3 + 3];
                posing.set_t(b, [p[0] + f(o[0]) * left, p[1] + f(o[1]) * left, p[2] + f(o[2]) * left]);
            }
        }
        for (i, &b) in bones.iter().enumerate() {
            kept(&mut self.last[i * 4..], &posing.bones[b].q);
        }
        for (i, &b) in moved.iter().enumerate() {
            kept(&mut self.last_at[i * 3..], &posing.bones[b].t);
        }
        self.has = true;
        self.forced = false;
    }
}

/// `values` kept as singles at the start of `out`, as a `Float32Array` keeps what is written into it.
fn kept(out: &mut [f32], values: &[f64]) {
    for (out, &value) in out.iter_mut().zip(values) {
        *out = value as f32;
    }
}

/// The head's springs: how stiff and how damped (a little under critical, so it settles with a small
/// overshoot).
const SWAY_K: f64 = 110.0;
const SWAY_C: f64 = 13.0;
/// How far the head nods per m/s² the hips speed up or slow down, and rolls per m/s² sideways, radians.
const NOD_PER: f64 = 0.012;
const ROLL_PER: f64 = 0.01;
/// And dips per m/s² they bob, radians.
const BOB_PER: f64 = 0.004;
/// Accelerations past this are a teleport or a hit, not a stride, m/s².
const ACCEL_MAX: f64 = 25.0;
/// The furthest the head nods or rolls, radians.
const SWAY_MAX: f64 = 0.25;

/// The head and neck carried by the hips like a weight on a stalk: starting
/// off they tip back, stopping they nod on, each footfall's bob dips them a little, and they settle
/// with a small overshoot.
#[derive(Clone, Debug, Default)]
struct Sway {
    /// The head's nod (forward) and roll (to its right), radians, and how fast each goes, radians a second.
    nod: f64,
    roll: f64,
    nod_v: f64,
    roll_v: f64,
    /// Where the hips were last, metres, how fast they went, m/s, and how fast that changed, m/s².
    at: V3,
    velocity: V3,
    accel: V3,
    has: bool,
}

impl Sway {
    fn reset(&mut self) {
        (self.nod, self.roll, self.nod_v, self.roll_v) = (0.0, 0.0, 0.0, 0.0);
        self.has = false;
    }

    /// Steps the springs from the hips' world place `hips` this frame. `yaw` is where the body faces (0
    /// faces -z, as the game's yaw), and `on` how much of it shows.
    fn step(&mut self, hips: V3, yaw: f64, on: f64, dt: f64) {
        if dt <= 0.0 {
            return;
        }
        if !self.has {
            self.at = hips;
            self.velocity = [0.0; 3];
            self.has = true;
            return;
        }
        let vx = (hips[0] - self.at[0]) / dt;
        let vy = (hips[1] - self.at[1]) / dt;
        let vz = (hips[2] - self.at[2]) / dt;
        self.accel = [(vx - self.velocity[0]) / dt, (vy - self.velocity[1]) / dt, (vz - self.velocity[2]) / dt];
        self.velocity = [vx, vy, vz];
        self.at = hips;
        if length(self.accel) > ACCEL_MAX {
            let unit = normalize(self.accel);
            self.accel = [unit[0] * ACCEL_MAX, unit[1] * ACCEL_MAX, unit[2] * ACCEL_MAX];
        }
        // Into the body's frame: ahead is -z turned by `yaw`, its right +x turned likewise.
        let sin = yaw.sin();
        let cos = yaw.cos();
        let [ax, ay, az] = self.accel;
        let ahead = -(ax * sin + az * cos);
        let right = ax * cos - az * sin;
        // Speeding up leaves the head behind (a nod back); the bob's rise presses it down.
        let push_nod = (-ahead * NOD_PER + ay * BOB_PER) * on;
        let push_roll = -right * ROLL_PER * on;
        let n = jmax(1.0, (dt * 120.0).ceil());
        let h = dt / n;
        let mut i = 0.0;
        while i < n {
            self.nod_v += (-SWAY_K * (self.nod - push_nod) - SWAY_C * self.nod_v) * h;
            self.nod += self.nod_v * h;
            self.roll_v += (-SWAY_K * (self.roll - push_roll) - SWAY_C * self.roll_v) * h;
            self.roll += self.roll_v * h;
            i += 1.0;
        }
        self.nod = clamp(self.nod, -SWAY_MAX, SWAY_MAX);
        self.roll = clamp(self.roll, -SWAY_MAX, SWAY_MAX);
    }
}

/// How far a foot's ground may be from where the clip puts the feet before it is not the ground they
/// stand on, metres.
const ON_GROUND: f64 = 0.35;
/// The furthest a foot is raised or the hips lowered to meet the ground, metres.
const REACH: f64 = 0.45;
/// How high the ankle is over the sole standing flat, metres (`ANKLE_Z` in tools/character/dummy.py).
const ANKLE: f64 = 0.095;
/// A foot this far over standing flat is lifted, and from the lower one planted, metres.
const LIFTED: f64 = 0.1;
const PLANTED: f64 = 0.025;
/// The steepest a planted foot tips to the slope, radians.
const TIP_MAX: f64 = 0.5;
/// How far either side of a foot the slope is sampled, metres.
const SLOPE_STEP: f64 = 0.15;
/// A planted foot held this far from where the clip has it lets go, metres.
const LOCK_SLIP: f64 = 0.22;
/// How fast the clip carries a foot over the ground, m/s (its speed under the body and the body's own),
/// below which it may be planted and above which it is swinging however low it goes: a crouched stride
/// swings the foot forward a few centimetres off the ground, which by its height alone would be held and
/// let go again and again, in steps.
const FOOT_STILL: f64 = 0.6;
const FOOT_SWINGING: f64 = 1.2;
/// How fast a foot takes hold and lets go of where it was planted, and the hips follow the ground,
/// and the layer comes on and goes off, per second.
const LOCK_RATE: f64 = 30.0;
const UNLOCK_RATE: f64 = 9.0;
const DROP_RATE: f64 = 14.0;
const ON_RATE: f64 = 6.0;

/// What one leg's foot holds onto.
#[derive(Clone, Copy, Debug, Default)]
struct Leg {
    /// Where the foot was planted in the world, metres, whether it holds there, and how much (0 to 1).
    lock: V3,
    locked: bool,
    hold: f64,
    /// How much higher the ground is under the foot than where the clip stands it, metres.
    rise: f64,
    /// Where the clip had the foot last frame from the model's origin, metres, for how fast it goes.
    was: Option<V3>,
}

/// Stands the feet on the ground under them. The clips stand the body on the
/// flat; on a slope the hips drop onto the lower foot, each leg is solved onto its ground, and a planted
/// foot tips to the slope and holds where it came down until it lifts. Only the terrain is known here,
/// so the ground is trusted only where it is about where the clip stands the body: on a floor or a deck
/// the layer fades out.
#[derive(Clone, Debug, Default)]
struct Feet {
    /// Each leg's thigh, shin and foot, left then right; none unless both legs have all three.
    bones: Option<[[usize; 3]; 2]>,
    legs: [Leg; 2],
    /// How far the hips are lowered, metres, and how much of the layer is on (0 to 1).
    drop: f64,
    on: f64,
    /// The way the body faces in the world, for which way a straight knee bends.
    forward: V3,
}

impl Feet {
    /// Lets go of every foot and the ground: it is somewhere else now, or not standing.
    fn reset(&mut self) {
        self.drop = 0.0;
        self.on = 0.0;
        for leg in &mut self.legs {
            leg.locked = false;
            leg.hold = 0.0;
            leg.was = None;
        }
    }

    /// Fits the feet of the model on `posing` (posed and placed, its origin where the clip's feet stand)
    /// to `ground`. `wanted` is how much it should (0 off: in the air, lying, swimming, on skis), and
    /// `forward` the way the body faces in the world. How far it lowered the model, metres (what it
    /// added to its y).
    fn fit(&mut self, posing: &mut Posing, ground: &mut dyn FnMut(f64, f64) -> f64, wanted: f64, forward: V3, velocity: [f64; 2], dt: f64) -> f64 {
        let Some(bones) = self.bones else { return 0.0 };
        let [x, floor, z] = posing.model_t;
        // Off the terrain (a floor, a deck, a roof) nothing here knows where the ground is.
        let on_terrain = if (floor - ground(x, z)).abs() < ON_GROUND { 1.0 } else { 0.0 };
        self.on = chase(self.on, wanted * on_terrain, ON_RATE, dt);
        if self.on < 0.01 {
            self.reset();
            return 0.0;
        }
        // How much higher the ground is under each foot than where the clip stands it. The hips come down
        // for a foot that is down, not for one swinging out over lower ground. A ground not known under a
        // foot (its tile not loaded yet) is taken as level with where the clip stands it.
        let mut low = 0.0;
        for (leg, [_, _, foot]) in self.legs.iter_mut().zip(bones) {
            let ankle = posing.world_position(foot);
            leg.rise = clamp(known(ground(ankle[0], ankle[2]), floor) - floor, -REACH, REACH);
            let planted = 1.0 - smoothstep(PLANTED, LIFTED, ankle[1] - floor - ANKLE);
            low = jmin(low, leg.rise * planted);
        }
        self.drop = chase(self.drop, low, DROP_RATE, dt);
        // Never kept NaN (a chase keeps one for ever): whatever made it, the hips are let back up.
        if !self.drop.is_finite() {
            self.drop = 0.0;
        }
        let w = self.on;
        // The hips come down onto the lower foot, and every foot with them; each is then raised to its ground.
        let lowered = self.drop * w;
        posing.raise(lowered);
        self.forward = forward;
        for (side, leg) in bones.into_iter().enumerate() {
            self.fit_leg(side, leg, floor, posing, ground, velocity, dt);
        }
        lowered
    }

    #[allow(clippy::too_many_arguments)]
    fn fit_leg(&mut self, side: usize, [thigh, shin, foot]: [usize; 3], floor: f64, posing: &mut Posing, ground: &mut dyn FnMut(f64, f64) -> f64, velocity: [f64; 2], dt: f64) {
        let w = self.on;
        let raise = self.legs[side].rise - self.drop;
        let hip = posing.world_position(thigh);
        let knee = posing.world_position(shin);
        let ankle = posing.world_position(foot);
        let foot_world = posing.world_rotation(foot);
        // How far the clip has the foot off the flat it stands on: planted, or on its way up.
        let lift = ankle[1] - self.drop * w - floor - ANKLE;
        let planted = 1.0 - smoothstep(PLANTED, LIFTED, lift);
        let mut target = add_scaled(ankle, UP, raise * w);

        // A planted foot holds where it came down until it lifts or swings on, or until the body has gone
        // on without it.
        let leg = &mut self.legs[side];
        // Under the body, so a correction that moves the body at once is not taken for a swing.
        let under = sub(target, posing.model_t);
        let speed = match leg.was {
            Some(was) if dt > 0.0 => hypot(&[(under[0] - was[0]) / dt + velocity[0], (under[2] - was[2]) / dt + velocity[1]]),
            _ => 0.0,
        };
        leg.was = Some(under);
        let planted = planted * (1.0 - smoothstep(FOOT_STILL, FOOT_SWINGING, speed));
        if planted > 0.7 && !leg.locked {
            leg.locked = true;
            leg.lock = target;
        } else if leg.locked && (planted < 0.4 || hypot(&[leg.lock[0] - target[0], leg.lock[2] - target[2]]) > LOCK_SLIP) {
            leg.locked = false;
        }
        leg.hold = chase(leg.hold, if leg.locked { 1.0 } else { 0.0 }, if leg.locked { LOCK_RATE } else { UNLOCK_RATE }, dt);
        // Never further than a slip from where the clip has it: a body moved a long way at once (a
        // correction, a respawn) lets go at once rather than reaching back.
        let dx = leg.lock[0] - target[0];
        let dz = leg.lock[2] - target[2];
        let hold = leg.hold * w * jmin(1.0, LOCK_SLIP / jmax(hypot(&[dx, dz]), EPS));
        target[0] += dx * hold;
        target[2] += dz * hold;

        let (root, mid) = two_bone(hip, knee, ankle, target, self.forward);
        // The shin takes its own turn first, then the thigh carries both; the foot keeps its world turn.
        posing.turn_world(shin, mid);
        posing.turn_world(thigh, root);

        // Flat on the slope while planted; a ground not known round the foot is taken as level with it.
        let (x, z) = (target[0], target[2]);
        let level = floor + self.legs[side].rise;
        let left = known(ground(x - SLOPE_STEP, z), level);
        let right = known(ground(x + SLOPE_STEP, z), level);
        let behind = known(ground(x, z - SLOPE_STEP), level);
        let ahead = known(ground(x, z + SLOPE_STEP), level);
        let n = normalize([left - right, 2.0 * SLOPE_STEP, behind - ahead]);
        let tip = between(UP, n);
        let angle = 2.0 * clamp(tip[3].abs(), 0.0, 1.0).acos();
        let keep = if angle > TIP_MAX { TIP_MAX / angle } else { 1.0 };
        let tip = slerp(tip, NONE, 1.0 - keep * planted * w);
        posing.set_world_rotation(foot, times(tip, foot_world));
    }
}

/// How the hands hold one weapon (`tools/character/holds.py`), as its clip (`grip_<name>`) has it.
#[derive(Clone, Debug)]
pub struct Hold {
    /// Where the weapon (the joint `gun`) is in the right hand, and where the left hand (`grip`) is on the
    /// weapon: none for one held in the right hand alone.
    gun: (V3, Q),
    grip: Option<(V3, Q)>,
    /// How each joint of the right hand's fingers and thumb is turned in its parent, and of the left's.
    right: Vec<(usize, Q)>,
    left: Vec<(usize, Q)>,
}

impl Hold {
    /// The hold of the weapon drawn by the node `mesh` (`weapon_<name>`), if the soldier's file has one.
    pub fn of(rig: &Rig, mesh: &str) -> Option<Self> {
        let clip = &rig.clips[rig.clip(&format!("grip_{}", mesh.trim_start_matches("weapon_")))?];
        let turn = |j: usize| clip.tracks[j].rotation.as_ref()?.at(0.0).map(|q| q.map(f64::from));
        let place = |name: &str| {
            let j = rig.joint(name)?;
            Some((clip.tracks[j].translation.as_ref()?.at(0.0)?.map(f64::from), turn(j)?))
        };
        let fingers = |side: &str| (0..rig.joints.len()).filter(|&j| rig.joints[j].name.ends_with(side)).filter_map(|j| Some((j, turn(j)?))).collect();
        Some(Self { gun: place("gun")?, grip: place("grip"), right: fingers("_R"), left: fingers("_L") })
    }

    /// Puts the right hand of `pose` round the weapon, which moves with the hand: for a hand that is
    /// placed by itself, with no arm to bring it to the weapon (the Quest's own).
    pub fn close_right(&self, rig: &Rig, pose: &mut [Local]) {
        if let Some(gun) = rig.joint("gun") {
            pose[gun].translation = self.gun.0.map(|x| x as f32);
            pose[gun].rotation = self.gun.1.map(|x| x as f32);
        }
        for &(j, q) in &self.right {
            pose[j].rotation = q.map(|x| x as f32);
        }
    }
}

/// How far the right wrist bends from its forearm before the elbow is swung out to ease it, radians.
const WRIST_BEND: f64 = 1.1;
/// How far the elbow is swung out for that at most, radians: it stays under the shoulder, out of the crosshair of
/// the one looking over it.
const ELBOW_SWING: f64 = 0.4;
/// How far the forearm and the hand stand off the line from the shoulder to the wrist, the one's part of its length
/// times the other's, for the swing to begin and for all of it. Where either lies along the line the swing eases little,
/// and which way it would go turns over at a touch.
const SWING_FROM: f64 = 0.12;
const SWING_FULL: f64 = 0.42;

/// Swings the right elbow out about the line from the shoulder to the wrist, which stay where they are, until the
/// hand, turned `want` in the world, bends no more than `WRIST_BEND` from the forearm, or as near that as the arm
/// comes in `ELBOW_SWING`. The weapons' holds suit an elbow that hangs by the ribs, so there is little to ease. It
/// never swings in, against the ribs, and grows from nothing whichever way the hand turns, so a gun coming up to the
/// eye takes the elbow with it.
fn ease_wrist(posing: &mut Posing, [upper, fore, hand]: [usize; 3], want: Q) {
    use std::f64::consts::{FRAC_PI_2, PI};
    let shoulder = posing.world_position(upper);
    let wrist = posing.world_position(hand);
    let along = normalize(sub(wrist, posing.world_position(fore)));
    let axis = normalize(sub(wrist, shoulder));
    // A hand's joint has its fingers along its own +y.
    let fingers = rotate([0.0, 1.0, 0.0], want);
    // What of each lies along the line stays; what stands off it is what the swing turns.
    let (a, b) = (dot(along, axis), dot(fingers, axis));
    let (off, to) = (add_scaled(along, axis, -a), add_scaled(fingers, axis, -b));
    let reach = length(off) * length(to);
    if reach <= SWING_FROM {
        return;
    }
    // How far the hand is round from the forearm, out being less than nothing, and how near the forearm must come.
    let round = dot(cross(off, to), axis).atan2(dot(off, to));
    let near = clamp((WRIST_BEND.cos() - a * b) / reach, -1.0, 1.0).acos();
    let out = if round <= 0.0 { jmax(-round - near, 0.0) } else { (PI - near) * clamp(round / FRAC_PI_2 - 1.0, 0.0, 1.0) };
    let share = clamp((reach - SWING_FROM) / (SWING_FULL - SWING_FROM), 0.0, 1.0);
    posing.turn_world(upper, about(axis, -clamp(out, 0.0, ELBOW_SWING) * share));
}

/// How much of its length an arm reaches before the shoulder goes with it, and how far the shoulder does, metres.
const ARM_REACH: f64 = 0.96;
const SHOULDER_REACH: f64 = 0.05;

/// Turns the collar bone so the shoulder at its end goes out after `target`, for an arm that would only just
/// reach it, or not quite. `arm` is the upper arm, forearm and hand.
fn reach_out(posing: &mut Posing, clavicle: Option<usize>, [upper, fore, hand]: [usize; 3], target: V3) {
    let Some(clavicle) = clavicle else { return };
    let (root, shoulder, elbow) = (posing.world_position(clavicle), posing.world_position(upper), posing.world_position(fore));
    let long = distance(shoulder, elbow) + distance(elbow, posing.world_position(hand));
    let short = clamp(distance(shoulder, target) - long * ARM_REACH, 0.0, SHOULDER_REACH);
    if short > 0.0 {
        let to = add_scaled(shoulder, normalize(sub(target, shoulder)), short);
        posing.turn_world(clavicle, between(normalize(sub(shoulder, root)), normalize(sub(to, root))));
    }
}

/// Brings the right hand to the weapon as `hold` has it, the arm solved after it and the fingers closed. The
/// weapon stays where the clips, the level and the kick have put it, so where it points and where the eye
/// is behind its sights are as they were. `gun` is the weapon's joint, at rest in the hand until now, and
/// `arm` the right upper arm, forearm and hand.
fn take_hold(posing: &mut Posing, arm: Option<[usize; 3]>, gun: usize, hold: &Hold) {
    let Some([upper, fore, hand]) = arm else { return };
    let shoulder = posing.world_position(upper);
    let elbow = posing.world_position(fore);
    let wrist = posing.world_position(hand);
    let (at, turned) = (posing.world_position(gun), posing.world_rotation(gun));
    let (in_hand, turn) = hold.gun;
    let want = times(turned, back(turn));
    let target = sub(at, rotate(in_hand, want));
    let (root, mid) = two_bone(shoulder, elbow, wrist, target, [0.0, -1.0, 0.0]);
    posing.turn_world(fore, mid);
    posing.turn_world(upper, root);
    ease_wrist(posing, [upper, fore, hand], want);
    posing.set_world_rotation(hand, want);
    posing.set_t(gun, in_hand);
    posing.set_q(gun, turn);
    for &(j, q) in &hold.right {
        posing.set_q(j, q);
    }
}

/// Lays the left hand on the weapon where `hold` has it and closes its fingers, `weight` of the way from
/// where the clips have them. `grip` is the joint of the weapon the hand goes to, and `arm` the left upper
/// arm, forearm and hand, on `clavicle`.
fn lay_left(posing: &mut Posing, clavicle: Option<usize>, arm: Option<[usize; 3]>, grip: usize, hold: &Hold, weight: f64) {
    let Some([upper, fore, hand]) = arm else { return };
    let Some((on_gun, turn)) = hold.grip else { return };
    posing.set_t(grip, on_gun);
    posing.set_q(grip, turn);
    if weight < 0.01 {
        return;
    }
    let wrist = posing.world_position(hand);
    let hand_world = posing.world_rotation(hand);
    let mut target = posing.world_position(grip);
    let mut want = posing.world_rotation(grip);
    let t = 1.0 - weight;
    target = [target[0] + (wrist[0] - target[0]) * t, target[1] + (wrist[1] - target[1]) * t, target[2] + (wrist[2] - target[2]) * t];
    reach_out(posing, clavicle, [upper, fore, hand], target);
    let shoulder = posing.world_position(upper);
    let elbow = posing.world_position(fore);
    let wrist = posing.world_position(hand);
    // A straight arm bends its elbow down.
    let (root, mid) = two_bone(shoulder, elbow, wrist, target, [0.0, -1.0, 0.0]);
    posing.turn_world(fore, mid);
    posing.turn_world(upper, root);
    if dot4(hand_world, want) < 0.0 {
        want = [-want[0], -want[1], -want[2], -want[3]];
    }
    posing.set_world_rotation(hand, slerp(hand_world, want, weight));
    for &(j, q) in &hold.left {
        posing.set_q(j, slerp(posing.bones[j].q, q, weight));
    }
}

/// Turns the right hand, and the gun in it, so the barrel lies `weight` of the way from where the clips
/// point it to along `look`, a unit vector in the world: a gun held low and ready before its own eyes
/// then points where its rounds go. `muzzle` is the gun's muzzle joint, which has the barrel along its
/// -y (`build_character.py`). The hands are brought to the gun after it (`take_hold`, `lay_left`).
fn level(posing: &mut Posing, arm: Option<[usize; 3]>, muzzle: usize, look: V3, weight: f64) {
    let Some([_, _, hand]) = arm else { return };
    let m = posing.world(muzzle);
    let barrel = [-f64::from(m[4]), -f64::from(m[5]), -f64::from(m[6])];
    if weight < 0.01 || length_sq(barrel) < 1e-6 {
        return;
    }
    let turn = slerp(NONE, between(normalize(barrel), look), jmin(weight, 1.0));
    let hand_world = posing.world_rotation(hand);
    posing.set_world_rotation(hand, times(turn, hand_world));
}

/// A shot's kick on the right arm, which holds the gun (PEOPLE.md#gun-handling): the hand driven `back` metres from `muzzle` (a joint) and the muzzle tipped up
/// `flip` radians about the hand, the upper arm and forearm solved to follow. `arm` is the right upper
/// arm, forearm and hand. The left hand is laid on the gun after it (`lay_left`), so it goes with it.
fn kick(posing: &mut Posing, arm: Option<[usize; 3]>, muzzle: usize, back: f64, flip: f64) {
    let Some([upper, fore, hand]) = arm else { return };
    if back.abs() < 1e-4 && flip.abs() < 1e-4 {
        return;
    }
    let shoulder = posing.world_position(upper);
    let elbow = posing.world_position(fore);
    let wrist = posing.world_position(hand);
    let hand_world = posing.world_rotation(hand);
    let along = sub(posing.world_position(muzzle), wrist);
    if length_sq(along) < 1e-6 {
        return;
    }
    let along = normalize(along);
    let target = add_scaled(wrist, along, -back);
    let (root, mid) = two_bone(shoulder, elbow, wrist, target, [0.0, -1.0, 0.0]);
    posing.turn_world(fore, mid);
    posing.turn_world(upper, root);
    // About the barrel's cross axis, which turns the barrel towards the sky.
    let axis = [-along[2], 0.0, along[0]];
    if length_sq(axis) < 1e-6 {
        return;
    }
    let flip = about(normalize(axis), flip);
    posing.set_world_rotation(hand, times(flip, hand_world));
}

/// What the layer reads of the rig, found once: the joints of the feet, the arms, the inertia and the
/// sway, and each held item's hold and muzzle.
#[derive(Clone, Debug)]
pub struct Ik {
    parents: Vec<Option<usize>>,
    /// What is above the skeleton (`Rig::base`), as a matrix and as its turn.
    base: M,
    above: Q,
    /// Each leg's thigh, shin and foot, left then right; none unless both have all three.
    legs: Option<[[usize; 3]; 2]>,
    /// The left collar bone, the left arm's upper arm, forearm and hand, and the right's.
    clavicle: Option<usize>,
    left_arm: Option<[usize; 3]>,
    right_arm: Option<[usize; 3]>,
    hips: Option<usize>,
    neck: Option<usize>,
    head: Option<usize>,
    /// The joints the inertia smooths (`INERTIA_BONES`, those found, in order), and those whose places
    /// it smooths too (the root and the hips).
    inertia: Vec<usize>,
    moved: Vec<usize>,
    /// The joint the weapon in hand rides on, and the one on the weapon the left hand goes to.
    gun: Option<usize>,
    grip: Option<usize>,
    /// How each item is held, and its muzzle (by `ITEM_*`).
    holds: Vec<Option<Hold>>,
    muzzles: [Option<usize>; 256],
}

impl Ik {
    pub fn new(rig: &Rig) -> Self {
        let joint = |name: &str| rig.joint(name);
        let three = |a: &str, b: &str, c: &str| Some([joint(a)?, joint(b)?, joint(c)?]);
        let legs = three("thigh_L", "shin_L", "foot_L").zip(three("thigh_R", "shin_R", "foot_R")).map(|(l, r)| [l, r]);
        let b = &rig.base;
        // `Rig::base` is a 3 × 4 a row after the other; the engine's matrices are 4 × 4 a column after the other.
        let base: M = std::array::from_fn(|i| {
            let (column, row) = (i / 4, i % 4);
            if row == 3 { if column == 3 { 1.0 } else { 0.0 } } else { b[row * 4 + column] }
        });
        let mut muzzles = [None; 256];
        let mut holds = vec![None; 256];
        for (item, mesh) in WEAPONS {
            muzzles[usize::from(item)] = joint(&format!("muzzle_{}", mesh.trim_start_matches("weapon_")));
            holds[usize::from(item)] = Hold::of(rig, mesh);
        }
        Self {
            parents: rig.joints.iter().map(|joint| joint.parent).collect(),
            base,
            above: super::turns::turn_of(&rig.base).map(f64::from),
            legs,
            clavicle: joint("clavicle_L"),
            left_arm: three("upper_arm_L", "forearm_L", "hand_L"),
            right_arm: three("upper_arm_R", "forearm_R", "hand_R"),
            hips: joint("hips"),
            neck: joint("neck"),
            head: joint("head"),
            inertia: INERTIA_BONES.iter().filter_map(|name| joint(name)).collect(),
            moved: ["root", "hips"].iter().filter_map(|name| joint(name)).collect(),
            gun: joint("gun"),
            grip: joint("grip"),
            holds,
            muzzles,
        }
    }

    /// The scratch a pose is laid on in, made once for every soldier of this rig.
    pub fn posing(&self) -> Posing {
        Posing::new(&self.parents, self.base, self.above)
    }

    /// Lays a frame's layer on `pose`, which comes in as the gait's clips mixed with the trunk squared
    /// (`far::mix_gait` with the `Op::Square`s that start `Figure::ops`) and goes out as the pose to
    /// draw: the jumps in
    /// it smoothed (`Inertia`, near only), the rest of the ops laid on, the model placed; and near the
    /// camera, on foot, the head's sway, the feet stood on `ground` (none: nothing known of it), the
    /// arm's kick and the hands on what they hold; in a seat, the feet let go and the hands. `ground` gives the
    /// terrain's height under (x, z), metres, NaN where it is not known. How far the feet lowered the
    /// model, metres (0 or less, 0 when they did not): what its place must change by in y, after the
    /// news's offset.
    pub fn lay(&self, layer: &mut Layer, posing: &mut Posing, told: &Told, ground: Option<&mut dyn FnMut(f64, f64) -> f64>, pose: &mut [Local]) -> f64 {
        let news = told.news;
        let dt = news.dt;
        posing.load(pose);
        // Smoothed near the camera; further off the last pose is kept, to be forgotten on coming near again.
        if told.near && !layer.layered {
            layer.inertia.forget();
        }
        layer.layered = told.near;
        if told.near {
            if news.ease {
                layer.inertia.trigger();
            }
            layer.inertia.apply(posing, &self.inertia, &self.moved, dt);
        }
        let joints = self.parents.len();
        for op in told.ops {
            // As the browser reads them, out of a buffer of singles.
            match *op {
                Op::Turn { joint, axis, angle } if joint < joints => posing.turn(joint, f64::from(angle as f32), AXES[usize::from(axis).min(2)]),
                Op::Scale { joint, scale } if joint < joints && told.shape => posing.set_s(joint, scale.map(|x| f64::from(x as f32))),
                Op::Place { joint, at } if joint < joints && told.shape => posing.set_t(joint, at.map(|x| f64::from(x as f32))),
                _ => {}
            }
        }
        let p = told.position;
        posing.place([p[0] + news.offset[0], p[1] + news.offset[1], p[2] + news.offset[2]], news.orientation);
        let mut lowered = 0.0;
        if told.seated {
            layer.feet.reset();
            if layer.layered {
                self.hold(posing, told);
            }
        } else if told.near {
            let facing = news.facing;
            if let Some(hips) = self.hips {
                let at = posing.world_position(hips);
                let sway = &mut layer.sway;
                sway.step(at, facing, news.sway, dt);
                let (nod, roll) = (sway.nod, sway.roll);
                posing.turn_seen(self.neck, nod * 0.4, AXES[0]);
                posing.turn_seen(self.head, nod * 0.6, AXES[0]);
                posing.turn_seen(self.neck, roll * 0.4, AXES[2]);
                posing.turn_seen(self.head, roll * 0.6, AXES[2]);
            }
            match ground {
                Some(ground) if told.lost & (LIMB_LEG_L | LIMB_LEG_R) == 0 => {
                    // The game's yaw 0 faces -z.
                    lowered = layer.feet.fit(posing, ground, news.feet, [-facing.sin(), 0.0, -facing.cos()], news.velocity, dt);
                }
                _ => layer.feet.reset(),
            }
            if let Some(muzzle) = self.muzzles[usize::from(told.item)]
                && news.level > 0.0
                && told.lost & LIMB_ARM_R == 0
            {
                level(posing, self.right_arm, muzzle, news.look, news.level);
            }
            let [back, flip] = news.kick;
            if let Some(muzzle) = self.muzzles[usize::from(told.item)]
                && (back != 0.0 || flip != 0.0)
                && told.lost & LIMB_ARM_R == 0
            {
                kick(posing, self.right_arm, muzzle, back, flip);
            }
            self.hold(posing, told);
        }
        posing.store(pose);
        lowered
    }

    /// The hands brought to the weapon in them and closed on it: the right one whenever it shows, the left as the news says.
    fn hold(&self, posing: &mut Posing, told: &Told) {
        let Some(hold) = self.holds[usize::from(told.item)].as_ref() else { return };
        let (Some(gun), Some(grip)) = (self.gun, self.grip) else { return };
        if !told.news.weapon || told.lost & LIMB_ARM_R != 0 {
            return;
        }
        take_hold(posing, self.right_arm, gun, hold);
        if told.lost & LIMB_ARM_L == 0 {
            lay_left(posing, self.clavicle, self.left_arm, grip, hold, told.news.grip);
        }
    }
}

/// One soldier's layer, as it carries over from frame to frame.
#[derive(Clone, Debug)]
pub struct Layer {
    inertia: Inertia,
    feet: Feet,
    sway: Sway,
    /// Whether it was last laid near the camera (the browser's `layered`).
    layered: bool,
}

impl Layer {
    pub fn new(ik: &Ik) -> Self {
        Self { inertia: Inertia::default(), feet: Feet { bones: ik.legs, ..Feet::default() }, sway: Sway::default(), layered: false }
    }

    /// Posed without its own bones (far off, in the far crowd's skin): the inertia keeping the last pose until it comes near; in a seat the feet let go too.
    pub fn far(&mut self, seated: bool) {
        self.layered = false;
        if seated {
            self.feet.reset();
        }
    }

    /// Lets go of everything (the browser's `unlayer`): something else has the bones, or it is not drawn.
    pub fn unlayer(&mut self) {
        self.inertia.forget();
        self.feet.reset();
        self.sway.reset();
        self.layered = false;
    }

    /// How much the feet are on the ground (0 to 1), and how far they lower the hips, metres: for tests
    /// and debugging.
    pub fn feet(&self) -> (f64, f64) {
        (self.feet.on, -self.feet.drop * self.feet.on)
    }

    /// Whether it is easing out of a jump in the pose now.
    pub fn easing(&self) -> bool {
        self.inertia.easing()
    }
}

/// What a frame's layer is told of the soldier.
#[derive(Clone, Copy, Debug)]
pub struct Told<'a> {
    /// Where the soldier is: its capsule's centre on foot, its head in a seat, metres (the browser's
    /// `Character.position`, which the news's offset places the model from).
    pub position: [f64; 3],
    pub seated: bool,
    /// Whether it is near the camera (`LAYER_RANGE`): smoothed, swayed, its feet and hands fitted.
    pub near: bool,
    /// The gait's news of this frame: the offset, orientation, facing, sway, feet, grip, kick and dt.
    pub news: &'a News,
    /// The ops after the squared trunk (`Figure::ops[Figure::squared()..]`).
    pub ops: &'a [Op],
    /// Whether the ops' scales and places are laid on (the browser), or left out (the Quest, which
    /// folds away what is lost itself).
    pub shape: bool,
    /// The item in hand (`Figure::held`), and the limbs lost (`Figure::lost_limbs`).
    pub item: u8,
    pub lost: u8,
}

impl<'a> Told<'a> {
    /// What `figure`, just posed, tells the layer: `near` the camera or not, with its scales and places
    /// or without (`shape`).
    pub fn of(figure: &'a Figure, near: bool, shape: bool) -> Self {
        Self {
            position: figure.position(),
            seated: figure.seated(),
            near,
            news: &figure.news,
            ops: &figure.ops[figure.squared()..],
            shape,
            item: figure.held(),
            lost: figure.lost_limbs(),
        }
    }
}

#[cfg(test)]
mod tests;
