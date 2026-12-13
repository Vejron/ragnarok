//! A Titan as both clients draw it, and as its pilot moves it, with no drawing in it: its limbs bent
//! to where the server has its fists and feet, its head turned, its arms knocked by the rounds striking
//! them and its gun's fist kicked by the rounds leaving it, its feet coming down and its searchlight
//! (`Animated`), which the Quest calls natively and the browser through `sim-wasm`'s `TitanFrames`
//! (`client/src/render/titan.ts` places its model's nodes where this says). The pilot's hands asking
//! for its fists come in two kinds: a headset's controllers (`fists_from_hands`, the Quest's) and a
//! mouse and keyboard (`Guard`, the browser's, through `sim-wasm`'s `TitanGuard`).

use crate::mounted::MOST_ROUNDS;
use shared::consts::*;
use shared::protocol::{ClientHands, HANDS_GRIP_LEFT, HANDS_GRIP_RIGHT, HANDS_REACH_LEFT, HANDS_REACH_RIGHT};
use shared::quant::to_cm_i16;
use shared::quat::{NO_TURN, about_y, from_axes, rotate, times, undone};
use shared::vehicles::Step;
use shared::vehicles::titan::bend;
use std::f32::consts::{PI, TAU};

/// Where a Titan's limbs are, as one frame draws them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limbs {
    /// The middle of each fist (left, right) in the hull's frame, metres.
    pub fists: [[f32; 3]; 2],
    /// Which hands are closed.
    pub closed: [bool; 2],
    /// The underside of each foot (left, right) from the middle of the hull, metres along the
    /// world's axes: lifted, for the one that is stepping.
    pub soles: [[f32; 3]; 2],
    /// Where it is in its walk.
    pub step: Step,
    /// How its head is turned from its hull, radians: to the left, and up.
    pub head: [f32; 2],
}

/// How high the foot that is stepping is over the ground the server has it over, metres.
fn lift(step: Step, foot: usize) -> f32 {
    match step.swinging() {
        Some((stepping, progress)) if stepping == foot => TITAN_STEP_LIFT * (PI * progress).sin(),
        _ => 0.0,
    }
}

impl Limbs {
    /// As the `titan` component of one drawn between two snapshots has them (`entities::Sampled`):
    /// `field` gives each of its fields by name in the game's units, its fists, feet and head blended
    /// and its grip and step the nearer snapshot's. `steps` is the `step` of the snapshot before and
    /// of the one after, and how far it is drawn from the first to the second, 0..1: the stepping
    /// foot's lift is blended between what each says, so it rises and falls smoothly rather than once
    /// a snapshot.
    pub fn drawn(field: impl Fn(&str) -> f32, steps: (u8, u8, f32)) -> Self {
        let step = Step::from_byte(field("step") as u8);
        let flags = field("flags") as u8;
        let at = |names: [&str; 3]| names.map(&field);
        let soles = [at(["flx", "fly", "flz"]), at(["frx", "fry", "frz"])];
        let (was, now, share) = (Step::from_byte(steps.0), Step::from_byte(steps.1), steps.2);
        let lifted = |foot: usize| lift(was, foot) + (lift(now, foot) - lift(was, foot)) * share;
        Self {
            fists: [at(["lx", "ly", "lz"]), at(["rx", "ry", "rz"])],
            closed: [flags & HANDS_GRIP_LEFT != 0, flags & HANDS_GRIP_RIGHT != 0],
            soles: std::array::from_fn(|foot| [soles[foot][0], soles[foot][1] + lifted(foot), soles[foot][2]]),
            step,
            head: [field("head_yaw"), field("head_pitch")],
        }
    }

    /// Of a Titan the server has said nothing of yet, whose hull is turned by `rotation`: its arms
    /// hang and its legs stand straight under its hips.
    pub fn hanging(rotation: [f32; 4]) -> Self {
        let side = |index: usize| if index == 0 { -1.0 } else { 1.0 };
        Self {
            fists: std::array::from_fn(|index| [side(index) * TITAN_FIST_REST[0], TITAN_FIST_REST[1], TITAN_FIST_REST[2]]),
            closed: [false; 2],
            soles: std::array::from_fn(|index| {
                let [x, _, z] = rotate(rotation, [side(index) * TITAN_FOOT_HALF, -TITAN_HALF_EXTENTS[1], 0.0]);
                [x, -TITAN_RIDE_HEIGHT, z]
            }),
            step: Step::Planted,
            head: [0.0; 2],
        }
    }

    /// `share` of the way from `self` to `to`, which is the newer: what is not a place is `to`'s.
    pub fn towards(&self, to: &Limbs, share: f32) -> Limbs {
        let mix = |a: [f32; 3], b: [f32; 3]| std::array::from_fn(|k| a[k] + (b[k] - a[k]) * share);
        Limbs {
            fists: std::array::from_fn(|index| mix(self.fists[index], to.fists[index])),
            soles: std::array::from_fn(|index| mix(self.soles[index], to.soles[index])),
            head: std::array::from_fn(|axis| self.head[axis] + (to.head[axis] - self.head[axis]) * share),
            ..*to
        }
    }
}

/// The way each of a Titan's feet points, radians about +y: on the ground as it was put down, while
/// the Titan turns over it, and in the air coming round to the way the Titan faces.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Footing {
    pointing: Option<[f32; 2]>,
}

impl Footing {
    /// Takes a frame of a Titan whose hull is turned by `rotation` and whose walk is at `step`,
    /// and says the way each foot points in it.
    pub fn step(&mut self, rotation: [f32; 4], step: Step) -> [f32; 2] {
        let nose = rotate(rotation, [0.0, 0.0, -1.0]);
        let facing = (-nose[0]).atan2(-nose[2]);
        let pointing = self.pointing.get_or_insert([facing; 2]);
        if let Some((foot, progress)) = step.swinging() {
            pointing[foot] += ((facing - pointing[foot] + PI).rem_euclid(TAU) - PI) * progress.clamp(0.0, 1.0);
        }
        *pointing
    }
}

/// A part of the Titan's model (`tools/vehicles/build_titan.py`) that is placed by itself. An arm
/// or a leg is 0 for the left and 1 for the right.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    Torso,
    Head,
    Upper(usize),
    Fore(usize),
    Fist(usize),
    Thigh(usize),
    Shin(usize),
    Foot(usize),
}

/// Where a part is in the hull's frame: the point its node is at, metres, and how it is turned
/// about that point from how the model has it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub part: Part,
    pub at: [f32; 3],
    pub turn: [f32; 4],
}

/// A Titan's parts as its limbs are bent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Posed {
    pub parts: [Placed; 14],
    /// Each elbow (left, right) in the hull's frame, metres: the forearm, and the gun in the right
    /// fist with it, points from there to the fist.
    pub elbows: [[f32; 3]; 2],
}

/// The turn of a part that hangs down its own -y with its front to -z, hung from `from` towards
/// `to` with its back as near `back` as that allows.
fn hang(from: [f32; 3], to: [f32; 3], back: [f32; 3]) -> [f32; 4] {
    let unit = |v: [f32; 3]| {
        let length = v.iter().map(|c| c * c).sum::<f32>().sqrt();
        (length > 1e-4).then(|| v.map(|c| c / length))
    };
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let y = unit(std::array::from_fn(|k| from[k] - to[k])).unwrap_or([0.0, 1.0, 0.0]);
    let across = |v: [f32; 3]| unit(std::array::from_fn(|k| v[k] - y[k] * dot(v, y)));
    let z = across(back).or_else(|| across([0.0, 1.0, 0.0])).unwrap_or([0.0, 0.0, 1.0]);
    let x = [y[1] * z[2] - y[2] * z[1], y[2] * z[0] - y[0] * z[2], y[0] * z[1] - y[1] * z[0]];
    from_axes(x, y, z)
}

/// Where every part of a Titan is, in its hull's frame, for its `limbs`, a hull turned by
/// `rotation` and feet pointing as `footing` says (`Footing::step`).
pub fn posed(limbs: &Limbs, rotation: [f32; 4], footing: [f32; 2]) -> Posed {
    const BACK: [f32; 3] = [0.0, 0.0, 1.0];
    let unturn = undone(rotation);
    let mut parts = [Placed { part: Part::Torso, at: [0.0; 3], turn: NO_TURN }; 14];
    parts[1] = Placed { part: Part::Head, at: TITAN_HEAD_PIVOT, turn: head_turned(limbs.head) };
    let mut elbows = [[0.0; 3]; 2];
    for index in 0..2 {
        let side = if index == 0 { -1.0 } else { 1.0 };
        let mirrored = |[x, y, z]: [f32; 3]| [side * x, y, z];
        // The arm: shoulder to the fist, the elbow out, down and back.
        let shoulder = mirrored(TITAN_SHOULDER);
        let (elbow, end) = bend(shoulder, limbs.fists[index], TITAN_UPPER_ARM_LENGTH, TITAN_FOREARM_LENGTH, mirrored(TITAN_ELBOW_POLE));
        elbows[index] = elbow;
        // The fist goes on along the forearm.
        let on: [f32; 3] = std::array::from_fn(|k| 2.0 * end[k] - elbow[k]);
        // The leg: hip to the ankle over where the foot stands, the knee forward.
        let hip = [side * TITAN_FOOT_HALF, -TITAN_HALF_EXTENTS[1], 0.0];
        let [x, y, z] = limbs.soles[index];
        let ankle = rotate(unturn, [x, y + TITAN_ANKLE_HEIGHT, z]);
        let (knee, foot) = bend(hip, ankle, TITAN_THIGH_LENGTH, TITAN_SHIN_LENGTH, TITAN_KNEE_POLE);
        let limb = [
            Placed { part: Part::Upper(index), at: shoulder, turn: hang(shoulder, elbow, BACK) },
            Placed { part: Part::Fore(index), at: elbow, turn: hang(elbow, end, BACK) },
            Placed { part: Part::Fist(index), at: end, turn: hang(end, on, BACK) },
            Placed { part: Part::Thigh(index), at: hip, turn: hang(hip, knee, BACK) },
            Placed { part: Part::Shin(index), at: knee, turn: hang(knee, foot, BACK) },
            // The foot stays flat on the world's ground.
            Placed { part: Part::Foot(index), at: foot, turn: times(unturn, about_y(footing[index])) },
        ];
        parts[2 + index * 6..8 + index * 6].copy_from_slice(&limb);
    }
    Posed { parts, elbows }
}

/// A head turned by `[yaw, pitch]` from the hull (radians, + left and + up), as a rotation in the
/// hull's frame about `TITAN_HEAD_PIVOT`.
pub fn head_turned([yaw, pitch]: [f32; 2]) -> [f32; 4] {
    times(about_y(yaw), [(pitch * 0.5).sin(), 0.0, 0.0, (pitch * 0.5).cos()])
}

/// How a Titan's head is turned from its hull, `[yaw, pitch]` in radians (+ left, + up), to follow a
/// look along `yaw` and `pitch` in the world from a hull turned by `rotation`: within what its neck
/// allows. The server's `titans::turn_head` turns it the same way.
pub fn head_turn(yaw: f32, pitch: f32, rotation: [f32; 4]) -> [f32; 2] {
    let flat = pitch.cos();
    let look = rotate(undone(rotation), [-yaw.sin() * flat, pitch.sin(), -yaw.cos() * flat]);
    [(-look[0]).atan2(-look[2]).clamp(-TITAN_HEAD_TURN, TITAN_HEAD_TURN), look[1].clamp(-1.0, 1.0).asin().clamp(-TITAN_HEAD_DOWN, TITAN_HEAD_UP)]
}

/// How far ahead of the pilot's eye and below it a Titan's searchlight shines from, metres: out of
/// their view.
pub const LAMP_AHEAD: f32 = 0.9;
pub const LAMP_BELOW: f32 = 0.4;

/// Where a Titan's searchlight shines from and the way it points, in its hull's frame, with its head
/// turned by `head` (a unit quaternion) about `TITAN_HEAD_PIVOT`: from a little ahead of the pilot's
/// eye and below it, the way the head faces.
pub fn searchlight(head: [f32; 4]) -> ([f32; 3], [f32; 3]) {
    let from = [TITAN_EYE[0] - TITAN_HEAD_PIVOT[0], TITAN_EYE[1] - TITAN_HEAD_PIVOT[1] - LAMP_BELOW, TITAN_EYE[2] - TITAN_HEAD_PIVOT[2] - LAMP_AHEAD];
    let turned = rotate(head, from);
    (std::array::from_fn(|k| TITAN_HEAD_PIVOT[k] + turned[k]), rotate(head, [0.0, 0.0, -1.0]))
}

/// How fast a round's blow knocks a Titan's fist from where it is held, m/s for a shell through the
/// forearm.
pub const ARM_KNOCK: f32 = 9.0;
/// How fast a knocked arm swings back, Hz, and how much of each swing is lost.
pub const ARM_SWAY_HZ: f32 = 1.4;
pub const ARM_SWAY_DAMPING: f32 = 0.3;
/// The furthest a fist is knocked from where it is held, metres.
pub const ARM_KNOCK_MOST: f32 = 3.0;
/// How fast a round leaving the gun kicks its fist back along the forearm, m/s.
pub const GUN_KICK: f32 = 6.0;
/// How quickly the barrels come round to the next one after a round, per second: most of the way in
/// a tenth of a second.
pub const BARREL_TURN_RATE: f32 = 25.0;
/// The longest step the arms' spring takes at once, seconds, so that a slow frame does not throw it.
const LONGEST_SWAY: f32 = 0.05;
/// The longest step the head slews by at once, seconds.
const LONGEST_SLEW: f32 = 0.1;

/// Where a Titan's own pilot looks, for the frame drawn: the head's turn from the hull (`head_turn`),
/// and whether it is there at once, as it must be for a pilot looking out of it, or turns as fast as
/// the server turns it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gaze {
    pub turn: [f32; 2],
    pub snap: bool,
}

/// One Titan as it is drawn from frame to frame: what its limbs and head do between the frames the
/// server's word on them is drawn in. Each client keeps one for each Titan it draws.
#[derive(Clone, Copy, Debug, Default)]
pub struct Animated {
    /// The way each foot points.
    pub footing: Footing,
    /// Its walk, for its footfalls and landings.
    pub stomping: Stomping,
    /// How its head is turned from the hull as drawn, `[yaw, pitch]` in radians.
    facing: [f32; 2],
    /// How far each fist (left, right) is knocked from where it is held, by the rounds striking its
    /// arm and leaving its gun, metres in the hull's frame, and how fast, m/s.
    knocked: [[f32; 3]; 2],
    knocking: [[f32; 3]; 2],
    /// How far the barrels are turned about the forearm's line, radians, and how far they are still to
    /// turn.
    barrel_turn: f32,
    barrel_owed: f32,
    /// The gun arm's elbow and fist as the frame before drew them, in the hull's frame: the way the
    /// next round kicks it.
    gun_arm: Option<([f32; 3], [f32; 3])>,
}

/// A Titan as one frame draws it (`Animated::frame`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    /// Every part, in the hull's frame.
    pub posed: Posed,
    /// The middle of each fist (left, right) in the hull's frame, metres, where the arm reaches: the
    /// gun's rounds leave the right one along the forearm.
    pub fists: [[f32; 3]; 2],
    /// Which hands are closed.
    pub closed: [bool; 2],
    /// The underside of each foot (left, right) from the middle of the hull, metres along the world's
    /// axes, where its leg reaches: where it stands, thrusts and wades.
    pub soles: [[f32; 3]; 2],
    /// The feet that came down since the frame before, and a landing out of the air.
    pub stomp: Stomp,
    /// How far the gun's barrels are turned about the forearm's line, radians.
    pub barrels: f32,
    /// How its head is turned from the hull, `[yaw, pitch]` in radians.
    pub head: [f32; 2],
    /// Where its searchlight shines from and the way it points, in the hull's frame (`searchlight`).
    pub lamp: ([f32; 3], [f32; 3]),
}

impl Animated {
    /// A round left its gun: the gun's fist kicked back along its forearm, as the frame before drew
    /// it, and its barrels on to the next, for each of `rounds`, of which at most `MOST_ROUNDS` count
    /// (more is a gap in the count, not a burst).
    pub fn kick(&mut self, rounds: u32) {
        let rounds = rounds.min(u32::from(MOST_ROUNDS));
        if rounds == 0 {
            return;
        }
        let (elbow, fist) = self.gun_arm.unwrap_or(([0.0, -1.0, 0.0], [0.0; 3]));
        let back: [f32; 3] = std::array::from_fn(|k| elbow[k] - fist[k]);
        let length = back.iter().map(|c| c * c).sum::<f32>().sqrt();
        if length > 1e-6 {
            let speed = GUN_KICK * rounds as f32 / length;
            for (knocking, back) in self.knocking[TITAN_GUN_HAND].iter_mut().zip(back) {
                *knocking += back * speed;
            }
        }
        self.barrel_owed += TAU / TITAN_GUN_BARRELS as f32 * rounds as f32;
    }

    /// A round struck arm `arm` (0 left), going along `way` (a unit vector in the hull's frame), with
    /// `strength` (1 a shell through): the arm swings back with the blow, half as far for one by the
    /// shoulder (`upper`) as for one on the forearm or the fist, and comes back.
    pub fn knock(&mut self, arm: usize, upper: bool, way: [f32; 3], strength: f32) {
        let speed = ARM_KNOCK * strength * if upper { 0.5 } else { 1.0 };
        for (knocking, way) in self.knocking[arm].iter_mut().zip(way) {
            *knocking += way * speed;
        }
    }

    /// A frame `seconds` after the one before, of a Titan with its hull `position` and turned by
    /// `rotation`, whose limbs are `limbs` (as `Limbs::drawn` has them, or nothing before the server
    /// has said: then its arms hang and it stands, and it neither steps nor lands), its own pilot
    /// looking as `gaze` says, if they do.
    pub fn frame(&mut self, limbs: Option<&Limbs>, position: [f64; 3], rotation: [f32; 4], seconds: f32, gaze: Option<Gaze>) -> Frame {
        let told = limbs.is_some();
        let mut limbs = limbs.copied().unwrap_or_else(|| Limbs::hanging(rotation));
        // The head: where the server has turned it, or for its own pilot where they look now.
        let (toward, most) = match gaze {
            Some(Gaze { turn, snap: false }) => (turn, TITAN_HEAD_SLEW * seconds.min(LONGEST_SLEW)),
            Some(Gaze { turn, snap: true }) => (turn, f32::INFINITY),
            None => (limbs.head, f32::INFINITY),
        };
        for (facing, toward) in self.facing.iter_mut().zip(toward) {
            *facing += (toward - *facing).clamp(-most, most);
        }
        limbs.head = self.facing;
        // Each fist knocked from where it is held, on a damped spring back to it.
        let dt = seconds.min(LONGEST_SWAY);
        let w = TAU * ARM_SWAY_HZ;
        let held = (1.0 - 2.0 * ARM_SWAY_DAMPING * w * dt).max(0.0);
        for arm in 0..2 {
            let (knocked, knocking) = (&mut self.knocked[arm], &mut self.knocking[arm]);
            for k in 0..3 {
                knocking[k] = (knocking[k] - knocked[k] * w * w * dt) * held;
                knocked[k] += knocking[k] * dt;
            }
            let length = knocked.iter().map(|c| c * c).sum::<f32>().sqrt();
            if length > ARM_KNOCK_MOST {
                *knocked = knocked.map(|c| c * ARM_KNOCK_MOST / length);
            }
            for (fist, knocked) in limbs.fists[arm].iter_mut().zip(*knocked) {
                *fist += knocked;
            }
        }
        let pointing = self.footing.step(rotation, limbs.step);
        let posed = posed(&limbs, rotation, pointing);
        let at = |part: Part| posed.parts.iter().find(|placed| placed.part == part).map_or([0.0; 3], |placed| placed.at);
        let fists = [at(Part::Fist(0)), at(Part::Fist(1))];
        let soles = [0, 1].map(|foot| {
            let [x, y, z] = rotate(rotation, at(Part::Foot(foot)));
            [x, y - TITAN_ANKLE_HEIGHT, z]
        });
        // A Titan the server has said nothing of neither steps nor lands.
        let stomp = if told {
            self.stomping.step(limbs.step, position[1], seconds)
        } else {
            self.stomping = Stomping::default();
            Stomp::default()
        };
        // The barrels come round to the next one, turning about the forearm's line.
        let turn = self.barrel_owed * (1.0 - (-BARREL_TURN_RATE * seconds).exp());
        self.barrel_turn = (self.barrel_turn + turn) % TAU;
        self.barrel_owed -= turn;
        self.gun_arm = Some((posed.elbows[TITAN_GUN_HAND], fists[TITAN_GUN_HAND]));
        Frame { posed, fists, closed: limbs.closed, soles, stomp, barrels: self.barrel_turn, head: self.facing, lamp: searchlight(head_turned(self.facing)) }
    }
}

/// A pilot's arm, shoulder to the middle of the fist round a controller, metres: a little short, so
/// that the Titan's reaches its full length before theirs does.
pub const PILOT_ARM: f32 = 0.6;
/// Where a pilot's shoulders are from their eyes, metres: this far to each side and this far down.
pub const PILOT_SHOULDER_OUT: f32 = 0.19;
pub const PILOT_SHOULDER_DOWN: f32 = 0.22;

/// One of the pilot's hands in a frame, in the headset's space (+x right, +y up).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PilotHand {
    /// Where the controller is, metres, or nothing while it is not tracked.
    pub at: Option<[f32; 3]>,
    /// Its grip is squeezed.
    pub closed: bool,
}

/// What the pilot's hands (left, right) ask of the Titan's fists: each controller, measured from
/// where the pilot's shoulder is taken to be, moves that fist the same way from the Titan's
/// shoulder, as many times further as its arm is longer than theirs. `head` is the pilot's eyes in
/// the headset's space, `facing` the way their body faces there (radians about +y, 0 facing -z),
/// and `to_hull` the turn from that space to the Titan's hull frame.
pub fn fists_from_hands(head: [f32; 3], hands: [PilotHand; 2], facing: f32, to_hull: [f32; 4]) -> ClientHands {
    let scale = TITAN_REACH / PILOT_ARM;
    let right = rotate(about_y(facing), [1.0, 0.0, 0.0]);
    let mut flags = 0;
    let fists: [[i16; 3]; 2] = std::array::from_fn(|index| {
        let Some(at) = hands[index].at else { return [0; 3] };
        let side = if index == 0 { -1.0 } else { 1.0 };
        flags |= [HANDS_REACH_LEFT, HANDS_REACH_RIGHT][index];
        if hands[index].closed {
            flags |= [HANDS_GRIP_LEFT, HANDS_GRIP_RIGHT][index];
        }
        let shoulder = [head[0] + side * PILOT_SHOULDER_OUT * right[0], head[1] - PILOT_SHOULDER_DOWN, head[2] + side * PILOT_SHOULDER_OUT * right[2]];
        let reach = rotate(to_hull, std::array::from_fn(|k| (at[k] - shoulder[k]) * scale));
        let from = [side * TITAN_SHOULDER[0], TITAN_SHOULDER[1], TITAN_SHOULDER[2]];
        std::array::from_fn(|k| to_cm_i16(from[k] + reach[k]))
    });
    let [[lx, ly, lz], [rx, ry, rz]] = fists;
    ClientHands { lx, ly, lz, rx, ry, rz, flags, ..ClientHands::default() }
}

/// How far from its shoulder a fist is held in the guard under mouse and keyboard, metres.
const GUARD: f32 = 11.0;
/// How far either side of the point they reach for the open hands are held, metres: clear of whoever
/// stands there.
const SPREAD: f32 = TITAN_FIST_RADIUS + 0.7;
/// How far over the point it reaches for an open hand's middle is, metres: resting on the ground, not
/// in it.
const HOVER: f32 = 1.2;
/// The least of an arm's direction that is forwards: a fist asked for behind the Titan stays at its
/// side.
const FORWARD: f32 = 0.25;
/// The furthest a fist is asked for from its shoulder, metres: a little past its reach, which the
/// server keeps it to.
const FAR: f32 = TITAN_REACH + 2.0;
/// How many times the gun arm's pose is refined to lay its forearm on the point.
const LAY_ROUNDS: usize = 6;
/// The buttons that close the left and the right fist.
const TRIGGERS: [u32; 2] = [BUTTON_FIRE, BUTTON_ALT];

fn length(v: [f32; 3]) -> f32 {
    v.iter().map(|c| c * c).sum::<f32>().sqrt()
}

/// Where to ask for the fist of the arm from `shoulder` (hull frame, `side` -1 for the left and 1 for
/// the right) for its forearm, from the elbow to the fist, to point at `point`, starting from `start`:
/// the fist a forearm's length on from the elbow towards the point, the elbow where that fist puts it
/// (`bend`), a few times over, kept within the arm's reach as the server keeps it.
pub fn lay_forearm(shoulder: [f32; 3], side: f32, point: [f32; 3], start: [f32; 3]) -> [f32; 3] {
    let pole = [side * TITAN_ELBOW_POLE[0], TITAN_ELBOW_POLE[1], TITAN_ELBOW_POLE[2]];
    let mut fist = start;
    for _ in 0..LAY_ROUNDS {
        let (joint, _) = bend(shoulder, fist, TITAN_UPPER_ARM_LENGTH, TITAN_FOREARM_LENGTH, pole);
        let toward: [f32; 3] = std::array::from_fn(|k| point[k] - joint[k]);
        let far = length(toward);
        if far * far < 1e-6 {
            break;
        }
        fist = std::array::from_fn(|k| joint[k] + toward[k] / far * TITAN_FOREARM_LENGTH);
        let out: [f32; 3] = std::array::from_fn(|k| fist[k] - shoulder[k]);
        let reach = length(out);
        if reach > TITAN_REACH - 0.5 {
            fist = std::array::from_fn(|k| shoulder[k] + out[k] * (TITAN_REACH - 0.5) / reach);
        } else if reach < TITAN_MIN_REACH + 0.5 {
            fist = std::array::from_fn(|k| shoulder[k] + out[k] * (TITAN_MIN_REACH + 0.5) / reach.max(1e-3));
        }
    }
    fist
}

/// What one of a Titan's hands under mouse and keyboard is doing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Mode {
    /// Held up towards what the pilot looks at, open.
    #[default]
    Guard,
    /// Thrown at it, closed.
    Punch,
    /// Reached out beside it and closed on what is there.
    Grip,
}

/// A Titan's fists under mouse and keyboard: what its pilot's look and buttons ask of them each tick,
/// as the `ClientHands` the server takes (VEHICLES-XIV.md). A pilot in a headset sends the same
/// message from their own hands (`fists_from_hands`).
///
/// Both fists are held up in a guard towards what the middle of the screen is on. A click throws that
/// side's fist at it, closed: a punch. Run (Shift) reaches both hands out to it, open, one either side
/// of it, and a click then closes that hand on what is there; let go of Run and it is brought back in,
/// let go of the button and it opens: what it held is put down, or thrown if the arm was swinging.
///
/// The right fist holds the rotary cannon (`TITAN_GUN_HAND`), which fires along the forearm. It is
/// held up with its forearm pointing at the point, so the gun is laid on it; the right button fires it
/// (the server reads the button), Run and the right button throw it as a punch, and it never grips.
#[derive(Clone, Copy, Debug, Default)]
pub struct Guard {
    modes: [Mode; 2],
    /// The buttons held the tick before.
    held: u32,
}

impl Guard {
    /// Back to the guard, for a pilot who has just climbed in.
    pub fn reset(&mut self) {
        *self = Guard::default();
    }

    /// One tick. `aim` is the point in the world the middle of the screen is on, `position` and
    /// `rotation` the Titan's hull as drawn, and `buttons` the pilot's (`BUTTON_*`).
    pub fn step(&mut self, buttons: u32, aim: [f64; 3], position: [f64; 3], rotation: [f32; 4]) -> ClientHands {
        let reaching = buttons & BUTTON_RUN != 0;
        let local = rotate(undone(rotation), std::array::from_fn(|k| (aim[k] - position[k]) as f32));
        let mut flags = HANDS_REACH_LEFT | HANDS_REACH_RIGHT;
        let mut out = [[0.0; 3]; 2];
        for hand in 0..2 {
            let side = if hand == 0 { -1.0 } else { 1.0 };
            let (down, was) = (buttons & TRIGGERS[hand] != 0, self.held & TRIGGERS[hand] != 0);
            let gun = hand == TITAN_GUN_HAND;
            // A click with the hands reached out closes on what is there; without, it throws a punch.
            // The gun hand's click fires its gun instead, and with the hands reached out it is the punch.
            if down && !was {
                self.modes[hand] = match (gun, reaching) {
                    (true, true) | (false, false) => Mode::Punch,
                    (true, false) => Mode::Guard,
                    (false, true) => Mode::Grip,
                };
            } else if !down {
                self.modes[hand] = Mode::Guard;
            }
            let mode = self.modes[hand];
            let shoulder = [side * TITAN_SHOULDER[0], TITAN_SHOULDER[1], TITAN_SHOULDER[2]];
            if gun && mode == Mode::Guard && !reaching {
                // Held up with the gun laid on the point.
                let mut start: [f32; 3] = std::array::from_fn(|k| local[k] - shoulder[k]);
                let far = length(start);
                start[2] = start[2].min(-FORWARD * far);
                let far = length(start);
                let start = std::array::from_fn(|k| shoulder[k] + if far > 0.0 { start[k] * GUARD / far } else { 0.0 });
                out[hand] = lay_forearm(shoulder, side, local, start);
                continue;
            }
            // A punch goes to the point itself; an open or a gripping hand to its own side of it.
            let point = if mode == Mode::Punch { local } else { [local[0] + side * SPREAD, local[1] + HOVER, local[2]] };
            let arm: [f32; 3] = std::array::from_fn(|k| point[k] - shoulder[k]);
            let far = Some(length(arm)).filter(|far| *far > 0.0).unwrap_or(1.0);
            let mut arm = arm.map(|c| c / far);
            if arm[2] > -FORWARD {
                arm[2] = -FORWARD;
                let unit = length(arm);
                arm = arm.map(|c| c / unit);
            }
            let reach = if mode == Mode::Punch || reaching { far.min(FAR) } else { far.min(GUARD) };
            out[hand] = std::array::from_fn(|k| shoulder[k] + arm[k] * reach);
            if mode != Mode::Guard {
                flags |= [HANDS_GRIP_LEFT, HANDS_GRIP_RIGHT][hand];
            }
        }
        self.held = buttons;
        let [[lx, ly, lz], [rx, ry, rz]] = out.map(|fist| fist.map(to_cm_i16));
        ClientHands { lx, ly, lz, rx, ry, rz, flags, ..ClientHands::default() }
    }
}

/// What a Titan's walk did since the frame before: the feet that came down (left, right), and whether
/// it landed out of the air, with how fast it was coming down, m/s.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stomp {
    pub feet: [bool; 2],
    pub landed: Option<f32>,
}

/// One Titan's walk, frame by frame, to tell its footfalls and landings by.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stomping {
    /// Where it was in its walk in the frame before, and how high its hull was, metres.
    was: Option<(Step, f64)>,
    /// How fast it was coming down while off the ground, m/s.
    fall: f32,
}

impl Stomping {
    /// A frame `seconds` after the one before, with the Titan at `step` in its walk and its hull
    /// `height` metres up. A Titan first seen has done nothing.
    pub fn step(&mut self, step: Step, height: f64, seconds: f32) -> Stomp {
        let Some((was, before)) = self.was.replace((step, height)) else { return Stomp::default() };
        let mut stomp = Stomp::default();
        if let Some((foot, _)) = was.swinging() {
            stomp.feet[foot] = step.swinging().is_none_or(|(now, _)| now != foot) && step != Step::Airborne;
        }
        match (was, step) {
            (Step::Airborne, Step::Airborne) if seconds > 0.0 && seconds < 0.25 => self.fall = ((before - height) as f32 / seconds).max(0.0),
            (Step::Airborne, Step::Airborne) => {}
            (Step::Airborne, _) => stomp.landed = Some(std::mem::take(&mut self.fall)),
            _ => self.fall = 0.0,
        }
        stomp
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::quant::from_cm_i16;
    use std::f32::consts::FRAC_PI_2;

    fn near(a: [f32; 3], b: [f32; 3], within: f32) -> bool {
        a.iter().zip(&b).all(|(a, b)| (a - b).abs() < within)
    }

    #[test]
    fn a_foot_comes_down_as_its_step_ends_and_a_landing_out_of_the_air_says_how_fast_it_fell() {
        let mut stomping = Stomping::default();
        assert_eq!(stomping.step(Step::Swinging(0, 0.9), 30.0, 0.011), Stomp::default(), "first seen");
        assert_eq!(stomping.step(Step::Swinging(0, 0.98), 30.0, 0.011), Stomp::default());
        // The left foot down, the weight coming off the right.
        assert_eq!(stomping.step(Step::Shifting(1), 30.0, 0.011).feet, [true, false]);
        assert_eq!(stomping.step(Step::Swinging(1, 0.1), 30.0, 0.011), Stomp::default());
        // Straight from one foot's step into the other's.
        assert_eq!(stomping.step(Step::Swinging(0, 0.0), 30.0, 0.011).feet, [false, true]);
        // A leap takes the foot off the ground: no footfall. Coming down at 20 m/s, then landing.
        assert_eq!(stomping.step(Step::Airborne, 31.0, 0.011), Stomp::default());
        stomping.step(Step::Airborne, 30.0, 0.05);
        let stomp = stomping.step(Step::Planted, 29.5, 0.011);
        assert_eq!(stomp.feet, [false; 2]);
        assert!((stomp.landed.unwrap() - 20.0).abs() < 1e-3, "{stomp:?}");
        assert_eq!(stomping.step(Step::Planted, 29.5, 0.011), Stomp::default(), "once");
    }

    fn placed(posed: &Posed, part: Part) -> Placed {
        *posed.parts.iter().find(|placed| placed.part == part).expect("the part")
    }

    #[test]
    fn a_titan_nobody_has_spoken_of_hangs_its_arms_and_stands_on_bent_knees_with_every_bone_its_own_length() {
        let posed = posed(&Limbs::hanging(NO_TURN), NO_TURN, [0.0; 2]);
        // Each fist is where it hangs, and each bone is as long as it is built.
        for index in 0..2 {
            let side = if index == 0 { -1.0 } else { 1.0 };
            let fist = placed(&posed, Part::Fist(index));
            assert!(near(fist.at, [side * TITAN_FIST_REST[0], TITAN_FIST_REST[1], TITAN_FIST_REST[2]], 1e-3), "{:?}", fist.at);
            let (upper, fore) = (placed(&posed, Part::Upper(index)), placed(&posed, Part::Fore(index)));
            // A bone's own -y, its length long, ends where the next begins.
            let end = |bone: Placed, length: f32| {
                let down = rotate(bone.turn, [0.0, -length, 0.0]);
                std::array::from_fn(|k| bone.at[k] + down[k])
            };
            assert!(near(end(upper, TITAN_UPPER_ARM_LENGTH), fore.at, 1e-3));
            assert!(near(end(fore, TITAN_FOREARM_LENGTH), fist.at, 1e-3));
            // The fist goes on the way the forearm points.
            assert!(near(rotate(fist.turn, [0.0, -1.0, 0.0]), rotate(fore.turn, [0.0, -1.0, 0.0]), 1e-3));
            // It settles into its legs, so its knees are bent, forward: the ankle is over where the
            // foot stands, under the hip.
            let (thigh, shin, foot) = (placed(&posed, Part::Thigh(index)), placed(&posed, Part::Shin(index)), placed(&posed, Part::Foot(index)));
            assert!(near(thigh.at, [side * TITAN_FOOT_HALF, -TITAN_HALF_EXTENTS[1], 0.0], 1e-3));
            assert!(near(end(thigh, TITAN_THIGH_LENGTH), shin.at, 1e-3) && shin.at[2] < -1.0, "{:?}", shin.at);
            assert!(near(end(shin, TITAN_SHIN_LENGTH), foot.at, 1e-3));
            assert!(near(foot.at, [side * TITAN_FOOT_HALF, TITAN_ANKLE_HEIGHT - TITAN_RIDE_HEIGHT, 0.0], 1e-3), "{:?}", foot.at);
            assert_eq!(foot.turn, NO_TURN);
        }
        assert_eq!(placed(&posed, Part::Head).turn, NO_TURN);
    }

    #[test]
    fn a_foot_stays_flat_and_points_as_it_was_put_down_while_the_hull_turns_and_comes_round_as_it_steps() {
        let mut footing = Footing::default();
        assert_eq!(footing.step(NO_TURN, Step::Planted), [0.0; 2]);
        let turned = about_y(0.5);
        let pointing = footing.step(turned, Step::Planted);
        assert_eq!(pointing, [0.0; 2]);
        let posed = posed(&Limbs::hanging(turned), turned, pointing);
        let foot = placed(&posed, Part::Foot(0));
        // In the world the foot still points along -z, and its sole is level.
        assert!(near(rotate(times(turned, foot.turn), [0.0, 0.0, -1.0]), [0.0, 0.0, -1.0], 1e-4));
        // The left foot steps, and at the end of its step points the way the hull faces.
        let pointing = footing.step(turned, Step::Swinging(0, 1.0));
        assert!((pointing[0] - 0.5).abs() < 1e-4 && pointing[1] == 0.0, "{pointing:?}");
    }

    #[test]
    fn a_snapshots_limbs_lift_the_stepping_foot_and_are_blended_towards_the_newer() {
        // A Titan's limbs as one drawn between two snapshots has them, in metres and radians.
        let limbs = Limbs::drawn(|name| match name {
            "lx" => -10.0,
            "ly" => -5.0,
            "lz" => -20.0,
            "rx" => 10.0,
            "fly" | "fry" => -33.0,
            "step" => 51.0,
            "flags" => f32::from(HANDS_GRIP_RIGHT),
            "head_yaw" => 0.5,
            _ => 0.0,
        }, (51, 51, 0.0));
        assert_eq!(limbs.fists[0], [-10.0, -5.0, -20.0]);
        assert_eq!(limbs.closed, [false, true]);
        // Half way through its step the left foot is as high as it goes.
        assert!((limbs.soles[0][1] + 33.0 - TITAN_STEP_LIFT).abs() < 0.01 && limbs.soles[1][1] == -33.0, "{:?}", limbs.soles);
        let half = Limbs::hanging(NO_TURN).towards(&limbs, 0.5);
        assert!((half.fists[0][2] - (TITAN_FIST_REST[2] - 20.0) * 0.5).abs() < 1e-4 && half.closed == [false, true]);
        assert!((half.head[0] - 0.25).abs() < 1e-4);
        // Drawn half way from planted to half way through the step, the foot is half as high.
        let rising = Limbs::drawn(|name| if name == "step" { 51.0 } else { 0.0 }, (0, 51, 0.5));
        assert!((rising.soles[0][1] - TITAN_STEP_LIFT / 2.0).abs() < 0.01, "{:?}", rising.soles);
    }

    #[test]
    fn a_pilots_hand_held_out_ahead_of_its_shoulder_puts_that_fist_as_many_times_further_ahead_of_the_titans() {
        let head = [0.1, 1.6, 0.2];
        // The right hand 0.3 m ahead of the right shoulder and 0.1 m over it; the left not tracked.
        let right = PilotHand { at: Some([head[0] + PILOT_SHOULDER_OUT, head[1] - PILOT_SHOULDER_DOWN + 0.1, head[2] - 0.3]), closed: true };
        let hands = fists_from_hands(head, [PilotHand::default(), right], 0.0, NO_TURN);
        assert_eq!(hands.flags, HANDS_REACH_RIGHT | HANDS_GRIP_RIGHT);
        let scale = TITAN_REACH / PILOT_ARM;
        let fist = [hands.rx, hands.ry, hands.rz].map(from_cm_i16);
        assert!(near(fist, [TITAN_SHOULDER[0], TITAN_SHOULDER[1] + 0.1 * scale, TITAN_SHOULDER[2] - 0.3 * scale], 0.02), "{fist:?}");
        // A pilot who faces the headset's -x, in a space that is a quarter turn to the right of the
        // hull, reaches ahead of the Titan by reaching the way they face.
        let ahead = PilotHand { at: Some([head[0] - 0.3, head[1] - PILOT_SHOULDER_DOWN, head[2] - PILOT_SHOULDER_OUT]), closed: false };
        let hands = fists_from_hands(head, [PilotHand::default(), ahead], FRAC_PI_2, about_y(-FRAC_PI_2));
        let fist = [hands.rx, hands.ry, hands.rz].map(from_cm_i16);
        assert!(near(fist, [TITAN_SHOULDER[0], TITAN_SHOULDER[1], TITAN_SHOULDER[2] - 0.3 * scale], 0.02), "{fist:?}");
    }

    /// A Titan's limbs as the server sends them at rest (the fists hanging, the feet on the ground
    /// under the hips), with `fields` changed, as a snapshot drawn by itself has them.
    fn told(fields: &[(&str, f32)]) -> Limbs {
        Limbs::drawn(
            |name| {
                fields.iter().find(|(field, _)| *field == name).map_or_else(
                    || match name {
                        "lx" => -TITAN_FIST_REST[0],
                        "rx" => TITAN_FIST_REST[0],
                        "ly" | "ry" => TITAN_FIST_REST[1],
                        "lz" | "rz" => TITAN_FIST_REST[2],
                        "flx" => -TITAN_FOOT_HALF,
                        "frx" => TITAN_FOOT_HALF,
                        "fly" | "fry" => -TITAN_RIDE_HEIGHT,
                        _ => 0.0,
                    },
                    |(_, value)| *value,
                )
            },
            {
                let step = fields.iter().find(|(field, _)| *field == "step").map_or(0, |(_, step)| *step as u8);
                (step, step, 0.0)
            },
        )
    }

    /// A Titan standing on the ground, metres.
    const STANDING: [f64; 3] = [100.0, TITAN_RIDE_HEIGHT as f64, -40.0];
    /// A frame's length, seconds.
    const FRAME: f32 = 1.0 / 60.0;

    fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
        length(std::array::from_fn(|k| a[k] - b[k]))
    }

    #[test]
    fn its_head_turns_on_its_neck_to_where_the_server_has_it_and_its_searchlight_shines_from_just_ahead_of_the_eye_the_way_it_faces() {
        let frame = Animated::default().frame(Some(&told(&[("head_yaw", 0.6), ("head_pitch", 0.3)])), STANDING, NO_TURN, FRAME, None);
        let head = placed(&frame.posed, Part::Head);
        assert_eq!(head.at, TITAN_HEAD_PIVOT);
        // + yaw is to the left (-x), + pitch is up.
        let visor = rotate(head.turn, [0.0, 0.0, -1.0]);
        let flat = 0.3f32.cos();
        assert!(near(visor, [-0.6f32.sin() * flat, 0.3f32.sin(), -0.6f32.cos() * flat], 1e-4), "{visor:?}");
        assert_eq!(frame.head, [0.6, 0.3]);
        // The searchlight points where the visor does, from within a couple of metres of the pilot's
        // eye, ahead of it.
        let (at, way) = frame.lamp;
        assert!(near(way, visor, 1e-5), "{way:?}");
        let eye: [f32; 3] = {
            let turned = rotate(head.turn, std::array::from_fn(|k| TITAN_EYE[k] - TITAN_HEAD_PIVOT[k]));
            std::array::from_fn(|k| TITAN_HEAD_PIVOT[k] + turned[k])
        };
        let out: [f32; 3] = std::array::from_fn(|k| at[k] - eye[k]);
        assert!(length(out) < 2.0 && shared::vec3::dot(out, way) > 0.5, "{out:?}");
        // Straight ahead it is just below the eye and ahead of it.
        let (at, way) = searchlight(NO_TURN);
        assert!(near(at, [TITAN_EYE[0], TITAN_EYE[1] - LAMP_BELOW, TITAN_EYE[2] - LAMP_AHEAD], 1e-5) && way == [0.0, 0.0, -1.0], "{at:?}");
    }

    #[test]
    fn its_own_pilots_look_turns_the_head_at_once_or_as_fast_as_the_server_would_within_what_the_neck_allows() {
        // A hull facing 0.7 to the left, and a look 0.4 further left and 0.2 up.
        let hull = about_y(0.7);
        let turn = head_turn(1.1, 0.2, hull);
        assert!((turn[0] - 0.4).abs() < 1e-4 && (turn[1] - 0.2).abs() < 1e-4, "{turn:?}");
        // Looking behind and at its feet, the head stops where the neck does.
        assert_eq!(head_turn(0.7 + 2.5, -1.5, hull), [TITAN_HEAD_TURN, -TITAN_HEAD_DOWN]);
        let mut animated = Animated::default();
        let limbs = told(&[]);
        let frame = animated.frame(Some(&limbs), STANDING, hull, FRAME, Some(Gaze { turn, snap: true }));
        let visor = rotate(times(hull, placed(&frame.posed, Part::Head).turn), [0.0, 0.0, -1.0]);
        assert!(near(visor, [-1.1f32.sin() * 0.2f32.cos(), 0.2f32.sin(), -1.1f32.cos() * 0.2f32.cos()], 1e-4), "{visor:?}");
        // With no word from the pilot the next frame, it is the server's again.
        assert_eq!(animated.frame(Some(&limbs), STANDING, hull, FRAME, None).head, [0.0, 0.0]);
        // Without `snap` it turns no faster than the server turns it.
        let frame = animated.frame(Some(&limbs), STANDING, hull, 0.05, Some(Gaze { turn, snap: false }));
        assert!((frame.head[0] - TITAN_HEAD_SLEW * 0.05).abs() < 1e-5 && (frame.head[1] - 0.2).abs() < 1e-5, "{:?}", frame.head);
        // A long frame turns it no further than a tenth of a second would.
        let mut slow = Animated::default();
        assert!((slow.frame(Some(&limbs), STANDING, hull, 1.0, Some(Gaze { turn: [1.0, 0.0], snap: false })).head[0] - TITAN_HEAD_SLEW * 0.1).abs() < 1e-5);
    }

    #[test]
    fn its_fists_are_where_the_server_has_them_turned_with_its_hull_with_whole_arms_and_the_closed_hand_shown() {
        let hull = about_y(0.7);
        let limbs = told(&[("rx", 8.5), ("ry", 2.0), ("rz", -20.0), ("flags", f32::from(HANDS_GRIP_RIGHT))]);
        let frame = Animated::default().frame(Some(&limbs), STANDING, hull, FRAME, None);
        let (upper, fore, fist) = (placed(&frame.posed, Part::Upper(1)), placed(&frame.posed, Part::Fore(1)), placed(&frame.posed, Part::Fist(1)));
        assert!(near(fist.at, [8.5, 2.0, -20.0], 1e-3) && frame.fists[1] == fist.at, "{:?}", fist.at);
        assert_eq!(upper.at, TITAN_SHOULDER);
        assert!((distance(upper.at, fore.at) - TITAN_UPPER_ARM_LENGTH).abs() < 1e-3);
        assert!((distance(fore.at, fist.at) - TITAN_FOREARM_LENGTH).abs() < 1e-3);
        assert_eq!(fore.at, frame.posed.elbows[1]);
        assert_eq!(frame.closed, [false, true]);
    }

    #[test]
    fn a_fist_asked_for_beyond_its_reach_is_drawn_at_the_end_of_the_arm() {
        let frame = Animated::default().frame(Some(&told(&[("lz", -200.0)])), STANDING, NO_TURN, FRAME, None);
        let shoulder = [-TITAN_SHOULDER[0], TITAN_SHOULDER[1], TITAN_SHOULDER[2]];
        let reach = distance(frame.fists[0], shoulder);
        assert!((reach - (TITAN_UPPER_ARM_LENGTH + TITAN_FOREARM_LENGTH - 0.01)).abs() < 1e-2, "{reach}");
    }

    #[test]
    fn it_stands_on_the_feet_the_server_planted_lifts_the_one_that_steps_and_thuds_when_it_comes_down() {
        let mut animated = Animated::default();
        let frame = animated.frame(Some(&told(&[])), STANDING, NO_TURN, FRAME, None);
        // The ankle is over the sole, and the knee is bent forward of the line from hip to ankle.
        let ankle = placed(&frame.posed, Part::Foot(0)).at;
        assert!(near(ankle, [-TITAN_FOOT_HALF, TITAN_ANKLE_HEIGHT - TITAN_RIDE_HEIGHT, 0.0], 1e-3), "{ankle:?}");
        assert!(placed(&frame.posed, Part::Shin(0)).at[2] < -1.0);
        assert!(near(frame.soles[0], [-TITAN_FOOT_HALF, -TITAN_RIDE_HEIGHT, 0.0], 1e-3), "{:?}", frame.soles);
        assert_eq!(frame.stomp, Stomp::default(), "first seen");
        // The left foot swings ahead, lifted in the middle of its step; the right stays where it is.
        let frame = animated.frame(Some(&told(&[("flz", -4.0), ("step", 51.0)])), STANDING, NO_TURN, FRAME, None);
        assert!(frame.soles[0][1] + TITAN_RIDE_HEIGHT > 0.9 * TITAN_STEP_LIFT, "{:?}", frame.soles);
        assert!((frame.soles[1][1] + TITAN_RIDE_HEIGHT).abs() < 1e-3);
        assert_eq!(frame.stomp, Stomp::default());
        // It comes down: that is a footfall, where it stands.
        let frame = animated.frame(Some(&told(&[("flz", -8.0), ("step", 202.0)])), STANDING, NO_TURN, FRAME, None);
        assert_eq!(frame.stomp.feet, [true, false]);
        assert!(near(frame.soles[0], [-TITAN_FOOT_HALF, -TITAN_RIDE_HEIGHT, -8.0], 1e-3), "{:?}", frame.soles);
    }

    #[test]
    fn a_planted_foot_keeps_pointing_the_way_it_was_put_down_while_the_hull_turns_over_it() {
        let mut animated = Animated::default();
        animated.frame(Some(&told(&[])), STANDING, NO_TURN, FRAME, None);
        // The hull turns a quarter to the left with the right foot at the end of its step.
        let turned = about_y(FRAC_PI_2);
        let frame = animated.frame(Some(&told(&[("step", 200.0)])), STANDING, turned, FRAME, None);
        let pointing = |foot: usize| rotate(times(turned, placed(&frame.posed, Part::Foot(foot)).turn), [0.0, 0.0, -1.0]);
        assert!(near(pointing(0), [0.0, 0.0, -1.0], 1e-3), "{:?}", pointing(0));
        assert!(near(pointing(1), [-1.0, 0.0, 0.0], 1e-3), "{:?}", pointing(1));
        // With no word from the server for a frame, the feet keep pointing as they were.
        let frame = animated.frame(None, STANDING, turned, FRAME, None);
        let pointing = |foot: usize| rotate(times(turned, placed(&frame.posed, Part::Foot(foot)).turn), [0.0, 0.0, -1.0]);
        assert!(near(pointing(0), [0.0, 0.0, -1.0], 1e-3), "{:?}", pointing(0));
    }

    #[test]
    fn its_thrusters_burn_under_its_feet_in_the_air_and_a_hard_landing_says_how_fast_it_came_down_once() {
        let mut animated = Animated::default();
        let hanging = TITAN_RIDE_HEIGHT - 2.0;
        let up = |height: f64| [STANDING[0], STANDING[1] + height, STANDING[2]];
        let flying = told(&[("fly", -hanging), ("fry", -hanging), ("step", 203.0)]);
        let frame = animated.frame(Some(&flying), up(60.0), NO_TURN, FRAME, None);
        // Under each hip, where the feet hang.
        assert!(near(frame.soles[0], [-TITAN_FOOT_HALF, -hanging, 0.0], 1e-3), "{:?}", frame.soles);
        assert!(near(frame.soles[1], [TITAN_FOOT_HALF, -hanging, 0.0], 1e-3), "{:?}", frame.soles);
        // It comes down at 30 m/s and its feet meet the ground.
        for frame in 1..=4 {
            assert_eq!(animated.frame(Some(&flying), up(60.0 - 3.0 * f64::from(frame)), NO_TURN, 0.1, None).stomp, Stomp::default());
        }
        let frame = animated.frame(Some(&told(&[])), STANDING, NO_TURN, 0.1, None);
        assert!((frame.stomp.landed.expect("landed") - 30.0).abs() < 1e-3, "{:?}", frame.stomp);
        let middle = (frame.soles[0][1] + frame.soles[1][1]) * 0.5;
        assert!((STANDING[1] as f32 + middle).abs() < 1e-3, "on the ground: {middle}");
        assert_eq!(animated.frame(Some(&told(&[])), STANDING, NO_TURN, 0.1, None).stomp, Stomp::default(), "once");
        // One whose limbs the server stops telling in the air never lands.
        animated.frame(Some(&flying), up(30.0), NO_TURN, 0.1, None);
        animated.frame(Some(&flying), up(27.0), NO_TURN, 0.1, None);
        assert_eq!(animated.frame(None, STANDING, NO_TURN, 0.1, None).stomp, Stomp::default());
        assert_eq!(animated.frame(Some(&told(&[])), STANDING, NO_TURN, 0.1, None).stomp, Stomp::default(), "seen afresh");
    }

    #[test]
    fn it_hangs_its_arms_until_the_server_says_where_they_are() {
        let frame = Animated::default().frame(None, STANDING, NO_TURN, FRAME, None);
        assert!(near(frame.fists[0], [-TITAN_FIST_REST[0], TITAN_FIST_REST[1], TITAN_FIST_REST[2]], 1e-3), "{:?}", frame.fists);
        assert_eq!(frame.stomp, Stomp::default());
    }

    #[test]
    fn each_round_kicks_the_gun_fist_back_towards_the_elbow_and_turns_the_barrels_on_and_it_swings_home() {
        let mut animated = Animated::default();
        let limbs = told(&[("rx", 8.0), ("ry", 0.0), ("rz", -20.0)]);
        let rest = animated.frame(Some(&limbs), STANDING, NO_TURN, FRAME, None);
        let back: [f32; 3] = {
            let back: [f32; 3] = std::array::from_fn(|k| rest.posed.elbows[1][k] - rest.fists[1][k]);
            back.map(|c| c / length(back))
        };
        animated.kick(1);
        animated.kick(1);
        let mut furthest: f32 = 0.0;
        let mut last = rest;
        for _ in 0..30 {
            last = animated.frame(Some(&limbs), STANDING, NO_TURN, FRAME, None);
            let moved: [f32; 3] = std::array::from_fn(|k| last.fists[1][k] - rest.fists[1][k]);
            furthest = furthest.max(shared::vec3::dot(moved, back));
            // The other fist is not kicked.
            assert!(near(last.fists[0], rest.fists[0], 1e-4));
        }
        assert!((0.2..=ARM_KNOCK_MOST).contains(&furthest), "{furthest}");
        for _ in 0..120 {
            last = animated.frame(Some(&limbs), STANDING, NO_TURN, FRAME, None);
        }
        assert!(distance(last.fists[1], rest.fists[1]) < 0.05, "home again within 2 s: {:?}", last.fists[1]);
        // The barrels came round by two of their three.
        assert!((last.barrels - 2.0 * TAU / 3.0).abs() < 1e-3, "{}", last.barrels);
    }

    #[test]
    fn a_long_gap_in_the_guns_count_kicks_it_as_hard_as_the_most_rounds_a_frame_and_no_harder() {
        let kicked = |rounds: u32| {
            let mut animated = Animated::default();
            let limbs = told(&[("rx", 8.0), ("ry", 0.0), ("rz", -20.0)]);
            let rest = animated.frame(Some(&limbs), STANDING, NO_TURN, FRAME, None);
            animated.kick(rounds);
            let owed = animated.barrel_owed;
            let after = animated.frame(Some(&limbs), STANDING, NO_TURN, FRAME, None);
            (distance(after.fists[1], rest.fists[1]), owed)
        };
        let (most, most_barrels) = kicked(u32::from(MOST_ROUNDS));
        let (gap, gap_barrels) = kicked(75);
        assert!(most > 0.0 && (gap - most).abs() < 1e-5, "75 rounds counted at once kick as {MOST_ROUNDS}: {gap} against {most}");
        assert!((gap_barrels - most_barrels).abs() < 1e-5 && (most_barrels - MOST_ROUNDS as f32 * TAU / TITAN_GUN_BARRELS as f32).abs() < 1e-4, "{gap_barrels} {most_barrels}");
    }

    #[test]
    fn a_round_through_the_forearm_knocks_the_fist_twice_as_far_as_one_by_the_shoulder() {
        let knocked = |upper: bool| {
            let mut animated = Animated::default();
            let limbs = told(&[]);
            let rest = animated.frame(Some(&limbs), STANDING, NO_TURN, FRAME, None);
            animated.knock(0, upper, [1.0, 0.0, 0.0], 0.1);
            let after = animated.frame(Some(&limbs), STANDING, NO_TURN, FRAME, None);
            after.fists[0][0] - rest.fists[0][0]
        };
        let (fore, upper) = (knocked(false), knocked(true));
        assert!(fore > 0.0 && (fore - 2.0 * upper).abs() < 1e-4, "{fore} {upper}");
    }

    /// Where `hands` asks for fist `hand` (0 left), metres in the hull's frame.
    fn asked(hands: &ClientHands, hand: usize) -> [f32; 3] {
        [[hands.lx, hands.ly, hands.lz], [hands.rx, hands.ry, hands.rz]][hand].map(from_cm_i16)
    }

    fn shoulder(hand: usize) -> [f32; 3] {
        [if hand == 0 { -1.0 } else { 1.0 } * TITAN_SHOULDER[0], TITAN_SHOULDER[1], TITAN_SHOULDER[2]]
    }

    /// The Titan's hull under mouse and keyboard, and what its pilot looks at.
    const HULL: [f64; 3] = [0.0, TITAN_RIDE_HEIGHT as f64, 0.0];
    const AIM: [f64; 3] = [3.0, TITAN_RIDE_HEIGHT as f64 - 5.0, -60.0];
    /// A point within the arms' reach: on a roof beside it, say.
    const NEAR: [f64; 3] = [8.0, TITAN_RIDE_HEIGHT as f64 - 8.0, -14.0];

    #[test]
    fn under_mouse_and_keyboard_both_fists_are_held_up_open_in_a_guard_towards_what_it_looks_at() {
        let hands = Guard::default().step(0, AIM, HULL, NO_TURN);
        assert_eq!(hands.flags, HANDS_REACH_LEFT | HANDS_REACH_RIGHT);
        // The left close in; the right, with the gun, held out to lay it.
        assert!(distance(asked(&hands, 0), shoulder(0)) < TITAN_REACH * 0.6);
        assert!(asked(&hands, 0)[2] < -5.0 && asked(&hands, 1)[2] < -5.0);
    }

    #[test]
    fn a_click_throws_a_closed_fist_at_the_point_and_letting_go_brings_it_back() {
        let mut guard = Guard::default();
        guard.step(0, AIM, HULL, NO_TURN);
        let punch = guard.step(BUTTON_FIRE, AIM, HULL, NO_TURN);
        assert!(punch.flags & HANDS_GRIP_LEFT != 0 && punch.flags & HANDS_GRIP_RIGHT == 0);
        assert!(distance(asked(&punch, 0), shoulder(0)) > TITAN_REACH);
        // Along the line from the shoulder to the point.
        let unit = |v: [f32; 3]| v.map(|c| c / length(v));
        let line = unit(std::array::from_fn(|k| (AIM[k] - HULL[k]) as f32 - shoulder(0)[k]));
        let thrown = unit(std::array::from_fn(|k| asked(&punch, 0)[k] - shoulder(0)[k]));
        assert!(shared::vec3::dot(thrown, line) > 0.999);
        let after = guard.step(0, AIM, HULL, NO_TURN);
        assert_eq!(after.flags & HANDS_GRIP_LEFT, 0);
        assert!(distance(asked(&after, 0), shoulder(0)) < TITAN_REACH * 0.6);
    }

    #[test]
    fn run_reaches_out_open_handed_a_click_closes_a_hand_and_it_keeps_hold_when_run_is_let_go() {
        let mut guard = Guard::default();
        let reach = guard.step(BUTTON_RUN, NEAR, HULL, NO_TURN);
        assert_eq!(reach.flags, HANDS_REACH_LEFT | HANDS_REACH_RIGHT);
        // One hand either side of the point, clear of it.
        let local: [f32; 3] = std::array::from_fn(|k| (NEAR[k] - HULL[k]) as f32);
        assert!(asked(&reach, 0)[0] < local[0] - 2.5 && asked(&reach, 1)[0] > local[0] + 2.5);
        assert!(distance(asked(&reach, 0), local) < 4.0);
        // The left hand grips: the right holds the gun.
        let grip = guard.step(BUTTON_RUN | BUTTON_FIRE, NEAR, HULL, NO_TURN);
        assert!(grip.flags & HANDS_GRIP_LEFT != 0);
        assert!(distance(asked(&grip, 0), asked(&reach, 0)) < 1e-6);
        let carry = guard.step(BUTTON_FIRE, NEAR, HULL, NO_TURN);
        assert!(carry.flags & HANDS_GRIP_LEFT != 0);
        assert!(distance(asked(&carry, 0), shoulder(0)) < TITAN_REACH * 0.6);
        assert_eq!(guard.step(0, NEAR, HULL, NO_TURN).flags & HANDS_GRIP_LEFT, 0);
    }

    #[test]
    fn the_gun_fist_is_held_up_open_with_its_forearm_laid_on_the_point_and_kept_there_while_it_fires() {
        let mut guard = Guard::default();
        let local: [f32; 3] = std::array::from_fn(|k| (AIM[k] - HULL[k]) as f32);
        for buttons in [0, BUTTON_ALT] {
            let hands = guard.step(buttons, AIM, HULL, NO_TURN);
            assert_eq!(hands.flags & HANDS_GRIP_RIGHT, 0);
            // The forearm as it is drawn bent points at the point.
            let (joint, end) = bend(shoulder(1), asked(&hands, 1), TITAN_UPPER_ARM_LENGTH, TITAN_FOREARM_LENGTH, TITAN_ELBOW_POLE);
            let along: [f32; 3] = std::array::from_fn(|k| end[k] - joint[k]);
            let toward: [f32; 3] = std::array::from_fn(|k| local[k] - end[k]);
            assert!(shared::vec3::dot(along, toward) / length(along) / length(toward) > 0.995);
            assert!(distance(asked(&hands, 1), shoulder(1)) < TITAN_REACH);
        }
    }

    #[test]
    fn run_and_the_right_button_throw_the_gun_fist_as_a_punch_and_it_never_grips() {
        let mut guard = Guard::default();
        guard.step(BUTTON_RUN, AIM, HULL, NO_TURN);
        let punch = guard.step(BUTTON_RUN | BUTTON_ALT, AIM, HULL, NO_TURN);
        assert!(punch.flags & HANDS_GRIP_RIGHT != 0);
        assert!(distance(asked(&punch, 1), shoulder(1)) > TITAN_REACH);
        guard.step(BUTTON_RUN, NEAR, HULL, NO_TURN);
        assert_eq!(guard.step(BUTTON_RUN, NEAR, HULL, NO_TURN).flags & HANDS_GRIP_RIGHT, 0);
    }

    #[test]
    fn a_fist_stays_at_its_side_when_the_look_is_behind_it() {
        let hands = Guard::default().step(BUTTON_FIRE, [0.0, f64::from(TITAN_RIDE_HEIGHT), 80.0], HULL, NO_TURN);
        assert!(asked(&hands, 0)[2] < 0.0);
    }
}
