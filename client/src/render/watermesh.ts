import type { Sphere } from '@ragnarok/engine'

/*
 * What a tile's water meshes are: made in Rust (`crates/worldmesh/src/water.rs`, through
 * `waterBuffers` in `groundmesh.ts`) in the tile worker, or without one on the main thread, and made
 * meshes with the water's material in `water.ts`. The numbers the shader shares with that code are here.
 */

/**
 * How high a stream's water stands over the middle of its bed, metres (`STREAM_FILL` in `water.rs`). The
 * importer cuts the bed half a metre under the banks (`STREAM_DEPTH` in `crates/osm-import/src/condition.rs`),
 * so the water lies a hand's breadth under them.
 */
export const STREAM_FILL = 0.35
/**
 * A lake's or river's current goes in `custom.zw` as `(x, z - FLOW_BIAS)` m/s, so its `w` is always well
 * under a stream's 1 and the shader tells the two apart (`FLOW_BIAS` in `water.rs`).
 */
export const FLOW_BIAS = 10
/** The step `TileData.stir` counts in, 1/s (`STIR_STEP` in `crates/shared`). */
export const STIR_STEP = 0.005
/** The most `TileData.stir` holds either way, 1/s: the vertex colour's 0 and 1 (`WaterBuffers.colors`). */
export const STIR_RANGE = 127 * STIR_STEP
/** The steps of `TileData.lane` to a streak (`LANE_STEPS` in `crates/shared`); it wraps round every 64 streaks. */
export const LANE_STEPS = 1024
/** The streaks `TileData.lane` wraps round after. */
export const LANE_WRAP = 65536 / LANE_STEPS
/**
 * A water mesh: positions, the shader's `custom` attribute (depth, then a stream's flow, or on a lake or
 * river the open water's reach in metres in y and its current in zw, `FLOW_BIAS` off in w), and indices.
 */
export interface WaterBuffers {
  /** Its vertices in the renderer's layout and its bounds too, once the tile worker has packed it (`packAlongside`). */
  packed?: ArrayBuffer
  bounds?: Sphere
  positions: Float32Array
  custom: Float32Array
  /**
   * On a lake or river with foam on it (`TileData.foam`), each vertex's uv: 0, then how much of the
   * surface is under foam there, 0 to 1. The shader reads uv's x as which mesh it is (`WaterRefine`'s is 1).
   */
  uvs?: Float32Array
  /**
   * On a lake or river, which way the still surface faces at each vertex: straight up on a lake, and on
   * a river leaning as the surface falls along it and stands in waves where it runs fast (`TileData.water`
   * is shaped by the current). The shader lights the surface by it; the mesh's own triangles are too
   * coarse to.
   */
  normals?: Float32Array
  /**
   * On a river (`TileData.stir`, `TileData.lane`), each vertex's colour: how the surface wells up or
   * gathers and how fast it spins, each as `0.5 + v / (2 STIR_RANGE)`, then where it is among the
   * streaks as a turn round a circle (one turn to `LANE_WRAP` streaks), its cosine and sine as
   * `0.5 + 0.5 c`. A turn blends between vertices where the count it was made from wraps round.
   */
  colors?: Float32Array
  indices: Uint32Array
  /** A lake's or river's surface rather than a stream's ribbon: the wave field moves it (`WaterRefine`). */
  surface?: boolean
}
