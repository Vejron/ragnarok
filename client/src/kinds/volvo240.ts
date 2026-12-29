/** The Volvo 240 estate: five seats in the brick, its old four droning along. */

import { KIND_VOLVO_240 } from '@/net/codec'
import { CarModel, loadCarModel } from '@/render/car'
import { DRIVING_DISTANCE } from '@/render/scene'
import { VOLVO_240_SEATS, SHELL_COOLDOWN_TICKS } from '@/sim/consts'
import { VOLVO_240_WHEELS } from '@/sim/slip'
import { DRIVE, RIDE_ALONG, type VehicleKind } from './kind'

export const VOLVO_240: VehicleKind = {
  kind: KIND_VOLVO_240,
  model: (id) => new CarModel('volvo_240', id),
  load: () => loadCarModel('volvo_240'),
  ride: {
    distance: DRIVING_DISTANCE,
    reload: SHELL_COOLDOWN_TICKS,
    seats: [{ rig: DRIVE, role: 'driver', board: 'E: drive the Volvo 240', chase: true, gauges: ['boost'] }, ...Array.from({ length: VOLVO_240_SEATS - 1 }, () => RIDE_ALONG)],
  },
  fx: { wheels: VOLVO_240_WHEELS, drivenFrom: 2, exhaust: 'pipe', bay: [0, 0.2, -1.7] },
}
