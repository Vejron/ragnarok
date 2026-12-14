// GENERATED from crates/shared/src/construct.rs by scripts/gen-consts.ts. Do not edit:
// change the Rust and run `npm run gen:consts`.

/** Brick: as tough as a building's own wall (a few rifle rounds, `CELL_HP`) and blasted as far. */
export const MATERIAL_BRICK = 0

/** Cubes a chunk is along each side. */
export const CHUNK = 16

/** Cubes in one chunk. */
export const CHUNK_CELLS = (CHUNK * CHUNK * CHUNK)

/** The six cubes that share a face with a cube, as steps. */
export const NEIGHBOURS = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]] as const
