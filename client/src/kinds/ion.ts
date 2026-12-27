/** The Ion: a one-seat space fighter, flown from its ball cockpit with green blasters at its four wing points. */

import { KIND_ION } from '@/net/codec'
import { IonModel, loadIonModel } from '@/render/ion'
import { PLANE_DISTANCE } from '@/render/scene'
import { ION_SEAT_HEADS } from '@/sim/consts'
import { type VehicleKind } from './kind'

export const ION: VehicleKind = {
  kind: KIND_ION,
  model: (id) => new IonModel(id),
  load: loadIonModel,
  ride: {
    // Its wings stand taller than the Camel's: a little further back to take in both.
    distance: PLANE_DISTANCE + 1,
    // Its blasters heat and jam rather than reload.
    reload: null,
    seats: [{ rig: { name: 'aviator' }, role: 'fighter', board: 'E: fly the Ion', gauges: ['cockpit'], eye: ION_SEAT_HEADS[0] }],
  },
  // No wheels; the engines are at the back of the ball.
  fx: { wheels: null, drivenFrom: null, exhaust: null, bay: [0, 0, 0.6] },
}
