//! What is fitted to a building so that it is no box (`Finish::Full`): downpipes, ridge caps, a chimney's cap
//! and the ladder up to it, balconies in columns, roof boxes and vents, an awning and a sign over a shop's
//! panes, a canopy over a door and the step under it. Only drawn: rounds and vehicles pass through them.
//! Which of them a building has, and in what colours, is its own (`seed_of`), so a street is not all alike.

use super::details::{CHIMNEY_HALF, DetailPaint, DetailQuad, Ridge, roof_at};
use super::eaves::{Drain, Outline};
use super::facade::{Cut, look_poly};
use super::geom::{P, Rgb, add, centre_of, cross, dot, edge_key, lerp, normal_of, sub, unit};
use super::openings::{Glazing, Opening};
use super::{
    BUILDING_BARN, BUILDING_CABIN, BUILDING_CHURCH, BUILDING_FARMHOUSE, BUILDING_FIRE_STATION, BUILDING_FLATS, BUILDING_HALL, BUILDING_OUTBUILDING, BUILDING_PLAIN, BUILDING_PUBLIC, BUILDING_SHOP, BUILDING_TERRACE, BUILDING_VILLA, HOLLOW, LookRange, Mesh, SHELL, WHOLE, own,
};
use crate::{js_hypot2, js_hypot3};
use std::collections::HashMap;

/// What each of a building's own numbers (`own` of `seed_of`) decides here.
const OWN_SHEET: u32 = 20;
const OWN_ENTRANCE: u32 = 21;
const OWN_LADDER: u32 = 22;
const OWN_PANEL: u32 = 23;
const OWN_BALCONY_STEP: u32 = 24;
const OWN_BALCONY_FACE: u32 = 25;
const OWN_SIGN: u32 = 26;
const OWN_WINDOWS: u32 = 27;
/// The first of those that say where on a flat roof its boxes are tried.
const OWN_ROOF_BOX: u32 = 40;

/// Linear colours: concrete, what is dark for lack of light, and a pane with no room behind it.
const CONCRETE_RGB: Rgb = [0.42, 0.41, 0.38];
pub const DARK_RGB: Rgb = [0.02, 0.02, 0.022];
const PANE_RGB: Rgb = [0.05, 0.065, 0.08];
/// Sheet metal of gutters, pipes and cappings: white, galvanised or black on homes; grey or black on the rest.
const HOME_SHEETS: [Rgb; 4] = [[0.72, 0.71, 0.67], [0.72, 0.71, 0.67], [0.36, 0.38, 0.39], [0.035, 0.035, 0.04]];
const WORK_SHEETS: [Rgb; 4] = [[0.36, 0.38, 0.39], [0.16, 0.17, 0.18], [0.035, 0.035, 0.04], [0.6, 0.6, 0.57]];
/// The panels round balconies.
const PANELS: [Rgb; 7] = [[0.7, 0.69, 0.65], [0.7, 0.69, 0.65], [0.2, 0.31, 0.42], [0.55, 0.33, 0.08], [0.18, 0.28, 0.19], [0.34, 0.07, 0.045], [0.24, 0.25, 0.26]];
/// A shop's sign, and its awning in the same colour.
const SIGNS: [Rgb; 6] = [[0.5, 0.03, 0.025], [0.03, 0.12, 0.36], [0.03, 0.23, 0.1], [0.6, 0.36, 0.03], [0.62, 0.61, 0.58], [0.05, 0.05, 0.055]];

/// A downpipe: how thick it is, how far its middle stands out from the wall, how far down from the gutter it
/// has reached the wall, and how far over the ground it ends, metres.
const PIPE: [f64; 4] = [0.08, 0.08, 0.45, 0.15];
/// Pieces a long part is made in on a hurt building, metres, so a hole takes only its own stretch of it.
const PIECE: f64 = 1.44;
/// A ridge's cap: its width down each slope, and how high its middle and its edges lie over the roof, metres.
const CAP: [f64; 3] = [0.16, 0.05, 0.015];
/// Two slopes this near one plane (the cosine between them) have no ridge between them to cap.
const FLAT_RIDGE: f64 = 0.97;
/// A roof with more ridges than this is one of LiDAR facets: none is capped.
const MOST_CAPS: usize = 60;
/// A roof ladder: its width, a rail's and a rung's thickness, the gap between rungs, and how high it lies over the roof, metres.
const LADDER: [f64; 4] = [0.4, 0.045, 0.36, 0.07];
/// A balcony: how deep it is, its slab's thickness, how far under the window's sill its floor is and how high its panels
/// reach, metres.
const BALCONY: [f64; 4] = [1.35, 0.16, 0.9, 1.05];
/// Its door, beside the window: how far from it, its width and its height, metres.
const BALCONY_DOOR: [f64; 3] = [0.28, 0.85, 2.05];
/// How far apart two columns of windows must be at least, and may be at most, for the door to fit between them, metres.
const BALCONY_GAP: [f64; 2] = [2.35, 4.2];

/// How the windows of the kinds are divided up, one of which is each building's own.
const FARM_WINDOWS: [Glazing; 3] = [
    Glazing { posts: &[0.5], rails: &[0.68], sill: true, hood: true },
    Glazing { posts: &[0.5], rails: &[1.0 / 3.0, 2.0 / 3.0], sill: true, hood: true },
    Glazing { posts: &[0.5], rails: &[1.0 / 3.0, 2.0 / 3.0], sill: true, hood: false },
];
const VILLA_WINDOWS: [Glazing; 3] = [Glazing { posts: &[0.5], rails: &[], sill: true, hood: false }, Glazing { posts: &[0.3], rails: &[], sill: true, hood: false }, Glazing { posts: &[1.0 / 3.0, 2.0 / 3.0], rails: &[], sill: true, hood: false }];
const HOUSE_WINDOWS: [Glazing; 5] = [
    Glazing { posts: &[0.5], rails: &[], sill: true, hood: false },
    Glazing { posts: &[0.5], rails: &[0.7], sill: true, hood: true },
    Glazing { posts: &[0.5], rails: &[1.0 / 3.0, 2.0 / 3.0], sill: true, hood: false },
    Glazing { posts: &[0.32], rails: &[], sill: true, hood: false },
    Glazing { posts: &[], rails: &[0.72], sill: true, hood: false },
];
const FLATS_WINDOWS: [Glazing; 3] = [Glazing { posts: &[0.5], rails: &[], sill: true, hood: false }, Glazing { posts: &[0.32], rails: &[], sill: true, hood: false }, Glazing { posts: &[0.5], rails: &[0.72], sill: true, hood: false }];
const PUBLIC_WINDOWS: [Glazing; 3] = [Glazing { posts: &[1.0 / 3.0, 2.0 / 3.0], rails: &[], sill: true, hood: false }, Glazing { posts: &[0.5], rails: &[0.72], sill: true, hood: false }, Glazing { posts: &[0.3], rails: &[0.75], sill: true, hood: false }];
const SHOP_WINDOWS: [Glazing; 2] = [Glazing { posts: &[0.5], rails: &[0.78], sill: false, hood: false }, Glazing { posts: &[], rails: &[0.78], sill: false, hood: false }];
const SMALL_WINDOWS: [Glazing; 1] = [Glazing { posts: &[0.5], rails: &[0.5], sill: true, hood: false }];
const HALL_WINDOWS: [Glazing; 1] = [Glazing { posts: &[0.5], rails: &[], sill: false, hood: false }];
const CHURCH_WINDOWS: [Glazing; 1] = [Glazing { posts: &[0.5], rails: &[1.0 / 6.0, 2.0 / 6.0, 0.5, 4.0 / 6.0, 5.0 / 6.0], sill: false, hood: false }];

/// How the windows of building `range` are divided up.
pub fn glazing_of(range: &LookRange) -> Glazing {
    let list: &[Glazing] = match range.kind {
        BUILDING_FARMHOUSE => &FARM_WINDOWS,
        BUILDING_VILLA => &VILLA_WINDOWS,
        BUILDING_FLATS => &FLATS_WINDOWS,
        BUILDING_PUBLIC | BUILDING_FIRE_STATION => &PUBLIC_WINDOWS,
        BUILDING_SHOP => &SHOP_WINDOWS,
        BUILDING_BARN | BUILDING_OUTBUILDING | BUILDING_CABIN => &SMALL_WINDOWS,
        BUILDING_HALL => &HALL_WINDOWS,
        BUILDING_CHURCH => &CHURCH_WINDOWS,
        _ => &HOUSE_WINDOWS,
    };
    pick(list, seed_of(range), OWN_WINDOWS)
}

/// Building `range`'s own number, worked out from its footprint: the same whoever draws it, whole or hurt.
pub fn seed_of(range: &LookRange) -> u32 {
    range.footprint.iter().fold(0x811c_9dc5u32, |h, &v| (h ^ v as u32).wrapping_mul(0x0100_0193))
}

fn pick<T: Copy>(list: &[T], seed: u32, channel: u32) -> T {
    list[(own(seed, channel) * list.len() as f64) as usize]
}

/// The kinds people live in a house of.
pub fn home(kind: u8) -> bool {
    matches!(kind, BUILDING_PLAIN | BUILDING_TERRACE | BUILDING_FARMHOUSE | BUILDING_VILLA | BUILDING_CABIN | BUILDING_OUTBUILDING)
}

/// The colour of building `range`'s gutters, pipes, cappings and vents.
pub fn sheet_of(range: &LookRange) -> Rgb {
    pick(if home(range.kind) { &HOME_SHEETS } else { &WORK_SHEETS }, seed_of(range), OWN_SHEET)
}

/// Faces of a block, to say which of them show.
const FRONT: u8 = 1;
const BACK: u8 = 2;
const SIDES: u8 = 4;
const TOP: u8 = 8;
const BOTTOM: u8 = 16;

/// A place on a wall, or on a roof, that things are built out from: a point of it, the unit along it and the one out from it.
#[derive(Clone, Copy)]
struct Spot {
    at: P,
    u: P,
    n: P,
}

impl Spot {
    /// The spot in the middle of the foot of `opening`.
    fn under(opening: &Opening) -> Self {
        let [a, b, ..] = opening.corners;
        let width = super::geom::or_one(js_hypot2(b[0] - a[0], b[2] - a[2]));
        Self { at: lerp(a, b, 0.5), u: [(b[0] - a[0]) / width, 0.0, (b[2] - a[2]) / width], n: opening.normal }
    }

    /// The point `s` along from it, `out` out and at the height `y`.
    fn point(&self, s: f64, out: f64, y: f64) -> P {
        [self.at[0] + self.u[0] * s + self.n[0] * out, y, self.at[2] + self.u[2] * s + self.n[2] * out]
    }
}

/// What draws the parts: they are laid into `out` one after the other.
struct Fitter<'a> {
    out: &'a mut Vec<DetailQuad>,
    /// Where what is fitted next hangs from, and the coarsest level it is drawn at.
    anchor: P,
    level: usize,
}

impl Fitter<'_> {
    fn quad(&mut self, corners: [P; 4], normal: P, paint: DetailPaint) {
        self.out.push(DetailQuad { corners, normal, paint, anchor: self.anchor, level: self.level });
    }

    /// The `faces` of the block from `s[0]` to `s[1]` along from `spot`, `o` out from it and `y` high.
    fn block(&mut self, spot: &Spot, s: [f64; 2], o: [f64; 2], y: [f64; 2], faces: u8, paint: DetailPaint) {
        let p = |i: usize, j: usize, k: usize| spot.point(s[i], o[j], y[k]);
        let back = spot.n.map(|v| -v);
        let left = spot.u.map(|v| -v);
        if faces & FRONT != 0 {
            self.quad([p(0, 1, 0), p(1, 1, 0), p(1, 1, 1), p(0, 1, 1)], spot.n, paint);
        }
        if faces & BACK != 0 {
            self.quad([p(0, 0, 0), p(1, 0, 0), p(1, 0, 1), p(0, 0, 1)], back, paint);
        }
        if faces & SIDES != 0 {
            self.quad([p(0, 0, 0), p(0, 1, 0), p(0, 1, 1), p(0, 0, 1)], left, paint);
            self.quad([p(1, 0, 0), p(1, 1, 0), p(1, 1, 1), p(1, 0, 1)], spot.u, paint);
        }
        if faces & TOP != 0 {
            self.quad([p(0, 0, 1), p(1, 0, 1), p(1, 1, 1), p(0, 1, 1)], [0.0, 1.0, 0.0], paint);
        }
        if faces & BOTTOM != 0 {
            self.quad([p(0, 0, 0), p(1, 0, 0), p(1, 1, 0), p(0, 1, 0)], [0.0, -1.0, 0.0], paint);
        }
    }
}

/// How many pieces a part `length` metres long is made in.
fn pieces(length: f64, cut: Cut) -> usize {
    if cut == Cut::Grid { (length / PIECE).ceil().max(1.0) as usize } else { 1 }
}

/// Building `range` of `look` and what is known of it: what its parts are worked out from.
pub struct Site<'a> {
    pub look: &'a Mesh<'a>,
    pub range: &'a LookRange,
    pub openings: &'a [Opening],
    pub outline: &'a Outline,
    /// The corners of its roof's triangles, and its ridge where the roof has one.
    pub roof: &'a [P],
    pub ridge: Option<&'a Ridge>,
    /// Where its chimney stands, and the unit along the ridge there.
    pub chimney: Option<([f64; 2], [f64; 2])>,
    pub cut: Cut,
}

impl Site<'_> {
    /// Everything fitted to the building, into `out`.
    pub fn fit(&self, out: &mut Vec<DetailQuad>) {
        let (kind, seed) = (self.range.kind, seed_of(self.range));
        let sheet = DetailPaint::Rgb(sheet_of(self.range));
        let mut to = Fitter { out, anchor: [0.0; 3], level: HOLLOW };
        for drain in self.outline.drains() {
            self.pipe(&mut to, &drain, sheet);
        }
        self.caps(&mut to);
        if let Some((centre, u)) = self.chimney {
            self.chimney_top(&mut to, centre, u, own(seed, OWN_LADDER) < 0.7 && kind != BUILDING_CABIN);
        }
        match kind {
            BUILDING_FLATS => self.balconies(&mut to, seed),
            BUILDING_SHOP => self.shop_front(&mut to, seed),
            _ => {}
        }
        self.entrances(&mut to, seed);
        if matches!(kind, BUILDING_FLATS | BUILDING_SHOP | BUILDING_HALL | BUILDING_PUBLIC | BUILDING_FIRE_STATION | BUILDING_BARN) {
            match self.ridge {
                Some(ridge) => self.ridge_vents(&mut to, ridge, sheet),
                None if kind != BUILDING_BARN => self.roof_boxes(&mut to, seed, sheet),
                None => {}
            }
        }
    }

    /// A downpipe from the end of a gutter, back to the wall and down it.
    fn pipe(&self, to: &mut Fitter, drain: &Drain, sheet: DetailPaint) {
        let [thick, off, neck, clear] = PIPE;
        let spot = Spot { at: drain.wall, u: drain.along, n: drain.out };
        let (top, turn, foot) = (drain.from, drain.from - neck, drain.foot + clear);
        if turn - foot < 0.5 {
            return;
        }
        let half = thick / 2.0;
        // The neck: a slanted block from under the gutter to the wall.
        to.level = WHOLE;
        to.anchor = spot.point(0.0, -0.05, turn);
        let at = |s: f64, o: f64, y: f64| spot.point(s, o, y);
        let (far, near) = (drain.reach, off);
        let slope = unit([spot.n[0] * neck, far - near, spot.n[2] * neck]);
        to.quad([at(-half, near + half, turn), at(half, near + half, turn), at(half, far + half, top), at(-half, far + half, top)], [slope[0], -slope[1], slope[2]], sheet);
        for side in [-half, half] {
            to.quad([at(side, near - half, turn), at(side, near + half, turn), at(side, far + half, top), at(side, far - half, top)], spot.u.map(|v| v * side.signum()), sheet);
        }
        to.level = HOLLOW;
        let count = pieces(turn - foot, self.cut);
        for i in 0..count {
            let y = [foot + (turn - foot) * i as f64 / count as f64, foot + (turn - foot) * (i + 1) as f64 / count as f64];
            to.anchor = spot.point(0.0, -0.05, (y[0] + y[1]) / 2.0);
            to.block(&spot, [-half, half], [off - half, off + half], y, FRONT | SIDES, sheet);
        }
    }

    /// A cap along each ridge and hip of the roof: where two slopes fall away from each other.
    fn caps(&self, to: &mut Fitter) {
        let range = self.range;
        let mut edges: Vec<(P, P, P, P)> = Vec::new();
        let mut open: HashMap<_, (P, P)> = HashMap::new();
        for t in range.first + range.walls..range.first + range.walls + range.roof {
            let p = look_poly(self.look, t);
            let mut n = normal_of(&p);
            if n[1].abs() < 0.05 {
                continue;
            }
            if n[1] < 0.0 {
                n = n.map(|v| -v);
            }
            let centre = centre_of(&p);
            for i in 0..3 {
                let (a, b) = (p[i], p[(i + 1) % 3]);
                if let Some((other, middle)) = open.remove(&edge_key(a, b)) {
                    // Each slope's middle lies under the other's plane: a ridge, not a valley.
                    if dot(n, other) < FLAT_RIDGE && dot(n, sub(middle, a)) < -0.02 && dot(other, sub(centre, a)) < -0.02 {
                        edges.push((a, b, n, other));
                    }
                } else {
                    open.insert(edge_key(a, b), (n, centre));
                }
            }
        }
        if edges.len() > MOST_CAPS {
            return;
        }
        let [wide, high, low] = CAP;
        to.level = HOLLOW;
        for (a, b, n1, n2) in edges {
            // Out over the gable with the roof.
            let (a, b) = (self.outline.carried(a), self.outline.carried(b));
            let length = js_hypot3(b[0] - a[0], b[1] - a[1], b[2] - a[2]);
            if length < 0.3 {
                continue;
            }
            let along = unit(sub(b, a));
            let count = pieces(length, self.cut);
            for i in 0..count {
                let (p, q) = (lerp(a, b, i as f64 / count as f64), lerp(a, b, (i + 1) as f64 / count as f64));
                to.anchor = add(lerp(p, q, 0.5), [0.0, 1.0, 0.0], -0.12);
                for (n, other) in [(n1, n2), (n2, n1)] {
                    // Down its own slope, which is under the other's plane.
                    let mut down = cross(n, along);
                    if dot(down, other) > 0.0 {
                        down = down.map(|v| -v);
                    }
                    let edge = |p: P| add(add(p, down, wide), n, low);
                    let top = |p: P| [p[0], p[1] + high, p[2]];
                    to.quad([top(p), top(q), edge(q), edge(p)], n, DetailPaint::Ridge);
                }
            }
        }
    }

    /// The slab over the chimney and its flue, and a ladder up the roof to it.
    fn chimney_top(&self, to: &mut Fitter, centre: [f64; 2], u: [f64; 2], ladder: bool) {
        let Some(chimney) = to.out.iter().find(|q| q.paint == DetailPaint::Chimney && q.normal[1] > 0.5) else { return };
        let (top, anchor) = (chimney.corners[0][1], chimney.anchor);
        let spot = Spot { at: [centre[0], 0.0, centre[1]], u: [u[0], 0.0, u[1]], n: [-u[1], 0.0, u[0]] };
        let [ha, hb] = CHIMNEY_HALF;
        to.anchor = anchor;
        to.level = HOLLOW;
        to.block(&spot, [-ha - 0.06, ha + 0.06], [-hb - 0.06, hb + 0.06], [top, top + 0.09], FRONT | BACK | SIDES | TOP | BOTTOM, DetailPaint::Rgb(CONCRETE_RGB));
        to.block(&spot, [-ha * 0.5, ha * 0.5], [-hb * 0.5, hb * 0.5], [top + 0.09, top + 0.3], FRONT | BACK | SIDES | TOP, DetailPaint::Rgb(DARK_RGB));
        if !ladder {
            return;
        }
        // Down the longer side of the roof, until it ends.
        let [wide, bar, gap, over] = LADDER;
        let reach = |side: f64| -> f64 {
            let mut t = hb;
            while roof_at(self.roof, centre[0] + spot.n[0] * side * (t + 0.1), centre[1] + spot.n[2] * side * (t + 0.1)).is_some() && t < 12.0 {
                t += 0.1;
            }
            t
        };
        let side = if reach(1.0) >= reach(-1.0) { 1.0 } else { -1.0 };
        let (from, end) = (hb + 0.05, reach(side));
        if end - from < 1.0 {
            return;
        }
        let down = Spot { n: spot.n.map(|v| v * side), ..spot };
        let on = |s: f64, o: f64| -> Option<P> {
            let p = down.point(s, o, 0.0);
            roof_at(self.roof, p[0], p[2]).map(|y| [p[0], y + over, p[2]])
        };
        to.level = WHOLE;
        let rung = |to: &mut Fitter, s: [f64; 2], o: [f64; 2]| {
            let (Some(a), Some(b), Some(c), Some(d)) = (on(s[0], o[0]), on(s[1], o[0]), on(s[1], o[1]), on(s[0], o[1])) else { return };
            let mid = lerp(a, c, 0.5);
            to.anchor = [mid[0], mid[1] - over - 0.12, mid[2]];
            to.quad([a, b, c, d], [0.0, 1.0, 0.0], DetailPaint::Rgb(DARK_RGB));
        };
        let count = pieces(end - from, self.cut);
        for i in 0..count {
            let o = [from + (end - from) * i as f64 / count as f64, from + (end - from) * (i + 1) as f64 / count as f64];
            for s in [-wide / 2.0, wide / 2.0] {
                rung(to, [s - bar / 2.0, s + bar / 2.0], o);
            }
        }
        for i in 0..((end - from) / gap) as usize {
            let o = from + gap * (i as f64 + 0.5);
            rung(to, [-wide / 2.0, wide / 2.0], [o - bar / 2.0, o + bar / 2.0]);
        }
    }

    /// Balconies in columns up one long side of a block of flats, or up both, each round a window with a door beside it.
    fn balconies(&self, to: &mut Fitter, seed: u32) {
        // The windows by the wall they are in, each wall by its columns, each column by its rows.
        struct Face {
            spot: Spot,
            columns: Vec<(f64, f64, Vec<f64>)>,
        }
        let mut faces: Vec<Face> = Vec::new();
        for o in self.openings.iter().filter(|o| !o.door) {
            let here = Spot::under(o);
            let face = match faces.iter().position(|f| dot(f.spot.n, here.n) > 0.9995 && dot(f.spot.n, sub(here.at, f.spot.at)).abs() < 0.05) {
                Some(at) => at,
                None => {
                    faces.push(Face { spot: here, columns: Vec::new() });
                    faces.len() - 1
                }
            };
            let Face { spot, columns } = &mut faces[face];
            let s = dot(sub(here.at, spot.at), spot.u);
            let half = js_hypot2(o.corners[1][0] - o.corners[0][0], o.corners[1][2] - o.corners[0][2]) / 2.0;
            match columns.iter_mut().find(|c| (c.0 - s).abs() < 0.1) {
                Some(column) => column.2.push(here.at[1]),
                None => columns.push((s, half, vec![here.at[1]])),
            }
        }
        faces.retain(|f| f.columns.len() >= 2 && f.columns.iter().any(|c| c.2.len() >= 2));
        let Some(most) = faces.iter().map(|f| f.columns.len()).max() else { return };
        faces.retain(|f| f.columns.len() * 5 >= most * 3);
        let own_face = own(seed, OWN_BALCONY_FACE);
        if own_face < 0.6 {
            let one = (own_face / 0.6 * faces.len() as f64) as usize;
            faces = vec![faces.swap_remove(one)];
        }
        let [deep, slab, under, rail] = BALCONY;
        let [beside, wide, tall] = BALCONY_DOOR;
        let panel = DetailPaint::Rgb(pick(&PANELS, seed, OWN_PANEL));
        let concrete = DetailPaint::Rgb(CONCRETE_RGB);
        let step = if own(seed, OWN_BALCONY_STEP) < 0.6 { 2 } else { 3 };
        for Face { spot, mut columns } in faces {
            columns.sort_by(|a, b| a.0.total_cmp(&b.0));
            let ground = columns.iter().flat_map(|c| &c.2).copied().fold(f64::INFINITY, f64::min);
            for at in (0..columns.len() - 1).step_by(step) {
                let ((s, half, rows), (next, _, beyond)) = (&columns[at], &columns[at + 1]);
                if next - s < BALCONY_GAP[0] || next - s > BALCONY_GAP[1] {
                    continue;
                }
                for &sill in rows.iter().filter(|&&sill| sill > ground + 1.0 && beyond.iter().any(|b| (b - sill).abs() < 0.1)) {
                    let floor = sill - under;
                    let door = [s + half + beside, s + half + beside + wide];
                    let along = [s - half - 0.35, door[1] + 0.4];
                    to.anchor = spot.point((along[0] + along[1]) / 2.0, -0.05, floor - slab / 2.0);
                    to.level = SHELL;
                    to.block(&spot, along, [0.0, deep], [floor - slab, floor], FRONT | SIDES | TOP | BOTTOM, concrete);
                    // Its panels, which stand a hand over the slab, seen from outside and from within.
                    let (low, high) = (floor + 0.08, floor + rail);
                    to.block(&spot, along, [deep - 0.05, deep], [low, high], FRONT, panel);
                    to.block(&spot, along, [0.0, deep], [low, high], SIDES, panel);
                    to.level = HOLLOW;
                    to.block(&spot, along, [deep - 0.05, deep], [low, high], BACK | TOP, panel);
                    for (s, inner) in [(along[0], spot.u), (along[1], spot.u.map(|v| -v))] {
                        let s1 = s + if s == along[0] { 0.05 } else { -0.05 };
                        to.quad([spot.point(s1, 0.0, low), spot.point(s1, deep, low), spot.point(s1, deep, high), spot.point(s1, 0.0, high)], inner, panel);
                        to.quad([spot.point(s, 0.0, high), spot.point(s, deep, high), spot.point(s1, deep, high), spot.point(s1, 0.0, high)], [0.0, 1.0, 0.0], panel);
                    }
                    to.block(&spot, [door[0] - 0.07, door[1] + 0.07], [0.0, 0.025], [floor, floor + tall + 0.07], FRONT, DetailPaint::Trim);
                    to.block(&spot, [door[0] + 0.06, door[1] - 0.06], [0.0, 0.035], [floor + 0.55, floor + tall - 0.06], FRONT, DetailPaint::Rgb(PANE_RGB));
                }
            }
        }
    }

    /// The height of the top of the wall over `at`, a point on it facing `n`.
    fn wall_top(&self, at: P, n: P) -> f64 {
        let u = [-n[2], 0.0, n[0]];
        let mut top = at[1];
        for t in self.range.first..self.range.first + self.range.walls {
            let p = look_poly(self.look, t);
            if dot(normal_of(&p), n) < 0.999 || dot(sub(p[0], at), n).abs() > 0.05 {
                continue;
            }
            let along = p.iter().map(|&c| dot(sub(c, at), u));
            if along.clone().fold(f64::INFINITY, f64::min) < 0.01 && along.fold(f64::NEG_INFINITY, f64::max) > -0.01 {
                top = p.iter().map(|c| c[1]).fold(top, f64::max);
            }
        }
        top
    }

    /// Over a shop's panes an awning the length of them, and over that its sign, where the wall is tall enough.
    fn shop_front(&self, to: &mut Fitter, seed: u32) {
        let Some(door) = self.openings.iter().find(|o| o.door) else { return };
        let spot = Spot::under(door);
        let front: Vec<&Opening> = self.openings.iter().filter(|o| dot(o.normal, spot.n) > 0.9995 && dot(sub(o.corners[0], spot.at), spot.n).abs() < 0.05).collect();
        if front.len() < 2 {
            return;
        }
        let along = front.iter().flat_map(|o| o.corners).map(|c| dot(sub(c, spot.at), spot.u));
        let s = [along.clone().fold(f64::INFINITY, f64::min) - 0.25, along.fold(f64::NEG_INFINITY, f64::max) + 0.25];
        let over = front.iter().map(|o| o.corners[2][1]).fold(f64::NEG_INFINITY, f64::max);
        let room = self.wall_top(spot.point((s[0] + s[1]) / 2.0, 0.0, over), spot.n) - over;
        if room < 0.35 {
            return;
        }
        let colour = DetailPaint::Rgb(pick(&SIGNS, seed, OWN_SIGN));
        // In lengths, each hanging from its own stretch of wall.
        let count = pieces(s[1] - s[0], self.cut);
        for i in 0..count {
            let s = [s[0] + (s[1] - s[0]) * i as f64 / count as f64, s[0] + (s[1] - s[0]) * (i + 1) as f64 / count as f64];
            to.anchor = spot.point((s[0] + s[1]) / 2.0, -0.05, over + 0.15);
            to.level = SHELL;
            to.block(&spot, s, [0.0, 1.3], [over + 0.12, over + 0.24], FRONT | SIDES | TOP | BOTTOM, DetailPaint::Trim);
            let high = (room - 0.4).min(0.8);
            if high > 0.35 {
                to.block(&spot, s, [0.0, 0.14], [over + 0.24, over + 0.24 + high], FRONT | SIDES | TOP, colour);
            }
        }
    }

    /// Over each front door that has no porch a canopy, and under it a step.
    fn entrances(&self, to: &mut Fitter, seed: u32) {
        let kind = self.range.kind;
        // How wide the canopy is over the door's width, how deep, and whether it stands on posts.
        let (over, deep, posts) = match kind {
            BUILDING_TERRACE => (0.5, 0.8, false),
            BUILDING_FLATS => (1.2, 1.3, false),
            BUILDING_PUBLIC => (1.6, 2.0, true),
            BUILDING_HALL => (0.6, 1.0, false),
            BUILDING_VILLA => (0.8, 0.9, false),
            BUILDING_PLAIN if entrance(self.range, seed) == Entrance::Canopy => (0.8, 0.9, false),
            _ => (0.0, 0.0, false),
        };
        for door in self.openings.iter().filter(|o| o.door) {
            let spot = Spot::under(door);
            let half = js_hypot2(door.corners[1][0] - door.corners[0][0], door.corners[1][2] - door.corners[0][2]) / 2.0;
            let (foot, top) = (door.corners[0][1], door.corners[2][1]);
            if deep > 0.0 && self.wall_top([spot.at[0], top, spot.at[2]], spot.n) > top + 0.6 {
                // Over the leaf of a door that stands open, which is taller than a shut one's.
                let low = top + 0.42;
                to.level = HOLLOW;
                to.anchor = spot.point(0.0, -0.05, low);
                let s = [-half - over / 2.0, half + over / 2.0];
                to.block(&spot, s, [0.0, deep], [low, low + 0.12], FRONT | SIDES | TOP | BOTTOM, DetailPaint::Trim);
                if posts {
                    for side in [s[0] + 0.12, s[1] - 0.12] {
                        to.block(&spot, [side - 0.06, side + 0.06], [deep - 0.24, deep - 0.12], [foot - 0.5, low], FRONT | BACK | SIDES, DetailPaint::Trim);
                    }
                }
            }
            // A step up to the floor, which is higher than the ground; what is driven into has none.
            if half < 1.0 && !matches!(kind, BUILDING_BARN | BUILDING_HALL | BUILDING_OUTBUILDING | BUILDING_SHOP) {
                to.level = WHOLE;
                to.anchor = spot.point(0.0, -0.05, foot + 0.2);
                to.block(&spot, [-half - 0.2, half + 0.2], [0.0, 0.55], [foot - 0.6, foot + 0.15], FRONT | SIDES | TOP, DetailPaint::Rgb(CONCRETE_RGB));
            }
        }
    }

    /// Vents along the ridge of a big roof: stacks on flats and public buildings, low hoods on a hall, a lantern or two on a barn.
    fn ridge_vents(&self, to: &mut Fitter, ridge: &Ridge, sheet: DetailPaint) {
        // Half its length along the ridge, half its width, how high it stands, what of, and how far apart they are.
        let (ha, hb, up, paint, apart) = match self.range.kind {
            BUILDING_HALL | BUILDING_FIRE_STATION | BUILDING_SHOP => (0.8, 0.35, 0.45, sheet, 9.0),
            BUILDING_BARN => (0.45, 0.45, 0.9, DetailPaint::Wall, 12.0),
            BUILDING_FLATS => (0.5, 0.3, 1.1, DetailPaint::Chimney, 13.0),
            _ => (0.35, 0.3, 0.8, sheet, 11.0),
        };
        let count = ((ridge.length / apart) as usize).min(8);
        let spot = Spot { at: ridge.from, u: [ridge.u[0], 0.0, ridge.u[1]], n: [-ridge.u[1], 0.0, ridge.u[0]] };
        for i in 0..count {
            let s = ridge.length * (i as f64 + 0.5) / count as f64;
            let corners = [[-ha, -hb], [ha, -hb], [ha, hb], [-ha, hb]].map(|[a, b]| spot.point(s + a, b, 0.0)).map(|p| roof_at(self.roof, p[0], p[2]));
            let [Some(a), Some(b), Some(c), Some(d)] = corners else { continue };
            let (low, high) = (a.min(b).min(c).min(d), ridge.from[1]);
            to.anchor = spot.point(s, 0.0, high - 0.15);
            to.level = SHELL;
            to.block(&spot, [s - ha, s + ha], [-hb, hb], [low - 0.1, high + up], FRONT | BACK | SIDES, paint);
            // Its lid, a little wider.
            to.block(&spot, [s - ha - 0.08, s + ha + 0.08], [-hb - 0.08, hb + 0.08], [high + up, high + up + 0.1], FRONT | BACK | SIDES | TOP | BOTTOM, sheet);
        }
    }

    /// Boxes on a flat roof: on flats the head of the stairs, on the rest a plant, and fans round them.
    fn roof_boxes(&self, to: &mut Fitter, seed: u32, sheet: DetailPaint) {
        let ring: Vec<[f64; 2]> = self.range.footprint.chunks_exact(2).map(|p| [f64::from(p[0]) / 100.0, f64::from(p[1]) / 100.0]).collect();
        // Along the longest side of the footprint.
        let mut longest = ([0.0, 0.0], 0.0);
        for k in 0..ring.len() {
            let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
            let d = js_hypot2(b[0] - a[0], b[1] - a[1]);
            if d > longest.1 + 1e-6 {
                longest = ([(b[0] - a[0]) / d, (b[1] - a[1]) / d], d);
            }
        }
        if longest.1 < 8.0 {
            return;
        }
        let u = longest.0;
        let mut span = [[f64::INFINITY, f64::NEG_INFINITY]; 2];
        for p in self.roof {
            for (k, v) in [p[0] * u[0] + p[2] * u[1], p[2] * u[0] - p[0] * u[1]].into_iter().enumerate() {
                span[k] = [span[k][0].min(v), span[k][1].max(v)];
            }
        }
        let area = (span[0][1] - span[0][0]) * (span[1][1] - span[1][0]);
        let wanted = ((area / 160.0) as usize).clamp(1, 6);
        let mut stood: Vec<[f64; 2]> = Vec::new();
        for tried in 0..24 {
            if stood.len() == wanted {
                break;
            }
            let big = stood.is_empty();
            let (ha, hb, up) = match (big, self.range.kind) {
                (true, BUILDING_FLATS) => (1.7, 1.3, 2.1),
                (true, _) => (1.5, 1.0, 1.3),
                _ if stood.len() % 2 == 1 => (0.45, 0.45, 0.7),
                _ => (0.8, 0.5, 0.6),
            };
            let place = [0, 1].map(|k| span[k][0] + (span[k][1] - span[k][0]) * own(seed, OWN_ROOF_BOX + tried * 2 + k as u32));
            let at = [place[0] * u[0] - place[1] * u[1], place[0] * u[1] + place[1] * u[0]];
            if stood.iter().any(|s| js_hypot2(s[0] - at[0], s[1] - at[1]) < 4.0) {
                continue;
            }
            // Wholly on one level of the roof, with some of it left round it.
            let clear = 1.0;
            let spot = Spot { at: [at[0], 0.0, at[1]], u: [u[0], 0.0, u[1]], n: [-u[1], 0.0, u[0]] };
            let under = [[0.0, 0.0], [-ha - clear, -hb - clear], [ha + clear, -hb - clear], [ha + clear, hb + clear], [-ha - clear, hb + clear]].map(|[a, b]| spot.point(a, b, 0.0)).map(|p| roof_at(self.roof, p[0], p[2]));
            let Some(y) = under[0] else { continue };
            if under.iter().any(|v| v.is_none_or(|v| (v - y).abs() > 0.05)) {
                continue;
            }
            stood.push(at);
            to.anchor = [at[0], y - 0.05, at[1]];
            to.level = if big { SHELL } else { HOLLOW };
            let paint = if big && self.range.kind == BUILDING_FLATS { DetailPaint::Wall } else { sheet };
            to.block(&spot, [-ha, ha], [-hb, hb], [y, y + up], FRONT | BACK | SIDES, paint);
            to.block(&spot, [-ha - 0.08, ha + 0.08], [-hb - 0.08, hb + 0.08], [y + up, y + up + 0.12], FRONT | BACK | SIDES | TOP | BOTTOM, sheet);
        }
    }
}

/// What a plain house has over its front door.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Entrance {
    Porch,
    Canopy,
    Bare,
}

/// What the plain house `range`, whose number is `seed`, has over its front door.
pub fn entrance(range: &LookRange, seed: u32) -> Entrance {
    debug_assert_eq!(range.kind, BUILDING_PLAIN);
    match own(seed, OWN_ENTRANCE) {
        v if v < 0.45 => Entrance::Porch,
        v if v < 0.85 => Entrance::Canopy,
        _ => Entrance::Bare,
    }
}

#[cfg(test)]
mod tests {
    use super::super::details::details_of;
    use super::super::testing::{gabled, look_of, openings, quad};
    use super::super::{BUILDING_TERRACE, Finish};
    use super::*;

    /// A block 30 × 12 m and `high` metres tall under a flat roof: 8 wall triangles, then 2 of roof.
    fn block(high: f64) -> Vec<[f64; 3]> {
        let (w, d, h) = (30.0, 12.0, high);
        [
            quad([0.0, 0.0, 0.0], [w, 0.0, 0.0], [w, h, 0.0], [0.0, h, 0.0]),
            quad([w, 0.0, 0.0], [w, 0.0, d], [w, h, d], [w, h, 0.0]),
            quad([w, 0.0, d], [0.0, 0.0, d], [0.0, h, d], [w, h, d]),
            quad([0.0, 0.0, d], [0.0, 0.0, 0.0], [0.0, h, 0.0], [0.0, h, d]),
            quad([0.0, h, 0.0], [w, h, 0.0], [w, h, d], [0.0, h, d]),
        ]
        .concat()
    }

    /// The parts of a building of `kind` made of `corners`, one of many alike by `number`.
    fn parts(corners: &[[f64; 3]], roof: u32, kind: u8, number: i32, cut: Cut) -> Vec<DetailQuad> {
        let (vertices, triangles) = look_of(corners);
        let look = Mesh { vertices: &vertices, triangles: &triangles };
        let (w, d) = (corners[1][0], corners[7][2]);
        let footprint = [[0.0, 0.0], [w, 0.0], [w, d], [0.0, d]].iter().flatten().map(|v| (v * 100.0) as i32 + number).collect();
        let range = LookRange { first: 0, walls: 8, roof, kind, footprint, ..Default::default() };
        details_of(&look, &range, &openings(&look, &range), &Outline::of(&look, &range, Finish::Full), Finish::Full, cut)
    }

    #[test]
    fn every_part_hangs_from_a_point_in_the_walls_or_roof_so_that_it_falls_with_them() {
        for number in 0..12 {
            for kind in [BUILDING_PLAIN, BUILDING_FARMHOUSE, BUILDING_VILLA, BUILDING_CABIN, BUILDING_BARN, BUILDING_TERRACE] {
                let parts = parts(&gabled(), 4, kind, number, Cut::Grid);
                assert!(!parts.is_empty());
                for part in &parts {
                    let [x, y, z] = part.anchor;
                    // Just inside a wall, or just under the roof: 3 m up at the eaves and 5 m at the ridge, across the middle of 7 m.
                    let roof = 3.0 + 2.0 * (1.0 - (z - 3.5).abs() / 3.5);
                    let walled = x.min(10.0 - x).min(z).min(7.0 - z);
                    assert!(walled > 0.0 && y > -0.1 && y < roof, "kind {kind}: a part hangs from {:?}, outside the house", part.anchor);
                    assert!(walled < 0.2 || roof - y < 0.6, "kind {kind}: a part hangs from {:?}, in the middle of a room", part.anchor);
                }
            }
        }
    }

    #[test]
    fn flats_have_balconies_from_the_second_storey_up_seen_from_as_far_as_the_house_is() {
        for number in 0..12 {
            let parts = parts(&block(12.0), 2, BUILDING_FLATS, number, Cut::Lean);
            // What stands well out from the walls and is no canopy over a door.
            let out = |p: &P| (-p[2]).max(p[2] - 12.0).max(-p[0]).max(p[0] - 30.0);
            let balconies: Vec<&DetailQuad> = parts.iter().filter(|q| q.level == SHELL && q.corners.iter().any(|p| out(p) > 1.2)).collect();
            assert!(balconies.len() >= 3 * 8, "{} faces of balconies", balconies.len());
            // Over a man's head on the ground, and under the roof's edge.
            assert!(balconies.iter().flat_map(|q| &q.corners).all(|p| p[1] > 2.2 && p[1] < 12.0));
        }
    }
}
