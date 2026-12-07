use super::*;

/// A `side` × `side` grid 1 m apart: rolling ground with a ditch, a bank and a little noise, or flat.
fn heights(side: usize, flat: bool) -> Vec<f32> {
    let mut seed: i64 = 7;
    let mut noise = || {
        seed = (seed * 16807) % 2_147_483_647;
        (seed as f64 / 2_147_483_647.0 - 0.5) * 0.02
    };
    let mut out = Vec::with_capacity(side * side);
    for row in 0..side {
        for column in 0..side {
            let (x, z) = (column as f64, row as f64);
            let ditch = if (x - 20.0).abs() < 2.0 { 1.0 } else { 0.0 };
            let bank = if z > 40.0 { 0.8 } else { 0.0 };
            out.push(if flat { 3.0 } else { (2.0 * (x / 9.0).sin() + (z / 13.0).cos() - ditch + bank + noise()) as f32 });
        }
    }
    out
}

fn ground(heights: &[f32], side: usize) -> Ground<'_> {
    Ground { x0: 10.0, z0: -20.0, cell: 1.0, side, heights }
}

fn mesh(ground: &Ground, max_error: f64) -> TerrainMesh {
    terrain_mesh(ground, max_error, &terrain_errors(ground))
}

/// Whether vertex `v` is on the surface rather than hung on a skirt: it is at a sample's height.
fn on_surface(mesh: &TerrainMesh, ground: &Ground, v: usize) -> bool {
    let column = (f64::from(mesh.positions[v * 3]) - ground.x0) / ground.cell;
    let row = (f64::from(mesh.positions[v * 3 + 2]) - ground.z0) / ground.cell;
    let (c, r) = (column.round() as usize, row.round() as usize);
    (column - c as f64).abs() < 1e-6 && (row - r as f64).abs() < 1e-6 && (mesh.positions[v * 3 + 1] - ground.heights[r * ground.side + c]).abs() < 1e-5
}

fn surface_triangles(mesh: &TerrainMesh, ground: &Ground) -> Vec<[usize; 3]> {
    mesh.indices
        .chunks(3)
        .map(|t| [t[0] as usize, t[1] as usize, t[2] as usize])
        .filter(|t| t.iter().all(|&v| on_surface(mesh, ground, v)))
        .collect()
}

/// The most any sample sits off the surface triangles that cover it, metres, and how many samples
/// some triangle covers.
fn worst_error(mesh: &TerrainMesh, ground: &Ground) -> (f64, usize) {
    let mut worst = 0.0f64;
    let mut covered = vec![false; ground.side * ground.side];
    for t in surface_triangles(mesh, ground) {
        let corner = |v: usize| [f64::from(mesh.positions[v * 3]) - ground.x0, f64::from(mesh.positions[v * 3 + 1]), f64::from(mesh.positions[v * 3 + 2]) - ground.z0];
        let [a, b, c] = t.map(corner);
        let det = (b[0] - a[0]) * (c[2] - a[2]) - (c[0] - a[0]) * (b[2] - a[2]);
        let (z_min, z_max) = (a[2].min(b[2]).min(c[2]).ceil() as usize, a[2].max(b[2]).max(c[2]) as usize);
        let (x_min, x_max) = (a[0].min(b[0]).min(c[0]).ceil() as usize, a[0].max(b[0]).max(c[0]) as usize);
        for row in z_min..=z_max {
            for column in x_min..=x_max {
                let (x, z) = (column as f64, row as f64);
                let wb = ((x - a[0]) * (c[2] - a[2]) - (c[0] - a[0]) * (z - a[2])) / det;
                let wc = ((b[0] - a[0]) * (z - a[2]) - (x - a[0]) * (b[2] - a[2])) / det;
                let wa = 1.0 - wb - wc;
                if wa < -1e-9 || wb < -1e-9 || wc < -1e-9 {
                    continue;
                }
                covered[row * ground.side + column] = true;
                let height = wa * a[1] + wb * b[1] + wc * c[1];
                worst = worst.max((height - f64::from(ground.heights[row * ground.side + column])).abs());
            }
        }
    }
    (worst, covered.iter().filter(|c| **c).count())
}

#[test]
fn the_mesh_stays_within_its_error_of_every_sample_and_covers_the_tile() {
    let heights = heights(65, false);
    let ground = ground(&heights, 65);
    for max_error in [0.0, TERRAIN_LOD_ERRORS[0], TERRAIN_LOD_ERRORS[1], TERRAIN_LOD_ERRORS[2]] {
        let (worst, covered) = worst_error(&mesh(&ground, max_error), &ground);
        assert!(worst <= max_error + 1e-5, "{worst} m off at an error of {max_error}");
        assert_eq!(covered, 65 * 65, "every sample covered at {max_error}");
    }
}

#[test]
fn coarser_levels_drop_more_samples_and_flat_ground_is_two_triangles() {
    let heights = heights(65, false);
    let ground = ground(&heights, 65);
    let counts: Vec<usize> = [0.0, TERRAIN_LOD_ERRORS[0], TERRAIN_LOD_ERRORS[1], TERRAIN_LOD_ERRORS[2]].iter().map(|&e| surface_triangles(&mesh(&ground, e), &ground).len()).collect();
    assert_eq!(counts[0], 64 * 64 * 2, "in full, two triangles a cell");
    assert!(counts.windows(2).all(|pair| pair[1] < pair[0]), "{counts:?}");
    let flat = self::heights(65, true);
    let flat = self::ground(&flat, 65);
    assert_eq!(surface_triangles(&mesh(&flat, 0.0), &flat).len(), 2);
}

#[test]
fn faces_point_up_and_every_edge_hangs_a_skirt() {
    let heights = heights(65, false);
    let ground = ground(&heights, 65);
    let mesh = mesh(&ground, TERRAIN_LOD_ERRORS[1]);
    let mut skirts = 0;
    for t in mesh.indices.chunks(3) {
        let at = |k: usize| [mesh.positions[t[k] as usize * 3], mesh.positions[t[k] as usize * 3 + 1], mesh.positions[t[k] as usize * 3 + 2]];
        let (a, b, c) = (at(0), at(1), at(2));
        let (u, v) = ([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [c[0] - a[0], c[1] - a[1], c[2] - a[2]]);
        let up = u[2] * v[0] - u[0] * v[2];
        if t.iter().all(|&v| on_surface(&mesh, &ground, v as usize)) {
            assert!(up > 0.0, "a surface triangle faces down");
        } else {
            skirts += 1;
        }
    }
    assert!(skirts >= 8, "{skirts} skirt triangles");
    for (k, n) in mesh.normals.chunks(3).enumerate() {
        let length = n.iter().map(|c| c * c).sum::<f32>().sqrt();
        assert!((length - 1.0).abs() < 1e-5 && n[1] > 0.0, "normal {k}: {n:?}");
    }
}

#[test]
fn a_grid_of_any_size_is_cut_back_to_the_tile() {
    let heights = heights(51, false);
    let ground = ground(&heights, 51);
    let mesh = mesh(&ground, TERRAIN_LOD_ERRORS[1]);
    for at in mesh.positions.chunks(3) {
        assert!(f64::from(at[0]) >= ground.x0 - 1e-4 && f64::from(at[0]) <= ground.x0 + 50.0 + 1e-4, "x {}", at[0]);
        assert!(f64::from(at[2]) >= ground.z0 - 1e-4 && f64::from(at[2]) <= ground.z0 + 50.0 + 1e-4, "z {}", at[2]);
    }
    for uv in &mesh.uvs {
        assert!((0.0..=1.0).contains(uv));
    }
}

#[test]
fn hypot_matches_the_plain_formula_closely() {
    for (a, b, c) in [(0.3f64, 1.0f64, -0.2f64), (0.0, 1.0, 0.0), (1e-9, 1.0, 3.0)] {
        let plain: f64 = (a * a + b * b + c * c).sqrt();
        assert!((crate::js_hypot3(a, b, c) - plain).abs() < 1e-12);
    }
}

#[test]
#[ignore = "a timing, not a test: cargo test -p worldmesh --release -- --ignored --nocapture"]
fn where_the_time_goes() {
    let heights = heights(251, false);
    let ground = ground(&heights, 251);
    let start = std::time::Instant::now();
    let mut errors = terrain_errors(&ground);
    for _ in 0..19 {
        errors = terrain_errors(&ground);
    }
    let errors_ms = start.elapsed().as_secs_f64() * 1000.0 / 20.0;
    let start = std::time::Instant::now();
    for _ in 0..20 {
        std::hint::black_box(terrain_mesh(&ground, TERRAIN_LOD_ERRORS[0], &errors));
    }
    let mesh_ms = start.elapsed().as_secs_f64() * 1000.0 / 20.0;
    eprintln!("errors {errors_ms:.2} ms, mesh {mesh_ms:.2} ms");
}

#[test]
fn a_level_coarser_than_the_browsers_hangs_its_skirt_twice_its_error_down() {
    let flat = heights(65, true);
    let ground = ground(&flat, 65);
    let lowest = |error: f64| mesh(&ground, error).positions.chunks(3).map(|p| p[1]).fold(f32::MAX, f32::min);
    assert!((flat[0] - lowest(TERRAIN_LOD_ERRORS[1]) - 1.0).abs() < 1e-4, "the browser's levels keep their 1 m");
    assert!((flat[0] - lowest(2.0) - 4.0).abs() < 1e-4, "2 m of error hangs 4 m");
}
