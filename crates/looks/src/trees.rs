//! How trees and rocks are drawn (the browser's `render/trees.ts` and `rocks.ts`; the Quest's
//! `vkengine/src/trees.rs` and the groves of `vkengine/src/world.rs`): what each kind of tree is made of
//! and its colours, how a leafy crown and a spruce's tiers are shaded, the bark, each rock's carvings,
//! the stones rocks are of, how far off each is drawn coarser, and how every tree and rock is turned,
//! tinted and sunk by where it stands, the same in both clients. The building of the shapes is written
//! in each client.
//!
//! Every shade here is a multiplier on linear colour, as the browser paints.

use crate::ByClient;
use shared::world::{TREE_BIRCH, TREE_BROADLEAF, TREE_BUSH, TREE_COLUMNAR, TREE_FLAG, TREE_LOWWIDE, TREE_ORNAMENTAL, TREE_PINE, TREE_ROCK_BOULDER, TREE_ROCK_SLAB, TREE_SPRUCE};

/// The trunks that wear bark, sRGB: a trunk is told to have it by its colour, so no other part may
/// take these.
pub const TRUNK_BARK: u32 = 0x6e5745;
pub const TRUNK_BIRCH: u32 = 0xe9e5d9;

/// One piece of a tree, in its unit space (its foot at the origin, `y` 0 to 1 over its height, its
/// crown's radius 1), with its colour, sRGB. A tree is drawn scaled by its crown and its height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    /// Upright from `y0` to `y1`, `radius` wide at its foot and four fifths of that at its top.
    Trunk { colour: u32, y0: f32, y1: f32, radius: f32 },
    /// A ball about `(x, y, z)`, `rx` wide and `ry` high.
    Crown { colour: u32, x: f32, y: f32, z: f32, rx: f32, ry: f32 },
    /// A cone from `y0`, where it is `radius` wide, to its point at `y1`.
    Cone { colour: u32, y0: f32, y1: f32, radius: f32 },
}

const fn trunk(colour: u32, y1: f32, radius: f32) -> Part {
    Part::Trunk { colour, y0: 0.0, y1, radius }
}

const fn crown(colour: u32, y: f32, rx: f32, ry: f32) -> Part {
    Part::Crown { colour, x: 0.0, y, z: 0.0, rx, ry }
}

/// What each kind of tree is made of. A spruce's three cones each reach well into the next, so its
/// outline is a soft stack rather than deep notches. A bush is one wide, low mound. An orienteering
/// flag, over a crown of 0.3 m, is a thin white pole, a red pennant at its top and the dark cup it
/// stands in.
pub const TREES: [(u8, &[Part]); 9] = [
    (TREE_BIRCH, &[trunk(TRUNK_BIRCH, 0.7, 0.07), crown(0x9bd36b, 0.64, 1.0, 0.38)]),
    (TREE_PINE, &[trunk(TRUNK_BARK, 0.85, 0.08), crown(0x4f8f4a, 0.74, 0.9, 0.12), Part::Crown { colour: 0x5a9a50, x: 0.15, y: 0.9, z: 0.0, rx: 0.6, ry: 0.1 }]),
    (
        TREE_SPRUCE,
        &[
            trunk(TRUNK_BARK, 0.2, 0.09),
            Part::Cone { colour: 0x2f6b4a, y0: 0.12, y1: 0.7, radius: 1.0 },
            Part::Cone { colour: 0x2f6b4a, y0: 0.42, y1: 0.86, radius: 0.76 },
            Part::Cone { colour: 0x35764f, y0: 0.66, y1: 1.0, radius: 0.52 },
        ],
    ),
    (TREE_ORNAMENTAL, &[trunk(TRUNK_BARK, 0.55, 0.05), crown(0xa7d65c, 0.68, 1.0, 0.32)]),
    (TREE_BROADLEAF, &[trunk(TRUNK_BARK, 0.55, 0.06), crown(0x4fae4a, 0.68, 1.0, 0.32), Part::Crown { colour: 0x5cbc54, x: 0.2, y: 0.82, z: 0.1, rx: 0.65, ry: 0.2 }]),
    (TREE_COLUMNAR, &[trunk(TRUNK_BARK, 0.3, 0.13), crown(0x6fbf5a, 0.6, 1.0, 0.4)]),
    (TREE_LOWWIDE, &[trunk(TRUNK_BARK, 0.35, 0.045), crown(0x9bbf7a, 0.58, 1.0, 0.45)]),
    (TREE_BUSH, &[crown(0x3f8f45, 0.45, 1.0, 0.5)]),
    (TREE_FLAG, &[trunk(0xf4f4f0, 1.0, 0.04), Part::Crown { colour: 0xe0302a, x: 0.55, y: 0.9, z: 0.0, rx: 0.55, ry: 0.06 }, trunk(0x1a1a18, 0.004, 0.4)]),
];

/// What tree `kind` is made of; nothing for the kinds that are not trees (rocks and the disc golf basket).
pub fn parts(kind: u8) -> &'static [Part] {
    TREES.iter().find(|(listed, _)| *listed == kind).map_or(&[], |(_, parts)| *parts)
}

/// How a kind's crown is drawn near: clumps of leaves round a dark core, built at the kind's usual
/// height over its crown's radius (`aspect`, `trees::size` in osm-import), so the clumps are round in
/// metres. Its normals are those of that shape too.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leafy {
    pub aspect: f32,
    /// Whether each of its crowns is leafy, or only the widest, the others left to it.
    pub every: bool,
    /// A clump's radius over the crown's smaller radius, and the most clumps besides the core.
    pub clump: f32,
    pub most: u32,
    /// Tufts tried over each clump, those facing inward left out.
    pub tufts: u32,
    /// The core's size over what fills the crown: under 1 leaves gaps between the clumps to see through.
    pub core: f32,
    /// Branches from the trunk into the lowest clumps, and strands of leaves hanging under each clump,
    /// as a birch's twigs do.
    pub limbs: u32,
    pub hang: u32,
    /// Leaf cards tried over each clump in place of its tufts (`LEAF_SPRAY`), those facing inward left
    /// out; with them the strands are cards too. None: tufts and strands are solid.
    pub cards: u32,
    /// Further clumps of leaf cards alone, where `most` clumps leave a crown of cards thin.
    pub more: u32,
    /// Whether its cards show a pine's bough of needles (`PINE_SPRAY`), not leaves.
    pub needles: bool,
}

/// The usual crown: clumps about a fifth of its width, a full core, tufts all over, no hanging strands;
/// in the browser, leaf cards in their place.
pub const CROWN: Leafy = Leafy { aspect: 1.0, every: false, clump: 0.42, most: 12, tufts: 14, core: 1.0, limbs: 4, hang: 0, cards: 22, more: 0, needles: false };

/// The kinds whose crowns are leafy near. A birch's crown is airy: smaller clumps, gaps to its white
/// branches, strands of twigs hanging down. A pine's two flat crowns both turn leafy, a layered umbrella
/// of clumps on its tall trunk, each with fewer clumps and fewer cards, as pines are many in a forest, and
/// its cards show boughs of needles. A columnar tree's crown is tall, so it has more clumps of cards. A bush is a dense
/// mound of big clumps with no trunk or branches, and takes about as few as a pine's crown.
pub const LEAFY: [(u8, Leafy); 7] = [
    (TREE_BROADLEAF, Leafy { aspect: 2.8, ..CROWN }),
    (TREE_ORNAMENTAL, Leafy { aspect: 3.0, ..CROWN }),
    (TREE_LOWWIDE, Leafy { aspect: 2.3, ..CROWN }),
    (TREE_BIRCH, Leafy { aspect: 5.5, clump: 0.32, most: 16, tufts: 6, core: 0.65, limbs: 9, hang: 4, ..CROWN }),
    (TREE_COLUMNAR, Leafy { aspect: 10.7, more: 20, ..CROWN }),
    (TREE_PINE, Leafy { aspect: 6.4, every: true, most: 7, cards: 10, more: 4, needles: true, ..CROWN }),
    (TREE_BUSH, Leafy { aspect: 1.0, clump: 0.6, most: 9, tufts: 10, limbs: 0, ..CROWN }),
];

/// A crown's leaf cards, which the browser draws in place of its clumps and core: flat cards round where
/// each clump would be and hanging under it, each cut to the outlines of a spray of leaves, a twig with
/// leaves down both its sides. The sprays are drawn once into a picture (`leafspray.ts`): a cluster of
/// five twigs on a square, and two strands each half as wide as long.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LeafSpray {
    /// The side of the cluster's square in the picture, texels, and how many texels either side of an
    /// outline its coverage runs from none to whole.
    pub px: u32,
    pub spread: f32,
    /// The leaves on each of the cluster's three twigs, and on a strand.
    pub leaves: [u32; 2],
    /// A leaf's length over the square's side, how much smaller and larger one may be, and its width
    /// over its length.
    pub length: f32,
    pub sizes: [f32; 2],
    pub width: f32,
    /// The powers its outline is drawn with: half its width `u` of the way from stalk to tip goes as
    /// `u^a (1 - u)^b`, widest `a / (a + b)` of the way and drawn out to a point.
    pub blade: [f32; 2],
    /// How much lighter or darker one leaf is than the next, how much its two halves differ about the
    /// midrib, and the share of yellowed leaves.
    pub tone: f32,
    pub fold: f32,
    pub yellowed: f32,
    /// A cluster card's side and a strand card's length, least and most, over the clump's radius.
    pub card: f32,
    pub strand: [f32; 2],
    /// How far a cluster card lifts off the clump's surface, least and most, radians, and how far its
    /// tip is drawn toward the ground as it lies (up, below 0).
    pub lift: [f32; 2],
    pub droop: f32,
}

pub const LEAF_SPRAY: LeafSpray = LeafSpray {
    px: 256,
    spread: 4.0,
    leaves: [6, 12],
    length: 0.21,
    sizes: [0.8, 1.1],
    width: 0.72,
    blade: [0.5, 1.2],
    tone: 0.16,
    fold: 0.09,
    yellowed: 0.05,
    card: 1.5,
    strand: [1.2, 1.9],
    lift: [0.2, 0.9],
    droop: 0.6,
};

/// A pine's bough in the same picture, which its crowns' cards show: a forked twig with a brush of long
/// needles at each end and along it, thick enough in its middle to still show from far off.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PineSpray {
    /// The brushes on a bough and the needles in each.
    pub brushes: u32,
    pub needles: u32,
    /// A needle's length over the square's side, how much shorter one may be, and its width over the
    /// square's side.
    pub length: f32,
    pub shortest: f32,
    pub width: f32,
    /// How far either side of its twig's way a brush's needles fan, radians.
    pub fan: f32,
    /// How much lighter or darker one needle is than the next.
    pub tone: f32,
    /// A card's side over the clump's radius, how far it lifts off the clump's surface, least and most,
    /// radians, and how far its tip is drawn toward the ground (below 0: a pine's boughs turn up).
    pub card: f32,
    pub lift: [f32; 2],
    pub droop: f32,
}

pub const PINE_SPRAY: PineSpray = PineSpray { brushes: 7, needles: 46, length: 0.23, shortest: 0.55, width: 0.024, fan: 1.9, tone: 0.2, card: 1.7, lift: [0.2, 0.8], droop: -0.35 };

/// How kind `kind`'s crown is drawn near, if it is leafy.
pub fn leafy(kind: u8) -> Option<Leafy> {
    LEAFY.iter().find(|(listed, _)| *listed == kind).map(|(_, leafy)| *leafy)
}

/// How a leafy crown's leaves are lit: darker toward its middle and underneath, a little warmer on top,
/// each clump a shade of its own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leaves {
    /// The light deep in the crown, and how much more on its skin: from `from` of the way out, over
    /// `over` more of it.
    pub inner: f32,
    pub from: f32,
    pub over: f32,
    /// The light at the bottom of the crown over the top's, and how much warmer the top is (red up and
    /// twice that of blue down).
    pub below: f32,
    pub warm: f32,
    /// The core's shade, and each clump's, the least and how much more at most.
    pub core: f32,
    pub clump: [f32; 2],
    /// How far a clump's skin is pushed in and out, over its radius: lumpy rather than round.
    pub lumps: f32,
    /// How much of a leaf's normal is its own clump's round one, the rest the whole crown's: the many
    /// small faces shade as a few soft balls, as painted foliage does, rather than as facets.
    pub own: f32,
    /// How far in from the crown's skin a clump's middle sits, over its radius, and how far its way out
    /// is turned at random, each of x, y and z.
    pub inset: f32,
    pub lean: f32,
    /// A tuft's reach over its clump's radius.
    pub tuft: f32,
}

pub const LEAVES: Leaves = Leaves { inner: 0.38, from: 0.35, over: 0.7, below: 0.8, warm: 0.06, core: 0.75, clump: [0.92, 0.16], lumps: 0.14, own: 0.55, inset: 0.8, lean: 0.3, tuft: 0.45 };

/// The light of a leaf `out` of the way from its crown's middle to its skin and `up` of the way from
/// its middle to its top (-1 the bottom), in a clump of `shade`: what its colour is multiplied by, red,
/// green and blue.
pub fn leaf_light(out: f32, up: f32, shade: f32) -> [f32; 3] {
    let l = LEAVES;
    let light = (l.inner + (1.0 - l.inner) * ((out - l.from) / l.over).clamp(0.0, 1.0)) * (l.below + (1.0 - l.below) * up.clamp(-1.0, 1.0)) * shade;
    let warm = up.max(0.0) * l.warm;
    [light * (1.0 + warm), light, light * (1.0 - 2.0 * warm)]
}

/// A spruce near: tiers of drooping boughs in place of its cones, each a skirt whose hem is cut into
/// tips, lighter toward the top and dark underneath, built at its usual height over its crown's radius.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spruce {
    pub aspect: f32,
    pub tiers: u32,
    pub tips: u32,
    /// A tier's shade at the bottom and how much lighter the top one is, and each tier's own, the least
    /// and how much more at most.
    pub tier: [f32; 2],
    pub jitter: [f32; 2],
    /// The light at a tip, at a notch between two, on the ring half way in, at the point, under the hem
    /// and under the point.
    pub tip: f32,
    pub notch: f32,
    pub ring: f32,
    pub apex: f32,
    pub under: f32,
    pub under_point: f32,
}

pub const SPRUCE: Spruce = Spruce { aspect: 6.4, tiers: 6, tips: 14, tier: [0.78, 0.22], jitter: [0.94, 0.12], tip: 1.0, notch: 0.8, ring: 0.95, apex: 1.0, under: 0.5, under_point: 0.4 };

/// A spruce's bough in the leaves' picture, and the cards of it the browser hangs in place of each tier's
/// skirt: a flat frond, side twigs down both sides of its middle twig, shorter toward its tip, all of
/// them combed with short needles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpruceSpray {
    /// The side twigs down each side of the bough, and the needles down each side of a twig per 0.3 of
    /// the square's side.
    pub twigs: u32,
    pub needles: u32,
    /// A needle's length and width over the square's side, how far it leans off its twig (radians), and
    /// how much lighter or darker one is than the next.
    pub length: f32,
    pub width: f32,
    pub lean: f32,
    pub tone: f32,
    /// The boughs round a tier in each of its rows, how many rows (the first to the hem's tips, a second
    /// shorter and from higher up), the inner row's length of the outer's, and a bough's width over its
    /// length.
    pub boughs: u32,
    pub rows: u32,
    /// The least a bough at the top is as long as one at the foot: boughs shrink with their tier's width.
    pub smallest: f32,
    pub inner: f32,
    pub wide: f32,
    /// How far a bough is rolled about its own length, one way and the next the other, radians.
    pub roll: f32,
    /// How far up the crown the trunk goes on under the boughs, of the crown's height.
    pub trunk: f32,
    /// The share of the crown's height, at its top, over which the boughs shorten to nothing.
    pub point: f32,
    /// The leader, boughs standing on end through the top: how far under the top they start and how far
    /// over it they end, of the crown's height, and their width over their length.
    pub leader: [f32; 3],
}

pub const SPRUCE_SPRAY: SpruceSpray = SpruceSpray { twigs: 9, needles: 12, length: 0.05, width: 0.016, lean: 0.45, tone: 0.2, boughs: 10, rows: 2, smallest: 0.4, inner: 0.7, wide: 0.8, roll: 0.3, trunk: 0.85, point: 0.25, leader: [0.26, 0.08, 0.2] };

/// How far a birch's trunk bows off its axis at half its height, in crown radii, and how high its leader
/// reaches up into its crown, of the tree's height.
pub const BIRCH_BOW: f32 = 0.12;
pub const BIRCH_LEADER: f32 = 0.9;

/// Pine bark, on every trunk but a birch's, worked out in every pixel after Acurati's Procedural Materials
/// (MIT), simplified: plates parted by furrows, flaked off in thin layers to the redder bark under them, its
/// relief bending the light.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PineBark {
    /// The plates' outer bark, the bark under a flake and the furrows, each a multiplier on the trunk's own
    /// linear colour, which is the bark's mean: `TRUNK_BARK` is the original's, so these are its colours.
    pub outer: [f32; 3],
    pub inner: [f32; 3],
    pub furrow: [f32; 3],
    /// How wide a plate is round the trunk, metres, and how many times that it is long up it.
    pub width: f32,
    pub stretch: f32,
    /// How deep the furrows are, how much has flaked and how far a plate's lower edge lifts off the trunk,
    /// each 0 to 1.
    pub furrows: f32,
    pub flaking: f32,
    pub curl: f32,
    /// Metres up the trunk over which the pattern repeats; round it, it repeats once a trunk's girth.
    pub repeat: f32,
    /// Metres across a pixel over which the pattern fades to the trunk's own colour, too fine to draw past that.
    pub fade: [f32; 2],
}

pub const PINE_BARK: PineBark = PineBark {
    outer: [0.858, 0.94, 1.075],
    inner: [1.7, 1.126, 0.67],
    furrow: [0.158, 0.142, 0.144],
    width: 0.06,
    stretch: 2.6,
    furrows: 0.8,
    flaking: 0.7,
    curl: 0.1,
    repeat: 2.4,
    fade: [0.02, 0.06],
};

/// A birch's bark, worked out in every pixel after Acurati's Procedural Materials (MIT): white paper with
/// lenticels across it, strips peeled off it with their edges curling, the black scars of old branches,
/// and black fissured bark at its foot, its relief bending the light.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BirchBark {
    /// The orange-brown bark under the paper where it has peeled, and the lenticels and scars, each a
    /// multiplier on the trunk's own linear colour, which is the paper's.
    pub under: [f32; 3],
    pub dark: [f32; 3],
    /// How many lenticels there are, how much of the paper has peeled and how many scars there are, each
    /// 0 to 1.
    pub lenticels: f32,
    pub peeling: f32,
    pub scars: f32,
    /// Metres up the trunk the black bark at its foot reaches, least and most, round the trunk; it runs
    /// up in tongues about a third of a metre past that.
    pub foot: [f32; 2],
    /// Metres up the trunk over which the pattern repeats; round it, it repeats once a trunk's girth.
    pub repeat: f32,
    /// Metres across a pixel over which the pattern fades to its mean colour, too fine to draw past that.
    pub fade: [f32; 2],
}

pub const BIRCH_BARK: BirchBark = BirchBark {
    under: [0.747, 0.458, 0.271],
    dark: [0.0307, 0.0247, 0.0235],
    lenticels: 0.7,
    peeling: 0.35,
    scars: 0.5,
    foot: [0.3, 1.0],
    repeat: 2.4,
    fade: [0.02, 0.06],
};

/// Metres from the eye at which a tree is drawn coarser. The browser's solid gives way to its impostor
/// and then to the impostor casting a cruder shadow, over `TREE_FADE` metres. The Quest's solid has the
/// insides of its leaf cards cut closely up to the first and roughly up to the second, and past that
/// the tree is its impostor; they are nearer than the browser's, for its GPU.
pub const TREE_LEVELS: ByClient<[f32; 2]> = ByClient { browser: [80.0, 160.0], quest: [10.0, 30.0] };
pub const TREE_FADE: f32 = 20.0;
/// Metres from the eye past which a rock is carved from a coarser ball, 80 triangles then 20 (320 near);
/// on the Quest as near as its trees.
pub const ROCK_LEVELS: ByClient<[f32; 2]> = ByClient { browser: [60.0, 150.0], quest: [30.0, 120.0] };

/// The turn of a tree standing at `x`, `z` (metres) about its trunk, radians: so that neighbours of one
/// kind do not all look alike. In floats, as the browser has always turned them.
pub fn tree_turn(x: f64, z: f64) -> f64 {
    ((x * 12.9898 + z * 78.233).sin().abs() * 43758.5453) % std::f64::consts::TAU
}

/// Places a tree's turn is checked at, metres.
pub const TURN_CASES: [(f64, f64); 4] = [(0.0, 0.0), (12.34, -56.78), (-1234.5, 987.65), (2500.01, 2500.02)];

/// How a rock is cut from a ball: how many planes cut it and how far from its middle they lie (0 the
/// middle, 1 the skin), a level cut across its top, how much it is squashed (its height over its width)
/// and how bumpy its faces are, over its radius.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Carving {
    pub cuts: u32,
    pub depth: [f32; 2],
    pub top: Option<f32>,
    pub squash: f32,
    pub bump: f32,
}

/// Each kind of rock's carvings: rounded erratics, ground smooth by the ice with a face or two split
/// off; and slabs and blocks, flat on top and broken square at the sides.
pub const CARVINGS: [(u8, &[Carving]); 2] = [
    (
        TREE_ROCK_BOULDER,
        &[
            Carving { cuts: 3, depth: [0.7, 0.85], top: None, squash: 0.8, bump: 0.06 },
            Carving { cuts: 5, depth: [0.6, 0.8], top: None, squash: 0.75, bump: 0.05 },
            Carving { cuts: 2, depth: [0.55, 0.7], top: None, squash: 0.9, bump: 0.07 },
        ],
    ),
    (
        TREE_ROCK_SLAB,
        &[Carving { cuts: 6, depth: [0.45, 0.75], top: Some(0.45), squash: 0.6, bump: 0.03 }, Carving { cuts: 8, depth: [0.5, 0.7], top: Some(0.6), squash: 0.7, bump: 0.03 }],
    ),
];

/// Rock `kind`'s carvings; a rock of a kind with none of its own is a boulder.
pub fn carvings(kind: u8) -> &'static [Carving] {
    CARVINGS.iter().find(|(listed, _)| *listed == kind).unwrap_or(&CARVINGS[0]).1
}

/// The seed the random numbers that carve rock `kind`'s carving `index` start from (`mulberry32`).
pub const fn rock_seed(kind: u8, index: u32) -> u32 {
    kind as u32 * 977 + index * 131 + 7
}

/// How a rock darkens toward its foot: from `from` (unit height) over `over` its light rises from `low`
/// to all of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Foot {
    pub from: f32,
    pub over: f32,
    pub low: f32,
}

pub const FOOT: Foot = Foot { from: -0.1, over: 0.6, low: 0.6 };

/// The light at unit height `y` of a rock.
pub fn foot_light(y: f32) -> f32 {
    let t = ((y - FOOT.from) / FOOT.over).clamp(0.0, 1.0);
    FOOT.low + (1.0 - FOOT.low) * t * t * (3.0 - 2.0 * t)
}

/// The stones a rock is of, sRGB, each with how many rocks in a hundred are: grey granite most, then
/// pink granite, dark gneiss and a pale one.
pub const STONES: [(u32, f64); 4] = [(0x8e8d89, 0.5), (0x9c8b80, 0.25), (0x76777a, 0.15), (0xa8a79f, 0.1)];
/// A rock's own shade: the least, and how much more at most.
pub const STONE_SHADE: [f32; 2] = [0.92, 0.16];

/// The stone a rock is of, by `chance`, 0 to 1 (`hash_at`).
pub fn stone_of(chance: f64) -> u32 {
    let mut left = chance;
    STONES.iter().find(|(_, weight)| {
        left -= weight;
        left < 0.0
    }).map_or(STONES[0].0, |(colour, _)| *colour)
}

/// What each of a rock's numbers from its place (`hash_at`) is salted by: its carving, its turn, its
/// tilt and the way that tilts, its moss, its stretch two ways, how far it sinks, its stone and its shade.
pub const SALT_CARVING: u32 = 1;
pub const SALT_TURN: u32 = 2;
pub const SALT_TILT: u32 = 3;
pub const SALT_TILT_WAY: u32 = 4;
pub const SALT_MOSS: u32 = 5;
pub const SALT_STRETCH_X: u32 = 6;
pub const SALT_STRETCH_Z: u32 = 7;
pub const SALT_SINK: u32 = 8;
pub const SALT_STONE: u32 = 9;
pub const SALT_SHADE: u32 = 10;

/// How far a rock sinks into the ground, of its height: `(chance - 0.3) * SINK`, so most stand a little
/// in it and some proud of it.
pub const SINK: [f32; 2] = [0.3, 0.15];

/// A number from 0 up to but not 1 for a rock standing at `x`, `z` (centimetres) and `salt`: the same
/// every time either client builds it. The browser's `hashAt` does the same in 32-bit integers, held to
/// `HASH_CASES`. It is kept in f64, as the browser keeps it: in f32 the highest would round up to 1.
pub const fn hash_at(x: i32, z: i32, salt: u32) -> f64 {
    let mut h = (x as u32).wrapping_mul(0x27d4_eb2d) ^ (z as u32).wrapping_mul(0x1656_67b1) ^ salt.wrapping_mul(0x9e37_79b1);
    h = (h ^ (h >> 15)).wrapping_mul(0x85eb_ca6b);
    h = (h ^ (h >> 13)).wrapping_mul(0xc2b2_ae35);
    (h ^ (h >> 16)) as f64 / 4_294_967_296.0
}

/// Places, centimetres, and salts the browser's `hashAt` is checked at.
pub const HASH_CASES: [(i32, i32, u32); 5] = [(0, 0, 1), (1234, -5678, 9), (-250_000, 250_000, 10), (i32::MAX, i32::MIN, 2), (77, 77, 8)];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_trunks_wear_the_bark_colours_and_every_tree_has_parts() {
        for (kind, parts) in TREES {
            assert!(!parts.is_empty(), "{kind}");
            for part in parts {
                if let Part::Crown { colour, .. } | Part::Cone { colour, .. } = part {
                    assert!(![TRUNK_BARK, TRUNK_BIRCH].contains(colour), "{kind}");
                }
            }
        }
        assert!(parts(TREE_ROCK_BOULDER).is_empty());
    }

    #[test]
    fn a_leaf_is_darker_deep_in_the_crown_and_underneath_and_warmer_on_top() {
        let [r, g, b] = leaf_light(1.05, 1.0, 1.0);
        assert!(r > g && g > b && (g - 1.0).abs() < 1e-6);
        assert!(leaf_light(0.0, 0.0, 1.0)[1] < leaf_light(1.0, 0.0, 1.0)[1]);
        assert!(leaf_light(1.0, -1.0, 1.0)[1] < leaf_light(1.0, 0.0, 1.0)[1]);
    }

    #[test]
    fn stones_are_picked_by_their_weights_and_a_rock_darkens_to_its_foot() {
        assert!((STONES.iter().map(|(_, weight)| weight).sum::<f64>() - 1.0).abs() < 1e-9);
        assert_eq!([0.1, 0.6, 0.8, 0.95].map(stone_of), [0x8e8d89, 0x9c8b80, 0x76777a, 0xa8a79f]);
        assert_eq!(foot_light(-0.25), FOOT.low);
        assert_eq!(foot_light(1.0), 1.0);
    }

    #[test]
    fn a_rocks_numbers_spread_over_nought_to_one_and_differ_by_salt() {
        let all: Vec<f64> = (0..1000).map(|i| hash_at(i * 37, -i * 91, SALT_STONE)).collect();
        assert!(all.iter().all(|h| (0.0..1.0).contains(h)));
        let mean = all.iter().sum::<f64>() / all.len() as f64;
        assert!((mean - 0.5).abs() < 0.05, "{mean}");
        assert_ne!(hash_at(100, 200, SALT_TURN), hash_at(100, 200, SALT_SINK));
        // The highest a hash can be stays under 1, as the browser's does.
        assert!((u32::MAX as f64 / 4_294_967_296.0) < 1.0);
    }
}
