import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { beforeAll, describe, expect, it } from 'vitest'
import { boxOf, triangleCount } from './helpers'
import { seatHint } from '@/seathints'
import { touchButtons } from '@/touchbuttons'
import { AnvilModel, parseAnvilModel } from '@/render/anvil'
import { PlaneModel } from '@/render/plane'
import { ANVIL_GUN_CONVERGE, ANVIL_GUN_PIVOTS, ANVIL_POD_HALF, ANVIL_TORPEDOES, ANVIL_TURRET_LENGTH, ANVIL_TURRET_PIVOT } from '@/sim/consts'

const IDENTITY: [number, number, number, number] = [0, 0, 0, 1]

beforeAll(async () => {
  const bytes = readFileSync(resolve(process.cwd(), 'public/models/anvil.glb'))
  // A copy made here, so it is an ArrayBuffer of the realm the loader checks against.
  const copy = new Uint8Array(bytes.length)
  copy.set(bytes)
  await parseAnvilModel(copy.buffer)
})

describe('AnvilModel', () => {
  it('is drawn as a plane is, its two nose blasters on the game’s muzzles, toed in to cross ahead, and all its guns blasters', () => {
    const anvil = new AnvilModel(1)
    expect(anvil).toBeInstanceOf(PlaneModel)
    expect(anvil.blasters).toBe(true)
    anvil.update([0, 0, 0], IDENTITY, 0, [0])
    ANVIL_GUN_PIVOTS.forEach((pivot, round) => {
      const { origin } = anvil.forwardGun(round)
      pivot.forEach((v, i) => expect(origin.toArray()[i]).toBeCloseTo(v, 3))
    })
    const local = anvil.root.worldToLocal(anvil.gunsPoint())
    expect(local.x).toBeCloseTo(0, 3)
    expect(local.z).toBeCloseTo(ANVIL_GUN_PIVOTS[0][2] - ANVIL_GUN_CONVERGE, 3)
    for (const name of ['prop', 'elevator', 'rudder', 'bomb_1']) expect(anvil.root.getObjectByName(name), name).toBeFalsy()
    anvil.dispose()
  })

  it('turns its dome and lifts its barrels about the server’s pivot, and fires from the end of them', () => {
    const anvil = new AnvilModel(1)
    // Over its tail and lifted a little.
    anvil.update([0, 0, 0], IDENTITY, 0, [0, 5], { yaw: Math.PI, pitch: 0.3 } as never)
    const { origin, direction } = anvil.barrel()
    ANVIL_TURRET_PIVOT.forEach((v, i) => expect(origin.toArray()[i]).toBeCloseTo(v, 3))
    expect(direction.z).toBeCloseTo(Math.cos(0.3), 3)
    expect(direction.y).toBeCloseTo(Math.sin(0.3), 3)
    expect(anvil.muzzle().distanceTo(origin)).toBeCloseTo(ANVIL_TURRET_LENGTH, 3)
    anvil.dispose()
  })

  it('stays low-poly and stands on its nacelles where the physics does', () => {
    const anvil = new AnvilModel(1)
    expect(triangleCount(anvil.root)).toBeLessThan(2500)
    anvil.update([0, 0, 0], IDENTITY, 0, [0])
    expect(boxOf(anvil.root).min.y).toBeCloseTo(-ANVIL_POD_HALF[1] - 0.04, 1)
    anvil.dispose()
  })
})

describe('the Anvil as a kind', () => {
  it('tells its pilot of the torpedoes left, which the Ion’s never mentions, and gives them a touch button', () => {
    const stats = { ammo: null, reload: 1, range: 0, canSwitchSeat: false, jammed: false, heat: 0, bombs: 3 }
    expect(seatHint('fighter', { ...stats, rack: ANVIL_TORPEDOES })).toContain('Right mouse torpedo (3 left)')
    expect(seatHint('fighter', stats)).not.toMatch(/torpedo/i)
    const labels = (torpedoes: boolean) => touchButtons('fighter', { canSwitch: false, winter: false, ammo: false, torpedoes }).map((button) => button.label)
    expect(labels(true)).toContain('TORP')
    expect(labels(false)).not.toContain('TORP')
  })
})
