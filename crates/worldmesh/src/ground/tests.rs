use super::forest::{FLOOR_HEATH, FLOOR_LEAF, FLOOR_MIXED, FLOOR_MOSS, forest_of};
use shared::world::{TREE_BIRCH, TREE_BUSH, TREE_PINE, TREE_ROCK_BOULDER, TREE_SPRUCE};

/// A tree of `kind` every 4 m over the square, with a 2 m crown, as a tile's woods hold it.
fn stand(kind: u8, x0: f32, z0: f32, x1: f32, z1: f32) -> Vec<f32> {
    let mut out = Vec::new();
    let mut z = z0 + 2.0;
    while z < z1 {
        let mut x = x0 + 2.0;
        while x < x1 {
            out.extend([x, z, 2.0, f32::from(kind)]);
            x += 4.0;
        }
        z += 4.0;
    }
    out
}

/// Pine over the west half of a 128 m tile, spruce over the north-east quarter, birch over the south-east.
fn three_stands() -> super::forest::Forest {
    let woods = [stand(TREE_PINE, 0.0, 0.0, 64.0, 128.0), stand(TREE_SPRUCE, 64.0, 0.0, 128.0, 64.0), stand(TREE_BIRCH, 64.0, 64.0, 128.0, 128.0)].concat();
    forest_of(&woods, 0.0, 0.0, 128.0)
}

#[test]
fn the_floor_is_heath_under_pine_moss_under_spruce_and_a_birch_wood_under_birch() {
    let forest = three_stands();
    for pick in [0.0, 0.5, 0.99] {
        assert_eq!(forest.floor_at(24.0, 60.0, pick), FLOOR_HEATH);
        assert_eq!(forest.floor_at(100.0, 24.0, pick), FLOOR_MOSS);
        assert_eq!(forest.floor_at(100.0, 100.0, pick), FLOOR_LEAF);
    }
}

#[test]
fn where_two_stands_meet_the_floor_is_a_patchwork_of_both() {
    let forest = three_stands();
    let [pine, spruce, _] = forest.stand_at(64.0, 30.0);
    assert!(pine > 0.3 && spruce > 0.3, "{pine} {spruce}");
    assert_eq!(forest.floor_at(64.0, 30.0, 0.1), FLOOR_HEATH);
    assert_eq!(forest.floor_at(64.0, 30.0, 0.9), FLOOR_MOSS);
}

#[test]
fn no_stand_is_followed_where_no_trees_are_and_neither_rocks_nor_bushes_count() {
    let lone = [10.0, 10.0, 1.5, f32::from(TREE_ROCK_BOULDER), 12.0, 10.0, 1.0, f32::from(TREE_BUSH)];
    assert_eq!(forest_of(&lone, 0.0, 0.0, 128.0).floor_at(10.0, 10.0, 0.0), FLOOR_MIXED);
    // One young pine alone says little: most of the ground about it is still any wood's.
    let sapling = [10.0, 10.0, 1.0, f32::from(TREE_PINE)];
    assert_eq!(forest_of(&sapling, 0.0, 0.0, 128.0).floor_at(10.0, 10.0, 0.5), FLOOR_MIXED);
}

mod fray {
    use super::super::{Cover, cover_ids, cover_mask, fray_moves, fray_reach};
    use shared::world::{COVER_GARDEN, COVER_PARK, COVER_ROCK, COVER_WOOD};

    fn square(x0: f64, z0: f64, x1: f64, z1: f64) -> Vec<[f64; 2]> {
        vec![[x0, z0], [x1, z0], [x1, z1], [x0, z1]]
    }

    /// A 64 m tile, split down x = 32 between a wood and `kind`.
    fn split(kind: u8) -> Vec<Cover> {
        vec![Cover { kind: COVER_WOOD, rings: vec![square(0.0, 0.0, 32.0, 64.0)] }, Cover { kind, rings: vec![square(32.0, 0.0, 64.0, 64.0)] }]
    }

    /// At four texels a metre.
    const N: usize = 256;
    const TEXEL: f64 = 64.0 / N as f64;

    #[test]
    fn a_wood_and_the_heath_beside_it_fray_into_each_other_near_their_edge() {
        let moves = fray_moves(&split(COVER_PARK), 0.0, 0.0, 64.0, N);
        assert!(moves.len() > 200);
        let (mut into, mut out) = (0, 0);
        for m in moves.chunks_exact(2) {
            let x = ((m[0] as usize % N) as f64 + 0.5) * TEXEL;
            assert!((x - 32.0).abs() <= fray_reach() + TEXEL);
            if x < 32.0 { into += 1 } else { out += 1 }
        }
        // Both ways: the heath takes bites of the wood, and the wood of the heath.
        assert!(into > 50 && out > 50, "{into} {out}");
    }

    #[test]
    fn a_wood_and_a_garden_keep_their_straight_line() {
        assert!(fray_moves(&split(COVER_GARDEN), 0.0, 0.0, 64.0, N).is_empty());
    }

    #[test]
    fn nothing_moves_at_the_edge_of_a_tile_where_its_neighbour_cannot_match_it() {
        for m in fray_moves(&split(COVER_PARK), 0.0, 0.0, 64.0, N).chunks_exact(2) {
            let row = m[0] as usize / N;
            assert!(row > 0 && row < N - 1);
        }
    }

    #[test]
    fn bare_rock_is_masked_where_its_painted_edge_frays_to_not_where_it_was_drawn() {
        let tile = split(COVER_ROCK);
        let ids = cover_ids(&tile, 0.0, 0.0, 64.0, N);
        let mask = cover_mask(&tile, 0.0, 0.0, 64.0, N, |kind| if kind == COVER_ROCK { 1.0 } else { 0.0 }).unwrap();
        let moves = fray_moves(&tile, 0.0, 0.0, 64.0, N);
        // Every texel of wood that took the rock's cover is rock to the shader.
        let mut taken = 0;
        for m in moves.chunks_exact(2) {
            let (to, from) = (m[0] as usize, m[1] as usize);
            if ids[to] != COVER_WOOD || ids[from] != COVER_ROCK {
                continue;
            }
            taken += 1;
            assert!(mask[to] > 0);
        }
        assert!(taken > 50);
        // And the rock reaches no further into the wood than the fraying and the blur take it.
        let row = 128;
        for column in 0..((32.0 - fray_reach()) / TEXEL).floor() as usize - 2 {
            assert_eq!(mask[row * N + column], 0);
        }
    }

    #[test]
    fn bare_rock_is_masked_where_it_lies_and_not_under_a_cover_painted_over_it() {
        let rock = |kind| if kind == COVER_ROCK { 1.0 } else { 0.0 };
        let tile = vec![Cover { kind: COVER_ROCK, rings: vec![square(0.0, 0.0, 64.0, 64.0)] }, Cover { kind: COVER_WOOD, rings: vec![square(32.0, 0.0, 64.0, 64.0)] }];
        let mask = cover_mask(&tile, 0.0, 0.0, 128.0, 64, rock).unwrap();
        let at = |x: usize, z: usize| mask[(z / 2) * 64 + x / 2];
        assert_eq!(at(10, 30), 255);
        assert_eq!(at(50, 30), 0);
        assert_eq!(at(100, 100), 0);
        assert!(cover_mask(&[Cover { kind: COVER_WOOD, rings: vec![square(0.0, 0.0, 64.0, 64.0)] }], 0.0, 0.0, 128.0, 64, rock).is_none());
    }
}
