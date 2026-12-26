//! A looked building's faces as they are drawn, worked out once from its look: the walls with the
//! windows cut out of them, the roof, and inside them a room to see into through the glass, the walls'
//! and roof's inner faces a wall's thickness in, dim, and a floor. Ported from
//! `client/src/render/facade.ts` to the bit.

use std::collections::HashMap;

use super::geom::{EPS, Key, P, Poly, add, centre_of, cross, dot, join_holes, key_of, normal_of, split_plane, sub, triangulate, unit};
use super::openings::{Opening, REVEAL};
use super::{BUILDING_BRIDGE, BUILDING_SHELTER, LookRange, Mesh, Rgb};
use crate::{js_hypot2, js_hypot3};

/// How thick a wall is drawn, metres: its inner face is this far in, as deep as a window's reveal.
pub const WALL_THICKNESS: f64 = REVEAL;
/// The share of its colour an inner face keeps: a room is dim beside the sunlit outside.
pub const INTERIOR_SHADE: f64 = 0.18;
/// The floor: dark boards.
pub const FLOOR_RGB: Rgb = [0.07, 0.05, 0.035];
/// How far above the building's lowest corner the floor lies: on a plinth, as the importer builds houses.
const FLOOR_UP: f64 = 0.45;
/// A doorway is cut this far below its door's foot and above its top, metres (`DOOR_SILL` and `DOOR_RISE` in `shared::facade`).
const DOOR_SILL: f64 = 0.5;
const DOOR_RISE: f64 = 0.3;
/// How bright a shelter's inside is: open to the day along one side.
const SHELTER_SHADE: f64 = 0.6;

/// What stands inside a house, in linear colours, by `PART_*`: floor boards, the plastered underside of
/// a floor, the underside of a flight of stairs and its steps.
pub const INSIDE_RGB: [Rgb; 4] = [[0.2, 0.135, 0.08], [0.42, 0.4, 0.35], [0.12, 0.085, 0.055], [0.26, 0.18, 0.11]];

/// One triangle of a house's inside, metres, and what it is (`PART_*`).
pub struct InsidePiece {
    pub poly: [P; 3],
    pub kind: u8,
}

/// How far each corner of a facade moves in to the inner faces, by `key_of`, metres.
pub type Inset = HashMap<Key, P>;

/// How the windows are cut out of a wall.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cut {
    /// Along every line of every opening, right across the wall: one mesh without T-junctions, whose
    /// edges along the openings' sides `fracture` finds. For a house that is shot to pieces.
    Grid,
    /// Into as few pieces as will do, for a house that stands: whole bands of wall between the rows of
    /// windows, and a piece between each two windows of a row (`lean`).
    Lean,
}

pub struct Facade {
    /// Outward-wound, the windows cut out, and the door too when the house has rooms.
    pub walls: Vec<Poly>,
    /// For each of `walls`, the heights at its foot and its top where it meets the middle of another
    /// piece's edge, or `None` where it does not (`lapped`). Empty for a wall cut as a `Cut::Grid`.
    pub joins: Vec<[Option<f64>; 2]>,
    pub roof: Vec<Poly>,
    /// Facing up, at the foot of the walls: the floor seen through the windows of a house without rooms.
    pub floor: Vec<Poly>,
    /// What stands inside it: its floors and stairs. Empty for a house without.
    pub inside: Vec<InsidePiece>,
    pub inset: Inset,
    /// How bright the inner faces are against the outer.
    pub shade: f64,
    /// A shelter's cut edges along its open side, outward-wound. Empty for any other building.
    pub rims: Vec<Poly>,
}

/// The inside of building `range` of `look`, as the server works it out (`shared::interior`), in metres.
pub fn inside_of(look: &Mesh, range: &LookRange) -> Vec<InsidePiece> {
    if range.footprint.is_empty() {
        return Vec::new();
    }
    let flat = |from: u32, count: u32| -> Vec<shared::carve::Tri> {
        (from..from + count)
            .map(|t| {
                let mut tri = [0i32; 9];
                for k in 0..3 {
                    let v = look.triangles[(t * 3) as usize + k] as usize * 3;
                    for a in 0..3 {
                        tri[k * 3 + a] = crate::js_round(f64::from(look.vertices[v + a]) * 100.0) as i32;
                    }
                }
                tri
            })
            .collect()
    };
    shared::interior::rooms_of(&range.footprint, &range.yards, &flat(range.first, range.walls), &flat(range.first + range.walls, range.roof), range.kind, range.front)
        .into_iter()
        .map(|part| {
            let corner = |k: usize| [f64::from(part.tri[k * 3]) / 100.0, f64::from(part.tri[k * 3 + 1]) / 100.0, f64::from(part.tri[k * 3 + 2]) / 100.0];
            InsidePiece { poly: [corner(0), corner(1), corner(2)], kind: part.kind }
        })
        .collect()
}

/// Triangle `t` of `look` as a polygon wound outwards: the look is wound inwards.
pub fn look_poly(look: &Mesh, t: u32) -> Poly {
    let corner = |v: u32| -> P {
        let v = v as usize * 3;
        [f64::from(look.vertices[v]), f64::from(look.vertices[v + 1]), f64::from(look.vertices[v + 2])]
    };
    let t = t as usize * 3;
    vec![corner(look.triangles[t]), corner(look.triangles[t + 2]), corner(look.triangles[t + 1])]
}

/// The faces of building `range` of `look`, whose openings are `openings` and inside `inside`.
pub fn facade_of(look: &Mesh, range: &LookRange, openings: &[Opening], mut inside: Vec<InsidePiece>, cut: Cut) -> Facade {
    // Each piece of wall with its normal, worked out once when the piece is made.
    let mut pieces: Vec<(Poly, P)> = (range.first..range.first + range.walls)
        .map(|t| {
            let poly = look_poly(look, t);
            let normal = normal_of(&poly);
            (poly, normal)
        })
        .collect();
    draw_back(&mut inside, &pieces);
    let roof: Vec<Poly> = (range.first + range.walls..range.first + range.walls + range.roof).map(|t| look_poly(look, t)).collect();
    let holes = openings.iter().filter(|o| !o.door || !inside.is_empty()).map(|o| if o.door { doorway(o) } else { *o });
    let (walls, joins): (Vec<Poly>, Vec<[Option<f64>; 2]>) = match cut {
        Cut::Grid => {
            for hole in holes {
                pieces = cut_window(pieces, &hole);
            }
            (pieces.into_iter().map(|(poly, _)| poly).collect(), Vec::new())
        }
        Cut::Lean => lean(pieces, &holes.collect::<Vec<_>>()).into_iter().unzip(),
    };
    // A house with rooms has its ground floor among them. A bridge is solid concrete with no floor in it.
    let shelter = range.kind == BUILDING_SHELTER;
    let faces: Vec<Poly> = walls.iter().chain(&roof).cloned().collect();
    let inset = inset_of(&faces);
    let floor = if !inside.is_empty() || range.kind == BUILDING_BRIDGE { Vec::new() } else { floor_of(&walls, shelter) };
    let rims = if shelter { rims_of(&faces, range, &inset) } else { Vec::new() };
    Facade { walls, joins, roof, floor, inside, inset, shade: if shelter { SHELTER_SHADE } else { INTERIOR_SHADE }, rims }
}

/// How far in from the outside of the walls the floors are drawn to, metres.
const DRAWN_BACK: f64 = 0.05;

/// Moves the corners of `inside` that lie in the outer face of a wall in from it. A floor reaches to the
/// outside of the walls, to be collided with; drawn there, its edge would show through the wall as a dotted line.
fn draw_back(inside: &mut [InsidePiece], walls: &[(Poly, P)]) {
    // The walls' planes: which way each faces, how far out it is, and from where to where along it there is wall.
    let mut planes: Vec<(P, f64, [f64; 2])> = Vec::new();
    for (poly, n) in walls.iter().filter(|_| !inside.is_empty()) {
        let d = dot(poly[0], *n);
        let at = planes.iter().position(|(m, e, _)| dot(*m, *n) > 0.9999 && (e - d).abs() < 0.01).unwrap_or_else(|| {
            planes.push((*n, d, [f64::INFINITY, f64::NEG_INFINITY]));
            planes.len() - 1
        });
        let (n, _, span) = &mut planes[at];
        for p in poly {
            let s = p[2] * n[0] - p[0] * n[2];
            *span = [span[0].min(s), span[1].max(s)];
        }
    }
    for p in inside.iter_mut().flat_map(|piece| &mut piece.poly) {
        let from = *p;
        for (n, d, span) in &planes {
            let s = from[2] * n[0] - from[0] * n[2];
            if (dot(from, *n) - d).abs() < 0.02 && s > span[0] - 0.02 && s < span[1] + 0.02 {
                *p = add(*p, *n, -DRAWN_BACK);
            }
        }
    }
}

/// The cut edges of a shelter's walls and roof along its open side (the side `range.front` faces).
fn rims_of(faces: &[Poly], range: &LookRange, inset: &Inset) -> Vec<Poly> {
    let [fx, fz] = range.front.map(f64::from);
    let length = js_hypot2(fx, fz);
    if length == 0.0 || faces.is_empty() {
        return Vec::new();
    }
    let n: P = [fx / length, 0.0, fz / length];
    // The open side's plane: as far along `n` as the faces reach.
    let mut reach = f64::NEG_INFINITY;
    for poly in faces {
        for &p in poly {
            reach = reach.max(dot(p, n));
        }
    }
    let on_side = |p: P| (dot(p, n) - reach).abs() < 0.02;
    let mut rims = Vec::new();
    for poly in faces {
        let normal = normal_of(poly);
        if dot(normal, n).abs() > 0.9 {
            continue;
        }
        for i in 0..poly.len() {
            let (p, q) = (poly[i], poly[(i + 1) % poly.len()]);
            if !on_side(p) || !on_side(q) || js_hypot3(q[0] - p[0], q[1] - p[1], q[2] - p[2]) < 0.01 {
                continue;
            }
            let mut rim = vec![q, p, inner_point(p, normal, Some(inset)), inner_point(q, normal, Some(inset))];
            if dot(normal_of(&rim), n) < 0.0 {
                rim.reverse();
            }
            rims.push(rim);
        }
    }
    rims
}

/// The hole door `o` is in a house with rooms: from under its foot to the height of a step over its top.
fn doorway(o: &Opening) -> Opening {
    let [a, b, c, d] = o.corners;
    Opening { corners: [[a[0], a[1] - DOOR_SILL, a[2]], [b[0], b[1] - DOOR_SILL, b[2]], [c[0], c[1] + DOOR_RISE, c[2]], [d[0], d[1] + DOOR_RISE, d[2]]], ..*o }
}

/// Whether `split_plane` would hand `poly` back unchanged as one part and nothing as the other: no
/// corner of it lies beyond `EPS` on one side of the plane `n · p = d` and some on the other, and
/// fewer than three lie on the plane (three or more there would make a sliver of the other part).
fn uncut(poly: &[P], n: P, d: f64) -> bool {
    let (mut behind, mut front, mut on) = (false, false, 0);
    for &p in poly {
        let s = dot(p, n) - d;
        if s > EPS {
            front = true;
        } else if s < -EPS {
            behind = true;
        } else {
            on += 1;
        }
    }
    behind != front && on < 3
}

/// `walls` (each piece with its normal) with window `o` cut out of the ones in its plane.
fn cut_window(walls: Vec<(Poly, P)>, o: &Opening) -> Vec<(Poly, P)> {
    let [a, b, _, d] = o.corners;
    let n = o.normal;
    let along = unit([b[0] - a[0], 0.0, b[2] - a[2]]);
    let plane_d = dot(a, n);
    let (u0, u1) = (dot(a, along), dot(b, along));
    let (v0, v1) = (a[1], d[1]);
    let mut out = Vec::with_capacity(walls.len());
    for (wall, wn) in walls {
        if dot(wn, n) < 0.999 || (dot(wall[0], n) - plane_d).abs() > 0.03 {
            out.push((wall, wn));
            continue;
        }
        // Every piece in the plane is cut along all four of the opening's lines, also where the opening
        // is not, so the wall stays one mesh without T-junctions, and its edges along the opening's sides
        // stay edges of it (`fracture::window_edge`). A piece no line cuts goes on as it is, normal and all.
        let lines = [(along, u0), (along, u1), ([0.0, 1.0, 0.0], v0), ([0.0, 1.0, 0.0], v1)];
        let inside = |piece: &[P]| {
            let c = centre_of(piece);
            let (u, v) = (dot(c, along), c[1]);
            u > u0 && u < u1 && v > v0 && v < v1
        };
        if lines.iter().all(|&(pn, pd)| uncut(&wall, pn, pd)) {
            if !inside(&wall) {
                out.push((wall, wn));
            }
            continue;
        }
        let mut pieces = vec![(wall, Some(wn))];
        for (pn, pd) in lines {
            let mut next = Vec::with_capacity(pieces.len() + 1);
            for (piece, normal) in pieces {
                if uncut(&piece, pn, pd) {
                    next.push((piece, normal));
                    continue;
                }
                let (behind, front) = split_plane(&piece, pn, pd);
                for part in [behind, front] {
                    if part.len() >= 3 {
                        next.push((part, None));
                    }
                }
            }
            pieces = next;
        }
        for (piece, normal) in pieces {
            if inside(&piece) {
                continue;
            }
            let normal = normal.unwrap_or_else(|| normal_of(&piece));
            out.push((piece, normal));
        }
    }
    out
}

/// How far a piece of a leanly cut wall reaches over the one it meets the middle of an edge of, metres.
/// Two pieces that only touch there leave pixels between them that neither covers. They are one plane
/// and one paint, so where they lie over each other nothing shows.
const LAP: f64 = 0.002;
/// Two pieces of wall are one plane when every corner of one is this near the other's, metres.
const FLUSH: f64 = 0.004;

/// Piece `poly` of a leanly cut wall as it is drawn: reaching `LAP` past the heights in `joins`.
pub fn lapped(poly: &[P], joins: [Option<f64>; 2]) -> Poly {
    let at = |p: P, line: Option<f64>| line.is_some_and(|line| (p[1] - line).abs() < 2.0 * EPS);
    poly.iter().map(|&p| [p[0], if at(p, joins[0]) { p[1] - LAP } else if at(p, joins[1]) { p[1] + LAP } else { p[1] }, p[2]]).collect()
}

/// `walls` (each a triangle of the look with its normal) with `holes` cut out of them, in few pieces: the
/// triangles of a flat wall joined, then the wall cut level at the foot and the top of its windows, and a
/// band with windows in it cut upright at their sides. Each piece with the heights it is `lapped` at.
fn lean(walls: Vec<(Poly, P)>, holes: &[Opening]) -> Vec<(Poly, [Option<f64>; 2])> {
    let mut out = Vec::new();
    for (wall, n) in joined(walls) {
        // The holes in this wall's plane: from where to where along it, and up it.
        let along = unit([-n[2], 0.0, n[0]]);
        let reach = |of: &dyn Fn(P) -> f64| wall.iter().fold([f64::INFINITY, f64::NEG_INFINITY], |[low, high], &p| [low.min(of(p)), high.max(of(p))]);
        let (across, up) = (reach(&|p| dot(p, along)), reach(&|p| p[1]));
        let mut cut: Vec<[f64; 4]> = holes
            .iter()
            .filter(|o| dot(n, o.normal) >= 0.999 && (dot(wall[0], o.normal) - dot(o.corners[0], o.normal)).abs() <= 0.03)
            .map(|o| {
                let (u, v) = (dot(o.corners[0], along), dot(o.corners[1], along));
                [u.min(v), u.max(v), o.corners[0][1], o.corners[3][1]]
            })
            .filter(|h| h[0] < across[1] - EPS && h[1] > across[0] + EPS && h[2] < up[1] - EPS && h[3] > up[0] + EPS)
            .collect();
        if cut.is_empty() {
            out.push((wall, [None; 2]));
            continue;
        }
        cut.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let mut lines: Vec<f64> = cut.iter().flat_map(|h| [h[2], h[3]]).filter(|&v| v > up[0] + EPS && v < up[1] - EPS).collect();
        lines.sort_by(f64::total_cmp);
        lines.dedup_by(|a, b| (*a - *b).abs() < EPS);
        lines.push(f64::INFINITY);
        // Band by band from the foot up, those with the same holes in them taken as one.
        let within = |low: f64, high: f64| -> Vec<usize> { (0..cut.len()).filter(|&k| cut[k][2] < low.max(up[0]) + EPS && cut[k][3] > high.min(up[1]) - EPS).collect() };
        let mut rest = wall;
        let (mut low, mut k) = (f64::NEG_INFINITY, 0);
        while k < lines.len() {
            let open = within(low, lines[k]);
            while k + 1 < lines.len() && within(lines[k], lines[k + 1]) == open {
                k += 1;
            }
            let high = lines[k];
            k += 1;
            let (mut band, above) = if high.is_finite() { split_plane(&rest, [0.0, 1.0, 0.0], high) } else { (std::mem::take(&mut rest), Vec::new()) };
            rest = above;
            let joins = if open.is_empty() { [None; 2] } else { [low, high].map(|v| v.is_finite().then_some(v)) };
            for hole in open {
                if band.len() < 3 {
                    break;
                }
                let (before, after) = split_plane(&band, along, cut[hole][0]);
                if before.len() >= 3 {
                    out.push((before, joins));
                }
                band = if after.len() >= 3 { split_plane(&after, along, cut[hole][1]).1 } else { Vec::new() };
            }
            if band.len() >= 3 {
                out.push((band, joins));
            }
            low = high;
            if rest.len() < 3 {
                break;
            }
        }
    }
    out
}

/// `walls` with those that are one plane and share an edge joined, as long as the whole is convex.
fn joined(walls: Vec<(Poly, P)>) -> Vec<(Poly, P)> {
    let mut faces: Vec<Option<(Poly, P)>> = walls.into_iter().map(Some).collect();
    let mut edges: HashMap<[Key; 2], usize> = HashMap::new();
    let mut k = 0;
    while k < faces.len() {
        let Some((mut wall, n)) = faces[k].take() else {
            k += 1;
            continue;
        };
        // The face the other way along one of its edges, grown into it until none fits.
        let found = (0..wall.len()).find_map(|i| {
            let (a, b) = (wall[i], wall[(i + 1) % wall.len()]);
            let &other = edges.get(&[key_of(b), key_of(a)])?;
            let (next, m) = faces[other].as_ref()?;
            if dot(n, *m) < 0.9999 || next.iter().any(|&p| dot(sub(p, a), n).abs() > FLUSH) {
                return None;
            }
            let j = (0..next.len()).find(|&j| key_of(next[j]) == key_of(b) && key_of(next[(j + 1) % next.len()]) == key_of(a))?;
            // Round this one from `b` to `a`, then round the other from after `a` to before `b`.
            let mut whole: Poly = (0..wall.len()).map(|s| wall[(i + 1 + s) % wall.len()]).collect();
            whole.extend((2..next.len()).map(|s| next[(j + s) % next.len()]));
            convex(&whole, n).then_some((other, whole))
        });
        if let Some((other, whole)) = found {
            faces[other] = None;
            wall = whole;
            let normal = normal_of(&wall);
            faces[k] = Some((wall, normal));
            continue;
        }
        for i in 0..wall.len() {
            edges.insert([key_of(wall[i]), key_of(wall[(i + 1) % wall.len()])], k);
        }
        faces[k] = Some((wall, n));
        k += 1;
    }
    faces.into_iter().flatten().collect()
}

/// Whether `poly`, whose normal is `n`, turns the same way at every corner, or not at all.
fn convex(poly: &[P], n: P) -> bool {
    (0..poly.len()).all(|i| {
        let (a, b, c) = (poly[i], poly[(i + 1) % poly.len()], poly[(i + 2) % poly.len()]);
        dot(cross(unit(sub(b, a)), unit(sub(c, b))), n) > -1e-4
    })
}

/// The floor under `walls`: the ring their bottom edges make, triangulated, facing up. A shelter's
/// (`open`) is a ring with one side missing. The walls round a yard make a ring that runs the other
/// way: a hole in the floor of the ring it lies in.
pub fn floor_of(walls: &[Poly], open: bool) -> Vec<Poly> {
    let mut low = f64::INFINITY;
    for wall in walls {
        for p in wall {
            low = low.min(p[1]);
        }
    }
    if !low.is_finite() {
        return Vec::new();
    }
    // The bottom edges, each corner leading to the next along the wall's winding, chained into rings.
    let mut next: HashMap<Key, P> = HashMap::new();
    let mut points: HashMap<Key, P> = HashMap::new();
    let mut keys: Vec<Key> = Vec::new();
    for wall in walls {
        for i in 0..wall.len() {
            let (p, q) = (wall[i], wall[(i + 1) % wall.len()]);
            if (p[1] - low).abs() > 0.05 || (q[1] - low).abs() > 0.05 {
                continue;
            }
            if js_hypot2(q[0] - p[0], q[2] - p[2]) < 0.01 {
                continue;
            }
            let key = key_of(p);
            if next.contains_key(&key) {
                continue;
            }
            next.insert(key, q);
            points.insert(key, p);
            keys.push(key);
        }
    }
    // An open ring is walked from its first corner, the one no edge leads to.
    let led: std::collections::HashSet<Key> = keys.iter().map(|k| key_of(next[k])).collect();
    let mut starts = keys.clone();
    starts.sort_by_key(|k| led.contains(k));
    let mut rings: Vec<Vec<P>> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for start in starts {
        if seen.contains(&start) {
            continue;
        }
        let mut ring = Vec::new();
        let (mut key, mut at) = (start, points[&start]);
        let mut closed = false;
        while !seen.contains(&key) {
            seen.insert(key);
            ring.push(at);
            // The last corner of an open ring leads nowhere.
            let Some(&q) = next.get(&key) else { break };
            (key, at) = (key_of(q), q);
            if key == start {
                closed = true;
            }
        }
        if (!closed && !open) || ring.len() < 3 {
            continue;
        }
        rings.push(ring);
    }
    let flat = |ring: &[P]| ring.iter().map(|q| [q[0], q[2]]).collect::<Vec<[f64; 2]>>();
    let twice = |ring: &[P]| {
        let mut sum = 0.0;
        for (i, p) in ring.iter().enumerate() {
            let q = ring[(i + 1) % ring.len()];
            sum += p[0] * q[2] - q[0] * p[2];
        }
        sum
    };
    let holds = |ring: &[P], [x, _, z]: P| {
        let mut inside = false;
        let mut j = ring.len() - 1;
        for i in 0..ring.len() {
            let (a, b) = (ring[i], ring[j]);
            if (a[2] > z) != (b[2] > z) && x < a[0] + ((z - a[2]) / (b[2] - a[2])) * (b[0] - a[0]) {
                inside = !inside;
            }
            j = i;
        }
        inside
    };
    // The biggest ring is an outline, and so is every ring that runs its way; one that runs the other
    // way is a yard in the smallest outline it lies in.
    let areas: Vec<f64> = rings.iter().map(|r| twice(r)).collect();
    let most = areas.iter().fold(0.0f64, |most, &area| if area.abs() > most.abs() { area } else { most });
    let sign = |v: f64| if v > 0.0 { 1.0 } else if v < 0.0 { -1.0 } else { v };
    let way = if sign(most) == 0.0 { 1.0 } else { sign(most) };
    let mut outlines: Vec<(usize, f64, Vec<usize>)> = (0..rings.len()).filter(|&k| sign(areas[k]) == way || areas[k] == 0.0).map(|k| (k, areas[k].abs(), Vec::new())).collect();
    for k in 0..rings.len() {
        if sign(areas[k]) != -way {
            continue;
        }
        let mut around: Vec<usize> = (0..outlines.len()).filter(|&o| holds(&rings[outlines[o].0], rings[k][0])).collect();
        around.sort_by(|&a, &b| outlines[a].1.partial_cmp(&outlines[b].1).unwrap_or(std::cmp::Ordering::Equal));
        if let Some(&o) = around.first() {
            outlines[o].2.push(k);
        }
    }
    let mut floor = Vec::new();
    for (ring, _, holes) in &outlines {
        let joined = if holes.is_empty() { flat(&rings[*ring]) } else { join_holes(&flat(&rings[*ring]), &holes.iter().map(|&h| flat(&rings[h])).collect::<Vec<_>>()) };
        let ids = triangulate(&joined);
        for tri in ids.chunks_exact(3) {
            let mut tri: Poly = tri.iter().map(|&k| [joined[k][0], low + FLOOR_UP, joined[k][1]]).collect();
            if normal_of(&tri)[1] < 0.0 {
                tri.reverse();
            }
            floor.push(tri);
        }
    }
    floor
}

/// `poly` moved `WALL_THICKNESS` in and turned over: the inner face of a wall or roof (`innerOf`).
pub fn inner_of(poly: &[P], normal: P, inset: Option<&Inset>) -> Poly {
    poly.iter().rev().map(|&p| inner_point(p, normal, inset)).collect()
}

/// `inner_of` with each corner of a hurt building moved where it is drawn (`place`) before it is moved in.
pub fn inner_placed(poly: &[P], normal: P, inset: Option<&Inset>, place: &dyn Fn(P) -> P) -> Poly {
    poly.iter().rev().map(|&p| sub(place(p), inset_at(p, normal, inset))).collect()
}

/// Corner `p` of a face whose normal is `normal`, moved in to the face's inner side, as `inner_of` moves it.
fn inner_point(p: P, normal: P, inset: Option<&Inset>) -> P {
    sub(p, inset_at(p, normal, inset))
}

/// How far corner `p` of a face whose normal is `normal` moves in to the face's inner side.
fn inset_at(p: P, normal: P, inset: Option<&Inset>) -> P {
    let mut d = inset.and_then(|inset| inset.get(&key_of(p)).copied()).unwrap_or([normal[0] * WALL_THICKNESS, normal[1] * WALL_THICKNESS, normal[2] * WALL_THICKNESS]);
    let short = WALL_THICKNESS - dot(d, normal);
    if short > WALL_THICKNESS / 2.0 {
        d = add(d, normal, short);
    }
    d
}

/// Two faces whose normals are this close are one plane at a corner (about 2.5°).
const SAME_PLANE: f64 = 0.999;
/// Furthest a corner moves in, in wall thicknesses.
const MOST_INSET: f64 = 3.0;

/// How far each corner of `faces` (wound outwards) moves in to the inner faces: the point
/// `WALL_THICKNESS` behind every face round it at once (`insetOf`).
pub fn inset_of(faces: &[Poly]) -> Inset {
    let mut planes: HashMap<Key, Vec<P>> = HashMap::new();
    for poly in faces {
        let n = normal_of(poly);
        for &p in poly {
            let known = planes.entry(key_of(p)).or_default();
            if !known.iter().any(|&m| dot(m, n) > SAME_PLANE) {
                known.push(n);
            }
        }
    }
    planes.into_iter().map(|(key, normals)| (key, mitre(&normals))).collect()
}

/// The shortest move `d` with `d · n = WALL_THICKNESS` for every one of `normals`, as near as they allow,
/// at most `MOST_INSET` thicknesses long.
fn mitre(normals: &[P]) -> P {
    let t = WALL_THICKNESS;
    if normals.len() == 1 {
        return normals[0].map(|v| v * t);
    }
    let mut a = [[1e-6, 0.0, 0.0], [0.0, 1e-6, 0.0], [0.0, 0.0, 1e-6]];
    let mut b = [0.0; 3];
    for n in normals {
        for i in 0..3 {
            b[i] += n[i] * t;
            for j in 0..3 {
                a[i][j] += n[i] * n[j];
            }
        }
    }
    let d = solve3(&a, b);
    let length = js_hypot3(d[0], d[1], d[2]);
    let most = MOST_INSET * t;
    if length > most { [d[0] * most / length, d[1] * most / length, d[2] * most / length] } else { d }
}

/// `x` with `a x = b`, by Cramer's rule.
fn solve3(a: &[[f64; 3]; 3], b: [f64; 3]) -> P {
    let det = |m: &[[f64; 3]; 3]| m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0]) + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
    let whole = det(a);
    let column = |k: usize| {
        let mut m = *a;
        for i in 0..3 {
            m[i][k] = b[i];
        }
        m
    };
    [det(&column(0)) / whole, det(&column(1)) / whole, det(&column(2)) / whole]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buildings::geom::edge_key;

    /// The walls, 3 m tall, of a house standing on `plan` (`[x, z]` corners, metres), each split in two halfway up and wound outwards.
    fn walls_of(plan: &[[f64; 2]]) -> Vec<Poly> {
        let mut walls = Vec::new();
        for i in 0..plan.len() {
            let (a, b) = (plan[i], plan[(i + 1) % plan.len()]);
            for (lo, hi) in [(0.0, 1.4), (1.4, 3.0)] {
                let mut quad = vec![[a[0], lo, a[1]], [b[0], lo, b[1]], [b[0], hi, b[1]], [a[0], hi, a[1]]];
                // Outwards: away from the inside, to the left of a counter-clockwise plan walked from a to b.
                if dot(normal_of(&quad), [b[1] - a[1], 0.0, -(b[0] - a[0])]) < 0.0 {
                    quad.reverse();
                }
                walls.push(quad);
            }
        }
        walls
    }

    /// Every edge of `faces` with how many faces have it.
    fn edges(faces: &[Poly]) -> HashMap<[Key; 2], u32> {
        let mut count = HashMap::new();
        for face in faces {
            for i in 0..face.len() {
                *count.entry(edge_key(face[i], face[(i + 1) % face.len()])).or_default() += 1;
            }
        }
        count
    }

    /// An L: a 10 × 6 m block and a 4 × 4 m wing out of its far side, counter-clockwise seen from above.
    fn plan() -> Vec<[f64; 2]> {
        [[0.0, 0.0], [10.0, 0.0], [10.0, 6.0], [6.0, 6.0], [6.0, 10.0], [2.0, 10.0], [2.0, 6.0], [0.0, 6.0]].map(|[x, z]| [x, -z]).to_vec()
    }

    #[test]
    fn inner_faces_meet_edge_to_edge_at_every_corner_inner_and_outer_leaving_no_slit() {
        let walls = walls_of(&plan());
        let inset = inset_of(&walls);
        let inner: Vec<Poly> = walls.iter().map(|w| inner_of(w, normal_of(w), Some(&inset))).collect();
        // Every upright edge is shared by two inner faces; only the top and bottom of the walls are open.
        for ([a, b], n) in edges(&inner) {
            if a[1] != b[1] {
                assert_eq!(n, 2, "edge {a:?} {b:?}");
            }
        }
        // Moved straight in, each face on its own, the inner faces part and overlap at the corners.
        let straight: Vec<Poly> = walls.iter().map(|w| inner_of(w, normal_of(w), None)).collect();
        assert!(edges(&straight).values().any(|&n| n == 1));
    }

    #[test]
    fn inner_faces_stand_a_wall_thickness_in_from_every_wall() {
        let walls = walls_of(&plan());
        let inset = inset_of(&walls);
        for wall in &walls {
            let n = normal_of(wall);
            for p in inner_of(wall, n, Some(&inset)) {
                assert!((dot(n, p) - dot(n, wall[0]) + WALL_THICKNESS).abs() < 1e-6);
            }
        }
        // An outer corner moves in diagonally, a wall thickness off both walls.
        let corner = inset[&key_of([10.0, 0.0, 0.0])];
        assert!((corner[0].abs() - WALL_THICKNESS).abs() < 1e-6 && (corner[2].abs() - WALL_THICKNESS).abs() < 1e-6);
    }

    #[test]
    fn a_face_another_backs_onto_as_a_parapet_on_a_bridge_deck_keeps_its_inner_face_a_wall_thickness_behind() {
        // A deck 6 m by 4 m, its top at 1 m, and a parapet along its far edge whose underside rests on it at the same corners.
        let mut faces: Vec<(Poly, P)> = vec![
            (vec![[0.0, 1.0, 0.0], [6.0, 1.0, 0.0], [6.0, 1.0, -4.0], [0.0, 1.0, -4.0]], [0.0, 1.0, 0.0]),
            (vec![[0.0, 0.0, 0.0], [6.0, 0.0, 0.0], [6.0, 1.0, 0.0], [0.0, 1.0, 0.0]], [0.0, 0.0, 1.0]),
            (vec![[0.0, 1.0, -4.0], [6.0, 1.0, -4.0], [6.0, 1.0, -3.7], [0.0, 1.0, -3.7]], [0.0, -1.0, 0.0]),
        ];
        for (face, out) in &mut faces {
            if dot(normal_of(face), *out) < 0.0 {
                face.reverse();
            }
        }
        let polys: Vec<Poly> = faces.iter().map(|(f, _)| f.clone()).collect();
        let inset = inset_of(&polys);
        // Up and down cancel at the far edge: the mitre alone leaves those corners in the deck's plane.
        assert!(inset[&key_of([0.0, 1.0, -4.0])][1].abs() < 1e-6);
        let top = &polys[0];
        let n = normal_of(top);
        for p in inner_of(top, n, Some(&inset)) {
            assert!((dot(n, p) - dot(n, top[0]) + WALL_THICKNESS).abs() < 1e-6);
        }
    }
}

#[cfg(test)]
mod yard_tests {
    use super::*;
    use crate::buildings::geom::triangulate;

    /// An eight-sided block 40 m across round a yard 24 × 6 m, metres: the outline counter-clockwise
    /// from above and the yard clockwise, as the world file has them.
    const OUTER: [[f64; 2]; 8] = [[10.0, 0.0], [30.0, 0.0], [40.0, 10.0], [40.0, 30.0], [30.0, 40.0], [10.0, 40.0], [0.0, 30.0], [0.0, 10.0]];
    const YARD: [[f64; 2]; 4] = [[8.0, 17.0], [8.0, 23.0], [32.0, 23.0], [32.0, 17.0]];

    /// The walls round `rings`, 6 m high, as `look_poly` turns a look's triangles (wound inwards) outwards.
    fn walls_of(rings: &[&[[f64; 2]]]) -> Vec<Poly> {
        let mut out = Vec::new();
        for ring in rings {
            for i in 0..ring.len() {
                let (p, q) = (ring[i], ring[(i + 1) % ring.len()]);
                out.push(vec![[p[0], 0.0, p[1]], [q[0], 6.0, q[1]], [q[0], 0.0, q[1]]]);
                out.push(vec![[p[0], 0.0, p[1]], [p[0], 6.0, p[1]], [q[0], 6.0, q[1]]]);
            }
        }
        out
    }

    fn area(tris: &[Poly]) -> f64 {
        tris.iter().map(|t| ((t[1][0] - t[0][0]) * (t[2][2] - t[0][2]) - (t[1][2] - t[0][2]) * (t[2][0] - t[0][0])).abs() / 2.0).sum()
    }

    #[test]
    fn a_building_round_a_yard_has_a_floor_under_its_roof_and_none_in_its_yard() {
        let floor = floor_of(&walls_of(&[&OUTER, &YARD]), false);
        // 40 × 40 m less four corners of 10 × 10 / 2, less the yard.
        assert!((area(&floor) - (1600.0 - 200.0 - 144.0)).abs() < 1e-3, "{}", area(&floor));
        for t in &floor {
            let (x, z) = ((t[0][0] + t[1][0] + t[2][0]) / 3.0, (t[0][2] + t[1][2] + t[2][2]) / 3.0);
            assert!(!(x > 8.01 && x < 31.99 && z > 17.01 && z < 22.99), "a floor triangle in the yard at {x}, {z}");
        }
    }

    #[test]
    fn two_yards_are_let_into_an_l_whichever_way_each_is_drawn() {
        let l = [[0.0, 0.0], [30.0, 0.0], [30.0, 12.0], [12.0, 12.0], [12.0, 30.0], [0.0, 30.0]];
        let yards = vec![vec![[3.0, 3.0], [9.0, 3.0], [9.0, 9.0], [3.0, 9.0]], vec![[20.0, 4.0], [20.0, 8.0], [26.0, 8.0], [26.0, 4.0]]];
        let joined = join_holes(&l, &yards);
        assert_eq!(joined.len(), l.len() + 8 + 4);
        let ids = triangulate(&joined);
        let area: f64 = ids.chunks_exact(3).map(|t| {
            let (a, b, c) = (joined[t[0]], joined[t[1]], joined[t[2]]);
            ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs() / 2.0
        }).sum();
        assert!((area - (30.0 * 12.0 + 12.0 * 18.0 - 36.0 - 24.0)).abs() < 1e-6);
    }
}

#[cfg(test)]
mod room_tests {
    use super::*;
    use crate::buildings::testing::{look_of, openings};

    /// A house 12 × 8 m with 6 m walls under a flat roof, as `interior.rs`'s tests build one, wound
    /// inwards: its look's corners (metres), then its footprint (centimetres).
    fn house() -> (Vec<[f64; 3]>, Vec<i32>) {
        let footprint = [[0, 0], [1200, 0], [1200, 800], [0, 800]];
        let mut corners = Vec::new();
        for i in 0..4 {
            let (p, q) = (footprint[i], footprint[(i + 1) % 4]);
            let at = |c: [i32; 2], y: f64| [f64::from(c[0]) / 100.0, y, f64::from(c[1]) / 100.0];
            corners.extend([at(p, 0.0), at(q, 0.0), at(q, 6.0), at(p, 0.0), at(q, 6.0), at(p, 6.0)]);
        }
        corners.extend([[0.0, 6.0, 0.0], [12.0, 6.0, 0.0], [12.0, 6.0, 8.0], [0.0, 6.0, 0.0], [12.0, 6.0, 8.0], [0.0, 6.0, 8.0]]);
        (corners, footprint.iter().flatten().copied().collect())
    }

    #[test]
    fn a_house_with_rooms_has_its_door_open_and_its_floors_and_a_shed_is_left_shut() {
        let (corners, footprint) = house();
        let (vertices, triangles) = look_of(&corners);
        let look = Mesh { vertices: &vertices, triangles: &triangles };
        let range = LookRange { first: 0, walls: 8, roof: 2, footprint, ..Default::default() };
        let all = openings(&look, &range);
        let open = facade_of(&look, &range, &all, inside_of(&look, &range), Cut::Grid);
        assert!(!open.inside.is_empty());
        assert!(open.floor.is_empty());
        let shed = LookRange { footprint: Vec::new(), ..range.clone() };
        let shut = facade_of(&look, &shed, &all, inside_of(&look, &shed), Cut::Grid);
        assert!(shut.inside.is_empty());
        assert!(!shut.floor.is_empty());
        // The shut house's walls are its own triangles, the door's whole; the open one's is cut round the doorway.
        assert!(open.walls.len() > shut.walls.len());
        let door = doorway(all.iter().find(|o| o.door).unwrap());
        let [a, b, _, d] = door.corners;
        let mid = [(a[0] + b[0]) / 2.0, (a[1] + d[1]) / 2.0, (a[2] + b[2]) / 2.0];
        let covers = open.walls.iter().any(|poly| {
            poly.len() > 3 && (0..3).all(|k| {
                let (lo, hi) = poly.iter().fold((f64::MAX, f64::MIN), |(lo, hi), p| (lo.min(p[k]), hi.max(p[k])));
                mid[k] >= lo - 1e-3 && mid[k] <= hi + 1e-3
            })
        });
        assert!(!covers, "the doorway is open");
    }

    /// The area of `walls`, square metres.
    fn area(walls: &[Poly]) -> f64 {
        walls.iter().map(|p| (1..p.len() - 1).map(|i| { let c = cross(sub(p[i], p[0]), sub(p[i + 1], p[0])); js_hypot3(c[0], c[1], c[2]) / 2.0 }).sum::<f64>()).sum()
    }

    #[test]
    fn a_leanly_cut_wall_leaves_the_same_holes_in_far_fewer_pieces() {
        // A gabled wall 12 m wide, 6 m to its eaves and 9 m to its ridge, in triangles that share no line with its windows.
        let n = [0.0, 0.0, -1.0];
        let [a, b, c, d, e] = [[0.0, 0.0, 0.0], [12.0, 0.0, 0.0], [12.0, 6.0, 0.0], [6.0, 9.0, 0.0], [0.0, 6.0, 0.0]];
        let walls = || [[a, c, b], [a, e, c], [e, d, c]].map(|t| (t.to_vec(), n)).to_vec();
        let window = |x: f64, y: f64, w: f64, h: f64| Opening { corners: [[x, y, 0.0], [x + w, y, 0.0], [x + w, y + h, 0.0], [x, y + h, 0.0]], normal: n, door: false, head: 0, open: false };
        // Two rows of three, one of them a hand lower than its row, and one up in the gable.
        let holes = [window(1.0, 1.0, 1.2, 1.4), window(5.0, 1.0, 1.2, 1.4), window(9.0, 0.9, 1.2, 1.4), window(1.0, 4.0, 1.2, 1.4), window(5.0, 4.0, 1.2, 1.4), window(9.0, 4.0, 1.2, 1.4), window(5.5, 6.8, 1.0, 1.0)];
        let gridded = holes.iter().fold(walls(), cut_window).into_iter().map(|(poly, _)| poly).collect::<Vec<_>>();
        let (leaned, joins): (Vec<Poly>, Vec<_>) = lean(walls(), &holes).into_iter().unzip();
        let open: f64 = holes.iter().map(|o| (o.corners[1][0] - o.corners[0][0]) * (o.corners[3][1] - o.corners[0][1])).sum();
        assert!((area(&leaned) - (12.0 * 6.0 + 12.0 * 3.0 / 2.0 - open)).abs() < 1e-6 && (area(&gridded) - area(&leaned)).abs() < 1e-6);
        assert!(leaned.len() * 3 < gridded.len(), "{} pieces against {}", leaned.len(), gridded.len());
        for (poly, joins) in leaned.iter().zip(joins) {
            assert!(dot(normal_of(poly), n) > 0.999 && convex(poly, n), "it faces as the wall does");
            let centre = centre_of(poly);
            assert!(!holes.iter().any(|o| centre[0] > o.corners[0][0] && centre[0] < o.corners[1][0] && centre[1] > o.corners[0][1] && centre[1] < o.corners[3][1]), "nothing covers a window");
            // It reaches over its neighbours by a hair, and nowhere else.
            let over = area(&[lapped(poly, joins)]) - area(std::slice::from_ref(poly));
            assert!((0.0..12.0 * 2.0 * LAP).contains(&over));
        }
    }
}
