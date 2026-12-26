//! Windows and doors as they are drawn: a window's frame ring and reveal, a door's frame and leaf.
//! Where they are is `shared::windows`, as the server places them; how they are drawn is ported from
//! `openingQuads` and its helpers in `client/src/render/windows.ts`, to the bit.

use super::geom::{P, Rgb};
use crate::js_hypot2;
use shared::windows::{HEAD_ARCH, HEAD_ROUND};

/// One window or door: its four corners on the wall (counter-clockwise seen from outside), and the wall's outward normal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Opening {
    pub corners: [P; 4],
    pub normal: P,
    pub door: bool,
    /// `HEAD_*`: how its top is drawn.
    pub head: u8,
    /// A door standing open, as drawn on a house with rooms (`drawn`).
    pub open: bool,
}

impl From<shared::windows::Opening> for Opening {
    fn from(o: shared::windows::Opening) -> Self {
        Self { corners: o.corners, normal: o.normal, door: o.door, head: o.head, open: false }
    }
}

/// How far frames and panes stand out from the wall, metres, and how much wider a frame is than its pane.
const FRAME_OUT: f64 = 0.025;
pub const PANE_OUT: f64 = 0.04;
pub const FRAME: f64 = 0.09;
/// How deep a window's reveal goes into the wall, metres: the wall's thickness.
pub const REVEAL: f64 = 0.2;

/// Linear colours: frames, a door's leaf, and the reveal round a window (the frame's, in shade).
pub const FRAME_RGB: Rgb = [0.86, 0.84, 0.78];
pub const DOOR_RGB: Rgb = [0.11, 0.06, 0.035];
const REVEAL_RGB: Rgb = [0.7, 0.68, 0.63];

/// What a quad of a building's trim is painted: a colour of its own, or as the building's frames, its
/// door, or the underside of its eaves are (`trimmed`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Paint {
    Rgb(Rgb),
    Frame,
    Door,
    Soffit,
}

/// How many straight pieces a quarter of a round head is drawn as.
const ARC_STEPS: usize = 6;
/// How far the wall filled in round an arched head stands out, metres, and the frame along the curve.
const MASK_OUT: f64 = 0.06;
const ARC_FRAME_OUT: f64 = 0.07;
/// How far above its foot an open door's leaf starts, metres, and how far an open door's top is above a shut one's.
const LEAF_FOOT: f64 = 0.28;
const OPEN_RISE: f64 = 0.3;
/// A door at least this wide, metres, is a gate: its leaf is drawn apart (`gates.ts`).
const GATE_WIDTH: f64 = 2.2;

/// Whether opening `o` is a gate.
pub fn is_gate(o: &Opening) -> bool {
    o.door && js_hypot2(o.corners[1][0] - o.corners[0][0], o.corners[1][2] - o.corners[0][2]) >= GATE_WIDTH
}

/// `openings` as they are drawn on a house with rooms (`furnished`): its door stands open.
pub fn drawn(openings: &[Opening], furnished: bool) -> Vec<Opening> {
    openings.iter().map(|&o| Opening { open: furnished && o.door, ..o }).collect()
}

/// V8's `Math.cos` and `Math.sin` of the angles a round head is drawn at, `from + i π / 12`; `libm`
/// gives the same for each, which `round_heads_turn_as_v8_turns` checks.
fn turn(t: f64) -> (f64, f64) {
    (libm::cos(t), libm::sin(t))
}

/// How a window is divided up, and what is built round it.
#[derive(Clone, Copy, Debug)]
pub struct Glazing {
    /// Where its upright and its level bars are, shares of its width and height.
    pub posts: &'static [f64],
    pub rails: &'static [f64],
    /// Whether it has a sill under it, and a board over it.
    pub sill: bool,
    pub hood: bool,
}

/// How far a window's bars stand out from the wall, just before its pane, and how wide its posts and its rails are, metres.
const BAR_OUT: f64 = 0.055;
const POST: f64 = 0.055;
const RAIL: f64 = 0.04;
/// A window whose foot is this far over the building's lowest is over a soldier's eyes, metres.
const HIGH: f64 = 1.6;
/// A window lower than this has at most one rail, metres.
const LOW_WINDOW: f64 = 1.0;
/// A sill, and the board over a window: how far past the frame each reaches at its ends, how far out, and how thick it is, metres.
const SILL: [f64; 3] = [0.05, 0.11, 0.035];
const HOOD: [f64; 3] = [0.06, 0.09, 0.05];

/// The bars of the window `width` by `height` that `at` gives the points of (along it, up it and out from the
/// wall), and with `deep` their backs, which are seen from the room, and its sill and hood: with `quad`,
/// facing `normal`. A `high` window's sill is seen from below.
#[allow(clippy::too_many_arguments)]
fn glaze(glazing: &Glazing, [width, height]: [f64; 2], deep: bool, round: bool, high: bool, at: impl Fn(f64, f64, f64) -> P, normal: P, quad: &mut dyn FnMut([P; 4], Paint, P, bool)) {
    let mut bar = |s: [f64; 2], y: [f64; 2]| {
        let corners = [at(s[0], y[0], BAR_OUT), at(s[1], y[0], BAR_OUT), at(s[1], y[1], BAR_OUT), at(s[0], y[1], BAR_OUT)];
        quad(corners, Paint::Frame, normal, false);
        if deep {
            quad(corners, Paint::Frame, normal.map(|v| -v), false);
        }
    };
    for share in glazing.posts {
        bar([share * width - POST / 2.0, share * width + POST / 2.0], [0.0, height]);
    }
    for (k, share) in glazing.rails.iter().enumerate() {
        if height > LOW_WINDOW || (k == 0 && glazing.rails.len() == 1) {
            bar([0.0, width], [share * height - RAIL / 2.0, share * height + RAIL / 2.0]);
        }
    }
    if round || !deep {
        return;
    }
    // Its front, and the side of it that is seen from the ground: a street has thousands of them.
    let mut ledge = |[past, out, thick]: [f64; 3], y: f64, over: bool| {
        let (s0, s1) = (-FRAME - past, width + FRAME + past);
        quad([at(s0, y, out), at(s1, y, out), at(s1, y + thick, out), at(s0, y + thick, out)], Paint::Frame, normal, false);
        let (level, up) = if over { (y, -1.0) } else { (y + thick, 1.0) };
        quad([at(s0, level, 0.0), at(s1, level, 0.0), at(s1, level, out), at(s0, level, out)], Paint::Frame, [0.0, up, 0.0], false);
    };
    if glazing.sill {
        ledge(SILL, -FRAME - SILL[2] / 2.0, high);
    }
    if glazing.hood {
        ledge(HOOD, height + FRAME, true);
    }
}

/// Calls `quad` for each quad of `openings` to draw, with the normal it faces and whether it is wall
/// filled in round an arched head (`masonry`): `openingQuads`. `deep` draws what is seen only from close
/// by too: a window's reveal and sill, the backs of its bars (`glazing`), and the leaf of a door that stands open.
pub fn opening_quads(openings: &[Opening], deep: bool, glazing: Option<&Glazing>, mut quad: impl FnMut([P; 4], Paint, P, bool)) {
    let lowest = openings.iter().map(|o| o.corners[0][1]).fold(f64::INFINITY, f64::min);
    for opening in openings {
        let Opening { corners, normal, door, open, head } = *opening;
        let [a, _, c, _] = corners;
        // Unit along the wall and up, from the corners.
        let along = [corners[1][0] - a[0], 0.0, corners[1][2] - a[2]];
        let al = super::geom::or_one(js_hypot2(along[0], along[2]));
        let (ux, uz) = (along[0] / al, along[2] / al);
        let grow = |out: f64, by: f64, bottom: f64| -> [P; 4] {
            let shift = |p: P, du: f64, dv: f64| [p[0] + ux * du + normal[0] * out, p[1] + dv, p[2] + uz * du + normal[2] * out];
            [shift(a, -by, -bottom), shift(corners[1], by, -bottom), shift(c, by, by), shift(corners[3], -by, by)]
        };
        if door && open {
            // The doorway's frame, up its sides and over its top, and the leaf swung in on its first side.
            let up = c[1] + OPEN_RISE;
            let at = |du: f64, out: f64, y: f64| [a[0] + ux * du + normal[0] * out, y, a[2] + uz * du + normal[2] * out];
            quad([at(-FRAME, FRAME_OUT, a[1]), at(0.0, FRAME_OUT, a[1]), at(0.0, FRAME_OUT, up), at(-FRAME, FRAME_OUT, up)], Paint::Frame, normal, false);
            quad([at(al, FRAME_OUT, a[1]), at(al + FRAME, FRAME_OUT, a[1]), at(al + FRAME, FRAME_OUT, up), at(al, FRAME_OUT, up)], Paint::Frame, normal, false);
            quad([at(-FRAME, FRAME_OUT, up), at(al + FRAME, FRAME_OUT, up), at(al + FRAME, FRAME_OUT, up + FRAME), at(-FRAME, FRAME_OUT, up + FRAME)], Paint::Frame, normal, false);
            if is_gate(opening) || !deep {
                continue;
            }
            let leaf = [at(0.03, -0.05, a[1] + LEAF_FOOT), at(0.03, -0.05 - al, a[1] + LEAF_FOOT), at(0.03, -0.05 - al, up), at(0.03, -0.05, up)];
            quad(leaf, Paint::Door, [ux, 0.0, uz], false);
            quad(leaf, Paint::Door, [-ux, 0.0, -uz], false);
            continue;
        }
        if door {
            quad(grow(FRAME_OUT, FRAME, 0.0), Paint::Frame, normal, false);
            quad(grow(FRAME_OUT + 0.015, 0.0, 0.0), Paint::Door, normal, false);
            continue;
        }
        if head == HEAD_ARCH || head == HEAD_ROUND {
            // In the wall's plane: `u` along it from the first corner, `v` up from the sill, `out` from the wall.
            let (w, h) = (al, c[1] - a[1]);
            let at = |u: f64, v: f64, out: f64| [a[0] + ux * u + normal[0] * out, a[1] + v, a[2] + uz * u + normal[2] * out];
            let r = w / 2.0;
            let cy = if head == HEAD_ARCH { h - r } else { h / 2.0 };
            let arc = |from: f64, edge: f64, quad: &mut dyn FnMut([P; 4], Paint, P, bool)| {
                for i in 0..2 * ARC_STEPS {
                    let t0 = from + (i as f64 * std::f64::consts::PI) / (2 * ARC_STEPS) as f64;
                    let t1 = from + ((i + 1) as f64 * std::f64::consts::PI) / (2 * ARC_STEPS) as f64;
                    let ((c0, s0), (c1, s1)) = (turn(t0), turn(t1));
                    let on = |(c, s): (f64, f64), radius: f64, out: f64| at(r + c * radius, cy + s * radius, out);
                    quad([on((c0, s0), r, MASK_OUT), on((c1, s1), r, MASK_OUT), at(r + c1 * r, edge, MASK_OUT), at(r + c0 * r, edge, MASK_OUT)], Paint::Frame, normal, true);
                    quad([on((c0, s0), r, ARC_FRAME_OUT), on((c1, s1), r, ARC_FRAME_OUT), on((c1, s1), r + FRAME, ARC_FRAME_OUT), on((c0, s0), r + FRAME, ARC_FRAME_OUT)], Paint::Frame, normal, false);
                }
            };
            arc(0.0, h, &mut quad);
            // The edges of the filled-in wall, back to the wall behind it: over its top and down its sides.
            let foot = if head == HEAD_ROUND { 0.0 } else { cy };
            quad([at(0.0, h, 0.0), at(w, h, 0.0), at(w, h, MASK_OUT), at(0.0, h, MASK_OUT)], Paint::Frame, [0.0, 1.0, 0.0], true);
            quad([at(0.0, foot, 0.0), at(0.0, h, 0.0), at(0.0, h, MASK_OUT), at(0.0, foot, MASK_OUT)], Paint::Frame, [-ux, 0.0, -uz], true);
            quad([at(w, foot, 0.0), at(w, h, 0.0), at(w, h, MASK_OUT), at(w, foot, MASK_OUT)], Paint::Frame, [ux, 0.0, uz], true);
            if head == HEAD_ROUND {
                arc(std::f64::consts::PI, 0.0, &mut quad);
                quad([at(0.0, 0.0, 0.0), at(w, 0.0, 0.0), at(w, 0.0, MASK_OUT), at(0.0, 0.0, MASK_OUT)], Paint::Frame, [0.0, -1.0, 0.0], true);
            } else {
                // The straight of the frame: under the sill and up each side to where the arch springs.
                quad([at(-FRAME, -FRAME, FRAME_OUT), at(w + FRAME, -FRAME, FRAME_OUT), at(w, 0.0, FRAME_OUT), at(0.0, 0.0, FRAME_OUT)], Paint::Frame, normal, false);
                quad([at(-FRAME, -FRAME, FRAME_OUT), at(0.0, 0.0, FRAME_OUT), at(0.0, cy, FRAME_OUT), at(-FRAME, cy, FRAME_OUT)], Paint::Frame, normal, false);
                quad([at(w, 0.0, FRAME_OUT), at(w + FRAME, -FRAME, FRAME_OUT), at(w + FRAME, cy, FRAME_OUT), at(w, cy, FRAME_OUT)], Paint::Frame, normal, false);
            }
        } else {
            let outer = grow(FRAME_OUT, FRAME, FRAME);
            let inner = grow(FRAME_OUT, 0.0, 0.0);
            for k in 0..4 {
                quad([outer[k], outer[(k + 1) % 4], inner[(k + 1) % 4], inner[k]], Paint::Frame, normal, false);
            }
        }
        if let Some(glazing) = glazing {
            let at = |s: f64, y: f64, out: f64| [a[0] + ux * s + normal[0] * out, a[1] + y, a[2] + uz * s + normal[2] * out];
            glaze(glazing, [al, c[1] - a[1]], deep, head == HEAD_ARCH || head == HEAD_ROUND, a[1] > lowest + HIGH, at, normal, &mut quad);
        }
        if !deep {
            continue;
        }
        // The reveal: each side of the hole, going into the wall, facing into the opening.
        let back = |p: P| [p[0] - normal[0] * REVEAL, p[1], p[2] - normal[2] * REVEAL];
        let faces: [P; 4] = [[0.0, 1.0, 0.0], [-ux, 0.0, -uz], [0.0, -1.0, 0.0], [ux, 0.0, uz]];
        for k in 0..4 {
            let (p, q) = (corners[k], corners[(k + 1) % 4]);
            quad([p, q, back(q), back(p)], Paint::Rgb(REVEAL_RGB), faces[k], false);
        }
    }
}

/// `corners` ordered so the soup's normal, `(c - b) × (a - b)` of each fan triangle, faces along `normal`.
pub fn facing(corners: [P; 4], normal: P) -> [P; 4] {
    let [a, b, c, d] = corners;
    let e = [c[0] - b[0], c[1] - b[1], c[2] - b[2]];
    let f = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let n = [e[1] * f[2] - e[2] * f[1], e[2] * f[0] - e[0] * f[2], e[0] * f[1] - e[1] * f[0]];
    if n[0] * normal[0] + n[1] * normal[1] + n[2] * normal[2] >= 0.0 { corners } else { [d, c, b, a] }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// V8's `Math.cos` and `Math.sin` of `from + i π / 12` for `from` 0 and π, `i` 0 to 12, as Node gave them.
    const V8_TURNS: [[u64; 3]; 26] = include!("v8_turns.in");

    /// An opening `width` wide and `height` tall in a wall facing -z, its foot at the origin.
    fn opening(width: f64, height: f64, door: bool, head: u8) -> Opening {
        Opening { corners: [[0.0, 0.0, 0.0], [width, 0.0, 0.0], [width, height, 0.0], [0.0, height, 0.0]], normal: [0.0, 0.0, -1.0], door, head, open: false }
    }

    #[test]
    fn a_round_head_is_wall_filled_in_over_the_hole_inside_its_rectangle() {
        for head in [HEAD_ARCH, HEAD_ROUND] {
            let o = opening(1.6, if head == HEAD_ARCH { 6.0 } else { 1.6 }, false, head);
            let mut masonry = 0;
            opening_quads(&[o], true, None, |corners, _, _, wall| {
                if wall {
                    masonry += 1;
                    // The filled-in wall stays within the hole's rectangle: it hides glass, and covers no wall.
                    assert!(corners.iter().all(|p| p[1] >= o.corners[0][1] - 1e-6 && p[1] <= o.corners[3][1] + 1e-6));
                }
            });
            assert!(masonry > 10);
        }
    }

    #[test]
    fn a_gate_is_drawn_as_its_frame_only_and_an_open_door_with_its_leaf_swung_in() {
        for (width, leaves) in [(3.2, 0), (1.0, 1)] {
            let open = drawn(&[opening(width, 2.1, true, 0)], true);
            let door = open[0];
            let mut sides = Vec::new();
            opening_quads(&open, true, None, |corners, _, normal, _| {
                // A leaf stands across the wall: its face is along it, not out from it.
                if (normal[0] * door.normal[0] + normal[2] * door.normal[2]).abs() > 0.5 {
                    return;
                }
                let mid: f64 = corners.iter().map(|p| ((p[0] - door.corners[0][0]) * door.normal[0] + (p[2] - door.corners[0][2]) * door.normal[2]) / 4.0).sum();
                sides.push(mid.signum());
            });
            // Each leaf is drawn from both sides, swung in.
            assert_eq!(sides.len(), leaves * 2);
            assert!(sides.iter().all(|&s| s == -1.0));
        }
    }

    #[test]
    fn round_heads_turn_as_v8_turns() {
        for [t, c, s] in V8_TURNS {
            let (cos, sin) = turn(f64::from_bits(t));
            assert_eq!((cos.to_bits(), sin.to_bits()), (c, s), "at {}", f64::from_bits(t));
        }
    }
}
