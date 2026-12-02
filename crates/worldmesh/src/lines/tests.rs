use super::*;
use shared::world::{LINE_FENCE, LINE_WALL, LINE_WALL_HIGH};

fn line(kind: u8, points: &[[f64; 2]], base: &[f64], end: bool) -> Line {
    Line { kind, points: points.to_vec(), base: base.to_vec(), end }
}

fn drawn(lines: &[Line], ground: Option<&Ground>, gone: &[u32]) -> LineMeshes {
    line_meshes(lines, ground, &gone.iter().copied().collect()).unwrap()
}

fn vertices(mesh: &Option<LineMesh>) -> usize {
    mesh.as_ref().map_or(0, |m| m.positions.len() / 3)
}

fn axis(mesh: &LineMesh, k: usize) -> impl Iterator<Item = f32> + '_ {
    mesh.positions.iter().skip(k).step_by(3).copied()
}

#[test]
fn a_pole_stands_at_the_last_point_only_where_the_line_ends_there() {
    let power = |end| line(LINE_POWER, &[[0.0, 0.0], [50.0, 0.0], [100.0, 10.0]], &[1.0, 2.0, 3.0], end);
    let open = drawn(&[power(false)], None, &[]);
    let closed = drawn(&[power(true)], None, &[]);
    assert_eq!(vertices(&closed.solid) * 2, vertices(&open.solid) * 3);
    // Three wires over two spans, two vertices across at each of eleven points.
    assert_eq!(vertices(&open.wire), 3 * 2 * 11 * 2);
    // Hung from the crossarm, nine metres up and more.
    assert!(axis(open.wire.as_ref().unwrap(), 1).all(|y| y > 9.0));
}

#[test]
fn a_guard_rail_stands_on_a_deck_over_a_cutting_and_on_the_ground_elsewhere() {
    // Flat ground at 2 m, with the rail's foot at 6 m in its middle: a deck over a cutting.
    let heights = vec![2.0; 21 * 21];
    let ground = Ground { x0: -10.0, z0: -10.0, cell: 1.0, side: 21, heights: &heights };
    let lowest = |base: &[f64]| {
        let rail = line(LINE_GUARDRAIL, &[[-4.0, 0.0], [-2.0, 0.0], [0.0, 0.0], [2.0, 0.0], [4.0, 0.0]], base, true);
        let solid = drawn(&[rail], Some(&ground), &[]).solid.unwrap();
        solid.positions.chunks_exact(3).filter(|p| p[0].abs() < 0.5).map(|p| p[1]).fold(f32::INFINITY, f32::min)
    };
    assert!(lowest(&[2.0, 4.0, 6.0, 4.0, 2.0]) > 5.0);
    // A foot within a few centimetres of the ground (rounding, a dent) is on the ground.
    assert!(lowest(&[2.0, 2.0, 2.2, 2.0, 2.0]) < 2.1);
}

#[test]
fn a_fence_is_strung_with_wire_and_a_game_fence_with_netting() {
    let fence = drawn(&[line(LINE_FENCE, &[[0.0, 0.0], [9.0, 0.0]], &[0.0, 0.0], true)], None, &[]);
    assert!(fence.solid.is_some() && fence.wire.is_some() && fence.net.is_none());
    let game = drawn(&[line(LINE_FENCE_HIGH, &[[0.0, 0.0], [8.0, 0.0]], &[0.0, 0.0], true)], None, &[]);
    assert!(game.solid.is_some() && game.wire.is_some() && game.net.is_some());
    // The netting's uv runs along it in metres.
    assert_eq!(game.net.unwrap().uvs.unwrap()[4], 8.0);
    assert!(line_meshes(&[], None, &HashSet::new()).is_none());
}

#[test]
fn a_post_stands_at_each_point_of_a_fence_and_a_broken_piece_is_left_out() {
    let fence = line(LINE_FENCE, &[[0.0, 0.0], [3.0, 0.0], [6.0, 0.0], [9.0, 0.0]], &[0.0; 4], true);
    let whole = drawn(std::slice::from_ref(&fence), None, &[]);
    // Three strands a piece, two vertices across at each end.
    assert_eq!(vertices(&whole.wire), 3 * 3 * 4);
    let per_post = vertices(&whole.solid) / 4;
    // The middle piece gone: its wire goes, and every post still has a piece beside it.
    let mid = drawn(std::slice::from_ref(&fence), None, &[line_piece_index(0, 1)]);
    assert!(mid.net.is_none());
    assert_eq!(vertices(&mid.wire), 3 * 2 * 4);
    assert_eq!(vertices(&mid.solid), per_post * 4);
    // The first two gone: the first post has nothing to hold up.
    let end = drawn(std::slice::from_ref(&fence), None, &[line_piece_index(0, 0), line_piece_index(0, 1)]);
    assert_eq!(vertices(&end.solid), per_post * 2);
    // The piece is named by the line's place among the tile's lines.
    let second = drawn(&[fence.clone(), fence], None, &[line_piece_index(1, 0), line_piece_index(1, 1), line_piece_index(1, 2)]);
    assert_eq!(vertices(&second.solid), per_post * 4);
}

#[test]
fn a_wall_is_blocks_as_tall_as_its_kind_up_the_slope_and_a_broken_one_is_left_out() {
    let wall = |kind| line(kind, &[[0.0, 0.0], [3.0, 0.0], [6.0, 0.0]], &[0.0, 0.0, 2.0], true);
    for kind in [LINE_WALL, LINE_WALL_HIGH] {
        let meshes = drawn(&[wall(kind)], None, &[]);
        // One solid mesh, no wire or netting. Its top is the kind's height over the higher end, about.
        assert!(meshes.wire.is_none() && meshes.net.is_none());
        let solid = meshes.solid.unwrap();
        let height = decimal(line_kind_def(kind).unwrap().height);
        let top = f64::from(axis(&solid, 1).fold(f32::NEG_INFINITY, f32::max));
        assert!(top > 2.0 + height * 0.8 && top < 2.0 + height + 0.3, "{top}");
        assert!(axis(&solid, 1).any(|y| y < 0.0));
    }
    let whole = drawn(&[wall(LINE_WALL)], None, &[]);
    let half = drawn(&[wall(LINE_WALL)], None, &[line_piece_index(0, 1)]);
    assert_eq!(vertices(&half.solid) * 2, vertices(&whole.solid));
    assert!(axis(half.solid.as_ref().unwrap(), 0).all(|x| x < 3.2));
    assert_eq!(drawn(&[wall(LINE_WALL)], None, &[line_piece_index(0, 0), line_piece_index(0, 1)]), LineMeshes::default());
}

#[test]
fn a_kinds_sizes_are_read_as_the_decimals_the_client_reads() {
    assert_eq!(decimal(0.06), 0.06);
    assert_eq!(decimal(2.05), 2.05);
}
