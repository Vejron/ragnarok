/**
 * The chains of the disc golf baskets near the player (GAME-MODES.md#disc-golf): which baskets' chains are
 * simulated this frame, what pushes them, and where every drawn basket's chains hang. The physics is
 * `ClientSim`'s (`crates/sim/src/chains.rs`): ropes of a soft body, for show only. Whether a disc is
 * caught is the server's, which says so with a shot event (`kick`).
 */

import { chainLayout, chainPointsEach, chainRopes } from './wasm/sim'
import { DISC_RADIUS, BASKET_CHAINS_TOP, BASKET_TRAY } from './consts'
import type { SimMotor, Vec3 } from './motor'
import { TREE_BASKET, type TileData, type TileRef } from '@/world'

/** Baskets whose chains are simulated at once: those nearest the player. */
export const LIVE_BASKETS = 4
/** How near the player (metres) a basket's chains are simulated, and how near they are drawn at all. */
export const LIVE_REACH = 30
export const DRAW_REACH = 60
/** The most baskets whose chains are drawn. */
export const DRAWN_BASKETS = 10
/** A disc this near a basket's pole (metres) is among its chains, or about to be. */
const STRIKE_REACH = 1.2
/** A kick lands on the basket this near where it was struck, metres. */
const KICK_REACH = 1.5

export type ChainPhysics = Pick<SimMotor, 'spawnChains' | 'removeChains' | 'strikeChains' | 'kickChains' | 'stepChains' | 'chainPoints'>

/** A basket whose chains can be drawn. */
export interface Basket {
  key: number
  foot: Vec3
  /** Where the points of its chains are, as last simulated, or at rest. */
  points: Float32Array
  live: boolean
}

type Point = { readonly x: number; readonly y: number; readonly z: number }

export class BasketChains {
  /** How a basket's chains are laid out: so many chains of so many points. */
  readonly ropes: number
  readonly each: number
  private readonly baskets = new Map<number, Basket>()
  private readonly byTile = new Map<string, number[]>()
  private nextKey = 1
  /** The baskets drawn this frame, nearest first, and whether any of their chains moved (or the set changed) since the last. */
  drawn: Basket[] = []
  changed = true

  constructor(private readonly physics: ChainPhysics, private readonly layout: (x: number, y: number, z: number) => Float32Array = chainLayout, ropes = chainRopes(), each = chainPointsEach()) {
    this.ropes = ropes
    this.each = each
  }

  /** The baskets of a streamed-in tile. */
  addTile(ref: Pick<TileRef, 'col' | 'row'>, tile: Pick<TileData, 'trees'>) {
    this.removeTile(ref)
    const keys: number[] = []
    for (const tree of tile.trees) {
      if (tree.kind !== TREE_BASKET) continue
      const key = this.nextKey++
      this.baskets.set(key, { key, foot: [tree.x, tree.base, tree.z], points: this.layout(tree.x, tree.base, tree.z), live: false })
      keys.push(key)
    }
    if (keys.length) this.byTile.set(`${ref.col}:${ref.row}`, keys)
  }

  removeTile(ref: Pick<TileRef, 'col' | 'row'>) {
    const at = `${ref.col}:${ref.row}`
    for (const key of this.byTile.get(at) ?? []) {
      if (this.baskets.get(key)?.live) this.physics.removeChains(key)
      this.baskets.delete(key)
    }
    if (this.byTile.delete(at)) this.changed = true
  }

  /**
   * A frame: the chains of the baskets nearest `eye` are simulated, a disc of `discs` moving among them
   * pushes them aside, and `drawn` is brought up to date.
   */
  update(eye: Point, discs: Iterable<[number, Point]>, dt: number) {
    const near = [...this.baskets.values()]
      .map((basket) => ({ basket, distance: Math.hypot(basket.foot[0] - eye.x, basket.foot[2] - eye.z) }))
      .filter(({ distance }) => distance < DRAW_REACH)
      .sort((a, b) => a.distance - b.distance)
      .slice(0, DRAWN_BASKETS)
    const live = new Set(near.filter(({ distance }) => distance < LIVE_REACH).slice(0, LIVE_BASKETS).map(({ basket }) => basket))
    for (const basket of this.baskets.values()) {
      if (basket.live === live.has(basket)) continue
      basket.live = live.has(basket)
      if (basket.live) this.physics.spawnChains(basket.key, basket.foot)
      else {
        this.physics.removeChains(basket.key)
        basket.points = this.layout(...basket.foot)
      }
      this.changed = true
    }
    // The disc among the chains: the one nearest a live basket's pole, at their height.
    let striker: Vec3 | null = null
    let best = STRIKE_REACH
    for (const [, at] of discs) {
      for (const basket of live) {
        const height = at.y - basket.foot[1]
        if (height < BASKET_TRAY - DISC_RADIUS || height > BASKET_CHAINS_TOP + STRIKE_REACH) continue
        const distance = Math.hypot(at.x - basket.foot[0], at.z - basket.foot[2])
        if (distance < best) [striker, best] = [[at.x, at.y, at.z], distance]
      }
    }
    this.physics.strikeChains(striker)
    if (live.size > 0 && this.physics.stepChains(dt)) {
      for (const basket of live) if (this.physics.chainPoints(basket.key, basket.points)) this.changed = true
    }
    const drawn = near.map(({ basket }) => basket)
    if (drawn.length !== this.drawn.length || drawn.some((basket, i) => basket !== this.drawn[i])) this.changed = true
    this.drawn = drawn
  }

  /** A disc flying at `velocity` (m/s) met the chains of the basket at `at`: they swing, if they are simulated. */
  kick(at: Point, velocity: Vec3) {
    let nearest: Basket | null = null
    let best = KICK_REACH
    for (const basket of this.baskets.values()) {
      const distance = Math.hypot(at.x - basket.foot[0], at.z - basket.foot[2])
      if (basket.live && distance < best) [nearest, best] = [basket, distance]
    }
    if (nearest) this.physics.kickChains(nearest.key, [at.x, at.y, at.z], velocity)
  }
}
