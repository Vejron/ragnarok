//! Bodies that are knocked down or fall as they die (the browser's `sim/ragdoll.ts` and the ragdoll
//! half of its `render/character.ts`, [KNOCKDOWN.md](../../../docs/KNOCKDOWN.md)). A soldier knocked
//! down, or seen to die, is handed to a ragdoll in the sim's own small world of jointed capsules
//! (`sim::Ragdolls`, `crates/sim/src/ragdoll.rs`), made from the pose they were in. One knocked down
//! is thrown as the server throws them and pulled along to where it has them, and once they are up
//! again the ragdoll lets go and they get up off their back or their belly, easing out of how it
//! left them. A dead one is thrown by the killing blow: a round knocks the body back, a headshot
//! snaps the head back harder, and a blast or a car has thrown it already, as it was moving. Every
//! joint of the rig rides one of the ragdoll's eleven parts, rigidly, as it did when the ragdoll was
//! made, so what the hands hold goes with them. Once a dead body has lain still a while it is frozen
//! as it lies, costing nothing, until the soldier is up again. Someone first seen dead lies in the
//! crawl pose, as before.

use shared::protocol::{DEATH_BLAST, DEATH_HEAD, DEATH_OVERKILL, DEATH_ROADKILL, LIMB_ALL};
use sim::{Physics, RAGDOLL_PARTS, RAGDOLL_POSE_FLOATS, RAGDOLL_SEGMENT_FLOATS, Ragdolls};
use std::collections::HashMap;
use vkengine::rig::{Affine, Local, Rig, apply, mul};

/// The most ragdolls moving at once: a knockdown past it just lies down, and a death past it
/// freezes the body dead longest, as it lies.
const CAP: usize = 8;
/// How long getting up eases out of the pose the ragdoll left, seconds (`GETUP_BLEND` in the browser).
const GETUP_BLEND: f32 = 0.3;
/// How fast a thrown body turns head over heels, rad/s for each m/s it was thrown at.
const SPIN_PER_SPEED: f32 = 0.45;
/// The head's part (`PARTS` in the sim's ragdoll).
const HEAD: usize = 2;
/// How far the soldier's head's part runs along the head's joint, metres: the rig has no bone past it.
const HEAD_LENGTH: f32 = 0.15;

/// Each part of a ragdoll, in the sim's order, as the joints its segment runs between: the head's
/// second end is `HEAD_LENGTH` along its own joint. A forearm runs on to the knuckles (`palm_*`), so
/// the hand it carries lies inside it and not in the ground (`RAGDOLL_SEGMENTS` in the browser).
const SEGMENTS: [(&str, Option<&str>); RAGDOLL_PARTS] = [
    ("thigh_L", Some("thigh_R")),
    ("spine", Some("neck")),
    ("head", None),
    ("upper_arm_L", Some("forearm_L")),
    ("forearm_L", Some("palm_L")),
    ("upper_arm_R", Some("forearm_R")),
    ("forearm_R", Some("palm_R")),
    ("thigh_L", Some("shin_L")),
    ("shin_L", Some("foot_L")),
    ("thigh_R", Some("shin_R")),
    ("shin_R", Some("foot_R")),
];

/// The joints a part drives; every other joint rides the part of the nearest of these above it.
const DRIVEN: [(&str, usize); 13] = [
    ("hips", 0),
    ("spine", 1),
    ("chest", 1),
    ("neck", 1),
    ("head", 2),
    ("upper_arm_L", 3),
    ("forearm_L", 4),
    ("upper_arm_R", 5),
    ("forearm_R", 6),
    ("thigh_L", 7),
    ("shin_L", 8),
    ("thigh_R", 9),
    ("shin_R", 10),
];

/// The inverse of `m`, which turns, scales and moves.
pub fn inverse(m: &Affine) -> Affine {
    let [a, b, c, x, d, e, f, y, g, h, i, z] = *m;
    let det = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g);
    if det.abs() < 1e-12 {
        return [0.0; 12];
    }
    let r = [[e * i - f * h, c * h - b * i, b * f - c * e], [f * g - d * i, a * i - c * g, c * d - a * f], [d * h - e * g, b * g - a * h, a * e - b * d]].map(|row| row.map(|v| v / det));
    let t = r.map(|row| -(row[0] * x + row[1] * y + row[2] * z));
    [r[0][0], r[0][1], r[0][2], t[0], r[1][0], r[1][1], r[1][2], t[1], r[2][0], r[2][1], r[2][2], t[2]]
}

/// How the rig is carried by a ragdoll: each part's two ends, as joints, and the part each joint rides.
#[derive(Clone, Debug)]
pub struct Carriage {
    ends: [(usize, Option<usize>); RAGDOLL_PARTS],
    rides: Vec<usize>,
    /// Each joint's place in the model as it was bound: its inverse bind matrix inverted.
    binds: Vec<Affine>,
    /// The joints that say how a body lies: the chest, which way it faces, and the hips and head,
    /// which way it lies along the ground.
    chest: usize,
    hips: usize,
    head: usize,
    /// How far the head's part runs along the head's joint, metres.
    head_length: f32,
}

impl Carriage {
    /// How `rig` is carried, if it has every joint a part's segment needs.
    pub fn of(rig: &Rig) -> Option<Self> {
        let mut ends = [(0, None); RAGDOLL_PARTS];
        for (part, (from, to)) in SEGMENTS.iter().enumerate() {
            ends[part] = (rig.joint(from)?, match to {
                Some(to) => Some(rig.joint(to)?),
                None => None,
            });
        }
        let mut rides = Vec::with_capacity(rig.joints.len());
        for joint in &rig.joints {
            let part = DRIVEN.iter().find(|(name, _)| *name == joint.name).map(|(_, part)| *part).or_else(|| joint.parent.map(|parent| rides[parent])).unwrap_or(0);
            rides.push(part);
        }
        let binds = rig.joints.iter().map(|joint| inverse(&joint.inverse_bind)).collect();
        Some(Self { ends, rides, binds, chest: rig.joint("chest")?, hips: rig.joint("hips")?, head: rig.joint("head")?, head_length: HEAD_LENGTH })
    }

    /// The same, with the head's part running `length` metres along the head's joint: for a head
    /// that is not the soldier's (the ape's, APE.md).
    pub fn with_head_length(self, length: f32) -> Self {
        Self { head_length: length, ..self }
    }
}

/// A figure as the frame poses it: where its model's origin is and how it is turned, and its
/// palette (`Rig::skin`), which a ragdoll replaces.
pub struct Figure<'a> {
    pub position: [f64; 3],
    pub orientation: [f32; 4],
    pub palette: &'a mut [Affine],
}

/// How a soldier died, for their ragdoll's throw: the `DEATH_*` style, the way the blow went
/// (0 faces -z) and how hard, m/s, and how they were moving, m/s.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Death {
    pub style: u8,
    pub yaw: f32,
    pub power: f32,
    pub velocity: [f32; 3],
}

impl Death {
    /// The killing blow's throw: the whole body's velocity and the head's on top, m/s
    /// (`Gore.die` in the browser).
    fn throw(&self) -> ([f32; 3], [f32; 3]) {
        let way = crate::gibs::along(self.yaw);
        let power = self.power;
        let [vx, vy, vz] = self.velocity;
        match self.style {
            DEATH_HEAD => ([vx + way[0] * power * 0.5, vy + 0.6, vz + way[2] * power * 0.5], [way[0] * power * 1.2, 0.8, way[2] * power * 1.2]),
            // A blast or a car threw the body already: it goes on as it was moving.
            DEATH_BLAST | DEATH_ROADKILL | DEATH_OVERKILL => (self.velocity, [0.0; 3]),
            _ => ([vx + way[0] * power * 0.7, vy + 0.8 + power * 0.1, vz + way[2] * power * 0.7], [0.0; 3]),
        }
    }
}

/// What is seen of a soldier this frame, as far as their ragdoll goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fallen {
    pub id: u32,
    pub dead: bool,
    /// Knocked down (`STANCE_DOWN`).
    pub down: bool,
    /// The limbs they have lost (`LIMB_*`): no part for them, and one lost in flight comes off.
    pub lost: u8,
    /// Where the server has them, the middle of their body: a knocked-down ragdoll is pulled there.
    pub at: [f64; 3],
    /// How the server throws them, m/s (`Motion`'s knock and rise): a knockdown sets off at it.
    pub thrown: [f32; 3],
}

/// A body handed to a ragdoll.
struct Doll {
    /// What carries each joint: the part it rides, and from that part's place to the joint's
    /// skinning matrix in the world, as they were when the ragdoll was made.
    offsets: Vec<(usize, Affine)>,
    /// The limbs it has lost (`LIMB_*`).
    lost: u8,
    /// Dead, and tethered to nothing; otherwise knocked down, and pulled to where the server has them.
    dead: bool,
    /// The frame it died on: the one dead longest is frozen first.
    since: u64,
    /// Which way the chest faced, in the chest's own frame: whether it lies on its back or its belly.
    front: [f32; 3],
    /// Lying still, its last pose: where its model's origin is and its palette from there. None
    /// while the ragdoll moves it.
    frozen: Option<([f64; 3], Vec<Affine>)>,
    /// Whether it was in sight this frame.
    seen: bool,
}

/// Someone getting up after their ragdoll let go of them.
struct Rise {
    /// Each joint's skinning matrix as the ragdoll left it, from `origin`, unturned.
    from: Vec<Affine>,
    origin: [f64; 3],
    /// Seconds since it let go.
    time: f32,
    /// Off their back (or their belly), facing this way, radians about +y (0 faces -z); taken once
    /// by `rises`.
    getup: Option<(bool, f32)>,
}

/// Every body knocked down or falling as it dies.
pub struct Dolls {
    world: Ragdolls,
    dolls: HashMap<u32, Doll>,
    rises: HashMap<u32, Rise>,
    /// Whether each soldier in sight was standing at the last frame, and whether they were in sight
    /// this frame: only one seen to drop falls.
    standing: HashMap<u32, (bool, bool)>,
    frame: u64,
    pose: Vec<f32>,
}

impl Default for Dolls {
    fn default() -> Self {
        Self { world: Ragdolls::new(), dolls: HashMap::new(), rises: HashMap::new(), standing: HashMap::new(), frame: 0, pose: vec![0.0; RAGDOLL_PARTS * RAGDOLL_POSE_FLOATS] }
    }
}

/// Part `part` of `pose` as a matrix in the world.
fn part_matrix(pose: &[f32], part: usize) -> Affine {
    let o = part * RAGDOLL_POSE_FLOATS;
    Local { translation: [pose[o], pose[o + 1], pose[o + 2]], rotation: [pose[o + 3], pose[o + 4], pose[o + 5], pose[o + 6]], scale: [1.0; 3] }.matrix()
}

/// The matrix that turns by `q` and then moves by `at`.
fn placed(at: [f32; 3], q: [f32; 4]) -> Affine {
    Local { translation: at, rotation: q, scale: [1.0; 3] }.matrix()
}

/// `m` with `by` taken off its move, kept in double precision until the end.
fn moved_back(m: &Affine, by: [f64; 3]) -> Affine {
    let mut out = *m;
    for k in 0..3 {
        out[k * 4 + 3] = (f64::from(m[k * 4 + 3]) - by[k]) as f32;
    }
    out
}

/// A body as ragdoll pose `pose` has it: where its model's origin is (over the pelvis), and each
/// joint's matrix from there into `palette`.
fn carried(pose: &[f32], offsets: &[(usize, Affine)], palette: &mut [Affine]) -> [f64; 3] {
    let origin = [0, 1, 2].map(|k| f64::from(pose[k]));
    let parts: Vec<Affine> = (0..RAGDOLL_PARTS).map(|part| part_matrix(pose, part)).collect();
    for (matrix, (part, offset)) in palette.iter_mut().zip(offsets) {
        *matrix = moved_back(&mul(&parts[*part], offset), origin);
    }
    origin
}

/// Where `along` (a way, not a point) goes under `m`'s turn alone.
fn turned(m: &Affine, along: [f32; 3]) -> [f32; 3] {
    let [a, b, c, _, d, e, f, _, g, h, i, _] = *m;
    [a * along[0] + b * along[1] + c * along[2], d * along[0] + e * along[1] + f * along[2], g * along[0] + h * along[1] + i * along[2]]
}

/// How a body lies that a ragdoll left posed as `palette` (from its origin, unturned): whether on
/// its back, and the way to face to get up, radians about +y (0 faces -z). On its back the clip
/// starts with the head behind; on its belly, ahead (`endRagdoll` in the browser).
fn lying(carriage: &Carriage, palette: &[Affine], front: [f32; 3]) -> (bool, f32) {
    let joint = |at: usize| palette.get(at).zip(carriage.binds.get(at)).map_or([0.0; 3], |(skin, bind)| apply(&mul(skin, bind), [0.0; 3]));
    let back = palette.get(carriage.chest).is_some_and(|chest| turned(chest, front)[1] > 0.0);
    let (head, hips) = (joint(carriage.head), joint(carriage.hips));
    let sign = if back { -1.0 } else { 1.0 };
    let along = [(head[0] - hips[0]) * sign, (head[2] - hips[2]) * sign];
    let yaw = if along[0].hypot(along[1]) > 1e-2 { (-along[0]).atan2(-along[1]) } else { 0.0 };
    (back, yaw)
}

impl Dolls {
    /// How many ragdolls move.
    pub fn moving(&self) -> usize {
        self.dolls.values().filter(|doll| doll.frozen.is_none()).count()
    }

    /// Whether soldier `id`'s ragdoll still moves them.
    pub fn falling(&self, id: u32) -> bool {
        self.dolls.get(&id).is_some_and(|doll| doll.frozen.is_none())
    }

    /// Runs the moving ragdolls on by `seconds` among the scenery of `physics`. Called once a frame,
    /// before the soldiers are drawn.
    pub fn step(&mut self, physics: &Physics, seconds: f32) {
        self.frame += 1;
        for rise in self.rises.values_mut() {
            rise.time += seconds;
        }
        self.rises.retain(|_, rise| rise.time < GETUP_BLEND);
        if self.moving() > 0 {
            self.world.step(physics, seconds);
        }
    }

    /// Whether soldier `id`'s ragdoll let go of them this frame for them to get up: off their back
    /// (or their belly), and the way to face as they do, radians about +y. Told once.
    pub fn rises(&mut self, id: u32) -> Option<(bool, f32)> {
        self.rises.get_mut(&id)?.getup.take()
    }

    /// Soldier `seen` in sight, posed by the frame as `figure`. One knocked down, or seen to drop
    /// this frame (`death` says how), is handed to a ragdoll made from that pose; one a ragdoll has
    /// is posed by it, `figure` then drawn from where it returns, unturned. None if the clips pose
    /// them; just up, their pose is eased out of the one the ragdoll left.
    pub fn soldier(&mut self, physics: &Physics, carriage: &Carriage, seen: Fallen, death: Option<Death>, figure: Figure) -> Option<[f64; 3]> {
        let Fallen { id, dead, down, at, .. } = seen;
        let lost = seen.lost & LIMB_ALL;
        let stood = self.standing.insert(id, (!dead, true)).is_some_and(|(stood, _)| stood);
        if !dead && !down {
            let doll = self.dolls.remove(&id)?;
            let mut origin = None;
            // Up from a knockdown: drawn as the ragdoll leaves them this once, then getting up.
            if !doll.dead && doll.frozen.is_none() && self.world.pose(id, &mut self.pose) {
                let from_origin = carried(&self.pose, &doll.offsets, figure.palette);
                let getup = lying(carriage, figure.palette, doll.front);
                self.rises.insert(id, Rise { from: figure.palette.to_vec(), origin: from_origin, time: 0.0, getup: Some(getup) });
                origin = Some(from_origin);
            }
            self.world.remove(id);
            return origin;
        }
        self.rises.remove(&id);
        if !self.dolls.contains_key(&id) {
            if dead {
                let death = death.filter(|_| stood)?;
                self.spawn(physics, carriage, id, lost, Some(death), seen.thrown, &figure)?;
            } else {
                // A knockdown only while there is room.
                if self.moving() >= CAP {
                    return None;
                }
                self.spawn(physics, carriage, id, lost, None, seen.thrown, &figure)?;
            }
        }
        let doll = self.dolls.get_mut(&id)?;
        doll.seen = true;
        if doll.frozen.is_none() {
            if dead && !doll.dead {
                // Died down: let go, to fall as it will, and the killing blow lands on what was already moving.
                doll.dead = true;
                doll.since = self.frame;
                self.world.clear_target(id);
                if let Some(death) = death {
                    let (velocity, head) = Death { velocity: [0.0; 3], ..death }.throw();
                    if velocity != [0.0; 3] {
                        self.world.push(id, velocity, None);
                    }
                    if head != [0.0; 3] {
                        self.world.push(id, head, Some(HEAD));
                    }
                }
            }
            if !doll.dead {
                self.world.set_target(id, at.map(|c| c as f32));
            }
            let severed = lost & !doll.lost;
            if severed != 0 {
                self.world.sever(id, severed);
                doll.lost |= severed;
            }
            if !self.world.pose(id, &mut self.pose) {
                return None;
            }
            let origin = carried(&self.pose, &doll.offsets, figure.palette);
            if doll.dead && self.world.asleep(id) {
                self.world.remove(id);
                doll.frozen = Some((origin, figure.palette.to_vec()));
            }
            return Some(origin);
        }
        let (origin, palette) = doll.frozen.as_ref()?;
        let count = figure.palette.len().min(palette.len());
        figure.palette[..count].copy_from_slice(&palette[..count]);
        Some(*origin)
    }

    /// Eases soldier `id`, just up from a ragdoll and posed by their clips as `figure`, out of the
    /// pose the ragdoll left: all of it as they are let go, none of it `GETUP_BLEND` later.
    pub fn ease(&self, id: u32, figure: Figure) {
        let Some(rise) = self.rises.get(&id).filter(|rise| rise.getup.is_none()) else { return };
        let k = (rise.time / GETUP_BLEND).clamp(0.0, 1.0);
        let share = k * k * (3.0 - 2.0 * k);
        // From the ragdoll's origin, unturned, to the figure's place and turn.
        let by: [f64; 3] = std::array::from_fn(|k| figure.position[k] - rise.origin[k]);
        let [x, y, z, w] = figure.orientation;
        let unturn = placed([0.0; 3], [-x, -y, -z, w]);
        for (now, was) in figure.palette.iter_mut().zip(&rise.from) {
            let was = mul(&unturn, &moved_back(was, by));
            for (now, was) in now.iter_mut().zip(was) {
                *now = was + (*now - was) * share;
            }
        }
    }

    /// Makes soldier `id`'s ragdoll from the pose `figure` has them in: dead, thrown by `death`, or
    /// knocked down, thrown at `thrown` (m/s) and tethered.
    #[allow(clippy::too_many_arguments)]
    fn spawn(&mut self, physics: &Physics, carriage: &Carriage, id: u32, lost: u8, death: Option<Death>, thrown: [f32; 3], figure: &Figure) -> Option<()> {
        if death.is_some() {
            while self.moving() >= CAP {
                let Some(oldest) = self.dolls.iter().filter(|(_, doll)| doll.dead && doll.frozen.is_none()).min_by_key(|(_, doll)| doll.since).map(|(key, _)| *key) else { break };
                self.freeze(oldest);
            }
        }
        // Each joint's skinning matrix in the world.
        let around = placed([0.0; 3], figure.orientation);
        let skins: Vec<Affine> = figure.palette.iter().map(|matrix| moved_back(&mul(&around, matrix), figure.position.map(|c| -c))).collect();
        // Where a point `along` a joint's own axes is in the world.
        let at = |joint: usize, along: [f32; 3]| -> Option<[f32; 3]> { Some(apply(&mul(skins.get(joint)?, carriage.binds.get(joint)?), along)) };
        let mut segments = [0.0; RAGDOLL_PARTS * RAGDOLL_SEGMENT_FLOATS];
        for (part, (from, to)) in carriage.ends.iter().enumerate() {
            let start = at(*from, [0.0; 3])?;
            let end = match to {
                Some(to) => at(*to, [0.0; 3])?,
                None => at(*from, [0.0, carriage.head_length, 0.0])?,
            };
            segments[part * RAGDOLL_SEGMENT_FLOATS..(part + 1) * RAGDOLL_SEGMENT_FLOATS].copy_from_slice(&[start[0], start[1], start[2], end[0], end[1], end[2]]);
        }
        // The model's right is its -x, and it faces +z.
        let side = shared::quat::rotate(figure.orientation, [-1.0, 0.0, 0.0]);
        let ahead = shared::quat::rotate(figure.orientation, [0.0, 0.0, 1.0]);
        let front = skins.get(carriage.chest).map_or([0.0, 0.0, 1.0], |chest| turned(&inverse(chest), ahead));
        let (velocity, head) = death.map_or((thrown, [0.0; 3]), |death| death.throw());
        // Head over heels the way it was thrown: about the level line across the throw.
        let spin = if velocity[0].hypot(velocity[2]) > 1e-3 { [velocity[2] * SPIN_PER_SPEED, 0.0, -velocity[0] * SPIN_PER_SPEED] } else { [0.0; 3] };
        if !self.world.spawn(physics, id, &segments, side, velocity, spin, lost) {
            return None;
        }
        if head != [0.0; 3] {
            self.world.push(id, head, Some(HEAD));
        }
        // A dead body is tethered to nothing; one knocked down is pulled to where the server has them.
        self.world.clear_target(id);
        if !self.world.pose(id, &mut self.pose) {
            self.world.remove(id);
            return None;
        }
        let offsets = skins.iter().zip(&carriage.rides).map(|(skin, &part)| (part, mul(&inverse(&part_matrix(&self.pose, part)), skin))).collect();
        self.dolls.insert(id, Doll { offsets, lost, dead: death.is_some(), since: self.frame, front, frozen: None, seen: true });
        Some(())
    }

    /// Freezes soldier `id`'s body as its ragdoll has it now.
    fn freeze(&mut self, id: u32) {
        let Some(doll) = self.dolls.get_mut(&id) else { return };
        if self.world.pose(id, &mut self.pose) {
            let mut palette = vec![[0.0; 12]; doll.offsets.len()];
            let origin = carried(&self.pose, &doll.offsets, &mut palette);
            doll.frozen = Some((origin, palette));
        }
        self.world.remove(id);
    }

    /// Forgets those not seen since the last sweep, and their ragdolls.
    pub fn sweep(&mut self) {
        let world = &mut self.world;
        self.dolls.retain(|id, doll| {
            let kept = std::mem::take(&mut doll.seen);
            if !kept {
                world.remove(*id);
            }
            kept
        });
        let standing = &self.standing;
        self.rises.retain(|id, _| standing.get(id).is_some_and(|(_, seen)| *seen));
        self.standing.retain(|_, (_, seen)| std::mem::take(seen));
    }

    /// Lets every body go, for a new session.
    pub fn forget(&mut self) {
        for id in self.dolls.keys() {
            self.world.remove(*id);
        }
        self.dolls.clear();
        self.rises.clear();
        self.standing.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::protocol::DEATH_BODY;
    use shared::world::{WORLD_VERSION, WorldFile};

    fn rig() -> Rig {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../client/public/models/player.glb");
        let bytes = std::fs::read(path).unwrap();
        vkengine::models::Model::read(&bytes).unwrap().rig().unwrap()
    }

    #[test]
    fn a_soldier_seen_to_drop_is_thrown_by_the_blow_falls_to_the_ground_and_lies_frozen_where_it_came_to_rest() {
        let physics = Physics::new(&WorldFile { version: WORLD_VERSION, half_extent: 10_000, ..Default::default() }).unwrap();
        let rig = rig();
        let carriage = Carriage::of(&rig).expect("the soldier's rig has every joint a ragdoll needs");
        let bound = vec![vkengine::rig::IDENTITY; rig.joints.len()];
        let mut dolls = Dolls::default();
        fn figure<'a>(palette: &'a mut [Affine], bound: &[Affine]) -> Figure<'a> {
            palette.copy_from_slice(bound);
            Figure { position: [0.0; 3], orientation: [0.0, 0.0, 0.0, 1.0], palette }
        }
        let mut palette = bound.clone();
        let death = Death { style: DEATH_BODY, yaw: 0.0, power: 6.0, velocity: [0.0; 3] };
        let alive = fallen(1, false, false);
        let dead = fallen(1, true, false);
        assert_eq!(dolls.soldier(&physics, &carriage, alive, None, figure(&mut palette, &bound)), None, "the living are posed by their clips");
        assert_eq!(dolls.soldier(&physics, &carriage, fallen(2, true, false), Some(death), figure(&mut palette, &bound)), None, "one first seen dead is not thrown");
        let mut at = dolls.soldier(&physics, &carriage, dead, Some(death), figure(&mut palette, &bound)).expect("seen to drop, a ragdoll has them");
        let mut frozen_after = None;
        for frame in 0..900 {
            dolls.step(&physics, 1.0 / 90.0);
            at = dolls.soldier(&physics, &carriage, dead, Some(death), figure(&mut palette, &bound)).expect("it stays a ragdoll, then lies frozen");
            if frozen_after.is_none() && dolls.moving() == 0 {
                frozen_after = Some(frame);
            }
            dolls.sweep();
        }
        assert!(frozen_after.is_some(), "it came to rest and was frozen");
        // The blow went towards yaw 0, which faces -z.
        assert!(at[2] < -0.3, "knocked back the way the blow went: {at:?}");
        assert!(at[1] > 0.0 && at[1] < 0.4, "the pelvis lies on the ground: {at:?}");
        assert!(palette.iter().flatten().all(|c| c.is_finite()));
        // Every joint is near the pelvis, lying low: the head and feet are on the ground too.
        // The root is under the feet as bound, and carries nothing; what the hand holds is placed
        // by the hold's clips, which a bound figure has none of.
        let body = |name: &str| name != "root" && !name.starts_with("grip") && !name.starts_with("muzzle_");
        for (joint, matrix) in palette.iter().enumerate().filter(|(joint, _)| body(&rig.joints[*joint].name)) {
            let p = apply(&mul(matrix, &carriage.binds[joint]), [0.0; 3]);
            assert!(p[1] + at[1] as f32 > -0.05 && p[1] + (at[1] as f32) < 0.6 && p[0].hypot(p[2]) < 1.3, "{} lies on the ground: {p:?}", rig.joints[joint].name);
        }
        // Standing again, the clips have them, and a respawn is no getting up.
        assert_eq!(dolls.soldier(&physics, &carriage, alive, None, figure(&mut palette, &bound)), None);
        assert_eq!(dolls.moving(), 0);
        assert_eq!(dolls.rises(1), None);
    }

    /// Soldier `id` standing at the origin, as the ragdolls see them.
    fn fallen(id: u32, dead: bool, down: bool) -> Fallen {
        Fallen { id, dead, down, lost: 0, at: [0.0, STAND_CENTRE_M, 0.0], thrown: [0.0; 3] }
    }

    /// Where the middle of a standing soldier is over their feet, metres.
    const STAND_CENTRE_M: f64 = shared::consts::STAND_CENTRE as f64;

    fn flat() -> Physics {
        Physics::new(&WorldFile { version: WORLD_VERSION, half_extent: 10_000, ..Default::default() }).unwrap()
    }

    #[test]
    fn a_soldier_knocked_down_is_thrown_pulled_to_where_the_server_has_them_and_lets_go_for_them_to_get_up() {
        let physics = flat();
        let rig = rig();
        let carriage = Carriage::of(&rig).unwrap();
        let bound = vec![vkengine::rig::IDENTITY; rig.joints.len()];
        let mut palette = bound.clone();
        let mut dolls = Dolls::default();
        let figure = |palette: &mut Vec<Affine>| -> Vec<Affine> {
            palette.copy_from_slice(&bound);
            palette.clone()
        };
        // Thrown east at 8 m/s; the server has them come to rest 2 m east.
        let mut seen = Fallen { thrown: [8.0, 2.0, 0.0], ..fallen(1, false, true) };
        let mut at = [0.0; 3];
        for frame in 0..270 {
            seen.at[0] = (f64::from(frame) / 45.0).min(2.0);
            dolls.step(&physics, 1.0 / 90.0);
            figure(&mut palette);
            at = dolls.soldier(&physics, &carriage, seen, None, Figure { position: [0.0; 3], orientation: [0.0, 0.0, 0.0, 1.0], palette: &mut palette }).expect("a ragdoll has them while they are down");
            seen.thrown = [0.0; 3];
            dolls.sweep();
        }
        assert_eq!(dolls.moving(), 1, "a knocked-down body is never frozen");
        assert!((at[0] - 2.0).abs() < 0.5 && at[2].abs() < 0.5, "pulled to where the server has them: {at:?}");
        assert!(at[1] < 0.5, "lying on the ground: {at:?}");
        // Up again: drawn as the ragdoll left them this once, told to get up once, then eased out of it.
        figure(&mut palette);
        let up = Fallen { down: false, ..seen };
        let last = dolls.soldier(&physics, &carriage, up, None, Figure { position: [0.0; 3], orientation: [0.0, 0.0, 0.0, 1.0], palette: &mut palette });
        let origin = last.expect("drawn where the ragdoll left them");
        assert!((0..3).map(|k| (origin[k] - at[k]).abs()).sum::<f64>() < 0.2, "{origin:?} {at:?}");
        let left = palette.clone();
        assert!(dolls.rises(1).is_some() && dolls.rises(1).is_none(), "told to get up once");
        assert_eq!(dolls.moving(), 0);
        dolls.sweep();
        dolls.step(&physics, 1.0 / 90.0);
        let clip = figure(&mut palette);
        assert_eq!(dolls.soldier(&physics, &carriage, up, None, Figure { position: origin, orientation: [0.0, 0.0, 0.0, 1.0], palette: &mut palette }), None, "the clips have them again");
        dolls.ease(1, Figure { position: origin, orientation: [0.0, 0.0, 0.0, 1.0], palette: &mut palette });
        let apart = |a: &[Affine], b: &[Affine]| a.iter().zip(b).map(|(a, b)| (a[3] - b[3]).abs() + (a[7] - b[7]).abs() + (a[11] - b[11]).abs()).sum::<f32>();
        assert!(apart(&palette, &left) < apart(&palette, &clip), "at first nearer how the ragdoll left them than the clip");
        for _ in 0..30 {
            dolls.sweep();
            dolls.step(&physics, 1.0 / 90.0);
            dolls.soldier(&physics, &carriage, up, None, Figure { position: origin, orientation: [0.0, 0.0, 0.0, 1.0], palette: &mut figure(&mut palette) });
        }
        figure(&mut palette);
        dolls.ease(1, Figure { position: origin, orientation: [0.0, 0.0, 0.0, 1.0], palette: &mut palette });
        assert_eq!(palette, clip, "eased all the way into the clip");
    }

    #[test]
    fn one_knocked_down_who_dies_down_is_let_go_and_more_than_eight_knocked_down_just_lie_down() {
        let physics = flat();
        let rig = rig();
        let carriage = Carriage::of(&rig).unwrap();
        let bound = vec![vkengine::rig::IDENTITY; rig.joints.len()];
        let mut palette = bound.clone();
        let mut dolls = Dolls::default();
        let mut soldier = |dolls: &mut Dolls, seen: Fallen| {
            palette.copy_from_slice(&bound);
            dolls.soldier(&physics, &carriage, seen, Some(Death { style: shared::protocol::DEATH_BODY, yaw: 0.0, power: 4.0, velocity: [0.0; 3] }), Figure { position: seen.at, orientation: [0.0, 0.0, 0.0, 1.0], palette: &mut palette })
        };
        for id in 1..=CAP as u32 {
            let seen = Fallen { at: [f64::from(id) * 3.0, STAND_CENTRE_M, 0.0], ..fallen(id, false, true) };
            assert!(soldier(&mut dolls, seen).is_some());
        }
        assert_eq!(soldier(&mut dolls, Fallen { at: [40.0, STAND_CENTRE_M, 0.0], ..fallen(20, false, true) }), None, "no room: they lie down as the clips have them");
        // The first dies while down: their ragdoll lets go and is frozen once it lies still.
        let dead = Fallen { at: [3.0, STAND_CENTRE_M, 0.0], ..fallen(1, true, true) };
        assert!(soldier(&mut dolls, dead).is_some());
        for _ in 0..450 {
            dolls.step(&physics, 1.0 / 90.0);
            soldier(&mut dolls, dead);
            dolls.sweep();
        }
        assert!(!dolls.falling(1), "dead and still, frozen as it lies");
        assert!(soldier(&mut dolls, dead).is_some(), "and still drawn as it lies");
    }

    #[test]
    fn a_body_lying_on_its_back_gets_up_off_it_and_one_on_its_belly_off_that_facing_the_way_it_lies() {
        let rig = rig();
        let carriage = Carriage::of(&rig).unwrap();
        // The bound figure stands facing +z; tipped over backwards its front faces up and its head lies to -z.
        let tipped = |angle: f32| -> Vec<Affine> {
            let turn = placed([0.0; 3], [(angle * 0.5).sin(), 0.0, 0.0, (angle * 0.5).cos()]);
            vec![turn; rig.joints.len()]
        };
        let front = [0.0, 0.0, 1.0];
        let (back, yaw) = lying(&carriage, &tipped(-std::f32::consts::FRAC_PI_2), front);
        assert!(back && (yaw.abs() - std::f32::consts::PI).abs() < 0.1, "on its back, facing away from its head: {yaw}");
        let (back, yaw) = lying(&carriage, &tipped(std::f32::consts::FRAC_PI_2), front);
        assert!(!back && (yaw.abs() - std::f32::consts::PI).abs() < 0.1, "on its belly, facing its head: {yaw}");
    }
}
