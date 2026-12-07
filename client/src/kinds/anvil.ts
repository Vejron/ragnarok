/** The Anvil: a two-seat space bomber, flown from its nose with blasters and torpedoes, and a gunner in a dome on its back. */

import { KIND_ANVIL } from '@/net/codec'
import { AnvilModel, loadAnvilModel } from '@/render/anvil'
import { PLANE_DISTANCE } from '@/render/scene'
import { ANVIL_SEAT_HEADS, ANVIL_TOP_SPEED, ANVIL_TORPEDOES, ANVIL_TURRET_PITCH_MAX, ANVIL_TURRET_PITCH_MIN } from '@/sim/consts'
import { ANVIL_ENGINES } from './engines'
import { PLAIN_CHOP, type VehicleKind } from './kind'

export const ANVIL: VehicleKind = {
  kind: KIND_ANVIL,
  model: (id) => new AnvilModel(id),
  load: loadAnvilModel,
  ride: {
    // Further back than the Ion, to take in its length and both nacelles.
    distance: PLANE_DISTANCE + 5,
    // Its blasters heat and jam rather than reload.
    reload: null,
    // The torpedoes left, as pips over the guns' heat.
    rack: ANVIL_TORPEDOES,
    seats: [
      { rig: { name: 'aviator' }, role: 'fighter', board: 'E: fly the Anvil', gauges: ['cockpit'], eye: ANVIL_SEAT_HEADS[0], enclosed: true },
      { rig: { name: 'gun', hull: [Math.PI, ANVIL_TURRET_PITCH_MIN, ANVIL_TURRET_PITCH_MAX] }, role: 'gunner', board: "E: man the Anvil's turret", gauges: ['cockpit'] },
    ],
  },
  sound: {
    chop: PLAIN_CHOP,
    // A deeper howl than the Ion's, rising as the throttle opens.
    engine: { name: 'ion', synth: ANVIL_ENGINES, idle: 700, redline: 2000, spin: 1, shifts: [0], top: ANVIL_TOP_SPEED, level: 0.7 },
  },
  // No wheels; the engines are in the nacelles, the reactor at the back of the spine.
  fx: { wheels: null, drivenFrom: null, exhaust: null, bay: [0, 0, 4.8] },
}
