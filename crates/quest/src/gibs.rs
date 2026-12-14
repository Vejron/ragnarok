//! How a soldier comes apart (the browser's `gibs.ts` and `gore.ts`): their outfit cut into rigid
//! pieces, one a limb, each riding the joint that moves it most, so a piece can be taken out of the
//! pose and thrown. A headshot takes the head off and the neck sprays; overkill throws every piece;
//! a limb the server says is lost (`Limbs`, which a blast or a car takes) is thrown off.
//! A thrown piece tumbles, bleeds as it flies, lands, lies `LIE` seconds and shrinks away.
//! A stump sprays as its limb comes off, then drips and spots the ground for as long as the server
//! says it bleeds, and a soldier with no legs left smears the ground as they crawl (`Bleeds`).
//! A hit bleeds from the part it struck as the figure is posed (`wound`), and a round leaves the
//! muzzle of the gun as it is drawn in their hands (`Posed::at`).

use std::collections::HashMap;
use shared::protocol::{DEATH_BODY, DEATH_HEAD, DEATH_OVERKILL, Kill, LIMB_ALL, PART_HEAD, LIMB_ARM_L, LIMB_ARM_R, LIMB_BLEED_SHIFT, LIMB_LEG_L, LIMB_LEG_R, LIMB_LEGS};
use shared::quat::{from_axes, rotate, times};
use vkengine::effects;
use vkengine::engine::{Body, FigureData, Finish, MeshData, ShapeId};
use vkengine::particles::Pool;
use vkengine::rig::{Affine, Rig, apply, mul};

/// The pieces a soldier comes apart into. The torso is first: it stays when the rest is thrown off
/// a living body, and goes with everything else in a burst.
pub const PIECES: [&str; 10] = ["torso", "head", "upper_arm_L", "forearm_L", "upper_arm_R", "forearm_R", "thigh_L", "shin_L", "thigh_R", "shin_R"];
const TORSO: usize = 0;
const HEAD: usize = 1;
/// The pieces each `LIMB_*` bit takes off: the whole arm or leg.
const LIMB_PIECES: [(u8, [usize; 2]); 4] = [(LIMB_ARM_L, [2, 3]), (LIMB_ARM_R, [4, 5]), (LIMB_LEG_L, [6, 7]), (LIMB_LEG_R, [8, 9])];
/// The piece of `PIECES` each `LIMB_*` bit takes off: a limb comes off at the elbow or the knee, and
/// the upper arm or the thigh stays on as its stump.
const LIMB_CUTS: [(u8, usize); 4] = [(LIMB_ARM_L, 3), (LIMB_ARM_R, 5), (LIMB_LEG_L, 7), (LIMB_LEG_R, 9)];
/// The body's ends (the build's `people.STUMP_CUTS`): each end's bone, and the piece of `PIECES`
/// whose loss bares it. An end's bone rests shrunk to nothing.
const ENDS: [(&str, usize); 5] = [("stump_upper_arm_L", 3), ("stump_upper_arm_R", 5), ("stump_thigh_L", 7), ("stump_thigh_R", 9), ("stump_chest", HEAD)];
/// A set of pieces, a bit a piece of `PIECES`.
pub type Lost = u16;
/// Every piece.
pub const ALL: Lost = (1 << PIECES.len()) - 1;
/// The piece with the right hand on it, which holds the gun.
pub const RIGHT_HAND: Lost = 1 << 5;

/// Seconds a thrown piece lies before it shrinks away, and how long that takes.
const LIE: f32 = 9.0;
const SHRINK: f32 = 1.0;
/// How high a lying piece's middle is over the ground, metres.
const REST: f64 = 0.12;
/// Pulling a piece down, m/s².
const FALL: f32 = 9.8;
/// Most pieces in the air or lying at once: the oldest go first.
const MOST: usize = 60;
/// Seconds between the drops a flying piece sheds.
const DRIP: f32 = 0.06;
/// How long a cut neck sprays, seconds.
const FOUNTAIN: f32 = 1.6;
/// How far the body of one killed outright is thrown, metres for each m/s of the blow, and the most.
const THROW_REACH: f32 = 0.22;
const THROW_MOST: f32 = 2.4;
/// How long the throw takes, seconds.
const THROW_SECONDS: f32 = 0.45;
/// How long a stump sprays after its limb comes off, seconds, and the drops a second it throws at first.
const SPRAY: f32 = 2.5;
const SPRAY_DROPS: f32 = 60.0;
/// Seconds between a bleeding stump's drips (the browser's `DRIP_MS`), and the drops in each.
const STUMP_DRIP: f32 = 0.25;
const STUMP_DROPS: usize = 3;
/// Seconds between the spots a bleeding soldier leaves on the ground under them.
const SPOT: f32 = 0.6;
/// How far a legless soldier crawls between the stains of their smear, metres, and how wide one is.
const SMEAR_STEP: f64 = 0.35;
const SMEAR_SIZE: f32 = 0.22;
/// Each `LIMB_*` bit's stump: the bone of its end, which stands where the limb is cut through.
const LIMB_ROOTS: [(u8, &str); 4] = [(LIMB_ARM_L, "stump_upper_arm_L"), (LIMB_ARM_R, "stump_upper_arm_R"), (LIMB_LEG_L, "stump_thigh_L"), (LIMB_LEG_R, "stump_thigh_R")];
/// Each bone a limb is cut through when it comes off, and the bone below it.
const CUT_THROUGH: [(&str, &str); 4] = [("upper_arm_L", "forearm_L"), ("upper_arm_R", "forearm_R"), ("thigh_L", "shin_L"), ("thigh_R", "shin_R")];

/// Where each bone a limb is cut through is cut (`CUT_THROUGH`), as the model was bound: the bone's
/// joint, the cut (where its end's bone `stump_<bone>` stands), the way down the limb, and the
/// joint below.
fn cuts_through(rig: &Rig) -> Vec<(usize, [f32; 3], [f32; 3], usize)> {
    CUT_THROUGH
        .iter()
        .filter_map(|&(top, below)| {
            let (joint, end, lower) = (rig.joint(top)?, rig.joint(&format!("stump_{top}"))?, rig.joint(below)?);
            let at = bound_at(&rig.joints[end].inverse_bind);
            let under = bound_at(&rig.joints[lower].inverse_bind);
            Some((joint, at, std::array::from_fn(|k| under[k] - at[k]), lower))
        })
        .collect()
}

/// Which piece the joint named `joint` moves: arms and legs split at the elbow and knee, the hand
/// and what is under it going with the forearm and the foot with the shin; the rest is the torso. A
/// end's bone (`stump_<bone>`) goes with the bone it is on, so a piece cut away carries the
/// end that closes it.
pub fn piece_of(joint: &str) -> usize {
    if let Some(on) = joint.strip_prefix("stump_") {
        return piece_of(on);
    }
    let (base, side) = match joint.strip_suffix("_L").map(|base| (base, "L")).or_else(|| joint.strip_suffix("_R").map(|base| (base, "R"))) {
        Some(split) => split,
        None => (joint, ""),
    };
    let name = match base {
        "head" | "neck" => "head",
        "upper_arm" => if side == "L" { "upper_arm_L" } else { "upper_arm_R" },
        "forearm" | "hand" | "palm" | "fingers" | "thumb" | "thumb2" => if side == "L" { "forearm_L" } else { "forearm_R" },
        "thigh" => if side == "L" { "thigh_L" } else { "thigh_R" },
        "shin" | "foot" | "toes" => if side == "L" { "shin_L" } else { "shin_R" },
        // What the right hand holds rides it.
        "grip" | "grip_hold" | "grip_pistol" | "grip_shoulder" => "forearm_R",
        name if name.starts_with("muzzle_") => "forearm_R",
        _ => "torso",
    };
    PIECES.iter().position(|piece| *piece == name).unwrap_or(TORSO)
}

/// One piece of an outfit, about its own middle: its shape in the engine, the joint whose matrix
/// carries it, and where its middle was as the outfit was bound, metres.
#[derive(Clone, Copy, Debug)]
pub struct Piece {
    pub shape: ShapeId,
    pub joint: usize,
    pub centre: [f32; 3],
}

/// An outfit cut into its pieces, each a mesh about its own middle, the joint that carries it and
/// that middle, by `PIECES`. A triangle goes to the piece of the joint that moves its first corner
/// most; but an upper arm or a thigh is cut through where a lost limb is (`cuts_through`), and what is
/// below goes with the forearm or the shin. Pieces with no triangles are `None`.
pub fn cut(figure: &FigureData, rig: &Rig) -> Vec<Option<(MeshData, usize, [f32; 3])>> {
    let joints: Vec<usize> = rig.joints.iter().map(|joint| piece_of(&joint.name)).collect();
    let through = cuts_through(rig);
    let mut gathered: Vec<Vec<u32>> = vec![Vec::new(); PIECES.len()];
    for triangle in figure.mesh.indices.chunks_exact(3) {
        let skin = figure.skin[triangle[0] as usize];
        let most = usize::from(skin.joints[(0..4).max_by_key(|&k| skin.weights[k]).unwrap_or(0)]);
        let p = figure.mesh.vertices[triangle[0] as usize].position;
        let below = through.iter().find(|cut| cut.0 == most).filter(|(_, at, down, _)| (0..3).map(|k| (p[k] - at[k]) * down[k]).sum::<f32>() > 0.0);
        let piece = below.map_or_else(|| joints.get(most).copied().unwrap_or(TORSO), |cut| joints[cut.3]);
        gathered[piece].extend_from_slice(triangle);
    }
    gathered
        .into_iter()
        .enumerate()
        .map(|(piece, corners)| {
            if corners.is_empty() {
                return None;
            }
            let (mut low, mut high) = ([f32::MAX; 3], [f32::MIN; 3]);
            for &corner in &corners {
                let p = figure.mesh.vertices[corner as usize].position;
                for k in 0..3 {
                    low[k] = low[k].min(p[k]);
                    high[k] = high[k].max(p[k]);
                }
            }
            let centre: [f32; 3] = std::array::from_fn(|k| (low[k] + high[k]) * 0.5);
            let vertices: Vec<_> = corners
                .iter()
                .map(|&corner| {
                    let mut vertex = figure.mesh.vertices[corner as usize];
                    vertex.position = std::array::from_fn(|k| vertex.position[k] - centre[k]);
                    vertex
                })
                .collect();
            let radius = vertices.iter().map(|vertex| vertex.position.iter().map(|c| c * c).sum::<f32>().sqrt()).fold(0.0, f32::max);
            let mesh = MeshData { indices: (0..vertices.len() as u32).collect(), vertices, centre: [0.0; 3], radius };
            let carrier = match PIECES[piece] {
                "torso" => "spine",
                "head" => "head",
                name => name,
            };
            Some((mesh, rig.joint(carrier).unwrap_or(0), centre))
        })
        .collect()
}

/// The joints of `rig` each piece takes with it, as a piece of `PIECES` for each joint.
pub fn joint_pieces(rig: &Rig) -> Vec<usize> {
    rig.joints.iter().map(|joint| piece_of(&joint.name)).collect()
}

/// How the pieces a body has lost are folded out of its pose (`fold`).
#[derive(Clone, Debug, Default)]
pub struct Folding {
    /// The piece of `PIECES` each joint moves.
    pieces: Vec<usize>,
    /// For each joint, where its piece is cut off the body as the model was bound (the top of the
    /// piece: the elbow, the knee, the root of the neck), and the joint that carries that place, the
    /// piece's parent.
    cuts: Vec<(usize, [f32; 3])>,
    /// The body's ends: each end's joint, the joint it rides and the piece whose loss bares it.
    ends: Vec<(usize, usize, usize)>,
    /// The squash each bone a limb is cut through takes once the piece below it is lost, as the model
    /// was bound: the bone's joint, the piece below, and the matrix that squashes it along its length
    /// to the stub it keeps.
    stubs: Vec<(usize, usize, Affine)>,
}

/// How `rig` folds what a body has lost away.
pub fn folding(rig: &Rig) -> Folding {
    let pieces = joint_pieces(rig);
    // Where a piece is cut off: its top joint as its parent carries it, so a squashed stub carries it
    // to the stub's end.
    let cuts = (0..rig.joints.len())
        .map(|joint| {
            let mut top = joint;
            while let Some(parent) = rig.joints[top].parent.filter(|&parent| pieces[parent] == pieces[joint]) {
                top = parent;
            }
            (rig.joints[top].parent.unwrap_or(top), bound_at(&rig.joints[top].inverse_bind))
        })
        .collect();
    let stubs = cuts_through(rig)
        .into_iter()
        .map(|(joint, at, down, lower)| {
            let head = bound_at(&rig.joints[joint].inverse_bind);
            let length = down.iter().zip(at.iter().zip(head)).map(|(d, (a, h))| (a + d - h).powi(2)).sum::<f32>().sqrt();
            let kept = (0..3).map(|k| (at[k] - head[k]).powi(2)).sum::<f32>().sqrt() / length.max(1e-6);
            let axis: [f32; 3] = std::array::from_fn(|k| (at[k] + down[k] - head[k]) / length.max(1e-6));
            (joint, pieces[lower], squash(head, axis, kept))
        })
        .collect();
    let ends = ENDS
        .iter()
        .filter_map(|&(name, closes)| {
            let end = rig.joint(name)?;
            Some((end, rig.joints[end].parent?, closes))
        })
        .collect();
    Folding { pieces, cuts, ends, stubs }
}

/// The matrix that squashes what is along `axis` (a unit vector) from `head` to `kept` of its distance.
fn squash(head: [f32; 3], axis: [f32; 3], kept: f32) -> Affine {
    let mut m = vkengine::rig::IDENTITY;
    for row in 0..3 {
        for col in 0..3 {
            m[row * 4 + col] += (kept - 1.0) * axis[row] * axis[col];
        }
        m[row * 4 + 3] = head[row] - (0..3).map(|col| m[row * 4 + col] * head[col]).sum::<f32>();
    }
    m
}

/// Where a limb's stump is on the body: the joint that carries it once the limb is gone (the upper
/// arm or the thigh it is cut through) and the stump's end, where its end stands, in the model
/// as it was bound, metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stump {
    pub limb: u8,
    pub joint: usize,
    pub at: [f32; 3],
}

/// The stumps of the rig's four limbs, those it has.
pub fn stumps(rig: &Rig) -> Vec<Stump> {
    LIMB_ROOTS
        .iter()
        .filter_map(|&(limb, name)| {
            let root = rig.joint(name)?;
            let joint = rig.joints[root].parent?;
            Some(Stump { limb, joint, at: bound_at(&rig.joints[root].inverse_bind) })
        })
        .collect()
}

/// Where the joint whose inverse bind matrix is `m` was as the model was bound: the point `m`
/// takes to its own origin.
pub fn bound_at(m: &Affine) -> [f32; 3] {
    let [a, b, c, x, d, e, f, y, g, h, i, z] = *m;
    let det = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g);
    if det.abs() < 1e-9 {
        return [0.0; 3];
    }
    // The inverse of the turn and scale, by cofactors, times the move undone.
    let inverse = [[e * i - f * h, c * h - b * i, b * f - c * e], [f * g - d * i, a * i - c * g, c * d - a * f], [d * h - e * g, b * g - a * h, a * e - b * d]];
    inverse.map(|row| -(row[0] * x + row[1] * y + row[2] * z) / det)
}

/// How far above the head's joint the top of the head is, metres: the head's bone, which the rig
/// has none of, since nothing hangs from the head.
const HEAD_TOP: f32 = 0.24;

/// How far out from a bone a wound is at most, towards where the round struck, metres: about the
/// flesh and kit round a limb's or the torso's middle.
const FLESH: f64 = 0.12;

/// A bone of the rig as the model was bound: the piece of `PIECES` it is part of, and its two
/// ends, each the joint that carries it and where it was, metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bone {
    pub piece: usize,
    pub ends: [(usize, [f32; 3]); 2],
}

/// The bones of `rig` a round can strike: each joint's from its parent, with what the hand holds
/// and the root under the feet left out, and the head's from its joint to its top.
pub fn bones(rig: &Rig) -> Vec<Bone> {
    let mut bones: Vec<Bone> = rig
        .joints
        .iter()
        .enumerate()
        .filter_map(|(index, joint)| {
            let parent = joint.parent?;
            let above = &rig.joints[parent];
            if above.name == "root" || joint.name.starts_with("grip") || joint.name.starts_with("muzzle_") || joint.name.starts_with("stump_") {
                return None;
            }
            Some(Bone { piece: piece_of(&above.name), ends: [(parent, bound_at(&above.inverse_bind)), (index, bound_at(&joint.inverse_bind))] })
        })
        .collect();
    if let Some(head) = rig.joint("head") {
        let at = bound_at(&rig.joints[head].inverse_bind);
        bones.push(Bone { piece: HEAD, ends: [(head, at), (head, [at[0], at[1] + HEAD_TOP, at[2]])] });
    }
    bones
}

/// The pieces of `PIECES` a hit on `part` (`PART_*`, a limb by its `LIMB_*` bit) may be on.
fn pieces_struck(part: u8) -> &'static [usize] {
    if part == PART_HEAD {
        return &[HEAD];
    }
    LIMB_PIECES.iter().find(|(limb, _)| *limb == part).map_or(&[TORSO], |(_, pieces)| pieces)
}

/// Where a hit on `part` (`PART_*`, a limb by its `LIMB_*` bit) is on a figure posed as `posed`:
/// on the part's bones at the point nearest `near` (where the server says it struck, metres), out
/// from there towards it by at most `FLESH`; with nothing to go by, the middle of the part. None if
/// the rig has no bone of the part.
pub fn wound(bones: &[Bone], posed: &Posed, part: u8, near: Option<[f64; 3]>) -> Option<[f64; 3]> {
    let pieces = pieces_struck(part);
    let segments: Vec<[[f64; 3]; 2]> = bones
        .iter()
        .filter(|bone| pieces.contains(&bone.piece))
        .filter_map(|bone| Some([posed.at(bone.ends[0].0, bone.ends[0].1)?, posed.at(bone.ends[1].0, bone.ends[1].1)?]))
        .collect();
    if segments.is_empty() {
        return None;
    }
    let Some(near) = near else {
        let count = segments.len() as f64;
        return Some(std::array::from_fn(|k| segments.iter().map(|[a, b]| (a[k] + b[k]) * 0.5).sum::<f64>() / count));
    };
    let closest = |[a, b]: &[[f64; 3]; 2]| -> [f64; 3] {
        let along: [f64; 3] = std::array::from_fn(|k| b[k] - a[k]);
        let length = along.iter().map(|c| c * c).sum::<f64>();
        let share = if length > 0.0 { ((0..3).map(|k| (near[k] - a[k]) * along[k]).sum::<f64>() / length).clamp(0.0, 1.0) } else { 0.0 };
        std::array::from_fn(|k| a[k] + along[k] * share)
    };
    let gap = |p: &[f64; 3]| (0..3).map(|k| (near[k] - p[k]).powi(2)).sum::<f64>();
    let on = segments.iter().map(closest).min_by(|p, q| gap(p).total_cmp(&gap(q)))?;
    let out = gap(&on).sqrt();
    let reach = if out > FLESH { FLESH / out } else { 1.0 };
    Some(std::array::from_fn(|k| on[k] + (near[k] - on[k]) * reach))
}

/// The pieces a `LIMB_*` mask of lost limbs takes off.
pub fn limbs_lost(limbs: u8) -> Lost {
    LIMB_CUTS.iter().filter(|(bit, _)| limbs & bit != 0).fold(0, |lost, (_, piece)| lost | 1 << piece)
}

/// The limbs (`LIMB_*`) whose pieces are among `thrown`.
pub fn severed(thrown: Lost) -> u8 {
    LIMB_CUTS.iter().filter(|(_, piece)| thrown & 1 << piece != 0).fold(0, |limbs, (bit, _)| limbs | bit)
}

/// The pieces a death of `style` (`DEATH_*`) takes off: the head for a headshot, everything for
/// overkill. A blast's or a car's limbs come off by `Limbs`.
pub fn death_lost(style: u8) -> Lost {
    match style {
        DEATH_HEAD => 1 << HEAD,
        DEATH_OVERKILL => ALL,
        _ => 0,
    }
}

/// The way a body killed with a blow towards `yaw` is thrown (0 faces -z, as a look does).
pub fn along(yaw: f32) -> [f32; 3] {
    [-yaw.sin(), 0.0, -yaw.cos()]
}

/// Takes the pieces in `lost` out of a pose (the joints' matrices in `palette`, from `pose`): an upper
/// arm or a thigh whose limb is lost is squashed to the stub it keeps, what each lost piece carries
/// folds into the point it was cut off at, so the skin that blends into it from the body narrows to
/// there, and the end that closes the body is grown to its size, riding the bone it is on as
/// it was before any squash.
pub fn fold(palette: &mut [Affine], pose: usize, folding: &Folding, lost: Lost) {
    let Some(posed) = palette.get_mut(pose..pose + folding.pieces.len()) else { return };
    for &(end, on, closes) in &folding.ends {
        if lost & 1 << closes != 0 && lost & 1 << folding.pieces[on] == 0 {
            posed[end] = posed[on];
        }
    }
    for &(joint, below, ref squash) in &folding.stubs {
        if lost & 1 << below != 0 && lost & 1 << folding.pieces[joint] == 0 {
            posed[joint] = mul(&posed[joint], squash);
        }
    }
    // Joints come after their parents, so a piece's top is folded first; and a matrix folded into a
    // point still takes anything to that point.
    for (joint, &piece) in folding.pieces.iter().enumerate() {
        if lost & 1 << piece != 0 {
            let (carrier, bound) = folding.cuts[joint];
            let [x, y, z] = apply(&posed[carrier], bound);
            posed[joint] = [0.0, 0.0, 0.0, x, 0.0, 0.0, 0.0, y, 0.0, 0.0, 0.0, z];
        }
    }
}

/// A piece in the air or lying.
struct Thrown {
    shape: ShapeId,
    position: [f64; 3],
    velocity: [f32; 3],
    turn: [f32; 4],
    spin: [f32; 3],
    /// Where it comes to rest, metres, once it has come down there.
    ground: f64,
    /// Seconds it has lain, `None` in the air.
    lying: Option<f32>,
    drip: f32,
    scale: f32,
    /// The colour its outfit is painted, linear, as its wearer's was tinted.
    outfit: Option<[f32; 3]>,
}

/// Where the blood of a piece that landed, or of a neck, stains the ground, and how big, metres.
#[derive(Debug)]
pub struct Landed {
    pub at: [f64; 3],
    pub size: f32,
}

/// A neck that sprays.
struct Fountain {
    at: [f64; 3],
    left: f32,
    ground: f64,
}

/// Every piece thrown and every neck spraying.
#[derive(Default)]
pub struct Gibs {
    thrown: Vec<Thrown>,
    fountains: Vec<Fountain>,
}

/// What a figure that comes apart is: where it is in the world and turned, its pose in the frame's
/// palette, and the height of the ground under it.
pub struct Posed<'a> {
    pub position: [f64; 3],
    pub orientation: [f32; 4],
    pub palette: &'a [Affine],
    pub ground: f64,
    /// The colour their outfit is tinted (`models::outfit`), which the pieces thrown off keep.
    pub outfit: Option<[f32; 3]>,
}

impl Posed<'_> {
    /// Where a point of the model as it was bound, `bound` metres, carried by `joint`, is in the
    /// world as the figure is posed, metres; None if the pose has no such joint.
    pub fn at(&self, joint: usize, bound: [f32; 3]) -> Option<[f64; 3]> {
        let point = rotate(self.orientation, apply(self.palette.get(joint)?, bound));
        Some(std::array::from_fn(|k| self.position[k] + f64::from(point[k])))
    }
}

impl Gibs {
    /// Throws the pieces in `lost` of a figure posed as `posed`, the blow going towards `yaw`
    /// (0 faces -z) at `power` m/s: each from where its joint has it now. A head that comes off
    /// leaves the neck spraying.
    pub fn throw(&mut self, pieces: &[Option<Piece>], lost: Lost, posed: &Posed, yaw: f32, power: f32, pool: &mut Pool) {
        let along = along(yaw);
        let burst = lost == ALL;
        for (index, piece) in pieces.iter().enumerate() {
            let Some(piece) = piece.filter(|_| lost & 1 << index != 0) else { continue };
            let Some(matrix) = posed.palette.get(piece.joint) else { continue };
            let middle = rotate(posed.orientation, apply(matrix, piece.centre));
            let position = std::array::from_fn(|k| posed.position[k] + f64::from(middle[k]));
            let turn = times(posed.orientation, turn_of(matrix));
            let push = if burst { power * 0.6 } else { power * 0.35 };
            let out = pool.roll(0.0, std::f32::consts::TAU);
            let velocity = [
                along[0] * push + out.cos() * pool.roll(1.0, 3.5),
                pool.roll(2.5, 5.0) + if index == HEAD { 1.5 } else { 0.0 },
                along[2] * push + out.sin() * pool.roll(1.0, 3.5),
            ];
            let spin = std::array::from_fn(|_| pool.roll(-12.0, 12.0));
            effects::blood(pool, position, [velocity[0] * 0.2, 0.5, velocity[2] * 0.2], 0.8, posed.ground);
            self.thrown.push(Thrown { shape: piece.shape, position, velocity, turn, spin, ground: posed.ground, lying: None, drip: 0.0, scale: 1.0, outfit: posed.outfit });
            if index == HEAD && !burst {
                let neck = rotate(posed.orientation, apply(matrix, [piece.centre[0], piece.centre[1] - 0.12, piece.centre[2]]));
                self.fountains.push(Fountain { at: std::array::from_fn(|k| posed.position[k] + f64::from(neck[k])), left: FOUNTAIN, ground: posed.ground });
            }
        }
        if self.thrown.len() > MOST {
            self.thrown.drain(..self.thrown.len() - MOST);
        }
    }

    /// Moves on by `seconds`: pieces fly, tumble and bleed, land on the ground under them
    /// (`ground_at`, metres, for a place) and lie, then shrink away; necks spray. Returns where blood
    /// came down this frame.
    pub fn advance(&mut self, seconds: f32, pool: &mut Pool, ground_at: impl Fn([f64; 3]) -> Option<f64>) -> Vec<Landed> {
        let mut landed = Vec::new();
        for piece in &mut self.thrown {
            match &mut piece.lying {
                Some(lain) => {
                    *lain += seconds;
                    piece.scale = (1.0 - (*lain - LIE) / SHRINK).clamp(0.0, 1.0);
                }
                None => {
                    piece.velocity[1] -= FALL * seconds;
                    for k in 0..3 {
                        piece.position[k] += f64::from(piece.velocity[k] * seconds);
                    }
                    let angle = (piece.spin.iter().map(|c| c * c).sum::<f32>()).sqrt() * seconds;
                    if angle > 0.0 {
                        let axis = piece.spin.map(|c| c * seconds / angle);
                        let (sin, cos) = (angle * 0.5).sin_cos();
                        piece.turn = normalised(times([axis[0] * sin, axis[1] * sin, axis[2] * sin, cos], piece.turn));
                    }
                    piece.drip -= seconds;
                    if piece.drip <= 0.0 {
                        piece.drip = DRIP;
                        effects::blood(pool, piece.position, [0.0, -1.0, 0.0], 0.15, piece.ground);
                    }
                    if piece.velocity[1] < 0.0 && piece.position[1] - REST <= piece.ground {
                        // Where it actually came down, which the ground it was thrown from need not be.
                        piece.ground = ground_at(piece.position).unwrap_or(piece.ground);
                        if piece.position[1] - REST <= piece.ground {
                            piece.position[1] = piece.ground + REST;
                            piece.lying = Some(0.0);
                            // Lying on its side, still turned about the up as it fell.
                            piece.turn = flat(piece.turn);
                            landed.push(Landed { at: [piece.position[0], piece.ground, piece.position[2]], size: pool.roll(0.15, 0.3) });
                        }
                    }
                }
            }
        }
        self.thrown.retain(|piece| piece.scale > 0.0);
        for fountain in &mut self.fountains {
            fountain.left -= seconds;
            let strength = (fountain.left / FOUNTAIN).max(0.0);
            if pool.roll(0.0, 1.0) < seconds * 30.0 {
                let out = pool.roll(0.0, std::f32::consts::TAU);
                effects::blood(pool, fountain.at, [out.cos() * 0.3, 1.0, out.sin() * 0.3], 0.5 * strength + 0.1, fountain.ground);
            }
        }
        for fountain in self.fountains.iter().filter(|fountain| fountain.left <= 0.0) {
            landed.push(Landed { at: [fountain.at[0], fountain.ground, fountain.at[2]], size: 0.45 });
        }
        self.fountains.retain(|fountain| fountain.left > 0.0);
        landed
    }

    /// The pieces as bodies to draw this frame.
    pub fn bodies(&self, out: &mut Vec<Body>) {
        out.extend(self.thrown.iter().map(|piece| Body { shape: piece.shape, position: piece.position, orientation: piece.turn, scale: piece.scale, glow: 0.0, finish: Finish { paint: piece.outfit, ..Finish::FIGURE } }));
    }

    /// Lets everything go, for a new session.
    pub fn forget(&mut self) {
        self.thrown.clear();
        self.fountains.clear();
    }
}

/// What has become of each soldier in sight: the pieces they have lost and, once dead, how they
/// were killed and how long ago.
#[derive(Default)]
pub struct Fates {
    /// How each one the server said was killed died, until their body is seen to drop: the
    /// `DEATH_*` style, the way the blow went (`along`) and how hard, m/s.
    kills: HashMap<u32, (u8, f32, f32)>,
    fates: HashMap<u32, Fate>,
}

#[derive(Clone, Copy, Debug, Default)]
struct Fate {
    /// The pieces not drawn at the last frame.
    lost: Lost,
    /// Those their death took, until they stand again.
    taken: Lost,
    /// The way the body was thrown, how hard, seconds since, and the `DEATH_*` style, once dead.
    died: Option<(f32, f32, f32, u8)>,
    /// Whether it was in sight this frame.
    seen: bool,
}

/// What to do with a soldier this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fated {
    /// The pieces not to draw.
    pub lost: Lost,
    /// Those of them lost since the last frame, to throw, and the blow's way and strength.
    pub thrown: Lost,
    pub yaw: f32,
    pub power: f32,
    /// How they died (`DEATH_*`), once dead.
    pub style: u8,
    /// How far the body has been thrown from where the server has it, metres.
    pub offset: [f32; 3],
}

impl Fates {
    /// The server said someone was killed.
    pub fn killed(&mut self, kill: &Kill) {
        self.kills.insert(kill.victim, (kill.style, f32::from(kill.yaw) / 1000.0, f32::from(kill.power) / 5.0));
    }

    /// Soldier `id` is in sight, `dead` or not, without the limbs in `limbs` (`Limbs::lost`), each
    /// frame of `seconds`. One first seen like that is drawn so, but nothing of them is thrown.
    pub fn soldier(&mut self, id: u32, dead: bool, limbs: u8, seconds: f32) -> Fated {
        let known = self.fates.contains_key(&id);
        let fate = self.fates.entry(id).or_default();
        fate.seen = true;
        if !dead {
            fate.died = None;
            fate.taken = 0;
        } else if fate.died.is_none() {
            let (style, yaw, power) = self.kills.remove(&id).unwrap_or((DEATH_BODY, 0.0, 0.0));
            // Thrown only if seen to drop.
            fate.died = Some((yaw, if known { power } else { 0.0 }, 0.0, style));
            fate.taken = death_lost(style);
        }
        if let Some((_, _, since, _)) = &mut fate.died {
            *since += seconds;
        }
        let lost = limbs_lost(limbs & LIMB_ALL) | fate.taken;
        let thrown = if known { lost & !fate.lost } else { 0 };
        fate.lost = lost;
        let (yaw, power, since, style) = fate.died.unwrap_or((0.0, 0.0, 0.0, DEATH_BODY));
        let reach = thrown_by(power, since);
        let way = along(yaw);
        Fated { lost, thrown, yaw, power, style, offset: [way[0] * reach, 0.0, way[2] * reach] }
    }

    /// Soldier `id` was told its fate this frame but not drawn (the frame had no room for their
    /// joints): what they lost in it, `thrown`, is thrown in the next frame they are drawn in.
    pub fn spare(&mut self, id: u32, thrown: Lost) {
        if let Some(fate) = self.fates.get_mut(&id) {
            fate.lost &= !thrown;
        }
    }

    /// Forgets those not seen since the last sweep.
    pub fn sweep(&mut self) {
        self.fates.retain(|_, fate| std::mem::take(&mut fate.seen));
    }

    /// Lets everyone go, for a new session.
    pub fn forget(&mut self) {
        self.kills.clear();
        self.fates.clear();
    }
}

/// How each soldier in sight bleeds from where they have lost limbs.
#[derive(Default)]
pub struct Bleeds {
    soldiers: HashMap<u32, Bleeding>,
}

#[derive(Clone, Copy, Debug, Default)]
struct Bleeding {
    /// Seconds each stump has still to spray, by `LIMB_ROOTS`.
    spray: [f32; 4],
    /// Seconds to the next drip and the next spot on the ground.
    drip: f32,
    spot: f32,
    /// Where the last stain of a crawler's smear was laid.
    crawled: Option<[f64; 3]>,
    seen: bool,
}

/// A soldier in sight as their stumps bleed: `limbs` is their `Limbs::lost` (lost limbs low,
/// bleeding stumps above `LIMB_BLEED_SHIFT`) and `severed` the limbs lost since the last frame.
pub struct Wounded<'a> {
    pub id: u32,
    pub limbs: u8,
    pub severed: u8,
    pub dead: bool,
    pub posed: &'a Posed<'a>,
}

impl Bleeds {
    /// One frame of `seconds` of a soldier `wounded`, whose rig's stumps are `stumps`: a limb just
    /// lost leaves its stump spraying, a bleeding stump drips and spots the ground under them, and
    /// a legless one still alive smears it as they crawl. Where blood is to stain the ground is
    /// added to `landed`.
    pub fn soldier(&mut self, wounded: &Wounded, stumps: &[Stump], seconds: f32, pool: &mut Pool, landed: &mut Vec<Landed>) {
        let bleeding = (wounded.limbs >> LIMB_BLEED_SHIFT) & LIMB_ALL;
        let state = self.soldiers.entry(wounded.id).or_default();
        state.seen = true;
        let posed = wounded.posed;
        let at = |stump: &Stump| -> [f64; 3] { posed.at(stump.joint, stump.at).unwrap_or([posed.position[0], posed.position[1] + 1.2, posed.position[2]]) };
        let dripping = state.drip <= seconds;
        state.drip = if dripping { STUMP_DRIP } else { state.drip - seconds };
        for stump in stumps {
            let Some(slot) = LIMB_ROOTS.iter().position(|(limb, _)| *limb == stump.limb) else { continue };
            if wounded.severed & stump.limb != 0 {
                state.spray[slot] = SPRAY;
            }
            let spray = &mut state.spray[slot];
            if *spray > 0.0 {
                *spray -= seconds;
                let strength = (*spray / SPRAY).max(0.0);
                let owed = SPRAY_DROPS * strength * seconds;
                let drops = owed.floor() as usize + usize::from(pool.roll(0.0, 1.0) < owed.fract());
                effects::drip(pool, at(stump), drops, 0.6 + 2.4 * strength, posed.ground);
                if *spray <= 0.0 {
                    let pooled = at(stump);
                    landed.push(Landed { at: [pooled[0], posed.ground, pooled[2]], size: 0.3 });
                }
            } else if dripping && bleeding & stump.limb != 0 {
                effects::drip(pool, at(stump), STUMP_DROPS, 0.6, posed.ground);
            }
        }
        if bleeding == 0 {
            state.spot = 0.0;
            state.crawled = None;
            return;
        }
        state.spot -= seconds;
        if state.spot <= 0.0 {
            state.spot = SPOT;
            let (dx, dz) = (pool.roll(-0.3, 0.3), pool.roll(-0.3, 0.3));
            let spot = [posed.position[0] + f64::from(dx), posed.ground, posed.position[2] + f64::from(dz)];
            landed.push(Landed { at: spot, size: pool.roll(0.06, 0.14) });
        }
        // With no legs they crawl, and drag the blood behind them.
        if wounded.limbs & LIMB_LEGS == LIMB_LEGS && !wounded.dead {
            let here = [posed.position[0], posed.ground, posed.position[2]];
            if state.crawled.is_none_or(|was| (here[0] - was[0]).hypot(here[2] - was[2]) >= SMEAR_STEP) {
                landed.push(Landed { at: here, size: SMEAR_SIZE * pool.roll(0.8, 1.2) });
                state.crawled = Some(here);
            }
        } else {
            state.crawled = None;
        }
    }

    /// Forgets those not seen since the last sweep.
    pub fn sweep(&mut self) {
        self.soldiers.retain(|_, state| std::mem::take(&mut state.seen));
    }

    /// Lets everyone go, for a new session.
    pub fn forget(&mut self) {
        self.soldiers.clear();
    }
}

/// The turn in a joint's matrix, its scale taken out.
fn turn_of(m: &Affine) -> [f32; 4] {
    let column = |c: usize| {
        let v = [m[c], m[4 + c], m[8 + c]];
        let length = v.iter().map(|k| k * k).sum::<f32>().sqrt().max(1e-6);
        v.map(|k| k / length)
    };
    from_axes(column(0), column(1), column(2))
}

/// `q` made unit again, after many small turns.
fn normalised(q: [f32; 4]) -> [f32; 4] {
    let length = q.iter().map(|k| k * k).sum::<f32>().sqrt();
    if length > 0.0 { q.map(|k| k / length) } else { [0.0, 0.0, 0.0, 1.0] }
}

/// A turn laid down: whichever of its axes is nearest the up is stood up, so the piece lies on
/// a side, with no tilt left over.
fn flat(q: [f32; 4]) -> [f32; 4] {
    let axes = [rotate(q, [1.0, 0.0, 0.0]), rotate(q, [0.0, 1.0, 0.0]), rotate(q, [0.0, 0.0, 1.0])];
    let up = (0..3).max_by(|&a, &b| axes[a][1].abs().total_cmp(&axes[b][1].abs())).unwrap_or(1);
    let sign = axes[up][1].signum();
    // Turn the chosen axis onto the up the short way.
    let from = axes[up].map(|c| c * sign);
    let cross = [-from[2], 0.0, from[0]];
    let dot = from[1].clamp(-1.0, 1.0);
    let length = cross.iter().map(|c| c * c).sum::<f32>().sqrt();
    if length < 1e-5 {
        return q;
    }
    let angle = dot.acos();
    let (sin, cos) = (angle * 0.5).sin_cos();
    normalised(times([cross[0] / length * sin, 0.0, cross[2] / length * sin, cos], q))
}

/// How far a body killed by a blow of `power` m/s is thrown, metres, and how far along that it is
/// `seconds` after: quickly at first, coming to rest.
pub fn thrown_by(power: f32, seconds: f32) -> f32 {
    let reach = (power * THROW_REACH).min(THROW_MOST);
    let share = (seconds / THROW_SECONDS).clamp(0.0, 1.0);
    reach * (1.0 - (1.0 - share) * (1.0 - share))
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::protocol::PART_TORSO;

    #[test]
    fn the_soldiers_joints_go_to_their_limbs_and_the_rest_to_the_torso() {
        assert_eq!(PIECES[piece_of("hand_L")], "forearm_L");
        assert_eq!(PIECES[piece_of("fingers_R")], "forearm_R");
        assert_eq!(PIECES[piece_of("grip")], "forearm_R");
        assert_eq!(PIECES[piece_of("muzzle_ak5")], "forearm_R");
        assert_eq!(PIECES[piece_of("neck")], "head");
        assert_eq!(PIECES[piece_of("foot_R")], "shin_R");
        assert_eq!(PIECES[piece_of("upper_arm_L")], "upper_arm_L");
        assert_eq!(PIECES[piece_of("clavicle_L")], "torso");
        assert_eq!(PIECES[piece_of("chest")], "torso");
    }

    #[test]
    fn a_headshot_takes_the_head_overkill_everything_and_a_lost_arm_its_forearm() {
        assert_eq!(death_lost(DEATH_HEAD), 1 << HEAD);
        assert_eq!(death_lost(DEATH_OVERKILL), ALL);
        assert_eq!(death_lost(shared::protocol::DEATH_BLAST), 0);
        assert_eq!(death_lost(shared::protocol::DEATH_BODY), 0);
        assert_eq!(limbs_lost(LIMB_ARM_R), 1 << 5);
        assert_eq!(limbs_lost(LIMB_LEG_L | LIMB_ARM_L), 1 << 3 | 1 << 7);
        assert_eq!(severed(limbs_lost(LIMB_LEG_L | LIMB_ARM_R) | 1 << HEAD), LIMB_LEG_L | LIMB_ARM_R);
        assert_eq!(severed(1 << 2), 0, "an upper arm thrown is not a limb cut off");
    }

    #[test]
    fn a_lost_arm_is_squashed_to_a_stub_below_the_shoulder_what_hung_below_folds_into_its_end_and_its_bone_shows_there() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../client/public/models/player.glb");
        let rig = vkengine::models::Model::read(&std::fs::read(path).unwrap()).unwrap().rig().unwrap();
        let folding = folding(&rig);
        let joint = |name: &str| rig.joint(name).unwrap();
        // Stood as bound, the pose's matrices start at 1, an end resting at nothing.
        let mut palette = vec![vkengine::rig::IDENTITY; rig.joints.len() + 1];
        for name in ["stump_upper_arm_L", "stump_forearm_L", "stump_chest"] {
            palette[1 + joint(name)] = [0.0; 12];
        }
        fold(&mut palette, 1, &folding, limbs_lost(LIMB_ARM_L));
        let bound = |name: &str| bound_at(&rig.joints[joint(name)].inverse_bind);
        let (shoulder, elbow, end) = (bound("upper_arm_L"), bound("forearm_L"), bound("stump_upper_arm_L"));
        let near = |p: [f32; 3], q: [f32; 3]| (0..3).all(|k| (p[k] - q[k]).abs() < 1e-4);
        let kept = (end[0] - shoulder[0]) / (elbow[0] - shoulder[0]);
        assert!(kept > 0.2 && kept < 0.5, "the arm is cut just below the shoulder: {kept}");
        for name in ["forearm_L", "hand_L", "fingers_L", "stump_forearm_L"] {
            let m = palette[1 + joint(name)];
            assert!(near(apply(&m, [0.3, 1.0, -0.2]), end), "{name} folds into the stub's end");
        }
        let upper = palette[1 + joint("upper_arm_L")];
        assert!(near(apply(&upper, elbow), end) && near(apply(&upper, shoulder), shoulder), "the upper arm is squashed to the stub, from the shoulder");
        assert_eq!(palette[1 + joint("stump_upper_arm_L")], vkengine::rig::IDENTITY, "the stump's end rides the upper arm as it was");
        assert_eq!(palette[1 + joint("stump_chest")], [0.0; 12], "the neck's end stays hidden with the head on");
        assert_eq!(palette[0], vkengine::rig::IDENTITY, "another figure's pose is not touched");
    }

    #[test]
    fn a_thrown_piece_flies_lands_on_the_ground_lies_then_shrinks_away_and_bleeds_on_the_way() {
        let mut gibs = Gibs::default();
        let mut pool = Pool::default();
        gibs.thrown.push(Thrown { shape: ShapeId::default(), position: [0.0, 11.0, 0.0], velocity: [2.0, 3.0, 0.0], turn: [0.0, 0.0, 0.0, 1.0], spin: [5.0, 0.0, 3.0], ground: 10.0, lying: None, drip: 0.0, scale: 1.0, outfit: None });
        let mut landed = Vec::new();
        for _ in 0..180 {
            landed.extend(gibs.advance(1.0 / 90.0, &mut pool, |_| Some(9.5)));
        }
        let piece = &gibs.thrown[0];
        assert!(piece.lying.is_some() && (piece.position[1] - 9.62).abs() < 1e-6, "on the lower ground it came down on: {:?}", piece.position);
        assert!(piece.position[0] > 1.5, "it went the way it was thrown: {:?}", piece.position);
        assert_eq!(landed.len(), 1);
        assert!(pool.written().count() > 10, "it bled as it flew");
        let up = rotate(piece.turn, [0.0, 1.0, 0.0]).map(f32::abs);
        let side = [rotate(piece.turn, [1.0, 0.0, 0.0])[1].abs(), up[1], rotate(piece.turn, [0.0, 0.0, 1.0])[1].abs()];
        assert!(side.iter().any(|&c| c > 0.999), "lying flat on a side: {side:?}");
        for _ in 0..(90.0 * (LIE + SHRINK + 0.1)) as usize {
            gibs.advance(1.0 / 90.0, &mut pool, |_| Some(9.5));
        }
        assert!(gibs.thrown.is_empty(), "gone after lying");
    }

    #[test]
    fn a_soldier_seen_shot_through_the_head_loses_it_once_and_is_thrown_the_way_the_blow_went_and_stands_whole_again_and_a_limb_lost_undrawn_is_thrown_when_drawn() {
        let mut fates = Fates::default();
        let kill = |style| Kill { tag: shared::protocol::S_KILL, killer: 1, victim: 7, weapon: 0, killer_kills: 1, victim_deaths: 1, style, yaw: 0, power: 40 };
        assert_eq!(fates.soldier(7, false, 0, 0.1).lost, 0);
        fates.killed(&kill(DEATH_HEAD));
        let fell = fates.soldier(7, true, 0, 0.1);
        assert_eq!((fell.lost, fell.thrown, fell.power), (1 << HEAD, 1 << HEAD, 8.0));
        let lying = (0..90).map(|_| fates.soldier(7, true, 0, 1.0 / 90.0)).last().unwrap();
        assert_eq!((lying.lost, lying.thrown), (1 << HEAD, 0), "thrown once");
        assert!(lying.offset[2] < -1.0, "a yaw of 0 throws towards -z: {:?}", lying.offset);
        // An arm shot off while lying is thrown then.
        assert_eq!(fates.soldier(7, true, LIMB_ARM_L, 0.1).thrown, limbs_lost(LIMB_ARM_L));
        let stood = fates.soldier(7, false, 0, 0.1);
        assert_eq!((stood.lost, stood.offset), (0, [0.0; 3]));
        // An arm lost in a frame they are not drawn in is thrown in the next one they are.
        let unseen = fates.soldier(7, false, LIMB_ARM_R, 0.1);
        fates.spare(7, unseen.thrown);
        assert_eq!(fates.soldier(7, false, LIMB_ARM_R, 0.1).thrown, limbs_lost(LIMB_ARM_R));
        assert_eq!(fates.soldier(7, false, LIMB_ARM_R, 0.1).thrown, 0);
        fates.soldier(7, false, 0, 0.1);
        // Someone first seen already dead without a head lies so, and nothing is thrown.
        fates.killed(&Kill { victim: 8, ..kill(DEATH_HEAD) });
        let found = fates.soldier(8, true, 0, 0.1);
        assert_eq!((found.lost, found.thrown, found.offset), (1 << HEAD, 0, [0.0; 3]));
        fates.sweep();
        fates.sweep();
        assert!(fates.fates.is_empty(), "those not seen are let go");
    }

    #[test]
    fn the_soldiers_outfit_cuts_into_a_head_on_top_a_torso_and_every_limb_each_about_its_own_middle() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../client/public/models/player.glb");
        let bytes = std::fs::read(path).unwrap();
        let model = vkengine::models::Model::read(&bytes).unwrap();
        let rig = model.rig().unwrap();
        let figure = model.figure(|name| name == "body_soldier_man").unwrap();
        let pieces = cut(&figure, &rig);
        assert!(pieces.iter().all(Option::is_some), "every piece has triangles");
        let centre = |name: &str| pieces[PIECES.iter().position(|piece| *piece == name).unwrap()].as_ref().unwrap().2;
        assert!(centre("head")[1] > 1.5 && centre("head")[1] > centre("torso")[1], "{:?}", centre("head"));
        assert!(centre("shin_L")[1] < centre("thigh_L")[1] && centre("thigh_L")[1] < centre("torso")[1]);
        assert!(centre("upper_arm_L")[0] * centre("upper_arm_R")[0] < 0.0, "the arms on either side");
        let triangles: usize = pieces.iter().flatten().map(|(mesh, ..)| mesh.indices.len()).sum();
        assert_eq!(triangles, figure.mesh.indices.len(), "every triangle goes somewhere");
        for (mesh, joint, _) in pieces.iter().flatten() {
            assert!(mesh.radius < 0.7 && *joint < rig.joints.len());
        }
    }

    #[test]
    fn a_cut_stump_sprays_then_drips_and_spots_the_ground_while_it_bleeds_and_a_legless_crawler_smears_it() {
        let mut bleeds = Bleeds::default();
        let mut pool = Pool::default();
        let stumps = [Stump { limb: LIMB_LEG_L, joint: 0, at: [0.1, 0.9, 0.0] }, Stump { limb: LIMB_LEG_R, joint: 0, at: [-0.1, 0.9, 0.0] }];
        let palette = [vkengine::rig::IDENTITY];
        let frame = 1.0 / 90.0;
        let step = |bleeds: &mut Bleeds, pool: &mut Pool, x: f64, limbs: u8, severed: u8| {
            let posed = Posed { position: [x, 10.0, 0.0], orientation: [0.0, 0.0, 0.0, 1.0], palette: &palette, ground: 9.0, outfit: None };
            let mut landed = Vec::new();
            bleeds.soldier(&Wounded { id: 3, limbs, severed, dead: false, posed: &posed }, &stumps, frame, pool, &mut landed);
            landed
        };
        // The left leg comes off and goes on bleeding: the stump sprays hard, then only drips.
        let leg = LIMB_LEG_L | LIMB_LEG_L << LIMB_BLEED_SHIFT;
        let mut landed = step(&mut bleeds, &mut pool, 0.0, leg, LIMB_LEG_L);
        let sprayed = pool.written().count();
        assert!(sprayed > 0, "it sprays at once");
        for _ in 0..(SPRAY * 90.0) as usize {
            landed.extend(step(&mut bleeds, &mut pool, 0.0, leg, 0));
        }
        assert!(landed.iter().any(|stain| stain.size == 0.3 && (stain.at[0] - 0.1).abs() < 1e-6), "a pool under the stump once the spray is done");
        assert!(landed.iter().all(|stain| stain.at[1] == 9.0), "stains lie on the ground");
        let spots = landed.len();
        // Standing still on one leg, it leaves a spot every `SPOT` seconds and no smear.
        let mut later = Vec::new();
        for _ in 0..180 {
            later.extend(step(&mut bleeds, &mut pool, 0.0, leg, 0));
        }
        assert_eq!(later.len(), (2.0 / SPOT).round() as usize, "{spots} then {later:?}");
        // With both legs gone it crawls 1.4 m and smears as it goes, a stain each `SMEAR_STEP`.
        let legless = LIMB_LEGS | LIMB_LEGS << LIMB_BLEED_SHIFT;
        let smeared: Vec<_> = (0..140).flat_map(|k| step(&mut bleeds, &mut pool, f64::from(k) * 0.01, legless, 0)).filter(|stain| stain.size >= SMEAR_SIZE * 0.8).collect();
        assert!((4..=5).contains(&smeared.len()), "{smeared:?}");
        // Bandaged, it stops.
        assert!((0..180).all(|_| step(&mut bleeds, &mut pool, 2.0, LIMB_LEGS, 0).is_empty()));
        bleeds.sweep();
        bleeds.sweep();
        assert!(bleeds.soldiers.is_empty(), "those not seen are let go");
    }

    #[test]
    fn each_limbs_stump_ends_below_the_shoulder_or_halfway_down_the_thigh_and_rides_it() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../client/public/models/player.glb");
        let bytes = std::fs::read(path).unwrap();
        let model = vkengine::models::Model::read(&bytes).unwrap();
        let rig = model.rig().unwrap();
        let stumps = stumps(&rig);
        assert_eq!(stumps.iter().map(|stump| stump.limb).collect::<Vec<_>>(), [LIMB_ARM_L, LIMB_ARM_R, LIMB_LEG_L, LIMB_LEG_R]);
        let joints = joint_pieces(&rig);
        for (stump, piece) in stumps.iter().zip([2, 4, 6, 8]) {
            assert_eq!(joints[stump.joint], piece, "{stump:?} rides what stays of the limb");
        }
        let [arm, _, leg, _] = [0, 1, 2, 3].map(|k| stumps[k].at);
        assert!(arm[1] > 1.2 && arm[1] < 1.6 && arm[0].abs() > 0.22 && arm[0].abs() < 0.35, "below the shoulder, the arms out level: {arm:?}");
        assert!(leg[1] > 0.6 && leg[1] < 0.85, "halfway down the thigh: {leg:?}");
        assert!(stumps[0].at[0] * stumps[1].at[0] < 0.0, "the arms on either side");
    }

    #[test]
    fn a_hit_bleeds_from_the_part_it_struck_where_the_pose_has_it_whatever_the_server_said() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../client/public/models/player.glb");
        let bytes = std::fs::read(path).unwrap();
        let rig = vkengine::models::Model::read(&bytes).unwrap().rig().unwrap();
        let bones = bones(&rig);
        // Stood as bound, ten metres along x.
        let palette = vec![[1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0]; rig.joints.len()];
        let posed = Posed { position: [10.0, 0.0, 0.0], orientation: [0.0, 0.0, 0.0, 1.0], palette: &palette, ground: 0.0, outfit: None };
        let head = wound(&bones, &posed, PART_HEAD, None).unwrap();
        assert!(head[1] > 1.5 && (head[0] - 10.0).abs() < 0.1, "a head with nothing to go by bleeds from its middle: {head:?}");
        // Told the head was struck a metre in front of where it is, as a body drawn behind the
        // server's would be: it bleeds from the face, not the air.
        let face = wound(&bones, &posed, PART_HEAD, Some([head[0], head[1], head[2] - 1.0])).unwrap();
        let apart = (0..3).map(|k| (face[k] - head[k]).powi(2)).sum::<f64>().sqrt();
        assert!(face[2] < head[2] && apart < 0.25, "the face, {apart} m from the head's middle: {face:?} against {head:?}");
        // The left leg struck a metre in front of the right knee is still the left leg.
        let [left_leg, right_leg] = [LIMB_LEG_L, LIMB_LEG_R].map(|limb| stumps(&rig).into_iter().find(|stump| stump.limb == limb).unwrap().at);
        let knee = wound(&bones, &posed, LIMB_LEG_L, Some([10.0 + f64::from(right_leg[0]), 0.5, -1.0])).unwrap();
        assert!((knee[0] - 10.0) * f64::from(left_leg[0]) > 0.0 && knee[1] < 1.0 && knee[2] < 0.0, "on the front of the left leg: {knee:?}");
        // A torso hit three metres off to the side lands on the body: at most the shoulder's
        // flesh out from the middle, the dummy's shoulders 0.24 m out.
        let chest = wound(&bones, &posed, PART_TORSO, Some([13.0, 1.3, 0.0])).unwrap();
        assert!(chest[0] - 10.0 <= 0.24 + FLESH + 1e-3 && chest[1] > 0.8, "on the torso: {chest:?}");
    }

    #[test]
    fn a_body_is_thrown_further_by_a_harder_blow_and_comes_to_rest() {
        assert!(thrown_by(4.0, 1.0) < thrown_by(8.0, 1.0));
        assert_eq!(thrown_by(100.0, 5.0), THROW_MOST);
        assert!(thrown_by(8.0, 0.1) > thrown_by(8.0, 1.0) * 0.3, "quick at first");
        assert_eq!(thrown_by(8.0, THROW_SECONDS), thrown_by(8.0, 3.0));
    }
}
