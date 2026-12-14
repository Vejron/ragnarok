//! The poses ([PEOPLE.md#the-far-crowd](../../../../docs/PEOPLE.md#the-far-crowd)) of the soldiers the gait (`gait`) moves
//! on. One drawn on its own bones near the camera gets its pose as each joint's place in its parent
//! (`mix_gait`); one drawn far off, with the far crowd, is posed here rather than on bones of its own
//! (`FarPoses::pose_gait`): its clips mixed (`rig::Mix`), its ops laid on (`turns`), and made into the
//! matrices each bone moves its vertices by from the model, kept by the soldier's key until its next
//! pose. Each frame every soldier drawn far off is placed in the world (`place`): its model's matrix
//! times each of them.

use super::gait::{Drawn, Op};
use super::turns;
use rig::{Affine, Local, Mix, Rig, mul};

/// How many numbers an op takes as the browser reads it (`sim-wasm`'s `opsPtr`): what it is (`TURN`,
/// `SQUARE`, `SCALE` or `PLACE`) and four of its own.
pub const OP: usize = 5;
/// `[TURN, joint, axis, angle, 0]`: joint turned by `angle` radians about the model's x (0), y (1) or
/// z (2) axis (`turns::turn`).
pub const TURN: f32 = 1.0;
/// `[SQUARE, hips, pelvis, share, 0]`: the trunk squared over the hips at rest by `share`
/// (`turns::square`).
pub const SQUARE: f32 = 2.0;
/// `[SCALE, joint, x, y, z]`: joint given that scale (`turns::scale`).
pub const SCALE: f32 = 3.0;
/// `[PLACE, joint, x, y, z]`: joint put there in its parent, metres (`turns::place`).
pub const PLACE: f32 = 4.0;
/// How many numbers a soldier's place in a frame takes (`place`): its key, or -1 for a slot this
/// leaves alone, and its model's matrix in the world, 16 numbers a column after the other.
pub const PLACED: usize = 17;
/// How many numbers a joint's place in its parent takes (`locals`): x, y, z, metres, its turn x, y, z,
/// w, and its scale along x, y and z.
pub const LOCAL: usize = 10;
/// The most soldiers kept: a key at or past it is not one.
pub const MOST: usize = 1 << 16;

/// What is kept of one soldier: its pose, and what each joint moves its vertices by from the model.
#[derive(Clone, Debug, Default)]
struct Figure {
    locals: Vec<Local>,
    skin: Vec<Affine>,
    /// Whether it has been posed, or given its skin (`set_skin`), since it was last forgotten.
    posed: bool,
}

/// The far crowd's poses, by each soldier's key.
#[derive(Debug)]
pub struct FarPoses {
    rig: Rig,
    /// What is above the skeleton in the model turns it by this (`turns::turn_of`).
    above: [f32; 4],
    mix: Mix,
    /// Each joint's place in the model, worked out for the pose being made.
    world: Vec<Affine>,
    figures: Vec<Figure>,
}

impl FarPoses {
    pub fn new(rig: Rig) -> Self {
        let above = turns::turn_of(&rig.base);
        Self { rig, above, mix: Mix::default(), world: Vec::new(), figures: Vec::new() }
    }

    pub fn rig(&self) -> &Rig {
        &self.rig
    }

    /// Poses soldier `key` from its gait (`gait::Figure`'s `clips` and `ops`): the clips mixed, the ops
    /// laid on, and its skin kept by its key until its next pose.
    pub fn pose_gait(&mut self, key: usize, clips: &[Drawn], ops: &[Op]) {
        if key >= MOST {
            return;
        }
        let Self { rig, above, mix, world, figures } = self;
        if figures.len() <= key {
            figures.resize_with(key + 1, Figure::default);
        }
        let figure = &mut figures[key];
        mix_gait(rig, *above, mix, clips, ops, &mut figure.locals);
        rig.placed_into(&figure.locals, world);
        figure.skin.clear();
        figure.skin.extend(world.iter().zip(&rig.joints).map(|(world, joint)| mul(world, &joint.inverse_bind)));
        figure.posed = true;
    }

    /// `clips` mixed and `ops` laid on into `locals`, each joint's place in its parent, with nothing
    /// kept here: the pose of a soldier drawn on its own bones.
    pub fn mix_gait(&mut self, clips: &[Drawn], ops: &[Op], locals: &mut Vec<Local>) {
        mix_gait(&self.rig, self.above, &mut self.mix, clips, ops, locals);
    }

    /// Gives soldier `key` the skin `columns` holds, posed some other way (on its own bones, by the
    /// browser): what each joint moves its vertices by from the model, 4 × 4 a joint, a column after
    /// the other. It is kept until its next pose.
    pub fn set_skin(&mut self, key: usize, columns: &[f32]) {
        if key >= MOST {
            return;
        }
        if self.figures.len() <= key {
            self.figures.resize_with(key + 1, Figure::default);
        }
        let figure = &mut self.figures[key];
        // Its pose is not this skin's: it is not kept.
        figure.locals.clear();
        figure.skin.clear();
        figure.skin.extend(columns.chunks_exact(16).take(self.rig.joints.len()).map(|m| std::array::from_fn(|i| m[i % 4 * 4 + i / 4])));
        figure.posed = true;
    }

    /// Places the soldiers of the first `count` slots of `places` (`PLACED` numbers a slot) in the
    /// world: writes into `out`, at each slot's own `16 × joints` numbers, what each joint moves its
    /// vertices by in the world, its model's matrix times its skin, 4 × 4 a column after the other.
    /// A slot of key -1, or of a soldier never posed, is left as it is.
    pub fn place(&self, places: &[f32], count: usize, out: &mut [f32]) {
        let joints = self.rig.joints.len();
        for (slot, place) in places.chunks_exact(PLACED).take(count).enumerate() {
            if place[0] < 0.0 {
                continue;
            }
            let Some(figure) = self.figures.get(place[0] as usize).filter(|figure| figure.posed) else { continue };
            let Some(out) = out.get_mut(slot * joints * 16..(slot + 1) * joints * 16) else { break };
            // The model's matrix as rows: it turns, scales and moves, so its last row is 0, 0, 0, 1.
            let m = &place[1..];
            let model: Affine = std::array::from_fn(|i| m[i % 4 * 4 + i / 4]);
            for (skin, out) in figure.skin.iter().zip(out.chunks_exact_mut(16)) {
                let world = mul(&model, skin);
                for column in 0..4 {
                    for row in 0..3 {
                        out[column * 4 + row] = world[row * 4 + column];
                    }
                    out[column * 4 + 3] = if column == 3 { 1.0 } else { 0.0 };
                }
            }
        }
    }

    /// Soldier `key`'s pose as it was last posed, each joint's place in its parent; none if it has
    /// not been posed here since it was forgotten, or was only given its skin.
    pub fn locals(&self, key: usize) -> Option<&[Local]> {
        self.figures.get(key).filter(|figure| figure.posed && !figure.locals.is_empty()).map(|figure| figure.locals.as_slice())
    }

    /// Forgets soldier `key`: it is gone, or drawn some other way.
    pub fn forget(&mut self, key: usize) {
        if let Some(figure) = self.figures.get_mut(key) {
            figure.posed = false;
            figure.locals.clear();
        }
    }
}

/// `clips` mixed by `mix` into `locals`, and `ops` laid on them in order; `above` is what is above the
/// skeleton in the model (`turns::turn_of`). The Quest poses its figures by it (`quest/figures.rs`).
pub fn mix_gait(rig: &Rig, above: [f32; 4], mix: &mut Mix, clips: &[Drawn], ops: &[Op], locals: &mut Vec<Local>) {
    mix.clear();
    for clip in clips {
        mix.layer(clip.clip, clip.time as f32, clip.weight as f32, clip.layer);
    }
    mix.pose_into(rig, locals);
    for op in ops {
        match *op {
            Op::Turn { joint, axis, angle } => {
                let mut about = [0.0; 3];
                about[usize::from(axis).min(2)] = 1.0;
                turns::turn(rig, above, locals, joint, about, angle as f32);
            }
            Op::Square { hips, pelvis, share } => turns::square(rig, locals, hips, pelvis, share as f32),
            Op::Scale { joint, scale } => turns::scale(locals, joint, scale.map(|x| x as f32)),
            Op::Place { joint, at } => turns::place(locals, joint, at.map(|x| x as f32)),
        }
    }
}
