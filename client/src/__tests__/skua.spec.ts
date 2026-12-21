import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { Vector3 } from '@ragnarok/engine'
import { beforeAll, describe, expect, it, vi } from 'vitest'
import { triangleCount } from './helpers'
import { kindView } from '@/kinds'
import { seatHint } from '@/seathints'
import { touchButtons } from '@/touchbuttons'
import { KIND_SKUA, KIND_SKUA_ROBOT, THRUST_BRAKE, THRUST_LIFT } from '@/net/codec'
import { parseSkuaModel, SkuaModel } from '@/render/skua'
import { BUTTON_FOLD, SKUA_ARM_DROP, SKUA_ARM_PIVOT, SKUA_ARM_X, SKUA_FOLD_SECONDS, SKUA_GUN_CONVERGE, SKUA_GUN_PIVOTS, SKUA_HIP, SKUA_LEG_LENGTH, SKUA_ROBOT_HALF_EXTENTS } from '@/sim/consts'
import { vehicleDef } from '@/sim/vehicles'

const IDENTITY: [number, number, number, number] = [0, 0, 0, 1]
/** How far the ground is under the robot's hull when it stands: its legs settled about a tenth of a
 * metre on their springs (`CAR_GRAVITY` over its gait's spring), as the physics stands it and as
 * `client_core::fold`'s tests do. */
const STANDING = SKUA_LEG_LENGTH + SKUA_ROBOT_HALF_EXTENTS[1] - 0.11

beforeAll(async () => {
  const bytes = readFileSync(resolve(process.cwd(), 'public/models/skua.glb'))
  // A copy made here, so it is an ArrayBuffer of the realm the loader checks against.
  const copy = new Uint8Array(bytes.length)
  copy.set(bytes)
  await parseSkuaModel(copy.buffer)
})

/** Draws `skua` for `seconds`, a sixtieth of a second at a time, as `kind` with the ground `drop` under it and its thrusters' `flags`. */
function run(skua: SkuaModel, now: { ms: number }, kind: number, drop: number, seconds: number, flags = 0) {
  skua.setForm(kind, drop, flags)
  for (let frame = 0; frame < Math.ceil(seconds * 60); frame++) {
    now.ms += 1000 / 60
    skua.update([0, drop, 0], IDENTITY, 0, [1], kind === KIND_SKUA_ROBOT ? { yaw: 0, pitch: 0, shots: 0, range: 0, heat: 0, flags: 0 } : null)
  }
}

describe('SkuaModel', () => {
  it('is one model for both kinds, within its triangle budget', () => {
    expect(kindView(KIND_SKUA).kind).toBe(KIND_SKUA)
    expect(kindView(KIND_SKUA_ROBOT).kind).toBe(KIND_SKUA_ROBOT)
    expect(vehicleDef(KIND_SKUA).folds && vehicleDef(KIND_SKUA_ROBOT).folds).toBe(true)
    const skua = kindView(KIND_SKUA).model(1)
    expect(skua).toBeInstanceOf(SkuaModel)
    expect(kindView(KIND_SKUA_ROBOT).model(2)).toBeInstanceOf(SkuaModel)
    expect(triangleCount(skua.root)).toBeLessThan(4500)
    skua.dispose()
  })

  it('first seen as a jet lies as it is built, and first seen on its legs stands on them', () => {
    const now = { ms: 1000 }
    vi.spyOn(performance, 'now').mockImplementation(() => now.ms)
    const jet = new SkuaModel()
    run(jet, now, KIND_SKUA, 1.45, 0.1)
    expect(jet.amount).toBe(0)
    // Its nose points ahead.
    expect(new Vector3(0, 0, -1).applyQuaternion(jet.root.getObjectByName('nose')!.quaternion).z).toBeCloseTo(-1)
    const robot = new SkuaModel()
    run(robot, now, KIND_SKUA_ROBOT, STANDING, 0.1)
    expect(robot.amount).toBe(1)
    expect(robot.takeFold()).toBe(false)
    // Its thighs hang from its hips, and its feet are down by the ground.
    const thigh = robot.root.getObjectByName('thigh_R')!.position
    SKUA_HIP.forEach((v, i) => expect([thigh.x, thigh.y, thigh.z][i]).toBeCloseTo(v, 3))
    expect(robot.root.getObjectByName('foot_L')!.position.y).toBeLessThan(-STANDING + 1.5)
    // Its chest stands on what was the jet's nose, the tip down at its waist.
    expect(new Vector3(0, 0, -1).applyQuaternion(robot.root.getObjectByName('nose')!.quaternion).y).toBeLessThan(-0.9)
    jet.dispose()
    robot.dispose()
  })

  it('folds over its fold’s seconds when its kind changes, says so once, and folds back from where it had got to', () => {
    const now = { ms: 1000 }
    vi.spyOn(performance, 'now').mockImplementation(() => now.ms)
    const skua = new SkuaModel()
    run(skua, now, KIND_SKUA, 1.45, 0.1)
    run(skua, now, KIND_SKUA_ROBOT, 1.45, SKUA_FOLD_SECONDS / 2)
    expect(skua.takeFold()).toBe(true)
    expect(skua.takeFold()).toBe(false)
    expect(skua.amount).toBeGreaterThan(0.4)
    expect(skua.amount).toBeLessThan(0.6)
    run(skua, now, KIND_SKUA, 1.45, SKUA_FOLD_SECONDS / 4)
    expect(skua.amount).toBeGreaterThan(0.15)
    expect(skua.amount).toBeLessThan(0.35)
    run(skua, now, KIND_SKUA, 1.45, SKUA_FOLD_SECONDS)
    expect(skua.amount).toBe(0)
    skua.dispose()
  })

  it('toes the jet’s cannon in, as the server lays them, and fires none of them on its legs', () => {
    const now = { ms: 1000 }
    vi.spyOn(performance, 'now').mockImplementation(() => now.ms)
    const skua = new SkuaModel()
    run(skua, now, KIND_SKUA, 1.45, 0.1)
    skua.root.position.set(0, 0, 0)
    SKUA_GUN_PIVOTS.forEach((pivot, round) => {
      const { origin, direction } = skua.forwardGun(round)
      pivot.forEach((v, i) => expect(origin.toArray()[i]).toBeCloseTo(v, 3))
      // Each crosses the centre line where the other does.
      const reach = -origin.x / direction.x
      expect(origin.z + direction.z * reach).toBeCloseTo(pivot[2] - SKUA_GUN_CONVERGE, 1)
    })
    expect(skua.walking).toBe(false)
    run(skua, now, KIND_SKUA_ROBOT, STANDING, 0.1)
    expect(skua.walking).toBe(true)
    skua.dispose()
  })

  it('blows gas down from its feet as its thrusters lift it, and ahead of it from feet thrown forward as they slow it', () => {
    const now = { ms: 1000 }
    vi.spyOn(performance, 'now').mockImplementation(() => now.ms)
    const skua = new SkuaModel()
    // High over the ground, its legs hanging.
    run(skua, now, KIND_SKUA_ROBOT, 40, 1)
    expect(skua.jets(0)).toEqual([])
    const lifting = skua.jets(THRUST_LIFT)
    expect(lifting).toHaveLength(2)
    for (const jet of lifting) expect(jet.direction.toArray()).toEqual([0, -1, 0])
    const hung = lifting.map((jet) => jet.at.z)
    run(skua, now, KIND_SKUA_ROBOT, 40, 1, THRUST_BRAKE)
    const slowing = skua.jets(THRUST_BRAKE)
    expect(slowing).toHaveLength(2)
    slowing.forEach((jet, side) => {
      expect(jet.at.z).toBeLessThan(hung[side]! - 3)
      expect(jet.direction.z).toBeLessThan(-0.6)
      expect(jet.direction.y).toBeLessThan(0)
    })
    // The jet has no feet to fire.
    run(skua, now, KIND_SKUA, 40, 0.1, THRUST_BRAKE)
    expect(skua.jets(THRUST_BRAKE)).toEqual([])
    skua.dispose()
  })

  it('puts the robot’s cannon on its right forearm, out from where its body turns, turned and tipped with its guns', () => {
    const now = { ms: 1000 }
    vi.spyOn(performance, 'now').mockImplementation(() => now.ms)
    const skua = new SkuaModel()
    skua.setForm(KIND_SKUA_ROBOT, STANDING)
    skua.update([0, 0, 0], IDENTITY, 0, [1], { yaw: Math.PI / 2, pitch: 0, shots: 0, range: 0, heat: 0, flags: 0 })
    const middle = skua.barrel()
    SKUA_ARM_PIVOT.forEach((v, i) => expect(middle.origin.toArray()[i]).toBeCloseTo(v, 3))
    // Turned a quarter to the left, it points along -x, and it is ahead of the pivot.
    expect(middle.direction.x).toBeCloseTo(-1)
    const right = skua.barrel(1)
    expect(right.origin.z).toBeCloseTo(SKUA_ARM_PIVOT[2] - SKUA_ARM_X, 3)
    expect(right.origin.y).toBeCloseTo(SKUA_ARM_PIVOT[1] - SKUA_ARM_DROP, 3)
    // Its right arm follows: its elbow is drawn out to the side the barrel is.
    expect(skua.root.getObjectByName('pod_R')!.position.z).toBeLessThan(-1)
    skua.dispose()
  })

  it('is flown as a fighter and walked as a walker, and either seat is told how to fold', () => {
    const jet = kindView(KIND_SKUA).ride.seats[0]!
    const robot = kindView(KIND_SKUA_ROBOT).ride.seats[0]!
    expect([jet.role, jet.rig.name, robot.role, robot.rig.name]).toEqual(['fighter', 'aviator', 'walker', 'walker'])
    const stats = { ammo: null, reload: 1, range: 0, canSwitchSeat: false, jammed: false, heat: 0 }
    expect(seatHint('fighter', { ...stats, folds: true })).toContain('Y fold into the robot')
    expect(seatHint('walker', { ...stats, folds: true })).toContain('Y fold into the jet')
    expect(seatHint('walker', stats)).not.toContain('fold')
    const context = { canSwitch: false, winter: false, ammo: false }
    expect(touchButtons('fighter', { ...context, folds: true }).find((button) => button.id === 'fold')?.mask).toBe(BUTTON_FOLD)
    expect(touchButtons('fighter', context).some((button) => button.id === 'fold')).toBe(false)
    // No two of a pilot's buttons share a cell.
    for (const seat of ['fighter', 'walker'] as const) {
      const cells = touchButtons(seat, { ...context, folds: true }).map((button) => `${button.col},${button.row}`)
      expect(new Set(cells).size).toBe(cells.length)
    }
  })
})
