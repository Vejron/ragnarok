import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { describe, expect, it } from 'vitest'
import './blanktrees'
import { Craters, Mesh, PRINT_PADS, PRINT_ROUND } from '@ragnarok/engine'
import { Grass, chunkBlades } from '@/render/grass'
import { FOOTFALL } from '@/render/looks'
import { Terrain } from '@/sim/terrain'
import { WorldView } from '@/worldview'
import { decodeManifest, decodeTile, type TileData, type TileRef } from '@/world'

// The committed synthetic world (`fixtures/world/`).
const read = (path: string) => new Uint8Array(readFileSync(resolve(process.cwd(), '../fixtures/world', path)))

/**
 * A view of the fixture city's ground with every tile decoded, and the groups the scene was given. The
 * houses are left out: drawing their walls and windows takes seconds, and no crater here touches one.
 */
function city() {
  const world = decodeManifest(read('world.msgpack'))
  const groups: unknown[] = []
  const scene = { add: (group: unknown) => groups.push(group), craters: new Craters() }
  const view = new WorldView(scene as never)
  view.world = world
  view.terrain = new Terrain(world.halfExtent, world.tileSize)
  const tiles = new Map<TileRef, TileData>()
  for (const ref of world.tiles) tiles.set(ref, { ...decodeTile(read(`tiles/${ref.col}_${ref.row}.msgpack`)), buildings: [] })
  return { world, view, tiles, scene }
}

/** A crater centred on `(x, z)` metres, in the server's whole centimetres. */
const crater = (x: number, z: number, radius = 600, depth = 150, age = 0) => ({ x: Math.round(x * 100), z: Math.round(z * 100), radius, depth, yaw: 0, dip: 1, contact: 1, solid: false, print: false, age })

/** What the server sends a joiner of `view`'s ground (`Dug`): each dug tile's difference from its file, as runs. */
function dugOf(view: WorldView, tiles: Map<TileRef, TileData>) {
  const out = []
  for (const [ref, tile] of tiles) {
    const ground = view.terrain!.get(ref.col, ref.row)!
    const runs: number[] = []
    let skip = 0
    let count = -1
    for (let at = 0; at < tile.ground.length; at++) {
      const delta = Math.round(ground.heights[at]! * 100) - Math.round(tile.ground[at]! * 100)
      if (delta === 0) {
        skip++
        count = -1
        continue
      }
      if (count < 0) {
        runs.push(skip, 0)
        count = runs.length - 1
        skip = 0
      }
      runs[count]!++
      runs.push(delta)
    }
    if (runs.length > 0) out.push({ col: ref.col, row: ref.row, runs })
  }
  return out
}

describe('craters', () => {
  it('dent the ground of the tiles they reach, and leave the file alone', () => {
    const { view, tiles, scene } = city()
    for (const [ref, tile] of tiles) view.attachTile(ref, tile)
    // On the seam between two tiles, so both have to move together.
    const [x, z] = [-50, 20]
    const before = view.terrain!.heightAt(x, z)
    const fileHeights = new Map([...tiles.values()].map((tile) => [tile, tile.ground.slice()]))
    view.cratered([crater(x, z)], true)
    const after = view.terrain!.heightAt(x, z)
    expect(before - after).toBeGreaterThan(0.3)
    // Both sides of the seam agree.
    expect(view.terrain!.heightAt(x - 0.01, z)).toBeCloseTo(view.terrain!.heightAt(x + 0.01, z), 1)
    // Far away it is as it was; the tile files are untouched (craters are measured from them).
    for (const [tile, heights] of fileHeights) expect(tile.ground).toEqual(heights)
    // And it is handed to the ground's shader to be marked (DESTRUCTION.md#scorch), in metres.
    expect(scene.craters.count).toBe(1)
    expect([...scene.craters.data.subarray(0, 4)]).toEqual([x, z, 6, 1.5])
  })

  it('tell the shader how the shell struck: which way it flew, how low, and how much in the ground', () => {
    const { view, tiles, scene } = city()
    for (const [ref, tile] of tiles) view.attachTile(ref, tile)
    // A solid shot skimming in toward +X (a quarter turn right of -Z), half of its burst in the ground.
    view.cratered([{ ...crater(-50, 20), yaw: -Math.PI / 2, dip: 0.2, contact: 0.5, solid: true }], true)
    const [leanX, leanZ, contact] = scene.craters.data.subarray(5, 8)
    expect(leanX).toBeCloseTo(0.8)
    expect(leanZ).toBeCloseTo(0)
    // Its contact, and 2 on top for the solid shot.
    expect(contact).toBeCloseTo(2.5)
  })

  it('mark a Titan\'s footprint with the shape of its sole and clear only the grass under it, with no blast\'s dust', () => {
    // The engine's sole is the Quest's (crates/looks/src/footfall.rs).
    expect([PRINT_PADS, PRINT_ROUND]).toEqual([FOOTFALL.pads, FOOTFALL.round])
    const { view, tiles, scene } = city()
    for (const [ref, tile] of tiles) view.attachTile(ref, tile)
    const bared: { x: number; z: number; radius: number }[] = []
    view.grass = { dent: (x: number, z: number, radius: number) => bared.push({ x, z, radius }), heal: () => {} } as never
    const [x, z] = [-50, 20]
    const before = view.terrain!.heightAt(x, z)
    // Its toes toward -X.
    view.cratered([{ ...crater(x, z, 780, 45), yaw: Math.PI / 2, dip: 0, solid: true, print: true }], true)
    expect(before - view.terrain!.heightAt(x, z), 'the ground is pressed in').toBeGreaterThan(0.2)
    const [leanX, leanZ, contact] = scene.craters.data.subarray(5, 8)
    expect(leanX).toBeCloseTo(-1)
    expect(leanZ).toBeCloseTo(0)
    // Its contact, 2 as nothing is burnt, and 4 for the print.
    expect(contact).toBe(7)
    const clear = (px: number, pz: number) => bared.some((round) => Math.hypot(px - round.x, pz - round.z) < round.radius * 0.8)
    expect(clear(x - 5, z), 'under its toes').toBe(true)
    expect(clear(x + 5.5, z), 'under its heel').toBe(true)
    expect(clear(x, z + 6), 'beside the foot').toBe(false)
    expect((view as unknown as { dusted: unknown[] }).dusted, 'the foot makes its own dust').toHaveLength(0)
  })

  it('are dug into a tile that streams in after them, as if it had been here', () => {
    const early = city()
    for (const [ref, tile] of early.tiles) early.view.attachTile(ref, tile)
    const [x, z] = [10, 10]
    early.view.cratered([crater(x, z), crater(x + 3, z, 400, 80)], true)

    const late = city()
    late.view.cratered([crater(x, z), crater(x + 3, z, 400, 80)], true)
    for (const [ref, tile] of late.tiles) late.view.attachTile(ref, tile)
    for (const [dx, dz] of [[0, 0], [3, 0], [-2, 4], [6, -3]] as const) {
      expect(late.view.terrain!.heightAt(x + dx, z + dz)).toBe(early.view.terrain!.heightAt(x + dx, z + dz))
    }
  })

  it("reach a joiner as the server's dug ground, whether its tiles are here yet or not, with the marks only marked", () => {
    const [x, z] = [-50, 20]
    const dug = [crater(x, z), crater(x + 3, z, 400, 80), crater(x - 20, z + 5, 880, 160)]
    const probes = [[0, 0], [3, 0], [-2, 4], [-20, 5], [-25, 0]] as const

    // Tiles that stream in after the `Dug`, and tiles that were here before it.
    for (const attachFirst of [false, true]) {
      const early = city()
      for (const [ref, tile] of early.tiles) early.view.attachTile(ref, tile)
      early.view.cratered(dug, true)
      const sent = dugOf(early.view, early.tiles)
      expect(sent.length).toBeGreaterThan(1)
      const late = city()
      if (attachFirst) for (const [ref, tile] of late.tiles) late.view.attachTile(ref, tile)
      late.view.dug(sent)
      // The marks of the catch-up, an hour old: not dug again.
      late.view.cratered(dug.map((c) => ({ ...c, age: 600 })), false)
      if (!attachFirst) for (const [ref, tile] of late.tiles) late.view.attachTile(ref, tile)
      for (const [dx, dz] of probes) expect(late.view.terrain!.heightAt(x + dx, z + dz)).toBe(early.view.terrain!.heightAt(x + dx, z + dz))
      expect(late.scene.craters.count).toBe(dug.length)
      // And a crater dug after joining lands on top of the dug ground, as it did for the early one.
      early.view.cratered([crater(x + 1, z + 1, 560, 100)], true)
      late.view.cratered([crater(x + 1, z + 1, 560, 100)], true)
      for (const [dx, dz] of probes) expect(late.view.terrain!.heightAt(x + dx, z + dz)).toBe(early.view.terrain!.heightAt(x + dx, z + dz))
    }
  })

  it('heal away with their marks when the server says their tiles healed, and stay healed when the tiles stream in again', () => {
    const pristine = city()
    for (const [ref, tile] of pristine.tiles) pristine.view.attachTile(ref, tile)
    const tileAt = (v: number) => Math.floor((v + pristine.world.halfExtent) / pristine.world.tileSize)
    // One crater over a seam, healed with both its tiles; another well away, on a tile that did not heal.
    const { halfExtent, tileSize } = pristine.world
    const [x, z] = [-halfExtent + Math.round((halfExtent - 50) / tileSize) * tileSize, 20]
    const healed = [{ col: tileAt(x - 1), row: tileAt(z) }, { col: tileAt(x + 1), row: tileAt(z) }]
    let [far, farZ] = [x + 60, z]
    while (healed.some((t) => t.col === tileAt(far))) far += 60
    expect(healed[0]).not.toEqual(healed[1])

    for (const attachFirst of [true, false]) {
      const { view, tiles, scene } = city()
      if (attachFirst) for (const [ref, tile] of tiles) view.attachTile(ref, tile)
      view.cratered([crater(x, z), crater(far, farZ)], true)
      view.healed(healed)
      if (!attachFirst) for (const [ref, tile] of tiles) view.attachTile(ref, tile)
      for (const [dx, dz] of [[0, 0], [-1, 0], [1, 2]] as const) expect(view.terrain!.heightAt(x + dx, z + dz)).toBe(pristine.view.terrain!.heightAt(x + dx, z + dz))
      expect(pristine.view.terrain!.heightAt(far, farZ) - view.terrain!.heightAt(far, farZ)).toBeGreaterThan(0.3)
      // Its marks are gone from the shader's grid; the other's are not.
      expect(scene.craters.data[2]).toBe(0)
      expect(scene.craters.data[8 + 2]).toBe(6)
      // A crater dug there later digs it again.
      view.cratered([crater(x, z)], true)
      expect(pristine.view.terrain!.heightAt(x, z) - view.terrain!.heightAt(x, z)).toBeGreaterThan(0.3)
    }
  })

  it('are not dug a second time when the session that told of them comes back', () => {
    const [x, z] = [-50, 20]
    const { view, tiles } = city()
    const detach = [...tiles].map(([ref, tile]) => view.attachTile(ref, tile))
    const whole = view.terrain!.heightAt(x, z)
    view.cratered([crater(x, z)], true)
    const dug = view.terrain!.heightAt(x, z)
    const sent = dugOf(view, tiles)
    expect(view.pristine).toBe(false)

    // A reconnect to the same server: its catch-up is all there is, and it has this crater in it.
    detach.forEach((undo) => undo())
    view.reset()
    expect(view.pristine).toBe(true)
    const again = [...tiles].map(([ref, tile]) => view.attachTile(ref, tile))
    view.dug(sent)
    expect(view.terrain!.heightAt(x, z)).toBe(dug)

    // A server that started over has nothing to say about the ground: it is as the files have it.
    again.forEach((undo) => undo())
    view.reset()
    for (const [ref, tile] of tiles) view.attachTile(ref, tile)
    expect(view.terrain!.heightAt(x, z)).toBe(whole)
  })

  it('redraw the terrain mesh of a tile they reach', () => {
    const { world, view, tiles } = city()
    for (const [ref, tile] of tiles) view.attachTile(ref, tile)
    const [x, z] = [10, 10]
    const ref = world.tiles.find((r) => r.col === Math.floor((x + world.halfExtent) / world.tileSize) && r.row === Math.floor((z + world.halfExtent) / world.tileSize))!
    const group = (view as unknown as { groups: Map<number, { children: unknown[] }> }).groups.get(ref.row * 65536 + ref.col)!
    const mesh = () => group.children.find((child) => child instanceof Mesh && child.userData.ground) as Mesh
    /** Vertices of the terrain mesh below `y`. */
    const below = (y: number) => {
      let count = 0
      for (let i = 1; i < mesh().geometry.positions.length; i += 3) if (mesh().geometry.positions[i]! < y) count++
      return count
    }
    const top = view.terrain!.heightAt(x, z)
    const before = below(top - 1)
    view.cratered([crater(x, z, 600, 150)], true)
    // The bowl is in the mesh.
    expect(below(top - 1)).toBeGreaterThan(before)
  })

  it('clear the grass from the bowl, and grow the rest on the new ground', () => {
    const { world, view, tiles } = city()
    const terrain = view.terrain!
    const grass = new Grass(world.halfExtent, world.tileSize, (x, z) => terrain.sample(x, z))
    view.grass = grass
    for (const [ref, tile] of tiles) view.attachTile(ref, tile)
    // Somewhere the mask has grass: scan the open ground for a point that grows it.
    let spot: [number, number] | null = null
    for (let x = -100; x < 100 && !spot; x += 7) for (let z = -100; z < 100 && !spot; z += 7) if (grass.growsAt(x, z) !== 0) spot = [x, z]
    expect(spot, 'the fixture has grass somewhere').not.toBeNull()
    const [x, z] = spot!
    view.cratered([crater(x, z, 600, 150)], true)
    expect(grass.growsAt(x, z)).toBe(0)
    expect(grass.growsAt(x + 3, z)).toBe(0)
    // Blades grown now stand on the dented ground, and none grow in the bowl.
    const blades = chunkBlades(Math.floor(x / 16), Math.floor(z / 16), 12, 1, (bx, bz) => grass.growsAt(bx, bz), (bx, bz) => terrain.sample(bx, bz))
    expect(blades.every((b) => Math.hypot(b.x - x, b.z - z) >= 4.8)).toBe(true)
    for (const b of blades) expect(b.y).toBeCloseTo(terrain.heightAt(b.x, b.z), 5)
  })
})
