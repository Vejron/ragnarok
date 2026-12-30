/**
 * The Pbv 302: a driver, a gunner on the turret's 20 mm automatic cannon, and two troops sealed in the
 * back. It floats, and paddles across open water on its tracks (`Spec::swim`, in the sim).
 */

import { KIND_PBV } from '@/net/codec'
import { PBV_DISTANCE } from '@/render/scene'
import { loadPbvModel, PbvModel } from '@/render/pbv'
import { GUNNER_UP, TANK_AIM_BACK, PBV_BARREL_MAX, PBV_BARREL_MIN, PBV_CANNON_COOLDOWN_TICKS, PBV_HALF_EXTENTS, PBV_TRACK_HALF } from '@/sim/consts'
import { PBV_TRACKS } from '@/sim/slip'
import type { SeatView } from '@/seats'
import { DRIVE, type VehicleKind } from './kind'

/** A troop in the back: sealed in, sees out from behind the hull, and gets out by the rear doors. */
const TROOP: SeatView = { rig: { name: 'passenger' }, role: 'passenger', board: 'E: ride in the back' }

export const PBV: VehicleKind = {
  kind: KIND_PBV,
  model: (id) => new PbvModel(id),
  load: loadPbvModel,
  ride: {
    distance: PBV_DISTANCE,
    reload: PBV_CANNON_COOLDOWN_TICKS,
    seats: [
      { rig: DRIVE, role: 'driver', board: 'E: drive the Pbv 302', chase: true, standIn: 1, gauges: ['boost'] },
      // The turret turns all the way round; the gauge shows the barrel's heat.
      { rig: { name: 'gun', hull: [Math.PI, PBV_BARREL_MIN, PBV_BARREL_MAX], eye: [TANK_AIM_BACK, GUNNER_UP] }, role: 'gunner', board: 'E: man the cannon', sight: true, gauges: ['heat'] },
      TROOP,
      TROOP,
    ],
  },
  // A diesel a little lower than the Strf 90's.
  fx: {
    wheels: PBV_TRACKS,
    drivenFrom: 0,
    exhaust: 'pipe',
    // The engine is under the roof's grilles behind the driver.
    bay: [0, 0.7, -0.25],
    roost: { at: [[-PBV_TRACK_HALF, PBV_HALF_EXTENTS[2] + 0.1], [PBV_TRACK_HALF, PBV_HALF_EXTENTS[2] + 0.1]], accel: [0.5, 3], width: 0.3, up: 3.5, power: 1 },
  },
}
