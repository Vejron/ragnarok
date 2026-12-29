/** The Volvo 740: five seats in a square-cut saloon. */

import { KIND_VOLVO_740 } from '@/net/codec'
import { CarModel, loadCarModel } from '@/render/car'
import { DRIVING_DISTANCE } from '@/render/scene'
import { VOLVO_740_SEATS, SHELL_COOLDOWN_TICKS } from '@/sim/consts'
import { VOLVO_740_WHEELS } from '@/sim/slip'
import { DRIVE, RIDE_ALONG, type VehicleKind } from './kind'

export const VOLVO_740: VehicleKind = {
  kind: KIND_VOLVO_740,
  model: (id) => new CarModel('volvo_740', id),
  load: () => loadCarModel('volvo_740'),
  ride: {
    distance: DRIVING_DISTANCE,
    reload: SHELL_COOLDOWN_TICKS,
    seats: [{ rig: DRIVE, role: 'driver', board: 'E: drive the Volvo 740', chase: true, gauges: ['boost'] }, ...Array.from({ length: VOLVO_740_SEATS - 1 }, () => RIDE_ALONG)],
  },
  fx: { wheels: VOLVO_740_WHEELS, drivenFrom: 2, exhaust: 'pipe', bay: [0, 0.2, -1.7] },
}
