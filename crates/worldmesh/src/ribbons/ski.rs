//! Groomed ski tracks on the snow (`skiRibbons` in `client/src/render/skitrails.ts`): a smooth lane
//! with two classic tracks cut into it.

use super::rails::{mitres, sweep};
use super::shade::Surface;
use super::{Layer, NO_FRAME, Point2, Ribbon};

/// A groomed trail, metres.
#[derive(Clone, Debug)]
pub struct SkiTrail {
    pub width: f64,
    pub points: Vec<Point2>,
}

const LANE_COLOR: u32 = 0xfcfdff;
const GROOVE_COLOR: u32 = 0x8ea3bd;
/// How far each classic track's middle is from the trail's, metres (`SKI_GROOVE_OFFSET` in `crates/shared`).
const SKI_GROOVE_OFFSET: f64 = 0.8;
/// Each ski's groove is one of a pair this far apart, metres.
const GROOVE_GAP: f64 = 0.22;
/// Lines on the snow, not ridges: under a ski's height, over the nearest terrain's 4 cm of simplification.
const GROOVE: [[f64; 2]; 2] = [[-0.06, 0.045], [0.06, 0.045]];

pub fn ski_ribbons(trails: &[SkiTrail], shade: &mut dyn Surface, step: f64) -> Vec<Ribbon> {
    let mut lane = Layer::plain(0.04, step);
    let mut grooves = Layer::plain(0.0, step);
    for trail in trails {
        let half = trail.width / 2.0;
        for pair in trail.points.windows(2) {
            lane.segment(shade, pair[0], pair[1], half, 0.0, 0.0, 0.0, 0.0, half, half);
        }
        for &[x, z] in &trail.points {
            lane.disc(shade, x, z, half, NO_FRAME, 0.0);
        }
        let normals = mitres(&trail.points);
        for track in [-SKI_GROOVE_OFFSET, SKI_GROOVE_OFFSET] {
            for side in [-GROOVE_GAP / 2.0, GROOVE_GAP / 2.0] {
                sweep(&mut grooves, shade, &trail.points, &normals, track + side, &GROOVE);
            }
        }
    }
    [lane.ribbon(LANE_COLOR, 8.0), grooves.ribbon(GROOVE_COLOR, 14.0)].into_iter().flatten().collect()
}
