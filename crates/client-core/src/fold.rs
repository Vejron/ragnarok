//! A machine with two forms as it is drawn (`VehicleDef::folds`, VEHICLES.md#folding): the Skua, a
//! jet that folds into a walking robot. Both of its kinds are drawn from one model, whose moving
//! parts each say the way they go from the one form to the other, as poses along it (`Rig`, read from
//! the model's file, which chooses each part's path so that it goes round the others). A `Folder`
//! for each one drawn runs the fold over the kind's `Fold::seconds` whenever its kind changes, walks
//! it (its feet stand on the world's ground a little wider than its hips and step in turn, its hull
//! rides its legs, its arms swing and are held out from its body as it goes, and its gun arm comes up
//! to fire), turns its body to its guns, and says where every part is in the hull's frame.
//! Both clients place the model's nodes from that and decide nothing themselves.

use anyhow::{Context, Result};
use rig::glb::Glb;
use shared::consts::*;
use shared::protocol::THRUST_BRAKE;
use shared::quat::{NO_TURN, about_y, from_axes, rotate, times, undone};
use shared::vec3::{along as reached_from, dot, length, sub};
use shared::vehicles::titan::bend;
use shared::vehicles::vehicle_def;

/// How far over the ground a foot's ankle is when it stands: the thickness of the model's foot.
pub const FOOT_PAD: f32 = 0.9;
/// How far the model's foot reaches out from its middle across its sole, metres.
const FOOT_HALF_WIDTH: f32 = 0.8;
/// How far each foot is slid up into its shin as the jet, metres: the model's `RETRACT`. It slides out
/// as the leg unfolds, to a whole `SKUA_SHIN` below the knee.
pub const FOOT_RETRACT: f32 = 0.5;
/// With nothing under it its legs are held bent, eased into that from where they stood over
/// `AIR_SECONDS` and back down onto its feet over `LAND_SECONDS`. Each reaches `AIR_REACH` of its length
/// from hip to ankle, the right `AIR_STAGGER` less than the left, and as it falls faster (from
/// `AIR_FALL_SPEED[0]` to `[1]`, m/s) they reach for the ground, to `AIR_REACH_FALLING`. Its feet are held
/// `AIR_SPLAY` (a tilt) wider than its hips, swung back by up to `AIR_TRAIL` radians as it flies forward
/// and out of the way it slides by up to `AIR_SWAY`, at `SKUA_JET_SPEED`.
const AIR_SECONDS: f32 = 0.35;
const LAND_SECONDS: f32 = 0.12;
const AIR_REACH: f32 = 0.8;
const AIR_STAGGER: f32 = 0.05;
const AIR_FALL_SPEED: [f32; 2] = [2.0, 10.0];
const AIR_REACH_FALLING: f32 = 0.95;
const AIR_SPLAY: f32 = 0.12;
const AIR_TRAIL: f32 = 0.35;
const AIR_SWAY: f32 = 0.15;
/// While its thrusters slow it from flying speed (`THRUST_BRAKE`) it throws its legs out ahead, eased in
/// over `BRAKE_SECONDS[0]` and back over `[1]`: each `BRAKE_SWING` radians up from hanging towards the
/// way it flies and `BRAKE_REACH` of its length from hip to ankle, the right `AIR_STAGGER` less, with
/// its soles turned the way its legs point, as far as its ankles allow.
const BRAKE_SECONDS: [f32; 2] = [0.4, 0.5];
const BRAKE_SWING: f32 = 1.15;
const BRAKE_REACH: f32 = 0.9;
/// What its joints allow, radians: a thigh swings forward of straight down at most `HIP_FORWARD` and
/// back `HIP_BACK`, out from its side `HIP_OUT` and in under the body `HIP_IN`; a knee bends only
/// forwards, as a man's, between `KNEE_BEND`; and a foot tips from its shin at most `ANKLE`.
const HIP_FORWARD: f32 = 1.7;
const HIP_BACK: f32 = 0.8;
const HIP_OUT: f32 = 0.6;
const HIP_IN: f32 = 0.1;
const KNEE_BEND: [f32; 2] = [0.05, 2.3];
const ANKLE: f32 = 0.9;
/// Tipped over, its legs go limp: from `SLUMP_FROM` of `up_y` down to where its gait has it fallen, eased
/// over `SLUMP_SECONDS`. Limp, each thigh hangs `LIMP_HIP` forward and `LIMP_SPLAY` out, its knee bent
/// `LIMP_KNEE`, and the leg sags towards the ground by at most `LIMP_SAG`, radians. A knee is kept
/// `KNEE_PAD` metres off the ground.
const SLUMP_FROM: f32 = 0.85;
const SLUMP_SECONDS: f32 = 0.4;
const LIMP_HIP: f32 = 0.3;
const LIMP_SPLAY: f32 = 0.1;
const LIMP_KNEE: f32 = 0.5;
const LIMP_SAG: f32 = 0.4;
const KNEE_PAD: f32 = 0.5;
/// How long a leg takes to straighten along the ground once its knee comes down to it, and to bend
/// again once it is clear, seconds.
const STRAIGHTEN_SECONDS: f32 = 0.25;
/// Its limbs trail the hull as it starts to turn and swing on when it stops, as on a spring of
/// `LAG_SPRING` rad/s² a radian, damped by `LAG_DAMP` a second (about one swing a second, which dies away
/// in two or three), at most `LAG_MOST` radians behind. A turn of more than `SPIN_JUMP` radians in one
/// frame is the hull put somewhere else, which they do not swing from.
const LAG_SPRING: f32 = 40.0;
const LAG_DAMP: f32 = 4.5;
const LAG_MOST: f32 = 0.9;
const SPIN_JUMP: f32 = 0.5;
/// Going over, from `BRACE_FROM` of `up_y` down to where its gait has it fallen, its arms reach for the
/// ground: each turns from hanging towards the world's down by at most `BRACE` radians, its elbow straightening to `BRACE_ELBOW` forward of straight. A shoulder swings
/// an arm forward at most `SHOULDER_FORWARD` and back `SHOULDER_BACK`, out from its side `SHOULDER_OUT`
/// and in across the body `SHOULDER_IN`, and keeps its hand `HAND_PAD` metres off the ground.
const BRACE_FROM: f32 = 0.95;
const BRACE: f32 = 1.2;
const BRACE_ELBOW: f32 = 0.15;
const SHOULDER_FORWARD: f32 = 1.6;
const SHOULDER_BACK: f32 = 1.0;
const SHOULDER_OUT: f32 = 1.4;
const SHOULDER_IN: f32 = 0.15;
const HAND_PAD: f32 = 0.5;
/// A bone laid along the ground whose own way along it is shorter than this share of its length leans
/// the way it is meant to lie.
const LEVEL_LEAN: f32 = 0.3;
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
/// How far its arms are held out from its sides at its walking speed and running, radians: standing
/// still they hang straight.
const ARM_OUT: f32 = 0.25;
const RUN_ARM_OUT: f32 = 0.4;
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
    /// Its way from the one form to the other, for a part that goes along one: poses evenly spaced over
    /// its window, the first as the model is built and the last as the other form. A leg's bones have
    /// none: they are bent to where its foot is.
    pub keys: Vec<Placed>,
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
            let values: Vec<f32> = extras["fold_keys"].as_array().map_or(Vec::new(), |values| values.iter().map(|v| v.as_f64().unwrap_or(0.0) as f32).collect());
            let keys: Vec<Placed> = values.chunks_exact(7).map(|key| Placed { at: [key[0], key[1], key[2]], turn: [key[3], key[4], key[5], key[6]] }).collect();
            anyhow::ensure!(keys.len() != 1, "{name} has one pose along its fold, where it needs two or more");
            let side = if name.ends_with("_L") { 0 } else { 1 };
            let leg = [("thigh_", Bone::Thigh), ("shin_", Bone::Shin), ("foot_", Bone::Foot)].into_iter().find(|(prefix, _)| name.starts_with(prefix)).map(|(_, bone)| (side, bone));
            let arm = [("arm_", Limb::Upper), ("pod_", Limb::Fore)].into_iter().find(|(prefix, _)| name.starts_with(prefix)).map(|(_, limb)| (side, limb));
            rig.nodes.push(Node { name, rest, keys, window: [from, number("fold_to").unwrap_or(1.0)], upper: number("fold_upper").is_some(), pitch: number("fold_pitch").is_some(), leg, arm });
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
        self.arm_joint(side, Limb::Upper)
    }

    /// Where arm `side`'s elbow is in the other form, before its body turns.
    fn elbow(&self, side: usize) -> [f32; 3] {
        self.arm_joint(side, Limb::Fore)
    }

    fn arm_joint(&self, side: usize, limb: Limb) -> [f32; 3] {
        self.nodes.iter().find(|node| node.arm == Some((side, limb))).and_then(|node| node.keys.last()).map_or([0.0; 3], |other| other.at)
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
    /// Its thrusters' `THRUST_*` flags (the `thrust` component's, or its driver's own as predicted).
    pub flags: u8,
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
    /// How fast it climbs, m/s, eased.
    climb: f32,
    /// How far from standing on its feet to its legs held in the air it is drawn, and from standing to
    /// lying limp, 0..1, eased; and where each ankle was last drawn standing, in the hull's frame.
    air: f32,
    slump: f32,
    held: [Option<[f32; 3]>; 2],
    /// How far its legs are thrown out ahead of it, its thrusters slowing it, 0..1, eased.
    brake: f32,
    /// How far each leg is straightened along the ground, its knee having come down to it, 0..1, eased.
    straight: [f32; 2],
    /// How the hull was turned when last drawn, and how fast it turns, in its own frame, rad/s, eased.
    turned: Option<[f32; 4]>,
    spin: [f32; 3],
    /// The turn its limbs trail the hull by, in its frame (about the axis it points along, by its length
    /// in radians), and how fast that changes.
    lag: [f32; 3],
    lag_rate: [f32; 3],
    /// How far from a walk to a run it goes on its feet, 0..1, eased.
    run: f32,
    /// How far its arms are held out from its sides, 0 (hanging) to 1 (its walking speed), eased.
    spread: f32,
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

/// Where a part is `t` (0..1) of the way along its poses `keys`, evenly spaced: between the two either
/// side, its place mixed and its turn the short way round.
fn along_keys(keys: &[Placed], t: f32) -> Placed {
    let last = keys.len() - 1;
    let at = t.clamp(0.0, 1.0) * last as f32;
    let index = (at.floor() as usize).min(last.saturating_sub(1));
    let (a, b, share) = (keys[index], keys[(index + 1).min(last)], at - index as f32);
    Placed { at: mix(a.at, b.at, share), turn: slerp(a.turn, b.turn, share) }
}

/// The way a leg bone reaches `t` (0..1) of the way from lying aft along the jet (+Z) to `direction`:
/// swung about the hull's X down under the body, through straight down, however far forward it ends,
/// and leaned out as it goes. The short way round would take a bone that ends ahead of its hip, as a
/// thigh does with its knee up while the hull is low, up through the body.
fn swung(direction: [f32; 3], t: f32) -> [f32; 3] {
    let length = direction.iter().map(|c| c * c).sum::<f32>().sqrt().max(1e-6);
    let [x, y, z] = direction.map(|c| c / length);
    // How far it is turned down from aft: a quarter turn is straight down, a half turn forward.
    let down = (-y).atan2(z);
    let down = if down < -std::f32::consts::FRAC_PI_2 { down + std::f32::consts::TAU } else { down };
    let out = x * t;
    let flat = (1.0 - out * out).max(0.0).sqrt();
    let turned = down * t;
    [out, -turned.sin() * flat, turned.cos() * flat]
}

fn unit(v: [f32; 3]) -> [f32; 3] {
    let length = length(v).max(1e-6);
    v.map(|c| c / length)
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// The turn of `angle` radians about the unit `axis`.
fn turning(axis: [f32; 3], angle: f32) -> [f32; 4] {
    let half = (0.5 * angle).sin();
    [axis[0] * half, axis[1] * half, axis[2] * half, (0.5 * angle).cos()]
}

/// Direction `v` turned `angle` radians about the unit `axis`.
fn about(axis: [f32; 3], angle: f32, v: [f32; 3]) -> [f32; 3] {
    rotate(turning(axis, angle), v)
}

/// The turn about the axis `v` points along by its length, radians.
fn turn_of(v: [f32; 3]) -> [f32; 4] {
    let angle = length(v);
    if angle < 1e-6 { NO_TURN } else { turning(v.map(|c| c / angle), angle) }
}

/// The turn `turn` as an axis as long as the angle it turns by, radians, the short way round.
fn angle_of(turn: [f32; 4]) -> [f32; 3] {
    let turn = if turn[3] < 0.0 { turn.map(|c| -c) } else { turn };
    let sine = length([turn[0], turn[1], turn[2]]);
    if sine < 1e-6 { [2.0 * turn[0], 2.0 * turn[1], 2.0 * turn[2]] } else { std::array::from_fn(|k| turn[k] / sine * 2.0 * sine.atan2(turn[3])) }
}

/// The turn that swings arm `side` (0 left, 1 right) from hanging straight down to `target`, a
/// direction in the hull's frame, as far as its shoulder allows.
fn braced(side: usize, target: [f32; 3]) -> [f32; 4] {
    let out = if side == 0 { -1.0 } else { 1.0 };
    let swing = (-target[2]).clamp(-1.0, 1.0).asin().clamp(-SHOULDER_BACK, SHOULDER_FORWARD);
    let splay = (out * target[0]).atan2(-target[1]).clamp(-SHOULDER_IN, SHOULDER_OUT);
    times(turning([0.0, 0.0, 1.0], out * splay), turning([1.0, 0.0, 0.0], swing))
}

/// Direction `from` turned towards direction `to` by at most `most` radians.
fn toward(from: [f32; 3], to: [f32; 3], most: f32) -> [f32; 3] {
    let cos = dot(from, to).clamp(-1.0, 1.0);
    let across: [f32; 3] = std::array::from_fn(|k| to[k] - from[k] * cos);
    if cos.acos() <= most {
        to
    } else if dot(across, across) < 1e-8 {
        from
    } else {
        let across = unit(across);
        std::array::from_fn(|k| from[k] * most.cos() + across[k] * most.sin())
    }
}

/// Direction `way` tipped up, about the level, until no more than `most` of it points along `down`: a
/// bone that would reach into the ground lies along it instead. One pointing nearly straight down
/// lies the way `prefer` leans, so that it does not flip from one side to the other as it passes under.
fn kept_up(way: [f32; 3], down: [f32; 3], most: f32, prefer: [f32; 3]) -> [f32; 3] {
    if dot(way, down) <= most + 1e-4 {
        return way;
    }
    let flat = |v: [f32; 3]| -> [f32; 3] { std::array::from_fn(|k| v[k] - dot(v, down) * down[k]) };
    let (level, preferred) = (flat(way), flat(prefer));
    let lean = (LEVEL_LEAN - length(level)).max(0.0);
    let level: [f32; 3] = std::array::from_fn(|k| level[k] + preferred[k] * lean);
    let level = if dot(level, level) > 1e-8 { unit(level) } else { [0.0, 0.0, 1.0] };
    let most = most.clamp(-1.0, 1.0);
    std::array::from_fn(|k| most * down[k] + (1.0 - most * most).sqrt() * level[k])
}

/// The axis a knee bends about, below a thigh along direction `thigh`: square to the thigh and to the
/// hull's Z, so that it bends in the plane `bend` bends a leg in, with its knee forward. A thigh swung
/// up near level ahead has no such plane: its knee bends about the hull's X, square to the thigh, so
/// that it keeps bending the same way as the thigh goes on up.
fn hinge(thigh: [f32; 3]) -> [f32; 3] {
    let axis = if thigh[1] > 0.0 { [thigh[1], -thigh[0], 0.0] } else { [-thigh[1], thigh[0], 0.0] };
    let across = [1.0 - thigh[0] * thigh[0], -thigh[0] * thigh[1], -thigh[0] * thigh[2]];
    let lean = 2.0 * (LEVEL_LEAN - axis[0]).max(0.0);
    unit(std::array::from_fn(|k| axis[k] + across[k] * lean))
}

/// Thigh direction `thigh` of leg `side` (0 left, 1 right) within what its hip allows.
fn hip_limited(side: usize, thigh: [f32; 3]) -> [f32; 3] {
    let out = if side == 0 { -1.0 } else { 1.0 };
    let splay = (thigh[0] * out).clamp(-1.0, 1.0).asin().clamp(-HIP_IN, HIP_OUT);
    let swing = (-thigh[2]).atan2(-thigh[1]).clamp(-HIP_BACK, HIP_FORWARD);
    [out * splay.sin(), -splay.cos() * swing.cos(), -splay.cos() * swing.sin()]
}

/// How far a knee is bent: the turn of the shin along direction `shin` back from the line of the thigh
/// along `thigh`, about the knee's hinge, radians; forward of that line it is less than nothing.
fn knee_bend(thigh: [f32; 3], shin: [f32; 3]) -> f32 {
    (-dot(cross(thigh, shin), hinge(thigh))).atan2(dot(thigh, shin))
}

/// Shin direction `shin` within what its knee allows below a thigh along `thigh`: swung about the
/// knee's hinge only, as far as it bends.
fn knee_limited(thigh: [f32; 3], shin: [f32; 3]) -> [f32; 3] {
    about(hinge(thigh), -knee_bend(thigh, shin).clamp(KNEE_BEND[0], KNEE_BEND[1]), thigh)
}

/// Leg `side`'s knee and ankle, bent from its `hip` to `knee` and `ankle`, put within what its joints
/// allow, each bone as long as it was.
fn limited(side: usize, hip: [f32; 3], knee: [f32; 3], ankle: [f32; 3]) -> [[f32; 3]; 2] {
    let thigh = hip_limited(side, unit(sub(knee, hip)));
    let shin = knee_limited(thigh, unit(sub(ankle, knee)));
    let (thigh_length, shin_length) = (length(sub(knee, hip)), length(sub(ankle, knee)));
    let bent: [f32; 3] = std::array::from_fn(|k| hip[k] + thigh[k] * thigh_length);
    [bent, std::array::from_fn(|k| bent[k] + shin[k] * shin_length)]
}

/// A foot turned `foot` below a shin turned `shin`, tipped back towards the shin until its ankle allows it.
fn ankle_limited(shin: [f32; 4], foot: [f32; 4]) -> [f32; 4] {
    let angle = 2.0 * (0..4).map(|k| shin[k] * foot[k]).sum::<f32>().abs().min(1.0).acos();
    if angle <= ANKLE { foot } else { slerp(shin, foot, ANKLE / angle) }
}

/// Where leg `side`'s ankle lies limp, below its `hip`, with the world's down `down` in the hull's frame.
/// Face down its knees would bend into the ground: the more its front is to the ground, the straighter
/// it lies.
fn limp(side: usize, hip: [f32; 3], down: [f32; 3]) -> [f32; 3] {
    let out = if side == 0 { -1.0 } else { 1.0 };
    let thigh = [out * LIMP_SPLAY.sin(), -LIMP_SPLAY.cos() * LIMP_HIP.cos(), -LIMP_SPLAY.cos() * LIMP_HIP.sin()];
    let knee = LIMP_KNEE + (KNEE_BEND[0] - LIMP_KNEE) * smooth(0.0, 0.7, -down[2]);
    let shin = about(hinge(thigh), -knee, thigh);
    let end: [f32; 3] = std::array::from_fn(|k| thigh[k] * SKUA_THIGH + shin[k] * SKUA_SHIN);
    let sagged = toward(unit(end), down, LIMP_SAG);
    std::array::from_fn(|k| hip[k] + sagged[k] * length(end))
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
        let first = self.state.is_none();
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
            self.climb += (moved[1] / dt - self.climb) * ease;
        }
        let speed = self.velocity[0].hypot(self.velocity[1]);
        let nose = rotate(seen.rotation, [0.0, 0.0, -1.0]);
        let flat = (nose[0].hypot(nose[2])).max(1e-4);
        let heading = [nose[0] / flat, nose[2] / flat];
        let reach = SKUA_THIGH + SKUA_SHIN;
        let standing = seen.drop.is_finite() && seen.drop + SKUA_HIP[1] - FOOT_PAD < reach;
        // Its legs ease from standing into how they are held in the air and back, and go limp as it
        // tips over, from the first frame it is drawn.
        let up_y = rotate(seen.rotation, [0.0, 1.0, 0.0])[1];
        let fallen_up = vehicle_def(seen.kind).spec.gait.map_or(0.0, |gait| gait.fallen_up);
        let lying = if pose == 1 { 1.0 - smooth(fallen_up, SLUMP_FROM, up_y) } else { 0.0 };
        let bracing = if pose == 1 { 1.0 - smooth(fallen_up, BRACE_FROM, up_y) } else { 0.0 };
        let aloft = if standing { 0.0 } else { 1.0 };
        let toward_at = |from: f32, to: f32, rate: f32| if to > from { (from + rate).min(to) } else { (from - rate).max(to) };
        let slowing = if pose == 1 && seen.flags & THRUST_BRAKE != 0 { 1.0 } else { 0.0 };
        if first {
            (self.air, self.slump, self.brake) = (aloft, lying, slowing);
        } else {
            self.air = toward_at(self.air, aloft, dt / if aloft > self.air { AIR_SECONDS } else { LAND_SECONDS });
            self.slump = toward_at(self.slump, lying, dt / SLUMP_SECONDS);
            self.brake = toward_at(self.brake, slowing, dt / BRAKE_SECONDS[usize::from(slowing < self.brake)]);
        }
        // Its limbs trail the hull's turn: what it starts turning by is taken off how fast they turn with
        // it, and a spring brings them back after it. When it stops dead, landing, they swing on.
        let turned = self.turned.map(|before| angle_of(times(undone(before), seen.rotation)));
        self.turned = Some(seen.rotation);
        match turned {
            Some(turned) if dt > 1e-4 && length(turned) <= SPIN_JUMP => {
                let raw = turned.map(|c| c / dt);
                let spin: [f32; 3] = std::array::from_fn(|k| self.spin[k] + (raw[k] - self.spin[k]) * (dt * 20.0).min(1.0));
                let step = dt.min(0.05);
                self.lag_rate = std::array::from_fn(|k| self.lag_rate[k] - (LAG_SPRING * self.lag[k] + LAG_DAMP * self.lag_rate[k]) * step - (spin[k] - self.spin[k]));
                self.spin = spin;
                self.lag = std::array::from_fn(|k| self.lag[k] + self.lag_rate[k] * step);
                let behind = length(self.lag);
                if behind > LAG_MOST {
                    let way = self.lag.map(|c| c / behind);
                    let outward = dot(self.lag_rate, way).max(0.0);
                    self.lag = way.map(|c| c * LAG_MOST);
                    self.lag_rate = std::array::from_fn(|k| self.lag_rate[k] - way[k] * outward);
                }
            }
            Some(_) if dt <= 1e-4 => {}
            _ => (self.spin, self.lag, self.lag_rate) = ([0.0; 3], [0.0; 3], [0.0; 3]),
        }
        let hip = |side: usize| [if side == 0 { -SKUA_HIP[0] } else { SKUA_HIP[0] }, SKUA_HIP[1], SKUA_HIP[2]];
        // The ground under each hip, in the world, and where its foot best stands: further out, its
        // legs splayed.
        let under = |at: [f32; 3]| -> [f64; 2] {
            let under = rotate(seen.rotation, at);
            [seen.position[0] + f64::from(under[0]), seen.position[2] + f64::from(under[2])]
        };
        let hips: [[f64; 2]; 2] = std::array::from_fn(|side| under(hip(side)));
        let stances: [[f64; 2]; 2] = std::array::from_fn(|side| under([if side == 0 { -SKUA_FOOT_HALF } else { SKUA_FOOT_HALF }, 0.0, SKUA_HIP[2]]));
        let apart = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) as f32;
        let mut down = [false; 2];
        let pace = ((speed - SKUA_WALK_SPEED) / (SKUA_RUN_SPEED - SKUA_WALK_SPEED)).clamp(0.0, 1.0);
        // It walks while it stands on its feet, not once it has gone limp.
        if standing && amount > 0.5 && self.slump < 0.5 {
            let feet = self.feet.get_or_insert_with(|| stances.map(|at| Foot { at, from: at, ..Foot::default() }));
            // A stride as long as its speed asks for, the time a foot is in the air for in it, and how far
            // ahead of its hip a foot is put down so that it is as far behind when it is next lifted.
            // Running, the stride is longer and a foot is in the air for more than half of it.
            let stride_seconds = 2.0 * (SKUA_STRIDE + (SKUA_RUN_STRIDE - SKUA_STRIDE) * pace) / speed.max(STRIDE_SPEED);
            let swing = ((SWING_SHARE + (RUN_SWING_SHARE - SWING_SHARE) * pace) * stride_seconds).clamp(SWING_SECONDS[0], SWING_SECONDS[1]);
            let stance = (stride_seconds - swing).max(0.0);
            let way = if speed > 0.2 { self.velocity.map(|v| v / speed) } else { [0.0; 2] };
            let lead = 0.5 * speed * stance;
            let ahead = |side: usize, seconds: f32| -> [f64; 2] { std::array::from_fn(|k| stances[side][k] + f64::from(self.velocity[k] * seconds + way[k] * lead)) };
            for (side, foot) in feet.iter_mut().enumerate() {
                let Some(progress) = foot.step else {
                    foot.planted += dt;
                    // A foot left out of its leg's reach (the hull was put somewhere else) is under it again.
                    if apart(foot.at, stances[side]) > 1.5 * SKUA_STRIDE {
                        foot.at = stances[side];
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
                let behind = (0..2).map(|k| (stances[other][k] - feet[other].at[k]) as f32 * way[k]).sum::<f32>();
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
        // Slowing on its thrusters it holds them out too.
        let spread = if self.feet.is_some() { (speed / SKUA_WALK_SPEED).min(1.0) } else { slowing };
        self.spread += (spread - self.spread) * (dt * 6.0).min(1.0);
        if self.shots.is_some_and(|shots| shots != seen.shots) {
            self.armed = RAISED_SECONDS;
        }
        self.shots = Some(seen.shots);
        self.raise = if self.armed > 0.0 { (self.raise + dt / RAISE_SECONDS).min(1.0) } else { (self.raise - dt / LOWER_SECONDS).max(0.0) };
        self.armed = (self.armed - dt).max(0.0);

        // Each leg's joints in the other form: the hip, and the knee and ankle bent to where its foot is,
        // within what its joints allow.
        let down_way = rotate(unturn, [0.0, -1.0, 0.0]);
        let toes: [f32; 2] = std::array::from_fn(|side| self.feet.map_or(0.0, |feet| feet[side].toe));
        // How far below the middle of the hull, along the world's down, the ground is where it is drawn.
        let floor = if standing { seen.drop + self.sink } else { f32::INFINITY };
        // In the air its legs trail the way it flies, and reach for the ground as it falls.
        let flying = rotate(unturn, [self.velocity[0], 0.0, self.velocity[1]]);
        let trail = AIR_TRAIL * (-flying[2] / SKUA_JET_SPEED).clamp(-1.0, 1.0);
        let sway = AIR_SWAY * (flying[0] / SKUA_JET_SPEED).clamp(-1.0, 1.0);
        let falling = smooth(AIR_FALL_SPEED[0], AIR_FALL_SPEED[1], -self.climb);
        let (air, slump) = (smooth(0.0, 1.0, self.air), smooth(0.0, 1.0, self.slump));
        // Slowing on its thrusters its legs are thrown out the way it flies, in the hull's frame: ahead,
        // unless it is hardly moving over the ground.
        let brake = smooth(0.0, 1.0, self.brake) * (1.0 - slump);
        let ahead = if length(flying) > 1.0 { unit(flying) } else { [0.0, 0.0, -1.0] };
        let kick = unit(std::array::from_fn(|k| down_way[k] * BRAKE_SWING.cos() + ahead[k] * BRAKE_SWING.sin()));
        // Its soles face the ground, and the way its legs point as it slows.
        let sole_way = unit(mix(down_way, kick, brake));
        // Only the robot's limbs give: the jet's, and those of one folding, are locked.
        let hung = smooth(0.85, 1.0, amount);
        let trailing = turn_of(self.lag.map(|c| c * air.max(slump) * hung));
        let mut legs = [[[0.0_f32; 3]; 3]; 2];
        for (side, leg) in legs.iter_mut().enumerate() {
            let hip = hip(side);
            let out = if side == 0 { -1.0 } else { 1.0 };
            let aloft = {
                let share = AIR_REACH - AIR_STAGGER * side as f32 + (AIR_REACH_FALLING - AIR_REACH) * falling;
                let hang = unit(std::array::from_fn(|k| down_way[k] + if k == 0 { out * AIR_SPLAY } else { 0.0 }));
                let hang = about([0.0, 0.0, 1.0], -sway, about([1.0, 0.0, 0.0], -trail, hang));
                std::array::from_fn(|k| hip[k] + hang[k] * reach * share)
            };
            // Where its foot stands on the world's ground, or where it best stands before it walks; in the
            // air, where it last stood.
            let stood = standing.then(|| {
                let (at, lift) = self.feet.map_or((stances[side], 0.0), |feet| (feet[side].at, feet[side].lift));
                rotate(unturn, [(at[0] - seen.position[0]) as f32, -seen.drop - self.sink + FOOT_PAD + lift, (at[1] - seen.position[2]) as f32])
            });
            if stood.is_some() {
                self.held[side] = stood;
            }
            let ankle = mix(stood.or(self.held[side]).unwrap_or(aloft), aloft, air);
            let thrown: [f32; 3] = std::array::from_fn(|k| hip[k] + (kick[k] + if k == 0 { out * AIR_SPLAY } else { 0.0 }) * reach * (BRAKE_REACH - AIR_STAGGER * side as f32));
            let ankle = mix(ankle, thrown, brake);
            let ankle = mix(ankle, limp(side, hip, down_way), slump);
            // Off its feet they trail the hull's turn and swing on after it.
            let ankle = reached_from(hip, rotate(trailing, sub(ankle, hip)), 1.0);
            // A foot is never put into the ground: it comes straight up out of it.
            let below = dot(ankle, down_way) - (floor - FOOT_PAD);
            let ankle = if below > 0.0 { std::array::from_fn(|k| ankle[k] - down_way[k] * below) } else { ankle };
            let bent = |ankle: [f32; 3]| {
                let (knee, ankle) = bend(hip, ankle, SKUA_THIGH, SKUA_SHIN, [0.0, 0.0, -1.0]);
                limited(side, hip, knee, ankle)
            };
            let [mut knee, mut ankle] = bent(ankle);
            // A knee bent down to the ground straightens as it comes to it, the leg lying along the ground
            // the way it lies limp.
            let into = dot(knee, down_way) - (floor - KNEE_PAD);
            let wanted = smooth(-KNEE_PAD, KNEE_PAD, into);
            self.straight[side] = if first { wanted } else { toward_at(self.straight[side], wanted, dt / STRAIGHTEN_SECONDS) };
            if self.straight[side] > 0.0 {
                let lies = unit(sub(limp(side, hip, down_way), hip));
                let way = kept_up(lies, down_way, (floor - FOOT_PAD - dot(hip, down_way)) / (STRAIGHT * reach), lies);
                let [straight_knee, straight_ankle] = bent(std::array::from_fn(|k| hip[k] + way[k] * STRAIGHT * reach));
                let share = smooth(0.0, 1.0, self.straight[side]);
                [knee, ankle] = limited(side, hip, mix(knee, straight_knee, share), mix(ankle, straight_ankle, share));
            }
            *leg = [hip, knee, ankle];
        }
        let about_x = |angle: f32| [(angle * 0.5).sin(), 0.0, 0.0, (angle * 0.5).cos()];
        let about_z = |angle: f32| [0.0, 0.0, (angle * 0.5).sin(), (angle * 0.5).cos()];

        let [yaw, pitch] = seen.aim.map(|angle| angle * amount);
        let yaw = yaw + TWIST * self.swing * amount;
        // Its arms trail the hull's turn too, and going over they reach for the ground, no further than
        // keeps its hands off it.
        let gave = turn_of(self.lag.map(|c| c * hung));
        let braces: [[f32; 4]; 2] = std::array::from_fn(|side| {
            let shoulder = rig.shoulder(side);
            let reach = length(sub(rig.elbow(side), shoulder)) + SKUA_ARM_LENGTH;
            let target = kept_up(toward([0.0, -1.0, 0.0], down_way, BRACE), down_way, (floor - HAND_PAD - dot(shoulder, down_way)) / reach, [0.0, -1.0, 0.0]);
            slerp(NO_TURN, braced(side, target), bracing * hung)
        });
        out.clear();
        out.extend(rig.nodes.iter().map(|node| {
            let t = smooth(node.window[0], node.window[1], amount);
            if let Some((side, bone)) = node.leg {
                let [hip, knee, ankle] = legs[side];
                // Jointed all the way: each bone swings down part of the way to where it is bent to, under
                // the body, and hangs from the end of the one before.
                let thigh = along(swung(std::array::from_fn(|k| knee[k] - hip[k]), t));
                let root = mix(rig.joint(side, Bone::Thigh), hip, t);
                let reached = |from: [f32; 3], turn: [f32; 4], length: f32| -> [f32; 3] {
                    let way = rotate(turn, [0.0, 0.0, 1.0]);
                    std::array::from_fn(|k| from[k] + way[k] * length)
                };
                let joint = reached(root, thigh, SKUA_THIGH);
                // A foot its shin would swing down into the ground stands on it instead, and slides
                // along it to where it is put down.
                let mut way = swung(sub(ankle, knee), t);
                let shin_length = SKUA_SHIN - FOOT_RETRACT * (1.0 - t);
                // It turns its sole to the ground over the first half of the legs' swing; tilted, its
                // corner reaches lower than its sole.
                let soled = (2.0 * t).min(1.0);
                let reach_down = FOOT_PAD + FOOT_HALF_WIDTH * ((1.0 - soled) * std::f32::consts::FRAC_PI_2).sin();
                // Not as the jet: its legs lie locked along it, however low it flies or banks.
                let kept = kept_up(way, down_way, (floor - reach_down - dot(joint, down_way)) / shin_length, rotate(thigh, [0.0, 0.0, 1.0]));
                way = unit(mix(way, kept, smooth(0.0, 0.25, t)));
                // Its knee and ankle bend no further than they can once its legs are down; before that they
                // lie along the jet, well past what they allow standing.
                let allowed = smooth(0.8, 1.0, t);
                if allowed > 0.0 {
                    way = unit(mix(way, knee_limited(rotate(thigh, [0.0, 0.0, 1.0]), way), allowed));
                }
                let shin = along(way);
                return match bone {
                    Bone::Thigh => Placed { at: root, turn: thigh },
                    Bone::Shin => Placed { at: joint, turn: shin },
                    // The foot's sole faces the world's ground, but for its toes' tip as it steps, and the
                    // way its leg is thrown as its thrusters slow it.
                    Bone::Foot => {
                        let sole = slerp(NO_TURN, times(about_x(toes[side]), along(sole_way)), soled);
                        Placed { at: reached(joint, shin, shin_length), turn: slerp(sole, ankle_limited(shin, sole), allowed) }
                    }
                };
            }
            let Some(&other) = node.keys.last() else { return node.rest };
            // The model eases each part along its way itself: it goes evenly through its poses.
            let through = ((amount - node.window[0]) / (node.window[1] - node.window[0]).max(1e-6)).clamp(0.0, 1.0);
            let mut placed = along_keys(&node.keys, through);
            if let Some((side, limb)) = node.arm {
                // An arm hangs from its shoulder and swings against the leg under it; the gun arm's
                // forearm comes up level and tips to where its cannon aims.
                let raised = if side == GUN_ARM { self.raise * (1.0 - bracing) } else { 0.0 };
                let hang = hung * (1.0 - raised);
                // Running, it pumps them further, its forearms held up.
                let swing = ARM_SWING * (1.0 + (RUN_ARM_SWING - 1.0) * self.run) * self.swing * if side == GUN_ARM { 1.0 } else { -1.0 };
                let held = FOREARM_HANG + (RUN_FOREARM - FOREARM_HANG) * self.run;
                let held = held + (BRACE_ELBOW - held) * bracing;
                // Going, it holds them out from its sides, each its own way.
                let out = (ARM_OUT + (RUN_ARM_OUT - ARM_OUT) * self.run) * self.spread * hang * if side == GUN_ARM { 1.0 } else { -1.0 };
                let swung = times(gave, times(braces[side], times(about_z(out), about_x(swing * hang))));
                match limb {
                    Limb::Upper => placed.turn = times(swung, placed.turn),
                    Limb::Fore => {
                        let shoulder = rig.shoulder(side);
                        let arm: [f32; 3] = std::array::from_fn(|k| other.at[k] - shoulder[k]);
                        let now = rotate(swung, arm);
                        placed.at = std::array::from_fn(|k| placed.at[k] + now[k] - arm[k]);
                        let droop = held - std::f32::consts::FRAC_PI_2 + swing * (1.0 + ELBOW_SWING * f32::from(u8::from(swing > 0.0)));
                        placed.turn = times(about_z(out), times(about_x(droop * hang), times(placed.turn, about_x(pitch * raised))));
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

    /// How far over the ground the robot's hull stands, on its legs' springs as the server has it.
    fn stand() -> f32 {
        let gait = vehicle_def(KIND_SKUA_ROBOT).spec.gait.unwrap();
        SKUA_LEG_LENGTH + SKUA_ROBOT_HALF_EXTENTS[1] - CAR_GRAVITY / gait.spring
    }

    fn seen(kind: u8) -> Seen {
        Seen { kind, position: [0.0, 6.0, 0.0], rotation: NO_TURN, drop: stand(), aim: [0.0; 2], shots: 0, flags: 0 }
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
        // The legs' bones are as long as the game bends them, but for the feet slid up into the shins.
        for side in 0..2 {
            let [hip, knee, ankle] = [Bone::Thigh, Bone::Shin, Bone::Foot].map(|bone| rig.joint(side, bone));
            assert!((knee[2] - hip[2] - SKUA_THIGH).abs() < 1e-3 && (ankle[2] - knee[2] - (SKUA_SHIN - FOOT_RETRACT)).abs() < 1e-3, "{hip:?} {knee:?} {ankle:?}");
        }
        // The forearms are where each form's guns fire from.
        let pod = rig.nodes.iter().find(|node| node.name == "pod_R").unwrap();
        assert!(near([pod.rest.at[0], pod.rest.at[1], pod.rest.at[2] - SKUA_ARM_LENGTH], SKUA_GUN_PIVOTS[1], 1e-3), "the jet's muzzle: {:?}", pod.rest.at);
        let up = pod.keys.last().unwrap().at;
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
            let same = (0..4).all(|k| (placed.turn[k] - node.rest.turn[k]).abs() < 1e-4);
            assert!(near(placed.at, node.rest.at, 1e-4) && same, "{}: {placed:?}", node.name);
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
            let wide = if side == 0 { -SKUA_FOOT_HALF } else { SKUA_FOOT_HALF };
            assert!(near(foot.at, [wide, -seen(KIND_SKUA_ROBOT).drop + FOOT_PAD, 0.0], 0.02), "its ankle is over the ground wider than its hip: {foot:?}");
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
        let lean = |name: &str, out: &[Placed]| 2.0 * part(&rig, out, name).turn[3].abs().min(1.0).acos();
        for tenth in 1..=5 {
            let told = folder.frame(&rig, &seen(KIND_SKUA_ROBOT), step, &mut out);
            assert!(!told.began);
            // The parts take turns: its arms are out from between its nacelles before its legs swing down.
            if tenth == 3 {
                let (pod, thigh) = (part(&rig, &out, "pod_R").at, lean("thigh_R", &out));
                assert!(pod[0] > 2.5 && pod[1] < -1.5 && thigh < 0.05, "its forearm is out under the nacelle at {pod:?}, its thigh turned {thigh}");
            }
            // Each shin hangs from the end of its thigh, and each foot slides out of the end of its shin.
            for label in ["L", "R"] {
                let [thigh, shin, foot] = ["thigh", "shin", "foot"].map(|bone| *part(&rig, &out, &format!("{bone}_{label}")));
                let length = |a: [f32; 3], b: [f32; 3]| (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>().sqrt();
                let slid = length(shin.at, foot.at);
                assert!((length(thigh.at, shin.at) - SKUA_THIGH).abs() < 1e-3 && (SKUA_SHIN - FOOT_RETRACT - 1e-3..SKUA_SHIN + 1e-3).contains(&slid), "{slid}");
            }
        }
        assert!((folder.amount().unwrap() - 0.5).abs() < 1e-3, "half way after half its seconds");
        // Half way its legs are swinging down under it, and its chest has barely begun to stand.
        assert!(lean("thigh_R", &out) > 0.5 && lean("nose", &out) < 0.3, "{} {}", lean("thigh_R", &out), lean("nose", &out));
        // Folded back from there, it takes as long to undo what it had done.
        let told = folder.frame(&rig, &seen(KIND_SKUA), step, &mut out);
        assert!(told.began && (told.amount - 0.4).abs() < 1e-3, "{told:?}");
        for _ in 0..4 {
            folder.frame(&rig, &seen(KIND_SKUA), step, &mut out);
        }
        assert_eq!(folder.amount(), Some(0.0));
    }

    /// Every frame of a fold from the jet on the ground, as `writes_the_skua_poses_for_the_model_check`
    /// has the hull rise on its legs, each given to `each` with how far into the fold it is.
    fn folding(rig: &Rig, mut each: impl FnMut(f32, &[Placed])) {
        let (mut folder, mut out) = (Folder::default(), Vec::new());
        let mut at = Seen { drop: 1.65, ..seen(KIND_SKUA) };
        folder.frame(rig, &at, 1.0 / 60.0, &mut out);
        at.kind = KIND_SKUA_ROBOT;
        while folder.amount().is_none_or(|amount| amount < 1.0) {
            at.drop = (1.45 + (stand() - 1.45) * folder.amount().unwrap_or(0.0)).clamp(1.65, stand());
            let told = folder.frame(rig, &at, 1.0 / 60.0, &mut out);
            each(told.amount, &out);
        }
    }

    #[test]
    fn the_forearms_stay_on_their_elbows_through_the_fold() {
        let rig = rig();
        // Where a part is in the frame of the one it hangs from.
        let held = |out: &[Placed], parent: &str, child: &str| {
            let (parent, child) = (part(&rig, out, parent), part(&rig, out, child));
            rotate(undone(parent.turn), std::array::from_fn(|k| child.at[k] - parent.at[k]))
        };
        let pairs = [("arm_L", "pod_L"), ("arm_R", "pod_R")];
        let built: Vec<[f32; 3]> = {
            let mut out = Vec::new();
            Folder::default().frame(&rig, &seen(KIND_SKUA), 0.016, &mut out);
            pairs.iter().map(|&(parent, child)| held(&out, parent, child)).collect()
        };
        let mut frames = 0;
        folding(&rig, |amount, out| {
            for (&(parent, child), built) in pairs.iter().zip(&built) {
                let now = held(out, parent, child);
                assert!(near(now, *built, 0.03), "{child} came off {parent} at {amount}: {now:?} against {built:?}");
            }
            frames += 1;
        });
        assert!(frames > 100, "{frames}");
    }

    #[test]
    fn its_arms_drop_out_from_between_its_legs_and_climb_round_the_outside_of_its_body() {
        let rig = rig();
        let shoulder_up = rig.shoulder(1)[1];
        let (mut lowest, mut climbed) = (f32::MAX, 0);
        folding(&rig, |_, out| {
            let (shoulder, elbow) = (part(&rig, out, "arm_R").at, part(&rig, out, "pod_R").at);
            // While it is still between the nacelles it only goes down, out of them.
            if shoulder[0] < 1.0 {
                assert!(shoulder[2] > 2.7, "it goes straight down first: {shoulder:?}");
            }
            lowest = lowest.min(shoulder[1]);
            // On its way up from under the hull to its shoulder it is out beyond the jet's back, 2.5 m
            // either side of the middle, and ahead of its wings.
            if (-0.5..shoulder_up - 0.5).contains(&shoulder[1]) && lowest < -1.5 {
                assert!(shoulder[0] > 2.5 && elbow[0] > 2.5 && shoulder[2] < -1.5, "{shoulder:?} {elbow:?}");
                climbed += 1;
            }
        });
        assert!(lowest < -1.5 && climbed > 5, "{lowest} {climbed}");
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
            let under = rotate(at.rotation, [side * SKUA_FOOT_HALF, 0.0, 0.0]);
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
        // A foot further out sweeps further round, so how far it lags is measured against that.
        assert!(furthest < SKUA_FOOT_HALF, "neither foot is left behind: {furthest}");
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
        // In the air it is drawn where it is again.
        at.drop = f32::INFINITY;
        let mut told = Told::default();
        for _ in 0..60 {
            told = folder.frame(&rig, &at, 1.0 / 60.0, &mut out);
        }
        assert!(told.lift.abs() < 0.01 && told.feet == [false; 2], "{told:?}");
    }

    #[test]
    fn its_legs_ease_into_the_jet_pose_and_back_onto_its_feet() {
        let (rig, mut folder, mut at) = standing();
        let feet = |out: &[Placed]| [part(&rig, out, "foot_L").at, part(&rig, out, "foot_R").at];
        let mut out = Vec::new();
        folder.frame(&rig, &at, 1.0 / 60.0, &mut out);
        let (mut was, mut fastest) = (feet(&out), 0.0_f32);
        // Off the ground and flying forward at 15 m/s: no foot jumps from one frame to the next.
        at.drop = f32::INFINITY;
        walk(&rig, &mut folder, &mut at, 15.0, 40, |_, _, out, _| {
            let now = feet(out);
            fastest = fastest.max((0..2).map(|side| length(sub(now[side], was[side]))).fold(0.0, f32::max));
            was = now;
        });
        assert!(fastest < 0.2, "its feet move at most {fastest} m a frame");
        walk(&rig, &mut folder, &mut at, 15.0, 1, |_, _, out, _| {
            for label in ["L", "R"] {
                let [thigh, shin, foot] = ["thigh", "shin", "foot"].map(|bone| *part(&rig, out, &format!("{bone}_{label}")));
                let bent = knee_bend(rotate(thigh.turn, [0.0, 0.0, 1.0]), rotate(shin.turn, [0.0, 0.0, 1.0]));
                assert!(bent > 0.4, "its {label} knee is bent {bent}");
                assert!(foot.at[2] > thigh.at[2] + 0.5, "and its foot trails its hip: {foot:?} {thigh:?}");
            }
        });
        // Down again, within a fifth of a second its legs reach the feet it walks on.
        at.drop = stand();
        walk(&rig, &mut folder, &mut at, 0.0, 12, |_, _, _, _| {});
        walk(&rig, &mut folder, &mut at, 0.0, 1, |folder, at, out, _| {
            let walking = folder.feet.unwrap();
            for (side, foot) in feet(out).into_iter().enumerate() {
                assert!((foot[1] - (-at.drop - folder.sink + FOOT_PAD + walking[side].lift)).abs() < 0.05, "on its feet: {foot:?}");
            }
        });
    }

    #[test]
    fn slowing_on_its_thrusters_it_throws_its_legs_out_ahead_soles_first_and_trails_them_again_after() {
        let (rig, mut folder, mut at) = standing();
        let feet = |out: &[Placed]| [part(&rig, out, "foot_L").at, part(&rig, out, "foot_R").at];
        let mut out = Vec::new();
        folder.frame(&rig, &at, 1.0 / 60.0, &mut out);
        // In the air and flying fast, its thrusters not yet lit: its legs trail.
        at.drop = f32::INFINITY;
        walk(&rig, &mut folder, &mut at, 60.0, 40, |_, _, _, _| {});
        let (mut was, mut fastest) = (feet(&out), 0.0_f32);
        walk(&rig, &mut folder, &mut at, 60.0, 1, |_, _, out, _| was = feet(out));
        assert!(was.iter().all(|foot| foot[2] > SKUA_HIP[2] + 0.5), "trailing: {was:?}");
        // They light: its legs swing out ahead without a jump, and stay there.
        at.flags = THRUST_BRAKE;
        walk(&rig, &mut folder, &mut at, 60.0, 40, |_, _, out, _| {
            let now = feet(out);
            fastest = fastest.max((0..2).map(|side| length(sub(now[side], was[side]))).fold(0.0, f32::max));
            was = now;
        });
        assert!(fastest < 0.6, "its feet move at most {fastest} m a frame");
        walk(&rig, &mut folder, &mut at, 60.0, 1, |_, _, out, _| {
            for (side, label) in ["L", "R"].into_iter().enumerate() {
                let [thigh, shin, foot] = ["thigh", "shin", "foot"].map(|bone| *part(&rig, out, &format!("{bone}_{label}")));
                assert!(foot.at[2] < thigh.at[2] - 3.0 && foot.at[1] < thigh.at[1] - 1.0, "its {label} foot is out ahead of its hip and below it: {foot:?} {thigh:?}");
                let sole = rotate(foot.turn, [0.0, 0.0, 1.0]);
                assert!(sole[2] < -0.6 && sole[1] < 0.0, "its {label} sole faces the way it flies: {sole:?}");
                let (upper, lower) = (rotate(thigh.turn, [0.0, 0.0, 1.0]), rotate(shin.turn, [0.0, 0.0, 1.0]));
                assert!(near(hip_limited(side, upper), upper, 1e-3), "its {label} hip goes where it cannot: {upper:?}");
                let bent = knee_bend(upper, lower);
                assert!((KNEE_BEND[0] - 0.01..KNEE_BEND[1] + 0.01).contains(&bent), "its {label} knee is bent {bent}");
                let tipped = 2.0 * (0..4).map(|k| shin.turn[k] * foot.turn[k]).sum::<f32>().abs().min(1.0).acos();
                assert!(tipped < ANKLE + 0.01, "its {label} foot is tipped {tipped} from its shin");
            }
        });
        // Slowed, they go out, and its legs trail it again.
        at.flags = 0;
        walk(&rig, &mut folder, &mut at, 15.0, 60, |_, _, _, _| {});
        walk(&rig, &mut folder, &mut at, 15.0, 1, |_, _, out, _| assert!(feet(out).iter().all(|foot| foot[2] > SKUA_HIP[2] + 0.5), "trailing again: {:?}", feet(out)));
        // The jet's legs lie locked whatever its flags say.
        let mut jet = Folder::default();
        let flying = Seen { kind: KIND_SKUA, drop: f32::INFINITY, ..at };
        jet.frame(&rig, &flying, 1.0 / 60.0, &mut out);
        let locked = out.clone();
        jet.frame(&rig, &Seen { flags: THRUST_BRAKE, ..flying }, 1.0 / 60.0, &mut out);
        assert_eq!(out, locked);
    }

    #[test]
    fn its_joints_stay_within_their_limits_however_it_lies() {
        let quarter = std::f32::consts::FRAC_PI_2;
        let about_x = |angle: f32| [(angle * 0.5).sin(), 0.0, 0.0, (angle * 0.5).cos()];
        let about_z = |angle: f32| [0.0, 0.0, (angle * 0.5).sin(), (angle * 0.5).cos()];
        for (lies, lying) in [("on its front", about_x(-quarter)), ("on its back", about_x(quarter)), ("on its left", about_z(quarter)), ("on its right", about_z(-quarter))] {
            let (rig, mut folder, mut at) = standing();
            let mut out = Vec::new();
            folder.frame(&rig, &at, 1.0 / 60.0, &mut out);
            let mut was = out.clone();
            // It tips over through a second and lies there another, its limbs swinging on as it lands, and
            // none of its parts flips from one way to another on the way.
            for frame in 1..=120 {
                let share = (frame as f32 / 60.0).min(1.0);
                at.rotation = slerp(NO_TURN, lying, share);
                at.drop = stand() + (1.2 - stand()) * share;
                folder.frame(&rig, &at, 1.0 / 60.0, &mut out);
                for (now, before) in out.iter().zip(&was) {
                    assert!(length(sub(now.at, before.at)) < 0.6, "{lies}, frame {frame}, no part jumps: {now:?} from {before:?}");
                }
                was.clone_from(&out);
                for (side, label) in ["L", "R"].into_iter().enumerate() {
                    let [thigh, shin, foot] = ["thigh", "shin", "foot"].map(|bone| *part(&rig, &out, &format!("{bone}_{label}")));
                    let (upper, lower) = (rotate(thigh.turn, [0.0, 0.0, 1.0]), rotate(shin.turn, [0.0, 0.0, 1.0]));
                    assert!(near(hip_limited(side, upper), upper, 1e-3), "{lies}, its {label} hip goes where it cannot: {upper:?}");
                    let bent = knee_bend(upper, lower);
                    assert!((KNEE_BEND[0] - 0.01..KNEE_BEND[1] + 0.01).contains(&bent), "{lies}, its {label} knee is bent {bent}");
                    let tipped = 2.0 * (0..4).map(|k| shin.turn[k] * foot.turn[k]).sum::<f32>().abs().min(1.0).acos();
                    assert!(tipped < ANKLE + 0.01, "{lies}, its {label} foot is tipped {tipped} from its shin");
                    if frame > 90 {
                        let down = rotate(undone(at.rotation), [0.0, -1.0, 0.0]);
                        for (joint, pad) in [(shin.at, KNEE_PAD), (foot.at, FOOT_PAD)] {
                            let below = dot(joint, down) + pad - (at.drop + folder.sink);
                            assert!(below < 0.3, "{lies}, its {label} leg is {below} m into the ground: {joint:?}");
                        }
                    }
                }
            }
            assert!(folder.feet.is_none(), "{lies}, it has stopped walking");
        }
    }

    #[test]
    fn its_arms_reach_for_the_ground_as_it_falls_and_swing_on_when_it_lands() {
        let (rig, mut folder, mut at) = standing();
        let mut out = Vec::new();
        let lying = [0.0, 0.0, (std::f32::consts::FRAC_PI_4).sin(), (std::f32::consts::FRAC_PI_4).cos()];
        // Its left upper arm's way from its shoulder, in the hull's frame.
        let arm = |out: &[Placed]| unit(sub(part(&rig, out, "pod_L").at, part(&rig, out, "arm_L").at));
        folder.frame(&rig, &at, 1.0 / 60.0, &mut out);
        let hanging = arm(&out);
        let mut was = out.clone();
        let mut ways = Vec::new();
        // It goes over to its left through a second, pivoting on its feet, lands and lies there three more.
        for frame in 1..=240 {
            let share = (frame as f32 / 60.0).min(1.0);
            at.rotation = slerp(NO_TURN, lying, share);
            at.drop = (stand() * (share * std::f32::consts::FRAC_PI_2).cos()).max(1.2);
            folder.frame(&rig, &at, 1.0 / 60.0, &mut out);
            for (now, before) in out.iter().zip(&was) {
                // Turning with the hull a leg's foot goes about 0.2 m a frame; one flipping over goes metres.
                assert!(length(sub(now.at, before.at)) < 0.6, "frame {frame}, no part jumps: {now:?} from {before:?}");
            }
            was.clone_from(&out);
            ways.push(arm(&out));
            if frame == 30 {
                // Its left arm, on the side it falls to, swings out that way to meet the ground.
                let reaching = arm(&out);
                assert!(reaching[0] < hanging[0] - 0.3, "going over, its arm reaches out for the ground: {reaching:?}, hanging {hanging:?}");
            }
        }
        let settled = ways[239];
        let off = |way: [f32; 3]| dot(way, settled).clamp(-1.0, 1.0).acos();
        let swung = ways[60..85].iter().map(|&way| off(way)).fold(0.0, f32::max);
        assert!(swung > 0.1, "landing, its arm swings on: {swung} rad");
        assert!(off(ways[180]) < 0.02, "and comes to rest: {} rad off", off(ways[180]));
    }

    #[test]
    fn its_arms_come_out_from_its_body_as_it_walks_and_hang_in_again_when_it_stops() {
        let (rig, mut folder, mut at) = standing();
        let mut out = Vec::new();
        folder.frame(&rig, &at, 1.0 / 60.0, &mut out);
        let still = [part(&rig, &out, "pod_L").at[0], part(&rig, &out, "pod_R").at[0]];
        walk(&rig, &mut folder, &mut at, 8.0, 240, |_, _, _, _| {});
        let (mut left, mut right) = (0.0_f32, 0.0_f32);
        walk(&rig, &mut folder, &mut at, 8.0, 120, |_, _, out, _| {
            left = left.max(still[0] - part(&rig, out, "pod_L").at[0]);
            right = right.max(part(&rig, out, "pod_R").at[0] - still[1]);
        });
        assert!(left > 0.4 && right > 0.4, "each elbow is out from its side: left {left} m, right {right} m");
        walk(&rig, &mut folder, &mut at, 0.0, 300, |_, _, _, _| {});
        folder.frame(&rig, &at, 1.0 / 60.0, &mut out);
        let now = [part(&rig, &out, "pod_L").at[0], part(&rig, &out, "pod_R").at[0]];
        assert!((now[0] - still[0]).abs() < 0.1 && (now[1] - still[1]).abs() < 0.1, "and in again: {now:?} against {still:?}");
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

    /// With `SKUA_POSES=<file>`, writes every part of the model as this draws it through a fold from the
    /// ground and through a run, for `tools/vehicles/build_skua.py --check` to find parts that pass through
    /// one another. The hull rises through the fold on its legs' springs as the server has it: from
    /// landed, 1.65 m over the ground, nearly evenly to where it stands.
    #[test]
    fn writes_the_skua_poses_for_the_model_check() {
        let Ok(path) = std::env::var("SKUA_POSES") else { return };
        let rig = rig();
        let names: Vec<&str> = rig.nodes.iter().map(|node| node.name.as_str()).collect();
        let mut frames = Vec::new();
        let mut keep = |label: String, at: &Seen, told: Told, out: &[Placed], shoot: bool| {
            let parts: Vec<[f32; 7]> = out.iter().map(|placed| [placed.at[0], placed.at[1], placed.at[2], placed.turn[0], placed.turn[1], placed.turn[2], placed.turn[3]]).collect();
            frames.push(serde_json::json!({ "label": label, "ground": -at.drop - told.lift, "parts": parts, "shoot": shoot }));
        };
        let (mut folder, mut out) = (Folder::default(), Vec::new());
        let mut at = Seen { drop: 1.65, ..seen(KIND_SKUA) };
        folder.frame(&rig, &at, 1.0 / 60.0, &mut out);
        at.kind = KIND_SKUA_ROBOT;
        let frames_long = (SKUA_FOLD_SECONDS * 60.0).ceil() as usize + 1;
        for frame in 0..=frames_long {
            let amount = folder.amount().unwrap_or(0.0);
            at.drop = (1.45 + (stand() - 1.45) * amount).clamp(1.65, stand());
            let told = folder.frame(&rig, &at, if frame == 0 { 0.0 } else { 1.0 / 60.0 }, &mut out);
            if frame % 2 == 0 {
                keep(format!("fold {:.2}", told.amount), &at, told, &out, frame % 12 == 0);
            }
        }
        let (rig, mut folder, mut at) = striding();
        for step in 1..=6 {
            walk(&rig, &mut folder, &mut at, 8.0 + f64::from(step), 10, |_, _, _, _| {});
        }
        let mut frame = 0;
        walk(&rig, &mut folder, &mut at, 14.0, 90, |folder, at, out, told| {
            if frame % 3 == 0 {
                keep(format!("run {:+.2}", folder.swing), at, told, out, frame % 15 == 0);
            }
            frame += 1;
        });
        std::fs::write(path, serde_json::json!({ "names": names, "frames": frames }).to_string()).unwrap();
    }

    #[test]
    fn the_jets_limbs_lie_locked_however_it_flies() {
        let rig = rig();
        let mut folder = Folder::default();
        let mut out = Vec::new();
        let mut at = Seen { kind: KIND_SKUA, position: [0.0, 30.0, 0.0], rotation: NO_TURN, drop: f32::INFINITY, aim: [0.0; 2], shots: 0, flags: 0 };
        folder.frame(&rig, &at, 1.0 / 60.0, &mut out);
        let first = out.clone();
        // Rolling and pitching hard, high and then a few metres over the ground.
        for frame in 0..600 {
            let t = frame as f32 / 60.0;
            let (roll, pitch) = ((t * 2.0).sin() * 1.2, (t * 1.3).sin() * 0.6);
            at.rotation = times(turning([0.0, 0.0, 1.0], roll), turning([1.0, 0.0, 0.0], pitch));
            at.position[2] -= 100.0 / 60.0;
            at.drop = if frame < 300 { f32::INFINITY } else { 2.0 + (t * 3.0).sin().abs() * 4.0 };
            folder.frame(&rig, &at, 1.0 / 60.0, &mut out);
            for ((node, now), was) in rig.nodes.iter().zip(&out).zip(&first) {
                let turned = length(angle_of(times(undone(was.turn), now.turn)));
                assert!(length(sub(now.at, was.at)) < 1e-4 && turned < 1e-4, "frame {frame}: its {} moved: {now:?} from {was:?}", node.name);
            }
        }
    }
}
