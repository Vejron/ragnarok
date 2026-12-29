import { beforeAll, beforeEach, describe, expect, it, vi, afterEach } from 'vitest'
import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { boxOf, drawnTriangleCount } from './helpers'
import { kindView } from '@/kinds'
import { KIND_CARGO_PLANE } from '@/net/codec'
import { CargoPlaneModel, parseCargoPlaneModel } from '@/render/cargoplane'
import {
  CARGO_PLANE_HOLD, CARGO_PLANE_HOLD_FLOOR, CARGO_PLANE_HOLD_HALF_WIDTH, CARGO_PLANE_MAIN_FOOT, CARGO_PLANE_NOSE_FOOT, CARGO_PLANE_SEATS, CARGO_PLANE_WING_HALF_EXTENTS, STRF_HALF_EXTENTS,
} from '@/sim/consts'

beforeAll(async () => {
  const bytes = readFileSync(resolve(process.cwd(), 'public/models/cargo_plane.glb'))
  // A copy made here, so it is an ArrayBuffer of the realm the loader checks against.
  const copy = new Uint8Array(bytes.length)
  copy.set(bytes)
  await parseCargoPlaneModel(copy.buffer)
})

beforeEach(() => void vi.spyOn(performance, 'now').mockImplementation(() => now))
afterEach(() => void vi.restoreAllMocks())

/** The time the plane is drawn at, ms, which only `hold` moves on. */
let now = 0
const named = (plane: CargoPlaneModel, name: string) => plane.root.getObjectByName(name)!

/** Draws `plane` level `height` metres over the ground for `seconds`, its ramp `open`. */
function hold(plane: CargoPlaneModel, height: number, seconds: number, open = 0) {
  plane.setHeight(height)
  plane.setRamp(open)
  for (let frame = 0; frame < seconds * 60; frame++) {
    now += 1000 / 60
    plane.update([0, 0, 0], [0, 0, 0, 1], 0, [1])
  }
  plane.root.updateMatrixWorld(true)
}

describe('the transport plane', () => {
  it('is as wide as its wings, stands on its wheels with its ramp shut, and is light enough to draw', () => {
    const plane = new CargoPlaneModel(1)
    hold(plane, 2, 5)
    expect(boxOf(named(plane, 'wing_R')).max.x).toBeCloseTo(CARGO_PLANE_WING_HALF_EXTENTS[0], 0)
    expect(boxOf(named(plane, 'gear_nose')).min.y).toBeCloseTo(-CARGO_PLANE_NOSE_FOOT, 1)
    expect(boxOf(named(plane, 'gear_L')).min.y).toBeCloseTo(-CARGO_PLANE_MAIN_FOOT, 1)
    for (let seat = 0; seat < CARGO_PLANE_SEATS; seat++) expect(named(plane, `seat_${seat}`), `seat ${seat}`).toBeTruthy()
    expect(drawnTriangleCount(plane.root)).toBeLessThan(14_000)
    expect(kindView(KIND_CARGO_PLANE).ride.seats).toHaveLength(CARGO_PLANE_SEATS)
    // It has no guns, and yet a point ahead of its nose.
    expect(plane.gunsPoint().z).toBeLessThan(-100)
    plane.dispose()
  })

  it('folds its wheels away in flight', () => {
    const plane = new CargoPlaneModel(1)
    hold(plane, 60, 6)
    for (const name of ['gear_nose', 'gear_L', 'gear_L2', 'gear_R', 'gear_R2']) expect(boxOf(named(plane, name)).min.y, name).toBeGreaterThan(-CARGO_PLANE_MAIN_FOOT + 0.4)
    plane.dispose()
  })

  it('opens its ramp level with the floor of its hold, and its tail clear of a Strf 90 that leaves over it', () => {
    const plane = new CargoPlaneModel(1)
    hold(plane, 60, 1)
    expect(boxOf(named(plane, 'ramp')).max.y, 'shut, it closes the tail').toBeGreaterThan(CARGO_PLANE_HOLD_FLOOR + 1)
    hold(plane, 60, 1, 1)
    const ramp = boxOf(named(plane, 'ramp'))
    expect(ramp.max.z).toBeGreaterThan(CARGO_PLANE_HOLD[1] + 3)
    expect(ramp.max.y).toBeLessThan(CARGO_PLANE_HOLD_FLOOR + 0.35)
    const upper = boxOf(named(plane, 'ramp_upper'))
    expect(upper.min.y).toBeGreaterThan(CARGO_PLANE_HOLD_FLOOR + 2 * STRF_HALF_EXTENTS[1])
    expect(CARGO_PLANE_HOLD_HALF_WIDTH).toBeGreaterThan(STRF_HALF_EXTENTS[0])
    plane.dispose()
  })
})
