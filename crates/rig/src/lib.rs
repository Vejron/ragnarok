//! A skinned model's skeleton and its animation clips (the soldier's, baked by
//! `tools/character/build_character.py`), read from its `.glb` (`Rig::from_glb`), and the posing of
//! it: clips sampled at a time and mixed by weight into one pose by the browser's rules
//! (`engine/src/animation/animator.ts`), then turned into the matrices a vertex is moved by, 3 × 4
//! rows for the Quest's `figure_vs` (`Rig::skin`) or 4 × 4 columns for the browser's
//! (`Rig::skin_columns`). It draws nothing, so both clients run it.

pub mod glb;
#[cfg(test)]
mod tests;

use anyhow::Result;
use std::collections::HashMap;

/// A 3 × 4 matrix, a row after the other: a turn, a scale and a move, with the last row of the 4 × 4
/// it stands for left out. `Joint` in `vkengine`'s `shaders/frame.slang` is the same.
pub type Affine = [f32; 12];

pub const IDENTITY: Affine = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];

/// A clip weighing less than this that nothing asks for any more has faded out, and is let go of, as
/// the browser's `Character` lets go of one (`FADED` in `character.ts`).
pub const FADED: f32 = 1e-6;

/// `a` times `b`: `b` first.
pub fn mul(a: &Affine, b: &Affine) -> Affine {
    std::array::from_fn(|i| {
        let (row, column) = (i / 4, i % 4);
        let moved = if column == 3 { a[row * 4 + 3] } else { 0.0 };
        a[row * 4] * b[column] + a[row * 4 + 1] * b[4 + column] + a[row * 4 + 2] * b[8 + column] + moved
    })
}

/// Where `m` takes the point `p`.
pub fn apply(m: &Affine, p: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|row| m[row * 4] * p[0] + m[row * 4 + 1] * p[1] + m[row * 4 + 2] * p[2] + m[row * 4 + 3])
}

/// A joint's place in its parent: metres, a unit quaternion x, y, z, w, and a scale an axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Local {
    pub translation: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
}

impl Local {
    pub const REST: Self = Self { translation: [0.0; 3], rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3] };

    /// Nothing at all, for sums to start from.
    const ZERO: Self = Self { translation: [0.0; 3], rotation: [0.0; 4], scale: [0.0; 3] };

    /// The matrix that scales, then turns, then moves.
    pub fn matrix(&self) -> Affine {
        let [x, y, z, w] = self.rotation;
        let [sx, sy, sz] = self.scale;
        let [tx, ty, tz] = self.translation;
        [
            (1.0 - 2.0 * (y * y + z * z)) * sx,
            2.0 * (x * y - z * w) * sy,
            2.0 * (x * z + y * w) * sz,
            tx,
            2.0 * (x * y + z * w) * sx,
            (1.0 - 2.0 * (x * x + z * z)) * sy,
            2.0 * (y * z - x * w) * sz,
            ty,
            2.0 * (x * z - y * w) * sx,
            2.0 * (y * z + x * w) * sy,
            (1.0 - 2.0 * (x * x + y * y)) * sz,
            tz,
        ]
    }
}

/// A bone of the skeleton.
#[derive(Clone, Debug)]
pub struct Joint {
    pub name: String,
    /// Its parent among the rig's joints, which comes before it; `None` for a root.
    pub parent: Option<usize>,
    /// Where it is when no clip moves it.
    pub rest: Local,
    /// From the model as it was bound to this joint's own frame.
    pub inverse_bind: Affine,
}

/// The dot product of two quaternions: below 0 they are on opposite sides of the sphere.
fn dot(a: &[f32; 4], b: &[f32; 4]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3]
}

/// The turn that turns nothing.
const REST_TURN: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

/// Turn `a` after turn `b`: their product, quaternions x, y, z, w.
fn times(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let [ax, ay, az, aw] = a;
    let [bx, by, bz, bw] = b;
    [aw * bx + ax * bw + ay * bz - az * by, aw * by - ax * bz + ay * bw + az * bx, aw * bz + ax * by - ay * bx + az * bw, aw * bw - ax * bx - ay * by - az * bz]
}

/// The turn back of unit turn `q`.
fn conjugate([x, y, z, w]: [f32; 4]) -> [f32; 4] {
    [-x, -y, -z, w]
}

/// `q` of unit length, or as it is when it has no length at all, as the browser's `normalize4`.
fn normalised(q: [f32; 4]) -> [f32; 4] {
    let length = dot(&q, &q).sqrt();
    if length > 0.0 { q.map(|c| c / length) } else { q }
}

/// The turn `share` of the way from `a` to `b` along the sphere, the short way round, as the
/// browser's `slerp` in `clip.ts`: straight between them where they are nearly one turn.
fn slerp(a: [f32; 4], b: [f32; 4], share: f32) -> [f32; 4] {
    let mut cos = dot(&a, &b);
    let b = if cos < 0.0 {
        cos = -cos;
        b.map(|c| -c)
    } else {
        b
    };
    let (mut ka, mut kb) = (1.0 - share, share);
    if cos < 0.9995 {
        // In f64, as the browser works it out.
        let (angle, share) = (f64::from(cos).acos(), f64::from(share));
        let sin = angle.sin();
        ka = (((1.0 - share) * angle).sin() / sin) as f32;
        kb = ((share * angle).sin() / sin) as f32;
    }
    normalised(std::array::from_fn(|k| a[k] * ka + b[k] * kb))
}

/// One property of one joint over a clip: its values at their times, seconds, in order.
#[derive(Clone, Debug, Default)]
pub struct Keys<const N: usize> {
    pub times: Vec<f32>,
    pub values: Vec<[f32; N]>,
    /// Whether a value holds until the next one, or runs straight to it.
    pub step: bool,
}

impl<const N: usize> Keys<N> {
    /// The value at `time`, seconds, held at either end, as the browser's `sampleTrack`: a
    /// quaternion (`N` of 4) turns along the sphere between its keys and comes out of unit length,
    /// anything else runs straight.
    pub fn at(&self, time: f32) -> Option<[f32; N]> {
        let count = self.times.len().min(self.values.len());
        let last = count.checked_sub(1)?;
        if last == 0 || time <= self.times[0] {
            return Some(self.values[0]);
        }
        if time >= self.times[last] {
            return Some(self.values[last]);
        }
        // The last key at or before `time`, and the one after it.
        let low = self.times[..count].partition_point(|&t| t <= time) - 1;
        let (a, b) = (self.values[low], self.values[low + 1]);
        if self.step {
            return Some(a);
        }
        let span = self.times[low + 1] - self.times[low];
        let share = if span > 0.0 { (time - self.times[low]) / span } else { 0.0 };
        if N == 4 {
            let turned = slerp(std::array::from_fn(|k| a[k]), std::array::from_fn(|k| b[k]), share);
            return Some(std::array::from_fn(|k| turned[k]));
        }
        Some(std::array::from_fn(|k| a[k] + (b[k] - a[k]) * share))
    }
}

/// What a clip does to one joint. A property it leaves alone is left to the clips that move it, or
/// stays at the joint's rest.
#[derive(Clone, Debug, Default)]
pub struct Track {
    pub translation: Option<Keys<3>>,
    pub rotation: Option<Keys<4>>,
    pub scale: Option<Keys<3>>,
}

/// An animation: a stride, a stance, a fall.
#[derive(Clone, Debug)]
pub struct Clip {
    pub name: String,
    /// How long it is, seconds.
    pub duration: f32,
    /// A track a joint, in the rig's order.
    pub tracks: Vec<Track>,
}

/// A skeleton and its clips.
#[derive(Clone, Debug, Default)]
pub struct Rig {
    pub joints: Vec<Joint>,
    /// Where the skeleton's roots are in the model: what is above them in the file.
    pub base: Affine,
    pub clips: Vec<Clip>,
    named: HashMap<String, usize>,
}

impl Rig {
    /// A rig of `joints`, each one's parent before it, and `clips`.
    pub fn new(joints: Vec<Joint>, base: Affine, clips: Vec<Clip>) -> Self {
        let named = clips.iter().enumerate().map(|(index, clip)| (clip.name.clone(), index)).collect();
        Self { joints, base, clips, named }
    }

    /// The skeleton of the first skin of the `.glb` file `bytes`, and every clip that moves it.
    ///
    /// # Errors
    ///
    /// Fails if the bytes are not a binary glTF 2 file, or as `glb::Glb::rig` does.
    pub fn from_glb(bytes: &[u8]) -> Result<Self> {
        glb::Glb::read(bytes)?.rig()
    }

    /// The clip called `name`, as an index into `clips`.
    pub fn clip(&self, name: &str) -> Option<usize> {
        self.named.get(name).copied()
    }

    /// The joint called `name`.
    pub fn joint(&self, name: &str) -> Option<usize> {
        self.joints.iter().position(|joint| joint.name == name)
    }

    /// Each joint's place in the model with every joint at `locals`.
    pub fn placed(&self, locals: &[Local]) -> Vec<Affine> {
        let mut world = Vec::with_capacity(self.joints.len());
        self.placed_into(locals, &mut world);
        world
    }

    /// Each joint's place in the model with every joint at `locals`, into `world` in place of what it
    /// held, which it grows only the first time.
    pub fn placed_into(&self, locals: &[Local], world: &mut Vec<Affine>) {
        world.clear();
        for (joint, local) in self.joints.iter().zip(locals) {
            let parent = joint.parent.map_or(self.base, |parent| world[parent]);
            world.push(mul(&parent, &local.matrix()));
        }
    }

    /// The matrices that move a vertex bound to each joint, from the model as it was bound to the
    /// pose `locals`, added to `palette` as 3 × 4 rows (the Quest's `figure_vs`).
    pub fn skin(&self, locals: &[Local], palette: &mut Vec<Affine>) {
        let start = palette.len();
        // Each joint's place first, which its children are placed from, then each one from its bind.
        for (joint, local) in self.joints.iter().zip(locals) {
            let parent = joint.parent.map_or(self.base, |parent| palette[start + parent]);
            palette.push(mul(&parent, &local.matrix()));
        }
        for (matrix, joint) in palette[start..].iter_mut().zip(&self.joints) {
            *matrix = mul(matrix, &joint.inverse_bind);
        }
    }

    /// The matrices that move a vertex bound to each joint, in the model, with each joint where
    /// `world` places it (`placed_into`), into `out` as 4 × 4 matrices of 16 numbers, a column after
    /// the other, as the browser's skinned meshes take them.
    pub fn skin_columns(&self, world: &[Affine], out: &mut [f32]) {
        for ((world, joint), out) in world.iter().zip(&self.joints).zip(out.chunks_exact_mut(16)) {
            let m = mul(world, &joint.inverse_bind);
            for column in 0..4 {
                for row in 0..3 {
                    out[column * 4 + row] = m[row * 4 + column];
                }
                out[column * 4 + 3] = if column == 3 { 1.0 } else { 0.0 };
            }
        }
    }
}

/// How a clip is mixed into a pose.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Layer {
    /// Summed with the others by weight: each property becomes the weighted sum of the clips that
    /// move it, topped up with its rest where their weights come to less than one.
    Base,
    /// Added to what the base makes: each joint it moves is turned and moved on by as much as the
    /// clip has turned and moved it since its start, its weight (up to one) the share of that: a
    /// landing's sink laid over whatever stride the legs are in.
    Add,
    /// Laid over what the base makes, on the properties it moves only, its weight (up to one) how
    /// far it takes them there: an upper body's aim over whatever the legs do.
    Over,
}

/// A clip asked of a mix: which, how far into it, seconds, how much it counts, and its layer.
#[derive(Clone, Copy, Debug)]
struct Added {
    clip: usize,
    time: f32,
    weight: f32,
    layer: Layer,
}

/// Clips being mixed into one pose by the browser's rules (`Animator.apply`): each property of each
/// joint is the weighted sum of the clips with a track for it, turns brought to one side of the
/// sphere and made of unit length, topped up with the joint's rest where the weights come to less
/// than one; then the overlays are laid over that, in the clips' order. It keeps what it works in
/// from one pose to the next, so posing does not allocate once it has posed a rig.
#[derive(Clone, Debug, Default)]
pub struct Mix {
    added: Vec<Added>,
    /// The weighted sum of each joint's properties.
    sums: Vec<Local>,
    /// The weight summed into each joint's translation, rotation and scale.
    totals: Vec<[f64; 3]>,
}

impl Mix {
    /// Starts over, with nothing mixed in.
    pub fn clear(&mut self) {
        self.added.clear();
    }

    /// Mixes clip `clip` in as it is `time` seconds into it, by `weight`, with the others.
    pub fn add(&mut self, clip: usize, time: f32, weight: f32) {
        self.layer(clip, time, weight, Layer::Base);
    }

    /// Lays clip `clip` over the others as it is `time` seconds into it, `weight` of the way.
    pub fn over(&mut self, clip: usize, time: f32, weight: f32) {
        self.layer(clip, time, weight, Layer::Over);
    }

    /// Adds what clip `clip` has done by `time` seconds into it since its start to the others, by `weight`.
    pub fn add_on(&mut self, clip: usize, time: f32, weight: f32) {
        self.layer(clip, time, weight, Layer::Add);
    }

    /// Mixes clip `clip` in, in `layer`, as it is `time` seconds into it, by `weight`. A clip of no
    /// weight counts for nothing.
    pub fn layer(&mut self, clip: usize, time: f32, weight: f32, layer: Layer) {
        if weight > 0.0 {
            self.added.push(Added { clip, time, weight, layer });
        }
    }

    /// The pose mixed: each joint's place in its parent. With nothing mixed in it is the rest pose.
    pub fn pose(&mut self, rig: &Rig) -> Vec<Local> {
        let mut locals = Vec::with_capacity(rig.joints.len());
        self.pose_into(rig, &mut locals);
        locals
    }

    /// The pose mixed into `locals`, in place of what it held: each joint's place in its parent.
    pub fn pose_into(&mut self, rig: &Rig, locals: &mut Vec<Local>) {
        locals.clear();
        locals.extend(rig.joints.iter().map(|joint| joint.rest));
        if self.added.is_empty() {
            return;
        }
        let Self { added, sums, totals } = self;
        // In the clips' order, as the browser's animator goes through them, the base before the overlays.
        added.sort_unstable_by_key(|added| (added.layer, added.clip));
        sums.clear();
        sums.resize(rig.joints.len(), Local::ZERO);
        totals.clear();
        totals.resize(rig.joints.len(), [0.0; 3]);
        for added in added.iter().filter(|added| added.layer == Layer::Base) {
            let Some(clip) = rig.clips.get(added.clip) else { continue };
            let weight = added.weight;
            for ((sum, total), track) in sums.iter_mut().zip(totals.iter_mut()).zip(&clip.tracks) {
                if let Some(value) = track.translation.as_ref().and_then(|keys| keys.at(added.time)) {
                    (0..3).for_each(|k| sum.translation[k] += value[k] * weight);
                    total[0] += f64::from(weight);
                }
                if let Some(mut turn) = track.rotation.as_ref().and_then(|keys| keys.at(added.time)) {
                    if total[1] > 0.0 && dot(&sum.rotation, &turn) < 0.0 {
                        // The other side of the sphere: the same turn, but it would cancel out in the sum.
                        turn = turn.map(|c| -c);
                    }
                    (0..4).for_each(|k| sum.rotation[k] += turn[k] * weight);
                    total[1] += f64::from(weight);
                }
                if let Some(value) = track.scale.as_ref().and_then(|keys| keys.at(added.time)) {
                    (0..3).for_each(|k| sum.scale[k] += value[k] * weight);
                    total[2] += f64::from(weight);
                }
            }
        }
        for ((local, sum), total) in locals.iter_mut().zip(sums.iter()).zip(totals.iter()) {
            mean(&mut local.translation, sum.translation, total[0]);
            turned(&mut local.rotation, sum.rotation, total[1]);
            mean(&mut local.scale, sum.scale, total[2]);
        }
        for added in added.iter().filter(|added| added.layer == Layer::Add) {
            let Some(clip) = rig.clips.get(added.clip) else { continue };
            let weight = added.weight.min(1.0);
            for (local, track) in locals.iter_mut().zip(&clip.tracks) {
                if let Some(keys) = &track.translation
                    && let (Some(value), Some(start)) = (keys.at(added.time), keys.at(0.0))
                {
                    (0..3).for_each(|k| local.translation[k] += (value[k] - start[k]) * weight);
                }
                if let Some(keys) = &track.rotation
                    && let (Some(turn), Some(start)) = (keys.at(added.time), keys.at(0.0))
                {
                    // The turn from the clip's start to now, in the parent, put before the pose's own.
                    let by = slerp(REST_TURN, times(turn, conjugate(start)), weight);
                    local.rotation = normalised(times(by, local.rotation));
                }
            }
        }
        for added in added.iter().filter(|added| added.layer == Layer::Over) {
            let Some(clip) = rig.clips.get(added.clip) else { continue };
            let weight = added.weight.min(1.0);
            for (local, track) in locals.iter_mut().zip(&clip.tracks) {
                if let Some(value) = track.translation.as_ref().and_then(|keys| keys.at(added.time)) {
                    (0..3).for_each(|k| local.translation[k] = local.translation[k] * (1.0 - weight) + value[k] * weight);
                }
                if let Some(turn) = track.rotation.as_ref().and_then(|keys| keys.at(added.time)) {
                    // Towards the overlay's turn the short way round, then back to a unit turn.
                    let sign = if dot(&local.rotation, &turn) < 0.0 { -1.0 } else { 1.0 };
                    local.rotation = normalised(std::array::from_fn(|k| local.rotation[k] * (1.0 - weight) + turn[k] * sign * weight));
                }
                if let Some(value) = track.scale.as_ref().and_then(|keys| keys.at(added.time)) {
                    (0..3).for_each(|k| local.scale[k] = local.scale[k] * (1.0 - weight) + value[k] * weight);
                }
            }
        }
    }
}

/// A translation or scale whose clips' weighted `sum` came to `total`: their mean, topped up with
/// the rest it holds where the weights come to less than one, or the rest where no clip moves it.
fn mean(value: &mut [f32; 3], sum: [f32; 3], total: f64) {
    if total <= 0.0 {
        return;
    }
    if total < 1.0 {
        let rest = (1.0 - total) as f32;
        *value = std::array::from_fn(|k| sum[k] + value[k] * rest);
    } else {
        let total = total as f32;
        *value = sum.map(|c| c / total);
    }
}

/// A turn whose clips' weighted `sum` came to `total`: made of unit length, topped up first with
/// the rest it holds, on the sum's side of the sphere, where the weights come to less than one, or
/// the rest where no clip moves it.
fn turned(value: &mut [f32; 4], sum: [f32; 4], total: f64) {
    if total <= 0.0 {
        return;
    }
    let mut sum = sum;
    if total < 1.0 {
        let rest = (1.0 - total) as f32 * if dot(&sum, value) < 0.0 { -1.0 } else { 1.0 };
        (0..4).for_each(|k| sum[k] += value[k] * rest);
    }
    *value = normalised(sum);
}
