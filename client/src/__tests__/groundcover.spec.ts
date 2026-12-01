import { describe, expect, it } from 'vitest'
import { coverMask } from '@/render/marshnoise'
import { GARDEN_SHADE, grassMask, maskShadeAt } from '@/render/grassmask'
import { hasRock } from '@/render/stones'
import { APRON_WIDTH, FOOT_SHADE, FOOT_SHADE_REACH, layerNoise, paintOcclusion } from '@/render/terrainmesh'
import { SURFACE_CELL } from '@/sim/surface'
import { COVER_GARDEN, COVER_ROCK, COVER_WOOD, type Point2 } from '@/world'

const square = (x0: number, z0: number, x1: number, z1: number): Point2[] => [[x0, z0], [x1, z0], [x1, z1], [x0, z1]]
const rock = (cover: number) => (cover === COVER_ROCK ? 1 : 0)

/**
 * A painter that keeps each stroke's line and how opaque it was, and works out how much darker a
 * point is under them all: each stroke that reaches it takes its alpha off what is left.
 */
function strokeRecorder() {
  const strokes: { segments: [Point2, Point2][]; width: number; alpha: number }[] = []
  let path: Point2[][] = []
  const ctx = {
    globalAlpha: 1,
    lineWidth: 1,
    save() {},
    restore() {},
    beginPath: () => (path = []),
    moveTo: (x: number, z: number) => path.push([[x, z]]),
    lineTo: (x: number, z: number) => path[path.length - 1]!.push([x, z]),
    closePath: () => path[path.length - 1]!.push(path[path.length - 1]![0]!),
    stroke() {
      const segments = path.flatMap((ring) => ring.slice(1).map((p, i) => [ring[i]!, p] as [Point2, Point2]))
      strokes.push({ segments, width: ctx.lineWidth, alpha: ctx.globalAlpha })
    },
  }
  const distance = ([x, z]: Point2, [a, b]: [Point2, Point2]) => {
    const [dx, dz] = [b[0] - a[0], b[1] - a[1]]
    const t = Math.min(1, Math.max(0, ((x - a[0]) * dx + (z - a[1]) * dz) / (dx * dx + dz * dz)))
    return Math.hypot(x - a[0] - t * dx, z - a[1] - t * dz)
  }
  const darkness = (p: Point2) => 1 - strokes.reduce((left, { segments, width, alpha }) => (segments.some((s) => distance(p, s) <= width / 2) ? left * (1 - alpha) : left), 1)
  return { ctx, darkness }
}

describe('ground cover', () => {
  it('a painted layer repeats at its edges and keeps about the middle', () => {
    const pixels = 64
    const noise = layerNoise(8, 3, pixels)
    const mean = noise.reduce((a, b) => a + b) / noise.length
    expect(mean).toBeGreaterThan(0.4)
    expect(mean).toBeLessThan(0.6)
    // The texel past the last one is the first again: the step over the edge is as small as any inside.
    let inside = 0, over = 0
    for (let row = 0; row < pixels; row++) {
      for (let column = 1; column < pixels; column++) inside = Math.max(inside, Math.abs(noise[row * pixels + column]! - noise[row * pixels + column - 1]!))
      over = Math.max(over, Math.abs(noise[row * pixels]! - noise[row * pixels + pixels - 1]!))
    }
    expect(over).toBeLessThanOrEqual(inside)
    expect(layerNoise(8, 3, pixels)).toEqual(noise)
  })

  it('bare rock is masked for the shader where it lies, and not under a cover painted over it', () => {
    const tile = { cover: [{ kind: COVER_ROCK, rings: [square(0, 0, 64, 64)] }, { kind: COVER_WOOD, rings: [square(32, 0, 64, 64)] }] }
    expect(hasRock(tile)).toBe(true)
    const mask = coverMask(tile, 0, 0, 128, 64, rock)!
    const at = (x: number, z: number) => mask[Math.floor(z / 2) * 64 + Math.floor(x / 2)]!
    expect(at(10, 30)).toBe(255)
    expect(at(50, 30)).toBe(0)
    expect(at(100, 100)).toBe(0)
    expect(coverMask({ cover: [{ kind: COVER_WOOD, rings: [square(0, 0, 64, 64)] }] }, 0, 0, 128, 64, rock)).toBeNull()
    expect(hasRock({ cover: [] })).toBe(false)
  })

  it('a garden is lawn up to the gravel round its house', () => {
    const tile = { cover: [{ kind: COVER_GARDEN, rings: [square(0, 0, 64, 64)] }], roads: [], water: [], streams: [], buildings: [{ footprint: square(24, 24, 40, 40) }] }
    const mask = grassMask(tile as never, 0, 0, 64)
    const at = (x: number, z: number) => maskShadeAt(mask, x, z)
    expect(at(5, 5)).toBe(GARDEN_SHADE)
    expect(at(32, 32)).toBe(0)
    // A cell whose centre is on the gravel, just outside the wall.
    expect(at(24 - APRON_WIDTH / 2, 32)).toBe(0)
    expect(at(24 - APRON_WIDTH - SURFACE_CELL * 1.5, 32)).toBe(GARDEN_SHADE)
  })

  it('the ground darkens toward the foot of a wall, and more in a narrow gap between two houses', () => {
    const one = strokeRecorder()
    const tile = { cover: [], buildings: [{ footprint: square(20, 20, 40, 40) }] }
    paintOcclusion(one.ctx as never, tile, 0, 0, 1, 64)
    expect(one.darkness([19.9, 30])).toBeCloseTo(FOOT_SHADE, 2)
    expect(one.darkness([20 - FOOT_SHADE_REACH / 2, 30])).toBeGreaterThan(0.1)
    expect(one.darkness([20 - FOOT_SHADE_REACH / 2, 30])).toBeLessThan(FOOT_SHADE)
    expect(one.darkness([20 - FOOT_SHADE_REACH - 0.1, 30])).toBe(0)
    // An outer corner sees more sky than the middle of a wall the same distance off.
    expect(one.darkness([19, 19])).toBeLessThan(one.darkness([19, 30]))

    const two = strokeRecorder()
    paintOcclusion(two.ctx as never, { cover: [], buildings: [{ footprint: square(20, 20, 40, 40) }, { footprint: square(42, 20, 60, 40) }] }, 0, 0, 1, 64)
    expect(two.darkness([41, 30])).toBeGreaterThan(one.darkness([41, 30]))
    expect(two.darkness([41, 30])).toBeGreaterThan(FOOT_SHADE)
  })
})
