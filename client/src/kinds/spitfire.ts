/** The Spitfire: a one-seat fighter with a cannon in each wing and the triplane's bombs. */

import { KIND_SPITFIRE } from '@/net/codec'
import { PLANE_DISTANCE } from '@/render/scene'
import { loadSpitfireModel, SpitfireModel } from '@/render/spitfire'
import { SPITFIRE_SEAT_HEADS, SPITFIRE_STALL_SPEED } from '@/sim/consts'
import { SPITFIRE_WHEELS } from '@/sim/slip'
import { type VehicleKind } from './kind'

export const SPITFIRE: VehicleKind = {
  kind: KIND_SPITFIRE,
  model: (id) => new SpitfireModel(id),
  load: loadSpitfireModel,
  ride: {
    // Half as wide again as the triplane: further back to take in both wings.
    distance: PLANE_DISTANCE + 3,
    // Its guns heat and jam rather than reload.
    reload: null,
    stall: SPITFIRE_STALL_SPEED,
    seats: [{ rig: { name: 'aviator' }, role: 'aviator', board: 'E: fly the Spitfire', gauges: ['cockpit'], arc: 'bombs', eye: SPITFIRE_SEAT_HEADS[0] }],
  },
  fx: { wheels: SPITFIRE_WHEELS, drivenFrom: null, exhaust: 'pipe', bay: [0, 0.4, -2.2] },
}
