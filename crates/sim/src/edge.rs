//! The edge of the world as those who fly meet it: that of the land there is, which need not fill the square
//! it lies in, and is walled off as high as anyone flies (`boundary_walls`).

use shared::world::WorldFile;

/// Which of the square's tiles are land.
pub(crate) struct Edge {
    /// How far the square reaches from its middle to each side, and how long a side of a tile is, metres.
    half: f32,
    side: f32,
    /// How many tiles there are to a side, and whether each is land, row by row: empty where all of the square is.
    grid: i64,
    inside: Vec<bool>,
}

impl Edge {
    pub(crate) fn of(world: &WorldFile) -> Self {
        let half = crate::from_cm(world.half_extent);
        if world.inside.is_empty() || world.tile_size <= 0 {
            return Self { half, side: 2.0 * half, grid: 1, inside: Vec::new() };
        }
        Self { half, side: crate::from_cm(world.tile_size), grid: i64::from(world.grid()), inside: world.inside.clone() }
    }

    fn land(&self, col: i64, row: i64) -> bool {
        let within = |i: i64| (0..self.grid).contains(&i);
        within(col) && within(row) && self.inside.get((row * self.grid + col) as usize).copied().unwrap_or(self.inside.is_empty())
    }

    /// How far into the `margin` metres before the edge `[x, z]` is, and which way the edge lies: along
    /// each axis from -1 to 1, nothing where there is room all round, and as much as 1 at the edge and past it.
    pub(crate) fn near(&self, [x, z]: [f32; 2], margin: f32) -> [f32; 2] {
        let tile = |v: f32| ((v + self.half) / self.side).floor() as i64;
        let (col, row) = (tile(x), tile(z));
        // Out past the edge it is the land that is looked for.
        let out = !self.land(col, row);
        let rings = (margin / self.side).ceil() as i64;
        let mut near = [0.0f32; 2];
        let mut land: Option<(f32, [f32; 2])> = None;
        for (c, r) in (-rings..=rings).flat_map(|r| (-rings..=rings).map(move |c| (c, r))) {
            if self.land(col + c, row + r) != out {
                continue;
            }
            let to = |v: f32, i: i64| v.clamp(-self.half + i as f32 * self.side, -self.half + (i + 1) as f32 * self.side) - v;
            let (dx, dz) = (to(x, col + c), to(z, row + r));
            let off = dx.hypot(dz);
            let way = if off > 1e-3 { [dx / off, dz / off] } else { [c.signum() as f32, r.signum() as f32] };
            if out {
                if land.is_none_or(|(nearest, _)| off < nearest) {
                    land = Some((off, way.map(|v| -v)));
                }
                continue;
            }
            let depth = 1.0 - off / margin;
            for (most, along) in near.iter_mut().zip(way.map(|v| v * depth)) {
                if depth > 0.0 && along.abs() > most.abs() {
                    *most = along;
                }
            }
        }
        if !out {
            return near;
        }
        let from_middle = x.hypot(z).max(1.0);
        land.map_or([x / from_middle, z / from_middle], |(_, way)| way)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_tile_is_as_much_of_an_edge_as_the_side_of_the_square() {
        // Four tiles of 1 km, the one in the south-east not there.
        let world = WorldFile { half_extent: 100_000, tile_size: 100_000, inside: vec![true, true, true, false], ..Default::default() };
        let edge = Edge::of(&world);
        let near = |at: [f32; 2]| edge.near(at, 150.0).map(|v| (v * 100.0).round() / 100.0);
        assert_eq!(near([500.0, -500.0]), [0.0, 0.0], "room all round");
        assert_eq!(near([925.0, -500.0]), [0.5, 0.0], "half way into the margin before the square's side");
        assert_eq!(near([500.0, -75.0]), [0.0, 0.5], "and before the missing tile");
        assert_eq!(near([-15.0, 500.0]), [0.9, 0.0]);
        let [x, z] = near([-30.0, -40.0]);
        assert!((x - 0.4).abs() < 0.02 && (z - 0.53).abs() < 0.02, "its corner is off to the south-east: {x}, {z}");
        // Past the edge, all the way back towards the land.
        assert_eq!(near([500.0, 20.0]), [0.0, 1.0]);
        assert_eq!(near([1_400.0, -500.0]), [1.0, 0.0]);
        // A world without tiles is land from side to side.
        let square = Edge::of(&WorldFile { half_extent: 100_000, ..Default::default() });
        assert_eq!(square.near([-985.0, 970.0], 150.0).map(|v| (v * 100.0).round() / 100.0), [-0.9, 0.8]);
    }
}
