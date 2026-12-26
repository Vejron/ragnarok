//! The overhang of a roof, worked out from a building's look: each eave and gable verge carried on
//! past the wall, continuing the roof's slope, with a fascia board along its outer edge and a soffit
//! underneath. With `Finish::Full` a gutter hangs along each level eave, and a flat roof has a low parapet capped
//! with sheet metal. Only drawn.

use std::collections::HashMap;

use super::facade::{Cut, look_poly};
use super::geom::{Key, P, Poly, centre_of, dot, edge_key, key_of, lerp, normal_of, split_plane, sub, unit};
use super::fittings::{DARK_RGB, home, sheet_of};
use super::openings::{FRAME_RGB, Paint, facing};
use super::{BUILDING_BARN, BUILDING_BRIDGE, BUILDING_CABIN, BUILDING_CHURCH, BUILDING_OUTBUILDING, BUILDING_SHELTER, Finish, LookRange, Mesh, Rgb};
use crate::{js_hypot2, js_hypot3};

/// How far a roof reaches past the wall under it, metres: along an eave, and at a gable's verge.
const EAVE: f64 = 0.4;
const VERGE: f64 = 0.25;
/// The thickness shown at the roof's edge, metres.
const FASCIA: f64 = 0.15;
/// Strips are cut to about this length along the edge, so a hole takes only its own stretch of the overhang.
const SEGMENT: f64 = 1.0;
/// A building whose roof has more edges than this is a LiDAR facet soup: it gets no overhang.
const MOST_STRIPS: usize = 400;
/// A roof whose normal's height is over this is level.
const LEVEL: f64 = 0.9995;
/// A roof edge is an eave or a verge only when a wall hangs at least this far below it, metres.
const WALL_BELOW: f64 = 0.3;
/// A gutter: how far it stands out from the fascia, how high it is, and how far under the roof's edge its rim is, metres.
const GUTTER: [f64; 3] = [0.11, 0.1, 0.03];
/// A flat roof's capping: how far it stands out from the wall, how wide it is, and how far down the wall it
/// comes, metres; and how high it stands over the roof, on a small building and on a big one.
const CAPPING: [f64; 3] = [0.05, 0.3, 0.12];
const PARAPET: [f64; 2] = [0.12, 0.28];
/// How far under a roof's edge a piece of wall may be and not be told of it, metres: over what its shade reaches (`WALL_EAVE_REACH` in the engine).
const OVER_REACH: f64 = 1.5;
/// A downpipe hangs this far in from the end of its gutter, metres, clear of the windows; an eave longer than `LONG_EAVE` has one at each end.
const PIPE_IN: f64 = 0.2;
const LONG_EAVE: f64 = 11.0;

/// The soffit: white boards in shade.
pub const SOFFIT_RGB: Rgb = [FRAME_RGB[0] * 0.8, FRAME_RGB[1] * 0.8, FRAME_RGB[2] * 0.8];

/// Which part of the overhang a quad is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EavePart {
    Top,
    Fascia,
    Soffit,
    Cap,
    /// Sheet metal in a colour of its own: a gutter, or a flat roof's capping.
    Sheet(Rgb),
}

impl EavePart {
    /// What it is painted on a building with its roof in `roof`.
    pub fn paint(self, roof: Rgb) -> Paint {
        match self {
            EavePart::Top => Paint::Rgb(roof),
            EavePart::Soffit => Paint::Soffit,
            EavePart::Fascia | EavePart::Cap => Paint::Frame,
            EavePart::Sheet(rgb) => Paint::Rgb(rgb),
        }
    }
}

/// One stretch of overhang along a roof edge.
pub struct EaveStrip {
    /// Horizontal unit normal, away from the building.
    pub out: P,
    /// The unit normal of the roof it continues.
    pub roof_normal: P,
    /// The middle of the roof edge: where the overhang hangs from.
    pub mid: P,
    /// Each quad, wound so the soup's normal faces outwards, and which part it is.
    pub quads: Vec<([P; 4], EavePart)>,
}

impl EaveStrip {
    /// Where the strip hangs from, a hair inside the roof and inboard of its edge: the point whose cell decides whether it stands (`eaveAnchor`).
    pub fn anchor(&self) -> P {
        super::geom::add(super::geom::add(self.mid, self.out, -0.1), self.roof_normal, -0.02)
    }
}

struct Edge {
    a: P,
    b: P,
    out: P,
    normal: P,
    offset: f64,
    /// Whether it is level, and whether the roof inside it is.
    level: bool,
    flat: bool,
}

impl Edge {
    fn length(&self) -> f64 {
        js_hypot3(self.b[0] - self.a[0], self.b[1] - self.a[1], self.b[2] - self.a[2])
    }

    /// How many strips it is cut to on a hurt building.
    fn segments(&self) -> usize {
        (self.length() / SEGMENT).ceil().max(1.0) as usize
    }
}

/// Where a downpipe comes from a gutter: a point on the wall under it, the unit along the wall and the one
/// out from it, how far out the gutter is, the height it leaves it at, and the height of the wall's foot.
pub struct Drain {
    pub wall: P,
    pub along: P,
    pub out: P,
    pub reach: f64,
    pub from: f64,
    pub foot: f64,
}

/// The roof's edge over a piece of wall: its height is a slope along the wall.
#[derive(Clone, Copy, Debug)]
pub struct Over {
    /// The unit along the wall over the ground; where along it the edge starts, its height there, and how much it rises a metre.
    u: P,
    from: f64,
    high: f64,
    rise: f64,
}

impl Over {
    /// The height of the edge over `p`, a point on the wall.
    pub fn at(&self, p: P) -> f64 {
        self.high + self.rise * (dot(p, self.u) - self.from)
    }

    /// How far over `foot` the edge is over `p`, to the millimetre: two pieces of wall that meet say the same.
    pub fn above(&self, p: P, foot: f64) -> f64 {
        ((self.at(p) - foot) * 1000.0).round() / 1000.0
    }
}

/// The outline of a building's roof: every edge of it that has a wall hanging below it, and what they meet at.
#[derive(Default)]
pub struct Outline {
    edges: Vec<Edge>,
    walls: Vec<Wall>,
    touching: HashMap<Key, Vec<usize>>,
    /// Where each corner goes, out past the walls.
    moved: HashMap<Key, P>,
    /// The colour of its gutters and cappings; `None` for a building finished plainly, which has none.
    sheet: Option<Rgb>,
    guttered: bool,
    parapet: f64,
}

struct Wall {
    n: P,
    d: f64,
    u: P,
    u0: f64,
    u1: f64,
    low: f64,
}

impl Outline {
    /// The outline of the roof of building `range` of `look`: its sloping roofs' alone, or with `Finish::Full`
    /// its flat ones' as well.
    pub fn of(look: &Mesh, range: &LookRange, finish: Finish) -> Self {
        let full = finish == Finish::Full;
        let mut outline = Self {
            edges: Vec::new(),
            walls: Vec::new(),
            touching: HashMap::new(),
            moved: HashMap::new(),
            sheet: full.then(|| sheet_of(range)),
            guttered: full && !matches!(range.kind, BUILDING_OUTBUILDING | BUILDING_CABIN | BUILDING_BARN | BUILDING_CHURCH | BUILDING_SHELTER),
            parapet: PARAPET[usize::from(!home(range.kind))],
        };
        // A bridge's deck runs on at a grade, but it is no roof to overhang its sides.
        if range.kind == BUILDING_BRIDGE {
            return outline;
        }
        let open = range.kind == BUILDING_SHELTER;
        // The roof's triangles, and the edges only one of them has: its outline.
        let mut edges: Vec<(P, P, P, P, usize)> = Vec::new();
        let mut edge_at: HashMap<[Key; 2], usize> = HashMap::new();
        for t in range.first + range.walls..range.first + range.walls + range.roof {
            let p = look_poly(look, t);
            let mut normal = normal_of(&p);
            // The shallowest fitted pitch is about 9°. A flat roof finished plainly keeps its edge.
            if normal[1].abs() < 0.05 || (normal[1].abs() > LEVEL && (!full || open)) {
                continue;
            }
            if normal[1] < 0.0 {
                normal = normal.map(|v| -v);
            }
            let centre = centre_of(&p);
            for i in 0..3 {
                let (a, b) = (p[i], p[(i + 1) % 3]);
                let key = edge_key(a, b);
                if let Some(&at) = edge_at.get(&key) {
                    edges[at].4 += 1;
                } else {
                    edge_at.insert(key, edges.len());
                    edges.push((a, b, normal, centre, 1));
                }
            }
        }
        // The upright walls, as planes with their reach along and their lowest corner.
        for t in range.first..range.first + range.walls {
            let p = look_poly(look, t);
            let mut n = normal_of(&p);
            if n[1].abs() > 0.1 {
                continue;
            }
            let h = super::geom::or_one(js_hypot2(n[0], n[2]));
            n = [n[0] / h, 0.0, n[2] / h];
            let u = [-n[2], 0.0, n[0]];
            let along: Vec<f64> = p.iter().map(|&c| dot(c, u)).collect();
            outline.walls.push(Wall { n, d: dot(p[0], n), u, u0: along.iter().copied().fold(f64::INFINITY, f64::min), u1: along.iter().copied().fold(f64::NEG_INFINITY, f64::max), low: p[0][1].min(p[1][1]).min(p[2][1]) });
        }
        // The eaves and verges: outline edges with a wall hanging below them, and a shelter's high edge over its open side.
        for &(a, b, normal, centre, count) in &edges {
            if count != 1 {
                continue;
            }
            let length = js_hypot3(b[0] - a[0], b[1] - a[1], b[2] - a[2]);
            if length < 0.05 {
                continue;
            }
            let top = a[1].min(b[1]);
            let wall = outline.walls.iter().find(|w| {
                if (dot(a, w.n) - w.d).abs() > 0.02 || (dot(b, w.n) - w.d).abs() > 0.02 {
                    return false;
                }
                let (ua, ub) = (dot(a, w.u), dot(b, w.u));
                if ua.min(ub) > w.u1 - 0.01 || ua.max(ub) < w.u0 + 0.01 {
                    return false;
                }
                w.low < top - WALL_BELOW
            });
            let level = (a[1] - b[1]).abs() < 0.02;
            // Level and with no wall under it: a shelter's open front.
            let front = wall.is_none() && open && level;
            if wall.is_none() && !front {
                continue;
            }
            let mid = lerp(a, b, 0.5);
            let across = unit([b[2] - a[2], 0.0, a[0] - b[0]]);
            let mut out = wall.map_or(across, |w| [w.n[0], 0.0, w.n[2]]);
            if dot(out, sub(mid, centre)) < 0.0 {
                out = [-out[0], 0.0, -out[2]];
            }
            let flat = normal[1] > LEVEL;
            let offset = match (flat, level) {
                (true, _) => CAPPING[0],
                (false, true) => EAVE,
                (false, false) => VERGE,
            };
            outline.edges.push(Edge { a, b, out, normal, offset, level, flat });
        }
        if outline.edges.iter().filter(|e| !e.flat).map(Edge::segments).sum::<usize>() > MOST_STRIPS {
            outline.edges.retain(|e| e.flat);
        }
        for (k, edge) in outline.edges.iter().enumerate() {
            for p in [edge.a, edge.b] {
                outline.touching.entry(key_of(p)).or_default().push(k);
            }
        }
        outline.moved = outline.offset(|e| e.offset);
        outline
    }

    /// The point `p` moved out by `dx` and `dz` and lifted onto the planes of the edges `at`, so the slope carries on.
    fn lift(&self, p: P, dx: f64, dz: f64, at: &[usize]) -> P {
        let mut y = 0.0;
        for &k in at {
            let n = self.edges[k].normal;
            y += (p[1] - (n[0] * dx + n[2] * dz) / n[1]) / at.len() as f64;
        }
        [p[0] + dx, y, p[2] + dz]
    }

    /// Where each corner of the outline goes with every edge moved out by its `by`: mitred where two meet.
    fn offset(&self, by: impl Fn(&Edge) -> f64) -> HashMap<Key, P> {
        let mut moved: HashMap<Key, P> = HashMap::new();
        for (key, list) in &self.touching {
            let e1 = &self.edges[list[0]];
            let p = if key_of(e1.a) == *key { e1.a } else { e1.b };
            let (mut dx, mut dz) = (e1.out[0] * by(e1), e1.out[2] * by(e1));
            if let Some(&second) = list.get(1) {
                let e2 = &self.edges[second];
                let (n1, n2) = (e1.out, e2.out);
                let det = n1[0] * n2[2] - n1[2] * n2[0];
                if det.abs() >= 0.05 {
                    dx = (by(e1) * n2[2] - by(e2) * n1[2]) / det;
                    dz = (by(e2) * n1[0] - by(e1) * n2[0]) / det;
                    let most = 2.5 * by(e1).abs().max(by(e2).abs());
                    let l = js_hypot2(dx, dz);
                    if l > most {
                        (dx, dz) = ((dx / l) * most, (dz / l) * most);
                    }
                }
            }
            moved.insert(*key, self.lift(p, dx, dz, &list[..list.len().min(2)]));
        }
        moved
    }

    /// Where the roof's corner `p` is carried out to by the overhang, or `p` itself where it has none.
    pub fn carried(&self, p: P) -> P {
        self.moved.get(&key_of(p)).copied().unwrap_or(p)
    }

    /// The eaves and verges in the plane of a wall through `p` facing `normal`, each with where along the wall it starts and ends.
    fn over_wall(&self, normal: P, p: P) -> impl Iterator<Item = (Over, f64, f64)> + '_ {
        let u = unit([-normal[2], 0.0, normal[0]]);
        self.edges.iter().filter(move |e| self.sheet.is_some() && !e.flat && dot(e.out, normal) > 0.999 && dot(sub(e.a, p), normal).abs() < 0.03).map(move |e| {
            let (a, b) = if dot(e.a, u) < dot(e.b, u) { (e.a, e.b) } else { (e.b, e.a) };
            let (from, to) = (dot(a, u), dot(b, u));
            (Over { u, from, high: a[1], rise: (b[1] - a[1]) / super::geom::or_one(to - from) }, from, to)
        })
    }

    /// The roof's edge right over `p`, a point on a wall facing `normal`, on a building that is finished in full.
    pub fn over(&self, normal: P, p: P) -> Option<Over> {
        let s = dot(p, unit([-normal[2], 0.0, normal[0]]));
        self.over_wall(normal, p).filter(|&(over, from, to)| s > from - 0.01 && s < to + 0.01 && over.at(p) > p[1] - 0.05).map(|(over, ..)| over).min_by(|a, b| a.at(p).total_cmp(&b.at(p)))
    }

    /// The piece of wall `poly` in the parts that have one slope of the roof's edge over them each, so
    /// that how far under it a point is runs evenly over each part.
    pub fn parted(&self, poly: Poly) -> Vec<(Poly, Option<Over>)> {
        let normal = normal_of(&poly);
        if normal[1].abs() > 0.05 {
            return vec![(poly, None)];
        }
        let u = unit([-normal[2], 0.0, normal[0]]);
        let top = poly.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max);
        let reach = poly.iter().map(|&p| dot(p, u)).fold([f64::INFINITY, f64::NEG_INFINITY], |[low, high], s| [low.min(s), high.max(s)]);
        let near: Vec<(Over, f64, f64)> = self.over_wall(normal, poly[0]).filter(|&(_, from, to)| from < reach[1] - 0.01 && to > reach[0] + 0.01).collect();
        // Well under the lowest of the edge there is no shade to run.
        if near.iter().all(|(over, from, to)| over.high.min(over.high + over.rise * (to - from)) > top + OVER_REACH) {
            return vec![(poly, None)];
        }
        let mut cuts: Vec<f64> = near.iter().flat_map(|&(_, from, to)| [from, to]).filter(|&s| s > reach[0] + 0.01 && s < reach[1] - 0.01).collect();
        cuts.sort_by(f64::total_cmp);
        cuts.dedup_by(|a, b| (*a - *b).abs() < 0.01);
        let mut parts = Vec::with_capacity(cuts.len() + 1);
        let mut rest = poly;
        for s in cuts {
            // Two edges in one line, as a roof's triangles make them, are no corner of it.
            let slopes: Vec<f64> = near.iter().filter(|&&(_, from, to)| (from - s).abs() < 0.01 || (to - s).abs() < 0.01).map(|(over, ..)| over.rise).collect();
            if slopes.len() == 2 && (slopes[0] - slopes[1]).abs() < 1e-3 {
                continue;
            }
            let (before, after) = split_plane(&rest, u, s);
            if before.len() >= 3 {
                parts.push(before);
            }
            rest = after;
        }
        if rest.len() >= 3 {
            parts.push(rest);
        }
        let with_over = |part: Poly| {
            let over = self.over(normal, centre_of(&part));
            (part, over)
        };
        parts.into_iter().map(with_over).collect()
    }

    /// Whether a gutter hangs along `edge`.
    fn gutter(&self, edge: &Edge) -> bool {
        self.guttered && edge.level && !edge.flat
    }

    /// The overhang: a strip for each stretch of the outline (`eavesOf`), and round a flat roof its parapet.
    pub fn strips(&self, cut: Cut) -> Vec<EaveStrip> {
        let t: P = [0.0, FASCIA, 0.0];
        let sheet = self.sheet.map(EavePart::Sheet);
        let rims = sheet.map(|_| self.offset(|e| if self.gutter(e) { e.offset + GUTTER[0] } else { e.offset }));
        let inner = sheet.map(|_| self.offset(|e| if e.flat { CAPPING[0] - CAPPING[1] } else { 0.0 }));
        let mut strips = Vec::new();
        for (k, edge) in self.edges.iter().enumerate() {
            let Edge { a, b, out, normal, offset, flat, .. } = *edge;
            let (ka, kb) = (key_of(a), key_of(b));
            let pieces = if cut == Cut::Grid { edge.segments() } else { 1 };
            // The line `by` out from the edge, its ends where `ends` puts them.
            let line = |ends: &HashMap<Key, P>, by: f64, t: f64| -> P {
                if t <= 0.0 {
                    return ends[&ka];
                }
                if t >= 1.0 {
                    return ends[&kb];
                }
                self.lift(lerp(a, b, t), out[0] * by, out[2] * by, &[k])
            };
            let along = unit(sub(b, a));
            let back = along.map(|v| -v);
            // Whether the outline ends at a corner of it (the overhang stops against a higher roof part, say).
            let ends = [ka, kb].map(|key| self.touching[&key].len() == 1);
            for i in 0..pieces {
                let (t0, t1) = (i as f64 / pieces as f64, (i + 1) as f64 / pieces as f64);
                let (p0, p1) = (lerp(a, b, t0), lerp(a, b, t1));
                let (q0, q1) = (line(&self.moved, offset, t0), line(&self.moved, offset, t1));
                let (first, last) = (i == 0, i == pieces - 1);
                let mut quads = Vec::with_capacity(8);
                if let (true, Some(sheet), Some(inner)) = (flat, sheet, &inner) {
                    // A capping over the wall's top: down its outside, over it, and down to the roof.
                    let (r0, r1) = (line(inner, CAPPING[0] - CAPPING[1], t0), line(inner, CAPPING[0] - CAPPING[1], t1));
                    let up = |p: P| [p[0], p[1] + self.parapet, p[2]];
                    let down = |p: P| [p[0], p[1] - CAPPING[2], p[2]];
                    quads.push((facing([down(q0), down(q1), up(q1), up(q0)], out), sheet));
                    quads.push((facing([up(q0), up(q1), up(r1), up(r0)], normal), sheet));
                    quads.push((facing([r0, r1, up(r1), up(r0)], out.map(|v| -v)), sheet));
                    quads.push((facing([down(p0), down(p1), down(q1), down(q0)], [0.0, -1.0, 0.0]), sheet));
                    if first && ends[0] {
                        quads.push((facing([r0, down(q0), up(q0), up(r0)], back), sheet));
                    }
                    if last && ends[1] {
                        quads.push((facing([r1, down(q1), up(q1), up(r1)], along), sheet));
                    }
                } else {
                    quads.push((facing([p0, p1, q1, q0], normal), EavePart::Top));
                    quads.push((facing([q0, q1, sub(q1, t), sub(q0, t)], out), EavePart::Fascia));
                    quads.push((facing([sub(q0, t), sub(q1, t), sub(p1, t), sub(p0, t)], normal.map(|v| -v)), EavePart::Soffit));
                    // An open end of the outline is closed with a cap.
                    if first && ends[0] {
                        quads.push((facing([p0, q0, sub(q0, t), sub(p0, t)], back), EavePart::Cap));
                    }
                    if last && ends[1] {
                        quads.push((facing([p1, q1, sub(q1, t), sub(p1, t)], along), EavePart::Cap));
                    }
                    if let (true, Some(sheet), Some(rims)) = (self.gutter(edge), sheet, &rims) {
                        let [wide, high, under] = GUTTER;
                        let level = |p: P, y: f64| [p[0], y, p[2]];
                        let (g0, g1) = (line(rims, offset + wide, t0), line(rims, offset + wide, t1));
                        let (rim0, rim1) = (q0[1] - under, q1[1] - under);
                        quads.push((facing([level(q0, rim0), level(q1, rim1), level(g1, rim1), level(g0, rim0)], [0.0, 1.0, 0.0]), EavePart::Sheet(DARK_RGB)));
                        quads.push((facing([level(g0, rim0), level(g1, rim1), level(g1, rim1 - high), level(g0, rim0 - high)], out), sheet));
                        quads.push((facing([level(q0, rim0 - high), level(q1, rim1 - high), level(g1, rim1 - high), level(g0, rim0 - high)], [0.0, -1.0, 0.0]), sheet));
                        // Its ends, where no other gutter carries on.
                        let other = |key: &Key| self.touching[key].iter().any(|&o| o != k && self.gutter(&self.edges[o]));
                        if first && !other(&ka) {
                            quads.push((facing([level(q0, rim0), level(g0, rim0), level(g0, rim0 - high), level(q0, rim0 - high)], back), sheet));
                        }
                        if last && !other(&kb) {
                            quads.push((facing([level(q1, rim1), level(g1, rim1), level(g1, rim1 - high), level(q1, rim1 - high)], along), sheet));
                        }
                    }
                }
                strips.push(EaveStrip { out, roof_normal: normal, mid: lerp(p0, p1, 0.5), quads });
            }
        }
        strips
    }

    /// Where its downpipes hang: near an end of each guttered eave that is a corner of the house, and near both ends of a long one.
    pub fn drains(&self) -> Vec<Drain> {
        let mut drains = Vec::new();
        for (k, edge) in self.edges.iter().enumerate().filter(|(_, e)| self.gutter(e)) {
            let length = edge.length();
            if length < 2.0 {
                continue;
            }
            // A corner of the house: no other piece of the same eave goes on from there.
            let corner = |p: P| !self.touching[&key_of(p)].iter().any(|&o| o != k && dot(self.edges[o].out, edge.out) > 0.9);
            let mut hung = false;
            for (p, q) in [(edge.a, edge.b), (edge.b, edge.a)] {
                if !corner(p) || (hung && length < LONG_EAVE) {
                    continue;
                }
                let along = unit([q[0] - p[0], 0.0, q[2] - p[2]]);
                let wall = [p[0] + along[0] * PIPE_IN, p[1], p[2] + along[2] * PIPE_IN];
                let under = |w: &&Wall| dot(w.n, edge.out).abs() > 0.999 && (dot(wall, w.n) - w.d).abs() < 0.02 && dot(wall, w.u) > w.u0 - 0.01 && dot(wall, w.u) < w.u1 + 0.01;
                let foot = self.walls.iter().filter(under).map(|w| w.low).fold(f64::INFINITY, f64::min);
                if !foot.is_finite() {
                    continue;
                }
                let slope = js_hypot2(edge.normal[0], edge.normal[2]) / edge.normal[1];
                drains.push(Drain { wall, along, out: edge.out, reach: edge.offset + GUTTER[0] / 2.0, from: p[1] - slope * edge.offset - GUTTER[2] - GUTTER[1] + 0.01, foot });
                hung = true;
            }
        }
        drains
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{face, look_of};
    use super::super::{LookRange, Mesh};
    use super::*;

    /// A look of `walls` then `roof`, and the building's range in it.
    fn building(walls: Vec<[f64; 3]>, roof: Vec<[f64; 3]>) -> (Vec<f32>, Vec<u32>, LookRange) {
        let range = LookRange { first: 0, walls: (walls.len() / 3) as u32, roof: (roof.len() / 3) as u32, ..Default::default() };
        let (vertices, triangles) = look_of(&[walls, roof].concat());
        (vertices, triangles, range)
    }

    /// A gabled house 6 × 4 m, walls 3 m, the ridge along x at z = 2 m, 4.5 m up.
    fn gable() -> (Vec<f32>, Vec<u32>, LookRange) {
        let (w, d, h, r) = (6.0, 4.0, 3.0, 4.5);
        let walls = [
            face(&[[0.0, 0.0, 0.0], [w, 0.0, 0.0], [w, h, 0.0], [0.0, h, 0.0]], [0.0, 0.0, -1.0]),
            face(&[[0.0, 0.0, d], [w, 0.0, d], [w, h, d], [0.0, h, d]], [0.0, 0.0, 1.0]),
            face(&[[0.0, 0.0, 0.0], [0.0, 0.0, d], [0.0, h, d], [0.0, r, d / 2.0], [0.0, h, 0.0]], [-1.0, 0.0, 0.0]),
            face(&[[w, 0.0, 0.0], [w, 0.0, d], [w, h, d], [w, r, d / 2.0], [w, h, 0.0]], [1.0, 0.0, 0.0]),
        ]
        .concat();
        let roof = [face(&[[0.0, h, 0.0], [w, h, 0.0], [w, r, d / 2.0], [0.0, r, d / 2.0]], [0.0, 1.0, -1.0]), face(&[[0.0, r, d / 2.0], [w, r, d / 2.0], [w, h, d], [0.0, h, d]], [0.0, 1.0, 1.0])].concat();
        building(walls, roof)
    }

    fn strips_of((vertices, triangles, range): &(Vec<f32>, Vec<u32>, LookRange)) -> Vec<EaveStrip> {
        Outline::of(&Mesh { vertices, triangles }, range, Finish::Plain).strips(Cut::Grid)
    }

    fn tops(strip: &EaveStrip) -> impl Iterator<Item = [P; 4]> + '_ {
        strip.quads.iter().filter(|q| q.1 == EavePart::Top).map(|q| q.0)
    }

    #[test]
    fn the_overhang_reaches_past_the_walls_continuing_the_roofs_slope() {
        let strips = strips_of(&gable());
        // The front eave: EAVE out and, with the roof rising 1.5 m over 2 m, 0.3 m lower.
        for s in strips.iter().filter(|s| s.out[2] < -0.5) {
            for top in tops(s) {
                let outer: Vec<&P> = top.iter().filter(|p| p[2] < -1e-6).collect();
                assert_eq!(outer.len(), 2);
                for p in outer {
                    assert!((p[2] + EAVE).abs() < 1e-6 && (p[1] - (3.0 - EAVE * 0.75)).abs() < 1e-6);
                }
            }
        }
        // A verge: VERGE out past the gable, on the roof's own plane.
        let verges: Vec<&EaveStrip> = strips.iter().filter(|s| s.out[0] < -0.5).collect();
        assert!(!verges.is_empty());
        for s in verges {
            for top in tops(s) {
                for p in top.iter().filter(|p| p[0] < -1e-6) {
                    assert!((p[0] + VERGE).abs() < 1e-6 && (p[1] - (3.0 + 0.75 * p[2].min(4.0 - p[2]))).abs() < 1e-6);
                }
            }
        }
    }

    #[test]
    fn a_wall_is_told_how_high_the_roof_is_over_every_point_of_it_up_a_gable_and_down_again() {
        let (vertices, triangles, range) = gable();
        let outline = Outline::of(&Mesh { vertices: &vertices, triangles: &triangles }, &range, Finish::Full);
        // The whole gable as one face, wound to face out along -x: cut in two under the ridge.
        let parts = outline.parted(vec![[0.0, 0.0, 0.0], [0.0, 0.0, 4.0], [0.0, 3.0, 4.0], [0.0, 4.5, 2.0], [0.0, 3.0, 0.0]]);
        assert_eq!(parts.len(), 2);
        for (part, over) in parts {
            let over = over.expect("a gable has the roof over it");
            for p in part {
                assert!((over.at(p) - (3.0 + 0.75 * p[2].min(4.0 - p[2]))).abs() < 1e-5, "at {p:?}: {}", over.at(p));
            }
        }
        // A piece at the foot of it is too far under the roof to be shaded, and is left whole.
        assert!(matches!(outline.parted(vec![[0.0, 0.0, 0.0], [0.0, 0.0, 4.0], [0.0, 1.0, 4.0], [0.0, 1.0, 0.0]])[..], [(_, None)]));
    }

    #[test]
    fn edges_that_meet_share_one_corner_out_past_the_house() {
        let strips = strips_of(&gable());
        let corners: Vec<P> = strips.iter().flat_map(|s| tops(s).flatten().collect::<Vec<_>>()).collect();
        let has = |q: P| corners.iter().any(|p| (0..3).all(|k| (p[k] - q[k]).abs() < 1e-4));
        // The ridge's end goes straight out along the ridge, and the front left corner out by both.
        assert!(has([-VERGE, 4.5, 2.0]));
        assert!(has([-VERGE, 3.0 - EAVE * 0.75, -EAVE]));
        let mut out_there: Vec<P> = corners.iter().copied().filter(|p| (p[0] + VERGE).abs() < 1e-4 && (p[2] + EAVE).abs() < 1e-4).collect();
        out_there.dedup_by(|a, b| (0..3).all(|k| (a[k] - b[k]).abs() < 1e-4));
        assert!(out_there.windows(2).all(|w| (0..3).all(|k| (w[0][k] - w[1][k]).abs() < 1e-4)), "one corner out there");
    }

    #[test]
    fn a_flat_roof_stays_flush_with_its_walls_and_has_a_parapet_closed_round_it_when_finished_in_full() {
        let (w, d, h) = (5.0, 4.0, 3.0);
        let walls = [
            face(&[[0.0, 0.0, 0.0], [w, 0.0, 0.0], [w, h, 0.0], [0.0, h, 0.0]], [0.0, 0.0, -1.0]),
            face(&[[w, 0.0, 0.0], [w, 0.0, d], [w, h, d], [w, h, 0.0]], [1.0, 0.0, 0.0]),
            face(&[[w, 0.0, d], [0.0, 0.0, d], [0.0, h, d], [w, h, d]], [0.0, 0.0, 1.0]),
            face(&[[0.0, 0.0, d], [0.0, 0.0, 0.0], [0.0, h, 0.0], [0.0, h, d]], [-1.0, 0.0, 0.0]),
        ]
        .concat();
        let roof = face(&[[0.0, h, 0.0], [w, h, 0.0], [w, h, d], [0.0, h, d]], [0.0, 1.0, 0.0]);
        let (vertices, triangles, range) = building(walls, roof);
        let look = Mesh { vertices: &vertices, triangles: &triangles };
        assert!(Outline::of(&look, &range, Finish::Plain).strips(Cut::Lean).is_empty());
        let strips = Outline::of(&look, &range, Finish::Full).strips(Cut::Lean);
        assert_eq!(strips.len(), 4);
        // Each face of it meets the next side's round the corner: every corner is one of two sides.
        let mut corners: HashMap<Key, usize> = HashMap::new();
        for strip in &strips {
            let own: std::collections::HashSet<Key> = strip.quads.iter().flat_map(|q| q.0).map(key_of).collect();
            own.into_iter().for_each(|key| *corners.entry(key).or_default() += 1);
        }
        assert!(corners.values().all(|&sides| sides == 2), "{corners:?}");
        // It stands over the roof, and a little out from the walls.
        assert!(corners.keys().any(|k| k[1] > 3000) && corners.keys().all(|k| k[0] >= -60 && k[0] <= 5060));
    }

    #[test]
    fn a_lower_roof_does_not_hang_over_the_step_up_to_a_higher_one_but_the_higher_one_does() {
        let d = 4.0;
        let low = |z: f64| 3.0 + z / 4.0;
        let high = |z: f64| 5.0 + z / 4.0;
        let walls = [
            face(&[[0.0, 0.0, 0.0], [4.0, 0.0, 0.0], [4.0, low(0.0), 0.0], [0.0, low(0.0), 0.0]], [0.0, 0.0, -1.0]),
            face(&[[0.0, 0.0, d], [4.0, 0.0, d], [4.0, low(d), d], [0.0, low(d), d]], [0.0, 0.0, 1.0]),
            face(&[[0.0, 0.0, 0.0], [0.0, 0.0, d], [0.0, low(d), d], [0.0, low(0.0), 0.0]], [-1.0, 0.0, 0.0]),
            face(&[[4.0, 0.0, 0.0], [8.0, 0.0, 0.0], [8.0, high(0.0), 0.0], [4.0, high(0.0), 0.0]], [0.0, 0.0, -1.0]),
            face(&[[4.0, 0.0, d], [8.0, 0.0, d], [8.0, high(d), d], [4.0, high(d), d]], [0.0, 0.0, 1.0]),
            face(&[[8.0, 0.0, 0.0], [8.0, 0.0, d], [8.0, high(d), d], [8.0, high(0.0), 0.0]], [1.0, 0.0, 0.0]),
            // The step, seen from either side.
            face(&[[4.0, low(0.0), 0.0], [4.0, low(d), d], [4.0, high(d), d], [4.0, high(0.0), 0.0]], [-1.0, 0.0, 0.0]),
            face(&[[4.0, low(0.0), 0.0], [4.0, low(d), d], [4.0, high(d), d], [4.0, high(0.0), 0.0]], [1.0, 0.0, 0.0]),
        ]
        .concat();
        let roof = [face(&[[0.0, low(0.0), 0.0], [4.0, low(0.0), 0.0], [4.0, low(d), d], [0.0, low(d), d]], [0.0, 1.0, 0.0]), face(&[[4.0, high(0.0), 0.0], [8.0, high(0.0), 0.0], [8.0, high(d), d], [4.0, high(d), d]], [0.0, 1.0, 0.0])].concat();
        let strips = strips_of(&building(walls, roof));
        let at_step: Vec<&EaveStrip> = strips.iter().filter(|s| (s.mid[0] - 4.0).abs() < 1e-6).collect();
        assert!(!at_step.is_empty());
        for s in at_step {
            assert!(s.mid[1] > 4.9 && s.out[0] < -0.5);
        }
        // The strips that end against the step are capped.
        assert!(strips.iter().any(|s| s.quads.iter().any(|q| q.1 == EavePart::Cap)));
    }
}
