/** The snowmobile: two riders one behind the other, a gun in tow, and a two-stroke's scream up any slope. */

import { KIND_SNOWMOBILE } from '@/net/codec'
import { CarModel, loadCarModel } from '@/render/car'
import { DRIVING_DISTANCE } from '@/render/scene'
import { SHELL_COOLDOWN_TICKS } from '@/sim/consts'
import { SNOWMOBILE_WHEELS } from '@/sim/slip'
import { DRIVE, RIDE_ALONG, type VehicleKind } from './kind'

export const SNOWMOBILE: VehicleKind = {
  kind: KIND_SNOWMOBILE,
  model: (id) => new CarModel('snowmobile', id),
  load: () => loadCarModel('snowmobile'),
  ride: { distance: DRIVING_DISTANCE, reload: SHELL_COOLDOWN_TICKS, seats: [{ rig: DRIVE, role: 'sled', board: 'E: drive the snowmobile', chase: true, gauges: ['boost'] }, RIDE_ALONG] },
  fx: {
    wheels: SNOWMOBILE_WHEELS,
    drivenFrom: 2,
    exhaust: 'pipe',
    bay: [0, 0.1, -1.0],
    // A tall rooster tail straight back off the one narrow track.
    roost: { at: [[0, 1.65]], accel: [2, 10], width: 0.2, up: 7, power: 1 },
  },
}
