import { describe, expect, it } from 'vitest'
import { groundColorAt } from '@/render/terrainmesh'
import { cellGeometry, FIELD_SIDE, FIELD_TEXEL, levelFrom, TURF_CELL, TURF_FULL, TURF_LITE, TURF_MAX, TurfField, type TurfGround } from '@/render/turf'

/** A slope rising a metre every ten along x, meadow where x is under 100 and nothing beyond; `asked` counts the samples taken. */
function slope(): TurfGround & { asked: number } {
  const ground = {
    asked: 0,
    shadeAt: (x: number) => (x < 100 ? 1 : 0),
    heightAt: (x: number) => {
      ground.asked++
      return x / 10
    },
  }
  return ground
}

/** Fills everything a field is waiting for. */
function settle(field: TurfField) {
  while (!field.settled) field.work()
}

describe('turf', () => {
  it('holds the ground about the camera: its height to a millimetre, and grass only where the mask grows it', () => {
    const field = new TurfField(slope())
    field.centre(90, 0)
    settle(field)
    const at = (x: number) => Math.round(x / FIELD_TEXEL)
    expect(field.groundAt(at(80), 0)).toBeCloseTo(8, 3)
    expect(field.groundAt(at(95.5), 7)).toBeCloseTo(9.55, 3)
    expect(field.bladeAt(at(80), 0)).toBeGreaterThan(0.1)
    expect(field.bladeAt(at(80), 0)).toBeLessThanOrEqual(TURF_MAX)
    expect(field.bladeAt(at(104), 0)).toBe(0)
    // Past the field's edge nothing is known, so nothing grows.
    expect(field.bladeAt(at(90 + FIELD_SIDE * FIELD_TEXEL), 0)).toBe(0)
  })

  it('fills only the strip that came into the field when the camera moves on, and keeps the rest', () => {
    const ground = slope()
    const field = new TurfField(ground)
    field.centre(0, 0)
    settle(field)
    expect(ground.asked).toBe(FIELD_SIDE * FIELD_SIDE)
    // Not far enough to shift it.
    expect(field.centre(1, 0)).toBe(false)
    ground.asked = 0
    expect(field.centre(4, 0)).toBe(true)
    // What came in grows nothing until it is filled.
    const edge = Math.round(4 / FIELD_TEXEL) + FIELD_SIDE / 2 - 1
    expect(field.bladeAt(edge, 0)).toBe(0)
    settle(field)
    expect(ground.asked).toBe((4 / FIELD_TEXEL) * FIELD_SIDE)
    expect(field.bladeAt(edge, 0)).toBeGreaterThan(0)
    expect(field.groundAt(Math.round(20 / FIELD_TEXEL), 3)).toBeCloseTo(2, 3)
  })

  it('fills ground that changed again, and no more of it', () => {
    let bare = false
    const ground: TurfGround = { shadeAt: () => (bare ? 0 : 1), heightAt: () => 5 }
    const field = new TurfField(ground)
    field.centre(0, 0)
    settle(field)
    bare = true
    field.invalidate(2, 2, 4, 4)
    expect(field.work()).toBe(true)
    expect(field.settled).toBe(true)
    expect(field.bladeAt(6, 6)).toBe(0)
    expect(field.bladeAt(30, 30)).toBeGreaterThan(0)
  })

  it('colours the blades as the ground under them is painted, and leaves no colour where the ground went bare', () => {
    let bare = false
    const field = new TurfField({ shadeAt: () => (bare ? 0 : 1), heightAt: () => 5 })
    field.centre(0, 0)
    settle(field)
    const at = (ix: number, iz: number) => Array.from(field.colours.slice((iz * FIELD_SIDE + ix) * 4, (iz * FIELD_SIDE + ix) * 4 + 4))
    const painted = new Set<number>()
    for (const [ix, iz] of [[0, 0], [30, 7], [61, 44], [12, 70]] as const) {
      const hex = groundColorAt(null, ix * FIELD_TEXEL, iz * FIELD_TEXEL)
      painted.add(hex)
      expect(at(ix, iz)).toEqual([hex >> 16, (hex >> 8) & 255, hex & 255, 255])
    }
    expect(painted.size).toBeGreaterThan(1)
    bare = true
    field.invalidate(2, 2, 4, 4)
    settle(field)
    expect(at(6, 6)[3]).toBe(0)
  })

  it('spreads a cell\'s blades evenly, a coarser level the first blades of a finer one', () => {
    const fine = cellGeometry(100, 1, 3)
    const coarse = cellGeometry(100, 0.25, 1)
    const total = 100 * TURF_CELL * TURF_CELL
    expect(fine.vertexCount).toBe(total * 7)
    expect(fine.indexCount).toBe(total * 5 * 3)
    expect(coarse.vertexCount).toBe((total / 4) * 3)
    // Blade i of the coarse level stands where blade i of the fine one does, at the same rank.
    for (const i of [0, 7, 99]) {
      expect(Array.from(coarse.positions.slice(i * 3 * 3, i * 3 * 3 + 3))).toEqual(Array.from(fine.positions.slice(i * 7 * 3, i * 7 * 3 + 3)))
      expect(coarse.custom![i * 3 * 4 + 2]).toBe(fine.custom![i * 7 * 4 + 2])
      expect(coarse.custom![i * 3 * 4 + 2]).toBeLessThan(0.25)
    }
    // A quarter of the cell holds about a quarter of any first share of the blades.
    let inQuarter = 0
    for (let i = 0; i < total / 4; i++) if (coarse.positions[i * 9]! < TURF_CELL / 2 && coarse.positions[i * 9 + 2]! < TURF_CELL / 2) inQuarter++
    expect(inQuarter).toBeGreaterThan(total / 16 - 5)
    expect(inQuarter).toBeLessThan(total / 16 + 5)
    // Root to tip: both sides at the foot, the tip alone on the blade's middle.
    expect(Array.from(fine.custom!.slice(0, 2))).toEqual([-1, 0])
    expect(Array.from(fine.custom!.slice(6 * 4, 6 * 4 + 2))).toEqual([0, 1])
  })

  it('changes a cell to a coarser level only once the thinning has left no more blades than it holds', () => {
    for (const density of [TURF_FULL, TURF_LITE]) {
      for (const share of [1 / 3, 1 / 10]) {
        const from = levelFrom(density, share)
        // The nearest blade of a cell judged by its middle is up to its half-diagonal nearer.
        const nearest = from - Math.SQRT2 * (TURF_CELL / 2)
        expect(Math.min(1, (density.full / nearest) ** 2)).toBeLessThanOrEqual(share)
      }
      // The field reaches past the last blades either side, with room to shift.
      expect(density.far + TURF_CELL + 3).toBeLessThan((FIELD_SIDE * FIELD_TEXEL) / 2)
    }
  })
})
