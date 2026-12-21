//! The engine: what is in the scene, and the frame that draws it. A frame is two passes: the sun's
//! shadow map, then both eyes at once (multiview) at 4× MSAA resolved in the tile, with the ground, the
//! buildings, the trees, the water and the sky. Each pass's meshes are one indirect call; the CPU culls them and writes the list.

use crate::arena::{Arena, Ranges, Slot, Vertex};
use crate::clouds;
use crate::hud::{ATLAS_LEVELS, MAX_MARKS, Mark, Panel};
use crate::bark;
use crate::horizon;
use crate::sward;
use crate::map;
use crate::models;
use crate::trees;
use crate::gpu::{Buffer, Gpu, Image, VIEWS};
use crate::light::{self, Light};
use crate::maths::{self, Mat4};
use crate::parts::{self, Cut, Part};
use crate::rig::{self, Affine};
use crate::particles::{CAPACITY, Pool, Record};
use crate::ruts::{self, Ruts};
use crate::streaks::{self, Streaks};
use crate::passes::{self, Blend, COLOUR_FORMAT, DEPTH_FORMAT, Pipeline, SCOPE_SIZE, SHADOW_FORMAT};
use anyhow::{Context, Result, bail, ensure};
use ash::vk;

/// The frames the CPU may record ahead of the GPU.
pub const IN_FLIGHT: usize = 2;
/// The most meshes a frame draws.
const MAX_DRAWS: usize = 2048;
/// The lists of draws a frame has: the terrain, the buildings, what is draped on the ground and the
/// water an eye sees, what casts a shadow, and the groves of trees an eye sees and that cast one.
const LISTS: usize = 18;
const TERRAIN: usize = 0;
const BUILDINGS: usize = 1;
const RIBBONS: usize = 2;
const WATER: usize = 3;
const CASTERS: usize = 4;
const TREES: usize = 5;
const TREE_CASTERS: usize = 6;
const GLASS: usize = 7;
const BODIES: usize = 8;
const BODY_CASTERS: usize = 9;
const FIGURES: usize = 10;
const FIGURE_CASTERS: usize = 11;
const STRUNG: usize = 12;
/// The bodies seen through, laid over what is behind them: a vehicle's window panes.
const PANES: usize = 13;
/// The rocks an eye sees: drawn as the trees are, but shaded by what stands over them.
const ROCKS: usize = 14;
/// The trees an eye sees as their impostors (`trees::impostor`).
const IMPOSTORS: usize = 15;
/// The edges of the leaves of the trees an eye sees as their solids: drawn after all that is solid
/// (`trees::EDGES`).
const LEAF_EDGES: usize = 16;
/// The trees an eye sees as their impostors from near enough for their outlines to show
/// (`TREE_CUT`): cut to their trees pixel by pixel, and drawn after all that is solid.
const CUT_IMPOSTORS: usize = 17;
/// Where the lists of what a scope sees start (`Scene::scope`): each of the lists an eye sees has
/// one for the scope too, this many after it.
const SCOPED: usize = LISTS;
/// The lists of indirect commands a frame has room for: the eyes' and the shadow map's, and the scope's.
const EVERY: usize = LISTS * 2;
/// The bodies a frame draws at most.
pub const MAX_BODIES: usize = 1024;
/// The parts of figures (an outfit, a weapon in hand) a frame draws at most.
pub const MAX_PARTS: usize = 512;
/// The scars on every body a frame draws, at most.
pub const MAX_SCARS: usize = 1024;
/// The joints of every figure a frame draws, at most: some two hundred soldiers' worth.
pub const MAX_JOINTS: usize = 8192;
/// The room for figures' vertices and indices, which stay for as long as the engine does: the
/// people's twelve bodies at three levels of detail, their weapons and the ape take most of it.
const FIGURE_VERTICES: usize = 1 << 17;
const FIGURE_INDICES: usize = 1 << 19;
/// The layers of the pictures the people are painted from (`models::Model::pictures`), each
/// `models::PICTURE_SIDE` square: the clothes' atlas cut into three and six skins.
pub const PEOPLE_PICTURES: u32 = 9;
/// The layers after the people's for the vehicles painted by pictures: the gunship's airframe and its
/// cabin's inside, the technical's body and its smaller pictures shelved into one, and the Skua's
/// skin, cut into four.
pub const VEHICLE_PICTURES: u32 = 8;
/// Every layer of pictures.
pub const PICTURE_LAYERS: u32 = PEOPLE_PICTURES + VEHICLE_PICTURES;
/// How much further than its shape as it was bound a figure's pose may reach, metres.
const FIGURE_REACH: f32 = 1.0;
/// The most trees the scene holds.
const MAX_TREES: u32 = 1 << 17;
/// The places in a frame's `order` a tree can take: the eyes see its inside and its edges, so does a
/// scope, and it casts once.
const ORDERED: usize = 5;
/// Metres from the eyes within which the insides of a tree's cards are cut closely, and past which the
/// tree is its impostor; between them the insides are cut roughly. A grove wholly past `TREE_CUT` is
/// taken as one; of a nearer grove each tree goes by its own foot. A tree changes from one to the next
/// between two frames.
const TREE_NEAR: f32 = looks::trees::TREE_LEVELS.quest[0];
const TREE_FAR: f32 = looks::trees::TREE_LEVELS.quest[1];
/// Metres from the eyes within which an impostor is cut to its tree pixel by pixel, the tree's own
/// outline with the sky between its limbs, and past which it is solid to an outline of strips. The
/// GPU shades every pixel of an impostor cut so, whatever stands before it, so it is only the nearest:
/// cut so to 90 m, a forest's impostors cost over twice what they do.
const TREE_CUT: f32 = 50.0;
/// Metres from the eyes past which an impostor's tree is outlined roughly (`trees::OUTLINE_FAR`):
/// there a tree is too small to show a closer outline.
const TREE_ROUGH: f32 = 90.0;
/// Within these distances of the eyes rocks are drawn at levels 0 and 1 of `trees::LEVELS`, metres;
/// past them at the last, which is also what casts their shadows and the trees'. A grove of rocks
/// takes a level as one, but of one that reaches within the first distance each rock goes by its own.
const ROCK_LEVELS: [f32; 2] = looks::trees::ROCK_LEVELS.quest;
/// How far from a point six tenths of this over its foot the whole of any tree is, metres: what a
/// scope's view is tested against, a tree at a time.
const TREE_REACH: f32 = 14.0;
/// Bytes of a `VkDrawIndexedIndirectCommand`.
const COMMAND: usize = 20;
/// The shadow map's side, texels: few, since its edges are filtered soft and a finer map only cost more.
const SHADOW_SIZE: u32 = 512;
/// How far from its middle the shadow map reaches, metres: a texel is 11 cm. The far shadows
/// (`horizon`) carry the shadow on past it, so it ends about 40 m ahead of the eyes: further out a
/// crown's shadow on the ground is a fraction of a pixel high and came and went as the head nodded,
/// and a map this small holds few casters.
const SHADOW_RADIUS: f32 = 28.0;
/// How far towards the sun and away from it the shadow map holds casters, metres.
const SHADOW_DEPTH: f32 = 400.0;
/// The tiles whose ground can be held at once, each a layer of one texture.
pub const GROUND_LAYERS: u32 = 128;
/// Timestamps a frame writes: before the shadow map, after it, after the scope's pass and after the eyes'.
const STAMPS: u32 = 4;

/// The SPIR-V of the entry point `$name` of the shaders in `src/shaders`, as `scripts/gen-slang.sh`
/// compiled it, and its name.
macro_rules! shader {
    ($name:literal) => {
        (include_bytes!(concat!("shaders/", $name, ".generated.spv")).as_slice(), entry(concat!($name, "\0").as_bytes()))
    };
}

/// An entry point's name from its bytes, which end in a nul.
const fn entry(bytes: &'static [u8]) -> &'static std::ffi::CStr {
    match std::ffi::CStr::from_bytes_with_nul(bytes) {
        Ok(name) => name,
        Err(_) => panic!("an entry point's name ends in one nul"),
    }
}

/// What the engine is sized for.
#[derive(Clone, Copy, Debug)]
pub struct Config {
    /// A tile's side, metres.
    pub tile_size: f32,
    /// The texels along a side of a tile's ground texture.
    pub ground_side: u32,
    /// How many vertices and indices the arena holds.
    pub vertices: u32,
    pub indices: u32,
    /// Whether the eyes' pass is drawn at the density of a foveation map given with each target.
    pub foveated: bool,
    /// The samples each pixel of the eyes is drawn with (`passes::SAMPLES` unless measured otherwise).
    pub samples: vk::SampleCountFlags,
    /// Whether the eyes' images are subsampled (`VK_IMAGE_CREATE_SUBSAMPLED_BIT_EXT`): kept at the
    /// foveation map's density and spread out by the compositor. The pass's own attachments are then
    /// made so too. Only with `foveated`.
    pub subsampled: bool,
}

/// What a mesh is drawn as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A tile's ground, coloured by layer `layer` of the ground texture.
    Terrain { layer: u32 },
    /// Buildings: a colour a vertex.
    Buildings,
    /// Roads, rails and ski tracks draped on the ground: a colour a vertex. The normal's fourth byte
    /// holds the layer's place in the order they lie in (its low five bits), which the eyes' pass draws
    /// it nearer by, and how ragged its edges are worn (the two above, `RAGGED`); the colour's alpha is
    /// how far from the layer's middle to its edge the vertex is.
    Ribbons,
    /// Window glass: a colour and how clear it is a vertex, and in the normal's fourth byte how bright
    /// the lamp behind it is after dark. Drawn after the water, over what is behind it.
    Glass,
    /// What is strung between posts and poles (`world::lines_of`): wires, turned to face the eye
    /// and never thinner than a pixel, and a game fence's netting. Drawn over what is behind it.
    Strung,
    /// Water: in the colour's alpha how deep it is, as a share of `WATER_DEPTH`. Drawn last, over what
    /// is under it.
    Water,
}

/// How ragged a ribbon's edges are worn at each step of the two bits that say so, 0 to 1
/// (`ribbon_fs` in `shaders/roads.slang` has the same).
pub const RAGGED: [f32; 4] = [0.0, 0.1, 0.5, 1.0];

/// The depth of water a vertex's alpha counts to, metres.
pub const WATER_DEPTH: f32 = 2.0;

/// Which of a frame's passes a mesh is drawn in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Role {
    /// The eyes see it.
    pub eyes: bool,
    /// It casts a shadow.
    pub shadow: bool,
}

impl Role {
    pub const BOTH: Self = Self { eyes: true, shadow: true };
    pub const EYES: Self = Self { eyes: true, shadow: false };
    pub const SHADOW: Self = Self { eyes: false, shadow: true };
}

/// A mesh as it is handed over: its vertices about its own origin and the ball round them.
#[derive(Clone, Debug, Default)]
pub struct MeshData {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub centre: [f32; 3],
    pub radius: f32,
}

/// A mesh in the scene.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MeshId(u32);

/// A tree as the shaders read it (`Tree` in `shaders/frame.slang`), 48 bytes: its kind's shape is turned about
/// its trunk, scaled by its crown and height, leant over about its foot, and stood at its place.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tree {
    /// Where its foot is in the world, metres. A float holds that to a millimetre 8 km from the middle.
    pub position: [f32; 3],
    /// The cosine of how far it is turned about its trunk, and below the sine.
    pub turn_cos: f32,
    /// Its crown's radius and its height, metres.
    pub crown: f32,
    pub height: f32,
    /// What its shape's colours are multiplied by, in linear light: 1 for a tree, a rock's own shade.
    pub shade: f32,
    pub turn_sin: f32,
    /// How it is leant over about its foot: the x, y and z of a unit quaternion whose w is
    /// positive, so nought for a tree that stands (`Tree::leant`). A felled tree falls and lies so.
    pub lean: [f32; 3],
    /// The colour its shape's colours are multiplied by, sRGB 0xrrggbb, as a whole number: white for a
    /// tree, a rock's stone (`looks::trees::STONES`). It also keeps the tree a whole number of the
    /// shader's rows of four.
    pub stone: f32,
}

impl Default for Tree {
    /// A tree standing upright at the origin, of no size, as its shape is coloured.
    fn default() -> Self {
        Self { position: [0.0; 3], turn_cos: 1.0, crown: 0.0, height: 0.0, shade: 1.0, turn_sin: 0.0, lean: [0.0; 3], stone: Self::WHITE }
    }
}

impl Tree {
    /// The stone of a tree, which leaves its colours as they are.
    pub const WHITE: f32 = 0xff_ffff as f32;

    /// The lean of a tree tipped over by `angle` radians toward `heading` (radians, 0 toward -z and a
    /// quarter turn toward -x, as the server's `yaw`).
    pub fn leant(heading: f32, angle: f32) -> [f32; 3] {
        // It tips about the line across its fall, up × the way it falls, which takes its top that way.
        let (dx, dz) = (-heading.sin(), -heading.cos());
        let half = (angle * 0.5).sin();
        [dz * half, 0.0, -dx * half]
    }

    /// Whether it is leant over at all.
    fn leaning(&self) -> bool {
        self.lean != [0.0; 3]
    }
}

/// Trees of one kind standing together, culled and given their level of detail as one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GroveId(u32);

struct Grove {
    kind: usize,
    /// Where its trees are in the trees' buffer.
    first: u32,
    count: u32,
    /// The ball round its trees, metres in the world.
    centre: [f64; 3],
    radius: f32,
    /// Where each tree's foot is, metres from the grove's `centre`.
    places: Vec<[f32; 3]>,
    /// Which of its trees are leant over, if any is: a felled tree is its solid however far off.
    leant: Vec<bool>,
}

/// A shape a body is drawn as: a model, or a part of one, about its own origin.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct ShapeId(u32);

struct Shape {
    slot: Slot,
    /// The ball round it, metres about its origin.
    centre: [f32; 3],
    radius: f32,
}

/// A skinned shape a figure is drawn as, and the ball round it as it was bound, which goes where the
/// joint most of it follows (`anchor`) puts it: a gun bound in the soldier's hand at his side is
/// culled where the hand that holds it is, not where it hung as the rig was bound.
struct FigureShape {
    shape: Shape,
    /// The joint of the rig that most of the shape's weight follows.
    anchor: usize,
    /// The coarser shapes it is drawn as further off: each from how far from the eyes, metres,
    /// nearest first (`Engine::set_figure_levels`).
    levels: Vec<(f32, u32)>,
    /// The shape that casts its shadow, itself or one of its levels.
    caster: u32,
}

/// The joint of a rig most of a skinned shape's weight follows.
fn anchor_of(skin: &[Skin]) -> usize {
    let mut weights = [0u64; 256];
    for skin in skin {
        for (joint, weight) in skin.joints.iter().zip(skin.weights) {
            weights[usize::from(*joint)] += u64::from(weight);
        }
    }
    (0..weights.len()).max_by_key(|&joint| (weights[joint], std::cmp::Reverse(joint))).unwrap_or(0)
}

/// The middle of the ball round a figure's part where the pose that starts at `pose` in `joints`
/// puts it, about the figure's origin before it is turned: the ball as it was bound, if the pose has
/// no such joint.
fn posed_centre(shape: &FigureShape, joints: &[Affine], pose: usize) -> [f32; 3] {
    joints.get(pose + shape.anchor).map_or(shape.shape.centre, |joint| rig::apply(joint, shape.shape.centre))
}

/// How a body's surfaces take the light (`lit.ts` in the browser's client).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Finish {
    /// The colour its painted surfaces (`models::PAINT`) are drawn in, linear; `None` as modelled.
    pub paint: Option<[f32; 3]>,
    /// Whether a band of the sky's and the sun's light runs round its outline, so that it stands
    /// out from the ground behind it.
    pub rim: bool,
    /// How bright the spot is where its paint mirrors the sun toward the eye, 0 to 1.
    pub gloss: f32,
    /// The marks rounds have left on it (`Moving::scars`), in its shape's frame.
    pub scars: Scars,
    /// For a vehicle's window glass, how much of what is behind it is seen through it, 0 for panes
    /// as solid as the rest; `None` for what is not glass. Glass mirrors the sky, and a pane seen
    /// through is laid over the rest after the water and casts no shadow.
    pub clear: Option<f32>,
}

/// A stretch of the frame's scars (`Moving::scars`) that one body wears, and how grimy it is all
/// over, 0 to 1: sooted and dulled, as a battered vehicle is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Scars {
    pub first: u32,
    pub count: u32,
    pub grime: f32,
}

impl Scars {
    /// No marks and no grime.
    pub const NONE: Scars = Scars { first: 0, count: 0, grime: 0.0 };
}

/// What a scar is drawn as, bits of its style (`looks::hull`, which the browser's `scene/scars.ts`
/// is held to).
pub use looks::hull::{SCAR_BLOOD, SCAR_DENT, SCAR_GOUGE, SCAR_HOLE, SCAR_HOT, SCAR_SOOT};

/// A mark on a body's surface, 48 bytes, in the frame of the shape it is on (its own units).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Scar {
    /// Where it is, and how far its dent and soot reach from there.
    pub at: [f32; 3],
    pub reach: f32,
    /// The way the round was going, a unit vector, and a number from 0 to 1 of its own.
    pub way: [f32; 3],
    pub seed: f32,
    /// `SCAR_*` flags, as a float; how many seconds old it is; how deep the plate is pressed in at
    /// its middle.
    pub style: f32,
    pub age: f32,
    pub depth: f32,
    pub unused: f32,
}

impl Finish {
    /// A thing that is no figure of the world: a tracer, a stain.
    pub const PLAIN: Finish = Finish { paint: None, rim: false, gloss: 0.0, scars: Scars::NONE, clear: None };
    /// What walks or flies with no paint to shine: an animal.
    pub const FIGURE: Finish = Finish { paint: None, rim: true, gloss: 0.0, scars: Scars::NONE, clear: None };
    /// A vehicle's paint: a hard spot of sunlight on its curves.
    pub const GLOSS: f32 = 0.7;
    /// An armoured vehicle's matt paint.
    pub const MATT: f32 = 0.15;

    /// A vehicle painted `colour` (sRGB, 0xrrggbb), or as modelled, its paint as glossy as `gloss`.
    pub fn painted(colour: Option<u32>, gloss: f32) -> Finish {
        Finish { paint: colour.map(|colour| std::array::from_fn(|k| (((colour >> (16 - 8 * k)) & 0xff) as f32 / 255.0).powf(2.2))), rim: true, gloss, scars: Scars::NONE, clear: None }
    }

    /// As it is, but glass, with `share` of what is behind it seen through it.
    pub fn seen_through(self, share: f32) -> Finish {
        Finish { clear: Some(share.clamp(0.0, 1.0)), ..self }
    }

    /// The row of four the shader reads: the paint, with a red under nought for none, and the
    /// gloss, under nought for a body with no rim.
    fn row(self) -> [f32; 4] {
        let [r, g, b] = self.paint.unwrap_or([-1.0, 0.0, 0.0]);
        [r, g, b, if self.rim { self.gloss.max(0.0) } else { -1.0 }]
    }
}

/// Something that moves and turns, drawn this frame: a soldier, a vehicle. Its colours are its
/// shape's, a colour a vertex.
#[derive(Clone, Copy, Debug)]
pub struct Body {
    pub shape: ShapeId,
    /// Where its shape's origin is in the world, metres.
    pub position: [f64; 3],
    /// How it is turned, a unit quaternion x, y, z, w.
    pub orientation: [f32; 4],
    /// How many times its shape's size it is drawn at: 1 for a thing as it was modelled.
    pub scale: f32,
    /// How much of its colour it gives off as light of its own, whatever shines on it: 0 for a
    /// thing lit by the day, and 1 or more for a tracer or a spark, which also casts no shadow.
    pub glow: f32,
    pub finish: Finish,
}

/// The joints a vertex of a figure follows, 8 bytes: four of the rig's, and how much of the vertex
/// each moves, bytes that add up to 255.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Skin {
    pub joints: [u8; 4],
    pub weights: [u8; 4],
}

/// A skinned mesh as it is handed over: its vertices as they were bound, and a `Skin` for each.
#[derive(Clone, Debug, Default)]
pub struct FigureData {
    pub mesh: MeshData,
    pub skin: Vec<Skin>,
}

/// A vertex of a figure as the GPU reads it, 36 bytes: a mesh's vertex, then the four joints it
/// follows and their four weights, a byte each. Its vertex's `extra` says where it is in the
/// pictures it is painted from (`models::SKINNED`).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FigureVertex {
    pub vertex: Vertex,
    pub skin: Skin,
}

/// A skinned shape a figure is drawn as: an outfit of the soldier's, a weapon in their hands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FigureId(u32);

/// Someone posed by a skeleton, drawn this frame.
#[derive(Clone, Copy, Debug)]
pub struct Figure {
    /// What of them is drawn, all by the one pose: their outfit, and what they hold.
    pub parts: [Option<FigureId>; 2],
    /// Where their model's origin is in the world, metres.
    pub position: [f64; 3],
    /// How they are turned, a unit quaternion x, y, z, w.
    pub orientation: [f32; 4],
    /// Where their pose starts in the frame's joints (`Moving::joints`): a matrix a joint of the rig
    /// from there on (`Rig::skin`).
    pub pose: u32,
    /// The colour their outfit (`models::OUTFIT`) is tinted, linear; `None` as modelled.
    pub outfit: Option<[f32; 3]>,
    /// The layer of the people's pictures their skin is painted from (`Engine::put_pictures`,
    /// `models::Model::picture_of`); 0 for a figure with no skin.
    pub skin: u16,
}

/// What moves in a frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct Moving<'a> {
    pub bodies: &'a [Body],
    pub figures: &'a [Figure],
    /// The poses of the figures, one after the other.
    pub joints: &'a [Affine],
    /// The marks on bodies, each body's a stretch of them (`Finish::scars`).
    pub scars: &'a [Scar],
    /// What the player reads, hung in the world: drawn over everything but what is laid over the view.
    pub panels: &'a [Panel<'a>],
    /// The lamps that are on: headlights and searchlights. The flashes of muzzles and blasts are the
    /// particles' (`particles::Pool::flash`).
    pub lamps: &'a [crate::lamps::Lamp],
}

struct Mesh {
    slot: Slot,
    kind: Kind,
    role: Role,
    /// Where its origin is in the world, metres.
    origin: [f64; 3],
    centre: [f32; 3],
    radius: f32,
    /// What it is cut into, each culled on its own: nothing for a mesh drawn whole.
    parts: Vec<Part>,
}

/// One eye: where it is, metres about the frame's origin, which way it is turned (a unit quaternion
/// x, y, z, w) and the tangents of its field of view's half-angles (left and down negative).
#[derive(Clone, Copy, Debug)]
pub struct Eye {
    pub position: [f32; 3],
    pub orientation: [f32; 4],
    pub left: f32,
    pub right: f32,
    pub up: f32,
    pub down: f32,
}

/// What a frame is drawn from.
#[derive(Clone, Copy, Debug)]
pub struct Scene {
    /// Where in the world the eyes' positions are measured from, metres. Everything is drawn about
    /// it, so a float is exact enough however far from the world's middle the player is.
    pub origin: [f64; 3],
    pub eyes: [Eye; 2],
    pub light: Light,
    /// Where the waves are in their loop, seconds (`shared::waves::LOOP_SECONDS` round).
    pub waves: f32,
    /// What is laid over the view.
    pub overlay: Overlay,
    /// Whether the eyes are under the water's surface: the view then closes in to the water's murk,
    /// with no sky.
    pub under_water: bool,
    /// How far into the server's clock the frame is, seconds: where the wind has carried the clouds
    /// by then, and how far their shapes have boiled, the same for every player.
    pub clock: f64,
    /// The scope looked through, if one is: what it sees is drawn into a picture of its own before
    /// the eyes' pass, which a lens (`hud::Fill::Scope`) shows.
    pub scope: Option<Scope>,
}

/// A gun's scope looked through: the camera it sees the world by, at its far end and looking along
/// it with its narrow field of view, and how many times larger than the bare eye it shows things. Far
/// things are drawn in it as finely as the bare eye would see them `zoom` times nearer.
#[derive(Clone, Copy, Debug)]
pub struct Scope {
    pub eye: Eye,
    pub zoom: f32,
}

/// What is laid over both eyes' views, after everything else: what the player is told of their own
/// body with no words. It is drawn by angle from straight ahead, the same in both eyes, so it sits
/// far off and is easy on them. All of it at nothing draws nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Overlay {
    /// The red at the rim of the view, 0 to 1: a hit taken, or the heart beating.
    pub hurt: f32,
    /// One's own blood spattered low in the view, 0 to 1.
    pub blood: f32,
    /// The dark that closes in on the dead, 0 to 1.
    pub wash: f32,
    /// A ghost's pale veil, 0 to 1, and how far it is turned red, 0 to 1, where the ghost may not
    /// take shape.
    pub ghost: f32,
    pub blocked: f32,
    /// The mark of a shot of one's own that landed, 0 to 1, larger and red for one that killed.
    pub marker: f32,
    pub kill: bool,
    /// The way the gun that fired it points, in the world, a unit vector: the mark is where that
    /// meets the view, far off. With none it is in the middle of the view; pointed behind the head,
    /// nowhere.
    pub aim: Option<[f32; 3]>,
    /// A digit shown low in the view: the seconds until the dead rise.
    pub count: Option<u8>,
    /// Arcs towards where harm came from: each the angle clockwise from straight ahead as seen
    /// from above, radians, and how strongly it shows, 0 to 1.
    pub arcs: [[f32; 2]; 6],
}

impl Overlay {
    /// Whether any of it would be seen.
    pub fn shown(&self) -> bool {
        self.hurt > 0.0 || self.blood > 0.0 || self.wash > 0.0 || self.ghost > 0.0 || self.marker > 0.0 || self.count.is_some() || self.arcs.iter().any(|arc| arc[1] > 0.0)
    }
}

/// A gun pointed closer than this to square across the head's look, as the cosine of the angle from
/// it, has the mark of its hits nowhere in the view (`Overlay::aim`).
const MARK_BEHIND: f32 = 0.05;
/// Where a mark is that is nowhere in the view, as tangents of the angle from straight ahead.
const MARK_NOWHERE: f32 = 1e3;

/// The colour of the water round eyes under its surface, linear, lit in the shader as the water's
/// body is: the browser's `MURK` in `render/scene.ts`, 0x1f5f6e.
const MURK: [f32; 3] = [0.0137, 0.1144, 0.1559];
/// How fast the murk thickens, 1/metres: all but 5% of what lies 22 m off is murk, as the
/// browser's fog is all murk at `MURK_FAR`.
const MURK_HAZE: f32 = 0.136;

/// What a frame's shaders read: `Frame` in `shaders/frame.slang`.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct FrameUniform {
    view_proj: [Mat4; 2],
    sky_x: [[f32; 4]; 2],
    sky_y: [[f32; 4]; 2],
    sky_z: [[f32; 4]; 2],
    eye: [[f32; 4]; 2],
    shadow: Mat4,
    towards: [f32; 4],
    light: [f32; 4],
    sky_fill: [f32; 4],
    ground_fill: [f32; 4],
    tint: [f32; 4],
    night: [f32; 4],
    disc: [f32; 4],
    sun: [f32; 4],
    moon: [f32; 4],
    params: [f32; 4],
    origin: [f32; 4],
    origin_rest: [f32; 4],
    puffs: [f32; 4],
    wind: [f32; 4],
    head: [[f32; 4]; 3],
    overlay: [f32; 4],
    overlay_marks: [f32; 4],
    marks_at: [f32; 4],
    arcs: [[f32; 4]; 3],
    map: [f32; 4],
    map_tiles: [f32; 4],
    horizon: [f32; 4],
    murk: [f32; 4],
    lamps: [[f32; 4]; 3 * crate::lamps::LAMPS],
    lamp_count: [f32; 4],
    clouds: [f32; 4],
    cloud_light: [f32; 4],
    cirrus: [f32; 4],
    cloud_work: [f32; 4],
    scope: [f32; 4],
    behind: [[f32; 4]; light::SKY_COLUMNS as usize],
    tree_from: [f32; 4],
}

impl FrameUniform {
    /// Has view `view` of the frame seen by `eye`, whose picture is `height` pixels high.
    fn look(&mut self, view: usize, eye: &Eye, height: u32) {
        let projection = maths::projection(eye.left, eye.right, eye.up, eye.down);
        self.view_proj[view] = maths::mul(&projection, &maths::view(eye.orientation, eye.position));
        let turned = |v: [f32; 3]| {
            let [x, y, z] = maths::rotate(eye.orientation, v);
            [x, y, z, 0.0]
        };
        self.sky_x[view] = turned([(eye.right - eye.left) * 0.5, 0.0, 0.0]);
        self.sky_y[view] = turned([0.0, (eye.up - eye.down) * 0.5, 0.0]);
        self.sky_z[view] = turned([(eye.right + eye.left) * 0.5, (eye.up + eye.down) * 0.5, -1.0]);
        // The fourth is how many pixels high the eye's picture is: a wire is kept a pixel wide.
        self.eye[view] = [eye.position[0], eye.position[1], eye.position[2], height as f32];
    }
}

/// What a scope sees by, for culling: the planes of its view, where its camera is, metres about the
/// frame's origin, and how many times it magnifies.
struct Glass {
    planes: [[f32; 4]; 5],
    eye: [f32; 3],
    zoom: f32,
}

/// Which of the world's map tiles the engine holds (`map::Map`): where the map's tiles are measured
/// from in the world, metres `[x, z]`, how wide a tile is, metres, the column and row of the tile in
/// the middle of the nine kept, and a bit for each layer of the map texture that holds its tile.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MapWindow {
    pub origin: [f64; 2],
    pub tile_metres: f64,
    pub centre: [i32; 2],
    pub ready: u32,
}

/// What a staging buffer is copied into: a layer of the ground's texture or of the map's, or the
/// HUD's atlas.
#[derive(Clone, Copy, Debug)]
enum Upload {
    Ground(u32),
    Map(u32),
    /// A layer of the people's pictures.
    Picture(u32),
    Atlas,
    /// A layer of the strokes of grass (`sward::texels`).
    Sward(u32),
    /// The far shadows (`horizon::Made`).
    Horizon,
    /// The cloud map (`clouds::map`).
    Clouds,
    /// The picture the trees' leaf cards are cut from (`trees::spray`).
    Leaves,
    /// The trees' impostors: their colours (0, `trees::albedo`) or their normals and depths (1, `trees::depth`).
    Impostors(usize),
}

/// How many things `Engine::hidden` can leave out or plain: five kinds, three looks, the far shadows,
/// the lamps, the panes seen through, the clouds and their shadows, the trunks' bark, the meshes' parts,
/// the trees' impostors and their leaves' edges, the shadow map's filter, and the nearest impostors'
/// cut.
pub const HIDDEN: usize = 19;
/// Which of `Engine::hidden` leaves out the far shadows.
pub const NO_FAR: usize = 8;
/// Which of `Engine::hidden` leaves out the lamps' light.
pub const NO_LAMPS: usize = 9;
/// Which of `Engine::hidden` draws the panes seen through as solid, as they were before.
pub const SOLID_PANES: usize = 10;
/// Which of `Engine::hidden` leaves out the clouds and all their work, and which only their shadows
/// on the ground.
pub const NO_CLOUDS: usize = 11;
pub const NO_CLOUD_SHADE: usize = 12;
/// Which of `Engine::hidden` leaves the trunks plain, without their bark.
pub const PLAIN_BARK: usize = 13;
/// What is added to how near a part is for each layer it is above the lowest, metres: more than
/// anything drawn is far, so the draws go by their layers first and then the nearest first.
const LAYER_APART: f32 = 1e5;
/// Which of `Engine::hidden` draws every mesh whole, none by its parts.
pub const WHOLE: usize = 14;
/// Which of `Engine::hidden` leaves out the trees' impostors, so no tree is drawn past where its solid ends.
pub const NO_IMPOSTORS: usize = 15;
/// Which of `Engine::hidden` leaves out the edges of the trees' leaves, so only what is solid of a
/// tree is drawn.
pub const NO_EDGES: usize = 16;
/// Which of `Engine::hidden` reads the shadow map once a pixel, its edges a texel wide.
pub const SHARP_SHADOWS: usize = 17;
/// Which of `Engine::hidden` draws the nearest impostors solid to their outlines, as those further
/// off are, and not cut to their trees pixel by pixel.
pub const NO_CUT: usize = 18;

/// What one frame in flight owns.
struct FrameSlot {
    command: vk::CommandBuffer,
    fence: vk::Fence,
    set: vk::DescriptorSet,
    uniform: Buffer,
    /// What the scope's pass reads in place of them: the same frame seen by the scope's camera.
    scope_set: vk::DescriptorSet,
    scope_uniform: Buffer,
    /// Each draw's place (`draws` in `shaders/frame.slang`).
    draws: Buffer,
    /// The lists of indirect commands, `MAX_DRAWS` each.
    indirect: Buffer,
    /// The trees this frame draws, as their places in the trees' buffer (`order` in `shaders/frame.slang`): a
    /// draw's instances are a stretch of it. Those the eyes see, then those a scope sees, then those
    /// that cast shadows.
    order: Buffer,
    /// The bodies this frame draws (`bodies` in `shaders/frame.slang`), four rows of four floats each: where its
    /// shape's origin is about the frame's, how it is turned, its finish and its scars. Those the eyes see, a stretch a
    /// shape, then those that cast shadows, then the parts of figures likewise, each with where its
    /// pose starts in `joints`.
    bodies: Buffer,
    /// The poses of the figures this frame draws (`joints` in `shaders/frame.slang`), a 3 × 4 matrix a joint.
    joints: Buffer,
    /// The particles this frame draws (`drawn` in `shaders/frame.slang`), as their places in the particles'
    /// buffer, the furthest first.
    puffs: Buffer,
    /// The marks on the bodies this frame draws (`scars` in `shaders/frame.slang`).
    scars: Buffer,
    /// The lines of the panels this frame draws (`marks` in `shaders/frame.slang`).
    marks: Buffer,
    /// The marks on the ground this frame draws (`ruts` in `shaders/frame.slang`).
    ruts: Buffer,
    /// The tracers this frame draws (`streaks` in `shaders/frame.slang`).
    streaks: Buffer,
    /// Whether its timestamps have been written and can be read back.
    timed: bool,
    /// Staging buffers its uploads read, freed when the GPU is done with it.
    spent: Vec<Buffer>,
}

/// What the eyes are drawn into: the attachments that stay in the tile, and a framebuffer for each of
/// the swapchain's images.
pub struct Target {
    pub extent: vk::Extent2D,
    colour: Image,
    depth: Image,
    framebuffers: Vec<vk::Framebuffer>,
}

impl Target {
    /// The eyes' pass's framebuffers, one for each of the swapchain's images.
    pub fn framebuffers(&self) -> &[vk::Framebuffer] {
        &self.framebuffers
    }
}

/// How long the GPU spent on a frame's passes, milliseconds: the scope's is next to nothing in a
/// frame with no scope.
#[derive(Clone, Copy, Debug, Default)]
pub struct Times {
    pub shadow: f32,
    pub scope: f32,
    pub eyes: f32,
}

impl Times {
    /// All of the frame.
    pub fn whole(&self) -> f32 {
        self.shadow + self.scope + self.eyes
    }
}

/// The pipelines that draw the world into one pass: the eyes', and a scope's.
struct Looks {
    terrain: vk::Pipeline,
    buildings: vk::Pipeline,
    ribbons: vk::Pipeline,
    strung: vk::Pipeline,
    water: vk::Pipeline,
    glass: vk::Pipeline,
    sky: vk::Pipeline,
    ruts: vk::Pipeline,
    trees: vk::Pipeline,
    impostors: vk::Pipeline,
    /// The nearest impostors, cut to their trees pixel by pixel.
    cut_impostors: vk::Pipeline,
    /// The edges of the trees' leaves, over what is solid.
    leaf_edges: vk::Pipeline,
    rocks: vk::Pipeline,
    streaks: vk::Pipeline,
    particles: vk::Pipeline,
    bodies: vk::Pipeline,
    /// The bodies seen through (`Finish::clear`), with the same shaders laid over what is behind.
    panes: vk::Pipeline,
    figures: vk::Pipeline,
}

impl Looks {
    /// Makes them for `pass`, which draws `samples` a pixel.
    fn new(d: &ash::Device, pass: vk::RenderPass, layout: vk::PipelineLayout, samples: vk::SampleCountFlags) -> Result<Self> {
        let lit = |vertex, fragment| Pipeline { pass, layout, vertex, fragment: Some(fragment), samples, meshes: true, skinned: false, extra: false, cull: vk::CullModeFlags::BACK, depth_write: true, depth_compare: vk::CompareOp::GREATER, bias: None, blend: Blend::Solid };
        Ok(Self {
            terrain: lit(shader!("terrain_vs"), shader!("terrain_fs")).make(d)?,
            buildings: Pipeline { extra: true, ..lit(shader!("wall_vs"), shader!("wall_fs")) }.make(d)?,
            // A ribbon's worn edge is laid over by its alpha, not discarded, so the GPU tests its depth
            // before shading it. It still writes its depth, which keeps the layers in their order by height.
            ribbons: Pipeline { extra: true, blend: Blend::Over, ..lit(shader!("ribbon_vs"), shader!("ribbon_fs")) }.make(d)?,
            glass: Pipeline { cull: vk::CullModeFlags::NONE, depth_write: false, blend: Blend::Over, ..lit(shader!("glass_vs"), shader!("glass_fs")) }.make(d)?,
            strung: Pipeline { extra: true, cull: vk::CullModeFlags::NONE, depth_write: false, blend: Blend::Over, ..lit(shader!("strung_vs"), shader!("strung_fs")) }.make(d)?,
            // Water is seen from either side, and hides nothing: it is laid over what was drawn.
            water: Pipeline { cull: vk::CullModeFlags::NONE, depth_write: false, blend: Blend::Over, ..lit(shader!("water_vs"), shader!("water_fs")) }.make(d)?,
            // The sky is drawn at the far end of depth, where nothing was drawn before it.
            sky: Pipeline { meshes: false, cull: vk::CullModeFlags::NONE, depth_write: false, depth_compare: vk::CompareOp::GREATER_OR_EQUAL, ..lit(shader!("sky_vs"), shader!("sky_fs")) }.make(d)?,
            // The ruts make their own corners and lie on the ground, which hides them from below
            // and from behind, and hide nothing themselves.
            ruts: Pipeline { meshes: false, cull: vk::CullModeFlags::NONE, depth_write: false, blend: Blend::Over, ..lit(shader!("rut_vs"), shader!("rut_fs")) }.make(d)?,
            // A trunk's vertex has its girth and a leaf card's its place on the leaves' picture
            // (`trees::solid`); a card is seen from both its sides. Nothing of a tree is discarded: its
            // cards and its impostor are cut to their outlines in triangles.
            trees: Pipeline { extra: true, cull: vk::CullModeFlags::NONE, ..lit(shader!("tree_vs"), shader!("tree_fs")) }.make(d)?,
            // An impostor's corners say which of its outline's they are (`trees::impostor`). It is solid
            // to its outline, which the pass's samples smooth, so the GPU drops what is behind a
            // nearer tree before shading it.
            impostors: Pipeline { extra: true, cull: vk::CullModeFlags::NONE, ..lit(shader!("impostor_vs"), shader!("impostor_fs")) }.make(d)?,
            // One of the nearest impostors covers as much of a pixel as its picture's outline says, as
            // a leaf's edge does, and writes its depth.
            cut_impostors: Pipeline { extra: true, cull: vk::CullModeFlags::NONE, blend: Blend::Covered, ..lit(shader!("impostor_vs"), shader!("impostor_cut_fs")) }.make(d)?,
            // The edges cover as much of a pixel as the picture's outlines say and discard nothing: so
            // the GPU still drops them behind what is solid before shading them. They write their depth,
            // or which of two trees' leaves were in front would go by the order they are drawn in.
            leaf_edges: Pipeline { extra: true, cull: vk::CullModeFlags::NONE, blend: Blend::Covered, ..lit(shader!("tree_vs"), shader!("tree_edge_fs")) }.make(d)?,
            // A rock is placed as a tree is, and takes shadows as a building does.
            rocks: Pipeline { extra: true, ..lit(shader!("rock_vs"), shader!("building_fs")) }.make(d)?,
            // A tracer makes its own corners, faces the eye and adds its light.
            streaks: Pipeline { meshes: false, cull: vk::CullModeFlags::NONE, depth_write: false, blend: Blend::Multiplied, ..lit(shader!("streak_vs"), shader!("streak_fs")) }.make(d)?,
            // The particles make their own corners, face the eye whichever side that is, and hide nothing.
            particles: Pipeline { meshes: false, cull: vk::CullModeFlags::NONE, depth_write: false, blend: Blend::Multiplied, ..lit(shader!("particle_vs"), shader!("particle_fs")) }.make(d)?,
            // A body's vertex may name the picture it is painted from (`models::PICTURED`).
            bodies: Pipeline { extra: true, ..lit(shader!("body_vs"), shader!("hull_fs")) }.make(d)?,
            // Panes are seen from either side, through the vehicle, and hide nothing.
            panes: Pipeline { extra: true, cull: vk::CullModeFlags::NONE, depth_write: false, blend: Blend::Over, ..lit(shader!("body_vs"), shader!("hull_fs")) }.make(d)?,
            figures: Pipeline { skinned: true, ..lit(shader!("figure_vs"), shader!("figure_fs")) }.make(d)?,
        })
    }

    /// Every one of them, to be destroyed.
    fn all(&self) -> [vk::Pipeline; 18] {
        [self.cut_impostors, self.leaf_edges, self.terrain, self.buildings, self.ribbons, self.strung, self.water, self.glass, self.sky, self.ruts, self.trees, self.impostors, self.rocks, self.streaks, self.particles, self.bodies, self.panes, self.figures]
    }
}

/// What a scope's pass is drawn into: the picture a lens shows, the attachments that stay in the
/// tile, and their framebuffer.
struct Lens {
    picture: Image,
    colour: Image,
    depth: Image,
    frame: vk::Framebuffer,
}

/// What the last frame recorded drew.
#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    /// Meshes drawn for the eyes, and into the shadow map.
    pub draws: u32,
    pub casters: u32,
    /// Triangles sent to the eyes' pass (once, for both eyes) and to the shadow map.
    pub triangles: u32,
    pub shadow_triangles: u32,
    /// The eyes' triangles by what they are: the ground, the buildings, what is draped on the ground,
    /// the water and the trees.
    pub of: [u32; 5],
    /// The bodies the eyes see. Their triangles are in `triangles` and in none of `of`.
    pub bodies: u32,
    /// The parts of figures the eyes see, counted as bodies are.
    pub figures: u32,
    /// The particles drawn.
    pub particles: u32,
    /// Triangles sent to the scope's pass, nought in a frame with no scope.
    pub scoped: u32,
    /// The lines of panels drawn.
    pub marks: u32,
    /// The quads of tyre marks drawn.
    pub ruts: u32,
    /// The tracers drawn.
    pub streaks: u32,
}

/// The engine.
pub struct Engine {
    pub gpu: Gpu,
    config: Config,
    pub eyes_pass: vk::RenderPass,
    shadow_pass: vk::RenderPass,
    scope_pass: vk::RenderPass,
    set_layout: vk::DescriptorSetLayout,
    layout: vk::PipelineLayout,
    pool: vk::DescriptorPool,
    /// What draws the world for the eyes, and for a scope.
    looks: Looks,
    scope_looks: Looks,
    lens: Lens,
    overlay: vk::Pipeline,
    hud: vk::Pipeline,
    /// The marks the frame being made draws, kept between frames.
    hud_marks: Vec<Mark>,
    /// The marks tyres and tracks leave on the ground: mark them here, and tell it how time passes.
    pub ruts: Ruts,
    /// The quads of them the frame being made draws, kept between frames.
    rut_records: Vec<ruts::Record>,
    /// The light behind the rounds in the air: add each one's every frame.
    pub streaks: Streaks,
    /// Those the frame being made draws, kept between frames.
    streak_records: Vec<streaks::Record>,
    caster: vk::Pipeline,
    tree_caster: vk::Pipeline,
    body_caster: vk::Pipeline,
    figure_caster: vk::Pipeline,
    /// Every particle's record (`particles` in `shaders/frame.slang`), written once when it is born.
    particle_buffer: Buffer,
    /// The particles: spawn them here, and tell it how time passes. The frame draws them.
    pub particles: Pool,
    /// The slots of the particles the frame being made draws, kept between frames.
    particle_order: Vec<u32>,
    /// The skinned shapes figures are drawn as, their vertices and indices in two buffers of their
    /// own (a figure's vertex is longer than the arena's), and how much of each is taken.
    figure_shapes: Vec<FigureShape>,
    figure_vertices: Buffer,
    figure_indices: Buffer,
    figure_used: (u32, u32),
    /// The shapes bodies are drawn as, which stay for as long as the engine does.
    shapes: Vec<Option<Shape>>,
    /// Places in `shapes` let go, to be given to the next shape kept.
    shape_vacant: Vec<u32>,
    /// Each kind's shape in the arena at each level; `None` for a kind that is not a tree.
    tree_shapes: Vec<Option<[Slot; trees::LEVELS]>>,
    /// Every tree in the scene (`trees` in `shaders/frame.slang`), a grove a stretch of it.
    tree_buffer: Buffer,
    tree_ranges: Ranges,
    /// Stretches of removed groves and the frame that last drew them.
    tree_retired: Vec<(u64, u32, u32)>,
    groves: Vec<Option<Grove>>,
    grove_vacant: Vec<u32>,
    arena: Arena,
    ground: Image,
    ground_sampler: vk::Sampler,
    /// The HUD's atlas of letters and icons (`hud::atlas`), and the map's nine tiles round the player.
    atlas: Image,
    /// The strokes of grass (`sward`), a layer each.
    sward: Image,
    /// The picture the trees' leaf cards are cut from, and their impostors' atlas: its colours and
    /// coverage, and its normals and depths (`trees`).
    leaves: Image,
    /// The outline of the tree in each of the impostors' pictures (`trees::outlines`).
    outlines: Buffer,
    impostors: [Image; 2],
    map_tiles: Image,
    /// The pictures the people and the painted vehicles are painted from, `PICTURE_LAYERS` of them.
    pictures: Image,
    /// The far shadows (`horizon`), and where the one it holds lies: its middle in the world, metres
    /// x and z, and the height its red channel counts up from, metres; `None` until one is handed over.
    horizon: Image,
    horizon_at: Option<([f64; 2], f64)>,
    /// Towards what lit the last frame drawn, from which the far shadows are cast.
    towards: [f32; 3],
    /// Which map tiles it holds, once a map follows the player (`map::Map::follow`).
    pub map: Option<MapWindow>,
    /// Whether the ground's, the map's and the atlas's textures have been put in the layout they are
    /// read in.
    images_ready: bool,
    /// The layers of the ground texture no tile holds.
    ground_free: Vec<u32>,
    /// Texels handed over and not yet copied in: where they go, and the staging buffer that holds them.
    uploads: Vec<(Upload, Buffer)>,
    shadow: Image,
    shadow_frame: vk::Framebuffer,
    shadow_sampler: vk::Sampler,
    /// The sky at each step of the day (`light::SKY`), and what it is copied from in the first frame.
    day: Image,
    day_sampler: vk::Sampler,
    day_staging: Option<Buffer>,
    /// The clouds' map, field and panorama, and the compute work that makes them.
    clouds: clouds::Gear,
    /// The trunks' barks, worked out when the first frame is drawn.
    bark: bark::Gear,
    commands: vk::CommandPool,
    queries: vk::QueryPool,
    frames: Vec<FrameSlot>,
    /// The slot the frame being made uses, and how many frames have been submitted.
    slot: usize,
    frame: u64,
    meshes: Vec<Option<Mesh>>,
    vacant: Vec<u32>,
    pub stats: Stats,
    /// Kinds left out of the eyes' pass, in the order of `Stats::of`, and trees out of the shadow map
    /// too: to measure what a kind costs, with it and without in turn. The last three are not kinds
    /// but looks left plain: the patterns on walls and roofs with the glass's mirror, the roads'
    /// asphalt and worn paths, and the strokes of grass. The ninth leaves out the far shadows
    /// (`NO_FAR`), as there were none.
    pub hidden: [bool; HIDDEN],
    /// The part of the eyes' image each eye is drawn into, when both are drawn with one field of
    /// view in a wider image and each sees only its own part of it; none when each eye has the whole
    /// image. The device must then have `VK_QCOM_multiview_per_view_render_areas` on, by which the
    /// headset's GPU leaves each eye's unseen tiles undrawn.
    pub view_areas: Option<[vk::Rect2D; 2]>,
}

impl Engine {
    /// Builds everything on `gpu`.
    ///
    /// # Safety
    ///
    /// The device must have `gpu::core` and `gpu::features()` turned on, and the fragment density map
    /// when `config.foveated`.
    pub unsafe fn new(gpu: Gpu, config: Config) -> Result<Self> {
        unsafe {
            let d = &gpu.device;
            let eyes_pass = passes::eyes_pass(d, config.samples, config.foveated)?;
            let shadow_pass = passes::shadow_pass(d)?;
            let scope_pass = passes::scope_pass(d, passes::SAMPLES)?;

            // The clouds' compute work reads the frame's set too.
            let stages = vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT | vk::ShaderStageFlags::COMPUTE;
            let binding = |binding: u32, ty: vk::DescriptorType| vk::DescriptorSetLayoutBinding::default().binding(binding).descriptor_type(ty).descriptor_count(1).stage_flags(stages);
            let set_layout = d.create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default().bindings(&[
                    binding(0, vk::DescriptorType::UNIFORM_BUFFER),
                    binding(1, vk::DescriptorType::STORAGE_BUFFER),
                    binding(2, vk::DescriptorType::SAMPLED_IMAGE),
                    binding(3, vk::DescriptorType::SAMPLER),
                    binding(4, vk::DescriptorType::SAMPLED_IMAGE),
                    binding(5, vk::DescriptorType::SAMPLER),
                    binding(6, vk::DescriptorType::SAMPLED_IMAGE),
                    binding(7, vk::DescriptorType::SAMPLER),
                    binding(8, vk::DescriptorType::STORAGE_BUFFER),
                    binding(9, vk::DescriptorType::STORAGE_BUFFER),
                    binding(10, vk::DescriptorType::STORAGE_BUFFER),
                    binding(11, vk::DescriptorType::STORAGE_BUFFER),
                    binding(12, vk::DescriptorType::STORAGE_BUFFER),
                    binding(13, vk::DescriptorType::STORAGE_BUFFER),
                    binding(14, vk::DescriptorType::STORAGE_BUFFER),
                    binding(15, vk::DescriptorType::STORAGE_BUFFER),
                    binding(16, vk::DescriptorType::SAMPLED_IMAGE),
                    binding(17, vk::DescriptorType::SAMPLED_IMAGE),
                    binding(18, vk::DescriptorType::SAMPLED_IMAGE),
                    binding(19, vk::DescriptorType::SAMPLED_IMAGE),
                    binding(20, vk::DescriptorType::SAMPLER),
                    binding(21, vk::DescriptorType::SAMPLED_IMAGE),
                    binding(22, vk::DescriptorType::STORAGE_BUFFER),
                    binding(23, vk::DescriptorType::STORAGE_BUFFER),
                    binding(24, vk::DescriptorType::SAMPLED_IMAGE),
                    binding(25, vk::DescriptorType::SAMPLED_IMAGE),
                    binding(26, vk::DescriptorType::SAMPLED_IMAGE),
                    binding(27, vk::DescriptorType::SAMPLED_IMAGE),
                    binding(28, vk::DescriptorType::SAMPLED_IMAGE),
                    binding(29, vk::DescriptorType::SAMPLED_IMAGE),
                    binding(30, vk::DescriptorType::SAMPLED_IMAGE),
                    binding(31, vk::DescriptorType::STORAGE_BUFFER),
                ]),
                None,
            )?;
            let layout = d.create_pipeline_layout(&vk::PipelineLayoutCreateInfo::default().set_layouts(&[set_layout]), None)?;
            let lit = |vertex, fragment| Pipeline { pass: eyes_pass, layout, vertex, fragment: Some(fragment), samples: config.samples, meshes: true, skinned: false, extra: false, cull: vk::CullModeFlags::BACK, depth_write: true, depth_compare: vk::CompareOp::GREATER, bias: None, blend: Blend::Solid };
            let looks = Looks::new(d, eyes_pass, layout, config.samples)?;
            let scope_looks = Looks::new(d, scope_pass, layout, passes::SAMPLES)?;
            // The overlay is laid over everything, whatever is in the depth.
            let overlay = Pipeline { meshes: false, cull: vk::CullModeFlags::NONE, depth_write: false, depth_compare: vk::CompareOp::ALWAYS, blend: Blend::Over, ..lit(shader!("overlay_vs"), shader!("overlay_fs")) }.make(d)?;
            // The panels' lines make their own corners and are hidden by what is in front of them,
            // but hide nothing: they are drawn last but for the overlay, in the order they are given.
            let hud = Pipeline { meshes: false, cull: vk::CullModeFlags::NONE, depth_write: false, blend: Blend::Over, ..lit(shader!("hud_vs"), shader!("hud_fs")) }.make(d)?;
            let particle_buffer = gpu.buffer((CAPACITY * size_of::<Record>()) as u64, vk::BufferUsageFlags::STORAGE_BUFFER)?;
            let casting = Pipeline {
                pass: shadow_pass,
                layout,
                vertex: shader!("shadow_vs"),
                fragment: None,
                samples: vk::SampleCountFlags::TYPE_1,
                meshes: true,
                skinned: false,
                extra: false,
                cull: vk::CullModeFlags::NONE,
                depth_write: true,
                depth_compare: vk::CompareOp::LESS,
                bias: Some((2.0, 2.5)),
                blend: Blend::Solid,
            };
            let caster = casting.make(d)?;
            let body_caster = Pipeline { vertex: shader!("body_shadow_vs"), ..casting }.make(d)?;
            let figure_caster = Pipeline { vertex: shader!("figure_shadow_vs"), skinned: true, ..casting }.make(d)?;
            let figure_vertices = gpu.buffer((FIGURE_VERTICES * size_of::<FigureVertex>()) as u64, vk::BufferUsageFlags::VERTEX_BUFFER)?;
            let figure_indices = gpu.buffer((FIGURE_INDICES * 4) as u64, vk::BufferUsageFlags::INDEX_BUFFER)?;
            // A tree casts by the side of it away from the sun: its shape is closed, so its shadow
            // on the ground is the same by either side.
            let tree_caster = Pipeline { vertex: shader!("tree_shadow_vs"), cull: vk::CullModeFlags::FRONT, ..casting }.make(d)?;

            let mut arena = Arena::new(&gpu, config.vertices, config.indices)?;
            // Every kind of tree at every level, once: a tree drawn is one of them.
            let mut tree_shapes = Vec::new();
            for kind in 0..trees::SHAPES {
                let levels: Vec<Slot> = (0..trees::LEVELS).filter_map(|level| trees::shape(kind as u8, level)).map(|shape| arena.put(&shape.vertices, &shape.indices)).collect::<Result<_>>()?;
                tree_shapes.push(<[Slot; trees::LEVELS]>::try_from(levels).ok());
            }
            let tree_buffer = gpu.buffer(u64::from(MAX_TREES) * size_of::<Tree>() as u64, vk::BufferUsageFlags::STORAGE_BUFFER)?;

            let levels = mip_sizes(config.ground_side).len() as u32;
            let ground = gpu.image(
                &vk::ImageCreateInfo::default()
                    .image_type(vk::ImageType::TYPE_2D)
                    .format(vk::Format::R8G8B8A8_SRGB)
                    .extent(vk::Extent3D { width: config.ground_side, height: config.ground_side, depth: 1 })
                    .mip_levels(levels)
                    .array_layers(GROUND_LAYERS)
                    .samples(vk::SampleCountFlags::TYPE_1)
                    .usage(vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST),
                false,
                vk::ImageViewType::TYPE_2D_ARRAY,
                vk::ImageAspectFlags::COLOR,
            )?;
            let ground_sampler = d.create_sampler(
                &vk::SamplerCreateInfo::default()
                    .mag_filter(vk::Filter::LINEAR)
                    .min_filter(vk::Filter::LINEAR)
                    .mipmap_mode(vk::SamplerMipmapMode::LINEAR)
                    .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                    .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                    .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                    .max_lod(vk::LOD_CLAMP_NONE),
                None,
            )?;

            // The HUD's atlas: its distances are not colours, so it is read as it is stored.
            let atlas_table = crate::hud::atlas();
            let atlas = gpu.image(
                &vk::ImageCreateInfo::default()
                    .image_type(vk::ImageType::TYPE_2D)
                    .format(vk::Format::R8G8B8A8_UNORM)
                    .extent(vk::Extent3D { width: atlas_table.width, height: atlas_table.height, depth: 1 })
                    .mip_levels(ATLAS_LEVELS)
                    .array_layers(1)
                    .samples(vk::SampleCountFlags::TYPE_1)
                    .usage(vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST),
                false,
                vk::ImageViewType::TYPE_2D,
                vk::ImageAspectFlags::COLOR,
            )?;
            let sward = gpu.image(
                &vk::ImageCreateInfo::default()
                    .image_type(vk::ImageType::TYPE_2D)
                    .format(vk::Format::R8G8B8A8_UNORM)
                    .extent(vk::Extent3D { width: sward::SIDE, height: sward::SIDE, depth: 1 })
                    .mip_levels(mip_sizes(sward::SIDE).len() as u32)
                    .array_layers(sward::LAYERS)
                    .samples(vk::SampleCountFlags::TYPE_1)
                    .usage(vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST),
                false,
                vk::ImageViewType::TYPE_2D_ARRAY,
                vk::ImageAspectFlags::COLOR,
            )?;
            let mut sward_stagings = Vec::new();
            for layer in 0..sward::LAYERS {
                let texels = sward::texels(layer as usize);
                let staging = gpu.buffer(texels.len() as u64, vk::BufferUsageFlags::TRANSFER_SRC)?;
                std::ptr::copy_nonoverlapping(texels.as_ptr(), staging.mapped, texels.len());
                sward_stagings.push((Upload::Sward(layer), staging));
            }
            // The trees' pictures, as the browser's code made them. The impostors' colours are sRGB.
            let flat = |format: vk::Format, width: u32, height: u32, levels: u32| {
                gpu.image(
                    &vk::ImageCreateInfo::default()
                        .image_type(vk::ImageType::TYPE_2D)
                        .format(format)
                        .extent(vk::Extent3D { width, height, depth: 1 })
                        .mip_levels(levels)
                        .array_layers(1)
                        .samples(vk::SampleCountFlags::TYPE_1)
                        .usage(vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST),
                    false,
                    vk::ImageViewType::TYPE_2D,
                    vk::ImageAspectFlags::COLOR,
                )
            };
            let leaves = flat(vk::Format::R8G8B8A8_UNORM, trees::SPRAY_WIDTH, trees::SPRAY_PX, trees::SPRAY_LEVELS)?;
            let impostors = [flat(vk::Format::R8G8B8A8_SRGB, trees::ATLAS_PX, trees::ATLAS_PX, trees::ATLAS_LEVELS)?, flat(vk::Format::R8G8B8A8_UNORM, trees::ATLAS_PX, trees::ATLAS_PX, trees::ATLAS_LEVELS)?];
            let mut tree_stagings = Vec::new();
            let albedo = trees::albedo();
            // The outline of the tree in each of the impostors' pictures, which their corners are put on.
            let corners = trees::outlines(&albedo);
            let outlines = gpu.buffer(size_of_val(corners.as_slice()) as u64, vk::BufferUsageFlags::STORAGE_BUFFER)?;
            std::ptr::copy_nonoverlapping(corners.as_ptr().cast::<u8>(), outlines.mapped, size_of_val(corners.as_slice()));
            for (upload, texels) in [(Upload::Leaves, trees::spray()), (Upload::Impostors(0), albedo), (Upload::Impostors(1), trees::depth())] {
                let staging = gpu.buffer(texels.len() as u64, vk::BufferUsageFlags::TRANSFER_SRC)?;
                std::ptr::copy_nonoverlapping(texels.as_ptr(), staging.mapped, texels.len());
                tree_stagings.push((upload, staging));
            }
            let atlas_texels = crate::hud::atlas_texels();
            let atlas_staging = gpu.buffer(atlas_texels.len() as u64, vk::BufferUsageFlags::TRANSFER_SRC)?;
            std::ptr::copy_nonoverlapping(atlas_texels.as_ptr(), atlas_staging.mapped, atlas_texels.len());
            let pictures = gpu.image(
                &vk::ImageCreateInfo::default()
                    .image_type(vk::ImageType::TYPE_2D)
                    .format(vk::Format::R8G8B8A8_SRGB)
                    .extent(vk::Extent3D { width: models::PICTURE_SIDE, height: models::PICTURE_SIDE, depth: 1 })
                    .mip_levels(mip_sizes(models::PICTURE_SIDE).len() as u32)
                    .array_layers(PICTURE_LAYERS)
                    .samples(vk::SampleCountFlags::TYPE_1)
                    .usage(vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST),
                false,
                vk::ImageViewType::TYPE_2D_ARRAY,
                vk::ImageAspectFlags::COLOR,
            )?;
            let map_tiles = gpu.image(
                &vk::ImageCreateInfo::default()
                    .image_type(vk::ImageType::TYPE_2D)
                    .format(vk::Format::R8G8B8A8_SRGB)
                    .extent(vk::Extent3D { width: map::TILE_PX, height: map::TILE_PX, depth: 1 })
                    .mip_levels(mip_sizes(map::TILE_PX).len() as u32)
                    .array_layers(map::LAYERS)
                    .samples(vk::SampleCountFlags::TYPE_1)
                    .usage(vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST),
                false,
                vk::ImageViewType::TYPE_2D_ARRAY,
                vk::ImageAspectFlags::COLOR,
            )?;

            let horizon = gpu.image(
                &vk::ImageCreateInfo::default()
                    .image_type(vk::ImageType::TYPE_2D)
                    .format(vk::Format::R16G16_UINT)
                    .extent(vk::Extent3D { width: horizon::SIDE, height: horizon::SIDE, depth: 1 })
                    .mip_levels(1)
                    .array_layers(1)
                    .samples(vk::SampleCountFlags::TYPE_1)
                    .usage(vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST),
                false,
                vk::ImageViewType::TYPE_2D,
                vk::ImageAspectFlags::COLOR,
            )?;

            let shadow = gpu.image(
                &vk::ImageCreateInfo::default()
                    .image_type(vk::ImageType::TYPE_2D)
                    .format(SHADOW_FORMAT)
                    .extent(vk::Extent3D { width: SHADOW_SIZE, height: SHADOW_SIZE, depth: 1 })
                    .mip_levels(1)
                    .array_layers(1)
                    .samples(vk::SampleCountFlags::TYPE_1)
                    .usage(vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT | vk::ImageUsageFlags::SAMPLED),
                false,
                vk::ImageViewType::TYPE_2D,
                vk::ImageAspectFlags::DEPTH,
            )?;
            let shadow_frame = d.create_framebuffer(&vk::FramebufferCreateInfo::default().render_pass(shadow_pass).attachments(&[shadow.view]).width(SHADOW_SIZE).height(SHADOW_SIZE).layers(1), None)?;
            // Four texels are compared and blended in one read; past the map's edge the sun shines.
            let shadow_sampler = d.create_sampler(
                &vk::SamplerCreateInfo::default()
                    .mag_filter(vk::Filter::LINEAR)
                    .min_filter(vk::Filter::LINEAR)
                    .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_BORDER)
                    .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_BORDER)
                    .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_BORDER)
                    .border_color(vk::BorderColor::FLOAT_OPAQUE_WHITE)
                    .compare_enable(true)
                    .compare_op(vk::CompareOp::LESS_OR_EQUAL),
                None,
            )?;

            // A scope's picture, and the colour and depth it is drawn in, which stay in the tile.
            let lens_image = |format: vk::Format, samples: vk::SampleCountFlags, usage: vk::ImageUsageFlags, aspect: vk::ImageAspectFlags| {
                gpu.image(
                    &vk::ImageCreateInfo::default()
                        .image_type(vk::ImageType::TYPE_2D)
                        .format(format)
                        .extent(vk::Extent3D { width: SCOPE_SIZE, height: SCOPE_SIZE, depth: 1 })
                        .mip_levels(1)
                        .array_layers(1)
                        .samples(samples)
                        .usage(usage),
                    usage.contains(vk::ImageUsageFlags::TRANSIENT_ATTACHMENT),
                    vk::ImageViewType::TYPE_2D,
                    aspect,
                )
            };
            let lens_picture = lens_image(COLOUR_FORMAT, vk::SampleCountFlags::TYPE_1, vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::SAMPLED, vk::ImageAspectFlags::COLOR)?;
            let lens_colour = lens_image(COLOUR_FORMAT, passes::SAMPLES, vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::TRANSIENT_ATTACHMENT, vk::ImageAspectFlags::COLOR)?;
            let lens_depth = lens_image(DEPTH_FORMAT, passes::SAMPLES, vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT | vk::ImageUsageFlags::TRANSIENT_ATTACHMENT, vk::ImageAspectFlags::DEPTH)?;
            let lens_frame = d.create_framebuffer(&vk::FramebufferCreateInfo::default().render_pass(scope_pass).attachments(&[lens_colour.view, lens_depth.view, lens_picture.view]).width(SCOPE_SIZE).height(SCOPE_SIZE).layers(1), None)?;
            let lens = Lens { picture: lens_picture, colour: lens_colour, depth: lens_depth, frame: lens_frame };

            // The baked day's skies, one behind the other in a volume, so a read between two steps of the
            // day blends them. Along the day it wraps: midnight follows the last step.
            let day = gpu.image(
                &vk::ImageCreateInfo::default()
                    .image_type(vk::ImageType::TYPE_3D)
                    .format(vk::Format::R16G16B16A16_SFLOAT)
                    .extent(vk::Extent3D { width: light::SKY_COLUMNS, height: light::SKY_ROWS, depth: light::STEPS as u32 })
                    .mip_levels(1)
                    .array_layers(1)
                    .samples(vk::SampleCountFlags::TYPE_1)
                    .usage(vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST),
                false,
                vk::ImageViewType::TYPE_3D,
                vk::ImageAspectFlags::COLOR,
            )?;
            let day_staging = gpu.buffer(light::SKY.len() as u64, vk::BufferUsageFlags::TRANSFER_SRC)?;
            std::ptr::copy_nonoverlapping(light::SKY.as_ptr(), day_staging.mapped, light::SKY.len());
            let day_sampler = d.create_sampler(
                &vk::SamplerCreateInfo::default()
                    .mag_filter(vk::Filter::LINEAR)
                    .min_filter(vk::Filter::LINEAR)
                    .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                    .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                    .address_mode_w(vk::SamplerAddressMode::REPEAT),
                None,
            )?;

            let n = IN_FLIGHT as u32;
            let pool = d.create_descriptor_pool(
                // Two sets a frame in flight, the eyes' and the scope's, and the one the clouds' compute
                // work has to itself.
                &vk::DescriptorPoolCreateInfo::default().max_sets(2 * n + 2).pool_sizes(&[
                    vk::DescriptorPoolSize { ty: vk::DescriptorType::UNIFORM_BUFFER, descriptor_count: 2 * n },
                    vk::DescriptorPoolSize { ty: vk::DescriptorType::STORAGE_BUFFER, descriptor_count: 12 * 2 * n },
                    vk::DescriptorPoolSize { ty: vk::DescriptorType::SAMPLED_IMAGE, descriptor_count: 15 * 2 * n + 1 },
                    vk::DescriptorPoolSize { ty: vk::DescriptorType::SAMPLER, descriptor_count: 4 * 2 * n },
                    vk::DescriptorPoolSize { ty: vk::DescriptorType::STORAGE_IMAGE, descriptor_count: 6 },
                ]),
                None,
            )?;
            let (clouds, cloud_staging) = clouds::Gear::new(&gpu, set_layout, pool)?;
            let bark = bark::Gear::new(&gpu, pool)?;
            let commands = d.create_command_pool(
                &vk::CommandPoolCreateInfo::default().queue_family_index(gpu.queue_family).flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER | vk::CommandPoolCreateFlags::TRANSIENT),
                None,
            )?;
            let buffers = d.allocate_command_buffers(&vk::CommandBufferAllocateInfo::default().command_pool(commands).command_buffer_count(n))?;
            let sets = d.allocate_descriptor_sets(&vk::DescriptorSetAllocateInfo::default().descriptor_pool(pool).set_layouts(&[set_layout; IN_FLIGHT]))?;
            let scope_sets = d.allocate_descriptor_sets(&vk::DescriptorSetAllocateInfo::default().descriptor_pool(pool).set_layouts(&[set_layout; IN_FLIGHT]))?;
            let queries = d.create_query_pool(&vk::QueryPoolCreateInfo::default().query_type(vk::QueryType::TIMESTAMP).query_count(STAMPS * n), None)?;

            let mut frames = Vec::new();
            for ((command, set), scope_set) in buffers.into_iter().zip(sets).zip(scope_sets) {
                let uniform = gpu.buffer(size_of::<FrameUniform>() as u64, vk::BufferUsageFlags::UNIFORM_BUFFER)?;
                let scope_uniform = gpu.buffer(size_of::<FrameUniform>() as u64, vk::BufferUsageFlags::UNIFORM_BUFFER)?;
                let draws = gpu.buffer((MAX_DRAWS * 16) as u64, vk::BufferUsageFlags::STORAGE_BUFFER)?;
                let indirect = gpu.buffer((EVERY * MAX_DRAWS * COMMAND) as u64, vk::BufferUsageFlags::INDIRECT_BUFFER)?;
                let order = gpu.buffer(u64::from(MAX_TREES) * ORDERED as u64 * 4, vk::BufferUsageFlags::STORAGE_BUFFER)?;
                let placed = gpu.buffer(((MAX_BODIES + MAX_PARTS) * 3 * 64) as u64, vk::BufferUsageFlags::STORAGE_BUFFER)?;
                let joints = gpu.buffer((MAX_JOINTS * size_of::<Affine>()) as u64, vk::BufferUsageFlags::STORAGE_BUFFER)?;
                let puffs = gpu.buffer((CAPACITY * 4) as u64, vk::BufferUsageFlags::STORAGE_BUFFER)?;
                let scars = gpu.buffer((MAX_SCARS * size_of::<Scar>()) as u64, vk::BufferUsageFlags::STORAGE_BUFFER)?;
                let marks = gpu.buffer((MAX_MARKS * size_of::<Mark>()) as u64, vk::BufferUsageFlags::STORAGE_BUFFER)?;
                let ruts = gpu.buffer((ruts::CAPACITY * size_of::<ruts::Record>()) as u64, vk::BufferUsageFlags::STORAGE_BUFFER)?;
                let streaks = gpu.buffer((streaks::CAPACITY * size_of::<streaks::Record>()) as u64, vk::BufferUsageFlags::STORAGE_BUFFER)?;
                let whole = |buffer: &Buffer| [vk::DescriptorBufferInfo { buffer: buffer.buffer, offset: 0, range: vk::WHOLE_SIZE }];
                let image = |view: vk::ImageView, layout: vk::ImageLayout| [vk::DescriptorImageInfo { sampler: vk::Sampler::null(), image_view: view, image_layout: layout }];
                let sampler = |sampler: vk::Sampler| [vk::DescriptorImageInfo { sampler, image_view: vk::ImageView::null(), image_layout: vk::ImageLayout::UNDEFINED }];
                // The scope's set is the eyes' but for whose view the frame is seen by, and for the
                // scope's own picture, which the pass that draws it must not hold: no lens is drawn in it.
                for (set, uniform, lens) in [(set, &uniform, lens.picture.view), (scope_set, &scope_uniform, atlas.view)] {
                let write = |binding: u32, ty: vk::DescriptorType| vk::WriteDescriptorSet::default().dst_set(set).dst_binding(binding).descriptor_type(ty);
                d.update_descriptor_sets(
                    &[
                        write(0, vk::DescriptorType::UNIFORM_BUFFER).buffer_info(&whole(uniform)),
                        write(1, vk::DescriptorType::STORAGE_BUFFER).buffer_info(&whole(&draws)),
                        write(2, vk::DescriptorType::SAMPLED_IMAGE).image_info(&image(ground.view, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)),
                        write(3, vk::DescriptorType::SAMPLER).image_info(&sampler(ground_sampler)),
                        write(4, vk::DescriptorType::SAMPLED_IMAGE).image_info(&image(shadow.view, vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL)),
                        write(5, vk::DescriptorType::SAMPLER).image_info(&sampler(shadow_sampler)),
                        write(6, vk::DescriptorType::SAMPLED_IMAGE).image_info(&image(day.view, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)),
                        write(7, vk::DescriptorType::SAMPLER).image_info(&sampler(day_sampler)),
                        write(8, vk::DescriptorType::STORAGE_BUFFER).buffer_info(&whole(&tree_buffer)),
                        write(9, vk::DescriptorType::STORAGE_BUFFER).buffer_info(&whole(&order)),
                        write(10, vk::DescriptorType::STORAGE_BUFFER).buffer_info(&whole(&placed)),
                        write(11, vk::DescriptorType::STORAGE_BUFFER).buffer_info(&whole(&joints)),
                        write(12, vk::DescriptorType::STORAGE_BUFFER).buffer_info(&whole(&particle_buffer)),
                        write(13, vk::DescriptorType::STORAGE_BUFFER).buffer_info(&whole(&puffs)),
                        write(14, vk::DescriptorType::STORAGE_BUFFER).buffer_info(&whole(&scars)),
                        write(15, vk::DescriptorType::STORAGE_BUFFER).buffer_info(&whole(&marks)),
                        write(16, vk::DescriptorType::SAMPLED_IMAGE).image_info(&image(atlas.view, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)),
                        write(17, vk::DescriptorType::SAMPLED_IMAGE).image_info(&image(map_tiles.view, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)),
                        write(18, vk::DescriptorType::SAMPLED_IMAGE).image_info(&image(horizon.view, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)),
                        write(19, vk::DescriptorType::SAMPLED_IMAGE).image_info(&image(clouds.field.view, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)),
                        write(20, vk::DescriptorType::SAMPLER).image_info(&sampler(clouds.sampler)),
                        write(21, vk::DescriptorType::SAMPLED_IMAGE).image_info(&image(clouds.panorama.view, vk::ImageLayout::GENERAL)),
                        write(22, vk::DescriptorType::STORAGE_BUFFER).buffer_info(&whole(&ruts)),
                        write(23, vk::DescriptorType::STORAGE_BUFFER).buffer_info(&whole(&streaks)),
                        write(24, vk::DescriptorType::SAMPLED_IMAGE).image_info(&image(pictures.view, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)),
                        write(25, vk::DescriptorType::SAMPLED_IMAGE).image_info(&image(lens, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)),
                        write(26, vk::DescriptorType::SAMPLED_IMAGE).image_info(&image(sward.view, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)),
                        write(27, vk::DescriptorType::SAMPLED_IMAGE).image_info(&image(bark.barks.view, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)),
                        write(28, vk::DescriptorType::SAMPLED_IMAGE).image_info(&image(leaves.view, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)),
                        write(29, vk::DescriptorType::SAMPLED_IMAGE).image_info(&image(impostors[0].view, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)),
                        write(30, vk::DescriptorType::SAMPLED_IMAGE).image_info(&image(impostors[1].view, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)),
                        write(31, vk::DescriptorType::STORAGE_BUFFER).buffer_info(&whole(&outlines)),
                    ],
                    &[],
                );
                }
                let fence = d.create_fence(&vk::FenceCreateInfo::default().flags(vk::FenceCreateFlags::SIGNALED), None)?;
                frames.push(FrameSlot { command, fence, set, uniform, scope_set, scope_uniform, draws, indirect, order, bodies: placed, joints, puffs, scars, marks, ruts, streaks, timed: false, spent: Vec::new() });
            }

            Ok(Self {
                gpu,
                config,
                eyes_pass,
                shadow_pass,
                scope_pass,
                set_layout,
                layout,
                pool,
                looks,
                scope_looks,
                lens,
                overlay,
                hud,
                hud_marks: Vec::new(),
                ruts: Ruts::default(),
                rut_records: Vec::new(),
                streaks: Streaks::default(),
                streak_records: Vec::new(),
                caster,
                tree_caster,
                body_caster,
                particle_buffer,
                particles: Pool::default(),
                particle_order: Vec::new(),
                figure_caster,
                figure_shapes: Vec::new(),
                figure_vertices,
                figure_indices,
                figure_used: (0, 0),
                shapes: Vec::new(),
                shape_vacant: Vec::new(),
                tree_shapes,
                tree_buffer,
                tree_ranges: Ranges::new(MAX_TREES),
                tree_retired: Vec::new(),
                groves: Vec::new(),
                grove_vacant: Vec::new(),
                arena,
                ground,
                ground_sampler,
                atlas,
                sward,
                leaves,
                outlines,
                impostors,
                map_tiles,
                pictures,
                horizon,
                horizon_at: None,
                towards: [0.0; 3],
                map: None,
                images_ready: false,
                ground_free: (0..GROUND_LAYERS).rev().collect(),
                uploads: [(Upload::Atlas, atlas_staging), (Upload::Clouds, cloud_staging)].into_iter().chain(sward_stagings).chain(tree_stagings).collect(),
                shadow,
                shadow_frame,
                shadow_sampler,
                day,
                day_sampler,
                day_staging: Some(day_staging),
                clouds,
                bark,
                commands,
                queries,
                frames,
                slot: 0,
                frame: 0,
                meshes: Vec::new(),
                vacant: Vec::new(),
                stats: Stats::default(),
                hidden: [false; HIDDEN],
                view_areas: None,
            })
        }
    }

    /// Puts a mesh in the scene, its origin at `origin` in the world, metres.
    ///
    /// # Errors
    ///
    /// Fails when the arena is full.
    pub fn add(&mut self, kind: Kind, role: Role, data: &MeshData, origin: [f64; 3]) -> Result<MeshId> {
        self.add_parts(kind, role, data, &[], origin)
    }

    /// Puts a mesh in the scene that is cut into parts (`parts::cut`), each culled on its own.
    ///
    /// # Errors
    ///
    /// Fails when the arena is full.
    pub fn add_cut(&mut self, kind: Kind, role: Role, cut: &Cut, origin: [f64; 3]) -> Result<MeshId> {
        self.add_parts(kind, role, &cut.data, &cut.parts, origin)
    }

    fn add_parts(&mut self, kind: Kind, role: Role, data: &MeshData, parts: &[Part], origin: [f64; 3]) -> Result<MeshId> {
        check(data)?;
        let slot = self.arena.put(&data.vertices, &data.indices)?;
        let mesh = Some(Mesh { slot, kind, role, origin, centre: data.centre, radius: data.radius, parts: parts.to_vec() });
        Ok(MeshId(match self.vacant.pop() {
            Some(id) => {
                self.meshes[id as usize] = mesh;
                id
            }
            None => {
                self.meshes.push(mesh);
                self.meshes.len() as u32 - 1
            }
        }))
    }

    /// Keeps a shape for bodies to be drawn as, until `remove_shape`.
    ///
    /// # Errors
    ///
    /// Fails when the arena is full.
    pub fn add_shape(&mut self, data: &MeshData) -> Result<ShapeId> {
        check(data)?;
        let slot = self.arena.put(&data.vertices, &data.indices)?;
        let shape = Some(Shape { slot, centre: data.centre, radius: data.radius });
        Ok(ShapeId(match self.shape_vacant.pop() {
            Some(id) => {
                self.shapes[id as usize] = shape;
                id
            }
            None => {
                self.shapes.push(shape);
                self.shapes.len() as u32 - 1
            }
        }))
    }

    /// Lets a shape go: a piece of a building that has sunk out of sight. A body of it is no longer drawn.
    pub fn remove_shape(&mut self, id: ShapeId) {
        if let Some(shape) = self.shapes.get_mut(id.0 as usize).and_then(Option::take) {
            self.arena.retire(shape.slot, self.frame.saturating_sub(1));
            self.shape_vacant.push(id.0);
        }
    }

    /// Keeps a skinned shape for figures to be drawn as. It stays for as long as the engine does.
    ///
    /// # Errors
    ///
    /// Fails when there is no room left for figures, or the data does not hold together.
    pub fn add_figure(&mut self, data: &FigureData) -> Result<FigureId> {
        check(&data.mesh)?;
        anyhow::ensure!(data.skin.len() == data.mesh.vertices.len(), "{} skins for {} vertices", data.skin.len(), data.mesh.vertices.len());
        let (vertices, indices) = (self.figure_used.0 as usize, self.figure_used.1 as usize);
        anyhow::ensure!(vertices + data.mesh.vertices.len() <= FIGURE_VERTICES && indices + data.mesh.indices.len() <= FIGURE_INDICES, "no room left for figures");
        // SAFETY: both stretches are within buffers of `FIGURE_VERTICES` and `FIGURE_INDICES`
        // elements, mapped for good, and nothing drawn reads them yet.
        unsafe {
            let to = self.figure_vertices.mapped.cast::<FigureVertex>().add(vertices);
            for (at, (vertex, skin)) in data.mesh.vertices.iter().zip(&data.skin).enumerate() {
                to.add(at).write_unaligned(FigureVertex { vertex: *vertex, skin: *skin });
            }
            std::ptr::copy_nonoverlapping(data.mesh.indices.as_ptr(), self.figure_indices.mapped.cast::<u32>().add(indices), data.mesh.indices.len());
        }
        let slot = Slot { base_vertex: vertices as u32, vertex_count: data.mesh.vertices.len() as u32, first_index: indices as u32, index_count: data.mesh.indices.len() as u32 };
        self.figure_used = ((vertices + data.mesh.vertices.len()) as u32, (indices + data.mesh.indices.len()) as u32);
        let id = self.figure_shapes.len() as u32;
        self.figure_shapes.push(FigureShape { shape: Shape { slot, centre: data.mesh.centre, radius: data.mesh.radius }, anchor: anchor_of(&data.skin), levels: Vec::new(), caster: id });
        Ok(FigureId(id))
    }

    /// Draws figure `id` as the coarser `levels` further off, each from how far from the eyes,
    /// metres, nearest first, and its shadow as `caster`. Each must be bound to the same rig.
    pub fn set_figure_levels(&mut self, id: FigureId, levels: &[(f32, FigureId)], caster: FigureId) {
        if let Some(shape) = self.figure_shapes.get_mut(id.0 as usize) {
            shape.levels = levels.iter().map(|&(from, level)| (from, level.0)).collect();
            shape.caster = caster.0;
        }
    }

    /// Changes which passes a mesh is drawn in.
    pub fn set_role(&mut self, id: MeshId, role: Role) {
        if let Some(Some(mesh)) = self.meshes.get_mut(id.0 as usize) {
            mesh.role = role;
        }
    }

    /// Takes a mesh out of the scene.
    pub fn remove(&mut self, id: MeshId) {
        if let Some(mesh) = self.meshes.get_mut(id.0 as usize).and_then(Option::take) {
            self.arena.retire(mesh.slot, self.frame.saturating_sub(1));
            self.vacant.push(id.0);
        }
    }

    /// Puts `trees` of one shape (`trees::shape_of`) in the scene as a grove. `None` for a kind with
    /// no shape, or for no trees.
    ///
    /// # Errors
    ///
    /// Fails when the scene holds `MAX_TREES` already.
    pub fn add_grove(&mut self, kind: u8, trees: &[Tree]) -> Result<Option<GroveId>> {
        if trees.is_empty() || self.tree_shapes.get(usize::from(kind)).is_none_or(Option::is_none) {
            return Ok(None);
        }
        let first = self.tree_ranges.take(trees.len() as u32).context("the scene is out of trees")?;
        // SAFETY: the stretch taken is inside the buffer, and no frame in flight reads it.
        unsafe { std::ptr::copy_nonoverlapping(trees.as_ptr(), self.tree_buffer.mapped.cast::<Tree>().add(first as usize), trees.len()) };
        // The ball round the trees' own balls: each as tall as it is, and as wide as its crown.
        let (mut low, mut high) = ([f64::MAX; 3], [f64::MIN; 3]);
        // One leant over may reach as far as it is tall and as wide as its crown every way.
        for tree in trees {
            let (below, above) = if tree.leaning() { ([tree.height + tree.crown, tree.crown, tree.height + tree.crown], [tree.height + tree.crown; 3]) } else { ([tree.crown, 0.0, tree.crown], [tree.crown, tree.height, tree.crown]) };
            for k in 0..3 {
                low[k] = low[k].min(f64::from(tree.position[k] - below[k]));
                high[k] = high[k].max(f64::from(tree.position[k] + above[k]));
            }
        }
        let centre: [f64; 3] = std::array::from_fn(|k| (low[k] + high[k]) * 0.5);
        let radius = (0..3).map(|k| (high[k] - centre[k]).powi(2)).sum::<f64>().sqrt() as f32;
        let places = trees.iter().map(|tree| std::array::from_fn(|k| (f64::from(tree.position[k]) - centre[k]) as f32)).collect();
        let leant = if trees.iter().any(Tree::leaning) { trees.iter().map(Tree::leaning).collect() } else { Vec::new() };
        let grove = Some(Grove { kind: usize::from(kind), first, count: trees.len() as u32, centre, radius, places, leant });
        Ok(Some(GroveId(match self.grove_vacant.pop() {
            Some(id) => {
                self.groves[id as usize] = grove;
                id
            }
            None => {
                self.groves.push(grove);
                self.groves.len() as u32 - 1
            }
        })))
    }

    /// Takes a grove out of the scene.
    pub fn remove_grove(&mut self, id: GroveId) {
        if let Some(grove) = self.groves.get_mut(id.0 as usize).and_then(Option::take) {
            self.tree_retired.push((self.frame.saturating_sub(1), grove.first, grove.count));
            self.grove_vacant.push(id.0);
        }
    }

    /// A layer of the ground texture for a tile, filled with `texels`: every mip level in turn, RGBA.
    ///
    /// # Errors
    ///
    /// Fails when every layer is taken, or `texels` is not the levels' size.
    pub fn add_ground(&mut self, texels: &[u8]) -> Result<u32> {
        let wanted: usize = mip_sizes(self.config.ground_side).iter().map(|&side| (side * side * 4) as usize).sum();
        ensure!(texels.len() == wanted, "a ground layer is {wanted} bytes, not {}", texels.len());
        let layer = self.ground_free.pop().context("every ground layer is taken")?;
        // SAFETY: the staging buffer is as long as the texels copied into it.
        unsafe {
            let staging = self.gpu.buffer(texels.len() as u64, vk::BufferUsageFlags::TRANSFER_SRC)?;
            std::ptr::copy_nonoverlapping(texels.as_ptr(), staging.mapped, texels.len());
            self.uploads.push((Upload::Ground(layer), staging));
        }
        Ok(layer)
    }

    /// Puts the far shadows `made` in place of those held, from the next frame drawn.
    ///
    /// # Errors
    ///
    /// Fails when `made` is not `horizon::SIDE` texels a side, or its staging buffer cannot be made.
    pub fn set_horizon(&mut self, made: &horizon::Made) -> Result<()> {
        ensure!(made.texels.len() == (horizon::SIDE * horizon::SIDE) as usize, "a horizon is {} texels a side", horizon::SIDE);
        let bytes = made.bytes();
        // SAFETY: the staging buffer is as long as the texels copied into it.
        unsafe {
            let staging = self.gpu.buffer(bytes.len() as u64, vk::BufferUsageFlags::TRANSFER_SRC)?;
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), staging.mapped, bytes.len());
            self.uploads.push((Upload::Horizon, staging));
        }
        self.horizon_at = Some((made.centre, made.floor));
        Ok(())
    }

    /// The unit vector towards what lit the last frame drawn (`Light::towards`): the sun by day, the
    /// moon by night; nought before the first.
    pub fn towards(&self) -> [f32; 3] {
        self.towards
    }

    /// Fills layer `layer` of the map's texture with a tile's `texels`, RGBA, `map::TILE_PX` square;
    /// its smaller levels are made from them.
    ///
    /// # Errors
    ///
    /// Fails when `texels` is not a tile's size or there is no such layer.
    pub fn put_map(&mut self, layer: u32, texels: &[u8]) -> Result<()> {
        ensure!(texels.len() == (map::TILE_PX * map::TILE_PX * 4) as usize && layer < map::LAYERS, "a map tile is {} bytes, in one of {} layers", map::TILE_PX * map::TILE_PX * 4, map::LAYERS);
        let texels = crate::hud::levels(texels.to_vec(), map::TILE_PX, map::TILE_PX, mip_sizes(map::TILE_PX).len() as u32);
        // SAFETY: the staging buffer is as long as the texels copied into it.
        unsafe {
            let staging = self.gpu.buffer(texels.len() as u64, vk::BufferUsageFlags::TRANSFER_SRC)?;
            std::ptr::copy_nonoverlapping(texels.as_ptr(), staging.mapped, texels.len());
            self.uploads.push((Upload::Map(layer), staging));
        }
        Ok(())
    }

    /// Fills the layers of pictures from `first` on with `layers` (`models::Model::pictures`), each
    /// `models::PICTURE_SIDE` square, RGBA in sRGB; their smaller levels are made from them.
    ///
    /// # Errors
    ///
    /// Fails when they run past `PICTURE_LAYERS`, or one is not a layer's size.
    pub fn put_pictures(&mut self, first: u32, layers: &[Vec<u8>]) -> Result<()> {
        let side = models::PICTURE_SIDE;
        ensure!(first as usize + layers.len() <= PICTURE_LAYERS as usize, "{} layers of pictures from {first}, room for {PICTURE_LAYERS}", layers.len());
        for (layer, texels) in layers.iter().enumerate() {
            ensure!(texels.len() == (side * side * 4) as usize, "a layer of pictures is {side} texels square");
            let texels = crate::hud::levels(texels.clone(), side, side, mip_sizes(side).len() as u32);
            // SAFETY: the staging buffer is as long as the texels copied into it.
            unsafe {
                let staging = self.gpu.buffer(texels.len() as u64, vk::BufferUsageFlags::TRANSFER_SRC)?;
                std::ptr::copy_nonoverlapping(texels.as_ptr(), staging.mapped, texels.len());
                self.uploads.push((Upload::Picture(first + layer as u32), staging));
            }
        }
        Ok(())
    }

    /// Gives a ground layer back, once no mesh in the scene reads it.
    pub fn remove_ground(&mut self, layer: u32) {
        self.ground_free.push(layer);
    }

    /// The vertices and indices the arena holds now.
    pub fn arena_used(&self) -> (u32, u32) {
        self.arena.used()
    }

    /// What the eyes are drawn into, at `extent` a layer: a framebuffer for each of `colours`, views of
    /// both layers of the swapchain's images, with each one's foveation map from `maps` when the
    /// engine draws foveated. The views stay their owner's.
    ///
    /// # Safety
    ///
    /// The views must be of live images of this device, `extent` across with two layers.
    pub unsafe fn target(&self, extent: vk::Extent2D, colours: &[vk::ImageView], maps: Option<&[vk::ImageView]>) -> Result<Target> {
        ensure!(maps.is_some() == self.config.foveated, "a foveated engine wants a foveation map with each image, another none");
        unsafe {
            let transient = |format: vk::Format, usage: vk::ImageUsageFlags, aspect: vk::ImageAspectFlags| {
                self.gpu.image(
                    &vk::ImageCreateInfo::default()
                        .image_type(vk::ImageType::TYPE_2D)
                        .format(format)
                        .extent(vk::Extent3D { width: extent.width, height: extent.height, depth: 1 })
                        .mip_levels(1)
                        .array_layers(VIEWS)
                        .samples(self.config.samples)
                        .flags(if self.config.subsampled { vk::ImageCreateFlags::SUBSAMPLED_EXT } else { vk::ImageCreateFlags::empty() })
                        .usage(usage | vk::ImageUsageFlags::TRANSIENT_ATTACHMENT),
                    true,
                    vk::ImageViewType::TYPE_2D_ARRAY,
                    aspect,
                )
            };
            let colour = transient(COLOUR_FORMAT, vk::ImageUsageFlags::COLOR_ATTACHMENT, vk::ImageAspectFlags::COLOR)?;
            let depth = transient(DEPTH_FORMAT, vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT, vk::ImageAspectFlags::DEPTH)?;
            let mut framebuffers = Vec::new();
            for (i, &view) in colours.iter().enumerate() {
                let mut attachments = vec![colour.view, depth.view, view];
                attachments.extend(maps.map(|maps| maps[i]));
                framebuffers.push(self.gpu.device.create_framebuffer(&vk::FramebufferCreateInfo::default().render_pass(self.eyes_pass).attachments(&attachments).width(extent.width).height(extent.height).layers(1), None)?);
            }
            Ok(Target { extent, colour, depth, framebuffers })
        }
    }

    /// Frees a target.
    ///
    /// # Safety
    ///
    /// The GPU must be idle.
    pub unsafe fn free_target(&self, target: Target) {
        unsafe {
            for framebuffer in target.framebuffers {
                self.gpu.device.destroy_framebuffer(framebuffer, None);
            }
            self.gpu.free_image(target.colour);
            self.gpu.free_image(target.depth);
        }
    }

    /// Starts a frame: waits for the GPU to be done with the frame that last used its slot, and gives
    /// how long that one took, once one has.
    ///
    /// # Safety
    ///
    /// The device must be valid.
    pub unsafe fn begin(&mut self) -> Result<Option<Times>> {
        unsafe {
            let d = &self.gpu.device;
            let slot = &mut self.frames[self.slot];
            d.wait_for_fences(&[slot.fence], true, u64::MAX)?;
            d.reset_fences(&[slot.fence])?;
            for buffer in slot.spent.drain(..) {
                self.gpu.free_buffer(buffer);
            }
            if self.frame >= IN_FLIGHT as u64 {
                let done = self.frame - IN_FLIGHT as u64;
                self.arena.collect(done);
                let ranges = &mut self.tree_ranges;
                self.tree_retired.retain(|&(frame, first, count)| {
                    if frame <= done {
                        ranges.give(first, count);
                    }
                    frame > done
                });
            }
            if !slot.timed {
                return Ok(None);
            }
            let mut stamps = [0u64; STAMPS as usize];
            if d.get_query_pool_results(self.queries, STAMPS * self.slot as u32, &mut stamps, vk::QueryResultFlags::TYPE_64).is_err() {
                return Ok(None);
            }
            let ms = |a: u64, b: u64| b.wrapping_sub(a) as f32 * self.gpu.timestamp_period * 1e-6;
            Ok(Some(Times { shadow: ms(stamps[0], stamps[1]), scope: ms(stamps[1], stamps[2]), eyes: ms(stamps[2], stamps[3]) }))
        }
    }

    /// Records the frame begun: `scene` and what is `moving` in it drawn into image `image` of `target`.
    ///
    /// # Safety
    ///
    /// `begin` must have been called for this frame, and `target` made by this engine.
    pub unsafe fn record(&mut self, target: &Target, image: usize, scene: &Scene, moving: &Moving) -> Result<()> {
        let framebuffer = *target.framebuffers.get(image).context("no such image in the target")?;
        self.towards = scene.light.towards;
        let (uniform, shadow) = self.uniform(scene, moving, target.extent.height);
        // The same frame as the scope's camera sees it.
        let scoped = scene.scope.map(|scope| {
            let mut seen = uniform;
            for view in 0..2 {
                seen.look(view, &scope.eye, SCOPE_SIZE);
            }
            let [x, y, z] = scope.eye.position;
            seen.tree_from = [x, y, z, 0.0];
            (seen, scope)
        });
        let counts = self.cull(scene, moving, &uniform, &shadow, scoped.as_ref().map(|(seen, scope)| Glass { planes: maths::planes(&seen.view_proj[0]), eye: scope.eye.position, zoom: scope.zoom.max(1.0) }));
        // The particles: the records born since the last frame, and this frame's own list of whom to draw.
        let head: [f64; 3] = std::array::from_fn(|k| scene.origin[k] + f64::from(scene.eyes[0].position[k] + scene.eyes[1].position[k]) * 0.5);
        self.particles.order(head, &mut self.particle_order);
        // SAFETY: the buffer holds `CAPACITY` records, and no frame in flight draws a slot written
        // now (`particles::RETIRE`); the slot's list holds as many places, and the GPU is done with it.
        unsafe {
            let records = self.particle_buffer.mapped.cast::<Record>();
            for (at, record) in self.particles.written() {
                records.add(at as usize).write(*record);
            }
            std::ptr::copy_nonoverlapping(self.particle_order.as_ptr(), self.frames[self.slot].puffs.mapped.cast::<u32>(), self.particle_order.len());
        }
        let puffs = self.particle_order.len() as u32;
        self.stats.particles = puffs;
        crate::hud::marks(scene.origin, moving.panels, &mut self.hud_marks);
        // SAFETY: the slot's buffer holds `MAX_MARKS`, which `marks` writes no more than, and the GPU
        // is done with it.
        unsafe { std::ptr::copy_nonoverlapping(self.hud_marks.as_ptr(), self.frames[self.slot].marks.mapped.cast::<Mark>(), self.hud_marks.len()) };
        let marks = self.hud_marks.len() as u32;
        self.stats.marks = marks;
        self.ruts.written(scene.origin, head, &mut self.rut_records);
        // SAFETY: the slot's buffer holds `ruts::CAPACITY`, which the ruts keep no more than, and the
        // GPU is done with it.
        unsafe { std::ptr::copy_nonoverlapping(self.rut_records.as_ptr(), self.frames[self.slot].ruts.mapped.cast::<ruts::Record>(), self.rut_records.len()) };
        let ruts = self.rut_records.len() as u32;
        self.stats.ruts = ruts;
        self.streaks.written(scene.origin, &mut self.streak_records);
        // SAFETY: the slot's buffer holds `streaks::CAPACITY`, which a frame's streaks are no more
        // than, and the GPU is done with it.
        unsafe { std::ptr::copy_nonoverlapping(self.streak_records.as_ptr(), self.frames[self.slot].streaks.mapped.cast::<streaks::Record>(), self.streak_records.len()) };
        let streaks = self.streak_records.len() as u32;
        self.stats.streaks = streaks;
        let slot = &mut self.frames[self.slot];
        let d = &self.gpu.device;
        let first = STAMPS * self.slot as u32;
        let command = slot.command;
        unsafe {
            slot.uniform.mapped.cast::<FrameUniform>().write(uniform);
            if let Some((seen, _)) = &scoped {
                slot.scope_uniform.mapped.cast::<FrameUniform>().write(*seen);
            }
            d.begin_command_buffer(command, &vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT))?;
            d.cmd_reset_query_pool(command, self.queries, first, STAMPS);
            d.cmd_write_timestamp(command, vk::PipelineStageFlags::TOP_OF_PIPE, self.queries, first);

            // The textures' layers handed over since the last frame: the ground's, the map's and the atlas.
            let layers = |base: u32, count: u32| vk::ImageSubresourceRange { aspect_mask: vk::ImageAspectFlags::COLOR, base_mip_level: 0, level_count: vk::REMAINING_MIP_LEVELS, base_array_layer: base, layer_count: count };
            let moved = |image: vk::Image, range: vk::ImageSubresourceRange, from: vk::ImageLayout, to: vk::ImageLayout| {
                let access = |layout: vk::ImageLayout| match layout {
                    vk::ImageLayout::TRANSFER_DST_OPTIMAL => vk::AccessFlags::TRANSFER_WRITE,
                    vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL => vk::AccessFlags::SHADER_READ,
                    _ => vk::AccessFlags::empty(),
                };
                vk::ImageMemoryBarrier::default()
                    .image(image)
                    .subresource_range(range)
                    .old_layout(from)
                    .new_layout(to)
                    .src_access_mask(access(from))
                    .dst_access_mask(access(to))
                    .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            };
            let reads = vk::PipelineStageFlags::FRAGMENT_SHADER | vk::PipelineStageFlags::COMPUTE_SHADER;
            if !self.images_ready {
                self.clouds.start(d, command);
                self.bark.bake(d, command);
                let fresh = |image: vk::Image, count: u32| moved(image, layers(0, count), vk::ImageLayout::UNDEFINED, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL);
                d.cmd_pipeline_barrier(command, vk::PipelineStageFlags::TOP_OF_PIPE, reads, vk::DependencyFlags::empty(), &[], &[], &[fresh(self.ground.image, GROUND_LAYERS), fresh(self.map_tiles.image, map::LAYERS), fresh(self.pictures.image, PICTURE_LAYERS), fresh(self.atlas.image, 1), fresh(self.sward.image, sward::LAYERS), fresh(self.leaves.image, 1), fresh(self.impostors[0].image, 1), fresh(self.impostors[1].image, 1), fresh(self.horizon.image, 1), fresh(self.lens.picture.image, 1)]);
                self.images_ready = true;
            }
            if let Some(staging) = self.day_staging.take() {
                let whole = vk::ImageSubresourceRange { aspect_mask: vk::ImageAspectFlags::COLOR, base_mip_level: 0, level_count: 1, base_array_layer: 0, layer_count: 1 };
                let turned = |from: vk::ImageLayout, to: vk::ImageLayout, before: vk::AccessFlags, after: vk::AccessFlags| {
                    vk::ImageMemoryBarrier::default()
                        .image(self.day.image)
                        .subresource_range(whole)
                        .old_layout(from)
                        .new_layout(to)
                        .src_access_mask(before)
                        .dst_access_mask(after)
                        .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                        .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                };
                d.cmd_pipeline_barrier(command, vk::PipelineStageFlags::TOP_OF_PIPE, vk::PipelineStageFlags::TRANSFER, vk::DependencyFlags::empty(), &[], &[], &[turned(vk::ImageLayout::UNDEFINED, vk::ImageLayout::TRANSFER_DST_OPTIMAL, vk::AccessFlags::empty(), vk::AccessFlags::TRANSFER_WRITE)]);
                let region = vk::BufferImageCopy::default()
                    .image_subresource(vk::ImageSubresourceLayers { aspect_mask: vk::ImageAspectFlags::COLOR, mip_level: 0, base_array_layer: 0, layer_count: 1 })
                    .image_extent(vk::Extent3D { width: light::SKY_COLUMNS, height: light::SKY_ROWS, depth: light::STEPS as u32 });
                d.cmd_copy_buffer_to_image(command, staging.buffer, self.day.image, vk::ImageLayout::TRANSFER_DST_OPTIMAL, &[region]);
                d.cmd_pipeline_barrier(command, vk::PipelineStageFlags::TRANSFER, vk::PipelineStageFlags::VERTEX_SHADER | reads, vk::DependencyFlags::empty(), &[], &[], &[turned(vk::ImageLayout::TRANSFER_DST_OPTIMAL, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL, vk::AccessFlags::TRANSFER_WRITE, vk::AccessFlags::SHADER_READ)]);
                slot.spent.push(staging);
            }
            for (upload, staging) in self.uploads.drain(..) {
                // Where the texels go, and each level's width and height, largest first.
                let atlas = crate::hud::atlas();
                let (image, layer, sizes): (vk::Image, u32, Vec<(u32, u32)>) = match upload {
                    Upload::Ground(layer) => (self.ground.image, layer, mip_sizes(self.config.ground_side).into_iter().map(|side| (side, side)).collect()),
                    Upload::Map(layer) => (self.map_tiles.image, layer, mip_sizes(map::TILE_PX).into_iter().map(|side| (side, side)).collect()),
                    Upload::Picture(layer) => (self.pictures.image, layer, mip_sizes(models::PICTURE_SIDE).into_iter().map(|side| (side, side)).collect()),
                    Upload::Atlas => (self.atlas.image, 0, (0..ATLAS_LEVELS).map(|level| (atlas.width >> level, atlas.height >> level)).collect()),
                    Upload::Sward(layer) => (self.sward.image, layer, mip_sizes(sward::SIDE).into_iter().map(|side| (side, side)).collect()),
                    Upload::Horizon => (self.horizon.image, 0, vec![(horizon::SIDE, horizon::SIDE)]),
                    Upload::Clouds => (self.clouds.map_image(), 0, mip_sizes(clouds::MAP_SIZE).into_iter().map(|side| (side, side)).collect()),
                    Upload::Leaves => (self.leaves.image, 0, (0..trees::SPRAY_LEVELS).map(|level| (trees::SPRAY_WIDTH >> level, trees::SPRAY_PX >> level)).collect()),
                    Upload::Impostors(which) => (self.impostors[which].image, 0, (0..trees::ATLAS_LEVELS).map(|level| (trees::ATLAS_PX >> level, trees::ATLAS_PX >> level)).collect()),
                };
                d.cmd_pipeline_barrier(command, reads, vk::PipelineStageFlags::TRANSFER, vk::DependencyFlags::empty(), &[], &[], &[moved(image, layers(layer, 1), vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL, vk::ImageLayout::TRANSFER_DST_OPTIMAL)]);
                let mut offset = 0;
                let regions: Vec<_> = sizes
                    .into_iter()
                    .enumerate()
                    .map(|(level, (width, height))| {
                        let region = vk::BufferImageCopy::default()
                            .buffer_offset(offset)
                            .image_subresource(vk::ImageSubresourceLayers { aspect_mask: vk::ImageAspectFlags::COLOR, mip_level: level as u32, base_array_layer: layer, layer_count: 1 })
                            .image_extent(vk::Extent3D { width, height, depth: 1 });
                        offset += u64::from(width * height * 4);
                        region
                    })
                    .collect();
                d.cmd_copy_buffer_to_image(command, staging.buffer, image, vk::ImageLayout::TRANSFER_DST_OPTIMAL, &regions);
                d.cmd_pipeline_barrier(command, vk::PipelineStageFlags::TRANSFER, reads, vk::DependencyFlags::empty(), &[], &[], &[moved(image, layers(layer, 1), vk::ImageLayout::TRANSFER_DST_OPTIMAL, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)]);
                slot.spent.push(staging);
            }

            // The clouds' share of work for this frame, or none of it. Hidden clouds are taken up where
            // they were left and are of the present moment again a round later: making all of them at
            // once is a frame's worth of work, which a comparison would count against the frames without.
            if uniform.clouds[0] > 0.0 {
                self.clouds.work(d, command, slot.set, self.frame);
            }

            let stride = COMMAND as u32;
            let list = |index: usize| (index * MAX_DRAWS * COMMAND) as u64;
            let viewport = |width: u32, height: u32| [vk::Viewport { x: 0.0, y: 0.0, width: width as f32, height: height as f32, min_depth: 0.0, max_depth: 1.0 }];
            // Bound again in each pass: a pass with multiview starts with nothing bound.
            let bind = |set: vk::DescriptorSet| {
                d.cmd_bind_descriptor_sets(command, vk::PipelineBindPoint::GRAPHICS, self.layout, 0, &[set], &[]);
                d.cmd_bind_vertex_buffers(command, 0, &[self.arena.vertices.buffer], &[0]);
                d.cmd_bind_index_buffer(command, self.arena.indices.buffer, 0, vk::IndexType::UINT32);
            };

            // The figures of list `which`, from their own buffers.
            let figures = |which: usize, pipeline: vk::Pipeline, set: vk::DescriptorSet| {
                if counts[which] > 0 {
                    d.cmd_bind_descriptor_sets(command, vk::PipelineBindPoint::GRAPHICS, self.layout, 0, &[set], &[]);
                    d.cmd_bind_vertex_buffers(command, 0, &[self.figure_vertices.buffer], &[0]);
                    d.cmd_bind_index_buffer(command, self.figure_indices.buffer, 0, vk::IndexType::UINT32);
                    d.cmd_bind_pipeline(command, vk::PipelineBindPoint::GRAPHICS, pipeline);
                    d.cmd_draw_indexed_indirect(command, slot.indirect.buffer, list(which), counts[which], stride);
                }
            };

            // The world as one pass sees it: by `looks`, from the lists that start at `base` (the
            // eyes' at 0, a scope's at `SCOPED`), as the frame in `set` gives the view.
            let world = |looks: &Looks, base: usize, set: vk::DescriptorSet| {
                // The figures first of all, from their own buffers: they are near, and small.
                figures(base + FIGURES, looks.figures, set);
                bind(set);
                // The buildings first: they hide the ground behind them. The water last, over the sky too:
                // it is seen through.
                let lists = [(BODIES, looks.bodies), (BUILDINGS, looks.buildings), (TREES, looks.trees), (IMPOSTORS, looks.impostors), (ROCKS, looks.rocks), (TERRAIN, looks.terrain), (RIBBONS, looks.ribbons)];
                for (which, pipeline) in lists {
                    if counts[base + which] > 0 {
                        d.cmd_bind_pipeline(command, vk::PipelineBindPoint::GRAPHICS, pipeline);
                        d.cmd_draw_indexed_indirect(command, slot.indirect.buffer, list(base + which), counts[base + which], stride);
                    }
                }
                // The marks on the ground, over it and its roads, each two triangles it makes itself.
                if ruts > 0 {
                    d.cmd_bind_pipeline(command, vk::PipelineBindPoint::GRAPHICS, looks.ruts);
                    d.cmd_draw(command, 6, ruts, 0, 0);
                }
                d.cmd_bind_pipeline(command, vk::PipelineBindPoint::GRAPHICS, looks.sky);
                d.cmd_draw(command, 3, 1, 0, 0);
                // The trees' edges after all that is solid, which hides most of them, and the sky and the water.
                for (which, pipeline) in [(WATER, looks.water), (CUT_IMPOSTORS, looks.cut_impostors), (LEAF_EDGES, looks.leaf_edges), (GLASS, looks.glass), (PANES, looks.panes), (STRUNG, looks.strung)] {
                    if counts[base + which] > 0 {
                        d.cmd_bind_pipeline(command, vk::PipelineBindPoint::GRAPHICS, pipeline);
                        d.cmd_draw_indexed_indirect(command, slot.indirect.buffer, list(base + which), counts[base + which], stride);
                    }
                }
                // The particles over everything, each a fan of six triangles it makes itself.
                if puffs > 0 {
                    d.cmd_bind_pipeline(command, vk::PipelineBindPoint::GRAPHICS, looks.particles);
                    d.cmd_draw(command, 18, puffs, 0, 0);
                }
                // The tracers' light over the smoke, each two triangles it makes itself.
                if streaks > 0 {
                    d.cmd_bind_pipeline(command, vk::PipelineBindPoint::GRAPHICS, looks.streaks);
                    d.cmd_draw(command, 6, streaks, 0, 0);
                }
            };

            // The shadow map.
            let area = vk::Rect2D { offset: vk::Offset2D::default(), extent: vk::Extent2D { width: SHADOW_SIZE, height: SHADOW_SIZE } };
            let clear = [vk::ClearValue { depth_stencil: vk::ClearDepthStencilValue { depth: 1.0, stencil: 0 } }];
            d.cmd_begin_render_pass(command, &vk::RenderPassBeginInfo::default().render_pass(self.shadow_pass).framebuffer(self.shadow_frame).render_area(area).clear_values(&clear), vk::SubpassContents::INLINE);
            d.cmd_set_viewport(command, 0, &viewport(SHADOW_SIZE, SHADOW_SIZE));
            d.cmd_set_scissor(command, 0, &[area]);
            bind(slot.set);
            for (which, pipeline) in [(CASTERS, self.caster), (TREE_CASTERS, self.tree_caster), (BODY_CASTERS, self.body_caster)] {
                if counts[which] > 0 {
                    d.cmd_bind_pipeline(command, vk::PipelineBindPoint::GRAPHICS, pipeline);
                    d.cmd_draw_indexed_indirect(command, slot.indirect.buffer, list(which), counts[which], stride);
                }
            }
            figures(FIGURE_CASTERS, self.figure_caster, slot.set);
            d.cmd_end_render_pass(command);
            d.cmd_write_timestamp(command, vk::PipelineStageFlags::BOTTOM_OF_PIPE, self.queries, first + 1);

            // What the scope sees, into its picture, which the lens in the eyes' pass then shows.
            let clear = [vk::ClearValue { color: vk::ClearColorValue { float32: [0.0, 0.0, 0.0, 1.0] } }, vk::ClearValue { depth_stencil: vk::ClearDepthStencilValue { depth: 0.0, stencil: 0 } }];
            if scoped.is_some() {
                let area = vk::Rect2D { offset: vk::Offset2D::default(), extent: vk::Extent2D { width: SCOPE_SIZE, height: SCOPE_SIZE } };
                d.cmd_begin_render_pass(command, &vk::RenderPassBeginInfo::default().render_pass(self.scope_pass).framebuffer(self.lens.frame).render_area(area).clear_values(&clear), vk::SubpassContents::INLINE);
                d.cmd_set_viewport(command, 0, &viewport(SCOPE_SIZE, SCOPE_SIZE));
                d.cmd_set_scissor(command, 0, &[area]);
                world(&self.scope_looks, SCOPED, slot.scope_set);
                d.cmd_end_render_pass(command);
            }
            d.cmd_write_timestamp(command, vk::PipelineStageFlags::BOTTOM_OF_PIPE, self.queries, first + 2);

            // Both eyes. The colour's clear is never seen: the sky covers what nothing else does.
            let area = vk::Rect2D { offset: vk::Offset2D::default(), extent: target.extent };
            // Each eye's own part of the image, where they share a field of view.
            let view_areas = self.view_areas.unwrap_or([area; 2]);
            let mut per_view = vk::MultiviewPerViewRenderAreasRenderPassBeginInfoQCOM::default().per_view_render_areas(&view_areas);
            let mut begin = vk::RenderPassBeginInfo::default().render_pass(self.eyes_pass).framebuffer(framebuffer).render_area(area).clear_values(&clear);
            if self.view_areas.is_some() {
                begin = begin.push_next(&mut per_view);
            }
            d.cmd_begin_render_pass(command, &begin, vk::SubpassContents::INLINE);
            d.cmd_set_viewport(command, 0, &viewport(target.extent.width, target.extent.height));
            d.cmd_set_scissor(command, 0, &[area]);
            world(&self.looks, 0, slot.set);
            // The panels, each line a box of two triangles it makes itself.
            if marks > 0 {
                d.cmd_bind_pipeline(command, vk::PipelineBindPoint::GRAPHICS, self.hud);
                d.cmd_draw(command, 6, marks, 0, 0);
            }
            if scene.overlay.shown() {
                d.cmd_bind_pipeline(command, vk::PipelineBindPoint::GRAPHICS, self.overlay);
                d.cmd_draw(command, 3, 1, 0, 0);
            }
            d.cmd_end_render_pass(command);
            d.cmd_write_timestamp(command, vk::PipelineStageFlags::BOTTOM_OF_PIPE, self.queries, first + 3);
            d.end_command_buffer(command)?;
        }
        Ok(())
    }

    /// Hands the frame recorded to the GPU.
    ///
    /// # Safety
    ///
    /// `record` must have been called for this frame.
    pub unsafe fn submit(&mut self) -> Result<()> {
        let slot = &mut self.frames[self.slot];
        unsafe { self.gpu.device.queue_submit(self.gpu.queue, &[vk::SubmitInfo::default().command_buffers(&[slot.command])], slot.fence)? };
        slot.timed = true;
        self.slot = (self.slot + 1) % IN_FLIGHT;
        self.frame += 1;
        Ok(())
    }

    /// What the shaders read this frame, and the shadow map's matrix again for culling.
    /// `height` is how many pixels high an eye's picture is.
    fn uniform(&self, scene: &Scene, moving: &Moving, height: u32) -> (FrameUniform, Mat4) {
        let light = &scene.light;
        let mut uniform = FrameUniform::default();
        for (i, eye) in scene.eyes.iter().enumerate() {
            uniform.look(i, eye, height);
        }
        uniform.scope = [f32::from(u8::from(scene.scope.is_some())), 0.0, 0.0, 0.0];
        // Where the trees' levels are measured from, which an impostor shows its picture for.
        let [x, y, z] = eye_of(scene);
        uniform.tree_from = [x, y, z, 0.0];
        let wide = |c: [f32; 3], w: f32| [c[0], c[1], c[2], w];
        uniform.shadow = shadow_matrix(scene);
        uniform.towards = wide(light.towards, 0.0);
        uniform.light = wide(light.colour, 0.0);
        uniform.sky_fill = wide(light.sky, 0.0);
        uniform.ground_fill = wide(light.ground, 0.0);
        uniform.tint = wide(light.tint, light.haze);
        // Under the water the haze is the water's murk, and close.
        if scene.under_water {
            uniform.murk = wide(MURK, 1.0);
            uniform.tint[3] = MURK_HAZE;
        }
        uniform.night = wide(light.night, light.exposure);
        uniform.behind = light.horizon().map(|colour| wide(colour, 0.0));
        // The lamps behind the windows come on as the sun goes under.
        uniform.disc = wide(light.disc, ((0.02 - light.sun[1]) / 0.12).clamp(0.0, 1.0));
        // The sun's bearing, which the baked sky's columns are counted from, goes with its direction.
        let level = light.sun[0].hypot(light.sun[2]).max(1e-6);
        uniform.sun = wide(light.sun, light.sun[0] / level);
        uniform.moon = wide(light.moon, light.moon_shown);
        // The middle of the sky's picture for this time of day, along the volume's depth.
        let step = (light.phase * light::STEPS as f32 + 0.5) / light::STEPS as f32;
        uniform.params = [1.0 / self.config.tile_size, 1.5 * 2.0 * SHADOW_RADIUS / SHADOW_SIZE as f32, step, light.sun[2] / level];
        // The frame's origin as the nearest floats and what they leave out: a tree's place is a float in
        // the world, and taking these from it in turn loses nothing.
        let origin = scene.origin.map(|c| c as f32);
        uniform.origin = wide(origin, scene.waves);
        uniform.origin_rest = wide(std::array::from_fn(|k| (scene.origin[k] - f64::from(origin[k])) as f32), 0.0);
        uniform.puffs = self.particles.base(scene.origin);
        let plain = [(5, 1.0), (6, 2.0), (7, 4.0), (PLAIN_BARK, 8.0), (SHARP_SHADOWS, 16.0)].iter().filter(|(at, _)| self.hidden[*at]).map(|(_, bit)| bit).sum();
        uniform.wind = wide(self.particles.wind, plain);
        // The head's right, up and forward, between the two eyes' own (a headset's are turned
        // outwards): what is laid over the view is placed by these, so both eyes agree on where it is.
        let [a, b] = [scene.eyes[0].orientation, scene.eyes[1].orientation];
        let same = if (0..4).map(|k| a[k] * b[k]).sum::<f32>() < 0.0 { -1.0 } else { 1.0 };
        let between: [f32; 4] = std::array::from_fn(|k| a[k] + same * b[k]);
        let length = between.iter().map(|c| c * c).sum::<f32>().sqrt().max(1e-6);
        let head = between.map(|c| c / length);
        uniform.head = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]].map(|axis| wide(maths::rotate(head, axis), 0.0));
        let over = &scene.overlay;
        uniform.overlay = [over.hurt, over.blood, over.wash, over.ghost];
        uniform.overlay_marks = [over.marker, f32::from(u8::from(over.kill)), over.blocked, over.count.map_or(-1.0, f32::from)];
        uniform.marks_at = [0.0; 4];
        if let Some(aim) = over.aim {
            let [right, up, ahead] = uniform.head.map(|axis| axis[0] * aim[0] + axis[1] * aim[1] + axis[2] * aim[2]);
            let (x, y) = if ahead > MARK_BEHIND { (right / ahead, up / ahead) } else { (MARK_NOWHERE, MARK_NOWHERE) };
            uniform.marks_at = [x, y, 0.0, 0.0];
        }
        uniform.arcs = std::array::from_fn(|pair| [over.arcs[pair * 2][0], over.arcs[pair * 2][1], over.arcs[pair * 2 + 1][0], over.arcs[pair * 2 + 1][1]]);
        if let Some(map) = self.map {
            uniform.map = [map.origin[0] as f32, map.origin[1] as f32, map.tile_metres as f32, map.ready as f32];
            uniform.map_tiles = [map.centre[0] as f32, map.centre[1] as f32, 0.0, 0.0];
        }
        if let Some((centre, floor)) = self.horizon_at.filter(|_| !self.hidden[NO_FAR]) {
            uniform.horizon = [(centre[0] - scene.origin[0]) as f32, (centre[1] - scene.origin[2]) as f32, horizon::SPAN as f32, (floor - scene.origin[1]) as f32];
        }
        if !self.hidden[NO_CLOUDS] {
            let drift = clouds::drift(scene.clock);
            uniform.clouds = [clouds::COVER, drift.cumulus[0], drift.cumulus[1], if self.hidden[NO_CLOUD_SHADE] { 0.0 } else { light.shade }];
            uniform.cloud_light = wide(light.cloud, drift.clock);
            uniform.cirrus = [drift.cirrus[0], drift.cirrus[1], drift.wind[0], drift.wind[1]];
            uniform.cloud_work = [self.clouds.first_row(self.frame) as f32, 0.0, 0.0, 0.0];
        }
        if !self.hidden[NO_LAMPS] {
            let planes = [maths::planes(&uniform.view_proj[0]), maths::planes(&uniform.view_proj[1])];
            let middle: [f32; 3] = std::array::from_fn(|k| (scene.eyes[0].position[k] + scene.eyes[1].position[k]) * 0.5);
            let head = std::array::from_fn(|k| scene.origin[k] + f64::from(middle[k]));
            let lamps = moving.lamps.iter().copied().chain(self.particles.flashes.lit());
            let (records, count) = crate::lamps::pick(lamps, scene.origin, head, &planes);
            uniform.lamps = records;
            uniform.lamp_count = [count as f32, 0.0, 0.0, 0.0];
        }
        (uniform, uniform.shadow)
    }

    /// Writes this frame's draws and its lists of indirect commands: what either eye sees, a list a
    /// kind, and what reaches into the shadow map. Returns how many each list holds.
    fn cull(&mut self, scene: &Scene, moving: &Moving, uniform: &FrameUniform, shadow: &Mat4, glass: Option<Glass>) -> [u32; EVERY] {
        let slot = &self.frames[self.slot];
        let planes = [maths::planes(&uniform.view_proj[0]), maths::planes(&uniform.view_proj[1])];
        let mut counts = [0u32; EVERY];
        // How near each of a list's draws comes to the eyes, metres, to draw the nearest first.
        let mut nearness: [Vec<f32>; EVERY] = std::array::from_fn(|_| Vec::new());
        // Whether the scope sees a ball, and how far from its camera something is as it shows it:
        // `zoom` times nearer, which is what its level of detail goes by.
        let glassed = |centre: [f32; 3], radius: f32| glass.as_ref().is_some_and(|glass| maths::ball_inside(&glass.planes, centre, radius));
        let (lens, zoom) = glass.as_ref().map_or((eye_of(scene), 1.0), |glass| (glass.eye, glass.zoom));
        let magnified = |centre: [f32; 3], radius: f32| ((0..3).map(|k| (centre[k] - lens[k]).powi(2)).sum::<f32>().sqrt() - radius) / zoom;
        let eye = eye_of(scene);
        let near = |centre: [f32; 3], radius: f32| (0..3).map(|k| (centre[k] - eye[k]).powi(2)).sum::<f32>().sqrt() - radius;
        let mut placed = 0usize;
        let mut stats = Stats::default();
        // SAFETY: the slot's buffers hold `MAX_DRAWS` places and `LISTS` lists of as many commands, and
        // the GPU is done with them (`begin` waited).
        let (places, commands) = unsafe { (std::slice::from_raw_parts_mut(slot.draws.mapped.cast::<[f32; 4]>(), MAX_DRAWS), std::slice::from_raw_parts_mut(slot.indirect.mapped.cast::<[u32; 5]>(), EVERY * MAX_DRAWS)) };
        for mesh in self.meshes.iter().flatten() {
            if placed == MAX_DRAWS {
                log::warn!("more than {MAX_DRAWS} meshes to draw: the rest are left out");
                break;
            }
            let offset: [f32; 3] = std::array::from_fn(|k| (mesh.origin[k] - scene.origin[k]) as f32);
            let centre: [f32; 3] = std::array::from_fn(|k| offset[k] + mesh.centre[k]);
            let (layer, list) = match mesh.kind {
                Kind::Terrain { layer } => (layer as f32, TERRAIN),
                Kind::Buildings => (0.0, BUILDINGS),
                Kind::Ribbons => (0.0, RIBBONS),
                Kind::Water => (0.0, WATER),
                Kind::Glass => (0.0, GLASS),
                Kind::Strung => (0.0, STRUNG),
            };
            // Glass is counted, and left out, with the buildings it is in, and so is what is strung.
            let counted = if list == GLASS || list == STRUNG { BUILDINGS } else { list };
            let seen = mesh.role.eyes && !self.hidden[counted] && planes.iter().any(|eye| maths::ball_inside(eye, centre, mesh.radius));
            // Whether a ball reaches into the shadow map: where it is there, and how far it reaches.
            let shadowed = |centre: [f32; 3], radius: f32| {
                let lit = |row: usize| shadow[row] * centre[0] + shadow[4 + row] * centre[1] + shadow[8 + row] * centre[2] + shadow[12 + row];
                let reach = radius / SHADOW_RADIUS;
                lit(0).abs() <= 1.0 + reach && lit(1).abs() <= 1.0 + reach
            };
            let casts = mesh.role.shadow && shadowed(centre, mesh.radius);
            let scoped = mesh.role.eyes && !self.hidden[counted] && glassed(centre, mesh.radius);
            if !seen && !casts && !scoped {
                continue;
            }
            places[placed] = [offset[0], offset[1], offset[2], layer];
            // Its parts, each tested as the whole was and those that follow on drawn as one; a mesh
            // that is not cut is one part.
            let whole = [Part { first: 0, count: mesh.slot.index_count, rank: 0, centre: mesh.centre, radius: mesh.radius }];
            let parts = if mesh.parts.is_empty() || self.hidden[WHOLE] { &whole[..] } else { &mesh.parts[..] };
            let about = |part: &Part| -> [f32; 3] { std::array::from_fn(|k| offset[k] + part.centre[k]) };
            let command = |first: u32, count: u32| [count, 1, mesh.slot.first_index + first, mesh.slot.base_vertex, placed as u32];
            if seen {
                // A higher layer of what is draped is drawn after every lower one, however near.
                let inside = |part: &Part| planes.iter().any(|eye| maths::ball_inside(eye, about(part), part.radius)).then(|| near(about(part), part.radius) + part.rank as f32 * LAYER_APART);
                parts::runs(parts, inside, |first, count, nearest| {
                    if (counts[list] as usize) < MAX_DRAWS {
                        commands[list * MAX_DRAWS + counts[list] as usize] = command(first, count);
                        counts[list] += 1;
                        nearness[list].push(nearest);
                        stats.draws += 1;
                        stats.triangles += count / 3;
                        stats.of[counted] += count / 3;
                    }
                });
            }
            if scoped {
                let through = |part: &Part| glassed(about(part), part.radius).then(|| magnified(about(part), part.radius));
                parts::runs(parts, through, |first, count, nearest| {
                    if (counts[SCOPED + list] as usize) < MAX_DRAWS {
                        commands[(SCOPED + list) * MAX_DRAWS + counts[SCOPED + list] as usize] = command(first, count);
                        counts[SCOPED + list] += 1;
                        nearness[SCOPED + list].push(nearest);
                        stats.scoped += count / 3;
                    }
                });
            }
            if casts {
                parts::runs(parts, |part| shadowed(about(part), part.radius).then_some(0.0), |first, count, _| {
                    if (counts[CASTERS] as usize) < MAX_DRAWS {
                        commands[CASTERS * MAX_DRAWS + counts[CASTERS] as usize] = command(first, count);
                        counts[CASTERS] += 1;
                        stats.casters += 1;
                        stats.shadow_triangles += count / 3;
                    }
                });
            }
            placed += 1;
        }
        // The trees: each grove seen takes the level its distance asks, and all the trees of a kind at
        // a level are one draw, the nearest grove's first. Hundreds of draws in an indirect list are
        // dear on the headset's GPU: a draw a grove was 5 ms for trees that are 0.4 ms of triangles.
        let mut seen: Vec<(f32, &Grove)> = Vec::new();
        let mut through: Vec<(f32, &Grove)> = Vec::new();
        let mut casting: Vec<Vec<&Grove>> = vec![Vec::new(); trees::SHAPES];
        for grove in self.groves.iter().flatten().filter(|_| !self.hidden[4]) {
            let centre: [f32; 3] = std::array::from_fn(|k| (grove.centre[k] - scene.origin[k]) as f32);
            if planes.iter().any(|eye| maths::ball_inside(eye, centre, grove.radius)) {
                seen.push((near(centre, grove.radius), grove));
            }
            if glassed(centre, grove.radius) {
                through.push((magnified(centre, grove.radius), grove));
            }
            let lit = |row: usize| shadow[row] * centre[0] + shadow[4 + row] * centre[1] + shadow[8 + row] * centre[2] + shadow[12 + row];
            let reach = grove.radius / SHADOW_RADIUS;
            if lit(0).abs() <= 1.0 + reach && lit(1).abs() <= 1.0 + reach {
                casting[grove.kind].push(grove);
            }
        }
        // Stretches of the trees' buffer, first and count, by level and shape, for the groves `seen`
        // from `from`, which shows things `zoom` times nearer than they are. Through `narrow`, a
        // scope's view, each tree is taken by itself and only if it is in it: a grove is far wider
        // than what a scope sees, and all of it drawn was most of the scope's triangles.
        let levelled = |mut seen: Vec<(f32, &Grove)>, from: [f32; 3], zoom: f32, narrow: Option<&[[f32; 4]; 5]>| {
            seen.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut eyed: Vec<Vec<(u32, u32)>> = vec![Vec::new(); trees::SHAPES * trees::LEVELS];
            for (distance, grove) in seen {
                let rock = trees::is_rock(grove.kind);
                let level = if rock { ROCK_LEVELS.iter().position(|&within| distance < within).unwrap_or(ROCK_LEVELS.len()) } else if distance >= TREE_ROUGH { trees::IMPOSTOR + 2 } else if distance >= TREE_CUT { trees::IMPOSTOR + 1 } else { 0 };
                if level > 0 && narrow.is_none() && grove.leant.is_empty() {
                    eyed[level * trees::SHAPES + grove.kind].push((grove.first, grove.count));
                    continue;
                }
                // A grove that reaches near: each tree by how far its own foot is.
                let from: [f32; 3] = std::array::from_fn(|k| (scene.origin[k] - grove.centre[k]) as f32 + from[k]);
                let within = ROCK_LEVELS.map(|within| (within * zoom).powi(2));
                let (leafy, solid, cut, rough) = ((TREE_NEAR * zoom).powi(2), (TREE_FAR * zoom).powi(2), (TREE_CUT * zoom).powi(2), (TREE_ROUGH * zoom).powi(2));
                for (at, (tree, place)) in (grove.first..).zip(&grove.places).enumerate() {
                    if let Some(planes) = narrow {
                        let middle = [(grove.centre[0] - scene.origin[0]) as f32 + place[0], (grove.centre[1] - scene.origin[1]) as f32 + place[1] + TREE_REACH * 0.6, (grove.centre[2] - scene.origin[2]) as f32 + place[2]];
                        if !maths::ball_inside(planes, middle, TREE_REACH) {
                            continue;
                        }
                    }
                    let far = (0..3).map(|k| (place[k] - from[k]).powi(2)).sum::<f32>();
                    if rock {
                        let level = if narrow.is_some() { within.iter().position(|&within| far < within).unwrap_or(within.len()) } else { usize::from(far >= within[0]) };
                        eyed[level * trees::SHAPES + grove.kind].push((tree, 1));
                        continue;
                    }
                    // A felled tree is never its impostor, whose pictures are of one standing.
                    let level = if far < leafy { 0 } else if far < solid || grove.leant.get(at).is_some_and(|&leant| leant) { 1 } else if far < cut { trees::IMPOSTOR } else if far < rough { trees::IMPOSTOR + 1 } else { trees::IMPOSTOR + 2 };
                    eyed[level * trees::SHAPES + grove.kind].push((tree, 1));
                    // What is solid of a tree's cards has their edges laid over it.
                    if level < trees::IMPOSTOR {
                        eyed[trees::EDGES * trees::SHAPES + grove.kind].push((tree, 1));
                    }
                }
            }
            eyed
        };
        let eyed = levelled(seen, eye, 1.0, None);
        let through = levelled(through, lens, zoom, glass.as_ref().map(|glass| &glass.planes));
        let casting: Vec<Vec<(u32, u32)>> = casting.iter().map(|groves| groves.iter().map(|grove| (grove.first, grove.count)).collect()).collect();
        // SAFETY: the slot's order holds `ORDERED` places a tree the scene can hold.
        let order = unsafe { std::slice::from_raw_parts_mut(slot.order.mapped.cast::<u32>(), MAX_TREES as usize * ORDERED) };
        let mut ordered = 0usize;
        // The list a stretch of `levelled` is drawn in, the level of the shape it is drawn as, and its kind.
        let listed = |at: usize| {
            let (level, kind) = (at / trees::SHAPES, at % trees::SHAPES);
            match level {
                _ if trees::is_rock(kind) => (ROCKS, level, kind),
                trees::EDGES => (LEAF_EDGES, level, kind),
                // An impostor: cut pixel by pixel within the outline that reaches past it, or solid to one.
                trees::IMPOSTOR if self.hidden[NO_CUT] => (IMPOSTORS, level + 1, kind),
                trees::IMPOSTOR => (CUT_IMPOSTORS, level, kind),
                _ if level > trees::IMPOSTOR => (IMPOSTORS, level, kind),
                _ => (TREES, level, kind),
            }
        };
        let eyes = eyed.iter().enumerate().map(|(at, groves)| (listed(at).0, listed(at).1, listed(at).2, groves));
        let scopes = through.iter().enumerate().map(|(at, groves)| (SCOPED + listed(at).0, listed(at).1, listed(at).2, groves));
        // Whether a stretch is edges laid over a solid, which `NO_EDGES` leaves out.
        let over = |at: usize| at / trees::SHAPES == trees::EDGES && !trees::is_rock(at % trees::SHAPES);
        let eyes = eyes.zip((0..).map(over));
        let scopes = scopes.zip((0..).map(over));
        let draws = eyes.chain(scopes).chain(casting.iter().enumerate().map(|(kind, groves)| ((TREE_CASTERS, trees::CAST, kind, groves), false)));
        for ((list, level, kind, groves), edges) in draws {
            let Some(shapes) = self.tree_shapes[kind].filter(|_| !groves.is_empty() && !([IMPOSTORS, CUT_IMPOSTORS].contains(&(list % LISTS)) && self.hidden[NO_IMPOSTORS])) else { continue };
            if edges && self.hidden[NO_EDGES] {
                continue;
            }
            let first = ordered;
            for &(from, count) in groves {
                for (to, tree) in order[ordered..].iter_mut().zip(from..from + count) {
                    *to = tree;
                }
                ordered += count as usize;
            }

            let (shape, trees) = (shapes[level], (ordered - first) as u32);
            commands[list * MAX_DRAWS + counts[list] as usize] = [shape.index_count, trees, shape.first_index, shape.base_vertex, first as u32];
            counts[list] += 1;
            if list >= SCOPED {
                stats.scoped += shape.index_count / 3 * trees;
            } else if list != TREE_CASTERS {
                stats.draws += 1;
                stats.triangles += shape.index_count / 3 * trees;
                stats.of[4] += shape.index_count / 3 * trees;
            } else {
                stats.casters += 1;
                stats.shadow_triangles += shape.index_count / 3 * trees;
            }
        }
        // The bodies: those of a shape are one draw, its instances a stretch of the frame's rows.
        // Those the eyes see, those that cast, the panes the eyes see through, and what a scope sees
        // of the first and the last.
        let mut rows: [Vec<(ShapeId, [f32; 16])>; 5] = Default::default();
        let scarred = moving.scars.len().min(MAX_SCARS);
        // SAFETY: the slot's buffer holds `MAX_SCARS` scars, and the GPU is done with it.
        unsafe { std::ptr::copy_nonoverlapping(moving.scars.as_ptr(), slot.scars.mapped.cast::<Scar>(), scarred) };
        for body in moving.bodies {
            let Some(Some(shape)) = self.shapes.get(body.shape.0 as usize) else { continue };
            // Nothing of no size is drawn: its faces would have no way to look.
            if body.scale <= 0.0 {
                continue;
            }
            let offset: [f32; 3] = std::array::from_fn(|k| (body.position[k] - scene.origin[k]) as f32);
            let turned = maths::rotate(body.orientation, shape.centre);
            let centre: [f32; 3] = std::array::from_fn(|k| offset[k] + turned[k] * body.scale);
            let radius = shape.radius * body.scale;
            // The shader takes the size from the quaternion's length, squared (`spun`).
            let [x, y, z, w] = body.orientation.map(|c| c * body.scale.sqrt());
            let [r, g, b, gloss] = body.finish.row();
            // Only the scars this frame has, and none at all on a body of no colour of its own.
            let Scars { first, count, grime } = body.finish.scars;
            let count = count.min((scarred as u32).saturating_sub(first));
            // How clear a pane is, under nought for what is not glass (`hull_fs`).
            let clear = body.finish.clear.map_or(-1.0, |clear| if self.hidden[SOLID_PANES] { 0.0 } else { clear });
            let row = (body.shape, [offset[0], offset[1], offset[2], body.glow, x, y, z, w, r, g, b, gloss, first as f32, count as f32, grime, clear]);
            // What is seen through is a list of its own; the solid bodies' and it share the room.
            let seen = if clear > 0.0 { 2 } else { 0 };
            if planes.iter().any(|eye| maths::ball_inside(eye, centre, radius)) && rows[0].len() + rows[2].len() < MAX_BODIES {
                rows[seen].push(row);
            }
            if glassed(centre, radius) && rows[3].len() + rows[4].len() < MAX_BODIES {
                rows[3 + seen / 2].push(row);
            }
            let lit = |row: usize| shadow[row] * centre[0] + shadow[4 + row] * centre[1] + shadow[8 + row] * centre[2] + shadow[12 + row];
            let reach = radius / SHADOW_RADIUS;
            if body.glow <= 0.0 && clear <= 0.0 && lit(0).abs() <= 1.0 + reach && lit(1).abs() <= 1.0 + reach && rows[1].len() < MAX_BODIES {
                rows[1].push(row);
            }
        }
        // The figures likewise, a row for each part: all of one skinned shape are one draw. Each is
        // culled where its pose carries it, and a pose reaches further than the shape as it was
        // bound does (an arm out, a body lying down).
        let posed = moving.joints.len().min(MAX_JOINTS);
        // SAFETY: the slot's buffer holds `MAX_JOINTS` matrices, and the GPU is done with it.
        unsafe { std::ptr::copy_nonoverlapping(moving.joints.as_ptr(), slot.joints.mapped.cast::<Affine>(), posed) };
        let mut parts: [Vec<(u32, [f32; 16])>; 3] = Default::default();
        for figure in moving.figures {
            if figure.pose as usize >= posed {
                continue;
            }
            let offset: [f32; 3] = std::array::from_fn(|k| (figure.position[k] - scene.origin[k]) as f32);
            let [x, y, z, w] = figure.orientation;
            for part in figure.parts.iter().flatten() {
                let Some(shape) = self.figure_shapes.get(part.0 as usize) else { continue };
                let turned = maths::rotate(figure.orientation, posed_centre(shape, &moving.joints[..posed], figure.pose as usize));
                let centre: [f32; 3] = std::array::from_fn(|k| offset[k] + turned[k]);
                let radius = shape.shape.radius + FIGURE_REACH;
                let [r, g, b] = figure.outfit.unwrap_or([-1.0, 0.0, 0.0]);
                let row = [offset[0], offset[1], offset[2], figure.pose as f32, x, y, z, w, r, g, b, f32::from(figure.skin), 0.0, 0.0, 0.0, 0.0];
                // Further off, a coarser level of it.
                let distance = (0..3).map(|k| (centre[k] - eye[k]).powi(2)).sum::<f32>().sqrt();
                let seen = shape.levels.iter().rev().find(|&&(from, _)| distance >= from).map_or(part.0, |&(_, level)| level);
                if planes.iter().any(|eye| maths::ball_inside(eye, centre, radius)) && parts[0].len() < MAX_PARTS {
                    parts[0].push((seen, row));
                }
                let lit = |row: usize| shadow[row] * centre[0] + shadow[4 + row] * centre[1] + shadow[8 + row] * centre[2] + shadow[12 + row];
                let reach = radius / SHADOW_RADIUS;
                if lit(0).abs() <= 1.0 + reach && lit(1).abs() <= 1.0 + reach && parts[1].len() < MAX_PARTS {
                    parts[1].push((shape.caster, row));
                }
                if glassed(centre, radius) && parts[2].len() < MAX_PARTS {
                    let distance = magnified(centre, 0.0);
                    parts[2].push((shape.levels.iter().rev().find(|&&(from, _)| distance >= from).map_or(part.0, |&(_, level)| level), row));
                }
            }
        }
        // SAFETY: the slot's buffer holds three rows a body and three a part a frame draws at most:
        // each is seen once at most by the eyes and once by a scope, and casts once at most.
        let written = unsafe { std::slice::from_raw_parts_mut(slot.bodies.mapped.cast::<[f32; 16]>(), (MAX_BODIES + MAX_PARTS) * 3) };
        let mut row = 0usize;
        for (list, rows) in [FIGURES, FIGURE_CASTERS, SCOPED + FIGURES].into_iter().zip(&mut parts) {
            rows.sort_by_key(|(shape, _)| *shape);
            for stretch in rows.chunk_by(|a, b| a.0 == b.0) {
                let shape = &self.figure_shapes[stretch[0].0 as usize].shape;
                for (to, (_, part)) in written[row..].iter_mut().zip(stretch) {
                    *to = *part;
                }
                let (count, triangles) = (stretch.len() as u32, shape.slot.index_count / 3 * stretch.len() as u32);
                commands[list * MAX_DRAWS + counts[list] as usize] = [shape.slot.index_count, count, shape.slot.first_index, shape.slot.base_vertex, row as u32];
                counts[list] += 1;
                row += stretch.len();
                if list >= SCOPED {
                    stats.scoped += triangles;
                } else if list == FIGURES {
                    stats.draws += 1;
                    stats.triangles += triangles;
                    stats.figures += count;
                } else {
                    stats.casters += 1;
                    stats.shadow_triangles += triangles;
                }
            }
        }
        for (list, rows) in [BODIES, BODY_CASTERS, PANES, SCOPED + BODIES, SCOPED + PANES].into_iter().zip(&mut rows) {
            rows.sort_by_key(|(shape, _)| *shape);
            for stretch in rows.chunk_by(|a, b| a.0 == b.0) {
                let Some(shape) = &self.shapes[stretch[0].0.0 as usize] else { continue };
                for (to, (_, body)) in written[row..].iter_mut().zip(stretch) {
                    *to = *body;
                }
                let (count, triangles) = (stretch.len() as u32, shape.slot.index_count / 3 * stretch.len() as u32);
                commands[list * MAX_DRAWS + counts[list] as usize] = [shape.slot.index_count, count, shape.slot.first_index, shape.slot.base_vertex, row as u32];
                counts[list] += 1;
                row += stretch.len();
                if list >= SCOPED {
                    stats.scoped += triangles;
                } else if list != BODY_CASTERS {
                    stats.draws += 1;
                    stats.triangles += triangles;
                    stats.bodies += count;
                } else {
                    stats.casters += 1;
                    stats.shadow_triangles += triangles;
                }
            }
        }
        // Nearest first: the GPU drops a pixel hidden by what is drawn already, but shades one hidden
        // by what comes after it. Unsorted, a wood was shaded many trees deep. The water and the glass
        // are laid over what is behind them, so the furthest first.
        for (list, nearness) in nearness.iter().enumerate() {
            let listed = &mut commands[list * MAX_DRAWS..][..nearness.len()];
            let mut sorted: Vec<(f32, [u32; 5])> = nearness.iter().copied().zip(listed.iter().copied()).collect();
            let kind = list % LISTS;
            sorted.sort_by(|a, b| if kind == WATER || kind == GLASS || kind == STRUNG { b.0.total_cmp(&a.0) } else { a.0.total_cmp(&b.0) });
            for (to, (_, command)) in listed.iter_mut().zip(sorted) {
                *to = command;
            }
        }
        self.stats = stats;
        counts
    }

    /// Frees everything made in `new`, and the device if the engine made it.
    ///
    /// # Safety
    ///
    /// The GPU must be idle and every target freed.
    pub unsafe fn destroy(mut self) {
        unsafe {
            let d = &self.gpu.device;
            for slot in self.frames.drain(..) {
                self.gpu.free_buffer(slot.order);
                d.destroy_fence(slot.fence, None);
                for buffer in [slot.uniform, slot.scope_uniform, slot.draws, slot.indirect, slot.bodies, slot.joints, slot.puffs, slot.scars, slot.marks, slot.ruts, slot.streaks].into_iter().chain(slot.spent) {
                    self.gpu.free_buffer(buffer);
                }
            }
            for staging in self.uploads.drain(..).map(|(_, staging)| staging).chain(self.day_staging.take()) {
                self.gpu.free_buffer(staging);
            }
            d.destroy_query_pool(self.queries, None);
            d.destroy_command_pool(self.commands, None);
            d.destroy_descriptor_pool(self.pool, None);
            for pipeline in [self.overlay, self.hud, self.caster, self.tree_caster, self.body_caster, self.figure_caster].into_iter().chain(self.looks.all()).chain(self.scope_looks.all()) {
                d.destroy_pipeline(pipeline, None);
            }
            d.destroy_pipeline_layout(self.layout, None);
            self.gpu.free_buffer(self.figure_vertices);
            self.gpu.free_buffer(self.figure_indices);
            d.destroy_descriptor_set_layout(self.set_layout, None);
            d.destroy_framebuffer(self.shadow_frame, None);
            d.destroy_framebuffer(self.lens.frame, None);
            self.gpu.free_image(self.lens.picture);
            self.gpu.free_image(self.lens.colour);
            self.gpu.free_image(self.lens.depth);
            d.destroy_render_pass(self.scope_pass, None);
            d.destroy_sampler(self.shadow_sampler, None);
            d.destroy_sampler(self.ground_sampler, None);
            d.destroy_sampler(self.day_sampler, None);
            self.clouds.destroy(&self.gpu);
            self.bark.destroy(&self.gpu);
            d.destroy_render_pass(self.eyes_pass, None);
            d.destroy_render_pass(self.shadow_pass, None);
            self.gpu.free_image(self.ground);
            self.gpu.free_image(self.atlas);
            self.gpu.free_image(self.sward);
            self.gpu.free_image(self.leaves);
            self.gpu.free_buffer(self.outlines);
            let [colours, depths] = self.impostors;
            self.gpu.free_image(colours);
            self.gpu.free_image(depths);
            self.gpu.free_image(self.map_tiles);
            self.gpu.free_image(self.pictures);
            self.gpu.free_image(self.horizon);
            self.gpu.free_image(self.shadow);
            self.gpu.free_image(self.day);
            self.gpu.free_buffer(self.tree_buffer);
            self.gpu.free_buffer(self.particle_buffer);
            self.arena.destroy(&self.gpu);
            self.gpu.destroy();
        }
    }
}

/// The middle of the two eyes, metres about the frame's origin: where distances are measured from.
fn eye_of(scene: &Scene) -> [f32; 3] {
    std::array::from_fn(|k| (scene.eyes[0].position[k] + scene.eyes[1].position[k]) * 0.5)
}

/// The side of each mip level of a texture `side` texels a side, down to one texel.
pub fn mip_sizes(side: u32) -> Vec<u32> {
    let mut sizes = vec![side.max(1)];
    while *sizes.last().expect("one level") > 1 {
        sizes.push(sizes.last().expect("one level") / 2);
    }
    sizes
}

/// The matrix from metres about the frame's origin into the shadow map: a box `SHADOW_RADIUS` to each
/// side of a point ahead of the head, seen from the sun. Its middle moves a whole texel at a time in the
/// world, so the shadows' edges do not crawl as the head moves.
fn shadow_matrix(scene: &Scene) -> Mat4 {
    let sun = scene.light.towards;
    let cross = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let unit = |v: [f32; 3]| {
        let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-9);
        v.map(|c| c / length)
    };
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let right = unit(cross([0.0, 1.0, 0.0], sun));
    let up = cross(sun, right);
    // The middle: between the eyes, pushed the way they look along the ground.
    let (a, b) = (scene.eyes[0], scene.eyes[1]);
    let ahead = maths::rotate(a.orientation, [0.0, 0.0, -1.0]);
    let flat = unit([ahead[0], 0.0, ahead[2]]);
    let middle: [f32; 3] = std::array::from_fn(|k| (a.position[k] + b.position[k]) * 0.5 + flat[k] * SHADOW_RADIUS * 0.5);
    // Snapped to the map's texels where they lie in the world, not about the frame's origin.
    let texel = f64::from(2.0 * SHADOW_RADIUS / SHADOW_SIZE as f32);
    let along = |axis: [f32; 3]| {
        let origin: f64 = (0..3).map(|k| f64::from(axis[k]) * scene.origin[k]).sum();
        let world = origin + f64::from(dot(axis, middle));
        ((world / texel).round() * texel - origin) as f32
    };
    let (cx, cy, cz) = (along(right), along(up), dot(sun, middle));
    let (r, depth) = (SHADOW_RADIUS, SHADOW_DEPTH);
    let mut m = [0.0; 16];
    for k in 0..3 {
        m[k * 4] = right[k] / r;
        m[k * 4 + 1] = up[k] / r;
        m[k * 4 + 2] = -sun[k] / (2.0 * depth);
    }
    m[12] = -cx / r;
    m[13] = -cy / r;
    m[14] = (cz + depth) / (2.0 * depth);
    m[15] = 1.0;
    m
}

/// Fails unless `data` is a mesh the arena can hold.
fn check(data: &MeshData) -> Result<()> {
    if !data.indices.len().is_multiple_of(3) || data.indices.iter().any(|&i| i as usize >= data.vertices.len()) {
        bail!("a mesh's indices do not fit its vertices");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_frames_uniform_fits_what_the_headsets_gpu_keeps_on_chip() {
        // Qualcomm's Adreno guidance: the uniform blocks a shader reads should add up to under 90 %
        // of 8 KiB, or the GPU reads them from memory.
        assert!(size_of::<FrameUniform>() <= 7372, "{} bytes", size_of::<FrameUniform>());
    }

    #[test]
    fn a_finish_tells_the_shader_its_paint_and_gloss_and_marks_none_and_no_rim_under_nought() {
        assert_eq!(Finish::PLAIN.row(), [-1.0, 0.0, 0.0, -1.0]);
        assert_eq!(Finish::FIGURE.row(), [-1.0, 0.0, 0.0, 0.0]);
        let red = Finish::painted(Some(0xff0000), Finish::GLOSS).row();
        assert_eq!(red, [1.0, 0.0, 0.0, Finish::GLOSS]);
        assert_eq!(Finish::painted(None, Finish::MATT).row(), [-1.0, 0.0, 0.0, Finish::MATT]);
    }

    #[test]
    fn a_figures_part_is_culled_where_the_joint_most_of_it_follows_holds_it_not_where_it_was_bound() {
        // A gun bound in the hand at the soldier's side, 1.35 m up: most of it follows joint 2, a
        // little of it joint 0.
        let skin = [Skin { joints: [2, 0, 0, 0], weights: [255, 0, 0, 0] }, Skin { joints: [2, 0, 0, 0], weights: [200, 55, 0, 0] }, Skin { joints: [0, 0, 0, 0], weights: [255, 0, 0, 0] }];
        assert_eq!(anchor_of(&skin), 2);
        let bound = [-1.06, 1.35, 0.08];
        let shape = FigureShape { shape: Shape { slot: Slot { base_vertex: 0, vertex_count: 3, first_index: 0, index_count: 3 }, centre: bound, radius: 0.5 }, anchor: 2, levels: Vec::new(), caster: 0 };
        // Held from the eyes, a pose whose joint 2 carries it half a metre ahead and a little down.
        let held: Affine = [1.0, 0.0, 0.0, 1.16, 0.0, 1.0, 0.0, -1.65, 0.0, 0.0, 1.0, -0.58];
        let joints = [rig::IDENTITY, rig::IDENTITY, rig::IDENTITY, rig::IDENTITY, held];
        let centre = posed_centre(&shape, &joints, 2);
        assert!(centre.iter().zip([0.1, -0.3, -0.5]).all(|(a, b)| (a - b).abs() < 1e-5), "{centre:?}");
        // A pose that does not reach that far leaves the ball where it was bound.
        assert_eq!(posed_centre(&shape, &joints[..3], 2), bound);
    }

    fn apply(m: &Mat4, p: [f32; 3]) -> [f32; 3] {
        std::array::from_fn(|row| m[row] * p[0] + m[4 + row] * p[1] + m[8 + row] * p[2] + m[12 + row])
    }

    fn scene(origin: [f64; 3]) -> Scene {
        let eye = Eye { position: [0.0, 1.6, 0.0], orientation: [0.0, 0.0, 0.0, 1.0], left: -1.0, right: 1.0, up: 1.0, down: -1.0 };
        Scene { origin, eyes: [eye; 2], light: Light::noon(), waves: 0.0, overlay: Overlay::default(), under_water: false, clock: 0.0, scope: None }
    }

    #[test]
    fn mips_halve_down_to_one_texel() {
        assert_eq!(mip_sizes(250), [250, 125, 62, 31, 15, 7, 3, 1]);
    }

    #[test]
    fn the_shadow_map_holds_the_ground_ahead_and_puts_what_is_nearer_the_sun_first() {
        let scene = scene([1234.5, 0.0, -987.25]);
        let m = shadow_matrix(&scene);
        // The eyes look along -z: the ground half a radius ahead is near the map's middle.
        let ahead = apply(&m, [0.0, 0.0, -SHADOW_RADIUS * 0.5]);
        assert!(ahead[0].abs() < 0.05 && ahead[1].abs() < 0.05, "{ahead:?}");
        assert!(ahead[2] > 0.0 && ahead[2] < 1.0);
        let sun = scene.light.towards;
        let higher = apply(&m, [sun[0] * 10.0, sun[1] * 10.0, -SHADOW_RADIUS * 0.5 + sun[2] * 10.0]);
        assert!(higher[2] < ahead[2], "towards the sun is nearer in the map");
        assert!((higher[0] - ahead[0]).abs() < 1e-4 && (higher[1] - ahead[1]).abs() < 1e-4, "and straight over it");
    }

    #[test]
    fn the_shadow_map_moves_by_whole_texels_as_the_frames_origin_moves() {
        let texel = 2.0 * SHADOW_RADIUS / SHADOW_SIZE as f32;
        // The same place in the world, seen from two origins a little apart.
        let (a, b) = (scene([100.0, 0.0, 100.0]), scene([100.37, 0.0, 99.81]));
        let place = [140.0f64, 3.0, 60.0];
        let seen = |s: &Scene| apply(&shadow_matrix(s), std::array::from_fn(|k| (place[k] - s.origin[k]) as f32));
        let (pa, pb) = (seen(&a), seen(&b));
        for k in 0..2 {
            let texels = (pa[k] - pb[k]) * SHADOW_RADIUS / texel;
            assert!((texels - texels.round()).abs() < 0.02, "axis {k} moved {texels} texels");
        }
    }
}
