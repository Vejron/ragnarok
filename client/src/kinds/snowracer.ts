/** The snowracer: a steerable sled for two, a little motor's buzz to get about, and gravity down a slope. */

import { KIND_SNOWRACER } from '@/net/codec'
import { CarModel, loadCarModel } from '@/render/car'
import { DRIVING_DISTANCE } from '@/render/scene'
import { SHELL_COOLDOWN_TICKS } from '@/sim/consts'
import { SNOWRACER_WHEELS } from '@/sim/slip'
import { DRIVE, RIDE_ALONG, type VehicleKind } from './kind'

export const SNOWRACER: VehicleKind = {
  kind: KIND_SNOWRACER,
  model: (id) => new CarModel('snowracer', id),
  load: () => loadCarModel('snowracer'),
  ride: { distance: DRIVING_DISTANCE, reload: SHELL_COOLDOWN_TICKS, seats: [{ rig: DRIVE, role: 'driver', board: 'E: ride the snowracer', chase: true }, RIDE_ALONG] },
  fx: {
    wheels: SNOWRACER_WHEELS,
    // Its runners slide; nothing it has spins.
    drivenFrom: null,
    exhaust: 'pipe',
    bay: [0, -0.13, 0.35],
  },
}
