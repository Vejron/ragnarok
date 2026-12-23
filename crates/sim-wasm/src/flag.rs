//! A battle's flags as the browser draws them (`client_core::flag`): told whose each place is when the
//! server says, and asked each frame where the cloth of each hangs. `client/src/render/flags.ts` draws them.

use client_core::flag;
use wasm_bindgen::prelude::*;

/// How many strips a flag is in (`client_core::flag::STRIPS`).
pub const STRIPS: usize = 8;
/// How many numbers a flag or a strip hangs by: its hinge, metres, and the y and w of its turn.
pub const HUNG: usize = 5;
/// How many numbers a flag is in `frame`'s answer: whose it is (0 for a bare pole), the whole flag hung flat,
/// for far off, then each of its strips, `HUNG` numbers each.
pub const FLAG: usize = 46;

const _: () = assert!(STRIPS == flag::STRIPS && FLAG == 1 + HUNG * (1 + STRIPS));

#[wasm_bindgen]
#[derive(Default)]
pub struct Flags {
    flags: flag::Flags,
}

#[wasm_bindgen]
impl Flags {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Flags {
        Flags::default()
    }

    /// What the server says of each place, three numbers a place: `[owner, taker, progress]`.
    pub fn told(&mut self, places: &[f32]) {
        self.flags.told(places.as_chunks::<3>().0.iter().map(|&[owner, taker, progress]| flag::flown(owner as u8, taker as u8, progress)));
    }

    /// The flags `seconds` later at server tick `tick`, `FLAG` numbers a place, on poles whose feet are at
    /// `feet`, three numbers a place.
    pub fn frame(&mut self, feet: &[f64], tick: f64, seconds: f32) -> Vec<f64> {
        self.flags.haul(seconds);
        let mut out = Vec::with_capacity(self.flags.flown().len() * FLAG);
        for (flown, &foot) in self.flags.flown().iter().zip(feet.as_chunks::<3>().0) {
            out.push(f64::from(flown.team));
            for hung in std::iter::once(flag::flat(foot, flown.up, tick)).chain(flag::strips(foot, flown.up, tick)) {
                let [_, y, _, w] = hung.turn();
                out.extend([hung.at[0], hung.at[1], hung.at[2], f64::from(y), f64::from(w)]);
            }
        }
        out
    }
}
