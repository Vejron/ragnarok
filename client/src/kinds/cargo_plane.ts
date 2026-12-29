/** The transport plane: a pilot, two who ride along beside and behind them, and four riflemen, over a hold that drops a Strf 90 and a PBV 302 (GAME-MODES.md#the-air-drop). */

import { KIND_CARGO_PLANE } from '@/net/codec'
import { CargoPlaneModel, loadCargoPlaneModel } from '@/render/cargoplane'
import { PLANE_DISTANCE } from '@/render/scene'
import { CARGO_PLANE_SEATS, CARGO_PLANE_STALL_SPEED } from '@/sim/consts'
import { CARGO_PLANE_WHEELS } from '@/sim/slip'
import { vehicleDef } from '@/sim/vehicles'
import { RIDE_ALONG, type VehicleKind } from './kind'

export const CARGO_PLANE: VehicleKind = {
  kind: KIND_CARGO_PLANE,
  model: (id) => new CargoPlaneModel(id),
  load: loadCargoPlaneModel,
  ride: {
    // Far enough back to take in both wings and the ramp.
    distance: PLANE_DISTANCE + 18,
    reload: null,
    rack: 0,
    stall: CARGO_PLANE_STALL_SPEED,
    seats: [
      { rig: { name: 'aviator' }, role: 'aviator', board: 'E: fly the transport plane', gauges: ['cockpit'], eye: vehicleDef(KIND_CARGO_PLANE).seatHeads[0]! },
      ...Array.from({ length: CARGO_PLANE_SEATS - 1 }, () => RIDE_ALONG),
    ],
  },
  // A hurt one smokes from the engine on its left.
  fx: { wheels: CARGO_PLANE_WHEELS, drivenFrom: null, exhaust: 'pipe', bay: [-5.25, 1.3, -1.8] },
}
