use super::*;

/// A closed box 10 × 8 m, 6 m tall, from `x0`, wound inwards as the importer winds it: eight wall
/// triangles, then two of flat roof.
fn boxed(x0: f32, base: u32) -> (Vec<f32>, Vec<u32>) {
    let v = |x: f32, y: f32, z: f32| [x0 + x, y, z];
    let vertices = [v(0.0, 0.0, -4.0), v(10.0, 0.0, -4.0), v(10.0, 0.0, 4.0), v(0.0, 0.0, 4.0), v(0.0, 6.0, -4.0), v(10.0, 6.0, -4.0), v(10.0, 6.0, 4.0), v(0.0, 6.0, 4.0)];
    let triangles = [[0, 1, 5], [0, 5, 4], [1, 2, 6], [1, 6, 5], [2, 3, 7], [2, 7, 6], [3, 0, 4], [3, 4, 7], [4, 5, 6], [4, 6, 7]];
    (vertices.into_iter().flatten().collect(), triangles.into_iter().flatten().map(|i| i + base).collect())
}

/// Two looked houses side by side, as a tile has them.
fn street() -> (Vec<f32>, Vec<u32>, Vec<Building>) {
    let (mut vertices, mut triangles) = boxed(0.0, 0);
    let (v2, t2) = boxed(30.0, 8);
    vertices.extend(v2);
    triangles.extend(t2);
    let house = |first: u32, x: f64| Building {
        roof_kind: ROOF_FLAT,
        kind: BUILDING_PLAIN,
        footprint: vec![[x, -4.0], [x + 10.0, -4.0], [x + 10.0, 4.0], [x, 4.0]],
        look: Some(LookRange { first, walls: 8, roof: 2, kind: BUILDING_PLAIN, front: [0, -127], ..Default::default() }),
        ..Default::default()
    };
    (vertices, triangles, vec![house(0, 0.0), house(10, 30.0)])
}

fn mesh(destroyed: &[bool]) -> BuildingMesh {
    let (vertices, triangles, buildings) = street();
    let tile = BuildingTile { buildings: &buildings, bridges: &[], collision: Mesh { vertices: &[], triangles: &[] }, look: Some(Mesh { vertices: &vertices, triangles: &triangles }) };
    building_mesh(&tile, 7, destroyed, false).unwrap()
}

#[test]
fn a_looked_house_has_its_windows_cut_and_glazed_and_a_door_in_its_front() {
    let mesh = mesh(&[false, false]);
    let glass = mesh.glass.as_ref().unwrap();
    let panes = glass.panes.len() / 2;
    assert!(panes >= 8, "both houses have rows of windows: {panes}");
    // Each pane is a sheet of two triangles and the slots for its teeth.
    assert_eq!(glass.positions.len(), panes * glass::PANE_VERTICES * 3);
    // A shut door is drawn in its colour, a doorway's frame in the frames'.
    let colours: Vec<[f32; 3]> = mesh.colors.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
    assert!(colours.iter().any(|c| *c == DOOR_RGB.map(|v| v as f32) || DOOR_COLORS.iter().any(|d| *c == d.map(|v| v as f32))), "a door is drawn");
}

#[test]
fn each_building_draws_only_from_its_own_vertices_so_one_can_be_taken_out_in_place() {
    let mesh = mesh(&[false, false]);
    let (first, second) = ((mesh.ranges[0], mesh.ranges[1]), (mesh.ranges[2], mesh.ranges[3]));
    assert_eq!(first.0, 0);
    assert_eq!(second.0, first.0 + first.1);
    assert_eq!((second.0 + second.1) as usize, mesh.positions.len() / 3);
    for t in mesh.indices.chunks_exact(3) {
        let inside = |(from, count): (u32, u32)| t.iter().all(|&v| v >= from && v < from + count);
        assert!(inside(first) || inside(second), "a triangle spans two buildings");
    }
}

#[test]
fn a_building_left_out_draws_nothing_but_keeps_its_glass() {
    let whole = mesh(&[false, false]);
    let hurt = mesh(&[true, false]);
    assert_eq!(hurt.ranges[1], 0);
    assert_eq!(hurt.ranges[3], whole.ranges[3]);
    assert_eq!(hurt.glass.unwrap().panes, whole.glass.unwrap().panes);
}

#[test]
fn faces_in_one_plane_share_their_corners() {
    let mesh = mesh(&[false, false]);
    // The two triangles of a quad share two corners: far fewer vertices than three a triangle.
    assert!(mesh.positions.len() / 3 < mesh.indices.len() * 4 / 5, "{} vertices for {} triangles", mesh.positions.len() / 3, mesh.indices.len() / 3);
}

#[test]
fn a_building_with_no_look_is_drawn_from_its_collision_triangles() {
    let (vertices, triangles) = boxed(0.0, 0);
    let buildings = [Building { walls: 8, roof: 2, kind: BUILDING_BARN, ..Default::default() }];
    let bridges = [Bridge { first: 8, steel: 2 }];
    let tile = BuildingTile { buildings: &buildings, bridges: &bridges, collision: Mesh { vertices: &vertices, triangles: &triangles }, look: None };
    let mesh = building_mesh(&tile, 0, &[false], false).unwrap();
    assert_eq!(mesh.indices.len(), (10 + 2) * 3);
    assert!(mesh.glass.is_none());
}

#[test]
fn colours_come_in_linear_light() {
    assert_eq!(linear(0xffffff), [1.0, 1.0, 1.0]);
    assert_eq!(linear(0x000000), [0.0, 0.0, 0.0]);
    let [r, ..] = linear(0x808080);
    assert!((r - 0.2158605).abs() < 1e-6, "{r}");
}

#[test]
fn each_building_of_each_tile_has_a_seed_of_its_own_the_same_every_time() {
    let mut seeds = std::collections::HashSet::new();
    for salt in 0..20 {
        for index in 0..50 {
            let seed = building_seed(salt, index);
            assert_eq!(seed, building_seed(salt, index));
            assert!((1..=SEED_MOST).contains(&seed));
            seeds.insert(seed);
        }
    }
    // A thousand buildings, and hardly two alike.
    assert!(seeds.len() > 980);
}

#[test]
fn a_building_shell_wound_inside_out_is_turned_out_whole_and_one_wound_right_is_not() {
    // A 4 m cube's four walls and flat roof, with no floor, each face wound to look out.
    let vertices: Vec<f32> = [[0, 0, 0], [4, 0, 0], [4, 0, 4], [0, 0, 4], [0, 4, 0], [4, 4, 0], [4, 4, 4], [0, 4, 4]].iter().flat_map(|p: &[i32; 3]| p.map(|c| c as f32 + 100.0)).collect();
    let out: Vec<u32> = vec![0, 4, 5, 0, 5, 1, 1, 5, 6, 1, 6, 2, 2, 6, 7, 2, 7, 3, 3, 7, 4, 3, 4, 0, 4, 7, 6, 4, 6, 5];
    // Every face really looks out: the roof's up.
    let roof = |triangles: &[u32]| {
        let p = |i: u32| [0, 1, 2].map(|k| vertices[i as usize * 3 + k]);
        let [a, b, c] = [p(triangles[24]), p(triangles[25]), p(triangles[26])];
        (b[2] - a[2]) * (c[0] - a[0]) - (b[0] - a[0]) * (c[2] - a[2])
    };
    assert!(roof(&out) > 0.0, "the roof as wound looks up");
    assert!(!inside_out(&Mesh { vertices: &vertices, triangles: &out }, 0, 10));
    let inward: Vec<u32> = out.chunks_exact(3).flat_map(|t| [t[0], t[2], t[1]]).collect();
    assert!(inside_out(&Mesh { vertices: &vertices, triangles: &inward }, 0, 10));
    // Only its own triangles count.
    let both: Vec<u32> = out.iter().chain(&inward).copied().collect();
    assert!(!inside_out(&Mesh { vertices: &vertices, triangles: &both }, 0, 10) && inside_out(&Mesh { vertices: &vertices, triangles: &both }, 10, 10));
}

/// The street at every level from `finest` on.
fn levels(finest: usize) -> (BuildingMesh, Vec<Part>) {
    let (vertices, triangles, buildings) = street();
    let tile = BuildingTile { buildings: &buildings, bridges: &[], collision: Mesh { vertices: &[], triangles: &[] }, look: Some(Mesh { vertices: &vertices, triangles: &triangles }) };
    levelled_mesh(&tile, 7, false, finest).unwrap()
}

#[test]
fn every_level_of_a_house_is_drawn_from_its_own_triangles_and_each_is_far_fewer_than_the_last() {
    let (mesh, parts) = levels(WHOLE);
    assert_eq!(parts.iter().map(|p| p.building).collect::<Vec<_>>(), [0, 1]);
    for part in &parts {
        let [whole, hollow, shell] = [WHOLE, HOLLOW, SHELL].map(|level| part.runs[level]);
        assert_eq!(shell[1], 10 * 3, "a shell is its ten triangles");
        assert!(shell[1] * 4 < hollow[1] && hollow[1] * 3 < whole[1] * 2, "{} of {} of {}", shell[1], hollow[1], whole[1]);
        // From close by its walls cast their shadow with the holes in them, and its floors, and not its trim; from further off its shell does.
        assert!(whole[2] < whole[0] && whole[2] + whole[3] > whole[0] && whole[3] < whole[1] * 2 / 3, "{} of {}", whole[3], whole[1]);
        assert_eq!(hollow[2..], shell[..2]);
        for run in &part.runs {
            for &v in &mesh.indices[run[0] as usize..][..run[1] as usize] {
                for k in 0..3 {
                    let at = mesh.positions[v as usize * 3 + k];
                    assert!(at >= part.low[k] && at <= part.high[k], "every corner of it is in its box");
                }
            }
        }
    }
    // Side by side on the ground, side by side in the mesh: one draw for the two.
    for level in HOLLOW..=SHELL {
        assert_eq!(parts[0].runs[level][0] + parts[0].runs[level][1], parts[1].runs[level][0]);
    }
    let (far, parts) = levels(SHELL);
    assert_eq!((far.indices.len(), parts[0].runs.len()), (2 * 10 * 3, 1), "a tile far off holds its shells alone");
}

#[test]
fn a_shell_looks_out_of_its_house_in_the_patterns_it_has_from_close_by() {
    let whole = mesh(&[false, false]);
    let (shell, _) = levels(SHELL);
    assert_eq!(shell.glass.as_ref().map(|g| &g.positions), whole.glass.as_ref().map(|g| &g.positions));
    // Wound inwards in the world file, every face is turned to look out of its house.
    for triangle in shell.indices.chunks_exact(3) {
        let v = triangle[0] as usize;
        let [x, y, z] = [0, 1, 2].map(|k| shell.positions[v * 3 + k]);
        let [nx, ny, nz] = [0, 1, 2].map(|k| shell.normals[v * 3 + k]);
        let middle = if x < 20.0 { 5.0 } else { 35.0 };
        assert!((x - middle) * nx + (y - 3.0) * ny + z * nz > 0.0, "the face at ({x}, {y}, {z}) looks out");
    }
    // Walls and roof keep the patterns the whole house is drawn with, though not its corner boards.
    let patterns = |m: &BuildingMesh| m.custom.chunks_exact(4).map(|c| c[0] as u32 % u32::from(WALL_KINDS)).filter(|&p| p != 0).collect::<std::collections::BTreeSet<_>>();
    assert!(!patterns(&shell).is_empty() && patterns(&shell).is_subset(&patterns(&whole)));
}
