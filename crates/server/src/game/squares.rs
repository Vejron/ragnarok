//! Which buildings are near a place. A world has thousands of them, and every round that flies looks for panes on
//! its way (`combat::break_glass`), and the bots for ground clear of walls (`spawn::usable`), many spots at a time.

use shared::world::WorldFile;
use std::collections::HashMap;

/// The side of the squares the buildings are sorted into, metres.
const SQUARE: f32 = 32.0;

/// Some of the world's buildings, by the squares of the ground they are over.
#[derive(Default)]
pub struct Squares {
    squares: HashMap<(i32, i32), Vec<u32>>,
}

fn square(v: f32) -> i32 {
    (v / SQUARE).floor() as i32
}

impl Squares {
    /// Every building.
    pub fn of(map: &WorldFile) -> Self {
        Self::sorted(map, |_| true)
    }

    /// Those with windows.
    pub fn glazed(map: &WorldFile) -> Self {
        Self::sorted(map, |index| map.looks.get(index).is_some_and(|look| !look.windows.is_empty()))
    }

    fn sorted(map: &WorldFile, takes: impl Fn(usize) -> bool) -> Self {
        let mut squares: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
        for (index, building) in map.buildings.iter().enumerate().filter(|&(index, _)| takes(index)) {
            let [x0, z0, x1, z1] = building.bounds().map(|v| square(v as f32 / 100.0));
            for at in (x0..=x1).flat_map(|x| (z0..=z1).map(move |z| (x, z))) {
                squares.entry(at).or_default().push(index as u32);
            }
        }
        Self { squares }
    }

    /// The buildings (their numbers in the world) that may be over the ground from `lo` to `hi`, `[x, z]` metres, in no
    /// order, and one over several squares more than once.
    pub fn over(&self, lo: [f32; 2], hi: [f32; 2]) -> impl Iterator<Item = usize> + '_ {
        let (x, z) = (square(lo[0])..=square(hi[0]), square(lo[1])..=square(hi[1]));
        x.flat_map(move |x| z.clone().map(move |z| (x, z))).filter_map(|at| self.squares.get(&at)).flatten().map(|&index| index as usize)
    }

    /// The same, in order and each once.
    pub fn near(&self, lo: [f32; 2], hi: [f32; 2]) -> Vec<usize> {
        let mut near: Vec<usize> = self.over(lo, hi).collect();
        near.sort_unstable();
        near.dedup();
        near
    }
}
