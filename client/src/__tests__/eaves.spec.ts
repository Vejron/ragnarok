import { describe, expect, it } from 'vitest'
import { Shell, type Tri } from '@/sim/carve'
import { lookChunk, lookFracture } from '@/render/hurtlook'
import { buildingBuffers, Surface, surfaceOf } from '@/render/buildingmesh'
import { ROOF_GABLE } from '@/world'
import type { CollisionMesh } from '@/world'

type P3 = [number, number, number]

/** A face of a house, centimetre corners in order round it, wound inwards as the importer winds them (`outward` says which way is out). */
function face(corners: P3[], outward: P3): Tri[] {
  const [a, b, c] = corners
  const n = [(b![1] - a![1]) * (c![2] - a![2]) - (b![2] - a![2]) * (c![1] - a![1]), (b![2] - a![2]) * (c![0] - a![0]) - (b![0] - a![0]) * (c![2] - a![2]), (b![0] - a![0]) * (c![1] - a![1]) - (b![1] - a![1]) * (c![0] - a![0])]
  const ring = n[0]! * outward[0] + n[1]! * outward[1] + n[2]! * outward[2] > 0 ? [...corners].reverse() : corners
  const out: Tri[] = []
  for (let i = 1; i + 1 < ring.length; i++) out.push([...ring[0]!, ...ring[i]!, ...ring[i + 1]!] as Tri)
  return out
}

/** A gabled house 6 × 4 m, walls 3 m, the ridge along x at z = 2 m, 4.5 m up: eaves along z = 0 and z = 4, verges on the gables at x = 0 and x = 6. */
function gable(): { walls: Tri[]; roof: Tri[] } {
  const [W, D, H, R] = [600, 400, 300, 450]
  return {
    walls: [
      ...face([[0, 0, 0], [W, 0, 0], [W, H, 0], [0, H, 0]], [0, 0, -1]),
      ...face([[0, 0, D], [W, 0, D], [W, H, D], [0, H, D]], [0, 0, 1]),
      ...face([[0, 0, 0], [0, 0, D], [0, H, D], [0, R, D / 2], [0, H, 0]], [-1, 0, 0]),
      ...face([[W, 0, 0], [W, 0, D], [W, H, D], [W, R, D / 2], [W, H, 0]], [1, 0, 0]),
    ],
    roof: [
      ...face([[0, H, 0], [W, H, 0], [W, R, D / 2], [0, R, D / 2]], [0, 1, -1]),
      ...face([[0, R, D / 2], [W, R, D / 2], [W, H, D], [0, H, D]], [0, 1, 1]),
    ],
  }
}

function lookOf(tris: Tri[]): CollisionMesh {
  const vertices = new Float32Array(tris.length * 9)
  tris.forEach((t, i) => t.forEach((v, k) => (vertices[i * 9 + k] = v / 100)))
  return { vertices, triangles: Uint32Array.from(tris.flatMap((_, i) => [i * 3, i * 3 + 1, i * 3 + 2])) }
}

const rangeOf = ({ walls, roof }: { walls: Tri[]; roof: Tri[] }) => ({ first: 0, walls: walls.length, roof: roof.length })

describe('a tile\'s buildings with eaves', () => {
  it('draws the overhang with the roof\'s pattern on top and plain boards under and along it', () => {
    const house = gable()
    const look = lookOf([...house.walls, ...house.roof])
    const range = rangeOf(house)
    const tile = {
      buildings: [{ first: 0, walls: 0, roof: 0, roofKind: ROOF_GABLE, cells: null, paint: [0xa8432f, 0xb5543f] as [number, number], clad: [0, 0] as [number, number], look: range }],
      bridges: [],
      collision: { vertices: new Float32Array(), triangles: new Uint32Array() },
      look,
    }
    const buffers = buildingBuffers(tile, 0)!
    // Every vertex outside the walls' box (above the frames) is the overhang: tiles on top, plain elsewhere.
    let top = 0
    let plain = 0
    for (let v = 0; v < buffers.positions.length / 3; v++) {
      const [x, y, z] = [buffers.positions[v * 3]!, buffers.positions[v * 3 + 1]!, buffers.positions[v * 3 + 2]!]
      if ((x >= -1e-6 && x <= 6 + 1e-6 && z >= -1e-6 && z <= 4 + 1e-6) || y < 2.6) continue
      const kind = surfaceOf(buffers.custom[v * 4]!)
      if (kind === Surface.Tiles) top++
      else {
        expect(kind).toBe(Surface.Plain)
        plain++
      }
      void y
    }
    expect(top).toBeGreaterThan(0)
    expect(plain).toBeGreaterThan(0)
  })
})

describe('a hurt house', () => {
  const house = gable()
  const shell = Shell.of(house.walls, house.roof)!
  const look = lookOf([...house.walls, ...house.roof])
  const range = rangeOf(house)
  const white = [1, 1, 1] as const
  /** Vertices of `positions` hanging out past the front wall (z < -0.3) with x in [x0, x1]. */
  const hanging = (positions: Float32Array, x0: number, x1: number) => {
    let n = 0
    for (let v = 0; v < positions.length; v += 3) if (positions[v + 2]! < -0.3 && positions[v]! >= x0 && positions[v]! <= x1) n++
    return n
  }

  it('loses the stretch of eave over a roof cell that is gone, and keeps the rest', () => {
    const whole = lookFracture(look, range, shell, new Set(), new Map(), white, white)
    const hole = shell.cellAt(3.0, 3.05, 0.15)
    expect(shell.isRoof(hole)).toBe(true)
    const hurt = lookFracture(look, range, shell, new Set([hole]), new Map(), white, white)
    expect(hanging(hurt.positions, 2.6, 3.4)).toBeLessThan(hanging(whole.positions, 2.6, 3.4))
    expect(hanging(hurt.positions, 0.2, 1.4)).toBe(hanging(whole.positions, 0.2, 1.4))
  })

  it('keeps its chimney while a window or wall is shot out, and loses it with the roof under it', () => {
    const bricks = (positions: Float32Array, custom: Float32Array) => {
      let n = 0
      for (let v = 0; v < positions.length / 3; v++) if (custom[v * 4] === Surface.Brick) n++
      return n
    }
    const whole = lookFracture(look, range, shell, new Set(), new Map(), white, white)
    expect(bricks(whole.positions, whole.custom)).toBe(5 * 6)
    // The chimney stands on the ridge: the roof cell under its middle, a hair inside the roof.
    let [cx, cz, n] = [0, 0, 0]
    for (let v = 0; v < whole.positions.length / 3; v++) if (whole.custom[v * 4] === Surface.Brick) [cx, cz, n] = [cx + whole.positions[v * 3]!, cz + whole.positions[v * 3 + 2]!, n + 1]
    const wall = shell.cellAt(3.0, 1.5, 0.05)
    expect(shell.isRoof(wall)).toBe(false)
    const shot = lookFracture(look, range, shell, new Set([wall]), new Map([[shell.cellAt(1.0, 1.5, 0.05), 10]]), white, white)
    expect(bricks(shot.positions, shot.custom)).toBe(5 * 6)
    const under = shell.cellAt(cx / n, 4.35, cz / n)
    const roofless = lookFracture(look, range, shell, new Set([under]), new Map(), white, white)
    expect(bricks(roofless.positions, roofless.custom)).toBe(0)
  })

  it('carries the eave along on a section of roof that falls', () => {
    const cells = new Set<number>()
    for (let id = 0; id < shell.dims[0] * shell.dims[1] * shell.dims[2]; id++) {
      const [x, y, z] = shell.centre(id).map((v) => v / 100)
      if (shell.isSolid(id) && shell.isRoof(id) && x! > 2 && x! < 4 && z! < 1 && y! > 2.5) cells.add(id)
    }
    expect(cells.size).toBeGreaterThan(0)
    const chunk = lookChunk(look, range, shell, cells, [0, 0, 0], white, white)
    expect(hanging(chunk.positions, 2, 4)).toBeGreaterThan(0)
  })
})
