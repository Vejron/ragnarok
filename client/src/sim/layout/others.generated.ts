// GENERATED from crates/sim-wasm/src/others.rs by scripts/gen-consts.ts. Do not edit:
// change the Rust and run `npm run gen:consts`.

/**
 * How many numbers a round leaving its gun is in `roundsLeaving`'s answer: `[id, shooter, item, x,
 * y, z, hx, hy, hz]`, where it left, metres, and the way it went, a unit vector.
 */
export const LEAVING = 9

/** How many numbers lead `flyRounds`' answer: `[flying, struck, gone, cracks]`, how many of each follow. */
export const ROUNDS_HEAD = 4

/**
 * How many numbers a round in the air is in `flyRounds`' answer: `[id, x, y, z, hx, hy, hz]`, where it
 * is drawn, metres, and the way it is going, a unit vector.
 */
export const FLYING = 7

/**
 * How many numbers a round that struck is in `flyRounds`' answer: `[id, shooter, item, x, y, z]`,
 * where it struck, metres. A round gone out of range is its id alone, and a crack where it went by
 * the listener its `[x, y, z]`, metres.
 */
export const STRUCK = 6
