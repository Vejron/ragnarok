import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { Mesh } from '@ragnarok/engine'
import { beforeAll, describe, expect, it } from 'vitest'
import { boxOf, drawnTriangleCount } from './helpers'
import { FAR_WHEELS } from '@/render/looks'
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
  it('has four road wheels, a sprocket and an idler a side, a gun on the trunnion and no turret', () => {
    const tank = new StrvModel(1)
    for (const side of ['L', 'R']) for (let n = 0; n < 6; n++) expect(named(tank, `wheel_${side}_${n}`)).toBeTruthy()
    expect(tank.root.getObjectByName('turret')).toBeUndefined()
    const gun = named(tank, 'gun')
    STRV_GUN_PIVOT.forEach((v, i) => expect(gun.position.toArray()[i]).toBeCloseTo(v, 4))
    expect(tank.turretOn).toBe(false)
    // The sprocket drives from the front, ahead of the first road wheel, and the idler is at the back.
    expect(named(tank, 'wheel_L_4').position.z).toBeLessThan(named(tank, 'wheel_L_0').position.z)
    expect(named(tank, 'wheel_L_5').position.z).toBeGreaterThan(named(tank, 'wheel_L_3').position.z)
    tank.dispose()
  })

  it('stays low-poly, and from far off draws its wheels plain for under half of it', () => {
    // Most of it is its running gear: the road wheels, sprockets and idlers are round and detailed for a close look.
    const tank = new StrvModel(1)
    const near = drawnTriangleCount(tank.root)
    expect(near).toBeLessThan(8000)
    tank.setDistance(FAR_WHEELS + 1)
    expect(drawnTriangleCount(tank.root)).toBeLessThan(near / 2)
    tank.setDistance(FAR_WHEELS - 1)
    expect(drawnTriangleCount(tank.root)).toBe(near)
    tank.dispose()
  })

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

  it('shows the driver only', () => {
    const tank = new StrvModel(1)
    const heads = () => tank.root.children.filter((c) => c instanceof Mesh && c.visible).length
    tank.update([0, 1, 0], IDENTITY, 0, [0])
    expect(heads()).toBe(0)
    tank.update([0, 1, 0], IDENTITY, 0, [5])
    expect(heads()).toBe(1)
    tank.dispose()
  })
})
