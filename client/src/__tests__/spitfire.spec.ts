import { Vector3 } from '@ragnarok/engine'
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest'
import { boxOf, drawnTriangleCount } from './helpers'
import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { kindView } from '@/kinds'
import { KIND_SPITFIRE } from '@/net/codec'
import { PlaneModel } from '@/render/plane'
import { parseSpitfireModel, SpitfireModel } from '@/render/spitfire'
import {
  PLANE_BOMBS, SPITFIRE_GUN_CONVERGE, SPITFIRE_GUN_PIVOTS, SPITFIRE_MAIN_FOOT, SPITFIRE_TAIL_FOOT, SPITFIRE_WING_HALF_EXTENTS, SPITFIRE_WING_ROOT,
} from '@/sim/consts'

beforeAll(async () => {
  const bytes = readFileSync(resolve(process.cwd(), 'public/models/spitfire.glb'))
  // A copy made here, so it is an ArrayBuffer of the realm the loader checks against.
  const copy = new Uint8Array(bytes.length)
  copy.set(bytes)
  await parseSpitfireModel(copy.buffer)
})

beforeEach(() => void vi.spyOn(performance, 'now').mockImplementation(() => now))
afterEach(() => void vi.restoreAllMocks())

const named = (plane: PlaneModel, name: string) => plane.root.getObjectByName(name)!

/** The time the plane is drawn at, ms, which only `hold` moves on. */
let now = 0

/** Draws `plane` standing level `height` metres over the ground for `seconds`. */
function hold(plane: PlaneModel, height: number, seconds: number) {
  plane.setHeight(height)
  for (let frame = 0; frame < seconds * 60; frame++) {
    now += 1000 / 60
    plane.update([0, 0, 0], [0, 0, 0, 1], 0, [1])
  }
  plane.root.updateMatrixWorld(true)
}

describe('SpitfireModel', () => {
  it('is drawn as a plane is, with its cannon on the muzzles the server fires from, crossing ahead', () => {
    const plane = new SpitfireModel(1)
    expect(plane).toBeInstanceOf(PlaneModel)
    for (const name of ['prop', 'elevator', 'rudder', 'aileron_L', 'aileron_R', 'cockpit', ...Array.from({ length: PLANE_BOMBS }, (_, k) => `bomb_${k + 1}`)]) {
      expect(named(plane, name), name).toBeTruthy()
    }
    SPITFIRE_GUN_PIVOTS.forEach((pivot, round) => {
      const { origin, direction } = plane.forwardGun(round)
      pivot.forEach((v, i) => expect(origin.toArray()[i]).toBeCloseTo(v, 2))
      const crossing = origin.addScaledVector(direction, Math.hypot(pivot[0], pivot[1], SPITFIRE_GUN_CONVERGE))
      expect(crossing.distanceTo(new Vector3(0, 0, pivot[2] - SPITFIRE_GUN_CONVERGE))).toBeLessThan(0.02)
    })
    // Its wings, which come off, are where the physics has them.
    const wing = boxOf(named(plane, 'wing_R'))
    expect(wing.max.x).toBeCloseTo(SPITFIRE_WING_HALF_EXTENTS[0], 1)
    expect(wing.min.x).toBeCloseTo(SPITFIRE_WING_ROOT, 1)
    expect(drawnTriangleCount(plane.root)).toBeLessThan(9000)
    plane.dispose()
  })

  it('stands on its wheels and folds them flat into its wings once it is well up', () => {
    const plane = new SpitfireModel(1)
    hold(plane, 2, 3)
    expect(boxOf(plane.root).min.y).toBeCloseTo(-SPITFIRE_MAIN_FOOT, 1)
    const wheels = kindView(KIND_SPITFIRE).fx.wheels!.contacts
    expect(wheels.map(([, y]) => y)).toEqual([-SPITFIRE_MAIN_FOOT, -SPITFIRE_MAIN_FOOT, -SPITFIRE_TAIL_FOOT, -SPITFIRE_TAIL_FOOT])
    hold(plane, 40, 3)
    for (const side of ['L', 'R']) {
      const [leg, wing] = [boxOf(named(plane, `gear_${side}`)), boxOf(named(plane, `wing_${side}`))]
      expect(leg.min.y).toBeGreaterThan(-1)
      expect(Math.max(Math.abs(leg.min.x), Math.abs(leg.max.x))).toBeLessThan(2.6)
      expect(leg.min.z).toBeGreaterThan(wing.min.z)
      expect(leg.max.z).toBeLessThan(wing.max.z)
    }
    // Down again for a landing.
    hold(plane, 4, 3)
    expect(boxOf(plane.root).min.y).toBeCloseTo(-SPITFIRE_MAIN_FOOT, 1)
    plane.dispose()
  })
})
