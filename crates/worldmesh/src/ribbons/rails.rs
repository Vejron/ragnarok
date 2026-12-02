//! Railway tracks laid on the ground (`railRibbons` in `client/src/render/rails.ts`): a ballast bed
//! under the roads, and sleepers and rails over them. Trams are rails alone, flush with the street.

use super::shade::Surface;
use super::{Border, Layer, NO_FRAME, Point2, Ribbon, on_border};
use crate::js_hypot2;

pub const RAIL_TRAIN: u8 = 0;
/// How much wider a track's ballast bed is than its gauge, metres (`BALLAST_EXTRA` in the importer).
pub const BALLAST_EXTRA: f64 = 2.2;

/// A track on the ground (not one a bridge's deck carries), metres.
#[derive(Clone, Debug)]
pub struct Rail {
    /// Distance between the rails.
    pub gauge: f64,
    pub kind: u8,
    pub points: Vec<Point2>,
}

/// Sleeper spacing along the track, its width along it, and how far it reaches past each rail, metres.
const SLEEPER_PITCH: f64 = 0.65;
const SLEEPER_WIDTH: f64 = 0.24;
const SLEEPER_OVERHANG: f64 = 0.45;
/// Along-track spacing of a rail's cross-sections, metres.
const SPACING: f64 = 1.0;

const BALLAST_COLOR: u32 = 0x8a8478;
const WINTER_BALLAST_COLOR: u32 = 0xdfe3e8;
const SLEEPER_COLOR: u32 = 0x5a4632;
const STEEL_COLOR: u32 = 0x9aa0a6;

/// A rail's cross-section as `[offset from its centre, lift]` pairs, left to right: a head on a splayed foot.
const TRAIN_RAIL: [[f64; 2]; 4] = [[-0.08, 0.12], [-0.035, 0.21], [0.035, 0.21], [0.08, 0.12]];
/// A tram's rail is set into the street, its head flush with the road.
const TRAM_RAIL: [[f64; 2]; 2] = [[-0.035, 0.09], [0.035, 0.09]];

/// Unit normal to the left of `a -> b`, or `None` for a zero-length step.
fn across(a: Point2, b: Point2) -> Option<Point2> {
    let length = js_hypot2(b[0] - a[0], b[1] - a[1]);
    (length >= 1e-4).then(|| [-(b[1] - a[1]) / length, (b[0] - a[0]) / length])
}

/// The direction to offset each vertex of `points` in, scaled so a line offset along it stays parallel
/// to both segments at a joint (a mitre, capped at sharp bends).
pub fn mitres(points: &[Point2]) -> Vec<Point2> {
    let sides: Vec<Option<Point2>> = points.windows(2).map(|pair| across(pair[0], pair[1])).collect();
    let side = |i: isize| if i < 0 { None } else { sides.get(i as usize).copied().flatten() };
    (0..points.len() as isize)
        .map(|i| {
            let before = side(i - 1).or(side(i));
            let after = side(i).or(before);
            let (Some(before), Some(after)) = (before, after) else { return [0.0, 0.0] };
            let sum = [before[0] + after[0], before[1] + after[1]];
            let length = js_hypot2(sum[0], sum[1]);
            if length < 1e-4 {
                return before;
            }
            let unit = [sum[0] / length, sum[1] / length];
            let scale = 1.0 / (unit[0] * before[0] + unit[1] * before[1]).max(0.5);
            [unit[0] * scale, unit[1] * scale]
        })
        .collect()
}

/// Sweeps `profile` (centred `centre` metres to the left of the line) along `points` into `layer`.
pub fn sweep(layer: &mut Layer, shade: &mut dyn Surface, points: &[Point2], normals: &[Point2], centre: f64, profile: &[[f64; 2]]) {
    let mut previous: Option<Vec<u32>> = None;
    for i in 0..points.len().saturating_sub(1) {
        let ([ax, az], [bx, bz]) = (points[i], points[i + 1]);
        let ([anx, anz], [bnx, bnz]) = (normals[i], normals[i + 1]);
        let parts = (js_hypot2(bx - ax, bz - az) / SPACING).ceil().max(1.0) as usize;
        // A joint's section is shared by the segments either side of it.
        for k in if i == 0 { 0 } else { 1 }..=parts {
            let t = k as f64 / parts as f64;
            let (x, z, nx, nz) = (ax + (bx - ax) * t, az + (bz - az) * t, anx + (bnx - anx) * t, anz + (bnz - anz) * t);
            let ids: Vec<u32> = profile.iter().map(|&[offset, lift]| layer.raised(shade, x + nx * (centre + offset), z + nz * (centre + offset), lift)).collect();
            if let Some(previous) = &previous {
                for j in 0..ids.len().saturating_sub(1) {
                    layer.triangle(previous[j], previous[j + 1], ids[j]);
                    layer.triangle(previous[j + 1], ids[j + 1], ids[j]);
                }
            }
            previous = Some(ids);
        }
    }
}

/// Sleepers every `SLEEPER_PITCH` along `points`, each square across the track, `length` either side.
fn sleepers(layer: &mut Layer, shade: &mut dyn Surface, points: &[Point2], length: f64) {
    let mut ahead = SLEEPER_PITCH / 2.0;
    for pair in points.windows(2) {
        let ([ax, az], [bx, bz]) = (pair[0], pair[1]);
        let Some(side) = across(pair[0], pair[1]) else { continue };
        let span = js_hypot2(bx - ax, bz - az);
        let (dx, dz) = ((bx - ax) / span, (bz - az) / span);
        while ahead < span {
            let (x, z) = (ax + dx * ahead, az + dz * ahead);
            let w = SLEEPER_WIDTH / 2.0;
            let mut corner = |a: f64, b: f64| layer.point(shade, x + side[0] * a + dx * b, z + side[1] * a + dz * b);
            let (p, q, r, s) = (corner(-length, -w), corner(length, -w), corner(length, w), corner(-length, w));
            layer.triangle(p, q, r);
            layer.triangle(p, r, s);
            ahead += SLEEPER_PITCH;
        }
        ahead -= span;
    }
}

/// Tracks on the ground as ribbons: ballast, sleepers and rails. A track ending on the tile's
/// `border` gets no round end, since its neighbour carries on from there.
pub fn rail_ribbons(rails: &[Rail], shade: &mut dyn Surface, border: &Border, winter: bool) -> Vec<Ribbon> {
    let mut ballast = Layer::plain(0.04);
    let mut ties = Layer::plain(0.14);
    let mut steel = Layer::plain(0.0);
    for rail in rails {
        let train = rail.kind == RAIL_TRAIN;
        let points = &rail.points;
        if train {
            let half = (rail.gauge + BALLAST_EXTRA) / 2.0;
            for pair in points.windows(2) {
                ballast.segment(shade, pair[0], pair[1], half, 0.0, 0.0, 0.0, 0.0, half, half);
            }
            for &point in points {
                if !on_border(point, border) {
                    ballast.disc(shade, point[0], point[1], half, NO_FRAME, 0.0);
                }
            }
            sleepers(&mut ties, shade, points, rail.gauge / 2.0 + SLEEPER_OVERHANG);
        }
        let normals = mitres(points);
        for centre in [-rail.gauge / 2.0, rail.gauge / 2.0] {
            sweep(&mut steel, shade, points, &normals, centre, if train { &TRAIN_RAIL } else { &TRAM_RAIL });
        }
    }
    // The ballast sits under the roads' casings; sleepers and rails pull in front of their fills.
    [ballast.ribbon(if winter { WINTER_BALLAST_COLOR } else { BALLAST_COLOR }, 6.0), ties.ribbon(SLEEPER_COLOR, 26.0), steel.ribbon(STEEL_COLOR, 28.0)].into_iter().flatten().collect()
}
