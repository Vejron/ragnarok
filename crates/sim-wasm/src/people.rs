//! The people for the browser ([PEOPLE.md](../../../docs/PEOPLE.md),
//! [PEOPLE.md#the-far-crowd](../../../docs/PEOPLE.md#the-far-crowd)): each soldier's gait (`client_core::figure::gait`), told
//! what it is doing (`tell`) and what is seen of it each frame (`update` on foot, `seat` in a vehicle),
//! posed here. A soldier drawn on its own bones gets its pose back to put on them (`localsPtr`) with
//! what is laid on after the inertia that smooths it (`opsPtr`); one drawn with the far crowd is posed
//! into the skin kept by its key, and placed in the world each frame straight into what the far crowd's
//! skin sends the GPU (`frame`, `outPtr`). What the scene makes of a pose comes back as numbers
//! (`newsPtr`). Everything crosses in this module's memory, in buffers made once that never move.
//! `client/src/render/people.ts` wraps it.
//!
//! Near the camera the pose for the bones is laid on here too (`client_core::figure::ik`): the jumps in
//! it smoothed, the head's sway, the feet stood on the browser's ground (`setGround`), the gun's kick and
//! the left hand's grip, so what comes back is the pose to draw.
//!
//! The ragdolls are here too (`client_core::figure::ragdoll`, SOLDIER.md#knockdown): each soldier and ape
//! drawn is told as it is seen (`fallen`, `apeFallen`), a killing blow as it is heard (`kill`), and
//! once a frame they are brought into line and run on among the world's scenery (`ragdolls`), made
//! from the pose each was last drawn in, which is kept here by its key. A body a ragdoll has is posed
//! by it (`doll`), and one just up from a knockdown eased out of how it lay as its gait poses it.

use crate::ClientSim;
use client_core::figure::canopy::{self, Canopy};
use client_core::figure::far::{self, LOCAL, PLACED};
use client_core::figure::gait::{Door, Figure, Op, Seat, Seen, Table};
use client_core::figure::ik::{self, Ik, Posing, Told};
use client_core::figure::ragdoll::{APE_HEAD_LENGTH, Bodies, Body, Carriage, Dolls, Fallen, HEAD_LENGTH, Held};
use client_core::rig::{Layer, Local, Rig};
use sim::Physics;
use std::collections::HashMap;
use wasm_bindgen::prelude::*;

/// Added to an ape's key for its ragdoll (`apeFallen`, `doll`), so it is never a soldier's.
pub const APE: u32 = 0x4000_0000;

#[wasm_bindgen]
extern "C" {
    /// The browser's ground (`Crowd.groundAt`), as an object `{ at(x, z) }`: the terrain's height under
    /// (x, z), metres, NaN where its tile is not loaded.
    pub type Ground;
    #[wasm_bindgen(method)]
    pub(crate) fn at(this: &Ground, x: f64, z: f64) -> f64;
}

/// What a soldier is told between frames (`People::tell`), with its numbers `a` to `d`; a number that
/// may be left out is NaN for none.
#[wasm_bindgen]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tell {
    /// `a`, the item in hand (`ITEM_*`, 0 for none).
    Held = 1,
    /// `a`, 1 while aim is held.
    Aiming,
    /// `a`, how far through reloading the gun in hand, 0 to 1, or NaN for not reloading.
    Reload,
    /// `a`, 1 while the gun in hand is being reloaded; `b`, how far, where that is known, else NaN.
    ReloadOn,
    /// It fired.
    Fire,
    /// A hit on part `a` (`PART_*`, or a limb's `LIMB_*`) from bearing `b`, radians, that took `c`.
    Flinch,
    /// Its last hit as `struck` replicates it: the count `a` (NaN for none), the part `b`, how much `c`
    /// and from where `d`. Gives 1 if it is news, and it flinched.
    Struck,
    /// `a`, the limbs it has lost (`LIMB_*`). Gives the ones that are new.
    Limbs,
    /// The head is gone.
    Decapitate,
    /// Blown to pieces.
    Shatter,
    /// `a`, 1 lying where it fell, 0 whole again.
    Dead,
    /// `a`, 1 while hidden.
    Hidden,
    /// `a`, 1 while it wears skis.
    Skis,
    /// `a`, 1 while it poles hard.
    SkiPoling,
    /// `a`, 1 while aim is held on skis.
    SkiAim,
    /// `a`, 0 not swimming, 1 at the surface, 2 under it.
    Swim,
    /// `a`, 1 while it is drawn as a zombie.
    Zombie,
    /// `a`, 1 while a zombie climbs out of its grave.
    GraveRise,
    /// `a`, 1 while a zombie is said to claw.
    Clawing,
    /// `a`, 1 while its hands are up.
    Surrendering,
    /// `a`, 1 while it hangs in an ape's hands.
    Limp,
    /// `a`, 1 while the camera is in its head.
    EyesInside,
    /// `a`, the golf swing's phase the club is held at.
    ClubPose,
    /// It swings its club or throws its disc; `a`, 1 for a swing first heard of as it strikes.
    Swing,
    /// `a`, 1 while it carries the backpack.
    Pack,
    /// `a`, 1 while it carries a parcel.
    Parcel,
}

/// What is seen of a soldier, as the browser writes it before `update` (on foot) or `seat` (in a
/// seat): `SEEN` numbers, each where `seen` says, the frame's length, seconds, the last of them.
pub const SEEN: usize = 20;
/// Where the frame's length is in what is seen: the last of it.
pub const SEEN_DT: usize = SEEN - 1;

/// Where each number of what is seen of a soldier is (`SEEN`).
pub mod seen {
    /// 0 on foot, 1 in a seat.
    pub const SEATED: usize = 0;
    /// On foot: x, y, z of its capsule's centre, metres; its yaw, radians; vx, vz and vy, m/s; 1 or 0
    /// for grounded; its pitch, radians; then 1 or 0 for crouching, sliding, prone, the chute open, a
    /// frame skipped for distance.
    pub const AT: usize = 1;
    pub const YAW: usize = 4;
    pub const VX: usize = 5;
    pub const VZ: usize = 6;
    pub const VY: usize = 7;
    pub const GROUNDED: usize = 8;
    pub const PITCH: usize = 9;
    pub const CROUCHING: usize = 10;
    pub const SLIDING: usize = 11;
    pub const PRONE: usize = 12;
    pub const CHUTE: usize = 13;
    pub const SKIP: usize = 14;
    /// In a seat: x, y, z of its head, metres; the vehicle's turn x, y, z, w; its yaw and pitch,
    /// radians; 1 or 0 for standing in the seat and for a frame skipped; 1 or 0 for a door, and the
    /// door's step, side and spot x, y, z.
    pub const HEAD: usize = 1;
    pub const ROTATION: usize = 4;
    pub const SEAT_YAW: usize = 8;
    pub const SEAT_PITCH: usize = 9;
    pub const STANDING: usize = 10;
    pub const SEAT_SKIP: usize = 11;
    pub const DOOR: usize = 12;
    pub const DOOR_STEP: usize = 13;
    pub const DOOR_SIDE: usize = 14;
    pub const DOOR_SPOT: usize = 15;
}

/// What comes back of a frame (`newsPtr`), as numbers: where each is.
pub mod news {
    /// Where the model stands from where the soldier is (its capsule's centre, or its head in a seat),
    /// metres, x, y and z; then how it is turned, x, y, z, w.
    pub const OFFSET: usize = 0;
    pub const ORIENTATION: usize = 3;
    /// How far the item is up at the eye, and held ready, 0 to 1.
    pub const RAISED: usize = 7;
    pub const READY: usize = 8;
    /// What is shown, 1 or 0 each: the item in hand, the magazine in the gun, a loose one, a club, a
    /// disc, the skis, the poles, a pack and a parcel.
    pub const SHOWN: usize = 9;
    pub const SHOWN_COUNT: usize = 9;
    /// How high the pack's bottom is over the feet, and how far behind the parcel is, metres.
    pub const PACK_Y: usize = 18;
    pub const PARCEL_Z: usize = 19;
    /// 1 while only the forearms, the hands and what they hold are drawn.
    pub const ARMS_ONLY: usize = 20;
    /// For the skis and poles: the herringbone, the slope sensed, the crouch, the stride's phase, and
    /// how much the double poling, the striding and the climbing clips count.
    pub const HERRING: usize = 21;
    pub const SKI_RISE: usize = 22;
    pub const CROUCH: usize = 23;
    pub const PHASE: usize = 24;
    pub const POLES: usize = 25;
    /// How far through a reload, or -1 for none; seconds into getting up, or -1 for none.
    pub const RELOAD: usize = 28;
    pub const RISING: usize = 29;
    /// Seconds the last pose moved it on by.
    pub const DT: usize = 30;
    /// How many ops are written for the bones (`opsPtr`).
    pub const OPS: usize = 31;
    /// How many feet came down, and their weights from `STEP` on; how many sounds of the gun, and
    /// their codes (`Handling` in order, from 0) from `HANDLING` on.
    pub const STEPS: usize = 32;
    pub const HANDLINGS: usize = 33;
    /// How far the feet lowered the model this frame, metres (0 or less): added to its y after `OFFSET`.
    pub const LOWERED: usize = 34;
    pub const STEP: usize = 35;
    pub const HANDLING: usize = STEP + MOST;
    /// The most of each kept a frame.
    pub const MOST: usize = 8;
    /// What a ragdoll does with it as it is posed: 0 nothing, 2 one moves it, 3 it lies dead as one
    /// left it (`doll`'s answers).
    pub const HELD: usize = HANDLING + MOST;
    /// 1 if the pose was made for its own bones (`localsPtr`), 0 if into the far crowd's skin.
    pub const BONES: usize = HELD + 1;
    /// Of a body a ragdoll moves (`doll`): where its model stands, metres, x, y, z; how it is turned,
    /// x, y, z, w; and where its pelvis is, the middle of the body, x, y, z.
    pub const DOLL_AT: usize = BONES + 1;
    pub const DOLL_TURN: usize = DOLL_AT + 3;
    pub const DOLL_PELVIS: usize = DOLL_TURN + 4;
    /// The parachute over it (`client_core::figure::canopy`), whether it was posed or not: which part of the model is
    /// drawn (a stage, or `HEAP`), or -1 for none; where, metres, x, y, z; how it is turned, x, y, z, w; and its size.
    pub const CANOPY: usize = DOLL_PELVIS + 3;
    pub const CANOPY_AT: usize = CANOPY + 1;
    pub const CANOPY_TURN: usize = CANOPY_AT + 3;
    pub const CANOPY_SCALE: usize = CANOPY_TURN + 4;
    pub const LEN: usize = CANOPY_SCALE + 1;
}

/// The most ops written for a soldier's bones a frame (`far::OP` numbers each).
pub const MOST_OPS: usize = 96;

#[wasm_bindgen]
pub struct People {
    poses: far::FarPoses,
    table: Table,
    /// Each soldier's gait, by its key.
    figures: Vec<Option<Figure>>,
    /// The poling clips the skis are fitted by: double poling (two of them), striding (two) and climbing.
    poling: [Option<usize>; 5],
    /// Each slot drawn this frame: its soldier's key, or -1, and its model's matrix (`far::PLACED`).
    places: Vec<f32>,
    /// What each slot's joints move its vertices by in the world, 16 numbers a joint.
    out: Vec<f32>,
    /// How many slots there are.
    capacity: usize,
    seen: Vec<f64>,
    news: Vec<f64>,
    /// The pose of the soldier last posed for its bones, `LOCAL` numbers a joint, and what is laid on
    /// after the inertia, `far::OP` numbers each.
    locals: Vec<f32>,
    ops: Vec<f32>,
    pose: Vec<Local>,
    /// The near layer (`ik`): what it reads of the rig, the scratch it lays a pose in, each soldier's
    /// layer by its key, and the ground the feet are stood on (none: not known).
    ik: Ik,
    posing: Posing,
    layers: Vec<Option<ik::Layer>>,
    ground: Option<Box<dyn FnMut(f64, f64) -> f64>>,
    /// The ragdolls of the soldiers and apes, and how the soldier's rig is carried by one (none for a
    /// rig without every joint one needs: its dead are laid by their gaits).
    dolls: Dolls,
    carriage: Option<Carriage>,
    /// Each soldier's pose as last drawn and where its model stood, by its key: what a ragdoll is made from.
    kept: Vec<Kept>,
    /// A ragdoll's pose of a soldier, before it is written for the browser.
    doll_pose: Vec<Local>,
    /// The apes' rig and what is kept of each, once the ape's model is read (`setApe`).
    apes: Option<Apes>,
    /// The apes' parachutes, by their keys; a soldier's is its gait's.
    canopies: HashMap<u32, Canopy>,
}

/// A soldier as last drawn: whether it was posed into the far crowd's skin (whose pose `FarPoses`
/// keeps) or for its own bones (`near`, the pose to draw), and where its model stood, metres, turned by
/// `turn`, `offset` from where the soldier was (its capsule's centre) when last posed.
#[derive(Clone, Debug)]
struct Kept {
    near: Vec<Local>,
    far: bool,
    at: [f64; 3],
    turn: [f64; 4],
    offset: [f64; 3],
}

impl Default for Kept {
    fn default() -> Self {
        Self { near: Vec::new(), far: false, at: [0.0; 3], turn: [0.0, 0.0, 0.0, 1.0], offset: [0.0; 3] }
    }
}

/// The apes, as far as their ragdolls go: their rig, how it is carried, the scratch it is posed in,
/// each one's pose as offered (`apePose`) by its key, and a ragdoll's pose of one, written for the
/// browser (`apeLocalsPtr`).
struct Apes {
    rig: Rig,
    carriage: Carriage,
    posing: Posing,
    kept: HashMap<u32, Offered>,
    pose: Vec<Local>,
    locals: Vec<f32>,
}

/// An ape's pose as offered (`apePose`): its joints' places in their parents, and where its model
/// stood, metres, turned by the quaternion.
type Offered = (Vec<Local>, [f64; 3], [f64; 4]);

/// The figures a ragdoll can be made of: the soldiers as last drawn, and the apes as offered.
struct Figures<'a> {
    poses: &'a far::FarPoses,
    kept: &'a [Kept],
    carriage: Option<&'a Carriage>,
    posing: &'a mut Posing,
    apes: Option<&'a mut Apes>,
}

impl Bodies for Figures<'_> {
    fn body(&mut self, key: u32) -> Option<Body<'_>> {
        if key & APE != 0 {
            let Apes { carriage, posing, kept, .. } = self.apes.as_deref_mut()?;
            let (locals, at, turn) = kept.get(&(key & !APE))?;
            return Some(Body { carriage, posing, locals, at: *at, turn: *turn });
        }
        let kept = self.kept.get(key as usize)?;
        let locals = if kept.far { self.poses.locals(key as usize)? } else { kept.near.as_slice() };
        if locals.is_empty() {
            return None;
        }
        Some(Body { carriage: self.carriage?, posing: self.posing, locals, at: kept.at, turn: kept.turn })
    }
}

#[wasm_bindgen]
impl People {
    /// The people of the skeleton and clips of the `.glb` file `glb` (the soldier's model, as the
    /// browser already fetched it), as many as `capacity` drawn far at once.
    #[wasm_bindgen(constructor)]
    pub fn new(glb: &[u8], capacity: usize) -> Result<People, JsError> {
        let rig = Rig::from_glb(glb).map_err(|e| crate::error("the soldier's rig", e))?;
        Ok(Self::of(rig, capacity))
    }

    /// How many joints a soldier has: 16 numbers each in its matrices, `LOCAL` in its pose.
    pub fn joints(&self) -> usize {
        self.poses.rig().joints.len()
    }

    /// How many clips there are, and each one's name.
    pub fn clips(&self) -> usize {
        self.poses.rig().clips.len()
    }

    #[wasm_bindgen(js_name = clipName)]
    pub fn clip_name(&self, clip: usize) -> String {
        self.poses.rig().clips.get(clip).map_or_else(String::new, |clip| clip.name.clone())
    }

    /// The index of the joint called `name`, as the ops name it, or -1.
    pub fn joint(&self, name: &str) -> i32 {
        self.poses.rig().joint(name).map_or(-1, |index| index as i32)
    }

    /// Where each slot's key and model are written, `far::PLACED` numbers a slot: a byte offset in this
    /// module's memory, as every pointer here is.
    #[wasm_bindgen(js_name = placesPtr)]
    pub fn places_ptr(&self) -> usize {
        self.places.as_ptr() as usize
    }

    /// Where each slot's matrices are, `16 × joints` numbers a slot: what the far crowd's skin sends.
    #[wasm_bindgen(js_name = outPtr)]
    pub fn out_ptr(&self) -> usize {
        self.out.as_ptr() as usize
    }

    /// Where what is seen of a soldier is written before `update` or `seat`, `SEEN` numbers (f64).
    #[wasm_bindgen(js_name = seenPtr)]
    pub fn seen_ptr(&self) -> usize {
        self.seen.as_ptr() as usize
    }

    /// Where what comes of a frame or a word is, `news::LEN` numbers (f64).
    #[wasm_bindgen(js_name = newsPtr)]
    pub fn news_ptr(&self) -> usize {
        self.news.as_ptr() as usize
    }

    /// Where the pose for a soldier's own bones is, `LOCAL` numbers a joint (f32).
    #[wasm_bindgen(js_name = localsPtr)]
    pub fn locals_ptr(&self) -> usize {
        self.locals.as_ptr() as usize
    }

    /// Where the ops laid on the bones after the inertia are, `far::OP` numbers each (f32), as many as the news says.
    #[wasm_bindgen(js_name = opsPtr)]
    pub fn ops_ptr(&self) -> usize {
        self.ops.as_ptr() as usize
    }

    /// Soldier `id` is drawn by `key` from now on, begun as it is first seen; the news is of it as it
    /// starts (what it shows).
    pub fn add(&mut self, key: u32, id: u32) {
        let key = key as usize;
        if key >= far::MOST {
            return;
        }
        if self.figures.len() <= key {
            self.figures.resize_with(key + 1, || None);
            self.layers.resize_with(key + 1, || None);
            self.kept.resize_with(key + 1, Kept::default);
        }
        self.poses.forget(key);
        self.dolls.forget(key as u32);
        self.kept[key] = Kept::default();
        self.layers[key] = Some(ik::Layer::new(&self.ik));
        let figure = self.figures[key].insert(Figure::new(&self.table, id));
        write_news(&mut self.news, figure, &self.poling, 0, 0.0);
    }

    /// Tells soldier `key` `what`, with its numbers; the news is written again. What it gives back, or 0.
    pub fn tell(&mut self, key: u32, what: Tell, a: f64, b: f64, c: f64, d: f64) -> f64 {
        let Self { table, figures, news, dolls, .. } = self;
        let Some(figure) = figures.get_mut(key as usize).and_then(Option::as_mut) else { return 0.0 };
        let on = a != 0.0 && !a.is_nan();
        let some = |x: f64| (!x.is_nan()).then_some(x);
        let mut given = 0.0;
        match what {
            Tell::Held => figure.set_held(table, a as u8),
            Tell::Aiming => figure.set_aiming(on),
            Tell::Reload => figure.set_reload(some(a)),
            Tell::ReloadOn => figure.reload_on(on, some(b)),
            Tell::Fire => figure.fire(),
            Tell::Flinch => figure.flinch(a as u8, b, c),
            Tell::Struck => given = f64::from(u8::from(figure.set_struck(some(a).map(|count| (count, b as u8, c, d))))),
            Tell::Limbs => given = f64::from(figure.set_limbs(a as u8)),
            Tell::Decapitate => figure.decapitate(),
            Tell::Shatter => figure.shatter(),
            Tell::Dead => {
                // Respawned, whole again: its ragdoll, its body lying and a blow waiting are forgotten.
                if !on && figure.dead() {
                    dolls.respawned(key);
                }
                figure.set_dead(on);
            }
            Tell::Hidden => figure.set_hidden(on),
            Tell::Skis => figure.set_skis(table, on),
            Tell::SkiPoling => figure.set_ski_poling(on),
            Tell::SkiAim => figure.set_ski_aim(table, on),
            Tell::Swim => figure.swim = a as u8,
            Tell::Zombie => figure.set_zombie(on),
            Tell::GraveRise => figure.set_grave_rise(on),
            Tell::Clawing => figure.set_clawing(on),
            Tell::Surrendering => figure.set_surrendering(table, on),
            Tell::Limp => figure.limp = on,
            Tell::EyesInside => figure.eyes_inside = on,
            Tell::ClubPose => figure.set_club_pose(a),
            Tell::Swing => figure.swing(on),
            Tell::Pack => figure.set_pack(on),
            Tell::Parcel => figure.set_parcel(on),
        }
        write_news(news, figure, &self.poling, 0, 0.0);
        given
    }

    /// Moves soldier `key` on to what is seen of it (`SEEN`, on foot or in a seat). Whether it was
    /// posed; if so, with `bones` its pose to draw is written for its own bones (`localsPtr`), with the
    /// ops after the squared trunk that made it (`opsPtr`), else it is posed into the skin kept by its
    /// key. `near` the camera the near layer is laid on that pose, and how far its feet lowered the model
    /// is in the news (`LOWERED`). The news is written either way, the feet and the sounds taken.
    pub fn update(&mut self, key: u32, bones: bool, near: bool) -> bool {
        let Self { poses, table, figures, poling, seen, news, locals, ops, pose, ik, posing, layers, ground, dolls, kept, carriage, .. } = self;
        let id = key;
        let key = key as usize;
        let Some(figure) = figures.get_mut(key).and_then(Option::as_mut) else { return false };
        let Some(layer) = layers.get_mut(key).and_then(Option::as_mut) else { return false };
        let s = |i: usize| seen[i];
        let on = |i: usize| seen[i] != 0.0;
        let dt = s(SEEN_DT);
        // Getting up, it is posed for its own bones, to be eased out of how its ragdoll left it.
        let bones = bones || figure.rising().is_some();
        let seated = seen[seen::SEATED] != 0.0;
        let (position, ragdolled) = if seated {
            ([s(seen::HEAD), s(seen::HEAD + 1), s(seen::HEAD + 2)], false)
        } else {
            ([s(seen::AT), s(seen::AT + 1), s(seen::AT + 2)], dolls.holds(id))
        };
        let posed = if !seated {
            let what = Seen {
                position,
                yaw: s(seen::YAW),
                vx: s(seen::VX),
                vz: s(seen::VZ),
                vy: s(seen::VY),
                grounded: on(seen::GROUNDED),
                pitch: s(seen::PITCH),
                crouching: on(seen::CROUCHING),
                sliding: on(seen::SLIDING),
                prone: on(seen::PRONE),
                chute: on(seen::CHUTE),
                skip: on(seen::SKIP),
                ragdolled,
                near,
            };
            figure.update(table, &what, dt)
        } else {
            let door = on(seen::DOOR).then(|| Door { step: s(seen::DOOR_STEP), side: s(seen::DOOR_SIDE), spot: [s(seen::DOOR_SPOT), s(seen::DOOR_SPOT + 1), s(seen::DOOR_SPOT + 2)] });
            let rotation = [s(seen::ROTATION), s(seen::ROTATION + 1), s(seen::ROTATION + 2), s(seen::ROTATION + 3)];
            let seat = Seat {
                head: position,
                rotation,
                yaw: s(seen::SEAT_YAW),
                pitch: s(seen::SEAT_PITCH),
                standing: on(seen::STANDING),
                skip: on(seen::SEAT_SKIP),
                door,
            };
            figure.seat(table, &seat, dt)
        };
        let mut written = 0;
        let mut lowered = 0.0;
        let kept = &mut kept[key];
        if posed {
            if bones {
                // The trunk squared under an overlay comes before the inertia; the rest after it, as
                // many as the browser's buffer holds.
                let square = figure.squared();
                let laid = &figure.ops[square..figure.ops.len().min(square + MOST_OPS)];
                poses.mix_gait(&figure.clips, &figure.ops[..square], pose);
                let told = Told { ops: laid, ..Told::of(figure, near, true) };
                let below = ground.as_mut().map(|ground| &mut **ground as &mut dyn FnMut(f64, f64) -> f64);
                lowered = ik.lay(layer, posing, &told, below, pose);
                // Just up from a ragdoll, it eases out of how the ragdoll left it, where it stands now.
                if let Some(time) = figure.rising().filter(|_| !seated)
                    && let Some(carriage) = carriage
                {
                    let (at, turn) = posing.model_place();
                    dolls.get_up(id, time, carriage, posing, at, turn, pose);
                }
                for (local, out) in pose.iter().zip(locals.chunks_exact_mut(LOCAL)) {
                    out[..3].copy_from_slice(&local.translation);
                    out[3..7].copy_from_slice(&local.rotation);
                    out[7..].copy_from_slice(&local.scale);
                }
                for (op, out) in laid.iter().zip(ops.chunks_exact_mut(far::OP)) {
                    out.copy_from_slice(&op_numbers(op));
                    written += 1;
                }
                kept.near.clear();
                kept.near.extend_from_slice(pose);
                kept.far = false;
            } else {
                poses.pose_gait(key, &figure.clips, &figure.ops);
                layer.far(figure.seated());
                kept.far = true;
            }
        }
        // Where its model stands, as the browser places it: from this pose, or where it was last posed
        // from where it is now; in a seat always as the news has it. A ragdoll places one it has.
        if figure.intact() && !ragdolled {
            let n = &figure.news;
            if seated {
                kept.at = [position[0] + n.offset[0], position[1] + n.offset[1], position[2] + n.offset[2]];
                kept.turn = n.orientation;
            } else if posed {
                kept.at = [position[0] + n.offset[0], position[1] + n.offset[1], position[2] + n.offset[2]];
                kept.at[1] += lowered;
                kept.turn = n.orientation;
                kept.offset = [kept.at[0] - position[0], kept.at[1] - position[1], kept.at[2] - position[2]];
            } else {
                kept.at = [position[0] + kept.offset[0], position[1] + kept.offset[1], position[2] + kept.offset[2]];
            }
        }
        if figure.rising().is_none() {
            dolls.up(id);
        }
        lie_canopy(&mut figure.canopy, ground);
        write_canopy(news, &figure.canopy);
        write_news(news, figure, poling, written, lowered);
        news[news::HELD] = held(dolls, id);
        news[news::BONES] = if posed && bones { 1.0 } else { 0.0 };
        posed
    }

    /// Lets go of everything soldier `key`'s near layer holds (the browser's `unlayer`): a ragdoll has
    /// its bones, it lies dead, or it is not drawn.
    pub fn unlayer(&mut self, key: u32) {
        if let Some(layer) = self.layers.get_mut(key as usize).and_then(Option::as_mut) {
            layer.unlayer();
        }
    }

    /// The ground the near soldiers' feet are stood on (`Crowd.groundAt`), or none where nothing is known
    /// of it: they stand as the clips have them.
    #[wasm_bindgen(js_name = setGround)]
    pub fn set_ground(&mut self, ground: Option<Ground>) {
        self.ground = ground.map(|ground| Box::new(move |x, z| ground.at(x, z)) as Box<dyn FnMut(f64, f64) -> f64>);
    }

    /// The weight of each clip in soldier `key`'s blend, by the rig's index, into `out`.
    pub fn weights(&self, key: u32, out: &mut [f64]) {
        if let Some(figure) = self.figures.get(key as usize).and_then(Option::as_ref) {
            for (clip, out) in out.iter_mut().enumerate() {
                *out = figure.weight(clip);
            }
        }
    }

    /// Soldier `key`'s clips as it last mixed them into `out`, four numbers each: the clip, how far into
    /// it, seconds, how much it counts, and its layer: 0 mixed in, 1 an overlay, 2 added on. How many
    /// there are (only as many as fit are written).
    pub fn drawn(&self, key: u32, out: &mut [f64]) -> usize {
        let Some(figure) = self.figures.get(key as usize).and_then(Option::as_ref) else { return 0 };
        for (clip, out) in figure.clips.iter().zip(out.chunks_exact_mut(4)) {
            out.copy_from_slice(&[clip.clip as f64, clip.time, clip.weight, match clip.layer { Layer::Base => 0.0, Layer::Over => 1.0, Layer::Add => 2.0 }]);
        }
        figure.clips.len()
    }

    /// A frame: places the first `placed` slots in the world. How many slots were placed.
    pub fn frame(&mut self, placed: usize) -> usize {
        let placed = placed.min(self.capacity);
        self.poses.place(&self.places, placed, &mut self.out);
        placed
    }

    /// Soldier `key`'s pose as last posed into its skin, into `out`, `LOCAL` numbers a joint (x, y, z,
    /// its turn x, y, z, w, its scale x, y, z), so the browser can put it on the bones: false, leaving
    /// `out`, if it has none here.
    #[wasm_bindgen(js_name = localsOf)]
    pub fn locals_of(&self, key: u32, out: &mut [f32]) -> bool {
        let Some(locals) = self.poses.locals(key as usize) else { return false };
        for (local, out) in locals.iter().zip(out.chunks_exact_mut(LOCAL)) {
            out[..3].copy_from_slice(&local.translation);
            out[3..7].copy_from_slice(&local.rotation);
            out[7..].copy_from_slice(&local.scale);
        }
        true
    }

    /// Gives soldier `key` the skin `skin`, posed by the browser on its own bones: each joint's matrix
    /// from the model, 16 numbers a column after the other, kept until it is posed here again.
    #[wasm_bindgen(js_name = setSkinning)]
    pub fn set_skinning(&mut self, key: u32, skin: &[f32]) {
        self.poses.set_skin(key as usize, skin);
    }

    /// Forgets soldier `key`'s pose (drawn some other way); and with `gait`, its gait too (it is gone).
    pub fn forget(&mut self, key: u32, gait: bool) {
        self.poses.forget(key as usize);
        if gait && let Some(figure) = self.figures.get_mut(key as usize) {
            *figure = None;
            self.layers[key as usize] = None;
            self.kept[key as usize] = Kept::default();
            self.dolls.forget(key);
        }
    }

    /// Soldier `key` is seen this frame as far as ragdolls go: knocked `down` or `dead`, where the
    /// server (or the prediction) has it, its capsule's centre (`x`, `y`, `z`, metres), how it is
    /// moving as a knockdown or a death starts (`Motion`'s knock and vy, m/s) and the limbs it has
    /// lost (`LIMB_*`). Told for every soldier drawn, after its pose, before `ragdolls`.
    #[allow(clippy::too_many_arguments)]
    pub fn fallen(&mut self, key: u32, down: bool, dead: bool, x: f64, y: f64, z: f64, vx: f64, vy: f64, vz: f64, lost: u8) {
        let intact = self.figures.get(key as usize).and_then(Option::as_ref).is_some_and(Figure::intact);
        self.dolls.see(Fallen { key, intact, down, dead, at: [x, y, z], velocity: [vx, vy, vz], lost });
    }

    /// Soldier `key` was killed in `style` (`DEATH_*`), the blow going towards `yaw` (radians, 0 faces
    /// -z) at `power` m/s: its ragdoll is thrown by it, when it is made or at once if it is.
    pub fn kill(&mut self, key: u32, style: u8, yaw: f64, power: f64) {
        self.dolls.kill(key, style, yaw, power);
    }

    /// Brings the ragdolls into line with the soldiers and apes seen this frame and runs them on by
    /// `dt` seconds among the scenery of `sim`, the camera at (`cx`, `cy`, `cz`): those let go to get
    /// up and those laid with no ragdoll to be had are told so in their gaits. How many ragdolls move.
    pub fn ragdolls(&mut self, sim: &ClientSim, cx: f64, cy: f64, cz: f64, dt: f32) -> usize {
        self.run_ragdolls(Some(sim.physics()), [cx, cy, cz], dt)
    }

    /// `ragdolls` with no world to make one in (the physics is not up yet): every death is laid.
    #[wasm_bindgen(js_name = ragdollsAlone)]
    pub fn ragdolls_alone(&mut self, cx: f64, cy: f64, cz: f64, dt: f32) -> usize {
        self.run_ragdolls(None, [cx, cy, cz], dt)
    }

    /// What a ragdoll does with soldier `key` (or an ape's, `APE` added) after `ragdolls`: 0 nothing, 1
    /// one made this frame moves it, 2 one moves it, 3 it lies dead as one left it. For 1 and 2 its
    /// pose is written (`localsPtr`, an ape's `apeLocalsPtr`) and where it stands is in the news
    /// (`DOLL_AT`, `DOLL_TURN`, `DOLL_PELVIS`).
    pub fn doll(&mut self, key: u32) -> u8 {
        let (carriage, posing, pose, out) = if key & APE != 0 {
            let Some(apes) = self.apes.as_mut() else { return 0 };
            let joints = apes.rig.joints.len();
            apes.pose.resize(joints, Local::REST);
            (&apes.carriage, &mut apes.posing, &mut apes.pose, &mut apes.locals)
        } else {
            let Some(carriage) = &self.carriage else { return 0 };
            self.doll_pose.resize(self.poses.rig().joints.len(), Local::REST);
            (carriage, &mut self.posing, &mut self.doll_pose, &mut self.locals)
        };
        let (state, at, turn, pelvis) = match self.dolls.drive(key, carriage, posing, pose) {
            Held::None => return 0,
            Held::Lying { .. } => return 3,
            Held::Made { at, turn, pelvis } => (1, at, turn, pelvis),
            Held::Moving { at, turn, pelvis } => (2, at, turn, pelvis),
        };
        for (local, out) in pose.iter().zip(out.chunks_exact_mut(LOCAL)) {
            out[..3].copy_from_slice(&local.translation);
            out[3..7].copy_from_slice(&local.rotation);
            out[7..].copy_from_slice(&local.scale);
        }
        let news = &mut self.news;
        news[news::DOLL_AT..news::DOLL_AT + 3].copy_from_slice(&at);
        news[news::DOLL_TURN..news::DOLL_TURN + 4].copy_from_slice(&turn);
        news[news::DOLL_PELVIS..news::DOLL_PELVIS + 3].copy_from_slice(&pelvis);
        state
    }

    /// What a ragdoll does with soldier `key` (or an ape's, `APE` added) now: 0 nothing, 2 one moves it,
    /// 3 it lies dead as one left it.
    pub fn held(&self, key: u32) -> u8 {
        held(&self.dolls, key) as u8
    }

    /// Lets every ragdoll go: a new world, whose scenery theirs does not know.
    #[wasm_bindgen(js_name = clearRagdolls)]
    pub fn clear_ragdolls(&mut self) {
        self.dolls.clear();
    }

    /// The apes' rig, from the `.glb` file `glb` (the ape's model, as the browser fetched it), so their
    /// ragdolls can be made: an error if it has not every joint one needs.
    #[wasm_bindgen(js_name = setApe)]
    pub fn set_ape(&mut self, glb: &[u8]) -> Result<(), JsError> {
        let rig = Rig::from_glb(glb).map_err(|e| crate::error("the ape's rig", e))?;
        let carriage = Carriage::of(&rig, APE_HEAD_LENGTH).ok_or_else(|| JsError::new("the ape's rig lacks a joint a ragdoll needs"))?;
        let posing = Ik::new(&rig).posing();
        let locals = vec![0.0; rig.joints.len() * LOCAL];
        self.apes = Some(Apes { rig, carriage, posing, kept: HashMap::new(), pose: Vec::new(), locals });
        Ok(())
    }

    /// How many joints the ape's rig has (`setApe`), 0 before it is read, and each one's name.
    #[wasm_bindgen(js_name = apeJoints)]
    pub fn ape_joints(&self) -> usize {
        self.apes.as_ref().map_or(0, |apes| apes.rig.joints.len())
    }

    #[wasm_bindgen(js_name = apeJoint)]
    pub fn ape_joint(&self, joint: usize) -> String {
        self.apes.as_ref().and_then(|apes| apes.rig.joints.get(joint)).map_or_else(String::new, |joint| joint.name.clone())
    }

    /// Where a ragdoll's pose of an ape is written (`doll`), `LOCAL` numbers a joint of its rig (f32).
    #[wasm_bindgen(js_name = apeLocalsPtr)]
    pub fn ape_locals_ptr(&self) -> usize {
        self.apes.as_ref().map_or(0, |apes| apes.locals.as_ptr() as usize)
    }

    /// Ape `key` is seen this frame as far as ragdolls go (as `fallen`): drawn (`intact`), knocked
    /// down or dead, where the server has it and how it moves. An ape loses no limbs.
    #[wasm_bindgen(js_name = apeFallen)]
    #[allow(clippy::too_many_arguments)]
    pub fn ape_fallen(&mut self, key: u32, intact: bool, down: bool, dead: bool, x: f64, y: f64, z: f64, vx: f64, vy: f64, vz: f64) {
        self.dolls.see(Fallen { key: key | APE, intact, down, dead, at: [x, y, z], velocity: [vx, vy, vz], lost: 0 });
    }

    /// Ape `key`'s pose as drawn now, upright, for a ragdoll to be made of: its model at (`x`, `y`,
    /// `z`) turned by (`qx`, `qy`, `qz`, `qw`), and `locals`, `LOCAL` numbers a joint of its rig.
    #[wasm_bindgen(js_name = apePose)]
    #[allow(clippy::too_many_arguments)]
    pub fn ape_pose(&mut self, key: u32, x: f64, y: f64, z: f64, qx: f64, qy: f64, qz: f64, qw: f64, locals: &[f32]) {
        let Some(apes) = self.apes.as_mut() else { return };
        let kept = apes.kept.entry(key).or_insert_with(|| (Vec::new(), [0.0; 3], [0.0, 0.0, 0.0, 1.0]));
        kept.0.clear();
        kept.0.extend(locals.chunks_exact(LOCAL).map(local_of));
        kept.1 = [x, y, z];
        kept.2 = [qx, qy, qz, qw];
    }

    /// Eases ape `key`, just up from a ragdoll, out of how the ragdoll left it: `locals` (its clips'
    /// pose, `LOCAL` numbers a joint) with its model at (`x`, `y`, `z`) turned by (`qx`..`qw`) come back
    /// eased. Whether it is easing (an ape has no clip of getting up: it has its own clock).
    #[wasm_bindgen(js_name = apeEase)]
    #[allow(clippy::too_many_arguments)]
    pub fn ape_ease(&mut self, key: u32, x: f64, y: f64, z: f64, qx: f64, qy: f64, qz: f64, qw: f64, locals: &mut [f32]) -> bool {
        let Some(apes) = self.apes.as_mut() else { return false };
        let Some(time) = self.dolls.rise_clock(key | APE) else {
            self.dolls.up(key | APE);
            return false;
        };
        apes.pose.clear();
        apes.pose.extend(locals.chunks_exact(LOCAL).map(local_of));
        self.dolls.ease(key | APE, time, &apes.carriage, &mut apes.posing, [x, y, z], [qx, qy, qz, qw], &mut apes.pose);
        for (local, out) in apes.pose.iter().zip(locals.chunks_exact_mut(LOCAL)) {
            out[..3].copy_from_slice(&local.translation);
            out[3..7].copy_from_slice(&local.rotation);
            out[7..].copy_from_slice(&local.scale);
        }
        true
    }

    /// Moves ape `key`'s parachute on by `dt` seconds, and writes what is drawn of it in the news (`CANOPY`): the ape's
    /// middle at (`x`, `y`, `z`), `stood` metres over its feet, facing `yaw`, going at (`vx`, `vy`, `vz`) m/s, `hung` from
    /// its canopy or not, and if not, `grounded` or in the air.
    #[wasm_bindgen(js_name = apeCanopy)]
    #[allow(clippy::too_many_arguments)]
    pub fn ape_canopy(&mut self, key: u32, x: f64, y: f64, z: f64, stood: f64, yaw: f64, vx: f64, vy: f64, vz: f64, hung: bool, grounded: bool, dt: f64) {
        let Self { canopies, ground, news, .. } = self;
        let canopy = canopies.entry(key).or_default();
        let at = [x, y - stood + canopy::APE_SHOULDERS, z];
        canopy.update(&canopy::Under { at, yaw, velocity: [vx, vy, vz], hung, ground: grounded.then_some(y - stood), afloat: false }, dt);
        lie_canopy(canopy, ground);
        write_canopy(news, canopy);
    }

    /// Forgets ape `key`: its ragdoll, its body lying, and the pose it offered.
    #[wasm_bindgen(js_name = forgetApe)]
    pub fn forget_ape(&mut self, key: u32) {
        self.dolls.forget(key | APE);
        self.canopies.remove(&key);
        if let Some(apes) = self.apes.as_mut() {
            apes.kept.remove(&key);
        }
    }

    /// Ape `key` respawned: its ragdoll and its body lying are forgotten.
    #[wasm_bindgen(js_name = apeRespawned)]
    pub fn ape_respawned(&mut self, key: u32) {
        self.dolls.respawned(key | APE);
    }
}

impl People {
    fn run_ragdolls(&mut self, physics: Option<&Physics>, camera: [f64; 3], dt: f32) -> usize {
        let Self { dolls, poses, kept, carriage, posing, apes, figures, table, .. } = self;
        let mut bodies = Figures { poses, kept, carriage: carriage.as_ref(), posing, apes: apes.as_mut() };
        dolls.update(physics, camera, dt, &mut bodies);
        for rise in dolls.rises() {
            if let Some(figure) = soldier(figures, rise.key) {
                figure.rise(table, rise.back, rise.yaw);
            }
        }
        for key in dolls.laid() {
            if let Some(figure) = soldier(figures, key) {
                figure.lay();
            }
        }
        dolls.moving()
    }

    /// `setGround` for the native tests, where a JavaScript object's method cannot be called.
    pub fn set_ground_with(&mut self, ground: Option<Box<dyn FnMut(f64, f64) -> f64>>) {
        self.ground = ground;
    }

    fn of(rig: Rig, capacity: usize) -> Self {
        let table = Table::new(&rig);
        let poling = ["ski_pole", "ski_pole_hard", "ski_stride", "ski_stride_hard", "ski_climb"].map(|name| rig.clip(name));
        let joints = rig.joints.len();
        let ik = Ik::new(&rig);
        let posing = ik.posing();
        let carriage = Carriage::of(&rig, HEAD_LENGTH);
        Self {
            poses: far::FarPoses::new(rig),
            table,
            figures: Vec::new(),
            poling,
            places: vec![-1.0; capacity * PLACED],
            out: vec![0.0; capacity * joints * 16],
            capacity,
            seen: vec![0.0; SEEN],
            news: vec![0.0; news::LEN],
            locals: vec![0.0; joints * LOCAL],
            ops: vec![0.0; MOST_OPS * far::OP],
            pose: Vec::new(),
            ik,
            posing,
            layers: Vec::new(),
            ground: None,
            carriage,
            dolls: Dolls::default(),
            kept: Vec::new(),
            doll_pose: Vec::new(),
            apes: None,
            canopies: HashMap::new(),
        }
    }
}

/// Soldier `key`'s gait: none for an ape's key.
fn soldier(figures: &mut [Option<Figure>], key: u32) -> Option<&mut Figure> {
    if key & APE != 0 {
        return None;
    }
    figures.get_mut(key as usize).and_then(Option::as_mut)
}

/// A joint's place in its parent from the browser's `LOCAL` numbers.
fn local_of(l: &[f32]) -> Local {
    Local { translation: [l[0], l[1], l[2]], rotation: [l[3], l[4], l[5], l[6]], scale: [l[7], l[8], l[9]] }
}

/// What a ragdoll does with soldier `key` as it is posed (`news::HELD`).
fn held(dolls: &Dolls, key: u32) -> f64 {
    if dolls.frozen(key) {
        3.0
    } else if dolls.falling(key) {
        2.0
    } else {
        0.0
    }
}

/// An op as the browser reads it (`far::OP` numbers).
fn op_numbers(op: &Op) -> [f32; far::OP] {
    match *op {
        Op::Turn { joint, axis, angle } => [far::TURN, joint as f32, f32::from(axis), angle as f32, 0.0],
        Op::Square { hips, pelvis, share } => [far::SQUARE, hips as f32, pelvis as f32, share as f32, 0.0],
        Op::Scale { joint, scale } => [far::SCALE, joint as f32, scale[0] as f32, scale[1] as f32, scale[2] as f32],
        Op::Place { joint, at } => [far::PLACE, joint as f32, at[0] as f32, at[1] as f32, at[2] as f32],
    }
}

/// The ground a canopy is told it falls on, where the browser knows it.
fn lie_canopy(canopy: &mut Canopy, ground: &mut Option<Box<dyn FnMut(f64, f64) -> f64>>) {
    if let (Some([x, z]), Some(ground)) = (canopy.falls_to(), ground) {
        let height = ground(x, z);
        if !height.is_nan() {
            canopy.lies_on(height);
        }
    }
}

/// Writes what is drawn of `canopy` into `out` (`news::CANOPY`).
fn write_canopy(out: &mut [f64], canopy: &Canopy) {
    let shown = canopy.shown();
    out[news::CANOPY] = shown.map_or(-1.0, |shown| shown.part as f64);
    if let Some(shown) = shown {
        out[news::CANOPY_AT..news::CANOPY_AT + 3].copy_from_slice(&shown.at);
        out[news::CANOPY_TURN..news::CANOPY_TURN + 4].copy_from_slice(&shown.turn);
        out[news::CANOPY_SCALE] = shown.scale;
    }
}

/// Writes `figure`'s news into `out` (`news`), taking the feet that came down and the gun's sounds;
/// `ops` written for its bones, and how far its feet `lowered` it, metres.
fn write_news(out: &mut [f64], figure: &mut Figure, poling: &[Option<usize>; 5], ops: usize, lowered: f64) {
    let weight = |clip: Option<usize>| clip.map_or(0.0, |clip| figure.weight(clip));
    let poles = [weight(poling[0]) + weight(poling[1]), weight(poling[2]) + weight(poling[3]), weight(poling[4])];
    let rising = figure.rising().unwrap_or(-1.0);
    let reload = figure.reload().unwrap_or(-1.0);
    let n = &mut figure.news;
    let flag = |on: bool| if on { 1.0 } else { 0.0 };
    out[news::OFFSET..news::OFFSET + 3].copy_from_slice(&n.offset);
    out[news::ORIENTATION..news::ORIENTATION + 4].copy_from_slice(&n.orientation);
    out[news::RAISED] = n.raised;
    out[news::READY] = n.ready;
    let shown = [n.weapon, n.mag_in_gun, n.mag_loose, n.club, n.disc, n.skis, n.poles, n.pack, n.parcel];
    for (out, on) in out[news::SHOWN..news::SHOWN + news::SHOWN_COUNT].iter_mut().zip(shown) {
        *out = flag(on);
    }
    out[news::PACK_Y] = n.pack_y;
    out[news::PARCEL_Z] = n.parcel_z;
    out[news::ARMS_ONLY] = flag(n.arms_only);
    out[news::HERRING] = n.herring;
    out[news::SKI_RISE] = n.ski_rise;
    out[news::CROUCH] = n.crouch;
    out[news::PHASE] = n.phase;
    out[news::POLES..news::POLES + 3].copy_from_slice(&poles);
    out[news::RELOAD] = reload;
    out[news::RISING] = rising;
    out[news::DT] = n.dt;
    out[news::OPS] = ops as f64;
    out[news::LOWERED] = lowered;
    let steps = n.steps.len().min(news::MOST);
    out[news::STEPS] = steps as f64;
    out[news::STEP..news::STEP + steps].copy_from_slice(&n.steps[..steps]);
    n.steps.clear();
    let handlings = n.handlings.len().min(news::MOST);
    out[news::HANDLINGS] = handlings as f64;
    for (out, handling) in out[news::HANDLING..].iter_mut().zip(&n.handlings) {
        *out = *handling as u8 as f64;
    }
    n.handlings.clear();
}

#[cfg(test)]
mod tests;
