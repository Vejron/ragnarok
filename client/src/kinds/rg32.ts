/** The RG-32: a driver, two passengers firing their own guns, and a gunner on the machine gun in the roof hatch. */

import { KIND_RG32 } from '@/net/codec'
import { loadCarModel } from '@/render/car'
import { DRIVING_DISTANCE } from '@/render/scene'
import { Rg32Model } from '@/render/rg32'
import { RG32_MG_COOLDOWN_TICKS, RG32_MG_PITCH_MAX, RG32_MG_PITCH_MIN } from '@/sim/consts'
import { RG32_WHEELS } from '@/sim/slip'
import { DRIVE, RIDE_ALONG, type VehicleKind } from './kind'

export const RG32: VehicleKind = {
  kind: KIND_RG32,
  model: (id) => new Rg32Model(id),
  load: () => loadCarModel('rg32'),
  ride: {
    distance: DRIVING_DISTANCE,
    reload: RG32_MG_COOLDOWN_TICKS,
    seats: [
      { rig: DRIVE, role: 'driver', board: 'E: drive the RG-32', chase: true, gauges: ['boost'] },
      RIDE_ALONG,
      // The gun turns all the way round on its ring.
      { rig: { name: 'gun', hull: [Math.PI, RG32_MG_PITCH_MIN, RG32_MG_PITCH_MAX] }, role: 'gunner', board: 'E: man the machine gun', gauges: ['heat'], stand: true },
      RIDE_ALONG,
    ],
  },
  fx: { wheels: RG32_WHEELS, drivenFrom: 0, exhaust: 'pipe', bay: [0, 0.15, -1.5] },
}
