use super::*;
use crate::mechanics::for_tests::houses;
use shared::world::WORLD_VERSION;

/// Where the ways of these tests lead from and to, 400 m apart.
const ENDS_AT: [[f32; 2]; 2] = [[-200.0, 0.0], [200.0, 0.0]];

/// Ground 512 m across, as high as `height` says for a point of it, metres both, with houses the map does not show over each
/// `[min x, min z, max x, max z]` of `unseen`; and the country it is.
fn country(height: impl Fn(f32, f32) -> f32, unseen: &[[i32; 4]]) -> (Game, Country) {
    // A power of two, as a tile is, for a ray straight down on a corner of the grid to meet the ground there.
    const HALF: i32 = 256;
    let side = 2 * HALF + 1;
    let at = |n: i32| (n - HALF) as f32;
    let heights = (0..side * side).map(|n| (height(at(n % side), at(n / side)) * 100.0) as i32).collect();
    let ground = Ground { origin: -HALF * 100, cell: 100, side: side as u32, heights };
    let map = WorldFile { version: WORLD_VERSION, half_extent: HALF * 100, ground, spawns: vec![[0, 20_000]], collision: houses(unseen), ..Default::default() };
    let game = Game::new(map, 0).unwrap();
    let country = Country::survey(&game.world, &ENDS_AT);
    (game, country)
}

/// How far south the way over `points` is where it gets past x = 0, metres.
fn passes(points: &[[f32; 2]]) -> f32 {
    let [a, b] = points.windows(2).find(|ends| ends[0][0] <= 0.0 && ends[1][0] > 0.0).map(|ends| [ends[0], ends[1]]).unwrap();
    a[1] + (b[1] - a[1]) * (0.0 - a[0]) / (b[0] - a[0])
}

/// A track from one end to the other, planned and still to be looked over.
fn planned(country: &mut Country, game: &mut Game, fancy: u32) -> Track {
    let mut track = Track::new(ENDS_AT, fancy, Vec::new(), Vec::new());
    track.begin(country, Vec::new());
    for _ in 0..2_000 {
        if track.points().next().is_some() {
            break;
        }
        track.prove(country, &mut game.world);
    }
    track
}

/// `track` once all of it has been looked over.
fn proven(mut track: Track, country: &mut Country, game: &mut Game) -> Vec<[f32; 2]> {
    for _ in 0..2_000 {
        if track.proven() {
            break;
        }
        track.prove(country, &mut game.world);
    }
    let way: Vec<[f32; 2]> = track.points().collect();
    assert!(track.proven() && way.last().is_some_and(|&end| far(end, ENDS_AT[1]) < 1.0), "{way:?}");
    way
}

#[test]
fn a_track_goes_round_a_ravine_to_where_it_can_be_crossed() {
    // From north to south across the country, 6 m deep, but for 50 m of it a little south of the straight way.
    let (mut game, mut country) = country(|x, z| if x.abs() < 12.0 && !(95.0..145.0).contains(&z) { 0.0 } else { 6.0 }, &[]);
    for fancy in 0..4 {
        let track = planned(&mut country, &mut game, fancy);
        let way = proven(track, &mut country, &mut game);
        assert!((90.0..150.0).contains(&passes(&way)), "{way:?}");
    }
}

#[test]
fn a_track_is_planned_again_round_what_the_map_does_not_show() {
    // A row of houses right across the straight way, 100 m long.
    let (mut game, mut country) = country(|_, _| 0.0, &[[-6, -50, 6, 50]]);
    let track = planned(&mut country, &mut game, 1);
    assert!(passes(&track.points().collect::<Vec<_>>()).abs() < 50.0, "it is led into them at first");
    let way = proven(track, &mut country, &mut game);
    assert!(passes(&way).abs() > 50.0, "{way:?}");
}
