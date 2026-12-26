import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { beforeAll, describe, expect, it } from 'vitest'
import { Mesh } from '@ragnarok/engine'
import { HueyModel, parseHueyModel } from '@/render/huey'
import { RotorModel } from '@/render/rotor'
import { HUEY_GUN_LENGTH, HUEY_GUN_PIVOT, HUEY_GUN_YAW_CENTRE, HUEY_GUN_YAW_LIMIT, HUEY_LAMP, HUEY_ROTOR_HUB, HUEY_SEAT_HEADS, HUEY_TAIL_HUB } from '@/sim/consts'

const IDENTITY: [number, number, number, number] = [0, 0, 0, 1]
const turret = (yaw: number, pitch: number) => ({ yaw, pitch, shots: 0, range: 0, heat: 0, flags: 0 })

beforeAll(async () => {
  const bytes = readFileSync(resolve(process.cwd(), 'public/models/huey.glb'))
  // A copy made here, so it is an ArrayBuffer of the realm the loader checks against.
  const copy = new Uint8Array(bytes.length)
  copy.set(bytes)
  await parseHueyModel(copy.buffer)
})

describe('HueyModel', () => {
  it('is drawn in at most 5,000 triangles, all told', () => {
    const model = new HueyModel()
    let triangles = 0
    model.root.traverse((node) => {
      if (node instanceof Mesh) triangles += (node.geometry.indices?.length ?? node.geometry.positions.length / 3) / 3
    })
    expect(triangles).toBeGreaterThan(3000)
    expect(triangles).toBeLessThanOrEqual(5000)
    model.dispose()
  })

  it('has its rotors on the hubs the game has them on and is a helicopter', () => {
    const model = new HueyModel()
    expect(model).toBeInstanceOf(RotorModel)
    for (const [name, at] of [['rotor', HUEY_ROTOR_HUB], ['tail_rotor', HUEY_TAIL_HUB]] as const) {
      const node = model.root.getObjectByName(name)!
      at.forEach((v, i) => expect(node.position.toArray()[i], name).toBeCloseTo(v, 3))
    }
    model.dispose()
  })

  it('marks each seat where the server puts its occupant\'s head', () => {
    const model = new HueyModel()
    HUEY_SEAT_HEADS.forEach((head, seat) => {
      const marker = model.root.getObjectByName(`seat_${seat}`)!.position.toArray()
      head.forEach((v, i) => expect(marker[i], `seat ${seat}`).toBeCloseTo(v, 3))
    })
    model.dispose()
  })

  it('points the gun out of the right-hand door before it is told anything, and where the server aims it after', () => {
    const model = new HueyModel()
    model.update([0, 0, 0], IDENTITY, 0, [0, 0])
    expect(model.barrel().direction.x).toBeGreaterThan(0.99)
    // Swung forward to the end of its arc and dipped: along the nose (-z), out to the right (+x) and down.
    const yaw = HUEY_GUN_YAW_CENTRE + HUEY_GUN_YAW_LIMIT
    model.update([0, 0, 0], IDENTITY, 0, [0, 7], turret(yaw, -0.5))
    const { origin, direction } = model.barrel()
    expect(direction.x).toBeCloseTo(-Math.sin(yaw) * Math.cos(-0.5), 3)
    expect(direction.y).toBeCloseTo(Math.sin(-0.5), 3)
    expect(direction.z).toBeCloseTo(-Math.cos(yaw) * Math.cos(-0.5), 3)
    HUEY_GUN_PIVOT.forEach((v, i) => expect(origin.toArray()[i]).toBeCloseTo(v, 3))
    expect(model.muzzle().distanceTo(origin)).toBeCloseTo(HUEY_GUN_LENGTH, 3)
    model.dispose()
  })

  it('shines its searchlight from under the nose, ahead and down', () => {
    const model = new HueyModel()
    model.update([0, 20, 0], IDENTITY, 0, [1, 0])
    const { at, direction } = model.searchlight()
    expect(at.z).toBeLessThan(HUEY_LAMP[2])
    expect(at.y).toBeCloseTo(20 + HUEY_LAMP[1], 3)
    expect(direction.z).toBeLessThan(-0.9)
    expect(direction.y).toBeLessThan(-0.1)
    model.dispose()
  })
})
