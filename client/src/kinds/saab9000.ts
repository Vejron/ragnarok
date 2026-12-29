/** The Saab 9000: five seats in a big turbo hatchback. */

import { KIND_SAAB_9000 } from '@/net/codec'
import { CarModel, loadCarModel } from '@/render/car'
import { DRIVING_DISTANCE } from '@/render/scene'
import { SAAB_9000_SEATS, SHELL_COOLDOWN_TICKS } from '@/sim/consts'
import { SAAB_9000_WHEELS } from '@/sim/slip'
import { DRIVE, RIDE_ALONG, type VehicleKind } from './kind'

export const SAAB_9000: VehicleKind = {
  kind: KIND_SAAB_9000,
  model: (id) => new CarModel('saab_9000', id),
  load: () => loadCarModel('saab_9000'),
  ride: {
    distance: DRIVING_DISTANCE,
    reload: SHELL_COOLDOWN_TICKS,
    seats: [{ rig: DRIVE, role: 'driver', board: 'E: drive the Saab 9000', chase: true, gauges: ['boost'] }, ...Array.from({ length: SAAB_9000_SEATS - 1 }, () => RIDE_ALONG)],
  },
  fx: { wheels: SAAB_9000_WHEELS, drivenFrom: 0, exhaust: 'pipe', bay: [0, 0.2, -1.6] },
}
