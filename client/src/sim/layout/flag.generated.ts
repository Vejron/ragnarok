// GENERATED from crates/sim-wasm/src/flag.rs by scripts/gen-consts.ts. Do not edit:
// change the Rust and run `npm run gen:consts`.

/** How many strips a flag is in (`client_core::flag::STRIPS`). */
export const STRIPS = 8

/** How many numbers a flag or a strip hangs by: its hinge, metres, and the y and w of its turn. */
export const HUNG = 5

/**
 * How many numbers a flag is in `frame`'s answer: whose it is (0 for a bare pole), the whole flag hung flat,
 * for far off, then each of its strips, `HUNG` numbers each.
 */
export const FLAG = 46
