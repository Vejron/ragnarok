//! The trees' and rocks' shapes, each in unit space (its foot at the origin, `y` 0 to 1 over its
//! height, its crown's radius 1); a tree is one of them scaled by its crown and height.
//!
//! A tree is the browser's own: the solid `client/src/render/trees.ts` builds, whose crown is cards
//! showing sprays of leaves, and from further off its impostor, pictures of that solid from 64 ways
//! round it (`impostors.ts`). The solids, the picture the cards show and the impostors' atlas are made
//! by the browser's code and kept in `trees/` (`quest-trees.spec.ts` writes them).
//!
//! The browser cuts a card to its leaves and an impostor to its tree in every pixel, in a pass of
//! depth alone. The headset's GPU shades every layer of whatever discards a pixel, a crown is thirty
//! layers of leaves, and it has four times a phone's pixels to fill. So here a card is drawn in two
//! parts. What is well inside its leaves is cut out in triangles, traced from the picture (`outline`,
//! `leafed`), and drawn solid: that hides what is behind it before any of it is shaded. The leaves'
//! edges are then drawn over it, the whole spray with its picture's own outline as how much of each
//! pixel it covers and discarding nothing, so that too is only shaded where nothing solid is in
//! front. An impostor is the same two parts, by the outlines of the tree in the picture it
//! shows (`outlines`); a far one is small enough to be its edge alone.
//!
//! What casts a tree's shadow is its far shape, built here from `looks::trees` as the browser builds
//! its own. A rock is a ball cut by a few planes, after `rocks.ts`, at three levels.

use crate::arena::Vertex;
use crate::engine::MeshData;
use looks::trees::{Carving, Part, carvings, foot_light, parts, rock_seed};
use shared::world::{TREE_KINDS, TREE_ROCK_BOULDER, TREE_ROCK_SLAB};

/// The levels a kind is built at. A tree's: the inside of its solid cut closely, the inside cut
/// roughly, its impostor's inside, its impostor's whole (the edges of a near one, all of a far one),
/// what casts its shadow, and its cards' edges. A rock's: as seen near, further off and far off, which
/// last is also what casts.
pub const LEVELS: usize = 6;
/// The first level of a tree that is its impostor; the next is its impostor's whole.
pub const IMPOSTOR: usize = 2;
/// The level that casts, and the level of a tree that is its leaf cards' edges.
pub const CAST: usize = 4;
pub const EDGES: usize = 5;
/// The most triangles the inside of an impostor's picture is cut into, and the whole of it; its mesh
/// is three corners for each.
pub const OUTLINE: usize = 24;
pub const OUTLINE_FAR: usize = 12;
/// What marks a corner of an impostor's mesh as one of the far outline's.
const FAR_CORNER: u16 = 1 << 15;
/// The pictures a kind has in the atlas, and the tiles the atlas has room for.
pub const VIEWS: usize = (FRAMES * FRAMES) as usize;
pub const TILE_COUNT: usize = (TILES * TILES) as usize;

/// What the browser's code made (`quest-trees.spec.ts`): every kind's solid, the picture its leaf
/// cards are cut from, and the impostors' atlas, its colours and coverage and its normals and depths.
const SOLIDS: &[u8] = include_bytes!("trees/shapes.generated.bin");
const SPRAY: &[u8] = include_bytes!("trees/spray.generated.png");
const ALBEDO: &[u8] = include_bytes!("trees/albedo.generated.png");
const DEPTH: &[u8] = include_bytes!("trees/depth.generated.png");

/// The impostors' atlas (`impostors.ts`): a kind's pictures are `FRAMES` each way, `FRAME_PX` texels a
/// side, and the kinds' tiles `TILES` each way. It is `FINER` times as fine as the browser's each way
/// (`QUEST_IMPOSTOR_SHEET`), since a tree is its impostor from much nearer here.
pub const FRAMES: u32 = 8;
pub const FINER: u32 = 2;
pub const FRAME_PX: u32 = 64 * FINER;
pub const TILES: u32 = 3;
pub const ATLAS_PX: u32 = FRAMES * FRAME_PX * TILES;
/// The atlas's levels: a pixel never spans more than a picture's texels down to eight a side.
pub const ATLAS_LEVELS: u32 = FRAME_PX.ilog2() - 2;
/// The leaves' picture, texels wide and high, and its levels.
pub const SPRAY_WIDTH: u32 = 1024;
pub const SPRAY_PX: u32 = 256;
pub const SPRAY_LEVELS: u32 = 7;

/// What a corner of a solid is of, in its normal's spare byte: nothing told, a trunk in one of the barks
/// the shader lays on it, or a leaf card, which the shader cuts to its leaves' outlines (`BARK_PINE`,
/// `BARK_BIRCH` and `LEAF_CARD` in `trees.ts`, which have them below nought).
pub const BARK_PINE: i8 = 1;
pub const BARK_BIRCH: i8 = 2;
pub const LEAF_CARD: i8 = 3;

/// What an impostor's pictures of a kind frame, in unit space: the middle of its solid's bounds, the
/// radius of the ball its depths are measured in, and the radius and half the height of the upright
/// cylinder about the middle that holds the tree (`ImpostorFrame`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub centre: [f32; 3],
    pub radius: f32,
    pub across: f32,
    pub half: f32,
}

/// A kind's solid as the browser builds it, which tile of the atlas its pictures are in, and what they frame.
pub struct Solid {
    pub tile: u32,
    pub frame: Frame,
    pub mesh: MeshData,
}

/// Tree `kind`'s solid, or `None` for a kind that is not a tree. A corner keeps its colour as sRGB
/// (the shader takes it to linear by a power of 2.2). A trunk's corner says how far round it is in its
/// colour's spare byte and the trunk's radius at its foot, ten thousandths of the crown's radius, in
/// its first extra number; a leaf card's says where on the leaves' picture it is in the next two, as
/// 65535ths.
pub fn solid(kind: u8) -> Option<Solid> {
    let mut at = 0;
    let mut word = || {
        at += 4;
        [SOLIDS[at - 4], SOLIDS[at - 3], SOLIDS[at - 2], SOLIDS[at - 1]]
    };
    let kinds = u32::from_le_bytes(word());
    for _ in 0..kinds {
        let [its, tile, vertices, indices] = std::array::from_fn(|_| u32::from_le_bytes(word()));
        let numbers: [f32; 10] = std::array::from_fn(|_| f32::from_le_bytes(word()));
        if its != u32::from(kind) {
            for _ in 0..vertices * 12 + indices {
                word();
            }
            continue;
        }
        let frame = Frame { centre: [numbers[0], numbers[1], numbers[2]], radius: numbers[3], across: numbers[4], half: numbers[5] };
        let mut mesh = MeshData::default();
        let signed = |c: f32| (c.clamp(-1.0, 1.0) * 127.0).round() as i8;
        let byte = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u8;
        let wide = |c: f32| (c.clamp(0.0, 1.0) * 65535.0).round() as u16;
        for _ in 0..vertices {
            let v: [f32; 12] = std::array::from_fn(|_| f32::from_le_bytes(word()));
            let of = -(v[11].round() as i8);
            let card = of == LEAF_CARD;
            mesh.vertices.push(Vertex {
                position: [v[0], v[1], v[2]],
                normal: [signed(v[3]), signed(v[4]), signed(v[5]), of],
                colour: [byte(v[6].max(0.0).powf(1.0 / 2.2)), byte(v[7].max(0.0).powf(1.0 / 2.2)), byte(v[8].max(0.0).powf(1.0 / 2.2)), if card { 0 } else { byte(v[9]) }],
                extra: if card { [0, wide(v[9]), wide(v[10]), 0] } else { [(v[10] * 1e4).round().clamp(0.0, 65535.0) as u16, 0, 0, 0] },
            });
        }
        mesh.indices = (0..indices).map(|_| u32::from_le_bytes(word())).collect();
        return Some(Solid { tile, frame, mesh });
    }
    None
}

/// An impostor's mesh for a kind whose pictures frame `frame` in tile `tile` of the atlas, the whole
/// of its tree (`far`) or the inside of it: three corners for each of the triangles its outline may have, all at the
/// middle. A corner's last extra number says which it is and of which outline, and the shader puts it
/// where `outlines` has that corner of the picture it shows. Its colour's spare byte is the tile, and
/// its other extra numbers the frame's radius, the cylinder's and half its height, ten thousandths each.
pub fn impostor(frame: &Frame, tile: u32, far: bool) -> MeshData {
    let small = |c: f32| (c * 1e4).round().clamp(0.0, 65535.0) as u16;
    let (corners, mark) = if far { (3 * OUTLINE_FAR, FAR_CORNER) } else { (3 * OUTLINE, 0) };
    let corner = |which: u16| Vertex { position: frame.centre, normal: [0, 127, 0, 0], colour: [255, 255, 255, tile as u8], extra: [small(frame.radius), small(frame.across), small(frame.half), which | mark] };
    MeshData { vertices: (0..corners as u16).map(corner).collect(), indices: (0..corners as u32).collect(), centre: frame.centre, radius: frame.radius }
}

/// The outline of the tree in every picture of the atlas (`colours`, as `albedo` gives them), cut into
/// triangles: for each tile and each of its pictures, `3 * OUTLINE` corners, each across and up the
/// picture from its middle, -1 to 1, of what is well inside the tree; and after them all the same again
/// as `3 * OUTLINE_FAR` corners a picture, of what holds the whole tree and its edge. A picture is
/// outlined as closely as that many triangles can; the corners it does not need are its last, so their
/// triangles have no size.
pub fn outlines(colours: &[u8]) -> Vec<[f32; 2]> {
    let (px, atlas) = (FRAME_PX as usize, ATLAS_PX as usize);
    // The coverage is a distance to the outline, a half on it and a sixth of it a texel of the browser's
    // sheet (`FINER` of this one's): the inside is taken half of one in, and the whole one and a half
    // out. The slack and the specks dropped are measured in those texels too.
    let outlined = |(most, covers): (usize, u8), at: usize| -> Vec<[f32; 2]> {
        let (tile, view) = (at / VIEWS, at % VIEWS);
        let (x0, y0) = ((tile % TILES as usize * FRAMES as usize + view % FRAMES as usize) * px, (tile / TILES as usize * FRAMES as usize + view / FRAMES as usize) * px);
        let covered = |x: usize, y: usize| colours[((y0 + y) * atlas + x0 + x) * 4 + 3] >= covers;
        let mut slack = 0.5 * FINER as f32;
        let triangles = loop {
            let triangles = outline(px, px, covered, slack, 6.0 * (FINER * FINER) as f32);
            if triangles.len() <= most {
                break triangles;
            }
            slack *= 1.25;
        };
        let half = px as f32 / 2.0;
        let placed: Vec<[f32; 2]> = triangles.iter().flatten().map(|p| [p[0] / half - 1.0, 1.0 - p[1] / half]).collect();
        let last = placed.last().copied().unwrap_or([0.0; 2]);
        (0..3 * most).map(|k| placed.get(k).copied().unwrap_or(last)).collect()
    };
    // Every picture is traced by itself, so they are shared out among the cores: it is a second of
    // work on one as the engine starts.
    let pictures: Vec<((usize, u8), usize)> = [(OUTLINE, 150), (OUTLINE_FAR, 64)].into_iter().flat_map(|cut| (0..TILE_COUNT * VIEWS).map(move |at| (cut, at))).collect();
    let workers = std::thread::available_parallelism().map_or(1, |cores| cores.get());
    let outlined = &outlined;
    std::thread::scope(|scope| {
        let shares: Vec<_> = pictures.chunks(pictures.len().div_ceil(workers)).map(|share| scope.spawn(move || share.iter().flat_map(|&(cut, at)| outlined(cut, at)).collect::<Vec<_>>())).collect();
        shares.into_iter().flat_map(|share| share.join().expect("a picture is outlined")).collect()
    })
}

/// The sprays the leaves' picture holds, each where it starts across the picture and how wide it is, as
/// shares of the picture's width (`SPRAY_CLUSTER`, `SPRAY_STRANDS`, `SPRAY_PINE` and `SPRAY_SPRUCE`).
const SPRAYS: [(f32, f32); 5] = [(0.0, 0.25), (0.25, 0.125), (0.375, 0.125), (0.5, 0.25), (0.75, 0.25)];
/// How a leaf card is cut from its spray.
#[derive(Clone, Copy)]
enum Cut {
    /// What is inside its leaves, in at most this many triangles: the outline is taken as far inside the
    /// leaves' own as it may run off it, from `slack` texels of the leaves' picture, more until it fits.
    /// Needles are too thin to have an inside, so where leaves cover most of what is round a texel
    /// (`DENSE`) is inside too: the little between them there is the dark of the crown.
    Inside { slack: f32, most: usize },
    /// The shape that holds all its leaves and their edges with no dent in it.
    Whole,
}
/// The insides of a near tree's cards and of one further off.
const NEAR_CUT: Cut = Cut::Inside { slack: 1.0, most: 16 };
const FAR_CUT: Cut = Cut::Inside { slack: 2.0, most: 5 };
/// How far round a texel of the leaves' picture its leaves are counted, texels each way, and the share
/// of that they must cover for the texel to be inside the spray whatever it is itself.
const DENSE: (usize, f32) = (6, 0.6);
/// The most corners the whole shape of a spray has.
const WHOLE_CORNERS: usize = 8;
/// Texels of the leaves' picture over which its outline's distance runs from none to whole
/// (`facts.generated.json`'s `spraySpread`, either side of the outline).
const SPRAY_SPREAD: f32 = 4.0;

/// Each spray cut as `cut` says, in triangles, their corners 0 to 1 across and down the spray.
fn sprays(cut: Cut) -> Vec<Vec<[[f32; 2]; 3]>> {
    let picture = picture(SPRAY, SPRAY_WIDTH, SPRAY_PX, 1);
    let (width, high) = (SPRAY_WIDTH as usize, SPRAY_PX as usize);
    SPRAYS
        .iter()
        .map(|&(from, share)| {
            let (x0, wide) = ((from * width as f32) as usize, (share * width as f32) as usize);
            // What is `inside` texels within the leaves' outline, or outside it if less than none.
            let within = |inside: f32| {
                let least = (127.5 + inside * 127.5 / SPRAY_SPREAD).clamp(1.0, 250.0) as u8;
                let picture = &picture;
                move |x: usize, y: usize| picture[(y * width + x0 + x) * 4 + 3] >= least
            };
            // The leaves counted above and left of each texel, and from them where they are dense.
            let mut counted = vec![0u32; (wide + 1) * (high + 1)];
            for y in 0..high {
                for x in 0..wide {
                    counted[(y + 1) * (wide + 1) + x + 1] = u32::from(within(0.0)(x, y)) + counted[y * (wide + 1) + x + 1] + counted[(y + 1) * (wide + 1) + x] - counted[y * (wide + 1) + x];
                }
            }
            let dense = |x: usize, y: usize| {
                let (x0, x1, y0, y1) = (x.saturating_sub(DENSE.0), (x + DENSE.0 + 1).min(wide), y.saturating_sub(DENSE.0), (y + DENSE.0 + 1).min(high));
                let leaves = counted[y1 * (wide + 1) + x1] + counted[y0 * (wide + 1) + x0] - counted[y0 * (wide + 1) + x1] - counted[y1 * (wide + 1) + x0];
                leaves as f32 >= DENSE.1 * ((2 * DENSE.0 + 1) * (2 * DENSE.0 + 1)) as f32
            };
            let triangles: Vec<[[f32; 2]; 3]> = match cut {
                Cut::Inside { mut slack, most } => loop {
                    let strict = within(slack);
                    let inside = outline(wide, high, |x, y| strict(x, y) || dense(x, y), slack, 30.0);
                    if inside.len() <= most {
                        break inside;
                    }
                    slack *= 1.2;
                },
                Cut::Whole => {
                    let hull = straightest(hull(outline(wide, high, within(-1.5), 1.0, 0.0).into_iter().flatten().collect()), WHOLE_CORNERS);
                    (1..hull.len().saturating_sub(1)).map(|i| [hull[0], hull[i], hull[i + 1]]).collect()
                }
            };
            triangles.into_iter().map(|t| t.map(|p| [p[0] / wide as f32, p[1] / high as f32])).collect()
        })
        .collect()
}

/// The ring round `points` with no dent in it (Andrew's chain).
fn hull(mut points: Vec<[f32; 2]>) -> Vec<[f32; 2]> {
    points.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    points.dedup();
    let turn = |a: [f32; 2], b: [f32; 2], c: [f32; 2]| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    let mut ring: Vec<[f32; 2]> = Vec::new();
    for pass in 0..2 {
        let start = ring.len();
        let ordered: Vec<[f32; 2]> = if pass == 0 { points.clone() } else { points.iter().rev().copied().collect() };
        for p in ordered {
            while ring.len() >= start + 2 && turn(ring[ring.len() - 2], ring[ring.len() - 1], p) <= 0.0 {
                ring.pop();
            }
            ring.push(p);
        }
        ring.pop();
    }
    ring
}

/// `ring`, which has no dent, with only `most` corners: the corner whose loss takes least from the
/// shape goes first.
fn straightest(mut ring: Vec<[f32; 2]>, most: usize) -> Vec<[f32; 2]> {
    while ring.len() > most.max(3) {
        let n = ring.len();
        let lost = |i: usize| {
            let (a, b, c) = (ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]);
            ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs()
        };
        let least = (0..n).min_by(|&i, &j| lost(i).total_cmp(&lost(j))).expect("a corner");
        ring.remove(least);
    }
    ring
}

/// `solid` with every leaf card cut as `cut` says from the spray it shows (`sprays`): a card is two
/// triangles over a whole spray, and each of the cut's corners is put where it falls between the
/// card's four, with their normals and colours mixed the same way, and says which spray it is of in
/// its last extra number (`SPRUCE_SPRAY` in `tree.slang`). Cut whole, it is the cards alone, without
/// the trunk and boughs.
fn leafed(solid: &MeshData, cut: Cut) -> MeshData {
    let sprays = sprays(cut);
    let mut mesh = MeshData { vertices: Vec::new(), indices: Vec::new(), centre: solid.centre, radius: solid.radius };
    // The corners that are not a card's keep their places in the mesh.
    let mut place = vec![u32::MAX; solid.vertices.len()];
    let card = |index: u32| solid.vertices[index as usize].normal[3] == LEAF_CARD;
    let across = |v: &Vertex| [f32::from(v.extra[1]) / 65535.0, f32::from(v.extra[2]) / 65535.0];
    let mut triangles = solid.indices.chunks_exact(3).peekable();
    while let Some(triangle) = triangles.next() {
        if !card(triangle[0]) {
            for &index in triangle.iter().filter(|_| !matches!(cut, Cut::Whole)) {
                if place[index as usize] == u32::MAX {
                    place[index as usize] = mesh.vertices.len() as u32;
                    mesh.vertices.push(solid.vertices[index as usize]);
                }
                mesh.indices.push(place[index as usize]);
            }
            continue;
        }
        // A card is this triangle and the next: four corners, one at each corner of its spray.
        let other = triangles.next().expect("a card is two triangles");
        let mut four: Vec<u32> = triangle.iter().chain(other).copied().collect();
        four.sort_unstable();
        four.dedup();
        assert_eq!(four.len(), 4, "a card has four corners");
        let middle = four.iter().map(|&i| across(&solid.vertices[i as usize])[0]).sum::<f32>() / 4.0;
        let (which, &(from, share)) = SPRAYS.iter().enumerate().find(|(_, (from, share))| middle > *from && middle < from + share).expect("a card shows a spray");
        // Its corner at each corner of the spray: across first, then down.
        let mut corners = [[None; 2]; 2];
        for &index in &four {
            let v = solid.vertices[index as usize];
            let [u, down] = across(&v);
            corners[usize::from((u - from) / share > 0.5)][usize::from(down > 0.5)] = Some(v);
        }
        let corners = corners.map(|pair| pair.map(|corner| corner.expect("a card spans its spray")));
        // A corner two of the outline's triangles share is one corner of the mesh.
        let mut made: Vec<([f32; 2], u32)> = Vec::new();
        for triangle in &sprays[which] {
            for &[s, t] in triangle {
                if let Some(&(_, index)) = made.iter().find(|(at, _)| *at == [s, t]) {
                    mesh.indices.push(index);
                    continue;
                }
                made.push(([s, t], mesh.vertices.len() as u32));
                let weights = [((1.0 - s) * (1.0 - t), corners[0][0]), ((1.0 - s) * t, corners[0][1]), (s * (1.0 - t), corners[1][0]), (s * t, corners[1][1])];
                let mixed = |of: &dyn Fn(&Vertex) -> f32| weights.iter().map(|(weight, v)| weight * of(v)).sum::<f32>();
                let normal: [f32; 3] = std::array::from_fn(|k| mixed(&|v| f32::from(v.normal[k])));
                let length = normal.iter().map(|c| c * c).sum::<f32>().sqrt().max(1e-6);
                mesh.indices.push(mesh.vertices.len() as u32);
                mesh.vertices.push(Vertex {
                    position: std::array::from_fn(|k| mixed(&|v| v.position[k])),
                    normal: [(normal[0] / length * 127.0).round() as i8, (normal[1] / length * 127.0).round() as i8, (normal[2] / length * 127.0).round() as i8, LEAF_CARD],
                    colour: std::array::from_fn(|k| mixed(&|v| f32::from(v.colour[k])).round() as u8),
                    extra: [0, (((from + s * share).clamp(0.0, 1.0)) * 65535.0).round() as u16, (t.clamp(0.0, 1.0) * 65535.0).round() as u16, which as u16],
                });
            }
        }
    }
    mesh
}

/// A picture's texels, red, green, blue and alpha, with each smaller level after them, `count` in all.
fn picture(file: &[u8], width: u32, height: u32, count: u32) -> Vec<u8> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(file)).read_info().expect("the picture is a PNG");
    let mut texels = vec![0; reader.output_buffer_size().expect("a size")];
    let info = reader.next_frame(&mut texels).expect("the picture reads");
    assert_eq!((info.width, info.height, info.buffer_size()), (width, height, (width * height * 4) as usize));
    crate::hud::levels(texels, width, height, count)
}

/// The picture the leaf cards show (`leafspray.ts`): what a crown's colour is multiplied by, halved,
/// and in alpha a distance to the nearest leaf's outline, a half on it.
pub fn spray() -> Vec<u8> {
    picture(SPRAY, SPRAY_WIDTH, SPRAY_PX, SPRAY_LEVELS)
}

/// The impostors' colours, sRGB, with their coverage in alpha: a distance to the tree's outline, a half on it.
pub fn albedo() -> Vec<u8> {
    picture(ALBEDO, ATLAS_PX, ATLAS_PX, ATLAS_LEVELS)
}

/// The impostors' normals, in unit space, and in alpha how deep the surface is in the frame's ball.
pub fn depth() -> Vec<u8> {
    picture(DEPTH, ATLAS_PX, ATLAS_PX, ATLAS_LEVELS)
}

/// The outline of what a picture's alpha holds, as triangles: where `inside(x, y)` is true of a
/// picture `wide` by `high` texels, traced round its texels' edges, straightened until no corner left
/// out is more than `slack` texels off the line, and cut into triangles. Holes are filled, and specks
/// under `least` texels are dropped. Each triangle is three points, in texels.
pub fn outline(wide: usize, high: usize, inside: impl Fn(usize, usize) -> bool, slack: f32, least: f32) -> Vec<[[f32; 2]; 3]> {
    let filled = |x: i32, y: i32| x >= 0 && y >= 0 && (x as usize) < wide && (y as usize) < high && inside(x as usize, y as usize);
    // Every edge between a texel inside and one outside, walked with the inside on its left, by the
    // corner it starts from. A corner where two blobs touch starts two.
    let mut edges: std::collections::HashMap<(i32, i32), Vec<(i32, i32)>> = std::collections::HashMap::new();
    for y in 0..high as i32 {
        for x in 0..wide as i32 {
            if !filled(x, y) {
                continue;
            }
            for (other, from, to) in [((x, y - 1), (x + 1, y), (x, y)), ((x + 1, y), (x + 1, y + 1), (x + 1, y)), ((x, y + 1), (x, y + 1), (x + 1, y + 1)), ((x - 1, y), (x, y), (x, y + 1))] {
                if !filled(other.0, other.1) {
                    edges.entry(from).or_default().push(to);
                }
            }
        }
    }
    let mut starts: Vec<(i32, i32)> = edges.keys().copied().collect();
    starts.sort_unstable();
    let mut triangles = Vec::new();
    for start in starts {
        while let Some(first) = edges.get_mut(&start).and_then(Vec::pop) {
            let mut ring = vec![start];
            let (mut before, mut at) = (start, first);
            while at != start {
                ring.push(at);
                let Some(next) = edges.get_mut(&at) else { break };
                // Where two blobs touch at a corner, turn the way that keeps to this one.
                let ahead = (at.0 - before.0, at.1 - before.1);
                let pick = next.iter().position(|to| (to.0 - at.0, to.1 - at.1) == (ahead.1, -ahead.0)).unwrap_or(0);
                if next.is_empty() {
                    break;
                }
                (before, at) = (at, next.swap_remove(pick));
            }
            let ring: Vec<[f32; 2]> = ring.iter().map(|&(x, y)| [x as f32, y as f32]).collect();
            // Twice the area it goes round, over nought for a blob and under for a hole in one.
            if area(&ring) < least {
                continue;
            }
            triangles.extend(ears(straightened(&ring, slack)));
        }
    }
    triangles
}

/// The area a ring of points goes round, over nought when it goes round with what it holds on its left
/// as `outline` walks (y running down).
fn area(ring: &[[f32; 2]]) -> f32 {
    -0.5 * (0..ring.len()).map(|i| ring[i][0] * ring[(i + 1) % ring.len()][1] - ring[(i + 1) % ring.len()][0] * ring[i][1]).sum::<f32>()
}

/// `ring` with the corners left out that lie within `slack` of the line between those kept (Douglas
/// and Peucker's way, from the two corners furthest apart).
fn straightened(ring: &[[f32; 2]], slack: f32) -> Vec<[f32; 2]> {
    let far = (0..ring.len()).max_by(|&a, &b| apart(ring[a], ring[0]).total_cmp(&apart(ring[b], ring[0]))).unwrap_or(0);
    let mut keep = vec![false; ring.len() + 1];
    let turned: Vec<[f32; 2]> = ring.iter().chain(std::iter::once(&ring[0])).copied().collect();
    fn between(points: &[[f32; 2]], from: usize, to: usize, slack: f32, keep: &mut [bool]) {
        let (a, b) = (points[from], points[to]);
        let along = [b[0] - a[0], b[1] - a[1]];
        let length = (along[0] * along[0] + along[1] * along[1]).sqrt().max(1e-6);
        let off = |p: [f32; 2]| ((p[0] - a[0]) * along[1] - (p[1] - a[1]) * along[0]).abs() / length;
        let Some(worst) = (from + 1..to).max_by(|&i, &j| off(points[i]).total_cmp(&off(points[j]))) else { return };
        if off(points[worst]) > slack {
            keep[worst] = true;
            between(points, from, worst, slack, keep);
            between(points, worst, to, slack, keep);
        }
    }
    keep[0] = true;
    keep[far] = true;
    between(&turned, 0, far, slack, &mut keep);
    between(&turned, far, ring.len(), slack, &mut keep);
    (0..ring.len()).filter(|&i| keep[i]).map(|i| ring[i]).collect()
}

fn apart(a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// A ring cut into triangles by clipping its ears, each wound as the ring is. Straightening can cross
/// a ring over itself; what is left when no ear is found is dropped.
fn ears(mut ring: Vec<[f32; 2]>) -> Vec<[[f32; 2]; 3]> {
    let turn = |a: [f32; 2], b: [f32; 2], c: [f32; 2]| -((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]));
    let mut triangles = Vec::new();
    while ring.len() >= 3 {
        let n = ring.len();
        let ear = (0..n).find(|&i| {
            let (a, b, c) = (ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]);
            turn(a, b, c) > 1e-6 && (0..n).filter(|&k| k != i && k != (i + n - 1) % n && k != (i + 1) % n).all(|k| !(turn(a, b, ring[k]) >= 0.0 && turn(b, c, ring[k]) >= 0.0 && turn(c, a, ring[k]) >= 0.0))
        });
        // A corner on a straight line is no ear and holds nothing: it is dropped.
        let Some(i) = ear.or_else(|| (0..n).find(|&i| turn(ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]).abs() <= 1e-6)) else { break };
        if ear.is_some() {
            triangles.push([ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]]);
        }
        ring.remove(i);
    }
    triangles
}

/// The parts drawn at `level`. Far off, a tree's crowns are one crown round them all and its cones one
/// cone, in the colour of the widest (`partsAt`).
fn parts_at(parts: &[Part], level: usize) -> Vec<Part> {
    if level != CAST {
        return parts.to_vec();
    }
    let mut out: Vec<Part> = parts.iter().copied().filter(|part| matches!(part, Part::Trunk { .. })).collect();
    let (mut widest, mut low, mut high) = (None, f32::MAX, f32::MIN);
    for part in parts {
        if let Part::Crown { colour, y, rx, ry, .. } = *part {
            low = low.min(y - ry);
            high = high.max(y + ry);
            if widest.is_none_or(|(_, width)| rx > width) {
                widest = Some((colour, rx));
            }
        }
    }
    if let Some((colour, rx)) = widest {
        out.push(Part::Crown { colour, x: 0.0, y: (low + high) / 2.0, z: 0.0, rx, ry: (high - low) / 2.0 });
    }
    let (mut widest, mut low, mut high) = (None, f32::MAX, f32::MIN);
    for part in parts {
        if let Part::Cone { colour, y0, y1, radius } = *part {
            low = low.min(y0);
            high = high.max(y1);
            if widest.is_none_or(|(_, width)| radius > width) {
                widest = Some((colour, radius));
            }
        }
    }
    if let Some((colour, radius)) = widest {
        out.push(Part::Cone { colour, y0: low, y1: high, radius });
    }
    out
}

/// A shape's corners and its triangles.
type Shape = (Vec<[f32; 3]>, Vec<[u32; 3]>);

/// Twenty triangles on the unit sphere, each cut in four `times` over: 80 and 320.
fn icosphere(times: u32) -> Shape {
    let t = (1.0 + 5f32.sqrt()) / 2.0;
    let mut points: Vec<[f32; 3]> = vec![[-1.0, t, 0.0], [1.0, t, 0.0], [-1.0, -t, 0.0], [1.0, -t, 0.0], [0.0, -1.0, t], [0.0, 1.0, t], [0.0, -1.0, -t], [0.0, 1.0, -t], [t, 0.0, -1.0], [t, 0.0, 1.0], [-t, 0.0, -1.0], [-t, 0.0, 1.0]];
    #[rustfmt::skip]
    let mut triangles: Vec<[u32; 3]> = vec![[0, 11, 5], [0, 5, 1], [0, 1, 7], [0, 7, 10], [0, 10, 11], [1, 5, 9], [5, 11, 4], [11, 10, 2], [10, 7, 6], [7, 1, 8], [3, 9, 4], [3, 4, 2], [3, 2, 6], [3, 6, 8], [3, 8, 9], [4, 9, 5], [2, 4, 11], [6, 2, 10], [8, 6, 7], [9, 8, 1]];
    let onto_sphere = |p: [f32; 3]| {
        let length = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
        p.map(|c| c / length)
    };
    for point in &mut points {
        *point = onto_sphere(*point);
    }
    for _ in 0..times {
        let mut middles = std::collections::HashMap::new();
        let mut middle = |points: &mut Vec<[f32; 3]>, a: u32, b: u32| {
            *middles.entry((a.min(b), a.max(b))).or_insert_with(|| {
                let (p, q) = (points[a as usize], points[b as usize]);
                points.push(onto_sphere([p[0] + q[0], p[1] + q[1], p[2] + q[2]]));
                points.len() as u32 - 1
            })
        };
        triangles = triangles
            .iter()
            .flat_map(|&[a, b, c]| {
                let (ab, bc, ca) = (middle(&mut points, a, b), middle(&mut points, b, c), middle(&mut points, c, a));
                [[a, ab, ca], [b, bc, ab], [c, ca, bc], [ab, bc, ca]]
            })
            .collect();
    }
    (points, triangles)
}

/// Twelve triangles on the unit sphere: a hexagon round the middle with a point above and below.
fn bipyramid() -> Shape {
    let mut points: Vec<[f32; 3]> = (0..6).map(|i| (i as f32 / 6.0 * std::f32::consts::TAU).sin_cos()).map(|(sin, cos)| [sin, 0.0, cos]).collect();
    points.extend([[0.0, 1.0, 0.0], [0.0, -1.0, 0.0]]);
    let triangles = (0..6u32).flat_map(|i| [[6, i, (i + 1) % 6], [7, (i + 1) % 6, i]]).collect();
    (points, triangles)
}

/// The side of an upright tube from `y0`, `bottom` wide, to `y1`, `top` wide: a cone when `top` is 0.
fn tube(top: f32, bottom: f32, y0: f32, y1: f32, sides: u32) -> Shape {
    let ring = |radius: f32, y: f32| (0..sides).map(move |i| (i as f32 / sides as f32 * std::f32::consts::TAU).sin_cos()).map(move |(sin, cos)| [radius * sin, y, radius * cos]);
    let mut points: Vec<[f32; 3]> = ring(bottom, y0).collect();
    if top <= 0.0 {
        points.push([0.0, y1, 0.0]);
        return (points, (0..sides).map(|i| [sides, i, (i + 1) % sides]).collect());
    }
    points.extend(ring(top, y1));
    let triangles = (0..sides).flat_map(|i| [[sides + i, i, (i + 1) % sides], [sides + i, (i + 1) % sides, sides + (i + 1) % sides]]).collect();
    (points, triangles)
}

/// Adds `shape` to `mesh` in `colour`, sRGB: its triangles turned to face away from `middle`, and each
/// corner's normal the mean of its triangles', so a part shades as one round thing.
fn add(mesh: &mut MeshData, (points, triangles): Shape, middle: [f32; 3], colour: u32) {
    let first = mesh.vertices.len() as u32;
    let mut normals = vec![[0f32; 3]; points.len()];
    for [a, b, c] in triangles {
        let (p, q, r) = (points[a as usize], points[b as usize], points[c as usize]);
        let (u, v): ([f32; 3], [f32; 3]) = (std::array::from_fn(|k| q[k] - p[k]), std::array::from_fn(|k| r[k] - p[k]));
        let mut n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        let outward: f32 = (0..3).map(|k| n[k] * ((p[k] + q[k] + r[k]) / 3.0 - middle[k])).sum();
        let [b, c] = if outward < 0.0 {
            n = n.map(|component| -component);
            [c, b]
        } else {
            [b, c]
        };
        for corner in [a, b, c] {
            for k in 0..3 {
                normals[corner as usize][k] += n[k];
            }
        }
        mesh.indices.extend([first + a, first + b, first + c]);
    }
    let colour = [(colour >> 16) as u8, (colour >> 8) as u8, colour as u8, 255];
    mesh.vertices.extend(points.iter().zip(&normals).map(|(&position, n)| {
        let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-9);
        Vertex { position, normal: [(n[0] / length * 127.0).round() as i8, (n[1] / length * 127.0).round() as i8, (n[2] / length * 127.0).round() as i8, 0], colour, extra: [0; 4] }
    }));
}

/// Sides of a far tree's cone and trunk, and how much wider its crown is made so its outline covers
/// about what the round one did (`CONE_SIDES`, `TRUNK_SIDES` and `CROWN_SWELL` at `shadow`).
const CONE_SIDES: u32 = 6;
const TRUNK_SIDES: u32 = 3;
const CROWN_SWELL: f32 = 1.12;

/// Tree `kind` at `level` in unit space, or `None` for a kind that is not a tree.
pub fn shape(kind: u8, level: usize) -> Option<MeshData> {
    if let Some((rock_kind, index)) = carving_of(kind) {
        // A rock has three levels, and casts by its last.
        return Some(bounded(rock(&carvings(rock_kind)[index as usize], rock_seed(rock_kind, index), level.min(2))));
    }
    let parts = parts(kind);
    if parts.is_empty() {
        return None;
    }
    if level != CAST {
        let solid = solid(kind)?;
        return Some(bounded(match level {
            0 => leafed(&solid.mesh, NEAR_CUT),
            1 => leafed(&solid.mesh, FAR_CUT),
            EDGES => leafed(&solid.mesh, Cut::Whole),
            _ => impostor(&solid.frame, solid.tile, level > IMPOSTOR),
        }));
    }
    // What casts: one crown round all of a tree's crowns, one cone for its cones, and its trunks.
    let mut mesh = MeshData::default();
    for part in parts_at(parts, level) {
        match part {
            Part::Crown { colour, x, y, z, rx, ry } => {
                let (mut points, triangles) = bipyramid();
                for point in &mut points {
                    *point = [point[0] * rx * CROWN_SWELL + x, point[1] * ry * CROWN_SWELL + y, point[2] * rx * CROWN_SWELL + z];
                }
                add(&mut mesh, (points, triangles), [x, y, z], colour);
            }
            Part::Trunk { colour, y0, y1, radius } => add(&mut mesh, tube(radius * 0.8, radius, y0, y1, TRUNK_SIDES), [0.0, (y0 + y1) / 2.0, 0.0], colour),
            Part::Cone { colour, y0, y1, radius } => add(&mut mesh, tube(0.0, radius, y0, y1, CONE_SIDES), [0.0, y0 + (y1 - y0) * 0.25, 0.0], colour),
        }
    }
    Some(bounded(mesh))
}

/// `mesh` with the ball round it: every shape fits the one round its unit box, wherever its parts are.
fn bounded(mut mesh: MeshData) -> MeshData {
    mesh.centre = [0.0, 0.5, 0.0];
    mesh.radius = mesh.vertices.iter().map(|v| (v.position[0].powi(2) + (v.position[1] - 0.5).powi(2) + v.position[2].powi(2)).sqrt()).fold(0.0, f32::max);
    mesh
}

/// How many kinds there are (`TREE_KINDS`), trees or not.
pub const KINDS: usize = TREE_KINDS.len();
/// The rocks' other carvings, past each kind's first (`looks::trees::CARVINGS`): two more boulders,
/// then one more slab, each its kind and which of its carvings it is.
const ROCKS: [(u8, u32); 3] = [(TREE_ROCK_BOULDER, 1), (TREE_ROCK_BOULDER, 2), (TREE_ROCK_SLAB, 1)];
/// How many shapes there are: one a kind, and after them the rocks' other carvings.
pub const SHAPES: usize = KINDS + ROCKS.len();

/// The rock and which of its carvings shape `shape` is, if it is a rock's.
fn carving_of(shape: u8) -> Option<(u8, u32)> {
    match shape {
        TREE_ROCK_BOULDER | TREE_ROCK_SLAB => Some((shape, 0)),
        _ => ROCKS.get(usize::from(shape).wrapping_sub(KINDS)).copied(),
    }
}

/// The shape a tree or rock of `kind` is drawn as: its kind, but for a rock one of its kind's
/// carvings, picked by `chance`, 0 to 1 (`hash_at` salted by `SALT_CARVING`, as the browser picks it).
pub fn shape_of(kind: u8, chance: f64) -> u8 {
    let pick = |others: std::ops::Range<usize>| {
        let at = ((chance * (others.len() + 1) as f64) as usize).min(others.len());
        if at == 0 { kind } else { (KINDS + others.start + at - 1) as u8 }
    };
    match kind {
        TREE_ROCK_BOULDER => pick(0..2),
        TREE_ROCK_SLAB => pick(2..3),
        _ => kind,
    }
}

/// Whether `shape` is a rock's, not a tree's.
pub fn is_rock(shape: usize) -> bool {
    shape >= KINDS || shape == usize::from(TREE_ROCK_BOULDER) || shape == usize::from(TREE_ROCK_SLAB)
}

/// Numbers from 0 to 1 that come the same every run, as the browser's rocks draw them (`mulberry32`).
struct Random(u32);

impl Random {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x6d2b_79f5);
        let mut t = (self.0 ^ (self.0 >> 15)).wrapping_mul(1 | self.0);
        t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        (t ^ (t >> 14)) as f32 / 4_294_967_296.0
    }
}

/// A rock: a ball made bumpy, cut by planes and squashed, with flat faces, a quarter of it under the
/// ground. 320 triangles near, 80 and 20 further off.
fn rock(carving: &Carving, seed: u32, level: usize) -> MeshData {
    let mut random = Random(seed);
    let mut planes: Vec<[f32; 4]> = (0..carving.cuts)
        .map(|_| {
            let (angle, lift) = (random.next() * std::f32::consts::TAU, (random.next() - 0.35) * 1.1);
            let length = 1f32.hypot(lift);
            [angle.cos() / length, lift / length, angle.sin() / length, carving.depth[0] + random.next() * (carving.depth[1] - carving.depth[0])]
        })
        .collect();
    planes.extend(carving.top.map(|top| [0.0, 1.0, 0.0, top]));
    let waves: Vec<[f32; 5]> = (0..4).map(|_| [random.next() * 2.0 - 1.0, random.next() * 2.0 - 1.0, random.next() * 2.0 - 1.0, 2.0 + random.next() * 3.0, random.next() * 6.0]).collect();
    let (mut points, triangles) = icosphere(2 - level as u32);
    for p in &mut points {
        let bumps: f32 = waves.iter().map(|w| ((p[0] * w[0] + p[1] * w[1] + p[2] * w[2]) * w[3] + w[4]).sin()).sum();
        *p = p.map(|c| c * (1.0 + bumps / 4.0 * carving.bump));
        // A point past a plane is pushed back onto it.
        for plane in &planes {
            let past = p[0] * plane[0] + p[1] * plane[1] + p[2] * plane[2] - plane[3];
            if past > 0.0 {
                *p = std::array::from_fn(|k| p[k] - plane[k] * past);
            }
        }
        p[1] *= carving.squash;
    }
    let wide = points.iter().map(|p| p[0].hypot(p[2])).fold(1e-6, f32::max);
    let (low, high) = points.iter().fold((f32::MAX, f32::MIN), |(low, high), p| (low.min(p[1]), high.max(p[1])));
    for p in &mut points {
        *p = [p[0] / wide, (p[1] - low) / (high - low) * 1.25 - 0.25, p[2] / wide];
    }
    let mut mesh = MeshData::default();
    for [a, b, c] in triangles {
        let corners = [points[a as usize], points[b as usize], points[c as usize]];
        let (u, v): ([f32; 3], [f32; 3]) = (std::array::from_fn(|k| corners[1][k] - corners[0][k]), std::array::from_fn(|k| corners[2][k] - corners[0][k]));
        let normal = unit([u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]]);
        for position in corners {
            // White darkening toward its foot: its stone is each rock's own (`engine::Tree::stone`).
            push(&mut mesh, position, normal, lit([1.0; 3], [foot_light(position[1]); 3]));
        }
        let first = mesh.vertices.len() as u32 - 3;
        mesh.indices.extend([first, first + 1, first + 2]);
    }
    mesh
}

fn unit(v: [f32; 3]) -> [f32; 3] {
    let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-9);
    v.map(|c| c / length)
}

/// Adds a vertex with its unit normal and its colour, sRGB 0 to 1.
fn push(mesh: &mut MeshData, position: [f32; 3], normal: [f32; 3], colour: [f32; 3]) {
    let byte = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u8;
    mesh.vertices.push(Vertex { position, normal: [(normal[0] * 127.0).round() as i8, (normal[1] * 127.0).round() as i8, (normal[2] * 127.0).round() as i8, 0], colour: [byte(colour[0]), byte(colour[1]), byte(colour[2]), 255], extra: [0; 4] });
}

/// `paint` (sRGB, 0 to 1) shaded by `light` in linear light, still as sRGB: what the shader, which takes
/// a corner's colour to linear by a power of 2.2, paints as `paint` times `light`.
fn lit(paint: [f32; 3], light: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|k| paint[k] * light[k].max(0.0).powf(1.0 / 2.2))
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::world::{TREE_BIRCH, TREE_BROADLEAF, TREE_BUSH, TREE_COLUMNAR, TREE_PINE, TREE_SPRUCE};

    #[test]
    fn an_outline_holds_what_the_picture_holds_in_few_triangles() {
        // A disc 20 texels across with a hole in it, and a speck beside it.
        let inside = |x: usize, y: usize| {
            let from = (x as f32 + 0.5 - 16.0).hypot(y as f32 + 0.5 - 16.0);
            (from < 10.0 && from > 2.0) || (x, y) == (30, 30)
        };
        let triangles = outline(32, 32, inside, 0.8, 4.0);
        let covered: f32 = triangles.iter().map(|t| 0.5 * ((t[1][0] - t[0][0]) * (t[2][1] - t[0][1]) - (t[1][1] - t[0][1]) * (t[2][0] - t[0][0])).abs()).sum();
        let disc = std::f32::consts::PI * 100.0;
        assert!((covered - disc).abs() < 0.08 * disc, "the disc with its hole filled, and no speck: {covered} of {disc}");
        assert!((6..40).contains(&triangles.len()), "{}", triangles.len());
        // Nothing of it is the speck's.
        assert!(triangles.iter().flatten().all(|p| p[0] < 28.0 && p[1] < 28.0));
    }

    #[test]
    fn the_shaders_bark_is_the_browsers() {
        let shader = include_str!("shaders/bark.slang");
        let constant = |name: &str| -> f32 {
            let line = shader.lines().find(|line| line.starts_with(&format!("static const float {name} = "))).unwrap_or_else(|| panic!("{name} is in bark.slang"));
            line.rsplit("= ").next().unwrap().trim_end_matches(';').parse().unwrap()
        };
        // A vector's numbers, as `static const float3 NAME = float3(a, b, c);`.
        let vector = |name: &str| -> Vec<f32> {
            let line = shader.lines().find(|line| line.starts_with("static const float") && line.contains(&format!(" {name} = float"))).unwrap_or_else(|| panic!("{name} is in bark.slang"));
            let inside = line.split_once("(").unwrap().1.trim_end_matches(");");
            inside.split(", ").map(|n| n.parse().unwrap()).collect()
        };
        let pine = looks::trees::PINE_BARK;
        assert_eq!(vector("PINE_OUTER"), pine.outer);
        assert_eq!(vector("PINE_INNER"), pine.inner);
        assert_eq!(vector("PINE_FURROW"), pine.furrow);
        assert_eq!(vector("PINE_LOOK"), [pine.width, pine.stretch, pine.furrows, pine.flaking]);
        assert_eq!(constant("PINE_CURL"), pine.curl);
        // Both barks repeat up the trunk as the tile they are laid in does.
        assert_eq!(vector("BARK_TILE")[1], pine.repeat);
        assert_eq!(vector("PINE_FADE"), pine.fade);
        let birch = looks::trees::BIRCH_BARK;
        assert_eq!(vector("BIRCH_UNDER"), birch.under);
        assert_eq!(vector("BIRCH_DARK"), birch.dark);
        assert_eq!(vector("BIRCH_LOOK"), [birch.lenticels, birch.peeling, birch.scars]);
        assert_eq!(vector("BIRCH_FOOT"), birch.foot);
        assert_eq!(vector("BARK_TILE")[1], birch.repeat);
        assert_eq!(vector("BIRCH_FADE"), birch.fade);
    }

    #[test]
    fn every_triangle_of_what_casts_a_trees_shadow_faces_out_from_its_part() {
        let birch = shape(TREE_BIRCH, CAST).unwrap();
        assert!(birch.indices.len() / 3 <= 24);
        for triangle in birch.indices.chunks_exact(3) {
            let [p, q, r] = [0, 1, 2].map(|k| birch.vertices[triangle[k] as usize]);
            // A vertex's own normal leans the way its triangle faces.
            let (u, v): ([f32; 3], [f32; 3]) = (std::array::from_fn(|k| q.position[k] - p.position[k]), std::array::from_fn(|k| r.position[k] - p.position[k]));
            let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
            let along: f32 = (0..3).map(|k| n[k] * f32::from(p.normal[k])).sum();
            assert!(along > 0.0);
        }
    }

    /// What the browser wrote beside its files (`facts.generated.json`).
    fn facts() -> serde_json::Value {
        serde_json::from_str(include_str!("trees/facts.generated.json")).unwrap()
    }

    /// The sum the browser's spec takes of a file's bytes (FNV-1a, 32 bits), as it writes it.
    fn sum(bytes: &[u8]) -> String {
        format!("{:08x}", bytes.iter().fold(0x811c_9dc5_u32, |hash, &byte| (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)))
    }

    #[test]
    fn the_trees_files_are_the_ones_the_browser_last_made_and_as_large_as_the_engine_takes_them() {
        let facts = facts();
        let number = |name: &str| facts[name].as_f64().unwrap();
        assert_eq!([number("frames"), number("framePx"), number("tiles"), number("atlasPx")], [FRAMES, FRAME_PX, TILES, ATLAS_PX].map(f64::from));
        assert_eq!([number("sprayWidth"), number("sprayPx")], [SPRAY_WIDTH, SPRAY_PX].map(f64::from));
        assert_eq!(facts["sums"]["shapes"], sum(SOLIDS));
        let first = |texels: Vec<u8>, width: u32, height: u32| sum(&texels[..(width * height * 4) as usize]);
        assert_eq!(facts["sums"]["spray"], first(picture(SPRAY, SPRAY_WIDTH, SPRAY_PX, 1), SPRAY_WIDTH, SPRAY_PX));
        assert_eq!(facts["sums"]["albedo"], first(albedo(), ATLAS_PX, ATLAS_PX));
        assert_eq!(facts["sums"]["depth"], first(depth(), ATLAS_PX, ATLAS_PX));
    }

    #[test]
    fn the_shaders_numbers_of_the_pictures_are_the_browsers() {
        let shader = include_str!("shaders/tree.slang");
        let constant = |name: &str| -> f64 {
            let line = shader.lines().find(|line| line.starts_with(&format!("static const float {name} = "))).unwrap_or_else(|| panic!("{name} is in tree.slang"));
            line.rsplit("= ").next().unwrap().trim_end_matches(';').parse().unwrap()
        };
        let facts = facts();
        for (name, fact) in [("FRAMES", "frames"), ("FRAME_PX", "framePx"), ("TILES", "tiles"), ("ATLAS_PX", "atlasPx"), ("SPREAD", "spread"), ("SPRAY_SPREAD", "spraySpread")] {
            assert_eq!(constant(name), facts[fact].as_f64().unwrap(), "{name}");
        }
        assert!((constant("MARGIN") - facts["margin"].as_f64().unwrap()).abs() < 1e-6);
        assert_eq!(f64::from(SPRAY_SPREAD), facts["spraySpread"].as_f64().unwrap());
        assert!(shader.contains(&format!("static const float2 SPRAY_PX = float2({SPRAY_WIDTH}.0, {SPRAY_PX}.0);")));
        assert!(shader.contains(&format!("static const uint OUTLINE = {OUTLINE}u;")) && shader.contains(&format!("static const uint OUTLINE_FAR = {OUTLINE_FAR}u;")));
        // A far card is cut as the browser cuts it.
        let browser = include_str!("../../../client/src/render/trees.ts");
        assert!(browser.contains("const EDGE_ON = [4, 8] as const") && shader.contains("static const float2 EDGE_ON = float2(4.0, 8.0);"));
        assert!(browser.contains("const FAR_CUT = { wide: 1.5, thin: 0.03 }") && shader.contains("static const float2 FAR_CUT = float2(1.5, 0.03);"));
    }

    #[test]
    fn a_tree_is_its_solids_inside_cut_two_ways_its_cards_edges_its_impostor_and_what_casts_for_it() {
        for kind in [TREE_BIRCH, TREE_PINE, TREE_SPRUCE, TREE_BROADLEAF, TREE_BUSH, TREE_COLUMNAR] {
            let counts: Vec<usize> = (0..LEVELS).map(|level| shape(kind, level).unwrap().indices.len() / 3).collect();
            eprintln!("{kind}: {counts:?}");
            assert!(counts[0] > counts[1] && counts[0] < 26_000 && counts[1] > 300, "{kind}: {counts:?}");
            assert!(counts[IMPOSTOR] == OUTLINE && counts[IMPOSTOR + 1] == OUTLINE_FAR && (4..=24).contains(&counts[CAST]) && (500..5000).contains(&counts[EDGES]), "{kind}: {counts:?}");
            let solid = solid(kind).unwrap();
            let high = solid.mesh.vertices.iter().map(|v| v.position[1]).fold(f32::MIN, f32::max);
            let wide = solid.mesh.vertices.iter().map(|v| v.position[0].hypot(v.position[2])).fold(f32::MIN, f32::max);
            assert!(high <= 1.4 && wide <= 1.7, "{kind}: {high} high, {wide} wide");
            // The cylinder its pictures frame holds every corner.
            let frame = solid.frame;
            assert!(solid.mesh.vertices.iter().all(|v| (v.position[0] - frame.centre[0]).hypot(v.position[2] - frame.centre[2]) <= frame.across + 1e-4 && (v.position[1] - frame.centre[1]).abs() <= frame.half + 1e-4));
            // Its crown is leaf cards and all but a bush has a trunk in bark.
            let of = |what: i8| solid.mesh.vertices.iter().filter(|v| v.normal[3] == what).count();
            assert!(of(LEAF_CARD) > 400, "{kind}");
            assert!(kind == TREE_BUSH || of(BARK_PINE) + of(BARK_BIRCH) > 0, "{kind}");
            // Cut, a card's corners stay within the card: nothing of the tree leaves the cylinder.
            for cut in [NEAR_CUT, FAR_CUT, Cut::Whole] {
                let cut = leafed(&solid.mesh, cut);
                assert!(cut.vertices.iter().all(|v| (v.position[0] - frame.centre[0]).hypot(v.position[2] - frame.centre[2]) <= frame.across + 1e-3 && (v.position[1] - frame.centre[1]).abs() <= frame.half + 1e-3));
            }
            // The edges are the cards alone.
            assert!(shape(kind, EDGES).unwrap().vertices.iter().all(|v| v.normal[3] == LEAF_CARD));
        }
        assert!(solid(TREE_ROCK_BOULDER).is_none() && shape(shared::world::TREE_BASKET, 0).is_none());
    }

    #[test]
    fn a_sprays_inside_is_within_its_leaves_or_where_they_are_dense_and_its_whole_holds_them() {
        let (near, far, whole) = (sprays(NEAR_CUT), sprays(FAR_CUT), sprays(Cut::Whole));
        let covered = |triangles: &[[[f32; 2]; 3]]| triangles.iter().map(|t| 0.5 * ((t[1][0] - t[0][0]) * (t[2][1] - t[0][1]) - (t[1][1] - t[0][1]) * (t[2][0] - t[0][0])).abs()).sum::<f32>();
        let picture = picture(SPRAY, SPRAY_WIDTH, SPRAY_PX, 1);
        for (which, &(from, share)) in SPRAYS.iter().enumerate() {
            let (x0, wide) = ((from * SPRAY_WIDTH as f32) as usize, (share * SPRAY_WIDTH as f32) as usize);
            let leaves = (0..SPRAY_PX as usize * wide).filter(|at| picture[((at / wide) * SPRAY_WIDTH as usize + x0 + at % wide) * 4 + 3] >= 128).count() as f32 / (SPRAY_PX as usize * wide) as f32;
            let shares = [covered(&near[which]), covered(&far[which]), covered(&whole[which])];
            eprintln!("{which}: leaves {leaves}, near {} in {}, far {} in {}, whole {}", shares[0], near[which].len(), shares[1], far[which].len(), shares[2]);
            assert!(near[which].len() <= 16 && far[which].len() <= 5 && (2..=WHOLE_CORNERS - 2).contains(&whole[which].len()));
            assert!(shares[0] > 0.05 && shares[0] <= leaves + 0.1 && shares[1] > 0.03 && shares[2] > leaves && shares[2] < 0.95, "{which}: {shares:?} of {leaves}");
            assert!(near[which].iter().chain(&far[which]).chain(&whole[which]).flatten().all(|p| (0.0..=1.0).contains(&p[0]) && (0.0..=1.0).contains(&p[1])));
        }
    }

    #[test]
    fn every_picture_of_the_atlas_has_its_trees_inside_and_its_whole_outlined() {
        let colours = albedo();
        let corners = outlines(&colours);
        assert_eq!(corners.len(), TILE_COUNT * VIEWS * 3 * (OUTLINE + OUTLINE_FAR));
        let covered = |corners: &[[f32; 2]]| corners.chunks_exact(3).map(|t| 0.5 * ((t[1][0] - t[0][0]) * (t[2][1] - t[0][1]) - (t[1][1] - t[0][1]) * (t[2][0] - t[0][0])).abs()).sum::<f32>();
        let (near, far) = corners.split_at(TILE_COUNT * VIEWS * 3 * OUTLINE);
        for picture in 0..TILE_COUNT * VIEWS {
            let near = &near[picture * 3 * OUTLINE..(picture + 1) * 3 * OUTLINE];
            let far = &far[picture * 3 * OUTLINE_FAR..(picture + 1) * 3 * OUTLINE_FAR];
            assert!(near.iter().chain(far).flatten().all(|c| (-1.0..=1.0).contains(c)));
            // Of the picture's four square units the tree's inside holds a fair share, and the whole
            // more, never all.
            let shares = [covered(near) / 4.0, covered(far) / 4.0];
            assert!(shares[0] > 0.02 && shares[1] > shares[0] && shares[1] < 0.9, "picture {picture}: {shares:?}");
        }
    }

    #[test]
    fn an_impostors_mesh_is_a_corner_for_each_of_its_outlines() {
        let solid = solid(TREE_SPRUCE).unwrap();
        for (far, corners, mark) in [(false, 3 * OUTLINE, 0), (true, 3 * OUTLINE_FAR, FAR_CORNER)] {
            let mesh = impostor(&solid.frame, solid.tile, far);
            assert_eq!((mesh.vertices.len(), mesh.indices.len()), (corners, corners));
            assert!(mesh.vertices.iter().enumerate().all(|(k, v)| v.position == solid.frame.centre && u32::from(v.colour[3]) == solid.tile && v.extra[3] == k as u16 | mark));
            assert!((f32::from(mesh.vertices[0].extra[1]) * 1e-4 - solid.frame.across).abs() < 1e-4);
        }
    }

    /// The volume `mesh` encloses, in its own units cubed: over nothing only if its triangles are wound to face out.
    fn volume(mesh: &MeshData) -> f32 {
        mesh.indices
            .chunks_exact(3)
            .map(|triangle| {
                let [p, q, r] = [0, 1, 2].map(|k| mesh.vertices[triangle[k] as usize].position);
                (p[0] * (q[1] * r[2] - q[2] * r[1]) + p[1] * (q[2] * r[0] - q[0] * r[2]) + p[2] * (q[0] * r[1] - q[1] * r[0])) / 6.0
            })
            .sum()
    }

    #[test]
    fn a_rock_is_a_closed_lump_a_quarter_under_the_ground_in_every_carving() {
        for kind in [TREE_ROCK_BOULDER, TREE_ROCK_SLAB].into_iter().chain((KINDS..SHAPES).map(|shape| shape as u8)) {
            for (level, triangles) in [320, 80, 20].into_iter().enumerate() {
                let rock = shape(kind, level).unwrap();
                assert_eq!(rock.indices.len() / 3, triangles);
                let (low, high) = rock.vertices.iter().fold((f32::MAX, f32::MIN), |(low, high), v| (low.min(v.position[1]), high.max(v.position[1])));
                assert!((low + 0.25).abs() < 1e-5 && (high - 1.0).abs() < 1e-5, "{kind}: {low} to {high}");
                assert!(volume(&rock) > 0.5, "{kind} at level {level}: {}", volume(&rock));
            }
        }
    }

    #[test]
    fn a_rocks_carving_is_picked_by_chance_and_a_tree_is_its_kind() {
        assert_eq!(shape_of(TREE_PINE, 0.9), TREE_PINE);
        assert_eq!([0.0, 0.4, 0.9].map(|chance| shape_of(TREE_ROCK_BOULDER, chance)), [TREE_ROCK_BOULDER, KINDS as u8, KINDS as u8 + 1]);
        assert_eq!([0.2, 0.7].map(|chance| shape_of(TREE_ROCK_SLAB, chance)), [TREE_ROCK_SLAB, KINDS as u8 + 2]);
        // However near 1 the chance, a rock keeps to its own kind's carvings.
        assert_eq!([TREE_ROCK_BOULDER, TREE_ROCK_SLAB].map(|kind| shape_of(kind, 1.0)), [KINDS as u8 + 1, KINDS as u8 + 2]);
    }
}
