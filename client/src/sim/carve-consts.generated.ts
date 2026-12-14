// GENERATED from crates/shared/src/carve.rs by scripts/gen-consts.ts. Do not edit:
// change the Rust and run `npm run gen:consts`.

/**
 * Side of a cell, centimetres: every building is cut into cubes of this size, on one lattice for
 * the whole world (cell corners at multiples of it), so neighbouring buildings' cells line up.
 */
export const CELL = 72

/** Most cells in one building's grid (its bounding box). A building bigger than this is not carved. */
export const MAX_CELLS = 8000000

/**
 * Health of one cell against bullets: a rifle needs a few rounds to break out a piece of wall.
 * Blasts take cells outright.
 */
export const CELL_HP = 40

/**
 * Health of one cell of a bridge (`BUILDING_BRIDGE`): reinforced concrete, worn down only by what
 * a blast has left over past what it shrugs off (`combat`), about a dozen 40 mm rounds a cell.
 */
export const BRIDGE_CELL_HP = 250

/**
 * A bridge's cell left standing narrower than this many cells (`Shell::width`), and narrower than
 * it stood when whole, falls: a strip along the edge of a deck blown out between them does not
 * hang on as a beam. What the bridge was built narrower than this (a pier, a footbridge) stands
 * until something cuts it narrower still.
 */
export const NARROW = 4
