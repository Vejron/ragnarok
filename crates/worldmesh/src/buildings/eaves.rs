//! The overhang of a roof, worked out from a building's look: each eave and gable verge carried on
//! past the wall, continuing the roof's slope, with a fascia board along its outer edge and a soffit
//! underneath. Only drawn. Ported from `client/src/render/eaves.ts` to the bit.

use std::collections::HashMap;

use super::facade::look_poly;
use super::geom::{Key, P, centre_of, dot, edge_key, key_of, lerp, normal_of, sub, unit};
use super::openings::{FRAME_RGB, facing};
use super::{BUILDING_BRIDGE, BUILDING_SHELTER, LookRange, Mesh, Rgb};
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
/// A roof edge is an eave or a verge only when a wall hangs at least this far below it, metres.
const WALL_BELOW: f64 = 0.3;

/// The soffit: white boards in shade.
pub const SOFFIT_RGB: Rgb = [FRAME_RGB[0] * 0.8, FRAME_RGB[1] * 0.8, FRAME_RGB[2] * 0.8];

/// Which part of the overhang a quad is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EavePart {
    Top,
    Fascia,
    Soffit,
    Cap,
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
}

struct Wall {
    n: P,
    d: f64,
    u: P,
    u0: f64,
    u1: f64,
    low: f64,
}

/// The overhang of building `range` of `look`: a strip for each stretch of roof edge that has a wall
/// hanging below it (`eavesOf`).
pub fn eaves_of(look: &Mesh, range: &LookRange) -> Vec<EaveStrip> {
    // A bridge's deck runs on at a grade, but it is no roof to overhang its sides.
    if range.kind == BUILDING_BRIDGE {
        return Vec::new();
    }
    // The roof's sloping triangles, and the edges only one of them has: its outline.
    let mut edges: Vec<(P, P, P, P, usize)> = Vec::new();
    let mut edge_at: HashMap<[Key; 2], usize> = HashMap::new();
    for t in range.first + range.walls..range.first + range.walls + range.roof {
        let p = look_poly(look, t);
        let mut normal = normal_of(&p);
        // A flat roof keeps its edge; the shallowest fitted pitch is about 9°.
        if normal[1].abs() > 0.9995 || normal[1].abs() < 0.05 {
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
    let mut walls = Vec::new();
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
        walls.push(Wall { n, d: dot(p[0], n), u, u0: along.iter().copied().fold(f64::INFINITY, f64::min), u1: along.iter().copied().fold(f64::NEG_INFINITY, f64::max), low: p[0][1].min(p[1][1]).min(p[2][1]) });
    }
    // The eaves and verges: outline edges with a wall hanging below them, and a shelter's high edge over its open side.
    let open = range.kind == BUILDING_SHELTER;
    let mut eaves: Vec<Edge> = Vec::new();
    for &(a, b, normal, centre, count) in &edges {
        if count != 1 {
            continue;
        }
        let length = js_hypot3(b[0] - a[0], b[1] - a[1], b[2] - a[2]);
        if length < 0.05 {
            continue;
        }
        let top = a[1].min(b[1]);
        let wall = walls.iter().find(|w| {
            if (dot(a, w.n) - w.d).abs() > 0.02 || (dot(b, w.n) - w.d).abs() > 0.02 {
                return false;
            }
            let (ua, ub) = (dot(a, w.u), dot(b, w.u));
            if ua.min(ub) > w.u1 - 0.01 || ua.max(ub) < w.u0 + 0.01 {
                return false;
            }
            w.low < top - WALL_BELOW
        });
        // Level and with no wall under it: a shelter's open front.
        let front = wall.is_none() && open && (a[1] - b[1]).abs() < 0.02;
        if wall.is_none() && !front {
            continue;
        }
        let mid = lerp(a, b, 0.5);
        let across = unit([b[2] - a[2], 0.0, a[0] - b[0]]);
        let mut out = wall.map_or(across, |w| [w.n[0], 0.0, w.n[2]]);
        if dot(out, sub(mid, centre)) < 0.0 {
            out = [-out[0], 0.0, -out[2]];
        }
        eaves.push(Edge { a, b, out, normal, offset: if (a[1] - b[1]).abs() < 0.02 { EAVE } else { VERGE } });
    }
    if eaves.is_empty() {
        return Vec::new();
    }
    // Where each corner of the outline goes: out by each edge's offset, mitred where two meet, and
    // lifted onto the roof's plane so the slope carries on.
    let mut touching: HashMap<Key, Vec<usize>> = HashMap::new();
    for (k, edge) in eaves.iter().enumerate() {
        for p in [edge.a, edge.b] {
            touching.entry(key_of(p)).or_default().push(k);
        }
    }
    let lift = |p: P, dx: f64, dz: f64, at: &[usize]| -> P {
        let mut y = 0.0;
        for &k in at {
            let n = eaves[k].normal;
            y += (p[1] - (n[0] * dx + n[2] * dz) / n[1]) / at.len() as f64;
        }
        [p[0] + dx, y, p[2] + dz]
    };
    let mut moved: HashMap<Key, P> = HashMap::new();
    for (key, list) in &touching {
        let e1 = &eaves[list[0]];
        let p = if key_of(e1.a) == *key { e1.a } else { e1.b };
        let (mut dx, mut dz) = (e1.out[0] * e1.offset, e1.out[2] * e1.offset);
        if let Some(&second) = list.get(1) {
            let e2 = &eaves[second];
            let (n1, n2) = (e1.out, e2.out);
            let det = n1[0] * n2[2] - n1[2] * n2[0];
            if det.abs() >= 0.05 {
                dx = (e1.offset * n2[2] - e2.offset * n1[2]) / det;
                dz = (e2.offset * n1[0] - e1.offset * n2[0]) / det;
                let most = 2.5 * e1.offset.max(e2.offset);
                let l = js_hypot2(dx, dz);
                if l > most {
                    (dx, dz) = ((dx / l) * most, (dz / l) * most);
                }
            }
        }
        moved.insert(*key, lift(p, dx, dz, &list[..list.len().min(2)]));
    }
    let t: P = [0.0, FASCIA, 0.0];
    let mut strips = Vec::new();
    for (k, edge) in eaves.iter().enumerate() {
        let Edge { a, b, out, normal, offset } = *edge;
        let (a1, b1) = (moved[&key_of(a)], moved[&key_of(b)]);
        let pieces = (js_hypot3(b[0] - a[0], b[1] - a[1], b[2] - a[2]) / SEGMENT).ceil().max(1.0) as usize;
        let outer_at = |t: f64| -> P {
            if t <= 0.0 {
                return a1;
            }
            if t >= 1.0 {
                return b1;
            }
            lift(lerp(a, b, t), out[0] * offset, out[2] * offset, &[k])
        };
        for i in 0..pieces {
            let (t0, t1) = (i as f64 / pieces as f64, (i + 1) as f64 / pieces as f64);
            let (p0, p1) = (lerp(a, b, t0), lerp(a, b, t1));
            let (q0, q1) = (outer_at(t0), outer_at(t1));
            let mut quads = vec![
                (facing([p0, p1, q1, q0], normal), EavePart::Top),
                (facing([q0, q1, sub(q1, t), sub(q0, t)], out), EavePart::Fascia),
                (facing([sub(q0, t), sub(q1, t), sub(p1, t), sub(p0, t)], normal.map(|v| -v)), EavePart::Soffit),
            ];
            // An open end of the outline (the overhang stops against a higher roof part, say) is closed with a cap.
            let along = unit(sub(b, a));
            if i == 0 && touching[&key_of(a)].len() == 1 {
                quads.push((facing([p0, q0, sub(q0, t), sub(p0, t)], along.map(|v| -v)), EavePart::Cap));
            }
            if i == pieces - 1 && touching[&key_of(b)].len() == 1 {
                quads.push((facing([p1, q1, sub(q1, t), sub(p1, t)], along), EavePart::Cap));
            }
            strips.push(EaveStrip { out, roof_normal: normal, mid: lerp(p0, p1, 0.5), quads });
        }
    }
    if strips.len() > MOST_STRIPS { Vec::new() } else { strips }
}

/// The triangles `strips` take to draw.
pub fn eave_triangles(strips: &[EaveStrip]) -> usize {
    strips.iter().map(|s| s.quads.len() * 2).sum()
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
        eaves_of(&Mesh { vertices, triangles }, range)
    }

    fn tops(strip: &EaveStrip) -> impl Iterator<Item = [P; 4]> + '_ {
        strip.quads.iter().filter(|q| q.1 == EavePart::Top).map(|q| q.0)
    }

    #[test]
    fn a_gabled_house_has_level_eaves_along_its_long_walls_and_sloping_verges_on_its_gables() {
        let strips = strips_of(&gable());
        let mut outs: Vec<(i64, i64)> = strips.iter().map(|s| (s.out[0].round() as i64, s.out[2].round() as i64)).collect();
        outs.sort();
        outs.dedup();
        assert_eq!(outs, vec![(-1, 0), (0, -1), (0, 1), (1, 0)]);
        for s in &strips {
            let top = tops(s).next().unwrap();
            let (a, b) = (top[0], top[1]);
            if s.out[2].abs() > 0.5 {
                assert!((a[1] - b[1]).abs() < 1e-6, "an eave is level");
            } else {
                assert!((a[1] - b[1]).abs() > 0.01, "a verge slopes");
            }
        }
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
    fn the_overhang_has_a_fascia_down_its_edge_a_soffit_under_it_and_no_cap_on_a_closed_outline() {
        for s in strips_of(&gable()) {
            let fascia = s.quads.iter().find(|q| q.1 == EavePart::Fascia).unwrap();
            let ys: Vec<f64> = fascia.0.iter().map(|p| p[1]).collect();
            assert!(ys.iter().copied().fold(f64::MIN, f64::max) - ys.iter().copied().fold(f64::MAX, f64::min) >= FASCIA - 1e-6);
            let soffit = s.quads.iter().find(|q| q.1 == EavePart::Soffit).unwrap();
            // The soffit's inner edge is in the wall's plane.
            let wall = s.mid[0] * s.out[0] + s.mid[2] * s.out[2];
            assert_eq!(soffit.0.iter().filter(|p| (p[0] * s.out[0] + p[2] * s.out[2] - wall).abs() < 1e-6).count(), 2);
            assert!(!s.quads.iter().any(|q| q.1 == EavePart::Cap));
        }
    }

    #[test]
    fn a_flat_roof_stays_flush_with_its_walls() {
        let (w, d, h) = (5.0, 4.0, 3.0);
        let walls = [
            face(&[[0.0, 0.0, 0.0], [w, 0.0, 0.0], [w, h, 0.0], [0.0, h, 0.0]], [0.0, 0.0, -1.0]),
            face(&[[w, 0.0, 0.0], [w, 0.0, d], [w, h, d], [w, h, 0.0]], [1.0, 0.0, 0.0]),
            face(&[[w, 0.0, d], [0.0, 0.0, d], [0.0, h, d], [w, h, d]], [0.0, 0.0, 1.0]),
            face(&[[0.0, 0.0, d], [0.0, 0.0, 0.0], [0.0, h, 0.0], [0.0, h, d]], [-1.0, 0.0, 0.0]),
        ]
        .concat();
        let roof = face(&[[0.0, h, 0.0], [w, h, 0.0], [w, h, d], [0.0, h, d]], [0.0, 1.0, 0.0]);
        assert!(strips_of(&building(walls, roof)).is_empty());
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
