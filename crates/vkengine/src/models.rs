//! The game's models read from their `.glb` files (`client/public/models/`, built by the Blender
//! scripts in `tools/`), into shapes the engine draws bodies as. A surface's colour is its material's,
//! times its vertices' own where they have one, so it becomes a colour a vertex and needs no material
//! at draw time. Only the people are painted by pictures as well (`tools/character/people.py`): their
//! clothes' atlas and their skins, cut into square layers (`Model::pictures`) that a figure's vertex
//! names with where it is in one.
//!
//! A vehicle is read as shapes by its nodes (`part`): its body, and the parts the app moves on it, a
//! turret, a gun, wheels and rotors, each about where its node turns (`origin`). A skinned model (the
//! soldier) is read as figures, an outfit or a weapon each, and the rig that poses them (`rig`).

use crate::arena::Vertex;
use crate::engine::{FigureData, MeshData, Skin};
use crate::rig::{self, Affine, Clip, Joint, Keys, Local, Rig, Track};
use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;
use std::collections::HashMap;

/// A 4 × 4 matrix, its columns one after the other, as glTF writes one.
type Matrix = [f32; 16];

const IDENTITY: Matrix = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

/// `a` times `b`: `b`'s turn first.
fn mul(a: &Matrix, b: &Matrix) -> Matrix {
    std::array::from_fn(|i| (0..4).map(|k| a[k * 4 + i % 4] * b[i / 4 * 4 + k]).sum())
}

/// A node's own matrix: the one it gives, or its translation, rotation and scale.
fn local(node: &Value) -> Matrix {
    if let Some(matrix) = node["matrix"].as_array() {
        return std::array::from_fn(|i| matrix[i].as_f64().unwrap_or(0.0) as f32);
    }
    let numbers = |key: &str, default: &[f32]| -> Vec<f32> { node[key].as_array().map_or(default.to_vec(), |values| values.iter().map(|v| v.as_f64().unwrap_or(0.0) as f32).collect()) };
    let (t, q, s) = (numbers("translation", &[0.0; 3]), numbers("rotation", &[0.0, 0.0, 0.0, 1.0]), numbers("scale", &[1.0; 3]));
    let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
    [
        (1.0 - 2.0 * (y * y + z * z)) * s[0],
        2.0 * (x * y + z * w) * s[0],
        2.0 * (x * z - y * w) * s[0],
        0.0,
        2.0 * (x * y - z * w) * s[1],
        (1.0 - 2.0 * (x * x + z * z)) * s[1],
        2.0 * (y * z + x * w) * s[1],
        0.0,
        2.0 * (x * z + y * w) * s[2],
        2.0 * (y * z - x * w) * s[2],
        (1.0 - 2.0 * (x * x + y * y)) * s[2],
        0.0,
        t[0],
        t[1],
        t[2],
        1.0,
    ]
}

/// A `.glb` file taken apart: its description and its one buffer.
struct File<'a> {
    json: Value,
    bin: &'a [u8],
}

impl File<'_> {
    /// What accessor `index` holds: a row of numbers an element, integers marked as normalised scaled
    /// to 0..1 or -1..1.
    fn rows(&self, index: &Value) -> Result<Vec<Vec<f32>>> {
        let accessor = &self.json["accessors"][index.as_u64().context("an accessor's index")? as usize];
        ensure!(accessor["sparse"].is_null(), "sparse accessors are not read");
        let width = match accessor["type"].as_str() {
            Some("SCALAR") => 1,
            Some("VEC2") => 2,
            Some("VEC3") => 3,
            Some("VEC4") => 4,
            Some("MAT4") => 16,
            other => bail!("an accessor of type {other:?}"),
        };
        let kind = accessor["componentType"].as_u64().context("an accessor's component type")?;
        let size = match kind {
            5120 | 5121 => 1,
            5122 | 5123 => 2,
            5125 | 5126 => 4,
            other => bail!("an accessor of component type {other}"),
        };
        let normalised = accessor["normalized"].as_bool().unwrap_or(false);
        let count = accessor["count"].as_u64().context("an accessor's count")? as usize;
        let view = &self.json["bufferViews"][accessor["bufferView"].as_u64().context("an accessor with no buffer view")? as usize];
        let start = (view["byteOffset"].as_u64().unwrap_or(0) + accessor["byteOffset"].as_u64().unwrap_or(0)) as usize;
        let stride = view["byteStride"].as_u64().map_or(width * size, |stride| stride as usize);
        ensure!(count == 0 || start + (count - 1) * stride + width * size <= self.bin.len(), "an accessor runs past the buffer");
        let read = |at: usize| -> f32 {
            let bytes = &self.bin[at..at + size];
            match kind {
                5120 => f32::from(bytes[0] as i8) / if normalised { 127.0 } else { 1.0 },
                5121 => f32::from(bytes[0]) / if normalised { 255.0 } else { 1.0 },
                5122 => f32::from(i16::from_le_bytes([bytes[0], bytes[1]])) / if normalised { 32767.0 } else { 1.0 },
                5123 => f32::from(u16::from_le_bytes([bytes[0], bytes[1]])) / if normalised { 65535.0 } else { 1.0 },
                5125 => u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as f32,
                _ => f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
            }
        };
        Ok((0..count).map(|element| (0..width).map(|k| read(start + element * stride + k * size)).collect()).collect())
    }

    /// Accessor `index` as whole numbers, for a primitive's indices.
    fn indices(&self, index: &Value) -> Result<Vec<u32>> {
        Ok(self.rows(index)?.into_iter().map(|row| row[0] as u32).collect())
    }

    /// The image material `material` is painted with, by its index, if any.
    fn image_of(&self, material: usize) -> Option<usize> {
        let texture = &self.json["textures"][self.json["materials"][material]["pbrMetallicRoughness"]["baseColorTexture"]["index"].as_u64()? as usize];
        let source = texture["extensions"]["EXT_texture_webp"]["source"].as_u64().or_else(|| texture["source"].as_u64())?;
        Some(source as usize)
    }

    /// The bytes of image `image`, a WebP file.
    fn image_bytes(&self, image: usize) -> Result<&[u8]> {
        let image = &self.json["images"][image];
        ensure!(image["mimeType"].as_str() == Some("image/webp"), "a picture that is not WebP: {:?}", image["mimeType"]);
        let view = &self.json["bufferViews"][image["bufferView"].as_u64().context("a picture with no buffer view")? as usize];
        let start = view["byteOffset"].as_u64().unwrap_or(0) as usize;
        self.bin.get(start..start + view["byteLength"].as_u64().context("a buffer view's length")? as usize).context("a picture runs past the buffer")
    }

    /// Image `image` decoded: RGBA, rows from the top.
    fn decode(&self, image: usize) -> Result<Vec<u8>> {
        let mut decoder = image_webp::WebPDecoder::new(std::io::Cursor::new(self.image_bytes(image)?))?;
        let mut texels = vec![0; decoder.output_buffer_size().context("a picture too large")?];
        decoder.read_image(&mut texels)?;
        if decoder.has_alpha() {
            return Ok(texels);
        }
        Ok(texels.chunks_exact(3).flat_map(|rgb| [rgb[0], rgb[1], rgb[2], 255]).collect())
    }

    /// Where the pictures its materials are painted with go in layers (`Layout`), from their sizes.
    fn layout(&self) -> Result<Layout> {
        let side = PICTURE_SIDE;
        let mut images: Vec<usize> = (0..self.json["materials"].as_array().map_or(0, Vec::len)).filter_map(|material| self.image_of(material)).collect();
        images.sort_unstable();
        images.dedup();
        let mut layout = Layout::default();
        // The shelf narrower tiles are put on: its layer, how far along it is taken, where it starts
        // down the layer and how tall it is.
        let mut shelf: Option<(u16, u32, u32, u32)> = None;
        for image in images {
            let (width, height) = image_webp::WebPDecoder::new(std::io::Cursor::new(self.image_bytes(image)?))?.dimensions();
            let mut tiles = HashMap::new();
            for row in 0..height.div_ceil(side) {
                for column in 0..width.div_ceil(side) {
                    let size = [(width - column * side).min(side), (height - row * side).min(side)];
                    let fresh = |layout: &mut Layout| -> Result<u16> {
                        layout.layers.push(Vec::new());
                        u16::try_from(layout.layers.len() - 1).ok().filter(|&layer| layer < SKINNED).context("too many layers of pictures")
                    };
                    let (layer, to) = if size == [side, side] {
                        (fresh(&mut layout)?, [0, 0])
                    } else {
                        let (layer, along, down, tall) = match shelf {
                            Some((layer, along, down, tall)) if along + size[0] <= side && down + size[1] <= side => (layer, along, down, tall),
                            Some((layer, _, down, tall)) if down + tall + size[1] <= side => (layer, 0, down + tall, 0),
                            _ => (fresh(&mut layout)?, 0, 0, 0),
                        };
                        shelf = Some((layer, along + size[0], down, tall.max(size[1])));
                        (layer, [along, down])
                    };
                    layout.layers[usize::from(layer)].push(Tile { image, from: [column * side, row * side], size, to });
                    tiles.insert([column, row], (layer, to));
                }
            }
            layout.placed.insert(image, Placed { size: [width, height], tiles });
        }
        Ok(layout)
    }
}

/// A linear colour channel as the sRGB byte the engine's vertices hold (its shaders undo it by a
/// power of 2.2).
fn byte(linear: f32) -> u8 {
    (linear.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0).round() as u8
}

/// A model's file read, to take shapes, figures and a rig from.
/// The name of the material a model's paint is: the surfaces a vehicle's own colour goes on.
pub const PAINT: &str = "paint";
/// The name of the material the people's clothes are made of, white but for its shading: what a
/// soldier's colour or a civilian's own tints (`Figure::outfit`), as the browser's does.
pub const OUTFIT: &str = "outfit";
/// The name of the material the models' window panes are made of.
pub const GLASS: &str = "glass";
/// The name of the material the people's skin is made of, white in the model as the browser tints it.
pub const SKIN: &str = "skin";

/// The side of each layer the people's pictures are cut into, texels: a skin is one whole, and the
/// clothes' atlas is cut into several.
pub const PICTURE_SIDE: u32 = 1024;
/// What a figure's vertex holds in `Vertex::extra[2]` for a surface painted by no picture.
pub const BARE: u16 = u16::MAX;
/// What it holds there for skin, painted by the picture of the person's own skin (`Figure::skin`).
/// Anything less is the layer of `Model::pictures` it is painted from, with where in it in
/// `extra[0]` and `extra[1]`, 0 to 1 across as 0 to 65535.
pub const SKINNED: u16 = u16::MAX - 1;

/// Where a picture went in the layers: its size, texels, and for each tile of `PICTURE_SIDE` cut from
/// it, by column and row, the layer it went to and where its corner is in it.
struct Placed {
    size: [u32; 2],
    tiles: HashMap<[u32; 2], (u16, [u32; 2])>,
}

/// A stretch of a picture copied into a layer: the image, the stretch's corner and size in it, and
/// where its corner goes in the layer, texels.
struct Tile {
    image: usize,
    from: [u32; 2],
    size: [u32; 2],
    to: [u32; 2],
}

/// How a model's pictures are cut into layers: what each layer is made of, and where each picture
/// went, by its image's index. A picture of `PICTURE_SIDE` square is one layer of its own; a larger
/// one is cut into that size, and the tiles narrower than that are shelved together, so the people's
/// atlas of 2048 × 1280 takes three layers.
#[derive(Default)]
struct Layout {
    layers: Vec<Vec<Tile>>,
    placed: HashMap<usize, Placed>,
}

pub struct Model<'a> {
    file: File<'a>,
    layout: Layout,
}

/// The four weights of a vertex as bytes that add up to 255, so a vertex is moved by all of itself.
fn weights(row: &[f32]) -> [u8; 4] {
    let total: f32 = row.iter().take(4).map(|w| w.max(0.0)).sum();
    if total <= 0.0 {
        return [255, 0, 0, 0];
    }
    let mut bytes: [u8; 4] = std::array::from_fn(|k| (row.get(k).copied().unwrap_or(0.0).max(0.0) / total * 255.0).round() as u8);
    let most = (0..4).max_by_key(|&k| bytes[k]).unwrap_or(0);
    let others: u32 = (0..4).filter(|&k| k != most).map(|k| u32::from(bytes[k])).sum();
    bytes[most] = 255u32.saturating_sub(others) as u8;
    bytes
}

/// A glTF matrix as the 3 × 4 the rig keeps.
fn affine(m: &Matrix) -> Affine {
    std::array::from_fn(|i| m[i % 4 * 4 + i / 4])
}

/// 0 to 1 as 0 to 65535.
fn unorm(x: f32) -> u16 {
    (x.clamp(0.0, 1.0) * 65535.0).round() as u16
}

/// A figure's vertex's `Vertex::extra`: where it is in the layer it is painted from, and which (or
/// `SKINNED`, `BARE`), from where it is in its material's picture, `uv`, and where that went.
fn pictured(uv: Option<&Vec<f32>>, skin: bool, placed: Option<&Placed>) -> [u16; 4] {
    match (uv, placed) {
        (Some(uv), _) if skin => [unorm(uv[0]), unorm(uv[1]), SKINNED, 0],
        (Some(uv), Some(placed)) => {
            let side = PICTURE_SIDE as f32;
            let at = [uv[0] * placed.size[0] as f32, uv[1] * placed.size[1] as f32];
            let tile: [u32; 2] = std::array::from_fn(|k| ((at[k] / side).floor().max(0.0) as u32).min(placed.size[k].div_ceil(PICTURE_SIDE) - 1));
            let (layer, corner) = placed.tiles[&tile];
            let within = |k: usize| (at[k] - (tile[k] * PICTURE_SIDE) as f32 + corner[k] as f32) / side;
            [unorm(within(0)), unorm(within(1)), layer, 0]
        }
        _ => [0, 0, BARE, 0],
    }
}

/// `figure` with the pictures it is painted from painted into its vertices' colours instead, its
/// skin from layer `skin`, read at each vertex: for what is drawn without pictures, the pieces a
/// body is blown into.
pub fn bake(figure: &FigureData, pictures: &[Vec<u8>], skin: u16) -> FigureData {
    let side = PICTURE_SIDE as usize;
    let mut baked = figure.clone();
    for vertex in &mut baked.mesh.vertices {
        let layer = match vertex.extra[2] {
            BARE => None,
            SKINNED => Some(skin),
            layer => Some(layer),
        };
        if let Some(texels) = layer.and_then(|layer| pictures.get(usize::from(layer))) {
            let at = |k: usize| ((f32::from(vertex.extra[k]) / 65535.0 * side as f32) as usize).min(side - 1);
            let texel = &texels[(at(1) * side + at(0)) * 4..][..3];
            // The shaders take a byte to the power 2.2, so two of them multiplied are their colours multiplied.
            for (channel, &picture) in vertex.colour.iter_mut().zip(texel) {
                *channel = (u32::from(*channel) * u32::from(picture) / 255) as u8;
            }
        }
        vertex.extra = [0, 0, BARE, 0];
    }
    baked
}

impl<'a> Model<'a> {
    /// # Errors
    ///
    /// Fails if the bytes are not a binary glTF 2 file.
    pub fn read(glb: &'a [u8]) -> Result<Self> {
        ensure!(glb.len() >= 20 && &glb[..4] == b"glTF", "not a .glb file");
        let word = |at: usize| glb.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize).context("the file ends early");
        ensure!(word(4)? == 2, "glTF version {}, not 2", word(4)?);
        let json_length = word(12)?;
        let json: Value = serde_json::from_slice(glb.get(20..20 + json_length).context("the file ends in its description")?)?;
        let bin_at = 20 + json_length;
        let bin = if bin_at + 8 <= glb.len() { glb.get(bin_at + 8..bin_at + 8 + word(bin_at)?).context("the file ends in its buffer")? } else { &[] };
        let file = File { json, bin };
        let layout = file.layout()?;
        Ok(Self { file, layout })
    }

    /// The pictures its materials are painted with, cut into layers of `PICTURE_SIDE` square: each
    /// one's texels, RGBA in sRGB, rows from the top. None for a model painted by no picture.
    ///
    /// # Errors
    ///
    /// Fails if a picture cannot be decoded.
    pub fn pictures(&self) -> Result<Vec<Vec<u8>>> {
        let side = PICTURE_SIDE as usize;
        let mut decoded: HashMap<usize, Vec<u8>> = HashMap::new();
        let mut layers = Vec::with_capacity(self.layout.layers.len());
        for tiles in &self.layout.layers {
            let mut layer = vec![0u8; side * side * 4];
            for tile in tiles {
                let texels = match decoded.entry(tile.image) {
                    std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
                    std::collections::hash_map::Entry::Vacant(entry) => entry.insert(self.file.decode(tile.image)?),
                };
                let width = self.layout.placed[&tile.image].size[0] as usize;
                for row in 0..tile.size[1] as usize {
                    let from = ((tile.from[1] as usize + row) * width + tile.from[0] as usize) * 4;
                    let to = ((tile.to[1] as usize + row) * side + tile.to[0] as usize) * 4;
                    let length = tile.size[0] as usize * 4;
                    layer[to..to + length].copy_from_slice(&texels[from..from + length]);
                }
            }
            layers.push(layer);
        }
        Ok(layers)
    }

    /// The layer of `pictures` that the material named `name` is painted from whole: a skin
    /// (`skin_<tone>_<sex>`). None if it is painted by no picture, or by one cut into several.
    pub fn picture_of(&self, name: &str) -> Option<u16> {
        let material = self.file.json["materials"].as_array()?.iter().position(|material| material["name"].as_str() == Some(name))?;
        let placed = self.layout.placed.get(&self.file.image_of(material)?)?;
        (placed.size == [PICTURE_SIDE; 2]).then(|| placed.tiles[&[0, 0]].0)
    }

    /// One shape, about the model's own origin: the meshes of the nodes `keep` says yes to by name,
    /// each where the file leaves it at rest.
    ///
    /// # Errors
    ///
    /// Fails if nothing is kept, or the model uses what the game's models do not (sparse accessors,
    /// anything but triangles).
    pub fn shape(&self, keep: impl Fn(&str) -> bool) -> Result<MeshData> {
        Ok(self.gather(&|path| keep(path[path.len() - 1]), &|_| true, false)?.mesh)
    }

    /// As `shape`, of the surfaces alone whose material's name `made_of` says yes to: a car without
    /// its panes (`GLASS`), or the panes alone.
    ///
    /// # Errors
    ///
    /// As `shape`: a model with no surface of such a material keeps nothing.
    pub fn shape_of(&self, keep: impl Fn(&str) -> bool, made_of: impl Fn(&str) -> bool) -> Result<MeshData> {
        Ok(self.gather(&|path| keep(path[path.len() - 1]), &made_of, false)?.mesh)
    }

    /// As `shape_of`, of nodes chosen by what they hang under: `keep` is given a node's name after
    /// the names of the nodes over it, outermost first. A tank's turret is what hangs under
    /// `turret` but not under its `gun`.
    ///
    /// # Errors
    ///
    /// As `shape`.
    pub fn part(&self, keep: impl Fn(&[&str]) -> bool, made_of: impl Fn(&str) -> bool) -> Result<MeshData> {
        Ok(self.gather(&keep, &made_of, false)?.mesh)
    }

    /// The names of all its nodes, in the file's order.
    pub fn names(&self) -> Vec<&str> {
        self.file.json["nodes"].as_array().into_iter().flatten().filter_map(|node| node["name"].as_str()).collect()
    }

    /// Whether the node named `name` hangs, at any depth, under the one named `ancestor`.
    pub fn under(&self, name: &str, ancestor: &str) -> bool {
        let Some(nodes) = self.file.json["nodes"].as_array() else { return false };
        let named = |index: usize| nodes.get(index).and_then(|node| node["name"].as_str());
        let parent = |child: usize| nodes.iter().position(|node| node["children"].as_array().is_some_and(|children| children.iter().any(|n| n.as_u64() == Some(child as u64))));
        let Some(mut at) = (0..nodes.len()).find(|&index| named(index) == Some(name)) else { return false };
        while let Some(up) = parent(at) {
            if named(up) == Some(ancestor) {
                return true;
            }
            at = up;
        }
        false
    }

    /// Where the node named `name` is at rest, in the model, metres: the point that what hangs
    /// under it turns about. Nothing for a model without such a node.
    pub fn origin(&self, name: &str) -> Option<[f32; 3]> {
        let nodes = self.file.json["nodes"].as_array()?;
        let scene = self.file.json["scene"].as_u64().unwrap_or(0) as usize;
        let mut pending: Vec<(usize, Matrix)> = self.file.json["scenes"][scene]["nodes"].as_array()?.iter().filter_map(|n| Some((n.as_u64()? as usize, IDENTITY))).collect();
        while let Some((index, parent)) = pending.pop() {
            let node = nodes.get(index)?;
            let matrix = mul(&parent, &local(node));
            if node["name"].as_str() == Some(name) {
                return Some([matrix[12], matrix[13], matrix[14]]);
            }
            pending.extend(node["children"].as_array().into_iter().flatten().filter_map(|n| Some((n.as_u64()? as usize, matrix))));
        }
        None
    }

    /// The skinned meshes of the nodes `keep` says yes to, as they were bound, with the joints each
    /// vertex follows: an outfit of the soldier's, or what one holds.
    ///
    /// # Errors
    ///
    /// As `shape`, and if no skinned node is kept.
    pub fn figure(&self, keep: impl Fn(&str) -> bool) -> Result<FigureData> {
        self.gather(&|path| keep(path[path.len() - 1]), &|_| true, true)
    }

    fn gather(&self, keep: &dyn Fn(&[&str]) -> bool, made_of: &dyn Fn(&str) -> bool, skinned: bool) -> Result<FigureData> {
        let file = &self.file;
        // Every node's matrix in the model, down from the scene's roots.
        let nodes = file.json["nodes"].as_array().context("a model with no nodes")?;
        let scene = file.json["scene"].as_u64().unwrap_or(0) as usize;
        // Each with the names of the nodes over it, outermost first.
        let mut pending: Vec<(usize, Matrix, Vec<&str>)> = file.json["scenes"][scene]["nodes"].as_array().context("a model with no scene")?.iter().filter_map(|n| Some((n.as_u64()? as usize, IDENTITY, Vec::new()))).collect();
        let mut data = MeshData::default();
        let mut skin = Vec::new();
        while let Some((index, parent, mut path)) = pending.pop() {
            let node = nodes.get(index).context("a node that is not there")?;
            let matrix = mul(&parent, &local(node));
            path.push(node["name"].as_str().unwrap_or_default());
            pending.extend(node["children"].as_array().into_iter().flatten().filter_map(|n| Some((n.as_u64()? as usize, matrix, path.clone()))));
            let Some(mesh) = node["mesh"].as_u64().filter(|_| keep(&path)) else { continue };
            if skinned && node["skin"].is_null() {
                continue;
            }
            // A skinned mesh's vertices are where its skeleton holds them, not where its node is.
            let matrix = if node["skin"].is_null() { matrix } else { IDENTITY };
            for primitive in file.json["meshes"][mesh as usize]["primitives"].as_array().into_iter().flatten() {
                ensure!(primitive["mode"].as_u64().unwrap_or(4) == 4, "a primitive that is not triangles");
                let material = &file.json["materials"][primitive["material"].as_u64().unwrap_or(u64::MAX) as usize];
                if !made_of(material["name"].as_str().unwrap_or_default()) {
                    continue;
                }
                let attributes = &primitive["attributes"];
                let positions = file.rows(&attributes["POSITION"])?;
                let normals = if attributes["NORMAL"].is_null() { Vec::new() } else { file.rows(&attributes["NORMAL"])? };
                let colours = if attributes["COLOR_0"].is_null() { Vec::new() } else { file.rows(&attributes["COLOR_0"])? };
                let factor = &material["pbrMetallicRoughness"]["baseColorFactor"];
                let base: [f32; 3] = std::array::from_fn(|k| factor[k].as_f64().unwrap_or(1.0) as f32);
                // A figure's vertex names the picture it is painted from, and where in it.
                let uvs = if !skinned || attributes["TEXCOORD_0"].is_null() { Vec::new() } else { file.rows(&attributes["TEXCOORD_0"])? };
                let skin_of = material["name"].as_str() == Some(SKIN);
                let placed = primitive["material"].as_u64().and_then(|material| file.image_of(material as usize)).and_then(|image| self.layout.placed.get(&image));
                let painted = matches!(material["name"].as_str(), Some(PAINT | OUTFIT));
                let first = data.vertices.len() as u32;
                for (at, p) in positions.iter().enumerate() {
                    let position = std::array::from_fn(|k| matrix[k] * p[0] + matrix[4 + k] * p[1] + matrix[8 + k] * p[2] + matrix[12 + k]);
                    let n = normals.get(at).map_or([0.0, 1.0, 0.0], |n| [n[0], n[1], n[2]]);
                    let turned: [f32; 3] = std::array::from_fn(|k| matrix[k] * n[0] + matrix[4 + k] * n[1] + matrix[8 + k] * n[2]);
                    let length = turned.iter().map(|c| c * c).sum::<f32>().sqrt().max(1e-6);
                    // The fourth says whether the surface is the model's paint, which a body may be given its own colour of.
                    let normal = [0, 1, 2, 3].map(|k| if k < 3 { (turned[k] / length * 127.0).round() as i8 } else if painted { 127 } else { 0 });
                    let own = colours.get(at).map_or([1.0; 3], |c| [c[0], c[1], c[2]]);
                    let extra = if skinned { pictured(uvs.get(at), skin_of, placed) } else { [0; 4] };
                    // A figure's alpha is the role its shirt is marked with, for the vest painted over it
                    // (`figure_fs`); anything else's is whole.
                    let mark = if skinned { colours.get(at).and_then(|c| c.get(3)).map_or(255, |a| (a.clamp(0.0, 1.0) * 255.0).round() as u8) } else { 255 };
                    data.vertices.push(Vertex { position, normal, colour: [byte(base[0] * own[0]), byte(base[1] * own[1]), byte(base[2] * own[2]), mark], extra });
                }
                if skinned {
                    let (joints, weighed) = (file.rows(&attributes["JOINTS_0"])?, file.rows(&attributes["WEIGHTS_0"])?);
                    ensure!(joints.len() == positions.len() && weighed.len() == positions.len(), "a skinned primitive without a joint and a weight a vertex");
                    skin.extend(joints.iter().zip(&weighed).map(|(joints, weighed)| Skin { joints: std::array::from_fn(|k| joints[k] as u8), weights: weights(weighed) }));
                }
                let indices = if primitive["indices"].is_null() { (0..positions.len() as u32).collect() } else { file.indices(&primitive["indices"])? };
                ensure!(indices.len().is_multiple_of(3) && indices.iter().all(|&i| (i as usize) < positions.len()), "a primitive's indices do not fit its vertices");
                data.indices.extend(indices.into_iter().map(|i| first + i));
            }
        }
        ensure!(!data.indices.is_empty(), "a model with nothing to draw");

        // The ball round it: about the middle of its box.
        let (mut low, mut high) = ([f32::MAX; 3], [f32::MIN; 3]);
        for vertex in &data.vertices {
            for k in 0..3 {
                low[k] = low[k].min(vertex.position[k]);
                high[k] = high[k].max(vertex.position[k]);
            }
        }
        data.centre = std::array::from_fn(|k| (low[k] + high[k]) * 0.5);
        data.radius = data.vertices.iter().map(|v| (0..3).map(|k| (v.position[k] - data.centre[k]).powi(2)).sum::<f32>()).fold(0.0, f32::max).sqrt();
        Ok(FigureData { mesh: data, skin })
    }

    /// The model's skeleton and every clip that moves it.
    ///
    /// # Errors
    ///
    /// Fails if the model has no skin, or a joint comes before its parent.
    pub fn rig(&self) -> Result<Rig> {
        let file = &self.file;
        let nodes = file.json["nodes"].as_array().context("a model with no nodes")?;
        let skin = &file.json["skins"][0];
        let listed: Vec<usize> = skin["joints"].as_array().context("a model with no skin")?.iter().filter_map(|n| Some(n.as_u64()? as usize)).collect();
        ensure!(listed.len() <= 256, "a skeleton of {} joints", listed.len());
        let mut parents = vec![None; nodes.len()];
        for (index, node) in nodes.iter().enumerate() {
            for child in node["children"].as_array().into_iter().flatten().filter_map(Value::as_u64) {
                *parents.get_mut(child as usize).context("a child that is not there")? = Some(index);
            }
        }
        let joint_of = |node: usize| listed.iter().position(|&joint| joint == node);
        let inverse = if skin["inverseBindMatrices"].is_null() { Vec::new() } else { file.rows(&skin["inverseBindMatrices"])? };
        let numbers = |node: &Value, key: &str, default: &[f32]| -> Vec<f32> { node[key].as_array().map_or(default.to_vec(), |values| values.iter().map(|v| v.as_f64().unwrap_or(0.0) as f32).collect()) };
        let mut joints = Vec::with_capacity(listed.len());
        let mut base = rig::IDENTITY;
        for (at, &index) in listed.iter().enumerate() {
            let node = nodes.get(index).context("a joint that is not there")?;
            ensure!(node["matrix"].is_null(), "a joint placed by a matrix");
            let parent = parents[index].and_then(joint_of);
            ensure!(parent.is_none_or(|parent| parent < at), "a joint before its parent");
            if at == 0 {
                // What is above the skeleton in the file places all of it.
                let mut above = IDENTITY;
                let mut up = parents[index];
                while let Some(ancestor) = up {
                    above = mul(&local(&nodes[ancestor]), &above);
                    up = parents[ancestor];
                }
                base = affine(&above);
            }
            let (t, q, s) = (numbers(node, "translation", &[0.0; 3]), numbers(node, "rotation", &[0.0, 0.0, 0.0, 1.0]), numbers(node, "scale", &[1.0; 3]));
            ensure!(t.len() == 3 && q.len() == 4 && s.len() == 3, "a joint's place is not three, four and three numbers");
            let matrix: Matrix = inverse.get(at).map_or(IDENTITY, |row| std::array::from_fn(|k| row[k]));
            joints.push(Joint {
                name: node["name"].as_str().unwrap_or_default().to_owned(),
                parent,
                rest: Local { translation: [t[0], t[1], t[2]], rotation: [q[0], q[1], q[2], q[3]], scale: [s[0], s[1], s[2]] },
                inverse_bind: affine(&matrix),
            });
        }

        let mut clips = Vec::new();
        for animation in file.json["animations"].as_array().into_iter().flatten() {
            let mut tracks = vec![Track::default(); joints.len()];
            let mut duration = 0.0f32;
            for channel in animation["channels"].as_array().into_iter().flatten() {
                let Some(joint) = channel["target"]["node"].as_u64().and_then(|node| joint_of(node as usize)) else { continue };
                let sampler = &animation["samplers"][channel["sampler"].as_u64().context("a channel with no sampler")? as usize];
                let step = match sampler["interpolation"].as_str().unwrap_or("LINEAR") {
                    "LINEAR" => false,
                    "STEP" => true,
                    other => bail!("a clip interpolated by {other}"),
                };
                let times: Vec<f32> = file.rows(&sampler["input"])?.into_iter().map(|row| row[0]).collect();
                let values = file.rows(&sampler["output"])?;
                ensure!(times.len() == values.len(), "a clip with {} times for {} values", times.len(), values.len());
                duration = times.iter().copied().fold(duration, f32::max);
                let track = &mut tracks[joint];
                match channel["target"]["path"].as_str() {
                    Some("translation") => track.translation = Some(Keys { times, values: values.iter().map(|v| [v[0], v[1], v[2]]).collect(), step }),
                    Some("rotation") => track.rotation = Some(Keys { times, values: values.iter().map(|v| [v[0], v[1], v[2], v[3]]).collect(), step }),
                    Some("scale") => track.scale = Some(Keys { times, values: values.iter().map(|v| [v[0], v[1], v[2]]).collect(), step }),
                    _ => {}
                }
            }
            clips.push(Clip { name: animation["name"].as_str().unwrap_or_default().to_owned(), duration, tracks });
        }
        Ok(Rig::new(joints, base, clips))
    }
}

/// Reads a model as one shape (`Model::shape`).
///
/// # Errors
///
/// Fails if the bytes are not a binary glTF 2 file, or as `Model::shape` does.
pub fn load(glb: &[u8], keep: impl Fn(&str) -> bool) -> Result<MeshData> {
    Model::read(glb)?.shape(keep)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(name: &str) -> MeshData {
        let path = format!("{}/../../client/public/models/{name}.glb", env!("CARGO_MANIFEST_DIR"));
        load(&std::fs::read(&path).unwrap_or_else(|error| panic!("{path}: {error}")), |_| true).unwrap_or_else(|error| panic!("{name}: {error:#}"))
    }

    /// The lowest and highest of a model's vertices along each axis, metres.
    fn bounds(data: &MeshData) -> ([f32; 3], [f32; 3]) {
        data.vertices.iter().fold(([f32::MAX; 3], [f32::MIN; 3]), |(low, high), v| (std::array::from_fn(|k| low[k].min(v.position[k])), std::array::from_fn(|k| high[k].max(v.position[k]))))
    }

    #[test]
    fn a_car_is_read_as_long_as_a_car_with_its_wheels_out_at_its_corners() {
        let car = model("volvo_240");
        let (low, high) = bounds(&car);
        let size: [f32; 3] = std::array::from_fn(|k| high[k] - low[k]);
        assert!((1.5..2.1).contains(&size[0]) && (1.2..1.7).contains(&size[1]) && (4.3..5.3).contains(&size[2]), "{size:?}");
        // The wheels are nodes of their own, each moved out to its corner: left at the model's origin
        // they would all sit in its middle, and the model would be no wider low down than its body.
        let low_down = car.vertices.iter().filter(|v| v.position[1] < low[1] + 0.2).map(|v| v.position[0].abs()).fold(0.0, f32::max);
        assert!(low_down > size[0] * 0.4, "{low_down}");
        assert!(car.radius > size[2] * 0.5 && car.radius < size[2]);
    }

    #[test]
    fn a_cars_paint_and_a_persons_outfit_are_marked_in_their_vertices_and_nothing_else_of_them_is() {
        for file in ["volvo_240", "player"] {
            let model = model(file);
            let painted = model.vertices.iter().filter(|v| v.normal[3] == 127).count();
            assert!(painted > model.vertices.len() / 20 && painted < model.vertices.len(), "{file}: {painted} of {}", model.vertices.len());
            assert!(model.vertices.iter().all(|v| v.normal[3] == 127 || v.normal[3] == 0));
        }
    }

    #[test]
    fn a_models_colours_are_its_materials_and_more_than_one() {
        let car = model("volvo_240");
        let mut colours: Vec<[u8; 4]> = car.vertices.iter().map(|v| v.colour).collect();
        colours.sort_unstable();
        colours.dedup();
        assert!((4..=8).contains(&colours.len()), "{colours:?}");
    }

    #[test]
    fn a_cars_panes_and_the_rest_of_it_are_two_shapes_that_make_up_the_whole_and_a_tank_has_no_panes() {
        let whole = model("volvo_240");
        let bytes = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../client/public/models/volvo_240.glb")).unwrap();
        let car = Model::read(&bytes).unwrap();
        let panes = car.shape_of(|_| true, |material| material == GLASS).unwrap();
        let solid = car.shape_of(|_| true, |material| material != GLASS).unwrap();
        assert!(!panes.indices.is_empty() && panes.indices.len() < solid.indices.len());
        assert_eq!(panes.indices.len() + solid.indices.len(), whole.indices.len());
        let bytes = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../client/public/models/tank.glb")).unwrap();
        assert!(Model::read(&bytes).unwrap().shape_of(|_| true, |material| material == GLASS).is_err());
    }

    #[test]
    fn a_tanks_hull_its_turret_and_its_gun_are_three_parts_that_make_up_the_whole_and_the_turret_has_its_pivot() {
        let whole = model("tank");
        let bytes = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../client/public/models/tank.glb")).unwrap();
        let tank = Model::read(&bytes).unwrap();
        let hull = tank.part(|path| !path.contains(&"turret"), |_| true).unwrap();
        let turret = tank.part(|path| path.contains(&"turret") && !path.contains(&"gun"), |_| true).unwrap();
        let gun = tank.part(|path| path.contains(&"gun"), |_| true).unwrap();
        assert_eq!(hull.indices.len() + turret.indices.len() + gun.indices.len(), whole.indices.len());
        // The barrel reaches further ahead (-z) than the turret it hangs on.
        let ahead = |mesh: &MeshData| mesh.vertices.iter().map(|v| v.position[2]).fold(f32::MAX, f32::min);
        assert!(ahead(&gun) < ahead(&turret) - 1.0, "{} against {}", ahead(&gun), ahead(&turret));
        assert_eq!(tank.origin("turret"), Some(shared::vehicles::tank::TANK_TURRET_PIVOT));
        assert_eq!(tank.origin("no such node"), None);
        // Its roof gun hangs on the turret, under its mount, and not the other way round.
        assert!(tank.under("mg_gun", "turret") && tank.under("mg_gun", "mg") && tank.under("mg", "turret"));
        assert!(!tank.under("turret", "mg") && !tank.under("mg", "gun") && !tank.under("no such node", "turret"));
    }

    #[test]
    fn the_soldier_is_read_standing_as_tall_as_a_person_with_colours_of_their_own() {
        let soldier = model("player");
        let (low, high) = bounds(&soldier);
        assert!((1.6..2.0).contains(&(high[1] - low[1])), "{low:?} to {high:?}");
        assert!(soldier.vertices.iter().any(|v| v.colour != soldier.vertices[0].colour));
    }

    #[test]
    fn one_outfit_of_the_soldiers_file_is_a_small_part_of_it_and_a_name_nothing_has_is_refused() {
        let path = format!("{}/../../client/public/models/player.glb", env!("CARGO_MANIFEST_DIR"));
        let bytes = std::fs::read(&path).expect("the soldier");
        let (all, one) = (load(&bytes, |_| true).unwrap(), load(&bytes, |name| name == "body_soldier_man").unwrap());
        assert!(one.indices.len() * 8 < all.indices.len(), "{} of {}", one.indices.len(), all.indices.len());
        let (low, high) = bounds(&one);
        assert!((1.6..2.0).contains(&(high[1] - low[1])) && low[1].abs() < 0.05, "{low:?} to {high:?}");
        assert!(load(&bytes, |name| name == "body_of_nobody").is_err());
    }

    #[test]
    fn every_model_of_the_game_is_read_with_unit_normals() {
        let dir = format!("{}/../../client/public/models", env!("CARGO_MANIFEST_DIR"));
        let mut read = 0;
        for entry in std::fs::read_dir(&dir).expect("the models") {
            let path = entry.expect("an entry").path();
            if path.extension().is_none_or(|extension| extension != "glb") {
                continue;
            }
            let data = load(&std::fs::read(&path).expect("a model"), |_| true).unwrap_or_else(|error| panic!("{}: {error:#}", path.display()));
            for vertex in &data.vertices {
                let length = vertex.normal[..3].iter().map(|&c| f32::from(c).powi(2)).sum::<f32>().sqrt();
                assert!((120.0..134.0).contains(&length), "{}: a normal of {length}", path.display());
            }
            read += 1;
        }
        assert!(read > 30, "{read} models");
    }

    #[test]
    fn an_officers_and_a_medics_shirt_is_marked_with_their_role_where_the_picture_has_a_vests_pattern_and_a_soldiers_is_not() {
        let path = format!("{}/../../client/public/models/player.glb", env!("CARGO_MANIFEST_DIR"));
        let bytes = std::fs::read(&path).expect("the soldier");
        let model = Model::read(&bytes).unwrap();
        let pictures = model.pictures().unwrap();
        // The alpha of the picture at a vertex: its place in its layer, in sixteen bits.
        let alpha = |v: &Vertex| {
            let side = PICTURE_SIDE as usize;
            let at = |k: usize| ((f32::from(v.extra[k]) / 65535.0 * side as f32) as usize).min(side - 1);
            pictures[usize::from(v.extra[2])][(at(1) * side + at(0)) * 4 + 3]
        };
        for (body, mark) in [("body_officer_man", 128), ("body_officer_woman_lod1", 128), ("body_medic_man", 64), ("body_medic_woman", 64)] {
            let figure = model.figure(|name| name == body).unwrap();
            let marked: Vec<&Vertex> = figure.mesh.vertices.iter().filter(|v| v.colour[3] < 255).collect();
            // The mark is stored in sixteen bits, so it reads within a step of its byte.
            assert!(!marked.is_empty() && marked.iter().all(|v| v.colour[3].abs_diff(mark) <= 1 && v.extra[2] < SKINNED), "{body}");
            // The vest's level of the pattern (0.8) under some of them, and plain cloth (1) under others: the sleeves.
            assert!(marked.iter().any(|v| alpha(v).abs_diff(204) < 13), "{body}: no vest");
            assert!(marked.iter().any(|v| alpha(v) == 255), "{body}: all vest");
        }
        for body in ["body_soldier_man", "body_civilian_shirt", "body_soldier_woman"] {
            assert!(model.figure(|name| name == body).unwrap().mesh.vertices.iter().all(|v| v.colour[3] == 255), "{body}");
        }
    }

    #[test]
    fn the_peoples_pictures_are_cut_into_square_layers_and_each_triangle_of_a_body_is_painted_from_one_of_them() {
        let path = format!("{}/../../client/public/models/player.glb", env!("CARGO_MANIFEST_DIR"));
        let bytes = std::fs::read(&path).expect("the soldier");
        let model = Model::read(&bytes).unwrap();
        let pictures = model.pictures().unwrap();
        // The clothes' atlas of 2048 × 1280 in three, and six skins.
        assert_eq!(pictures.len(), crate::engine::PICTURE_LAYERS as usize);
        assert!(pictures.iter().all(|layer| layer.len() == (PICTURE_SIDE * PICTURE_SIDE * 4) as usize));
        let mut skins: Vec<u16> = ["light", "medium", "dark"].iter().flat_map(|tone| ["man", "woman"].map(|sex| model.picture_of(&format!("skin_{tone}_{sex}")).unwrap_or_else(|| panic!("no {tone} {sex}")))).collect();
        skins.sort_unstable();
        skins.dedup();
        assert_eq!(skins.len(), 6);
        assert_eq!(model.picture_of(OUTFIT), None, "the atlas is cut into several layers");
        for body in ["body_soldier_man", "body_civilian_blouse", "body_medic_woman_lod2"] {
            let figure = model.figure(|name| name == body).unwrap();
            let layer = |index: u32| figure.mesh.vertices[index as usize].extra[2];
            assert!(figure.mesh.vertices.iter().all(|v| v.extra[2] == SKINNED || usize::from(v.extra[2]) < pictures.len()), "{body}");
            assert!(figure.mesh.vertices.iter().any(|v| v.extra[2] == SKINNED) && figure.mesh.vertices.iter().any(|v| v.extra[2] < SKINNED), "{body}");
            for triangle in figure.mesh.indices.chunks_exact(3) {
                assert!(layer(triangle[0]) == layer(triangle[1]) && layer(triangle[1]) == layer(triangle[2]), "{body}: a triangle across two layers");
            }
        }
        // Painted in, a body's skin takes the colour of the picture: a dark skin is darker than a light one.
        let figure = model.figure(|name| name == "body_soldier_man").unwrap();
        let brightness = |skin: &str| {
            let baked = bake(&figure, &pictures, model.picture_of(skin).unwrap());
            let skinned = figure.mesh.vertices.iter().zip(&baked.mesh.vertices).filter(|(v, _)| v.extra[2] == SKINNED);
            skinned.map(|(_, baked)| baked.colour[..3].iter().map(|&c| u32::from(c)).sum::<u32>()).sum::<u32>()
        };
        assert!(brightness("skin_dark_man") * 3 < brightness("skin_light_man") * 2, "{} against {}", brightness("skin_dark_man"), brightness("skin_light_man"));
        // Nothing else of the game's is painted by a picture.
        let ape = std::fs::read(format!("{}/../../client/public/models/ape.glb", env!("CARGO_MANIFEST_DIR"))).unwrap();
        let ape = Model::read(&ape).unwrap();
        assert!(ape.pictures().unwrap().is_empty() && ape.figure(|name| name == "body_ape").unwrap().mesh.vertices.iter().all(|v| v.extra[2] == BARE));
    }

    #[test]
    fn bytes_that_are_no_model_are_refused() {
        assert!(load(b"not a model at all, whatever it is", |_| true).is_err());
        assert!(load(&[], |_| true).is_err());
    }

    #[test]
    fn the_soldiers_rig_has_a_skeleton_from_the_hips_out_and_every_clip_the_game_plays() {
        let path = format!("{}/../../client/public/models/player.glb", env!("CARGO_MANIFEST_DIR"));
        let bytes = std::fs::read(&path).expect("the soldier");
        let rig = Model::read(&bytes).unwrap().rig().unwrap();
        assert!(rig.joints.len() > 30 && rig.joint("head").is_some() && rig.joint("hand_R").is_some());
        for name in ["idle", "walk_fwd", "run_fwd", "free_idle", "crouch_idle", "crawl_fwd", "chute", "freefall", "swim_fwd", "sit"] {
            let clip = &rig.clips[rig.clip(name).unwrap_or_else(|| panic!("no clip {name}"))];
            assert!(clip.duration > 0.1 && clip.tracks.iter().any(|track| track.rotation.is_some()), "{name}");
        }
    }

    /// Where each of a figure's vertices is with its rig posed by `clip` at its start, or at rest.
    fn posed_by(rig: &rig::Rig, figure: &FigureData, clip: Option<&str>) -> Vec<[f32; 3]> {
        let mut mix = rig::Mix::default();
        if let Some(clip) = clip {
            mix.add(rig, rig.clip(clip).unwrap(), 0.0, 1.0);
        }
        let mut palette = Vec::new();
        rig.skin(&mix.pose(rig), &mut palette);
        figure
            .mesh
            .vertices
            .iter()
            .zip(&figure.skin)
            .map(|(vertex, skin)| {
                let mut at = [0.0f32; 3];
                for (joint, weight) in skin.joints.iter().zip(skin.weights) {
                    let moved = rig::apply(&palette[usize::from(*joint)], vertex.position);
                    for k in 0..3 {
                        at[k] += moved[k] * f32::from(weight) / 255.0;
                    }
                }
                at
            })
            .collect()
    }

    #[test]
    fn the_soldier_posed_by_a_clip_stands_on_the_ground_with_their_head_up_and_arms_down() {
        let path = format!("{}/../../client/public/models/player.glb", env!("CARGO_MANIFEST_DIR"));
        let bytes = std::fs::read(&path).expect("the soldier");
        let model = Model::read(&bytes).unwrap();
        let (rig, figure) = (model.rig().unwrap(), model.figure(|name| name == "body_soldier_man").unwrap());
        assert_eq!(figure.skin.len(), figure.mesh.vertices.len());
        assert!(figure.skin.iter().all(|skin| skin.weights.iter().map(|&w| u32::from(w)).sum::<u32>() == 255 && skin.joints.iter().all(|&joint| usize::from(joint) < rig.joints.len())));
        let posed = |clip: Option<&str>| posed_by(&rig, &figure, clip);
        // At rest every vertex is where it was bound, but a end's, which rests shrunk to nothing
        // on its bone (`stump_*`) until a limb is lost.
        let mut ends = 0;
        for ((at, vertex), skin) in posed(None).iter().zip(&figure.mesh.vertices).zip(&figure.skin) {
            if rig.joints[usize::from(skin.joints[0])].name.starts_with("stump_") {
                ends += 1;
                continue;
            }
            assert!((0..3).all(|k| (at[k] - vertex.position[k]).abs() < 2e-3), "{at:?} for {:?}", vertex.position);
        }
        assert!(ends > 0, "the body has its ends");
        // Standing idle with nothing in hand: as tall as bound, and far narrower, the arms no longer out.
        let span = |points: &[[f32; 3]], k: usize| points.iter().map(|p| p[k]).fold(f32::MIN, f32::max) - points.iter().map(|p| p[k]).fold(f32::MAX, f32::min);
        let (bound, idle) = (posed(None), posed(Some("free_idle")));
        assert!((1.6..2.0).contains(&span(&idle, 1)), "{} m tall", span(&idle, 1));
        assert!(idle.iter().map(|p| p[1]).fold(f32::MAX, f32::min).abs() < 0.08);
        assert!(span(&idle, 0) < span(&bound, 0) * 0.75, "{} m wide of {}", span(&idle, 0), span(&bound, 0));
    }

    #[test]
    fn the_ape_has_the_bones_its_arms_are_bent_by_and_stands_on_its_knuckles() {
        let path = format!("{}/../../client/public/models/ape.glb", env!("CARGO_MANIFEST_DIR"));
        let bytes = std::fs::read(&path).expect("the ape");
        let model = Model::read(&bytes).unwrap();
        let (rig, figure) = (model.rig().unwrap(), model.figure(|name| name == "body_ape").unwrap());
        for name in ["hips", "chest", "head", "clavicle_L", "upper_arm_L", "forearm_L", "hand_L", "palm_L", "fingers_L", "hand_R", "thigh_R", "shin_R", "foot_R"] {
            assert!(rig.joint(name).is_some(), "no joint {name}");
        }
        for name in ["idle", "air", "hang", "land"] {
            let clip = &rig.clips[rig.clip(name).unwrap_or_else(|| panic!("no clip {name}"))];
            assert!(clip.duration > 0.1 && clip.tracks.iter().any(|track| track.rotation.is_some()), "{name}");
        }
        assert_eq!(figure.skin.len(), figure.mesh.vertices.len());
        assert!(figure.skin.iter().all(|skin| skin.weights.iter().map(|&w| u32::from(w)).sum::<u32>() == 255 && skin.joints.iter().all(|&joint| usize::from(joint) < rig.joints.len())));
        let (bound, idle) = (posed_by(&rig, &figure, None), posed_by(&rig, &figure, Some("idle")));
        for (at, vertex) in bound.iter().zip(&figure.mesh.vertices) {
            assert!((0..3).all(|k| (at[k] - vertex.position[k]).abs() < 2e-3), "{at:?} for {:?}", vertex.position);
        }
        // Bound, its arms are out to the sides, a span far wider than it is tall. Idle, it is
        // lower than a man, on the ground, and its hands are down in front of it (the model faces +z).
        let reach = |points: &[[f32; 3]], k: usize| (points.iter().map(|p| p[k]).fold(f32::MAX, f32::min), points.iter().map(|p| p[k]).fold(f32::MIN, f32::max));
        let (low, high) = reach(&idle, 1);
        assert!(low.abs() < 0.03 && (1.1..1.5).contains(&high), "from {low} to {high} m");
        assert!(reach(&bound, 0).1 > 1.2 && reach(&idle, 0).1 < 0.6, "{:?} wide", reach(&idle, 0));
        // A hand's vertices are the ones skinned to its fingers.
        let fingers = rig.joint("fingers_L").unwrap();
        let hand: Vec<[f32; 3]> = idle.iter().zip(&figure.skin).filter(|(_, skin)| usize::from(skin.joints[0]) == fingers && skin.weights[0] > 200).map(|(at, _)| *at).collect();
        assert!(!hand.is_empty() && hand.iter().all(|at| at[1] < 0.12 && at[2] > 0.1 && at[0] > 0.15), "{hand:?}");
    }
}
