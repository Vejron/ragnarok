/** The helicopter: a pilot with rocket pods, and one other aboard beside them. */

import { KIND_HELI } from '@/net/codec'
import { HeliModel, loadHeliModel } from '@/render/heli'
import { HELI_DISTANCE } from '@/render/scene'
import { HELI_ROTOR_RADIUS, HELI_SEAT_HEADS } from '@/sim/consts'
import type { SeatView } from '@/seats'
import { DRIVE, type VehicleKind } from './kind'

/**
 * The other aboard has nothing to aim, so they look round the whole helicopter as a driver does, rather
 * than over their own shoulder from inside its cabin.
 */
const RIDER: SeatView = { rig: DRIVE, role: 'rider', board: 'E: ride along' }

export const HELI: VehicleKind = {
  kind: KIND_HELI,
  model: () => new HeliModel(),
  load: loadHeliModel,
  ride: {
    distance: HELI_DISTANCE,
    // Only the pilot fires, and the rockets have no reload to show.
    reload: null,
    downwash: { reach: 18, radius: HELI_ROTOR_RADIUS },
    seats: [{ rig: { name: 'pilot' }, role: 'pilot', board: 'E: fly', eye: HELI_SEAT_HEADS[0], lever: true, gauges: ['rotor'] }, RIDER],
  },
  // No wheels: its rotor blows the dust up when it is low.
  fx: { wheels: null, drivenFrom: null, exhaust: null, bay: [0, 0.9, 1.0] },
}
