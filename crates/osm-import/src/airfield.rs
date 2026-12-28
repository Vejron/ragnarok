//! The military airfields of a world (GAME-MODES.md#the-front, `shared::airfield`), where its `area.json`
//! asks for them. Each is stamped into the map before the world is built from it: whatever stands or
//! runs on the site goes (`clear`), its own grass, roads and buildings are put in OpenStreetMap's
//! place (`build`), and the ground under it is levelled as a house's is, only as far as it takes
//! (`pad`). Then the asphalt is laid on the finished ground and the trees are felled, on the site and
//! where they stand in the way of an aircraft coming in (`lay`).

use crate::assemble::Built;
use crate::condition::Pad;
use crate::osm::{LatLon, Osm, Tags, Way};
use anyhow::{Result, ensure};
use shared::airfield::{BUILDINGS, Building, Field, House, LANDING, SERVICE_ROAD, SITE, STRIP, TAKE_OFF, TOUCHDOWN, asphalt};
use shared::world::{Airfield, CROP_NONE, Frame, ROAD_MAJOR, ROAD_MINOR};

type P = [f64; 2];

/// An airfield as `area.json` asks for it.
#[derive(Clone, Debug, serde::Deserialize)]
pub struct Asked {
    /// The middle of the site: latitude and longitude.
    pub at: [f64; 2],
    /// The way aircraft take off and land, degrees clockwise from north.
    pub bearing: f64,
    /// The ways in: each a road from the service road, which it leaves where that is nearest its first
    /// point, to the public road its last point is on. Latitudes and longitudes.
    #[serde(default)]
    pub gates: Vec<Vec<[f64; 2]>>,
}

/// The most the ground is moved to level the site, metres: a site is chosen flatter than this.
const LEVEL_MOST: f64 = 6.0;
/// How far round the site what runs across it is cut off, metres, and how far off a building may stand.
const CLEAR_MARGIN: P = [6.0, 6.0];
/// How far past the ends of the site and to either side of it power lines are buried, metres: a pylon
/// stands in the way of an aircraft coming in or going out.
const POWER_MARGIN: P = [260.0, 25.0];
/// The ids of the ways an airfield adds count up from this: no way of OpenStreetMap has one so high.
const OWN: u64 = 1 << 61;
/// How far a building keeps from the middle of a gate's road, metres: a column of tanks drives there.
const GATE_CLEAR: f64 = 6.0;
/// How near its last point a gate's road must find a public road to join, metres.
const JOINS: f64 = 20.0;
/// A point of a road nearer than this to where another joins it is where it joins, metres.
const SAME: f64 = 1.5;
/// How steeply an aircraft comes in, metres down a metre along, and how far under it a tree's top must
/// be. A tree nearer the strip than `APPROACH` metres, and no further to either side of it than half
/// the widest wingspan and some room, is felled where it is not.
const GLIDE: f64 = 0.08;
const UNDER_WHEELS: f64 = 4.0;
const APPROACH: f64 = 340.0;
const APPROACH_HALF: f64 = 24.0;
/// How far past the other end of the strips the trees are kept as low, metres: an aircraft is far
/// over them there, but one that lands long is not.
const OVERRUN: f64 = 60.0;

/// The field `asked` for, its height yet to be known.
pub fn field(asked: &Asked, frame: Frame) -> Field {
    let [x, z] = frame.project(asked.at[0], asked.at[1]);
    let yaw = -asked.bearing.to_radians();
    Field { middle: [x as f32, z as f32], yaw: yaw.sin().atan2(yaw.cos()) as f32, base: 0.0 }
}

fn world(field: &Field, [u, v]: [f32; 2]) -> P {
    field.world([u, v]).map(f64::from)
}

fn local(field: &Field, [x, z]: P) -> P {
    field.local([x as f32, z as f32]).map(f64::from)
}

/// The site's outline, an open ring of local metres.
fn outline(field: &Field) -> Vec<P> {
    let [u, v] = SITE;
    [[-u, -v], [u, -v], [u, v], [-u, v]].into_iter().map(|corner| world(field, corner)).collect()
}

/// The site as the ground is levelled to it.
pub fn pad(field: &Field) -> Pad {
    Pad { ring: outline(field), most: LEVEL_MOST }
}

/// The stretches of `line` that lie outside the rectangle `half` (metres either way of the field's middle).
fn outside(field: &Field, half: P, line: &[P]) -> Vec<Vec<P>> {
    let mut kept: Vec<Vec<P>> = Vec::new();
    let mut run: Vec<P> = Vec::new();
    for pair in line.windows(2) {
        let (a, b) = (local(field, pair[0]), local(field, pair[1]));
        // Where along `a → b` it is inside: from the last side it comes in over to the first it leaves by.
        let (mut from, mut to) = (0.0f64, 1.0f64);
        for k in 0..2 {
            let d = b[k] - a[k];
            if d.abs() < 1e-9 {
                if a[k].abs() > half[k] {
                    to = -1.0;
                }
            } else {
                let (t0, t1) = ((-half[k] - a[k]) / d, (half[k] - a[k]) / d);
                (from, to) = (from.max(t0.min(t1)), to.min(t0.max(t1)));
            }
        }
        let at = |t: f64| [pair[0][0] + (pair[1][0] - pair[0][0]) * t, pair[0][1] + (pair[1][1] - pair[0][1]) * t];
        if run.is_empty() && !(from <= 0.0 && to > 0.0) {
            run.push(pair[0]);
        }
        if from >= to {
            run.push(pair[1]);
            continue;
        }
        if from > 0.0 {
            run.push(at(from));
        }
        if run.len() > 1 {
            kept.push(std::mem::take(&mut run));
        }
        run.clear();
        if to < 1.0 {
            run.extend([at(to), pair[1]]);
        }
    }
    if run.len() > 1 {
        kept.push(run);
    }
    kept
}

/// `osm` without what stands on the sites of `fields` or runs across them: their buildings, and the
/// stretches of roads, paths, railways and fences, and of power lines a good way out from the strips.
/// With how many buildings went, and how many ways were cut.
pub fn clear(osm: Osm, fields: &[Field], frame: Frame) -> (Osm, [usize; 2]) {
    let mut counts = [0; 2];
    let mut ways = Vec::with_capacity(osm.ways.len());
    for mut way in osm.ways {
        let tag = |key: &str| way.tags.get(key).is_some_and(|value| value != "no");
        let margin = if tag("power") { POWER_MARGIN } else { CLEAR_MARGIN };
        let half = [0, 1].map(|k| f64::from(SITE[k]) + margin[k]);
        // An area is painted under the airfield's own grass; only what is a line is cut.
        let line = ["highway", "railway", "barrier", "power"].into_iter().any(tag) && !tag("landuse") && !tag("natural");
        if fields.is_empty() || !(line || tag("building")) {
            ways.push(way);
            continue;
        }
        let points: Vec<P> = way.geometry.iter().map(|at| frame.project(at.lat, at.lon)).collect();
        if tag("building") {
            let on_site = |field: &Field| {
                let ring: Vec<P> = points.iter().map(|&at| local(field, at)).collect();
                crate::assemble::clip_ring(&ring, [-half[0], -half[1], half[0], half[1]]).len() >= 3
            };
            if fields.iter().any(on_site) {
                counts[0] += 1;
            } else {
                ways.push(way);
            }
            continue;
        }
        let long = |lines: &[Vec<P>]| lines.iter().flat_map(|line| line.windows(2)).map(|pair| (pair[1][0] - pair[0][0]).hypot(pair[1][1] - pair[0][1])).sum::<f64>();
        let mut lines = vec![points];
        let before = long(&lines);
        for field in fields {
            lines = lines.iter().flat_map(|line| outside(field, half, line)).collect();
        }
        if before - long(&lines) < 0.01 {
            ways.push(way);
            continue;
        }
        counts[1] += 1;
        let tags = std::mem::take(&mut way.tags);
        ways.extend(lines.into_iter().map(|line| Way { id: way.id, tags: tags.clone(), geometry: line.into_iter().map(|at| place(frame, at)).collect() }));
    }
    (Osm { ways, ..osm }, counts)
}

fn place(frame: Frame, [x, z]: P) -> LatLon {
    let (lat, lon) = frame.unproject(x, z);
    LatLon { lat, lon }
}

fn tags(pairs: &[(&str, &str)]) -> Tags {
    pairs.iter().map(|(key, value)| (key.to_string(), value.to_string())).collect()
}

/// What a building of an airfield is as OpenStreetMap would map it: what it is used for, how tall it
/// is and what it is made of.
fn tags_of(building: &Building) -> Tags {
    let ochre = ("building:colour", "#d9b45a");
    let tiles = ("roof:colour", "#a14e3a");
    match building.house {
        House::Hangar => tags(&[("building", "hangar"), ("height", "9"), ("roof:shape", "gabled"), ("building:colour", "#6b7360"), ("roof:colour", "#4b5450"), ("building:material", "metal"), ("roof:material", "metal")]),
        House::Tower => tags(&[("building", "public"), ("height", "13.5"), ("building:levels", "4"), ("roof:shape", "flat"), ("building:colour", "#e6e2d6"), ("building:material", "concrete")]),
        House::Headquarters => tags(&[("building", "government"), ("building:levels", "2"), ("roof:shape", "gabled"), ochre, tiles, ("building:material", "plaster"), ("roof:material", "tiles")]),
        House::Barracks => tags(&[("building", "public"), ("building:levels", "2"), ("roof:shape", "gabled"), ochre, tiles, ("building:material", "plaster"), ("roof:material", "tiles")]),
        House::Mess => tags(&[("building", "public"), ("building:levels", "1"), ("roof:shape", "gabled"), ("building:colour", "#a8432f"), ("roof:colour", "#3f4447"), ("building:material", "wood")]),
    }
}

/// Joins `at` to the nearest road of `osm` that is driven, on the ground and within `JOINS` metres:
/// the road is given a point there if it has none, and where that is, is returned.
fn join(osm: &mut Osm, frame: Frame, at: P) -> Option<P> {
    let mut best: Option<(f64, usize, usize, P)> = None;
    for (index, way) in osm.ways.iter().enumerate() {
        if crate::assemble::is_bridge(way) || way.tags.get("tunnel").is_some_and(|value| value != "no") || way.id & OWN != 0 {
            continue;
        }
        if !crate::lanes::style(&way.tags).is_some_and(|(_, kind, _)| matches!(kind, ROAD_MAJOR | ROAD_MINOR)) {
            continue;
        }
        let line: Vec<P> = way.geometry.iter().map(|at| frame.project(at.lat, at.lon)).collect();
        for (k, pair) in line.windows(2).enumerate() {
            let (a, b) = (pair[0], pair[1]);
            let d = [b[0] - a[0], b[1] - a[1]];
            let long = d[0] * d[0] + d[1] * d[1];
            let t = if long > 0.0 { (((at[0] - a[0]) * d[0] + (at[1] - a[1]) * d[1]) / long).clamp(0.0, 1.0) } else { 0.0 };
            let foot = [a[0] + d[0] * t, a[1] + d[1] * t];
            let off = (at[0] - foot[0]).hypot(at[1] - foot[1]);
            if off <= JOINS && best.as_ref().is_none_or(|(least, ..)| off < *least) {
                best = Some((off, index, k, foot));
            }
        }
    }
    let (_, index, k, foot) = best?;
    let geometry = &mut osm.ways[index].geometry;
    let near = |p: LatLon| {
        let [x, z] = frame.project(p.lat, p.lon);
        (x - foot[0]).hypot(z - foot[1]) < SAME
    };
    // A road's own point is where they meet, so both have the very same one.
    if let Some(own) = [k, k + 1].into_iter().find(|&i| near(geometry[i])) {
        return Some(frame.project(geometry[own].lat, geometry[own].lon));
    }
    geometry.insert(k + 1, place(frame, foot));
    Some(foot)
}

/// How far `at` is from the line from `a` to `b`, metres.
fn off_line(at: P, a: P, b: P) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let long = (d[0] * d[0] + d[1] * d[1]).max(1e-9);
    let t = (((at[0] - a[0]) * d[0] + (at[1] - a[1]) * d[1]) / long).clamp(0.0, 1.0);
    (at[0] - a[0] - d[0] * t).hypot(at[1] - a[1] - d[1] * t)
}

/// Takes the buildings of `osm` out of the way of a gate's road down `line`: those with any part within `GATE_CLEAR` metres of it.
fn open(osm: &mut Osm, frame: Frame, line: &[P]) -> usize {
    // A point of the walls every metre, so that a road through the middle of a long house finds it too.
    let walls = |way: &Way| -> Vec<P> {
        let ring: Vec<P> = way.geometry.iter().map(|at| frame.project(at.lat, at.lon)).collect();
        let steps = |a: P, b: P| ((a[0] - b[0]).hypot(a[1] - b[1]).ceil() as usize).max(1);
        ring.windows(2).flat_map(|pair| { let (a, b) = (pair[0], pair[1]); let n = steps(a, b); (0..=n).map(move |k| [a[0] + (b[0] - a[0]) * k as f64 / n as f64, a[1] + (b[1] - a[1]) * k as f64 / n as f64]) }).collect()
    };
    let before = osm.ways.len();
    osm.ways.retain(|way| {
        let building = way.id & OWN == 0 && way.tags.get("building").is_some_and(|value| value != "no");
        !building || walls(way).iter().all(|&at| line.windows(2).all(|pair| off_line(at, pair[0], pair[1]) > GATE_CLEAR))
    });
    before - osm.ways.len()
}

/// Puts the airfields' own grass, roads and buildings in `osm`: the service road, a road through each
/// gate to the public road, for which the buildings in its way go, and the buildings behind it. With how many went.
pub fn build(mut osm: Osm, fields: &[Field], asked: &[Asked], frame: Frame) -> Result<(Osm, usize)> {
    let mut id = OWN;
    let mut opened = 0;
    for (field, asked) in fields.iter().zip(asked) {
        let mut add = |osm: &mut Osm, tags: Tags, line: Vec<P>, stands: bool| {
            id += 1;
            if stands {
                osm.stood.insert(id);
            }
            osm.ways.push(Way { id, tags, geometry: line.into_iter().map(|at| place(frame, at)).collect() });
        };
        let closed = |mut ring: Vec<P>| {
            ring.push(ring[0]);
            ring
        };
        add(&mut osm, tags(&[("landuse", "grass")]), closed(outline(field)), false);
        let end = SITE[0] - 4.0;
        let mut along = vec![-end, end];
        for (number, gate) in asked.gates.iter().enumerate() {
            ensure!(!gate.is_empty(), "gate {number} of the airfield at {:?} has no points", asked.at);
            let mut line: Vec<P> = gate.iter().map(|&[lat, lon]| frame.project(lat, lon)).collect();
            let last = line.len() - 1;
            let Some(meets) = join(&mut osm, frame, line[last]) else {
                anyhow::bail!("gate {number} of the airfield at {:?} ends more than {JOINS} m from any road: {:?}", asked.at, gate[last]);
            };
            line[last] = meets;
            let u = (local(field, line[0])[0] as f32).clamp(-end, end);
            // One that leaves from about where the road ends leaves from its end.
            let u = along.iter().copied().find(|at| (at - u).abs() < 10.0).unwrap_or(u);
            along.push(u);
            line.insert(0, world(field, [u, SERVICE_ROAD]));
            opened += open(&mut osm, frame, &line);
            add(&mut osm, tags(&[("highway", "service"), ("surface", "asphalt")]), line, false);
        }
        along.sort_by(f32::total_cmp);
        along.dedup();
        add(&mut osm, tags(&[("highway", "service"), ("surface", "asphalt")]), along.into_iter().map(|u| world(field, [u, SERVICE_ROAD])).collect(), false);
        for building in &BUILDINGS {
            let [u, v] = building.at;
            let [long, deep] = building.size.map(|size| size / 2.0);
            let ring = [[-long, -deep], [long, -deep], [long, deep], [-long, deep]].map(|[du, dv]| world(field, [u + du, v + dv]));
            add(&mut osm, tags_of(building), closed(ring.to_vec()), true);
        }
    }
    Ok((osm, opened))
}

/// Lays the asphalt of `fields` on the finished ground, takes the trees, the crops and the stones off
/// their sites and fells the trees in the way of an aircraft coming in, and puts them in the world's
/// manifest. Returns how many trees were felled on the way in.
pub fn lay(built: &mut Built, fields: &[Field]) -> Result<usize> {
    let (half, tile) = (f64::from(built.manifest.half_extent) / 100.0, f64::from(built.manifest.tile_size) / 100.0);
    let mut felled = 0;
    for field in fields {
        for corner in outline(field) {
            let (col, row) = (((corner[0] + half) / tile).floor(), ((corner[1] + half) / tile).floor());
            ensure!(col >= 0.0 && row >= 0.0 && built.tiles.contains_key(&(col as u16, row as u16)), "the airfield at {:?} reaches off the world's tiles at {corner:?}", field.middle);
        }
        let base = crate::fuel::ground(built, field.middle.map(f64::from)).unwrap_or(0.0);
        let rings: Vec<Vec<P>> = asphalt().iter().map(|ring| ring.iter().map(|&at| world(field, at)).collect()).collect();
        crate::fuel::pave(built, &rings);
        for (&(col, row), tile_data) in built.tiles.iter_mut() {
            let before = tile_data.trees.len();
            let mut on_site = 0;
            tile_data.trees.retain(|tree| {
                let at = [f64::from(tree.x) / 100.0, f64::from(tree.z) / 100.0];
                if field.covers(at.map(|v| v as f32), tree.crown as f32 / 100.0) {
                    on_site += 1;
                    return false;
                }
                let top = f64::from(tree.base + tree.height) / 100.0 - base;
                top <= headroom(local(field, at))
            });
            felled += before - tile_data.trees.len() - on_site;
            let (x0, z0) = (-half + f64::from(col) * tile, -half + f64::from(row) * tile);
            for cells in [&mut tile_data.crops, &mut tile_data.stones] {
                let n = cells.len().isqrt();
                let cell = tile / n.max(1) as f64;
                for (k, value) in cells.iter_mut().enumerate() {
                    let at = [x0 + ((k % n) as f64 + 0.5) * cell, z0 + ((k / n) as f64 + 0.5) * cell];
                    if field.covers(at.map(|v| v as f32), 2.0) {
                        *value = CROP_NONE;
                    }
                }
            }
        }
        let cm = |metres: f64| (metres * 100.0).round() as i32;
        built.manifest.airfields.push(Airfield { at: field.middle.map(|v| cm(f64::from(v))), yaw: (field.yaw * 1000.0).round() as i16, base: cm(base) });
    }
    Ok(felled)
}

/// How tall what stands at `[u, v]` of a field may be, metres over the strips: under the way down to
/// either strip it must clear an aircraft's wheels, and anywhere else it may be any height.
fn headroom([u, v]: P) -> f64 {
    let end = f64::from(STRIP[0]) / 2.0;
    if [LANDING, TAKE_OFF].iter().all(|&strip| (v - f64::from(strip)).abs() > APPROACH_HALF) {
        return f64::INFINITY;
    }
    let before = -end - u;
    let past = u - end;
    if (0.0..APPROACH).contains(&before) {
        ((before + f64::from(TOUCHDOWN)) * GLIDE - UNDER_WHEELS).max(0.5)
    } else if (0.0..OVERRUN).contains(&past) {
        (past * GLIDE).max(0.5)
    } else {
        f64::INFINITY
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIELD: Field = Field { middle: [0.0, 0.0], yaw: 0.0, base: 0.0 };

    fn way(id: u64, pairs: &[(&str, &str)], line: &[P]) -> Way {
        Way { id, tags: tags(pairs), geometry: line.iter().map(|&at| place(Frame::default(), at)).collect() }
    }

    fn metres(way: &Way) -> Vec<[i32; 2]> {
        way.geometry.iter().map(|at| Frame::default().project(at.lat, at.lon).map(|v| v.round() as i32)).collect()
    }

    #[test]
    fn a_site_is_cleared_of_houses_and_what_crosses_it_is_cut_off_at_its_edges() {
        let osm = Osm {
            ways: vec![
                way(1, &[("building", "yes")], &[[90.0, 0.0], [120.0, 0.0], [120.0, 20.0], [90.0, 20.0], [90.0, 0.0]]),
                way(2, &[("building", "yes")], &[[190.0, 0.0], [200.0, 0.0], [200.0, 20.0], [190.0, 20.0], [190.0, 0.0]]),
                // Heading north, the site is 97 m to either side: a path across it from west to east.
                way(3, &[("highway", "path")], &[[-300.0, 10.0], [0.0, 10.0], [300.0, 10.0]]),
                way(4, &[("highway", "residential")], &[[150.0, -300.0], [150.0, 300.0]]),
                way(5, &[("landuse", "farmland")], &[[-300.0, -300.0], [300.0, -300.0], [300.0, 300.0], [-300.0, -300.0]]),
                way(6, &[("power", "line")], &[[0.0, 0.0], [0.0, 500.0]]),
            ],
            ..Default::default()
        };
        let (osm, counts) = clear(osm, &[FIELD], Frame::default());
        assert_eq!(counts, [1, 2]);
        let left: Vec<(u64, Vec<[i32; 2]>)> = osm.ways.iter().filter(|way| way.id != 5).map(|way| (way.id, metres(way))).collect();
        assert_eq!(left[0].0, 2);
        assert_eq!(left[1..], [(3, vec![[-300, 10], [-103, 10]]), (3, vec![[103, 10], [300, 10]]), (4, vec![[150, -300], [150, 300]]), (6, vec![[0, 460], [0, 500]])]);
    }

    #[test]
    fn a_gates_road_meets_the_public_road_at_a_point_they_share_and_no_house_stands_in_its_way() {
        let frame = Frame::default();
        let house = |id: u64, [x, z]: P| way(id, &[("building", "house")], &[[x, z], [x + 9.0, z], [x + 9.0, z + 14.0], [x, z + 14.0], [x, z]]);
        // One house stands right across the way to the street, and one beside it.
        let osm = Osm { ways: vec![way(1, &[("highway", "residential")], &[[160.0, -400.0], [160.0, 400.0]]), house(2, [135.0, -197.0]), house(3, [135.0, -180.0])], ..Default::default() };
        let at = |p: P| {
            let LatLon { lat, lon } = place(frame, p);
            [lat, lon]
        };
        let asked = Asked { at: [0.0, 0.0], bearing: 0.0, gates: vec![vec![at([110.0, -190.0]), at([155.0, -190.0])]] };
        let (osm, opened) = build(osm, &[FIELD], std::slice::from_ref(&asked), frame).unwrap();
        assert_eq!((opened, osm.ways.iter().any(|way| way.id == 2), osm.ways.iter().any(|way| way.id == 3)), (1, false, true));
        let street = osm.ways.iter().find(|way| way.id == 1).unwrap();
        assert_eq!(metres(street), [[160, -400], [160, -190], [160, 400]]);
        let gate = osm.ways.iter().find(|way| way.tags.get("highway").is_some_and(|value| value == "service")).unwrap();
        // From the service road's own end to that very point.
        assert_eq!(metres(gate), [[59, -196], [110, -190], [160, -190]]);
        assert_eq!(osm.stood.len(), BUILDINGS.len());
        // One that reaches no road says so.
        assert!(build(Osm::default(), &[FIELD], &[asked], frame).is_err());
    }

    #[test]
    fn a_tree_may_stand_beside_the_way_in_but_not_reach_up_into_it() {
        let landing = f64::from(LANDING);
        assert_eq!(headroom([-200.0, landing - 40.0]), f64::INFINITY);
        assert!(headroom([-200.0, landing]) < 2.0, "just before the strip");
        let far = headroom([-190.0 - 300.0, landing]);
        assert!((20.0..30.0).contains(&far), "{far}");
        assert_eq!(headroom([0.0, landing]), f64::INFINITY, "the site itself is cleared by `covers`");
    }
}
