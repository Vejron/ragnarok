import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { beforeAll, describe, expect, it } from 'vitest'
import { boxOf } from './helpers'
import { parsePbvModel, PbvModel } from '@/render/pbv'
import { PBV_BARREL_LENGTH, PBV_TURRET_PIVOT } from '@/sim/consts'

const IDENTITY: [number, number, number, number] = [0, 0, 0, 1]

beforeAll(async () => {
  const bytes = readFileSync(resolve(process.cwd(), 'public/models/pbv.glb'))
  const copy = new Uint8Array(bytes.length)
  copy.set(bytes)
  await parsePbvModel(copy.buffer)
})

const named = (pbv: PbvModel, name: string) => pbv.root.getObjectByName(name)!

describe('PbvModel', () => {
  it('points the barrel where the turret says, out to the gun’s length', () => {
    const pbv = new PbvModel(1)
    pbv.update([10, 2, 5], IDENTITY, 0, [0, 0, 0, 0], { yaw: 0, pitch: 0, shots: 0, range: 0, heat: 0, flags: 0 })
    const level = pbv.barrel()
    expect(level.direction.z).toBeCloseTo(-1, 3)
    expect(level.origin.y).toBeCloseTo(2 + PBV_TURRET_PIVOT[1], 3)
    expect(boxOf(named(pbv, 'gun')).min.z).toBeCloseTo(5 + PBV_TURRET_PIVOT[2] - PBV_BARREL_LENGTH, 1)

    pbv.update([10, 2, 5], IDENTITY, 0, [0, 0, 0, 0], { yaw: Math.PI / 2, pitch: 0.6, shots: 0, range: 0, heat: 0, flags: 0 })
    const turned = pbv.barrel().direction
    expect(turned.x).toBeLessThan(-0.7)
    expect(turned.y).toBeCloseTo(Math.sin(0.6), 3)
    pbv.dispose()
  })
})
