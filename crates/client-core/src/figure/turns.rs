//! The turns, scales and places a soldier's bones are given once its clips have posed them, on the
//! rig's locals: in double precision, each kept as a single.

use rig::{Affine, Local, Rig};

/// A turn, x, y, z, w, in double precision, as the browser's `Quaternion` holds one.
type Turn = [f64; 4];

/// The turn that does nothing.
const NONE: Turn = [0.0, 0.0, 0.0, 1.0];

fn wide(q: [f32; 4]) -> Turn {
    q.map(f64::from)
}

fn narrow(q: Turn) -> [f32; 4] {
    q.map(|c| c as f32)
}

/// `a` times `b`: `b` first, as the engine's `multiplyQuaternions`.
fn times(a: Turn, b: Turn) -> Turn {
    let [ax, ay, az, aw] = a;
    let [bx, by, bz, bw] = b;
    [
        ax * bw + aw * bx + ay * bz - az * by,
        ay * bw + aw * by + az * bx - ax * bz,
        az * bw + aw * bz + ax * by - ay * bx,
        aw * bw - ax * bx - ay * by - az * bz,
    ]
}

/// The turn back: the conjugate, as the engine's `invert` takes it of a unit turn.
fn back([x, y, z, w]: Turn) -> Turn {
    [-x, -y, -z, w]
}

/// `v` turned by `q`, as the engine's `applyQuaternion`.
fn rotate(v: [f64; 3], [qx, qy, qz, qw]: Turn) -> [f64; 3] {
    let [vx, vy, vz] = v;
    let tx = 2.0 * (qy * vz - qz * vy);
    let ty = 2.0 * (qz * vx - qx * vz);
    let tz = 2.0 * (qx * vy - qy * vx);
    [vx + qw * tx + qy * tz - qz * ty, vy + qw * ty + qz * tx - qx * tz, vz + qw * tz + qx * ty - qy * tx]
}

/// The turn `t` of the way from `a` to `b`, the short way round, as the engine's `Quaternion.slerp`:
/// of unit length only where they are nearly one turn and it goes straight between them.
fn slerp(a: Turn, b: Turn, t: f64) -> Turn {
    let mut cos = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
    let b = if cos < 0.0 {
        cos = -cos;
        b.map(|c| -c)
    } else {
        b
    };
    let (mut ka, mut kb) = (1.0 - t, t);
    if cos < 0.9995 {
        let theta = cos.acos();
        let sin = theta.sin();
        ka = (ka * theta).sin() / sin;
        kb = (kb * theta).sin() / sin;
        return std::array::from_fn(|k| a[k] * ka + b[k] * kb);
    }
    let q: Turn = std::array::from_fn(|k| a[k] * ka + b[k] * kb);
    let length = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if length > 0.0 { q.map(|c| c / length) } else { [0.0, 0.0, 0.0, 1.0] }
}

/// The turn of a matrix that only turns and moves, x, y, z, w: what `Rig::base` turns the skeleton
/// by, the part of the model above it in the file.
pub fn turn_of(m: &Affine) -> [f32; 4] {
    let (m00, m01, m02, m10, m11, m12, m20, m21, m22) = (m[0], m[1], m[2], m[4], m[5], m[6], m[8], m[9], m[10]);
    let trace = m00 + m11 + m22;
    let q = if trace > 0.0 {
        let s = 0.5 / (trace + 1.0).sqrt();
        [(m21 - m12) * s, (m02 - m20) * s, (m10 - m01) * s, 0.25 / s]
    } else if m00 > m11 && m00 > m22 {
        let s = 2.0 * (1.0 + m00 - m11 - m22).sqrt();
        [0.25 * s, (m01 + m10) / s, (m02 + m20) / s, (m21 - m12) / s]
    } else if m11 > m22 {
        let s = 2.0 * (1.0 + m11 - m00 - m22).sqrt();
        [(m01 + m10) / s, 0.25 * s, (m12 + m21) / s, (m02 - m20) / s]
    } else {
        let s = 2.0 * (1.0 + m22 - m00 - m11).sqrt();
        [(m02 + m20) / s, (m12 + m21) / s, 0.25 * s, (m10 - m01) / s]
    };
    let length = q.iter().map(|c| c * c).sum::<f32>().sqrt();
    q.map(|c| c / length)
}

/// Turns joint `bone` by `angle` radians about `axis`, a unit vector in the model's frame (x bends it
/// forward and back, y turns it), on top of the turn it has: as the browser's `Character.turn`, which
/// carries the axis down into the bone's parent's frame by the turns of every joint above it and of
/// `above`, what is above the skeleton in the model (`turn_of(&rig.base)`). Its scales play no part.
pub fn turn(rig: &Rig, above: [f32; 4], locals: &mut [Local], bone: usize, axis: [f32; 3], angle: f32) {
    let Some(joint) = rig.joints.get(bone) else { return };
    if bone >= locals.len() {
        return;
    }
    let mut parent = NONE;
    let mut up = joint.parent;
    while let Some(at) = up {
        parent = times(wide(locals[at].rotation), parent);
        up = rig.joints[at].parent;
    }
    parent = times(wide(above), parent);
    let [x, y, z] = rotate(axis.map(f64::from), back(parent));
    let half = f64::from(angle) / 2.0;
    let s = half.sin();
    let by = [x * s, y * s, z * s, half.cos()];
    locals[bone].rotation = narrow(times(by, wide(locals[bone].rotation)));
}

/// Squares the trunk under an overlay, `t` of the way, as the browser's `Character.squareTrunk`: turns
/// joint `pelvis` towards standing over joint `hips` as both are at rest, whatever the legs' clips turn
/// the hips by.
pub fn square(rig: &Rig, locals: &mut [Local], hips: usize, pelvis: usize, t: f32) {
    let (Some(h), Some(p)) = (rig.joints.get(hips), rig.joints.get(pelvis)) else { return };
    if hips >= locals.len() || pelvis >= locals.len() {
        return;
    }
    let rest = times(wide(h.rest.rotation), wide(p.rest.rotation));
    let square = times(back(wide(locals[hips].rotation)), rest);
    locals[pelvis].rotation = narrow(slerp(wide(locals[pelvis].rotation), square, f64::from(t)));
}

/// Gives joint `bone` the scale `scale` along its own x, y and z.
pub fn scale(locals: &mut [Local], bone: usize, scale: [f32; 3]) {
    if let Some(local) = locals.get_mut(bone) {
        local.scale = scale;
    }
}

/// Puts joint `bone` at `at` in its parent, metres.
pub fn place(locals: &mut [Local], bone: usize, at: [f32; 3]) {
    if let Some(local) = locals.get_mut(bone) {
        local.translation = at;
    }
}
