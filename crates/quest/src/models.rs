//! Which model each kind of thing in the game is drawn as on the headset, as the browser's
//! `client/src/kinds/` says for it: the file among the game's models and, for the soldier's file,
//! which outfit. A vehicle or a creature is a rigid shape (`vkengine::models`), with a turret and a gun
//! that train where its model has them; nothing else on it moves. Someone on foot is a figure posed by the soldier's rig (`figures`), with what they hold.

use anyhow::{Context, Result};
use shared::consts::*;
use std::collections::HashMap;
use std::path::Path;
use crate::figures::{Figures, WEAPONS, weapon_of};
use crate::hands::Hands;
use vkengine::engine::{Engine, FigureId, Finish, ShapeId};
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
    person(KIND_SOLDIER, "body_soldier_m"),
    person(KIND_ZOMBIE, "body_civilian_casual"),
    person(KIND_CIVILIAN, "body_civilian_man"),
    person(KIND_OFFICER, "body_officer_m"),
    person(KIND_MEDIC, "body_medic_m"),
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
}

impl People {
    /// What is drawn of someone of kind `kind` holding `held` (`ITEM_*`): their outfit, and what is
    /// in their hands if it has a model. `None` for a kind that is not a person.
    pub fn parts(&self, kind: u8, held: u8) -> Option<[Option<FigureId>; 2]> {
        let outfit = *self.outfits.get(&kind)?;
        Some([Some(outfit), weapon_of(held).and_then(|node| self.weapons.get(node)).copied()])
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

/// What a kind is drawn as.
#[derive(Clone, Copy)]
pub struct Parts {
    /// All of it that does not move on it, without its window panes.
    pub solid: ShapeId,
    /// Its window panes, if it has any.
    pub panes: Option<ShapeId>,
    /// How far over its origin the entity's place is, metres.
    pub centre: f32,
    /// Its turret without the gun, which turns about +y, and its gun, which nods about +x.
    pub turret: Option<Moved>,
    pub gun: Option<Moved>,
    /// The limbs of a Titan, which `solid` is then the torso of alone.
    pub giant: Option<Giant>,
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
                let moves = |path: &[&str]| path.contains(&TURRET) || path.contains(&GUN);
                let solid = engine.add_shape(&model.part(|path| !moves(path), |material| material != GLASS)?)?;
                // The panes are a shape of their own, so that whoever sits inside can be left to
                // see out: they are drawn as solid as the rest.
                let panes = match model.shape_of(|_| true, |material| material == GLASS) {
                    Ok(panes) => Some(engine.add_shape(&panes)?),
                    Err(_) => None,
                };
                let mut moved = |node: &str, keep: &dyn Fn(&[&str]) -> bool| -> Result<Option<Moved>> {
                    let Some(pivot) = model.origin(node) else { return Ok(None) };
                    Ok(Some(Moved { shape: engine.add_shape(&model.part(keep, |material| material != GLASS)?)?, pivot }))
                };
                let turret = moved(TURRET, &|path| path.contains(&TURRET) && !path.contains(&GUN))?;
                let gun = moved(GUN, &|path| path.contains(&GUN))?;
                if named.kind != KIND_TITAN {
                    return Ok(Parts { solid, panes, centre: named.centre, turret, gun, giant: None, paints: named.paints, gloss: named.gloss });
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
                Ok(Parts { solid: torso, panes: None, centre: named.centre, turret: None, gun: None, giant: Some(giant), paints: named.paints, gloss: named.gloss })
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
        let read = shapes.len() + people.as_ref().map_or(0, |people| people.outfits.len());
        log::info!("{read} of {} models read", MODELS.len());
        Self { shapes, people }
    }

    /// The soldier's file: its rig, the outfit of each kind that is a person, and every weapon.
    fn people(engine: &mut Engine, dir: &Path) -> Result<People> {
        let path = dir.join("player.glb");
        let bytes = std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
        let model = Model::read(&bytes)?;
        let figures = Figures::new(model.rig()?);
        let mut outfits = HashMap::new();
        for named in MODELS {
            if let Some(node) = named.node {
                outfits.insert(named.kind, engine.add_figure(&model.figure(|name| name == node).with_context(|| format!("outfit {node}"))?)?);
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
        Ok(People { figures, hands, outfits, weapons })
    }

    /// What kind `kind` is drawn as, if it has a model.
    pub fn of(&self, kind: u8) -> Option<Parts> {
        self.shapes.get(&kind).copied()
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
