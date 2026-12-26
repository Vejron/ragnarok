//! Where a building's walls end, so the shader can draw a board over each corner of a boarded house
//! (`wallsLook` in the engine's walls.wgsl.ts). Ported from `client/src/render/corners.ts` to the bit.
//! A wall is cut into many faces by its windows; the faces in one plane are gathered into the straight
//! runs of wall they make up, and each vertex then carries how far it is from its run's two ends.

use super::geom::{P, Poly, normal_of};
use crate::{js_hypot2, js_max};

/// A straight run of wall: the level direction along it, and where along that it starts and ends, metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Run {
    pub tx: f64,
    pub tz: f64,
    pub from: f64,
    pub to: f64,
    /// Whether it ends there in an inner corner: at a wall that stands out in front of it.
    pub inner: [bool; 2],
}

/// A face leaning more than this out of upright (its normal's y) is no wall.
const UPRIGHT: f64 = 0.05;
/// Two faces are in one plane when their normals agree to this (about 2°) and they lie this near it, metres.
const SAME_WAY: f64 = 0.9995;
const SAME_PLANE: f64 = 0.03;
/// Faces in one plane are one run when no more than this lies between them along it, metres.
const JOINED: f64 = 0.02;
/// Two runs meet where their ends are this near, metres; and they make no corner when their normals
/// agree to this (a turn under about 30°: a round silo's facets).
const MEET: f64 = 0.06;
const NO_CORNER: f64 = 0.866;
/// How squarely a wall must stand out in front of another for an inner corner (the sine of the turn).
const SQUARE: f64 = 0.4;
/// An end that is no corner is put this far off, metres, so no board is drawn near it.
const FAR: f64 = 1000.0;

struct Plane {
    nx: f64,
    nz: f64,
    /// How far the plane is from the origin along its normal, metres.
    d: f64,
    spans: Vec<[f64; 2]>,
    runs: Vec<Run>,
}

/// A wall face's level unit normal, or `None` for a face that is not upright.
fn level(normal: P) -> Option<[f64; 2]> {
    let length = js_hypot2(normal[0], normal[2]);
    if normal[1].abs() > UPRIGHT * js_hypot2(length, normal[1]) || length == 0.0 {
        return None;
    }
    Some([normal[0] / length, normal[2] / length])
}

/// The straight runs of wall that the faces of one building make up.
pub struct WallRuns {
    planes: Vec<Plane>,
}

impl WallRuns {
    pub fn new(walls: &[Poly]) -> Self {
        let mut runs = Self { planes: Vec::new() };
        for poly in walls {
            let Some(at) = runs.plane(normal_of(poly), poly[0], true) else { continue };
            let plane = &mut runs.planes[at];
            let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
            for p in poly {
                let t = -p[0] * plane.nz + p[2] * plane.nx;
                lo = lo.min(t);
                hi = hi.max(t);
            }
            plane.spans.push([lo, hi]);
        }
        for plane in &mut runs.planes {
            plane.spans.sort_by(|a, b| a[0].partial_cmp(&b[0]).unwrap_or(std::cmp::Ordering::Equal));
            for &[lo, hi] in &plane.spans {
                match plane.runs.last_mut() {
                    Some(last) if lo <= last.to + JOINED => last.to = last.to.max(hi),
                    _ => plane.runs.push(Run { tx: -plane.nz, tz: plane.nx, from: lo, to: hi, inner: [false; 2] }),
                }
            }
        }
        // An end where the wall only bends a little is no corner.
        let mut ends = Vec::new();
        for (p, plane) in runs.planes.iter().enumerate() {
            for (r, run) in plane.runs.iter().enumerate() {
                for (end, t) in [run.from, run.to].into_iter().enumerate() {
                    ends.push((p, r, end, plane.nx * plane.d + run.tx * t, plane.nz * plane.d + run.tz * t));
                }
            }
        }
        // An inner corner is one the other wall runs out from, on the side this one faces.
        let inner: Vec<(usize, usize, usize)> = ends
            .iter()
            .filter(|a| {
                ends.iter().any(|b| {
                    let (pa, run) = (&runs.planes[a.0], &runs.planes[b.0].runs[b.1]);
                    let away = if b.2 == 0 { 1.0 } else { -1.0 };
                    b.0 != a.0 && js_hypot2(a.3 - b.3, a.4 - b.4) < MEET && (run.tx * pa.nx + run.tz * pa.nz) * away > SQUARE
                })
            })
            .map(|a| (a.0, a.1, a.2))
            .collect();
        for (p, r, end) in inner {
            runs.planes[p].runs[r].inner[end] = true;
        }
        let soft: Vec<(usize, usize, usize)> = ends
            .iter()
            .filter(|a| {
                ends.iter().any(|b| {
                    let (pa, pb) = (&runs.planes[a.0], &runs.planes[b.0]);
                    b.0 != a.0 && js_hypot2(a.3 - b.3, a.4 - b.4) < MEET && pa.nx * pb.nx + pa.nz * pb.nz > NO_CORNER
                })
            })
            .map(|a| (a.0, a.1, a.2))
            .collect();
        for (p, r, end) in soft {
            let run = &mut runs.planes[p].runs[r];
            if end == 0 {
                run.from -= FAR;
            } else {
                run.to += FAR;
            }
        }
        runs
    }

    /// The plane a face with `normal` through `p` lies in; `make` it if there is none yet. `None` for a face that is not upright.
    fn plane(&mut self, normal: P, p: P, make: bool) -> Option<usize> {
        let n = level(normal)?;
        if let Some(at) = self.find(n, p) {
            return Some(at);
        }
        if !make {
            return None;
        }
        let d = p[0] * n[0] + p[2] * n[1];
        self.planes.push(Plane { nx: n[0], nz: n[1], d, spans: Vec::new(), runs: Vec::new() });
        Some(self.planes.len() - 1)
    }

    /// The plane with level normal `n` that `p` lies in.
    fn find(&self, n: [f64; 2], p: P) -> Option<usize> {
        self.planes.iter().position(|plane| plane.nx * n[0] + plane.nz * n[1] > SAME_WAY && (p[0] * plane.nx + p[2] * plane.nz - plane.d).abs() < SAME_PLANE)
    }

    /// The run of wall that a face with `normal` through `p` is part of, or `None` when it is part of
    /// none, or of one with no corner at either end.
    pub fn of(&self, normal: P, p: P) -> Option<Run> {
        let at = self.find(level(normal)?, p)?;
        let plane = &self.planes[at];
        let t = -p[0] * plane.nz + p[2] * plane.nx;
        let run = plane.runs.iter().find(|r| t >= r.from - MEET && t <= r.to + MEET)?;
        (run.to - run.from < FAR * 2.0).then_some(*run)
    }
}

/// How far `(x, z)` on `run` is from its two ends, metres: what a wall's vertex carries as its uv. With
/// `marked`, one that is an inner corner is as far under -1.
pub fn ends_at(run: &Run, x: f64, z: f64, marked: bool) -> [f64; 2] {
    let t = x * run.tx + z * run.tz;
    let far = [js_max(0.0, t - run.from), js_max(0.0, run.to - t)];
    [0, 1].map(|end| if marked && run.inner[end] { -1.0 - far[end] } else { far[end] })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An upright face of the wall from `(x0, z0)` to `(x1, z1)`, from `y0` up to `y1`, metres.
    fn face(x0: f64, z0: f64, x1: f64, z1: f64, y0: f64, y1: f64) -> Poly {
        vec![[x0, y0, z0], [x1, y0, z1], [x1, y1, z1], [x0, y1, z0]]
    }

    fn wall(x0: f64, z0: f64, x1: f64, z1: f64) -> Poly {
        face(x0, z0, x1, z1, 0.0, 3.0)
    }

    /// The normal of a wall running from `(x0, z0)` to `(x1, z1)`, and a point half way along it.
    fn on(x0: f64, z0: f64, x1: f64, z1: f64) -> (P, P) {
        let length = (x1 - x0).hypot(z1 - z0);
        ([(z0 - z1) / length, 0.0, (x1 - x0) / length], [x0 + (x1 - x0) * 0.5, 1.0, z0 + (z1 - z0) * 0.5])
    }

    fn run(runs: &WallRuns, (normal, p): (P, P)) -> Option<Run> {
        runs.of(normal, p)
    }

    #[test]
    fn a_wall_its_windows_cut_into_faces_is_one_run_measured_from_both_its_ends() {
        // A wall 8 m long with a window from 3 to 5 m: the faces left of it, right of it, under and over it.
        let runs = WallRuns::new(&[wall(0.0, 0.0, 3.0, 0.0), wall(5.0, 0.0, 8.0, 0.0), face(3.0, 0.0, 5.0, 0.0, 0.0, 1.0), face(3.0, 0.0, 5.0, 0.0, 2.0, 3.0), wall(8.0, 0.0, 8.0, 6.0), wall(0.0, 6.0, 0.0, 0.0)]);
        let whole = run(&runs, on(3.0, 0.0, 5.0, 0.0)).unwrap();
        assert!((whole.to - whole.from - 8.0).abs() < 1e-6);
        let ends = ends_at(&whole, 2.0, 0.0, false);
        assert!((ends[0].min(ends[1]) - 2.0).abs() < 1e-6 && (ends[0].max(ends[1]) - 6.0).abs() < 1e-6);
        // Every face of the wall is part of the same run, and the wall round the corner is another.
        assert_eq!(run(&runs, on(0.0, 0.0, 3.0, 0.0)), Some(whole));
        assert_eq!(run(&runs, on(5.0, 0.0, 8.0, 0.0)), Some(whole));
        let side = run(&runs, on(8.0, 0.0, 8.0, 6.0)).unwrap();
        assert_ne!(side, whole);
        assert!((side.to - side.from - 6.0).abs() < 1e-6);
    }

    #[test]
    fn a_run_ends_where_a_wing_stands_out_though_the_wall_goes_on_in_its_plane() {
        let runs = WallRuns::new(&[wall(0.0, 0.0, 4.0, 0.0), wall(7.0, 0.0, 12.0, 0.0)]);
        let (left, right) = (run(&runs, on(0.0, 0.0, 4.0, 0.0)).unwrap(), run(&runs, on(7.0, 0.0, 12.0, 0.0)).unwrap());
        assert_ne!(left, right);
        assert!((left.to - left.from - 4.0).abs() < 1e-6 && (right.to - right.from - 5.0).abs() < 1e-6);
    }

    #[test]
    fn where_a_wing_stands_out_the_two_walls_meet_in_an_inner_corner_and_elsewhere_in_outer_ones() {
        // An L from above, walked with the outside on the right: the walls at (4, 3) turn in.
        let ring = [(0.0, 0.0), (0.0, 6.0), (4.0, 6.0), (4.0, 3.0), (9.0, 3.0), (9.0, 0.0)];
        let sides: Vec<_> = (0..ring.len()).map(|i| (ring[i], ring[(i + 1) % ring.len()])).collect();
        let runs = WallRuns::new(&sides.iter().map(|&((x0, z0), (x1, z1))| wall(x0, z0, x1, z1)).collect::<Vec<_>>());
        for ((x0, z0), (x1, z1)) in sides {
            let at = run(&runs, on(x0, z0, x1, z1)).unwrap();
            for (x, z) in [(x0, z0), (x1, z1)] {
                let ends = ends_at(&at, x, z, true);
                // The end this corner is: 0 off, or as an inner corner at -1.
                let here = if (x, z) == (4.0, 3.0) { -1.0 } else { 0.0 };
                assert!(ends.iter().any(|e| (e - here).abs() < 1e-6), "at ({x}, {z}): {ends:?}");
            }
        }
    }

    #[test]
    fn a_wall_that_only_bends_a_little_as_round_a_silo_has_no_corner() {
        // Three facets turning 15° each, then a square corner.
        let turn = |angle: f64| (angle.to_radians().cos(), angle.to_radians().sin());
        let mut points = vec![(0.0, 0.0)];
        for angle in [0.0, 15.0, 30.0, 120.0] {
            let (x, z) = *points.last().unwrap();
            let (dx, dz) = turn(angle);
            points.push((x + dx * 2.0, z + dz * 2.0));
        }
        let walls: Vec<Poly> = points.windows(2).map(|p| wall(p[0].0, p[0].1, p[1].0, p[1].1)).collect();
        let runs = WallRuns::new(&walls);
        let at = |i: usize| on(points[i].0, points[i].1, points[i + 1].0, points[i + 1].1);
        // The middle facet bends at both ends: it is part of no run with a corner.
        assert_eq!(run(&runs, at(1)), None);
        // The first has its free end, the third the square corner: 1 m from that end and far from the other.
        for i in [0, 2] {
            let (normal, p) = at(i);
            let ends = ends_at(&runs.of(normal, p).unwrap(), p[0], p[2], false);
            assert!((ends[0].min(ends[1]) - 1.0).abs() < 1e-4 && ends[0].max(ends[1]) > 500.0);
        }
    }

    #[test]
    fn a_roof_or_a_floor_is_no_wall() {
        let runs = WallRuns::new(&[vec![[0.0, 3.0, 0.0], [4.0, 3.0, 0.0], [4.0, 3.0, 4.0], [0.0, 3.0, 4.0]]]);
        assert_eq!(runs.of([0.0, 1.0, 0.0], [1.0, 3.0, 1.0]), None);
    }
}
