use super::*;
use shared::consts::{KIND_AMV, KIND_TANK};
use shared::world::{CollisionMesh, WORLD_VERSION};

/// A flat 200 m square with 10 m tall boxes on it, each `[x0, z0, x1, z1]` in whole metres.
fn world(boxes: &[[i32; 4]]) -> (WorldFile, Physics) {
    blocks(&boxes.iter().map(|&[x0, z0, x1, z1]| [x0, z0, x1, z1, 1000]).collect::<Vec<_>>())
}

/// A flat 200 m square with boxes on it, each `[x0, z0, x1, z1]` in whole metres and its height in centimetres.
fn blocks(boxes: &[[i32; 5]]) -> (WorldFile, Physics) {
    let mut map = WorldFile { version: WORLD_VERSION, half_extent: 10_000, ..Default::default() };
    let (mut vertices, mut triangles) = (Vec::new(), Vec::new());
    for &[x0, z0, x1, z1, height] in boxes {
        let base = vertices.len() as u32;
        for y in [0, height] {
            for (x, z) in [(x0, z0), (x1, z0), (x1, z1), (x0, z1)] {
                vertices.push([x * 100, y, z * 100]);
            }
        }
        for t in [[0, 1, 5], [0, 5, 4], [1, 2, 6], [1, 6, 5], [2, 3, 7], [2, 7, 6], [3, 0, 4], [3, 4, 7], [4, 5, 6], [4, 6, 7], [0, 2, 1], [0, 3, 2]] {
            triangles.push(t.map(|v: u32| base + v));
        }
    }
    map.collision = CollisionMesh { vertices, triangles };
    let physics = Physics::new(&map).unwrap();
    (map, physics)
}

/// The soldiers' cell `[x, z]` is in.
fn cell_of(at: [f32; 2]) -> Cell {
    NavGrid::default().cell_of(at)
}

/// Feet on the flat ground at `[x, z]`.
fn feet([x, z]: [f32; 2]) -> [f32; 3] {
    [x, 0.0, z]
}

fn plenty() -> usize {
    1_000_000
}

fn length(from: [f32; 2], path: &[[f32; 2]]) -> f32 {
    let mut at = from;
    path.iter()
        .map(|&p| {
            let d = (p[0] - at[0]).hypot(p[1] - at[1]);
            at = p;
            d
        })
        .sum()
}

#[test]
fn open_ground_is_one_straight_line() {
    let (map, physics) = world(&[]);
    let mut grid = NavGrid::default();
    assert_eq!(grid.find_path(&physics, &map, [0.0, 0.0, 0.0], [40.0, 0.0, 25.0], &mut plenty()), Some(vec![[40.0, 25.0]]));
}

#[test]
fn a_wall_and_its_surroundings_are_blocked_and_the_rest_is_open() {
    let (map, physics) = world(&[[10, -30, 12, 30]]);
    let mut grid = NavGrid::default();
    // The top of the wall is a floor of its own, which the ground beside it does not join.
    assert!(grid.floor(&physics, &map, cell_of([11.0, 0.0])).is_none_or(|top| top > 9.0), "inside the wall");
    assert!(!grid.open(&physics, &map, cell_of([9.6, 0.0])), "against it");
    assert!(grid.open(&physics, &map, cell_of([8.5, 0.0])), "a metre and a half off");
    assert!(!grid.open(&physics, &map, cell_of([99.5, 0.0])), "the edge of the world");
}

#[test]
fn it_goes_round_the_end_of_a_wall_without_cutting_through() {
    let (map, physics) = world(&[[10, -30, 12, 30]]);
    let mut grid = NavGrid::default();
    let (from, to) = ([0.0, 0.0], [25.0, 0.0]);
    let path = grid.find_path(&physics, &map, feet(from), feet(to), &mut plenty()).expect("a way round");
    assert_eq!(path.last(), Some(&to));
    let mut at = from;
    for &corner in &path {
        assert!(grid.clear_line(&physics, &map, at, corner), "{at:?} to {corner:?} goes through the wall");
        at = corner;
    }
    // Round one end: up to z = ±30 and back, a little over 2 * hypot(30, 12.5).
    let walked = length(from, &path);
    assert!(walked > 64.0 && walked < 75.0, "walked {walked} m: {path:?}");
    assert!(path.len() <= 4, "smoothed down to its corners: {path:?}");
}

#[test]
fn it_finds_the_gap_in_a_wall() {
    // Two walls with a 4 m gap between them at z = 0.
    let (map, physics) = world(&[[10, -40, 12, -2], [10, 2, 12, 40]]);
    let mut grid = NavGrid::default();
    let path = grid.find_path(&physics, &map, [0.0, 0.0, 10.0], [25.0, 0.0, 10.0], &mut plenty()).expect("through the gap");
    let walked = length([0.0, 10.0], &path);
    assert!(walked < 35.0, "through the gap, not round: {walked} m, {path:?}");
}

#[test]
fn a_closed_room_cannot_be_reached_and_the_search_gives_up() {
    // A 20 m room with 1 m walls and no door.
    let (map, physics) = world(&[[30, -10, 50, -9], [30, 9, 50, 10], [30, -10, 31, 10], [49, -10, 50, 10]]);
    let mut grid = NavGrid::default();
    assert!(grid.open(&physics, &map, cell_of([40.0, 0.0])), "the floor inside is open");
    // Once the grid there is built, which costs as well.
    grid.find_path(&physics, &map, [0.0, 0.0, 0.0], [40.0, 0.0, 0.0], &mut plenty());
    let mut budget = MAX_SEARCH;
    assert_eq!(grid.find_path(&physics, &map, [0.0, 0.0, 0.0], [40.0, 0.0, 0.0], &mut budget), None);
    assert!(MAX_SEARCH - budget <= 2 * ISLAND, "found out from the room being small: {} cells", MAX_SEARCH - budget);
    // From inside, out.
    assert_eq!(grid.find_path(&physics, &map, [40.0, 0.0, 0.0], [0.0, 0.0, 0.0], &mut plenty()), None);
}

#[test]
fn someone_against_a_wall_is_still_reached() {
    let (map, physics) = world(&[[10, -30, 12, 30]]);
    let mut grid = NavGrid::default();
    // Both ends in cells the wall touches.
    let path = grid.find_path(&physics, &map, [9.7, 0.0, 5.0], [12.3, 0.0, 5.0], &mut plenty()).expect("a way round");
    assert_eq!(path.last(), Some(&[12.3, 5.0]));
}

#[test]
fn forgetting_an_area_builds_its_chunks_again() {
    let (map, physics) = world(&[]);
    let mut grid = NavGrid::default();
    grid.find_path(&physics, &map, [0.0, 0.0, 0.0], [40.0, 0.0, 0.0], &mut plenty());
    let built = grid.built();
    assert!(built > 1);
    grid.forget([0.0, -1.0, 5.0, 1.0]);
    assert!(grid.built() < built);
    assert!(grid.open(&physics, &map, cell_of([2.0, 0.0])));
}

#[test]
fn it_climbs_steps_onto_a_deck_but_not_onto_a_roof() {
    // Five 30 cm steps a metre deep up to a 1.5 m deck from x = 20 to 40; and a 3 m block beside it.
    let mut boxes: Vec<[i32; 5]> = (0..5).map(|n| [15 + n, -3, 16 + n, 3, 30 * (n + 1)]).collect();
    boxes.push([20, -3, 40, 3, 150]);
    boxes.push([20, 10, 30, 20, 300]);
    let (map, physics) = blocks(&boxes);
    let mut grid = NavGrid::default();
    let deck = grid.floor(&physics, &map, cell_of([30.0, 0.0])).expect("the deck is open");
    assert!((deck - 1.5).abs() < 0.05, "deck floor at {deck} m");
    assert!(grid.find_path(&physics, &map, [0.0, 0.0, 0.0], [30.0, 1.5, 0.0], &mut plenty()).is_some(), "up the steps");
    // From the far side of the deck, the only way on is round to the steps.
    let path = grid.find_path(&physics, &map, [50.0, 0.0, 0.0], [30.0, 1.5, 0.0], &mut plenty()).expect("round to the steps");
    assert!(length([50.0, 0.0], &path) > 50.0, "{path:?}");
    grid.find_path(&physics, &map, [0.0, 0.0, 15.0], [25.0, 3.0, 15.0], &mut plenty());
    let mut budget = MAX_SEARCH;
    assert_eq!(grid.find_path(&physics, &map, [0.0, 0.0, 15.0], [25.0, 3.0, 15.0], &mut budget), None, "a roof is not walked onto");
    assert!(MAX_SEARCH - budget <= 2 * ISLAND, "{} cells", MAX_SEARCH - budget);
}

#[test]
fn a_search_takes_no_more_than_its_budget() {
    // A wall round three sides of the goal, open on the far side: a long way round.
    let (map, physics) = world(&[[10, -15, 12, 15], [10, -15, 40, -13], [10, 13, 40, 15]]);
    let mut grid = NavGrid::default();
    let mut budget = 50;
    assert_eq!(grid.find_path(&physics, &map, [0.0, 0.0, 0.0], [30.0, 0.0, 0.0], &mut budget), None);
    assert_eq!(budget, 0);
    assert!(grid.find_path(&physics, &map, [0.0, 0.0, 0.0], [30.0, 0.0, 0.0], &mut plenty()).is_some());
}

#[test]
fn it_goes_through_a_wall_where_a_piece_has_been_broken() {
    use shared::world::{LINE_WALL_HIGH, Line, ObjId};
    // A slanting wall in 3 m pieces, from far to one side to far to the other.
    let points: Vec<[i32; 2]> = (-10..=10).map(|i| [1150 + i * 15, i * 300]).collect();
    let wall = Line { kind: LINE_WALL_HIGH, base: vec![0; points.len()], points, end: true };
    let map = WorldFile { version: WORLD_VERSION, half_extent: 10_000, lines: vec![(0, 0, wall)], ..Default::default() };
    let mut physics = Physics::new(&map).unwrap();
    let mut grid = NavGrid::default();
    let (from, to) = ([0.0, 0.0], [25.0, 0.0]);
    let round = length(from, &grid.find_path(&physics, &map, feet(from), feet(to), &mut plenty()).expect("a way round"));
    assert!(round > 64.0, "walked {round} m, through the wall");
    // The two pieces either side of z = 0 go.
    for segment in [9, 10] {
        assert!(physics.destroy(sim::Obj::Line(ObjId { col: 0, row: 0, index: segment })));
    }
    physics.refresh();
    for area in physics.take_changed() {
        grid.forget(area);
    }
    let through = length(from, &grid.find_path(&physics, &map, feet(from), feet(to), &mut plenty()).expect("a way through"));
    assert!(through < 30.0, "walked {through} m, not through the gap");
}

#[test]
fn ground_prepared_beforehand_is_not_built_again_by_a_search_across_it() {
    let (map, physics) = world(&[[-20, 0, 20, 2]]);
    let mut grid = NavGrid::default();
    grid.prepare(&physics, &map, [0.0, 0.0], 60.0);
    let built = grid.fresh;
    assert!(grid.find_path(&physics, &map, feet([0.0, -10.0]), feet([0.0, 12.0]), &mut plenty()).is_some());
    assert_eq!(grid.fresh, built);
}

#[test]
fn a_search_over_ground_not_looked_at_yet_builds_a_little_of_it_at_a_time_and_gets_there() {
    let (map, physics) = world(&[[10, -30, 12, 30]]);
    let mut grid = NavGrid::default();
    let (from, to) = (feet([0.0, 0.0]), feet([25.0, 0.0]));
    let mut asked = 0;
    let path = loop {
        let built = grid.built();
        let found = grid.find_path(&physics, &map, from, to, &mut { 2 * CHUNK_COST });
        assert!(grid.built() - built <= 2, "{} chunks at once", grid.built() - built);
        if !grid.cut_short() {
            break found;
        }
        assert!(found.is_none() && grid.built() > built);
        asked += 1;
    };
    assert!(asked > 1, "asked {asked} times");
    assert_eq!(path, NavGrid::default().find_path(&physics, &map, from, to, &mut plenty()));
}

/// Not a regression test: what building a chunk takes against looking at a cell, for `CHUNK_COST`.
/// `RAGNAROK_WORLD=$PWD/worlds/holmsund/world.msgpack cargo test --release -p server -- --ignored --nocapture chunk_cost`
#[test]
#[ignore]
fn chunk_cost_in_cells() {
    use std::time::{Duration, Instant};
    let path = std::env::var_os("RAGNAROK_WORLD")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/world/world.msgpack"));
    let (map, _) = crate::read_world(&path).expect("a world");
    let game = crate::game::Game::new(map, 0).unwrap();
    let (physics, map) = (&game.world.physics, &game.world.map);
    let (mut building, mut chunks, mut looking, mut cells) = (Duration::ZERO, 0u32, Duration::ZERO, 0usize);
    for spawn in &map.spawns {
        let [x, z] = [spawn[0] as f32 / 100.0, spawn[1] as f32 / 100.0];
        let mut grid = NavGrid::default();
        let (ci, cj) = cell_of([x, z]);
        let started = Instant::now();
        for (di, dj) in (-3..=3).flat_map(|di| (-3..=3).map(move |dj| (di, dj))) {
            let key = (ci.div_euclid(CHUNK) + di, cj.div_euclid(CHUNK) + dj);
            grid.chunks.insert(key, build_chunk(&ON_FOOT, physics, map, &FxHashSet::default(), key));
            chunks += 1;
        }
        building += started.elapsed();
        for (dx, dz) in [(35.0, 10.0), (-35.0, 20.0), (15.0, -35.0)] {
            let height = |x, z| map.ground.height_at(x, z);
            let mut budget = 1_000_000;
            grid.fresh = 0;
            let started = Instant::now();
            grid.search(physics, map, [x, height(x, z), z], [x + dx, height(x + dx, z + dz), z + dz], &mut budget);
            if grid.fresh == 0 {
                looking += started.elapsed();
                cells += 1_000_000 - budget;
            }
        }
    }
    let (chunk, cell) = (building / chunks, looking.as_secs_f64() / cells.max(1) as f64);
    println!("a chunk {chunk:?}, a cell {:.0} ns: a chunk is {:.0} cells", cell * 1e9, chunk.as_secs_f64() / cell);
}

#[test]
fn a_vehicle_on_wheels_goes_round_a_ditch_by_the_crossing_and_one_on_tracks_straight_over_it() {
    // A ditch 1.2 m deep along z = 0, filled in for 8 m at x = 24.
    let side = 257;
    let heights = (0..side * side)
        .map(|at| {
            let [x, z] = [at % side, at / side].map(|v| (v - 128) as f32);
            if (x - 24.0).abs() < 4.0 { 300 } else { 300 - ((1.0 - (z.abs() - 0.5) / 2.0).clamp(0.0, 1.0) * 120.0) as i32 }
        })
        .collect();
    let ground = shared::terrain::Ground { origin: -12_800, cell: 100, side: side as u32, heights };
    let map = WorldFile { version: WORLD_VERSION, half_extent: 10_000, tile_size: 12_800, ground, ..Default::default() };
    let physics = Physics::new(&map).unwrap();
    let way = |kind: u8, x: f32| NavGrid::driven().find_way(&physics, &map, [x, 3.0, -20.0], [x, 3.0, 20.0], kind, &mut plenty()).unwrap();
    assert_eq!(way(KIND_TANK, 0.0), [[0.0, 20.0]], "straight over it");
    let round = way(KIND_AMV, 0.0);
    assert!(round.iter().any(|&[x, z]| (x - 24.0).abs() < 4.5 && z.abs() < 8.0), "by the crossing: {round:?}");
    // Where that is far off it goes over the ditch after all.
    let over = way(KIND_AMV, -80.0);
    assert!(over.iter().all(|&[x, _]| x < -60.0), "over it there: {over:?}");
}

#[test]
fn a_vehicle_gets_onto_a_bridge_by_its_end_and_not_over_its_side() {
    // A dip 5 m deep along z = -20 with a deck 10 m wide over it, level with the ground at both its ends.
    let side = 257;
    let heights = (0..side * side).map(|at| 500 - (20 - (at / side - 108i32).abs()).max(0) * 25).collect();
    let v = |x: i32, z: i32| [x * 100, 510, z * 100];
    let collision = CollisionMesh { vertices: vec![v(-5, -42), v(5, -42), v(5, 2), v(-5, 2)], triangles: vec![[0, 2, 1], [0, 3, 2]] };
    let ground = shared::terrain::Ground { origin: -12_800, cell: 100, side: side as u32, heights };
    let map = WorldFile { version: WORLD_VERSION, half_extent: 10_000, tile_size: 12_800, ground, collision, ..Default::default() };
    let physics = Physics::new(&map).unwrap();
    // It stands beside it, half a metre lower, and wants to be out on it.
    let from = [14.0, map.ground.height_at(14.0, -2.0), -2.0];
    let way = NavGrid::driven().find_way(&physics, &map, from, [0.0, 5.1, -20.0], KIND_AMV, &mut plenty()).unwrap();
    let mut last = [from[0], from[2]];
    for next in way {
        for n in 0..=20 {
            let [x, z] = std::array::from_fn(|i| last[i] + (next[i] - last[i]) * n as f32 / 20.0);
            let edge = (x - 5.0).abs() < 1.0;
            assert!(!edge || z > -1.5, "over its side at {x}, {z}");
        }
        last = next;
    }
    assert_eq!(last, [0.0, -20.0]);
}
