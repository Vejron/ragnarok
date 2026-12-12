//! Everyone on foot as they are drawn on the headset: which clips of the soldier's rig play, and how
//! much of each, from what the server says of them. It is the middle of the browser's
//! `client/src/render/character.ts`: the stride that keeps pace with the ground in four directions,
//! standing, crouched and lying, the jump, the fall, the parachute, the strokes in the water, and the
//! legs that stay put while the look turns, and getting up after a knockdown. What the browser lays
//! over that (the item raised to the eye, a reload, the lean and sway, feet fitted to the ground) is
//! not here yet; the ragdoll that knocks them down is `ragdoll.rs`.

use shared::consts::*;
use shared::items::*;
use shared::protocol::{FLAG_CROUCHING, FLAG_DEAD, FLAG_GROUNDED};
use shared::quant::{from_cm, from_mrad};
use shared::replicated::Replicated;
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};
use vkengine::rig::{Affine, Mix, Rig};

/// How the arms hold what is in hand, each with its own set of clips; `Free` with nothing in them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hold {
    Rifle,
    Pistol,
    /// In one hand, at the side: a grenade, a bandage.
    Carried,
    Shoulder,
    Free,
}

/// Each hold's prefix to a clip's name, as `build_character.py` bakes them.
const PREFIXES: [&str; 5] = ["", "pistol_", "hold_", "shoulder_", "free_"];

/// How `item` is held (`PRESENTATION` in the browser's `sim/items.ts`).
fn hold_of(item: u8) -> Hold {
    match item {
        ITEM_NONE => Hold::Free,
        ITEM_REVOLVER | ITEM_FLARE => Hold::Pistol,
        ITEM_AK5 | ITEM_SNIPER | ITEM_SHOTGUN | ITEM_AT_RIFLE => Hold::Rifle,
        ITEM_CARL_GUSTAF => Hold::Shoulder,
        _ => Hold::Carried,
    }
}

/// The prefix of the clips that hold `item` (`ITEM_*`).
pub fn hold_prefix(item: u8) -> &'static str {
    PREFIXES[hold_of(item) as usize]
}

/// The node of the soldier's file drawn in the hands of someone holding `item`, for those that have
/// one (`WEAPON_MESH` in the browser).
pub fn weapon_of(item: u8) -> Option<&'static str> {
    Some(match item {
        ITEM_AK5 => "weapon_ak5",
        ITEM_SNIPER => "weapon_sniper",
        ITEM_REVOLVER | ITEM_FLARE => "weapon_revolver",
        ITEM_SHOTGUN => "weapon_shotgun",
        ITEM_GRENADE => "weapon_grenade",
        ITEM_BANDAGE | ITEM_BRICKS => "weapon_bandage",
        ITEM_CARL_GUSTAF => "weapon_carl_gustaf",
        ITEM_AT_RIFLE => "weapon_at_rifle",
        _ => return None,
    })
}

/// Every weapon node there is to draw.
pub const WEAPONS: [&str; 8] = ["weapon_ak5", "weapon_sniper", "weapon_revolver", "weapon_shotgun", "weapon_grenade", "weapon_bandage", "weapon_carl_gustaf", "weapon_at_rifle"];

/// The clips every hold has its own of, before its prefix. The four ways of a gait are forward, back,
/// left and right, in that order.
const HELD: [&str; 22] = [
    "idle",
    "walk_fwd",
    "walk_back",
    "walk_left",
    "walk_right",
    "run_fwd",
    "run_back",
    "run_left",
    "run_right",
    "crouch_idle",
    "crouch_fwd",
    "crouch_back",
    "crouch_left",
    "crouch_right",
    "crawl_idle",
    "crawl_fwd",
    "crawl_back",
    "crawl_left",
    "crawl_right",
    "jump_air",
    "slide",
    "sit",
];
const IDLE: usize = 0;
const WALK: usize = 1;
const RUN: usize = 5;
const CROUCH_IDLE: usize = 9;
const CROUCH: usize = 10;
const CRAWL_IDLE: usize = 14;
const CRAWL: usize = 15;
const JUMP_AIR: usize = 19;
const SLIDE: usize = 20;
const SIT: usize = 21;

/// The ground speed at which each of `HELD`'s feet stop sliding, m/s (`SPEED_OF` in the browser); 0
/// for a clip that is not a stride. The sidesteps (the build measures 1.93 m/s walking and 3.74 running)
/// and the crouch's steps back and to the side are played slower than their feet, which slide, rather
/// than seven steps a second and more. The browser turns the legs to run forward when going fast to
/// the side, the waist twisting back to the look (`legTurn`); a figure here has no twist, so it faces
/// where its legs do, and sidesteps.
const PACES: [f32; 22] = [0.0, 5.18, 3.55, 2.97, 2.97, 7.98, 6.06, 5.6, 5.6, 0.0, 0.7, 1.71, 1.49, 1.49, 0.0, 0.7, 0.7, 0.7, 0.7, 0.0, 0.0, 0.0];

/// How far under the seat's head point the model's origin is in the `sit` clip, metres, and how far
/// ahead of it, so that the sitter's head lands on that point (`SIT_HEAD` and `SIT_HEAD_BACK` in the
/// browser's `render/character.ts`).
pub const SIT_HEAD: f32 = 1.162;
pub const SIT_HEAD_BACK: f32 = 0.008;

/// The clips that are the same whatever is held.
const BARE: [&str; 8] = ["freefall", "chute", "swim_tread", "swim_fwd", "dive_idle", "dive_fwd", "zombie_idle", "zombie_walk"];
const FREEFALL: usize = 0;
const CHUTE: usize = 1;
const SWIM_TREAD: usize = 2;
const SWIM_FWD: usize = 3;
const DIVE_IDLE: usize = 4;
const DIVE_FWD: usize = 5;
const ZOMBIE_IDLE: usize = 6;
const ZOMBIE_WALK: usize = 7;

/// Below this over the ground, m/s, someone stands still, and from `FULL_STEP` they are all stride.
const STILL_SPEED: f32 = 0.3;
const FULL_STEP: f32 = 1.4;
/// How fast a clip's weight goes to where it is wanted, and the air, the crouch, lying down and the
/// fall with their own, each a share closed a second.
const BLEND_RATE: f32 = 12.0;
const AIR_RATE: f32 = 10.0;
const CROUCH_RATE: f32 = 10.0;
const LIE_RATE: f32 = 5.0;
const FALL_RATE: f32 = 4.0;
const SLIDE_RATE: f32 = 14.0;
/// Falling faster than this, m/s, or off the ground for longer than `FREEFALL_AFTER` seconds, is a
/// freefall and no jump.
const FREEFALL_VY: f32 = 9.0;
const FREEFALL_AFTER: f32 = 0.9;
/// Standing still, the legs stay put until the look has turned this far from them, radians, then
/// turn to it at `TURN_RATE` until within `TWIST_SETTLED`.
const TWIST_LIMIT: f32 = 1.0;
const TWIST_SETTLED: f32 = 0.08;
const TURN_RATE: f32 = 9.0;
/// How fast the feet step sideways for each radian a second the legs turn on the spot, m/s.
const STEP_PER_TURN: f32 = 0.35;
/// Through the water slower than `SWIM_STILL`, m/s, is treading it, and from `SWIM_FULL` all stroke.
const SWIM_STILL: f32 = 0.3;
const SWIM_FULL: f32 = 1.2;
/// The water one stroke covers, metres, and the slowest the arms go, m/s.
const SWIM_STROKE: f32 = 2.8;
const SWIM_PACE: f32 = 0.6;
/// The ground one shamble of a zombie covers in a second of its clip, m/s.
const ZOMBIE_WALK_SPEED: f32 = 1.02;
/// How far back the model is drawn lying down, metres: the crawl clips lie face down from the feet at
/// the model's origin, with the hips this far ahead of them.
const LIE_BACK: f32 = 0.901;
/// The clips of getting up off the back and off the belly, and how long it takes, seconds.
const GETUP: [&str; 2] = ["getup_back", "getup_front"];
const GETUP_TIME: f32 = GETUP_TICKS as f32 / TICK_RATE as f32;
/// Where in the stride each foot comes down, 0 to 1 (`FOOTFALLS`), and how hard a step lands
/// walking, running, crouched and crawling, 0 to 1.
const FOOTFALLS: [f32; 2] = [0.25, 0.75];
const HARD_WALK: f32 = 0.5;
const HARD_RUN: f32 = 1.0;
const HARD_CROUCH: f32 = 0.25;
const HARD_CRAWL: f32 = 0.0;

/// Whether a cycle going from `before` to `after` (0 to 1, wrapping) passed `at`.
fn crossed(before: f32, after: f32, at: f32) -> bool {
    if after >= before { before < at && at <= after } else { before < at || at <= after }
}

/// A clip weighing less than this that is no longer wanted is dropped.
const FADED: f32 = 1e-4;

fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// `current` gone towards `target`, closing `rate` of the gap a second.
fn chase(current: f32, target: f32, rate: f32, dt: f32) -> f32 {
    current + (target - current) * (1.0 - (-rate * dt).exp())
}

/// An angle as the same one within half a turn of 0, radians.
fn wrap(angle: f32) -> f32 {
    (angle + PI).rem_euclid(TAU) - PI
}

/// What moves a clip on.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Timing {
    /// The stride, which keeps pace with the ground.
    Stride,
    /// The slow breathing of standing, crouching or lying still.
    Idle,
    /// As far through as the idle is, whatever its own length: the jump.
    IdleShare,
    /// Its own time, round and round: falling, hanging, treading water.
    Clock,
    /// The swimming stroke.
    Stroke,
    /// A zombie's shamble.
    Shamble,
    /// Once through over `GETUP_TIME`, as far as getting up has gone.
    Getup,
}

/// A clip that plays in someone's pose.
#[derive(Clone, Copy, Debug)]
struct Playing {
    clip: usize,
    weight: f32,
    timing: Timing,
    /// A stride's pace, m/s; 0 otherwise.
    pace: f32,
    /// How hard a stride's feet come down, 0 a crawl's shuffle to 1 a run; 0 for the rest.
    hard: f32,
}

/// What the server says of someone on foot, as their figure needs it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Seen {
    /// Where they look, radians about +y: 0 is north (-z).
    pub yaw: f32,
    /// Over the ground, x and z, and upwards, m/s.
    pub velocity: [f32; 2],
    pub rising: f32,
    pub grounded: bool,
    pub crouching: bool,
    /// Sliding along crouched after a knock.
    pub sliding: bool,
    pub prone: bool,
    pub chute: bool,
    /// 0 on land, 1 swimming, 2 dived under.
    pub swim: u8,
    /// `ITEM_*`: what is in hand.
    pub held: u8,
    pub zombie: bool,
    /// Sitting in a vehicle's seat, facing the way it does (`yaw`): the hold's `sit` clip alone.
    pub sitting: bool,
}

impl Seen {
    /// What `entity`, moving at `velocity` over the ground, shows of itself.
    pub fn of(entity: &Replicated, velocity: [f32; 2], zombie: bool) -> Self {
        let flags = entity.flags.clone().unwrap_or_default();
        let dead = flags.flags & FLAG_DEAD != 0;
        let grounded = flags.flags & FLAG_GROUNDED != 0;
        let crouching = flags.flags & FLAG_CROUCHING != 0;
        let knock = entity.motion.as_ref().map_or(0.0, |motion| from_cm(i32::from(motion.knock_x)).hypot(from_cm(i32::from(motion.knock_z))));
        Self {
            yaw: entity.heading.as_ref().map_or(0.0, |heading| from_mrad(heading.yaw)),
            velocity,
            rising: entity.motion.as_ref().map_or(0.0, |motion| from_cm(i32::from(motion.vy))),
            grounded,
            crouching,
            sliding: crouching && grounded && knock > SLIDE_MIN_SPEED,
            // The dead and the knocked down lie as their ragdoll has them, or else in the crawl's pose.
            prone: dead || flags.stance == STANCE_PRONE || flags.stance == STANCE_DOWN,
            chute: flags.stance == STANCE_CHUTE,
            swim: match flags.stance {
                _ if dead => 0,
                STANCE_SWIM => 1,
                STANCE_DIVE => 2,
                _ => 0,
            },
            held: if zombie { ITEM_NONE } else { flags.held },
            zombie,
            sitting: false,
        }
    }
}

/// One person's pose as it carries over from frame to frame.
#[derive(Clone, Debug, Default)]
struct Gait {
    playing: Vec<Playing>,
    /// How far through the stride, the stroke and the shamble, 0 to 1, and the idle and the clock, seconds.
    phase: f32,
    stroke: f32,
    shamble: f32,
    idle: f32,
    clock: f32,
    /// How much in the air, crouched, lying, sliding, falling, hanging, in the water and under it, 0 to 1.
    air: f32,
    crouch: f32,
    lie: f32,
    slide: f32,
    fall: f32,
    hang: f32,
    wet: f32,
    under: f32,
    /// Seconds off the ground.
    aloft: f32,
    /// Where the legs face, radians, and whether they are turning to the look.
    body: Option<f32>,
    turning: bool,
    /// Getting up after a knockdown: the clip, and seconds since it started.
    rising: Option<(usize, f32)>,
    /// The frame they were last drawn in.
    frame: u64,
    /// A foot came down this frame, this hard, 0 to 1.
    step: Option<f32>,
}

/// The clips of the rig by what they are for.
struct Clips {
    /// `HELD` for each hold.
    held: [[Option<usize>; 22]; 5],
    bare: [Option<usize>; 8],
    /// `GETUP`.
    getup: [Option<usize>; 2],
    /// How long the armed idle is, seconds: the idle's time wraps by it.
    idle: f32,
}

/// Everyone on foot: the rig, and each one's pose from the frame before.
pub struct Figures {
    pub rig: Rig,
    clips: Clips,
    gaits: HashMap<u32, Gait>,
    mix: Mix,
    frame: u64,
}

/// Where a figure is drawn, and how much it is lying down.
#[derive(Clone, Copy, Debug)]
pub struct Stood {
    /// Where the model's origin, at its feet, is from the capsule's centre, metres.
    pub offset: [f32; 3],
    /// How it is turned, a unit quaternion x, y, z, w.
    pub orientation: [f32; 4],
    /// A foot came down this frame, this hard: 0 a crawl's shuffle to 1 a run.
    pub step: Option<f32>,
}

impl Figures {
    pub fn new(rig: Rig) -> Self {
        let held = std::array::from_fn(|hold| std::array::from_fn(|base| rig.clip(&format!("{}{}", PREFIXES[hold], HELD[base]))));
        let bare = std::array::from_fn(|base| rig.clip(BARE[base]));
        let getup = GETUP.map(|name| rig.clip(name));
        let idle = rig.clip("idle").map_or(1.0, |clip| rig.clips[clip].duration.max(0.1));
        Self { rig, clips: Clips { held, bare, getup, idle }, gaits: HashMap::new(), mix: Mix::default(), frame: 0 }
    }

    /// `id` gets up from lying where their ragdoll let them go: off their back or their belly,
    /// facing `yaw` (radians about +y, 0 faces -z), from their next pose on (`endRagdoll` in the browser).
    pub fn rise(&mut self, id: u32, back: bool, yaw: f32) {
        let Some(clip) = self.clips.getup[usize::from(!back)] else { return };
        let gait = self.gaits.entry(id).or_default();
        gait.rising = Some((clip, 0.0));
        gait.body = Some(yaw);
        gait.turning = false;
        // The clip lies on the ground itself, all of it at once.
        gait.lie = 0.0;
        gait.crouch = 0.0;
        gait.slide = 0.0;
        gait.playing = vec![Playing { clip, weight: 1.0, timing: Timing::Getup, pace: 0.0, hard: 0.0 }];
    }

    /// Starts a frame: those not posed in the one before are forgotten.
    pub fn begin(&mut self) {
        let frame = self.frame;
        self.gaits.retain(|_, gait| gait.frame == frame);
        self.frame += 1;
    }

    /// Moves `id`'s pose on by `dt` seconds to what is `seen` of them, adds its matrices to `joints`
    /// and says where to stand it.
    pub fn pose(&mut self, id: u32, seen: &Seen, dt: f32, joints: &mut Vec<Affine>) -> Stood {
        let gait = self.gaits.entry(id).or_default();
        gait.frame = self.frame;
        let facing = gait.step(seen, &self.clips, &self.rig, dt);
        self.mix.clear();
        for playing in &gait.playing {
            let length = self.rig.clips[playing.clip].duration;
            let time = match playing.timing {
                Timing::Stride => gait.phase * length,
                Timing::Idle => gait.idle % length.max(1e-3),
                Timing::IdleShare => gait.idle / self.clips.idle * length,
                Timing::Clock => gait.clock % length.max(1e-3),
                Timing::Stroke => gait.stroke * length,
                Timing::Shamble => gait.shamble * length,
                Timing::Getup => gait.rising.map_or(1.0, |(_, time)| (time / GETUP_TIME).min(1.0)) * length,
            };
            self.mix.add(&self.rig, playing.clip, time, playing.weight);
        }
        self.rig.skin(&self.mix.pose(&self.rig), joints);
        // Lying down, the capsule's centre is lower already: the feet's ground is as far under it as
        // ever, and the model goes back along itself so it lies over the centre.
        let back = LIE_BACK * gait.lie;
        let offset = [facing.sin() * back, -STAND_CENTRE + (STAND_CENTRE - PRONE_CENTRE) * gait.lie, facing.cos() * back];
        // The model faces +z, and a yaw of 0 looks along -z.
        let half = (facing + PI) * 0.5;
        Stood { offset, orientation: [0.0, half.sin(), 0.0, half.cos()], step: gait.step }
    }
}

impl Gait {
    /// Moves everything on by `dt` seconds and leaves in `playing` the clips to mix. Returns where
    /// the body faces, radians.
    fn step(&mut self, seen: &Seen, clips: &Clips, rig: &Rig, dt: f32) -> f32 {
        let [vx, vz] = seen.velocity;
        let swimming = seen.swim > 0;
        self.step = None;
        self.clock += dt;
        self.idle = (self.idle + dt) % clips.idle;
        self.wet = chase(self.wet, if swimming { 1.0 } else { 0.0 }, BLEND_RATE, dt);
        self.under = chase(self.under, if seen.swim == 2 { 1.0 } else { 0.0 }, BLEND_RATE, dt);
        // In the water nothing falls or lands.
        let grounded = seen.grounded || swimming;
        self.aloft = if grounded { 0.0 } else { self.aloft + dt };
        let falling = !grounded && !seen.chute && (seen.rising < -FREEFALL_VY || self.aloft > FREEFALL_AFTER);
        self.fall = chase(self.fall, if falling { 1.0 } else { 0.0 }, FALL_RATE, dt);
        self.hang = chase(self.hang, if seen.chute && !grounded { 1.0 } else { 0.0 }, FALL_RATE, dt);
        // In a seat they sit, and that alone, facing the way the seat does.
        if seen.sitting
            && let Some(clip) = clips.held[hold_of(seen.held) as usize][SIT]
        {
            self.playing = vec![Playing { clip, weight: 1.0, timing: Timing::Idle, pace: 0.0, hard: 0.0 }];
            (self.air, self.crouch, self.lie, self.slide, self.fall, self.hang, self.wet, self.under) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
            self.rising = None;
            self.body = Some(seen.yaw);
            return seen.yaw;
        }
        // Getting up plays alone, facing as it started, until it is done or they are down again.
        if let Some((clip, time)) = &mut self.rising {
            *time += dt;
            if *time < GETUP_TIME && !seen.prone {
                let clip = *clip;
                for playing in &mut self.playing {
                    playing.weight = if playing.clip == clip { 1.0 } else { 0.0 };
                }
                self.playing.retain(|playing| playing.weight > 0.0);
                return self.body.unwrap_or(seen.yaw);
            }
            self.rising = None;
        }

        // Where the legs face: standing still they stay put while the look turns, until it has turned
        // too far; otherwise they face where it looks.
        let speed_now = vx.hypot(vz);
        let free = speed_now > STILL_SPEED || !grounded || seen.prone || self.lie > 0.3 || seen.sliding || seen.crouching;
        let mut body = self.body.unwrap_or(seen.yaw);
        let gap = wrap(seen.yaw - body);
        if free || gap.abs() > TWIST_LIMIT {
            self.turning = true;
        } else if gap.abs() < TWIST_SETTLED {
            self.turning = false;
        }
        let before = body;
        if self.turning {
            body = wrap(body + gap * (1.0 - (-(if free { BLEND_RATE * 2.0 } else { TURN_RATE }) * dt).exp()));
        }
        self.body = Some(body);
        // Turning on the spot steps the feet round, sideways the way it turns.
        let turn_rate = if dt > 0.0 { wrap(body - before) / dt } else { 0.0 };
        let stepping = if free { 0.0 } else { turn_rate.abs() * STEP_PER_TURN };

        // The velocity in the body's frame: forward is -z at a yaw of 0, right is +x.
        let (sin, cos) = body.sin_cos();
        let forward = if stepping > 0.0 { 0.0 } else { -(vx * sin + vz * cos) };
        let right = if stepping > 0.0 { if turn_rate > 0.0 { -stepping } else { stepping } } else { vx * cos - vz * sin };
        let speed = forward.hypot(right);

        self.air = chase(self.air, if grounded { 0.0 } else { 1.0 }, AIR_RATE, dt);
        self.crouch = chase(self.crouch, if seen.crouching { 1.0 } else { 0.0 }, CROUCH_RATE, dt);
        self.lie = chase(self.lie, if seen.prone { 1.0 } else { 0.0 }, LIE_RATE, dt);
        self.slide = chase(self.slide, if seen.sliding && seen.crouching { 1.0 } else { 0.0 }, SLIDE_RATE, dt);
        let dry = 1.0 - self.wet;
        let ground = (1.0 - self.air) * dry;
        let standing = ground * (1.0 - self.crouch) * (1.0 - self.lie);
        let low = ground * self.crouch * (1.0 - self.slide) * (1.0 - self.lie);
        let crawl = ground * self.lie;
        let sliding = ground * self.crouch * self.slide * (1.0 - self.lie);
        // How much of the standing weight is stride, and how much of that is a run.
        let moving = smoothstep(STILL_SPEED, FULL_STEP, speed);
        let running = smoothstep(WALK_SPEED + 0.4, RUN_SPEED - 0.6, speed);

        // What is wanted of each clip. Every other is pulled to nothing, so a change of hold crossfades.
        let hold = hold_of(seen.held) as usize;
        let mut wanted: Vec<Playing> = Vec::with_capacity(24);
        let mut want = |clip: Option<usize>, weight: f32, timing: Timing, pace: f32, hard: f32| {
            if let Some(clip) = clip.filter(|_| weight > 0.0) {
                wanted.push(Playing { clip, weight, timing, pace, hard });
            }
        };
        let along = [forward.max(0.0), (-forward).max(0.0), (-right).max(0.0), right.max(0.0)];
        let total = along.iter().sum::<f32>().max(1e-6);
        let (still, strode) = if seen.zombie { (clips.bare[ZOMBIE_IDLE], clips.bare[ZOMBIE_WALK]) } else { (clips.held[hold][IDLE], None) };
        for (way, along) in along.into_iter().enumerate() {
            let share = along / total;
            if seen.zombie {
                // A zombie shambles whichever way it goes.
                want(strode, standing * moving * share, Timing::Shamble, 0.0, 0.0);
            } else {
                want(clips.held[hold][WALK + way], standing * moving * (1.0 - running) * share, Timing::Stride, PACES[WALK + way], HARD_WALK);
                want(clips.held[hold][RUN + way], standing * moving * running * share, Timing::Stride, PACES[RUN + way], HARD_RUN);
            }
            want(clips.held[hold][CROUCH + way], low * moving * share, Timing::Stride, PACES[CROUCH + way], HARD_CROUCH);
            want(clips.held[hold][CRAWL + way], crawl * moving * share, Timing::Stride, PACES[CRAWL + way], HARD_CRAWL);
        }
        want(still, standing * (1.0 - moving), if seen.zombie { Timing::Clock } else { Timing::Idle }, 0.0, 0.0);
        want(clips.held[hold][CROUCH_IDLE], low * (1.0 - moving), Timing::Idle, 0.0, 0.0);
        want(clips.held[hold][CRAWL_IDLE], crawl * (1.0 - moving), Timing::Idle, 0.0, 0.0);
        want(clips.held[hold][SLIDE], sliding, Timing::Idle, 0.0, 0.0);
        // In the air: a jump, a freefall, or hanging under the canopy.
        let aloft = self.air * dry;
        want(clips.held[hold][JUMP_AIR], aloft * (1.0 - self.fall) * (1.0 - self.hang), Timing::IdleShare, 0.0, 0.0);
        want(clips.bare[FREEFALL], aloft * self.fall * (1.0 - self.hang), Timing::Clock, 0.0, 0.0);
        want(clips.bare[CHUTE], aloft * self.hang, Timing::Clock, 0.0, 0.0);
        // In the water: treading it or stroking through it, at the surface or under.
        let through = speed_now.hypot(seen.rising * self.under);
        let stroke = smoothstep(SWIM_STILL, SWIM_FULL, through);
        let (surface, deep) = (self.wet * (1.0 - self.under), self.wet * self.under);
        want(clips.bare[SWIM_TREAD], surface * (1.0 - stroke), Timing::Clock, 0.0, 0.0);
        want(clips.bare[SWIM_FWD], surface * stroke, Timing::Stroke, 0.0, 0.0);
        want(clips.bare[DIVE_IDLE], deep * (1.0 - stroke), Timing::Clock, 0.0, 0.0);
        want(clips.bare[DIVE_FWD], deep * stroke, Timing::Stroke, 0.0, 0.0);
        self.stroke = (self.stroke + dt * through.max(SWIM_PACE) / SWIM_STROKE) % 1.0;
        if let Some(walk) = clips.bare[ZOMBIE_WALK] {
            self.shamble = (self.shamble + dt * speed / (ZOMBIE_WALK_SPEED * rig.clips[walk].duration.max(1e-3))) % 1.0;
        }

        // Weights chase what is wanted of them; both add up to one, so the mix stays a mix. Someone
        // new is as wanted at once.
        let fresh = self.playing.is_empty();
        for playing in &mut self.playing {
            let target = wanted.iter().find(|wanted| wanted.clip == playing.clip).map_or(0.0, |wanted| wanted.weight);
            playing.weight = chase(playing.weight, target, BLEND_RATE, dt);
        }
        for wanted in &wanted {
            if !self.playing.iter().any(|playing| playing.clip == wanted.clip) {
                self.playing.push(Playing { weight: if fresh { wanted.weight } else { 0.0 }, ..*wanted });
            }
        }
        self.playing.retain(|playing| playing.weight >= FADED || wanted.iter().any(|wanted| wanted.clip == playing.clip));
        let sum: f32 = self.playing.iter().map(|playing| playing.weight).sum();
        if sum > 0.0 {
            for playing in &mut self.playing {
                playing.weight /= sum;
            }
        }

        // The stride advances by the ground covered, so the feet keep up with it at any speed.
        let (mut stride, mut striding) = (0.0, 0.0);
        for playing in self.playing.iter().filter(|playing| playing.pace > 0.0) {
            stride += playing.weight * playing.pace * rig.clips[playing.clip].duration;
            striding += playing.weight;
        }
        let before = self.phase;
        if striding > 0.0 && stride > 0.0 {
            self.phase = (self.phase + dt * speed * striding / stride) % 1.0;
        }
        // A foot comes down where the stride passes one of `FOOTFALLS`, on foot: not swimming, in
        // the air or getting up, and with most of the weight on the stride (the browser's `footfalls`).
        if !swimming && self.air <= 0.5 && FOOTFALLS.iter().any(|&at| crossed(before, self.phase, at)) {
            let feet: f32 = self.playing.iter().filter(|playing| playing.timing == Timing::Stride).map(|playing| playing.weight).sum();
            let hard: f32 = self.playing.iter().filter(|playing| playing.timing == Timing::Stride).map(|playing| playing.weight * playing.hard).sum();
            if feet >= 0.4 {
                self.step = Some(hard / feet);
            }
        }
        body
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use vkengine::models::Model;

    fn figures() -> Figures {
        let bytes = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../client/public/models/player.glb")).expect("the soldier");
        Figures::new(Model::read(&bytes).unwrap().rig().unwrap())
    }

    /// Someone seen the same way for `seconds`, and the names of what then plays with its weight.
    fn settled(figures: &mut Figures, seen: &Seen, seconds: f32) -> Vec<(String, f32)> {
        let mut joints = Vec::new();
        for _ in 0..(seconds * 90.0) as usize {
            figures.begin();
            joints.clear();
            figures.pose(1, seen, 1.0 / 90.0, &mut joints);
        }
        assert_eq!(joints.len(), figures.rig.joints.len());
        let mut playing: Vec<(String, f32)> = figures.gaits[&1].playing.iter().map(|playing| (figures.rig.clips[playing.clip].name.clone(), playing.weight)).collect();
        playing.sort_by(|a, b| b.1.total_cmp(&a.1));
        playing
    }

    const STOOD: Seen = Seen { yaw: 0.0, velocity: [0.0, 0.0], rising: 0.0, grounded: true, crouching: false, sliding: false, prone: false, chute: false, swim: 0, held: ITEM_AK5, zombie: false, sitting: false };

    #[test]
    fn every_clip_a_figure_can_ask_for_is_in_the_soldiers_file() {
        let figures = figures();
        for (hold, held) in figures.clips.held.iter().enumerate() {
            for (base, clip) in held.iter().enumerate() {
                assert!(clip.is_some(), "no {}{}", PREFIXES[hold], HELD[base]);
            }
        }
        assert!(figures.clips.bare.iter().all(Option::is_some));
    }

    #[test]
    fn someone_in_a_seat_sits_with_what_they_hold_and_their_head_where_the_seat_puts_it() {
        let mut figures = figures();
        let playing = settled(&mut figures, &Seen { sitting: true, held: ITEM_NONE, ..STOOD }, 0.5);
        assert_eq!(playing, vec![("free_sit".to_string(), 1.0)]);
        let playing = settled(&mut figures, &Seen { sitting: true, ..STOOD }, 0.5);
        assert_eq!(playing, vec![("sit".to_string(), 1.0)]);
        // The head's middle, a few centimetres over its joint (`HEAD_MIDDLE` in people.py), is `SIT_HEAD`
        // over the model's origin.
        let rig = &figures.rig;
        let mut mix = Mix::default();
        mix.add(rig, rig.clip("sit").unwrap(), 0.0, 1.0);
        let head = vkengine::rig::apply(&rig.placed(&mix.pose(rig))[rig.joint("head").expect("a head")], [0.0; 3]);
        assert!((head[1] + 0.03 - SIT_HEAD).abs() < 0.05, "{head:?}");
        // Out of the seat they stand again.
        let playing = settled(&mut figures, &STOOD, 1.0);
        assert!(playing[0].0 == "idle" && playing[0].1 > 0.99, "{playing:?}");
    }

    #[test]
    fn someone_standing_with_a_rifle_idles_with_it_and_with_nothing_idles_with_free_hands() {
        let mut figures = figures();
        let playing = settled(&mut figures, &STOOD, 1.0);
        assert!(playing[0].0 == "idle" && playing[0].1 > 0.99, "{playing:?}");
        let playing = settled(&mut figures, &Seen { held: ITEM_NONE, ..STOOD }, 1.0);
        assert!(playing[0].0 == "free_idle" && playing[0].1 > 0.99, "{playing:?}");
    }

    #[test]
    fn someone_going_north_at_a_run_runs_forward_and_going_east_while_looking_north_steps_right() {
        let mut figures = figures();
        let playing = settled(&mut figures, &Seen { velocity: [0.0, -RUN_SPEED], ..STOOD }, 1.0);
        assert!(playing[0].0 == "run_fwd" && playing[0].1 > 0.95, "{playing:?}");
        // The stride has gone round: it keeps pace with the ground.
        assert!(figures.gaits[&1].phase > 0.0);
        let playing = settled(&mut figures, &Seen { velocity: [3.0, 0.0], ..STOOD }, 1.0);
        assert!(playing[0].0 == "walk_right" && playing[0].1 > 0.95, "{playing:?}");
    }

    #[test]
    fn feet_come_down_twice_a_stride_harder_running_than_walking_and_not_at_all_standing_or_swimming() {
        let mut figures = figures();
        // The feet that came down in `seconds` of being seen so, and how hard each.
        let steps = |figures: &mut Figures, seen: Seen, seconds: f32| {
            let mut joints = Vec::new();
            let mut steps = Vec::new();
            for _ in 0..(seconds * 90.0) as usize {
                figures.begin();
                joints.clear();
                steps.extend(figures.pose(1, &seen, 1.0 / 90.0, &mut joints).step);
            }
            steps
        };
        steps(&mut figures, Seen { velocity: [0.0, -RUN_SPEED], ..STOOD }, 1.0);
        let run = steps(&mut figures, Seen { velocity: [0.0, -RUN_SPEED], ..STOOD }, 2.0);
        // A run's stride is its pace times its length a cycle, two feet a cycle.
        let rig = &figures.rig;
        let cycle = PACES[RUN] * rig.clips[rig.clip("run_fwd").unwrap()].duration;
        let expected = 2.0 * 2.0 * RUN_SPEED / cycle;
        assert!((run.len() as f32 - expected).abs() <= 1.0, "{} steps, {expected} expected", run.len());
        assert!(run.iter().all(|&hard| hard > 0.95), "{run:?}");
        steps(&mut figures, Seen { velocity: [0.0, -WALK_SPEED], ..STOOD }, 1.0);
        let walk = steps(&mut figures, Seen { velocity: [0.0, -WALK_SPEED], ..STOOD }, 2.0);
        assert!(!walk.is_empty() && walk.iter().all(|&hard| (hard - HARD_WALK).abs() < 0.1), "{walk:?}");
        steps(&mut figures, STOOD, 1.0);
        assert!(steps(&mut figures, STOOD, 2.0).is_empty());
        assert!(steps(&mut figures, Seen { swim: 1, grounded: false, velocity: [0.0, -1.5], ..STOOD }, 2.0).is_empty());
    }

    #[test]
    fn crouching_lying_falling_hanging_and_swimming_each_play_their_own_clips() {
        let mut figures = figures();
        let top = |figures: &mut Figures, seen: Seen| settled(figures, &seen, 2.0)[0].0.clone();
        assert_eq!(top(&mut figures, Seen { crouching: true, ..STOOD }), "crouch_idle");
        assert_eq!(top(&mut figures, Seen { prone: true, velocity: [0.0, -1.5], ..STOOD }), "crawl_fwd");
        assert_eq!(top(&mut figures, Seen { grounded: false, rising: -20.0, ..STOOD }), "freefall");
        assert_eq!(top(&mut figures, Seen { grounded: false, chute: true, rising: -5.0, ..STOOD }), "chute");
        assert_eq!(top(&mut figures, Seen { swim: 1, grounded: false, velocity: [0.0, -1.5], ..STOOD }), "swim_fwd");
        assert_eq!(top(&mut figures, Seen { zombie: true, held: ITEM_NONE, velocity: [0.0, -1.0], ..STOOD }), "zombie_walk");
    }

    #[test]
    fn the_legs_stay_put_while_the_look_turns_a_little_and_follow_once_it_has_turned_far() {
        let mut figures = figures();
        settled(&mut figures, &STOOD, 0.5);
        settled(&mut figures, &Seen { yaw: 0.5, ..STOOD }, 1.0);
        assert!(figures.gaits[&1].body.unwrap().abs() < 1e-3);
        settled(&mut figures, &Seen { yaw: 1.5, ..STOOD }, 2.0);
        assert!((figures.gaits[&1].body.unwrap() - 1.5).abs() < 0.1);
    }

    #[test]
    fn getting_up_plays_the_clip_off_the_side_they_lay_on_alone_facing_as_it_started_then_hands_back_to_standing() {
        let mut figures = figures();
        settled(&mut figures, &Seen { prone: true, ..STOOD }, 1.0);
        figures.rise(1, true, 1.0);
        let playing = settled(&mut figures, &STOOD, 0.5);
        assert_eq!(playing.len(), 1);
        assert_eq!(playing[0].0, "getup_back");
        assert!((figures.gaits[&1].body.unwrap() - 1.0).abs() < 1e-4, "it faces as it started, whatever the look");
        let playing = settled(&mut figures, &STOOD, 2.0);
        assert!(playing[0].0 == "idle" && playing[0].1 > 0.99, "{playing:?}");
        figures.rise(1, false, 0.0);
        assert_eq!(settled(&mut figures, &STOOD, 0.2)[0].0, "getup_front");
        let playing = settled(&mut figures, &Seen { prone: true, ..STOOD }, 0.2);
        assert_ne!(playing[0].0, "getup_front", "knocked down again, it stops");
    }

    #[test]
    fn someone_not_posed_for_a_frame_is_forgotten() {
        let mut figures = figures();
        settled(&mut figures, &STOOD, 0.1);
        figures.begin();
        figures.begin();
        assert!(figures.gaits.is_empty());
    }
}
