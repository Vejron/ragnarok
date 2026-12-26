//! The small parts that make a house a house, worked out from its look and its openings: a chimney on
//! its ridge, and over its front door a porch on two posts or a flat canopy; in a shelter a plank bed
//! and a fire ring in front of it. Only drawn. With `Finish::Full` it has the parts of `fittings.rs` as well.

use super::eaves::Outline;
use super::facade::Cut;
use super::fittings::{Entrance, Site, entrance, seed_of};
use super::geom::{P, Rgb};
use super::openings::{Opening, Paint};
use super::surface::{BRICK, PLAIN, PLANKS};
use super::{BUILDING_CABIN, BUILDING_FARMHOUSE, BUILDING_PLAIN, BUILDING_SHELTER, BUILDING_VILLA, Finish, HOLLOW, LookRange, Mesh, SHELL, Style, trimmed};
use crate::js_hypot2;

/// A chimney: how far it stands over the roof under it and reaches into the roof under its lowest
/// corner, and half its length along the ridge and half its width across, metres.
const CHIMNEY_UP: f64 = 0.9;
const CHIMNEY_DOWN: f64 = 0.6;
pub const CHIMNEY_HALF: [f64; 2] = [0.4, 0.3];
/// Where along the ridge it stands, from one end.
const CHIMNEY_ALONG: f64 = 0.35;
/// How far under the roof the cell it stands on is judged, metres: inside the top cell.
const CHIMNEY_ROOTED: f64 = 0.15;
/// How much roof it keeps around it, metres.
const CHIMNEY_CLEAR: f64 = 0.15;
/// The steps it is moved down the roof in, and the furthest, metres, when its ridge is the roof's edge.
const CHIMNEY_STEP: f64 = 0.1;
const CHIMNEY_SLIDE: f64 = 3.0;
/// A roof flatter than this from its lowest corner to its highest, metres, has no ridge to put one on.
const PITCHED: f64 = 1.0;
/// A porch: its width, how far it stands out, how far over the door's top it meets the wall, how far
/// it slopes down to its front, and its posts' thickness, metres.
const PORCH: [f64; 5] = [2.0, 1.4, 0.45, 0.25, 0.12];
/// A canopy: its width, depth and height over the door's top, and its thickness, metres.
const CANOPY: [f64; 4] = [1.8, 0.9, 0.15, 0.1];
/// A shelter's bed: how high its planks stand over the floor, and how much of the floor it fills from the back wall.
const BED: [f64; 2] = [0.4, 0.65];
/// How far the bed keeps in from the outside of the walls, metres.
const BED_CLEAR: f64 = 0.2;
/// A shelter's fire ring: how far its middle is out from the open side, its radius, how many stones, and a stone's half size, metres.
const FIRE: [f64; 4] = [1.7, 0.55, 9.0, 0.11];

/// What a quad of a detail is painted as.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DetailPaint {
    Chimney,
    Roof,
    Wall,
    Trim,
    Planks,
    Stone,
    Char,
    /// The caps along a roof's ridges, darker than the roof.
    Ridge,
    /// A plain colour of its own.
    Rgb(Rgb),
}

impl DetailPaint {
    /// Its colour on a building with walls and roof in `wall` and `roof` and of `style`, and the pattern on it.
    pub fn on(self, wall: Rgb, roof: Rgb, style: &Style) -> (Rgb, u8) {
        match self {
            DetailPaint::Chimney => (CHIMNEY_RGB, BRICK),
            DetailPaint::Roof => (roof, style.roof),
            DetailPaint::Wall => (wall, style.wall),
            DetailPaint::Trim => (trimmed(Paint::Frame, style), PLAIN),
            DetailPaint::Planks => (PLANKS_RGB, PLANKS),
            DetailPaint::Stone => (STONE_RGB, PLAIN),
            DetailPaint::Char => (CHAR_RGB, PLAIN),
            DetailPaint::Ridge => (roof.map(|v| v * 0.7), PLAIN),
            DetailPaint::Rgb(rgb) => (rgb, PLAIN),
        }
    }
}

pub struct DetailQuad {
    pub corners: [P; 4],
    /// The way it faces.
    pub normal: P,
    pub paint: DetailPaint,
    /// A point just inside the house's shell that the detail stands on: the roof under a chimney, the
    /// wall over a door. It goes when that cell does.
    pub anchor: P,
    /// The coarsest level of detail it is still drawn at.
    pub level: usize,
}

/// The ridge of a pitched roof: one end of it, the unit along it over the ground, and its length, metres.
pub struct Ridge {
    pub from: P,
    pub u: [f64; 2],
    pub length: f64,
}

/// Linear colours: a chimney's brick, planks, stone and charred wood.
pub const CHIMNEY_RGB: Rgb = [0.19, 0.075, 0.05];
pub const PLANKS_RGB: Rgb = [0.2, 0.12, 0.06];
pub const STONE_RGB: Rgb = [0.16, 0.16, 0.15];
pub const CHAR_RGB: Rgb = [0.025, 0.02, 0.018];

/// The five faces of a box that show: its four sides and its top. `u` is the unit along it over the ground.
#[allow(clippy::too_many_arguments)]
fn r#box(out: &mut Vec<DetailQuad>, centre: [f64; 2], u: [f64; 2], half_along: f64, half_across: f64, y0: f64, y1: f64, paint: DetailPaint, anchor: P) {
    // A chimney is seen from as far as the house is.
    let level = if paint == DetailPaint::Chimney { SHELL } else { HOLLOW };
    let v = [-u[1], u[0]];
    let at = |a: f64, b: f64, y: f64| [centre[0] + u[0] * a + v[0] * b, y, centre[1] + u[1] * a + v[1] * b];
    let sides = [
        (-half_along, -half_across, half_along, -half_across, [-v[0], 0.0, -v[1]]),
        (half_along, half_across, -half_along, half_across, [v[0], 0.0, v[1]]),
        (half_along, -half_across, half_along, half_across, [u[0], 0.0, u[1]]),
        (-half_along, half_across, -half_along, -half_across, [-u[0], 0.0, -u[1]]),
    ];
    for (a0, b0, a1, b1, normal) in sides {
        out.push(DetailQuad { corners: [at(a0, b0, y0), at(a1, b1, y0), at(a1, b1, y1), at(a0, b0, y1)], normal, paint, anchor, level });
    }
    out.push(DetailQuad { corners: [at(-half_along, -half_across, y1), at(half_along, -half_across, y1), at(half_along, half_across, y1), at(-half_along, half_across, y1)], normal: [0.0, 1.0, 0.0], paint, anchor, level });
}

/// The height of the roof triangles `roof` over the ground point `(x, z)`, the highest where they overlap.
pub fn roof_at(roof: &[P], x: f64, z: f64) -> Option<f64> {
    let mut best: Option<f64> = None;
    for t in roof.chunks_exact(3) {
        let (a, b, c) = (t[0], t[1], t[2]);
        let det = (b[2] - c[2]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[2] - c[2]);
        if det.abs() < 1e-9 {
            continue;
        }
        let l0 = ((b[2] - c[2]) * (x - c[0]) + (c[0] - b[0]) * (z - c[2])) / det;
        let l1 = ((c[2] - a[2]) * (x - c[0]) + (a[0] - c[0]) * (z - c[2])) / det;
        let l2 = 1.0 - l0 - l1;
        if l0 < -1e-6 || l1 < -1e-6 || l2 < -1e-6 {
            continue;
        }
        let y = l0 * a[1] + l1 * b[1] + l2 * c[1];
        if best.is_none_or(|best| y > best) {
            best = Some(y);
        }
    }
    best
}

fn chimneyed(kind: u8) -> bool {
    matches!(kind, BUILDING_PLAIN | BUILDING_FARMHOUSE | BUILDING_VILLA | BUILDING_CABIN)
}

/// The chimney, porch and canopy of building `range` of `look`, whose openings are `openings` and roof's
/// outline `outline`, and with `Finish::Full` all that is fitted to it, in pieces as `cut` says.
pub fn details_of(look: &Mesh, range: &LookRange, openings: &[Opening], outline: &Outline, finish: Finish, cut: Cut) -> Vec<DetailQuad> {
    let mut out = Vec::new();
    let kind = range.kind;
    if kind == BUILDING_SHELTER {
        return shelter_details(look, range);
    }
    if !chimneyed(kind) && finish == Finish::Plain {
        return out;
    }
    // The ridge: the roof's highest corners, and the two of them furthest apart.
    let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
    let mut corners: Vec<P> = Vec::new();
    for t in range.first + range.walls..range.first + range.walls + range.roof {
        for k in 0..3 {
            let v = look.triangles[(t * 3) as usize + k] as usize * 3;
            let p = [f64::from(look.vertices[v]), f64::from(look.vertices[v + 1]), f64::from(look.vertices[v + 2])];
            corners.push(p);
            low = low.min(p[1]);
            high = high.max(p[1]);
        }
    }
    let (mut ridge, mut chimney) = (None, None);
    if high - low >= PITCHED {
        let top: Vec<P> = corners.iter().copied().filter(|p| p[1] > high - 0.05).collect();
        let (mut from, mut to) = (top[0], top[0]);
        let mut longest = 0.0;
        for &p in &top {
            for &q in &top {
                let d = js_hypot2(q[0] - p[0], q[2] - p[2]);
                // Of two as long, the same pair whatever order the corners come in.
                if d > longest + 1e-6 {
                    (from, to, longest) = (p, q, d);
                }
            }
        }
        if from[0] > to[0] || (from[0] == to[0] && from[2] > to[2]) {
            (from, to) = (to, from);
        }
        let u = if longest > 0.5 { [(to[0] - from[0]) / longest, (to[2] - from[2]) / longest] } else { [1.0, 0.0] };
        ridge = Some(Ridge { from, u, length: longest });
        let along = if longest > 2.0 * CHIMNEY_HALF[0] + 1.0 { CHIMNEY_ALONG * longest } else { longest / 2.0 };
        let v = [-u[1], u[0]];
        // The roof under each corner of its foot (with a little roof kept around it), or `None` where one is off the roof.
        let (ha, hb) = (CHIMNEY_HALF[0] + CHIMNEY_CLEAR, CHIMNEY_HALF[1] + CHIMNEY_CLEAR);
        let under = |c: [f64; 2]| -> Option<Vec<f64>> { [[0.0, 0.0], [-ha, -hb], [ha, -hb], [ha, hb], [-ha, hb]].iter().map(|&[a, b]| roof_at(&corners, c[0] + u[0] * a + v[0] * b, c[1] + u[1] * a + v[1] * b)).collect() };
        // On the ridge; where the ridge is the roof's edge (a shed roof's), down the roof until it stands wholly on it.
        let ridge = [from[0] + u[0] * along, from[2] + u[1] * along];
        let mut placed: Option<([f64; 2], Vec<f64>)> = None;
        let mut slide = 0.0;
        while chimneyed(kind) && placed.is_none() && slide <= CHIMNEY_SLIDE + 1e-6 {
            let sides: &[f64] = if slide == 0.0 { &[0.0] } else { &[1.0, -1.0] };
            for &side in sides {
                let centre = [ridge[0] + v[0] * slide * side, ridge[1] + v[1] * slide * side];
                if let Some(ys) = under(centre) {
                    placed = Some((centre, ys));
                    break;
                }
            }
            slide += CHIMNEY_STEP;
        }
        if let Some((centre, ys)) = placed {
            chimney = Some((centre, u));
            // It rises over the roof's highest point under it, and reaches into the roof under its lowest corner.
            let (lowest, highest) = (ys.iter().copied().fold(f64::INFINITY, f64::min), ys.iter().copied().fold(f64::NEG_INFINITY, f64::max));
            r#box(&mut out, centre, u, CHIMNEY_HALF[0], CHIMNEY_HALF[1], lowest - CHIMNEY_DOWN, highest + CHIMNEY_UP, DetailPaint::Chimney, [centre[0], ys[0] - CHIMNEY_ROOTED, centre[1]]);
        }
    }
    if finish == Finish::Full {
        Site { look, range, openings, outline, roof: &corners, ridge: ridge.as_ref(), chimney, cut }.fit(&mut out);
    }
    // Over the front door; a terrace's row of doors has none.
    let Some(door) = openings.iter().find(|o| o.door) else { return out };
    let porched = kind == BUILDING_PLAIN && finish == Finish::Full && entrance(range, seed_of(range)) == Entrance::Porch;
    // A villa's canopy is among what is fitted, where it has that.
    if !chimneyed(kind) || (kind == BUILDING_PLAIN && !porched) || (kind == BUILDING_VILLA && finish == Finish::Full) {
        return out;
    }
    let [a, b, _, d] = door.corners;
    let width = super::geom::or_one(js_hypot2(b[0] - a[0], b[2] - a[2]));
    let (ux, uz) = ((b[0] - a[0]) / width, (b[2] - a[2]) / width);
    let n = door.normal;
    // `s` along the wall from the door's middle, `o` out from the wall.
    let at = |s: f64, o: f64, y: f64| [(a[0] + b[0]) / 2.0 + ux * s + n[0] * o, y, (a[2] + b[2]) / 2.0 + uz * s + n[2] * o];
    let trim = DetailPaint::Trim;
    // Both hang from the wall over the door, a hair inside it.
    let anchor = at(0.0, -0.01, d[1] + 0.1);
    if kind == BUILDING_VILLA {
        let [w, depth, over, thick] = CANOPY;
        let (y0, y1) = (d[1] + over, d[1] + over + thick);
        out.push(DetailQuad { corners: [at(-w / 2.0, 0.0, y1), at(w / 2.0, 0.0, y1), at(w / 2.0, depth, y1), at(-w / 2.0, depth, y1)], normal: [0.0, 1.0, 0.0], paint: trim, anchor, level: HOLLOW });
        out.push(DetailQuad { corners: [at(-w / 2.0, 0.0, y0), at(w / 2.0, 0.0, y0), at(w / 2.0, depth, y0), at(-w / 2.0, depth, y0)], normal: [0.0, -1.0, 0.0], paint: trim, anchor, level: HOLLOW });
        out.push(DetailQuad { corners: [at(-w / 2.0, depth, y0), at(w / 2.0, depth, y0), at(w / 2.0, depth, y1), at(-w / 2.0, depth, y1)], normal: [n[0], 0.0, n[2]], paint: trim, anchor, level: HOLLOW });
        return out;
    }
    let [w, depth, over, drop, post] = PORCH;
    let (back, front) = (d[1] + over, d[1] + over - drop);
    out.push(DetailQuad { corners: [at(-w / 2.0, 0.0, back), at(w / 2.0, 0.0, back), at(w / 2.0, depth, front), at(-w / 2.0, depth, front)], normal: [0.0, 1.0, 0.0], paint: DetailPaint::Roof, anchor, level: HOLLOW });
    out.push(DetailQuad { corners: [at(-w / 2.0, 0.0, back - 0.06), at(w / 2.0, 0.0, back - 0.06), at(w / 2.0, depth, front - 0.06), at(-w / 2.0, depth, front - 0.06)], normal: [0.0, -1.0, 0.0], paint: trim, anchor, level: HOLLOW });
    out.push(DetailQuad { corners: [at(-w / 2.0, depth, front - 0.06), at(w / 2.0, depth, front - 0.06), at(w / 2.0, depth, front), at(-w / 2.0, depth, front)], normal: [n[0], 0.0, n[2]], paint: trim, anchor, level: HOLLOW });
    // Its two posts, from under the door's foot (the ground may fall away) to the roof.
    for side in [-1.0, 1.0] {
        let p = at((side * (w - post)) / 2.0, depth - post / 2.0, 0.0);
        r#box(&mut out, [p[0], p[2]], [ux, uz], post / 2.0, post / 2.0, a[1] - 0.6, front - 0.06, trim, anchor);
    }
    out
}

/// A shelter's plank bed along its back wall and its fire ring out in front of its open side.
fn shelter_details(look: &Mesh, range: &LookRange) -> Vec<DetailQuad> {
    let mut out = Vec::new();
    let footprint = &range.footprint;
    let [fx, fz] = range.front.map(f64::from);
    let length = js_hypot2(fx, fz);
    if footprint.len() < 6 || length == 0.0 {
        return out;
    }
    let n = [fx / length, fz / length];
    let u = [-n[1], n[0]];
    // The floor: the walls' lowest corner.
    let mut floor = f64::INFINITY;
    for t in range.first..range.first + range.walls {
        for k in 0..3 {
            floor = floor.min(f64::from(look.vertices[look.triangles[(t * 3) as usize + k] as usize * 3 + 1]));
        }
    }
    if !floor.is_finite() {
        return out;
    }
    // The footprint along the way it faces (`n`) and across it (`u`), metres.
    let (mut back, mut open, mut left, mut right) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
    let outline: Vec<[f64; 2]> = footprint.chunks_exact(2).map(|p| [f64::from(p[0]) / 100.0, f64::from(p[1]) / 100.0]).collect();
    for &[x, z] in &outline {
        let along = x * n[0] + z * n[1];
        let across = x * u[0] + z * u[1];
        (back, open, left, right) = (back.min(along), open.max(along), left.min(across), right.max(across));
    }
    let at = |along: f64, across: f64| [n[0] * along + u[0] * across, n[1] * along + u[1] * across];
    let mid = (left + right) / 2.0;
    let anchor_at = at(back + 0.05, mid);
    let anchor = [anchor_at[0], floor + 0.3, anchor_at[1]];
    // The bed: planks over the floor from the back wall out over most of it, inside the walls.
    let [bed_high, bed_share] = BED;
    let bed = shrink(&cut_off(&outline, n, back + (open - back) * bed_share), BED_CLEAR);
    if bed.len() >= 3 {
        let top = floor + bed_high;
        let corner = |p: [f64; 2], y: f64| [p[0], y, p[1]];
        for k in 1..bed.len() - 1 {
            out.push(DetailQuad { corners: [corner(bed[0], top), corner(bed[k], top), corner(bed[k + 1], top), corner(bed[k + 1], top)], normal: [0.0, 1.0, 0.0], paint: DetailPaint::Planks, anchor, level: HOLLOW });
        }
        let count = bed.len() as f64;
        let centre = bed.iter().fold([0.0, 0.0], |c, p| [c[0] + p[0] / count, c[1] + p[1] / count]);
        for k in 0..bed.len() {
            let (a, b) = (bed[k], bed[(k + 1) % bed.len()]);
            let length = js_hypot2(b[0] - a[0], b[1] - a[1]);
            if length < 1e-3 {
                continue;
            }
            let mut side = [(b[1] - a[1]) / length, 0.0, (a[0] - b[0]) / length];
            if side[0] * ((a[0] + b[0]) / 2.0 - centre[0]) + side[2] * ((a[1] + b[1]) / 2.0 - centre[1]) < 0.0 {
                side = [-side[0], 0.0, -side[2]];
            }
            out.push(DetailQuad { corners: [corner(a, floor), corner(b, floor), corner(b, top), corner(a, top)], normal: side, paint: DetailPaint::Planks, anchor, level: HOLLOW });
        }
    }
    // The fire ring: stones round, and two charred logs across each other in it.
    let [ahead, radius, stones, half] = FIRE;
    let ring = at(open + ahead, mid);
    for k in 0..stones as usize {
        let a = (k as f64 / stones) * std::f64::consts::PI * 2.0;
        let (cos, sin) = (libm::cos(a), libm::sin(a));
        r#box(&mut out, [ring[0] + cos * radius, ring[1] + sin * radius], [cos, sin], half, half * 1.2, floor - 0.4, floor + half * 1.4, DetailPaint::Stone, anchor);
    }
    for turn in [std::f64::consts::PI / 4.0, -std::f64::consts::PI / 4.0] {
        r#box(&mut out, ring, [libm::cos(turn), libm::sin(turn)], radius * 0.7, 0.06, floor - 0.4, floor + 0.12, DetailPaint::Char, anchor);
    }
    out
}

/// The convex polygon `ring` cut off where it reaches past `limit` along the unit `n`.
fn cut_off(ring: &[[f64; 2]], n: [f64; 2], limit: f64) -> Vec<[f64; 2]> {
    let mut out = Vec::new();
    let along = |p: [f64; 2]| p[0] * n[0] + p[1] * n[1] - limit;
    for k in 0..ring.len() {
        let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
        let (da, db) = (along(a), along(b));
        if da <= 0.0 {
            out.push(a);
        }
        if (da < 0.0 && db > 0.0) || (da > 0.0 && db < 0.0) {
            let t = da / (da - db);
            out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
        }
    }
    out
}

/// The convex polygon `ring` with every side moved `by` metres in, or nothing where it is too small for that.
fn shrink(ring: &[[f64; 2]], by: f64) -> Vec<[f64; 2]> {
    let n = ring.len();
    if n < 3 {
        return Vec::new();
    }
    let mut area = 0.0;
    for k in 0..n {
        area += ring[k][0] * ring[(k + 1) % n][1] - ring[(k + 1) % n][0] * ring[k][1];
    }
    let turn = if area > 0.0 { 1.0 } else { -1.0 };
    // Each side as a line moved in: a point on it and its direction.
    let lines: Vec<([f64; 2], [f64; 2])> = (0..n)
        .map(|k| {
            let (a, b) = (ring[k], ring[(k + 1) % n]);
            let length = super::geom::or_one(js_hypot2(b[0] - a[0], b[1] - a[1]));
            let d = [(b[0] - a[0]) / length, (b[1] - a[1]) / length];
            // Inwards is to the left of a counter-clockwise ring.
            let inward = [-d[1] * turn, d[0] * turn];
            ([a[0] + inward[0] * by, a[1] + inward[1] * by], d)
        })
        .collect();
    let mut out = Vec::with_capacity(n);
    for k in 0..n {
        let (p0, d0) = lines[(k + n - 1) % n];
        let (p1, d1) = lines[k];
        let cross = d0[0] * d1[1] - d0[1] * d1[0];
        if cross.abs() < 1e-6 {
            out.push(p1);
            continue;
        }
        let t = ((p1[0] - p0[0]) * d1[1] - (p1[1] - p0[1]) * d1[0]) / cross;
        out.push([p0[0] + d0[0] * t, p0[1] + d0[1] * t]);
    }
    // Too small: the sides moved in have crossed over and turned the ring inside out.
    let mut after = 0.0;
    for k in 0..n {
        after += out[k][0] * out[(k + 1) % n][1] - out[(k + 1) % n][0] * out[k][1];
    }
    if after * area > 0.0 { out } else { Vec::new() }
}

#[cfg(test)]
mod tests {
    /// V8's `Math.cos` and `Math.sin` of the fire ring's angles, `k / 9 · 2π` and `±π / 4`, as Node gave them.
    const V8_FIRE: [[u64; 3]; 11] = include!("v8_fire.in");

    #[test]
    fn the_fire_ring_turns_as_v8_turns() {
        for [t, c, s] in V8_FIRE {
            let t = f64::from_bits(t);
            assert_eq!((libm::cos(t).to_bits(), libm::sin(t).to_bits()), (c, s), "at {t}");
        }
    }
}

#[cfg(test)]
mod house_tests {
    use super::super::testing::{gabled, gabled_range, look_of, openings, quad};
    use super::super::{BUILDING_BARN, BUILDING_FARMHOUSE, BUILDING_PLAIN, BUILDING_VILLA, LookRange, Mesh};
    use super::*;

    fn details(look: &Mesh, range: &LookRange, finish: Finish) -> Vec<DetailQuad> {
        details_of(look, range, &openings(look, range), &Outline::of(look, range, finish), finish, Cut::Lean)
    }

    fn fold(points: &[P], axis: usize, max: bool) -> f64 {
        points.iter().map(|p| p[axis]).fold(if max { f64::MIN } else { f64::MAX }, |m, v| if max { m.max(v) } else { m.min(v) })
    }

    #[test]
    fn a_house_has_a_chimney_on_its_ridge_and_a_barn_none() {
        let (vertices, triangles) = look_of(&gabled());
        let look = Mesh { vertices: &vertices, triangles: &triangles };
        for kind in [BUILDING_PLAIN, BUILDING_FARMHOUSE, BUILDING_VILLA] {
            let range = gabled_range(kind);
            let all = details(&look, &range, Finish::Plain);
            assert_eq!(all.iter().filter(|q| q.paint == DetailPaint::Chimney).count(), 5);
            let points: Vec<P> = all.iter().filter(|q| q.paint == DetailPaint::Chimney).flat_map(|q| q.corners).collect();
            // On the ridge (z = 3.5), a third of the way along it, and rising over it.
            assert!(points.iter().all(|p| (p[2] - 3.5).abs() < 0.31 && (p[0] - 3.5).abs() < 0.41));
            assert!((fold(&points, 1, true) - 5.9).abs() < 1e-5);
        }
        let barn = gabled_range(BUILDING_BARN);
        assert!(details(&look, &barn, Finish::Plain).is_empty());
    }

    #[test]
    fn a_shed_roofs_chimney_stands_wholly_on_the_roof_inside_its_high_wall_rooted_in_it() {
        let corners = [
            quad([0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [10.0, 3.0, 0.0], [0.0, 3.0, 0.0]),
            quad([10.0, 0.0, 0.0], [10.0, 0.0, 7.0], [10.0, 5.0, 7.0], [10.0, 3.0, 0.0]),
            quad([10.0, 0.0, 7.0], [0.0, 0.0, 7.0], [0.0, 5.0, 7.0], [10.0, 5.0, 7.0]),
            quad([0.0, 0.0, 7.0], [0.0, 0.0, 0.0], [0.0, 3.0, 0.0], [0.0, 5.0, 7.0]),
            quad([0.0, 3.0, 0.0], [10.0, 3.0, 0.0], [10.0, 5.0, 7.0], [0.0, 5.0, 7.0]),
        ]
        .concat();
        let (vertices, triangles) = look_of(&corners);
        let look = Mesh { vertices: &vertices, triangles: &triangles };
        let range = LookRange { first: 0, walls: 8, roof: 2, kind: BUILDING_PLAIN, ..Default::default() };
        let points: Vec<P> = details(&look, &range, Finish::Plain).iter().filter(|q| q.paint == DetailPaint::Chimney).flat_map(|q| q.corners).collect();
        assert_eq!(points.len(), 20);
        // Inside the walls, near the high one, its foot under the roof everywhere, rising over the high wall.
        assert!(points.iter().all(|p| p[2] < 7.0 - 1e-6));
        assert!(fold(&points, 2, true) > 6.0);
        let bottom = fold(&points, 1, false);
        assert!(points.iter().all(|p| bottom < 3.0 + (2.0 * p[2]) / 7.0));
        assert!(fold(&points, 1, true) > 5.5);
    }
}
