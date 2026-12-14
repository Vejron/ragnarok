//! Disc golf courses from OpenStreetMap (GAME-MODES.md#disc-golf): the tees (`disc_golf=tee`), the baskets
//! (`disc_golf=basket`) and the holes (`disc_golf=hole`, a line from a tee to a basket). A hole often
//! has a long and a short tee, or two baskets, each drawn as a line of its own: lines that share a tee
//! or a basket are one hole. `lay` stands the baskets in the finished world and puts the holes in its
//! manifest.

use crate::assemble::Built;
use crate::osm::{Data, LatLon};
use shared::consts::{BASKET_HEIGHT, BASKET_RADIUS};
use shared::world::{DiscHole, TREE_BASKET, TREE_ROCK_BOULDER, Tree};
use std::collections::{BTreeMap, HashSet};

type P = [f64; 2];

/// A hole's line as mapped, from the tee to the basket, and its number and par if they are tagged.
#[derive(Clone, Debug, Default)]
pub struct HoleLine {
    pub number: Option<u8>,
    pub par: Option<u8>,
    pub line: Vec<LatLon>,
}

/// What OSM has of the disc golf in a box.
#[derive(Clone, Debug, Default)]
pub struct Mapped {
    pub tees: Vec<LatLon>,
    pub baskets: Vec<LatLon>,
    pub lines: Vec<HoleLine>,
    /// Where each course is said to be (`leisure=disc_golf_course` on a node): its sign or its first tee.
    pub courses: Vec<LatLon>,
}

/// A hole laid out in world metres.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Laid {
    pub number: u8,
    pub par: u8,
    pub tees: Vec<P>,
    pub baskets: Vec<P>,
    /// Every mapped way from one of its tees to one of its baskets.
    pub lines: Vec<Vec<P>>,
}

/// A hole with no `par` mapped is a par 3, as nearly every disc golf hole is.
const PAR: u8 = 3;
/// The end of a hole's line this near (metres) a mapped tee or basket is that tee or basket.
const SNAP: f64 = 10.0;
/// Nothing grows this near a basket, or a tee (metres).
const BASKET_CLEAR: f64 = 1.2;
const TEE_CLEAR: f64 = 1.5;
/// A tree within this of a hole's line (metres) is solid: a disc thrown down the hole meets its trunk.
const FAIRWAY_REACH: f64 = 12.0;

/// A tag's leading number, as in `ref=7` or `par=3`.
fn number(text: Option<&str>) -> Option<u8> {
    let digits: String = text?.chars().skip_while(|c| !c.is_ascii_digit()).take_while(char::is_ascii_digit).collect();
    digits.parse().ok().filter(|&n| n > 0)
}

/// The disc golf of `data`.
pub fn from(data: &Data) -> Mapped {
    let mut mapped = Mapped::default();
    for node in &data.nodes {
        let tag = |key: &str| node.tags.get(key).map(String::as_str);
        match tag("disc_golf") {
            Some("tee") => mapped.tees.push(node.at),
            Some("basket") => mapped.baskets.push(node.at),
            _ => {}
        }
        if tag("leisure") == Some("disc_golf_course") {
            mapped.courses.push(node.at);
        }
    }
    for way in &data.ways {
        let tag = |key: &str| way.tags.get(key).map(String::as_str);
        if tag("disc_golf") == Some("hole") && way.geometry.len() >= 2 {
            mapped.lines.push(HoleLine { number: number(tag("ref")), par: number(tag("par")), line: way.geometry.clone() });
        }
    }
    mapped
}

fn distance([ax, az]: P, [bx, bz]: P) -> f64 {
    (ax - bx).hypot(az - bz)
}

/// The index in `spots` of the one within `SNAP` of `at`, the nearest; none there, `at` becomes one.
fn snap(spots: &mut Vec<P>, at: P) -> usize {
    let near = spots.iter().enumerate().map(|(index, spot)| (index, distance(*spot, at))).filter(|(_, d)| *d < SNAP).min_by(|a, b| a.1.total_cmp(&b.1));
    near.map_or_else(
        || {
            spots.push(at);
            spots.len() - 1
        },
        |(index, _)| index,
    )
}

/// Lays out the holes in world metres, `project` taking latitude and longitude there. Lines that
/// share a tee or a basket are one hole. A hole keeps the number mapped on any of its lines; the rest
/// are numbered in the order they would be walked: from the course's node (or the tee furthest from
/// every basket, the start of a round) to the nearest tee, from that hole's basket to the nearest
/// tee of the holes left, and so on.
pub fn lay_out(mapped: &Mapped, project: impl Fn(f64, f64) -> P) -> Vec<Laid> {
    let at = |p: &LatLon| project(p.lat, p.lon);
    let mut tees: Vec<P> = mapped.tees.iter().map(at).collect();
    let mut baskets: Vec<P> = mapped.baskets.iter().map(at).collect();
    // Each line with the tee it starts on and the basket it ends in.
    let ends: Vec<(usize, usize, Vec<P>)> = mapped
        .lines
        .iter()
        .map(|hole| {
            let points: Vec<P> = hole.line.iter().map(at).collect();
            (snap(&mut tees, points[0]), snap(&mut baskets, points[points.len() - 1]), points)
        })
        .collect();
    // Lines of one hole, joined through the tees and baskets they share.
    let mut group: Vec<usize> = (0..ends.len()).collect();
    fn root(group: &mut [usize], mut i: usize) -> usize {
        while group[i] != i {
            group[i] = group[group[i]];
            i = group[i];
        }
        i
    }
    for i in 0..ends.len() {
        for j in 0..i {
            if ends[i].0 == ends[j].0 || ends[i].1 == ends[j].1 {
                let (a, b) = (root(&mut group, i), root(&mut group, j));
                group[a.max(b)] = a.min(b);
            }
        }
    }
    let mut holes: BTreeMap<usize, (Laid, Option<u8>, Option<u8>)> = BTreeMap::new();
    for (index, (tee, basket, points)) in ends.iter().enumerate() {
        let (hole, number, par) = holes.entry(root(&mut group, index)).or_default();
        for (spots, spot) in [(&mut hole.tees, tees[*tee]), (&mut hole.baskets, baskets[*basket])] {
            if !spots.contains(&spot) {
                spots.push(spot);
            }
        }
        hole.lines.push(points.clone());
        *number = number.or(mapped.lines[index].number);
        *par = par.or(mapped.lines[index].par);
    }
    let mut taken: HashSet<u8> = HashSet::new();
    let (mut laid, mut unnumbered) = (Vec::new(), Vec::new());
    // Numbered holes first, so an unnumbered one never takes a number that is mapped.
    for (hole, number, par) in holes.into_values() {
        let hole = Laid { par: par.unwrap_or(PAR), ..hole };
        match number.filter(|n| taken.insert(*n)) {
            Some(number) => laid.push(Laid { number, ..hole }),
            None => unnumbered.push(hole),
        }
    }
    let courses: Vec<P> = mapped.courses.iter().map(at).collect();
    let nearest_tee = |hole: &Laid, from: P| hole.tees.iter().map(|tee| distance(*tee, from)).fold(f64::INFINITY, f64::min);
    // Where the round starts: at the course's node nearest a tee, or at the loneliest tee.
    let mut from = courses
        .iter()
        .copied()
        .min_by(|a, b| unnumbered.iter().map(|hole| nearest_tee(hole, *a)).fold(f64::INFINITY, f64::min).total_cmp(&unnumbered.iter().map(|hole| nearest_tee(hole, *b)).fold(f64::INFINITY, f64::min)))
        .or_else(|| {
            let lonely = |tee: &P| baskets.iter().map(|basket| distance(*tee, *basket)).fold(f64::INFINITY, f64::min);
            unnumbered.iter().flat_map(|hole| hole.tees.iter().copied()).max_by(|a, b| lonely(a).total_cmp(&lonely(b)))
        })
        .unwrap_or([0.0, 0.0]);
    let mut free = (1..=u8::MAX).filter(|n| !taken.contains(n));
    while !unnumbered.is_empty() {
        let next = (0..unnumbered.len()).min_by(|&a, &b| nearest_tee(&unnumbered[a], from).total_cmp(&nearest_tee(&unnumbered[b], from))).expect("not empty");
        let hole = unnumbered.swap_remove(next);
        from = hole.baskets[0];
        laid.push(Laid { number: free.next().unwrap_or(u8::MAX), ..hole });
    }
    laid.sort_by_key(|hole| hole.number);
    laid
}

/// How far `at` is from the polyline `line`, metres.
fn off_line(at: P, line: &[P]) -> f64 {
    line.windows(2)
        .map(|pair| {
            let ([ax, az], [bx, bz]) = (pair[0], pair[1]);
            let (dx, dz) = (bx - ax, bz - az);
            let span = dx * dx + dz * dz;
            let t = if span < 1e-9 { 0.0 } else { (((at[0] - ax) * dx + (at[1] - az) * dz) / span).clamp(0.0, 1.0) };
            distance(at, [ax + dx * t, az + dz * t])
        })
        .fold(f64::INFINITY, f64::min)
}

fn cm(metres: f64) -> i32 {
    (metres * 100.0).round() as i32
}

/// Puts `holes` in the finished world: each with the tees and baskets that are on a tile of it (a
/// hole left with no tee or no basket is dropped), in the manifest, and its baskets standing in the
/// tiles. Nothing is cleared for them but the spot each tee and basket is on; the trees along a
/// hole's line are made solid, so the forest is in play. Returns how many trees that was.
pub fn lay(built: &mut Built, holes: &[Laid]) -> usize {
    let (half, tile) = (f64::from(built.manifest.half_extent) / 100.0, f64::from(built.manifest.tile_size) / 100.0);
    let inside = |[x, z]: P| {
        let (col, row) = (((x + half) / tile).floor(), ((z + half) / tile).floor());
        col >= 0.0 && row >= 0.0 && built.tiles.contains_key(&(col as u16, row as u16))
    };
    let within: Vec<Laid> = holes
        .iter()
        .map(|hole| Laid { tees: hole.tees.iter().copied().filter(|at| inside(*at)).collect(), baskets: hole.baskets.iter().copied().filter(|at| inside(*at)).collect(), ..hole.clone() })
        .filter(|hole| !hole.tees.is_empty() && !hole.baskets.is_empty())
        .collect();
    let tees: Vec<P> = within.iter().flat_map(|hole| hole.tees.iter().copied()).collect();
    let baskets: Vec<P> = within.iter().flat_map(|hole| hole.baskets.iter().copied()).collect();
    let lines: Vec<&Vec<P>> = within.iter().flat_map(|hole| hole.lines.iter()).collect();
    // A line's box, grown by the reach, to pass most trees by quickly.
    let boxes: Vec<[f64; 4]> = lines
        .iter()
        .map(|line| {
            let fold = |pick: fn(f64, f64) -> f64, axis: usize, start: f64| line.iter().map(|p| p[axis]).fold(start, pick);
            [fold(f64::min, 0, f64::INFINITY) - FAIRWAY_REACH, fold(f64::min, 1, f64::INFINITY) - FAIRWAY_REACH, fold(f64::max, 0, f64::NEG_INFINITY) + FAIRWAY_REACH, fold(f64::max, 1, f64::NEG_INFINITY) + FAIRWAY_REACH]
        })
        .collect();
    let mut hardened = 0;
    for tile in built.tiles.values_mut() {
        tile.trees.retain(|tree| {
            let at = [f64::from(tree.x) / 100.0, f64::from(tree.z) / 100.0];
            !baskets.iter().any(|basket| distance(at, *basket) < BASKET_CLEAR) && !tees.iter().any(|tee| distance(at, *tee) < TEE_CLEAR)
        });
        for tree in tile.trees.iter_mut().filter(|tree| !tree.solid && tree.kind < TREE_ROCK_BOULDER) {
            let at = [f64::from(tree.x) / 100.0, f64::from(tree.z) / 100.0];
            let near = lines.iter().zip(&boxes).any(|(line, [x0, z0, x1, z1])| at[0] >= *x0 && at[0] <= *x1 && at[1] >= *z0 && at[1] <= *z1 && off_line(at, line) < FAIRWAY_REACH);
            if near {
                tree.solid = true;
                hardened += 1;
            }
        }
    }
    for basket in &baskets {
        let (col, row) = built.manifest.tile_at(cm(basket[0]), cm(basket[1]));
        let base = crate::fuel::ground(built, *basket).unwrap_or(0.0);
        let Some(tile) = built.tiles.get_mut(&(col, row)) else { continue };
        tile.trees.push(Tree { x: cm(basket[0]), z: cm(basket[1]), base: cm(base), height: cm(f64::from(BASKET_HEIGHT)), crown: cm(f64::from(BASKET_RADIUS)), kind: TREE_BASKET, solid: true });
        tile.trees.sort_by_key(|tree| (tree.x, tree.z, tree.kind));
    }
    let point = |at: &P| [cm(at[0]), cm(at[1])];
    built.manifest.disc_golf = within.iter().map(|hole| DiscHole { number: hole.number, par: hole.par, tees: hole.tees.iter().map(point).collect(), baskets: hole.baskets.iter().map(point).collect() }).collect();
    hardened
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A degree of latitude or longitude as a metre, so a test's map reads in metres.
    fn at(x: f64, z: f64) -> LatLon {
        LatLon { lat: z, lon: x }
    }

    fn project(lat: f64, lon: f64) -> P {
        [lon, lat]
    }

    fn line(number: Option<u8>, par: Option<u8>, points: &[[f64; 2]]) -> HoleLine {
        HoleLine { number, par, line: points.iter().map(|[x, z]| at(*x, *z)).collect() }
    }

    #[test]
    fn lines_that_share_a_tee_or_a_basket_are_one_hole() {
        let mapped = Mapped {
            tees: vec![at(0.0, 0.0), at(5.0, 20.0), at(200.0, 0.0)],
            baskets: vec![at(0.0, 100.0), at(30.0, 110.0), at(200.0, 90.0)],
            // A long and a short tee into one basket, and the long tee into a second basket too.
            lines: vec![line(None, None, &[[0.0, 0.0], [0.0, 100.0]]), line(None, None, &[[5.0, 20.0], [0.0, 100.0]]), line(None, None, &[[0.0, 0.0], [30.0, 110.0]]), line(None, None, &[[200.0, 0.0], [200.0, 90.0]])],
            courses: Vec::new(),
        };
        let holes = lay_out(&mapped, project);
        assert_eq!(holes.len(), 2);
        let wide = holes.iter().find(|hole| hole.tees.len() == 2).expect("the hole with two tees");
        assert_eq!((wide.baskets.len(), wide.lines.len(), wide.par), (2, 3, PAR));
        let narrow = holes.iter().find(|hole| hole.tees.len() == 1).unwrap();
        assert_eq!((narrow.tees[0], narrow.baskets[0]), ([200.0, 0.0], [200.0, 90.0]));
    }

    #[test]
    fn a_lines_end_is_the_tee_or_basket_mapped_beside_it_or_one_of_its_own() {
        let mapped = Mapped {
            tees: vec![at(1.0, -2.0)],
            baskets: Vec::new(),
            lines: vec![line(None, None, &[[0.0, 0.0], [50.0, 0.0], [50.0, 80.0]])],
            courses: Vec::new(),
        };
        let holes = lay_out(&mapped, project);
        assert_eq!(holes[0].tees, vec![[1.0, -2.0]], "the mapped tee, three metres from the line's start");
        assert_eq!(holes[0].baskets, vec![[50.0, 80.0]], "no basket mapped: where the line ends");
    }

    #[test]
    fn mapped_numbers_and_pars_are_kept_and_the_rest_are_numbered_as_they_are_walked() {
        let mapped = Mapped {
            tees: Vec::new(),
            baskets: Vec::new(),
            lines: vec![
                // Mapped as hole 2, a par 4.
                line(Some(2), Some(4), &[[500.0, 0.0], [500.0, 100.0]]),
                // Three in a row from the course's sign, drawn in no order.
                line(None, None, &[[110.0, 210.0], [300.0, 210.0]]),
                line(None, None, &[[0.0, 5.0], [0.0, 100.0]]),
                line(None, None, &[[10.0, 110.0], [100.0, 200.0]]),
            ],
            courses: vec![at(-5.0, 0.0)],
        };
        let holes = lay_out(&mapped, project);
        let tees: Vec<(u8, u8, P)> = holes.iter().map(|hole| (hole.number, hole.par, hole.tees[0])).collect();
        assert_eq!(tees, vec![(1, 3, [0.0, 5.0]), (2, 4, [500.0, 0.0]), (3, 3, [10.0, 110.0]), (4, 3, [110.0, 210.0])]);
    }

    #[test]
    fn with_no_course_mapped_the_round_starts_at_the_tee_furthest_from_any_basket() {
        let mapped = Mapped {
            lines: vec![line(None, None, &[[100.0, 5.0], [200.0, 0.0]]), line(None, None, &[[-50.0, 0.0], [95.0, 0.0]])],
            ..Default::default()
        };
        let holes = lay_out(&mapped, project);
        assert_eq!(holes[0].tees[0], [-50.0, 0.0]);
        assert_eq!(holes[1].tees[0], [100.0, 5.0]);
    }
}
