//! A machine with two forms as it is drawn (`VehicleDef::folds`, VEHICLES.md#folding): the Skua, a
//! jet that folds into a walking robot. Both of its kinds are drawn from one model, whose moving
//! parts each say where they are in the other form (`Rig`, read from the model's file). A `Folder`
//! for each one drawn runs the fold over the kind's `Fold::seconds` whenever its kind changes, walks
//! it (its feet stand on the world's ground and step in turn, its hull rides its legs, its arms swing,
//! and its gun arm comes up to fire), turns its body to its guns, and says where every part is in the
//! hull's frame.
//! Both clients place the model's nodes from that and decide nothing themselves.

use anyhow::{Context, Result};
use rig::glb::Glb;
use shared::consts::*;
use shared::quat::{NO_TURN, about_y, from_axes, rotate, times, undone};
use shared::vehicles::titan::bend;
use shared::vehicles::vehicle_def;

/// How far over the ground a foot's ankle is when it stands: the thickness of the model's foot.
pub const FOOT_PAD: f32 = 0.9;
/// The share of its legs' reach they hang at with nothing under them.
const HANG: f32 = 0.86;
/// The speed over the ground at which its feet take their full stride, m/s: slower, they step shorter
/// and lower, and standing still they are under its hips.
const STRIDE_SPEED: f32 = 6.0;
/// The share of a stride's time a foot is in the air for, and the shortest and longest that is, seconds.
const SWING_SHARE: f32 = 0.5;
const SWING_SECONDS: [f32; 2] = [0.3, 0.85];
/// Running (from `SKUA_WALK_SPEED` up to `SKUA_RUN_SPEED`), the share of a stride's time a foot is in
/// the air for: more than half, so both are off the ground between one footfall and the next. Then how
/// many times higher it lifts its feet, how many times further its arms swing, and how far forward of
/// straight down it holds its forearms, radians.
const RUN_SWING_SHARE: f32 = 0.6;
const RUN_LIFT: f32 = 2.0;
const RUN_ARM_SWING: f32 = 1.6;
const RUN_FOREARM: f32 = 1.2;
/// How far from where it would best stand a foot is left before it steps there, standing still, metres.
const SHUFFLE: f32 = 0.5;
/// The shortest step that is heard coming down, metres.
const HEARD_STEP: f32 = 1.0;
/// How far its toes tip down as a foot leaves the ground and up as it comes back to it, radians.
const TOE_TIP: f32 = 0.4;
/// The share of its legs' reach they are straightened to at the two ends of a stride: the hull is
/// drawn as much lower as that takes, at most `SINK_MOST` metres.
const STRAIGHT: f32 = 0.99;
const SINK_MOST: f32 = 1.5;
/// How far an arm swings from hanging at the two ends of a full stride, radians, how far forward of
/// straight down its forearm hangs, and how much more its elbow bends as it swings forward.
const ARM_SWING: f32 = 0.5;
const FOREARM_HANG: f32 = 0.35;
const ELBOW_SWING: f32 = 0.5;
/// How far its shoulders turn against its hips at the two ends of a full stride, radians.
const TWIST: f32 = 0.08;
/// The arm its cannon is on (the right), how long a shot keeps it raised, and how long it takes to
/// come up and to go down again, seconds.
const GUN_ARM: usize = 1;
const RAISED_SECONDS: f32 = 2.0;
const RAISE_SECONDS: f32 = 0.15;
const LOWER_SECONDS: f32 = 0.5;

/// Where a part is and how it is turned, in the hull's frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub at: [f32; 3],
    pub turn: [f32; 4],
}

/// One of a leg's three bones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bone {
    Thigh,
    Shin,
    Foot,
}

/// One of an arm's two bones: from the shoulder to the elbow, and the forearm with its hand and cannon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limb {
    Upper,
    Fore,
}

/// A part of the model that moves in the fold.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    /// Its node's name in the model's file.
    pub name: String,
    /// As the model is built: the form whose `Fold::pose` is 0.
    pub rest: Placed,
    /// As the other form, for a part that goes from the one to the other. A leg's bones have none:
    /// they are bent to where its foot is.
    pub other: Option<Placed>,
    /// The part of the fold it moves during, 0..1.
    pub window: [f32; 2],
    /// It turns with the body as the other form aims, and tips with its guns.
    pub upper: bool,
    pub pitch: bool,
    /// The leg (0 left, 1 right) it is a bone of.
    pub leg: Option<(usize, Bone)>,
    /// The arm (0 left, 1 right) it is a bone of.
    pub arm: Option<(usize, Limb)>,
}

/// The moving parts of a folding model.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rig {
    pub nodes: Vec<Node>,
}

impl Rig {
    /// The folding parts of a model's file: every node with a `fold_from` among its extras
    /// (`tools/vehicles/build_skua.py` writes them).
    ///
    /// # Errors
    ///
    /// Fails if the bytes are not a `.glb` file, or none of its nodes folds.
    pub fn read(glb: &[u8]) -> Result<Rig> {
        let file = Glb::read(glb)?;
        let nodes = file.json["nodes"].as_array().context("a model with no nodes")?;
        let mut rig = Rig::default();
        for node in nodes {
            let extras = &node["extras"];
            let number = |key: &str| extras[key].as_f64().map(|value| value as f32);
            let Some(from) = number("fold_from") else { continue };
            let name = node["name"].as_str().unwrap_or_default().to_owned();
            let list = |key: &str, default: &[f32]| -> Vec<f32> { node[key].as_array().map_or(default.to_vec(), |values| values.iter().map(|v| v.as_f64().unwrap_or(0.0) as f32).collect()) };
            let (at, turn) = (list("translation", &[0.0; 3]), list("rotation", &NO_TURN));
            let rest = Placed { at: [at[0], at[1], at[2]], turn: [turn[0], turn[1], turn[2], turn[3]] };
            let other = number("fold_tx").map(|x| Placed {
                at: [x, number("fold_ty").unwrap_or(0.0), number("fold_tz").unwrap_or(0.0)],
                turn: [number("fold_qx").unwrap_or(0.0), number("fold_qy").unwrap_or(0.0), number("fold_qz").unwrap_or(0.0), number("fold_qw").unwrap_or(1.0)],
            });
            let side = if name.ends_with("_L") { 0 } else { 1 };
            let leg = [("thigh_", Bone::Thigh), ("shin_", Bone::Shin), ("foot_", Bone::Foot)].into_iter().find(|(prefix, _)| name.starts_with(prefix)).map(|(_, bone)| (side, bone));
            let arm = [("arm_", Limb::Upper), ("pod_", Limb::Fore)].into_iter().find(|(prefix, _)| name.starts_with(prefix)).map(|(_, limb)| (side, limb));
            rig.nodes.push(Node { name, rest, other, window: [from, number("fold_to").unwrap_or(1.0)], upper: number("fold_upper").is_some(), pitch: number("fold_pitch").is_some(), leg, arm });
        }
        anyhow::ensure!(!rig.nodes.is_empty(), "a model none of whose nodes folds");
        Ok(rig)
    }

    /// Where bone `bone` of leg `side` is as the model is built.
    fn joint(&self, side: usize, bone: Bone) -> [f32; 3] {
        self.nodes.iter().find(|node| node.leg == Some((side, bone))).map_or([0.0; 3], |node| node.rest.at)
    }

    /// Where arm `side`'s shoulder is in the other form, before its body turns.
    fn shoulder(&self, side: usize) -> [f32; 3] {
        self.nodes.iter().find(|node| node.arm == Some((side, Limb::Upper))).and_then(|node| node.other).map_or([0.0; 3], |other| other.at)
    }
}

/// What a frame of a folding machine says beside where its parts are.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Told {
    /// How far it is into its other form, 0 (as the model is built) to 1.
    pub amount: f32,
    /// A fold began this frame: its kind changed.
    pub began: bool,
    /// Each foot (left, right) came down this frame, walking.
    pub feet: [bool; 2],
    /// How far above where its hull is it is drawn, metres: it sinks as its feet spread in a stride, so
    /// that its legs reach them, and rises again over the foot it stands on.
    pub lift: f32,
}

/// What a frame is drawn from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen {
    /// Its kind, which is one of the machine's two forms.
    pub kind: u8,
    /// Its hull's middle in the world, metres, and how it is turned.
    pub position: [f64; 3],
    pub rotation: [f32; 4],
    /// How far under its hull's middle the ground is, metres; infinite over none.
    pub drop: f32,
    /// How its guns are turned from the hull, yaw and pitch, radians, + left and + up.
    pub aim: [f32; 2],
    /// The count of rounds its cannon has fired (the `turret` component's), which only needs to change
    /// with each.
    pub shots: u32,
}

/// One of its feet as it walks: a place on the world's ground that it stands on, or is stepping to.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Foot {
    /// Where its ankle is over the ground, x and z in the world, metres.
    at: [f64; 2],
    /// Where the step it is taking began, and how far through it it is (0..1; `None` planted).
    from: [f64; 2],
    step: Option<f32>,
    /// How high it is lifted, metres, and how its toes are tipped, radians, + up.
    lift: f32,
    toe: f32,
    /// How long it has stood since it last came down, seconds.
    planted: f32,
}

/// One folding machine as it is drawn from frame to frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Folder {
    /// The form it is in or folding into (`Fold::pose`), and how far into the other form it is drawn;
    /// `None` until it has been drawn once.
    state: Option<(u8, f32)>,
    /// Its feet (left, right) while it stands on them; `None` in the air and as the other form.
    feet: Option<[Foot; 2]>,
    /// Where it was drawn last, and how fast it goes over the ground, x and z, m/s, eased.
    last: Option<[f64; 3]>,
    velocity: [f32; 2],
    /// How far below its hull it is drawn (`Told::lift`), eased.
    sink: f32,
    /// How far its left foot is ahead of its right, in strides (-1..1), eased: what its arms swing by.
    swing: f32,
    /// How far from a walk to a run it goes on its feet, 0..1, eased.
    run: f32,
    /// The count of rounds it had fired when last drawn, how long its gun arm stays up yet, seconds,
    /// and how far up it is, 0..1.
    shots: Option<u32>,
    armed: f32,
    raise: f32,
}

fn smooth(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from).max(1e-6)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t)
}

/// The turn `t` of the way from `a` to `b`, the short way round.
fn slerp(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    let mut dot: f32 = (0..4).map(|k| a[k] * b[k]).sum();
    let b = if dot < 0.0 { b.map(|c| -c) } else { b };
    dot = dot.abs().min(1.0);
    let angle = dot.acos();
    let (wa, wb) = if angle < 1e-4 { (1.0 - t, t) } else { (((1.0 - t) * angle).sin() / angle.sin(), (t * angle).sin() / angle.sin()) };
    let q: [f32; 4] = std::array::from_fn(|k| a[k] * wa + b[k] * wb);
    let length = q.iter().map(|c| c * c).sum::<f32>().sqrt().max(1e-6);
    q.map(|c| c / length)
}

/// A leg bone's turn: its own +Z, the way it reaches as the model is built, laid along `direction`,
/// with its X kept as near the hull's as it can be.
fn along(direction: [f32; 3]) -> [f32; 4] {
    let unit = |v: [f32; 3]| {
        let length = v.iter().map(|c| c * c).sum::<f32>().sqrt().max(1e-6);
        v.map(|c| c / length)
    };
    let z = unit(direction);
    let x = unit([1.0 - z[0] * z[0], -z[1] * z[0], -z[2] * z[0]]);
    let y = [z[1] * x[2] - z[2] * x[1], z[2] * x[0] - z[0] * x[2], z[0] * x[1] - z[1] * x[0]];
    from_axes(x, y, z)
}

impl Folder {
    /// How far into its other form it is drawn, once it has been.
    pub fn amount(&self) -> Option<f32> {
        self.state.map(|(_, amount)| amount)
    }

    /// How far above where its hull is it was last drawn (`Told::lift`).
    pub fn lift(&self) -> f32 {
        self.sink
    }

    /// A frame `seconds` after the one before: where each of `rig`'s nodes is, in its order, written
    /// to `out`, and what else the frame says. The first frame has it in its kind's form outright; a
    /// kind that then changes folds over its `Fold::seconds`, and back from wherever it had got to.
    pub fn frame(&mut self, rig: &Rig, seen: &Seen, seconds: f32, out: &mut Vec<Placed>) -> Told {
        let fold = vehicle_def(seen.kind).folds;
        let pose = fold.map_or(0, |fold| fold.pose);
        let (was, mut amount) = self.state.unwrap_or((pose, f32::from(pose)));
        let rate = fold.map_or(0.0, |fold| seconds.max(0.0) / fold.seconds.max(1e-3));
        amount = if pose == 0 { (amount - rate).max(0.0) } else { (amount + rate).min(1.0) };
        let began = was != pose;
        self.state = Some((pose, amount));

        // The walk. Each foot stands where it was put down in the world while the hull goes on over it,
        // and steps ahead in its turn to where it will next be wanted.
        let unturn = undone(seen.rotation);
        let dt = seconds.max(0.0);
        let moved = self.last.map_or([0.0; 3], |last| std::array::from_fn(|k| (seen.position[k] - last[k]) as f32));
        self.last = Some(seen.position);
        if dt > 1e-4 {
            let ease = (dt * 8.0).min(1.0);
            self.velocity = std::array::from_fn(|k| self.velocity[k] + (moved[2 * k] / dt - self.velocity[k]) * ease);
        }
        let speed = self.velocity[0].hypot(self.velocity[1]);
        let nose = rotate(seen.rotation, [0.0, 0.0, -1.0]);
        let flat = (nose[0].hypot(nose[2])).max(1e-4);
        let heading = [nose[0] / flat, nose[2] / flat];
        let reach = SKUA_THIGH + SKUA_SHIN;
        let standing = seen.drop.is_finite() && seen.drop + SKUA_HIP[1] - FOOT_PAD < reach;
        let hip = |side: usize| [if side == 0 { -SKUA_HIP[0] } else { SKUA_HIP[0] }, SKUA_HIP[1], SKUA_HIP[2]];
        // The ground under each hip, in the world.
        let hips: [[f64; 2]; 2] = std::array::from_fn(|side| {
            let under = rotate(seen.rotation, hip(side));
            [seen.position[0] + f64::from(under[0]), seen.position[2] + f64::from(under[2])]
        });
        let apart = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) as f32;
        let mut down = [false; 2];
        let pace = ((speed - SKUA_WALK_SPEED) / (SKUA_RUN_SPEED - SKUA_WALK_SPEED)).clamp(0.0, 1.0);
        if standing && amount > 0.5 {
            let feet = self.feet.get_or_insert_with(|| hips.map(|at| Foot { at, from: at, ..Foot::default() }));
            // A stride as long as its speed asks for, the time a foot is in the air for in it, and how far
            // ahead of its hip a foot is put down so that it is as far behind when it is next lifted.
            // Running, the stride is longer and a foot is in the air for more than half of it.
            let stride_seconds = 2.0 * (SKUA_STRIDE + (SKUA_RUN_STRIDE - SKUA_STRIDE) * pace) / speed.max(STRIDE_SPEED);
            let swing = ((SWING_SHARE + (RUN_SWING_SHARE - SWING_SHARE) * pace) * stride_seconds).clamp(SWING_SECONDS[0], SWING_SECONDS[1]);
            let stance = (stride_seconds - swing).max(0.0);
            let way = if speed > 0.2 { self.velocity.map(|v| v / speed) } else { [0.0; 2] };
            let lead = 0.5 * speed * stance;
            let ahead = |side: usize, seconds: f32| -> [f64; 2] { std::array::from_fn(|k| hips[side][k] + f64::from(self.velocity[k] * seconds + way[k] * lead)) };
            for (side, foot) in feet.iter_mut().enumerate() {
                let Some(progress) = foot.step else {
                    foot.planted += dt;
                    // A foot left out of its leg's reach (the hull was put somewhere else) is under it again.
                    if apart(foot.at, hips[side]) > 1.5 * SKUA_STRIDE {
                        foot.at = hips[side];
                    }
                    continue;
                };
                // A step takes as long as a swing does at the speed it goes now, so one begun slowly is
                // finished sooner as it speeds up.
                let progress = progress + dt / swing;
                let to = ahead(side, swing * (1.0 - progress).max(0.0));
                let long = (apart(foot.from, to) / SKUA_STRIDE).clamp(0.25, 1.0);
                if progress >= 1.0 {
                    down[side] = amount >= 1.0 && apart(foot.from, to) > HEARD_STEP;
                    *foot = Foot { at: to, from: to, ..Foot::default() };
                } else {
                    let eased = f64::from(smooth(0.0, 1.0, progress));
                    foot.at = std::array::from_fn(|k| foot.from[k] + (to[k] - foot.from[k]) * eased);
                    foot.lift = SKUA_STEP_LIFT * long * (1.0 + (RUN_LIFT - 1.0) * pace) * (std::f32::consts::PI * progress).sin();
                    foot.toe = -TOE_TIP * long * (std::f32::consts::TAU * progress).sin();
                    foot.step = Some(progress);
                }
            }
            // One foot at a time: the one furthest from where it would best stand, once that is as far as
            // a stance carries it, and the other has stood long enough that they keep in step. It goes
            // sooner if the other would be left too far behind by the time this one is down again, as
            // it would setting off with both feet together.
            if feet.iter().all(|foot| foot.step.is_none()) {
                let off: [f32; 2] = std::array::from_fn(|side| apart(feet[side].at, ahead(side, 0.0)));
                let side = usize::from(off[1] > off[0]);
                let both = if speed > 0.2 { (0.5 * stride_seconds - swing).max(0.0) } else { 0.0 };
                let other = 1 - side;
                let behind = (0..2).map(|k| (hips[other][k] - feet[other].at[k]) as f32 * way[k]).sum::<f32>();
                let due = off[side] > (speed * stance).max(SHUFFLE) || (off[side] > SHUFFLE && behind + speed * swing > lead);
                if due && feet[other].planted >= both {
                    feet[side].from = feet[side].at;
                    feet[side].step = Some(0.0);
                }
            } else if 2.0 * swing > stride_seconds {
                // Running, the foot it stands on leaves the ground before the other is down: half a
                // stride's time after that one did, so they keep in step.
                for side in 0..2 {
                    let other = 1 - side;
                    let leaving = feet[other].step.is_some_and(|progress| progress * swing >= 0.5 * stride_seconds);
                    if feet[side].step.is_none() && leaving && apart(feet[side].at, ahead(side, 0.0)) > SHUFFLE {
                        feet[side].from = feet[side].at;
                        feet[side].step = Some(0.0);
                    }
                }
            }
        } else {
            self.feet = None;
        }

        // The hull sinks until both its legs reach their feet, a little short of straight.
        let stood = seen.drop + SKUA_HIP[1] - FOOT_PAD;
        let wanted = self.feet.map_or(0.0, |feet| {
            let sunk = (0..2).map(|side| {
                let out = apart(feet[side].at, hips[side]);
                ((STRAIGHT * reach).powi(2) - out * out).max(0.0).sqrt() - (stood - feet[side].lift)
            });
            sunk.fold(0.0_f32, f32::min).max(-SINK_MOST)
        });
        // It goes down as fast as its legs need, and comes up again eased.
        self.sink = if wanted < self.sink { wanted } else { self.sink + (wanted - self.sink) * (dt * 20.0).min(1.0) };

        // Its arms swing by how far one foot is ahead of the other, and a shot brings its gun arm up.
        let along_heading = |side: usize, feet: &[Foot; 2]| ((feet[side].at[0] - hips[side][0]) as f32) * heading[0] + ((feet[side].at[1] - hips[side][1]) as f32) * heading[1];
        let astride = self.feet.map_or(0.0, |feet| ((along_heading(0, &feet) - along_heading(1, &feet)) / SKUA_STRIDE).clamp(-1.0, 1.0));
        self.swing += (astride - self.swing) * (dt * 10.0).min(1.0);
        let pace = if self.feet.is_some() { pace } else { 0.0 };
        self.run += (pace - self.run) * (dt * 6.0).min(1.0);
        if self.shots.is_some_and(|shots| shots != seen.shots) {
            self.armed = RAISED_SECONDS;
        }
        self.shots = Some(seen.shots);
        self.raise = if self.armed > 0.0 { (self.raise + dt / RAISE_SECONDS).min(1.0) } else { (self.raise - dt / LOWER_SECONDS).max(0.0) };
        self.armed = (self.armed - dt).max(0.0);

        // Each leg's joints in the other form: the hip, and the knee and ankle bent to where its foot is.
        let down_way = rotate(unturn, [0.0, -1.0, 0.0]);
        let toes: [f32; 2] = std::array::from_fn(|side| self.feet.map_or(0.0, |feet| feet[side].toe));
        let legs: [[[f32; 3]; 3]; 2] = std::array::from_fn(|side| {
            let hip = hip(side);
            let ankle = if standing {
                // Where its foot stands on the world's ground, or under the hip before it walks.
                let (at, lift) = self.feet.map_or((hips[side], 0.0), |feet| (feet[side].at, feet[side].lift));
                rotate(unturn, [(at[0] - seen.position[0]) as f32, -seen.drop - self.sink + FOOT_PAD + lift, (at[1] - seen.position[2]) as f32])
            } else {
                std::array::from_fn(|k| hip[k] + down_way[k] * reach * HANG)
            };
            let (knee, ankle) = bend(hip, ankle, SKUA_THIGH, SKUA_SHIN, [0.0, 0.0, -1.0]);
            [hip, knee, ankle]
        });
        let about_x = |angle: f32| [(angle * 0.5).sin(), 0.0, 0.0, (angle * 0.5).cos()];

        let [yaw, pitch] = seen.aim.map(|angle| angle * amount);
        let yaw = yaw + TWIST * self.swing * amount;
        let hung = smooth(0.85, 1.0, amount);
        out.clear();
        out.extend(rig.nodes.iter().map(|node| {
            let t = smooth(node.window[0], node.window[1], amount);
            if let Some((side, bone)) = node.leg {
                let [hip, knee, ankle] = legs[side];
                // Jointed all the way: each bone is turned part of the way to where it is bent to, and
                // hangs from the end of the one before.
                let thigh = slerp(NO_TURN, along(std::array::from_fn(|k| knee[k] - hip[k])), t);
                let shin = slerp(NO_TURN, along(std::array::from_fn(|k| ankle[k] - knee[k])), t);
                let root = mix(rig.joint(side, Bone::Thigh), hip, t);
                let reached = |from: [f32; 3], turn: [f32; 4], length: f32| -> [f32; 3] {
                    let way = rotate(turn, [0.0, 0.0, 1.0]);
                    std::array::from_fn(|k| from[k] + way[k] * length)
                };
                let joint = reached(root, thigh, SKUA_THIGH);
                return match bone {
                    Bone::Thigh => Placed { at: root, turn: thigh },
                    Bone::Shin => Placed { at: joint, turn: shin },
                    // The foot's sole faces the world's ground, but for its toes' tip as it steps.
                    Bone::Foot => Placed { at: reached(joint, shin, SKUA_SHIN), turn: slerp(NO_TURN, times(about_x(toes[side]), along(down_way)), t) },
                };
            }
            let Some(other) = node.other else { return node.rest };
            let mut placed = Placed { at: mix(node.rest.at, other.at, t), turn: slerp(node.rest.turn, other.turn, t) };
            if let Some((side, limb)) = node.arm {
                // An arm hangs from its shoulder and swings against the leg under it; the gun arm's
                // forearm comes up level and tips to where its cannon aims.
                let raised = if side == GUN_ARM { self.raise } else { 0.0 };
                let hang = hung * (1.0 - raised);
                // Running, it pumps them further, its forearms held up.
                let swing = ARM_SWING * (1.0 + (RUN_ARM_SWING - 1.0) * self.run) * self.swing * if side == GUN_ARM { 1.0 } else { -1.0 };
                let held = FOREARM_HANG + (RUN_FOREARM - FOREARM_HANG) * self.run;
                let swung = about_x(swing * hang);
                match limb {
                    Limb::Upper => placed.turn = times(swung, placed.turn),
                    Limb::Fore => {
                        let shoulder = rig.shoulder(side);
                        let arm: [f32; 3] = std::array::from_fn(|k| other.at[k] - shoulder[k]);
                        let now = rotate(swung, arm);
                        placed.at = std::array::from_fn(|k| placed.at[k] + now[k] - arm[k]);
                        let droop = held - std::f32::consts::FRAC_PI_2 + swing * (1.0 + ELBOW_SWING * f32::from(u8::from(swing > 0.0)));
                        placed.turn = times(about_x(droop * hang), times(placed.turn, about_x(pitch * raised)));
                    }
                }
            } else if node.pitch {
                placed.turn = times(placed.turn, about_x(pitch));
            }
            if node.upper {
                placed = Placed { at: rotate(about_y(yaw), placed.at), turn: times(about_y(yaw), placed.turn) };
            }
            placed
        }));
        Told { amount, began, feet: down, lift: self.sink }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::protocol::{KIND_SKUA, KIND_SKUA_ROBOT};

    fn rig() -> Rig {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../client/public/models/skua.glb");
        Rig::read(&std::fs::read(path).unwrap()).unwrap()
    }

    fn seen(kind: u8) -> Seen {
        Seen { kind, position: [0.0, 6.0, 0.0], rotation: NO_TURN, drop: SKUA_LEG_LENGTH + SKUA_ROBOT_HALF_EXTENTS[1] - 0.25, aim: [0.0; 2], shots: 0 }
    }

    fn part<'a>(rig: &Rig, out: &'a [Placed], name: &str) -> &'a Placed {
        &out[rig.nodes.iter().position(|node| node.name == name).unwrap_or_else(|| panic!("the model has a {name}"))]
    }

    fn near(a: [f32; 3], b: [f32; 3], within: f32) -> bool {
        (0..3).all(|k| (a[k] - b[k]).abs() < within)
    }

    #[test]
    fn the_rig_reads_every_moving_part_of_the_model() {
        let rig = rig();
        let mut names: Vec<&str> = rig.nodes.iter().map(|node| node.name.as_str()).collect();
        names.sort_unstable();
        assert_eq!(names, ["arm_L", "arm_R", "back", "foot_L", "foot_R", "head", "nose", "pack", "pod_L", "pod_R", "shin_L", "shin_R", "thigh_L", "thigh_R", "wing_L", "wing_R"]);
        // The legs' bones are as long as the game bends them.
        for side in 0..2 {
            let [hip, knee, ankle] = [Bone::Thigh, Bone::Shin, Bone::Foot].map(|bone| rig.joint(side, bone));
            assert!((knee[2] - hip[2] - SKUA_THIGH).abs() < 1e-3 && (ankle[2] - knee[2] - SKUA_SHIN).abs() < 1e-3, "{hip:?} {knee:?} {ankle:?}");
        }
        // The forearms are where each form's guns fire from.
        let pod = rig.nodes.iter().find(|node| node.name == "pod_R").unwrap();
        assert!(near([pod.rest.at[0], pod.rest.at[1], pod.rest.at[2] - SKUA_ARM_LENGTH], SKUA_GUN_PIVOTS[1], 1e-3), "the jet's muzzle: {:?}", pod.rest.at);
        let up = pod.other.unwrap().at;
        assert!(near(up, [SKUA_ARM_PIVOT[0] + SKUA_ARM_X, SKUA_ARM_PIVOT[1] - SKUA_ARM_DROP, SKUA_ARM_PIVOT[2]], 1e-3), "the robot's shoulder: {up:?}");
    }

    #[test]
    fn a_vehicle_first_seen_stands_in_its_kinds_pose_and_the_ends_of_the_fold_match_the_two_poses() {
        let rig = rig();
        let mut out = Vec::new();
        // The jet, first seen: every part as the model is built, and no fold begun.
        let told = Folder::default().frame(&rig, &seen(KIND_SKUA), 0.016, &mut out);
        assert_eq!((told.amount, told.began), (0.0, false));
        for (node, placed) in rig.nodes.iter().zip(&out) {
            assert!(near(placed.at, node.rest.at, 1e-4) && near([placed.turn[0], placed.turn[1], placed.turn[2]], [0.0; 3], 1e-4), "{}: {placed:?}", node.name);
        }
        // The robot, first seen: on its feet at once.
        let mut folder = Folder::default();
        let told = folder.frame(&rig, &seen(KIND_SKUA_ROBOT), 0.016, &mut out);
        assert_eq!((told.amount, told.began), (1.0, false));
        let chest = part(&rig, &out, "nose");
        let (tip, canopy) = (rotate(chest.turn, [0.0, 0.0, -1.0]), rotate(chest.turn, [0.0, 1.0, 0.0]));
        assert!(near(tip, [0.0, -1.0, 0.0], 1e-3) && near(canopy, [0.0, 0.0, -1.0], 1e-3), "its nose stands on its tip, canopy forward: {tip:?} {canopy:?}");
        // Its head is upright on top: 1.45 m of helmet and half a metre of blades over its neck.
        let head = part(&rig, &out, "head");
        assert!(near(rotate(head.turn, [0.0, 0.0, 1.0]), [0.0, 1.0, 0.0], 1e-3), "{head:?}");
        let crown = head.at[1] + 1.95 + seen(KIND_SKUA_ROBOT).drop;
        assert!((crown - 12.9).abs() < 0.4, "the top of its head is about 12.9 m over the ground: {crown}");
        for (side, label) in ["L", "R"].into_iter().enumerate() {
            let foot = part(&rig, &out, &format!("foot_{label}"));
            let hip = part(&rig, &out, &format!("thigh_{label}"));
            let knee = part(&rig, &out, &format!("shin_{label}"));
            let x = if side == 0 { -SKUA_HIP[0] } else { SKUA_HIP[0] };
            assert!(near(hip.at, [x, SKUA_HIP[1], SKUA_HIP[2]], 1e-3), "the hip: {hip:?}");
            assert!(near(foot.at, [x, -seen(KIND_SKUA_ROBOT).drop + FOOT_PAD, 0.0], 0.02), "its ankle is over the ground under its hip: {foot:?}");
            assert!(knee.at[2] < -0.3, "its knee is bent forwards, as a man's: {knee:?}");
            let sole = rotate(foot.turn, [0.0, 0.0, 1.0]);
            assert!(near(sole, [0.0, -1.0, 0.0], 1e-3), "its sole faces the ground: {sole:?}");
        }
    }

    #[test]
    fn a_fold_runs_over_its_seconds_keeps_its_legs_jointed_and_reversed_midway_runs_back() {
        let rig = rig();
        let mut out = Vec::new();
        let mut folder = Folder::default();
        folder.frame(&rig, &seen(KIND_SKUA), 0.016, &mut out);
        let told = folder.frame(&rig, &seen(KIND_SKUA_ROBOT), 0.0, &mut out);
        assert!(told.began && told.amount == 0.0, "the kind changed: {told:?}");
        let step = SKUA_FOLD_SECONDS / 10.0;
        for _ in 0..5 {
            let told = folder.frame(&rig, &seen(KIND_SKUA_ROBOT), step, &mut out);
            assert!(!told.began);
            // Each shin hangs from the end of its thigh, and each foot from the end of its shin.
            for label in ["L", "R"] {
                let [thigh, shin, foot] = ["thigh", "shin", "foot"].map(|bone| *part(&rig, &out, &format!("{bone}_{label}")));
                let length = |a: [f32; 3], b: [f32; 3]| (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>().sqrt();
                assert!((length(thigh.at, shin.at) - SKUA_THIGH).abs() < 1e-3 && (length(shin.at, foot.at) - SKUA_SHIN).abs() < 1e-3);
            }
        }
        assert!((folder.amount().unwrap() - 0.5).abs() < 1e-3, "half way after half its seconds");
        // Its legs are nearly down before its chest has begun to stand: the parts take turns.
        let lean = |name: &str, out: &[Placed]| 2.0 * part(&rig, out, name).turn[3].abs().min(1.0).acos();
        assert!(lean("thigh_R", &out) > 1.0 && lean("nose", &out) < 0.1, "{} {}", lean("thigh_R", &out), lean("nose", &out));
        // Folded back from there, it takes as long to undo what it had done.
        let told = folder.frame(&rig, &seen(KIND_SKUA), step, &mut out);
        assert!(told.began && (told.amount - 0.4).abs() < 1e-3, "{told:?}");
        for _ in 0..4 {
            folder.frame(&rig, &seen(KIND_SKUA), step, &mut out);
        }
        assert_eq!(folder.amount(), Some(0.0));
    }

    /// The robot drawn for `frames` sixtieths of a second going `speed` m/s along its nose (-Z), each
    /// frame given to `each` with what it said.
    fn walk(rig: &Rig, folder: &mut Folder, at: &mut Seen, speed: f64, frames: usize, mut each: impl FnMut(&Folder, &Seen, &[Placed], Told)) {
        let mut out = Vec::new();
        for _ in 0..frames {
            at.position[2] -= speed / 60.0;
            let told = folder.frame(rig, at, 1.0 / 60.0, &mut out);
            each(folder, at, &out, told);
        }
    }

    /// The robot brought up to 8 m/s over a second and a half, as its legs do.
    fn striding() -> (Rig, Folder, Seen) {
        let (rig, mut folder, mut at) = standing();
        for step in 1..=9 {
            walk(&rig, &mut folder, &mut at, 8.0 * f64::from(step) / 9.0, 10, |_, _, _, _| {});
        }
        (rig, folder, at)
    }

    fn standing() -> (Rig, Folder, Seen) {
        let (rig, mut folder, at) = (rig(), Folder::default(), seen(KIND_SKUA_ROBOT));
        folder.frame(&rig, &at, 0.016, &mut Vec::new());
        (rig, folder, at)
    }

    #[test]
    fn a_planted_foot_stays_where_it_is_on_the_ground_as_the_hull_walks_over_it() {
        let (rig, mut folder, mut at) = striding();
        let mut stood: [Option<[f64; 2]>; 2] = [None; 2];
        let mut held = 0;
        walk(&rig, &mut folder, &mut at, 8.0, 300, |folder, at, out, _| {
            let feet = folder.feet.unwrap();
            for (side, label) in ["L", "R"].into_iter().enumerate() {
                let foot = feet[side];
                if foot.step.is_some() {
                    stood[side] = None;
                    continue;
                }
                // It has not moved since it came down, and it is drawn there: its leg reaches it.
                if let Some(was) = stood[side] {
                    assert_eq!(foot.at, was, "foot {label} slid");
                    held += 1;
                }
                stood[side] = Some(foot.at);
                let drawn = part(&rig, out, &format!("foot_{label}")).at;
                let off = ((at.position[0] + f64::from(drawn[0]) - foot.at[0]).hypot(at.position[2] + f64::from(drawn[2]) - foot.at[1])) as f32;
                assert!(off < 0.05, "foot {label} is drawn {off} m from where it stands");
                assert!((drawn[1] - (-at.drop - folder.sink + FOOT_PAD)).abs() < 0.05, "and on the ground: {drawn:?}");
            }
        });
        assert!(held > 200, "its feet stand most of the time: {held}");
    }

    #[test]
    fn its_feet_step_in_turn_and_each_comes_down_once_a_stride() {
        let (rig, mut folder, mut at) = striding();
        let (mut order, mut highest) = (Vec::new(), 0.0_f32);
        walk(&rig, &mut folder, &mut at, 8.0, 360, |_, at, out, told| {
            order.extend((0..2).filter(|&side| told.feet[side]));
            highest = highest.max(part(&rig, out, "foot_L").at[1] + at.drop + told.lift - FOOT_PAD);
        });
        // 48 m at 5 m a step.
        let steps = (48.0 / SKUA_STRIDE).round() as usize;
        assert!(order.len().abs_diff(steps) <= 2, "{} footfalls for {steps} steps", order.len());
        assert!(order.windows(2).all(|pair| pair[0] != pair[1]), "left and right in turn: {order:?}");
        assert!((highest - SKUA_STEP_LIFT).abs() < 0.1, "a foot is lifted {SKUA_STEP_LIFT} m: {highest}");
    }

    #[test]
    fn running_it_strides_longer_with_both_feet_off_the_ground_between_footfalls_and_pumps_its_arms() {
        let (rig, mut folder, mut at) = striding();
        // How far ahead of where it hangs the right elbow gets, walking.
        let mut out = Vec::new();
        standing().1.frame(&rig, &seen(KIND_SKUA_ROBOT), 1.0 / 60.0, &mut out);
        let hung = part(&rig, &out, "pod_R").at;
        let mut walked = 0.0_f32;
        walk(&rig, &mut folder, &mut at, 8.0, 240, |_, _, out, _| walked = walked.max(hung[2] - part(&rig, out, "pod_R").at[2]));
        // Up to its running speed over a second, then five seconds of it.
        for step in 1..=6 {
            walk(&rig, &mut folder, &mut at, 8.0 + f64::from(step), 10, |_, _, _, _| {});
        }
        let (mut order, mut flying, mut lowest, mut highest, mut ran) = (Vec::new(), 0, 0.0_f32, 0.0_f32, 0.0_f32);
        let mut stood: [Option<[f64; 2]>; 2] = [None; 2];
        walk(&rig, &mut folder, &mut at, 14.0, 300, |folder, at, out, told| {
            let feet = folder.feet.unwrap();
            order.extend((0..2).filter(|&side| told.feet[side]));
            flying += usize::from(feet.iter().all(|foot| foot.step.is_some()));
            lowest = lowest.min(told.lift);
            ran = ran.max(hung[2] - part(&rig, out, "pod_R").at[2]);
            for (side, label) in ["L", "R"].into_iter().enumerate() {
                let drawn = part(&rig, out, &format!("foot_{label}")).at;
                highest = highest.max(drawn[1] + at.drop + told.lift - FOOT_PAD);
                if feet[side].step.is_some() {
                    stood[side] = None;
                    continue;
                }
                // A foot on the ground still does not slide, and its leg reaches it.
                assert!(stood[side].is_none_or(|was| was == feet[side].at), "foot {label} slid");
                stood[side] = Some(feet[side].at);
                let off = ((at.position[0] + f64::from(drawn[0]) - feet[side].at[0]).hypot(at.position[2] + f64::from(drawn[2]) - feet[side].at[1])) as f32;
                assert!(off < 0.05, "foot {label} is drawn {off} m from where it stands");
            }
        });
        // 70 m at 7 m a step.
        let steps = (70.0 / SKUA_RUN_STRIDE).round() as usize;
        assert!(order.len().abs_diff(steps) <= 2, "{} footfalls for {steps} steps", order.len());
        assert!(order.windows(2).all(|pair| pair[0] != pair[1]), "left and right in turn: {order:?}");
        assert!((40..120).contains(&flying), "both feet are in the air for part of each step: {flying} frames of 300");
        assert!(lowest > -SINK_MOST + 0.3, "its legs reach without the hull on the ground: {lowest}");
        assert!(highest > 1.5 * SKUA_STEP_LIFT, "it lifts its feet higher: {highest}");
        assert!(ran > 1.3 * walked, "its elbows go further: {ran} m ahead against {walked} m walking");
        // Slowed to a walk again, one foot is always down.
        walk(&rig, &mut folder, &mut at, 8.0, 120, |_, _, _, _| {});
        walk(&rig, &mut folder, &mut at, 8.0, 240, |folder, _, _, _| assert!(folder.feet.unwrap().iter().any(|foot| foot.step.is_none())));
    }

    #[test]
    fn it_steps_round_when_it_turns_on_the_spot_and_draws_its_feet_together_when_it_stops() {
        let (rig, mut folder, mut at) = standing();
        let hips = |at: &Seen| [-1.0_f32, 1.0].map(|side| {
            let under = rotate(at.rotation, [side * SKUA_HIP[0], 0.0, 0.0]);
            [at.position[0] + f64::from(under[0]), at.position[2] + f64::from(under[2])]
        });
        let strays = |folder: &Folder, at: &Seen| {
            let (feet, hips) = (folder.feet.unwrap(), hips(at));
            [0, 1].map(|side| (feet[side].at[0] - hips[side][0]).hypot(feet[side].at[1] - hips[side][1]) as f32)
        };
        // A quarter turn where it stands, over two seconds: its feet step round after its hips.
        let mut furthest = 0.0_f32;
        for frame in 1..=120 {
            at.rotation = about_y(std::f32::consts::FRAC_PI_2 * frame as f32 / 120.0);
            folder.frame(&rig, &at, 1.0 / 60.0, &mut Vec::new());
            furthest = furthest.max(strays(&folder, &at)[1]);
        }
        assert!(furthest < 2.0, "neither foot is left behind: {furthest}");
        walk(&rig, &mut folder, &mut at, 0.0, 120, |_, _, _, _| {});
        assert!(strays(&folder, &at).iter().all(|&off| off <= SHUFFLE + 0.01), "{:?}", strays(&folder, &at));
        // Walked and stopped, they come back under it.
        at.rotation = NO_TURN;
        walk(&rig, &mut folder, &mut at, 8.0, 180, |_, _, _, _| {});
        let mut downs = 0;
        walk(&rig, &mut folder, &mut at, 0.0, 240, |_, _, _, told| downs += told.feet.iter().filter(|&&down| down).count());
        assert!(strays(&folder, &at).iter().all(|&off| off <= SHUFFLE + 0.01), "{:?}", strays(&folder, &at));
        assert!(folder.feet.unwrap().iter().all(|foot| foot.step.is_none()) && downs <= 3, "and stand still: {downs} more footfalls");
    }

    #[test]
    fn the_hull_sinks_so_that_both_legs_reach_their_feet_and_hangs_its_legs_in_the_air() {
        let (rig, mut folder, mut at) = standing();
        let mut out = Vec::new();
        assert_eq!(folder.frame(&rig, &at, 1.0 / 60.0, &mut out).lift, 0.0, "standing, it is drawn where it is");
        let (mut lowest, mut highest) = (0.0_f32, f32::MIN);
        for step in 1..=9 {
            walk(&rig, &mut folder, &mut at, 8.0 * f64::from(step) / 9.0, 10, |_, _, _, told| lowest = lowest.min(told.lift));
        }
        walk(&rig, &mut folder, &mut at, 8.0, 360, |_, _, _, told| {
            lowest = lowest.min(told.lift);
            highest = highest.max(told.lift);
        });
        assert!((-0.9..-0.2).contains(&lowest), "it sinks into each stride: {lowest}");
        assert!(highest > lowest + 0.15, "and rises over the foot it stands on: {highest} over {lowest}");
        // In the air its legs hang under it, short of straight, and it is drawn where it is again.
        at.drop = f32::INFINITY;
        let mut told = Told::default();
        for _ in 0..60 {
            told = folder.frame(&rig, &at, 1.0 / 60.0, &mut out);
        }
        let foot = part(&rig, &out, "foot_R");
        assert!((foot.at[1] - (SKUA_HIP[1] - HANG * (SKUA_THIGH + SKUA_SHIN))).abs() < 0.05 && foot.at[0] > 1.0, "{foot:?}");
        assert!(told.lift.abs() < 0.01 && told.feet == [false; 2], "{told:?}");
    }

    /// Which way a forearm's cannon points.
    fn bore(rig: &Rig, out: &[Placed], name: &str) -> [f32; 3] {
        rotate(part(rig, out, name).turn, [0.0, 0.0, -1.0])
    }

    #[test]
    fn its_arms_swing_against_its_legs_and_hang_still_when_it_stands() {
        let (rig, mut folder, mut at) = standing();
        let mut out = Vec::new();
        folder.frame(&rig, &at, 1.0 / 60.0, &mut out);
        // Standing, each forearm hangs from its elbow, a little forward of straight down.
        for name in ["pod_L", "pod_R"] {
            let way = bore(&rig, &out, name);
            assert!(way[1] < -0.9 && way[2] < -0.2 && way[0].abs() < 1e-3, "{name} hangs: {way:?}");
        }
        let still = part(&rig, &out, "pod_R").at;
        // Walking, the right elbow is ahead while the left foot is, and behind while the right is.
        let (mut front, mut back, mut against) = (0.0_f32, 0.0_f32, 0);
        walk(&rig, &mut folder, &mut at, 8.0, 360, |folder, _, out, _| {
            let (right, left) = (part(&rig, out, "pod_R").at[2] - still[2], part(&rig, out, "pod_L").at[2] - still[2]);
            front = front.max(-right);
            back = back.max(right);
            if folder.swing.abs() > 0.2 {
                assert!(right * left < 0.0 && (right < 0.0) == (folder.swing > 0.0), "right {right}, left {left}, astride {}", folder.swing);
                against += 1;
            }
        });
        assert!(front > 0.4 && back > 0.4 && against > 100, "the elbow swings {front} m ahead and {back} m back");
        // Stopped, they hang still again.
        walk(&rig, &mut folder, &mut at, 0.0, 300, |_, _, _, _| {});
        folder.frame(&rig, &at, 1.0 / 60.0, &mut out);
        assert!(near(part(&rig, &out, "pod_R").at, still, 0.1), "{:?}", part(&rig, &out, "pod_R").at);
    }

    #[test]
    fn a_shot_brings_the_gun_arm_up_to_the_aim_and_it_comes_down_again_after() {
        let (rig, mut folder, mut at) = standing();
        let mut out = Vec::new();
        // Its guns turned a quarter left and tipped up, and no shot: the body turns, the arms hang.
        at.aim = [std::f32::consts::FRAC_PI_2, 0.3];
        folder.frame(&rig, &at, 1.0 / 60.0, &mut out);
        assert!(bore(&rig, &out, "pod_R")[1] < -0.9, "{:?}", bore(&rig, &out, "pod_R"));
        // A shot: a quarter of a second on, the right forearm is where the server fires from, pointing
        // where it aims, and the left still hangs.
        at.shots = 1;
        for _ in 0..15 {
            folder.frame(&rig, &at, 1.0 / 60.0, &mut out);
        }
        let pod = part(&rig, &out, "pod_R");
        assert!(near(pod.at, [0.0, SKUA_ARM_PIVOT[1] - SKUA_ARM_DROP, -SKUA_ARM_X], 1e-3), "the right forearm is ahead now: {pod:?}");
        assert!(near(bore(&rig, &out, "pod_R"), [-0.3_f32.cos(), 0.3_f32.sin(), 0.0], 1e-3), "it points left and up: {:?}", bore(&rig, &out, "pod_R"));
        assert!(bore(&rig, &out, "pod_L")[1] < -0.9, "{:?}", bore(&rig, &out, "pod_L"));
        // It stays up between shots, and comes down a while after the last.
        for _ in 0..90 {
            folder.frame(&rig, &at, 1.0 / 60.0, &mut out);
        }
        assert!(bore(&rig, &out, "pod_R")[1] > 0.2, "still raised: {:?}", bore(&rig, &out, "pod_R"));
        for _ in 0..90 {
            folder.frame(&rig, &at, 1.0 / 60.0, &mut out);
        }
        assert!(bore(&rig, &out, "pod_R")[1] < -0.9, "down again: {:?}", bore(&rig, &out, "pod_R"));
    }
}
