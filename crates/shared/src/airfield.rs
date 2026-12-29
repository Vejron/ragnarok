//! A military airfield (GAME-MODES.md#the-front): two strips side by side, one to take off from and one
//! to land on, a taxiway beside them, an apron with a stand for each aircraft, room for an army's
//! vehicles at either end of it, and behind a service road hangars, a tower, a headquarters and barracks.
//!
//! Every airfield has the same layout in its own frame (`Field`): `u` runs along the strips, the way
//! aircraft take off and land, and `v` to the right of that. The importer levels the ground, lays the
//! asphalt (`asphalt`) and stands the buildings by it; the server's pilots taxi by it and its staff
//! park their army by it; the client draws what is painted and what stands about on it (`fittings`).
//!
//! Aircraft go round it one way, so that they never meet: off the stand to the taxiway, along it to
//! the end of the strips and onto the strip to take off from; and off the other strip half way along
//! it, across the first to the taxiway, and round behind the stands into their own from the back. The
//! transport plane, too wide for that, stands by itself in line with the first link: out it rolls straight
//! across the taxiway to the strip, and home it comes nose first.

use crate::consts::{KIND_CARGO_PLANE, KIND_HUEY, KIND_PE2, KIND_PLANE, KIND_SPITFIRE};
use crate::world::Airfield;

/// Half the site, along the strips and across them, metres: the ground in it is level and cleared.
pub const SITE: [f32; 2] = [200.0, 97.0];
/// How long and how wide a strip is, metres.
pub const STRIP: [f32; 2] = [380.0, 22.0];
/// How far right of the field's middle the middle line of the strip aircraft land on is, metres, of the
/// strip they take off from, and of the taxiway.
pub const LANDING: f32 = -75.0;
pub const TAKE_OFF: f32 = -33.0;
pub const TAXIWAY: f32 = 1.0;
/// How wide the taxiway and the links to the strips are, metres.
pub const TAXIWAY_WIDTH: f32 = 10.0;
/// Where the links from the taxiway to the strips are, metres along: at either end, and half way for
/// those who have landed.
pub const LINKS: [f32; 3] = [-185.0, 0.0, 185.0];
/// The apron, from and to: metres along, and across, from the taxiway back to the service road.
pub const APRON: [[f32; 2]; 2] = [[-112.0, 92.0], [6.0, 59.0]];
/// How far right the aircraft stand, their noses to the taxiway, and how far right the way in behind them is, metres.
pub const STANDS_AT: f32 = 20.0;
pub const WAY_IN: f32 = 46.0;
/// Where along the taxiway that way in turns off, metres.
pub const WAY_IN_FROM: f32 = -100.0;
/// How far right the service road runs, metres: the buildings' doors are towards it.
pub const SERVICE_ROAD: f32 = 59.0;
/// The car parks at either end of the apron, from and to: metres along, and across.
pub const CAR_PARKS: [[[f32; 2]; 2]; 2] = [[[-198.0, -116.0], [11.0, 59.0]], [[96.0, 198.0], [11.0, 59.0]]];
/// How far past the start of its strip an aircraft landing aims to touch down, metres: two broad white
/// marks are painted there.
pub const TOUCHDOWN: f32 = 60.0;
/// The middle of what is to be held to hold the airfield, metres along and across: among the apron, the
/// headquarters and the barracks.
pub const HEART: [f32; 2] = [10.0, 40.0];

/// Where the transport plane stands, in the first of the car parks, metres along and across: far enough back for a wing on the
/// taxiway to pass its nose. How much room it needs round its middle there, metres along and across.
pub const TRANSPORT_AT: [f32; 2] = [LINKS[0], 29.0];
pub const TRANSPORT_ROOM: [f32; 2] = [15.0, 16.0];

/// Where an aircraft stands: its `KIND_*`, and metres along and across.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stand {
    pub kind: u8,
    pub at: [f32; 2],
}

/// The stands on the apron: four Camels, two Pe-2s, a Spitfire, and the helicopter's pad; and that of the transport plane.
pub const STANDS: [Stand; 9] = [
    Stand { kind: KIND_PLANE, at: [-82.0, STANDS_AT] },
    Stand { kind: KIND_PLANE, at: [-66.0, STANDS_AT] },
    Stand { kind: KIND_PLANE, at: [-50.0, STANDS_AT] },
    Stand { kind: KIND_PLANE, at: [-34.0, STANDS_AT] },
    Stand { kind: KIND_PE2, at: [-6.0, STANDS_AT] },
    Stand { kind: KIND_PE2, at: [16.0, STANDS_AT] },
    Stand { kind: KIND_SPITFIRE, at: [42.0, STANDS_AT] },
    Stand { kind: KIND_HUEY, at: [72.0, STANDS_AT] },
    Stand { kind: KIND_CARGO_PLANE, at: TRANSPORT_AT },
];

/// What a building of an airfield is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum House {
    Hangar,
    Tower,
    Headquarters,
    Barracks,
    Mess,
}

/// A building of an airfield: its middle, metres along and across, and how long and how deep it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Building {
    pub house: House,
    pub at: [f32; 2],
    pub size: [f32; 2],
}

/// The buildings behind the service road.
pub const BUILDINGS: [Building; 9] = [
    Building { house: House::Hangar, at: [-78.0, 76.0], size: [28.0, 20.0] },
    Building { house: House::Hangar, at: [-42.0, 76.0], size: [28.0, 20.0] },
    Building { house: House::Tower, at: [-14.0, 70.0], size: [8.0, 8.0] },
    Building { house: House::Headquarters, at: [10.0, 73.0], size: [22.0, 12.0] },
    Building { house: House::Barracks, at: [48.0, 71.0], size: [34.0, 10.0] },
    Building { house: House::Barracks, at: [92.0, 71.0], size: [34.0, 10.0] },
    Building { house: House::Barracks, at: [48.0, 88.0], size: [34.0, 10.0] },
    Building { house: House::Barracks, at: [92.0, 88.0], size: [34.0, 10.0] },
    Building { house: House::Mess, at: [136.0, 74.0], size: [24.0, 14.0] },
];

/// The asphalt: the strips, the links, the taxiway and the apron as one outline with the grass between
/// them cut out of it, and the car parks. Rings of points of the field, metres, filled even-odd.
pub fn asphalt() -> Vec<Vec<[f32; 2]>> {
    let rect = |[u0, u1]: [f32; 2], [v0, v1]: [f32; 2]| vec![[u0, v0], [u1, v0], [u1, v1], [u0, v1]];
    let (end, edge, half) = (STRIP[0] / 2.0, STRIP[1] / 2.0, TAXIWAY_WIDTH / 2.0);
    let [[from, to], [near, back]] = APRON;
    let mut rings = vec![vec![[-end, LANDING - edge], [end, LANDING - edge], [end, near], [to, near], [to, back], [from, back], [from, near], [-end, near]]];
    for pair in LINKS.windows(2) {
        let along = [pair[0] + half, pair[1] - half];
        rings.push(rect(along, [LANDING + edge, TAKE_OFF - edge]));
        rings.push(rect(along, [TAKE_OFF + edge, TAXIWAY - half]));
    }
    rings.extend(CAR_PARKS.map(|[along, across]| rect(along, across)));
    rings
}

/// The way an aircraft taxies from its `stand` to where it takes off from, its nose down the strip: points of the
/// field, metres.
pub fn way_out(stand: [f32; 2]) -> Vec<[f32; 2]> {
    let mut way = vec![stand];
    if stand != TRANSPORT_AT {
        way.extend([[stand[0], TAXIWAY], [LINKS[0], TAXIWAY]]);
    }
    way.extend([[LINKS[0], TAKE_OFF], [LINKS[0] + 30.0, TAKE_OFF]]);
    way
}

/// The way it taxies to that stand from the strip it has landed on, which it leaves by the link `link` metres along.
pub fn way_in(link: f32, stand: [f32; 2]) -> Vec<[f32; 2]> {
    let mut way = vec![[link, LANDING], [link, TAXIWAY]];
    if stand == TRANSPORT_AT {
        way.push([stand[0], TAXIWAY]);
    } else {
        way.extend([[WAY_IN_FROM, TAXIWAY], [WAY_IN_FROM, WAY_IN], [stand[0], WAY_IN]]);
    }
    way.push(stand);
    way
}

/// How far apart the places in the car parks are, metres along and across: room for a tank and its turn out.
const PLACE: [f32; 2] = [13.5, 21.0];
/// How far the places are kept from the middle of the service road, metres.
const PLACE_CLEAR: f32 = 5.0;

/// The places in the car parks, metres along and across, those nearest the apron first: each for one
/// vehicle, its nose to the service road, clear of the transport plane.
pub fn places() -> Vec<[f32; 2]> {
    let mut places: Vec<[f32; 2]> = CAR_PARKS
        .iter()
        .flat_map(|&[[from, to], [near, far]]| {
            let far = far - PLACE_CLEAR;
            let across = ((far - near) / PLACE[1]) as usize;
            let along = ((to - from) / PLACE[0]) as usize;
            (0..along).flat_map(move |i| (0..across).map(move |j| [from + PLACE[0] * (i as f32 + 0.5), far - PLACE[1] * (j as f32 + 0.5)]))
        })
        .filter(|at: &[f32; 2]| (0..2).any(|i| (at[i] - TRANSPORT_AT[i]).abs() > TRANSPORT_ROOM[i]))
        .collect();
    places.sort_by(|a, b| a[0].abs().total_cmp(&b[0].abs()));
    places
}

/// An airfield's frame: where its own `[u, v]` lies in the world, metres, and its height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Field {
    pub middle: [f32; 2],
    /// The heading along the strips, as a vehicle's: radians, 0 towards -Z and positive to the left.
    pub yaw: f32,
    pub base: f32,
}

impl Field {
    pub fn of(airfield: &Airfield) -> Self {
        Field { middle: airfield.at.map(|v| v as f32 / 100.0), yaw: f32::from(airfield.yaw) / 1000.0, base: airfield.base as f32 / 100.0 }
    }

    /// The way aircraft take off and land, a unit vector across the ground.
    pub fn along(&self) -> [f32; 2] {
        [-self.yaw.sin(), -self.yaw.cos()]
    }

    /// The point `[u, v]` of the field in the world, metres.
    pub fn world(&self, [u, v]: [f32; 2]) -> [f32; 2] {
        let [ax, az] = self.along();
        [self.middle[0] + ax * u - az * v, self.middle[1] + az * u + ax * v]
    }

    /// The world's point `(x, z)` in the field's frame, metres.
    pub fn local(&self, [x, z]: [f32; 2]) -> [f32; 2] {
        let [ax, az] = self.along();
        let (dx, dz) = (x - self.middle[0], z - self.middle[1]);
        [dx * ax + dz * az, dz * ax - dx * az]
    }

    /// Whether the world's point `(x, z)` is on the site, or within `margin` metres of it.
    pub fn covers(&self, at: [f32; 2], margin: f32) -> bool {
        let [u, v] = self.local(at);
        u.abs() <= SITE[0] + margin && v.abs() <= SITE[1] + margin
    }

    /// Whether the world's point `(x, z)` is where aircraft roll, from the landing strip to the service road, or within
    /// `margin` metres of it. Blasts leave no holes there.
    pub fn rolled_on(&self, at: [f32; 2], margin: f32) -> bool {
        let [u, v] = self.local(at);
        u.abs() <= SITE[0] + margin && (LANDING - STRIP[1] / 2.0 - margin..=SERVICE_ROAD + margin).contains(&v)
    }

    /// Whether the world's point `(x, z)` is on the apron or where the transport plane stands, where aircraft are seen to.
    pub fn on_apron(&self, at: [f32; 2]) -> bool {
        let at = self.local(at);
        let ([[from, to], [near, far]], [u, v]) = (APRON, at);
        (from..=to).contains(&u) && (near..=far).contains(&v) || (0..2).all(|i| (at[i] - TRANSPORT_AT[i]).abs() < TRANSPORT_ROOM[i])
    }
}

/// What a fitting of an airfield is made of (`Fitting::look`): white paint on the asphalt, the yellow
/// line aircraft taxi by, a pole's steel, a windsock's red and white, and a lamp, which is lit by night:
/// white along a strip, green where it is landed on and red where it ends.
pub const LOOK_WHITE: u8 = 0;
pub const LOOK_YELLOW: u8 = 1;
pub const LOOK_STEEL: u8 = 2;
pub const LOOK_RED: u8 = 3;
pub const LOOK_LAMP: u8 = 4;
pub const LOOK_LAMP_GREEN: u8 = 5;
pub const LOOK_LAMP_RED: u8 = 6;

/// The colour of each `LOOK_*`, by its number, sRGB `0xrrggbb`: white and yellow paint, steel, the
/// windsock's red, and the lamps' white, green and red.
pub const COLOURS: [u32; 7] = [0xd6d5cc, 0xd9a520, 0x8a9196, 0xc53a24, 0xfff0d0, 0x3dff7a, 0xff4030];

/// Something painted on an airfield or standing about on it, which nothing bumps into: a box, its
/// middle metres along, up from the ground and across, and half its size the same way round.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fitting {
    pub at: [f32; 3],
    pub half: [f32; 3],
    pub look: u8,
}

impl Fitting {
    /// Its colour, sRGB `0xrrggbb`.
    pub fn colour(&self) -> u32 {
        COLOURS[usize::from(self.look)]
    }

    /// Whether it is a lamp, which is lit as it gets dark.
    pub fn shines(&self) -> bool {
        self.look >= LOOK_LAMP
    }
}

/// How far over the ground the paint lies, metres: just over the asphalt (`worldmesh`'s ribbons).
const PAINT_UP: f32 = 0.115;
/// How wide the line aircraft taxi by is, metres.
const TAXI_LINE: f32 = 0.3;
/// What is painted on a strip, metres: the bars across each end of it (how far apart, how wide, how long
/// and how far in they start), the strokes down its middle (how far apart they start, and how long and
/// wide each is), the lines along its edges (how far in, and how wide) and the marks to touch down at
/// (how far either side of the middle, and half their size along and across).
const BARS: [f32; 4] = [2.5, 1.3, 14.0, 4.0];
const STROKES: [f32; 3] = [24.0, 12.0, 0.45];
const EDGES: [f32; 2] = [0.7, 0.3];
const AIM: [f32; 3] = [5.5, 9.0, 1.5];
/// How far apart the lamps along a strip are, metres, and how far out from its edge they stand.
const LAMPS_APART: f32 = 38.0;
const LAMPS_OUT: f32 = 1.5;
/// How far right the windsock is, between the strips, and how far along, metres; its pole's height,
/// and how long the sock is.
const WINDSOCK: [f32; 2] = [-150.0, -54.0];
const WINDSOCK_POLE: f32 = 6.0;
const WINDSOCK_LONG: f32 = 3.0;

/// Something painted flat on the asphalt: its middle and half its size, metres along and across.
fn paint([u, v]: [f32; 2], [hu, hv]: [f32; 2], look: u8) -> Fitting {
    Fitting { at: [u, PAINT_UP, v], half: [hu, 0.01, hv], look }
}

/// A stretch of the line aircraft taxi by, from one point to another straight along or across.
fn taxi_line([u0, v0]: [f32; 2], [u1, v1]: [f32; 2]) -> Fitting {
    let wide = TAXI_LINE / 2.0;
    paint([(u0 + u1) / 2.0, (v0 + v1) / 2.0], [(u1 - u0).abs() / 2.0 + wide, (v1 - v0).abs() / 2.0 + wide], LOOK_YELLOW)
}

/// What is painted on the strip whose middle line is `v` metres across.
fn strip_paint(v: f32) -> Vec<Fitting> {
    let (end, edge) = (STRIP[0] / 2.0, STRIP[1] / 2.0);
    let mut all = Vec::new();
    for side in [-1.0, 1.0] {
        all.push(paint([0.0, v + side * (edge - EDGES[0])], [end, EDGES[1] / 2.0], LOOK_WHITE));
        for i in 0..4 {
            let across = side * BARS[0] * (i as f32 + 0.5);
            all.extend([-1.0, 1.0].map(|way| paint([way * (end - BARS[3] - BARS[2] / 2.0), v + across], [BARS[2] / 2.0, BARS[1] / 2.0], LOOK_WHITE)));
        }
        all.push(paint([-end + TOUCHDOWN, v + side * AIM[0]], [AIM[1], AIM[2]], LOOK_WHITE));
    }
    let run = end - BARS[3] - BARS[2] - STROKES[1];
    let strokes = (2.0 * run / STROKES[0]) as i32;
    all.extend((0..=strokes).map(|i| paint([STROKES[0] * (i as f32 - strokes as f32 / 2.0), v], [STROKES[1] / 2.0, STROKES[2] / 2.0], LOOK_WHITE)));
    all
}

/// All that is painted on an airfield and stands about on it: what is painted on the strips, the taxi
/// line and the marks on the stands, the helicopter's H, the strips' lamps and the windsock.
pub fn fittings() -> Vec<Fitting> {
    let mut all = vec![taxi_line([LINKS[0], TAXIWAY], [LINKS[2], TAXIWAY])];
    all.extend([LANDING, TAKE_OFF].into_iter().flat_map(strip_paint));
    let edge = STRIP[1] / 2.0;
    for link in LINKS {
        all.push(taxi_line([link, TAKE_OFF + edge], [link, TAXIWAY]));
        all.push(taxi_line([link, LANDING + edge], [link, TAKE_OFF - edge]));
    }
    let planes: Vec<f32> = STANDS.into_iter().filter(|stand| !matches!(stand.kind, KIND_HUEY | KIND_CARGO_PLANE)).map(|stand| stand.at[0]).collect();
    let last = planes.iter().copied().fold(WAY_IN_FROM, f32::max);
    all.push(taxi_line([WAY_IN_FROM, TAXIWAY], [WAY_IN_FROM, WAY_IN]));
    all.push(taxi_line([WAY_IN_FROM, WAY_IN], [last, WAY_IN]));
    for along in planes {
        all.push(taxi_line([along, TAXIWAY], [along, WAY_IN]));
        // Where its nose stops.
        all.push(paint([along, STANDS_AT - 6.0], [1.5, 0.2], LOOK_WHITE));
    }
    // The transport's own, from where the car park begins: before it is grass.
    let [along, across] = TRANSPORT_AT;
    all.push(taxi_line([along, CAR_PARKS[0][1][0] + 0.5], [along, across + 14.0]));
    all.push(paint([along, across - 14.0], [2.5, 0.2], LOOK_WHITE));
    // Where an aircraft waits for the strip it takes off from to be free, across the links to it.
    for [u, v] in [[LINKS[0], TAKE_OFF + edge + 6.0], [LINKS[1], TAKE_OFF - edge - 3.0], [LINKS[2], TAKE_OFF - edge - 3.0]] {
        all.push(paint([u, v], [TAXIWAY_WIDTH / 2.0 - 0.5, 0.2], LOOK_YELLOW));
    }
    // The helicopter's pad: an H in a square.
    for pad in STANDS.iter().filter(|stand| stand.kind == KIND_HUEY).map(|stand| stand.at[0]) {
        for side in [-1.0, 1.0] {
            all.push(paint([pad + side * 1.6, STANDS_AT], [0.3, 2.2], LOOK_WHITE));
            all.push(paint([pad + side * 6.0, STANDS_AT], [0.15, 6.15], LOOK_WHITE));
            all.push(paint([pad, STANDS_AT + side * 6.0], [6.15, 0.15], LOOK_WHITE));
        }
        all.push(paint([pad, STANDS_AT], [1.3, 0.3], LOOK_WHITE));
    }
    let lamp = |u: f32, v: f32, look: u8| Fitting { at: [u, 0.12, v], half: [0.09, 0.12, 0.09], look };
    let end = STRIP[0] / 2.0;
    for strip in [LANDING, TAKE_OFF] {
        for i in 0..=(STRIP[0] / LAMPS_APART) as i32 {
            all.extend([-1.0, 1.0].map(|side| lamp(-end + LAMPS_APART * i as f32, strip + side * (edge + LAMPS_OUT), LOOK_LAMP)));
        }
        for i in 0..6 {
            let v = strip - edge + STRIP[1] * (i as f32 + 0.5) / 6.0;
            all.extend([lamp(-end - LAMPS_OUT, v, LOOK_LAMP_GREEN), lamp(end + LAMPS_OUT, v, LOOK_LAMP_RED)]);
        }
    }
    let [u, v] = WINDSOCK;
    all.push(Fitting { at: [u, WINDSOCK_POLE / 2.0, v], half: [0.07, WINDSOCK_POLE / 2.0, 0.07], look: LOOK_STEEL });
    for i in 0..5 {
        // Red and white by turns, narrowing to its end.
        let long = WINDSOCK_LONG / 5.0;
        let half = 0.4 - 0.045 * i as f32;
        all.push(Fitting { at: [u + 0.1 + long * (i as f32 + 0.5), WINDSOCK_POLE - 0.4, v], half: [long / 2.0, half, half], look: if i % 2 == 0 { LOOK_RED } else { LOOK_WHITE } });
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fields_frame_turns_its_own_axes_into_the_world_and_back() {
        // Heading 105°, a little south of east.
        let field = Field::of(&Airfield { at: [39_000, -120_800], yaw: -1_833, base: 1_590 });
        let [ax, az] = field.along();
        assert!((ax - 0.966).abs() < 0.01 && (az - 0.259).abs() < 0.01, "{ax}, {az}");
        // What is right of that heading is south.
        let [x, z] = field.world([0.0, 100.0]);
        assert!(z > -1_208.0 + 90.0 && x < 390.0, "{x}, {z}");
        let [u, v] = field.local(field.world([-120.0, 34.0]));
        assert!((u + 120.0).abs() < 1e-2 && (v - 34.0).abs() < 1e-2, "{u}, {v}");
        assert!(field.covers(field.world([199.0, -96.0]), 0.0) && !field.covers(field.world([0.0, 99.0]), 1.0));
    }

    #[test]
    fn aircraft_on_their_way_round_clear_those_on_their_stands_and_the_buildings() {
        use crate::consts::{CARGO_PLANE_NOSE_CENTRE, CARGO_PLANE_NOSE_HALF_EXTENTS, CARGO_PLANE_WING_HALF_EXTENTS, HUEY_ROTOR_RADIUS, PE2_WING_HALF_EXTENTS, PLANE_WING_HALF_EXTENTS, SPITFIRE_WING_HALF_EXTENTS};
        let wings = |kind: u8| match kind {
            KIND_PLANE => PLANE_WING_HALF_EXTENTS[0],
            KIND_PE2 => PE2_WING_HALF_EXTENTS[0],
            KIND_SPITFIRE => SPITFIRE_WING_HALF_EXTENTS[0],
            KIND_CARGO_PLANE => CARGO_PLANE_WING_HALF_EXTENTS[0],
            _ => HUEY_ROTOR_RADIUS,
        };
        let widest = wings(KIND_PE2);
        let (transport, apron) = STANDS.split_last().unwrap();
        for pair in apron.windows(2) {
            assert!(pair[1].at[0] - pair[0].at[0] > wings(pair[0].kind) + wings(pair[1].kind) + 2.0, "{pair:?}");
        }
        assert!(STANDS_AT - 6.0 - TAXIWAY > wings(KIND_CARGO_PLANE), "a nose on its mark is out of the way of a wing on the taxiway");
        assert!(SERVICE_ROAD - 2.75 - WAY_IN > widest, "a wing on the way in is off the service road");
        assert!(STANDS[0].at[0] - wings(STANDS[0].kind) - WAY_IN_FROM > widest);
        // The transport stands clear of those who turn onto the link before it, of its neighbours in the car park and of the edge of the site.
        assert!(transport.at[1] + CARGO_PLANE_NOSE_CENTRE[2] - CARGO_PLANE_NOSE_HALF_EXTENTS[2] - TAXIWAY > widest + 3.0);
        assert!(transport.at[0] - wings(transport.kind) > -SITE[0] && places().iter().all(|at| (at[0] - transport.at[0]).abs() > wings(transport.kind) + 2.5 || at[1] - transport.at[1] > 15.0));
        for building in BUILDINGS {
            assert!(building.at[1] - building.size[1] / 2.0 > SERVICE_ROAD + 3.0 && building.at[1] + building.size[1] / 2.0 < SITE[1], "{building:?}");
        }
        assert!(places().len() >= 20, "{} places", places().len());
    }
}
