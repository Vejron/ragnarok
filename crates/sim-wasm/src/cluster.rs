//! The canopies vehicles dropped from an aeroplane come down under, as the browser draws them (`client_core::cluster`):
//! told each frame which vehicles hang from theirs, and asked what is drawn of them all.
//! `client/src/render/cargochutes.ts` draws them.

use crate::people::Ground;
use client_core::cluster;
use wasm_bindgen::prelude::*;

/// How many numbers a part is in `frame`'s answer: which it is (a stage, the heap or the sling, by its number), where, metres, its turn and its size.
pub const PART: usize = 9;
/// The number of the heap, and that of the sling.
pub const HEAP: usize = 4;
pub const SLING: usize = 5;

const _: () = assert!(HEAP == client_core::figure::canopy::HEAP && SLING == cluster::SLING);

#[wasm_bindgen]
#[derive(Default)]
pub struct Clusters {
    clusters: cluster::Clusters,
}

#[wasm_bindgen]
impl Clusters {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Clusters {
        Clusters::default()
    }

    /// Vehicle `id` hangs this frame from canopies that have filled so far, 0 to 1: `at` is its middle, metres, and its turn, seven numbers.
    pub fn hang(&mut self, id: u32, at: &[f64], fill: f64) {
        if let &[x, y, z, qx, qy, qz, qw] = at {
            self.clusters.hang(id, [x, y, z], [qx, qy, qz, qw], fill);
        }
    }

    /// What is drawn of them all `seconds` later, `PART` numbers a part.
    pub fn frame(&mut self, seconds: f64, ground: &Ground) -> Vec<f64> {
        let known = |x: f64, z: f64| Some(ground.at(x, z)).filter(|height| height.is_finite());
        self.clusters.frame(seconds, known).iter().flat_map(|(_, shown)| {
            let ([x, y, z], [qx, qy, qz, qw]) = (shown.at, shown.turn);
            [shown.part as f64, x, y, z, qx, qy, qz, qw, shown.scale]
        }).collect()
    }
}
