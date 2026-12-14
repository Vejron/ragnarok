/** The air ambulance: an unarmed helicopter's pilot and three passengers. */

import { KIND_AIR_AMBULANCE } from '@/net/codec'
import { AirAmbulanceModel, loadAirAmbulanceModel } from '@/render/airambulance'
import { AIR_AMBULANCE_DISTANCE } from '@/render/scene'
import type { SeatView } from '@/seats'
import { DRIVE, type VehicleKind } from './kind'

/**
 * A passenger has nothing to aim, so they look round the whole helicopter as a driver does, rather
 * than over their own shoulder from inside its cabin.
 */
const RIDER: SeatView = { rig: DRIVE, role: 'rider', board: 'E: ride along' }

export const AIR_AMBULANCE: VehicleKind = {
  kind: KIND_AIR_AMBULANCE,
  model: () => new AirAmbulanceModel(),
  load: loadAirAmbulanceModel,
  ride: {
    distance: AIR_AMBULANCE_DISTANCE,
    // Nothing aboard fires, so there is no reload to show.
    reload: null,
    downwash: { reach: 20, radius: 7.5 },
    seats: [{ rig: { name: 'pilot' }, role: 'airPilot', board: 'E: fly the air ambulance', lever: true, gauges: ['rotor'] }, RIDER, RIDER, RIDER],
  },
  // No wheels: its rotor blows the dust up when it is low.
  fx: { wheels: null, drivenFrom: null, exhaust: null, bay: [0, 1.6, 1.1] },
}
