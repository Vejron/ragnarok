//! Roads and car parks as ribbons (`roadRibbons` in `client/src/render/roads.ts`): one ribbon a kind
//! and layer, all the casings and then all the fills, so a junction reads as one surface.

use super::shade::Surface;
use super::{Border, Frame, Layer, Look, Lot, Point2, Reach, Ribbon, SHOULDER_UNDER, WIDTH_JITTER, on_border, worn_half};
use crate::js_hypot2;

pub const ROAD_MAJOR: u8 = 0;
pub const ROAD_MINOR: u8 = 1;
pub const ROAD_PATH: u8 = 2;
pub const ROAD_TRACK: u8 = 3;
pub const ROAD_FAINT: u8 = 4;
pub const ROAD_PAVED_PATH: u8 = 5;

/// A road on the ground (not one a bridge's deck carries), metres.
#[derive(Clone, Debug)]
pub struct Road {
    pub width: f64,
    pub kind: u8,
    pub points: Vec<Point2>,
    /// Lanes both ways together; 0 for a path or a track.
    pub lanes: u32,
    /// How many of `lanes` run the way `points` do.
    pub forward: u32,
    /// `MARK_*` flags: which lines are painted on it.
    pub marks: u32,
    /// How far along the way it was cut from its first point is, metres.
    pub along: f64,
}

/// How much wider than the road its casing is, metres.
const CASING: f64 = 1.2;
/// How far a ribbon reaching a tile border runs on past it, metres.
const BORDER_OVERLAP: f64 = 0.3;
/// How raggedly a paved road's gravel shoulder breaks up into the verge.
const SHOULDER_RAGGED: f64 = 0.1;
/// The sharpest bend whose two strips meet in a mitre, radians.
const MITRE: f64 = std::f64::consts::PI / 3.0;
/// A car park's place among the road kinds' ranks: over the worn paths, under every paved road.
const LOT_RANK: f64 = 2.5;
const KINDS: [u8; 6] = [ROAD_FAINT, ROAD_PATH, ROAD_TRACK, ROAD_PAVED_PATH, ROAD_MINOR, ROAD_MAJOR];

/// `[casing, fill]` per kind, sRGB; paths have no casing.
fn colors(kind: u8, winter: bool) -> [Option<u32>; 2] {
    match (winter, kind) {
        (false, ROAD_MAJOR | ROAD_MINOR) => [Some(0x9a9486), Some(0x6e6e70)],
        (false, ROAD_PATH | ROAD_TRACK) => [None, Some(0xd8b98a)],
        (false, ROAD_FAINT) => [None, Some(0xa9a274)],
        (false, ROAD_PAVED_PATH) => [None, Some(0x6e6e70)],
        // Ploughed: packed snow with a little grit in it; paths lie under the snow.
        (true, ROAD_MAJOR) => [Some(0xc6ccd4), Some(0xd8dde3)],
        (true, ROAD_MINOR) => [Some(0xd5dae1), Some(0xe4e8ed)],
        _ => [None, None],
    }
}

fn rank(kind: u8) -> f64 {
    match kind {
        ROAD_FAINT => 0.0,
        ROAD_PATH => 1.0,
        ROAD_TRACK => 2.0,
        ROAD_PAVED_PATH => 3.0,
        ROAD_MINOR => 4.0,
        _ => 5.0,
    }
}

fn ragged(kind: u8) -> Option<f64> {
    match kind {
        ROAD_FAINT => Some(1.0),
        ROAD_PATH => Some(0.6),
        ROAD_TRACK => Some(0.45),
        _ => None,
    }
}

fn paved(kind: u8) -> bool {
    matches!(kind, ROAD_MAJOR | ROAD_MINOR | ROAD_PAVED_PATH)
}

fn look_of(kind: u8, pass: usize, winter: bool) -> Look {
    if let Some(ragged) = ragged(kind) {
        return Look::Worn { ragged, wanders: true };
    }
    if winter || !paved(kind) {
        return Look::Plain;
    }
    if pass == 0 { Look::Worn { ragged: SHOULDER_RAGGED, wanders: false } } else { Look::Asphalt }
}

fn half_width(road: &Road, pass: usize) -> f64 {
    (road.width + if pass == 0 { CASING } else { 0.0 }) / 2.0
}

/// A road's paint packed in one small whole number for its asphalt: `marks` in seven bits, then
/// `lanes` and `forward`, three bits each.
pub fn paint_profile(road: &Road) -> u32 {
    (road.marks & 127) | (road.lanes.min(7) << 7) | (road.forward.min(7) << 10)
}

/// `points` with an end on the tile's border moved `BORDER_OVERLAP` on past it.
fn past_borders(points: &[Point2], border: &Border) -> Vec<Point2> {
    let mut out = points.to_vec();
    let mut extend = |end: usize, next: usize| {
        let ([x, z], [nx, nz]) = (out[end], out[next]);
        let length = js_hypot2(x - nx, z - nz);
        if length > 1e-6 && on_border([x, z], border) {
            out[end] = [x + ((x - nx) / length) * BORDER_OVERLAP, z + ((z - nz) / length) * BORDER_OVERLAP];
        }
    };
    if points.len() > 1 {
        extend(0, 1);
        extend(points.len() - 1, points.len() - 2);
    }
    out
}

/// Whether `road` is the paving between two close carriageways: a main road with no lanes.
fn paving(road: &Road) -> bool {
    road.kind == ROAD_MAJOR && road.lanes == 0
}

/// The widest half width of the other roads of `road`'s surface that have a point at `(x, z)`.
fn meeting(roads: &[Road], index: usize, x: f64, z: f64, pass: usize) -> Option<f64> {
    let road = &roads[index];
    let mut widest: Option<f64> = None;
    for (k, other) in roads.iter().enumerate() {
        if k == index || if paved(road.kind) { !paved(other.kind) } else { other.kind != road.kind } {
            continue;
        }
        if other.points.iter().any(|&[px, pz]| (px - x).abs() < 0.05 && (pz - z).abs() < 0.05) {
            widest = Some(widest.unwrap_or(0.0).max(half_width(other, pass)));
        }
    }
    widest
}

/// Roads as ribbons laid on the ground: one a kind and layer, the casings first. `border` is the
/// tile's; a road ending on it gets no round cap. `lots` are its car parks, laid in the roads' asphalt,
/// and `step` the largest gap between vertices, metres.
pub fn road_ribbons(roads: &[Road], shade: &mut dyn Surface, border: &Border, lots: &[Lot], winter: bool, step: f64) -> Vec<Ribbon> {
    let mut out = Vec::new();
    let lots: &[Lot] = if winter { &[] } else { lots };
    let paved_roads: Vec<(&[Point2], f64)> = roads.iter().filter(|road| paved(road.kind)).map(|road| (road.points.as_slice(), half_width(road, 1))).collect();
    for pass in 0..2 {
        if pass == 1 && !lots.is_empty() {
            let reach = Reach::new(&paved_roads, false, lots, Some(border));
            let mut layer = Layer::new(0.07 + LOT_RANK * 0.005, Look::Asphalt, *border, Some(&reach), None, step);
            for lot in lots {
                layer.area(shade, lot);
            }
            out.extend(layer.ribbon(colors(ROAD_MINOR, false)[1].expect("asphalt"), 20.0 + LOT_RANK * 2.0));
        }
        for kind in KINDS {
            let Some(color) = colors(kind, winter)[pass] else { continue };
            let rank = rank(kind);
            let look = look_of(kind, pass, winter);
            // Paved roads make one surface whatever their class; a worn path's kind its own.
            let together: Vec<(&[Point2], f64)> = if look == Look::Plain {
                Vec::new()
            } else {
                roads.iter().filter(|road| if paved(kind) { paved(road.kind) } else { road.kind == kind }).map(|road| (road.points.as_slice(), half_width(road, pass))).collect()
            };
            let reach = (!together.is_empty()).then(|| Reach::new(&together, ragged(kind).is_some(), if look == Look::Asphalt { lots } else { &[] }, Some(border)));
            // A paved road's shoulder is a band along each edge, none of it under any road's asphalt.
            let shoulder = pass == 0 && paved(kind);
            let asphalt = shoulder.then(|| Reach::new(&paved_roads, false, lots, Some(border)));
            let mut layer = Layer::new(if pass == 0 { 0.05 } else { 0.07 } + rank * 0.005, look, *border, reach.as_ref(), asphalt.as_ref(), step);
            for (index, road) in roads.iter().enumerate() {
                if road.kind != kind {
                    continue;
                }
                lay_road(&mut layer, shade, roads, index, pass, shoulder, border);
            }
            out.extend(layer.ribbon(color, if pass == 0 { 8.0 } else { 20.0 } + rank * 2.0));
        }
    }
    out
}

/// One road into its kind's layer: strips mitred at its bends, and round patches at its ends and at
/// bends too sharp to mitre.
fn lay_road(layer: &mut Layer, shade: &mut dyn Surface, roads: &[Road], index: usize, pass: usize, shoulder: bool, border: &Border) {
    let road = &roads[index];
    let kind = road.kind;
    let half = half_width(road, pass);
    let hole = if shoulder { road.width / 2.0 - SHOULDER_UNDER } else { 0.0 };
    let points = past_borders(&road.points, border);
    layer.profile = f64::from(paint_profile(road));
    // A first point moved back past a border starts that much before the way's own `along`.
    let mut along = road.along - js_hypot2(points[0][0] - road.points[0][0], points[0][1] - road.points[0][1]);
    let heading = |i: usize| {
        let ([ax, az], [bx, bz]) = (points[i], points[i + 1]);
        let length = js_hypot2(bx - ax, bz - az);
        let length = if length == 0.0 { 1.0 } else { length };
        [(bx - ax) / length, (bz - az) / length]
    };
    let span = |i: usize| js_hypot2(points[i + 1][0] - points[i][0], points[i + 1][1] - points[i][1]);
    let reach_across = half * if ragged(kind).is_none() { 1.0 } else { 1.0 + WIDTH_JITTER };
    let last = points.len() - 1;
    let cuts: Vec<Option<f64>> = (0..points.len())
        .map(|i| {
            if i == 0 || i == last {
                return Some(0.0);
            }
            let ([ax, az], [bx, bz]) = (heading(i - 1), heading(i));
            // Positive where the road turns right, x east and z south.
            let turn = libm::atan2(ax * bz - az * bx, ax * bx + az * bz);
            let cut = libm::tan(turn / 2.0);
            (turn.abs() <= MITRE && reach_across * cut.abs() <= span(i - 1).min(span(i)) / 2.0).then_some(cut)
        })
        .collect();
    // Where an end meets a narrower road, the half width it narrows to there: else its own.
    let ends: Vec<f64> = [0, last]
        .into_iter()
        .map(|i| {
            if on_border(road.points[i], border) || ragged(kind).is_some() || paving(road) {
                return half;
            }
            match meeting(roads, index, points[i][0], points[i][1], pass) {
                Some(met) if met < half => met,
                _ => half,
            }
        })
        .collect();
    let mut arcs = vec![along];
    for i in 0..last {
        let ([ax, az], [bx, bz]) = (points[i], points[i + 1]);
        let start_half = if i == 0 { ends[0] } else { half };
        let end_half = if i + 2 == points.len() { ends[1] } else { half };
        layer.segment(shade, [ax, az], [bx, bz], half, along, hole, cuts[i].unwrap_or(0.0), -cuts[i + 1].unwrap_or(0.0), start_half, end_half);
        along += js_hypot2(bx - ax, bz - az);
        arcs.push(along);
    }
    for (i, &[x, z]) in points.iter().enumerate() {
        if on_border(road.points[i], border) {
            continue;
        }
        let end = i == 0 || i == last;
        if !end && cuts[i].is_some() {
            continue;
        }
        let mut radius = if ragged(kind).is_none() { half } else { worn_half(half, x, z) };
        if end && !paving(road)
            && let Some(met) = meeting(roads, index, x, z, pass)
        {
            radius = radius.min(met);
        }
        if radius <= hole {
            continue;
        }
        let [ax, az] = points[i.saturating_sub(1)];
        let [bx, bz] = points[(i + 1).min(last)];
        let length = js_hypot2(bx - ax, bz - az);
        let length = if length == 0.0 { 1.0 } else { length };
        let frame = Frame { along: arcs[i], tx: (bx - ax) / length, tz: (bz - az) / length };
        layer.disc(shade, x, z, radius, frame, hole.min(radius));
    }
}
