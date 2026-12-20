/**
 * The Skua, in its two forms: a one-seat jet flown as the Ion is, and the walking robot it folds into
 * on Y, which walks as the walker does and aims the cannon on its arms. Both are drawn by one
 * `SkuaModel`, which folds from one to the other when its kind changes.
 */

import { KIND_SKUA, KIND_SKUA_ROBOT } from '@/net/codec'
import { PLANE_DISTANCE, SKUA_ROBOT_DISTANCE } from '@/render/scene'
import { loadSkuaModel, SkuaModel } from '@/render/skua'
import { PBV_CANNON_COOLDOWN_TICKS, SKUA_SEAT_HEADS } from '@/sim/consts'
import { JEEP_WHEELS } from '@/sim/slip'
import { type VehicleKind } from './kind'

export const SKUA: VehicleKind = {
  kind: KIND_SKUA,
  model: (id) => new SkuaModel(id),
  load: loadSkuaModel,
  ride: {
    // Twice the triplane's length: further back to take in its wings.
    distance: PLANE_DISTANCE + 6,
    // Its cannon heat and jam rather than reload.
    reload: null,
    seats: [{ rig: { name: 'aviator' }, role: 'fighter', board: 'E: fly the Skua', gauges: ['cockpit', 'tubes'], eye: SKUA_SEAT_HEADS[0] }],
  },
  // No wheels; the engines are in the tail.
  fx: { wheels: null, drivenFrom: null, exhaust: null, bay: [0, -0.1, 2.4] },
}

export const SKUA_ROBOT: VehicleKind = {
  kind: KIND_SKUA_ROBOT,
  model: (id) => new SkuaModel(id),
  load: loadSkuaModel,
  ride: { distance: SKUA_ROBOT_DISTANCE, reload: PBV_CANNON_COOLDOWN_TICKS, seats: [{ rig: { name: 'walker' }, role: 'walker', board: 'E: pilot the Skua', gauges: ['air', 'heat', 'tubes'] }] },
  // No engine to hum: its feet are heard by the footfalls.
  // A car's wheel points, high under its pelvis, which only touch when it lies fallen. Its engines are in its pelvis.
  fx: { wheels: JEEP_WHEELS, drivenFrom: 0, exhaust: null, bay: [0, 0, 0.2] },
}
