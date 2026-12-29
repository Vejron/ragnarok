//! A soldier's gait, which both clients pose every soldier by (the browser through `sim-wasm`'s
//! `People`, the Quest through `quest/figures.rs`): which of the rig's clips play and how much each
//! counts, how far into each, and the turns, scales and places laid on the bones after them. It covers
//! the stride in four directions standing, crouched and lying, the legs that stay put while the look turns and turn
//! to run fast to the side, the jump, the landing, the fall and the canopy, the strokes in the water,
//! skis, golf and a disc, a zombie's shamble, claw and climb out of the grave, getting up, the hands
//! up, sitting and getting out by a door, the gun brought up to the eye and reloaded over the legs, its
//! kick, a hit's springs, the breath, the glances and the weight shifted, the lean, the aim's pitch, the
//! waist's twist, lost limbs and the head, and where the model stands. It is worked in double
//! precision.
//!
//! What it gives each frame a soldier is posed (`Figure::update`, `Figure::seat`): `clips`, the clips to
//! mix (`rig::Mix`), and `ops`, the turns, scales and places after them (`turns`), which `far` lays on
//! (`far::mix_gait` for a soldier on its own bones, `FarPoses::pose_gait` for one in the far crowd);
//! and `news`, what the scene does with it: the feet that came down, the gun's sounds, what is shown in the hands and on the back, where the model
//! stands and how it is turned, the left hand's hold and the arm's kick.
//!
//! The seam with what needs the scene: the browser still decides whether a soldier is posed this frame
//! (`Seen::skip`, from `skipsFrame`'s distance to the camera); whether a ragdoll has its bones
//! (`Seen::ragdolled`) is `ragdoll::Dolls`'s, and so is the ease back out of one into the clips
//! (`Dolls::ease`), which both clients run. What is laid on this pose near the camera (the inertia that smooths a jump in
//! it after the trunk is squared, the head's sway by `News::sway`, the feet fitted to the ground by
//! `News::feet`, the arm's kick by `News::kick` and the left hand on the weapon by `News::grip`, all facing
//! `News::facing`) is `ik`'s (`ik::Ik::lay`, told of a figure by `ik::Told::of`), which both clients
//! lay: the browser in the WASM with the gait (`sim-wasm`'s `People`), the Quest in `figures.rs`. The
//! browser still lays on the skis and poles laid on the snow (`fitSkis`, by `News::herring`,
//! `News::ski_rise` and the poles' clips' weights).

use super::canopy::{self, Canopy};
use looks::figure::{
    pace_of, FOOTFALLS, GAIT, HARD, LIE_BACK, SIT_HEAD, SIT_HEAD_BACK, STAND_HEAD, STEP_AIR, STEP_FEET, SWIM, ZOMBIE_STEPS_FROM, ZOMBIE_WALK_SPEED, weapon_of,
};
use rig::{Layer, Rig};
use shared::consts::{
    CAPSULE_HALF_HEIGHT, CAPSULE_RADIUS, CHUTE_HARNESS, GETUP_TICKS, PRONE_RADIUS, RUN_SPEED, SKI_BOOST_TOP, STAND_CENTRE, STEP_OUT_S, SWIM_FLOAT, TICK_RATE, WALK_SPEED,
    ZOMBIE_RISE_TICKS,
};
use shared::items::{self, ITEM_AK5, ITEM_AT_RIFLE, ITEM_CARL_GUSTAF, ITEM_FLARE, ITEM_K98, ITEM_REVOLVER, ITEM_SHOTGUN, ITEM_SNIPER, ItemKind};
use shared::protocol::{LIMB_ARM_L, LIMB_ARM_R, LIMB_ARMS, LIMB_LEG_L, LIMB_LEG_R, PART_HEAD, PART_REGION};
use std::collections::HashMap;
use std::f64::consts::{FRAC_PI_4, LN_2, PI};

/// A number of the shared tables as the browser has it: the shortest decimal that is the single (as
/// the generated JSON and TypeScript write it), read as a double, rather than the single widened.
pub fn js(x: f32) -> f64 {
    format!("{x}").parse().unwrap_or(f64::from(x))
}

fn smoothstep(from: f64, to: f64, x: f64) -> f64 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// `value` gone towards `target`, closing `rate` of the gap a second, over `dt` seconds.
fn chase(value: f64, target: f64, rate: f64, dt: f64) -> f64 {
    value + (target - value) * (1.0 - (-rate * dt).exp())
}

/// An angle as the same one within half a turn of 0, radians, as the browser's `wrap` in `character.ts` had it.
fn wrap(angle: f64) -> f64 {
    angle.sin().atan2(angle.cos())
}

/// Whether a cycle going from `before` to `after` (0 to 1, wrapping) passed `at`.
fn crossed(before: f64, after: f64, at: f64) -> bool {
    if after >= before { before < at && at <= after } else { before < at || at <= after }
}

fn b(on: bool) -> f64 {
    if on { 1.0 } else { 0.0 }
}

/// A turn, x, y, z, w.
pub type Turn = [f64; 4];

/// `a` times `b`: `b` first, as the engine's `multiplyQuaternions`.
pub(super) fn times(a: Turn, b: Turn) -> Turn {
    let [ax, ay, az, aw] = a;
    let [bx, by, bz, bw] = b;
    [ax * bw + aw * bx + ay * bz - az * by, ay * bw + aw * by + az * bx - ax * bz, az * bw + aw * bz + ax * by - ay * bx, aw * bw - ax * bx - ay * by - az * bz]
}

/// `v` turned by `q`, as the engine's `applyQuaternion`.
pub(super) fn rotate(v: [f64; 3], [qx, qy, qz, qw]: Turn) -> [f64; 3] {
    let [vx, vy, vz] = v;
    let tx = 2.0 * (qy * vz - qz * vy);
    let ty = 2.0 * (qz * vx - qx * vz);
    let tz = 2.0 * (qx * vy - qy * vx);
    [vx + qw * tx + qy * tz - qz * ty, vy + qw * ty + qz * tx - qx * tz, vz + qw * tz + qx * ty - qy * tx]
}

/// The turn by `angle` radians about the unit `axis`, as the engine's `setFromAxisAngle`.
pub(super) fn about(axis: [f64; 3], angle: f64) -> Turn {
    let half = angle / 2.0;
    let s = half.sin();
    [axis[0] * s, axis[1] * s, axis[2] * s, half.cos()]
}

/// How the arms hold what is in hand, each with its own set of clips; `Free` with nothing in them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stance {
    Rifle,
    Pistol,
    /// In one hand at the side: a grenade, a bandage, a club.
    Hold,
    Shoulder,
    Free,
}

impl Stance {
    /// The prefix of its clips' names, as `build_character.py` bakes them.
    pub fn prefix(self) -> &'static str {
        ["", "pistol_", "hold_", "shoulder_", "free_"][self as usize]
    }
}

/// How `item` is held (`shared::items`); empty hands are free.
pub fn stance_of(item: u8) -> Stance {
    match shared::items::def(item).map(|def| def.stance) {
        Some(shared::items::Stance::Rifle) => Stance::Rifle,
        Some(shared::items::Stance::Pistol) => Stance::Pistol,
        Some(shared::items::Stance::Hold) => Stance::Hold,
        Some(shared::items::Stance::Shoulder) => Stance::Shoulder,
        None => Stance::Free,
    }
}

/// The ways a body steps on its feet, turning right from straight ahead an eighth of a turn at a time.
pub const WAYS: [&str; 8] = ["fwd", "fwd_right", "right", "back_right", "back", "back_left", "left", "fwd_left"];
/// The ways a body crawls, in the order the browser's `DIRECTIONS` had them.
const CRAWL_WAYS: [&str; 4] = ["fwd", "back", "left", "right"];

/// How long someone dead whom no ragdoll lays down (first seen dead, or with no ragdoll to be had) is
/// taken to have been lying down, seconds: long enough for the crawl's pose to have all of them, which
/// they are left lying in (`Figure::lay`).
pub const LAIN: f64 = 3.0;

/// The overlays, laid over the clips of the legs (`OVERLAYS`), in the order they are laid on.
pub const OVERLAYS: [&str; 6] = ["aim", "pistol_aim", "shoulder_aim", "reload", "reload_shell", "pistol_reload"];
const AIM: usize = 0;
const PISTOL_AIM: usize = 1;
const SHOULDER_AIM: usize = 2;
const RELOAD: usize = 3;
const RELOAD_SHELL: usize = 4;
const PISTOL_RELOAD: usize = 5;

/// The overlay that holds the item up to the eye while aim is held, by stance (`AIM_CLIP`).
fn aim_clip(stance: Stance) -> Option<usize> {
    match stance {
        Stance::Rifle => Some(AIM),
        Stance::Pistol => Some(PISTOL_AIM),
        Stance::Shoulder => Some(SHOULDER_AIM),
        Stance::Hold | Stance::Free => None,
    }
}

/// The overlay played through a reload of `item`, by its progress (`RELOAD_CLIP`). The Carl Gustaf is
/// not reloaded.
fn reload_clip(item: u8) -> Option<usize> {
    match item {
        ITEM_AK5 | ITEM_SNIPER | ITEM_K98 | ITEM_AT_RIFLE => Some(RELOAD),
        ITEM_SHOTGUN => Some(RELOAD_SHELL),
        ITEM_REVOLVER => Some(PISTOL_RELOAD),
        _ => None,
    }
}

/// Phases of `reload` (the build's `MAG_*`): the magazine leaves the gun for the left hand, is let go
/// of, a new one is taken from the pouch, and it goes into the gun.
pub const MAG_OUT: f64 = 0.23;
pub const MAG_DROP: f64 = 0.335;
pub const MAG_NEW: f64 = 0.44;
pub const MAG_IN: f64 = 0.65;

/// A sound of a gun being worked through a reload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handling {
    MagOut,
    MagIn,
    Rack,
    Release,
    Shell,
    Pump,
    CylinderOut,
    CylinderIn,
}

impl Handling {
    /// Its name, as the browser's `GunHandling`.
    pub fn name(self) -> &'static str {
        match self {
            Handling::MagOut => "mag_out",
            Handling::MagIn => "mag_in",
            Handling::Rack => "rack",
            Handling::Release => "release",
            Handling::Shell => "shell",
            Handling::Pump => "pump",
            Handling::CylinderOut => "cylinder_out",
            Handling::CylinderIn => "cylinder_in",
        }
    }
}

/// What is heard through each reload overlay, at its phases (`RELOAD_SOUNDS`: the build's `MAG_*`,
/// `RACK_*`, `SHELLS_IN`, `PUMP_*` and `CYLINDER_*`).
fn reload_sounds(overlay: usize) -> &'static [(f64, Handling)] {
    match overlay {
        RELOAD => &[(MAG_OUT, Handling::MagOut), (MAG_IN, Handling::MagIn), (0.83, Handling::Rack), (0.86, Handling::Release)],
        RELOAD_SHELL => &[
            (0.24, Handling::Shell),
            (0.4, Handling::Shell),
            (0.56, Handling::Shell),
            (0.72, Handling::Shell),
            (0.86, Handling::Pump),
            (0.91, Handling::Release),
        ],
        PISTOL_RELOAD => &[(0.18, Handling::CylinderOut), (0.5, Handling::Shell), (0.6, Handling::Shell), (0.7, Handling::CylinderIn)],
        _ => &[],
    }
}

/// How much of a reload's start and end its overlay fades in and out over.
const RELOAD_FADE: f64 = 0.06;
/// How far a reload's progress as the server knows it may be from where it is drawn before it is put right.
const RELOAD_SLIP: f64 = 0.15;
/// How fast the gun comes up to the eye and goes back down, per second.
const RAISE_RATE: f64 = 10.0;
const LOWER_RATE: f64 = 7.0;
/// How far a gun is brought up towards the eye while it is not aimed, seen from its own eyes on foot.
const FIRST_PERSON_READY: f64 = 0.35;

/// A shot's kick (PEOPLE.md#gun-handling): the right hand driven `back` metres along the barrel, the muzzle
/// tipped up `flip` radians about the hand, and the chest rocked back `rock` radians.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Kick {
    pub back: f64,
    pub flip: f64,
    pub rock: f64,
}

/// Each gun's kick (`KICKS`), and anything else's.
fn kick_of(item: u8) -> Kick {
    let (back, flip, rock) = match item {
        ITEM_AK5 => (0.02, 0.04, 0.025),
        ITEM_REVOLVER => (0.03, 0.25, 0.03),
        ITEM_SNIPER => (0.06, 0.12, 0.08),
        ITEM_K98 => (0.055, 0.12, 0.07),
        ITEM_SHOTGUN => (0.07, 0.18, 0.1),
        ITEM_AT_RIFLE => (0.08, 0.1, 0.12),
        ITEM_CARL_GUSTAF => (0.05, 0.06, 0.1),
        ITEM_FLARE => (0.02, 0.15, 0.02),
        _ => (0.02, 0.05, 0.03),
    };
    Kick { back, flip, rock }
}
/// The kick's spring, a little under critical: back in about 30 ms, settled by about 150 ms.
const KICK_HZ: f64 = 6.0;
const KICK_DAMPING: f64 = 0.55;
/// Held up to the eye a gun is braced, and kicks this much of its kick.
const BRACED: f64 = 0.6;
/// The spring's speed a shot sets it going at, per unit of kick: it then peaks at about 1.
const KICK_START: f64 = 2.0 * PI * KICK_HZ * 1.95;
/// Up at the eye, how much of the look's pitch the spine and chest take.
const RAISED_SPINE: f64 = 0.3;
const RAISED_CHEST: f64 = 0.7;
/// Torso lean for aiming: how much of the camera's pitch the chest, the spine and the neck take.
const AIM_CHEST: f64 = 0.4;
const AIM_SPINE: f64 = 0.2;
const AIM_NECK: f64 = 0.3;
/// How far the head turns aside, down and up to look about from under a canopy, radians.
const HANG_ASIDE: f64 = 1.1;
const HANG_DOWN: f64 = 0.6;
const HANG_UP: f64 = 0.4;
/// How long the body takes to follow the look, half the way, seconds.
const AIM_LAG: f64 = 0.05;
/// Of the waist's twist after the look, the share the spine takes; the chest takes the rest.
const TWIST_SPINE: f64 = 0.4;
/// The furthest the legs turn off the look to step in a way's clip, radians: a quarter turn, where a
/// gait has only some of the ways.
const WARP_MAX: f64 = PI / 2.0;
/// How far a skier's body takes the gun off the way the skis go, radians.
const SKI_TWIST: f64 = 1.2;
/// Idle glances: how far the head turns and nods, radians, and how long one holds and the gaps between, seconds.
const GLANCE_YAW: f64 = 0.7;
const GLANCE_PITCH: f64 = 0.2;
const GLANCE_HOLD: [f64; 2] = [0.8, 2.2];
const GLANCE_GAP: [f64; 2] = [2.5, 7.0];
/// Settling the weight onto one leg and then the other, radians of hip roll, every few seconds.
const SHIFT_ROLL: f64 = 0.05;
const SHIFT_GAP: [f64; 2] = [3.0, 8.0];
/// Seconds stood still before glancing and shifting starts.
const SETTLE_TIME: f64 = 1.5;
/// Breathing hard after a run: how fast it comes on and goes, per second, and how deep, radians of chest.
const EXERT_UP: f64 = 0.35;
const EXERT_DOWN: f64 = 0.07;
const BREATH_DEEP: f64 = 0.07;
/// Leaning into a turn (radians per rad/s × m/s) and into a change of speed (radians per m/s²), at most `LEAN_MAX`.
const TURN_LEAN: f64 = 0.025;
const SPEED_LEAN: f64 = 0.02;
const LEAN_MAX: f64 = 0.22;
const LEAN_RATE: f64 = 6.0;
/// A jump coming down from `REACH_FROM` m/s reaches for the ground in `jump_fall`, which has all of the
/// jump by `REACH_SHARE` and is played through by how fast the fall is, to its end at `REACH_FULL`.
/// Stepping (`moving`, 0 to 1) has started once it is past `1 - MOVING_HOLD` and stopped once it is
/// back under `MOVING_HOLD`.
const MOVING_HOLD: f64 = 0.3;
/// The quicker blend after a switch lasts this many of its time constants, closing all but 5% of the gap.
const SWITCH_FOR: f64 = 3.0;
const REACH_FROM: f64 = -0.5;
const REACH_SHARE: f64 = -2.0;
const REACH_FULL: f64 = -6.0;
/// A landing plays `jump_land` from `LAND_FROM` m/s of fall, in full from `LAND_FULL`, fading out over
/// the last `LAND_FADE` of the clip: standing, as it is; on the move, added to the stride.
const LAND_FROM: f64 = 3.0;
const LAND_FULL: f64 = 7.0;
const LAND_FADE: f64 = 0.45;
/// Hit reactions: the springs' stiffness and damping, and how hard a hit kicks, rad/s.
const SPRING_K: f64 = 260.0;
const SPRING_C: f64 = 16.0;
const KICK_PER_POINT: f64 = 0.22;
const KICK_MIN: f64 = 3.0;
const KICK_MAX: f64 = 14.0;
/// Where in the climb out of a car (0 to 1) the body moves from over the seat to over the door's spot.
const STEP_ACROSS: [f64; 2] = [0.1, 0.8];
/// How far a seated body turns at the waist and chest towards where it aims, either way, radians, and
/// the share of it the spine takes.
const SIT_TWIST: f64 = 1.7;
const SIT_SPINE: f64 = 0.4;
/// Skiing: the speed the arms go from the diagonal stride to double poling, m/s; slowing that begins to
/// look like a snowplow and that is one, m/s²; a herringbone's rise over run, and the speed its steps
/// never pace slower than, m/s; the arms' tempo poling hard, m/s; and how fast the slope is sensed.
const SKI_POLE_FROM: f64 = 5.5;
const SKI_PLOW_FROM: f64 = 1.2;
const SKI_PLOW_FULL: f64 = 2.4;
const HERRING_RISE: f64 = 0.16;
const HERRING_PACE: f64 = 1.1;
const HARD_PACE: f64 = 6.0;
const SKI_SENSE_RATE: f64 = 5.0;
/// The steepest a diver's body tips towards where it swims, radians, and how fast it gets there, per second.
const DIVE_TILT_MAX: f64 = 1.1;
const DIVE_TILT_RATE: f64 = 4.0;
/// How long a zombie's claw takes to play out, seconds.
const ZOMBIE_CLAW_TIME: f64 = 0.7;
/// Below this a clip with nothing asking for it has faded out, and is let go of.
const FADED: f64 = 1e-6;
/// A clip counts in the mix from this weight, and the turn of a bone by less than `TURNED` radians is
/// not made.
const ENABLED: f64 = 0.0005;
const TURNED: f64 = 1e-4;

/// The golf swing's phases (`golfclub.ts`, the build's `GOLF_*`): the top of the backswing, impact, the
/// finish and the finish held until; and its seconds: a backswing not seen being charged, the downswing
/// to the finish, the finish held, and back to the address.
pub mod swing {
    pub const TOP: f64 = 0.4;
    pub const IMPACT: f64 = 0.56;
    const FINISH: f64 = 0.75;
    const HOLD: f64 = 0.86;
    const BACK_TIME: f64 = 0.3;
    const DOWN_TIME: f64 = 0.4;
    const HOLD_TIME: f64 = 0.6;
    const RETURN_TIME: f64 = 0.8;

    fn smooth(x: f64) -> f64 {
        let t = x.clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }

    /// Seconds of the downswing from phase `from` to the finish.
    fn down_time(from: f64) -> f64 {
        (DOWN_TIME * (FINISH - from)) / (FINISH - TOP)
    }

    /// How long a swing let go at phase `from` takes, seconds, back to the address.
    pub fn length(from: f64) -> f64 {
        (if from > 0.0 { down_time(from) } else { BACK_TIME + DOWN_TIME }) + HOLD_TIME + RETURN_TIME
    }

    /// The clip's phase `time` seconds into a swing let go at phase `from`.
    pub fn phase(time: f64, from: f64) -> f64 {
        let mut t = time;
        let mut top = from;
        if from <= 0.0 {
            if t < BACK_TIME {
                return TOP * smooth(t / BACK_TIME);
            }
            t -= BACK_TIME;
            top = TOP;
        }
        let down = down_time(top);
        if t < down {
            return top + (FINISH - top) * smooth(t / down);
        }
        t -= down;
        if t < HOLD_TIME {
            return FINISH + (HOLD - FINISH) * (t / HOLD_TIME);
        }
        t -= HOLD_TIME;
        HOLD + (1.0 - HOLD) * smooth(t / RETURN_TIME)
    }
}

/// The way of the eight (`WAYS`) to step in, going `forward` and `right` of the look, m/s, of the ways
/// that `have` a clip, keeping to `last` until going is `GAIT.way_hold` past halfway to another; and how
/// far the legs turn right of the look so that the way's clip goes exactly where the body goes,
/// radians, at most `WARP_MAX`.
pub fn way_and_warp(have: [bool; 8], forward: f64, right: f64, last: Option<usize>) -> (usize, f64) {
    let going = right.atan2(forward);
    let off = |way: usize| wrap(going - way as f64 * FRAC_PI_4);
    let Some(mut way) = (0..8).filter(|&way| have[way]).min_by(|&a, &b| off(a).abs().total_cmp(&off(b).abs())) else {
        return (0, 0.0);
    };
    if let Some(last) = last
        && have[last]
        && off(last).abs() < off(way).abs() + js(GAIT.way_hold)
    {
        way = last;
    }
    (way, off(way).clamp(-WARP_MAX, WARP_MAX))
}

/// The clip of `ways` (by `WAYS`) for way `way`, or of the way nearest it that has one.
fn nearest(ways: &[Option<usize>; 8], way: usize) -> Option<usize> {
    (0..5).find_map(|apart| ways[(way + apart) % 8].or(ways[(way + 8 - apart) % 8]))
}

/// A small seeded source of numbers in 0 to 1, as the browser's `seeded` in `character.ts` was, bit for bit.
#[derive(Clone, Debug)]
struct Seeded(u32);

impl Seeded {
    fn new(seed: f64) -> Self {
        // `(seed * 2654435761) >>> 0`: the product in double precision, then to 32 bits.
        let product = seed * 2_654_435_761.0;
        let a = product.trunc().rem_euclid(4_294_967_296.0) as u32;
        Seeded(if a == 0 { 1 } else { a })
    }

    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6d2b_79f5);
        let mut t = self.0;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        f64::from(t ^ (t >> 14)) / 4_294_967_296.0
    }
}

/// A damped spring about zero, kicked by hits.
#[derive(Clone, Copy, Debug, Default)]
struct Spring {
    x: f64,
    v: f64,
}

impl Spring {
    fn step(&mut self, dt: f64) {
        // Small steps keep a stiff spring stable at a low frame rate.
        let n = (dt * 120.0).ceil().max(1.0);
        let h = dt / n;
        for _ in 0..n as usize {
            self.v += (-SPRING_K * self.x - SPRING_C * self.v) * h;
            self.x += self.v * h;
        }
    }
}

/// The springs a hit kicks, as the browser's `SPRINGS` were: a bone and axis, or the whole body's tilt.
#[derive(Clone, Copy, Debug, Default)]
struct Springs {
    head_x: Spring,
    head_y: Spring,
    chest_x: Spring,
    chest_y: Spring,
    chest_z: Spring,
    arm_l: Spring,
    arm_r: Spring,
    leg_l: Spring,
    leg_r: Spring,
    tilt_x: Spring,
    tilt_z: Spring,
}

impl Springs {
    fn step(&mut self, dt: f64) {
        for spring in [
            &mut self.head_x,
            &mut self.head_y,
            &mut self.chest_x,
            &mut self.chest_y,
            &mut self.chest_z,
            &mut self.arm_l,
            &mut self.arm_r,
            &mut self.leg_l,
            &mut self.leg_r,
            &mut self.tilt_x,
            &mut self.tilt_z,
        ] {
            spring.step(dt);
        }
    }
}

/// A value that follows its target a moment late, critically damped (the browser's `Follow` in `ik.ts`, before it moved here).
#[derive(Clone, Copy, Debug)]
struct Follow {
    x: f64,
    v: f64,
    /// How long it takes to go half the way, seconds.
    half_life: f64,
}

impl Follow {
    fn new(half_life: f64) -> Self {
        Self { x: 0.0, v: 0.0, half_life }
    }

    fn step(&mut self, target: f64, dt: f64) -> f64 {
        let y = (2.0 * LN_2) / self.half_life;
        let j0 = self.x - target;
        let j1 = self.v + j0 * y;
        let e = (-y * dt).exp();
        self.x = e * (j0 + j1 * dt) + target;
        self.v = e * (self.v - j1 * y * dt);
        self.x
    }
}

/// What moves a clip on: how its time is found from the gait.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Timing {
    /// The stride's phase, shared by every stepping clip so they stay in step.
    Phase,
    /// The idle's clock, round and round the clip: standing, crouching or lying still, a slide, a glide.
    Idle,
    /// Its own clock, round and round: falling, hanging, in the air on skis, treading water, a zombie standing.
    Clock,
    /// The seconds since springing off, held short of its end.
    Takeoff,
    /// How far into the fall the legs reach for the ground.
    Reach,
    /// The landing's seconds, held short of its end.
    Land,
    /// Getting up's seconds, once through.
    Getup,
    /// The golf swing's phase: the swing and the disc's throw.
    Golf,
    /// The strokes' phase.
    Stroke,
    /// A zombie's shamble.
    Shamble,
    /// A zombie's climb out of the grave.
    Rise,
    /// A zombie's claw.
    Claw,
}

/// The timing of the clip of base name `base` (as the browser's chain in `Character.update` had it).
fn timing_of(base: &str) -> Timing {
    match base {
        "idle" | "crouch_idle" | "crawl_idle" | "slide" | "ski_glide" | "ski_tuck" | "ski_plow" | "armed_glide" | "armed_tuck" | "armed_plow" => Timing::Idle,
        "ski_air" | "armed_air" | "freefall" | "chute" | "surrender" | "swim_tread" | "dive_idle" | "zombie_idle" | "jump_air" => Timing::Clock,
        "jump_start" => Timing::Takeoff,
        "jump_fall" => Timing::Reach,
        "jump_land" => Timing::Land,
        "getup_back" | "getup_front" => Timing::Getup,
        "golf_swing" | "disc_throw" => Timing::Golf,
        "swim_fwd" | "dive_fwd" => Timing::Stroke,
        "zombie_walk" => Timing::Shamble,
        "zombie_rise" => Timing::Rise,
        "zombie_claw" => Timing::Claw,
        _ => Timing::Phase,
    }
}

/// What a stride clip's feet come down as, by its base name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Feet {
    Walk,
    Run,
    Crouch,
    Crawl,
    /// A stride of the skis' or of the armed skier's: it paces the phase, but no foot comes down.
    None,
}

/// A stride clip: which, the ground speed at which its feet stop sliding, m/s, and what its feet are.
#[derive(Clone, Copy, Debug)]
struct Stride {
    clip: usize,
    pace: f64,
    feet: Feet,
}

/// What a zombie's own clips take over from the stance's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Zombie {
    Idle,
    Walk,
    Neither,
}

/// One clip of the rig as the gait knows it.
#[derive(Clone, Debug)]
struct ClipInfo {
    name: String,
    /// How long it is, seconds.
    duration: f64,
    timing: Timing,
    zombie: Zombie,
}

/// A stance's clips, by what each is for; `None` for one the rig has not got.
#[derive(Clone, Copy, Debug, Default)]
struct Stanced {
    idle: Option<usize>,
    walk: [Option<usize>; 8],
    run: [Option<usize>; 8],
    crouch: [Option<usize>; 8],
    crawl: [Option<usize>; 4],
    crouch_idle: Option<usize>,
    crawl_idle: Option<usize>,
    slide: Option<usize>,
    jump_start: Option<usize>,
    jump_air: Option<usize>,
    jump_fall: Option<usize>,
    jump_land: Option<usize>,
    sit: Option<usize>,
    car_out: Option<usize>,
    car_out_r: Option<usize>,
    armed_glide: Option<usize>,
    armed_tuck: Option<usize>,
    armed_plow: Option<usize>,
    armed_climb: Option<usize>,
    armed_skate: Option<usize>,
    armed_air: Option<usize>,
}

/// The clips every stance shares.
#[derive(Clone, Copy, Debug, Default)]
struct Bare {
    /// The rifle's idle, whose length the idle's clock wraps by.
    idle: Option<usize>,
    golf_swing: Option<usize>,
    disc_throw: Option<usize>,
    freefall: Option<usize>,
    chute: Option<usize>,
    surrender: Option<usize>,
    ski_plow: Option<usize>,
    ski_glide: Option<usize>,
    ski_climb: Option<usize>,
    ski_pole: Option<usize>,
    ski_pole_hard: Option<usize>,
    ski_stride: Option<usize>,
    ski_stride_hard: Option<usize>,
    ski_tuck: Option<usize>,
    ski_air: Option<usize>,
    swim_tread: Option<usize>,
    swim_fwd: Option<usize>,
    dive_idle: Option<usize>,
    dive_fwd: Option<usize>,
    zombie_idle: Option<usize>,
    zombie_walk: Option<usize>,
    zombie_claw: Option<usize>,
    zombie_rise: Option<usize>,
    getup_back: Option<usize>,
    getup_front: Option<usize>,
}

/// The joints the gait turns, scales and places.
#[derive(Clone, Copy, Debug, Default)]
pub struct Body {
    pub hips: Option<usize>,
    pub pelvis: Option<usize>,
    pub spine: Option<usize>,
    pub chest: Option<usize>,
    pub neck: Option<usize>,
    pub head: Option<usize>,
    /// The bone each limb hangs from, in `LIMB_*` bit order: the upper arms, then the thighs.
    pub limbs: [Option<usize>; 4],
    /// The forearms and the shins, in the same order: what a lost limb takes, and what hits bend.
    pub lower: [Option<usize>; 4],
    /// The ends that show where a limb is cut short, in the same order, and the neck's (`STUMP_ENDS`).
    pub stumps: [Option<usize>; 5],
}

/// The browser's numbers of the shared tables (`looks::figure`, `shared::consts`), each as it has it (`js`).
#[derive(Clone, Copy, Debug)]
struct Numbers {
    still: f64,
    full_step: f64,
    walk_from: f64,
    run_from: f64,
    blend: f64,
    air: f64,
    crouch: f64,
    lie: f64,
    slide: f64,
    fall: f64,
    switch: f64,
    takeoff_vy: f64,
    freefall_vy: f64,
    freefall_after: f64,
    twist_limit: f64,
    twist_settled: f64,
    turn_rate: f64,
    step_per_turn: f64,
    lying: f64,
    swim_still: f64,
    swim_full: f64,
    swim_stroke: f64,
    swim_pace: f64,
    zombie_walk_speed: f64,
    zombie_steps_from: f64,
    hard_walk: f64,
    hard_run: f64,
    hard_crouch: f64,
    hard_crawl: f64,
    hard_zombie: f64,
    footfalls: [f64; 2],
    step_feet: f64,
    step_air: f64,
    walk_speed: f64,
    lie_back: f64,
    sit_head: f64,
    sit_head_back: f64,
    stand_head: f64,
    /// How far under the capsule's centre the feet are standing, metres, and how much lower the centre is lying.
    foot_offset: f64,
    lie_drop: f64,
    ski_boost_top: f64,
    step_out: f64,
    /// Seconds getting up and climbing out of a grave take.
    getup_time: f64,
    rise_time: f64,
    tick_rate: f64,
}

impl Numbers {
    fn new() -> Self {
        let foot_offset = js(CAPSULE_HALF_HEIGHT) + js(CAPSULE_RADIUS);
        Self {
            still: js(GAIT.still),
            full_step: js(GAIT.full_step),
            walk_from: js(WALK_SPEED) + js(GAIT.walk),
            run_from: js(RUN_SPEED) - js(GAIT.run),
            blend: js(GAIT.blend),
            air: js(GAIT.air),
            crouch: js(GAIT.crouch),
            lie: js(GAIT.lie),
            slide: js(GAIT.slide),
            fall: js(GAIT.fall),
            switch: js(GAIT.switch),
            takeoff_vy: js(GAIT.takeoff_vy),
            freefall_vy: js(GAIT.freefall_vy),
            freefall_after: js(GAIT.freefall_after),
            twist_limit: js(GAIT.twist_limit),
            twist_settled: js(GAIT.twist_settled),
            turn_rate: js(GAIT.turn_rate),
            step_per_turn: js(GAIT.step_per_turn),
            lying: js(GAIT.lying),
            swim_still: js(SWIM.still),
            swim_full: js(SWIM.full),
            swim_stroke: js(SWIM.stroke),
            swim_pace: js(SWIM.pace),
            zombie_walk_speed: js(ZOMBIE_WALK_SPEED),
            zombie_steps_from: js(ZOMBIE_STEPS_FROM),
            hard_walk: js(HARD.walk),
            hard_run: js(HARD.run),
            hard_crouch: js(HARD.crouch),
            hard_crawl: js(HARD.crawl),
            hard_zombie: js(HARD.zombie),
            footfalls: FOOTFALLS.map(js),
            step_feet: js(STEP_FEET),
            step_air: js(STEP_AIR),
            walk_speed: js(WALK_SPEED),
            lie_back: js(LIE_BACK),
            sit_head: js(SIT_HEAD),
            sit_head_back: js(SIT_HEAD_BACK),
            stand_head: js(STAND_HEAD),
            foot_offset,
            lie_drop: foot_offset - js(PRONE_RADIUS),
            ski_boost_top: js(SKI_BOOST_TOP),
            step_out: js(STEP_OUT_S),
            getup_time: f64::from(GETUP_TICKS) / f64::from(TICK_RATE),
            rise_time: f64::from(ZOMBIE_RISE_TICKS) / f64::from(TICK_RATE),
            tick_rate: f64::from(TICK_RATE),
        }
    }
}

/// What every soldier's gait reads of the rig, found once: its clips by what each is for, and the
/// joints it turns.
#[derive(Clone, Debug)]
pub struct Table {
    clips: Vec<ClipInfo>,
    stances: [Stanced; 5],
    bare: Bare,
    overlays: [Option<usize>; 6],
    /// Every stance's stride clips, in the order the browser's `STRIDES` had them.
    strides: Vec<Stride>,
    /// Each stance's clips of its own that lay the left hand on what the right holds (all but the crawls).
    grip_clips: [Vec<usize>; 5],
    pub body: Body,
    /// How much of its upper arm or thigh each lost limb keeps, 0 to 1, and where each stump's end rests
    /// on the bone it rides, metres.
    stubs: [f64; 4],
    ends_at: [[f64; 3]; 5],
    numbers: Numbers,
}

impl Table {
    pub fn new(rig: &Rig) -> Self {
        let clip = |name: &str| rig.clip(name);
        let clips: Vec<ClipInfo> = rig
            .clips
            .iter()
            .map(|c| {
                let base = base_of(&c.name);
                let zombie = if base == "idle" {
                    Zombie::Idle
                } else if base.starts_with("walk_") || base.starts_with("run_") {
                    Zombie::Walk
                } else {
                    Zombie::Neither
                };
                ClipInfo { name: c.name.clone(), duration: f64::from(c.duration), timing: timing_of(base), zombie }
            })
            .collect();
        let stanced = |stance: Stance| {
            let p = stance.prefix();
            let of = |base: &str| clip(&format!("{p}{base}"));
            let ways = |gait: &str| WAYS.map(|way| of(&format!("{gait}_{way}")));
            let crawl_ways = CRAWL_WAYS.map(|way| of(&format!("crawl_{way}")));
            Stanced {
                idle: of("idle"),
                walk: ways("walk"),
                run: ways("run"),
                crouch: ways("crouch"),
                crawl: crawl_ways,
                crouch_idle: of("crouch_idle"),
                crawl_idle: of("crawl_idle"),
                slide: of("slide"),
                jump_start: of("jump_start"),
                jump_air: of("jump_air"),
                jump_fall: of("jump_fall"),
                jump_land: of("jump_land"),
                sit: of("sit"),
                car_out: of("car_out"),
                car_out_r: of("car_out_r"),
                armed_glide: of("armed_glide"),
                armed_tuck: of("armed_tuck"),
                armed_plow: of("armed_plow"),
                armed_climb: of("armed_climb"),
                armed_skate: of("armed_skate"),
                armed_air: of("armed_air"),
            }
        };
        let stances = [Stance::Rifle, Stance::Pistol, Stance::Hold, Stance::Shoulder, Stance::Free];
        let bare = Bare {
            idle: clip("idle"),
            golf_swing: clip("golf_swing"),
            disc_throw: clip("disc_throw"),
            freefall: clip("freefall"),
            chute: clip("chute"),
            surrender: clip("surrender"),
            ski_plow: clip("ski_plow"),
            ski_glide: clip("ski_glide"),
            ski_climb: clip("ski_climb"),
            ski_pole: clip("ski_pole"),
            ski_pole_hard: clip("ski_pole_hard"),
            ski_stride: clip("ski_stride"),
            ski_stride_hard: clip("ski_stride_hard"),
            ski_tuck: clip("ski_tuck"),
            ski_air: clip("ski_air"),
            swim_tread: clip("swim_tread"),
            swim_fwd: clip("swim_fwd"),
            dive_idle: clip("dive_idle"),
            dive_fwd: clip("dive_fwd"),
            zombie_idle: clip("zombie_idle"),
            zombie_walk: clip("zombie_walk"),
            zombie_claw: clip("zombie_claw"),
            zombie_rise: clip("zombie_rise"),
            getup_back: clip("getup_back"),
            getup_front: clip("getup_front"),
        };
        let strides = rig
            .clips
            .iter()
            .enumerate()
            .filter_map(|(clip, c)| {
                let base = base_of(&c.name);
                let prefix = &c.name[..c.name.len() - base.len()];
                let feet = if base.starts_with("walk_") {
                    Feet::Walk
                } else if base.starts_with("run_") {
                    Feet::Run
                } else if base.starts_with("crouch_") {
                    Feet::Crouch
                } else if base.starts_with("crawl_") {
                    Feet::Crawl
                } else {
                    Feet::None
                };
                pace_of(&c.name, prefix).map(|pace| Stride { clip, pace: js(pace), feet })
            })
            .collect();
        let grip_clips = stances.map(|stance| {
            let prefix = stance.prefix();
            rig.clips
                .iter()
                .enumerate()
                .filter(|(_, c)| {
                    let base = base_of(&c.name);
                    c.name.strip_prefix(prefix) == Some(base) && rig.clip(&format!("free_{base}")).is_some() && !base.starts_with("crawl_")
                })
                .map(|(index, _)| index)
                .collect()
        });
        let joint = |name: &str| rig.joint(name);
        let body = Body {
            hips: joint("hips"),
            pelvis: joint("pelvis"),
            spine: joint("spine"),
            chest: joint("chest"),
            neck: joint("neck"),
            head: joint("head"),
            limbs: ["upper_arm_L", "upper_arm_R", "thigh_L", "thigh_R"].map(joint),
            lower: ["forearm_L", "forearm_R", "shin_L", "shin_R"].map(joint),
            stumps: ["stump_upper_arm_L", "stump_upper_arm_R", "stump_thigh_L", "stump_thigh_R", "stump_chest"].map(joint),
        };
        let rest = |joint: Option<usize>| joint.map_or([0.0; 3], |j| rig.joints[j].rest.translation.map(f64::from));
        let length = |v: [f64; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        let stubs = std::array::from_fn(|i| {
            let lower = length(rest(body.lower[i]));
            if body.stumps[i].is_some() && lower > 1e-6 { (length(rest(body.stumps[i])) / lower).min(1.0) } else { 1.0 }
        });
        let ends_at = body.stumps.map(rest);
        Self {
            clips,
            stances: stances.map(stanced),
            bare,
            overlays: OVERLAYS.map(clip),
            strides,
            grip_clips,
            body,
            stubs,
            ends_at,
            numbers: Numbers::new(),
        }
    }

    fn stance(&self, stance: Stance) -> &Stanced {
        &self.stances[stance as usize]
    }

    fn duration(&self, clip: usize) -> f64 {
        self.clips[clip].duration
    }

    /// The name of clip `clip`.
    pub fn clip_name(&self, clip: usize) -> &str {
        &self.clips[clip].name
    }
}

/// A clip's name without its stance's prefix: the clip every stance has its own of.
fn base_of(name: &str) -> &str {
    ["pistol_", "hold_", "shoulder_", "free_"].iter().find_map(|prefix| name.strip_prefix(prefix)).unwrap_or(name)
}

/// A clip to mix: which of the rig's, how far into it, seconds, how much it counts, and whether it is
/// laid over the rest.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drawn {
    pub clip: usize,
    pub time: f64,
    pub weight: f64,
    pub layer: Layer,
}

/// What is done to a joint after the clips, in order (`far::mix_gait`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op {
    /// The joint turned by an angle, radians, about the model's x (0), y (1) or z (2) (`turns::turn`).
    Turn { joint: usize, axis: u8, angle: f64 },
    /// The pelvis turned `share` of the way to stand over the hips at rest (`turns::square`).
    Square { hips: usize, pelvis: usize, share: f64 },
    /// The joint given a scale along its own x, y and z.
    Scale { joint: usize, scale: [f64; 3] },
    /// The joint put there in its parent, metres.
    Place { joint: usize, at: [f64; 3] },
}

/// What the scene makes of a frame's pose, besides the pose.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct News {
    /// The feet that came down since they were last taken, each by how hard: 0 a crawl's shuffle, 1 a sprint.
    pub steps: Vec<f64>,
    /// The gun's sounds that came due since they were last taken.
    pub handlings: Vec<Handling>,
    /// Where the model stands from where the soldier is (its capsule's centre, or its head in a seat),
    /// metres, and how it is turned, x, y, z, w.
    pub offset: [f64; 3],
    pub orientation: Turn,
    /// Where the body faces, radians about +y (0 faces -z): what the feet and the sway are fitted to.
    pub facing: f64,
    /// How much the head sways with the hips (`ik`'s `Sway`), and how much the feet stand on the ground (`ik`'s `Feet`), 0 to 1.
    pub sway: f64,
    pub feet: f64,
    /// How far the item is up at the eye, and held ready in first person, 0 to 1 (`sightEye`).
    pub raised: f64,
    pub ready: f64,
    /// How much the gun in hand is laid along the look (`ik`'s `level`), 0 to 1, and the way it looks, a
    /// unit vector in the world: held ready in first person, the clips point it off to the right of
    /// where its rounds go.
    pub level: f64,
    pub look: [f64; 3],
    /// How much the left hand is laid on what the right holds (`ik`'s `lay_left`), 0 to 1.
    pub grip: f64,
    /// The kick on the arm (`ik`'s `kick`): how far back, metres, and how far the muzzle flips up, radians.
    pub kick: [f64; 2],
    /// What is drawn: the item in hand, the magazine in the gun and a loose one in the left hand, a golf
    /// club, a disc, the skis, the poles, a pack and a parcel on the back.
    pub weapon: bool,
    pub mag_in_gun: bool,
    pub mag_loose: bool,
    pub club: bool,
    pub disc: bool,
    pub skis: bool,
    pub poles: bool,
    pub pack: bool,
    pub parcel: bool,
    /// How high the pack's bottom is over the feet, and how far behind the body's middle the parcel is, metres.
    pub pack_y: f64,
    pub parcel_z: f64,
    /// Only the forearms, the hands and what they hold are drawn (`ARMS_ONLY`).
    pub arms_only: bool,
    /// The skis' herringbone, 0 to 1, the slope sensed under them (rise over run), how far the body is
    /// crouched, 0 to 1, and the stride's phase, for the skis and poles fitted to the snow.
    pub herring: f64,
    pub ski_rise: f64,
    pub crouch: f64,
    pub phase: f64,
    /// How fast it goes over the ground along x and z, m/s, as seen: what carries a planted foot back
    /// under the body.
    pub velocity: [f64; 2],
    /// The clips switched at once this frame, for the layer's inertia to ease (`Seen::near`).
    pub ease: bool,
    /// Seconds the last pose moved it on by: the frame's and those skipped before it (`Seen::skip`).
    pub dt: f64,
}

/// What the soldier is told of itself each frame on foot (`Character.update`'s arguments).
#[derive(Clone, Copy, Debug, Default)]
pub struct Seen {
    /// Its capsule's centre, metres.
    pub position: [f64; 3],
    /// Where it looks, radians about +y: 0 faces -z.
    pub yaw: f64,
    /// Over the ground along x and z, and upwards, m/s.
    pub vx: f64,
    pub vz: f64,
    pub vy: f64,
    pub grounded: bool,
    /// Where it aims, radians: up is positive.
    pub pitch: f64,
    pub crouching: bool,
    pub sliding: bool,
    /// Lying down. Dead, it says whether `position` is the middle of the prone ball rather than of the
    /// standing capsule: one killed while knocked down keeps the standing capsule unless its legs are gone.
    pub prone: bool,
    pub chute: bool,
    /// Far from the camera, this frame is one it skips (`skipsFrame`): it is posed on a later one.
    pub skip: bool,
    /// A ragdoll has its bones, or it lies dead as one left it: nothing here poses it.
    pub ragdolled: bool,
    /// Near the camera, where the layer's inertia (`ik`) eases a change of clips: a change of the way
    /// it steps, springing off, coming down and a change of what is held switch clips at once, and the
    /// news asks the inertia to ease them (`News::ease`). Further off they fade into each other.
    pub near: bool,
}

/// A door being got in or out by (`DoorStep`): how far through it, 0 to 1, which way it opens (-1
/// left), and where the soldier stands once out, in the world, metres.
#[derive(Clone, Copy, Debug)]
pub struct Door {
    pub step: f64,
    pub side: f64,
    pub spot: [f64; 3],
}

/// What a seated soldier is told each frame (`Character.seat`'s arguments).
#[derive(Clone, Copy, Debug)]
pub struct Seat {
    /// Where its head goes, in the world, metres.
    pub head: [f64; 3],
    /// How the vehicle is turned, x, y, z, w.
    pub rotation: Turn,
    /// Where it aims, radians.
    pub yaw: f64,
    pub pitch: f64,
    /// Standing in the seat (a gunner's hatch), not sitting.
    pub standing: bool,
    pub door: Option<Door>,
    pub skip: bool,
}

/// Getting up after a knockdown: the clip, and seconds since it started.
#[derive(Clone, Copy, Debug)]
struct Rising {
    clip: usize,
    time: f64,
}

/// One soldier's gait, as it carries over from frame to frame.
#[derive(Clone, Debug)]
pub struct Figure {
    /// The clips to mix, and what is done after them, as last posed.
    pub clips: Vec<Drawn>,
    pub ops: Vec<Op>,
    pub news: News,
    /// Each clip's weight, the weight it is pulled to this frame, how far into it, seconds, and whether it
    /// counts in the mix, by the rig's index; and the clips that count, in the order they came to.
    weights: Vec<f64>,
    targets: Vec<f64>,
    times: Vec<f64>,
    enabled: Vec<bool>,
    playing: Vec<usize>,
    /// Each overlay's weight and time (`OVERLAYS`).
    over: [(f64, f64); 6],
    overlaid: f64,

    position: [f64; 3],
    pitch: f64,
    /// Drawn in a seat the last time it was placed.
    seated: bool,
    shown: bool,
    gibbed: bool,
    down: bool,
    placed: bool,
    /// Dead and to be laid down at its next pose (`lay`), and laid down already since it died.
    laying: bool,
    lain: bool,
    /// Laid down where it died standing (`Seen::prone` false): where it is is then the middle of the
    /// standing capsule, not of the prone ball, and the model is lowered to the feet under it.
    lain_upright: bool,
    visible: bool,
    unposed: f64,
    pub limp: bool,
    pub eyes_inside: bool,
    /// 0 not swimming, 1 at the surface, 2 under it.
    pub swim: u8,

    stance: Stance,
    item: u8,
    aim_held: bool,
    raised: f64,
    ready: f64,
    reloading: Option<f64>,
    reload_shown: f64,
    kick: f64,
    kick_speed: f64,
    kicked: Kick,
    arms_only: bool,
    lost_limbs: u8,
    limbs_known: bool,
    headless: bool,

    phase: f64,
    idle_time: f64,
    step_shown: f64,
    air: f64,
    crouch: f64,
    lie: f64,
    slide: f64,
    clock: f64,
    wet: f64,
    under: f64,
    swim_phase: f64,
    dive_tilt: f64,
    fall: f64,
    hang: f64,
    hands_up: bool,
    /// Its parachute, moved on every frame it is seen, posed or not.
    pub canopy: Canopy,
    air_time: f64,
    fall_speed: f64,
    was_grounded: bool,
    land_time: f64,
    land_hard: f64,
    /// The landing added to the stride on the move: its clip, seconds into it and weight.
    land_on: Option<(usize, f64, f64)>,
    /// Seconds since springing off, or -1 when not jumping.
    jump_time: f64,
    /// How far into the fall the legs reach for the ground, 0 to 1.
    reach: f64,
    /// The way of `WAYS` it last stepped in.
    way: Option<usize>,
    /// Something switched since the last pose that the clips switch at once for, near the camera.
    switched: bool,
    /// Seconds since something switched, for the quicker blend of `GAIT.switch` far from the camera.
    since_switch: f64,
    /// Whether it was stepping (with some give, so it does not flick about the line), crouching and
    /// lying down when last posed, to see it start or stop.
    was_moving: bool,
    was_crouching: bool,
    was_prone: bool,
    body_yaw: Option<f64>,
    turning: bool,
    still_for: f64,
    random: Seeded,
    glance: [f64; 5],
    glancing: bool,
    shift: [f64; 3],
    exertion: f64,
    breath: f64,
    lean_roll: f64,
    lean_pitch: f64,
    last_velocity: Option<[f64; 2]>,
    last_yaw: f64,
    springs: Springs,
    struck_count: Option<f64>,
    undead: bool,
    claw_time: f64,
    claw_said: bool,
    grave_time: f64,
    shamble: f64,
    rising: Option<Rising>,
    aim_pitch: Follow,
    aim_twist: Follow,

    on_skis: bool,
    ski_aiming: bool,
    ski_hard: bool,
    ski_gun: f64,
    poling: f64,
    herring: f64,
    ski: f64,
    ski_rise: f64,
    ski_braking: f64,
    ski_last: Option<(f64, f64)>,
    frame_dt: f64,

    club_item: u8,
    disc_item: u8,
    club_held: f64,
    swing_time: f64,
    swung_from: f64,
    golf_phase: f64,
    golf: f64,

    gear: bool,
    carrying: bool,
    bagging: bool,
    pack_made: bool,
    parcel_made: bool,
}

/// The glance's parts: where the head looks, where it is going to, and how long until it next moves.
const G_YAW: usize = 0;
const G_PITCH: usize = 1;
const G_TO_YAW: usize = 2;
const G_TO_PITCH: usize = 3;
const G_LEFT: usize = 4;
/// The shift's parts: the hips' roll, where it is going to, and how long until it next moves.
const S_ROLL: usize = 0;
const S_TO: usize = 1;
const S_LEFT: usize = 2;

impl Figure {
    /// Soldier `id` as it is first seen: standing in the rifle's idle, the rifle in hand.
    pub fn new(table: &Table, id: u32) -> Self {
        let n = table.clips.len();
        let mut figure = Self {
            clips: Vec::new(),
            ops: Vec::new(),
            news: News::default(),
            weights: vec![0.0; n],
            targets: vec![0.0; n],
            times: vec![0.0; n],
            enabled: vec![false; n],
            playing: Vec::new(),
            over: [(0.0, 0.0); 6],
            overlaid: 0.0,
            position: [0.0; 3],
            pitch: 0.0,
            seated: false,
            shown: true,
            gibbed: false,
            down: false,
            placed: false,
            laying: false,
            lain: false,
            lain_upright: false,
            visible: false,
            unposed: 0.0,
            limp: false,
            eyes_inside: false,
            swim: 0,
            stance: Stance::Rifle,
            item: ITEM_AK5,
            aim_held: false,
            raised: 0.0,
            ready: 0.0,
            reloading: None,
            reload_shown: 0.0,
            kick: 0.0,
            kick_speed: 0.0,
            kicked: kick_of(0),
            arms_only: false,
            lost_limbs: 0,
            limbs_known: false,
            headless: false,
            phase: 0.0,
            idle_time: 0.0,
            step_shown: 0.0,
            air: 0.0,
            crouch: 0.0,
            lie: 0.0,
            slide: 0.0,
            clock: 0.0,
            wet: 0.0,
            under: 0.0,
            swim_phase: 0.0,
            dive_tilt: 0.0,
            fall: 0.0,
            hang: 0.0,
            hands_up: false,
            canopy: Canopy::default(),
            air_time: 0.0,
            fall_speed: 0.0,
            was_grounded: true,
            land_time: -1.0,
            land_hard: 0.0,
            land_on: None,
            jump_time: -1.0,
            reach: 0.0,
            way: None,
            since_switch: f64::INFINITY,
            was_moving: false,
            was_crouching: false,
            was_prone: false,
            switched: false,
            body_yaw: None,
            turning: false,
            still_for: 0.0,
            random: Seeded::new(f64::from(id) + 1.0),
            glance: [0.0; 5],
            glancing: false,
            shift: [0.0; 3],
            exertion: 0.0,
            breath: 0.0,
            lean_roll: 0.0,
            lean_pitch: 0.0,
            last_velocity: None,
            last_yaw: 0.0,
            springs: Springs::default(),
            struck_count: None,
            undead: false,
            claw_time: -1.0,
            claw_said: false,
            grave_time: -1.0,
            shamble: 0.0,
            rising: None,
            aim_pitch: Follow::new(AIM_LAG),
            aim_twist: Follow::new(AIM_LAG),
            on_skis: false,
            ski_aiming: false,
            ski_hard: false,
            ski_gun: 0.0,
            poling: 0.0,
            herring: 0.0,
            ski: 0.0,
            ski_rise: 0.0,
            ski_braking: 0.0,
            ski_last: None,
            frame_dt: 0.0,
            club_item: 0,
            disc_item: 0,
            club_held: 0.0,
            swing_time: -1.0,
            swung_from: 0.0,
            golf_phase: 0.0,
            golf: 0.0,
            gear: false,
            carrying: false,
            bagging: false,
            pack_made: false,
            parcel_made: false,
        };
        figure.show_weapon(table);
        if let Some(idle) = table.stance(Stance::Rifle).idle {
            figure.weights[idle] = 1.0;
            figure.playing.push(idle);
        }
        figure
    }

    /// The weight of clip `clip` in the blend (the browser's `blend`, by the rig's index).
    pub fn weight(&self, clip: usize) -> f64 {
        self.weights.get(clip).copied().unwrap_or(0.0)
    }

    /// The feet that have come down since this was last asked, each by how hard.
    pub fn take_steps(&mut self) -> Vec<f64> {
        std::mem::take(&mut self.news.steps)
    }

    /// The sounds of the gun being worked that have come due since this was last asked.
    pub fn take_handlings(&mut self) -> Vec<Handling> {
        std::mem::take(&mut self.news.handlings)
    }

    // What the browser sets on its `Character` between frames.

    /// The item in hand (`ITEM_*`, 0 for none): how the arms hold it, and what is drawn.
    pub fn set_held(&mut self, table: &Table, item: u8) {
        if item == self.item {
            return;
        }
        self.item = item;
        let stance = stance_of(item);
        self.switched |= stance != self.stance;
        self.stance = stance;
        self.show_gear(table);
    }

    pub fn held(&self) -> u8 {
        self.item
    }

    /// The limbs it has lost (`LIMB_*`), as `set_limbs` was last told and `set_dead(false)` makes whole.
    pub fn lost_limbs(&self) -> u8 {
        self.lost_limbs
    }

    /// Where it was last told it is: its capsule's centre on foot (`Seen::position`), its head in a
    /// seat (`Seat::head`), metres.
    pub fn position(&self) -> [f64; 3] {
        self.position
    }

    /// Whether it was last told of in a seat (`seat`) rather than on foot (`update`).
    pub fn seated(&self) -> bool {
        self.seated
    }

    /// How many of `ops` square the trunk, at their start: what is laid on the clips before the near
    /// layer's inertia (`ik`), the rest after it.
    pub fn squared(&self) -> usize {
        self.ops.iter().take_while(|op| matches!(op, Op::Square { .. })).count()
    }

    /// Aim held: a gun is brought up to the eye.
    pub fn set_aiming(&mut self, on: bool) {
        self.aim_held = on;
    }

    /// How far through reloading the gun in hand, 0 to 1, or none (`Character.reload`).
    pub fn set_reload(&mut self, progress: Option<f64>) {
        self.reloading = progress.map(|p| p.clamp(0.0, 1.0));
    }

    pub fn reload(&self) -> Option<f64> {
        self.reloading
    }

    /// Whether the gun in hand is being reloaded, and how far where that is known (`Character.reloadOn`).
    pub fn reload_on(&mut self, active: bool, known: Option<f64>) {
        if !active {
            self.reloading = None;
        } else if let Some(reloading) = self.reloading {
            if let Some(known) = known.filter(|known| (known - reloading).abs() > RELOAD_SLIP) {
                self.reloading = Some(known);
            }
        } else {
            self.reloading = Some(known.unwrap_or(0.0));
        }
    }

    /// Kicks the gun back and up: this soldier fired.
    pub fn fire(&mut self) {
        self.kicked = kick_of(self.item);
        self.kick_speed = KICK_START;
    }

    /// Kicks the springs for a hit on `part` (`PART_*`, or a limb's `LIMB_*`) from bearing `from` in the world,
    /// radians, that took `amount`: the same for all in one region of the body.
    pub fn flinch(&mut self, part: u8, from: f64, amount: f64) {
        if self.down || self.gibbed {
            return;
        }
        let part = part & PART_REGION;
        let kick = (KICK_MIN + amount * KICK_PER_POINT).min(KICK_MAX);
        // Where it came from, from the way the body faces: 0 ahead, + to its left.
        let rel = wrap(from - self.body_yaw.unwrap_or(0.0));
        let ahead = rel.cos();
        let side = rel.sin();
        let s = &mut self.springs;
        s.tilt_x.v -= ahead * kick * 0.12;
        s.tilt_z.v += side * kick * 0.12;
        if part == PART_HEAD {
            s.head_x.v -= ahead * kick;
            s.head_y.v -= side * kick * 0.8;
            s.chest_x.v -= ahead * kick * 0.3;
        } else if part == LIMB_ARM_L || part == LIMB_ARM_R {
            let left = part == LIMB_ARM_L;
            if left {
                s.arm_l.v += kick
            } else {
                s.arm_r.v += kick
            }
            s.chest_y.v += if left { -1.0 } else { 1.0 } * kick * 0.4;
        } else if part == LIMB_LEG_L || part == LIMB_LEG_R {
            if part == LIMB_LEG_L {
                s.leg_l.v += kick
            } else {
                s.leg_r.v += kick
            }
            self.crouch = self.crouch.max((amount / 60.0).min(0.6));
            s.chest_x.v += kick * 0.3;
        } else {
            s.chest_x.v -= ahead * kick * 0.7;
            s.chest_y.v -= side * kick * 0.4;
            s.chest_z.v += side * kick * 0.4;
        }
    }

    /// Its last hit as `struck` replicates it, or none: a new one makes it flinch. The first word is not
    /// news. Whether it flinched.
    pub fn set_struck(&mut self, struck: Option<(f64, u8, f64, f64)>) -> bool {
        let Some((count, part, amount, yaw)) = struck else {
            if self.struck_count.is_some() {
                self.struck_count = Some(0.0);
            }
            return false;
        };
        let fresh = self.struck_count.is_some_and(|known| known != count);
        self.struck_count = Some(count);
        if fresh {
            self.flinch(part, yaw, amount);
        }
        fresh
    }

    /// The limbs its body has lost (`LIMB_*`), and which are new: none the first time, or once it is in pieces.
    pub fn set_limbs(&mut self, lost: u8) -> u8 {
        let gained = if self.limbs_known && !self.gibbed { lost & !self.lost_limbs } else { 0 };
        self.lost_limbs = lost;
        self.limbs_known = true;
        gained
    }

    /// The head is gone.
    pub fn decapitate(&mut self) {
        self.headless = true;
    }

    /// Blown to pieces: nothing is left to pose.
    pub fn shatter(&mut self) {
        self.gibbed = true;
        self.visible = false;
    }

    /// Lying where it fell, or (false) respawned, whole again.
    pub fn set_dead(&mut self, dead: bool) {
        if self.down == dead {
            return;
        }
        self.down = dead;
        if !dead {
            self.laying = false;
            self.lain = false;
            self.lain_upright = false;
            self.gibbed = false;
            self.headless = false;
            self.lost_limbs = 0;
            self.limbs_known = false;
            self.rising = None;
            self.grave_time = -1.0;
            self.springs = Springs::default();
            self.struck_count = None;
            self.body_yaw = None;
            self.fall = 0.0;
            self.hang = 0.0;
            self.visible = self.shown && self.placed;
        }
    }

    pub fn dead(&self) -> bool {
        self.down
    }

    /// Drawn and in one piece (shown, not blown to pieces): what a ragdoll can be made of.
    pub fn intact(&self) -> bool {
        self.shown && !self.gibbed
    }

    /// Seconds into getting up after a knockdown, or none while it is not getting up.
    pub fn rising(&self) -> Option<f64> {
        self.rising.map(|rising| rising.time)
    }

    /// Hidden: it sits inside armour, or its own scope is in the way.
    pub fn set_hidden(&mut self, hidden: bool) {
        self.shown = !hidden;
        self.visible = self.shown && self.placed && !self.gibbed;
    }

    /// Wearing skis.
    pub fn set_skis(&mut self, table: &Table, on: bool) {
        if on == self.on_skis {
            return;
        }
        self.on_skis = on;
        self.gear |= on;
        self.show_gear(table);
    }

    /// Poling hard.
    pub fn set_ski_poling(&mut self, on: bool) {
        self.ski_hard = on;
    }

    /// Aim held on skis.
    pub fn set_ski_aim(&mut self, table: &Table, on: bool) {
        if on == self.ski_aiming {
            return;
        }
        self.ski_aiming = on;
        self.show_gear(table);
    }

    /// Drawn as a zombie: its own clips standing and walking.
    pub fn set_zombie(&mut self, on: bool) {
        if on == self.undead {
            return;
        }
        self.undead = on;
        if !on {
            self.claw_time = -1.0;
        }
    }

    /// A zombie climbing out of its grave: from where the server starts saying so.
    pub fn set_grave_rise(&mut self, on: bool) {
        if on && self.grave_time < 0.0 {
            self.grave_time = 0.0;
        } else if !on {
            self.grave_time = -1.0;
        }
    }

    /// A zombie reaching back to claw: each time the server starts saying so, the claw plays out once.
    pub fn set_clawing(&mut self, on: bool) {
        if on && !self.claw_said {
            self.claw_time = 0.0;
        }
        self.claw_said = on;
    }

    /// Hands up, on its feet.
    pub fn set_surrendering(&mut self, table: &Table, on: bool) {
        if on == self.hands_up {
            return;
        }
        self.hands_up = on;
        self.show_weapon(table);
    }

    /// The golf swing's phase to hold the club at while the swing is made on the meter.
    pub fn set_club_pose(&mut self, phase: f64) {
        if self.swing_time < 0.0 {
            self.club_held = phase;
        }
    }

    /// Swings the club in hand through, or throws the disc; `from_top` for a swing first heard of as it
    /// strikes, played from the top.
    pub fn swing(&mut self, from_top: bool) {
        if self.swing_time >= 0.0 && self.swing_time < 0.3 {
            return;
        }
        self.swung_from = if self.club_held > 0.0 {
            self.golf_phase
        } else if from_top {
            swing::TOP
        } else {
            0.0
        };
        self.swing_time = 0.0;
        self.club_held = 0.0;
    }

    /// Carrying the backpack, and a delivery's parcel, on its back.
    pub fn set_pack(&mut self, on: bool) {
        self.carrying = on;
        if on && !self.pack_made {
            self.pack_made = true;
            self.news.pack = true;
        }
    }

    pub fn set_parcel(&mut self, on: bool) {
        self.bagging = on;
        if on && !self.parcel_made {
            self.parcel_made = true;
            self.news.parcel = true;
        }
    }

    /// Dead with no ragdoll to lay it down (one that could not be made, or none at all past the cap):
    /// its next pose lies it down in the crawl's, `LAIN` seconds into it, and it is held so until it
    /// respawns. Someone first seen dead is laid so without being told.
    pub fn lay(&mut self) {
        if self.down && !self.lain {
            self.laying = true;
        }
    }

    /// Gets up from lying where its ragdoll let it go: off its back or its belly, facing `yaw`.
    pub fn rise(&mut self, table: &Table, back: bool, yaw: Option<f64>) {
        if yaw.is_some() {
            self.body_yaw = yaw;
        }
        let clip = if back { table.bare.getup_back } else { table.bare.getup_front };
        if let Some(clip) = clip {
            self.rising = Some(Rising { clip, time: 0.0 });
        }
    }

    // The frame.

    /// Moves it on by `dt` seconds to what is `seen` of it on foot. Whether it was posed: if so, `clips`,
    /// `ops` and `news` are this frame's.
    pub fn update(&mut self, table: &Table, seen: &Seen, dt: f64) -> bool {
        let k = &table.numbers;
        let mut s = *seen;
        self.position = s.position;
        self.seated = false;
        self.fly(&s, dt);
        if self.limp {
            (s.vx, s.vz, s.vy, s.pitch) = (0.0, 0.0, 0.0, 0.0);
            (s.crouching, s.sliding, s.prone, s.chute) = (false, false, false, false);
            s.grounded = true;
        }
        self.pitch = s.pitch;
        // The game's yaw 0 faces -z.
        self.news.look = [-s.yaw.sin() * s.pitch.cos(), s.pitch.sin(), -s.yaw.cos() * s.pitch.cos()];
        if !self.shown || self.gibbed || s.ragdolled {
            return false;
        }
        // Dead, it holds the pose it died in, unless it is to be laid down: told so, or first seen dead.
        let lay = self.down && !self.lain && (self.laying || !self.placed);
        if self.down && self.placed && !lay {
            return false;
        }
        if self.placed && !self.limp && s.skip && !lay {
            self.unposed += dt;
            return false;
        }
        let dt = if lay { LAIN } else { dt + self.unposed };
        self.unposed = 0.0;
        if lay {
            self.lain_upright = !s.prone;
            s.prone = true;
            (self.laying, self.lain) = (false, true);
        }
        self.news.dt = dt;
        self.clips.clear();
        self.ops.clear();
        self.land_on = None;
        self.news.ease = false;
        // Under a canopy the body faces the way the wing does, and the head looks round from there.
        let looks = [self.canopy.facing().map_or(0.0, |facing| wrap(s.yaw - facing)), s.pitch];
        s.yaw = self.canopy.facing().unwrap_or(s.yaw);
        let Seen { yaw, vx, vz, vy, crouching, sliding, prone, chute, .. } = s;
        self.news.velocity = [vx, vz];
        let mut grounded = s.grounded;

        self.clock += dt;
        let swimming = self.swim > 0 && !self.down;
        self.wet = chase(self.wet, b(swimming), k.blend, dt);
        self.under = chase(self.under, b(self.swim == 2), k.blend, dt);
        if swimming {
            grounded = true;
            self.fall_speed = 0.0;
        }

        self.air_time = if grounded { 0.0 } else { self.air_time + dt };
        if !grounded {
            self.fall_speed = self.fall_speed.min(vy);
        }
        let falling = !grounded && !chute && !self.down && !self.limp && (vy < -k.freefall_vy || self.air_time > k.freefall_after);
        self.fall = chase(self.fall, b(falling), k.fall, dt);
        self.hang = chase(self.hang, b(((chute && !grounded) || self.hands_up) && !self.down), k.fall, dt);
        if grounded && !self.was_grounded && !self.down {
            self.switched = true;
            if -self.fall_speed > LAND_FROM && !swimming {
                self.land_time = 0.0;
                self.land_hard = 0.5 + 0.5 * smoothstep(LAND_FROM, LAND_FULL, -self.fall_speed);
            }
        }
        let land_clip = table.stance(self.stance).jump_land;
        if self.land_time >= 0.0 {
            self.land_time = match land_clip {
                Some(clip) if grounded && self.land_time <= table.duration(clip) => self.land_time + dt,
                _ => -1.0,
            };
        }
        let landing = match land_clip {
            Some(clip) if self.land_time >= 0.0 => {
                let d = table.duration(clip);
                self.land_hard * (1.0 - smoothstep((1.0 - LAND_FADE) * d, d, self.land_time))
            }
            _ => 0.0,
        };
        if grounded {
            self.fall_speed = 0.0;
            self.jump_time = -1.0;
        } else if self.was_grounded && vy > k.takeoff_vy && !self.down && !swimming {
            self.jump_time = 0.0;
            self.switched = true;
        } else if self.jump_time >= 0.0 {
            self.jump_time += dt;
        }
        self.was_grounded = grounded;

        // Where the legs face.
        let speed_now = vx.hypot(vz);
        let free = speed_now > k.still || !grounded || prone || self.lie > k.lying || self.down || sliding || crouching || self.golf > 0.01;
        let on_feet = grounded && !prone && !sliding && !swimming && !self.on_skis && !self.down && self.golf <= 0.01;
        let (y_sin, y_cos) = (yaw.sin(), yaw.cos());
        let st = *table.stance(self.stance);
        // The way to step in is the nearest the gait leading has a clip for, and the legs turn by what is
        // left, so that clip goes exactly where the body does.
        let leading = if crouching {
            &st.crouch
        } else if smoothstep(k.walk_from, k.run_from, speed_now) > 0.5 {
            &st.run
        } else {
            &st.walk
        };
        let warp = if on_feet && speed_now > k.still {
            let (way, warp) = way_and_warp(leading.map(|clip| clip.is_some()), -(vx * y_sin + vz * y_cos), vx * y_cos - vz * y_sin, self.way);
            self.switched |= self.way.is_some_and(|last| last != way);
            self.way = Some(way);
            warp * smoothstep(k.still, k.full_step, speed_now)
        } else {
            0.0
        };
        let legs = if on_feet { wrap(yaw - warp) } else { yaw };
        let mut body = self.body_yaw.unwrap_or(legs);
        let gap = wrap(legs - body);
        if self.rising.is_some() || self.grave_time >= 0.0 {
            self.turning = false;
        } else if free || gap.abs() > k.twist_limit {
            self.turning = true;
        } else if gap.abs() < k.twist_settled {
            self.turning = false;
        }
        let before = body;
        if self.turning {
            body = wrap(body + gap * (1.0 - (-(if free { k.blend * 2.0 } else { k.turn_rate }) * dt).exp()));
        }
        self.body_yaw = Some(body);
        let turn_rate = if dt > 0.0 { wrap(body - before) / dt } else { 0.0 };
        let stepping = if free { 0.0 } else { turn_rate.abs() * k.step_per_turn };

        // The velocity in the body's frame: forward is -z at a yaw of 0, right is +x.
        let (sin, cos) = (body.sin(), body.cos());
        let forward = if stepping > 0.0 { 0.0 } else { -(vx * sin + vz * cos) };
        let right = if stepping > 0.0 { if turn_rate > 0.0 { -stepping } else { stepping } } else { vx * cos - vz * sin };
        let speed = forward.hypot(right);
        let moving = if self.on_skis { 0.0 } else { smoothstep(k.still, k.full_step, speed) };

        // Starting or stopping, crouching or standing, and lying down or getting up switch the clips.
        // Lying down is a movement of its own (`GAIT.lie`), so only the clips' weights switch for it.
        let now_moving = if self.was_moving { moving > MOVING_HOLD } else { moving > 1.0 - MOVING_HOLD };
        if !self.down {
            self.switched |= now_moving != self.was_moving || crouching != self.was_crouching || prone != self.was_prone;
        }
        (self.was_moving, self.was_crouching, self.was_prone) = (now_moving, crouching, prone);
        let snap = self.switched && s.near;
        self.air = if snap { b(!grounded && !self.down) } else { chase(self.air, b(!grounded && !self.down), k.air, dt) };
        self.crouch = if snap { b(crouching) } else { chase(self.crouch, b(crouching), k.crouch, dt) };
        self.lie = chase(self.lie, b(prone), k.lie, dt);
        if self.pack_made {
            self.news.pack = self.carrying && !self.down && self.lie < 0.5 && self.fall < 0.5;
            self.news.pack_y = PACK_Y - PACK_CROUCH_DROP * self.crouch;
        }
        if self.parcel_made {
            self.news.parcel = self.bagging && !self.down && self.lie < 0.5 && self.fall < 0.5;
            self.news.parcel_z = -PACK_BACK - 0.08 - if self.carrying { 0.18 } else { 0.0 };
        }
        let dry = 1.0 - self.wet;
        let ground = (1.0 - self.air) * (if self.hands_up { 1.0 - self.hang } else { 1.0 }) * dry;
        self.slide = chase(self.slide, b(sliding && crouching), k.slide, dt);
        self.frame_dt = dt;
        let gun_up = self.gun_up();
        self.ski = chase(self.ski, b(self.on_skis && !gun_up && !self.down), k.blend, dt);
        self.ski_gun = chase(self.ski_gun, b(self.on_skis && gun_up && !self.down), k.blend, dt);
        self.sense_slope(grounded, speed_now, dt);
        let walking = (1.0 - self.ski - self.ski_gun).max(0.0);
        let standing = ground * walking * (1.0 - self.crouch) * (1.0 - self.lie);
        let low = ground * walking * self.crouch * (1.0 - self.slide) * (1.0 - self.lie);
        let crawl = ground * self.lie;
        let sliding_ = ground * walking * self.crouch * self.slide * (1.0 - self.lie);

        let running = smoothstep(k.walk_from, k.run_from, speed);
        for &clip in &self.playing {
            self.targets[clip] = 0.0;
        }
        // On the feet one way's clip steps at a time; turning on the spot it sidesteps.
        let way = if stepping > 0.0 {
            if turn_rate > 0.0 { 6 } else { 2 }
        } else {
            self.way.unwrap_or(0)
        };
        self.set(nearest(&st.walk, way), standing * moving * (1.0 - running));
        self.set(nearest(&st.run, way), standing * moving * running);
        self.set(nearest(&st.crouch, way), low * moving);
        let along = [forward.max(0.0), (-forward).max(0.0), (-right).max(0.0), right.max(0.0)];
        let total = along[0] + along[1] + along[3] + along[2];
        let total = if total == 0.0 { 1.0 } else { total };
        for (way, along) in along.iter().enumerate() {
            self.set(st.crawl[way], crawl * moving * along / total);
        }
        self.swing_on(dt);
        let golfing = self.golfer() && !crouching && !prone;
        let throwing = self.thrower();
        let addressing = if golfing {
            if self.swing_time >= 0.0 {
                1.0
            } else if throwing {
                b(self.club_held > 0.0)
            } else {
                1.0 - moving
            }
        } else {
            0.0
        };
        self.set(table.bare.golf_swing, if throwing { 0.0 } else { standing * addressing });
        self.set(table.bare.disc_throw, if throwing { standing * addressing } else { 0.0 });
        if self.disc_item != 0 {
            self.news.disc = throwing && !self.hands_up && !self.on_skis && !(self.swing_time >= 0.0 && self.golf_phase >= swing::IMPACT);
        }
        self.golf = chase(self.golf, standing * addressing, k.blend, dt);
        self.set(st.idle, standing * (1.0 - moving) * (1.0 - addressing) * (1.0 - landing));
        self.set(st.jump_land, standing * (1.0 - moving) * (1.0 - addressing) * landing);
        let landing_on = ground * walking * (1.0 - self.lie) * moving * landing;
        self.land_on = st.jump_land.filter(|_| landing_on > ENABLED).map(|clip| (clip, self.land_time.max(0.0).min(table.duration(clip) - 1e-4), landing_on));
        self.set(st.crouch_idle, low * (1.0 - moving));
        self.set(st.crawl_idle, crawl * (1.0 - moving));
        self.set(st.slide, sliding_);
        let aloft = self.air * dry;
        let jumping = aloft * walking * (1.0 - self.fall) * (1.0 - self.hang);
        let springing = match st.jump_start {
            Some(clip) if self.jump_time >= 0.0 => 1.0 - smoothstep(0.5 * table.duration(clip), table.duration(clip), self.jump_time),
            _ => 0.0,
        };
        let reaching = smoothstep(REACH_FROM, REACH_SHARE, vy);
        self.reach = smoothstep(REACH_FROM, REACH_FULL, vy);
        self.set(st.jump_start, jumping * springing);
        self.set(st.jump_air, jumping * (1.0 - springing) * (1.0 - reaching));
        self.set(st.jump_fall, jumping * (1.0 - springing) * reaching);
        let skiing = self.ski + self.ski_gun;
        if skiing > 0.0 {
            self.ski_targets(table, ground * skiing * (1.0 - self.lie), aloft * skiing * (1.0 - self.fall) * (1.0 - self.hang), speed_now);
        }
        self.set(table.bare.freefall, aloft * self.fall * (1.0 - self.hang));
        self.set(table.bare.chute, if self.hands_up { 0.0 } else { aloft * self.hang });
        self.set(table.bare.surrender, if self.hands_up { self.hang } else { 0.0 });
        self.swim_targets(table, speed_now, vy, dt);
        if self.undead {
            self.zombie_targets(table, standing, speed, dt);
        }
        // Climbing out of the grave is all there is until it is out.
        if self.grave_time >= 0.0 && !self.down {
            self.grave_time = (self.grave_time + dt).min(k.rise_time);
            self.only(table.bare.zombie_rise);
        }
        // Getting up is all there is until it is up.
        if let Some(mut rising) = self.rising {
            rising.time += dt;
            if rising.time >= k.getup_time {
                self.rising = None;
            } else {
                self.rising = Some(rising);
                self.only(Some(rising.clip));
            }
        }

        // Weights chase their targets, and add up to one; switched near the camera, they are there at once,
        // and far from it they chase quicker for a while.
        self.news.ease = snap;
        self.since_switch = if self.switched { 0.0 } else { self.since_switch + dt };
        self.switched = false;
        let rate = if self.since_switch < SWITCH_FOR / k.switch { k.switch } else { k.blend };
        let mut sum = 0.0;
        for &clip in &self.playing {
            let next = if snap { self.targets[clip] } else { chase(self.weights[clip], self.targets[clip], rate, dt) };
            self.weights[clip] = next;
            sum += next;
        }
        if sum > 0.0 {
            for &clip in &self.playing {
                self.weights[clip] /= sum;
            }
        }

        // The cycle advances by the ground covered, so the feet keep up with it at any speed.
        let mut stride = 0.0;
        let mut weight_sum = 0.0;
        for s in &table.strides {
            let w = self.weights[s.clip];
            if w <= 0.0 {
                continue;
            }
            stride += w * s.pace * table.duration(s.clip);
            weight_sum += w;
        }
        let paced = (if self.poling > 0.0 { speed + (speed.max(HARD_PACE) - speed) * self.poling } else { speed }).max(HERRING_PACE * self.herring);
        if weight_sum > 0.0 && stride > 0.0 {
            let before = self.phase;
            self.phase = (self.phase + (dt * paced * weight_sum) / stride) % 1.0;
            self.footfalls(table, before, swimming);
        }
        if let Some(idle) = table.bare.idle {
            self.idle_time = (self.idle_time + dt) % table.duration(idle);
        }

        let current = st.idle;
        let mut at = 0;
        while at < self.playing.len() {
            let clip = self.playing[at];
            let w = self.weights[clip];
            if w < FADED && self.targets[clip] == 0.0 && Some(clip) != current {
                self.fade(clip);
                continue;
            }
            at += 1;
            self.enabled[clip] = w > ENABLED || Some(clip) == current;
            let d = table.duration(clip);
            self.times[clip] = match table.clips[clip].timing {
                Timing::Idle => self.idle_time % d,
                Timing::Clock => self.clock % d,
                Timing::Takeoff => self.jump_time.max(0.0).min(d - 1e-4),
                Timing::Reach => self.reach * (d - 1e-4),
                Timing::Land => self.land_time.max(0.0).min(d - 1e-4),
                Timing::Getup => (self.rising.map_or(k.getup_time, |rising| rising.time) / k.getup_time).min(1.0) * d,
                Timing::Golf => self.golf_phase * d,
                Timing::Stroke => self.swim_phase * d,
                Timing::Shamble => self.shamble * d,
                Timing::Rise => (self.grave_time.max(0.0) / k.rise_time) * d,
                Timing::Claw => (self.claw_time.max(0.0) / ZOMBIE_CLAW_TIME) * d,
                Timing::Phase => self.phase * d,
            };
        }
        // The item up at the eye, and a reload, over whatever the legs do.
        let settled = if self.rising.is_some() || self.grave_time >= 0.0 || self.undead || self.hands_up { 0.0 } else { 1.0 };
        let able = dry * (1.0 - self.lie) * (1.0 - self.fall.max(self.hang)) * (1.0 - self.golf) * (1.0 - self.ski) * settled;
        self.overlay(table, able, dry * self.lie * settled, dt);

        // The clips are mixed here, and then laid over them:
        self.square_trunk(table);
        let head = if self.headless { 0.001 } else { 1.0 };
        self.scale(table.body.head, [head; 3]);
        self.scale(table.body.neck, [1.0; 3]);
        self.arms_only = self.eyes_inside;
        self.hide_limbs(table);
        self.step_kick(dt);
        self.aim(table, dt);
        // The waist and chest take what the legs have not turned, so the gun points where it looks.
        let heading = if speed_now > 0.5 { (-vx).atan2(-vz) } else { body };
        let ski_turn = self.ski_gun * (1.0 - self.air) * wrap(yaw + wrap(heading - yaw).clamp(-SKI_TWIST, SKI_TWIST) - body);
        let upright = if self.rising.is_some() || self.grave_time >= 0.0 { 0.0 } else { 1.0 };
        let twist =
            self.aim_twist.step(wrap(yaw - body - ski_turn) * (1.0 - self.lie) * (1.0 - self.air) * (1.0 - self.golf) * (1.0 - self.under) * upright, dt);
        self.turn(table.body.spine, twist * TWIST_SPINE, 1);
        self.turn(table.body.chest, twist * (1.0 - TWIST_SPINE), 1);
        self.live(table, dt, speed_now, standing * (1.0 - moving));
        self.react(table, dt);
        self.look_about(table, looks);
        self.lean(dt, vx, vz, body, ground * (1.0 - self.lie));
        let turn = (heading - body).sin().atan2((heading - body).cos());
        let facing = body + ski_turn + turn * self.slide.max(self.ski);
        self.place(table, facing);
        self.news.facing = facing;
        self.news.sway = ground * (1.0 - self.lie);
        self.news.feet = ground * walking * (1.0 - self.lie) * (1.0 - self.slide) * upright;
        self.finish(table);
        true
    }

    /// Moves it on by `dt` seconds sitting in a seat, or getting in or out of it by its door. Whether it
    /// was posed; its place (`news.offset`, from its head) is worked out either way.
    pub fn seat(&mut self, table: &Table, seat: &Seat, dt: f64) -> bool {
        let k = &table.numbers;
        self.position = seat.head;
        let sat = self.seated;
        self.seated = true;
        // Whatever canopy it had is let go of.
        self.canopy.update(&canopy::Under { at: seat.head, yaw: seat.yaw, velocity: [0.0; 3], hung: false, ground: None, afloat: false }, dt);
        self.pitch = seat.pitch;
        if !self.shown || self.gibbed {
            return false;
        }
        let door = seat.door.filter(|door| door.step > 0.0);
        let posed = !(sat && self.placed && door.is_none() && seat.skip);
        let mut dt = dt;
        if posed {
            dt += self.unposed;
            self.unposed = 0.0;
            self.news.dt = dt;
            self.land_on = None;
            self.clips.clear();
            self.ops.clear();
            self.sit(table, seat, dt, door);
        } else {
            self.unposed += dt;
        }
        // The model faces +z; the vehicle's nose is its -z.
        let rotation = seat.rotation;
        let forward = rotate([0.0, 0.0, -1.0], rotation);
        let up = rotate([0.0, 1.0, 0.0], rotation);
        self.news.orientation = times(rotation, about([0.0, 1.0, 0.0], PI));
        let height = if seat.standing && door.is_none() { k.stand_head } else { k.sit_head };
        let mut at: [f64; 3] = std::array::from_fn(|i| seat.head[i] - up[i] * height + forward[i] * k.sit_head_back);
        if let Some(door) = door {
            // The clip rises from the seat itself; the body is moved out to the door's spot level with it.
            let mut out: [f64; 3] = std::array::from_fn(|i| door.spot[i] - at[i]);
            let along = out[0] * up[0] + out[1] * up[1] + out[2] * up[2];
            out = std::array::from_fn(|i| out[i] - up[i] * along);
            let t = ((self.step_shown - STEP_ACROSS[0]) / (STEP_ACROSS[1] - STEP_ACROSS[0])).clamp(0.0, 1.0);
            let eased = t * t * (3.0 - 2.0 * t);
            at = std::array::from_fn(|i| at[i] + out[i] * eased);
        }
        self.news.offset = std::array::from_fn(|i| at[i] - seat.head[i]);
        self.placed = true;
        self.visible = self.shown && !self.gibbed;
        if posed {
            self.finish(table);
        }
        posed
    }

    /// The seated pose itself: the clips blended to sitting, or to the climb in or out by `door`, and the
    /// body turned after the aim.
    fn sit(&mut self, table: &Table, seat: &Seat, dt: f64, door: Option<Door>) {
        let k = &table.numbers;
        let stepping = door.is_some();
        self.step_shown = match door {
            None => 0.0,
            Some(door) if self.step_shown == 0.0 => door.step,
            Some(door) => chase(self.step_shown, door.step, 1.5 / k.step_out, dt),
        };
        let st = *table.stance(self.stance);
        let (pose, ending) = match door {
            Some(door) if door.side < 0.0 => (st.car_out, "car_out"),
            Some(_) => (st.car_out_r, "car_out_r"),
            None if seat.standing => (st.idle, "idle"),
            None => (st.sit, "sit"),
        };
        if let Some(sit) = pose
            && !self.playing.contains(&sit)
        {
            self.playing.push(sit);
        }
        let mut sum = 0.0;
        for &clip in &self.playing {
            let target = b(Some(clip) == pose);
            let next = if stepping { target } else { chase(self.weights[clip], target, k.blend, dt) };
            self.weights[clip] = next;
            sum += next;
        }
        if sum > 0.0 {
            for &clip in &self.playing {
                self.weights[clip] /= sum;
            }
        }
        if let Some(sit) = pose
            && !stepping
        {
            self.idle_time = (self.idle_time + dt) % table.duration(sit);
        }
        let mut at = 0;
        while at < self.playing.len() {
            let clip = self.playing[at];
            let w = self.weights[clip];
            if w < FADED && Some(clip) != pose {
                self.fade(clip);
                continue;
            }
            at += 1;
            self.enabled[clip] = w > ENABLED || Some(clip) == pose;
            if stepping && Some(clip) == pose {
                self.times[clip] = self.step_shown * (table.duration(clip) - 1e-4);
            } else if table.clips[clip].name.ends_with(ending) {
                self.times[clip] = self.idle_time;
            }
        }
        self.overlay(table, 0.0, 0.0, dt);
        let head = if self.headless { 0.001 } else { 1.0 };
        self.scale(table.body.head, [head; 3]);
        // From the neck down, so what was the head folds onto the top of the chest.
        let neck = if self.eyes_inside { 0.001 } else { 1.0 };
        self.scale(table.body.neck, [neck; 3]);
        self.arms_only = false;
        self.hide_limbs(table);
        self.step_kick(dt);
        self.aim(table, dt);
        // The legs stay with the seat; the waist and chest turn towards the aim, as far as a body turns.
        let forward = rotate([0.0, 0.0, -1.0], seat.rotation);
        let facing = (-forward[0]).atan2(-forward[2]);
        let twist = if stepping { 0.0 } else { (seat.yaw - facing).sin().atan2((seat.yaw - facing).cos()).clamp(-SIT_TWIST, SIT_TWIST) };
        self.turn(table.body.spine, twist * SIT_SPINE, 1);
        self.turn(table.body.chest, twist * (1.0 - SIT_SPINE), 1);
    }

    /// Writes down what is mixed this frame (`clips`) and what the scene shows of it (`news`).
    fn finish(&mut self, table: &Table) {
        for &clip in &self.playing {
            let w = self.weights[clip];
            if self.enabled[clip] && w > 0.0 {
                self.clips.push(Drawn { clip, time: self.times[clip], weight: w, layer: Layer::Base });
            }
        }
        if let Some((clip, time, weight)) = self.land_on {
            self.clips.push(Drawn { clip, time, weight, layer: Layer::Add });
        }
        for (overlay, &(weight, time)) in self.over.iter().enumerate() {
            if let Some(clip) = table.overlays[overlay]
                && weight > ENABLED
            {
                self.clips.push(Drawn { clip, time, weight, layer: Layer::Over });
            }
        }
        let n = &mut self.news;
        n.raised = self.raised;
        n.ready = self.ready;
        n.arms_only = self.arms_only;
        n.herring = self.herring;
        n.ski_rise = self.ski_rise;
        n.crouch = self.crouch;
        n.phase = self.phase;
        let k = self.kick_scale();
        let n = &mut self.news;
        n.kick = [self.kicked.back * k, self.kicked.flip * k];
        // The left hand on what the right holds, as much as the clips holding it in both hands count and,
        // for a gun, as far as it is up; not through a reload.
        n.grip = 0.0;
        if self.stance != Stance::Free && self.lost_limbs & LIMB_ARMS == 0 && self.visible {
            let weight: f64 = table.grip_clips[self.stance as usize].iter().map(|&clip| self.weights[clip]).sum();
            n.grip = weight.min(1.0) * (1.0 - self.reload_shown);
        }
    }

    /// How much of the last shot's kick shows: braced at the eye, less (the browser's `kickScale` was).
    fn kick_scale(&self) -> f64 {
        self.kick * (1.0 - (1.0 - BRACED) * self.raised)
    }

    /// Clip `clip` asked for at `weight` this frame: one asked for at all counts from now on.
    fn set(&mut self, clip: Option<usize>, weight: f64) {
        let Some(clip) = clip else { return };
        if weight != 0.0 && !self.playing.contains(&clip) {
            self.playing.push(clip);
        }
        self.targets[clip] = weight;
    }

    /// `clip` is all there is: every other target and weight goes to nothing at once.
    fn only(&mut self, clip: Option<usize>) {
        self.targets.iter_mut().for_each(|target| *target = 0.0);
        self.set(clip, 1.0);
        for (index, weight) in self.weights.iter_mut().enumerate() {
            *weight = b(Some(index) == clip);
        }
    }

    /// Clip `clip` has faded out with nothing asking for it.
    fn fade(&mut self, clip: usize) {
        self.playing.retain(|&playing| playing != clip);
        self.weights[clip] = 0.0;
        self.targets[clip] = 0.0;
        self.enabled[clip] = false;
    }

    /// Whether what is in hand is up instead of the poles: a gun always, anything else while aiming.
    fn gun_up(&self) -> bool {
        self.ski_aiming || items::fills_hands(self.item)
    }

    fn kind(&self) -> Option<ItemKind> {
        items::def(self.item).map(|def| def.kind)
    }

    /// Whether it holds a golf club or a disc as one: on its feet, not on skis.
    fn golfer(&self) -> bool {
        matches!(self.kind(), Some(ItemKind::Club | ItemKind::Disc)) && !self.on_skis && !self.hands_up
    }

    /// Whether what it would swing is a disc, to throw.
    fn thrower(&self) -> bool {
        self.kind() == Some(ItemKind::Disc)
    }

    fn show_gear(&mut self, table: &Table) {
        if self.gear {
            self.news.skis = self.on_skis;
            self.news.poles = self.on_skis && !self.gun_up();
        }
        self.show_weapon(table);
    }

    /// Shows the item in hand: a gun or what else shows, a club, a disc.
    fn show_weapon(&mut self, table: &Table) {
        self.news.weapon = weapon_of(self.item).is_some() && !self.hands_up && (!self.on_skis || self.gun_up());
        self.news.mag_in_gun = false;
        self.news.mag_loose = false;
        self.show_mags();
        let kind = self.kind();
        if kind == Some(ItemKind::Club) && self.club_item != self.item && table.body.limbs[1].is_some() {
            self.club_item = self.item;
            self.swing_time = -1.0;
            self.club_held = 0.0;
        }
        if self.club_item != 0 {
            self.news.club = kind == Some(ItemKind::Club) && !self.hands_up && !self.on_skis;
        }
        if kind == Some(ItemKind::Disc) && self.disc_item != self.item && table.body.limbs[1].is_some() {
            self.disc_item = self.item;
            self.swing_time = -1.0;
            self.club_held = 0.0;
        }
        if self.disc_item != 0 {
            self.news.disc = kind == Some(ItemKind::Disc) && !self.hands_up && !self.on_skis;
        }
    }

    /// The magazine in the gun or in the left hand, as far as a reload has got. Only the guns whose
    /// overlay is `reload` have a magazine of their own in the model.
    fn show_mags(&mut self) {
        if reload_clip(self.item) != Some(RELOAD) {
            return;
        }
        let shown = self.news.weapon;
        let t = self.reloading.filter(|_| self.reload_shown > 0.0);
        let out = t.is_some_and(|t| (MAG_OUT..MAG_IN).contains(&t));
        self.news.mag_in_gun = shown && !out;
        self.news.mag_loose = shown && t.is_some_and(|t| (MAG_OUT..MAG_DROP).contains(&t) || (MAG_NEW..MAG_IN).contains(&t));
    }

    /// Weighs the overlays: the stance's aim as far as the item is up at the eye, and the gun's reload
    /// by its progress, faded in and out at its ends; `able` of the way, as the body allows. Lying down
    /// (`lying`), the crawl's own pose holds the gun ahead at the face: aim raises it there with no
    /// overlay, so the view can go in behind its sights or scope.
    fn overlay(&mut self, table: &Table, able: f64, lying: f64, dt: f64) {
        self.run_reload(table, dt);
        let aim = aim_clip(self.stance).filter(|&aim| table.overlays[aim].is_some());
        let can_raise = items::fills_hands(self.item) && aim.is_some() && (able > 0.5 || lying > 0.5);
        let up_wanted = self.aim_held && can_raise;
        let sights =
            weapon_of(self.item).is_some_and(|mesh| matches!(mesh, "weapon_ak5" | "weapon_sniper" | "weapon_k98" | "weapon_shotgun" | "weapon_at_rifle" | "weapon_revolver"));
        self.ready = if self.arms_only && can_raise && sights { FIRST_PERSON_READY } else { 0.0 };
        let rate = if up_wanted || self.raised < self.ready { RAISE_RATE } else { LOWER_RATE };
        self.raised = chase(self.raised, if up_wanted { 1.0 } else { self.ready }, rate, dt);
        let reload = self.reloading.and_then(|_| reload_clip(self.item)).filter(|&reload| table.overlays[reload].is_some());
        let progress = self.reloading.unwrap_or(0.0);
        self.reload_shown =
            if reload.is_some() { able * smoothstep(0.0, RELOAD_FADE, progress) * (1.0 - smoothstep(1.0 - RELOAD_FADE, 1.0, progress)) } else { 0.0 };
        for overlay in 0..OVERLAYS.len() {
            let Some(clip) = table.overlays[overlay] else {
                continue;
            };
            let mut weight = 0.0;
            if Some(overlay) == reload {
                weight = self.reload_shown;
                self.over[overlay].1 = progress.min(1.0) * (table.duration(clip) - 1e-4);
            } else if Some(overlay) == aim_clip(self.stance) {
                weight = self.raised * able * (1.0 - self.reload_shown);
                self.over[overlay].1 = self.clock % table.duration(clip);
            }
            self.over[overlay].0 = weight;
        }
        self.overlaid = (self.raised * able * (1.0 - self.reload_shown) + self.reload_shown).min(1.0);
        // Held ready before its own eyes the gun lies along the look, but for a reload, which turns it over.
        self.news.level = if self.ready > 0.0 { able * (1.0 - self.reload_shown) } else { 0.0 };
        self.show_mags();
    }

    /// Runs a reload on by `dt` seconds, over as long as the gun in hand takes, held just short of the
    /// end until the server says it is done; the sounds of the gun being worked come due on the way.
    fn run_reload(&mut self, table: &Table, dt: f64) {
        let Some(before) = self.reloading else { return };
        let ticks = items::def(self.item).map_or(0, |def| def.reload_ticks);
        if ticks == 0 {
            return;
        }
        let seconds = f64::from(ticks) / table.numbers.tick_rate;
        let now = (before + dt / seconds).min(1.0 - 1e-3);
        self.reloading = Some(now);
        if let Some(clip) = reload_clip(self.item) {
            for &(phase, sound) in reload_sounds(clip) {
                if before < phase && now >= phase {
                    self.news.handlings.push(sound);
                }
            }
        }
    }

    /// Steps the kick's spring in steps short enough to stay stable.
    fn step_kick(&mut self, dt: f64) {
        let w = 2.0 * PI * KICK_HZ;
        let mut left = dt.min(0.25);
        while left > 1e-6 && (self.kick.abs() > 1e-4 || self.kick_speed.abs() > 1e-3) {
            let h = left.min(1.0 / 240.0);
            self.kick_speed += (-w * w * self.kick - 2.0 * KICK_DAMPING * w * self.kick_speed) * h;
            self.kick += self.kick_speed * h;
            left -= h;
        }
        if self.kick.abs() <= 1e-4 && self.kick_speed.abs() <= 1e-3 {
            self.kick = 0.0;
            self.kick_speed = 0.0;
        }
    }

    /// The swimming clips' share of `wet`, the strokes' pace and the diver's tip.
    fn swim_targets(&mut self, table: &Table, speed: f64, vy: f64, dt: f64) {
        let k = &table.numbers;
        let through = speed.hypot(vy * self.under);
        let stroke = smoothstep(k.swim_still, k.swim_full, through);
        let surface = self.wet * (1.0 - self.under);
        let deep = self.wet * self.under;
        self.set(table.bare.swim_tread, surface * (1.0 - stroke));
        self.set(table.bare.swim_fwd, surface * stroke);
        self.set(table.bare.dive_idle, deep * (1.0 - stroke));
        self.set(table.bare.dive_fwd, deep * stroke);
        self.swim_phase = (self.swim_phase + (dt * through.max(k.swim_pace)) / k.swim_stroke) % 1.0;
        // Going down the head leads, going up it follows: the body lies along the way it swims.
        let tilt = if speed + vy.abs() > k.swim_still { (-vy.atan2(speed.max(0.4))).clamp(-DIVE_TILT_MAX, DIVE_TILT_MAX) } else { 0.0 };
        self.dive_tilt = chase(self.dive_tilt, tilt * deep * stroke, DIVE_TILT_RATE, dt);
    }

    /// How the ground rises and how fast it is slowing, from how it moved.
    fn sense_slope(&mut self, grounded: bool, speed: f64, dt: f64) {
        if self.on_skis
            && let Some((y, last_speed)) = self.ski_last
            && dt > 0.0
        {
            let rise = if grounded && speed > 0.5 { ((self.position[1] - y) / (speed * dt)).clamp(-1.0, 1.0) } else { self.ski_rise * 0.9 };
            self.ski_rise = chase(self.ski_rise, rise, SKI_SENSE_RATE, dt);
            self.ski_braking = chase(self.ski_braking, (last_speed - speed) / dt, SKI_SENSE_RATE, dt);
        }
        self.ski_last = if self.on_skis { Some((self.position[1], speed)) } else { None };
    }

    /// The skiing clips' share of `ground` and `aloft`: the gait is told from the speed, the slope and the crouch.
    fn ski_targets(&mut self, table: &Table, ground: f64, aloft: f64, speed: f64) {
        let k = &table.numbers;
        let st = *table.stance(self.stance);
        let bare = table.bare;
        let tuck = self.crouch;
        let gun = self.ski_gun / (self.ski + self.ski_gun);
        let both = |figure: &mut Self, poles: Option<usize>, armed: Option<usize>, weight: f64| {
            figure.set(poles, weight * (1.0 - gun));
            figure.set(armed, weight * gun);
        };
        let plow = (1.0 - tuck) * smoothstep(SKI_PLOW_FROM, SKI_PLOW_FULL, self.ski_braking) * smoothstep(1.0, 3.0, speed);
        let rest = ground * (1.0 - tuck) * (1.0 - plow);
        let coasting = 1.0 - smoothstep(-0.08, -0.03, self.ski_rise) * smoothstep(0.1, 0.8, speed);
        let pushing = rest * (1.0 - coasting);
        let climbing = smoothstep(HERRING_RISE - 0.05, HERRING_RISE, self.ski_rise) * (1.0 - smoothstep(3.0, 5.0, speed));
        self.herring = chase(self.herring, climbing * ground, k.blend, self.frame_dt);
        let poles = (1.0 - climbing) * smoothstep(SKI_POLE_FROM - 1.0, SKI_POLE_FROM + 1.0, speed);
        both(self, bare.ski_plow, st.armed_plow, ground * (1.0 - tuck) * plow);
        both(self, bare.ski_glide, st.armed_glide, rest * coasting);
        both(self, bare.ski_climb, st.armed_climb, pushing * climbing);
        self.poling = chase(self.poling, b(self.ski_hard && speed < k.ski_boost_top && climbing < 0.5), k.blend, self.frame_dt);
        let stride = pushing * (1.0 - climbing) * (1.0 - poles);
        let double = pushing * poles;
        self.set(bare.ski_pole, double * (1.0 - self.poling) * (1.0 - gun));
        self.set(bare.ski_pole_hard, double * self.poling * (1.0 - gun));
        self.set(bare.ski_stride, stride * (1.0 - self.poling) * (1.0 - gun));
        self.set(bare.ski_stride_hard, stride * self.poling * (1.0 - gun));
        self.set(st.armed_skate, pushing * (1.0 - climbing) * gun);
        both(self, bare.ski_tuck, st.armed_tuck, ground * tuck + aloft * tuck);
        both(self, bare.ski_air, st.armed_air, aloft * (1.0 - tuck));
    }

    /// A zombie's own share: its standing and walking clips take over the stance's, and a claw takes over
    /// the standing body while it plays.
    fn zombie_targets(&mut self, table: &Table, standing: f64, speed: f64, dt: f64) {
        let k = &table.numbers;
        let (mut idle, mut walk) = (0.0, 0.0);
        for (clip, info) in table.clips.iter().enumerate() {
            match info.zombie {
                Zombie::Idle => idle += self.targets[clip],
                Zombie::Walk => walk += self.targets[clip],
                Zombie::Neither => continue,
            }
            self.targets[clip] = 0.0;
        }
        if self.claw_time >= 0.0 {
            self.claw_time += dt;
            if self.claw_time >= ZOMBIE_CLAW_TIME {
                self.claw_time = -1.0;
            }
        }
        let claw = if self.claw_time >= 0.0 && !self.down { standing } else { 0.0 };
        self.set(table.bare.zombie_idle, idle * (1.0 - claw));
        self.set(table.bare.zombie_walk, walk * (1.0 - claw));
        self.set(table.bare.zombie_claw, claw);
        if let Some(walk) = table.bare.zombie_walk {
            let before = self.shamble;
            self.shamble = (self.shamble + (dt * speed) / (k.zombie_walk_speed * table.duration(walk))) % 1.0;
            // A zombie drags its feet down heavily, twice a shamble.
            if speed > k.zombie_steps_from && k.footfalls.iter().any(|&at| crossed(before, self.shamble, at)) {
                self.news.steps.push(k.hard_zombie);
            }
        }
    }

    /// Moves the swing on: the clip's phase from the charge, or from how far the swing has got.
    fn swing_on(&mut self, dt: f64) {
        if self.swing_time >= 0.0 {
            self.swing_time += dt;
            if self.swing_time >= swing::length(self.swung_from) {
                // The clip ends at the address it starts from: back to its start.
                self.swing_time = -1.0;
                self.golf_phase = 0.0;
                return;
            }
        }
        self.golf_phase =
            if self.swing_time >= 0.0 { swing::phase(self.swing_time, self.swung_from) } else { chase(self.golf_phase, self.club_held, 12.0, dt) };
    }

    /// A foot comes down where the cycle passes one of the footfalls, on foot: not swimming, in the air,
    /// down or getting up. Running it lands harder than walking or creeping; crawling it only shuffles.
    fn footfalls(&mut self, table: &Table, before: f64, swimming: bool) {
        let k = &table.numbers;
        if swimming || self.down || self.air > k.step_air || self.rising.is_some() {
            return;
        }
        if !k.footfalls.iter().any(|&at| crossed(before, self.phase, at)) {
            return;
        }
        let (mut walk, mut run, mut crouch, mut crawl) = (0.0, 0.0, 0.0, 0.0);
        for s in &table.strides {
            let w = self.weights[s.clip];
            if w <= 0.0 {
                continue;
            }
            match s.feet {
                Feet::Walk => walk += w,
                Feet::Run => run += w,
                Feet::Crouch => crouch += w,
                Feet::Crawl => crawl += w,
                Feet::None => {}
            }
        }
        let feet = walk + run + crouch + crawl;
        if feet < k.step_feet {
            return;
        }
        self.news.steps.push((k.hard_crouch * crouch + k.hard_walk * walk + k.hard_run * run + k.hard_crawl * crawl) / feet);
    }

    // What is laid on the bones after the clips.

    /// Turns `joint` by `angle` radians about the model's x (0), y (1) or z (2), if it is turned at all.
    fn turn(&mut self, joint: Option<usize>, angle: f64, axis: u8) {
        if let Some(joint) = joint
            && angle.abs() >= TURNED
        {
            self.ops.push(Op::Turn { joint, axis, angle });
        }
    }

    fn scale(&mut self, joint: Option<usize>, scale: [f64; 3]) {
        if let Some(joint) = joint {
            self.ops.push(Op::Scale { joint, scale });
        }
    }

    /// Squares the trunk over the hips as far as an overlay is in.
    fn square_trunk(&mut self, table: &Table) {
        if let (Some(hips), Some(pelvis)) = (table.body.hips, table.body.pelvis)
            && self.overlaid > 0.0
        {
            self.ops.push(Op::Square { hips, pelvis, share: self.overlaid });
        }
    }

    /// Cuts each lost limb short to the stub it keeps, its end grown there, and the head with the neck.
    fn hide_limbs(&mut self, table: &Table) {
        let body = &table.body;
        for i in 0..4 {
            let lost = self.lost_limbs & (1 << i) != 0;
            let stub = if lost { table.stubs[i] } else { 1.0 };
            self.scale(body.limbs[i], [1.0, stub, 1.0]);
            let lower = if lost { 0.001 } else { 1.0 };
            self.scale(body.lower[i], [lower; 3]);
            let Some(end) = body.stumps[i] else { continue };
            let at = table.ends_at[i];
            let k = 1.0 / stub;
            self.ops.push(Op::Place { joint: end, at: [at[0] * k, at[1] * k, at[2] * k] });
            self.scale(Some(end), if lost { [1.0, 1.0 / stub, 1.0] } else { [0.0; 3] });
        }
        if self.headless {
            self.scale(body.neck, [0.001; 3]);
        }
        let chest = if self.headless { 1.0 } else { 0.0 };
        self.scale(body.stumps[4], [chest; 3]);
    }

    /// Moves its canopy on: over it while it hangs from one, and off or on the ground behind once it does not.
    fn fly(&mut self, seen: &Seen, dt: f64) {
        let [x, y, z] = seen.position;
        self.canopy.update(
            &canopy::Under {
                at: [x, y + canopy::HARNESS, z],
                yaw: seen.yaw,
                velocity: [seen.vx, seen.vy, seen.vz],
                hung: seen.chute && !seen.grounded && !self.down && !self.limp && !self.gibbed && !seen.ragdolled,
                ground: if self.swim > 0 { Some(y + f64::from(SWIM_FLOAT)) } else { seen.grounded.then_some(y - f64::from(STAND_CENTRE)) },
                afloat: self.swim > 0,
            },
            dt,
        );
    }

    /// Hanging from a canopy, the head turns to where it looks, `[aside, up]` radians from the body.
    fn look_about(&mut self, table: &Table, [aside, up]: [f64; 2]) {
        let share = if self.hands_up { 0.0 } else { self.hang };
        let (aside, down) = (aside.clamp(-HANG_ASIDE, HANG_ASIDE) * share, -up.clamp(-HANG_DOWN, HANG_UP) * share);
        for bone in [table.body.neck, table.body.head] {
            self.turn(bone, aside * 0.5, 1);
            self.turn(bone, down * 0.5, 0);
        }
    }

    /// Leans the torso with the camera's pitch, followed a moment late, and the last shot's kick.
    fn aim(&mut self, table: &Table, dt: f64) {
        if self.down {
            return;
        }
        let pitch = self.aim_pitch.step(self.pitch, dt);
        let held = (1.0 - self.fall.max(self.hang)) * (1.0 - self.golf) * (1.0 - self.wet);
        let up = self.raised;
        let look = -pitch * held;
        let rock = -self.kicked.rock * self.kick_scale() * held;
        let body = table.body;
        self.turn(body.spine, look * (AIM_SPINE + (RAISED_SPINE - AIM_SPINE) * up) + rock * AIM_SPINE, 0);
        self.turn(body.chest, look * (AIM_CHEST + (RAISED_CHEST - AIM_CHEST) * up) + rock * AIM_CHEST, 0);
        self.turn(body.neck, -pitch * AIM_NECK * (1.0 - up) * held, 0);
    }

    /// Breathing hard after a run, and, stood still a while, glancing about and shifting the weight.
    fn live(&mut self, table: &Table, dt: f64, speed: f64, idle: f64) {
        let k = &table.numbers;
        let body = table.body;
        self.exertion = (self.exertion + (if speed > k.walk_speed + 0.5 { EXERT_UP } else { -EXERT_DOWN }) * dt).clamp(0.0, 1.0);
        self.breath = (self.breath + dt * PI * 2.0 * (0.3 + 0.6 * self.exertion)) % (PI * 2.0);
        let heave = self.breath.sin() * BREATH_DEEP * self.exertion * (1.0 - self.air);
        self.turn(body.chest, -heave, 0);
        self.turn(body.neck, heave * 0.6, 0);

        self.still_for = if idle > 0.5 { self.still_for + dt } else { 0.0 };
        let settled = self.still_for > SETTLE_TIME && !self.down;
        let g = &mut self.glance;
        g[G_LEFT] -= dt;
        if !settled {
            self.glancing = false;
            g[G_LEFT] = 0.0;
            g[G_TO_YAW] = 0.0;
            g[G_TO_PITCH] = 0.0;
        } else if g[G_LEFT] <= 0.0 {
            // Look somewhere for a moment, then back ahead for a while.
            self.glancing = !self.glancing;
            let [from, to] = if self.glancing { GLANCE_HOLD } else { GLANCE_GAP };
            g[G_LEFT] = from + (to - from) * self.random.next();
            g[G_TO_YAW] = if self.glancing { (self.random.next() * 2.0 - 1.0) * GLANCE_YAW } else { 0.0 };
            g[G_TO_PITCH] = if self.glancing { (self.random.next() * 2.0 - 1.0) * GLANCE_PITCH } else { 0.0 };
        }
        g[G_YAW] = chase(g[G_YAW], g[G_TO_YAW], 5.0, dt);
        g[G_PITCH] = chase(g[G_PITCH], g[G_TO_PITCH], 5.0, dt);
        let (yaw, pitch) = (g[G_YAW], g[G_PITCH]);
        self.turn(body.neck, yaw * 0.5, 1);
        self.turn(body.head, yaw * 0.5, 1);
        self.turn(body.head, pitch, 0);

        let s = &mut self.shift;
        s[S_LEFT] -= dt;
        if !settled {
            s[S_TO] = 0.0;
        } else if s[S_LEFT] <= 0.0 {
            s[S_LEFT] = SHIFT_GAP[0] + (SHIFT_GAP[1] - SHIFT_GAP[0]) * self.random.next();
            s[S_TO] = if s[S_TO] > 0.0 { -SHIFT_ROLL } else { SHIFT_ROLL };
        }
        s[S_ROLL] = chase(s[S_ROLL], s[S_TO] * idle, 1.5, dt);
        let roll = s[S_ROLL];
        // The hips roll onto one leg and the waist leans back over it, so the head stays level.
        self.turn(body.hips, roll, 2);
        self.turn(body.spine, -roll * 1.4, 2);
    }

    /// Steps the hit springs and bends the bones by them.
    fn react(&mut self, table: &Table, dt: f64) {
        self.springs.step(dt);
        let s = self.springs;
        let body = table.body;
        self.turn(body.chest, s.chest_x.x, 0);
        self.turn(body.chest, s.chest_y.x, 1);
        self.turn(body.chest, s.chest_z.x, 2);
        self.turn(body.neck, s.head_x.x * 0.4, 0);
        self.turn(body.head, s.head_x.x * 0.6, 0);
        self.turn(body.head, s.head_y.x, 1);
        self.turn(body.limbs[0], s.arm_l.x, 0);
        self.turn(body.limbs[1], s.arm_r.x, 0);
        // A buckled knee: the shin folds back and the thigh comes forward.
        self.turn(body.limbs[2], -s.leg_l.x * 0.5, 0);
        self.turn(body.lower[2], s.leg_l.x, 0);
        self.turn(body.limbs[3], -s.leg_r.x * 0.5, 0);
        self.turn(body.lower[3], s.leg_r.x, 0);
    }

    /// Leans the whole body into a turn and a change of speed, by `on` (on the ground, upright).
    fn lean(&mut self, dt: f64, vx: f64, vz: f64, yaw: f64, on: f64) {
        let (mut roll, mut pitch) = (0.0, 0.0);
        if let Some([lx, lz]) = self.last_velocity
            && dt > 0.0
        {
            let yaw_rate = wrap(yaw - self.last_yaw) / dt;
            // Turning left (yaw growing) leans to its left, the model's +x: a negative roll about its +z.
            roll = -yaw_rate * vx.hypot(vz) * TURN_LEAN;
            let ax = (vx - lx) / dt;
            let az = (vz - lz) / dt;
            pitch = -(ax * yaw.sin() + az * yaw.cos()) * SPEED_LEAN;
        }
        self.last_velocity = Some([vx, vz]);
        self.last_yaw = yaw;
        let clamp = |v: f64| v.clamp(-LEAN_MAX, LEAN_MAX) * on;
        self.lean_roll = chase(self.lean_roll, clamp(roll), LEAN_RATE, dt);
        self.lean_pitch = chase(self.lean_pitch, clamp(pitch), LEAN_RATE, dt);
    }

    /// Where the model stands and how it is turned, facing `yaw`: lying down, back along the body over
    /// the centre; leaning, rocked by a hit and tipped with the slope on skis about the feet; a diver
    /// tipped about the middle of the body.
    fn place(&mut self, table: &Table, yaw: f64) {
        let k = &table.numbers;
        let back = k.lie_back * self.lie;
        // Laid where it stood upright, its feet are under the standing capsule's middle, not the ball's.
        let drop = if self.lain_upright { 0.0 } else { k.lie_drop * self.lie };
        let mut at = [yaw.sin() * back, -k.foot_offset + drop, yaw.cos() * back];
        // The model faces +z; the game's yaw 0 faces -z.
        let half = (yaw + PI) / 2.0;
        let mut q = [0.0, half.sin(), 0.0, half.cos()];
        let tip_x = self.lean_pitch + self.springs.tilt_x.x * 0.5 - self.ski * (1.0 - self.herring) * self.ski_rise.atan();
        let tip_z = self.lean_roll + self.springs.tilt_z.x * 0.5;
        if tip_x != 0.0 || tip_z != 0.0 {
            q = times(times(q, about([1.0, 0.0, 0.0], tip_x)), about([0.0, 0.0, 1.0], tip_z));
        }
        if self.canopy.facing().is_some() {
            // Whoever hangs under a canopy swings about their harness, as the wing leads.
            let harness = [0.0, f64::from(CHUTE_HARNESS), 0.0];
            let [ahead, right] = self.canopy.swing();
            let over = rotate(harness, q);
            q = times(times(q, about([1.0, 0.0, 0.0], ahead)), about([0.0, 0.0, 1.0], right));
            let swung = rotate(harness, q);
            at = std::array::from_fn(|i| at[i] + over[i] - swung[i]);
        }
        if self.dive_tilt != 0.0 {
            // A diver tips about the middle of the body, where the diving clips hold it.
            let middle = rotate([0.0, k.foot_offset, 0.0], q);
            at = std::array::from_fn(|i| at[i] + middle[i]);
            q = times(q, about([1.0, 0.0, 0.0], self.dive_tilt));
            let middle = rotate([0.0, k.foot_offset, 0.0], q);
            at = std::array::from_fn(|i| at[i] - middle[i]);
        }
        self.news.offset = at;
        self.news.orientation = q;
        self.placed = true;
        self.visible = self.shown && !self.gibbed;
    }
}

/// The worn backpack's bottom: this high above the feet standing, this much lower crouched, and this far
/// behind the body's middle, metres.
const PACK_Y: f64 = 0.85;
const PACK_CROUCH_DROP: f64 = 0.3;
const PACK_BACK: f64 = 0.2;

/// Everyone's gaits, by entity id, and what they read of the rig.
#[derive(Clone, Debug)]
pub struct Figures {
    pub table: Table,
    figures: HashMap<u32, Figure>,
}

impl Figures {
    pub fn new(rig: &Rig) -> Self {
        Self { table: Table::new(rig), figures: HashMap::new() }
    }

    /// Soldier `id`'s gait, begun as it is first seen if it has none.
    pub fn figure(&mut self, id: u32) -> &mut Figure {
        let table = &self.table;
        self.figures.entry(id).or_insert_with(|| Figure::new(table, id))
    }

    /// Soldier `id`'s gait and the table together, to move it on.
    pub fn with(&mut self, id: u32) -> (&Table, &mut Figure) {
        let table = &self.table;
        (table, self.figures.entry(id).or_insert_with(|| Figure::new(table, id)))
    }

    pub fn get(&self, id: u32) -> Option<&Figure> {
        self.figures.get(&id)
    }

    /// Forgets soldier `id`: it is gone.
    pub fn forget(&mut self, id: u32) {
        self.figures.remove(&id);
    }
}

#[cfg(test)]
mod follow_tests {
    use super::Follow;

    #[test]
    fn a_follow_closes_half_the_gap_in_its_half_life_and_settles_without_overshooting() {
        let mut follow = Follow::new(0.1);
        let mut most: f64 = 0.0;
        let mut at = 0.0;
        for step in 0..240 {
            at = follow.step(1.0, 1.0 / 120.0);
            most = most.max(at);
            if step == 11 {
                assert!(at > 0.3, "{at} at its half-life");
            }
        }
        assert!(most <= 1.0 + 1e-9, "{most}");
        assert!((at - 1.0).abs() < 1e-4, "{at}");
    }
}
