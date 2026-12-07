//! Broken pieces of wall and the heaps they leave: the browser's `shards.ts`. A shard is a low,
//! flat-faced lump rather than a cube, an icosahedron with its corners pulled in and out and squashed
//! into a slab (a wall breaks into plates, not balls), in one colour a little varied by face so the
//! facets read under the light. A heap is a squashed shard half sunk into the ground for each square
//! that fallen cells stood over, sized by how many, with a few plates on it.

/// The golden ratio, which an icosahedron's corners are made of.
const T: f64 = 1.618_033_988_749_895;
const ICO: [[f64; 3]; 12] = [
    [-1.0, T, 0.0],
    [1.0, T, 0.0],
    [-1.0, -T, 0.0],
    [1.0, -T, 0.0],
    [0.0, -1.0, T],
    [0.0, 1.0, T],
    [0.0, -1.0, -T],
    [0.0, 1.0, -T],
    [T, 0.0, -1.0],
    [T, 0.0, 1.0],
    [-T, 0.0, -1.0],
    [-T, 0.0, 1.0],
];
const FACES: [[usize; 3]; 20] = [
    [0, 11, 5],
    [0, 5, 1],
    [0, 1, 7],
    [0, 7, 10],
    [0, 10, 11],
    [1, 5, 9],
    [5, 11, 4],
    [11, 10, 2],
    [10, 7, 6],
    [7, 1, 8],
    [3, 9, 4],
    [3, 4, 2],
    [3, 2, 6],
    [3, 6, 8],
    [3, 8, 9],
    [4, 9, 5],
    [2, 4, 11],
    [6, 2, 10],
    [8, 6, 7],
    [9, 8, 1],
];

/// Ground squares rubble is heaped on, metres a side.
const HEAP_CELL: f64 = 1.5;
/// Rubble a fallen cell leaves on the ground, cubic metres: a wall is far thinner than its cell.
const HEAP_PER_CELL: f64 = 0.12;

/// Numbers from 0 to 1, the same every run for the same seed (the browser's `random`, mulberry32).
pub struct Random(u32);

impl Random {
    pub fn new(seed: u32) -> Self {
        Self(seed)
    }

    pub fn roll(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6d2b_79f5);
        let mut t = (self.0 ^ (self.0 >> 15)).wrapping_mul(self.0 | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        f64::from(t ^ (t >> 14)) / 4_294_967_296.0
    }
}

/// Triangles one after another: three corners each, metres, and a linear colour a corner.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Soup {
    pub positions: Vec<f32>,
    pub colours: Vec<f32>,
}

/// A shard about a metre across (half-extents near `[0.5, 0.5 × flat, 0.5]`), about its middle, in
/// linear `rgb`: the same for the same `seed`.
pub fn shard(seed: u32, rgb: [f32; 3], flat: f64) -> Soup {
    let mut next = Random::new(seed);
    let corners: Vec<[f64; 3]> = ICO
        .iter()
        .map(|&[x, y, z]| {
            let r = (0.32 + next.roll() * 0.25) / (x * x + y * y + z * z).sqrt();
            [x * r, y * r * flat * 2.0, z * r * (0.7 + next.roll() * 0.5)]
        })
        .collect();
    let mut soup = Soup { positions: Vec::with_capacity(FACES.len() * 9), colours: Vec::with_capacity(FACES.len() * 9) };
    for [a, b, c] in FACES {
        let tone = 0.82 + next.roll() as f32 * 0.22;
        for v in [a, c, b] {
            soup.positions.extend(corners[v].map(|k| k as f32));
            soup.colours.extend(rgb.map(|k| k * tone));
        }
    }
    soup
}

/// The rubble left by fallen cells, their middles at `centres` (metres; `roofs` those that were
/// roof), heaped on the ground (`ground_at`, metres, under a mound's middle): a low mound for each
/// `HEAP_CELL` square they stood over, sized by how many stood there, with a few broken plates on it.
/// In the world's metres, and the same for the same cells.
pub fn heap(centres: &[[f64; 3]], roofs: &[bool], ground_at: impl Fn(f64, f64) -> f64, wall: [f32; 3], roof: [f32; 3]) -> Soup {
    // Each square's cells: their summed x and z, how many, and how many were roof.
    let mut bins: std::collections::BTreeMap<(i64, i64), (f64, f64, u32, u32)> = std::collections::BTreeMap::new();
    for (centre, &is_roof) in centres.iter().zip(roofs) {
        let bin = bins.entry(((centre[0] / HEAP_CELL).floor() as i64, (centre[2] / HEAP_CELL).floor() as i64)).or_default();
        bin.0 += centre[0];
        bin.1 += centre[2];
        bin.2 += 1;
        bin.3 += u32::from(is_roof);
    }
    let dark = |c: [f32; 3], f: f32| c.map(|k| k * f);
    let mut out = Soup::default();
    let mut put = |soup: Soup, at: [f64; 3], scale: [f64; 3], yaw: f64| {
        let (sin, cos) = yaw.sin_cos();
        for p in soup.positions.chunks_exact(3) {
            let [x, y, z] = [f64::from(p[0]) * scale[0], f64::from(p[1]) * scale[1], f64::from(p[2]) * scale[2]];
            out.positions.extend([at[0] + x * cos - z * sin, at[1] + y, at[2] + x * sin + z * cos].map(|k| k as f32));
        }
        out.colours.extend(soup.colours);
    };
    for (&(bx, bz), &(sx, sz, n, roofs)) in &bins {
        let (x, z) = (sx / f64::from(n), sz / f64::from(n));
        let mut next = Random::new((bx.wrapping_mul(7919) ^ bz.wrapping_mul(104_729)) as u32);
        let volume = f64::from(n) * HEAP_PER_CELL;
        let radius = (0.5 + volume.sqrt() * 0.9).min(2.4);
        let height = (volume / (radius * radius * 1.1)).clamp(0.12, 1.4);
        // On a slope the mound sits at the lowest ground round it, so no edge of it hangs in the air.
        let floor = (0..4).map(|k| f64::from(k) * std::f64::consts::FRAC_PI_2).map(|angle| ground_at(x + angle.cos() * radius * 0.8, z + angle.sin() * radius * 0.8)).fold(ground_at(x, z), f64::min);
        // The mound: a squashed lump, half sunk into the ground.
        let seed = (next.roll() * 1e9) as u32;
        put(shard(seed, dark(wall, 0.72), 0.5), [x, floor, z], [radius * 2.0, height * 2.0, radius * 2.0], next.roll() * std::f64::consts::TAU);
        // Plates on and round it, a few of them roof.
        for _ in 0..(1 + n / 3).min(6) {
            let is_roof = next.roll() * f64::from(n) < f64::from(roofs);
            let size = 0.25 + next.roll() * 0.45;
            let angle = next.roll() * std::f64::consts::TAU;
            let out = next.roll() * radius * 0.8;
            let (px, pz) = (x + angle.cos() * out, z + angle.sin() * out);
            let seed = (next.roll() * 1e9) as u32;
            let y = ground_at(px, pz).max(floor) + height * (1.0 - out / radius) * 0.8;
            put(shard(seed, dark(if is_roof { roof } else { wall }, 0.9), if is_roof { 0.18 } else { 0.32 }), [px, y, pz], [size; 3], next.roll() * std::f64::consts::TAU);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shard_is_a_flat_lump_about_a_metre_across_and_the_same_for_the_same_seed() {
        let soup = shard(7, [0.5, 0.4, 0.3], 0.32);
        assert_eq!(soup.positions.len(), 20 * 9);
        let reach = |soup: &Soup, axis: usize| soup.positions.iter().skip(axis).step_by(3).fold(0.0f32, |most, v| most.max(v.abs()));
        assert!(reach(&soup, 0) > 0.3 && reach(&soup, 0) < 0.6, "{}", reach(&soup, 0));
        // At a flatness of a half it is as tall as wide; a roof's plate is far flatter.
        let (round, plate) = (shard(7, [0.5; 3], 0.5), shard(7, [0.5; 3], 0.18));
        assert!(reach(&plate, 1) < reach(&round, 1) * 0.4, "{} against {}", reach(&plate, 1), reach(&round, 1));
        assert_eq!(shard(7, [0.5, 0.4, 0.3], 0.32), soup);
        assert_ne!(shard(8, [0.5, 0.4, 0.3], 0.32), soup);
    }

    #[test]
    fn cells_that_fell_heap_on_the_ground_where_they_stood_bigger_where_more_fell() {
        let ground = |x: f64, _z: f64| 10.0 + x * 0.1;
        let one = heap(&[[2.0, 15.0, 2.0]], &[false], ground, [0.5; 3], [0.3; 3]);
        let many: Vec<[f64; 3]> = (0..20).map(|i| [2.0 + f64::from(i % 2) * 0.5, 15.0 + f64::from(i), 2.0]).collect();
        let heaped = heap(&many, &[false; 20], ground, [0.5; 3], [0.3; 3]);
        let span = |soup: &Soup| {
            let ys: Vec<f32> = soup.positions.iter().skip(1).step_by(3).copied().collect();
            (ys.iter().copied().fold(f32::MAX, f32::min), ys.iter().copied().fold(f32::MIN, f32::max))
        };
        let (low, high) = span(&one);
        assert!(low < 10.2 && high < 11.0, "a little heap on the ground at about 10.2 m: {low} to {high}");
        let (_, top) = span(&heaped);
        assert!(top > high, "more cells make a taller heap: {top} against {high}");
        assert!(heaped.positions.len() > one.positions.len(), "and more plates on it");
        assert_eq!(heap(&many, &[false; 20], ground, [0.5; 3], [0.3; 3]), heaped, "the same every time");
    }
}
