//! The glass in a house's windows: a translucent sheet over each window's dark pane, in one mesh a tile
//! apart from the walls, so a pane can be broken on its own. Ported from `glassBuffers` and its helpers
//! in `client/src/render/glass.ts`, to the bit: whether a round or a blast breaks a pane, and the teeth
//! and shards a broken one leaves, are decided from the server's numbers alone, so every client breaks
//! the same glass. The browser breaks its panes on its main thread with the TypeScript; the Quest's
//! engine with these.

use super::geom::{P, add, dot, hash, sub, unit};
use super::openings::{Opening, PANE_OUT, facing};
use crate::{js_hypot2, js_hypot3, js_round};

/// How far the sheet stands out from the wall, metres: a hair in front of the dark pane, inside the frame.
const GLASS_OUT: f64 = PANE_OUT + 0.01;
/// How far inside the frame's inner edge the sheet stops, metres.
const GLASS_INSET: f64 = 0.01;
/// Vertices a pane takes, whole or broken: a sheet of two triangles, or up to four teeth.
pub const PANE_VERTICES: usize = 18;
/// How far a round's end may be from the sheet along its normal to have gone through it, metres,
/// behind and in front: it stops on the wall's cell box, up to a cell (72 cm) in front of the wall.
const PANE_NEAR: [f64; 2] = [-0.12, 0.77];
/// How far outside a pane's rectangle a round still counts as through it, metres.
const PANE_SLACK: f64 = 0.08;
/// A blast breaks every pane within its radius and some out to this many radii, fewer the further.
pub const GLASS_REACH: f64 = 1.6;
/// Clear glass: a pale sheet, mostly seen through (linear colour and opacity).
pub const GLASS_RGBA: [f64; 4] = [0.503, 0.672, 0.823, 0.45];
/// A pane with its curtain or blind drawn: cream, white or a dull red, hardly seen through.
const CURTAIN_RGBA: [[f64; 4]; 4] = [[0.72, 0.68, 0.58, 0.88], [0.66, 0.68, 0.7, 0.85], [0.62, 0.64, 0.6, 0.9], [0.42, 0.2, 0.16, 0.88]];

/// How a building's panes are dressed: its seed (`building_seed`), and the shares of its panes with a
/// curtain drawn and with a lamp lit behind them after dark.
#[derive(Clone, Copy, Debug)]
pub struct Dressing {
    pub seed: f64,
    pub curtained: f64,
    pub lit: f64,
}

/// Pane `opening` of a building dressed `dressing`: which curtain is drawn, if any, and how bright the lamp behind it is after dark.
fn pane_dressing(dressing: &Dressing, opening: usize) -> (Option<usize>, f64) {
    let h = |salt: f64| hash(dressing.seed, opening as f64, 0.0, salt);
    let curtain = (h(61.0) < dressing.curtained).then(|| ((h(62.0) * CURTAIN_RGBA.len() as f64).floor() as usize) % CURTAIN_RGBA.len());
    // A lamp behind a curtain is dimmer; no two lamps are quite alike.
    let lamp = if h(63.0) < dressing.lit { (if curtain.is_none() { 1.0 } else { 0.7 }) * (0.7 + 0.5 * h(64.0)) } else { 0.0 };
    (curtain, lamp)
}

/// The glass of a tile's windows, drawn apart and translucent.
#[derive(Clone, Debug, Default)]
pub struct GlassMesh {
    pub positions: Vec<f32>,
    pub normals: Vec<f32>,
    /// Linear colour and opacity, four a vertex.
    pub colors: Vec<f32>,
    /// Four numbers a vertex, the first how bright the lamp behind the sheet is after dark.
    pub custom: Vec<f32>,
    /// The sphere round it: middle and radius, metres.
    pub bounds: [f64; 4],
    /// Two numbers a pane: the building's index in the tile, and the opening's index among its openings.
    pub panes: Vec<u32>,
    /// Each pane's window, for breaking it (`teeth_of`, `pane_struck`). The browser has its own.
    pub frames: Vec<Opening>,
}

/// A window's frame: its corner, the unit vector along the wall, its width and height, metres.
struct Frame {
    a: P,
    along: P,
    width: f64,
    height: f64,
}

impl Frame {
    fn of(o: &Opening) -> Self {
        let [a, b, _, d] = o.corners;
        Self { a, along: unit([b[0] - a[0], 0.0, b[2] - a[2]]), width: js_hypot2(b[0] - a[0], b[2] - a[2]), height: d[1] - a[1] }
    }

    /// The point `u` along the frame and `v` up it, on the sheet.
    fn at(&self, o: &Opening, u: f64, v: f64) -> P {
        add(add(add(self.a, self.along, u), [0.0, v, 0.0], 1.0), o.normal, GLASS_OUT)
    }
}

/// The sheet's four corners, in order round it and wound to face out of the wall.
fn pane_sheet(o: &Opening) -> [P; 4] {
    let frame = Frame::of(o);
    let (i, w, h) = (GLASS_INSET, frame.width, frame.height);
    facing([frame.at(o, i, i), frame.at(o, w - i, i), frame.at(o, w - i, h - i), frame.at(o, i, h - i)], o.normal)
}

/// The middle of the pane, on the sheet.
pub fn pane_centre(o: &Opening) -> P {
    let frame = Frame::of(o);
    frame.at(o, frame.width / 2.0, frame.height / 2.0)
}

/// The teeth of glass left in a broken pane's frame: two to four triangles with their base on a side
/// of the frame and their point reaching into the pane, the same for the same pane, each wound to
/// face out of the wall (`teethOf`).
pub fn teeth_of(o: &Opening) -> Vec<[P; 3]> {
    let frame = Frame::of(o);
    let (width, height) = (frame.width, frame.height);
    let c = pane_centre(o);
    let h = |salt: f64| hash(c[0], c[1], c[2], salt);
    let count = 2 + (h(1.0) * 3.0).floor() as usize;
    let mut teeth = Vec::with_capacity(count);
    for k in 0..count {
        let k64 = k as f64;
        let side = ((h(10.0 + k64) * 4.0).floor() as usize) % 4;
        let t = 0.15 + 0.7 * h(20.0 + k64);
        let half = 0.07 + 0.1 * h(30.0 + k64);
        let reach = 0.12 + 0.18 * h(40.0 + k64);
        let lean = (h(50.0 + k64) - 0.5) * 0.1;
        // Along the side, from its start: (u, v) on the frame's inner edge, and the way into the pane.
        let length = if side.is_multiple_of(2) { width } else { height };
        let s = t * length;
        let edge = |p: f64| match side {
            0 => [p, GLASS_INSET],
            1 => [width - GLASS_INSET, p],
            2 => [p, height - GLASS_INSET],
            _ => [GLASS_INSET, p],
        };
        let into: [f64; 2] = match side {
            0 => [0.0, 1.0],
            1 => [-1.0, 0.0],
            2 => [0.0, -1.0],
            _ => [1.0, 0.0],
        };
        let (b0, b1) = (edge(GLASS_INSET.max(s - half)), edge((length - GLASS_INSET).min(s + half)));
        let base = edge(s);
        let tip = [base[0] + into[0] * reach + into[1] * lean, base[1] + into[1] * reach - into[0] * lean];
        let (p, q, r) = (frame.at(o, b0[0], b0[1]), frame.at(o, b1[0], b1[1]), frame.at(o, tip[0], tip[1]));
        let (e, f) = (sub(q, p), sub(r, p));
        let n = [e[1] * f[2] - e[2] * f[1], e[2] * f[0] - e[0] * f[2], e[0] * f[1] - e[1] * f[0]];
        teeth.push(if dot(n, o.normal) >= 0.0 { [p, q, r] } else { [q, p, r] });
    }
    teeth
}

/// Whether a round that ended at `at` went through pane `o`: at the sheet, give or take the wall's
/// cell box in front of it (`paneStruck`).
pub fn pane_struck(o: &Opening, at: P) -> bool {
    let frame = Frame::of(o);
    let d = sub(at, frame.a);
    let out = dot(d, o.normal) - GLASS_OUT;
    if !(PANE_NEAR[0]..=PANE_NEAR[1]).contains(&out) {
        return false;
    }
    let (u, v) = (dot(d, frame.along), d[1]);
    u >= -PANE_SLACK && u <= frame.width + PANE_SLACK && v >= -PANE_SLACK && v <= frame.height + PANE_SLACK
}

/// Whether a blast at `at` of `radius` breaks pane `o`: every pane within the radius, none past
/// `GLASS_REACH` radii or on the far side of its house, and between those fewer the further, decided
/// by the pane and the blast alone so it is the same on every client (`paneBlasted`).
pub fn pane_blasted(o: &Opening, at: P, radius: f64) -> bool {
    let c = pane_centre(o);
    let d = js_hypot3(c[0] - at[0], c[1] - at[1], c[2] - at[2]);
    if d < radius {
        return true;
    }
    let reach = GLASS_REACH * radius;
    if d > reach || dot(sub(at, c), o.normal) < -0.3 * d {
        return false;
    }
    let t = (d - radius) / (reach - radius);
    let salt = js_round(at[0] * 100.0) * 0.0113 + js_round(at[1] * 100.0) * 0.0071 + js_round(at[2] * 100.0) * 0.0137;
    hash(c[0], c[1], c[2], salt) < 1.0 - t * t
}

/// Where `count` shards of pane `o` start from, scattered over it, with a size each, metres; the same
/// for the same pane (`glassShards`).
pub fn glass_shards(o: &Opening, count: usize) -> Vec<(P, f64)> {
    let frame = Frame::of(o);
    let c = pane_centre(o);
    (0..count)
        .map(|k| {
            let k = k as f64;
            let u = 0.1 + 0.8 * hash(c[0], c[1], c[2], 100.0 + k);
            let v = 0.1 + 0.8 * hash(c[0], c[1], c[2], 200.0 + k);
            (frame.at(o, u * frame.width, v * frame.height), 0.08 + 0.12 * hash(c[0], c[1], c[2], 300.0 + k))
        })
        .collect()
}

/// The glass of the buildings' windows (`openings[building]`, `None` for one without), each building's
/// panes dressed as `dressings[building]` says (`glassBuffers`); `None` when there is no glass.
pub fn glass_mesh(openings: &[Option<Vec<Opening>>], dressings: &[Option<Dressing>]) -> Option<GlassMesh> {
    let count = openings.iter().flatten().flatten().filter(|o| !o.door).count();
    if count == 0 {
        return None;
    }
    let mut glass = GlassMesh { positions: vec![0.0; count * PANE_VERTICES * 3], normals: vec![0.0; count * PANE_VERTICES * 3], colors: vec![0.0; count * PANE_VERTICES * 4], custom: vec![0.0; count * PANE_VERTICES * 4], bounds: [0.0; 4], panes: vec![0; count * 2], frames: Vec::with_capacity(count) };
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut pane = 0;
    for (building, list) in openings.iter().enumerate() {
        for (opening, o) in list.iter().flatten().enumerate() {
            if o.door {
                continue;
            }
            // Whole: the sheet's six corners, the slots it does not need collapsed onto its first corner.
            let base = pane * PANE_VERTICES * 3;
            let [p, q, r, s] = pane_sheet(o);
            let sheet = [p, q, r, p, r, s];
            for v in 0..PANE_VERTICES {
                let corner = if v < 6 { sheet[v] } else { o.corners[0] };
                for k in 0..3 {
                    glass.positions[base + v * 3 + k] = corner[k] as f32;
                    glass.normals[base + v * 3 + k] = o.normal[k] as f32;
                }
            }
            glass.panes[pane * 2] = building as u32;
            glass.panes[pane * 2 + 1] = opening as u32;
            glass.frames.push(*o);
            let (curtain, lamp) = dressings[building].as_ref().map_or((None, 0.0), |d| pane_dressing(d, opening));
            for v in 0..PANE_VERTICES {
                let at = (pane * PANE_VERTICES + v) * 4;
                let rgba = match curtain {
                    Some(c) if v < 6 => CURTAIN_RGBA[c],
                    _ => GLASS_RGBA,
                };
                for k in 0..4 {
                    glass.colors[at + k] = rgba[k] as f32;
                }
                if v < 6 {
                    glass.custom[at] = lamp as f32;
                }
            }
            for p in o.corners {
                for k in 0..3 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
            }
            pane += 1;
        }
    }
    glass.bounds = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, (lo[2] + hi[2]) / 2.0, js_hypot3(hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]) / 2.0 + 0.1];
    Some(glass)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A window 1 × 1.3 m in a wall facing −z.
    fn window(x: f64) -> Opening {
        Opening { corners: [[x, 1.0, 0.0], [x - 1.0, 1.0, 0.0], [x - 1.0, 2.3, 0.0], [x, 2.3, 0.0]], normal: [0.0, 0.0, -1.0], door: false, head: 0, open: false }
    }

    #[test]
    fn panes_have_curtains_and_lamps_by_their_buildings_seed_and_more_lamps_in_a_home_than_in_a_barn() {
        let share = |(curtained, lit): (f64, f64), curtain: bool| {
            let mut n = 0;
            for seed in 1..=200 {
                for opening in 0..10 {
                    let dressing = Dressing { seed: f64::from(seed), curtained, lit };
                    let pane = pane_dressing(&dressing, opening);
                    assert_eq!(pane, pane_dressing(&dressing, opening));
                    if if curtain { pane.0.is_some() } else { pane.1 > 0.0 } {
                        n += 1;
                    }
                }
            }
            f64::from(n) / 2000.0
        };
        // As a home's and a barn's panes are dressed (`dressing_of`).
        let (home, barn) = ((0.3, 0.45), (0.0, 0.06));
        assert!((0.35..0.55).contains(&share(home, false)));
        assert!(share(barn, false) < 0.12);
        assert!(share(home, true) > 0.2);
        assert_eq!(share(barn, true), 0.0);
    }

    #[test]
    fn a_panes_curtain_and_lamp_are_on_its_sheet_only_so_its_broken_teeth_are_clear_and_dark() {
        let openings = vec![window(0.0), window(3.0)];
        let dressing = Dressing { seed: 7.0, curtained: 1.0, lit: 1.0 };
        let glass = glass_mesh(&[Some(openings)], &[Some(dressing)]).unwrap();
        for pane in 0..2 {
            let (curtain, lamp) = pane_dressing(&dressing, glass.panes[pane * 2 + 1] as usize);
            let curtain = curtain.unwrap();
            assert!(lamp > 0.0);
            for v in 0..PANE_VERTICES {
                let at = (pane * PANE_VERTICES + v) * 4;
                let want = if v < 6 { CURTAIN_RGBA[curtain] } else { GLASS_RGBA };
                assert_eq!(&glass.colors[at..at + 4], &want.map(|c| c as f32));
                assert_eq!(glass.custom[at], if v < 6 { lamp as f32 } else { 0.0 });
            }
        }
        // A building with no dressing has clear, dark panes.
        let bare = glass_mesh(&[Some(vec![window(0.0)])], &[None]).unwrap();
        assert!(bare.custom.iter().all(|&x| x == 0.0));
        assert_eq!(bare.colors[3], GLASS_RGBA[3] as f32);
    }

    #[test]
    fn a_panes_teeth_shards_and_whether_a_round_or_a_blast_breaks_it_are_the_browsers_to_the_bit() {
        // A window 1.3 m wide and 1.35 m tall in a wall facing away from -z and a little -x, and what
        // `glass.ts` made of it, as Node gave it.
        let o = Opening { corners: [[10.3, 1.1, -4.2], [9.1, 1.1, -3.7], [9.1, 2.45, -3.7], [10.3, 2.45, -4.2]], normal: [-0.384615, 0.0, -0.923077], door: false, head: 0, open: false };
        assert_eq!(pane_centre(&o), [9.680769249999999, 1.7750000000000001, -3.9961538500000002]);
        let teeth: Vec<[P; 3]> = vec![[[9.962130429323867, 1.11, -4.113387674718278], [9.692123539622978, 1.11, -4.000884804009574], [9.823088513117389, 1.3099682680517435, -4.055453542965578]], [[9.090000019230768, 1.887057522677351, -3.750000003846154], [9.090000019230768, 2.105504146825988, -3.750000003846154], [9.284324039084368, 1.978997986202594, -3.83096834545182]]];
        assert_eq!(teeth_of(&o), teeth);
        let shards: Vec<(P, f64)> = vec![([9.58011897628951, 1.7472834952361884, -3.954216235953963], 0.15011357265524566), ([9.367896402904867, 1.4710469662491232, -3.8657901637103618], 0.08246311942115427), ([9.633170751610875, 1.3900663108937443, -3.976321142337865], 0.11787590329535305), ([9.657415813559771, 1.3283600231818855, -3.986423251483238], 0.09902811367064715), ([9.265268753076077, 2.043412539288402, -3.8230286429483655], 0.18978998055681584), ([10.154627426097274, 1.538214399907738, -4.193594756707197], 0.17960025073960423), ([9.881543421054364, 1.988451352287084, -4.079809754605985], 0.13429941951297225)];
        assert_eq!(glass_shards(&o, 7), shards);
        let struck = [[9.7, 1.8, -4.3], [9.7, 1.8, -3.0], [11.0, 1.8, -4.5], [9.7, 1.8, -4.9]].map(|at| pane_struck(&o, at));
        assert_eq!(struck, [true, false, false, false]);
        let blasted = [[5.0, 2.0, -8.0], [3.0, 1.0, -9.0], [2.0, 1.0, -12.0], [12.0, 1.0, -1.0], [6.5, 0.4, -9.3]].map(|at| pane_blasted(&o, at, 4.0));
        assert_eq!(blasted, [false, false, false, true, false]);
    }
}
