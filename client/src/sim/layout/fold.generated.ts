// GENERATED from crates/sim-wasm/src/fold.rs by scripts/gen-consts.ts. Do not edit:
// change the Rust and run `npm run gen:consts`.

/**
 * Where each thing a frame says starts in `FoldFrames`' numbers, as `render/skua.ts` reads them.
 * How far into its other form it is drawn, 0 (as the model is built) to 1.
 */
export const AMOUNT = 0

/** Whether a fold began this frame, 1 or 0. */
export const BEGAN = 1

/** Whether each foot (left, right) came down this frame, 1 or 0. */
export const FEET_DOWN = 2

/** How far above where its hull is it is drawn, metres: it sinks into each stride. */
export const LIFT = 4

/**
 * Every folding node, in `names`' order, each where it is and how it is turned in the hull's frame,
 * x, y, z and x, y, z, w.
 */
export const PARTS = 5

/** How many numbers each part takes. */
export const PART = 7
