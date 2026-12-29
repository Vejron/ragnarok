/** The Roadster, shown as the Gullwing: a steel wedge on gull-wing doors with an electric motor, driven as any car is. */

import { KIND_ROADSTER } from '@/net/codec'
import { CarModel, loadCarModel } from '@/render/car'
import { DRIVING_DISTANCE } from '@/render/scene'
import { SHELL_COOLDOWN_TICKS } from '@/sim/consts'
import { SPORTS_WHEELS } from '@/sim/slip'
import { DRIVE, RIDE_ALONG, type VehicleKind } from './kind'

export const ROADSTER: VehicleKind = {
  kind: KIND_ROADSTER,
  model: (id) => new CarModel('roadster', id),
  load: () => loadCarModel('roadster'),
  ride: {
    distance: DRIVING_DISTANCE,
    reload: SHELL_COOLDOWN_TICKS,
    seats: [{ rig: DRIVE, role: 'driver', board: 'E: drive the Gullwing', chase: true, gauges: ['boost'] }, RIDE_ALONG],
  },
  // Nothing comes out of an electric motor.
  fx: { wheels: SPORTS_WHEELS, drivenFrom: 0, exhaust: null, bay: [0, 0.75, -1.35] },
}
