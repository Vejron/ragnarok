use super::*;

/// A `side` × `side` ground `cell` metres apart at `height`, its corner at the origin.
fn flat(side: usize, height: f32) -> Vec<f32> {
    vec![height; side * side]
}

fn ground(heights: &[f32], side: usize, cell: f64) -> Ground<'_> {
    Ground { x0: 0.0, z0: 0.0, cell, side, heights }
}

fn still(water: &[f32]) -> Surface<'_> {
    Surface { water, reach: &[], flow: &[], foam: &[], stir: &[], lane: &[] }
}

/// A 5 × 5 ground at 0 m with a pond 1 m deep on its middle nine samples.
fn pond() -> (Vec<f32>, Vec<f32>) {
    let side = 5;
    let mut water = vec![f32::NEG_INFINITY; side * side];
    for row in 1..4 {
        for column in 1..4 {
            water[row * side + column] = 1.0;
        }
    }
    (flat(side, 0.0), water)
}

#[test]
fn a_pond_is_triangulated_only_where_it_touches_water_with_its_dry_corners_raised_to_its_level() {
    let (heights, water) = pond();
    let mesh = surface_mesh(&still(&water), &ground(&heights, 5, 1.0)).unwrap();
    // Every cell touches one of the middle nine samples: all 16 cells, two triangles each.
    assert_eq!(mesh.indices.len(), 16 * 6);
    assert!(mesh.positions.chunks(3).all(|p| p[1] == 1.0), "the surface is level across its dry corners");
    // The dry corners are below zero depth, the wet ones a metre deep.
    assert_eq!(mesh.custom[0], -1.0);
    assert_eq!(mesh.custom[(5 + 1) * 4], 1.0);
    assert!(mesh.surface);
    assert!(mesh.normals.unwrap().chunks(3).all(|n| n == [0.0, 1.0, 0.0]));
}

#[test]
fn a_tile_without_water_or_with_its_water_under_the_ground_has_no_surface() {
    let heights = flat(5, 0.0);
    assert!(surface_mesh(&still(&[]), &ground(&heights, 5, 1.0)).is_none());
    assert!(surface_mesh(&still(&[-1.0; 25]), &ground(&heights, 5, 1.0)).is_none());
}

#[test]
fn wide_cells_are_cut_finer_for_the_waves_to_bend() {
    let (heights, water) = pond();
    let mesh = surface_mesh(&still(&water), &ground(&heights, 5, 4.0)).unwrap();
    // 4 m cells over 1.5 m wave cells: three by three each, their edges repeated.
    assert_eq!(mesh.positions.len() / 3, 16 * 16);
    assert_eq!(mesh.indices.len(), 16 * 9 * 6);
}

#[test]
fn a_river_leans_down_its_fall_and_carries_its_current_to_the_shore() {
    let side = 5;
    let heights = flat(side, 0.0);
    let mut water = vec![f32::NEG_INFINITY; side * side];
    let mut flow = vec![0i8; side * side * 2];
    for row in 0..side {
        for column in 1..4 {
            // Falling 0.1 m a metre along +x, running at 1 m/s.
            water[row * side + column] = 2.0 - 0.1 * column as f32;
            flow[(row * side + column) * 2] = 20;
        }
    }
    let surface = Surface { water: &water, reach: &[], flow: &flow, foam: &[], stir: &[], lane: &[] };
    let mesh = surface_mesh(&surface, &ground(&heights, side, 1.0)).unwrap();
    let normals = mesh.normals.unwrap();
    let middle = 2 * side + 2;
    assert!(normals[middle * 3] > 0.09, "it faces down its fall: {}", normals[middle * 3]);
    // The dry bank at column 0 runs as its wet neighbour does.
    assert!((mesh.custom[2 * side * 4 + 2] - 1.0).abs() < 1e-6);
    assert!((mesh.custom[2 * side * 4 + 3] + FLOW_BIAS as f32).abs() < 1e-6);
}

#[test]
fn a_stream_fills_its_channel_level_across_and_wider_than_its_bed_so_the_banks_draw_its_edge() {
    // A bed 2.5 m wide along x at z = 10, 10 m up, with banks rising 1 in 1.
    let side = 41;
    let cell = 0.5;
    let heights: Vec<f32> = (0..side * side).map(|at| (10.0 + ((at / side) as f64 * cell - 10.0).abs().max(1.25) - 1.25) as f32).collect();
    let ground = ground(&heights, side, cell);
    let mesh = stream_mesh(&[Stream { width: 2.5, points: vec![[2.0, 10.0], [16.0, 10.0]] }], &ground, None).unwrap();
    let count = mesh.positions.len() / 3;
    let across = (0..count).map(|i| mesh.custom[i * 4 + 2]).fold(f32::MIN, f32::max);
    assert!(across > 1.25, "it reaches past the bed: {across}");
    let along = (0..count).map(|i| mesh.custom[i * 4 + 1]).fold(f32::MIN, f32::max);
    // The 14 m line and a metre's tip past either end.
    assert!((along - 16.0).abs() < 1e-4, "{along}");
    for i in 0..count {
        assert!((mesh.positions[i * 3 + 1] - 10.35).abs() < 1e-4, "level across");
        assert_eq!(mesh.custom[i * 4 + 3], 1.0, "a stream's flow is marked");
    }
    // Deepest over the bed, below zero past the banks.
    let depths: Vec<f32> = (0..count).map(|i| mesh.custom[i * 4]).collect();
    assert!(depths.iter().any(|&d| (d - 0.35).abs() < 1e-4));
    assert!(depths.iter().any(|&d| d < 0.0));
    // And below zero at the tips, past either end of the line, where the stream fades out.
    assert!(depths[..STREAM_ACROSS].iter().chain(&depths[count - STREAM_ACROSS..]).all(|&d| d < 0.0));
    assert!(!mesh.surface);
    // Every triangle faces up.
    for t in mesh.indices.chunks(3) {
        let p = |v: u32, k: usize| f64::from(mesh.positions[v as usize * 3 + k]);
        let (a, b, c) = (t[0], t[1], t[2]);
        let up = (p(b, 2) - p(a, 2)) * (p(c, 0) - p(a, 0)) - (p(b, 0) - p(a, 0)) * (p(c, 2) - p(a, 2));
        assert!(up > 0.0);
    }
}
