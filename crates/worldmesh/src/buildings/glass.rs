//! The glass in a house's windows: a translucent sheet over each window's dark pane, in one mesh a tile
//! apart from the walls, so a pane can be broken on its own. Ported from `glassBuffers` and its helpers
//! in `client/src/render/glass.ts`, to the bit; breaking panes stays on the main thread there.

use super::geom::{P, add, hash, unit};
use super::openings::{Opening, PANE_OUT, facing};
use crate::{js_hypot2, js_hypot3};

/// How far the sheet stands out from the wall, metres: a hair in front of the dark pane, inside the frame.
const GLASS_OUT: f64 = PANE_OUT + 0.01;
/// How far inside the frame's inner edge the sheet stops, metres.
const GLASS_INSET: f64 = 0.01;
/// Vertices a pane takes, whole or broken: a sheet of two triangles, or up to four teeth.
pub const PANE_VERTICES: usize = 18;
/// Clear glass: a pale sheet, mostly seen through (linear colour and opacity).
const GLASS_RGBA: [f64; 4] = [0.503, 0.672, 0.823, 0.45];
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
}

/// The sheet's four corners, in order round it and wound to face out of the wall.
fn pane_sheet(o: &Opening) -> [P; 4] {
    let [a, b, _, d] = o.corners;
    let along = unit([b[0] - a[0], 0.0, b[2] - a[2]]);
    let (width, height) = (js_hypot2(b[0] - a[0], b[2] - a[2]), d[1] - a[1]);
    let at = |u: f64, v: f64| add(add(add(a, along, u), [0.0, v, 0.0], 1.0), o.normal, GLASS_OUT);
    let i = GLASS_INSET;
    facing([at(i, i), at(width - i, i), at(width - i, height - i), at(i, height - i)], o.normal)
}

/// The glass of the buildings' windows (`openings[building]`, `None` for one without), each building's
/// panes dressed as `dressings[building]` says (`glassBuffers`); `None` when there is no glass.
pub fn glass_mesh(openings: &[Option<Vec<Opening>>], dressings: &[Option<Dressing>]) -> Option<GlassMesh> {
    let count = openings.iter().flatten().flatten().filter(|o| !o.door).count();
    if count == 0 {
        return None;
    }
    let mut glass = GlassMesh { positions: vec![0.0; count * PANE_VERTICES * 3], normals: vec![0.0; count * PANE_VERTICES * 3], colors: vec![0.0; count * PANE_VERTICES * 4], custom: vec![0.0; count * PANE_VERTICES * 4], bounds: [0.0; 4], panes: vec![0; count * 2] };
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
}
