/** The Sopwith Camel: a pilot alone with two forward guns and bombs. */

import { KIND_PLANE } from '@/net/codec'
import { loadPlaneModel, PlaneModel } from '@/render/plane'
import { PLANE_DISTANCE } from '@/render/scene'
import { PLANE_SEAT_HEADS } from '@/sim/consts'
import { PLANE_WHEELS } from '@/sim/slip'
import { type VehicleKind } from './kind'

export const PLANE: VehicleKind = {
  kind: KIND_PLANE,
  model: (id) => new PlaneModel(id),
  load: loadPlaneModel,
  ride: {
    distance: PLANE_DISTANCE,
    // Its guns heat and jam rather than reload.
    reload: null,
    seats: [{ rig: { name: 'aviator' }, role: 'aviator', board: 'E: fly the Camel', gauges: ['cockpit'], arc: 'bombs', eye: PLANE_SEAT_HEADS[0] }],
  },
  fx: { wheels: PLANE_WHEELS, drivenFrom: null, exhaust: 'castor', bay: [0, 0.2, -1.1] },
}
