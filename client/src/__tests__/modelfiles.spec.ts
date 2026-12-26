import { beforeAll, describe, expect, it } from 'vitest'
import { BACKPACK_MODEL, buildBackpack } from '@/render/backpack'
import { DRONE_MODEL, DroneModel } from '@/render/drone'
import { LOITER_MODEL, LoiterModel } from '@/render/loiter'
import { GMLRS_MODEL, MISSILE_MODEL, MissileModel } from '@/render/missile'
import { MORTAR_MODEL, MortarModel } from '@/render/mortar'
import { PAK_MODEL, PakModel } from '@/render/pak'
import { PARCEL_MODEL, buildParcel } from '@/render/parcel'
import { RAFT_MODEL, RaftModel } from '@/render/raft'
import { SUBMARINE_MODEL, SubmarineModel } from '@/render/submarine'
import { readModels, triangleCount } from './helpers'

// The models built by `tools/vehicles/build_{drones,guns,raft,submarine,prizes}.py`, each drawn from
// its file, which the Quest draws too.
beforeAll(() => readModels(BACKPACK_MODEL, DRONE_MODEL, GMLRS_MODEL, LOITER_MODEL, MISSILE_MODEL, MORTAR_MODEL, PAK_MODEL, PARCEL_MODEL, RAFT_MODEL, SUBMARINE_MODEL))

describe('the models drawn from the files the Quest draws too', () => {
  it('each finds the parts it moves by name and draws something', () => {
    const models = [new DroneModel(1), new LoiterModel(1), new MissileModel(1), new MissileModel(1, GMLRS_MODEL), new MortarModel(1), new PakModel(1), new RaftModel(1), new SubmarineModel(1)]
    for (const model of models) {
      model.update([0, 0, 0], [0, 0, 0, 1], 0, [3], null)
      expect(triangleCount(model.root)).toBeGreaterThan(100)
      model.dispose()
    }
    expect(triangleCount(buildBackpack())).toBeGreaterThan(20)
    expect(triangleCount(buildParcel())).toBeGreaterThan(20)
  })
})
