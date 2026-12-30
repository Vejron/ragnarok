//! The proving ground: a small made-up world to try vehicles and new things on, with no downloads and the
//! same ground every time it is made (`--proving`, `scripts/proving-ground.sh`; WORLD.md#the-proving-ground).
//!
//! Two roads cross in the middle. North-east of the crossing two lanes of obstacles run north, with a wood
//! beyond them; north-west are three hills, each as steep as its name says; south-east is a village street,
//! and south-west a fenced field that is flat and empty, to put things on.

use crate::assemble::{Built, assemble, lay_lines};
use crate::finish::Finish;
use crate::lanes::Lanes;
use crate::railway::Railway;
use crate::roof::{Roof, Shape, Top};
use crate::water::Placed;
use shared::terrain::Ground;
use shared::world::*;
use std::f64::consts::{PI, TAU};

/// Half the world's side, metres: three tiles of 256 m across.
pub const HALF: f64 = 384.0;
/// How far apart its ground is sampled, metres: fine enough for a step to have an edge.
pub const CELL: f64 = 0.5;
/// The free field, `[x, z]` of its north-west and south-east corners, metres.
pub const FIELD: [[f64; 2]; 2] = [[-260.0, 60.0], [-60.0, 260.0]];
/// The middles of the two obstacle lanes, x, and half their width, metres.
const LANES: [f64; 2] = [40.0, 80.0];
const LANE_HALF: f64 = 9.0;
/// How far out from a lane's middle a tank's tracks run, metres.
const TRACK: f64 = 1.4;
/// The hills: the middle of each, how high it is and how wide (a bell's sigma), metres. Their steepest
/// sides are 10, 20 and 30 degrees.
const HILLS: [([f64; 2], f64, f64); 3] = [([-190.0, -130.0], 12.0, 41.3), ([-120.0, -280.0], 18.0, 30.0), ([-285.0, -285.0], 25.0, 26.3)];
/// The wood's corners, metres.
const WOOD: [[f64; 2]; 2] = [[130.0, -370.0], [370.0, -40.0]];
/// The village street's middle, z, and where along it its houses stand, x, metres.
const STREET: f64 = 130.0;
const HOUSES: [f64; 4] = [80.0, 125.0, 170.0, 215.0];

/// 0 to 1 as `x` goes from `a` to `b`, eased at both ends.
fn ease(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// 1 inside `a..b`, falling to 0 over `soft` metres outside it.
fn within(a: f64, b: f64, soft: f64, x: f64) -> f64 {
    ease(a - soft, a, x) * (1.0 - ease(b, b + soft, x))
}

/// The first lane, for how a tank rides: `ahead` metres north of the crossing and `across` metres right of
/// the lane's middle.
fn rough(ahead: f64, across: f64) -> f64 {
    match ahead {
        // Ripples, a quarter of a metre high and four long.
        50.0..90.0 => 0.125 * (1.0 - (TAU * (ahead - 50.0) / 4.0).cos()),
        // Bumps under the left track and the right by turns, a third of a metre high.
        105.0..165.0 => {
            let (bump, along) = (((ahead - 105.0) / 7.5).floor(), (ahead - 105.0) % 7.5);
            let side = if bump % 2.0 == 0.0 { -TRACK } else { TRACK };
            if along < 2.5 { 0.35 * (PI * along / 2.5).sin() * within(side - 0.6, side + 0.6, 0.5, across) } else { 0.0 }
        }
        // Long humps, a metre high.
        180.0..240.0 => 0.5 * (1.0 - (TAU * (ahead - 180.0) / 15.0).cos()),
        // A ditch a metre deep and two and a half wide.
        260.0..262.5 => -(PI * (ahead - 260.0) / 2.5).sin(),
        _ => 0.0,
    }
}

/// The second lane, for what a tank climbs: three steps up, each with a ramp back down behind it, and a
/// stretch that leans 15 degrees to the left.
fn steps(ahead: f64, across: f64) -> f64 {
    for (at, height) in [(60.0, 0.3), (105.0, 0.5), (150.0, 0.8)] {
        if (at..at + 25.0).contains(&ahead) {
            return height * (1.0 - ((ahead - at - 12.0) / 13.0).max(0.0));
        }
    }
    (across + LANE_HALF) * 15f64.to_radians().tan() * within(215.0, 270.0, 15.0, ahead)
}

/// The ground's height at `[x, z]`, metres above the flat the roads, the village and the field lie on.
pub fn height(x: f64, z: f64) -> f64 {
    let ahead = -z;
    for (lane, obstacles) in [(LANES[0], rough as fn(f64, f64) -> f64), (LANES[1], steps)] {
        let across = x - lane;
        if across.abs() < LANE_HALF {
            return obstacles(ahead, across);
        }
    }
    // The hills die out before the roads and the world's edge.
    let clear = within(-372.0, -30.0, 10.0, x) * within(-372.0, -30.0, 10.0, z);
    if clear == 0.0 {
        return 0.0;
    }
    clear * HILLS.iter().map(|([hx, hz], high, wide)| high * (-((x - hx).powi(2) + (z - hz).powi(2)) / (2.0 * wide * wide)).exp()).sum::<f64>()
}

/// The proving ground on `ground`, which was sampled from `height`, in tiles of `tile_size` metres.
pub fn build(tile_size: f64, ground: Ground) -> Built {
    let rect = |x0: f64, z0: f64, x1: f64, z1: f64| vec![[x0, z0], [x1, z0], [x1, z1], [x0, z1]];
    let roads = vec![
        (vec![[-HALF, 0.0], [HALF, 0.0]], 8.0, ROAD_MINOR),
        (vec![[0.0, -HALF], [0.0, HALF]], 8.0, ROAD_MINOR),
        (vec![[0.0, STREET], [260.0, STREET]], 6.0, ROAD_MINOR),
    ];
    let mut covers = vec![
        (COVER_WOOD, vec![rect(WOOD[0][0], WOOD[0][1], WOOD[1][0], WOOD[1][1])]),
        (COVER_GARDEN, vec![rect(55.0, STREET - 40.0, 240.0, STREET + 40.0)]),
    ];
    // The lanes are gravel-coloured, so an obstacle shows against the grass.
    covers.extend(LANES.map(|x| (COVER_SAND, vec![rect(x - LANE_HALF, -290.0, x + LANE_HALF, -30.0)])));

    let mut buildings = Vec::new();
    let mut trees = Vec::new();
    // The free field is fenced but for its side along the road, and each garden along the street.
    let [[west, north], [east, south]] = FIELD;
    let mut lines = vec![(LINE_FENCE, vec![[east, north], [west, north], [west, south], [east, south]])];
    for (n, x) in HOUSES.into_iter().enumerate() {
        for side in [-1.0, 1.0] {
            let z = STREET + side * 20.0;
            let ring = rect(x - 5.5, z - 4.0, x + 5.5, z + 4.0);
            let eaves = 3.2 + 1.2 * (n % 2) as f64;
            let floor = f64::from(ground.height_at(x as f32, z as f32));
            let roof = Top::Fitted(Roof::Leaf(Shape::Gable { y: floor + eaves + 4.0 * 0.7, at: [x, z], ridge: [1.0, 0.0], pitch: 0.7 }));
            buildings.push((ring, eaves, None, Some(roof), Finish::default(), None, BUILDING_VILLA, None, Vec::new()));
            let (front, back) = (STREET + side * 8.0, STREET + side * 38.0);
            let kind = if n == 1 { LINE_WALL } else { LINE_FENCE };
            lines.push((kind, vec![[x - 5.0, front], [x - 19.0, front], [x - 19.0, back], [x + 19.0, back], [x + 19.0, front], [x + 1.0, front]]));
            let (high, crown) = crate::trees::size(TREE_BIRCH, (n * 2) as u64 + u64::from(side > 0.0), None);
            trees.push(([x + 13.0, STREET + side * 30.0], TREE_BIRCH, high, crown, true));
        }
    }
    // The wood: a tree about every seven metres, none in a row.
    let mut id = 0u64;
    let [[west, north], [east, south]] = WOOD;
    for i in 0..((east - west) / 7.0) as i32 {
        for j in 0..((south - north) / 7.0) as i32 {
            id += 1;
            let mix = id.wrapping_mul(0x9e37_79b9_7f4a_7c15);
            let unit = |shift: u32| ((mix >> shift) & 0xff) as f64 / 255.0;
            let at = [west + 3.5 + f64::from(i) * 7.0 + 4.0 * (unit(56) - 0.5), north + 3.5 + f64::from(j) * 7.0 + 4.0 * (unit(48) - 0.5)];
            let kind = [TREE_SPRUCE, TREE_PINE, TREE_SPRUCE, TREE_BIRCH][(mix >> 40) as usize % 4];
            let (high, crown) = crate::trees::size(kind, id, None);
            trees.push((at, kind, high, crown, true));
        }
    }
    let paints = vec![Lanes::default(); roads.len()];
    let kept = ground.clone();
    let mut built = assemble(Frame::default(), HALF, tile_size, None, buildings, roads, &paints, 0, Vec::new(), Vec::new(), Vec::new(), Railway::default(), Vec::new(), covers, trees, &[], ground, Placed::default());
    lay_lines(&mut built, &lines, &[], HALF, tile_size, &kept);
    built
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_free_field_is_flat_and_nothing_stands_on_it() {
        let (ground, _) = crate::ground::build(HALF, 256.0, 2.0, |x, z| Some(height(x, z)), |_, _, h| h).unwrap();
        let built = build(256.0, ground.clone());
        let [[west, north], [east, south]] = FIELD;
        // Its fence stands on its edge.
        let inside = |[x, z]: [i32; 2]| (west + 1.0..east - 1.0).contains(&(f64::from(x) / 100.0)) && (north + 1.0..south - 1.0).contains(&(f64::from(z) / 100.0));
        let level = ground.height_at(0.0, 0.0);
        for i in 0..=100 {
            for j in 0..=100 {
                let at = ground.height_at((west + f64::from(i) * 2.0) as f32, (north + f64::from(j) * 2.0) as f32);
                assert!((at - level).abs() < 0.011, "{at} at {i}, {j}");
            }
        }
        let tiles = || built.tiles.values();
        assert_eq!(tiles().map(|tile| tile.buildings.len()).sum::<usize>(), 2 * HOUSES.len());
        assert!(!tiles().flat_map(|tile| &tile.buildings).flat_map(|building| &building.footprint).any(|&at| inside(at)), "a building");
        assert!(tiles().map(|tile| tile.trees.len()).sum::<usize>() > 1000, "the wood");
        assert!(!tiles().flat_map(|tile| &tile.trees).any(|tree| inside([tree.x, tree.z])), "a tree or a stone");
        assert!(!tiles().flat_map(|tile| &tile.roads).flat_map(|road| &road.points).any(|&at| inside(at)), "a road");
    }
}
