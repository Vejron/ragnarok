//! A binary glTF file (`.glb`) taken apart: its description and its one buffer, the rows of numbers
//! its accessors hold, and the skeleton and clips of a skinned model in it (`Glb::rig`). The Quest's
//! engine reads its models' shapes and pictures from the same (`vkengine::models`).

use crate::{Affine, Clip, Joint, Keys, Local, Rig, Track};
use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;

/// A 4 × 4 matrix, its columns one after the other, as glTF writes one.
pub type Matrix = [f32; 16];

pub const IDENTITY: Matrix = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

/// `a` times `b`: `b`'s turn first.
pub fn mul(a: &Matrix, b: &Matrix) -> Matrix {
    std::array::from_fn(|i| (0..4).map(|k| a[k * 4 + i % 4] * b[i / 4 * 4 + k]).sum())
}

/// A node's own matrix: the one it gives, or its translation, rotation and scale.
pub fn local(node: &Value) -> Matrix {
    if let Some(matrix) = node["matrix"].as_array() {
        return std::array::from_fn(|i| matrix[i].as_f64().unwrap_or(0.0) as f32);
    }
    let (t, q, s) = (numbers(node, "translation", &[0.0; 3]), numbers(node, "rotation", &[0.0, 0.0, 0.0, 1.0]), numbers(node, "scale", &[1.0; 3]));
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

/// A glTF matrix as the 3 × 4 the rig keeps.
pub fn affine(m: &Matrix) -> Affine {
    std::array::from_fn(|i| m[i % 4 * 4 + i / 4])
}

/// A node's numbers under `key`, or `default` when it gives none.
fn numbers(node: &Value, key: &str, default: &[f32]) -> Vec<f32> {
    node[key].as_array().map_or(default.to_vec(), |values| values.iter().map(|v| v.as_f64().unwrap_or(0.0) as f32).collect())
}

/// glTF's component types of a 16-bit whole number and a 32-bit float.
const SHORT: u64 = 5122;
const FLOAT: u64 = 5126;

/// A `.glb` file taken apart: its description and its one buffer.
pub struct Glb<'a> {
    pub json: Value,
    pub bin: &'a [u8],
}

impl<'a> Glb<'a> {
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
        Ok(Self { json, bin })
    }

    /// What accessor `index` holds: a row of numbers an element, integers marked as normalised scaled
    /// to 0..1 or -1..1.
    ///
    /// # Errors
    ///
    /// Fails on an accessor of a kind not read, or one that runs past the buffer.
    pub fn rows(&self, index: &Value) -> Result<Vec<Vec<f32>>> {
        let accessor = self.accessor(index)?;
        Ok((0..accessor.count).map(|element| (0..accessor.width).map(|k| accessor.at(element, k)).collect()).collect())
    }

    /// What accessor `index` holds, `N` numbers an element, read straight into arrays: a clip's keys,
    /// of which the soldier has hundreds of thousands, read with no row of its own each.
    ///
    /// # Errors
    ///
    /// Fails as `rows` does, or on an accessor whose elements are not `N` numbers.
    pub fn values<const N: usize>(&self, index: &Value) -> Result<Vec<[f32; N]>> {
        let accessor = self.accessor(index)?;
        ensure!(accessor.width == N, "an accessor of {} numbers an element, not {N}", accessor.width);
        // Floats and normalised shorts, as a clip's keys all are (`tools/gltf_prune.py`): read with nothing to decide a number.
        if accessor.kind == SHORT && accessor.normalised {
            let short = |at: usize| f32::from(i16::from_le_bytes([self.bin[at], self.bin[at + 1]])) / 32767.0;
            return Ok((0..accessor.count).map(|element| std::array::from_fn(|k| short(accessor.start + element * accessor.stride + k * 2))).collect());
        }
        if accessor.kind == FLOAT {
            let float = |at: usize| f32::from_le_bytes([self.bin[at], self.bin[at + 1], self.bin[at + 2], self.bin[at + 3]]);
            return Ok((0..accessor.count).map(|element| std::array::from_fn(|k| float(accessor.start + element * accessor.stride + k * 4))).collect());
        }
        Ok((0..accessor.count).map(|element| std::array::from_fn(|k| accessor.at(element, k))).collect())
    }

    /// Accessor `index`: where its numbers lie in the buffer and how they are written.
    fn accessor(&self, index: &Value) -> Result<Accessor<'_>> {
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
        Ok(Accessor { bin: self.bin, kind, size, normalised, width, count, start, stride })
    }

    /// Accessor `index` as whole numbers, for a primitive's indices.
    ///
    /// # Errors
    ///
    /// Fails as `rows` does.
    pub fn indices(&self, index: &Value) -> Result<Vec<u32>> {
        Ok(self.rows(index)?.into_iter().map(|row| row[0] as u32).collect())
    }

    /// The model's skeleton, its first skin's, and every clip that moves it.
    ///
    /// # Errors
    ///
    /// Fails if the model has no skin, or a joint comes before its parent.
    pub fn rig(&self) -> Result<Rig> {
        let nodes = self.json["nodes"].as_array().context("a model with no nodes")?;
        let skin = &self.json["skins"][0];
        let listed: Vec<usize> = skin["joints"].as_array().context("a model with no skin")?.iter().filter_map(|n| Some(n.as_u64()? as usize)).collect();
        ensure!(listed.len() <= 256, "a skeleton of {} joints", listed.len());
        let mut parents = vec![None; nodes.len()];
        for (index, node) in nodes.iter().enumerate() {
            for child in node["children"].as_array().into_iter().flatten().filter_map(Value::as_u64) {
                *parents.get_mut(child as usize).context("a child that is not there")? = Some(index);
            }
        }
        let joint_of = |node: usize| listed.iter().position(|&joint| joint == node);
        let inverse: Vec<Matrix> = if skin["inverseBindMatrices"].is_null() { Vec::new() } else { self.values(&skin["inverseBindMatrices"])? };
        let mut joints = Vec::with_capacity(listed.len());
        let mut base = crate::IDENTITY;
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
            let matrix = inverse.get(at).copied().unwrap_or(IDENTITY);
            joints.push(Joint {
                name: node["name"].as_str().unwrap_or_default().to_owned(),
                parent,
                rest: Local { translation: [t[0], t[1], t[2]], rotation: [q[0], q[1], q[2], q[3]], scale: [s[0], s[1], s[2]] },
                inverse_bind: affine(&matrix),
            });
        }

        let mut clips = Vec::new();
        for animation in self.json["animations"].as_array().into_iter().flatten() {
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
                let times: Vec<f32> = self.values::<1>(&sampler["input"])?.into_iter().map(|[time]| time).collect();
                duration = times.iter().copied().fold(duration, f32::max);
                let track = &mut tracks[joint];
                let output = &sampler["output"];
                match channel["target"]["path"].as_str() {
                    Some("translation") => track.translation = Some(self.keys(times, output, step)?),
                    Some("rotation") => track.rotation = Some(self.keys(times, output, step)?),
                    Some("scale") => track.scale = Some(self.keys(times, output, step)?),
                    _ => {}
                }
            }
            clips.push(Clip { name: animation["name"].as_str().unwrap_or_default().to_owned(), duration, tracks });
        }
        Ok(Rig::new(joints, base, clips))
    }

    /// A clip's keys at `times`, seconds, with their values read from accessor `output`.
    fn keys<const N: usize>(&self, times: Vec<f32>, output: &Value, step: bool) -> Result<Keys<N>> {
        let values = self.values(output)?;
        ensure!(times.len() == values.len(), "a clip with {} times for {} values", times.len(), values.len());
        Ok(Keys { times, values, step })
    }
}

/// Where an accessor's numbers lie in a file's buffer and how they are written.
struct Accessor<'a> {
    bin: &'a [u8],
    /// glTF's component type: 5120 to 5126.
    kind: u64,
    /// Bytes a number.
    size: usize,
    /// Whether integers stand for 0..1 or -1..1.
    normalised: bool,
    /// Numbers an element.
    width: usize,
    /// Elements.
    count: usize,
    /// Where the first element starts in the buffer, bytes.
    start: usize,
    /// Bytes from one element to the next.
    stride: usize,
}

impl Accessor<'_> {
    /// Number `k` of element `element`, which `Glb::accessor` has checked lies in the buffer.
    fn at(&self, element: usize, k: usize) -> f32 {
        let at = self.start + element * self.stride + k * self.size;
        let bytes = &self.bin[at..at + self.size];
        let normalised = self.normalised;
        match self.kind {
            5120 => f32::from(bytes[0] as i8) / if normalised { 127.0 } else { 1.0 },
            5121 => f32::from(bytes[0]) / if normalised { 255.0 } else { 1.0 },
            5122 => f32::from(i16::from_le_bytes([bytes[0], bytes[1]])) / if normalised { 32767.0 } else { 1.0 },
            5123 => f32::from(u16::from_le_bytes([bytes[0], bytes[1]])) / if normalised { 65535.0 } else { 1.0 },
            5125 => u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as f32,
            _ => f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
        }
    }
}
