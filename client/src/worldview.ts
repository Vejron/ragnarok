import { CRATER_FADE, Group, type Mesh, type Scene, type Vector3 } from '@ragnarok/engine'
import { OBJ_GRAVE, OBJ_LINE, OBJ_TREE, type Built, type CarvedBuilding, type GateState, type CraterEntry, type DamagedBuilding, type DestroyedObject, type DugTile, type HealedTile, type RegrownObject } from './net/codec'
import type { Effects } from './render/effects'
import { FallingTrees, type TreeFx, type TreeNoise } from './render/falling'
import { BuildingDamage } from './render/damage'
import { ConstructView } from './render/construct'
import { disposeTile, finestOf, rebuildLines, relevelBuildings, remeshTerrain, replaceRibbons, restitchTerrain, shadeTerrain, showBuildings, tileGroup } from './render/world'
import { ribbonsOf, ribbonStep } from './render/groundmesh'
import { TileWorker } from './render/tileworker'
import { prepareTile, tileParts, type PreparedTile, type TileInput } from './render/tileprep'
import { finestLevel, reliefPixels, terrainBuffers, terrainLevel, TERRAIN_LOD_ERRORS, type Pixels } from './render/terrainmesh'
import { winter } from './render/season'
import { buildWater, disposeWater } from './render/water'
import { Glazing } from './render/glazing'
import { GateView } from './render/gates'
import { layGrave } from './render/graves'
import { DeckTracks } from './render/decktrack'
import { Debris } from './render/debris'
import { shellOf } from './sim/carve'
import { CHUNK, Construct, cellAt, chunkKey, chunkOf, cubeCentre, posKey, type Cube, type Pos } from './sim/construct'
import { CELL } from './sim/carve'
import type { SimMotor } from './sim/motor'
import type { Surfaces } from './sim/surface'
import type { Waters } from './sim/waters'
import { CRATER_MAX_DEPTH, GROWN_CLEARED, GROWN_LOG, GROWN_SAPLING, GROWN_WHOLE, GROWN_YOUNG, TREE_SAPLING_SCALE, TREE_YOUNG_SCALE } from './sim/consts.generated'
import { removeTreeInstance, showTreeInstance } from './render/trees'
import { digCrater, groundOf, type Terrain, type TileGround } from './sim/terrain'
import type { Grass } from './render/grass'
import type { CropLid } from './render/croplid'
import type { ForestFloor } from './render/forestfloor'
import type { Gardens } from './render/gardens'
import type { Stones } from './render/stones'
import { Smoulders } from './render/smoulder'
import { clock, lap, span } from './spans'
import type { BasketChains } from './sim/chains'
import { graveKindDef, lineKindDef, TREE_BASKET, TREE_BUSH, TREE_FLAG, type Point2, type TileData, type TileRef, type WorldData } from './world'

/** Tiles are keyed by `row * 65536 + col`, as the server names the objects in them. */
export const tileKey = (col: number, row: number) => row * 65536 + col

/** Keeps a tile's building colours stable between reloads and varied across tiles. */
const tileSalt = (ref: TileRef) => ref.col * 31 + ref.row * 17

/** The eight tiles around one. */
const AROUND = [[-1, -1], [0, -1], [1, -1], [-1, 0], [1, 0], [-1, 1], [0, 1], [1, 1]] as const

/** The array `centimetres` fills, kept from one call to the next, since the physics copies it in at once. */
let inCentimetres = new Int32Array(0)

/**
 * A tile's heights in whole centimetres, as the physics takes them, in an array the next call
 * writes over. A plain loop: `Int32Array.from(heights, map)` took eight times as long, 2.4 ms a tile.
 */
function centimetres(heights: Float32Array): Int32Array {
  if (inCentimetres.length !== heights.length) inCentimetres = new Int32Array(heights.length)
  for (let i = 0; i < heights.length; i++) inCentimetres[i] = Math.round(heights[i]! * 100)
  return inCentimetres
}


/** How far under what the file has a crater can take the ground, whole centimetres. */
const CRATER_CAP = Math.round(CRATER_MAX_DEPTH * 100)

/** Digs `crater` into `ground`, whose tile file has `pristine`: the server's `Ground::dig`. Whether anything moved. */
function digInto(ground: TileGround, pristine: Float32Array, crater: CraterEntry): boolean {
  return digCrater(ground, crater.x, crater.z, crater.radius, crater.depth, pristine, CRATER_CAP)
}

/**
 * Lays a `Dug` tile's `runs` on `ground`, whose tile file has `pristine`: each changed sample is the
 * file's height and the difference the server sent, whole centimetres.
 */
function layDug(ground: TileGround, pristine: Float32Array, runs: ArrayLike<number>) {
  let at = 0
  for (let k = 0; k + 1 < runs.length; ) {
    at += runs[k++]!
    const count = runs[k++]!
    for (let n = 0; n < count && at < ground.heights.length; n++, at++) ground.heights[at] = (Math.round(pristine[at]! * 100) + runs[k++]!) / 100
  }
}

/**
 * The rounds of ground `crater` keeps bare of what grows, metres: its bowl, or for a Titan's footprint
 * two under its toes and one under its heel, so the grass stands on either side of the foot.
 */
function bared(crater: CraterEntry): { x: number; z: number; radius: number }[] {
  const [x, z, radius] = [crater.x / 100, crater.z / 100, crater.radius / 100]
  if (!crater.print) return [{ x, z, radius }]
  return PRINT_ROUNDS.map(([ahead, share]) => ({ x: x - Math.sin(crater.yaw) * ahead * radius, z: z - Math.cos(crater.yaw) * ahead * radius, radius: share * radius }))
}

/** Each round a footprint keeps bare: how far ahead of its middle, and its size, in radii of the print. */
const PRINT_ROUNDS = [[0.62, 0.5], [0.2, 0.6], [-0.7, 0.44]] as const

/** Whether `crater` reaches `ground`'s tile (its edge samples included). */
function reaches(ground: TileGround, crater: CraterEntry): boolean {
  const size = ground.cell * (ground.side - 1) * 100
  const [x0, z0] = [Math.round(ground.x0 * 100), Math.round(ground.z0 * 100)]
  return crater.x + crater.radius > x0 && crater.x - crater.radius < x0 + size && crater.z + crater.radius > z0 && crater.z - crater.radius < z0 + size
}

/** The `(col, row)` of tile `key`. */
const tileOf = (key: number) => ({ col: key % 65536, row: Math.floor(key / 65536) })

/**
 * What the player's world looks like and what is solid in it: the streamed tiles, drawn and made
 * solid in both predicted simulations, and the buildings and trees the server has brought down.
 * The simulations and the terrain arrive after the world loads, so `Game` assigns them.
 */
/** How far under the lowest ground loaded the grass plane under the world sits, metres. */
const BACKDROP_GAP = 0.05
/**
 * How near the viewer a cut building has to be, metres from its footprint, for the prediction's
 * physics to be given its new shape at once; one further off is given it when the viewer comes this near.
 */
const RESHAPE_NEAR = 60
/**
 * Streamed buildings within this many metres of the viewer are made solid in the prediction's physics
 * at once; further ones as `BUILD_BUDGET_MS` a frame allows, nearest first (`SimMotor.buildBuildings`).
 */
const BUILD_NEAR = 80
const BUILD_BUDGET_MS = 2

/** Each building's footprint's box, `[x0, z0, x1, z1]` metres, worked out once: every round that lands looks at a tile's every building. */
const footprintBoxes = new WeakMap<object, [number, number, number, number]>()

/** `building`'s footprint's box, `[x0, z0, x1, z1]`, metres. */
function footprintBox(building: { footprint: readonly Point2[] }): [number, number, number, number] {
  let box = footprintBoxes.get(building)
  if (!box) {
    box = [Infinity, Infinity, -Infinity, -Infinity]
    for (const [x, z] of building.footprint) box = [Math.min(box[0], x), Math.min(box[1], z), Math.max(box[2], x), Math.max(box[3], z)]
    footprintBoxes.set(building, box)
  }
  return box
}

export class WorldView {
  world: WorldData | null = null
  terrain: Terrain | null = null
  /**
   * The grass plane under the whole world (`buildGround`), which shows where a tile is late. It is kept
   * under the lowest ground of any tile that has come in: a sea bed is cut below the lowest dry land, and
   * a plane over it would cover the bed in grass.
   */
  backdrop: Mesh | null = null
  surfaces: Surfaces | null = null
  grass: Grass | null = null
  /** The fields' wheat, a `Grass` of its own, and the lid that stands for it far off. */
  crops: Grass | null = null
  cropLid: CropLid | null = null
  stones: Stones | null = null
  /** What stands on the forests' floors. It reads the grass's mask, so it is told of a tile after the grass is. */
  forestFloor: ForestFloor | null = null
  /** The disc golf baskets whose chains hang near the player (`sim/chains.ts`), once the world's physics is up. */
  baskets: BasketChains | null = null
  /** What grows round the houses, where the tile's `gardenPlan` put it. */
  gardens: Gardens | null = null
  waters: Waters | null = null
  /** What is solid to the local soldier and the vehicle it drives: the server's physics. */
  motor: SimMotor | null = null
  /** Fresh craters smoke (the player's `scorch` look); their marks are hidden with the scene's craters. */
  scorch = true
  readonly smoulders = new Smoulders()

  readonly damage = new BuildingDamage()
  /** The cubes players placed with bricks, as the server has told of them, and their drawing. */
  readonly construct = new Construct()
  readonly cubes = new ConstructView()
  /** Water of every tile, drawn after everything solid. */
  readonly waterRoot = new Group()

  private readonly groups = new Map<number, Group>()
  /** The tiles drawn now, with the salt their colours were picked with. */
  private readonly loaded = new Map<number, { tile: TileData; salt: number }>()
  /**
   * Trees that fell, by tile then index, with the way they fell and how far they have grown back since
   * (`GROWN_*`, DESTRUCTION.md#regrowth): replayed onto tiles that stream in later.
   */
  private readonly fellTrees = new Map<number, Map<number, { yaw: number; stage: number }>>()
  /** The pieces of fences and walls that are broken (`linePieceIndex`), by tile. Kept like `fellTrees`. */
  private readonly brokenLines = new Map<number, Set<number>>()
  /** The tombstones that are broken and the way each was struck, by tile. Kept like `fellTrees`. */
  private readonly brokenGraves = new Map<number, Map<number, number>>()
  private readonly fallingTrees = new FallingTrees()
  /**
   * The cells drawn as gone because the driven vehicle was predicted to break them (`rammed`) that
   * the server has not yet said are gone, by tile and building.
   */
  private readonly unconfirmed = new Map<number, Map<number, Set<number>>>()
  /** Carved buildings, by tile, whose colliders are to be reshaped at the next `update`: a barrage does it once a frame, not once a hit. */
  private readonly reshape = new Map<number, Set<number>>()
  /** Chunks of cubes that changed since the last `update`, to redraw and to give to the physics. */
  private readonly rebuilt = new Set<string>()
  /** Chunks of cubes the physics has not been given yet: all of them until the simulation exists. */
  private readonly unsolid = new Set<string>()
  /** Prepares tiles off the main thread; null where there are no workers, undefined until the world is known. */
  private builder: TileWorker | null | undefined = undefined
  /** Tiles the worker has prepared that are not attached yet, by tile. */
  private readonly prepared = new Map<number, PreparedTile>()
  /** The level of detail each attached tile's terrain is drawn at, for tiles the worker prepared. */
  private readonly levels = new Map<number, number>()
  /** Tiles whose terrain the worker is meshing at another level now. */
  private readonly remeshing = new Set<number>()
  /** Tiles whose buildings the worker is making again, at other levels of detail, now. */
  private readonly relevelling = new Set<number>()
  /** The ground of the tiles dug before this player joined, as the server sent it (`Dug`), by tile: laid on tiles as they stream in. */
  private readonly dugTiles = new Map<number, Int32Array>()
  /** The craters dug since this player joined, in order: replayed onto tiles that stream in later, after their `Dug`. */
  private readonly craters: CraterEntry[] = []
  /**
   * The tiles whose ground has healed (DESTRUCTION.md#craters, "Healing"), with how many of `craters` had been dug
   * when it did: only the ones after are dug into the tile again when it streams in.
   */
  private readonly healedAt = new Map<number, number>()
  /** Every crater told of, the joiner's still marked ones too: the grass is cleared from their bowls on tiles that stream in later. */
  private readonly marked: CraterEntry[] = []
  /** Bumped by every change to the ground (a crater, a `Dug` tile). */
  private groundEdits = 0
  /** What `groundEdits` was when the worker prepared each tile's ground. */
  private readonly preparedWith = new Map<number, number>()
  /** Tiles whose dented ground the worker is meshing now, and those dented again meanwhile. */
  private readonly regrounding = new Set<number>()
  private readonly regroundAgain = new Set<number>()
  /** Where the viewer is, `(x, z)`: what picks the tiles' levels of detail. */
  private eye: [number, number] | null = null
  /** Where the levels were last checked from. */
  private detailAt: [number, number] | null = null

  /** Which window panes are broken, and the breaking of them. */
  readonly glazing: Glazing
  /** The track on the railway bridges, which goes where their decks are blown out. */
  private readonly deckTracks = new DeckTracks()
  /** The gates of barns, halls and garages: which stand open, and their leaves. */
  readonly gateView = new GateView()

  /** `debris` is where broken glass flies; without one (tests) it is thrown into a pile of its own that is never drawn. */
  constructor(private readonly scene: Scene, debris: Debris = new Debris()) {
    this.glazing = new Glazing(debris)
    // A building hit whole is drawn whole by its tile until its first look is back from the worker.
    this.damage.onShown = (key) => this.showStanding(key)
  }

  /** Told when a felled tree cracks and lands, to be heard. */
  set onTreeNoise(listener: ((noise: TreeNoise) => void) | null) {
    this.fallingTrees.onNoise = listener
  }

  /** Advances the falling trees, collapsing buildings and shards. */
  update(dt: number, effects: Effects, camera: Vector3, fx: TreeFx) {
    this.fallingTrees.update(dt, fx)
    this.damage.update(dt, effects, camera, fx.smoke)
    this.gateView.update(dt)
    this.buildNear(camera)
    this.reshapeNear(camera)
    this.updateCubes(dt, effects)
    // Marks that have faded out are dropped from the ground's shader.
    this.scene.craters.expire(performance.now() / 1000 - CRATER_FADE)
    if (this.scorch) this.smoulders.update(performance.now() / 1000, fx.smoke)
    else this.smoulders.clear()
    this.focus(camera.x, camera.z)
  }

  /**
   * Makes solid in the prediction's physics the streamed buildings near `camera` (all of them within
   * `BUILD_NEAR`), and a few further off; with `all`, every one waiting, for a world being loaded.
   * A tile's buildings wait for this rather than being made with the tile: a town's took tens of
   * milliseconds, all in the frame the tile arrived.
   */
  buildNear(camera: { x: number; z: number }, all = false) {
    span('buildBuildings', () => this.motor?.buildBuildings(camera.x, camera.z, all ? Infinity : BUILD_NEAR, BUILD_BUDGET_MS))
  }

  /**
   * Gives the prediction's physics the new shapes of the buildings cut since the last frame that are
   * within `RESHAPE_NEAR` of `camera`. One further off waits until the viewer comes near: it costs
   * milliseconds a time to remake, and nothing here touches it until then. `update` does it each
   * frame; the game does it first when it is about to replay a driven vehicle's inputs, so that the
   * replay does not run into a wall the server has already cut.
   */
  reshapeNear(camera: Vector3) {
    for (const [key, indices] of this.reshape) {
      const loaded = this.loaded.get(key)
      if (!loaded) {
        // Its tile went: when it comes back it is given every building's shape (`attach`).
        this.reshape.delete(key)
        continue
      }
      const now = new Set<number>()
      for (const index of indices) {
        const building = loaded.tile.buildings[index]
        if (!building || building.footprint.length === 0) {
          now.add(index)
          continue
        }
        const [x0, z0, x1, z1] = footprintBox(building)
        const dx = Math.max(x0 - camera.x, 0, camera.x - x1)
        const dz = Math.max(z0 - camera.z, 0, camera.z - z1)
        if (dx * dx + dz * dz <= RESHAPE_NEAR * RESHAPE_NEAR) now.add(index)
      }
      if (now.size === 0) continue
      span('reshape', () => this.reshapeBuildings(key, now))
      for (const index of now) indices.delete(index)
      if (indices.size === 0) this.reshape.delete(key)
    }
  }

  /** The viewer is at `(x, z)`: tiles that came nearer or went further are meshed at their new level of detail. */
  focus(x: number, z: number) {
    this.eye = [x, z]
    const builder = this.builder
    if (!builder || (this.detailAt && Math.hypot(x - this.detailAt[0], z - this.detailAt[1]) < 8)) return
    this.detailAt = [x, z]
    for (const [key, group] of this.groups) {
      this.relevel(key, group, builder)
      const current = this.levels.get(key)
      if (current === undefined || this.remeshing.has(key)) continue
      const level = terrainLevel(this.tileDistance(key), current)
      if (level === current) continue
      this.remeshing.add(key)
      const { col, row } = tileOf(key)
      builder
        .remesh(col, row, level, ribbonStep(level) !== ribbonStep(current))
        .then(
          (meshed) => {
            if (this.groups.get(key) !== group) return
            remeshTerrain(group, meshed.buffers)
            if (meshed.ribbons) replaceRibbons(group, meshed.ribbons)
            this.levels.set(key, level)
          },
          () => {},
        )
        .finally(() => {
          this.remeshing.delete(key)
          // The viewer may have moved on meanwhile: look again.
          this.detailAt = null
        })
    }
  }

  /** Makes tile `key`'s buildings again when it has come near enough to need them finer (`finestLevel`), or gone far enough not to. */
  private relevel(key: number, group: Group, builder: TileWorker) {
    const loaded = this.loaded.get(key)
    if (!loaded || this.relevelling.has(key)) return
    const now = finestOf(group)
    const finest = finestLevel(this.tileDistance(key), now)
    if (finest === now) return
    this.relevelling.add(key)
    const { tile, salt } = loaded
    // Only what the buildings are drawn from: the tile's cells and the rest stay here.
    const buildings = tile.buildings.map(({ first, walls, roof, roofKind, kind, footprint, paint, clad, look }) => ({ first, walls, roof, roofKind, kind, footprint, paint, clad, look, cells: null }))
    builder
      .buildings({ buildings, bridges: tile.bridges, collision: tile.collision, ...(tile.look ? { look: tile.look } : {}) }, salt, finest)
      .then(
        (buffers) => {
          if (this.groups.get(key) !== group) return
          relevelBuildings(group, buffers, finest)
          this.showStanding(key)
        },
        () => {},
      )
      .finally(() => {
        this.relevelling.delete(key)
        this.detailAt = null
      })
  }

  /** Has tile `key` draw its buildings that stand whole, and no others. */
  private showStanding(key: number) {
    const group = this.groups.get(key)
    if (group) showBuildings(group, this.undrawnBuildings(key))
  }

  /** Horizontal distance from the viewer to tile `key`'s nearest edge, metres. */
  private tileDistance(key: number) {
    if (!this.world || !this.eye) return 0
    const { col, row } = tileOf(key)
    const size = this.world.tileSize
    const x0 = -this.world.halfExtent + col * size
    const z0 = -this.world.halfExtent + row * size
    const [x, z] = this.eye
    return Math.hypot(Math.max(x0 - x, 0, x - (x0 + size)), Math.max(z0 - z, 0, z - (z0 + size)))
  }

  /**
   * The server says cubes were placed, dug out or blasted, and fell. `live` is false for the catch-up on
   * joining, which only places. What changed is redrawn and made solid at the next `update`, once a
   * frame however many messages came.
   */
  built(message: Pick<Built, 'live' | 'placed' | 'removed' | 'fell'>) {
    for (const { x, y, z, color, material } of message.placed) {
      const pos: Pos = [x, y, z]
      const cube = { colour: color, material }
      const predicted = this.predicted.get(posKey(pos))
      this.predicted.delete(posKey(pos))
      // A cube predicted there is now the server's; one of another colour (someone else's) takes its place.
      const there = this.construct.get(pos)
      if (there && predicted?.cube && there.colour === cube.colour && there.material === cube.material) continue
      if (there) this.construct.remove(pos)
      this.construct.place(pos, cube)
      this.touch(pos)
    }
    for (const { x, y, z } of message.removed) {
      const pos: Pos = [x, y, z]
      // A dig predicted there is now the server's: the cube is already gone.
      this.predicted.delete(posKey(pos))
      if (message.live && this.construct.has(pos)) this.dusted.push(cubeCentre(pos))
      if (this.construct.remove(pos) !== null) this.touch(pos)
    }
    const fell: { pos: Pos; cube: Cube }[] = []
    for (const { x, y, z } of message.fell) {
      const pos: Pos = [x, y, z]
      this.predicted.delete(posKey(pos))
      const cube = this.construct.get(pos)
      if (cube === undefined) continue
      fell.push({ pos, cube })
      this.construct.remove(pos)
      this.touch(pos)
    }
    if (message.live) this.cubes.drop(fell, (x, z) => this.terrain?.heightAt(x, z) ?? 0)
  }

  /**
   * What the local player's bricks did on screen before the server said so (`predict`), by `posKey`:
   * a cube put there (`cube`), or the cube dug out of there (`dug`), and when to give up waiting.
   */
  private readonly predicted = new Map<string, { pos: Pos; cube: Cube | null; dug: Cube | null; until: number }>()

  /**
   * The local player's bricks put `cube` at `pos` (or with `cube` null dug the cube there out) on this
   * input tick. It is drawn and solid at once. If the server's `built` has not said the same by `until`
   * (a `performance.now()` time), it is taken back.
   */
  predict(pos: Pos, cube: Cube | null, until: number) {
    const key = posKey(pos)
    if (cube) {
      if (this.construct.place(pos, cube) === null) return
      this.predicted.set(key, { pos, cube, dug: null, until })
    } else {
      const dug = this.construct.get(pos)
      if (!dug) return
      this.construct.remove(pos)
      this.dusted.push(cubeCentre(pos))
      this.predicted.set(key, { pos, cube: null, dug, until })
    }
    this.touch(pos)
  }

  /** Takes back what was predicted and never confirmed by `now`. */
  private expire(now: number) {
    for (const [key, guess] of this.predicted) {
      if (guess.until > now) continue
      this.predicted.delete(key)
      if (guess.cube && this.construct.remove(guess.pos) !== null) this.touch(guess.pos)
      if (guess.dug && this.construct.place(guess.pos, guess.dug) !== null) this.touch(guess.pos)
    }
  }

  /** Cubes dug out or blasted since the last `update`, to be seen going in a little dust. */
  private readonly dusted: [number, number, number][] = []

  /**
   * Notes the chunk of the cube at `pos` as changed: to redraw and to make solid anew. A cube on the
   * chunk's edge changes what its neighbour draws too, so that neighbour is redrawn as well.
   */
  private touch(pos: Pos) {
    const chunk = chunkOf(pos)
    const key = chunkKey(chunk)
    this.rebuilt.add(key)
    this.unsolid.add(key)
    for (let a = 0; a < 3; a++) {
      const local = pos[a]! - chunk[a]! * CHUNK
      const side = local === 0 ? -1 : local === CHUNK - 1 ? 1 : 0
      if (side === 0) continue
      const next = [...chunk] as [number, number, number]
      next[a]! += side
      this.rebuilt.add(chunkKey(next))
    }
  }

  /**
   * A round of this player's of `damage` ended at `(x, y, z)`. If it struck a placed cube, the cube is
   * drawn darker by what it has taken, as a building's wall is, until the server breaks it out.
   */
  private chippedCube(x: number, y: number, z: number, damage: number): boolean {
    // The round stops on the cube's face: its middle is under half a cube further on, the nearest cube round the point.
    let best: Pos | null = null
    let distance = Infinity
    const at = cellAt(x, y, z)
    for (let dy = -1; dy <= 1; dy++) {
      for (let dz = -1; dz <= 1; dz++) {
        for (let dx = -1; dx <= 1; dx++) {
          const pos: Pos = [at[0] + dx, at[1] + dy, at[2] + dz]
          if (!this.construct.has(pos)) continue
          const c = cubeCentre(pos)
          const d = (c[0] - x) ** 2 + (c[1] - y) ** 2 + (c[2] - z) ** 2
          if (d < distance) [best, distance] = [pos, d]
        }
      }
    }
    if (!best || distance > (CELL / 100) ** 2 || !this.construct.dent(best, damage)) return false
    this.rebuilt.add(chunkKey(chunkOf(best)))
    return true
  }

  /** Redraws the chunks of cubes that changed, gives them to the physics once it exists, and moves what is falling. */
  private updateCubes(dt: number, effects: Effects) {
    if (this.predicted.size > 0) this.expire(performance.now())
    for (const key of this.rebuilt) this.cubes.redraw(this.construct, key)
    this.rebuilt.clear()
    if (this.motor && this.unsolid.size > 0) {
      const chunks = [...this.unsolid].flatMap((key) => {
        const data = this.construct.chunk(key)
        return data ? [data] : []
      })
      this.motor.setConstruct(chunks)
      for (const key of this.unsolid) this.construct.forget(key)
      this.unsolid.clear()
    }
    for (const [x, y, z] of this.dusted.splice(0)) effects.dust({ x, y, z }, 1)
    this.cubes.update(dt, effects)
  }

  /**
   * Prepares a streamed-in tile in the worker (`prepareTile`), before `attachTile`, so the frame
   * that attaches it only wraps its arrays in meshes and uploads them.
   */
  async prepareTile(ref: TileRef, tile: TileData) {
    const builder = this.tileWorker()
    if (!builder) return
    const key = tileKey(ref.col, ref.row)
    try {
      this.preparedWith.set(key, this.groundEdits)
      const asked = span('prepare.post', () => builder.prepare(ref.col, ref.row, this.tileInput(ref, tile, tileParts(tile), terrainLevel(this.tileDistance(key)))))
      this.prepared.set(key, await asked)
    } catch (error) {
      // `attachTile` prepares it on the main thread instead.
      console.warn('tile worker failed', ref, error)
    }
  }

  /**
   * What `prepareTile` makes tile `ref` from: `parts` of `tile` (all of it on the main thread, so its
   * buildings' cells are the ones the client keeps), and its terrain at level `level`.
   */
  private tileInput(ref: TileRef, tile: TileData, parts: TileInput['tile'], level: number): TileInput {
    const world = this.world
    const ground = this.groundFor(ref, tile)
    const place = world ? { x0: -world.halfExtent + ref.col * world.tileSize, z0: -world.halfExtent + ref.row * world.tileSize, size: world.tileSize } : undefined
    const key = tileKey(ref.col, ref.row)
    return { tile: parts, ground, salt: tileSalt(ref), level, finest: finestLevel(this.tileDistance(key)), ...(place ? { place } : {}) }
  }

  /**
   * The ground of `tile` as it is now: its file's heights, in a copy of their own (the file's stay as
   * they are, which craters are measured from), with the server's `Dug` ground laid on them and every
   * crater since dug into it.
   */
  private groundFor(ref: TileRef, tile: TileData): TileGround | null {
    const ground = this.world ? groundOf(this.world, ref, tile) : null
    if (!ground) return null
    const own = { ...ground, heights: ground.heights.slice() }
    const runs = this.dugTiles.get(tileKey(ref.col, ref.row))
    if (runs) layDug(own, tile.ground, runs)
    this.digSince(own, tile.ground, tileKey(ref.col, ref.row))
    return own
  }

  /**
   * The ground of these tiles as craters left it before this player joined (DESTRUCTION.md#craters, "Lasting
   * ground"). Laid on the tiles here now, which are given to the physics and drawn again, and on those
   * that stream in later.
   */
  dug(tiles: readonly DugTile[]) {
    for (const { col, row, runs } of tiles) {
      const key = tileKey(col, row)
      this.dugTiles.set(key, Int32Array.from(runs))
      this.groundEdits++
      const loaded = this.loaded.get(key)
      const ground = this.terrain?.get(col, row)
      if (!loaded || !ground) continue
      // From the file again, so the craters since joining are dug on top of it, as on a tile streaming in.
      ground.heights.set(loaded.tile.ground)
      layDug(ground, loaded.tile.ground, runs)
      this.digSince(ground, loaded.tile.ground, key)
      this.groundMoved(key)
    }
  }

  /** Digs into `ground` (tile `key`, whose file has `pristine`) the craters since joining that it has not healed from. */
  private digSince(ground: TileGround, pristine: Float32Array, key: number) {
    for (let i = this.healedAt.get(key) ?? 0; i < this.craters.length; i++) {
      const crater = this.craters[i]!
      if (reaches(ground, crater)) digInto(ground, pristine, crater)
    }
  }

  /** Tile `key`'s ground changed in place: the physics is given it, and what grows on it and its drawing are made again. */
  private groundMoved(key: number) {
    const { col, row } = tileOf(key)
    const ground = this.terrain?.get(col, row)
    if (ground) this.motor?.setTileGround({ col, row }, centimetres(ground.heights))
    this.grass?.regrowTile({ col, row })
    this.crops?.regrowTile({ col, row })
    this.cropLid?.regrowTile({ col, row })
    this.stones?.regrowTile({ col, row })
    this.forestFloor?.regrowTile({ col, row })
    this.gardens?.regrowTile({ col, row })
    this.reground(key)
  }

  /**
   * The ground of these tiles has healed back to their files' heights (DESTRUCTION.md#craters, "Healing"): nobody
   * was near enough to see it. The craters centred on them are forgotten, with their marks, and the
   * grass and the rest grow in them again; a crater dug later digs them anew.
   */
  healed(tiles: readonly HealedTile[]) {
    const keys = new Set(tiles.map(({ col, row }) => tileKey(col, row)))
    for (const key of keys) {
      this.dugTiles.delete(key)
      this.healedAt.set(key, this.craters.length)
      this.groundEdits++
      const loaded = this.loaded.get(key)
      const { col, row } = tileOf(key)
      const ground = this.terrain?.get(col, row)
      if (!loaded || !ground) continue
      ground.heights.set(loaded.tile.ground)
      this.groundMoved(key)
    }
    const world = this.world
    if (!world) return
    const tileAt = (v: number) => Math.floor((v + world.halfExtent) / world.tileSize)
    const gone = (x: number, z: number) => keys.has(tileKey(tileAt(x), tileAt(z)))
    for (let i = this.marked.length - 1; i >= 0; i--) {
      const crater = this.marked[i]!
      if (!gone(crater.x / 100, crater.z / 100)) continue
      this.marked.splice(i, 1)
      for (const { x, z, radius } of bared(crater)) {
        this.grass?.heal(x, z, radius)
        this.crops?.heal(x, z, radius)
        this.cropLid?.heal(x, z, radius)
        this.stones?.heal(x, z, radius)
        this.forestFloor?.heal(x, z, radius)
        this.gardens?.heal(x, z, radius)
      }
    }
    this.scene.craters.forget(gone)
  }

  /**
   * The server says blasts dug these craters, in this order (`live`), or that these are still marked
   * from before this player joined (not `live`, each `age` seconds old). Live ones dent every tile they
   * reach in place (the arrays the terrain, the surfaces and the camera read), which is given to the
   * physics and drawn again; tiles that are not here yet are dented when they arrive. The catch-up's
   * heights came in `dug`, so those are only marked.
   */
  cratered(craters: readonly CraterEntry[], live: boolean) {
    const dented = new Set<number>()
    const now = performance.now() / 1000
    for (const crater of craters) {
      this.marked.push(crater)
      for (const { x, z, radius } of bared(crater)) {
        this.grass?.dent(x, z, radius)
        this.crops?.dent(x, z, radius)
        this.cropLid?.dent(x, z, radius)
        this.stones?.dent(x, z, radius)
        this.forestFloor?.dent(x, z, radius)
        this.gardens?.dent(x, z, radius)
      }
      // Marked on the ground by its shader (DESTRUCTION.md#scorch), fading with its age.
      this.scene.craters.add(crater.x / 100, crater.z / 100, crater.radius / 100, crater.depth / 100, now - crater.age, crater)
      if (live) {
        this.craters.push(crater)
        this.groundEdits++
        for (const [key, loaded] of this.loaded) {
          const { col, row } = tileOf(key)
          const ground = this.terrain?.get(col, row)
          if (ground && reaches(ground, crater) && digInto(ground, loaded.tile.ground, crater)) dented.add(key)
        }
        // A foot's dust is made as it comes down (`stepDust`), and it leaves nothing smoking.
        if (crater.print) continue
        const [x, z] = [crater.x / 100, crater.z / 100]
        const y = this.terrain?.heightAt(x, z) ?? 0
        this.dusted.push([x, y + 0.5, z])
        // A solid shot burns nothing, so its crater does not smoke.
        if (this.scorch && !crater.solid) this.smoulders.add(x, y, z, crater.radius / 100, now)
      }
    }
    for (const key of dented) {
      const { col, row } = tileOf(key)
      const ground = this.terrain?.get(col, row)
      if (!ground) continue
      this.motor?.setTileGround({ col, row }, centimetres(ground.heights))
      this.reground(key)
    }
  }

  /** Draws tile `key`'s terrain, relief and roads again from its ground as it is now. */
  private reground(key: number) {
    const group = this.groups.get(key)
    const loaded = this.loaded.get(key)
    const { col, row } = tileOf(key)
    const ground = this.terrain?.get(col, row)
    if (!group || !loaded || !ground) return
    const level = this.levels.get(key)
    const builder = this.builder
    if (builder && level !== undefined) {
      if (this.regrounding.has(key)) {
        this.regroundAgain.add(key)
        return
      }
      this.regrounding.add(key)
      builder
        .reground(col, row, ground.heights.slice(), level)
        .then(
          (done) => {
            if (this.groups.get(key) !== group) return
            remeshTerrain(group, done.buffers)
            shadeTerrain(group, done.relief)
            replaceRibbons(group, done.ribbons)
          },
          () => {},
        )
        .finally(() => {
          this.regrounding.delete(key)
          if (this.regroundAgain.delete(key)) this.reground(key)
        })
      return
    }
    // No worker, or the main thread prepared this tile: the same, here.
    remeshTerrain(group, terrainBuffers(ground, TERRAIN_LOD_ERRORS[Math.min(Math.max(level ?? 0, 0), TERRAIN_LOD_ERRORS.length - 1)]!))
    shadeTerrain(group, reliefPixels(ground, this.terrain ?? undefined, loaded.tile.detail))
    replaceRibbons(group, ribbonsOf(loaded.tile, ground, this.terrain ?? undefined, ribbonStep(level ?? 0)))
    if (!this.terrain) return
    for (const [dc, dr] of AROUND) {
      const next = this.groups.get(tileKey(col + dc, row + dr))
      if (next) restitchTerrain(next, this.terrain)
    }
  }

  /** A prepared tile that will not be attached after all. */
  discardTile(ref: TileRef) {
    this.preparedWith.delete(tileKey(ref.col, ref.row))
    this.prepared.delete(tileKey(ref.col, ref.row))
    this.builder?.drop(ref.col, ref.row)
  }

  /** Draws a streamed-in tile and makes it solid for both predicted simulations. Returns how to undo it. */
  attachTile(ref: TileRef, tile: TileData) {
    let t = clock()
    const ground = this.groundFor(ref, tile)
    const salt = tileSalt(ref)
    const key = tileKey(ref.col, ref.row)
    // What the worker prepared, or without one (or if it failed) the same, prepared here and now.
    const fromWorker = this.prepared.get(key)
    this.prepared.delete(key)
    const prepared = fromWorker ?? prepareTile(this.tileInput(ref, tile, tile, 0), this.terrain ?? undefined)
    t = lap('attach.prepare', t)
    const group = tileGroup(tile, ground, prepared)
    // Buildings hurt and drawn by `damage` as shards are not drawn with the tile.
    showBuildings(group, this.undrawnBuildings(key))
    this.scene.add(group)
    t = lap('attach.tileGroup', t)
    const water = ground && prepared.draped ? buildWater(tile, ground, this.terrain ?? undefined, prepared.draped.water) : null
    if (water) this.waterRoot.add(water)
    t = lap('attach.water', t)
    this.terrain?.set(ref, ground)
    if (ground && this.backdrop) this.underTheGround(this.backdrop, ground)
    this.surfaces?.add(ref, tile, ground, prepared.surface)
    t = lap('attach.surfaces', t)
    this.grass?.addTile(ref, tile, ground, prepared.grass)
    t = lap('attach.grass', t)
    this.crops?.addTile(ref, tile, ground)
    t = lap('attach.crops', t)
    this.cropLid?.addTile(ref, tile, ground)
    t = lap('attach.cropLid', t)
    this.stones?.addTile(ref, tile, ground, prepared.shore)
    t = lap('attach.stones', t)
    this.forestFloor?.addTile(ref, tile)
    this.baskets?.addTile(ref, tile)
    this.gardens?.addTile(ref, prepared.gardens)
    t = lap('attach.floorGardens', t)
    if (ground) {
      for (const crater of this.marked) {
        if (!reaches(ground, crater)) continue
        for (const { x, z, radius } of bared(crater)) {
          this.grass?.dent(x, z, radius)
          this.crops?.dent(x, z, radius)
          this.cropLid?.dent(x, z, radius)
        }
      }
    }
    this.waters?.set(ref, ground, tile.water, tile.reach, tile.flow)
    this.groups.set(key, group)
    if (fromWorker?.terrain) this.levels.set(key, prepared.level)
    // Its levels of detail were picked from where the viewer was when it was asked for, which may be
    // far from here after a jump (a respawn, a drop): look at them again from here.
    this.detailAt = null
    // Tiles already in place were shaded without this one beside them: close the seams. The worker
    // does that itself for the tiles it prepared (`onShaded`).
    if (this.terrain && ground && !fromWorker) {
      for (const [dc, dr] of AROUND) {
        const next = this.groups.get(tileKey(ref.col + dc, ref.row + dr))
        if (next) restitchTerrain(next, this.terrain)
      }
    }
    t = lap('attach.misc', t)
    if (tile.bytes) {
      this.motor?.addTile(ref, tile.bytes)
      // The physics has decoded the file for itself: let it go, a few hundred kilobytes a tile.
      delete tile.bytes
    }
    t = lap('attach.physics', t)
    this.loaded.set(key, { tile, salt })
    // The file's ground is flat of craters: the physics is given the dug one, and so is the worker's copy if the ground changed after it prepared.
    if (ground && (this.dugTiles.has(key) || this.craters.some((crater) => reaches(ground, crater)))) {
      this.motor?.setTileGround(ref, centimetres(ground.heights))
      if (fromWorker && this.preparedWith.get(key) !== this.groundEdits) queueMicrotask(() => this.reground(key))
    }
    this.preparedWith.delete(key)
    this.damage.attach(key, tile, salt)
    t = lap('attach.damage', t)
    this.glazing.attach(key, tile, group, this.damage.carved(key))
    t = lap('attach.glazing', t)
    this.gateView.attach(key, tile, group, this.damage.carved(key), prepared.gates)
    t = lap('attach.gates', t)
    this.deckTracks.attach(key, tile, group, this.damage.carved(key))
    // What was done to the tile while it was away, given to the physics with one refresh at the end.
    const replay = () => {
      // The physics takes every gate as shut until it is told which are open.
      for (const index of this.gateView.opened(key)) this.motor?.setGates(ref.col, ref.row, index, this.gateView.shut(key, index))
      if (this.damage.carved(key).size > 0) this.reshapeBuildings(key)
      // Trees that fell before this tile streamed in (or while it was away) are already down.
      for (const index of this.fellTrees.get(key)?.keys() ?? []) this.placeTree(key, index, false)
      // So are the pieces of its fences and walls that broke.
      const broken = this.brokenLines.get(key)
      if (broken) {
        for (const index of broken) this.motor?.breakLine(ref.col, ref.row, index)
        rebuildLines(group, tile, ground, broken)
      }
      for (const [index, yaw] of this.brokenGraves.get(key) ?? []) {
        this.motor?.breakGrave(ref.col, ref.row, index)
        layGrave(group, tile.graves, index, yaw)
      }
    }
    if (this.motor) this.motor.batch(replay)
    else replay()
    lap('attach.replay', t)
    return () => {
      this.loaded.delete(key)
      this.damage.detach(key)
      this.glazing.detach(key)
      this.deckTracks.detach(key)
      this.gateView.detach(key)
      disposeTile(group)
      if (water) disposeWater(water)
      this.groups.delete(key)
      this.levels.delete(key)
      this.terrain?.delete(ref)
      this.surfaces?.delete(ref)
      this.grass?.removeTile(ref)
      this.crops?.removeTile(ref)
      this.cropLid?.removeTile(ref)
      this.stones?.removeTile(ref)
      this.forestFloor?.removeTile(ref)
      this.baskets?.removeTile(ref)
      this.gardens?.removeTile(ref)
      this.waters?.delete(ref)
      this.motor?.removeTile(ref)
      this.builder?.drop(ref.col, ref.row)
    }
  }

  /** Starts the tile worker ahead of the first tile, so its script and its physics module are not what that tile waits for. */
  warm() {
    this.tileWorker()
  }

  private tileWorker(): TileWorker | null {
    if (this.builder === undefined && this.world) {
      this.builder = TileWorker.create(this.world.halfExtent, this.world.tileSize, winter)
      if (this.builder) this.builder.onShaded = (col, row, relief) => this.reshade(tileKey(col, row), relief)
    }
    return this.builder ?? null
  }

  /** A new relief map from the worker for tile `key`, attached or still waiting to be. */
  private reshade(key: number, relief: Pixels) {
    const group = this.groups.get(key)
    if (group) shadeTerrain(group, relief)
    const waiting = this.prepared.get(key)?.terrain
    if (waiting) waiting.relief = relief
  }

  /**
   * The server says these trees are down and these pieces of fences and walls and tombstones broken. `animate` is
   * false for the catch-up on joining.
   */
  destroyed(objects: readonly DestroyedObject[], animate: boolean) {
    // Tiles whose lines lost a piece, each drawn again once.
    const redraw = new Set<number>()
    for (const object of objects) {
      const key = tileKey(object.col, object.row)
      if (object.kind === OBJ_LINE) {
        const broken = this.brokenLines.get(key) ?? new Set<number>()
        this.brokenLines.set(key, broken)
        if (broken.has(object.index)) continue
        broken.add(object.index)
        this.motor?.breakLine(object.col, object.row, object.index)
        if (this.groups.has(key)) redraw.add(key)
        if (animate) this.shatterLine(key, object.index, object.yaw, object.force)
        continue
      }
      if (object.kind === OBJ_GRAVE) {
        const broken = this.brokenGraves.get(key) ?? new Map<number, number>()
        this.brokenGraves.set(key, broken)
        if (broken.has(object.index)) continue
        broken.set(object.index, object.yaw)
        this.motor?.breakGrave(object.col, object.row, object.index)
        this.placeGrave(key, object.index)
        if (animate) this.shatterGrave(key, object.index, object.yaw, object.force)
        continue
      }
      if (object.kind !== OBJ_TREE) continue
      const fell = this.fellTrees.get(key) ?? new Map<number, { yaw: number; stage: number }>()
      this.fellTrees.set(key, fell)
      const was = fell.get(object.index)
      // Already down; but a young tree growing back can be felled again.
      if (was && was.stage !== GROWN_YOUNG) continue
      fell.set(object.index, { yaw: object.yaw, stage: object.stage })
      this.placeTree(key, object.index, animate, object.force, was ? TREE_YOUNG_SCALE : 1)
    }
    for (const key of redraw) {
      const { col, row } = tileOf(key)
      const [group, loaded] = [this.groups.get(key), this.loaded.get(key)]
      if (group && loaded) rebuildLines(group, loaded.tile, this.terrain?.get(col, row) ?? null, this.brokenLines.get(key)!)
    }
  }

  /**
   * The server says these felled trees have sunk into the ground, which is seen, or have grown back a
   * stage and these broken pieces of fences and walls and tombstones are mended, where this player could not see it
   * happen (DESTRUCTION.md#regrowth).
   */
  regrown(objects: readonly RegrownObject[]) {
    const redraw = new Set<number>()
    for (const object of objects) {
      const key = tileKey(object.col, object.row)
      if (object.kind === OBJ_LINE) {
        if (!this.brokenLines.get(key)?.delete(object.index)) continue
        if (this.brokenLines.get(key)!.size === 0) this.brokenLines.delete(key)
        this.motor?.mendLine(object.col, object.row, object.index)
        if (this.groups.has(key)) redraw.add(key)
        continue
      }
      if (object.kind === OBJ_GRAVE) {
        if (!this.brokenGraves.get(key)?.delete(object.index)) continue
        if (this.brokenGraves.get(key)!.size === 0) this.brokenGraves.delete(key)
        this.motor?.mendGrave(object.col, object.row, object.index)
        this.placeGrave(key, object.index)
        continue
      }
      if (object.kind !== OBJ_TREE) continue
      const fell = this.fellTrees.get(key) ?? new Map<number, { yaw: number; stage: number }>()
      this.fellTrees.set(key, fell)
      fell.set(object.index, { yaw: fell.get(object.index)?.yaw ?? 0, stage: object.stage })
      this.placeTree(key, object.index, object.stage === GROWN_CLEARED)
      if (object.stage !== GROWN_WHOLE) continue
      fell.delete(object.index)
      if (fell.size === 0) this.fellTrees.delete(key)
    }
    for (const key of redraw) {
      const { col, row } = tileOf(key)
      const [group, loaded] = [this.groups.get(key), this.loaded.get(key)]
      if (group && loaded) rebuildLines(group, loaded.tile, this.terrain?.get(col, row) ?? null, this.brokenLines.get(key) ?? new Set())
    }
  }

  /**
   * The server says these gates were opened or shut. Each moves to where it now stands (at once when
   * `live` is false, the catch-up on joining), and is wall or gateway in the prediction's physics.
   */
  gates(gates: readonly GateState[], live: boolean) {
    for (const gate of gates) {
      const key = tileKey(gate.col, gate.row)
      this.gateView.set(key, gate.index, gate.door, gate.open, live)
      if (this.loaded.has(key)) this.motor?.setGates(gate.col, gate.row, gate.index, this.gateView.shut(key, gate.index))
    }
  }

  /**
   * The server says blasts took these cells out of standing buildings. The building is redrawn
   * without them, they fly or fall, and the walls stop being solid there in both simulations.
   * `live` is false for the catch-up on joining.
   */
  carved(buildings: readonly CarvedBuilding[], live: boolean) {
    for (const b of buildings) {
      const key = tileKey(b.col, b.row)
      const waiting = this.unconfirmed.get(key)?.get(b.index)
      if (waiting) for (const cell of [...b.blasted, ...b.fell]) waiting.delete(cell)
      let t = clock()
      const first = this.damage.carve(key, b.index, b.blasted, b.fell, live ? b.point : null, live)
      t = lap('carved.damage', t)
      this.glazing.holed(key, b.index, this.damage.carved(key).get(b.index) ?? new Set(), live)
      t = lap('carved.glazing', t)
      this.gateView.holed(key, b.index, this.damage.carved(key).get(b.index) ?? new Set())
      this.deckTracks.holed(key, b.index, this.damage.carved(key).get(b.index) ?? new Set())
      lap('carved.gatesTracks', t)
      const dirty = this.reshape.get(key) ?? new Set<number>()
      dirty.add(b.index)
      this.reshape.set(key, dirty)
      if (first) this.showStanding(key)
    }
  }

  /**
   * The vehicle the player drives was predicted to break these holes in buildings (`CarvedBuilding`s
   * of the prediction's making): they are drawn at once, the pieces flying from where it hit, as
   * `carved` draws the server's. The prediction's physics has the holes already. The server's own
   * `Carved` for the ram then finds its cells gone and throws nothing twice; cells it never
   * confirms are put back by `forgetRams`.
   */
  rammed(holes: readonly CarvedBuilding[]) {
    for (const b of holes) {
      const key = tileKey(b.col, b.row)
      const gone = this.damage.carved(key).get(b.index)
      const fresh = [...b.blasted, ...b.fell].filter((cell) => !gone?.has(cell))
      if (fresh.length === 0) continue
      const tile = this.unconfirmed.get(key) ?? new Map<number, Set<number>>()
      this.unconfirmed.set(key, tile)
      const waiting = tile.get(b.index) ?? new Set<number>()
      tile.set(b.index, waiting)
      for (const cell of fresh) waiting.add(cell)
      const first = this.damage.carve(key, b.index, b.blasted, b.fell, b.point, true)
      this.glazing.holed(key, b.index, this.damage.carved(key).get(b.index) ?? new Set(), true)
      this.gateView.holed(key, b.index, this.damage.carved(key).get(b.index) ?? new Set())
      this.deckTracks.holed(key, b.index, this.damage.carved(key).get(b.index) ?? new Set())
      if (first) this.showStanding(key)
    }
  }

  /**
   * The server stepped well past the rams `rammed` drew without confirming these cells: the
   * prediction was wrong about them, so they stand again, drawn and solid. A pane of glass that
   * broke with them stays broken.
   */
  forgetRams() {
    for (const [key, tile] of this.unconfirmed) {
      for (const [index, cells] of tile) {
        if (cells.size === 0) continue
        this.damage.mend(key, index, [...cells])
        this.deckTracks.holed(key, index, this.damage.carved(key).get(index) ?? new Set())
        const dirty = this.reshape.get(key) ?? new Set<number>()
        dirty.add(index)
        this.reshape.set(key, dirty)
      }
    }
    this.unconfirmed.clear()
  }

  /** How many standing trees (not bushes or flags) are within `radius` metres of `(x, z)`, in the tiles drawn now. */
  treesNear(x: number, z: number, radius: number): number {
    const world = this.world
    if (!world) return 0
    const r2 = radius * radius
    const c0 = Math.floor((x - radius + world.halfExtent) / world.tileSize)
    const c1 = Math.floor((x + radius + world.halfExtent) / world.tileSize)
    const r0 = Math.floor((z - radius + world.halfExtent) / world.tileSize)
    const r1 = Math.floor((z + radius + world.halfExtent) / world.tileSize)
    let count = 0
    for (let row = r0; row <= r1; row++) {
      for (let col = c0; col <= c1; col++) {
        const loaded = this.loaded.get(tileKey(col, row))
        if (!loaded) continue
        const felled = this.fellTrees.get(tileKey(col, row))
        loaded.tile.trees.forEach((tree, index) => {
          // A sapling does not make a wood; a young tree does.
          if (tree.kind === TREE_BUSH || tree.kind === TREE_FLAG || tree.kind === TREE_BASKET || (felled?.get(index)?.stage ?? GROWN_WHOLE) < GROWN_YOUNG) return
          if ((tree.x - x) ** 2 + (tree.z - z) ** 2 <= r2) count++
        })
      }
    }
    return count
  }

  /**
   * A round of `damage` from this player ended at `(x, y, z)`. If it struck a placed cube or a standing
   * building, that cube or piece of wall is drawn darker or pushed in by what it has taken, until the server breaks it out.
   * Only the player's own rounds do this, and only on their screen.
   */
  chipped(x: number, y: number, z: number, damage: number) {
    span('chipped', () => this.chip(x, y, z, damage))
  }

  /** What `chipped` does, timed. */
  private chip(x: number, y: number, z: number, damage: number) {
    if (this.chippedCube(x, y, z, damage)) return
    const world = this.world
    if (!world) return
    const key = tileKey(Math.floor((x + world.halfExtent) / world.tileSize), Math.floor((z + world.halfExtent) / world.tileSize))
    const loaded = this.loaded.get(key)
    if (!loaded) return
    const { tile } = loaded
    const carved = this.damage.carved(key)
    let best: { index: number; cell: number; distance: number } | null = null
    tile.buildings.forEach((building, index) => {
      // Only a building the round ended within a metre or two of is worth cutting into cells.
      const [x0, z0, x1, z1] = footprintBox(building)
      const margin = 1.6
      if (x < x0 - margin || x > x1 + margin || z < z0 - margin || z > z1 + margin) return
      if (y < building.base - margin || y > building.base + building.height + margin) return
      const shell = shellOf(tile, index)
      const cell = shell?.nearestCell(x, y, z, carved.get(index)) ?? null
      if (!shell || cell === null) return
      const c = shell.centre(cell)
      const distance = (c[0] / 100 - x) ** 2 + (c[1] / 100 - y) ** 2 + (c[2] / 100 - z) ** 2
      if (!best || distance < best.distance) best = { index, cell, distance }
    })
    if (!best) return
    const { index, cell } = best as { index: number; cell: number }
    if (!this.damage.dent(key, index, cell, damage)) return
    this.showStanding(key)
  }

  /** A round from anyone ended at `(x, y, z)`: if that is a window, its glass breaks, for everyone the same, and true: the wall took nothing. */
  glassStruck(x: number, y: number, z: number): boolean {
    return this.glazing.struck([x, y, z])
  }

  /** A blast of `radius` at `at`, for everyone the same: the window panes near it break. */
  glassBlast(at: readonly [number, number, number], radius: number) {
    this.glazing.blast([at[0], at[1], at[2]], radius)
  }

  /** The server says these standing buildings are hurt. */
  damaged(buildings: readonly DamagedBuilding[]) {
    for (const b of buildings) {
      const key = tileKey(b.col, b.row)
      this.damage.hurtBuilding(key, b.index, b.stage)
    }
  }

  /** Whether the world is as its files have it: nothing a server said has changed it. */
  get pristine() {
    return this.fellTrees.size === 0 && this.brokenLines.size === 0 && this.brokenGraves.size === 0 && this.damage.untouched && this.glazing.untouched && this.gateView.untouched && this.dugTiles.size === 0 && this.marked.length === 0 && this.construct.size === 0
  }

  /**
   * Forgets everything the server said about the world, for a new session: what it says next is all of
   * it, and the server may have started over. Every tile must be detached first (`TileStreamer.reload`).
   */
  reset() {
    this.fellTrees.clear()
    this.brokenLines.clear()
    this.brokenGraves.clear()
    this.fallingTrees.clear()
    this.damage.reset()
    this.glazing.reset()
    this.gateView.reset()
    this.reshape.clear()
    this.unconfirmed.clear()
    this.dugTiles.clear()
    this.healedAt.clear()
    this.craters.length = 0
    this.marked.length = 0
    this.groundEdits++
    this.scene.craters.clear()
    this.smoulders.clear()
    this.predicted.clear()
    this.dusted.length = 0
    for (const key of this.construct.keys()) {
      this.rebuilt.add(key)
      this.unsolid.add(key)
    }
    this.construct.clear()
  }

  dispose() {
    this.scene.craters.clear()
    this.damage.dispose()
    this.glazing.dispose()
    this.gateView.dispose()
    this.deckTracks.dispose()
    this.cubes.dispose()
    this.builder?.dispose()
  }

  /**
   * Draws tree number `index` of tile `key`, if that tile is loaded, as it is now (`fellTrees`), and
   * makes it as solid as that in the prediction's physics: a log lying (falling first when
   * `animate`, as hard as `force`, and `size` of a whole one for a young tree felled), nothing (its log
   * sinking first when `animate`), a sapling, a young tree, or whole again.
   */
  private placeTree(key: number, index: number, animate: boolean, force = 0, size = 1) {
    const group = this.groups.get(key)
    const loaded = this.loaded.get(key)
    const tree = loaded?.tile.trees[index]
    if (!group || !loaded || !tree) return
    const { col, row } = tileOf(key)
    const { yaw, stage } = this.fellTrees.get(key)?.get(index) ?? { yaw: 0, stage: GROWN_WHOLE }
    if (stage === GROWN_LOG) {
      const felled = size === 1 ? tree : { ...tree, height: tree.height * size, crown: tree.crown * size }
      this.fallingTrees.fell(group, felled, index, yaw, animate, force)
      this.motor?.fellTree(col, row, index)
      return
    }
    if (stage === GROWN_CLEARED) {
      // One that never fell here, as when the tile has just streamed in, still stands.
      removeTreeInstance(group, index)
      if (animate) this.fallingTrees.sink(group, index)
      else this.fallingTrees.lift(group, index)
      this.motor?.fellTree(col, row, index)
      return
    }
    // Growing back: the log is gone.
    this.fallingTrees.lift(group, index)
    const scale = stage === GROWN_SAPLING ? TREE_SAPLING_SCALE : stage === GROWN_YOUNG ? TREE_YOUNG_SCALE : 1
    showTreeInstance(group, index, scale)
    this.motor?.growTree(col, row, index, stage === GROWN_SAPLING ? 0 : scale)
  }


  /** Throws the debris of piece `index` (`linePieceIndex`) of tile `key`'s fences and walls, if the tile is loaded. */
  private shatterLine(key: number, index: number, yaw: number, force: number) {
    const line = this.loaded.get(key)?.tile.lines?.[index >>> 16]
    const def = line && lineKindDef(line.kind)
    const segment = index & 0xffff
    const [a, b] = [line?.points[segment], line?.points[segment + 1]]
    if (!line || !def || !a || !b) return
    this.fallingTrees.shatter([a[0], line.base[segment] ?? 0, a[1]], [b[0], line.base[segment + 1] ?? 0, b[1]], def.height, def.wall, yaw, force)
  }

  /** Draws tombstone `index` of tile `key` as it is now, if the tile is loaded: standing, or lying where it broke. */
  private placeGrave(key: number, index: number) {
    const [group, loaded] = [this.groups.get(key), this.loaded.get(key)]
    if (group && loaded) layGrave(group, loaded.tile.graves, index, this.brokenGraves.get(key)?.get(index) ?? null)
  }

  /** Throws the chips and dust of tombstone `index` of tile `key`, if the tile is loaded. */
  private shatterGrave(key: number, index: number, yaw: number, force: number) {
    const grave = this.loaded.get(key)?.tile.graves?.[index]
    if (!grave) return
    const { halfWidth, height } = graveKindDef(grave.kind)
    const [dx, dz] = [Math.cos(grave.yaw) * halfWidth, -Math.sin(grave.yaw) * halfWidth]
    this.fallingTrees.shatter([grave.x - dx, grave.base, grave.z - dz], [grave.x + dx, grave.base, grave.z + dz], height, true, yaw, force)
  }

  /** The buildings of tile `key` its own drawing leaves out: those drawn as shards instead. */
  private undrawnBuildings(key: number): Set<number> {
    return new Set(this.damage.fractured(key))
  }

  /** Gives tile `key`'s carved buildings (or just `only`) their shape in both simulations. */
  private reshapeBuildings(key: number, only?: ReadonlySet<number>) {
    const loaded = this.loaded.get(key)
    if (!loaded || loaded.tile.collision.triangles.length === 0) return
    const carved = this.damage.carved(key)
    if (only) for (const index of carved.keys()) if (!only.has(index)) carved.delete(index)
    const { col, row } = tileOf(key)
    this.motor?.setBuildings(col, row, carved)
  }

  /** Lowers `plane` under `ground`'s lowest sample, if it is not already. */
  private underTheGround(plane: Mesh, ground: TileGround) {
    let lowest = Infinity
    for (const height of ground.heights) lowest = Math.min(lowest, height)
    if (lowest - BACKDROP_GAP < plane.position.y) plane.position.y = lowest - BACKDROP_GAP
  }
}
