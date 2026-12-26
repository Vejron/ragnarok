/** The Huey: a pilot, a gunner on the machine gun in the open right-hand door, and four passengers. */

import { KIND_HUEY } from '@/net/codec'
import { HueyModel, loadHueyModel } from '@/render/huey'
import { HUEY_DISTANCE } from '@/render/scene'
import { HUEY_GUN_PITCH_MAX, HUEY_GUN_PITCH_MIN, HUEY_GUN_YAW_CENTRE, HUEY_GUN_YAW_LIMIT, TANK_MG_COOLDOWN_TICKS } from '@/sim/consts'
import type { SeatView } from '@/seats'
import { DRIVE, type VehicleKind } from './kind'

/** A passenger has nothing to aim, so they look round the whole helicopter, as in the air ambulance. */
const RIDER: SeatView = { rig: DRIVE, role: 'rider', board: 'E: ride along' }

export const HUEY: VehicleKind = {
  kind: KIND_HUEY,
  model: () => new HueyModel(),
  load: loadHueyModel,
  ride: {
    distance: HUEY_DISTANCE,
    reload: TANK_MG_COOLDOWN_TICKS,
    // Its rotor is the widest of the helicopters', and blows the dust up further round it.
    downwash: { reach: 22, radius: 9 },
    seats: [
      { rig: { name: 'pilot' }, role: 'airPilot', board: 'E: fly the Huey', lever: true, gauges: ['rotor'] },
      // The gun swings round the right-hand side, out of the door; the door is open, so the gunner hears the world as it is.
      { rig: { name: 'gun', hull: [HUEY_GUN_YAW_LIMIT, HUEY_GUN_PITCH_MIN, HUEY_GUN_PITCH_MAX, HUEY_GUN_YAW_CENTRE] }, role: 'gunner', board: 'E: man the door gun', gauges: ['heat'] },
      RIDER,
      RIDER,
      RIDER,
      RIDER,
    ],
  },
  // No wheels: its rotor blows the dust up when it is low.
  fx: { wheels: null, drivenFrom: null, exhaust: null, bay: [0, 1.5, 2.4] },
}
