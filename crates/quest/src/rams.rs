//! The holes the driven vehicle's prediction breaks in buildings, drawn at once, ahead of the
//! server's word, and put back if that word never comes, as the browser's `WorldView.rammed`,
//! `carved` and `forgetRams` have it. The prediction's own physics has the holes already and closes
//! them itself (`client_core::drive::Driver`); this is what is drawn of them.

use sim::Ram;
use std::collections::{BTreeSet, HashMap};
use vkengine::world::Streamer;

/// The cells drawn gone on the prediction's word alone, that the server has not carved since.
#[derive(Debug, Default)]
pub struct Rammed {
    /// By building (its tile's column and row, and its index in the tile), its cells
    /// (`shared::carve::Shell::index`).
    unconfirmed: HashMap<(u16, u16, u32), BTreeSet<u32>>,
}

impl Rammed {
    /// The prediction broke `ram`: it is drawn at once, the pieces thrown from where the vehicle hit,
    /// and the cells that were not gone already are kept until the server says so of them. How many
    /// those are, for the dust it raises: none when the server's word came first.
    pub fn breached(&mut self, streamer: &mut Streamer, ram: &Ram) -> usize {
        let (col, row, index) = (ram.building.col, ram.building.row, ram.building.index);
        let gone = streamer.carved(col, row, index);
        let fresh: BTreeSet<u32> = ram.blasted.iter().chain(&ram.fell).copied().filter(|cell| !gone.is_some_and(|gone| gone.contains(cell))).collect();
        if fresh.is_empty() {
            return 0;
        }
        let count = fresh.len();
        self.unconfirmed.entry((col, row, index)).or_default().extend(fresh);
        streamer.carve(col, row, index, &ram.blasted, &ram.fell, Some(ram.point.map(f64::from)));
        count
    }

    /// The server carved `cells` out of building `index` of tile `(col, row)`: those the prediction
    /// drew are now its word. How many of them the prediction had drawn already.
    pub fn confirmed(&mut self, col: u16, row: u16, index: u32, cells: impl IntoIterator<Item = u32>) -> usize {
        let Some(waiting) = self.unconfirmed.get_mut(&(col, row, index)) else { return 0 };
        let shown = cells.into_iter().filter(|cell| waiting.remove(cell)).count();
        if waiting.is_empty() {
            self.unconfirmed.remove(&(col, row, index));
        }
        shown
    }

    /// The prediction gave up on the holes the server never confirmed: they stand again.
    pub fn forget(&mut self, streamer: &mut Streamer) {
        for ((col, row, index), cells) in self.unconfirmed.drain() {
            streamer.mend(col, row, index, &cells.into_iter().collect::<Vec<_>>());
        }
    }

    /// Forgets the holes drawn, for a new session whose server says again what is gone
    /// (`Streamer::forget`).
    pub fn clear(&mut self) {
        self.unconfirmed.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::world::{Manifest, ObjId};

    fn streamer() -> Streamer {
        let manifest = Manifest { half_extent: 51_200, tile_size: 25_600, ground_cell: 200, ..Manifest::default() };
        Streamer::new(&manifest, Box::new(|_| anyhow::bail!("no files in this test")))
    }

    fn ram(blasted: &[u32], fell: &[u32]) -> Ram {
        Ram { building: ObjId { col: 1, row: 1, index: 7 }, point: [10.0, 1.0, 10.0], blasted: blasted.to_vec(), fell: fell.to_vec() }
    }

    #[test]
    fn a_ram_is_drawn_at_once_and_what_the_server_never_confirms_stands_again() {
        let mut streamer = streamer();
        let mut rammed = Rammed::default();
        // The server blasted cell 3 out before; the prediction rams 3, 4 and 5 out and leaves 9 to fall.
        streamer.carve(1, 1, 7, &[3], &[], None);
        assert_eq!(rammed.breached(&mut streamer, &ram(&[3, 4, 5], &[9])), 3, "only what was standing raises dust");
        assert_eq!(streamer.carved(1, 1, 7), Some(&BTreeSet::from([3, 4, 5, 9])));
        // The server's word comes for 4 and 9, and for 11, which the prediction never broke.
        assert_eq!(rammed.confirmed(1, 1, 7, [4, 9, 11]), 2);
        streamer.carve(1, 1, 7, &[4, 11], &[9], None);
        // It never comes for 5: that cell stands again, and the rest stay gone.
        rammed.forget(&mut streamer);
        assert_eq!(streamer.carved(1, 1, 7), Some(&BTreeSet::from([3, 4, 9, 11])));
        // Forgotten, nothing is mended a second time.
        rammed.forget(&mut streamer);
        assert_eq!(streamer.carved(1, 1, 7), Some(&BTreeSet::from([3, 4, 9, 11])));
    }

    #[test]
    fn a_ram_the_server_carved_first_is_not_drawn_again_nor_mended() {
        let mut streamer = streamer();
        let mut rammed = Rammed::default();
        streamer.carve(1, 1, 7, &[4], &[9], None);
        assert_eq!(rammed.breached(&mut streamer, &ram(&[4], &[9])), 0);
        rammed.forget(&mut streamer);
        assert_eq!(streamer.carved(1, 1, 7), Some(&BTreeSet::from([4, 9])));
    }

    #[test]
    fn a_new_session_forgets_the_rams_drawn_without_mending_them() {
        let mut streamer = streamer();
        let mut rammed = Rammed::default();
        rammed.breached(&mut streamer, &ram(&[4], &[]));
        streamer.forget();
        rammed.clear();
        rammed.forget(&mut streamer);
        assert_eq!(rammed.confirmed(1, 1, 7, [4]), 0);
        assert_eq!(streamer.carved(1, 1, 7), None);
    }
}
