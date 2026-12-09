//! Which model each kind of thing in the game is drawn as on the headset, as the browser's
//! `client/src/kinds/` says for it: the file among the game's models and, for the soldier's file,
//! which outfit. A vehicle or a creature is a rigid shape (`vkengine::models`), with a turret and a gun
//! that train where its model has them; nothing else on it moves. Someone on foot is a figure posed by the soldier's rig (`figures`), with what they hold.

use anyhow::{Context, Result};
use shared::consts::*;
use std::collections::HashMap;
use std::path::Path;
use crate::ape::Apes;
use crate::figures::{Figures, WEAPONS, weapon_of};
use crate::gibs::{self, Piece};
use crate::hands::Hands;
use vkengine::engine::{Engine, FigureId, Finish, MeshData, ShapeId};
use vkengine::models::{GLASS, Model};
use client_core::titan::Part;

/// A kind's model: its file without `.glb`, and the one node of it to draw, or all of them.
struct Named {
    kind: u8,
    file: &'static str,
    node: Option<&'static str>,
    /// How far over its shape's origin the entity's replicated place is, metres: a soldier's place
    /// is their capsule's centre and their model's origin is at their feet.
    centre: f32,
    /// The colours its paint comes in, sRGB: which one a vehicle wears goes by its id, as in the
    /// browser (`client/src/render/car.ts` and the others). None for a thing drawn as modelled.
    paints: &'static [u32],
    /// How glossy its paint is (`Finish::GLOSS`), 0 for a thing with none.
    gloss: f32,
}

const fn person(kind: u8, node: &'static str) -> Named {
    Named { kind, file: "player", node: Some(node), centre: STAND_CENTRE, paints: &[], gloss: 0.0 }
}

const fn thing(kind: u8, file: &'static str) -> Named {
    Named { kind, file, node: None, centre: 0.0, paints: &[], gloss: 0.0 }
}

/// A vehicle with glossy paint in one of `paints`, or as modelled where there are none.
const fn painted(kind: u8, file: &'static str, paints: &'static [u32]) -> Named {
    Named { kind, file, node: None, centre: 0.0, paints, gloss: Finish::GLOSS }
}

/// An armoured vehicle, its paint matt.
const fn armoured(kind: u8, file: &'static str, paints: &'static [u32]) -> Named {
    Named { kind, file, node: None, centre: 0.0, paints, gloss: Finish::MATT }
}

/// The paints of a car whose kind names none (`BODY_COLORS`).
const BODY_COLOURS: &[u32] = &[0xff9f1c, 0x2ec4b6, 0xe71d36, 0x5aa9e6, 0xb5e48c, 0xf15bb5, 0xffd23f, 0x9d4edd];

/// Every kind that has a model file. The rest (drones, the mortar, the ship, a parcel) are built in
/// code in the browser and are not drawn here yet.
const MODELS: &[Named] = &[
    person(KIND_SOLDIER, "body_soldier"),
    person(KIND_ZOMBIE, "body_civilian_beanie"),
    person(KIND_CIVILIAN, "body_civilian_tee"),
    person(KIND_OFFICER, "body_officer"),
    person(KIND_MEDIC, "body_medic"),
    thing(KIND_ROOSTER, "rooster"),
    thing(KIND_HEN, "hen"),
    thing(KIND_TUPP, "tupp"),
    thing(KIND_DEER, "deer"),
    thing(KIND_STAG, "stag"),
    painted(KIND_JEEP, "jeep", &[0xc79a5b, 0x9b2a22, 0x2d4a78, 0x5a3b26, 0xe8e2d2]),
    armoured(KIND_TANK, "tank", &[]),
    painted(KIND_HELI, "heli", &[0x6b7a4f, 0x8a8456, 0x5d6b52, 0x7a7048]),
    painted(KIND_SPORTS, "sports", &[0xf0c419, 0xb3161c, 0xf0eee8, 0x151517, 0xa4a8ab]),
    painted(KIND_PLANE, "plane", &[0x8f1a14, 0xc99a1e, 0x2f4d7a, 0x3c5a2e]),
    armoured(KIND_WALKER, "walker", &[]),
    armoured(KIND_STRV, "strvs", &[]),
    painted(KIND_ROADSTER, "roadster", &[0xb9bdc1]),
    painted(KIND_SNOWMOBILE, "snowmobile", BODY_COLOURS),
    painted(KIND_GOLF_CART, "golf_cart", BODY_COLOURS),
    painted(KIND_TECHNICAL, "technical", BODY_COLOURS),
    painted(KIND_SEAPLANE, "seaplane", &[]),
    armoured(KIND_STRF, "strf", &[]),
    painted(KIND_SNOWRACER, "snowracer", BODY_COLOURS),
    armoured(KIND_TITAN, "titan", &[0xd99a1c, 0xb8402a, 0xd8d4c8, 0x8a9aa8]),
    painted(KIND_BUS, "bus", BODY_COLOURS),
    armoured(KIND_PBV, "pbv", &[]),
    armoured(KIND_AMV, "amv", &[0x5b6440]),
    armoured(KIND_CB90, "cb90", &[]),
    painted(KIND_AIR_AMBULANCE, "air_ambulance", &[]),
    painted(KIND_EPA, "epa", &[0xe9e6dc]),
    painted(KIND_SAAB_900, "saab_900", &[0x8c1c22, 0xb9bcbf, 0x1f2a36, 0x2f4a3a, 0xd9cfae]),
    painted(KIND_SAAB_9000, "saab_9000", &[0x1b2433, 0x9a9ea3, 0x5e1a1f, 0x3c4a3e, 0x111214]),
    painted(KIND_VOLVO_240, "volvo_240", &[0x1e3252, 0xd8ccab, 0x7a1d1d, 0xe8e4d8, 0x4d5a3a, 0x8b8f92]),
    painted(KIND_VOLVO_740, "volvo_740", &[0x2b2d30, 0x2a3b5c, 0xa8abad, 0x6b1e23, 0xe2ddd0]),
    painted(KIND_GTI, "gti", &[0xb2141b, 0x0f0f10, 0xe9e7e1, 0x24365e, 0x7d8285]),
    painted(KIND_TRANSPORTER, "transporter", &[0xd9cfae, 0x8a2a1d, 0x2f4f7a, 0xe8e4d8, 0x5d6b3a]),
    painted(KIND_KADETT, "kadett", &[0xf2f0ea, 0xf0c419, 0x2c4f8c, 0xaa1f24, 0x8d9295]),
    painted(KIND_OMEGA, "omega", &[0x3a3f45, 0x1d2c4a, 0xa6a9ab, 0x4e1a22, 0xece9e1]),
    painted(KIND_SIERRA, "sierra", &[0x2b4f86, 0x9fa3a6, 0x7c1c20, 0xe6e2d6, 0x1a1b1d]),
    painted(KIND_ESCORT, "escort", &[0xc9b98d, 0x6f8e9e, 0xa7201f, 0xeeebe3, 0x3f5b3a]),
    painted(KIND_POLICE_CAR, "police_car", &[0xf1f0ea]),
    painted(KIND_AMBULANCE, "ambulance", &[0xf2c81e]),
    painted(KIND_POLICE_VAN, "police_van", &[0xf1f0ea]),
    armoured(KIND_STRV122, "strv122", &[]),
    painted(KIND_SCANNER, "scanner", &[0x0e0f12]),
    painted(KIND_POLICE_HELI, "police_heli", &[]),
    painted(KIND_ION, "ion", &[]),
];

/// Everyone on foot: the rig that poses them, each kind's outfit and each weapon, in the engine.
pub struct People {
    pub figures: Figures,
    /// The player's own arms, if the rig has them.
    pub hands: Option<Hands>,
    outfits: HashMap<u8, FigureId>,
    weapons: HashMap<&'static str, FigureId>,
    /// Each kind's outfit cut into the pieces it comes apart into (`gibs::PIECES`).
    pieces: HashMap<u8, Vec<Option<Piece>>>,
    /// Which of those pieces each joint of the rig carries.
    pub joint_pieces: Vec<usize>,
    /// Where each limb's stump is, for its blood once the limb is gone.
    pub stumps: Vec<gibs::Stump>,
    /// The bones a round can strike, for where a hit bleeds from.
    pub bones: Vec<gibs::Bone>,
    /// The parts an ape's hand pulls at, a limb or the head, drawn out to it.
    pub pulls: Vec<crate::grip::Pull>,
    /// The muzzle of the gun drawn in the hands of someone holding each `ITEM_*` that has one: the
    /// joint that carries it and where it was as the model was bound, metres.
    pub muzzles: HashMap<u8, (usize, [f32; 3])>,
    /// How a ragdoll carries the rig, if it has every joint one needs.
    pub carriage: Option<crate::ragdoll::Carriage>,
}

impl People {
    /// What is drawn of someone of kind `kind` holding `held` (`ITEM_*`): their outfit, and what is
    /// in their hands if it has a model. `None` for a kind that is not a person.
    pub fn parts(&self, kind: u8, held: u8) -> Option<[Option<FigureId>; 2]> {
        let outfit = *self.outfits.get(&kind)?;
        Some([Some(outfit), weapon_of(held).and_then(|node| self.weapons.get(node)).copied()])
    }

    /// The pieces someone of kind `kind` comes apart into, by `gibs::PIECES`.
    pub fn pieces(&self, kind: u8) -> &[Option<Piece>] {
        self.pieces.get(&kind).map_or(&[], Vec::as_slice)
    }
}

/// The node of a model that turns on its hull with the `turret` component's yaw, and the node,
/// under it where there is one, that nods with its pitch.
const TURRET: &str = "turret";
const GUN: &str = "gun";

/// A part of a model that moves on it: its shape, in the model's own frame, and the point of the
/// model it turns about, metres.
#[derive(Clone, Copy)]
pub struct Moved {
    pub shape: ShapeId,
    pub pivot: [f32; 3],
}

/// How a part spins on its vehicle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spin {
    /// A wheel, rolling about the vehicle's x as the ground goes under it: on the left (-1) or the
    /// right (1), how far out from the middle it is, metres, and the share of the steering lock it
    /// turns by about +y (none for one that does not steer).
    Wheel { side: f32, out: f32, steer: f32 },
    /// A rotor or a propeller, turning about `axis` (0 x, 1 y, 2 z) at `share` of the rotor's speed.
    Rotor { axis: usize, share: f32 },
}

/// A part that spins on its vehicle: its shape, about the point it turns about, and where that point
/// is on the model, metres. Wheels alike share a shape.
#[derive(Clone, Debug)]
pub struct Spinner {
    pub shape: ShapeId,
    pub at: [f32; 3],
    pub spin: Spin,
    /// Which of a car's four wheels it is, front left, front right, rear left, rear right: the
    /// slot after `DAMAGE_WHEELS` that says it has come off.
    pub slot: Option<usize>,
    /// How far it reaches about its point, for a wheel that comes off and rolls away.
    pub reach: std::sync::Arc<vkengine::debris::Reach>,
}

/// Which of a car's four wheels the node named `name` is (`Spinner::slot`).
fn wheel_slot(name: &str) -> Option<usize> {
    ["wheel_FL", "wheel_FR", "wheel_RL", "wheel_RR"].iter().position(|wheel| *wheel == name)
}

/// Names of the parts that spin: a car's wheels (`wheel_FL`, an eight-wheeler's `wheel_FL2`), a
/// tracked vehicle's road wheels (`wheel_L_3`), a helicopter's rotors and a plane's propeller.
fn spins(name: &str) -> Option<Spin> {
    match name {
        "rotor" => return Some(Spin::Rotor { axis: 1, share: 1.0 }),
        "tail_rotor" => return Some(Spin::Rotor { axis: 0, share: TAIL_ROTOR }),
        "prop" => return Some(Spin::Rotor { axis: 2, share: 1.0 }),
        _ => {}
    }
    let wheel = name.strip_prefix("wheel_")?;
    let side = match wheel.as_bytes() {
        [b'L', b'_', ..] | [_, b'L'] | [_, b'L', b'2'] => -1.0,
        [b'R', b'_', ..] | [_, b'R'] | [_, b'R', b'2'] => 1.0,
        _ => return None,
    };
    Some(Spin::Wheel { side, out: 0.0, steer: 0.0 })
}

/// How fast a tail rotor turns against the main rotor (`ROTORS.tail` in the browser's `heli.ts`).
const TAIL_ROTOR: f32 = 1.6;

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
    /// The limbs of a Titan, which `solid` is then the torso of alone.
    pub giant: Option<Giant>,
    /// Its wheels, rotors and propeller.
    pub spinners: Vec<Spinner>,
    /// What of it a round leaves a mark on: its hull, turret and gun.
    pub surfaces: crate::hull::Surfaces,
    /// For a car, what of it is drawn apart to show its wear: its lamps, panes, bumpers and doors.
    pub wear: Option<crate::wear::Kit>,
    /// The colours its paint comes in, sRGB, and how glossy it is.
    paints: &'static [u32],
    gloss: f32,
}

impl Parts {
    /// How the one of this kind with id `id` takes the light: which of the kind's paints it wears
    /// goes by its id, so everyone sees the same car in the same colour.
    pub fn finish(&self, id: u32) -> Finish {
        Finish::painted((!self.paints.is_empty()).then(|| self.paints[id as usize % self.paints.len()]), self.gloss)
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
                Spin::Wheel { side, .. } => Spin::Wheel { side, out: at[0].abs(), steer: share(at[2]) },
                rotor => rotor,
            };
            Some((name, at, spin))
        })
        .collect()
}

/// The parts of `model` that spin, each a shape about its own point, wheels and rotors alike sharing
/// one.
fn spinners(engine: &mut Engine, model: &Model, kind: u8) -> Result<Vec<Spinner>> {
    let mut made: Vec<(MeshData, ShapeId, std::sync::Arc<vkengine::debris::Reach>)> = Vec::new();
    let mut out = Vec::new();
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
        out.push(Spinner { shape, at, spin, slot: wheel_slot(name), reach });
    }
    Ok(out)
}

/// The parts of a Titan's model that are placed by themselves (`client_core::titan::posed`), each
/// with the point of the model its node is at. The left of a pair is first.
#[derive(Clone, Copy)]
pub struct Giant {
    pub head: Moved,
    pub upper: [Moved; 2],
    pub fore: [Moved; 2],
    /// Each fist without its fingers, the right with the gun it holds, and its fingers open and
    /// closed, which go where the fist does.
    pub fist: [Moved; 2],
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
            Part::Upper(side) => self.upper[side],
            Part::Fore(side) => self.fore[side],
            Part::Fist(side) => self.fist[side],
            Part::Thigh(side) => self.thigh[side],
            Part::Shin(side) => self.shin[side],
            Part::Foot(side) => self.foot[side],
        })
    }
}

/// The shapes of the kinds, in the engine.
#[derive(Default)]
pub struct Models {
    shapes: HashMap<u8, Parts>,
    /// `None` if the soldier's file could not be read.
    pub people: Option<People>,
    /// `None` if the ape's file could not be read.
    pub apes: Option<Apes>,
}

impl Models {
    /// Reads every kind's model from `dir` into `engine`. One that is missing or cannot be read is
    /// said in the log and left undrawn.
    pub fn load(engine: &mut Engine, dir: &Path) -> Self {
        let mut shapes = HashMap::new();
        for named in MODELS.iter().filter(|named| named.node.is_none()) {
            let mut read = || -> Result<Parts> {
                let path = dir.join(format!("{}.glb", named.file));
                let bytes = std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
                let model = Model::read(&bytes)?;
                let moves = |path: &[&str]| path.contains(&TURRET) || path.contains(&GUN) || path.iter().any(|name| spins(name).is_some());
                // A car's lamps, bumpers and doors are drawn apart from its body, to show its wear.
                let (body, panes, wear) = if shared::vehicles::vehicle_def(named.kind).car_wheels {
                    let apart = crate::wear::apart(engine, &model, named.kind, named.centre, &|path| !moves(path))?;
                    (apart.body, apart.panes, Some(apart.kit))
                } else {
                    (model.part(|path| !moves(path), |material| material != GLASS)?, model.shape_of(|_| true, |material| material == GLASS).ok(), None)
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
                let turret = moved(TURRET, &|path| path.contains(&TURRET) && !path.contains(&GUN) && !path.iter().any(|name| spins(name).is_some()))?;
                let gun = moved(GUN, &|path| path.contains(&GUN))?;
                let turret = turret.map(|(part, surface)| {
                    surfaces.parts[crate::hull::TURRET] = Some(surface);
                    part
                });
                let gun = gun.map(|(part, surface)| {
                    surfaces.parts[crate::hull::GUN] = Some(surface);
                    part
                });
                let spinners = spinners(engine, &model, named.kind)?;
                if named.kind != KIND_TITAN {
                    return Ok(Parts { solid, panes, centre: named.centre, vent, turret, gun, giant: None, spinners, surfaces, wear, paints: named.paints, gloss: named.gloss });
                }
                // A Titan's nodes are named in `tools/vehicles/build_titan.py`: its torso, its head
                // and each bone of its limbs, with the fingers and the gun under the fists.
                let mut node = |name: &str, with: &[&str]| -> Result<Moved> {
                    let pivot = model.origin(name).with_context(|| format!("no node {name}"))?;
                    let keep = |path: &[&str]| path[0] == name && (path.len() == 1 || with.contains(&path[path.len() - 1]));
                    Ok(Moved { shape: engine.add_shape(&model.part(keep, |_| true)?)?, pivot })
                };
                let mut pair = |name: &str, with: &[&str]| -> Result<[Moved; 2]> { Ok([node(&format!("{name}_L"), with)?, node(&format!("{name}_R"), with)?]) };
                let giant = Giant {
                    upper: pair("upper", &[])?,
                    fore: pair("fore", &[])?,
                    fist: pair("fist", &["gun_R", "barrels_R"])?,
                    thigh: pair("thigh", &[])?,
                    shin: pair("shin", &[])?,
                    foot: pair("foot", &[])?,
                    head: node("head", &[])?,
                    open: [node("fist_L", &["open_L"])?, node("fist_R", &["open_R"])?],
                    closed: [node("fist_L", &["closed_L"])?, node("fist_R", &["closed_R"])?],
                };
                let torso = engine.add_shape(&model.part(|path| path == ["torso"], |_| true)?)?;
                Ok(Parts { solid: torso, panes: None, centre: named.centre, vent: [0.0; 3], turret: None, gun: None, giant: Some(giant), spinners: Vec::new(), surfaces: crate::hull::Surfaces::default(), wear: None, paints: named.paints, gloss: named.gloss })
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
        let read = shapes.len() + people.as_ref().map_or(0, |people| people.outfits.len());
        log::info!("{read} of {} models read", MODELS.len());
        Self { shapes, people, apes }
    }

    /// The soldier's file: its rig, the outfit of each kind that is a person, and every weapon.
    fn people(engine: &mut Engine, dir: &Path) -> Result<People> {
        let path = dir.join("player.glb");
        let bytes = std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
        let model = Model::read(&bytes)?;
        let figures = Figures::new(model.rig()?);
        let mut outfits = HashMap::new();
        let mut pieces = HashMap::new();
        for named in MODELS {
            if let Some(node) = named.node {
                let figure = model.figure(|name| name == node).with_context(|| format!("outfit {node}"))?;
                outfits.insert(named.kind, engine.add_figure(&figure)?);
                let mut cut = Vec::new();
                for piece in gibs::cut(&figure, &figures.rig) {
                    cut.push(match piece {
                        Some((mesh, joint, centre)) => Some(Piece { shape: engine.add_shape(&mesh)?, joint, centre }),
                        None => None,
                    });
                }
                pieces.insert(named.kind, cut);
            }
        }
        let mut weapons = HashMap::new();
        for node in WEAPONS {
            weapons.insert(node, engine.add_figure(&model.figure(|name| name == node).with_context(|| format!("weapon {node}"))?)?);
        }
        let hands = Hands::new(&figures.rig);
        if hands.is_none() {
            log::warn!("the soldier's rig has no arms to draw the player's own by");
        }
        let joint_pieces = gibs::joint_pieces(&figures.rig);
        let stumps = gibs::stumps(&figures.rig);
        let bones = gibs::bones(&figures.rig);
        let pulls = crate::grip::pulls(&figures.rig);
        let muzzles = (0..=u8::MAX)
            .filter_map(|item| {
                let node = crate::figures::weapon_of(item)?;
                let joint = figures.rig.joint(&format!("muzzle_{}", &node["weapon_".len()..]))?;
                Some((item, (joint, gibs::bound_at(&figures.rig.joints[joint].inverse_bind))))
            })
            .collect();
        let carriage = crate::ragdoll::Carriage::of(&figures.rig);
        if carriage.is_none() {
            log::warn!("the soldier's rig lacks a joint a ragdoll needs: the dead lie in the crawl pose");
        }
        Ok(People { figures, hands, outfits, weapons, pieces, joint_pieces, stumps, bones, pulls, muzzles, carriage })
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
    fn every_model_named_is_a_file_of_the_game_with_the_node_named_and_no_kind_is_named_twice() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../client/public/models");
        let mut kinds = std::collections::HashSet::new();
        for named in MODELS {
            assert!(kinds.insert(named.kind), "kind {} twice", named.kind);
            let bytes = std::fs::read(dir.join(format!("{}.glb", named.file))).unwrap_or_else(|error| panic!("{}: {error}", named.file));
            vkengine::models::load(&bytes, |name| named.node.is_none_or(|node| node == name)).unwrap_or_else(|error| panic!("{}: {error:#}", named.file));
        }
        // Every weapon held is a skinned node of the soldier's file.
        let bytes = std::fs::read(dir.join("player.glb")).expect("the soldier");
        let model = Model::read(&bytes).unwrap();
        for node in WEAPONS {
            model.figure(|name| name == node).unwrap_or_else(|error| panic!("{node}: {error:#}"));
        }
    }

    #[test]
    fn two_cars_of_a_kind_wear_the_paints_their_ids_pick_and_a_tank_stays_as_modelled() {
        let named = |kind: u8| MODELS.iter().find(|named| named.kind == kind).unwrap();
        let finish = |kind: u8, id: u32| Finish::painted((!named(kind).paints.is_empty()).then(|| named(kind).paints[id as usize % named(kind).paints.len()]), named(kind).gloss);
        assert_ne!(finish(KIND_VOLVO_240, 7).paint, finish(KIND_VOLVO_240, 8).paint);
        assert_eq!(finish(KIND_VOLVO_240, 1).paint, finish(KIND_VOLVO_240, 7).paint);
        assert_eq!((finish(KIND_TANK, 3).paint, finish(KIND_TANK, 3).gloss), (None, Finish::MATT));
        // Every kind with paints has a model whose paint they go on.
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../client/public/models");
        for named in MODELS.iter().filter(|named| !named.paints.is_empty()) {
            let bytes = std::fs::read(dir.join(format!("{}.glb", named.file))).unwrap();
            let model = Model::read(&bytes).unwrap();
            assert!(model.shape(|_| true).unwrap().vertices.iter().any(|v| v.normal[3] == 127), "{}", named.file);
        }
    }

    #[test]
    fn wheels_roll_on_their_sides_the_front_ones_steer_and_rotors_and_propellers_spin() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../client/public/models");
        let read = |file: &str| std::fs::read(dir.join(format!("{file}.glb"))).unwrap();
        let wheels = |spun: &[(&str, [f32; 3], Spin)]| -> Vec<(String, f32, f32)> {
            spun.iter().filter_map(|&(name, _, spin)| match spin {
                Spin::Wheel { side, steer, .. } => Some((name.to_owned(), side, steer)),
                Spin::Rotor { .. } => None,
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
        // A helicopter's rotor about y and its tail rotor about x, faster; a plane's propeller about z.
        let bytes = read("heli");
        let model = Model::read(&bytes).unwrap();
        let rotors: Vec<Spin> = spinning(&model, KIND_HELI).into_iter().map(|(.., spin)| spin).collect();
        assert!(rotors.contains(&Spin::Rotor { axis: 1, share: 1.0 }) && rotors.contains(&Spin::Rotor { axis: 0, share: TAIL_ROTOR }), "{rotors:?}");
        let bytes = read("plane");
        let model = Model::read(&bytes).unwrap();
        assert_eq!(spinning(&model, KIND_PLANE).into_iter().map(|(.., spin)| spin).collect::<Vec<_>>(), [Spin::Rotor { axis: 2, share: 1.0 }]);
    }

    #[test]
    fn a_hurt_cars_paint_dulls_and_a_wrecks_chars_even_one_modelled_in_its_own_colours() {
        let parts = |paints: &'static [u32]| Parts { surfaces: crate::hull::Surfaces::default(), wear: None, solid: ShapeId::default(), panes: None, centre: 0.0, vent: [0.0; 3], turret: None, gun: None, giant: None, spinners: Vec::new(), paints, gloss: Finish::GLOSS };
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
    fn the_titans_model_has_every_part_that_is_placed_by_itself_at_the_joint_the_game_bends_it_at() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../client/public/models");
        let bytes = std::fs::read(dir.join("titan.glb")).expect("the Titan");
        let model = Model::read(&bytes).unwrap();
        for (node, at) in [
            ("upper_R", TITAN_SHOULDER),
            ("thigh_R", [TITAN_FOOT_HALF, -TITAN_HALF_EXTENTS[1], 0.0]),
            ("head", TITAN_HEAD_PIVOT),
            // At rest the arm hangs straight down from the shoulder.
            ("fore_L", [-TITAN_SHOULDER[0], TITAN_SHOULDER[1] - TITAN_UPPER_ARM_LENGTH, 0.0]),
            ("fist_L", [-TITAN_SHOULDER[0], TITAN_SHOULDER[1] - TITAN_UPPER_ARM_LENGTH - TITAN_FOREARM_LENGTH, 0.0]),
        ] {
            let origin = model.origin(node).unwrap_or_else(|| panic!("no {node}"));
            assert!(origin.iter().zip(&at).all(|(a, b)| (a - b).abs() < 1e-3), "{node} at {origin:?}");
        }
        for name in ["torso", "head", "upper_L", "fore_R", "fist_L", "thigh_L", "shin_R", "foot_L", "open_L", "closed_R", "gun_R", "barrels_R"] {
            model.part(|path| path[path.len() - 1] == name, |_| true).unwrap_or_else(|error| panic!("{name}: {error:#}"));
        }
    }
}
