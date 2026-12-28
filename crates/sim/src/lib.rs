//! Static world collision, the soldier character controller and the dynamic vehicle bodies.
//!
//! The server links this natively and builds the whole world at once (`Physics::new`). The client
//! runs the same code built to WASM (`crates/sim-wasm`) and builds the tiles around the player
//! (`Physics::streamed`, `stream.rs`), so its prediction hits the same walls and drives the same
//! vehicles. Native and WASM floats are not promised bit-exact; the tiny differences are absorbed by
//! reconciliation rather than assumed away.

use anyhow::{Context, Result};
use rapier3d::control::{CharacterAutostep, CharacterLength, KinematicCharacterController};
use rapier3d::parry::utils::Array2;
use rapier3d::prelude::*;
use shared::carve::{Shell, Tri};
use shared::ghost::ghost_velocity;
use shared::consts::*;
use shared::movement::{begin_slide, decay_knock, desired_translation, settle_vertical, slope_scale, spend_stamina, steer_chute, stones_scale, toggle_chute, wish_velocity};
use shared::protocol::{InputFrame, LIMB_LEGS};
use shared::quant::from_cm;
use shared::ski::{SkiGround, SkiMap, bad_landing, over_crest, ski_flight, ski_step};
use shared::swim::{swim_velocity, swims};
use shared::terrain::Ground;
use shared::world::{ObjId, SkiTrail, WorldFile};
use std::collections::HashMap;

mod ape;
pub mod cells;
pub mod chains;
mod edge;
pub mod fences;
pub mod waters;
mod ragdoll;
mod stream;
mod sweep;
mod vehicle;
pub use stream::Ram;

/// The hash of the rules of the game as this build has them (`build.rs`): the source of `shared` and
/// of this crate, and the physics libraries' versions. The server names it in `welcome`.
pub const RULES: u32 = include!(concat!(env!("OUT_DIR"), "/rules.rs"));
/// A collider of the static world, as `tree_collider` and `fences::piece_collider` build them.
pub use rapier3d::prelude::Collider;
pub use ragdoll::{PARTS as RAGDOLL_PARTS, POSE_FLOATS as RAGDOLL_POSE_FLOATS, Ragdolls, SEGMENT_FLOATS as RAGDOLL_SEGMENT_FLOATS};
pub use vehicle::{Breach, CarCondition, CarControls, CarImpact, CarMotion, CarPose, Contact, GiantPart, Hand, LIMB_GROUP, Limb, LimbsPose, Strike, breach, breach_velocity, half_extents, hull_mass};

/// A destructible piece of the static world: a building, a tree, a piece of a fence or wall
/// (`shared::world::line_pieces`) or a tombstone, by tile and index.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Obj {
    Building(ObjId),
    Tree(ObjId),
    Line(ObjId),
    Grave(ObjId),
}

/// Authoritative state of one soldier. Positions are the capsule centre, in metres.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Character {
    pub position: [f32; 3],
    pub yaw: f32,
    pub vy: f32,
    pub grounded: bool,
    /// Leftover knockback velocity `[x, z]`, m/s. Added to walking and decaying every tick.
    pub knock: [f32; 2],
    /// Id of the vehicle this character stands on, or 0. Riders are carried along with it.
    pub ride: u32,
    /// Lying down. The capsule is then the prone ball, with the feet where they were standing.
    pub prone: bool,
    /// Hanging under an open parachute. `knock` is then the glide.
    pub chute: bool,
    /// Stamina used up, 0 (rested) to `STAMINA_FULL`, in whole points (`spend_stamina`).
    pub spent: u16,
    /// Ran out of stamina and has not got enough back: running is walking, jumps are low.
    pub winded: bool,
    /// The limbs it has lost (`LIMB_*`): one leg hops, none crawls. The server sets it; it does not change here.
    pub lost: u8,
    /// Knocked down by a blast: ticks left until they are on their feet, counted only on the ground, so
    /// the flight is extra. They lie (`lying`) until the last `GETUP_TICKS`, which are the getting up.
    /// Nothing the player asks for happens meanwhile; they are thrown, slide to a stop and get up there.
    pub down: u8,
    /// On skis: `knock` is the skier's whole speed, and walking is off. The server sets it.
    pub skis: bool,
    /// Ticks the skis have been too far across the way they are going (`shared::ski::ski_step`).
    pub ski_strain: u8,
    /// Swimming in deep water (`shared::swim::swims`): no gravity, no gun, and `vy` is the stroke's.
    pub swimming: bool,
    /// A ghost (SOLDIER.md#ghosts): it flies where it looks through everything, `knock` and `vy` its velocity,
    /// kept between `GHOST_FLOOR` and `GHOST_CEILING` over the ground. The server sets it.
    pub ghost: bool,
    /// An ape (APE.md), with what its hands were doing as its last tick ended: it moves by its hands
    /// alone, `knock` and `vy` its velocity, and its capsule is the ape's (`APE_CENTRE` over its
    /// feet). The server makes one of a soldier (`Physics::become_ape`).
    pub ape: Option<Ape>,
}

impl Character {
    /// Knocked down and not yet getting up: thrown, or lying where they landed.
    pub fn lying(&self) -> bool {
        self.down > GETUP_TICKS
    }

    /// One tick on the ground of a knockdown (`down`). The last `KNOCKDOWN_SETTLE_TICKS` lying count only
    /// once they have slid to rest (`KNOCKDOWN_REST_SPEED`), and getting up they stay on the spot.
    fn recover(&mut self) {
        let sliding = self.knock[0].hypot(self.knock[1]) > KNOCKDOWN_REST_SPEED;
        if sliding && self.lying() && self.down <= GETUP_TICKS + KNOCKDOWN_SETTLE_TICKS {
            return;
        }
        if self.down == GETUP_TICKS + 1 {
            self.knock = [0.0, 0.0];
        }
        self.down = self.down.saturating_sub(1);
    }
}

/// What an ape's hands were doing as its last tick ended.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ape {
    /// Where its left and right hands are, metres from the middle of its capsule along the world's axes.
    pub reach: [[f32; 3]; 2],
    /// `REACH_*`: the hands that are on something.
    pub touching: u8,
}

pub struct Physics {
    bodies: RigidBodySet,
    colliders: ColliderSet,
    broad_phase: DefaultBroadPhase,
    narrow_phase: NarrowPhase,
    pipeline: PhysicsPipeline,
    islands: IslandManager,
    impulse_joints: ImpulseJointSet,
    multibody_joints: MultibodyJointSet,
    soft_bodies: SoftBodySet,
    ccd: CCDSolver,
    parameters: IntegrationParameters,
    /// Vehicles by id.
    cars: std::collections::BTreeMap<u32, vehicle::Car>,
    controller: KinematicCharacterController,
    /// The same controller with snap-to-ground on, for the horizontal pass of a character that was
    /// standing: it keeps them on a slope they walk down instead of stepping off it.
    snapping: KinematicCharacterController,
    /// On skis: snaps less far, so that crests throw a skier in the air at speed.
    ski_snapping: KinematicCharacterController,
    /// Swimming: climbs higher steps and steeper banks (`SWIM_CLIMB`), so a swimmer can get out.
    swimmer: KinematicCharacterController,
    /// Standing in water: the swimmer's climb with snap-to-ground, to clamber the rest of the way out.
    wading: KinematicCharacterController,
    /// Where the groomed ski tracks are.
    ski: SkiMap,
    /// The fuel stations' wash lanes (`shared::station::Bay`): a car in one is driven through by the wash.
    washes: Vec<shared::station::Bay>,
    character_shape: Collider,
    /// The shape of a character lying down. Same controller; only the collider differs.
    prone_shape: Collider,
    /// The shape of an ape's body (`Character::ape`).
    ape_shape: Collider,
    /// Which building or tree each destructible static collider is.
    objects: HashMap<ColliderHandle, Obj>,
    handles: HashMap<Obj, ColliderHandle>,
    /// Objects destroyed since the last step. Their colliders go at the start of the next
    /// `step_cars`, which is also what makes the broad-phase forget them.
    removals: Vec<Obj>,
    /// Buildings to be given a new shape (`solid_of`), or taken out when nothing is left of them,
    /// at the start of the next step.
    replacements: Vec<(Obj, Option<SharedShape>)>,
    /// Trees and pieces of fences and walls grown back or mended (`restore`): given these colliders,
    /// in place of any they have, at the start of the next step.
    restorations: Vec<(Obj, Collider)>,
    /// The collider of each chunk of placed cubes (`shared::construct`), by chunk, and the other way
    /// round. They are not destructible objects: what a blast does to them is the construct's business.
    constructs: HashMap<[i32; 3], ColliderHandle>,
    construct_chunks: HashMap<ColliderHandle, [i32; 3]>,
    /// Chunks of placed cubes to be given a new shape (`set_construct`), or taken out when empty, at the
    /// start of the next step.
    construct_shapes: Vec<([i32; 3], Option<SharedShape>)>,
    /// The server's terrain heightfields by block `(column, row)` (`terrain_colliders`); empty on the
    /// client, whose tiles carry their own (`stream`).
    terrain: HashMap<(u32, u32), ColliderHandle>,
    /// Cells a terrain block is a side (`block_cells`).
    terrain_cells: u32,
    /// Terrain blocks to be given the heightfield after a crater (`dig_ground`), at the start of the
    /// next step.
    terrain_shapes: Vec<((u32, u32), Collider)>,
    /// The ground, `[min x, min z, max x, max z]` in metres, under every static collider taken out or
    /// reshaped since `take_changed` was last called: where the bots' walking grid is out of date.
    changed: Vec<[f32; 4]>,
    /// How far the playable square reaches from the centre to each side, metres.
    bound: f32,
    /// Where the land in it ends. Planes turn back near it.
    edge: edge::Edge,
    /// The static colliders of each streamed tile (`add_tile`), by `(col, row)`. Empty on the server,
    /// which has every tile from the start.
    tiles: HashMap<(u16, u16), stream::StreamedTile>,
    /// Vehicles as solid stand-ins at their snapshot pose (`set_obstacle`), by id: what the client's
    /// prediction walks into. Empty on the server, which simulates the vehicles themselves.
    obstacles: std::collections::BTreeMap<u32, stream::Obstacle>,
    /// The vehicles near the one the client predicts that are simulated beside it rather than standing
    /// as solids (`set_neighbour`), by id, with the kind of each and the controls it is held to. Empty on the
    /// server.
    neighbours: std::collections::BTreeMap<u32, (u8, CarControls)>,
    /// The holes the predicted vehicle broke ramming buildings (`ram_buildings`) that the client has
    /// not yet been handed to draw (`take_rams`). Empty on the server.
    rams: Vec<stream::Ram>,
    /// Stony ground, which slows a soldier on foot (`walk_stones`).
    stones: cells::TileCells,
    /// Standing crops, which hide a soldier from the bots (`crop_at`). Empty in the client's prediction,
    /// which has no use for them.
    crops: cells::TileCells,
    /// Open water, which a light car planes over at speed and everything wheeled wades through (`waters`).
    waters: waters::Waters,
    /// The server tick the next step is, which the waves run on (`set_tick`); `step_cars` moves it on.
    tick: u32,
    /// The share of the wind's strength a helicopter flies in: 1, or 0 in a test that wants still air.
    breeze: f32,
}

/// Height of the top of the invisible boundary walls around the playable square, metres above
/// the lowest ground: over the highest a world's ground may be, with room for the highest ceiling
/// (`LOITER_CEILING`) above it, since the client builds them before it knows the world's ground.
const BOUNDARY_HEIGHT: f32 = shared::consts::MAX_RELIEF + 1000.0;

/// The collision group of a tree that can be felled. A heavy vehicle's hull leaves this group out of what it
/// touches, so it drives through such a trunk (felling it, see `plow_trees`) instead of stopping on it.
pub const TREE_GROUP: Group = Group::GROUP_2;

/// The collision group of a house, and of the cubes players place: what a giant goes through, breaking
/// it (the server's `titans/smash.rs`). A bridge is not in it, nor a building that cannot be cut into cells.
pub const HOUSE_GROUP: Group = Group::GROUP_6;

/// A house's groups: in `HOUSE_GROUP`, and touching everything.
pub(crate) fn house_groups() -> InteractionGroups {
    InteractionGroups::new(HOUSE_GROUP, Group::ALL, InteractionTestMode::And)
}

/// The groups building `index` of `world` is in: a house's when blasts and giants can break it (it is no
/// bridge and has cells), everything's when not.
fn building_groups(world: &WorldFile, index: usize) -> InteractionGroups {
    let gives = world.buildings.get(index).is_some_and(|building| building.kind != shared::world::BUILDING_BRIDGE && (!building.cells.solid.0.is_empty() || building_shell(world, index).is_some()));
    if gives { house_groups() } else { InteractionGroups::default() }
}

/// Whom something in the way stops: no vehicle, only those too light to break it (a trunk, a wall), or every one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stops {
    Nothing,
    Light,
    Every,
}

/// The collision group of a tombstone. Every vehicle leaves it out of what it touches, and the server breaks the
/// stones its hull goes through. Soldiers, rounds and sight meet it.
pub const GRAVE_GROUP: Group = Group::GROUP_7;

/// What a vehicle's hull and wheels touch: everything but tombstones, and for one too `heavy` to be stopped by a
/// tree or a wall not those either.
pub fn vehicle_groups(heavy: bool) -> InteractionGroups {
    let through = if heavy { TREE_GROUP | GRAVE_GROUP } else { GRAVE_GROUP };
    InteractionGroups::new(Group::ALL, Group::ALL.difference(through), InteractionTestMode::And)
}

/// The collision group of a fence's pieces (`fences`).
pub const FENCE_GROUP: Group = Group::GROUP_3;

/// A fence's groups: it is in `FENCE_GROUP` and touches nothing, so no body meets it, nor any query
/// that names groups (`past_fences`). A query that names none does: a soldier's step, the bots' grid.
pub fn fence_groups() -> InteractionGroups {
    InteractionGroups::new(FENCE_GROUP, Group::NONE, InteractionTestMode::And)
}

/// The groups of a query that goes through fences, as rounds, sight and wheels do.
pub fn past_fences() -> InteractionGroups {
    InteractionGroups::new(Group::ALL, Group::ALL, InteractionTestMode::And)
}

/// How far below the lowest dry ground the slab under a terrain sits, metres: the importer's
/// `MAX_BED_BELOW`, the deepest a water bed is cut.
const BED_FLOOR: f32 = 12.0;

/// The static colliders every simulation of `world` uses: the ground slab, the terrain, four
/// boundary walls, the building mesh and the tree trunks.
///
/// A building or tree comes with the [`Obj`] it is, for worlds that went through `assemble`.
pub fn static_colliders(world: &WorldFile) -> Result<Vec<(Collider, Option<Obj>)>> {
    let mut colliders = vec![(slab(world, !world.ground.is_flat()), None)];
    colliders.extend(terrain_colliders(&world.ground, world.tile_size).into_iter().map(|(_, collider)| (collider, None)));
    colliders.extend(walls(world).into_iter().map(|wall| (wall, None)));
    colliders.extend(object_colliders(world)?);
    Ok(colliders)
}

/// How many cells a terrain block is a side: a tile when the grid is cut into whole tiles, so a crater
/// rebuilds the heightfield of the few tiles it touches and not the whole world's; else the whole grid.
fn block_cells(ground: &Ground, tile_size: i32) -> u32 {
    let cells = ground.side.saturating_sub(1);
    let per_tile = if ground.cell > 0 && tile_size > 0 && tile_size % ground.cell == 0 { (tile_size / ground.cell) as u32 } else { 0 };
    if per_tile > 0 && cells.is_multiple_of(per_tile) { per_tile } else { cells.max(1) }
}

/// The heightfield of the block of `ground` whose first sample is `(i0, j0)`, `cells` cells a side,
/// laid out as the whole terrain was: column-major with rows along Z, centred on its square.
fn terrain_block(ground: &Ground, i0: u32, j0: u32, cells: u32) -> Collider {
    let side = cells as usize + 1;
    // Parry's heightfield is column-major with rows along Z: heights[(row, col)].
    let mut heights = Vec::with_capacity(side * side);
    for column in 0..side {
        for row in 0..side {
            heights.push(ground.sample(i64::from(i0) + column as i64, i64::from(j0) + row as i64));
        }
    }
    let width = cells as f32 * from_cm(ground.cell);
    let x = from_cm(ground.origin) + i0 as f32 * from_cm(ground.cell) + width / 2.0;
    let z = from_cm(ground.origin) + j0 as f32 * from_cm(ground.cell) + width / 2.0;
    ColliderBuilder::heightfield(Array2::new(side, side, heights), Vector::new(width, 1.0, width)).translation(Vector::new(x, 0.0, z)).build()
}

/// The terrain as heightfields, each with its block `(column, row)`; none on a flat world.
fn terrain_colliders(ground: &Ground, tile_size: i32) -> Vec<((u32, u32), Collider)> {
    if ground.is_flat() {
        return Vec::new();
    }
    let cells = block_cells(ground, tile_size);
    let blocks = (ground.side - 1).div_ceil(cells);
    (0..blocks).flat_map(|bj| (0..blocks).map(move |bi| (bi, bj))).map(|(bi, bj)| ((bi, bj), terrain_block(ground, bi * cells, bj * cells, cells))).collect()
}

/// Ground: a 1 m thick slab. On flat worlds its top is y = 0 and it is the whole ground; under a
/// terrain it sits `BED_FLOOR` below, under the lowest water bed, and only catches what falls through
/// a gap.
fn slab(world: &WorldFile, terrain: bool) -> Collider {
    let half = from_cm(world.half_extent);
    let top = if terrain { -BED_FLOOR } else { 0.0 };
    ColliderBuilder::cuboid(half, 0.5, half).translation(Vector::new(0.0, top - 0.5, 0.0)).build()
}

/// The walls around the playable square (`boundary_walls`).
fn walls(world: &WorldFile) -> Vec<Collider> {
    let wall = BOUNDARY_HEIGHT / 2.0;
    boundary_walls(world).into_iter().map(|(x, z, hx, hz)| ColliderBuilder::cuboid(hx, wall, hz).translation(Vector::new(x, wall, z)).build()).collect()
}

/// The ski lifts' pylons and stations (`shared::lifts::structure`): standing like rocks, nothing fells them.
pub(crate) fn lift_colliders(lifts: &[shared::world::Lift]) -> Vec<Collider> {
    use shared::lifts::Shape;
    lifts
        .iter()
        .flat_map(shared::lifts::structure)
        .map(|part| {
            let builder = match part.shape {
                Shape::Box([hx, hy, hz]) => ColliderBuilder::cuboid(hx, hy, hz).rotation(Vector::new(0.0, part.turn, 0.0)),
                Shape::Post { radius, half } => ColliderBuilder::cylinder(half, radius),
            };
            builder.translation(Vector::from(part.centre)).build()
        })
        .collect()
}

/// The fuel stations' paving, wash bays, canopies, pumps and sign posts (`shared::station::structure`).
pub(crate) fn station_colliders(stations: &[shared::world::FuelStation]) -> Vec<Collider> {
    part_colliders(stations.iter().flat_map(shared::station::structure))
}

/// The dealers' carports: their floors, posts and roofs (`shared::dealer::structure`).
pub(crate) fn dealer_colliders(dealers: &[shared::world::Dealer]) -> Vec<Collider> {
    part_colliders(dealers.iter().flat_map(shared::dealer::structure))
}

/// A collider for each of `parts`, turned about the vertical as each is.
fn part_colliders(parts: impl Iterator<Item = shared::lifts::Part>) -> Vec<Collider> {
    use shared::lifts::Shape;
    parts
        .map(|part| {
            let builder = match part.shape {
                Shape::Box([hx, hy, hz]) => ColliderBuilder::cuboid(hx, hy, hz),
                Shape::Post { radius, half } => ColliderBuilder::cylinder(half, radius),
            };
            builder.rotation(Vector::new(0.0, part.turn, 0.0)).translation(Vector::from(part.centre)).build()
        })
        .collect()
}

impl Physics {
    /// Stands `stations` (`station_colliders`) and keeps their wash lanes, which drive a car in one
    /// through (`drive_car`). They stand from the start, whatever tiles are loaded.
    pub(crate) fn add_stations(&mut self, stations: &[shared::world::FuelStation]) {
        for collider in station_colliders(stations) {
            self.insert_static(collider, None);
        }
        self.washes = stations.iter().map(shared::station::Bay::of).collect();
    }

    /// Stands the dealers' carports (`dealer_colliders`), which stand from the start as the stations do.
    pub(crate) fn add_dealers(&mut self, dealers: &[shared::world::Dealer]) {
        for collider in dealer_colliders(dealers) {
            self.insert_static(collider, None);
        }
    }
}

/// The buildings, the rest of the collision mesh (bridges), the tree trunks, the fences and walls, the
/// power poles and the tombstones of `world`, each with the [`Obj`] it is if it can be broken.
fn object_colliders(world: &WorldFile) -> Result<Vec<(Collider, Option<Obj>)>> {
    // Making every building's faces is most of the loading: spread over the cores.
    let buildings: Vec<usize> = (0..world.building_triangles.len().min(world.building_ids.len())).collect();
    let built = in_parallel(&buildings, |&index| building_collider(world, index));
    let mut colliders = Vec::new();
    for (&index, collider) in buildings.iter().zip(built) {
        if let Some(collider) = collider? {
            colliders.push((collider, Some(Obj::Building(world.building_ids[index]))));
        }
    }
    colliders.extend(static_object_colliders(world)?);
    Ok(colliders)
}

/// Building `index` of `world`'s collider, its own so it can be taken out alone: its walls and roof
/// with the windows cut out, or its boxes, and its floor (`building_shape`); or a trimesh of its own
/// triangles of the collision mesh when it has neither. A building can have no triangles left in
/// the mesh at all (a bridge's section, which has no floor) and still be solid from its look. `None`
/// when it has nothing to collide with.
pub(crate) fn building_collider(world: &WorldFile, index: usize) -> Result<Option<Collider>> {
    if let Some(shape) = building_shape(world, index) {
        return Ok(Some(ColliderBuilder::new(shape).collision_groups(building_groups(world, index)).build()));
    }
    let mesh = &world.collision;
    let Some(&[start, end]) = world.building_triangles.get(index) else { return Ok(None) };
    let end = (end as usize).min(mesh.triangles.len());
    let start = (start as usize).min(end);
    if start >= end {
        return Ok(None);
    }
    let vertex = |&[x, y, z]: &[i32; 3]| Vector::new(from_cm(x), from_cm(y), from_cm(z));
    // Only this building's vertices, renumbered from zero.
    let mut renumber: HashMap<u32, u32> = HashMap::new();
    let mut vertices = Vec::new();
    let triangles: Vec<[u32; 3]> = mesh.triangles[start..end]
        .iter()
        .map(|triangle| {
            triangle.map(|v| {
                *renumber.entry(v).or_insert_with(|| {
                    vertices.push(vertex(&mesh.vertices[v as usize]));
                    vertices.len() as u32 - 1
                })
            })
        })
        .collect();
    Ok(Some(ColliderBuilder::trimesh(vertices, triangles).context("a building's collision mesh is invalid")?.build()))
}

/// Everything of `world` that collides but its buildings: the rest of the collision mesh (bridges),
/// the tree trunks, the fences and walls, the power poles and the tombstones, each with the [`Obj`] it is if
/// it can be broken.
pub(crate) fn static_object_colliders(world: &WorldFile) -> Result<Vec<(Collider, Option<Obj>)>> {
    let mut colliders = Vec::new();
    let mesh = &world.collision;
    let vertex = |&[x, y, z]: &[i32; 3]| Vector::new(from_cm(x), from_cm(y), from_cm(z));
    // Whatever no building claims (bridges' steel, hand-built worlds) stays together in one trimesh.
    let mut claimed = vec![false; mesh.triangles.len()];
    for (&[start, end], _) in world.building_triangles.iter().zip(&world.building_ids) {
        let end = (end as usize).min(mesh.triangles.len());
        let start = (start as usize).min(end);
        claimed[start..end].iter_mut().for_each(|c| *c = true);
    }
    let rest: Vec<[u32; 3]> = mesh.triangles.iter().zip(&claimed).filter(|&(_, &taken)| !taken).map(|(&t, _)| t).collect();
    if !rest.is_empty() {
        let vertices = mesh.vertices.iter().map(vertex).collect();
        let trimesh = ColliderBuilder::trimesh(vertices, rest).context("world collision mesh is invalid")?;
        colliders.push((trimesh.build(), None));
    }
    // A tree is solid up to the crown, standing on the ground at its foot (`tree_collider`).
    for (index, tree) in world.trees.iter().enumerate().filter(|(_, tree)| tree.solid) {
        let trunk = tree_collider(tree, 1.0);
        // A rock is solid but is no `Obj`: nothing damages or fells it.
        let object = if tree.destructible() { world.tree_ids.get(index).map(|&id| Obj::Tree(id)) } else { None };
        colliders.push((trunk, object));
    }
    // Power poles stand like rocks: nothing fells them.
    let lines: Vec<shared::world::Line> = world.lines.iter().map(|(_, _, line)| line.clone()).collect();
    colliders.extend(fences::pole_colliders(&lines).into_iter().map(|pole| (pole, None)));
    // A fence or wall is a row of pieces, each broken on its own.
    colliders.extend(fences::piece_colliders(&world.lines).into_iter().map(|(piece, object)| (piece, Some(object))));
    colliders.extend(world.graves.iter().enumerate().map(|(index, grave)| (grave_collider(grave), world.grave_ids.get(index).map(|&id| Obj::Grave(id)))));
    Ok(colliders)
}

/// A tree's collider, solid up to the crown and standing on the ground at its foot, its height and radius
/// times `scale` (a young tree growing back, DESTRUCTION.md#regrowth, is smaller).
///
/// A trunk is a capsule whose ends round off below the ground and up in the crown, so it is its full
/// width over the whole of its height, as a cylinder would be: a ray meets a capsule for half what it
/// costs to meet a cylinder (`running_through_a_wood_cost`). A rock keeps the flat-topped cylinder,
/// since a soldier stands on it.
pub fn tree_collider(tree: &shared::world::Tree, scale: f32) -> Collider {
    let half_height = from_cm(tree.trunk_height()) * scale / 2.0;
    let radius = from_cm(tree.trunk_radius()) * scale;
    let trunk = if tree.destructible() {
        ColliderBuilder::capsule_y(half_height, radius).collision_groups(InteractionGroups::new(TREE_GROUP, Group::ALL, InteractionTestMode::And))
    } else {
        ColliderBuilder::cylinder(half_height, radius)
    };
    trunk.translation(Vector::new(from_cm(tree.x), from_cm(tree.base) + half_height, from_cm(tree.z))).build()
}

/// The collider `object` has in `world` when standing whole, or as a young tree `scale` of its size:
/// what a tree growing back or a piece of fence or wall or a tombstone mended is given
/// (`Physics::restore`). None for anything else, or what `world` does not hold.
pub fn regrown_collider(world: &WorldFile, object: Obj, scale: f32) -> Option<Collider> {
    match object {
        Obj::Tree(id) => {
            let index = world.tree_ids.iter().position(|&tree| tree == id)?;
            world.trees.get(index).filter(|tree| tree.solid).map(|tree| tree_collider(tree, scale))
        }
        Obj::Line(id) => shared::world::line_pieces(&world.lines).iter().find(|piece| piece.id == id).map(fences::piece_collider),
        Obj::Grave(id) => world.grave_ids.iter().position(|&grave| grave == id).and_then(|index| world.graves.get(index)).map(grave_collider),
        Obj::Building(_) => None,
    }
}

/// How deep a tombstone is sunk into the ground, metres, so it stands on a slope.
const GRAVE_SUNK: f32 = 0.3;

/// A tombstone's collider: the box of its kind (`GRAVE_KINDS`), turned to its heading, in `GRAVE_GROUP`: it
/// stops soldiers and rounds, and no vehicle.
pub fn grave_collider(grave: &shared::world::Grave) -> Collider {
    let def = shared::world::grave_kind_def(grave.kind);
    let half_height = (def.height + GRAVE_SUNK) / 2.0;
    let centre = Vector::new(from_cm(grave.x), from_cm(grave.base) - GRAVE_SUNK + half_height, from_cm(grave.z));
    let groups = InteractionGroups::new(GRAVE_GROUP, Group::ALL, InteractionTestMode::And);
    ColliderBuilder::cuboid(def.half_width, half_height, def.half_depth).position(Pose::from_parts(centre, Rotation::from_rotation_y(grave.heading()))).collision_groups(groups).build()
}

/// `f` of every item of `items`, in order, worked out on all the cores.
fn in_parallel<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    // The browser has no threads to spawn: one tile at a time is little work anyway.
    if cfg!(target_arch = "wasm32") {
        return items.iter().map(f).collect();
    }
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let chunk = items.len().div_ceil(threads).max(1);
    std::thread::scope(|scope| {
        let f = &f;
        let workers: Vec<_> = items.chunks(chunk).map(|part| scope.spawn(move || part.iter().map(f).collect::<Vec<_>>())).collect();
        workers.into_iter().flat_map(|worker| worker.join().expect("a worker cutting buildings panicked")).collect()
    })
}

/// Building `index` of `world` as triangles in centimetres from the collision mesh: its walls, its
/// roof and its floor.
pub fn building_parts(world: &WorldFile, index: usize) -> Option<[Vec<Tri>; 3]> {
    let building = world.buildings.get(index)?;
    let [start, end] = *world.building_triangles.get(index)?;
    let mesh = &world.collision;
    let end = (end as usize).min(mesh.triangles.len());
    let start = (start as usize).min(end);
    let tri = |t: usize| -> Tri {
        let [a, b, c] = mesh.triangles[t].map(|v| mesh.vertices[v as usize]);
        [a[0], a[1], a[2], b[0], b[1], b[2], c[0], c[1], c[2]]
    };
    let split = |from: usize, to: usize| (from.min(end)..to.min(end)).map(tri).collect::<Vec<_>>();
    let roof = start + building.walls as usize;
    let floor = roof + building.roof as usize;
    Some([split(start, roof), split(roof, floor), split(floor, end)])
}

/// Building `index` of `world` cut into cubes, and its floor (centimetres): the cells the importer
/// baked, or for a building with none (a world built by hand) cut from its walls and roof. `None`
/// when it has no cubes (it is too big to cut, or has no walls or roof).
pub fn building_shell(world: &WorldFile, index: usize) -> Option<(Shell, Vec<Tri>)> {
    let [walls, roof, floor] = building_parts(world, index)?;
    let baked = &world.buildings.get(index)?.cells;
    let mut shell = Shell::from_cells(baked).or_else(|| Shell::new(&walls, &roof))?;
    // What stands in its rooms is cells too, the same on the server and every client.
    if let Some(look) = world.looks.get(index) {
        shell.furnish(&look.inside);
    }
    Some((shell, floor))
}

/// What building `index` of `world` is collided with while nothing has been cut from it: its own
/// walls and roof with the windows cut out when it has a look (`building_solid`), else its cubes
/// merged into boxes, and its floor (`solid_of`). `None` when it has neither, and is collided with
/// as its own triangles.
pub fn building_shape(world: &WorldFile, index: usize) -> Option<SharedShape> {
    if world.looks.get(index).is_some_and(|look| !look.is_empty()) {
        let [_, _, floor] = building_parts(world, index)?;
        return building_solid(world, index, None, &floor);
    }
    // Baked cells are merged as they are: building their whole `Shell` waits until one is carved.
    if let Some(boxes) = shared::carve::whole_boxes(&world.buildings.get(index)?.cells) {
        let [_, _, floor] = building_parts(world, index)?;
        return solid_of(&boxes, &floor);
    }
    let (shell, floor) = building_shell(world, index)?;
    solid_of(&shell.boxes(&shell.untouched()), &floor)
}

/// What building `index` of `world` is collided with, whole (`cut` None) or with the cells `cut` says
/// are gone: for a building with a look, a mesh of its own walls and roof as they stand, the windows
/// cut out and the pieces in gone cells left out (`shared::facade::standing`), so a roof is walked
/// over as the slope it is and a round goes through a window; for one without, its standing cells
/// merged into boxes. With its `floor` either way. `None` when nothing stands.
pub fn building_solid(world: &WorldFile, index: usize, cut: Option<(&Shell, &[bool])>, floor: &[Tri]) -> Option<SharedShape> {
    match world.looks.get(index).filter(|look| !look.is_empty()) {
        Some(look) => mesh_of(&shared::facade::standing(&look.walls, &look.roof, &look.windows, &look.inside, &look.shut, cut), floor),
        None => {
            let (shell, removed) = cut?;
            solid_of(&shell.boxes(removed), floor)
        }
    }
}

/// `building_solid` for a building being cut again and again: its faces as they stand are kept in
/// `kept` between cuts (`shared::facade::Standing`, made at its first cut, and again when its gates
/// change), so only the faces near the cells that changed are cut again. The same shape.
pub fn building_solid_kept(world: &WorldFile, index: usize, (shell, removed): (&Shell, &[bool]), floor: &[Tri], kept: &mut Option<shared::facade::Standing>) -> Option<SharedShape> {
    match world.looks.get(index).filter(|look| !look.is_empty()) {
        Some(look) => {
            let standing = match kept {
                Some(standing) if standing.fits(&look.shut) => standing,
                _ => kept.insert(shared::facade::Standing::new(&look.walls, &look.roof, &look.windows, &look.inside, &look.shut, shell)),
            };
            mesh_of(&standing.carve(shell, removed), floor)
        }
        None => solid_of(&shell.boxes(removed), floor),
    }
}

/// One mesh of `faces` (three corners a triangle, metres) and `floor` triangles (centimetres), its
/// corners shared to the millimetre. `None` when there is nothing.
fn mesh_of(faces: &[[f32; 3]], floor: &[Tri]) -> Option<SharedShape> {
    let mut ids: HashMap<[i32; 3], u32> = HashMap::new();
    let mut vertices: Vec<Vector> = Vec::new();
    let mut vertex = |p: [f32; 3]| -> u32 {
        let key = p.map(|v| (v * 1000.0).round() as i32);
        *ids.entry(key).or_insert_with(|| {
            vertices.push(Vector::new(p[0], p[1], p[2]));
            vertices.len() as u32 - 1
        })
    };
    let mut triangles: Vec<[u32; 3]> = Vec::with_capacity(faces.len() / 3 + floor.len());
    for t in faces.chunks_exact(3) {
        let tri = [vertex(t[0]), vertex(t[1]), vertex(t[2])];
        if tri[0] != tri[1] && tri[1] != tri[2] && tri[0] != tri[2] {
            triangles.push(tri);
        }
    }
    for t in floor {
        let tri = [vertex([from_cm(t[0]), from_cm(t[1]), from_cm(t[2])]), vertex([from_cm(t[3]), from_cm(t[4]), from_cm(t[5])]), vertex([from_cm(t[6]), from_cm(t[7]), from_cm(t[8])])];
        if tri[0] != tri[1] && tri[1] != tri[2] && tri[0] != tri[2] {
            triangles.push(tri);
        }
    }
    if triangles.is_empty() {
        return None;
    }
    SharedShape::trimesh(vertices, triangles).ok()
}

/// One shape of `boxes` (`Shell::boxes`) and `floor` triangles, centimetres: a cuboid a box and a
/// triangle a floor triangle, in a compound. A box is far less for Rapier to keep and test than the
/// triangles of its faces. `None` when both are empty.
pub fn solid_of(boxes: &[[i32; 6]], floor: &[Tri]) -> Option<SharedShape> {
    let corner = |t: &Tri, k: usize| Vector::new(from_cm(t[k * 3]), from_cm(t[k * 3 + 1]), from_cm(t[k * 3 + 2]));
    let mut parts: Vec<(Pose, SharedShape)> = Vec::with_capacity(boxes.len() + floor.len());
    for b in boxes {
        let centre = Vector::new(from_cm(b[0] + b[3]) / 2.0, from_cm(b[1] + b[4]) / 2.0, from_cm(b[2] + b[5]) / 2.0);
        let half = [from_cm(b[3] - b[0]) / 2.0, from_cm(b[4] - b[1]) / 2.0, from_cm(b[5] - b[2]) / 2.0];
        parts.push((Pose::from_translation(centre), SharedShape::cuboid(half[0], half[1], half[2])));
    }
    // A compound cannot hold a trimesh, so the floor goes in a triangle at a time.
    for t in floor {
        parts.push((Pose::from_translation(Vector::new(0.0, 0.0, 0.0)), SharedShape::triangle(corner(t, 0), corner(t, 1), corner(t, 2))));
    }
    (!parts.is_empty()).then(|| SharedShape::compound(parts))
}

/// The boundary walls as `(x, z, half width, half depth)`, metres: the four sides of the square
/// for a world that fills it, else a wall along every edge between a tile of the world and one that
/// is not (or the edge of the square), merged into runs.
fn boundary_walls(world: &WorldFile) -> Vec<(f32, f32, f32, f32)> {
    let half = from_cm(world.half_extent);
    let grid = world.grid() as i64;
    if world.inside.is_empty() || world.tile_size <= 0 {
        return vec![(half, 0.0, 0.5, half), (-half, 0.0, 0.5, half), (0.0, half, half, 0.5), (0.0, -half, half, 0.5)];
    }
    let side = from_cm(world.tile_size);
    let inside = |col: i64, row: i64| col >= 0 && row >= 0 && col < grid && row < grid && world.inside[(row * grid + col) as usize];
    let at = |i: i64| -half + i as f32 * side;
    let mut walls = Vec::new();
    // Edges along X sit between rows `line - 1` and `line`; edges along Z between columns.
    for along_x in [true, false] {
        for line in 0..=grid {
            let mut start: Option<i64> = None;
            for i in 0..=grid {
                let edge = i < grid && {
                    let (before, after) = if along_x { (inside(i, line - 1), inside(i, line)) } else { (inside(line - 1, i), inside(line, i)) };
                    before != after
                };
                match (edge, start) {
                    (true, None) => start = Some(i),
                    (false, Some(first)) => {
                        let (mid, reach) = ((at(first) + at(i)) / 2.0, (at(i) - at(first)) / 2.0);
                        walls.push(if along_x { (mid, at(line), reach, 0.5) } else { (at(line), mid, 0.5, reach) });
                        start = None;
                    }
                    _ => {}
                }
            }
        }
    }
    walls
}

/// The soldier's character controller, without snap-to-ground.
fn controller() -> KinematicCharacterController {
    KinematicCharacterController {
        offset: CharacterLength::Absolute(CONTROLLER_OFFSET),
        slide: true,
        autostep: Some(CharacterAutostep {
            max_height: CharacterLength::Absolute(AUTOSTEP_HEIGHT),
            min_width: CharacterLength::Absolute(AUTOSTEP_MIN_WIDTH),
            include_dynamic_bodies: false,
        }),
        max_slope_climb_angle: MAX_SLOPE_CLIMB_DEG.to_radians(),
        min_slope_slide_angle: MAX_SLOPE_CLIMB_DEG.to_radians(),
        snap_to_ground: None,
        ..Default::default()
    }
}

/// The soldier's character controller in water: it climbs higher steps and steeper banks
/// (`SWIM_CLIMB`), so a swimmer can get out.
fn swimmer() -> KinematicCharacterController {
    KinematicCharacterController {
        autostep: Some(CharacterAutostep {
            max_height: CharacterLength::Absolute(SWIM_CLIMB),
            min_width: CharacterLength::Absolute(AUTOSTEP_MIN_WIDTH),
            include_dynamic_bodies: false,
        }),
        max_slope_climb_angle: SWIM_CLIMB_DEG.to_radians(),
        min_slope_slide_angle: SWIM_CLIMB_DEG.to_radians(),
        ..controller()
    }
}

impl Physics {
    pub fn new(world: &WorldFile) -> Result<Self> {
        let mut physics = Self::built(world)?;
        physics.add_ski_trails(&world.ski);
        physics.stones = cells::TileCells::new(world.half_extent, world.tile_size);
        for (col, row, stones) in &world.stones {
            physics.stones.set((*col, *row), stones.clone());
        }
        physics.crops = cells::TileCells::new(world.half_extent, world.tile_size);
        for (col, row, crops) in &world.crops {
            physics.crops.set((*col, *row), crops.clone());
        }
        physics.waters = waters::Waters::of_world(world);
        Ok(physics)
    }

    fn built(world: &WorldFile) -> Result<Self> {
        let mut physics = Self::empty(world);
        physics.insert_static(slab(world, !world.ground.is_flat()), None);
        for (block, collider) in terrain_colliders(&world.ground, world.tile_size) {
            let handle = physics.insert_static(collider, None);
            physics.terrain.insert(block, handle);
        }
        physics.terrain_cells = block_cells(&world.ground, world.tile_size);
        for wall in walls(world) {
            physics.insert_static(wall, None);
        }
        for lift in lift_colliders(&world.lifts) {
            physics.insert_static(lift, None);
        }
        physics.add_stations(&world.fuel_stations);
        physics.add_dealers(&world.dealers);
        for (collider, object) in object_colliders(world)? {
            physics.insert_static(collider, object);
        }
        physics.step_pipeline();
        Ok(physics)
    }

    /// `world` with nothing in it yet.
    fn empty(world: &WorldFile) -> Self {
        Self {
            bodies: RigidBodySet::new(),
            colliders: ColliderSet::new(),
            broad_phase: DefaultBroadPhase::new(),
            narrow_phase: NarrowPhase::new(),
            pipeline: PhysicsPipeline::new(),
            islands: IslandManager::new(),
            impulse_joints: ImpulseJointSet::new(),
            multibody_joints: MultibodyJointSet::new(),
            soft_bodies: SoftBodySet::new(),
            ccd: CCDSolver::new(),
            parameters: IntegrationParameters { dt: TICK_DT, ..Default::default() },
            cars: Default::default(),
            snapping: KinematicCharacterController { snap_to_ground: Some(CharacterLength::Absolute(SNAP_DISTANCE)), ..controller() },
            ski_snapping: KinematicCharacterController { snap_to_ground: Some(CharacterLength::Absolute(SKI_SNAP_DISTANCE)), ..controller() },
            ski: SkiMap::default(),
            washes: Vec::new(),
            swimmer: swimmer(),
            wading: KinematicCharacterController { snap_to_ground: Some(CharacterLength::Absolute(SNAP_DISTANCE)), ..swimmer() },
            controller: controller(),
            character_shape: ColliderBuilder::capsule_y(CAPSULE_HALF_HEIGHT, CAPSULE_RADIUS).build(),
            prone_shape: ColliderBuilder::ball(PRONE_RADIUS).build(),
            ape_shape: ColliderBuilder::capsule_y(APE_HALF_HEIGHT, APE_RADIUS).build(),
            objects: HashMap::new(),
            handles: HashMap::new(),
            removals: Vec::new(),
            replacements: Vec::new(),
            restorations: Vec::new(),
            constructs: HashMap::new(),
            construct_chunks: HashMap::new(),
            construct_shapes: Vec::new(),
            terrain: HashMap::new(),
            terrain_cells: 0,
            terrain_shapes: Vec::new(),
            changed: Vec::new(),
            bound: from_cm(world.half_extent),
            edge: edge::Edge::of(world),
            tiles: HashMap::new(),
            obstacles: std::collections::BTreeMap::new(),
            neighbours: std::collections::BTreeMap::new(),
            rams: Vec::new(),
            stones: cells::TileCells::default(),
            crops: cells::TileCells::default(),
            waters: waters::Waters::default(),
            tick: 0,
            breeze: 1.0,
        }
    }

    /// Sets the server tick the next step is: the clock the waves on open water run on, the same on
    /// the server and in the client's prediction. Each `step_cars` moves it on by one.
    pub fn set_tick(&mut self, tick: u32) {
        self.tick = tick;
    }

    /// The level of open water at `(x, z)`, metres, when it is still: `None` where it is dry (and
    /// everywhere when it is frozen).
    pub fn water_level(&self, x: f32, z: f32) -> Option<f32> {
        self.waters.level_at(x, z)
    }

    /// Which way and how fast the water at `(x, z)` runs, `[x, z]` m/s: still on a lake and where
    /// it is dry.
    pub fn water_flow(&self, x: f32, z: f32) -> [f32; 2] {
        self.waters.flow_at(x, z)
    }

    /// The height of the open water's surface at `(x, z)` as it is this tick, waves and all, metres;
    /// `None` where it is dry.
    pub fn water_surface(&self, x: f32, z: f32) -> Option<f32> {
        self.waters.surface(x, z, shared::waves::time(self.tick)).map(|surface| surface.height)
    }

    /// Test helper: stills the air a helicopter flies in.
    #[cfg(any(test, feature = "testing"))]
    pub fn calm_wind(&mut self) {
        self.breeze = 0.0;
    }

    /// Test helper: stills the waves on all open water.
    #[cfg(any(test, feature = "testing"))]
    pub fn calm_waters(&mut self) {
        self.waters.calm();
    }

    /// Adds a static collider, noting the building, tree or piece of a fence or wall it is.
    fn insert_static(&mut self, collider: Collider, object: Option<Obj>) -> ColliderHandle {
        let handle = self.colliders.insert(collider);
        if let Some(object) = object {
            self.objects.insert(handle, object);
            self.handles.insert(object, handle);
        }
        handle
    }

    /// Runs the rigid-body pipeline for one tick. Before any vehicle exists this only builds the
    /// broad-phase over the static scene, which scene queries need.
    fn step_pipeline(&mut self) {
        self.pipeline.step(
            Vector::new(0.0, -CAR_GRAVITY, 0.0),
            &self.parameters,
            &mut self.islands,
            &mut self.broad_phase,
            &mut self.narrow_phase,
            &mut self.bodies,
            &mut self.colliders,
            &mut self.impulse_joints,
            &mut self.multibody_joints,
            &mut self.soft_bodies,
            &mut self.ccd,
            &fences::RailHooks,
            &(),
        );
    }

    /// Takes a building or tree out of the world. It stops colliding at the start of the next
    /// `step_cars`. Returns whether it was there to destroy.
    pub fn destroy(&mut self, object: Obj) -> bool {
        // A streamed building not built yet is simply never built.
        if let Obj::Building(id) = object
            && self.forget_unbuilt(id)
        {
            return true;
        }
        let there = self.handles.contains_key(&object) && !self.removals.contains(&object);
        if there {
            self.removals.push(object);
        }
        there
    }

    /// Puts `object` back in the world with `collider` (`regrown_collider`), in place of any it has:
    /// a tree growing back or a piece of a fence or wall mended (DESTRUCTION.md#regrowth). Like `destroy`, it
    /// takes effect at the start of the next `step_cars`.
    pub fn restore(&mut self, object: Obj, collider: Collider) {
        self.removals.retain(|&queued| queued != object);
        self.restorations.retain(|(queued, _)| *queued != object);
        self.restorations.push((object, collider));
    }

    /// Gives building `object` the collider `shape` (`solid_of`) in place of the one it has: a
    /// bitten building is a different shape. `None` takes it out. Like `destroy`, it takes effect
    /// at the start of the next `step_cars`. Does nothing for an object that is not there.
    pub fn replace_building(&mut self, object: Obj, shape: Option<SharedShape>) {
        if !self.handles.contains_key(&object) {
            return;
        }
        self.replacements.retain(|(queued, _)| *queued != object);
        self.replacements.push((object, shape));
    }

    /// Gives the terrain the heights `ground` has now in the samples `(i0, j0)` to `(i1, j1)` (inclusive)
    /// a crater changed: the blocks they touch get a new heightfield at the start of the next step. A
    /// block shares its last row and column with its neighbour, so a sample on a seam rebuilds both.
    pub fn dig_ground(&mut self, ground: &Ground, (i0, j0, i1, j1): (u32, u32, u32, u32)) {
        let cells = self.terrain_cells;
        if cells == 0 || self.terrain.is_empty() {
            return;
        }
        let blocks = (ground.side - 1).div_ceil(cells);
        // The first block whose last sample is at or after the changed one, to the last whose first is at or before.
        let span = |lo: u32, hi: u32| (lo.saturating_sub(1) / cells).min(blocks - 1)..=(hi / cells).min(blocks - 1);
        for bj in span(j0, j1) {
            for bi in span(i0, i1) {
                self.terrain_shapes.retain(|(queued, _)| *queued != (bi, bj));
                self.terrain_shapes.push(((bi, bj), terrain_block(ground, bi * cells, bj * cells, cells)));
            }
        }
        let cell = from_cm(ground.cell);
        let at = |i: u32| from_cm(ground.origin) + i as f32 * cell;
        self.changed.push([at(i0) - cell, at(j0) - cell, at(i1) + cell, at(j1) + cell]);
    }

    /// Gives chunk `chunk` of placed cubes the collider `shape` (its boxes, `solid_of`), in place of
    /// the one it has; `None` takes it out. Like `replace_building`, it takes effect at the start of
    /// the next `step_cars` (or `refresh`).
    pub fn set_construct(&mut self, chunk: [i32; 3], shape: Option<SharedShape>) {
        self.construct_shapes.retain(|(queued, _)| *queued != chunk);
        self.construct_shapes.push((chunk, shape));
    }

    /// Whether collider `handle` is a chunk of placed cubes.
    pub fn is_construct(&self, handle: ColliderHandle) -> bool {
        self.construct_chunks.contains_key(&handle)
    }

    /// Whether a cube of half side `half` centred at `centre`, unturned, overlaps a building, a tree, a
    /// vehicle or placed cubes: where a new cube cannot go. The ground, the slab and the boundary walls
    /// do not count, so a cube may sink into a slope.
    pub fn cube_blocked(&self, centre: [f32; 3], half: f32) -> bool {
        let queries = self.broad_phase.as_query_pipeline(self.narrow_phase.query_dispatcher(), &self.bodies, &self.colliders, QueryFilter::default());
        let cube = Cuboid::new(Vector::new(half, half, half));
        queries
            .intersect_shape(Pose::from_translation(Vector::from(centre)), &cube)
            .any(|(handle, collider)| self.objects.contains_key(&handle) || self.construct_chunks.contains_key(&handle) || collider.parent().is_some())
    }

    /// Whether a building's collider (its standing cells) reaches within `radius` of `point`: for a cube
    /// centred there and a radius a little over half a cube, whether a building cell shares one of its faces.
    pub fn building_near(&self, point: [f32; 3], radius: f32) -> bool {
        self.objects_near(point, radius).iter().any(|object| matches!(object, Obj::Building(_)))
    }

    /// Every building, tree, piece of a fence or wall and tombstone whose collider reaches within `radius` of `point`.
    pub fn objects_near(&self, point: [f32; 3], radius: f32) -> Vec<Obj> {
        let queries = self.broad_phase.as_query_pipeline(self.narrow_phase.query_dispatcher(), &self.bodies, &self.colliders, QueryFilter::exclude_dynamic());
        let ball = Ball::new(radius);
        let mut found: Vec<Obj> = queries
            .intersect_shape(Pose::from_translation(Vector::from(point)), &ball)
            .filter_map(|(handle, _)| self.objects.get(&handle).copied())
            .collect();
        found.sort();
        found.dedup();
        found
    }

    /// Which building or tree a collider is, if it is one.
    pub fn object_of(&self, collider: ColliderHandle) -> Option<Obj> {
        self.objects.get(&collider).copied()
    }

    /// How far a ray from `origin` along the unit `dir` goes before it meets the static world, within
    /// `max`. Vehicles are ignored, and it goes through a fence.
    pub fn cast_ray_static(&self, origin: [f32; 3], dir: [f32; 3], max: f32) -> Option<f32> {
        let queries = self.broad_phase.as_query_pipeline(self.narrow_phase.query_dispatcher(), &self.bodies, &self.colliders, QueryFilter::exclude_dynamic().groups(past_fences()));
        queries.cast_ray(&Ray::new(Vector::from(origin), Vector::from(dir)), max, true).map(|(_, distance)| distance)
    }

    /// Whether something that never moves stands within `reach` metres of `origin` along the unit `dir`, to
    /// stop a blast there. Fences and vehicles do not, a giant's limbs among them, and nor do placed cubes
    /// and buildings nearer than `breach`, but for those that `hold`.
    pub fn covered(&self, origin: [f32; 3], dir: [f32; 3], reach: f32, breach: f32, hold: impl Fn(ObjId) -> bool) -> bool {
        let holds = |handle: ColliderHandle, _: &Collider| match self.objects.get(&handle) {
            Some(&Obj::Building(id)) => hold(id),
            Some(_) => true,
            None => !self.construct_chunks.contains_key(&handle),
        };
        let fixed = QueryFilter::only_fixed().groups(past_fences());
        let (origin, dir) = (Vector::from(origin), Vector::from(dir));
        let met = |from: f32, to: f32, filter: QueryFilter| {
            let queries = self.broad_phase.as_query_pipeline(self.narrow_phase.query_dispatcher(), &self.bodies, &self.colliders, filter);
            queries.cast_ray(&Ray::new(origin + dir * from, dir), to - from, true).is_some()
        };
        let near = breach.min(reach);
        met(0.0, near, fixed.predicate(&holds)) || (near < reach && met(near, reach, fixed))
    }

    /// Whether a box of half extents `half` centred at `centre`, unturned, touches the static world.
    pub fn box_touches_static(&self, centre: [f32; 3], half: [f32; 3]) -> bool {
        self.touches_static(&Cuboid::new(Vector::from(half)), Pose::from_translation(Vector::from(centre)))
    }

    /// What of the static world in a box of half extents `half` centred at `centre`, unturned, stops a vehicle: the
    /// ground itself, whose slope is another matter, does not, nor do fences and tombstones.
    pub fn box_stops_vehicles(&self, centre: [f32; 3], half: [f32; 3]) -> Stops {
        let not_ground = |_: ColliderHandle, collider: &Collider| collider.shape().as_heightfield().is_none();
        let filter = QueryFilter::exclude_dynamic().groups(vehicle_groups(false)).predicate(&not_ground);
        let queries = self.broad_phase.as_query_pipeline(self.narrow_phase.query_dispatcher(), &self.bodies, &self.colliders, filter);
        let mut stops = Stops::Nothing;
        for (_, collider) in queries.intersect_shape(Pose::from_translation(Vector::from(centre)), &Cuboid::new(Vector::from(half))) {
            if collider.collision_groups().memberships != TREE_GROUP {
                return Stops::Every;
            }
            stops = Stops::Light;
        }
        stops
    }

    /// Whether a vehicle's hull of half extents `half`, centred at `centre`, facing `yaw` and with its nose up by `pitch`, would stand in
    /// something that stops it: not the ground itself, a fence or a tombstone, nor a trunk or a wall if it `breaks` those.
    pub fn hull_is_stopped(&self, centre: [f32; 3], half: [f32; 3], [yaw, pitch]: [f32; 2], breaks: bool) -> bool {
        let not_ground = |_: ColliderHandle, collider: &Collider| collider.shape().as_heightfield().is_none();
        let filter = QueryFilter::exclude_dynamic().groups(vehicle_groups(breaks)).predicate(&not_ground);
        let turned = Rotation::from_rotation_y(yaw) * Rotation::from_rotation_x(pitch);
        self.touches(&Cuboid::new(Vector::from(half)), Pose::from_parts(Vector::from(centre), turned), filter)
    }

    /// As [`Self::cast_ray_static`], and past the trunks and walls a heavy vehicle breaks.
    pub fn cast_ray_unbroken(&self, origin: [f32; 3], dir: [f32; 3], max: f32) -> Option<f32> {
        let queries = self.broad_phase.as_query_pipeline(self.narrow_phase.query_dispatcher(), &self.bodies, &self.colliders, QueryFilter::exclude_dynamic().groups(vehicle_groups(true)));
        queries.cast_ray(&Ray::new(Vector::from(origin), Vector::from(dir)), max, true).map(|(_, distance)| distance)
    }

    /// The ground under the static colliders that have changed since the last call; see `changed`.
    pub fn take_changed(&mut self) -> Vec<[f32; 4]> {
        std::mem::take(&mut self.changed)
    }

    /// Notes the ground under collider `handle` as changed.
    fn mark_changed(&mut self, handle: ColliderHandle) {
        if let Some(collider) = self.colliders.get(handle) {
            let aabb = collider.compute_aabb();
            self.changed.push([aabb.mins.x, aabb.mins.z, aabb.maxs.x, aabb.maxs.z]);
        }
    }

    /// Whether `shape` at `pose` touches the static world. Vehicles are ignored.
    pub fn touches_static(&self, shape: &dyn Shape, pose: Pose) -> bool {
        self.touches(shape, pose, QueryFilter::exclude_dynamic())
    }

    fn touches(&self, shape: &dyn Shape, pose: Pose, filter: QueryFilter) -> bool {
        let queries = self.broad_phase.as_query_pipeline(
            self.narrow_phase.query_dispatcher(),
            &self.bodies,
            &self.colliders,
            filter,
        );
        queries.intersect_shape(pose, shape).next().is_some()
    }

    /// Whether a standing character capsule centred at `position` fits there, among the static
    /// world and the vehicles.
    pub fn character_fits(&self, position: [f32; 3]) -> bool {
        self.fits(position, false)
    }

    /// Whether the character's body, standing or prone, centred at `position` fits there.
    fn fits(&self, position: [f32; 3], prone: bool) -> bool {
        !self.touches(self.shape(prone).shape(), Pose::from_translation(Vector::from(position)), QueryFilter::default())
    }

    fn shape(&self, prone: bool) -> &Collider {
        if prone { &self.prone_shape } else { &self.character_shape }
    }

    /// Advances one character by one tick of `input`. Characters do not collide with each other,
    /// which keeps the local player's prediction independent of where remote players really are.
    #[cfg(any(test, feature = "testing"))]
    pub fn move_character(&self, character: &mut Character, input: &InputFrame, dt: f32) {
        self.move_character_scaled(character, input, dt, 1.0, false);
    }

    /// `move_character` with walking speed multiplied by `speed_scale` (aiming a gun slows you), and
    /// `armed` for a gun in hand, which on skis leaves only the legs to push (`ski_step`).
    pub fn move_character_scaled(&self, character: &mut Character, input: &InputFrame, dt: f32, speed_scale: f32, armed: bool) {
        if character.ghost {
            self.fly_ghost(character, input, dt);
            return;
        }
        if character.ape.is_some() {
            // An ape cannot swim: in deep water it is a soldier again, whether or not there is room to stand.
            if swims(false, self.water_over_ape(character)) {
                character.end_ape();
            } else {
                self.swing(character, input, dt);
                return;
            }
        }
        // Knocked down, the player's input is nothing at all, facing as they were.
        let still = InputFrame { strafe: 0, forward: 0, buttons: 0, yaw: shared::quant::to_mrad(character.yaw), ..*input };
        let input = if character.down > 0 { &still } else { input };
        let (input, speed_scale, hop) = legged(character, input, speed_scale);
        character.swimming = swims(character.swimming, self.water_over_feet(character));
        if character.swimming {
            self.swim(character, &input, dt, speed_scale);
            return;
        }
        // Skis cannot lie down or slide on their side.
        let input = &if character.skis { InputFrame { buttons: input.buttons & !(BUTTON_PRONE | BUTTON_SLIDE), ..input } } else { input };
        character.chute = toggle_chute(character.chute, character.grounded, character.prone, input);
        self.change_stance(character, input.buttons() & BUTTON_PRONE != 0 && !character.chute);
        let skiing = character.skis && !character.chute && character.down == 0;
        let was_grounded = character.grounded;
        let ground = if character.skis { self.ski_ground(character.position) } else { SkiGround::FLAT };
        let mut fell = false;
        character.knock = if character.chute {
            steer_chute(character.knock, input)
        } else if skiing {
            if character.grounded {
                // Winded, run held does nothing.
                let spent = InputFrame { buttons: input.buttons & !BUTTON_RUN, ..*input };
                let step = ski_step(character.knock, character.ski_strain, ground, if character.winded { &spent } else { input }, armed, dt);
                character.ski_strain = step.strain;
                fell = step.fell;
                step.knock
            } else {
                ski_flight(character.knock, input, dt)
            }
        } else {
            begin_slide(character.knock, character.grounded, input)
        };
        let (spent, winded, mut jump_speed) = spend_stamina(character.spent, character.winded, character.grounded, character.prone, input);
        // Skiing hard lasts: it is the long haul, not a sprint.
        character.spent = if character.skis && spent > character.spent { character.spent + (spent - character.spent) / SKI_STAMINA_SHARE } else { spent };
        character.winded = winded;
        // One leg: every step is a hop, which costs no more than walking; a jump is a bigger one.
        // Over a crest the skier takes off with whatever climb the ground gave them.
        let mut thrown = false;
        if skiing && character.grounded {
            let [vx, vz] = character.knock;
            let climbing = ground.climb(character.knock);
            let ahead = [character.position[0] + vx * SKI_CREST_LOOK, character.position[1], character.position[2] + vz * SKI_CREST_LOOK];
            if input.buttons() & BUTTON_JUMP != 0 {
                jump_speed += climbing.max(0.0);
            } else if vx.hypot(vz) >= SKI_CREST_SPEED && over_crest(character.knock, ground, self.ski_ground(ahead)) {
                character.vy = climbing.max(SKI_CREST_LIFT);
                character.grounded = false;
                thrown = true;
            }
        } else if skiing {
            // In the air gravity is the skier's own, lighter one: what `desired_translation` takes off, part is given back.
            character.vy += (GRAVITY - SKI_AIR_GRAVITY) * dt;
        }
        let (input, jump_speed) = match hop {
            Some(speed) => (&InputFrame { buttons: input.buttons | BUTTON_JUMP, ..*input }, speed),
            None if character.skis => (input, SKI_JUMP_SPEED.min(jump_speed)),
            None => (input, if character.lost & LIMB_LEGS != 0 { HOP_JUMP_SPEED } else { jump_speed }),
        };
        // Winded, run held is a walk.
        let input = &if winded { InputFrame { buttons: input.buttons & !BUTTON_RUN, ..*input } } else { *input };
        // On skis nothing walks: all the moving is `knock`.
        let walk = if character.skis { InputFrame { strafe: 0, forward: 0, ..*input } } else { *input };
        let speed_scale = speed_scale * self.walk_slope(character, &walk) * self.walk_stones(character);
        let (vy, desired) = desired_translation(character.vy, character.grounded, character.knock, &walk, dt, speed_scale, character.chute, jump_speed);
        let queries = self.broad_phase.as_query_pipeline(
            &sweep::Sweep,
            &self.bodies,
            &self.colliders,
            // Vehicles are solid. The client mirrors them as colliders at their last snapshot pose.
            QueryFilter::default(),
        );
        // Horizontal and vertical movement are separate passes. A single combined pass makes the
        // controller stall for a tick every few seconds while walking on flat ground (both native
        // and WASM Rapier), and every stall would be a misprediction.
        let shape = self.shape(character.prone).shape();
        let start = Vector::from(character.position);
        let snapping = if skiing { &self.ski_snapping } else { &self.snapping };
        let wading = !skiing && self.wading(character);
        let walker = match (character.grounded && vy <= 0.0 && !thrown, wading) {
            (true, true) => &self.wading,
            (true, false) => snapping,
            (false, true) => &self.swimmer,
            (false, false) => &self.controller,
        };
        let horizontal = walker.move_shape(dt, &queries, shape, &Pose::from_translation(start), Vector::new(desired[0], 0.0, desired[2]), |_| {});
        let middle = start + horizontal.translation;
        let vertical = self.controller.move_shape(dt, &queries, shape, &Pose::from_translation(middle), Vector::new(0.0, desired[1], 0.0), |_| {});
        let end = middle + vertical.translation;
        character.position = end.into();
        // The tick a jump starts the capsule is still touching the floor; it is not grounded.
        let grounded = vertical.grounded && vy <= 0.0;
        character.vy = settle_vertical(vy, desired[1], end.y - start.y, grounded);
        character.grounded = grounded;
        if grounded {
            character.chute = false;
        }
        if skiing {
            let wanted = desired[0].hypot(desired[2]);
            let speed = character.knock[0].hypot(character.knock[1]);
            let moved = horizontal.translation.x.hypot(horizontal.translation.z);
            if !grounded && was_grounded && vy <= 0.0 && !thrown {
                // Left the ground over a crest: going up, it throws the skier; going down, they carry on.
                character.vy = ground.climb(character.knock);
            } else if grounded && !was_grounded {
                let landed = self.ski_ground(character.position);
                fell |= bad_landing(landed.impact([character.knock[0], vy, character.knock[1]]), character.knock, input);
            }
            fell |= speed > SKI_CRASH_SPEED && moved < wanted * SKI_CRASH_MOVED;
            if fell {
                character.ski_strain = 0;
                character.vy = SKI_FALL_HOP;
                character.grounded = false;
                self.knock_down(character, KNOCKDOWN_SETTLE_TICKS);
            }
        } else if character.skis && !character.chute {
            // Thrown down on skis: a tumble that takes a while to stop.
            if grounded {
                let [x, z] = character.knock.map(|v| v * SKI_TUMBLE_KEEP);
                character.knock = if x.hypot(z) < KNOCK_MIN_SPEED { [0.0, 0.0] } else { [x, z] };
            }
        } else if !character.chute {
            character.knock = decay_knock(character.knock, grounded, input.buttons() & BUTTON_CROUCH != 0);
        }
        character.yaw = shared::quant::from_mrad(input.yaw);
        if grounded {
            character.recover();
        }
    }

    /// One tick of a soldier in deep water (`Character::swimming`): no gravity, strokes where they look
    /// once under (`swim_velocity`), and the water holds them at the float height. A swimmer is never
    /// prone, under a canopy or on their skis, and a knockdown wears off in the water as on the ground.
    fn swim(&self, character: &mut Character, input: &InputFrame, dt: f32, speed_scale: f32) {
        self.change_stance(character, false);
        character.chute = false;
        character.ski_strain = 0;
        character.down = character.down.saturating_sub(1);
        // The current and the waves' swing both carry a swimmer.
        let (level, rise, flow) = self
            .surface_at(character.position)
            .map_or((character.position[1] + SWIM_FLOAT, 0.0, [0.0; 2]), |surface| (surface.height, surface.rise, [surface.flow[0] + surface.sway[0], surface.flow[1] + surface.sway[1]]));
        // A stroke with run held spends stamina as running does; nothing else costs any.
        let stroke = InputFrame { buttons: input.buttons & !(BUTTON_JUMP | BUTTON_CROUCH | BUTTON_PRONE), ..*input };
        let (spent, winded, _) = spend_stamina(character.spent, character.winded, true, false, &stroke);
        character.spent = spent;
        character.winded = winded;
        let fast = !winded && input.buttons() & BUTTON_RUN != 0;
        let gap = level - SWIM_FLOAT - character.position[1];
        let (vy, [vx, vz]) = swim_velocity(character.vy, gap, rise, character.grounded, input, speed_scale, fast, dt);
        let knock = character.knock.map(|v| v * SWIM_KNOCK_KEEP);
        character.knock = if knock[0].hypot(knock[1]) < KNOCK_MIN_SPEED { [0.0, 0.0] } else { knock };
        // The current carries them on top of their strokes: across a rapid, not up it.
        let desired = [(vx + character.knock[0] + flow[0]) * dt, vy * dt, (vz + character.knock[1] + flow[1]) * dt];
        let queries = self.broad_phase.as_query_pipeline(&sweep::Sweep, &self.bodies, &self.colliders, QueryFilter::default());
        let shape = self.shape(character.prone).shape();
        let start = Vector::from(character.position);
        let horizontal = self.swimmer.move_shape(dt, &queries, shape, &Pose::from_translation(start), Vector::new(desired[0], 0.0, desired[2]), |_| {});
        let middle = start + horizontal.translation;
        let vertical = self.controller.move_shape(dt, &queries, shape, &Pose::from_translation(middle), Vector::new(0.0, desired[1], 0.0), |_| {});
        let end = middle + vertical.translation;
        character.position = end.into();
        character.grounded = vertical.grounded && vy <= 0.0;
        character.vy = settle_vertical(vy, desired[1], end.y - start.y, character.grounded);
        character.yaw = shared::quant::from_mrad(input.yaw);
    }

    /// How far into the `margin` metres before the edge of the land `at` (`[x, z]`) is, and which way the edge lies
    /// (`edge::Edge::near`).
    pub fn near_edge(&self, at: [f32; 2], margin: f32) -> [f32; 2] {
        self.edge.near(at, margin)
    }

    /// One tick of a ghost (`Character::ghost`): it flies at `ghost_velocity` through buildings,
    /// trees, vehicles and water, kept inside the playable square and between `GHOST_FLOOR` and
    /// `GHOST_CEILING` over the ground under it. Where no ground is known (a tile not streamed in yet)
    /// it is not held to any.
    fn fly_ghost(&self, character: &mut Character, input: &InputFrame, dt: f32) {
        let [vx, vy, vz] = ghost_velocity([character.knock[0], character.vy, character.knock[1]], input, dt);
        let [x, y, z] = character.position;
        let edge = self.bound - 1.0;
        let (x, z) = ((x + vx * dt).clamp(-edge, edge), (z + vz * dt).clamp(-edge, edge));
        let mut y = y + vy * dt;
        let mut vy = vy;
        if let Some(ground) = self.ground_under([x, y, z]) {
            let (low, high) = (ground + GHOST_FLOOR, ground + GHOST_CEILING);
            if y < low || y > high {
                y = y.clamp(low, high);
                vy = 0.0;
            }
        }
        character.position = [x, y, z];
        character.knock = [vx, vz];
        character.vy = vy;
        character.yaw = shared::quant::from_mrad(input.yaw);
        character.grounded = false;
        character.prone = false;
        character.chute = false;
        character.swimming = false;
        character.ride = 0;
        character.down = 0;
    }

    /// The height of the bare ground under `[x, _, z]`, metres: the terrain or the slab, never a
    /// building, tree, placed cube or vehicle on it. `None` where nothing is under it.
    pub fn ground_under(&self, [x, _, z]: [f32; 3]) -> Option<f32> {
        let top = 10_000.0;
        // A vehicle's stand-in on a client (`set_obstacle`) is a fixed body too, and no ground.
        let stand_in = |collider: &Collider| collider.parent().is_some_and(|body| self.obstacles.values().any(|obstacle| obstacle.bodies().any(|own| own == body)));
        let bare = |handle: ColliderHandle, collider: &Collider| !self.objects.contains_key(&handle) && !self.construct_chunks.contains_key(&handle) && !stand_in(collider);
        let filter = QueryFilter::only_fixed().predicate(&bare);
        let queries = self.broad_phase.as_query_pipeline(self.narrow_phase.query_dispatcher(), &self.bodies, &self.colliders, filter);
        queries.cast_ray(&Ray::new(Vector::new(x, top, z), Vector::new(0.0, -1.0, 0.0)), 2.0 * top, true).map(|(_, distance)| top - distance)
    }

    /// How deep the water is over a soldier's feet, waves and all, metres, or `None` where it is dry.
    /// The waves die away towards the shore, so wading out goes by the still level.
    pub fn water_over_feet(&self, character: &Character) -> Option<f32> {
        let centre = if character.prone { PRONE_CENTRE } else { STAND_CENTRE };
        self.surface_at(character.position).map(|surface| surface.height - (character.position[1] - centre))
    }

    /// Whether a soldier's feet are in water, or near enough to it at a bank, to clamber as a swimmer
    /// does (`SWIM_CLIMB`).
    fn wading(&self, character: &Character) -> bool {
        let [x, y, z] = character.position;
        let centre = if character.prone { PRONE_CENTRE } else { STAND_CENTRE };
        self.waters.level_near(x, z, WADE_REACH).is_some_and(|level| level > y - centre)
    }

    /// Whether a soldier's eyes are under the water, waves and all: holding their breath. Lying down
    /// in a shallow pool is enough.
    pub fn submerged(&self, character: &Character) -> bool {
        let [_, y, _] = character.position;
        let eye = if character.prone { PRONE_EYE_HEIGHT } else { EYE_HEIGHT };
        self.surface_at(character.position).is_some_and(|surface| y + eye < surface.height)
    }

    /// The water's surface over `position` with its waves, as they are at the tick the next step is
    /// (`set_tick`): what a swimmer floats on.
    fn surface_at(&self, position: [f32; 3]) -> Option<waters::Surface> {
        self.waters.surface(position[0], position[2], shared::waves::time(self.tick))
    }

    /// Adds a world tile's or a whole world's groomed tracks to what `on_track` knows.
    pub fn add_ski_trails(&mut self, trails: &[SkiTrail]) {
        trails.iter().for_each(|trail| self.ski.add(trail));
    }

    /// What is under skis at the capsule centre `position`: the slope of the terrain, as `terrain_below`
    /// finds it, and whether it is a groomed track. Flat where no terrain has streamed in.
    fn ski_ground(&self, position: [f32; 3]) -> SkiGround {
        let track = self.ski.on_track(position[0], position[2]);
        let normal = self.terrain_under(position).map_or([0.0, 1.0, 0.0], |(_, normal)| normal);
        SkiGround { normal, track, groove: self.ski.groove(position[0], position[2]) }
    }

    /// What the slope under a soldier does to their walking this tick (`slope_scale`).
    fn walk_slope(&self, character: &Character, input: &InputFrame) -> f32 {
        if !character.grounded || (input.strafe == 0 && input.forward == 0) {
            return 1.0;
        }
        match self.terrain_under(character.position) {
            Some((height, normal)) if character.position[1] - height < SLOPE_MAX_CLEARANCE => slope_scale(wish_velocity(input), normal),
            _ => 1.0,
        }
    }

    /// What is grown at `(x, z)` (`CROP_*` of `shared::world`): `CROP_NONE` off the fields.
    pub fn crop_at(&self, x: f32, z: f32) -> u8 {
        self.crops.at(x, z)
    }

    /// What stony ground under a soldier does to their walking this tick (`stones_scale`): nothing off
    /// the ground, or up on a roof or a bridge.
    fn walk_stones(&self, character: &Character) -> f32 {
        let cell = self.stones.at(character.position[0], character.position[2]);
        if cell == 0 || !character.grounded {
            return 1.0;
        }
        match self.terrain_under(character.position) {
            Some((height, _)) if character.position[1] - height >= SLOPE_MAX_CLEARANCE => 1.0,
            _ => stones_scale(cell),
        }
    }

    /// The terrain's height and normal under `position`, if it has streamed in.
    fn terrain_under(&self, position: [f32; 3]) -> Option<(f32, [f32; 3])> {
        let terrain = |_: ColliderHandle, collider: &Collider| collider.shape().as_heightfield().is_some();
        let filter = QueryFilter::only_fixed().predicate(&terrain);
        let queries = self.broad_phase.as_query_pipeline(self.narrow_phase.query_dispatcher(), &self.bodies, &self.colliders, filter);
        // Off to the side a little: a ray straight down an exact grid line can slip between the triangles.
        let ray = Ray::new(Vector::new(position[0] + SKI_RAY_NUDGE, TERRAIN_TOP, position[2] + SKI_RAY_NUDGE), Vector::new(0.0, -1.0, 0.0));
        let hit = queries.cast_ray_and_get_normal(&ray, TERRAIN_TOP + RAY_FLOOR, true);
        hit.map(|(_, hit)| (TERRAIN_TOP - hit.time_of_impact, [hit.normal.x, hit.normal.y, hit.normal.z]))
    }

    /// Knocks `character` down, to lie for `ticks` once landed (more if it already is) and then get up:
    /// the canopy, if open, is lost, and one lying prone is stood back up to be thrown, if there is room.
    pub fn knock_down(&self, character: &mut Character, ticks: u8) {
        if ticks == 0 {
            return;
        }
        character.down = character.down.max(ticks.saturating_add(GETUP_TICKS));
        character.chute = false;
        if character.lost & LIMB_LEGS != LIMB_LEGS {
            self.change_stance(character, false);
        }
    }

    /// One tick of a soldier on foot, as both the server and the client's prediction run it:
    /// `move_character_scaled`, plus what standing on a vehicle moving at `ride_velocity` does. Jumping
    /// off it adds its speed to the knockback before the move; stepping off its edge adds it after.
    /// Which vehicle the character stands on next (`Character::ride`) is the caller's to say.
    pub fn step_character(&self, character: &mut Character, input: &InputFrame, dt: f32, speed_scale: f32, armed: bool, ride_velocity: Option<[f32; 3]>) {
        let jumped = character.ride != 0 && character.grounded && input.buttons() & BUTTON_JUMP != 0;
        if let (true, Some(velocity)) = (jumped, ride_velocity) {
            inherit(character, velocity);
        }
        self.move_character_scaled(character, input, dt, speed_scale, armed);
        if let (false, false, Some(velocity)) = (jumped, character.grounded, ride_velocity) {
            // Stepped off the edge of the roof.
            inherit(character, velocity);
        }
    }

    /// Lies down or gets up, keeping the feet where they are. Getting up is refused while the
    /// standing body would not fit, so the player stays low until there is room.
    fn change_stance(&self, character: &mut Character, wants_prone: bool) {
        if wants_prone == character.prone {
            return;
        }
        let drop = STAND_CENTRE - PRONE_CENTRE;
        let mut raised = character.position;
        raised[1] += if wants_prone { -drop } else { drop };
        if wants_prone || self.fits(raised, false) {
            character.position = raised;
            character.prone = wants_prone;
        }
    }
}

/// What a character that has lost legs (`Character::lost`) can make of `input`, at `speed_scale`: with
/// one it cannot run, slide or crouch, goes at `HOP_SCALE`, and hops along while it walks on the ground
/// (the hop's take-off speed, if it hops this tick); with none it lies down for good and crawls at
/// `LEGLESS_CRAWL_SCALE`, and cannot jump.
fn legged(character: &Character, input: &InputFrame, speed_scale: f32) -> (InputFrame, f32, Option<f32>) {
    let legs = character.lost & LIMB_LEGS;
    if legs == 0 {
        return (*input, speed_scale, None);
    }
    if legs == LIMB_LEGS {
        let buttons = (input.buttons & !(BUTTON_JUMP | BUTTON_RUN | BUTTON_CROUCH | BUTTON_SLIDE)) | BUTTON_PRONE;
        return (InputFrame { buttons, ..*input }, speed_scale * LEGLESS_CRAWL_SCALE, None);
    }
    let buttons = input.buttons & !(BUTTON_RUN | BUTTON_CROUCH | BUTTON_SLIDE);
    let jumping = buttons & BUTTON_JUMP != 0;
    let walking = (input.forward != 0 || input.strafe != 0) && buttons & BUTTON_PRONE == 0 && !character.prone;
    let hop = (character.grounded && walking && !jumping).then_some(HOP_SPEED);
    (InputFrame { buttons, ..*input }, speed_scale * HOP_SCALE, hop)
}

/// Adds a vehicle's horizontal velocity to a character's knockback, within the wire's limit.
fn inherit(character: &mut Character, velocity: [f32; 3]) {
    let mut knock = [character.knock[0] + velocity[0], character.knock[1] + velocity[2]];
    let speed = knock[0].hypot(knock[1]);
    if speed > KNOCK_MAX_SPEED {
        knock = [knock[0] / speed * KNOCK_MAX_SPEED, knock[1] / speed * KNOCK_MAX_SPEED];
    }
    character.knock = knock;
}

/// Capsule-centre height for a character standing on flat ground at y = 0.
/// Above the highest ground any world may have, and below the deepest bed: what a ray straight down
/// for the terrain goes between.
const TERRAIN_TOP: f32 = MAX_RELIEF + 10.0;
const RAY_FLOOR: f32 = 20.0;
/// How far around a soldier water still counts as underfoot for clambering out of it, metres: more
/// than a ground sample, so the edge of the sampled water does not cut a climb short.
const WADE_REACH: f32 = 1.0;
/// How far off a skier the ray for the slope goes down, metres.
const SKI_RAY_NUDGE: f32 = 0.0137;
/// The least a crest throws a skier up, m/s: just enough to be off the ground.
const SKI_CREST_LIFT: f32 = 0.4;

pub const STANDING_Y: f32 = CAPSULE_HALF_HEIGHT + CAPSULE_RADIUS + CONTROLLER_OFFSET;

#[cfg(test)]
mod tests;
