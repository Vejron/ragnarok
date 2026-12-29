//! Which model each kind of thing in the game is drawn as on the headset, as the browser's
//! `client/src/kinds/` says for it: the file among the game's models and, for the soldier's file,
//! which outfit. A vehicle or a creature is a rigid shape (`vkengine::models`), with a turret and a gun
//! that train where its model has them; nothing else on it moves. Someone on foot is a figure posed by the soldier's rig (`figures`), with what they hold.

use anyhow::{Context, Result};
use shared::consts::*;
use std::collections::HashMap;
use std::path::Path;
use crate::ape::Apes;
use crate::figures::Figures;
use crate::gibs::{self, Piece};
use crate::hands::Hands;
use vkengine::engine::{Engine, FigureId, Finish, MeshData, ShapeId};
use vkengine::models::{GLASS, Model};
use client_core::titan::Part;
use looks::figure;

/// A kind's model: its file without `.glb`, and the nodes of it a person of the kind may wear, one
/// picked by their id (`pick`), or none for a thing drawn whole.
struct Named {
    kind: u8,
    file: &'static str,
    node: Option<&'static [&'static str]>,
    /// How far over its shape's origin the entity's replicated place is, metres: a soldier's place
    /// is their capsule's centre and their model's origin is at their feet.
    centre: f32,
    /// How glossy its paint is (`Finish::GLOSS`), 0 for a thing with none.
    gloss: f32,
}

const fn person(kind: u8, cuts: &'static [&'static str]) -> Named {
    Named { kind, file: "player", node: Some(cuts), centre: STAND_CENTRE, gloss: 0.0 }
}


const fn thing(kind: u8, file: &'static str) -> Named {
    Named { kind, file, node: None, centre: 0.0, gloss: 0.0 }
}

/// A vehicle with glossy paint, in the colours its kind's `looks::Paint` gives.
const fn painted(kind: u8, file: &'static str) -> Named {
    Named { kind, file, node: None, centre: 0.0, gloss: Finish::GLOSS }
}

/// An armoured vehicle, its paint matt.
const fn armoured(kind: u8, file: &'static str) -> Named {
    Named { kind, file, node: None, centre: 0.0, gloss: Finish::MATT }
}

/// The paint of kind `kind`, as both clients have it, or as modelled for a kind that is not a vehicle.
fn paint_of(kind: u8) -> looks::Paint {
    looks::look(kind).map_or(looks::Paint::Modelled, |look| look.paint)
}

/// Every kind that is drawn, each from the file the browser draws it from too. A prize lying about to
/// be picked up is drawn larger than its file, which is as it is worn (`looks::prizes`).
const MODELS: &[Named] = &[
    // The bodies each kind of person comes in, one picked by their id (`looks::figure`): the army's
    // men, a man and a woman in each other uniform, and six civilians in their own clothes. A zombie wears a
    // civilian's, in rags.
    person(KIND_SOLDIER, figure::SOLDIER.bodies),
    person(KIND_COMMANDER, figure::COMMANDER.bodies),
    person(KIND_ZOMBIE, figure::CIVILIAN.bodies),
    person(KIND_CIVILIAN, figure::CIVILIAN.bodies),
    person(KIND_OFFICER, figure::OFFICER.bodies),
    person(KIND_MEDIC, figure::MEDIC.bodies),
    thing(KIND_ROOSTER, "rooster"),
    thing(KIND_HEN, "hen"),
    thing(KIND_TUPP, "tupp"),
    thing(KIND_DEER, "deer"),
    thing(KIND_STAG, "stag"),
    painted(KIND_JEEP, "jeep"),
    armoured(KIND_TANK, "tank"),
    painted(KIND_HELI, "heli"),
    painted(KIND_SPORTS, "sports"),
    armoured(KIND_PLANE, "plane"),
    armoured(KIND_WALKER, "walker"),
    armoured(KIND_STRV, "strvs"),
    painted(KIND_ROADSTER, "roadster"),
    painted(KIND_SNOWMOBILE, "snowmobile"),
    painted(KIND_GOLF_CART, "golf_cart"),
    painted(KIND_RG32, "rg32"),
    painted(KIND_SEAPLANE, "seaplane"),
    armoured(KIND_STRF, "strf"),
    painted(KIND_SNOWRACER, "snowracer"),
    armoured(KIND_TITAN, "titan"),
    painted(KIND_BUS, "bus"),
    armoured(KIND_PBV, "pbv"),
    armoured(KIND_AMV, "amv"),
    armoured(KIND_CB90, "cb90"),
    armoured(KIND_HIMARS, "himars"),
    painted(KIND_AIR_AMBULANCE, "air_ambulance"),
    painted(KIND_EPA, "epa"),
    painted(KIND_SAAB_900, "saab_900"),
    painted(KIND_SAAB_9000, "saab_9000"),
    painted(KIND_VOLVO_240, "volvo_240"),
    painted(KIND_VOLVO_740, "volvo_740"),
    painted(KIND_GTI, "gti"),
    painted(KIND_TRANSPORTER, "transporter"),
    painted(KIND_KADETT, "kadett"),
    painted(KIND_OMEGA, "omega"),
    painted(KIND_SIERRA, "sierra"),
    painted(KIND_ESCORT, "escort"),
    painted(KIND_POLICE_CAR, "police_car"),
    painted(KIND_AMBULANCE, "ambulance"),
    painted(KIND_POLICE_VAN, "police_van"),
    armoured(KIND_STRV122, "strv122"),
    armoured(KIND_BV206, "bv206"),
    painted(KIND_SCANNER, "scanner"),
    armoured(KIND_HUEY, "huey"),
    painted(KIND_ION, "ion"),
    painted(KIND_ANVIL, "anvil"),
    // One file for both its forms: it is drawn folding from one to the other.
    armoured(KIND_SKUA, "skua"),
    armoured(KIND_SKUA_ROBOT, "skua"),
    armoured(KIND_SPITFIRE, "spitfire"),
    armoured(KIND_PE2, "pe2"),
    armoured(KIND_CARGO_PLANE, "cargo_plane"),
    armoured(KIND_ARMY_JEEP, "army_jeep"),
    thing(KIND_DRONE, "drone"),
    thing(KIND_LOITER, "loiter"),
    thing(KIND_MISSILE, "missile"),
    thing(KIND_GMLRS, "gmlrs"),
    armoured(KIND_MORTAR, "mortar"),
    armoured(KIND_PAK, "pak"),
    armoured(KIND_SUBMARINE, "submarine"),
    thing(KIND_RAFT, "raft"),
    thing(KIND_PARCEL, "parcel"),
    thing(KIND_BACKPACK, "backpack"),
];

/// A body of the soldier's file, the pieces it comes apart into (`gibs::PIECES`), and whether it is
/// a woman's.
#[derive(Clone)]
struct Outfit {
    figure: FigureId,
    pieces: Vec<Option<Piece>>,
    woman: bool,
}

/// Everyone on foot: the rig that poses them, each kind's outfit and each weapon, in the engine.
pub struct People {
    pub figures: Figures,
    /// The player's own arms, if the rig has them.
    pub hands: Option<Hands>,
    /// Each kind's outfits, one of which a person of it wears (`pick`), each with the pieces it
    /// comes apart into (`gibs::PIECES`).
    outfits: HashMap<u8, Vec<Outfit>>,
    weapons: HashMap<&'static str, FigureId>,
    /// The layer of the people's pictures each skin is, by tone (`TONES`), a man's then a woman's.
    skins: [[u16; 2]; 3],
    /// How the pieces a body has lost are folded out of its pose, and its stumps closed.
    pub folding: gibs::Folding,
    /// Where each limb's stump is, for its blood once the limb is gone.
    pub stumps: Vec<gibs::Stump>,
    /// The bones a round can strike, for where a hit bleeds from.
    pub bones: Vec<gibs::Bone>,
    /// The parts an ape's hand pulls at, a limb or the head, drawn out to it.
    pub pulls: Vec<crate::grip::Pull>,
    /// The muzzle of the gun drawn in the hands of someone holding each `ITEM_*` that has one: the
    /// joint that carries it and where it was as the model was bound, metres.
    pub muzzles: HashMap<u8, (usize, [f32; 3])>,
}

impl People {
    /// What is drawn of someone of kind `kind` with id `id` holding `held` (`ITEM_*`): the outfit
    /// they wear, and what is in their hands if it has a model. `None` for a kind that is not a person.
    pub fn parts(&self, kind: u8, id: u32, held: u8) -> Option<[Option<FigureId>; 2]> {
        let outfit = self.worn(kind, id)?;
        Some([Some(outfit.figure), figure::weapon_of(held).and_then(|node| self.weapons.get(node)).copied()])
    }

    /// The skin someone of kind `kind` with id `id` wears, as a layer of the people's pictures: their
    /// tone, picked by their id as the browser picks it, for the sex of the body they wear.
    pub fn skin(&self, kind: u8, id: u32) -> u16 {
        let woman = self.worn(kind, id).is_some_and(|outfit| outfit.woman);
        self.skins[figure::tone(id)][usize::from(woman)]
    }

    /// What is in the hands of someone holding `held`, if it has a model.
    pub fn weapon(&self, held: u8) -> Option<FigureId> {
        figure::weapon_of(held).and_then(|node| self.weapons.get(node)).copied()
    }

    /// The outfit someone of kind `kind` with id `id` wears, picked by their id as the browser
    /// picks it, with its pieces.
    fn worn(&self, kind: u8, id: u32) -> Option<&Outfit> {
        let cuts = self.outfits.get(&kind)?;
        cuts.get(figure::pick(id, figure::SALT_BODY, cuts.len().max(1) as u32) as usize)
    }

    /// The pieces someone of kind `kind` with id `id` comes apart into, by `gibs::PIECES`.
    pub fn pieces(&self, kind: u8, id: u32) -> &[Option<Piece>] {
        self.worn(kind, id).map_or(&[], |outfit| outfit.pieces.as_slice())
    }
}

/// The node of a model that turns on its hull with the `turret` component's yaw, and the node,
/// under it where there is one, that nods with its pitch.
const TURRET: &str = "turret";
/// A tracked vehicle's coarse wheels, for far off (`far_wheels` in `tools/vehicles/common.py`).
const FAR_WHEELS: &str = "wheel_far";
/// The rear car of a vehicle built of two, its origin on the joint, and what the names of its running
/// gear's nodes start with, before the front car's names for them.
const REAR: &str = "rear";
const REAR_PREFIX: &str = "rear_";
const REAR_FAR_WHEELS: &str = "rear_wheel_far";
const GUN: &str = "gun";
/// The node of a roof gun's mount, which turns with the `pintle` component's yaw on what it sits
/// on (a turret, or a Stridsbåt 90's hull), and the gun under it, which nods with its pitch.
const ROOF_MOUNT: &str = "mg";
const ROOF_GUN: &str = "mg_gun";

/// The node of a model holding its pilot's cockpit (`tools/vehicles/common.py`, `cockpit`), drawn only
/// from the pilot's seat, and the nodes under it that move.
const COCKPIT: &str = "cockpit";
/// The nodes of a rocket launcher's rams, their cylinders on the turret and their rods on the gun, and what
/// the names of the lids over its tubes start with, before the number each fires at, from 1.
const RAM: &str = "ram";
const ROD: &str = "rod";
const LID: &str = "cell_";
const STICK: &str = "stick";
const THROTTLE: &str = "throttle";
const LIFT: &str = "lift_lever";
const NEEDLES: [&str; 2] = ["needle_speed", "needle_height"];

/// A pilot's cockpit (`crate::cockpit`): the dash with its dials and their marks, which sit still in the hull, and
/// the stick, the levers the kind has and the two needles, each about its pivot in the model.
#[derive(Clone, Copy)]
pub struct Cockpit {
    pub dash: ShapeId,
    pub stick: Moved,
    pub throttle: Option<Moved>,
    pub lift: Option<Moved>,
    pub needles: [Moved; 2],
}

/// A car's steering wheel as its driver's hands find it: the middle of its rim in the model, which
/// it turns about along the vehicle's length, and the rim's radius, metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Steering {
    pub hub: [f32; 3],
    pub radius: f32,
}

/// A part of a model that moves on it: its shape, in the model's own frame, and the point of the
/// model it turns about, metres.
#[derive(Clone, Copy)]
pub struct Moved {
    pub shape: ShapeId,
    pub pivot: [f32; 3],
}

/// One of the legs an aeroplane folds away in flight, or a door over one, about its hinge, how it folds, and the
/// part slot of the wing it is on, if it is on one, which it is lost with.
#[derive(Clone, Copy)]
pub struct Leg {
    pub leg: Moved,
    pub fold: &'static looks::gear::Fold,
    pub shed_by: Option<usize>,
}

/// A roof gun (a pintle): its mount, which turns about +y, and the gun on it, which nods about +x.
#[derive(Clone, Copy)]
pub struct Roof {
    pub mount: Moved,
    pub gun: Moved,
    /// Whether it sits on the turret and goes round with it, or on the hull.
    pub on_turret: bool,
}

/// What moves on a rocket launcher's pack (a HIMARS's) as the pack is raised and fired.
#[derive(Clone)]
pub struct Launcher {
    /// The rams that lift the pack: their cylinders, about their feet on the turret, and their rods,
    /// about their eyes on the gun.
    pub ram: Moved,
    pub rod: Moved,
    /// The lid over each tube, in the order they fire: it goes with its rocket.
    pub lids: Vec<ShapeId>,
}

/// How a part spins on its vehicle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spin {
    /// A wheel, rolling about the vehicle's x as the ground goes under it: on the left (-1) or the
    /// right (1), how far out from the middle it is, metres, the share of the steering lock it
    /// turns by about +y (none for one that does not steer), and how far it turns for each turn of
    /// the vehicle's wheels (1 but for a tracked vehicle's sprocket and idler, which the track goes
    /// round on its own thickness: the model's `gearing`, as the browser's `tank.ts` reads it).
    Wheel { side: f32, out: f32, steer: f32, gearing: f32 },
    /// A rotor or a propeller, turning about `axis` (0 x, 1 y, 2 z) at `share` of the rotor's speed.
    Rotor { axis: usize, share: f32 },
    /// A car's steering wheel, turning about its column (the vehicle's z) further than the front
    /// wheels turn (`spin::STEERING_RATIO`).
    Steering,
    /// A snowmobile's or a snowracer's front ski, turning about +y on its pivot by the whole lock, as a
    /// front wheel steers but never rolling.
    Ski,
}

/// A part that spins on its vehicle: its shape, about the point it turns about, and where that point
/// is on the model, metres. Wheels alike share a shape.
#[derive(Clone, Debug)]
pub struct Spinner {
    pub shape: ShapeId,
    pub at: [f32; 3],
    pub spin: Spin,
    /// Whether it is on the rear car of a vehicle built of two.
    pub on_rear: bool,
    /// Which of a car's four wheels it is, front left, front right, rear left, rear right: the
    /// slot after `DAMAGE_WHEELS` that says it has come off.
    pub slot: Option<usize>,
    /// Which of the vehicle's wheels on springs it is, counted from 0 in the order the model gives
    /// them: none for a road wheel on a track, a ski or anything that is not a car's wheel.
    pub sprung: Option<usize>,
    /// How far it reaches about its point, for a wheel that comes off and rolls away.
    pub reach: std::sync::Arc<vkengine::debris::Reach>,
    /// Which of `looks::wear::WRECK_PIECES` it is, if it comes off when its vehicle goes up: a car's
    /// wheel, a rotor or a propeller.
    pub piece: Option<usize>,
    /// The part slot (`shared::armor::Part::slot`) whose loss tears it off by itself: a tail rotor, or a
    /// plane's propeller with its engine (`shed_by`).
    pub shed_by: Option<usize>,
}

/// A piece of a vehicle drawn apart from its body, so that it can come off: a wing (an Anvil's half of
/// its crossbar with its nacelle), a walker's leg from the hip, the whole turret with its gun as it is
/// thrown, or a folding machine's part. Its shape is about its own middle.
#[derive(Clone, Debug)]
pub struct Loose {
    /// Which of `looks::wear::WRECK_PIECES` it is, or which folding part after them
    /// (`crate::shed::FOLDED`).
    pub piece: usize,
    pub shape: ShapeId,
    /// Its middle on the model, metres, which its shape is about.
    pub at: [f32; 3],
    /// How far it reaches about its middle, to come down on the ground right.
    pub reach: std::sync::Arc<vkengine::debris::Reach>,
    /// The part slot whose loss tears it off by itself, if any (`shed_by`).
    pub shed_by: Option<usize>,
}

/// The pieces drawn apart from the body only so that they can come off (`Loose`): a turret, a car's
/// doors and the spinning parts are drawn apart already.
const LOOSE: [&str; 4] = ["wing_L", "wing_R", "hip_L", "hip_R"];

/// What folds on a vehicle of `kind` whose wheels fold away (`looks::gear`): each is drawn by itself.
fn folds(kind: u8) -> &'static [looks::gear::Fold] {
    looks::look(kind).and_then(|look| look.gear).map_or(&[], |gear| gear.folds)
}

/// The parts of the ramp of a vehicle of `kind` that has one (`KindLook::ramp`), each drawn by itself too.
fn ramp(kind: u8) -> &'static [looks::gear::Fold] {
    looks::look(kind).map_or(&[], |look| look.ramp)
}

/// Which of `looks::wear::WRECK_PIECES` the node named `name` is.
fn piece_of(name: &str) -> Option<usize> {
    looks::wear::WRECK_PIECES.iter().position(|piece| *piece == name)
}

/// The part slot whose loss tears the node named `name` off a vehicle of `kind` by itself, as the
/// browser's `sheddable` has it: a wing, a leg, a tail rotor, or a plane's propeller with its engine.
fn shed_by(kind: u8, name: &str) -> Option<usize> {
    use shared::armor::Part as Armour;
    let modules = shared::vehicles::vehicle_def(kind).armor.modules;
    let has = |part: Armour| modules.iter().any(|module| module.part == part);
    let part = match name {
        "wing_L" => Armour::WingLeft,
        "wing_R" => Armour::WingRight,
        "hip_L" => Armour::LegLeft,
        "hip_R" => Armour::LegRight,
        "tail_rotor" => Armour::TailRotor,
        "prop" | "prop_L" | "prop_R" if has(Armour::WingLeft) => Armour::Engine,
        _ => return None,
    };
    if has(part) { part.slot() } else { None }
}

/// Folding node `index` of `rig` on `model` (glass and all), recentred on its own middle, as it is
/// thrown when its machine goes up.
fn folded(engine: &mut Engine, model: &Model, rig: &client_core::fold::Rig, index: usize) -> Result<Loose> {
    let name = rig.nodes[index].name.as_str();
    let (shape, at, reach) = recentred(engine, model.part(|path| path.first() == Some(&name), |_| true)?)?;
    Ok(Loose { piece: crate::shed::FOLDED + index, shape, at, reach, shed_by: None })
}

/// `mesh` about its own middle, as a shape: and that middle on the model, and how far it reaches.
fn recentred(engine: &mut Engine, mut mesh: MeshData) -> Result<(ShapeId, [f32; 3], std::sync::Arc<vkengine::debris::Reach>)> {
    let at = mesh.centre;
    for vertex in &mut mesh.vertices {
        vertex.position = std::array::from_fn(|k| vertex.position[k] - at[k]);
    }
    mesh.centre = [0.0; 3];
    let reach = std::sync::Arc::new(vkengine::debris::Reach::of(&mesh.vertices.iter().map(|vertex| vertex.position).collect::<Vec<_>>()));
    Ok((engine.add_shape(&mesh)?, at, reach))
}

/// The piece of `model` under the node named `name` (glass and all), recentred on its own middle,
/// as `piece` of `WRECK_PIECES`; `keep` says which of its parts belong to it.
fn loose(engine: &mut Engine, model: &Model, kind: u8, name: &'static str, keep: &dyn Fn(&[&str]) -> bool) -> Result<Option<Loose>> {
    if model.origin(name).is_none() {
        return Ok(None);
    }
    let piece = piece_of(name).context("not a wreck piece")?;
    let (shape, at, reach) = recentred(engine, model.part(keep, |_| true)?)?;
    Ok(Some(Loose { piece, shape, at, reach, shed_by: shed_by(kind, name) }))
}

/// Whether the node named `name` is a car's wheel hung on a spring (`wheel_FL`, an eight-wheeler's
/// `wheel_FL2`) on a vehicle of `kind`: not a snowmobile's or a snowracer's, whose runners and track
/// are drawn as they are (the browser's `RIGID` in `car.ts`).
fn sprung(name: &str, kind: u8) -> bool {
    let rigid = matches!(kind, shared::consts::KIND_SNOWMOBILE | shared::consts::KIND_SNOWRACER);
    !rigid && matches!(name.strip_prefix("wheel_").map(str::as_bytes), Some([b'F' | b'R', b'L' | b'R'] | [b'F' | b'R', b'L' | b'R', b'2']))
}

/// Which of a car's four wheels the node named `name` is (`Spinner::slot`).
fn wheel_slot(name: &str) -> Option<usize> {
    ["wheel_FL", "wheel_FR", "wheel_RL", "wheel_RR"].iter().position(|wheel| *wheel == name)
}

/// `mesh` as a prize lying on the ground is drawn: `lying.scale` times its size, raised `lying.lift`
/// metres.
fn laid(mut mesh: MeshData, lying: looks::prizes::Lying) -> MeshData {
    let place = |p: [f32; 3]| [p[0] * lying.scale, p[1] * lying.scale + lying.lift, p[2] * lying.scale];
    for vertex in &mut mesh.vertices {
        vertex.position = place(vertex.position);
    }
    mesh.centre = place(mesh.centre);
    mesh.radius *= lying.scale;
    mesh
}

/// Names of the parts that spin: a car's wheels (`wheel_FL`, an eight-wheeler's `wheel_FL2`), a
/// tracked vehicle's road wheels (`wheel_L_3`, a rear car's `rear_wheel_L_3`), a helicopter's rotors and a plane's propeller.
fn spins(name: &str) -> Option<Spin> {
    match name {
        "rotor" => return Some(Spin::Rotor { axis: 1, share: 1.0 }),
        "tail_rotor" => return Some(Spin::Rotor { axis: 0, share: TAIL }),
        "prop" | "prop_L" | "prop_R" => return Some(Spin::Rotor { axis: 2, share: 1.0 }),
        "steering" => return Some(Spin::Steering),
        "ski_F" | "ski_FL" | "ski_FR" => return Some(Spin::Ski),
        _ => {}
    }
    let wheel = name.strip_prefix(REAR_PREFIX).unwrap_or(name).strip_prefix("wheel_")?;
    let side = match wheel.as_bytes() {
        [b'L', b'_', ..] | [_, b'L'] | [_, b'L', b'2'] => -1.0,
        [b'R', b'_', ..] | [_, b'R'] | [_, b'R', b'2'] => 1.0,
        _ => return None,
    };
    Some(Spin::Wheel { side, out: 0.0, steer: 0.0, gearing: 1.0 })
}

/// What `spins` gives a tail rotor before `spinning` puts its kind's share of the main rotor's speed
/// on it (`looks::spin::Rotor::tail`).
const TAIL: f32 = 1.0;

/// The rear car of a vehicle built of two: its body, about the joint, and its running gear, all in the
/// model's frame with the vehicle straight.
#[derive(Clone)]
pub struct RearCar {
    pub body: Moved,
    /// Its window panes, but for its door's.
    pub panes: Option<ShapeId>,
    pub spinners: Vec<Spinner>,
    pub far_wheels: ShapeId,
}

/// What a kind is drawn as.
#[derive(Clone)]
pub struct Parts {
    /// All of it that does not move on it, without its window panes.
    pub solid: ShapeId,
    /// Its window panes, if it has any.
    pub panes: Option<ShapeId>,
    /// How far over its origin the entity's place is, metres.
    pub centre: f32,
    /// Where a hurt one smokes from, in the model, metres: over the middle of its body, near the top.
    pub vent: [f32; 3],
    /// Its turret without the gun, which turns about +y, and its gun, which nods about +x.
    pub turret: Option<Moved>,
    pub gun: Option<Moved>,
    /// What moves on its pack, for a rocket launcher.
    pub launcher: Option<Launcher>,
    /// Its legs and the doors over them, for a kind whose wheels fold away in flight (`looks::gear`).
    pub legs: Vec<Leg>,
    /// The parts of its ramp, for a transport plane, which is as far open as the server says.
    pub ramp: Vec<Leg>,
    /// Its roof gun, if it has one.
    pub roof: Option<Roof>,
    /// The limbs of a Titan, which `solid` is then the torso of alone.
    pub giant: Option<Giant>,
    /// The parts of a machine with two forms, which `solid` is then the hull of alone.
    pub fold: Option<Folding>,
    /// Its wheels, rotors and propeller.
    pub spinners: Vec<Spinner>,
    /// A tracked vehicle's wheels as drawn from further off than `looks::tracks::FAR_WHEELS`, in
    /// place of its wheel spinners: plain discs that do not turn, about the model's origin.
    pub far_wheels: Option<ShapeId>,
    /// The rear car of a vehicle built of two.
    pub rear: Option<RearCar>,
    /// Its wings or legs, drawn on it until they come off (`Loose`).
    pub loose: Vec<Loose>,
    /// Its turret with the gun in it, as one piece to throw when it comes off.
    pub whole_turret: Option<Loose>,
    /// Its pilot's cockpit, if it has one.
    pub cockpit: Option<Cockpit>,
    /// A car's steering wheel, as its driver's hands find it, and its speedometer's needle.
    pub steering: Option<Steering>,
    pub speedo: Option<Moved>,
    /// What of it a round leaves a mark on: its hull, turret and gun.
    pub surfaces: crate::hull::Surfaces,
    /// For a car, what of it is drawn apart to show its wear: its lamps, panes, bumpers and doors. For
    /// any other kind with doors, those.
    pub wear: Option<crate::wear::Kit>,
    /// Where its headlights shine from, in the model, metres: just ahead of the middle of the lamps
    /// at its front (`lamps::front_lamps`), if its model has them.
    pub headlight: Option<[f32; 3]>,
    /// The colours its paint comes in, and how glossy it is.
    paint: looks::Paint,
    gloss: f32,
}

impl Parts {
    /// How the one of this kind with id `id` takes the light: which of the kind's paints it wears
    /// goes by its id, so everyone sees the same car in the same colour.
    pub fn finish(&self, id: u32) -> Finish {
        Finish::painted(self.paint.coat(id), self.gloss)
    }

    /// As `finish`, worn by `damage` (a vehicle's `DAMAGE_*` slots): its paint dulls as its sides
    /// and wheels are hurt, and a wreck's is charred (the browser's `carwear.ts`).
    pub fn worn(&self, id: u32, damage: Option<&[u8]>, wrecked: bool) -> Finish {
        let mut finish = self.finish(id);
        let worn = damage.map_or(0.0, |damage| damage.iter().take(8).map(|&slot| f32::from(slot)).sum::<f32>() / (8.0 * 255.0));
        if worn <= 0.0 && !wrecked {
            return finish;
        }
        let towards = |from: [f32; 3], to: [f32; 3], share: f32| -> [f32; 3] { std::array::from_fn(|k| from[k] + (to[k] - from[k]) * share) };
        let mut paint = finish.paint.map(|paint| towards(paint, linear(DULL), (worn * 0.9).min(0.5)));
        if wrecked {
            // A wreck modelled in its own colours is charred all the same.
            paint = Some(paint.map_or(linear(CHARRED), |paint| towards(paint, linear(CHARRED), 0.85)));
            finish.gloss = 0.0;
        }
        finish.paint = paint;
        finish
    }
}

/// How much of what is behind a vehicle of `kind`'s window panes is seen through them, as the
/// browser draws them: most cars' are 0.4 solid (`glass` in `render/car.ts`), the jeep's, the
/// snowmobile's, the golf cart's, the snow racer's and the AMV's as modelled, and the aircraft's as
/// their own files have them (the Skua's canopy as `render/skua.ts`'s `GLASS_OPACITY`). 0 for panes
/// as solid as the rest.
pub fn seen_through(kind: u8) -> f32 {
    let solid = match kind {
        KIND_JEEP | KIND_SNOWMOBILE | KIND_GOLF_CART | KIND_SNOWRACER | KIND_AMV => return 0.0,
        KIND_HELI | KIND_PLANE | KIND_SPITFIRE | KIND_PE2 | KIND_CARGO_PLANE | KIND_SKUA | KIND_SKUA_ROBOT => 0.45,
        KIND_AIR_AMBULANCE => 0.3,
        KIND_HUEY | KIND_BV206 => 0.35,
        _ if shared::vehicles::vehicle_def(kind).car_wheels => 0.4,
        _ => return 0.0,
    };
    1.0 - solid
}

/// What a person of kind `kind` with id `id` wears tinted onto their outfit, linear, as the browser
/// dresses them (`looks::figure::top`): a soldier's patches in their player's `colour` (sRGB), a
/// civilian's top in a colour of their own, a zombie in rags, and a police officer's or a medic's
/// uniform as it is.
pub fn outfit(kind: u8, id: u32, colour: u32) -> Option<[f32; 3]> {
    figure::top(kind, id, colour).map(linear)
}

/// The grey a worn car's paint fades towards, and the black a wreck's is charred to, sRGB.
const DULL: u32 = 0x4a4744;
const CHARRED: u32 = 0x1a1817;

/// An sRGB colour (0xrrggbb) as the linear one the shader paints with.
fn linear(colour: u32) -> [f32; 3] {
    std::array::from_fn(|k| (((colour >> (16 - 8 * k)) & 0xff) as f32 / 255.0).powf(2.2))
}

/// Where a hurt vehicle's smoke comes out, from its body's shape: over the middle, a fifth of its
/// height down from the top.
fn vent(body: &MeshData) -> [f32; 3] {
    let (mut low, mut high) = ([f32::MAX; 3], [f32::MIN; 3]);
    for vertex in &body.vertices {
        for k in 0..3 {
            low[k] = low[k].min(vertex.position[k]);
            high[k] = high[k].max(vertex.position[k]);
        }
    }
    if body.vertices.is_empty() {
        return [0.0; 3];
    }
    [(low[0] + high[0]) * 0.5, high[1] - (high[1] - low[1]) * 0.2, (low[2] + high[2]) * 0.5]
}

/// The nodes of `model` that spin, each with the point it turns about, metres, and how: wheels that
/// steer told the share of the lock they turn by (`Spec::steer_axles`: the front axle the whole lock,
/// one behind it less, as far as it is from the middle of the axles that do not steer).
fn spinning<'a>(model: &'a Model, kind: u8) -> Vec<(&'a str, [f32; 3], Spin)> {
    let spec = &shared::vehicles::vehicle_def(kind).spec;
    let axles = spec.axles;
    let steered = spec.steer_axles.min(axles.len());
    let rest = &axles[steered..];
    let middle = if rest.is_empty() { 0.0 } else { rest.iter().sum::<f32>() / rest.len() as f32 };
    let share = |z: f32| -> f32 {
        let first = axles.first().copied().unwrap_or(0.0) - middle;
        if spec.steer_lock <= 0.0 || first.abs() < 1e-3 || steered == 0 {
            return 0.0;
        }
        // Only those as far forward as the last axle that steers.
        let last = axles[steered - 1];
        let steers = if first < 0.0 { z <= last + 0.3 } else { z >= last - 0.3 };
        if steers { ((z - middle) / first).clamp(0.0, 1.0) } else { 0.0 }
    };
    model
        .names()
        .into_iter()
        .filter_map(|name| {
            let spin = spins(name)?;
            let at = model.origin(name)?;
            let spin = match spin {
                Spin::Wheel { side, .. } => Spin::Wheel { side, out: at[0].abs(), steer: share(at[2]), gearing: model.extra(name, "gearing").unwrap_or(1.0) },
                Spin::Rotor { axis, .. } if name == "tail_rotor" => Spin::Rotor { axis, share: looks::look(kind).and_then(|look| look.rotor).map_or(TAIL, |rotor| rotor.tail) },
                rotor => rotor,
            };
            Some((name, at, spin))
        })
        .collect()
}

/// The parts of `model` that spin, each a shape about its own point, wheels and rotors alike sharing
/// one.
/// A model's steering wheel, if it has one (`tools/vehicles/build_car.py`, `cockpit`): its hub and
/// the reach of its rim from the hub across the vehicle's length.
fn steering_of(model: &Model) -> Result<Option<Steering>> {
    let Some(hub) = model.origin("steering") else { return Ok(None) };
    let rim = model.part(|path| path.contains(&"steering"), |_| true)?;
    let radius = rim.vertices.iter().map(|vertex| (vertex.position[0] - hub[0]).hypot(vertex.position[1] - hub[1])).fold(0.0, f32::max);
    Ok(Some(Steering { hub, radius }))
}

fn spinners(engine: &mut Engine, model: &Model, kind: u8) -> Result<Vec<Spinner>> {
    let mut made: Vec<(MeshData, ShapeId, std::sync::Arc<vkengine::debris::Reach>)> = Vec::new();
    let mut out = Vec::new();
    let mut springs = 0;
    for (name, at, spin) in spinning(model, kind) {
        let mut mesh = model.part(|path| path.contains(&name), |material| material != GLASS)?;
        for vertex in &mut mesh.vertices {
            vertex.position = std::array::from_fn(|k| vertex.position[k] - at[k]);
        }
        mesh.centre = std::array::from_fn(|k| mesh.centre[k] - at[k]);
        let alike = |other: &MeshData| other.vertices.len() == mesh.vertices.len() && other.vertices.iter().zip(&mesh.vertices).all(|(a, b)| (0..3).all(|k| (a.position[k] - b.position[k]).abs() < 0.01));
        let (shape, reach) = match made.iter().find(|(other, ..)| alike(other)) {
            Some((_, shape, reach)) => (*shape, reach.clone()),
            None => {
                let shape = engine.add_shape(&mesh)?;
                let reach = std::sync::Arc::new(vkengine::debris::Reach::of(&mesh.vertices.iter().map(|vertex| vertex.position).collect::<Vec<_>>()));
                made.push((mesh, shape, reach.clone()));
                (shape, reach)
            }
        };
        let on_spring = sprung(name, kind).then(|| {
            springs += 1;
            springs - 1
        });
        out.push(Spinner { shape, at, spin, on_rear: name.starts_with(REAR_PREFIX), slot: wheel_slot(name), sprung: on_spring, reach, piece: piece_of(name), shed_by: shed_by(kind, name) });
    }
    Ok(out)
}

/// The parts of a folding machine's model that are placed by themselves (`client_core::fold`): what
/// says where each is in both forms, and each one's shape as the model is built, in `rig`'s order.
#[derive(Clone)]
pub struct Folding {
    pub rig: client_core::fold::Rig,
    pub shapes: Vec<ShapeId>,
    /// The glass of each node, if it has any, drawn seen through.
    pub panes: Vec<Option<ShapeId>>,
    /// Each node again, glass and all, about its own middle: what is thrown as it goes up
    /// (`crate::shed::FOLDED`).
    pub loose: Vec<Loose>,
}

/// The parts of a Titan's model that are placed by themselves (`client_core::titan::posed`), each
/// with the point of the model its node is at. The left of a pair is first.
#[derive(Clone, Copy)]
pub struct Giant {
    pub head: Moved,
    /// The armour over each shoulder.
    pub shoulder: [Moved; 2],
    pub upper: [Moved; 2],
    pub fore: [Moved; 2],
    /// Each fist without its fingers, the right with the gun it holds, and its fingers open and
    /// closed, which go where the fist does.
    pub fist: [Moved; 2],
    /// The gun's barrels, which turn about its line: the right fist's own +y through their pivot,
    /// which is `beside` the fist's.
    pub barrels: Moved,
    pub beside: [f32; 3],
    /// The missiles in its pods that are left, by how many are gone, each lot one shape in the torso's
    /// frame.
    pub missiles: [ShapeId; TITAN_TUBES as usize],
    /// What shines by itself on it (`LIT`), each with the part it is on.
    pub lit: [(Part, Moved); 5],
    pub open: [Moved; 2],
    pub closed: [Moved; 2],
    pub thigh: [Moved; 2],
    pub shin: [Moved; 2],
    pub foot: [Moved; 2],
}

impl Giant {
    /// The shape that is drawn for `part`; the torso is the kind's `solid`.
    pub fn of(&self, part: Part) -> Option<Moved> {
        Some(match part {
            Part::Torso => return None,
            Part::Head => self.head,
            Part::Shoulder(side) => self.shoulder[side],
            Part::Upper(side) => self.upper[side],
            Part::Fore(side) => self.fore[side],
            Part::Fist(side) => self.fist[side],
            Part::Thigh(side) => self.thigh[side],
            Part::Shin(side) => self.shin[side],
            Part::Foot(side) => self.foot[side],
        })
    }
}

/// The materials of a Titan that shine by themselves, as the browser's `UNLIT`: the light in its chest, its
/// visor and the insides of its thrusters.
const LIT: [&str; 3] = ["lamp", "visor", "ember"];

/// Which of a Titan's tubes, from 0 in the order they fire, the missile called `name` is in.
fn missile(name: &str) -> Option<usize> {
    name.strip_prefix("missile_")?.parse::<usize>().ok()?.checked_sub(1)
}

/// The file `kind`'s model is in, without `.glb`.
#[cfg(test)]
pub(crate) fn file_of(kind: u8) -> Option<&'static str> {
    MODELS.iter().find(|named| named.kind == kind).map(|named| named.file)
}

/// The shapes of the kinds, in the engine.
#[derive(Default)]
pub struct Models {
    shapes: HashMap<u8, Parts>,
    /// `None` if the soldier's file could not be read.
    pub people: Option<People>,
    /// `None` if the ape's file could not be read.
    pub apes: Option<Apes>,
    /// The flags and emblems of a battle's sides; `None` if their file could not be read.
    pub colours: Option<crate::colours::Colours>,
    /// The parachutes, and those of a vehicle dropped from an aeroplane; `None` if their file could not be read.
    pub chutes: Option<crate::chutes::Shapes>,
    pub cargo_chutes: Option<crate::chutes::Shapes>,
}

impl Models {
    /// Reads every kind's model from `dir` into `engine`. One that is missing or cannot be read is
    /// said in the log and left undrawn.
    pub fn load(engine: &mut Engine, dir: &Path) -> Self {
        let mut shapes = HashMap::new();
        // The layers of pictures the vehicles painted by one are given, after the people's.
        let mut painted = vkengine::engine::PEOPLE_PICTURES;
        for named in MODELS.iter().filter(|named| named.node.is_none()) {
            let mut read = || -> Result<Parts> {
                let path = dir.join(format!("{}.glb", named.file));
                let bytes = std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
                let mut model = Model::read(&bytes)?;
                let pictures = model.pictures()?;
                if !pictures.is_empty() {
                    engine.put_pictures(painted, &pictures)?;
                    model = model.painted_from(u16::try_from(painted)?);
                    painted += pictures.len() as u32;
                }
                // A machine with two forms: its hull, and each folding node by itself, its glass
                // with it (`tools/vehicles/build_skua.py` names them).
                if let Ok(rig) = client_core::fold::Rig::read(&bytes) {
                    let folds = |path: &[&str]| rig.nodes.iter().any(|node| path.first() == Some(&node.name.as_str()));
                    let hull = model.part(|path| !folds(path), |_| true)?;
                    let vent = vent(&hull);
                    let solid = engine.add_shape(&hull)?;
                    let shapes = rig.nodes.iter().map(|node| engine.add_shape(&model.part(|path| path.first() == Some(&node.name.as_str()), |material| material != GLASS)?)).collect::<Result<Vec<_>>>()?;
                    // Its glass, the canopy, a shape of its own on the node it is part of, to be seen through.
                    let panes = rig.nodes.iter().map(|node| model.part(|path| path.first() == Some(&node.name.as_str()), |material| material == GLASS).ok().map(|pane| engine.add_shape(&pane)).transpose()).collect::<Result<Vec<_>>>()?;
                    let loose = (0..rig.nodes.len()).map(|index| folded(engine, &model, &rig, index)).collect::<Result<Vec<_>>>()?;
                    return Ok(Parts { solid, panes: None, centre: named.centre, vent, turret: None, gun: None, launcher: None, legs: Vec::new(), ramp: Vec::new(), roof: None, giant: None, fold: Some(Folding { rig, shapes, panes, loose }), spinners: Vec::new(), far_wheels: None, rear: None, loose: Vec::new(), whole_turret: None, cockpit: None, steering: None, speedo: None, surfaces: crate::hull::Surfaces::default(), wear: None, headlight: None, paint: paint_of(named.kind), gloss: named.gloss });
                }
                let folding = |name: &str| folds(named.kind).iter().chain(ramp(named.kind)).any(|fold| fold.node == name);
                let moves = |path: &[&str]| path.contains(&COCKPIT) || path.contains(&NEEDLES[0]) || path.contains(&TURRET) || path.contains(&GUN) || path.contains(&ROOF_MOUNT) || path.iter().any(|name| spins(name).is_some() || LOOSE.contains(name) || folding(name)) || path.contains(&FAR_WHEELS) || path.contains(&REAR);
                // A car's lamps, bumpers and doors are drawn apart from its body, to show its wear.
                let (body, panes, wear) = if shared::vehicles::vehicle_def(named.kind).car_wheels {
                    let apart = crate::wear::apart(engine, &model, named.kind, named.centre, &|path| !moves(path))?;
                    (apart.body, apart.panes, Some(apart.kit))
                } else if shared::vehicles::vehicle_def(named.kind).doors.is_empty() {
                    (model.part(|path| !moves(path), |material| material != GLASS)?, model.shape_of(|_| true, |material| material == GLASS).ok(), None)
                } else {
                    // Any other kind with doors has those alone drawn apart.
                    let still = |path: &[&str]| !moves(path) && crate::wear::door_at(path).is_none();
                    (model.part(still, |material| material != GLASS)?, model.part(still, |material| material == GLASS).ok(), Some(crate::wear::Kit::doors(engine, &model, named.kind)?))
                };
                // A prize lying about is drawn raised and larger than its file, which is as it is worn.
                let body = match looks::prizes::lying(named.kind) {
                    Some(lying) => laid(body, lying),
                    None => body,
                };
                let solid = engine.add_shape(&body)?;
                let vent = vent(&body);
                // The panes are a shape of their own, so that whoever sits inside can be left to
                // see out: they are drawn as solid as the rest.
                let panes = panes.map(|panes| engine.add_shape(&panes)).transpose()?;
                let mut surfaces = crate::hull::Surfaces::default();
                // A round meets the whole body, its doors and bumpers too.
                let whole = if wear.is_some() { model.part(|path| !moves(path), |material| material != GLASS)? } else { body.clone() };
                surfaces.parts[crate::hull::HULL] = Some(crate::hull::Surface::of(&whole));
                let mut moved = |node: &str, keep: &dyn Fn(&[&str]) -> bool| -> Result<Option<(Moved, crate::hull::Surface)>> {
                    let Some(pivot) = model.origin(node) else { return Ok(None) };
                    let mesh = model.part(keep, |material| material != GLASS)?;
                    Ok(Some((Moved { shape: engine.add_shape(&mesh)?, pivot }, crate::hull::Surface::of(&mesh))))
                };
                let turret = moved(TURRET, &|path| path.contains(&TURRET) && !path.contains(&GUN) && !path.contains(&ROOF_MOUNT) && !path.contains(&RAM) && !path.iter().any(|name| spins(name).is_some()))?;
                let gun = moved(GUN, &|path| path.contains(&GUN) && !path.contains(&ROD) && !path.iter().any(|name| name.starts_with(LID)))?;
                let launcher = match (moved(RAM, &|path| path.contains(&RAM))?, moved(ROD, &|path| path.contains(&ROD))?) {
                    (Some((ram, _)), Some((rod, _))) => {
                        let mut lids = Vec::new();
                        for lid in (1..).map(|number| format!("{LID}{number}")).take_while(|lid| model.origin(lid).is_some()) {
                            lids.extend(moved(&lid, &|path| path.contains(&lid.as_str()))?.map(|(lid, _)| lid.shape));
                        }
                        Some(Launcher { ram, rod, lids })
                    }
                    _ => None,
                };
                let on_rear = |path: &[&str]| path.contains(&REAR) && !path.iter().any(|name| spins(name).is_some() || *name == REAR_FAR_WHEELS);
                let rear = moved(REAR, &|path| on_rear(path) && crate::wear::door_at(path).is_none())?;
                let roof = match (moved(ROOF_MOUNT, &|path| path.contains(&ROOF_MOUNT) && !path.contains(&ROOF_GUN))?, moved(ROOF_GUN, &|path| path.contains(&ROOF_GUN))?) {
                    (Some((mount, _)), Some((gun, _))) => Some(Roof { mount, gun, on_turret: model.under(ROOF_MOUNT, TURRET) }),
                    _ => None,
                };
                let mut hinged = |folds: &'static [looks::gear::Fold]| -> Result<Vec<Leg>> {
                    folds.iter().map(|fold| {
                        let (leg, _) = moved(fold.node, &|path| path.contains(&fold.node))?.with_context(|| format!("no node {}", fold.node))?;
                        let wing = ["wing_L", "wing_R"].into_iter().find(|wing| model.under(fold.node, wing));
                        Ok(Leg { leg, fold, shed_by: wing.and_then(|wing| shed_by(named.kind, wing)) })
                    }).collect()
                };
                let (legs, ramp) = (hinged(folds(named.kind))?, hinged(ramp(named.kind))?);
                let turret = turret.map(|(part, surface)| {
                    surfaces.parts[crate::hull::TURRET] = Some(surface);
                    part
                });
                let gun = gun.map(|(part, surface)| {
                    surfaces.parts[crate::hull::GUN] = Some(surface);
                    part
                });
                let mut spinners = spinners(engine, &model, named.kind)?;
                let far_wheels = model.origin(FAR_WHEELS).map(|_| -> Result<ShapeId> { engine.add_shape(&model.part(|path| path.contains(&FAR_WHEELS), |_| true)?) }).transpose()?;
                let rear = match rear {
                    Some((body, _)) => {
                        // A round meets its door too.
                        surfaces.parts[crate::hull::REAR] = Some(crate::hull::Surface::of(&model.part(on_rear, |material| material != GLASS)?));
                        let panes = model.part(|path| on_rear(path) && crate::wear::door_at(path).is_none(), |material| material == GLASS).ok().map(|panes| engine.add_shape(&panes)).transpose()?;
                        let on_rear = spinners.extract_if(.., |spinner| spinner.on_rear).collect();
                        Some(RearCar { body, panes, spinners: on_rear, far_wheels: engine.add_shape(&model.part(|path| path.contains(&REAR_FAR_WHEELS), |_| true)?)? })
                    }
                    None => None,
                };
                let mut pieces = Vec::new();
                for name in LOOSE {
                    pieces.extend(loose(engine, &model, named.kind, name, &|path| path.contains(&name) && !path.iter().any(|name| folding(name)))?);
                }
                let whole_turret = loose(engine, &model, named.kind, TURRET, &|path| path.contains(&TURRET) && !path.contains(&COCKPIT) && !path.iter().any(|name| spins(name).is_some()))?;
                let headlight = model.part(|path| !moves(path), |material| material == crate::wear::LAMP).ok().and_then(|lamps| crate::lamps::front_lamps(&lamps.vertices.iter().map(|vertex| vertex.position).collect::<Vec<_>>()));
                let cockpit = match model.origin(COCKPIT) {
                    Some(_) => {
                        let mut node = |name: &str| -> Result<Moved> {
                            let pivot = model.origin(name).with_context(|| format!("no node {name}"))?;
                            Ok(Moved { shape: engine.add_shape(&model.part(|path| path.contains(&name), |_| true)?)?, pivot })
                        };
                        let (stick, needles) = (node(STICK)?, [node(NEEDLES[0])?, node(NEEDLES[1])?]);
                        let throttle = model.origin(THROTTLE).map(|_| node(THROTTLE)).transpose()?;
                        let lift = model.origin(LIFT).map(|_| node(LIFT)).transpose()?;
                        let moving = |path: &[&str]| [STICK, THROTTLE, LIFT, NEEDLES[0], NEEDLES[1]].iter().any(|name| path.contains(name));
                        let dash = engine.add_shape(&model.part(|path| path.contains(&COCKPIT) && !moving(path), |_| true)?)?;
                        Some(Cockpit { dash, stick, throttle, lift, needles })
                    }
                    None => None,
                };
                // A car's speedometer: its needle, which stands alone on its dash, with no cockpit.
                let speedo = match (&cockpit, model.origin(NEEDLES[0])) {
                    (None, Some(pivot)) => Some(Moved { shape: engine.add_shape(&model.part(|path| path.contains(&NEEDLES[0]), |_| true)?)?, pivot }),
                    _ => None,
                };
                let steering = steering_of(&model)?;
                if named.kind != KIND_TITAN {
                    return Ok(Parts { solid, panes, centre: named.centre, vent, turret, gun, launcher, legs, ramp, roof, giant: None, fold: None, spinners, far_wheels, rear, loose: pieces, whole_turret, cockpit, steering, speedo, surfaces, wear, headlight, paint: paint_of(named.kind), gloss: named.gloss });
                }
                // A Titan's nodes are named in `tools/vehicles/build_titan.py`: its torso, its head
                // and each bone of its limbs, with the fingers and the gun under the fists.
                let barrels = Moved {
                    shape: engine.add_shape(&model.part(|path| path == ["fist_R", "barrels_R"], |_| true)?)?,
                    pivot: model.origin("barrels_R").context("no node barrels_R")?,
                };
                let fist = model.origin("fist_R").context("no node fist_R")?;
                let beside = std::array::from_fn(|k| barrels.pivot[k] - fist[k]);
                let left = |gone: usize| model.part(|path| missile(path[0]).is_some_and(|tube| tube >= gone), |_| true);
                let missiles = (0..usize::from(TITAN_TUBES)).map(|gone| engine.add_shape(&left(gone)?)).collect::<Result<Vec<_>>>()?;
                // What shines by itself on the node `on`, which is the part `of` or hangs under it.
                let mut shining = |of: &str, on: &str| -> Result<Moved> {
                    let pivot = model.origin(of).with_context(|| format!("no node {of}"))?;
                    Ok(Moved { shape: engine.add_shape(&model.part(|path| path[path.len() - 1] == on, |material| LIT.contains(&material))?)?, pivot })
                };
                let lit = [
                    (Part::Torso, shining("torso", "torso")?),
                    (Part::Head, shining("head", "head")?),
                    (Part::Shin(0), shining("shin_L", "shin_L")?),
                    (Part::Shin(1), shining("shin_R", "shin_R")?),
                    (Part::Fist(TITAN_GUN_HAND), shining("fist_R", "gun_R")?),
                ];
                let mut node = |name: &str, with: &[&str]| -> Result<Moved> {
                    let pivot = model.origin(name).with_context(|| format!("no node {name}"))?;
                    let keep = |path: &[&str]| path[0] == name && (path.len() == 1 || with.contains(&path[path.len() - 1]));
                    Ok(Moved { shape: engine.add_shape(&model.part(keep, |material| !LIT.contains(&material))?)?, pivot })
                };
                let mut pair = |name: &str, with: &[&str]| -> Result<[Moved; 2]> { Ok([node(&format!("{name}_L"), with)?, node(&format!("{name}_R"), with)?]) };
                let giant = Giant {
                    shoulder: pair("shoulder", &[])?,
                    upper: pair("upper", &[])?,
                    fore: pair("fore", &[])?,
                    fist: pair("fist", &["gun_R"])?,
                    barrels,
                    beside,
                    missiles: missiles.try_into().expect("one lot for each tube"),
                    thigh: pair("thigh", &[])?,
                    shin: pair("shin", &[])?,
                    foot: pair("foot", &[])?,
                    head: node("head", &[])?,
                    open: [node("fist_L", &["open_L"])?, node("fist_R", &["open_R"])?],
                    closed: [node("fist_L", &["closed_L"])?, node("fist_R", &["closed_R"])?],
                    lit,
                };
                let torso = engine.add_shape(&model.part(|path| path == ["torso"], |material| !LIT.contains(&material))?)?;
                Ok(Parts { solid: torso, panes: None, centre: named.centre, vent: [0.0; 3], turret: None, gun: None, launcher: None, legs: Vec::new(), ramp: Vec::new(), roof: None, giant: Some(giant), fold: None, spinners: Vec::new(), far_wheels: None, rear: None, loose: Vec::new(), whole_turret: None, cockpit: None, steering: None, speedo: None, surfaces: crate::hull::Surfaces::default(), wear: None, headlight: None, paint: paint_of(named.kind), gloss: named.gloss })
            };
            match read() {
                Ok(parts) => {
                    shapes.insert(named.kind, parts);
                }
                Err(error) => log::warn!("no model for kind {}: {error:#}", named.kind),
            }
        }
        let people = match Self::people(engine, dir) {
            Ok(people) => Some(people),
            Err(error) => {
                log::warn!("nobody on foot is drawn: {error:#}");
                None
            }
        };
        let apes = match Self::apes(engine, dir) {
            Ok(apes) => Some(apes),
            Err(error) => {
                log::warn!("no ape is drawn: {error:#}");
                None
            }
        };
        let colours = match crate::colours::Colours::load(engine, dir, painted) {
            Ok(colours) => Some(colours),
            Err(error) => {
                log::warn!("a battle has no flags: {error:#}");
                None
            }
        };
        let mut chutes = |file: &str| match crate::chutes::Shapes::load(engine, dir, file) {
            Ok(chutes) => Some(chutes),
            Err(error) => {
                log::warn!("no canopy of {file} is drawn: {error:#}");
                None
            }
        };
        let (chutes, cargo_chutes) = (chutes("parachute.glb"), chutes("cargo_chute.glb"));
        let read = shapes.len() + people.as_ref().map_or(0, |people| people.outfits.len());
        log::info!("{read} of {} models read", MODELS.len());
        Self { shapes, people, apes, colours, chutes, cargo_chutes }
    }

    /// The soldier's file: its rig, the outfit of each kind that is a person, and every weapon.
    fn people(engine: &mut Engine, dir: &Path) -> Result<People> {
        let path = dir.join("player.glb");
        let bytes = std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
        let model = Model::read(&bytes)?;
        let figures = Figures::new(model.rig()?);
        let pictures = model.pictures()?;
        engine.put_pictures(0, &pictures)?;
        let skins = figure::TONES.map(|tone| ["man", "woman"].map(|sex| model.picture_of(&format!("skin_{tone}_{sex}"))));
        if skins.iter().flatten().any(Option::is_none) {
            log::warn!("{} lacks a skin: those who wear it are painted from the wrong picture", path.display());
        }
        let skins = skins.map(|pair| pair.map(|skin| skin.unwrap_or(0)));
        let mut outfits = HashMap::new();
        // Each outfit once, though two kinds wear it.
        let mut made: HashMap<&str, Outfit> = HashMap::new();
        for named in MODELS {
            let Some(cuts) = named.node else { continue };
            let mut worn = Vec::new();
            for &node in cuts {
                if !made.contains_key(node) {
                    let figure = model.figure(|name| name == node).with_context(|| format!("outfit {node}"))?;
                    let woman = figure::woman(node);
                    // Its pieces are drawn without pictures, so they are painted into them, the skin a middle tone.
                    let baked = vkengine::models::bake(&figure, &pictures, skins[1][usize::from(woman)]);
                    let mut cut = Vec::new();
                    for piece in gibs::cut(&baked, &figures.rig) {
                        cut.push(match piece {
                            Some((mesh, joint, centre)) => Some(Piece { shape: engine.add_shape(&mesh)?, joint, centre }),
                            None => None,
                        });
                    }
                    let whole = engine.add_figure(&figure)?;
                    // Further off, coarser.
                    let coarser = [1, 2].map(|level| model.figure(|name| name == format!("{node}_lod{level}")).and_then(|level| engine.add_figure(&level)));
                    match coarser {
                        [Ok(near), Ok(far)] => engine.set_figure_levels(whole, &[(figure::LEVELS[0].from.quest, near), (figure::LEVELS[1].from.quest, far)], far),
                        _ => log::warn!("{node} has no coarser levels: it is drawn whole however far off"),
                    }
                    made.insert(node, Outfit { figure: whole, pieces: cut, woman });
                }
                worn.push(made[node].clone());
            }
            outfits.insert(named.kind, worn);
        }
        let mut weapons = HashMap::new();
        for (_, node) in figure::WEAPONS {
            if !weapons.contains_key(node) {
                weapons.insert(node, engine.add_figure(&model.figure(|name| name == node).with_context(|| format!("weapon {node}"))?)?);
            }
        }
        let hands = Hands::new(&figures.rig);
        if hands.is_none() {
            log::warn!("the soldier's rig has no arms to draw the player's own by");
        }
        let folding = gibs::folding(&figures.rig);
        let stumps = gibs::stumps(&figures.rig);
        let bones = gibs::bones(&figures.rig);
        let pulls = crate::grip::pulls(&figures.rig);
        let muzzles = (0..=u8::MAX)
            .filter_map(|item| {
                let node = figure::weapon_of(item)?;
                let joint = figures.rig.joint(&format!("muzzle_{}", &node["weapon_".len()..]))?;
                Some((item, (joint, gibs::bound_at(&figures.rig.joints[joint].inverse_bind))))
            })
            .collect();
        if figures.carriage.is_none() {
            log::warn!("the soldier's rig lacks a joint a ragdoll needs: the dead are laid in the crawl pose");
        }
        Ok(People { figures, hands, outfits, weapons, skins, folding, stumps, bones, pulls, muzzles })
    }

    /// The ape's file (`tools/character/build_ape.py`): its rig and its one body.
    fn apes(engine: &mut Engine, dir: &Path) -> Result<Apes> {
        let path = dir.join("ape.glb");
        let bytes = std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
        let model = Model::read(&bytes)?;
        let figure = engine.add_figure(&model.figure(|name| name == "body_ape").context("the ape's body")?)?;
        Apes::new(model.rig()?, figure).context("the ape's rig lacks an arm or a clip")
    }

    /// What kind `kind` is drawn as, if it has a model.
    pub fn of(&self, kind: u8) -> Option<&Parts> {
        self.shapes.get(&kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_prize_lying_about_is_drawn_raised_and_larger_than_as_worn() {
        let lying = looks::prizes::lying(KIND_BACKPACK).unwrap();
        let mut worn = MeshData { vertices: vec![Default::default()], indices: vec![0, 0, 0], centre: [0.0, 0.23, 0.0], radius: 0.3 };
        worn.vertices[0].position = [0.18, 0.46, -0.09];
        let laid = laid(worn, lying);
        assert_eq!(laid.vertices[0].position, [0.18 * lying.scale, 0.46 * lying.scale + lying.lift, -0.09 * lying.scale]);
        assert_eq!(laid.centre, [0.0, 0.23 * lying.scale + lying.lift, 0.0]);
        assert_eq!(laid.radius, 0.3 * lying.scale);
    }

    #[test]
    fn every_vehicle_whose_model_has_a_propeller_or_screw_turns_it_by_its_own_rule() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../client/public/models");
        let mut propelled = Vec::new();
        for named in MODELS.iter().filter(|named| named.node.is_none() && looks::look(named.kind).is_some()) {
            let bytes = std::fs::read(dir.join(format!("{}.glb", named.file))).unwrap();
            let model = Model::read(&bytes).unwrap();
            if model.names().iter().any(|name| ["prop", "prop_L"].contains(name)) {
                assert!(looks::look(named.kind).unwrap().prop.is_some(), "{} has a prop and no rule for it", named.file);
                propelled.push(named.kind);
            }
        }
        assert!(propelled.contains(&KIND_PE2) && propelled.contains(&KIND_SUBMARINE) && propelled.contains(&KIND_RAFT) && propelled.contains(&KIND_LOITER), "{propelled:?}");
    }

    #[test]
    fn every_model_named_is_a_file_of_the_game_with_the_node_named_and_no_kind_is_named_twice() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../client/public/models");
        let mut kinds = std::collections::HashSet::new();
        for named in MODELS {
            assert!(kinds.insert(named.kind), "kind {} twice", named.kind);
            let bytes = std::fs::read(dir.join(format!("{}.glb", named.file))).unwrap_or_else(|error| panic!("{}: {error}", named.file));
            vkengine::models::load(&bytes, |name| named.node.is_none_or(|cuts| cuts.contains(&name))).unwrap_or_else(|error| panic!("{}: {error:#}", named.file));
        }
        // Every weapon held is a skinned node of the soldier's file, every body has its coarser levels and
        // every tone its skins (`looks::figure`).
        let bytes = std::fs::read(dir.join("player.glb")).expect("the soldier");
        let model = Model::read(&bytes).unwrap();
        for (_, node) in figure::WEAPONS {
            model.figure(|name| name == node).unwrap_or_else(|error| panic!("{node}: {error:#}"));
        }
        for body in figure::PEOPLE.iter().flat_map(|people| people.bodies) {
            for level in 1..=figure::LEVELS.len() {
                model.figure(|name| name == format!("{body}_lod{level}")).unwrap_or_else(|error| panic!("{body}_lod{level}: {error:#}"));
            }
        }
        for tone in figure::TONES {
            for sex in ["man", "woman"] {
                assert!(model.picture_of(&format!("skin_{tone}_{sex}")).is_some(), "skin_{tone}_{sex}");
            }
        }
    }

    #[test]
    fn everyone_on_foot_and_what_they_hold_fits_the_engines_room_for_figures() {
        // Past it the headset draws no people at all (`Engine::add_figure`).
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../client/public/models");
        let bytes = ["player.glb", "ape.glb"].map(|file| std::fs::read(dir.join(file)).expect(file));
        let [people, ape] = bytes.each_ref().map(|bytes| Model::read(bytes).unwrap());
        let mut names: Vec<String> = figure::PEOPLE.iter().flat_map(|people| people.bodies).flat_map(|body| [String::new(), "_lod1".into(), "_lod2".into()].map(|level| format!("{body}{level}"))).collect();
        names.extend(figure::WEAPONS.iter().map(|(_, node)| (*node).to_string()));
        names.sort_unstable();
        names.dedup();
        let mut figures: Vec<_> = names.iter().map(|node| people.figure(|name| name == node).unwrap_or_else(|error| panic!("{node}: {error:#}"))).collect();
        figures.push(ape.figure(|name| name == "body_ape").unwrap());
        let vertices: usize = figures.iter().map(|figure| figure.mesh.vertices.len()).sum();
        let indices: usize = figures.iter().map(|figure| figure.mesh.indices.len()).sum();
        assert!(vertices <= vkengine::engine::FIGURE_VERTICES && indices <= vkengine::engine::FIGURE_INDICES, "{vertices} vertices, {indices} indices");
    }

    #[test]
    fn every_vehicle_kind_has_a_model_on_the_headset() {
        // A kind added for the browser alone fails here: name its file in `MODELS` (PARITY.md).
        for def in shared::vehicles::VEHICLES {
            assert!(MODELS.iter().any(|named| named.kind == def.kind), "{} (kind {}) has no model in MODELS", def.name, def.kind);
        }
    }

    #[test]
    fn two_cars_of_a_kind_wear_the_paints_their_ids_pick_and_a_tank_stays_as_modelled() {
        let named = |kind: u8| MODELS.iter().find(|named| named.kind == kind).unwrap();
        let finish = |kind: u8, id: u32| Finish::painted(paint_of(kind).coat(id), named(kind).gloss);
        assert_ne!(finish(KIND_VOLVO_240, 7).paint, finish(KIND_VOLVO_240, 8).paint);
        assert_eq!(finish(KIND_VOLVO_240, 1).paint, finish(KIND_VOLVO_240, 7).paint);
        assert_eq!((finish(KIND_TANK, 3).paint, finish(KIND_TANK, 3).gloss), (None, Finish::MATT));
        // Every kind with paints has a model whose paint they go on.
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../client/public/models");
        for named in MODELS.iter().filter(|named| paint_of(named.kind).coat(0).is_some()) {
            let bytes = std::fs::read(dir.join(format!("{}.glb", named.file))).unwrap();
            let model = Model::read(&bytes).unwrap();
            assert!(model.shape(|_| true).unwrap().vertices.iter().any(|v| v.normal[3] == 127), "{}", named.file);
        }
    }

    #[test]
    fn every_piece_a_wreck_throws_is_in_some_model_and_wings_legs_and_tail_rotors_come_off_by_their_parts() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../client/public/models");
        let files: Vec<Vec<u8>> = MODELS.iter().filter(|named| named.node.is_none()).filter_map(|named| std::fs::read(dir.join(format!("{}.glb", named.file))).ok()).collect();
        for piece in looks::wear::WRECK_PIECES {
            assert!(files.iter().any(|bytes| Model::read(bytes).unwrap().origin(piece).is_some()), "no model has {piece}");
        }
        assert_eq!((shed_by(KIND_PLANE, "wing_L"), shed_by(KIND_PLANE, "wing_R"), shed_by(KIND_PLANE, "prop")), (Some(2), Some(3), Some(0)));
        assert_eq!((shed_by(KIND_ANVIL, "wing_L"), shed_by(KIND_ION, "wing_R")), (Some(2), Some(3)), "an Anvil's halves and an Ion's wings");
        assert_eq!((shed_by(KIND_SPITFIRE, "wing_L"), shed_by(KIND_SPITFIRE, "wing_R"), shed_by(KIND_SPITFIRE, "prop")), (Some(2), Some(3), Some(0)));
        assert_eq!((shed_by(KIND_PE2, "prop_L"), shed_by(KIND_PE2, "prop_R")), (Some(0), Some(0)), "both its propellers go with its engines");
        assert_eq!((shed_by(KIND_HELI, "tail_rotor"), shed_by(KIND_HELI, "rotor")), (Some(2), None));
        assert_eq!((shed_by(KIND_WALKER, "hip_L"), shed_by(KIND_HEN, "wing_L"), shed_by(KIND_LOITER, "prop")), (Some(2), None, None), "a hen's wings and a drone's propeller go only with a wreck");
        assert_eq!(piece_of("turret"), Some(0));
    }

    #[test]
    fn the_kinds_the_browser_builds_in_code_train_their_guns_and_spin_their_screws_as_modelled() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../client/public/models");
        let read = |file: &str| std::fs::read(dir.join(format!("{file}.glb"))).unwrap();
        for file in ["mortar", "pak"] {
            let bytes = read(file);
            let model = Model::read(&bytes).unwrap();
            let (turret, gun) = (model.origin(TURRET).unwrap_or_else(|| panic!("{file}: no turret")), model.origin(GUN).unwrap_or_else(|| panic!("{file}: no gun")));
            assert!(model.under(GUN, TURRET), "{file}: its gun is laid on its traverse");
            // The barrel nods about its trunnions, over the carriage.
            assert!(gun[1] >= turret[1] - 0.05 && gun[1] > 0.0, "{file}: {turret:?} {gun:?}");
            assert!(!model.part(|path| path.contains(&GUN), |_| true).unwrap().indices.is_empty(), "{file}: its barrel is drawn");
        }
        for (file, kind) in [("submarine", KIND_SUBMARINE), ("loiter", KIND_LOITER)] {
            let bytes = read(file);
            let model = Model::read(&bytes).unwrap();
            assert_eq!(spinning(&model, kind).into_iter().map(|(.., spin)| spin).collect::<Vec<_>>(), [Spin::Rotor { axis: 2, share: 1.0 }], "{file}");
        }
    }

    #[test]
    fn the_cockpits_have_their_controls_where_the_hands_reach_for_them() {
        use shared::consts::{KIND_AIR_AMBULANCE, KIND_HELI, KIND_PLANE, KIND_HUEY, KIND_SEAPLANE};
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../client/public/models");
        let kinds = [("ion", KIND_ION), ("anvil", KIND_ANVIL), ("plane", KIND_PLANE), ("seaplane", KIND_SEAPLANE), ("spitfire", KIND_SPITFIRE), ("pe2", KIND_PE2), ("cargo_plane", KIND_CARGO_PLANE), ("heli", KIND_HELI), ("huey", KIND_HUEY), ("air_ambulance", KIND_AIR_AMBULANCE)];
        for (file, kind) in kinds {
            let bytes = std::fs::read(dir.join(format!("{file}.glb"))).unwrap();
            let model = Model::read(&bytes).unwrap();
            let cockpit = shared::cockpit::cockpit(kind).unwrap();
            let near = |name: &str, at: [f32; 3], within: f32| {
                let origin = model.origin(name).unwrap_or_else(|| panic!("{file}: no {name}"));
                assert!((0..3).all(|k| (origin[k] - at[k]).abs() < within), "{file}: {name} at {origin:?}, not {at:?}");
            };
            near(STICK, cockpit.stick, 1e-3);
            // Each lever the kind has, and none it has not.
            for (name, pivot) in [(THROTTLE, cockpit.throttle), (LIFT, cockpit.lift)] {
                match pivot {
                    Some(pivot) => near(name, pivot, 1e-3),
                    None => assert!(model.origin(name).is_none(), "{file}: a {name} it does not fly with"),
                }
            }
            // A needle stands just proud of its dial's face.
            for (name, dial) in NEEDLES.iter().zip(cockpit.dials) {
                near(name, dial, 0.02);
            }
            assert!(model.under(STICK, COCKPIT), "{file}");
            // The cockpit is not drawn with the hull.
            let hull = model.part(|path| !path.contains(&COCKPIT), |_| true).unwrap();
            let all = model.part(|_| true, |_| true).unwrap();
            assert!(hull.vertices.len() < all.vertices.len(), "{file}");
        }
    }

    #[test]
    fn every_car_with_a_steering_wheel_has_a_speedometer_and_a_wheel_a_hand_can_go_round() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../client/public/models");
        let mut cars = 0;
        for named in MODELS.iter().filter(|named| named.node.is_none()) {
            let Ok(bytes) = std::fs::read(dir.join(format!("{}.glb", named.file))) else { continue };
            let model = Model::read(&bytes).unwrap();
            let Some(steering) = steering_of(&model).unwrap() else { continue };
            cars += 1;
            assert!((0.15..0.26).contains(&steering.radius), "{}: a rim of {}", named.file, steering.radius);
            let needle = model.origin(NEEDLES[0]).unwrap_or_else(|| panic!("{}: no speedometer", named.file));
            // The dial is ahead of the wheel and within a reach of it.
            assert!(needle[2] < steering.hub[2] + 0.01 && (0..3).map(|k| (needle[k] - steering.hub[k]).powi(2)).sum::<f32>().sqrt() < 0.9, "{}: {needle:?} {steering:?}", named.file);
            // The wheel is ahead of and below the driver's eye, where the hands reach it: the model sits
            // `centre` under the hull's middle, which the seat is measured from.
            let eye = shared::vehicles::vehicle_def(named.kind).seat_heads[0];
            let [x, y, z] = [steering.hub[0] - eye[0], steering.hub[1] - named.centre - eye[1], steering.hub[2] - eye[2]];
            assert!(x.abs() < 0.1 && (-0.75..-0.1).contains(&y) && (-0.75..-0.2).contains(&z), "{}: the wheel at {:?} from the eye", named.file, [x, y, z]);
        }
        assert!(cars >= 20, "{cars}");
    }

    #[test]
    fn wheels_roll_on_their_sides_the_front_ones_steer_and_rotors_and_propellers_spin() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../client/public/models");
        let read = |file: &str| std::fs::read(dir.join(format!("{file}.glb"))).unwrap();
        let wheels = |spun: &[(&str, [f32; 3], Spin)]| -> Vec<(String, f32, f32)> {
            spun.iter().filter_map(|&(name, _, spin)| match spin {
                Spin::Wheel { side, steer, .. } => Some((name.to_owned(), side, steer)),
                _ => None,
            }).collect()
        };
        // A car: four wheels, the front pair steering the whole lock, on the side its name says.
        let bytes = read("volvo_240");
        let model = Model::read(&bytes).unwrap();
        let car = wheels(&spinning(&model, KIND_VOLVO_240));
        assert_eq!(car.len(), 4, "{car:?}");
        for (name, side, steer) in &car {
            assert_eq!(*side, if name.ends_with('L') { -1.0 } else { 1.0 }, "{name}");
            assert!((*steer - if name.contains('F') { 1.0 } else { 0.0 }).abs() < 0.05, "{name} steers {steer}");
        }
        // An eight-wheeler's second axle steers less than its first, and its last two none.
        let bytes = read("amv");
        let model = Model::read(&bytes).unwrap();
        let amv = wheels(&spinning(&model, KIND_AMV));
        let steer = |wanted: &str| amv.iter().find(|(name, ..)| name == wanted).unwrap().2;
        assert!(steer("wheel_FL") > 0.95 && steer("wheel_FL2") > 0.2 && steer("wheel_FL2") < 0.8, "{amv:?}");
        assert!(amv.iter().filter(|(.., steer)| *steer == 0.0).count() >= 4, "{amv:?}");
        // A tank's road wheels roll but none steer.
        let bytes = read("tank");
        let model = Model::read(&bytes).unwrap();
        let tank = wheels(&spinning(&model, KIND_TANK));
        assert!(tank.len() >= 8 && tank.iter().all(|(.., steer)| *steer == 0.0), "{tank:?}");
        assert!(tank.iter().any(|(_, side, _)| *side < 0.0) && tank.iter().any(|(_, side, _)| *side > 0.0));
        // Its sprocket, the seventh wheel of each side, turns a tooth for each link of the track that goes
        // by, which is less than a road wheel turns, and the road wheels all as the ground goes.
        let gearing = |wanted: &str| spinning(&model, KIND_TANK).into_iter().find_map(|(name, _, spin)| match spin {
            Spin::Wheel { gearing, .. } if name == wanted => Some(gearing),
            _ => None,
        });
        assert_eq!(gearing("wheel_L_0"), Some(1.0));
        assert!(gearing("wheel_L_6").is_some_and(|gearing| (0.8..0.99).contains(&gearing)) && gearing("wheel_L_6") == gearing("wheel_R_6"), "{:?}", gearing("wheel_L_6"));
        // A helicopter's rotor about y and its tail rotor about x, faster; a plane's propeller about z.
        let bytes = read("heli");
        let model = Model::read(&bytes).unwrap();
        let rotors: Vec<Spin> = spinning(&model, KIND_HELI).into_iter().map(|(.., spin)| spin).collect();
        assert!(rotors.contains(&Spin::Rotor { axis: 1, share: 1.0 }) && rotors.contains(&Spin::Rotor { axis: 0, share: 1.6 }), "{rotors:?}");
        let bytes = read("plane");
        let model = Model::read(&bytes).unwrap();
        assert_eq!(spinning(&model, KIND_PLANE).into_iter().map(|(.., spin)| spin).collect::<Vec<_>>(), [Spin::Rotor { axis: 2, share: 1.0 }]);
    }

    #[test]
    fn a_cars_steering_wheel_turns_before_its_driver_and_a_snowmobiles_skis_steer_on_their_pivots() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../client/public/models");
        let read = |file: &str| std::fs::read(dir.join(format!("{file}.glb"))).unwrap();
        let spun = |file: &str, kind: u8| -> Vec<(String, [f32; 3], Spin)> {
            let bytes = read(file);
            let model = Model::read(&bytes).unwrap();
            spinning(&model, kind).into_iter().map(|(name, at, spin)| (name.to_owned(), at, spin)).collect()
        };
        // The wheel is in front of the driver's seat, on the left.
        let car = spun("volvo_240", KIND_VOLVO_240);
        let steering: Vec<_> = car.iter().filter(|(.., spin)| *spin == Spin::Steering).collect();
        assert_eq!(steering.len(), 1, "{car:?}");
        let at = steering[0].1;
        assert!(at[0] < -0.2 && at[1] > 0.2 && at[2] < 0.0, "{at:?}");
        // Two skis on the snowmobile, where its front pivots are, and one on the snowracer; none rolls as a wheel.
        let skis = |file: &str, kind: u8| -> Vec<[f32; 3]> { spun(file, kind).into_iter().filter(|(.., spin)| *spin == Spin::Ski).map(|(_, at, _)| at).collect() };
        let snowmobile = skis("snowmobile", KIND_SNOWMOBILE);
        assert_eq!(snowmobile.len(), 2, "{snowmobile:?}");
        assert!(snowmobile.iter().all(|at| at[0].abs() > 0.4 && at[2] < -1.0), "{snowmobile:?}");
        assert_eq!(skis("snowracer", KIND_SNOWRACER).len(), 1);
    }

    #[test]
    fn a_hurt_cars_paint_dulls_and_a_wrecks_chars_even_one_modelled_in_its_own_colours() {
        let parts = |paints: &'static [u32]| Parts { surfaces: crate::hull::Surfaces::default(), wear: None, headlight: None, solid: ShapeId::default(), panes: None, centre: 0.0, vent: [0.0; 3], turret: None, gun: None, launcher: None, legs: Vec::new(), ramp: Vec::new(), roof: None, giant: None, fold: None, spinners: Vec::new(), far_wheels: None, rear: None, loose: Vec::new(), whole_turret: None, cockpit: None, steering: None, speedo: None, paint: if paints.is_empty() { looks::Paint::Modelled } else { looks::Paint::Coats(paints) }, gloss: Finish::GLOSS };
        let car = parts(&[0xb3161c]);
        assert_eq!(car.worn(1, None, false).paint, car.finish(1).paint);
        let red = |finish: Finish| finish.paint.unwrap()[0];
        let battered = car.worn(1, Some(&[255, 255, 200, 200, 0, 0, 0, 0, 0, 0, 0]), false);
        assert!(red(battered) < red(car.finish(1)) && red(battered) > red(car.worn(1, None, true)), "dulled, not charred");
        assert!(red(car.worn(1, None, true)) < 0.1 && car.worn(1, None, true).gloss == 0.0);
        assert!(parts(&[]).worn(1, None, true).paint.is_some(), "a tank's wreck is charred too");
        assert_eq!(parts(&[]).worn(1, None, false).paint, None);
        assert_eq!((wheel_slot("wheel_RL"), wheel_slot("wheel_FL2"), wheel_slot("wheel_L_3")), (Some(2), None, None));
    }

    #[test]
    fn every_roof_gun_has_a_mount_and_a_gun_in_its_model_on_the_turret_when_it_is_aimed_from_the_turret() {
        use shared::mounts::{Aim, Show};
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../client/public/models");
        let mut roofs = 0;
        for named in MODELS.iter().filter(|named| named.node.is_none()) {
            let Some(mount) = shared::vehicles::vehicle_def(named.kind).mounts.iter().find(|mount| mount.show == Show::Pintle) else { continue };
            let bytes = std::fs::read(dir.join(format!("{}.glb", named.file))).unwrap();
            let model = Model::read(&bytes).unwrap();
            for node in [ROOF_MOUNT, ROOF_GUN] {
                model.part(|path| path.contains(&node), |_| true).unwrap_or_else(|error| panic!("{}: {node}: {error:#}", named.file));
            }
            assert!(model.under(ROOF_GUN, ROOF_MOUNT), "{}", named.file);
            assert_eq!(model.under(ROOF_MOUNT, TURRET), matches!(mount.aim, Aim::Pintle { .. }), "{}", named.file);
            roofs += 1;
        }
        assert_eq!(roofs, 3, "the T-55's, the Strv 122's and the Stridsbåt 90's");
    }

    #[test]
    fn every_tracked_vehicle_has_plain_wheels_for_far_off_apart_from_its_body_and_far_cheaper_than_its_own() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../client/public/models");
        let mut tracked = 0;
        for named in MODELS.iter().filter(|named| named.node.is_none()) {
            let bytes = std::fs::read(dir.join(format!("{}.glb", named.file))).unwrap();
            let model = Model::read(&bytes).unwrap();
            if model.origin(FAR_WHEELS).is_none() {
                continue;
            }
            assert!(spins(FAR_WHEELS).is_none(), "{}", named.file);
            let far = model.part(|path| path.contains(&FAR_WHEELS), |_| true).unwrap();
            let near = model.part(|path| path.iter().any(|name| matches!(spins(name), Some(Spin::Wheel { .. }))), |_| true).unwrap();
            // Half at most: a kind with a baked surface has plain wheels up close too.
            assert!(far.indices.len() * 2 < near.indices.len(), "{}: {} triangles far, {} near", named.file, far.indices.len() / 3, near.indices.len() / 3);
            tracked += 1;
        }
        assert_eq!(tracked, 6, "the Centurion, the Strv 122, the Strv S, the Strf 90, the Pbv 302 and the Bv 206");
    }

    #[test]
    fn a_bv206s_rear_car_is_told_apart_from_its_front_one_and_bends_at_the_physics_joint() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../client/public/models");
        let bytes = std::fs::read(dir.join("bv206.glb")).unwrap();
        let model = Model::read(&bytes).unwrap();
        let joint = model.origin(REAR).expect("the rear car");
        assert!(joint.iter().zip(&BV206_JOINT).all(|(a, b)| (a - b).abs() < 0.01), "{joint:?}");
        let wheels: Vec<_> = spinning(&model, KIND_BV206).into_iter().filter(|(.., spin)| matches!(spin, Spin::Wheel { .. })).collect();
        let (rear, front): (Vec<_>, Vec<_>) = wheels.iter().partition(|(name, ..)| name.starts_with(REAR_PREFIX));
        assert!(!front.is_empty() && rear.len() == front.len(), "{} in front, {} behind", front.len(), rear.len());
        assert!(front.iter().all(|(_, at, _)| at[2] < joint[2]) && rear.iter().all(|(_, at, _)| at[2] > joint[2]));
        assert!(spins(REAR_FAR_WHEELS).is_none() && model.origin(REAR_FAR_WHEELS).is_some());
    }

    #[test]
    fn the_titans_model_has_every_part_that_is_placed_by_itself_at_the_joint_the_game_bends_it_at() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../client/public/models");
        let bytes = std::fs::read(dir.join("titan.glb")).expect("the Titan");
        let model = Model::read(&bytes).unwrap();
        for (node, at) in [
            ("upper_R", TITAN_SHOULDER),
            ("shoulder_R", TITAN_SHOULDER),
            ("thigh_R", TITAN_HIP),
            ("head", TITAN_HEAD_PIVOT),
            // At rest the arm hangs straight down from the shoulder.
            ("fore_L", [-TITAN_SHOULDER[0], TITAN_SHOULDER[1] - TITAN_UPPER_ARM_LENGTH, TITAN_SHOULDER[2]]),
            ("fist_L", [-TITAN_SHOULDER[0], TITAN_SHOULDER[1] - TITAN_UPPER_ARM_LENGTH - TITAN_FOREARM_LENGTH, TITAN_SHOULDER[2]]),
            // The gun's line is beside its fist, and the first and the last missile lie in their tubes.
            ("barrels_R", [TITAN_SHOULDER[0] + TITAN_GUN_OUT, TITAN_SHOULDER[1] - TITAN_UPPER_ARM_LENGTH - TITAN_FOREARM_LENGTH, TITAN_SHOULDER[2]]),
            ("missile_1", TITAN_TUBE_AT[0]),
            ("missile_12", TITAN_TUBE_AT[11]),
        ] {
            let origin = model.origin(node).unwrap_or_else(|| panic!("no {node}"));
            assert!(origin.iter().zip(&at).all(|(a, b)| (a - b).abs() < 1e-3), "{node} at {origin:?}");
        }
        assert_eq!((missile("missile_1"), missile("missile_12"), missile("torso")), (Some(0), Some(TITAN_TUBES as usize - 1), None));
        for name in ["torso", "head", "shoulder_L", "upper_L", "fore_R", "fist_L", "thigh_L", "shin_R", "foot_L", "open_L", "closed_R", "gun_R", "barrels_R"] {
            model.part(|path| path[path.len() - 1] == name, |_| true).unwrap_or_else(|error| panic!("{name}: {error:#}"));
        }
        // What shines by itself is on the parts it is taken from.
        for name in ["torso", "head", "shin_L", "shin_R", "gun_R"] {
            let lit = model.part(|path| path[path.len() - 1] == name, |material| LIT.contains(&material));
            assert!(lit.is_ok_and(|lit| !lit.indices.is_empty()), "nothing shines on {name}");
        }
        // The barrels hang from the right fist, which is no other node's, and turn about their own pivot.
        let barrels = model.part(|path| path == ["fist_R", "barrels_R"], |_| true).expect("the barrels");
        let pivot = model.origin("barrels_R").unwrap();
        let off = barrels.vertices.iter().map(|vertex| (vertex.position[0] - pivot[0]).hypot(vertex.position[2] - pivot[2])).fold(0.0, f32::max);
        assert!(off < 1.7, "round the gun's line: {off}");
    }
}
