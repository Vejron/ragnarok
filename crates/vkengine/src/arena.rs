//! Every mesh's vertices in one buffer and its indices in another, as `engine/src/gpu/arena.ts` keeps
//! them in the browser: a pass binds the two once, and a draw is offsets into them. The buffers are a
//! fixed size, the headset's budget for geometry, and stay mapped: a mesh is written straight into them.

use crate::gpu::{Buffer, Gpu};
use anyhow::{Context, Result};
use ash::vk;

/// A vertex as every mesh stores it, 28 bytes: where it is in metres from its mesh's origin (a tile's
/// corner, so a float holds it to a fraction of a millimetre), its normal as signed bytes, its
/// colour as sRGB bytes, and four numbers more that only a building's walls and roof use
/// (`world::walled`): nothing for the rest.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [i8; 4],
    pub colour: [u8; 4],
    pub extra: [u16; 4],
}

/// Which stretches of a buffer are free, in its elements.
pub struct Ranges {
    /// The free stretches, `(start, length)`, in order and never touching.
    free: Vec<(u32, u32)>,
    size: u32,
}

impl Ranges {
    pub fn new(size: u32) -> Self {
        Self { free: vec![(0, size)], size }
    }

    /// Takes `length` elements from the first stretch that holds them. `None` when none does.
    pub fn take(&mut self, length: u32) -> Option<u32> {
        if length == 0 {
            return Some(0);
        }
        let at = self.free.iter().position(|&(_, free)| free >= length)?;
        let (start, free) = self.free[at];
        if free == length {
            self.free.remove(at);
        } else {
            self.free[at] = (start + length, free - length);
        }
        Some(start)
    }

    /// Gives `length` elements from `start` back, joining them to the free stretches beside them.
    pub fn give(&mut self, start: u32, length: u32) {
        if length == 0 {
            return;
        }
        let at = self.free.partition_point(|&(s, _)| s < start);
        self.free.insert(at, (start, length));
        if at + 1 < self.free.len() && self.free[at].0 + self.free[at].1 == self.free[at + 1].0 {
            self.free[at].1 += self.free[at + 1].1;
            self.free.remove(at + 1);
        }
        if at > 0 && self.free[at - 1].0 + self.free[at - 1].1 == self.free[at].0 {
            self.free[at - 1].1 += self.free[at].1;
            self.free.remove(at);
        }
    }

    /// The elements taken now.
    pub fn used(&self) -> u32 {
        self.size - self.free.iter().map(|&(_, length)| length).sum::<u32>()
    }
}

/// Where a mesh's data sits in the arena.
#[derive(Clone, Copy, Debug)]
pub struct Slot {
    pub base_vertex: u32,
    pub vertex_count: u32,
    pub first_index: u32,
    pub index_count: u32,
}

/// The two buffers and what of them is taken.
pub struct Arena {
    pub vertices: Buffer,
    pub indices: Buffer,
    vertex_ranges: Ranges,
    index_ranges: Ranges,
    /// Slots given up, with the frame they were last drawn in: freed once no frame in flight reads them.
    retired: Vec<(u64, Slot)>,
}

impl Arena {
    /// An arena with room for `vertices` vertices and `indices` indices.
    ///
    /// # Safety
    ///
    /// The device must be valid.
    pub unsafe fn new(gpu: &Gpu, vertices: u32, indices: u32) -> Result<Self> {
        unsafe {
            Ok(Self {
                vertices: gpu.buffer(u64::from(vertices) * size_of::<Vertex>() as u64, vk::BufferUsageFlags::VERTEX_BUFFER)?,
                indices: gpu.buffer(u64::from(indices) * 4, vk::BufferUsageFlags::INDEX_BUFFER)?,
                vertex_ranges: Ranges::new(vertices),
                index_ranges: Ranges::new(indices),
                retired: Vec::new(),
            })
        }
    }

    /// Writes a mesh in.
    ///
    /// # Errors
    ///
    /// Fails when the arena has no stretch left that holds it.
    pub fn put(&mut self, vertices: &[Vertex], indices: &[u32]) -> Result<Slot> {
        let base_vertex = self.vertex_ranges.take(vertices.len() as u32).context("the arena is out of vertices")?;
        let Some(first_index) = self.index_ranges.take(indices.len() as u32) else {
            self.vertex_ranges.give(base_vertex, vertices.len() as u32);
            anyhow::bail!("the arena is out of indices");
        };
        // SAFETY: both stretches were just taken from buffers of that many elements, mapped for good.
        unsafe {
            std::ptr::copy_nonoverlapping(vertices.as_ptr(), self.vertices.mapped.cast::<Vertex>().add(base_vertex as usize), vertices.len());
            std::ptr::copy_nonoverlapping(indices.as_ptr(), self.indices.mapped.cast::<u32>().add(first_index as usize), indices.len());
        }
        Ok(Slot { base_vertex, vertex_count: vertices.len() as u32, first_index, index_count: indices.len() as u32 })
    }

    /// Gives a mesh's room up. It is free once the frames in flight at `frame` are done.
    pub fn retire(&mut self, slot: Slot, frame: u64) {
        self.retired.push((frame, slot));
    }

    /// Frees what was retired before `done`, the last frame the GPU is finished with.
    pub fn collect(&mut self, done: u64) {
        let (vertices, indices) = (&mut self.vertex_ranges, &mut self.index_ranges);
        self.retired.retain(|&(frame, slot)| {
            if frame > done {
                return true;
            }
            vertices.give(slot.base_vertex, slot.vertex_count);
            indices.give(slot.first_index, slot.index_count);
            false
        });
    }

    /// The vertices and indices taken now.
    pub fn used(&self) -> (u32, u32) {
        (self.vertex_ranges.used(), self.index_ranges.used())
    }

    /// Frees the buffers.
    ///
    /// # Safety
    ///
    /// The GPU must be idle.
    pub unsafe fn destroy(self, gpu: &Gpu) {
        unsafe {
            gpu.free_buffer(self.vertices);
            gpu.free_buffer(self.indices);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_vertex_is_twenty_eight_bytes() {
        assert_eq!(size_of::<Vertex>(), 28);
        // A figure's joints and weights follow it, where its pipeline looks for them.
        assert_eq!((size_of::<crate::engine::FigureVertex>(), std::mem::offset_of!(crate::engine::FigureVertex, skin)), (36, 28));
    }

    #[test]
    fn stretches_given_back_join_up_and_are_taken_again() {
        let mut ranges = Ranges::new(100);
        let (a, b, c) = (ranges.take(30).unwrap(), ranges.take(30).unwrap(), ranges.take(30).unwrap());
        assert_eq!((a, b, c), (0, 30, 60));
        assert_eq!(ranges.take(20), None, "only ten are left");
        ranges.give(a, 30);
        ranges.give(c, 30);
        assert_eq!(ranges.take(40), Some(60), "the last stretch joined the ten after it");
        ranges.give(60, 40);
        ranges.give(b, 30);
        assert_eq!(ranges.used(), 0);
        assert_eq!(ranges.take(100), Some(0), "all of it is one stretch again");
    }
}
