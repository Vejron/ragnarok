/**
 * The Bv 206: a tracked military ambulance of two cars with a joint between them, which it steers by
 * bending. A driver and a medic sit in the front car, and four more in the ward in the rear one. It
 * floats, and paddles across open water on its tracks (`Spec::swim`, in the sim).
 */

import { KIND_BV206 } from '@/net/codec'
import { Bv206Model, loadBv206Model } from '@/render/bv206'
import { BV206_DISTANCE } from '@/render/scene'
import type { SeatView } from '@/seats'
import { BV206_HALF_EXTENTS, BV206_JOINT, BV206_TRACK_HALF } from '@/sim/consts'
import { BV206_TRACKS } from '@/sim/slip'
import { DRIVE, type VehicleKind } from './kind'

/** Has nothing to aim, so they look round the whole vehicle as its driver does, or out of its windows in first person. */
const RIDER: SeatView = { rig: DRIVE, role: 'rider', board: 'E: ride along' }
/** In the ward: boarded from the rear car, and got in and out of by its back door. */
const WARD: SeatView = { ...RIDER, board: 'E: ride in the back' }

export const BV206: VehicleKind = {
  kind: KIND_BV206,
  model: (id) => new Bv206Model(id),
  load: loadBv206Model,
  ride: {
    distance: BV206_DISTANCE,
    reload: null,
    seats: [
      { rig: DRIVE, role: 'driver', board: 'E: drive the Bv 206', chase: true, gauges: ['boost'] },
      RIDER,
      WARD,
      WARD,
      WARD,
      WARD,
    ],
  },
  // Each car has the same tracks, and leaves its own marks (`VehicleFx`).
  fx: {
    wheels: BV206_TRACKS,
    drivenFrom: 0,
    exhaust: 'pipe',
    // The engine is in the nose, beside the driver.
    bay: [0, 0.3, -BV206_HALF_EXTENTS[2]],
    roost: { at: [[-BV206_TRACK_HALF, BV206_JOINT[2]], [BV206_TRACK_HALF, BV206_JOINT[2]]], accel: [0.5, 3], width: 0.3, up: 3, power: 0.8 },
  },
}
