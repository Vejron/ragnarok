import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { Mesh } from '@ragnarok/engine'
import { beforeAll, describe, expect, it } from 'vitest'
import { boxOf, drawnTriangleCount } from './helpers'
import { FAR_WHEELS } from '@/render/looks'
import { kindView } from '@/kinds'
import { KIND_STRV122 } from '@/net/codec'
import { parseStrv122Model, Strv122Model } from '@/render/strv122'
import { STRV122_BARREL_LENGTH, STRV122_HALF_EXTENTS, STRV122_MG_AT, STRV122_RIDE_HEIGHT, STRV122_SEATS, STRV122_TURRET_PIVOT } from '@/sim/consts'
import { vehicleDef } from '@/sim/vehicles'

const IDENTITY: [number, number, number, number] = [0, 0, 0, 1]

beforeAll(async () => {
  const bytes = readFileSync(resolve(process.cwd(), 'public/models/strv122.glb'))
  const copy = new Uint8Array(bytes.length)
  copy.set(bytes)
  await parseStrv122Model(copy.buffer)
})

const named = (tank: Strv122Model, name: string) => tank.root.getObjectByName(name)!

describe('Strv122Model', () => {
  it('has seven road wheels, a sprocket and an idler a side, and a turret on the game’s ring', () => {
    const tank = new Strv122Model(1)
    for (const side of ['L', 'R']) for (let n = 0; n < 9; n++) expect(named(tank, `wheel_${side}_${n}`)).toBeTruthy()
    const turret = named(tank, 'turret')
    STRV122_TURRET_PIVOT.forEach((v, i) => expect(turret.position.toArray()[i]).toBeCloseTo(v, 4))
    expect(named(tank, 'gun').parent).toBe(turret)
    expect(named(tank, 'mg').parent).toBe(turret)
    STRV122_MG_AT.forEach((v, i) => expect(named(tank, 'mg').position.toArray()[i]).toBeCloseTo(v, 4))
    tank.dispose()
  })

  it('is the real tank’s size: 3.54 m wide over the skirts, and the ground where the physics puts it', () => {
    const tank = new Strv122Model(1)
    tank.update([0, 0, 0], IDENTITY, 0, [0, 0, 0, 0], { yaw: 0, pitch: 0, shots: 0, range: 0, heat: 0, flags: 0 })
    const hull = boxOf(named(tank, 'hull'))
    expect(hull.max.x - hull.min.x).toBeCloseTo(2 * STRV122_HALF_EXTENTS[0], 1)
    // It stands on its tracks, which are parts of their own.
    const ground = Math.min(hull.min.y, boxOf(named(tank, 'track_L')).min.y, boxOf(named(tank, 'track_R')).min.y)
    expect(ground).toBeCloseTo(-STRV122_RIDE_HEIGHT, 1)
    tank.dispose()
  })

  it('stays low-poly, and from far off draws its wheels plain for thousands fewer triangles', () => {
    // Most of it is its running gear: the road wheels, sprockets and idlers are round and detailed for a close look.
    const tank = new Strv122Model(1)
    const near = drawnTriangleCount(tank.root)
    expect(near).toBeLessThan(13500)
    tank.setDistance(FAR_WHEELS + 1)
    expect(drawnTriangleCount(tank.root)).toBeLessThan(near - 5000)
    tank.setDistance(FAR_WHEELS - 1)
    expect(drawnTriangleCount(tank.root)).toBe(near)
    tank.dispose()
  })

  it('points the barrel where the turret says, out to the gun’s length', () => {
    const tank = new Strv122Model(1)
    tank.update([10, 2, 5], IDENTITY, 0, [0, 0, 0, 0], { yaw: 0, pitch: 0, shots: 0, range: 0, heat: 0, flags: 0 })
    const level = tank.barrel()
    expect(level.direction.z).toBeCloseTo(-1, 3)
    expect(level.origin.y).toBeCloseTo(2 + STRV122_TURRET_PIVOT[1], 3)
    expect(boxOf(named(tank, 'gun')).min.z).toBeCloseTo(5 + STRV122_TURRET_PIVOT[2] - STRV122_BARREL_LENGTH, 1)

    tank.update([10, 2, 5], IDENTITY, 0, [0, 0, 0, 0], { yaw: Math.PI / 2, pitch: 0.4, shots: 0, range: 0, heat: 0, flags: 0 })
    const turned = tank.barrel().direction
    expect(turned.x).toBeLessThan(-0.7)
    expect(turned.y).toBeCloseTo(Math.sin(0.4), 3)
    tank.dispose()
  })

  it('turns the roof gun on its pintle', () => {
    const tank = new Strv122Model(1)
    tank.update([0, 1, 0], IDENTITY, 0, [0, 0, 0, 0], { yaw: 0, pitch: 0, shots: 0, range: 0, heat: 0, flags: 0 })
    tank.setPintle({ yaw: 1, pitch: 0.3, shots: 0, heat: 0, flags: 0 })
    const aim = tank.pintleBarrel()!.direction
    expect(aim.x).toBeLessThan(-0.5)
    expect(aim.y).toBeGreaterThan(0.2)
    tank.dispose()
  })

  it('shows the driver and the gunner; the commander is drawn as a soldier', () => {
    const tank = new Strv122Model(1)
    const shown = () => {
      let count = 0
      tank.root.traverse((node) => {
        if (node instanceof Mesh && node.userData.head && node.visible) count++
      })
      return count
    }
    tank.update([0, 1, 0], IDENTITY, 0, [0, 0, 0, 0])
    expect(shown()).toBe(0)
    tank.update([0, 1, 0], IDENTITY, 0, [5, 6, 7, 0])
    expect(shown()).toBe(2)
    tank.dispose()
  })
})

describe('the Strv 122 as a kind', () => {
  it('seats a driver, a gunner with the round gauge and a commander on the roof gun', () => {
    const { seats } = kindView(KIND_STRV122).ride
    expect(seats).toHaveLength(STRV122_SEATS)
    expect(seats.map((seat) => seat.role)).toEqual(['driver', 'gunner', 'roofgunner'])
    expect(seats[1]!.gauges).toEqual(['ammo'])
    expect(vehicleDef(KIND_STRV122).crew).toBe('sealed')
  })
})
