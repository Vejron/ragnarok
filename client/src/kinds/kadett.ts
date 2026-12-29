/** The Opel Kadett: five seats in an everyday hatchback. */

import { KIND_KADETT } from '@/net/codec'
import { CarModel, loadCarModel } from '@/render/car'
import { DRIVING_DISTANCE } from '@/render/scene'
import { KADETT_SEATS, SHELL_COOLDOWN_TICKS } from '@/sim/consts'
import { KADETT_WHEELS } from '@/sim/slip'
import { DRIVE, RIDE_ALONG, type VehicleKind } from './kind'

export const KADETT: VehicleKind = {
  kind: KIND_KADETT,
  model: (id) => new CarModel('kadett', id),
  load: () => loadCarModel('kadett'),
  ride: {
    distance: DRIVING_DISTANCE,
    reload: SHELL_COOLDOWN_TICKS,
    seats: [{ rig: DRIVE, role: 'driver', board: 'E: drive the Opel Kadett', chase: true, gauges: ['boost'] }, ...Array.from({ length: KADETT_SEATS - 1 }, () => RIDE_ALONG)],
  },
  fx: { wheels: KADETT_WHEELS, drivenFrom: 0, exhaust: 'pipe', bay: [0, 0.2, -1.45] },
}
