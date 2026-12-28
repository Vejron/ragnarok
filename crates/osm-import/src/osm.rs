//! OpenStreetMap as the importer reads it: one read of a box that serves every pass (buildings and
//! roads, water, golf, lifts, ski tracks), from a local Geofabrik extract (`pbf`) when one covers the
//! box and from Overpass (`overpass`) when none does.
//!
//! What is read is the union of what the passes want (`wants_way`, `wants_relation`, `wants_node`).
//! Each pass then takes its own view of it, with the same tag filter its own Overpass query once had,
//! so a world comes out the same whichever source served it.

use anyhow::Result;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
pub struct LatLon {
    pub lat: f64,
    pub lon: f64,
}

pub type Tags = HashMap<String, String>;

/// An OSM way with its inline geometry.
#[derive(Clone, Debug)]
pub struct Way {
    pub id: u64,
    pub tags: Tags,
    pub geometry: Vec<LatLon>,
}

/// A multipolygon relation: its tags and its member ways, outer and inner, not yet joined into rings.
#[derive(Clone, Debug)]
pub struct Area {
    pub id: u64,
    pub tags: Tags,
    pub outer: Vec<Vec<LatLon>>,
    pub inner: Vec<Vec<LatLon>>,
}

/// The buildings, highways, railways and ground cover of a box: what `assemble` builds the world from.
#[derive(Debug, Default)]
pub struct Osm {
    pub ways: Vec<Way>,
    pub areas: Vec<Area>,
    /// The shops, police stations and the like mapped as nodes (`is_poi`): what the building each lies in is.
    pub pois: Vec<Node>,
    /// The yards inside a building that is mapped as a multipolygon, by the id of its way in `ways`:
    /// each a closed ring, open to the sky.
    pub yards: HashMap<u64, Vec<Vec<LatLon>>>,
    /// The ids of the buildings the importer stands itself (`airfield`): no laser has seen them, so their
    /// roofs are what their tags say.
    pub stood: HashSet<u64>,
}

/// Set in the id of a way of `Osm::ways` that is the outline of a building relation, over the
/// relation's own id: no way of OpenStreetMap has an id this high, so it is never another way's.
pub const FROM_RELATION: u64 = 1 << 62;

/// A way that is a member of a relation, with its role and geometry.
#[derive(Clone, Debug)]
pub struct Member {
    pub way: u64,
    pub role: String,
    pub geometry: Vec<LatLon>,
}

/// A relation and its member ways. Node and relation members are not kept: no pass reads them.
#[derive(Clone, Debug)]
pub struct Relation {
    pub id: u64,
    pub tags: Tags,
    pub members: Vec<Member>,
}

/// A tagged node.
#[derive(Clone, Debug)]
pub struct Node {
    pub id: u64,
    pub tags: Tags,
    pub at: LatLon,
}

/// Everything any pass wants in a box, each element once.
#[derive(Clone, Debug, Default)]
pub struct Data {
    pub ways: Vec<Way>,
    pub relations: Vec<Relation>,
    pub nodes: Vec<Node>,
}

impl Data {
    /// Adds `other`'s elements that are not here yet. A way or relation that crosses the border of
    /// two pieces comes back from both.
    pub fn merge(&mut self, other: Data, seen: &mut Seen) {
        self.ways.extend(other.ways.into_iter().filter(|way| seen.ways.insert(way.id)));
        self.relations.extend(other.relations.into_iter().filter(|relation| seen.relations.insert(relation.id)));
        self.nodes.extend(other.nodes.into_iter().filter(|node| seen.nodes.insert(node.id)));
    }

    /// Sorts each type by id, the order Overpass answers in.
    pub fn sort(&mut self) {
        self.ways.sort_unstable_by_key(|way| way.id);
        self.relations.sort_unstable_by_key(|relation| relation.id);
        self.nodes.sort_unstable_by_key(|node| node.id);
    }

    /// The buildings, highways, railways and ground cover, as `assemble` takes them: the ways the main
    /// query asked for, multipolygons of cover, and each building mapped as a multipolygon as a way
    /// of its outline with the relation's tags (`FROM_RELATION`) and its yards in `Osm::yards`.
    pub fn main(&self) -> Osm {
        let blocks: Vec<&Relation> = self.relations.iter().filter(|relation| is_building_area(&relation.tags)).collect();
        // A block's outline is often tagged as a building too: it is the one building, read from the relation.
        let outlines: HashSet<u64> = blocks.iter().flat_map(|relation| relation.members.iter().filter(|member| member.role != "inner").map(|member| member.way)).collect();
        let mut ways: Vec<Way> = self.ways.iter().filter(|way| is_main_way(&way.tags) && !(tag(&way.tags, "building").is_some() && outlines.contains(&way.id))).cloned().collect();
        let mut yards = HashMap::new();
        let flat = |ring: &[LatLon]| -> Vec<[f64; 2]> { ring.iter().map(|p| [p.lon, p.lat]).collect() };
        for relation in blocks {
            let part = |inner: bool| crate::assemble::join_rings(relation.members.iter().filter(|member| (member.role == "inner") == inner && member.geometry.len() >= 2).map(|member| member.geometry.clone()).collect());
            let (outer, inner) = (part(false), part(true));
            for (k, ring) in outer.iter().enumerate() {
                // A relation of several outlines is several buildings, each with the yards that lie in it.
                let id = FROM_RELATION | relation.id.wrapping_add((k as u64) << 48);
                let around = flat(ring);
                let inside: Vec<Vec<LatLon>> = inner.iter().filter(|yard| crate::assemble::point_in_polygon([yard[0].lon, yard[0].lat], &around)).map(|yard| yard.iter().chain(yard.first()).copied().collect()).collect();
                if !inside.is_empty() {
                    yards.insert(id, inside);
                }
                ways.push(Way { id, tags: relation.tags.clone(), geometry: ring.iter().chain(ring.first()).copied().collect() });
            }
        }
        let areas = self
            .relations
            .iter()
            .filter(|relation| is_cover_area(&relation.tags))
            .map(|relation| {
                let (mut outer, mut inner) = (Vec::new(), Vec::new());
                for member in relation.members.iter().filter(|member| member.geometry.len() >= 2) {
                    if member.role == "inner" { inner.push(member.geometry.clone()) } else { outer.push(member.geometry.clone()) }
                }
                Area { id: relation.id, tags: relation.tags.clone(), outer, inner }
            })
            .collect();
        Osm { ways, areas, pois: self.nodes.iter().filter(|node| is_poi(&node.tags)).cloned().collect(), yards, stood: HashSet::new() }
    }
}

/// The ids already taken, by type, for `Data::merge`.
#[derive(Debug, Default)]
pub struct Seen {
    ways: HashSet<u64>,
    relations: HashSet<u64>,
    nodes: HashSet<u64>,
}

/// Tags to test: an element's own map, or the borrowed pairs the extract's reader holds.
pub trait Lookup {
    fn tag(&self, key: &str) -> Option<&str>;
}

impl Lookup for Tags {
    fn tag(&self, key: &str) -> Option<&str> {
        self.get(key).map(String::as_str)
    }
}

impl Lookup for [(&str, &str)] {
    fn tag(&self, key: &str) -> Option<&str> {
        self.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
    }
}

fn tag<'a, T: Lookup + ?Sized>(tags: &'a T, key: &str) -> Option<&'a str> {
    tags.tag(key)
}

/// A graveyard: a cemetery, or the churchyard round a church. Tombstones are stood in it (`graves`).
pub fn is_graveyard<T: Lookup + ?Sized>(tags: &T) -> bool {
    tag(tags, "landuse") == Some("cemetery") || tag(tags, "amenity") == Some("grave_yard")
}

/// Ground cover: `landuse=*`, some `natural` and some `leisure`, a churchyard and a car park. The main query's `COVER_FILTERS`.
fn is_cover<T: Lookup + ?Sized>(tags: &T) -> bool {
    tag(tags, "landuse").is_some()
        || matches!(tag(tags, "natural"), Some("wood" | "scrub" | "grassland" | "heath" | "wetland" | "sand" | "beach" | "bare_rock"))
        || matches!(tag(tags, "leisure"), Some("park" | "garden" | "pitch" | "playground" | "golf_course" | "recreation_ground"))
        || matches!(tag(tags, "amenity"), Some("grave_yard" | "parking"))
}

/// A way of the main query: a building, a highway, a railway, cover, a fence, a wall or a power line.
pub fn is_main_way<T: Lookup + ?Sized>(tags: &T) -> bool {
    tag(tags, "building").is_some() || tag(tags, "highway").is_some() || tag(tags, "railway").is_some() || is_cover(tags) || line_kind(tags).is_some()
}

/// How tall a fence must be to be a game fence, and a wall to be a high wall, metres.
const BARRIER_HIGH: f64 = 1.8;

/// The `LINE_*` a way is drawn as, if it is a fence, a wall or a power line: `barrier=fence` is a wire
/// fence, or a game fence when `fence_type=game` or it is at least `BARRIER_HIGH` tall; `barrier=wall`
/// is a low stone wall, or a high one when it is that tall, as a `barrier=city_wall` always is;
/// `power=minor_line` is wooden poles and `power=line` steel pylons. A `barrier=retaining_wall` holds
/// earth back and is no wall standing on its own.
pub fn line_kind<T: Lookup + ?Sized>(tags: &T) -> Option<u8> {
    use shared::world::{LINE_FENCE, LINE_FENCE_HIGH, LINE_POWER, LINE_POWER_MAJOR, LINE_WALL, LINE_WALL_HIGH};
    // `height` is metres, written "2", "2 m" or "1.8m".
    let tall = || tag(tags, "height").and_then(|value| value.trim_end_matches(|c: char| c == 'm' || c.is_whitespace()).parse::<f64>().ok()).is_some_and(|height| height >= BARRIER_HIGH);
    match (tag(tags, "barrier"), tag(tags, "power")) {
        (Some("fence"), _) => Some(if tag(tags, "fence_type") == Some("game") || tall() { LINE_FENCE_HIGH } else { LINE_FENCE }),
        (Some("city_wall"), _) => Some(LINE_WALL_HIGH),
        (Some("wall"), _) => Some(if tall() { LINE_WALL_HIGH } else { LINE_WALL }),
        (_, Some("minor_line")) => Some(LINE_POWER),
        (_, Some("line")) => Some(LINE_POWER_MAJOR),
        _ => None,
    }
}

/// A relation of the main query: a multipolygon of cover.
pub fn is_cover_area<T: Lookup + ?Sized>(tags: &T) -> bool {
    tag(tags, "type") == Some("multipolygon") && is_cover(tags)
}

/// A relation of the main query that is a building: a multipolygon tagged `building`, as a block
/// round a yard is mapped.
pub fn is_building_area<T: Lookup + ?Sized>(tags: &T) -> bool {
    tag(tags, "type") == Some("multipolygon") && tag(tags, "building").is_some()
}

/// A lake, a river's polygon or a reservoir, as a way or a relation.
pub fn is_water_body<T: Lookup + ?Sized>(tags: &T) -> bool {
    tag(tags, "natural") == Some("water") || tag(tags, "waterway") == Some("riverbank") || tag(tags, "landuse") == Some("reservoir")
}

/// A way of the water query: a body, a stream's centre line or the coast.
pub fn is_water_way<T: Lookup + ?Sized>(tags: &T) -> bool {
    is_water_body(tags) || matches!(tag(tags, "waterway"), Some("river" | "stream" | "canal")) || tag(tags, "natural") == Some("coastline")
}

/// A way of the golf query: anything tagged `golf`.
pub fn is_golf_way<T: Lookup + ?Sized>(tags: &T) -> bool {
    tag(tags, "golf").is_some()
}

/// A node of the golf query: a pin.
pub fn is_golf_node<T: Lookup + ?Sized>(tags: &T) -> bool {
    tag(tags, "golf") == Some("pin")
}

/// A way of the disc golf query: a hole's line from its tee to its basket.
pub fn is_disc_golf_way<T: Lookup + ?Sized>(tags: &T) -> bool {
    tag(tags, "disc_golf") == Some("hole")
}

/// A node of the disc golf query: a tee, a basket, or where a course is.
pub fn is_disc_golf_node<T: Lookup + ?Sized>(tags: &T) -> bool {
    matches!(tag(tags, "disc_golf"), Some("tee" | "basket")) || tag(tags, "leisure") == Some("disc_golf_course")
}

/// A node of the bus query: a bus stop.
pub fn is_bus_stop<T: Lookup + ?Sized>(tags: &T) -> bool {
    tag(tags, "highway") == Some("bus_stop")
}

/// A node of the main query: a hotel, a shop, a place of trade, a public building or a fire station, mapped
/// as a point inside its building (`classify::by_use`).
pub fn is_poi<T: Lookup + ?Sized>(tags: &T) -> bool {
    crate::classify::by_use(tags).is_some()
}

/// The `aerialway` values that are lifts a skier rides: not stations, pylons, goods lines or zip lines.
pub const LIFTS: [&str; 10] = ["chair_lift", "mixed_lift", "drag_lift", "t-bar", "j-bar", "platter", "rope_tow", "gondola", "cable_car", "magic_carpet"];

/// A way of the lifts query.
pub fn is_lift<T: Lookup + ?Sized>(tags: &T) -> bool {
    tag(tags, "aerialway").is_some_and(|value| LIFTS.contains(&value))
}

/// A cross-country ski track, as a way or a relation (`piste:type` containing "nordic").
pub fn is_nordic<T: Lookup + ?Sized>(tags: &T) -> bool {
    tag(tags, "piste:type").is_some_and(|value| value.contains("nordic"))
}

/// A relation of the ski query: a nordic piste or a ski route.
pub fn is_ski_relation<T: Lookup + ?Sized>(tags: &T) -> bool {
    is_nordic(tags) || tag(tags, "route") == Some("ski")
}

/// Whether any pass wants this way.
pub fn wants_way<T: Lookup + ?Sized>(tags: &T) -> bool {
    is_main_way(tags) || is_water_way(tags) || is_golf_way(tags) || is_disc_golf_way(tags) || is_lift(tags) || is_nordic(tags) || crate::fuel::is_fuel(tags)
}

/// Whether any pass wants this relation.
pub fn wants_relation<T: Lookup + ?Sized>(tags: &T) -> bool {
    is_cover_area(tags) || is_building_area(tags) || is_water_body(tags) || is_ski_relation(tags)
}

/// Whether any pass wants this node.
pub fn wants_node<T: Lookup + ?Sized>(tags: &T) -> bool {
    is_golf_node(tags) || is_disc_golf_node(tags) || is_bus_stop(tags) || is_poi(tags)
}

/// Reads everything any pass wants in each of `pieces` (`[south, west, north, east]`): from a local
/// extract when one covers them all, else from Overpass, piece by piece (each cached on its own).
pub fn load(pieces: &[[f64; 4]], endpoints: &[String], retries: usize, pause: u64) -> Result<Data> {
    if let Some(index) = crate::pbf::Index::covering(pieces) {
        eprintln!("osm: local extract {} of {}", index.name(), index.date());
        return index.read(pieces);
    }
    eprintln!("osm: Overpass (no local extract covers the world; `--fetch-osm sweden` makes one)");
    crate::overpass::fetch_pieces(endpoints, pieces, retries, pause)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tags(pairs: &[(&str, &str)]) -> Tags {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn the_main_view_keeps_what_the_main_query_asked_for() {
        let way = |id, pairs: &[(&str, &str)]| Way { id, tags: tags(pairs), geometry: vec![LatLon { lat: 0.0, lon: 0.0 }; 2] };
        let member = |role: &str| Member { way: 9, role: role.into(), geometry: vec![LatLon { lat: 0.0, lon: 0.0 }; 2] };
        let data = Data {
            ways: vec![way(1, &[("building", "yes")]), way(2, &[("golf", "green")]), way(3, &[("natural", "wood")]), way(4, &[("natural", "water")])],
            relations: vec![
                Relation { id: 5, tags: tags(&[("type", "multipolygon"), ("landuse", "forest")]), members: vec![member("outer"), member("inner")] },
                Relation { id: 6, tags: tags(&[("type", "multipolygon"), ("natural", "water")]), members: vec![member("outer")] },
            ],
            nodes: [(7, ("shop", "bakery")), (8, ("highway", "bus_stop")), (9, ("amenity", "police"))].into_iter().map(|(id, pair)| Node { id, tags: tags(&[pair]), at: LatLon { lat: 0.0, lon: 0.0 } }).collect(),
        };
        let osm = data.main();
        assert_eq!(osm.pois.iter().map(|n| n.id).collect::<Vec<_>>(), [7, 9], "the shop and the police, not the bus stop");
        assert_eq!(osm.ways.iter().map(|w| w.id).collect::<Vec<_>>(), [1, 3]);
        assert_eq!(osm.areas.len(), 1);
        assert_eq!((osm.areas[0].outer.len(), osm.areas[0].inner.len()), (1, 1));
    }

    /// A square of side `side` degrees with its south-west corner at `(at, at)`, closed.
    fn square(at: f64, side: f64) -> Vec<LatLon> {
        [[0.0, 0.0], [0.0, side], [side, side], [side, 0.0], [0.0, 0.0]].iter().map(|p| LatLon { lat: at + p[0], lon: at + p[1] }).collect()
    }

    #[test]
    fn a_building_relation_is_read_with_its_courtyard() {
        // The outline in two ways that meet end to end, and one yard inside it.
        let ring = square(0.0, 0.01);
        let member = |way, role: &str, geometry: &[LatLon]| Member { way, role: role.into(), geometry: geometry.to_vec() };
        let block = Relation { id: 40, tags: tags(&[("type", "multipolygon"), ("building", "apartments")]), members: vec![member(1, "outer", &ring[..3]), member(2, "outer", &ring[2..]), member(3, "inner", &square(0.004, 0.002))] };
        let osm = Data { relations: vec![block], ..Default::default() }.main();
        assert_eq!(osm.ways.len(), 1, "the block is one building");
        let way = &osm.ways[0];
        assert_eq!(way.tags.get("building").map(String::as_str), Some("apartments"));
        assert_eq!((way.geometry.len(), way.geometry.first() == way.geometry.last()), (5, true), "its outline is a closed ring");
        assert!(way.id & FROM_RELATION != 0);
        let yards = &osm.yards[&way.id];
        assert_eq!((yards.len(), yards[0].len()), (1, 5));
        assert!(wants_relation(&tags(&[("type", "multipolygon"), ("building", "yes")])), "the extract keeps it");
        assert!(crate::overpass::query([0.0; 4]).contains(r#"relation[type=multipolygon]["building"]"#), "and the query asks for it");
    }

    #[test]
    fn a_tagged_outer_way_of_a_relation_is_one_building() {
        let member = |way, role: &str, geometry: Vec<LatLon>| Member { way, role: role.into(), geometry };
        // The yard is a building of its own too, as a glazed court is mapped: that one stays.
        let ways = vec![Way { id: 1, tags: tags(&[("building", "yes")]), geometry: square(0.0, 0.01) }, Way { id: 3, tags: tags(&[("building", "roof")]), geometry: square(0.004, 0.002) }, Way { id: 4, tags: tags(&[("building", "yes")]), geometry: square(0.02, 0.01) }];
        let block = Relation { id: 40, tags: tags(&[("type", "multipolygon"), ("building", "yes")]), members: vec![member(1, "outer", square(0.0, 0.01)), member(3, "inner", square(0.004, 0.002))] };
        let osm = Data { ways, relations: vec![block], ..Default::default() }.main();
        let mut ids: Vec<u64> = osm.ways.iter().map(|way| way.id & !FROM_RELATION).collect();
        ids.sort_unstable();
        assert_eq!(ids, [3, 4, 40], "the outline is read once, from the relation");
        assert_eq!(osm.yards.len(), 1);
    }

    #[test]
    fn a_relation_of_two_outlines_is_two_buildings_each_with_its_own_yard() {
        let member = |way, role: &str, geometry: Vec<LatLon>| Member { way, role: role.into(), geometry };
        let block = Relation { id: 40, tags: tags(&[("type", "multipolygon"), ("building", "yes")]), members: vec![member(1, "outer", square(0.0, 0.01)), member(2, "outer", square(0.02, 0.01)), member(3, "inner", square(0.024, 0.002))] };
        let osm = Data { relations: vec![block], ..Default::default() }.main();
        assert_eq!(osm.ways.len(), 2);
        assert_eq!(osm.yards.len(), 1);
        let with_yard = osm.ways.iter().find(|way| osm.yards.contains_key(&way.id)).unwrap();
        assert!(with_yard.geometry[0].lat >= 0.02, "the yard is in the outline it lies in");
    }

    #[test]
    fn fences_walls_and_power_lines_are_read_from_their_tags() {
        use shared::world::{LINE_FENCE, LINE_FENCE_HIGH, LINE_POWER, LINE_POWER_MAJOR, LINE_WALL, LINE_WALL_HIGH};
        let kind = |pairs: &[(&str, &str)]| line_kind(&tags(pairs));
        assert_eq!(kind(&[("barrier", "fence")]), Some(LINE_FENCE));
        assert_eq!(kind(&[("barrier", "fence"), ("height", "1.2 m")]), Some(LINE_FENCE));
        assert_eq!(kind(&[("barrier", "fence"), ("height", "2m")]), Some(LINE_FENCE_HIGH));
        assert_eq!(kind(&[("barrier", "fence"), ("fence_type", "game")]), Some(LINE_FENCE_HIGH));
        assert_eq!(kind(&[("power", "minor_line")]), Some(LINE_POWER));
        assert_eq!(kind(&[("power", "line")]), Some(LINE_POWER_MAJOR));
        assert_eq!(kind(&[("barrier", "wall")]), Some(LINE_WALL));
        assert_eq!(kind(&[("barrier", "wall"), ("height", "2")]), Some(LINE_WALL_HIGH));
        assert_eq!(kind(&[("barrier", "city_wall")]), Some(LINE_WALL_HIGH));
        assert_eq!(kind(&[("barrier", "retaining_wall")]), None, "it holds earth back");
        assert_eq!(kind(&[("power", "cable")]), None, "a buried cable");
        assert!(is_main_way(&tags(&[("barrier", "fence")])), "the main view keeps fences");
    }

    #[test]
    fn a_cemetery_and_a_churchyard_are_read_from_their_tags() {
        assert!(is_graveyard(&tags(&[("landuse", "cemetery")])));
        assert!(is_graveyard(&tags(&[("amenity", "grave_yard")])));
        assert!(!is_graveyard(&tags(&[("landuse", "grass")])));
        assert!(!is_graveyard(&tags(&[("amenity", "place_of_worship")])));
        assert!(is_main_way(&tags(&[("amenity", "grave_yard")])), "the main view keeps a churchyard");
        assert!(is_cover_area(&tags(&[("type", "multipolygon"), ("amenity", "grave_yard")])));
        assert!(crate::overpass::query([0.0; 4]).contains(r#"way[amenity=grave_yard]"#), "and the query asks for it");
    }

    #[test]
    fn a_car_park_is_kept_as_a_way_and_as_a_relation_and_asked_for() {
        assert!(is_main_way(&tags(&[("amenity", "parking")])), "the main view keeps a car park");
        assert!(is_cover_area(&tags(&[("type", "multipolygon"), ("amenity", "parking")])));
        assert!(!is_main_way(&tags(&[("amenity", "bench")])));
        let query = crate::overpass::query([0.0; 4]);
        assert!(query.contains("way[amenity=parking]") && query.contains("relation[type=multipolygon][amenity=parking]"), "and the query asks for both");
    }
}
