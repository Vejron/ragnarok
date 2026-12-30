import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { beforeAll, describe, expect, it } from 'vitest'
import { boxOf, drawnTriangleCount } from './helpers'
import { parseStrvModel, StrvModel } from '@/render/strvs'
import { STRV_BARREL_LENGTH, STRV_GUN_PIVOT } from '@/sim/consts'

const IDENTITY: [number, number, number, number] = [0, 0, 0, 1]

beforeAll(async () => {
  const bytes = readFileSync(resolve(process.cwd(), 'public/models/strvs.glb'))
  const copy = new Uint8Array(bytes.length)
  copy.set(bytes)
  await parseStrvModel(copy.buffer)
})

const named = (tank: StrvModel, name: string) => tank.root.getObjectByName(name)!

describe('StrvModel', () => {
  it('nods the gun with the pitch and never turns it sideways', () => {
    const tank = new StrvModel(1)
    tank.update([0, 1, 0], IDENTITY, 0, [0], { yaw: 1.2, pitch: 0.25, shots: 0, range: 0, heat: 0, flags: 0 })
    const { origin, direction } = tank.barrel()
    expect(origin.y).toBeCloseTo(1 + STRV_GUN_PIVOT[1], 3)
    expect(direction.y).toBeCloseTo(Math.sin(0.25), 3)
    // A turret yaw from the wire is ignored: the gun is fixed in the hull.
    expect(direction.x).toBeCloseTo(0, 3)
    const bounds = boxOf(named(tank, 'gun'))
    expect(bounds.min.z).toBeLessThan(STRV_GUN_PIVOT[2] - STRV_BARREL_LENGTH * 0.9 * Math.cos(0.25))
    tank.dispose()
  })

  it('stays low-poly', () => {
    const tank = new StrvModel(1)
    expect(drawnTriangleCount(tank.root)).toBeLessThan(5200)
    tank.dispose()
  })
})
