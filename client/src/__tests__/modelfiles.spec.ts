import { beforeAll, describe, expect, it } from 'vitest'
import { BACKPACK_MODEL, buildBackpack } from '@/render/backpack'
import { DRONE_MODEL, DroneModel } from '@/render/drone'
import { LOITER_MODEL, LoiterModel } from '@/render/loiter'
import { MISSILE_MODEL, MissileModel } from '@/render/missile'
import { MORTAR_MODEL, MortarModel } from '@/render/mortar'
import { PAK_MODEL, PakModel } from '@/render/pak'
import { PARCEL_MODEL, buildParcel } from '@/render/parcel'
import { RAFT_MODEL, RaftModel } from '@/render/raft'
import { SHIP_MODEL, ShipModel } from '@/render/ship'
import { SHIP_GUN_MODEL, ShipGunModel } from '@/render/shipgun'
import { SUBMARINE_MODEL, SubmarineModel } from '@/render/submarine'
import { readModels, triangleCount } from './helpers'

// The models built by `tools/vehicles/build_{drones,guns,raft,ship,submarine,prizes}.py`, each drawn from
// its file, which the Quest draws too.
beforeAll(() => readModels(BACKPACK_MODEL, DRONE_MODEL, LOITER_MODEL, MISSILE_MODEL, MORTAR_MODEL, PAK_MODEL, PARCEL_MODEL, RAFT_MODEL, SHIP_MODEL, SHIP_GUN_MODEL, SUBMARINE_MODEL))

describe('the models drawn from the files the Quest draws too', () => {
  it('each finds the parts it moves by name and draws something', () => {
    const models = [new DroneModel(1), new LoiterModel(1), new MissileModel(1), new MortarModel(1), new PakModel(1), new RaftModel(1), new ShipModel(1), new ShipGunModel(1), new SubmarineModel(1)]
    for (const model of models) {
      model.update([0, 0, 0], [0, 0, 0, 1], 0, [3], null)
      expect(triangleCount(model.root)).toBeGreaterThan(100)
      model.dispose()
    }
    expect(triangleCount(buildBackpack())).toBeGreaterThan(20)
    expect(triangleCount(buildParcel())).toBeGreaterThan(20)
  })

  it('runs the ship gun back on its carriage, its barrel with it', () => {
    let now = 1000
    const clock = performance.now
    performance.now = () => now
    const gun = new ShipGunModel(1)
    gun.update([0, 0, 0], [0, 0, 0, 1], 0, [3], null)
    const before = gun.barrel().origin.z
    gun.recoil()
    now += 120
    gun.update([0, 0, 0], [0, 0, 0, 1], 0, [3], null)
    expect(gun.barrel().origin.z - before).toBeGreaterThan(0.3)
    performance.now = clock
  })
})
