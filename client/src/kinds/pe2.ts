/** The Pe-2: a light bomber whose pilot has two nose guns and twelve bombs, and whose gunner covers its tail. */

import { KIND_PE2 } from '@/net/codec'
import { loadPe2Model, Pe2Model } from '@/render/pe2'
import { PLANE_DISTANCE } from '@/render/scene'
import { PE2_BOMBS, PE2_REAR_PITCH_MAX, PE2_REAR_PITCH_MIN, PE2_REAR_YAW_LIMIT, PE2_SEAT_HEADS, PE2_STALL_SPEED } from '@/sim/consts'
import { PE2_WHEELS } from '@/sim/slip'
import { type VehicleKind } from './kind'

export const PE2: VehicleKind = {
  kind: KIND_PE2,
  model: (id) => new Pe2Model(id),
  load: loadPe2Model,
  ride: {
    // More than twice as wide as the triplane: far enough back to take in both wings.
    distance: PLANE_DISTANCE + 9,
    // Its guns heat and jam rather than reload.
    reload: null,
    rack: PE2_BOMBS,
    stall: PE2_STALL_SPEED,
    seats: [
      { rig: { name: 'aviator' }, role: 'aviator', board: 'E: fly the Pe-2', gauges: ['cockpit'], arc: 'bombs', eye: PE2_SEAT_HEADS[0] },
      { rig: { name: 'gun', hull: [PE2_REAR_YAW_LIMIT, PE2_REAR_PITCH_MIN, PE2_REAR_PITCH_MAX, Math.PI] }, role: 'gunner', board: 'E: man the rear gun', gauges: ['cockpit'], astern: true },
    ],
  },
  // A hurt one smokes from the engine on its left.
  fx: { wheels: PE2_WHEELS, drivenFrom: null, exhaust: 'pipe', bay: [-2.36, 0.1, -1.5] },
}
