//! A skinned model's skeleton and its animation clips (the soldier's, baked by
//! `tools/character/build_character.py`), and the posing of it: clips sampled at a time and mixed by
//! weight into one pose, as the browser's animation mixer does, then turned into the matrices the
//! engine's `figure_vs` moves each vertex by. There is no Vulkan in it.

use std::collections::HashMap;

/// A 3 × 4 matrix, a row after the other: a turn, a scale and a move, with the last row of the 4 × 4
/// it stands for left out. `Joint` in `world.wgsl` is the same.
pub type Affine = [f32; 12];

pub const IDENTITY: Affine = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];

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

/// One property of one joint over a clip: its values at their times, seconds, in order.
#[derive(Clone, Debug, Default)]
pub struct Keys<const N: usize> {
    pub times: Vec<f32>,
    pub values: Vec<[f32; N]>,
    /// Whether a value holds until the next one, or runs straight to it.
    pub step: bool,
}

impl<const N: usize> Keys<N> {
    /// The value at `time`, held at either end. A quaternion comes out not quite of unit length.
    fn at(&self, time: f32) -> Option<[f32; N]> {
        let (first, last) = (self.values.first()?, self.values.last()?);
        let after = self.times.partition_point(|&t| t <= time);
        if after == 0 {
            return Some(*first);
        }
        if after >= self.times.len().min(self.values.len()) {
            return Some(*last);
        }
        let (a, b) = (self.values[after - 1], self.values[after]);
        if self.step {
            return Some(a);
        }
        let span = self.times[after] - self.times[after - 1];
        let share = if span > 0.0 { (time - self.times[after - 1]) / span } else { 0.0 };
        // A quaternion and its negative are one turn: the short way round between two keys.
        let sign = if N == 4 && a.iter().zip(&b).map(|(a, b)| a * b).sum::<f32>() < 0.0 { -1.0 } else { 1.0 };
        Some(std::array::from_fn(|k| a[k] + (b[k] * sign - a[k]) * share))
    }
}

/// What a clip does to one joint. A property it leaves alone stays at the joint's rest.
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
        let mut world: Vec<Affine> = Vec::with_capacity(self.joints.len());
        for (joint, local) in self.joints.iter().zip(locals) {
            let parent = joint.parent.map_or(self.base, |parent| world[parent]);
            world.push(mul(&parent, &local.matrix()));
        }
        world
    }

    /// The matrices that move a vertex bound to each joint, from the model as it was bound to the
    /// pose `locals`, added to `palette`.
    pub fn skin(&self, locals: &[Local], palette: &mut Vec<Affine>) {
        let world = self.placed(locals);
        palette.extend(world.iter().zip(&self.joints).map(|(world, joint)| mul(world, &joint.inverse_bind)));
    }
}

/// Clips being mixed into one pose: each adds its joints at a time, by a weight.
#[derive(Clone, Debug, Default)]
pub struct Mix {
    sums: Vec<Local>,
    weight: f32,
}

impl Mix {
    /// Starts over, with nothing mixed in.
    pub fn clear(&mut self) {
        self.sums.clear();
        self.weight = 0.0;
    }

    /// Mixes clip `clip` of `rig` in as it is `time` seconds into it, by `weight`.
    pub fn add(&mut self, rig: &Rig, clip: usize, time: f32, weight: f32) {
        let Some(clip) = rig.clips.get(clip) else { return };
        if weight <= 0.0 {
            return;
        }
        if self.sums.is_empty() {
            self.sums.resize(rig.joints.len(), Local { translation: [0.0; 3], rotation: [0.0; 4], scale: [0.0; 3] });
        }
        self.weight += weight;
        for ((sum, joint), track) in self.sums.iter_mut().zip(&rig.joints).zip(&clip.tracks) {
            let translation = track.translation.as_ref().and_then(|keys| keys.at(time)).unwrap_or(joint.rest.translation);
            let rotation = track.rotation.as_ref().and_then(|keys| keys.at(time)).unwrap_or(joint.rest.rotation);
            let scale = track.scale.as_ref().and_then(|keys| keys.at(time)).unwrap_or(joint.rest.scale);
            // The same way round as what is mixed in already, so two clips' turns add and do not cancel.
            let sign = if sum.rotation.iter().zip(&rotation).map(|(a, b)| a * b).sum::<f32>() < 0.0 { -weight } else { weight };
            for k in 0..3 {
                sum.translation[k] += translation[k] * weight;
                sum.scale[k] += scale[k] * weight;
            }
            for (sum, turn) in sum.rotation.iter_mut().zip(rotation) {
                *sum += turn * sign;
            }
        }
    }

    /// The pose mixed: each joint's place in its parent. With nothing mixed in it is the rest pose.
    pub fn pose(&self, rig: &Rig) -> Vec<Local> {
        if self.weight <= 0.0 || self.sums.len() != rig.joints.len() {
            return rig.joints.iter().map(|joint| joint.rest).collect();
        }
        self.sums
            .iter()
            .zip(&rig.joints)
            .map(|(sum, joint)| {
                let length = sum.rotation.iter().map(|c| c * c).sum::<f32>().sqrt();
                Local {
                    translation: sum.translation.map(|c| c / self.weight),
                    rotation: if length > 1e-6 { sum.rotation.map(|c| c / length) } else { joint.rest.rotation },
                    scale: sum.scale.map(|c| c / self.weight),
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::FRAC_1_SQRT_2;

    fn near(a: [f32; 3], b: [f32; 3]) -> bool {
        a.iter().zip(&b).all(|(a, b)| (a - b).abs() < 1e-4)
    }

    /// An arm of two bones, each a metre long along +y, the second on the end of the first, with a
    /// clip that bends the elbow a quarter turn about +z over a second.
    fn arm() -> Rig {
        let bone = |name: &str, parent, y: f32| Joint {
            name: name.into(),
            parent,
            rest: Local { translation: [0.0, if parent.is_some() { 1.0 } else { 0.0 }, 0.0], ..Local::REST },
            inverse_bind: [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, -y, 0.0, 0.0, 1.0, 0.0],
        };
        let bend = Keys { times: vec![0.0, 1.0], values: vec![[0.0, 0.0, 0.0, 1.0], [0.0, 0.0, FRAC_1_SQRT_2, FRAC_1_SQRT_2]], step: false };
        let clip = Clip { name: "bend".into(), duration: 1.0, tracks: vec![Track::default(), Track { rotation: Some(bend), ..Track::default() }] };
        let still = Clip { name: "still".into(), duration: 1.0, tracks: vec![Track::default(), Track::default()] };
        Rig::new(vec![bone("upper", None, 0.0), bone("fore", Some(0), 1.0)], IDENTITY, vec![clip, still])
    }

    #[test]
    fn a_rig_at_rest_leaves_every_vertex_where_it_was_bound() {
        let rig = arm();
        let mut palette = Vec::new();
        rig.skin(&Mix::default().pose(&rig), &mut palette);
        for matrix in &palette {
            assert!(near(apply(matrix, [0.3, 1.7, -0.2]), [0.3, 1.7, -0.2]), "{matrix:?}");
        }
    }

    #[test]
    fn a_bent_elbow_swings_the_hand_about_it_and_leaves_the_upper_arm() {
        let rig = arm();
        let mut mix = Mix::default();
        mix.add(&rig, rig.clip("bend").unwrap(), 1.0, 1.0);
        let mut palette = Vec::new();
        rig.skin(&mix.pose(&rig), &mut palette);
        // The hand, two metres up the straight arm, is now a metre out to -x from the elbow.
        assert!(near(apply(&palette[1], [0.0, 2.0, 0.0]), [-1.0, 1.0, 0.0]), "{:?}", apply(&palette[1], [0.0, 2.0, 0.0]));
        assert!(near(apply(&palette[0], [0.0, 0.5, 0.0]), [0.0, 0.5, 0.0]));
    }

    #[test]
    fn two_clips_mixed_evenly_meet_half_way() {
        let rig = arm();
        let mut mix = Mix::default();
        mix.add(&rig, rig.clip("bend").unwrap(), 1.0, 0.5);
        mix.add(&rig, rig.clip("still").unwrap(), 0.0, 0.5);
        let mut palette = Vec::new();
        rig.skin(&mix.pose(&rig), &mut palette);
        // An eighth of a turn: the hand is up and out by the same.
        let hand = apply(&palette[1], [0.0, 2.0, 0.0]);
        assert!(near(hand, [-FRAC_1_SQRT_2, 1.0 + FRAC_1_SQRT_2, 0.0]), "{hand:?}");
    }

    #[test]
    fn a_clip_is_held_at_its_ends_and_runs_straight_between_its_keys() {
        let keys = Keys { times: vec![1.0, 2.0], values: vec![[0.0, 0.0, 0.0], [2.0, 0.0, 0.0]], step: false };
        assert_eq!(keys.at(0.0), Some([0.0, 0.0, 0.0]));
        assert_eq!(keys.at(1.5), Some([1.0, 0.0, 0.0]));
        assert_eq!(keys.at(9.0), Some([2.0, 0.0, 0.0]));
        let held = Keys { step: true, ..keys };
        assert_eq!(held.at(1.9), Some([0.0, 0.0, 0.0]));
    }
}
