/** The Ion: a one-seat space fighter, flown from its ball cockpit with green blasters at its four wing points. */

import { KIND_ION } from '@/net/codec'
import { IonModel, loadIonModel } from '@/render/ion'
import { PLANE_DISTANCE } from '@/render/scene'
import { ION_SEAT_HEADS, ION_TOP_SPEED } from '@/sim/consts'
import { ION_ENGINES } from './engines'
import { PLAIN_CHOP, type VehicleKind } from './kind'

export const ION: VehicleKind = {
  kind: KIND_ION,
  model: (id) => new IonModel(id),
  load: loadIonModel,
  ride: {
    // As wide as the triplane, and a little further back to take in both wings.
    distance: PLANE_DISTANCE + 1,
    // Its blasters heat and jam rather than reload.
    reload: null,
    seats: [{ rig: { name: 'aviator' }, role: 'fighter', board: 'E: fly the Ion', gauges: ['cockpit'], eye: ION_SEAT_HEADS[0], enclosed: true }],
  },
  sound: {
    chop: PLAIN_CHOP,
    // The howl idles low while it hovers and screams as the throttle opens and it gathers speed.
    engine: { name: 'ion', synth: ION_ENGINES, idle: 900, redline: 2600, spin: 1, shifts: [0], top: ION_TOP_SPEED, level: 0.6 },
  },
  // No wheels; the engines are at the back of the ball.
  fx: { wheels: null, drivenFrom: null, exhaust: null, bay: [0, 0, 0.6] },
}
