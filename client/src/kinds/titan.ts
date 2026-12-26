/** The Titan: one seat in its head, whose pilot walks it, moves its fists, fires the rotary cannon beside its right forearm and the missiles in the pods over its shoulders. */

import { KIND_TITAN } from '@/net/codec'
import { TITAN_DISTANCE } from '@/render/scene'
import { loadTitanModel, TitanModel } from '@/render/titan'
import { TITAN_GUN_COOLDOWN, TITAN_TUBES } from '@/sim/consts'
import { JEEP_WHEELS } from '@/sim/slip'
import { type VehicleKind } from './kind'

export const TITAN: VehicleKind = {
  kind: KIND_TITAN,
  model: (id) => new TitanModel(id),
  load: loadTitanModel,
  ride: { distance: TITAN_DISTANCE, reload: TITAN_GUN_COOLDOWN, rack: TITAN_TUBES, seats: [{ rig: { name: 'titan' }, role: 'titan', board: 'E: pilot the Titan', gauges: ['air', 'heat', 'tubes'] }] },
  // No engine to hum: its feet are heard by the footfalls.
  // A car's wheel points, far up under its torso, which only touch when it lies fallen. Its reactor is in its chest, behind the light.
  fx: { wheels: JEEP_WHEELS, drivenFrom: 0, exhaust: null, bay: [0, 6, -6] },
}
