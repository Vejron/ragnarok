import { forestShares } from './groundrasters'
import { TREE_BIRCH, TREE_BROADLEAF, TREE_COLUMNAR, TREE_LOWWIDE, TREE_ORNAMENTAL, TREE_PINE, TREE_SPRUCE, type Tree } from '@/world'

/*
 * Which forest stands where on a tile, from the trees themselves. The importer has already given every
 * tree its species from Naturvårdsverket's layers (`crates/osm-import/src/species.rs`), so the stand
 * about a spot is the crowns about it: pine, spruce or broadleaf. The forest's floor follows it
 * (GROUND-COVER.md#the-forests-floor): what is painted (`paintCover`), what grass grows (`grassMask`) and what stands
 * in it (`forestfloor.ts`). Nothing here touches the scene or the DOM, so it runs in the tile worker.
 */

/** A forest's floor, by the trees over it. `FLOOR_MIXED` is a wood with too few trees near to say. */
export const FLOOR_MIXED = 0
/** Pine heath: dry, open ground of lingonberry, heather and reindeer lichen. */
export const FLOOR_HEATH = 1
/** Spruce: deep shade over a carpet of moss and bilberry. */
export const FLOOR_MOSS = 2
/** Birch and the other broadleaves: grass, ferns and last year's leaves. */
export const FLOOR_LEAF = 3
/** The floors a stand can have, in the order of `Forest.shares`. */
export const STAND_FLOORS = [FLOOR_HEATH, FLOOR_MOSS, FLOOR_LEAF] as const

/** Side of a cell of the forest's grid, metres: a stand is a few crowns across. */
export const FOREST_CELL = 8

/** Which stand (index into `STAND_FLOORS`) each archetype counts toward; a rock, a bush or a flag toward none. */
const STAND_OF: Record<number, number> = {
  [TREE_PINE]: 0,
  [TREE_SPRUCE]: 1,
  [TREE_BIRCH]: 2,
  [TREE_BROADLEAF]: 2,
  [TREE_ORNAMENTAL]: 2,
  [TREE_COLUMNAR]: 2,
  [TREE_LOWWIDE]: 2,
}

/** The stand (index into `STAND_FLOORS`) a tree of `kind` counts toward, or undefined for what is no tree. */
export const standOf = (kind: number): number | undefined => STAND_OF[kind]

/** Numbers a tree in `woodsOf`: x, z, crown radius (metres) and `TREE_*`. */
export const WOOD_STRIDE = 4

/**
 * A tile's trees as the forest's floor needs them, `WOOD_STRIDE` numbers a tree: small enough to send
 * to the tile worker, which has no other use for the trees. Rocks, bushes and flags are left out.
 */
export function woodsOf(trees: readonly Pick<Tree, 'x' | 'z' | 'crown' | 'kind'>[]): Float32Array {
  const kept = trees.filter((tree) => STAND_OF[tree.kind] !== undefined)
  const out = new Float32Array(kept.length * WOOD_STRIDE)
  kept.forEach((tree, i) => out.set([tree.x, tree.z, tree.crown, tree.kind], i * WOOD_STRIDE))
  return out
}

/** The stands of one tile, on a grid of `FOREST_CELL` cells from its `(x0, z0)` corner. */
export interface Forest {
  x0: number
  z0: number
  /** Cells a side. */
  n: number
  /**
   * For each cell, how much of the ground is each of `STAND_FLOORS`, 0 to 1: the stand's shares of the
   * crown cover, scaled down where the trees are few. What is left to 1 is `FLOOR_MIXED`.
   */
  shares: Float32Array
}

const forests = new WeakMap<Float32Array, Forest>()

/**
 * The stands of the tile at `(x0, z0)`, `size` metres a side, from its `woods` (`woodsOf`): each tree
 * counts by the area of its crown, in its own cell and the eight about it. Made in Rust (`forest_of`
 * in `crates/worldmesh/src/ground/forest.rs`) once a tile, and kept.
 */
export function forestOf(woods: Float32Array, x0: number, z0: number, size: number): Forest {
  const made = forests.get(woods)
  if (made) return made
  const forest = { x0, z0, n: Math.max(1, Math.ceil(size / FOREST_CELL)), shares: forestShares(woods, x0, z0, size) }
  forests.set(woods, forest)
  return forest
}
