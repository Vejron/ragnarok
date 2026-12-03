/** The police helicopter: a pilot, and a gunner on the machine gun in the open right-hand door. */

import { KIND_POLICE_HELI } from '@/net/codec'
import { PoliceHeliModel, loadPoliceHeliModel } from '@/render/policeheli'
import { POLICE_HELI_DISTANCE } from '@/render/scene'
import { POLICE_HELI_GUN_PITCH_MAX, POLICE_HELI_GUN_PITCH_MIN, POLICE_HELI_GUN_YAW_CENTRE, POLICE_HELI_GUN_YAW_LIMIT, TANK_MG_COOLDOWN_TICKS } from '@/sim/consts'
import { TURBOSHAFT } from './engines'
import type { VehicleKind } from './kind'

export const POLICE_HELI: VehicleKind = {
  kind: KIND_POLICE_HELI,
  model: () => new PoliceHeliModel(),
  load: loadPoliceHeliModel,
  ride: {
    distance: POLICE_HELI_DISTANCE,
    reload: TANK_MG_COOLDOWN_TICKS,
    // Its rotor is the widest of the helicopters', and blows the dust up further round it.
    downwash: { reach: 22, radius: 9 },
    seats: [
      { rig: { name: 'pilot' }, role: 'policePilot', board: 'E: fly the police helicopter', lever: true, gauges: ['rotor'], enclosed: true },
      // The gun swings round the right-hand side, out of the door; the door is open, so the gunner hears the world as it is.
      { rig: { name: 'gun', hull: [POLICE_HELI_GUN_YAW_LIMIT, POLICE_HELI_GUN_PITCH_MIN, POLICE_HELI_GUN_PITCH_MAX, POLICE_HELI_GUN_YAW_CENTRE] }, role: 'gunner', board: 'E: man the door gun', gauges: ['heat'] },
    ],
  },
  sound: {
    // Two long blades: a deeper, slower beat than the gunship's.
    chop: { type: 'lowpass', hz: 200 },
    engine: { name: 'rotor', synth: TURBOSHAFT, idle: 0, redline: 30000, spin: 2.4, shifts: [0], top: 55, level: 0.5 },
  },
  // No wheels: its rotor blows the dust up when it is low.
  fx: { wheels: null, drivenFrom: null, exhaust: null, bay: [0, 1.5, 1.4] },
}
