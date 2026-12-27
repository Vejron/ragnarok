import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest'
import { Quaternion, Vector3 } from '@ragnarok/engine'
import { boxOf, drawnTriangleCount } from './helpers'
import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { seatFrame } from '@/entities/presenters/riders'
import { kindView } from '@/kinds'
import { KIND_PE2 } from '@/net/codec'
import { parsePe2Model, Pe2Model } from '@/render/pe2'
import { lookOf } from '@/render/looks'
import { PlaneModel } from '@/render/plane'
import {
  PE2_BOMBS, PE2_GUN_PIVOTS, PE2_MAIN_FOOT, PE2_REAR_LENGTH, PE2_REAR_PIVOT, PE2_SEAT_HEADS, PE2_TAIL_FOOT, PE2_WING_HALF_EXTENTS, PE2_WING_ROOT,
} from '@/sim/consts'

beforeAll(async () => {
  const bytes = readFileSync(resolve(process.cwd(), 'public/models/pe2.glb'))
  // A copy made here, so it is an ArrayBuffer of the realm the loader checks against.
  const copy = new Uint8Array(bytes.length)
  copy.set(bytes)
  await parsePe2Model(copy.buffer)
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

describe('Pe2Model', () => {
  it('is drawn as a plane is, its guns and its wings where the server has them, in about six thousand triangles', () => {
    const plane = new Pe2Model(1)
    expect(plane).toBeInstanceOf(PlaneModel)
    PE2_GUN_PIVOTS.forEach((pivot, round) => {
      const { origin, direction } = plane.forwardGun(round)
      pivot.forEach((v, i) => expect(origin.toArray()[i]).toBeCloseTo(v, 1))
      expect(direction.z).toBeCloseTo(-1, 5)
    })
    const wing = boxOf(named(plane, 'wing_R'))
    expect(wing.max.x).toBeCloseTo(PE2_WING_HALF_EXTENTS[0], 1)
    expect(wing.min.x).toBeCloseTo(PE2_WING_ROOT, 1)
    expect(drawnTriangleCount(plane.root)).toBeLessThan(7000)
    plane.dispose()
  })

  it('turns both its propellers and swings both its rudders', () => {
    const plane = new Pe2Model(1)
    hold(plane, 2, 1)
    for (const side of ['L', 'R']) expect(Math.abs(named(plane, `prop_${side}`).rotation.z)).toBeGreaterThan(1)
    // Turning to the left, a little further round each frame.
    for (let frame = 1; frame < 30; frame++) {
      now += 1000 / 60
      const half = (frame * 0.02) / 2
      plane.update([0, 0, 0], [0, Math.sin(half), 0, Math.cos(half)], 0, [1])
    }
    const [left, right] = [named(plane, 'rudder_L').rotation.y, named(plane, 'rudder_R').rotation.y]
    expect(left).toBeLessThan(-0.1)
    expect(right).toBe(left)
    plane.dispose()
  })

  it('carries its twelve bombs and loses them one by one', () => {
    const plane = new Pe2Model(1)
    const hung = (bombs?: number) => {
      plane.update([0, 0, 0], [0, 0, 0, 1], 0, [1], null, bombs === undefined ? null : { shots: 0, bombs, heat: 0, rear_heat: 0, flags: 0 })
      return Array.from({ length: PE2_BOMBS }, (_, k) => named(plane, `bomb_${k + 1}`).visible).filter(Boolean).length
    }
    expect([undefined, 12, 11, 5, 0].map(hung)).toEqual([12, 12, 11, 5, 0])
    expect(kindView(KIND_PE2).ride.rack, 'the bombs its pilot is shown').toBe(PE2_BOMBS)
    plane.dispose()
  })

  it('rests its rear gun over its tail and lays it from the pivot the server fires from', () => {
    const plane = new Pe2Model(1)
    plane.update([0, 0, 0], [0, 0, 0, 1], 0, [])
    const { origin, direction } = plane.barrel()
    expect(origin.distanceTo(new Vector3(...PE2_REAR_PIVOT))).toBeLessThan(0.02)
    expect(direction.z).toBeCloseTo(1, 5)
    // The barrel's end is where its rounds are drawn from.
    expect(boxOf(named(plane, 'gun')).max.z - origin.z).toBeCloseTo(PE2_REAR_LENGTH, 1)
    // Its gunner sits between it and the pilot, facing the tail.
    const [head, turn] = [new Vector3(), new Quaternion()]
    expect(seatFrame(plane, KIND_PE2, 1, head, turn, 1.2)).toBe(true)
    expect(head.toArray().map((v, i) => Math.abs(v - PE2_SEAT_HEADS[1][i]!) < 1e-5)).toEqual([true, true, true])
    expect(new Vector3(0, 0, -1).applyQuaternion(turn).z).toBeCloseTo(1, 5)
    expect(kindView(KIND_PE2).ride.seats.map((seat) => seat.astern === true)).toEqual([false, true])
    plane.dispose()
  })

  it('stands on its wheels, and folds them into its nacelles and its tail behind shut doors once it is well up', () => {
    const plane = new Pe2Model(1)
    hold(plane, 2, 4)
    expect(boxOf(plane.root).min.y).toBeCloseTo(-PE2_MAIN_FOOT, 1)
    expect(boxOf(named(plane, 'gear_tail')).min.y).toBeCloseTo(-PE2_TAIL_FOOT, 1)
    expect(kindView(KIND_PE2).fx.wheels!.contacts.map(([, y]) => y)).toEqual([-PE2_MAIN_FOOT, -PE2_MAIN_FOOT, -PE2_TAIL_FOOT, -PE2_TAIL_FOOT])
    hold(plane, 40, 4)
    for (const { node } of lookOf(KIND_PE2).gear!.folds) {
      const [part, tail] = [boxOf(named(plane, node)), node.startsWith('gear_tail')]
      expect(part.min.y, node).toBeGreaterThan(tail ? -0.35 : -1.2)
      // Inside the nacelle's width, or the tail's.
      for (const x of [part.min.x, part.max.x]) expect(Math.abs(Math.abs(x) - (tail ? 0 : 2.36)), node).toBeLessThan(tail ? 0.15 : 0.35)
    }
    // Down again for a landing.
    hold(plane, 4, 4)
    expect(boxOf(plane.root).min.y).toBeCloseTo(-PE2_MAIN_FOOT, 1)
    plane.dispose()
  })
})
