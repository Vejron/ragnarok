//! Everyone on foot or in a seat as they are drawn on the headset, posed by the gait both clients
//! share (`client_core::figure::gait`, [PEOPLE.md](../../../docs/PEOPLE.md)): what is here is
//! what the server says of each of them told to their gait as the browser's `Soldiers` and `Riders`
//! presenters tell it (`entities/presenters/people.ts`, `riders.ts`), and the pose it gives drawn on
//! the soldier's rig. The gait is the browser's `Character` in full: the stride in four directions
//! and the legs turned into a fast sidestep, the item brought up to the eye and reloaded, the gun's
//! kick, a hit's springs, the breath, the glances and the lean, the landing, the canopy, the swimmer
//! and the diver, skis, golf, a zombie's claw and climb from the grave, the hands up, getting up after
//! a knockdown and sitting, standing and getting out by a door in a vehicle. Near the camera
//! (`ik::LAYER_RANGE`) the layer both clients share is laid on the gait's pose as the browser lays it
//! (`client_core::figure::ik`): a jump in the pose eased out, the head swaying as the hips start and
//! stop, the feet stood on the ground under them with the hips lowered onto the lower one, the right
//! arm driven back as the gun kicks and the left hand kept on its grip. One knocked down or seen to
//! die is a ragdoll, as the browser's are, by the copy both clients run
//! (`client_core::figure::ragdoll`, SOLDIER.md#knockdown): what is here is drawing what it poses, and telling
//! it who is seen (`ragdolls`). What they have lost of themselves is folded away by `gibs.rs`.

use crate::ape::{self, Apes};
use client_core::figure::far::mix_gait;
use client_core::figure::gait::{self, Door, Figure, Op, Seat, Table};
use client_core::figure::ik::{Ik, Layer, Posing, Told};
use client_core::figure::ragdoll::{Bodies, Body, Carriage, Dolls, HEAD_LENGTH, Held};
use client_core::figure::turns;
use shared::consts::{CARRY_BACKPACK, CARRY_PARCEL, CARRY_POLING, CARRY_SKIS, KIND_CB90, KIND_PE2, KIND_RG32, KIND_ZOMBIE, SLIDE_MIN_SPEED, STANCE_CHUTE, STANCE_DIVE, STANCE_DOWN, STANCE_PRONE, STANCE_RISE, STANCE_SURRENDER, STANCE_SWIM};
use shared::protocol::{FLAG_AIMING, FLAG_CLAWING, FLAG_CROUCHING, FLAG_DEAD, FLAG_GROUNDED, FLAG_RELOADING, LIMB_LEGS};
use shared::quant::{from_cm, from_mrad};
use shared::replicated::Replicated;
use sim::Physics;
use std::collections::HashMap;
use vkengine::rig::{Affine, Local, Mix, Rig};

/// The prefix of the clips that hold `item` (`ITEM_*`), as the gait has it (`gait::stance_of`).
pub fn hold_prefix(item: u8) -> &'static str {
    gait::stance_of(item).prefix()
}

/// Whether whoever sits in seat `seat` of a `kind` stands at its gun rather than sitting (the
/// browser's `SeatView.stand`): an RG-32's gunner in the roof hatch and a Stridsbåt 90's in the ring
/// behind the cannon, each on its turning mount.
pub fn stands(kind: u8, seat: u8) -> bool {
    matches!(kind, KIND_RG32 | KIND_CB90) && shared::vehicles::vehicle_def(kind).mount_seat.is_some_and(|mount| mount.seat == usize::from(seat))
}

/// Whether whoever sits in seat `seat` of a `kind` faces its tail with their hands free for the gun there,
/// their own put away (the browser's `SeatView.astern`): a Pe-2's rear gunner, in a dome too narrow for both.
pub fn faces_astern(kind: u8, seat: u8) -> bool {
    kind == KIND_PE2 && seat == 1
}

/// What the server says of someone on foot, as their gait is told it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Seen {
    /// Their capsule's centre, metres.
    pub position: [f64; 3],
    /// Where they look, radians about +y (0 is north, -z), and up.
    pub yaw: f32,
    pub pitch: f32,
    /// Over the ground, x and z, m/s, and upwards: a swimmer's through the water, its current taken off.
    pub velocity: [f32; 2],
    pub rising: f32,
    pub grounded: bool,
    pub crouching: bool,
    /// Sliding along crouched after a knock.
    pub sliding: bool,
    /// Lying, or knocked down.
    pub prone: bool,
    pub chute: bool,
    /// 0 on land, 1 swimming, 2 dived under.
    pub swim: u8,
    /// `ITEM_*`: what is in hand.
    pub held: u8,
    pub aiming: bool,
    pub reloading: bool,
    pub dead: bool,
    /// A zombie, reaching back to claw, and climbing out of its grave.
    pub zombie: bool,
    pub clawing: bool,
    pub buried: bool,
    /// Hands up.
    pub surrendering: bool,
    /// Hanging in an ape's hands.
    pub limp: bool,
    /// Carrying the backpack, a parcel; wearing skis, and poling hard on them.
    pub pack: bool,
    pub parcel: bool,
    pub skis: bool,
    pub poling: bool,
    /// The limbs they have lost (`LIMB_*`).
    pub limbs: u8,
    /// Their last hit as `struck` replicates it: its count, the part (`PART_*`), how much it took and
    /// from where, radians.
    pub struck: Option<(f64, u8, f64, f64)>,
}

impl Seen {
    /// What `entity`, whose capsule is drawn at `position` (metres) moving at `velocity` over the
    /// ground (x and z, m/s), shows of itself, as the browser's `Soldiers.update` reads it; `current`
    /// is the water's where it is (x and z, m/s), which carries a swimmer without their stroking.
    pub fn of(entity: &Replicated, position: [f64; 3], velocity: [f32; 2], current: [f32; 2]) -> Self {
        let flags = entity.flags.clone().unwrap_or_default();
        let on = |flag: u8| flags.flags & flag != 0;
        let dead = on(FLAG_DEAD);
        let grounded = on(FLAG_GROUNDED);
        let crouching = on(FLAG_CROUCHING);
        let knock = entity.motion.as_ref().map_or(0.0, |motion| from_cm(i32::from(motion.knock_x)).hypot(from_cm(i32::from(motion.knock_z))));
        let zombie = entity.kind.as_ref().is_some_and(|kind| kind.kind == KIND_ZOMBIE);
        let swim = match flags.stance {
            _ if dead => 0,
            STANCE_SWIM => 1,
            STANCE_DIVE => 2,
            _ => 0,
        };
        let swimming = swim > 0;
        let worn = entity.carry.as_ref().map_or(0, |carry| carry.what);
        let limbs = entity.limbs.as_ref().map_or(0, |limbs| limbs.lost);
        // Knocked down, the server stands the capsule up unless the legs are gone (`Physics::knock_down`),
        // and one who dies so stays so until they respawn: laid down dead, they lie on the feet under its middle.
        let down = flags.stance == STANCE_DOWN && (!dead || limbs & LIMB_LEGS == LIMB_LEGS);
        Self {
            position,
            yaw: entity.heading.as_ref().map_or(0.0, |heading| from_mrad(heading.yaw)),
            pitch: entity.look.as_ref().map_or(0.0, |look| from_mrad(look.pitch)),
            velocity: if swimming { [velocity[0] - current[0], velocity[1] - current[1]] } else { velocity },
            rising: entity.motion.as_ref().map_or(0.0, |motion| from_cm(i32::from(motion.vy))),
            grounded,
            crouching,
            sliding: crouching && grounded && knock > SLIDE_MIN_SPEED,
            prone: flags.stance == STANCE_PRONE || down,
            chute: flags.stance == STANCE_CHUTE,
            swim,
            held: flags.held,
            aiming: on(FLAG_AIMING) && !dead,
            reloading: on(FLAG_RELOADING) && !dead,
            dead,
            zombie,
            clawing: zombie && on(FLAG_CLAWING),
            buried: zombie && !dead && flags.stance == STANCE_RISE,
            surrendering: flags.stance == STANCE_SURRENDER,
            limp: entity.gripped.is_some() && !dead,
            pack: worn & CARRY_BACKPACK != 0,
            parcel: worn & CARRY_PARCEL != 0,
            skis: worn & CARRY_SKIS != 0 && !swimming,
            poling: worn & CARRY_POLING != 0,
            limbs,
            struck: entity.struck.as_ref().map(|struck| (f64::from(struck.count), struck.part, f64::from(struck.amount), f64::from(from_mrad(struck.yaw)))),
        }
    }
}

/// Someone sitting in a seat, or standing in it, as their gait is told it.
#[derive(Clone, Copy, Debug)]
pub struct Sat {
    /// Where the seat puts their head, in the world, metres.
    pub head: [f64; 3],
    /// How the vehicle is turned, a unit quaternion x, y, z, w.
    pub rotation: [f32; 4],
    /// Where they aim, radians.
    pub yaw: f32,
    pub pitch: f32,
    /// Standing at a gun in the seat (`stands`), not sitting.
    pub standing: bool,
    /// Getting in or out by the seat's door: how far through it, which way it opens and where they
    /// stand once out.
    pub door: Option<Door>,
    /// `ITEM_*`: what is in hand.
    pub held: u8,
    /// The limbs they have lost (`LIMB_*`), and their last hit, as `Seen` has them: a hit taken in the
    /// seat is flinched at there, and not again when they get out.
    pub limbs: u8,
    pub struck: Option<(f64, u8, f64, f64)>,
}

/// Something done with what is in hand, told by the server's shots: it went off, or a club was
/// swung and a disc thrown (`from_top` for one first heard of as it strikes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kick {
    Fired,
    Swung { from_top: bool },
}

/// One person's gait, its layer near the camera, the pose last drawn of them and where it stood, and
/// the frame they were last drawn in.
#[derive(Clone)]
struct Drawn {
    figure: Figure,
    layer: Layer,
    /// The pose they were last drawn in, kept for a frame the gait does not pose them in (hidden,
    /// lying placed, a ragdoll's), as the browser's bones keep theirs: what a ragdoll is made from.
    locals: Vec<Local>,
    /// Where their model last stood in the world, metres, turned by the unit quaternion `turn`, as
    /// the browser's model is placed (`People`'s `Kept`); and how far that was from where they were,
    /// which a frame the gait does not pose them in keeps.
    at: [f64; 3],
    turn: [f64; 4],
    offset: [f64; 3],
    frame: u64,
}

/// Everyone on foot or in a seat: the rig, what the gait reads of it, and each one's gait.
#[derive(Clone)]
pub struct Figures {
    pub rig: Rig,
    table: Table,
    /// What is above the skeleton in the model turns it by this (`turns::turn_of`).
    above: [f32; 4],
    gaits: HashMap<u32, Drawn>,
    mix: Mix,
    /// What the layer near the camera reads of the rig, and its scratch, shared by everyone and by the
    /// ragdolls.
    ik: Ik,
    posing: Posing,
    /// How a ragdoll carries the rig: none for a rig without every joint one needs, whose dead are
    /// laid by their gaits instead.
    pub carriage: Option<Carriage>,
    /// The ops laid on a pose far off, kept from one figure to the next so posing does not allocate.
    ops: Vec<Op>,
    frame: u64,
}

/// Where a figure is drawn from where its soldier is (the capsule's centre on foot, the head in a
/// seat), metres, and how it is turned, a unit quaternion x, y, z, w; or, when a ragdoll has them,
/// where it puts them.
#[derive(Clone, Copy, Debug)]
pub struct Stood {
    pub offset: [f32; 3],
    pub orientation: [f32; 4],
    pub ragdoll: Option<Ragdolled>,
}

/// Where a ragdoll has someone: their model stands at `at` in the world, metres, turned as `Stood`
/// says, and their pelvis, the middle of their body, is at `pelvis`. `falling` while it still moves
/// them; else they lie dead and still as it left them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ragdolled {
    pub at: [f64; 3],
    pub pelvis: [f64; 3],
    pub falling: bool,
}

/// Where the middle of a standing body is over its feet, metres: a ragdoll's model is this far under
/// its pelvis.
const STAND_CENTRE: f64 = shared::consts::STAND_CENTRE as f64;

impl Figures {
    pub fn new(rig: Rig) -> Self {
        let table = Table::new(&rig);
        let above = turns::turn_of(&rig.base);
        let ik = Ik::new(&rig);
        let posing = ik.posing();
        let carriage = Carriage::of(&rig, HEAD_LENGTH);
        Self { rig, table, above, gaits: HashMap::new(), mix: Mix::default(), ik, posing, carriage, ops: Vec::new(), frame: 0 }
    }

    /// Starts a frame: those not posed in the one before are forgotten, and so are their ragdolls.
    pub fn begin(&mut self, dolls: &mut Dolls) {
        let frame = self.frame;
        self.gaits.retain(|&id, drawn| {
            let kept = drawn.frame == frame;
            if !kept {
                dolls.forget(id);
            }
            kept
        });
        self.frame += 1;
    }

    /// Whether `id` has been drawn lately: a killing blow is staged only on a body that is seen, as the
    /// browser's `Gore.die` stages it.
    pub fn drawn(&self, id: u32) -> bool {
        self.gaits.contains_key(&id)
    }

    /// `id`'s gait, begun as they are first seen if they have none.
    fn gait(&mut self, id: u32) -> (&Table, &mut Figure) {
        let Self { table, gaits, frame, ik, .. } = self;
        let drawn = gaits.entry(id).or_insert_with(|| Drawn { figure: Figure::new(table, id), layer: Layer::new(ik), locals: Vec::new(), at: [0.0; 3], turn: [0.0, 0.0, 0.0, 1.0], offset: [0.0; 3], frame: *frame });
        drawn.frame = *frame;
        (table, &mut drawn.figure)
    }

    /// `id` gets up from lying where their ragdoll let them go: off their back or their belly,
    /// facing `yaw` (radians about +y, 0 faces -z; none keeps the way they face), from their next pose
    /// on (`Figure::rise`, as `ragdolls` tells it).
    pub fn rise(&mut self, id: u32, back: bool, yaw: Option<f64>) {
        if let Some(drawn) = self.gaits.get_mut(&id) {
            drawn.figure.rise(&self.table, back, yaw);
        }
    }

    /// `id` is dead with no ragdoll to lay them down (first seen dead, past the cap, or one that could
    /// not be made): their next pose lays them in the crawl's (`Figure::lay`). Told before they are
    /// posed this frame, so their gait is told they are dead first.
    pub fn lay(&mut self, id: u32) {
        if let Some(drawn) = self.gaits.get_mut(&id) {
            drawn.figure.set_dead(true);
            drawn.figure.lay();
        }
    }

    /// `id` as last drawn, for a ragdoll to be made of: none for one never drawn, or whose rig no
    /// ragdoll can carry.
    pub fn body(&mut self, id: u32) -> Option<Body<'_>> {
        let drawn = self.gaits.get(&id).filter(|drawn| !drawn.locals.is_empty())?;
        Some(Body { carriage: self.carriage.as_ref()?, posing: &mut self.posing, locals: &drawn.locals, at: drawn.at, turn: drawn.turn })
    }

    /// `id`'s gun went off, or they swung their club or threw their disc: their arm kicks, or the
    /// swing plays. Nothing for someone not drawn.
    pub fn kicked(&mut self, id: u32, kick: Kick) {
        if let Some(drawn) = self.gaits.get_mut(&id) {
            match kick {
                Kick::Fired => drawn.figure.fire(),
                Kick::Swung { from_top } => drawn.figure.swing(from_top),
            }
        }
    }

    /// Moves `id`'s gait on by `seconds` to what is `seen` of them on foot, adds their pose's matrices
    /// to `joints` and says where to stand it. `near` the camera (`ik::LAYER_RANGE`), the layer is laid
    /// on the pose, its feet stood on `ground`: the terrain's height under (x, z), metres, NaN where it
    /// is not known. One a ragdoll of `dolls` has (after `ragdolls` this frame) is posed by it, and one
    /// just up from it eases out of how it left them.
    #[allow(clippy::too_many_arguments)]
    pub fn pose(&mut self, id: u32, seen: &Seen, seconds: f32, near: bool, ground: &mut dyn FnMut(f64, f64) -> f64, dolls: &mut Dolls, joints: &mut Vec<Affine>) -> Stood {
        let (table, figure) = self.gait(id);
        // Up again, whole: their ragdoll, their body lying and a blow waiting are forgotten.
        if figure.dead() && !seen.dead {
            dolls.respawned(id);
        }
        figure.set_zombie(seen.zombie);
        figure.set_clawing(seen.clawing);
        figure.set_grave_rise(seen.buried);
        figure.swim = seen.swim;
        figure.set_dead(seen.dead);
        figure.set_held(table, seen.held);
        figure.set_pack(seen.pack);
        figure.set_parcel(seen.parcel);
        figure.set_skis(table, seen.skis);
        figure.set_ski_poling(seen.poling);
        figure.set_surrendering(table, seen.surrendering);
        figure.set_aiming(seen.aiming);
        figure.reload_on(seen.reloading, None);
        figure.limp = seen.limp;
        figure.set_struck(seen.struck);
        figure.set_limbs(seen.limbs);
        let told = gait::Seen {
            position: seen.position,
            yaw: f64::from(seen.yaw),
            vx: f64::from(seen.velocity[0]),
            vz: f64::from(seen.velocity[1]),
            vy: f64::from(seen.rising),
            grounded: seen.grounded,
            pitch: f64::from(seen.pitch),
            crouching: seen.crouching,
            sliding: seen.sliding,
            prone: seen.prone,
            chute: seen.chute,
            skip: false,
            ragdolled: dolls.holds(id),
            near,
        };
        figure.news.steps.clear();
        figure.news.handlings.clear();
        let posed = figure.update(table, &told, f64::from(seconds));
        self.draw(id, posed, near, ground, dolls, joints)
    }

    /// Moves `id`'s gait on by `seconds` sitting or standing in a seat as `sat` says, adds their pose's
    /// matrices to `joints` and says where to stand it from their head. `near` the camera, the left
    /// hand is kept on the grip of what is in hand.
    pub fn seat(&mut self, id: u32, sat: &Sat, seconds: f32, near: bool, dolls: &mut Dolls, joints: &mut Vec<Affine>) -> Stood {
        let (table, figure) = self.gait(id);
        if figure.dead() {
            dolls.respawned(id);
        }
        figure.set_dead(false);
        figure.set_held(table, sat.held);
        figure.set_struck(sat.struck);
        figure.set_limbs(sat.limbs);
        let seat = Seat {
            head: sat.head,
            rotation: sat.rotation.map(f64::from),
            yaw: f64::from(sat.yaw),
            pitch: f64::from(sat.pitch),
            standing: sat.standing,
            door: sat.door,
            skip: false,
        };
        figure.news.steps.clear();
        figure.news.handlings.clear();
        let posed = figure.seat(table, &seat, f64::from(seconds));
        // In a seat the feet are let go, and nothing asks for the ground.
        self.draw(id, posed, near, &mut |_, _| f64::NAN, dolls, joints)
    }

    /// The feet of `id` that came down in their last pose, each by how hard: 0 a crawl's shuffle, 1 a
    /// sprint.
    pub fn steps(&self, id: u32) -> &[f64] {
        self.gaits.get(&id).map_or(&[], |drawn| &drawn.figure.news.steps)
    }

    /// Whether the item in `id`'s hand is drawn as their last pose has it: not with the hands up, nor
    /// on skis with the gun down (`News::weapon`, which the browser shows it by). Drawn for someone
    /// not posed yet.
    pub fn shows_weapon(&self, id: u32) -> bool {
        self.gaits.get(&id).is_none_or(|drawn| drawn.figure.news.weapon)
    }

    /// What was heard of `id` working their gun in their last pose (a reload's clicks and clacks).
    pub fn handlings(&self, id: u32) -> &[gait::Handling] {
        self.gaits.get(&id).map_or(&[], |drawn| &drawn.figure.news.handlings)
    }

    /// `id`'s gait as last moved on, drawn into `joints`, and where it stands. `posed`, its clips are
    /// mixed and turned, and `near` the camera, or getting up off a ragdoll, the layer is laid on them as
    /// the browser's `layOn`, `update` and `seat` lay it, far off the ops alone (the browser's far crowd,
    /// which has no layer); not posed, the pose last drawn is drawn again and the layer let go, as the
    /// browser's `unlayer`, unless a ragdoll poses them. What the gait hides of lost limbs and a lost
    /// head (its scales and places) is left out: the headset folds away what is lost itself, by its own
    /// pieces (`gibs::fold`).
    fn draw(&mut self, id: u32, posed: bool, near: bool, ground: &mut dyn FnMut(f64, f64) -> f64, dolls: &mut Dolls, joints: &mut Vec<Affine>) -> Stood {
        let Self { rig, above, gaits, mix, ik, posing, carriage, ops, .. } = self;
        let Some(drawn) = gaits.get_mut(&id) else { return Stood { offset: [0.0; 3], orientation: [0.0, 0.0, 0.0, 1.0], ragdoll: None } };
        let Drawn { figure, layer, locals, at: kept_at, turn: kept_turn, offset: kept_offset, .. } = drawn;
        let position = figure.position();
        let mut lowered = 0.0;
        if !posed {
            layer.unlayer();
        }
        // Getting up, the layer is laid on far off too, to be eased out of how the ragdoll left them.
        let rising = figure.rising().filter(|_| !figure.seated());
        if posed && (near || rising.is_some()) {
            // The trunk squared, then the layer: the inertia smooths what is between the two.
            mix_gait(rig, *above, mix, &figure.clips, &figure.ops[..figure.squared()], locals);
            lowered = ik.lay(layer, posing, &Told::of(figure, near, false), Some(ground), locals);
            if let (Some(time), Some(carriage)) = (rising, carriage.as_ref()) {
                let (at, turn) = posing.model_place();
                dolls.get_up(id, time, carriage, posing, at, turn, locals);
            }
        } else if posed || locals.is_empty() {
            if posed {
                layer.far(figure.seated());
            }
            ops.clear();
            ops.extend(figure.ops.iter().filter(|op| matches!(op, Op::Turn { .. } | Op::Square { .. })));
            mix_gait(rig, *above, mix, &figure.clips, ops, locals);
        }
        if figure.rising().is_none() {
            dolls.up(id);
        }
        let held = match carriage.as_ref() {
            Some(carriage) if dolls.holds(id) => dolls.drive(id, carriage, posing, locals),
            _ => Held::None,
        };
        rig.skin(locals, joints);
        let ragdolled = |at: [f64; 3], turn: [f64; 4], pelvis: [f64; 3], falling: bool| Stood {
            offset: std::array::from_fn(|k| (at[k] - position[k]) as f32),
            orientation: turn.map(|q| q as f32),
            ragdoll: Some(Ragdolled { at, pelvis, falling }),
        };
        match held {
            Held::Made { at, turn, pelvis } | Held::Moving { at, turn, pelvis } => return ragdolled(at, turn, pelvis, true),
            Held::Lying { at, turn } => return ragdolled(at, turn, [at[0], at[1] + STAND_CENTRE, at[2]], false),
            Held::None => {}
        }
        // Where the model stands, as the browser places it: from this pose, or where it was last posed
        // from where they are now. What a ragdoll is made from.
        let news = &figure.news;
        let [x, y, z] = news.offset;
        if figure.intact() {
            if posed || figure.seated() {
                *kept_at = [position[0] + x, position[1] + y + lowered, position[2] + z];
                *kept_turn = news.orientation;
                *kept_offset = std::array::from_fn(|k| kept_at[k] - position[k]);
            } else {
                *kept_at = std::array::from_fn(|k| position[k] + kept_offset[k]);
            }
        }
        Stood { offset: [x as f32, (y + lowered) as f32, z as f32], orientation: news.orientation.map(|x| x as f32), ragdoll: None }
    }
}

/// The figures a ragdoll can be made of on the headset: the soldiers as last drawn, and the apes,
/// whose keys have `ape::DOLL` added.
pub struct Drawable<'a> {
    pub soldiers: Option<&'a mut Figures>,
    pub apes: Option<&'a mut Apes>,
}

impl Bodies for Drawable<'_> {
    fn body(&mut self, key: u32) -> Option<Body<'_>> {
        if key & ape::DOLL != 0 {
            return self.apes.as_deref_mut()?.body(key & !ape::DOLL);
        }
        self.soldiers.as_deref_mut()?.body(key)
    }
}

/// Brings the ragdolls into line with the soldiers and apes seen this frame (`Dolls::see`, told for
/// everyone in sight before anyone is drawn), runs them on by `seconds` among the scenery of `physics`
/// and tells the soldiers' gaits who gets up off theirs and who, dead, is laid with none. Before the
/// frame's figures are posed, as the browser's are after: a ragdoll is made from the pose drawn a
/// frame before. How many ragdolls move.
pub fn ragdolls(dolls: &mut Dolls, physics: &Physics, camera: [f64; 3], seconds: f32, soldiers: Option<&mut Figures>, apes: Option<&mut Apes>) -> usize {
    let mut drawable = Drawable { soldiers, apes };
    dolls.update(Some(physics), camera, seconds, &mut drawable);
    let Drawable { soldiers, .. } = drawable;
    if let Some(soldiers) = soldiers {
        // An ape has no clip of getting up: the ease alone carries it out of the ragdoll's pose.
        for rise in dolls.rises().filter(|rise| rise.key & ape::DOLL == 0) {
            soldiers.rise(rise.key, rise.back, rise.yaw);
        }
        for key in dolls.laid() {
            soldiers.lay(key);
        }
    } else {
        dolls.rises().for_each(drop);
        dolls.laid().for_each(drop);
    }
    dolls.moving()
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::consts::{KIND_SOLDIER, RUN_SPEED, STAND_CENTRE, WALK_SPEED};
    use shared::items::{ITEM_AK5, ITEM_GRENADE, ITEM_NONE};
    use shared::protocol::LIMB_ARM_L;
    use shared::replicated::{Carry, Flags, Gripped, Kind, Limbs};
    use std::path::Path;
    use vkengine::arena::Vertex;
    use vkengine::engine::{FigureData, Skin};
    use vkengine::models::Model;
    use vkengine::rig::apply;

    fn figures() -> Figures {
        let bytes = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../client/public/models/player.glb")).expect("the soldier");
        Figures::new(Model::read(&bytes).unwrap().rig().unwrap())
    }

    const DT: f32 = 1.0 / 72.0;

    /// Someone seen the same way for `seconds`, far from the camera: their last pose's joints, where
    /// it stands, and the feet that came down.
    fn settled(figures: &mut Figures, seen: &Seen, seconds: f32) -> (Vec<Affine>, Stood, usize) {
        laid(figures, seen, seconds, false, &mut |_, _| panic!("far off, nothing asks for the ground"))
    }

    /// Someone seen the same way for `seconds`, `near` the camera or not, standing on `ground`.
    fn laid(figures: &mut Figures, seen: &Seen, seconds: f32, near: bool, ground: &mut dyn FnMut(f64, f64) -> f64) -> (Vec<Affine>, Stood, usize) {
        let mut joints = Vec::new();
        let mut stood = None;
        let mut steps = 0;
        for _ in 0..(seconds / DT) as usize {
            figures.begin(&mut Dolls::default());
            joints.clear();
            stood = Some(figures.pose(1, seen, DT, near, ground, &mut Dolls::default(), &mut joints));
            steps += figures.steps(1).len();
        }
        assert_eq!(joints.len(), figures.rig.joints.len());
        (joints, stood.unwrap(), steps)
    }

    /// The clips `id` last mixed, by name, the heaviest first.
    fn playing(figures: &Figures, id: u32) -> Vec<(String, f64)> {
        let mut playing: Vec<(String, f64)> = figures.gaits[&id].figure.clips.iter().map(|drawn| (figures.rig.clips[drawn.clip].name.clone(), drawn.weight)).collect();
        playing.sort_by(|a, b| b.1.total_cmp(&a.1));
        playing
    }

    const STOOD: Seen = Seen {
        position: [0.0; 3],
        yaw: 0.0,
        pitch: 0.0,
        velocity: [0.0, 0.0],
        rising: 0.0,
        grounded: true,
        crouching: false,
        sliding: false,
        prone: false,
        chute: false,
        swim: 0,
        held: ITEM_AK5,
        aiming: false,
        reloading: false,
        dead: false,
        zombie: false,
        clawing: false,
        buried: false,
        surrendering: false,
        limp: false,
        pack: false,
        parcel: false,
        skis: false,
        poling: false,
        limbs: 0,
        struck: None,
    };

    /// Where joint `name` of a pose is from the model's origin, metres.
    fn joint_at(figures: &Figures, joints: &[Affine], name: &str) -> [f32; 3] {
        let joint = figures.rig.joint(name).unwrap_or_else(|| panic!("no {name}"));
        let bound = crate::gibs::bound_at(&figures.rig.joints[joint].inverse_bind);
        vkengine::rig::apply(&joints[joint], bound)
    }

    /// Where joint `name` of the pose of someone seen at `at` is in the world, drawn as the headset
    /// draws it: from `at`, placed and turned as `stood` says.
    fn world_at(figures: &Figures, joints: &[Affine], stood: &Stood, at: [f64; 3], name: &str) -> [f64; 3] {
        let turned = shared::quat::rotate(stood.orientation, joint_at(figures, joints, name));
        std::array::from_fn(|k| at[k] + f64::from(stood.offset[k] + turned[k]))
    }

    /// The ground across the way a soldier facing north looks, rising 0.3 m a metre to the east.
    fn slope(x: f64, _: f64) -> f64 {
        0.3 * x
    }

    /// A soldier standing with the middle of their capsule over the origin, its foot on the ground there.
    const AT: [f64; 3] = [0.0, STAND_CENTRE as f64, 0.0];

    #[test]
    fn near_the_camera_someone_on_a_slope_stands_each_foot_on_it_and_lowers_the_hips_onto_the_lower_one() {
        let mut level = figures();
        let stood = Seen { position: AT, ..STOOD };
        let (flat, flat_stood, _) = laid(&mut level, &stood, 1.0, true, &mut |_, _| 0.0);
        let mut figures = figures();
        let (joints, on_slope, _) = laid(&mut figures, &stood, 1.0, true, &mut slope);
        for foot in ["foot_L", "foot_R"] {
            let before = world_at(&level, &flat, &flat_stood, AT, foot);
            let after = world_at(&figures, &joints, &on_slope, AT, foot);
            // As high over the ground under it as it stood over the flat.
            assert!((after[1] - slope(after[0], after[2]) - before[1]).abs() < 0.02, "{foot}: {after:?} on the slope, {before:?} on the flat");
        }
        assert!(on_slope.offset[1] < flat_stood.offset[1] - 0.01, "the hips lowered from {} to {}", flat_stood.offset[1], on_slope.offset[1]);
        // Far off, the feet stand as the clips stand them, one of them over the slope and the other in it.
        let mut far = self::figures();
        let (joints, far_stood, _) = laid(&mut far, &stood, 1.0, false, &mut |_, _| panic!("far off, nothing asks for the ground"));
        let over = ["foot_L", "foot_R"].map(|foot| {
            let at = world_at(&far, &joints, &far_stood, AT, foot);
            at[1] - slope(at[0], at[2]) - world_at(&level, &flat, &flat_stood, AT, foot)[1]
        });
        assert!(over[0].abs().max(over[1].abs()) > 0.02, "the feet are {over:?} m off where they would stand");
        assert_eq!(far_stood.offset, figures.gaits[&1].figure.news.offset.map(|x| x as f32));
    }

    /// How far `p` is from the triangle `t`, metres.
    fn from_triangle(p: [f32; 3], [a, b, c]: [[f32; 3]; 3]) -> f32 {
        let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
        let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let cross = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
        let n = cross(sub(b, a), sub(c, a));
        let edges = [(a, b), (b, c), (c, a)];
        if dot(n, n) > 1e-16 && edges.iter().all(|&(from, to)| dot(cross(sub(to, from), sub(p, from)), n) >= 0.0) {
            return (dot(sub(p, a), n) / dot(n, n).sqrt()).abs();
        }
        let from_edge = |(from, to): ([f32; 3], [f32; 3])| {
            let (along, off) = (sub(to, from), sub(p, from));
            let share = (dot(off, along) / dot(along, along).max(1e-12)).clamp(0.0, 1.0);
            let gap = sub(off, along.map(|x| x * share));
            dot(gap, gap).sqrt()
        };
        edges.map(from_edge).into_iter().fold(f32::MAX, f32::min)
    }

    #[test]
    fn near_the_camera_both_hands_close_on_whatever_is_held_down_to_the_fingertips() {
        let bytes = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../client/public/models/player.glb")).expect("the soldier");
        let model = Model::read(&bytes).unwrap();
        let mut figures = Figures::new(model.rig().unwrap());
        let body = model.figure(|name| name == "body_soldier_man").unwrap();
        for (item, mesh) in looks::figure::WEAPONS {
            let weapon = model.figure(|name| name == mesh).unwrap();
            let seen = Seen { held: item, grounded: true, ..Seen::default() };
            let (joints, ..) = laid(&mut figures, &seen, 1.0, true, &mut |_, _| -STAND_CENTRE as f64);
            let drawn = |figure: &FigureData| -> Vec<[f32; 3]> {
                let place = |(vertex, skin): (&Vertex, &Skin)| {
                    let parts = skin.joints.iter().zip(skin.weights).map(|(&joint, weight)| apply(&joints[joint as usize], vertex.position).map(|x| x * f32::from(weight) / 255.0));
                    parts.fold([0.0; 3], |sum, part| std::array::from_fn(|k| sum[k] + part[k]))
                };
                figure.mesh.vertices.iter().zip(&figure.skin).map(place).collect()
            };
            let (skin, solid) = (drawn(&body), drawn(&weapon));
            // The joint each vertex of the body follows most.
            let on: Vec<&str> = body.skin.iter().map(|skin| figures.rig.joints[skin.joints[(0..4).max_by_key(|&k| skin.weights[k]).unwrap()] as usize].name.as_str()).collect();
            let triangles = |points: &[[f32; 3]], indices: &[u32]| -> Vec<[[f32; 3]; 3]> { indices.chunks_exact(3).map(|t| [0, 1, 2].map(|k| points[t[k] as usize])).collect() };
            let mut held = triangles(&solid, &weapon.mesh.indices);
            for side in ["R", "L"] {
                // A grenade is held in the right hand alone.
                if side == "L" && item == ITEM_GRENADE {
                    continue;
                }
                for (part, of) in [("palm", &["hand", "palm"][..]), ("fingers", &["fingers"]), ("fingertips", &["tips"]), ("thumb", &["thumb2"])] {
                    let points = skin.iter().zip(&on).filter(|(_, on)| on.strip_suffix(side).is_some_and(|on| of.contains(&on.trim_end_matches('_')))).map(|(p, _)| *p);
                    let gap = points.map(|p| held.iter().map(|t| from_triangle(p, *t)).fold(f32::MAX, f32::min)).fold(f32::MAX, f32::min);
                    assert!(gap < 0.01, "{mesh}: the {part} of hand {side} are {:.1} cm off it", gap * 100.0);
                }
                // The left hand may close over the right.
                let right: Vec<u32> = body.mesh.indices.chunks_exact(3).filter(|t| t.iter().all(|&i| ["hand_R", "palm_R", "fingers_R", "tips_R"].contains(&on[i as usize]))).flatten().copied().collect();
                held.extend(triangles(&skin, &right));
            }
        }
    }

    #[test]
    fn far_from_the_camera_nothing_is_laid_on_the_gait_and_near_the_feet_ask_for_the_ground_as_the_browsers_do() {
        let walking = Seen { position: AT, velocity: [0.0, -WALK_SPEED], ..STOOD };
        // Far off the pose is the gait's own, whatever the ground: it is never asked.
        let mut far = figures();
        let (joints, stood, _) = settled(&mut far, &walking, 1.0);
        let mut again = figures();
        let mut asked = 0;
        let (near, near_stood, _) = laid(&mut again, &walking, 1.0, true, &mut |_, _| {
            asked += 1;
            0.0
        });
        assert_ne!(joints, near, "near the camera the layer is laid on");
        assert_eq!(asked, 11 * (1.0 / DT) as usize, "eleven heights a frame, as the browser's feet ask for");
        assert!((stood.offset[1] - near_stood.offset[1]).abs() < 0.05);
    }

    /// A world of flat ground at height 0 and nothing on it, 200 m across, for ragdolls to fall in.
    fn flat() -> Physics {
        Physics::new(&shared::world::WorldFile { version: shared::world::WORLD_VERSION, half_extent: 10_000, ..Default::default() }).unwrap()
    }

    /// One soldier in a frame: their id, what is seen of them, whether they are knocked down
    /// (`STANCE_DOWN`), and how the server throws them (`Motion`'s knock and rise), m/s.
    #[derive(Clone, Copy)]
    struct One {
        id: u32,
        seen: Seen,
        down: bool,
        thrown: [f64; 3],
    }

    /// Soldier `id` standing with the middle of their capsule `x` metres east of the origin, their feet
    /// on the ground, facing `yaw`.
    fn standing(id: u32, x: f64, yaw: f32) -> One {
        One { id, seen: Seen { position: [x, f64::from(STAND_CENTRE), 0.0], yaw, ..STOOD }, down: false, thrown: [0.0; 3] }
    }

    /// A frame of `DT` as the headset has it (`world.rs`): begun, everyone told to the ragdolls, which
    /// are brought into line and run on, and then each posed near the camera on the flat ground. Each
    /// one's joints and where they stand.
    fn frame(figures: &mut Figures, dolls: &mut Dolls, physics: &Physics, crowd: &[One]) -> Vec<(Vec<Affine>, Stood)> {
        figures.begin(dolls);
        for one in crowd {
            dolls.see(client_core::figure::ragdoll::Fallen { key: one.id, intact: true, down: one.down, dead: one.seen.dead, at: one.seen.position, velocity: one.thrown, lost: 0 });
        }
        ragdolls(dolls, physics, [0.0; 3], DT, Some(figures), None);
        let mut posed = Vec::new();
        for one in crowd {
            let mut joints = Vec::new();
            let stood = figures.pose(one.id, &one.seen, DT, true, &mut |_, _| 0.0, dolls, &mut joints);
            posed.push((joints, stood));
        }
        posed
    }

    /// Where joint `name` of a figure posed as `joints` and stood as `stood` is in the world, drawn as
    /// the headset draws it: from where its ragdoll has it, or from `position`, where the server has them.
    fn drawn_at(figures: &Figures, (joints, stood): &(Vec<Affine>, Stood), position: [f64; 3], name: &str) -> [f64; 3] {
        let model = stood.ragdoll.map_or_else(|| std::array::from_fn(|k| position[k] + f64::from(stood.offset[k])), |ragdoll| ragdoll.at);
        let turned = shared::quat::rotate(stood.orientation, joint_at(figures, joints, name));
        std::array::from_fn(|k| model[k] + f64::from(turned[k]))
    }

    fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
        (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt()
    }

    #[test]
    fn a_soldier_seen_to_die_falls_from_the_pose_last_drawn_thrown_by_the_blow_lies_frozen_and_stands_again_on_respawning() {
        let physics = flat();
        let mut figures = figures();
        let mut dolls = Dolls::default();
        // Away from the origin, turned, so a slip between the world and the model shows. The first is
        // killed by a round going north (-z); the second dies with no blow told of.
        let crowd = [standing(1, 40.0, 0.7), standing(2, 44.0, -2.0)];
        let mut last = Vec::new();
        for _ in 0..36 {
            last = frame(&mut figures, &mut dolls, &physics, &crowd);
        }
        let stood: Vec<[f64; 3]> = crowd.iter().zip(&last).map(|(one, posed)| drawn_at(&figures, posed, one.seen.position, "hips")).collect();
        // The Kill comes before the dead flag, a snapshot behind it.
        dolls.kill(1, shared::protocol::DEATH_BODY, 0.0, 6.0);
        let dead = crowd.map(|one| One { seen: Seen { dead: true, ..one.seen }, ..one });
        let first = frame(&mut figures, &mut dolls, &physics, &dead);
        for ((one, posed), was) in dead.iter().zip(&first).zip(&stood) {
            let ragdoll = posed.1.ragdoll.expect("seen to die, a ragdoll has them");
            assert!(ragdoll.falling);
            let hips = drawn_at(&figures, posed, one.seen.position, "hips");
            assert!(distance(hips, *was) < 0.05, "made from the pose last drawn: the hips at {hips:?}, drawn at {was:?}");
        }
        let mut lying = first;
        let mut frames = 0;
        while lying.iter().any(|(_, stood)| stood.ragdoll.is_some_and(|ragdoll| ragdoll.falling)) && frames < 1200 {
            lying = frame(&mut figures, &mut dolls, &physics, &dead);
            frames += 1;
        }
        assert!(dolls.frozen(1) && dolls.frozen(2) && dolls.moving() == 0, "both came to rest and were frozen, after {frames} frames");
        let pelvis = lying.iter().map(|(_, stood)| stood.ragdoll.unwrap().pelvis).collect::<Vec<_>>();
        for (pelvis, was) in pelvis.iter().zip(&stood) {
            assert!(pelvis[1] > 0.0 && pelvis[1] < 0.4, "the pelvis lies on the ground: {pelvis:?}");
            assert!(lying.iter().all(|(joints, _)| joints.iter().flatten().all(|c| c.is_finite())));
            assert!((pelvis[0] - was[0]).hypot(pelvis[2] - was[2]) < 4.0, "near where they fell: {pelvis:?} from {was:?}");
        }
        let north = |k: usize| stood[k][2] - pelvis[k][2];
        assert!(north(0) > 0.3 && north(0) > north(1) + 0.3, "the blow threw the first north: {} m against {} m", north(0), north(1));
        // Lying still, they are drawn as they were left.
        let still = frame(&mut figures, &mut dolls, &physics, &dead);
        assert_eq!(still[0].0, lying[0].0);
        // Up again: no ragdoll, and standing where the server has them.
        let again = frame(&mut figures, &mut dolls, &physics, &crowd);
        assert!(!dolls.holds(1) && !dolls.holds(2) && again.iter().all(|(_, stood)| stood.ragdoll.is_none()));
        let hips = drawn_at(&figures, &again[0], crowd[0].seen.position, "hips");
        assert!(hips[1] > 0.7, "standing: {hips:?}");
    }

    #[test]
    fn someone_first_seen_dead_is_laid_in_the_crawls_pose_on_the_ground_under_their_feet_and_no_ragdoll_is_made() {
        let physics = flat();
        let mut figures = figures();
        let mut dolls = Dolls::default();
        let dead = One { seen: Seen { dead: true, ..standing(1, 0.0, 0.0).seen }, ..standing(1, 0.0, 0.0) };
        let first = frame(&mut figures, &mut dolls, &physics, &[dead]);
        assert!(first[0].1.ragdoll.is_none() && !dolls.holds(1) && dolls.moving() == 0, "a death not seen to happen is not thrown");
        assert!(playing(&figures, 1)[0].0.starts_with("crawl"), "{:?}", playing(&figures, 1));
        // Laid where they stood, the model's origin is at their feet under the capsule's middle.
        assert!((first[0].1.offset[1] + STAND_CENTRE).abs() < 0.01, "{:?}", first[0].1.offset);
        let hips = drawn_at(&figures, &first[0], dead.seen.position, "hips");
        assert!(hips[1] > 0.0 && hips[1] < 0.4, "lying on the ground: {hips:?}");
        for _ in 0..144 {
            let later = frame(&mut figures, &mut dolls, &physics, &[dead]);
            assert_eq!(later[0].0, first[0].0, "the dead lie still");
        }
    }

    #[test]
    fn someone_knocked_down_is_a_ragdoll_with_the_layer_let_go_and_up_again_eases_out_of_how_it_left_them() {
        let physics = flat();
        let mut figures = figures();
        let mut dolls = Dolls::default();
        let alive = standing(1, 0.0, 0.0);
        for _ in 0..36 {
            frame(&mut figures, &mut dolls, &physics, &[alive]);
        }
        // Thrown east and up, and lying a second and a half.
        let mut down = One { seen: Seen { prone: true, ..alive.seen }, down: true, thrown: [3.0, 1.0, 0.0], ..alive };
        let mut left = [0.0; 3];
        for _ in 0..108 {
            let posed = frame(&mut figures, &mut dolls, &physics, &[down]);
            assert!(posed[0].1.ragdoll.is_some_and(|ragdoll| ragdoll.falling), "a knocked-down body is never frozen");
            left = drawn_at(&figures, &posed[0], down.seen.position, "hips");
            down.thrown = [0.0; 3];
        }
        assert!(!figures.gaits[&1].layer.easing() && figures.gaits[&1].layer.feet().0 == 0.0, "the layer let go");
        assert!(left[1] < 0.5, "lying: {left:?}");
        // Up: their clips play getting up, and at first they are drawn where the ragdoll left them,
        // easing into the clips; the same figure with nothing to ease out of is drawn as the clips have it.
        let mut clips = figures.clone();
        let up = frame(&mut figures, &mut dolls, &physics, &[alive]);
        let twin = frame(&mut clips, &mut Dolls::default(), &physics, &[alive]);
        assert!(up[0].1.ragdoll.is_none() && playing(&figures, 1)[0].0.starts_with("getup"), "{:?}", playing(&figures, 1));
        let (eased, unease) = (drawn_at(&figures, &up[0], alive.seen.position, "hips"), drawn_at(&clips, &twin[0], alive.seen.position, "hips"));
        assert!(distance(eased, left) < 0.05 && distance(unease, left) > 0.1, "the hips at {eased:?}, left at {left:?}, the clip's at {unease:?}");
        // Eased into the clips' pose, they are carried from where they lay to where the server has them
        // over the rest of the getting up.
        let mut aside = 1.0;
        while figures.gaits[&1].figure.rising().is_some() {
            clips = figures.clone();
            let up = frame(&mut figures, &mut dolls, &physics, &[alive]);
            let twin = frame(&mut clips, &mut Dolls::default(), &physics, &[alive]);
            if figures.gaits[&1].figure.rising().is_some_and(|time| time >= f64::from(looks::ragdolls::GETUP_BLEND)) {
                let turned = [0, 1, 2, 4, 5, 6, 8, 9, 10];
                let same = up[0].0.iter().zip(&twin[0].0).all(|(a, b)| turned.iter().all(|&k| (a[k] - b[k]).abs() < 1e-3));
                assert!(same, "posed as the clips have them");
                let off = distance(drawn_at(&figures, &up[0], alive.seen.position, "hips"), drawn_at(&clips, &twin[0], alive.seen.position, "hips"));
                assert!(off <= aside + 1e-3, "drawn back from {aside} m off to {off} m");
                aside = off;
            }
        }
        assert!(aside < 0.01, "up {aside} m from where the server has them");
    }

    #[test]
    fn someone_running_runs_forward_and_their_feet_come_down_as_the_browsers_do() {
        let mut figures = figures();
        let (.., steps) = settled(&mut figures, &Seen { velocity: [0.0, -RUN_SPEED], ..STOOD }, 2.0);
        let playing = playing(&figures, 1);
        assert!(playing[0].0 == "run_fwd" && playing[0].1 > 0.9, "{playing:?}");
        assert!(steps >= 4, "{steps} feet came down in two seconds of running");
        let (.., steps) = settled(&mut figures, &STOOD, 2.0);
        assert!(steps <= 1, "standing, the feet stay down: {steps}");
    }

    #[test]
    fn a_seated_soldier_sits_with_their_head_where_the_seat_puts_it_and_a_gunner_at_a_mount_stands() {
        let mut figures = figures();
        let mut joints = Vec::new();
        let sat = Sat { head: [10.0, 2.0, -4.0], rotation: [0.0, 0.0, 0.0, 1.0], yaw: 0.0, pitch: 0.0, standing: false, door: None, held: ITEM_AK5, limbs: 0, struck: None };
        let mut stood = None;
        for _ in 0..72 {
            figures.begin(&mut Dolls::default());
            joints.clear();
            stood = Some(figures.seat(1, &sat, DT, false, &mut Dolls::default(), &mut joints));
        }
        assert_eq!(playing(&figures, 1)[0].0, "sit");
        // The head's middle, a few centimetres over its joint, is where the seat puts it, turned as the
        // model is drawn: facing the hull's nose.
        let stood = stood.unwrap();
        let head = shared::quat::rotate(stood.orientation, joint_at(&figures, &joints, "head"));
        let drawn: [f32; 3] = std::array::from_fn(|k| stood.offset[k] + head[k]);
        assert!(drawn[1].abs() < 0.06 && drawn[0].abs() < 0.08 && drawn[2].abs() < 0.12, "the head is {drawn:?} from the seat's");
        for _ in 0..72 {
            figures.begin(&mut Dolls::default());
            figures.seat(1, &Sat { standing: true, ..sat }, DT, false, &mut Dolls::default(), &mut joints);
        }
        assert_eq!(playing(&figures, 1)[0].0, "idle", "standing at the gun");
        assert!(stands(KIND_RG32, 2) && stands(KIND_CB90, 1) && !stands(KIND_RG32, 1));
        assert!(faces_astern(KIND_PE2, 1) && !faces_astern(KIND_PE2, 0));
    }

    #[test]
    fn someone_giving_up_puts_their_hands_up_empty_and_takes_their_gun_back_after() {
        let mut figures = figures();
        settled(&mut figures, &STOOD, 0.5);
        assert!(figures.shows_weapon(1), "the rifle in hand is drawn");
        settled(&mut figures, &Seen { surrendering: true, ..STOOD }, 0.5);
        assert!(!figures.shows_weapon(1), "with the hands up, as the browser draws them, nothing is held");
        settled(&mut figures, &STOOD, 0.5);
        assert!(figures.shows_weapon(1));
        assert!(figures.shows_weapon(2), "someone not posed yet is drawn with what they hold");
    }

    #[test]
    fn a_hit_taken_in_a_seat_is_flinched_at_there_and_not_again_on_getting_out() {
        let mut figures = figures();
        let hit = |count: f64| Some((count, shared::protocol::PART_HEAD, 30.0, 0.0));
        settled(&mut figures, &Seen { struck: hit(4.0), ..STOOD }, 0.2);
        let sat = Sat { head: [0.0, 1.5, 0.0], rotation: [0.0, 0.0, 0.0, 1.0], yaw: 0.0, pitch: 0.0, standing: false, door: None, held: ITEM_AK5, limbs: 0, struck: hit(5.0) };
        let mut joints = Vec::new();
        figures.begin(&mut Dolls::default());
        figures.seat(1, &sat, DT, false, &mut Dolls::default(), &mut joints);
        // The gait knows the fifth hit already: told it again on foot, it is no news.
        let figure = &mut figures.gaits.get_mut(&1).unwrap().figure;
        assert!(!figure.set_struck(hit(5.0)), "the hit in the seat was flinched at in the seat");
        assert!(figure.set_struck(hit(6.0)));
    }

    #[test]
    fn the_seats_stood_in_are_the_browsers() {
        // The browser's seat views say `stand: true` of an RG-32's gunner and a Stridsbåt's alone,
        // each on its turning gun.
        let kinds = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../client/src/kinds");
        let mut standing = Vec::new();
        for file in std::fs::read_dir(kinds).unwrap() {
            let path = file.unwrap().path();
            let source = std::fs::read_to_string(&path).unwrap();
            for line in source.lines().filter(|line| line.contains("stand: true")) {
                assert!(line.contains("name: 'gun'") && line.contains("role: 'gunner'"), "{line}");
                standing.push(path.file_stem().unwrap().to_string_lossy().into_owned());
            }
        }
        standing.sort();
        assert_eq!(standing, ["cb90", "rg32"]);
    }

    #[test]
    fn a_lost_arm_is_left_to_the_headsets_own_folding() {
        let mut figures = figures();
        let (whole, ..) = settled(&mut figures, &STOOD, 1.0);
        let mut other = self::figures();
        let (armless, ..) = settled(&mut other, &Seen { limbs: LIMB_ARM_L, ..STOOD }, 1.0);
        assert_eq!(whole, armless, "the gait's scales and places are not laid on");
    }

    #[test]
    fn what_the_server_says_is_read_as_the_browser_reads_it_and_one_killed_knocked_down_lies_on_the_standing_capsule() {
        let mut entity = Replicated {
            kind: Some(Kind { kind: KIND_SOLDIER }),
            flags: Some(Flags { flags: FLAG_AIMING | FLAG_RELOADING, stance: STANCE_SWIM, held: ITEM_AK5 }),
            carry: Some(Carry { what: CARRY_SKIS | CARRY_BACKPACK }),
            ..Replicated::default()
        };
        // A swimmer strokes against the water: the current that carries them is not theirs.
        let seen = Seen::of(&entity, [0.0; 3], [1.0, -2.0], [0.5, 0.5]);
        assert_eq!(seen.velocity, [0.5, -2.5]);
        assert!(seen.swim == 1 && !seen.skis && seen.pack && seen.aiming && seen.reloading);
        // The dead neither swim nor aim, and one in an ape's hands hangs limp.
        entity.flags = Some(Flags { flags: FLAG_DEAD | FLAG_AIMING, stance: STANCE_SWIM, held: ITEM_NONE });
        let seen = Seen::of(&entity, [0.0; 3], [1.0, -2.0], [0.5, 0.5]);
        assert!(seen.swim == 0 && !seen.aiming && seen.velocity == [1.0, -2.0]);
        // Knocked down and alive they lie; killed so, their capsule stands until they respawn, and
        // only one with no legs lies on the prone ball.
        let down = |flags| Some(Flags { flags, stance: STANCE_DOWN, held: ITEM_NONE });
        entity.flags = down(0);
        assert!(Seen::of(&entity, [0.0; 3], [0.0; 2], [0.0; 2]).prone);
        entity.flags = down(FLAG_DEAD);
        assert!(!Seen::of(&entity, [0.0; 3], [0.0; 2], [0.0; 2]).prone);
        entity.limbs = Some(Limbs { lost: LIMB_LEGS });
        assert!(Seen::of(&entity, [0.0; 3], [0.0; 2], [0.0; 2]).prone);
        entity.limbs = None;
        entity.flags = Some(Flags::default());
        entity.gripped = Some(Gripped { ape: 7, left: 0, right: 0, anchor: 0 });
        assert!(Seen::of(&entity, [0.0; 3], [0.0; 2], [0.0; 2]).limp);
    }

    #[test]
    fn a_shot_kicks_the_arm_and_a_walk_is_a_walk() {
        let mut figures = figures();
        settled(&mut figures, &Seen { velocity: [0.0, -WALK_SPEED], ..STOOD }, 1.0);
        assert!(playing(&figures, 1)[0].0 == "walk_fwd");
        figures.kicked(1, Kick::Fired);
        let mut joints = Vec::new();
        figures.begin(&mut Dolls::default());
        figures.pose(1, &STOOD, DT, false, &mut |_, _| 0.0, &mut Dolls::default(), &mut joints);
        assert!(figures.gaits[&1].figure.news.kick[0] > 0.0, "the arm kicks back");
        figures.kicked(9, Kick::Fired);
    }

    #[test]
    fn a_reload_is_heard_as_it_is_drawn() {
        let mut figures = figures();
        let mut heard = Vec::new();
        let mut joints = Vec::new();
        for _ in 0..(3.0 / DT) as usize {
            figures.begin(&mut Dolls::default());
            joints.clear();
            figures.pose(1, &Seen { reloading: true, ..STOOD }, DT, false, &mut |_, _| 0.0, &mut Dolls::default(), &mut joints);
            heard.extend(figures.handlings(1).iter().map(|&sound| crate::handling::Handling::from(sound)));
        }
        use crate::handling::Handling::{MagIn, MagOut, Rack, Release};
        assert_eq!(heard, [MagOut, MagIn, Rack, Release]);
    }

    #[test]
    fn someone_not_posed_for_a_frame_is_forgotten() {
        let mut figures = figures();
        settled(&mut figures, &STOOD, 0.1);
        figures.begin(&mut Dolls::default());
        figures.begin(&mut Dolls::default());
        assert!(figures.gaits.is_empty());
    }
}
