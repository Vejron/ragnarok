// GENERATED from crates/sim-wasm/src/mounted.rs by scripts/gen-consts.ts. Do not edit:
// change the Rust and run `npm run gen:consts`.

/**
 * How many numbers a round is in `fly`'s answer: `[id, flags, x, y, z, vx, vy, vz, flown]`, where it
 * is (or stopped), metres, how fast it is going there, m/s, and how far it has flown, metres.
 */
export const ROUND = 9

/** `flags`: an Ion's bolt, not a bullet. */
export const BOLT = 1

/** `flags`: it stopped in this frame, where it is. */
export const ENDED = 2

/** `flags`: it sparks where it stopped. */
export const SPARKS = 4
