import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { beforeAll, describe, expect, it } from 'vitest'
import { type Node, Vector3 } from '@ragnarok/engine'
import { AmvModel } from '@/render/amv'
import { parseCarModel } from '@/render/car'
import { AMV_MAX_STEER, AMV_AXLES_Z, AMV_GUN_PIVOT, AMV_RIDE_HEIGHT, AMV_TRACK_HALF, AMV_TRUNNION_AHEAD, AMV_TUBE_X, AMV_WHEEL_RADIUS } from '@/sim/consts'
import { AMV_STEER_SHARES } from '@/sim/slip'

const IDENTITY = [0, 0, 0, 1] as const
const named = (root: Node, name: string) => root.getObjectByName(name)!
const gun = (yaw: number, pitch: number, flags = 0) => ({ yaw, pitch, shots: 0, range: 0, heat: 0, flags })

beforeAll(async () => {
  const bytes = readFileSync(resolve(process.cwd(), 'public/models/amv.glb'))
  const copy = new Uint8Array(bytes.length)
  copy.set(bytes)
  await parseCarModel('amv', copy.buffer)
})

describe('the AMV', () => {
  it('stands on eight wheels where the physics has them, and steers the front two axles, the second less', () => {
    const amv = new AmvModel(1)
    amv.update([0, 0, 0], IDENTITY, 1)
    amv.root.updateMatrixWorld(true)
    const axles: [string, number][] = [['F', AMV_AXLES_Z[0]!], ['F2', AMV_AXLES_Z[1]!], ['R2', AMV_AXLES_Z[2]!], ['R', AMV_AXLES_Z[3]!]]
    for (const [axle, z] of axles) {
      for (const [side, x] of [['L', -AMV_TRACK_HALF], ['R', AMV_TRACK_HALF]] as const) {
        const tag = axle[0] + side + axle.slice(1)
        const at = named(amv.root, `wheel_${tag}`).getWorldPosition(new Vector3())
        expect(at.x).toBeCloseTo(x, 3)
        expect(at.z).toBeCloseTo(z, 3)
        expect(at.y - AMV_WHEEL_RADIUS).toBeCloseTo(-AMV_RIDE_HEIGHT, 3)
        const turned = named(amv.root, `pivot_${tag}`).rotation.y
        expect(turned).toBeCloseTo(axle === 'F' ? -AMV_MAX_STEER : axle === 'F2' ? -AMV_MAX_STEER * AMV_STEER_SHARES[1]! : 0)
      }
    }
    amv.dispose()
  })

  it('points its tubes where the server aims them, and fires them in turn from either side of trunnions that go round with the turret', () => {
    const amv = new AmvModel(1)
    amv.update([0, 0, 0], IDENTITY, 0, [0, 0, 0], gun(0, 0))
    const [x, y, z] = [AMV_GUN_PIVOT[0], AMV_GUN_PIVOT[1], AMV_GUN_PIVOT[2] - AMV_TRUNNION_AHEAD]
    const near = (at: Vector3, to: readonly number[]) => at.toArray().forEach((v, i) => expect(v).toBeCloseTo(to[i]!, 3))
    near(amv.barrel().origin, [x, y, z])
    near(amv.barrel(-1).origin, [x - AMV_TUBE_X, y, z])
    const [yaw, pitch] = [2.0, 1.1]
    amv.update([0, 0, 0], IDENTITY, 0, [0, 0, 0], gun(yaw, pitch))
    const { origin, direction } = amv.barrel()
    near(origin, [x - AMV_TRUNNION_AHEAD * Math.sin(yaw), y, AMV_GUN_PIVOT[2] - AMV_TRUNNION_AHEAD * Math.cos(yaw)])
    expect(direction.x).toBeCloseTo(-Math.sin(yaw) * Math.cos(pitch))
    expect(direction.y).toBeCloseTo(Math.sin(pitch))
    expect(direction.z).toBeCloseTo(-Math.cos(yaw) * Math.cos(pitch))
    amv.dispose()
  })
})
