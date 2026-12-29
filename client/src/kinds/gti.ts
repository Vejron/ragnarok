/** The Golf GTI: four seats, a revvy four and the quickest launch of the everyday cars. */

import { KIND_GTI } from '@/net/codec'
import { CarModel, loadCarModel } from '@/render/car'
import { DRIVING_DISTANCE } from '@/render/scene'
import { GTI_SEATS, SHELL_COOLDOWN_TICKS } from '@/sim/consts'
import { GTI_WHEELS } from '@/sim/slip'
import { DRIVE, RIDE_ALONG, type VehicleKind } from './kind'

export const GTI: VehicleKind = {
  kind: KIND_GTI,
  model: (id) => new CarModel('gti', id),
  load: () => loadCarModel('gti'),
  ride: {
    distance: DRIVING_DISTANCE,
    reload: SHELL_COOLDOWN_TICKS,
    seats: [{ rig: DRIVE, role: 'driver', board: 'E: drive the Golf GTI', chase: true, gauges: ['boost'] }, ...Array.from({ length: GTI_SEATS - 1 }, () => RIDE_ALONG)],
  },
  fx: { wheels: GTI_WHEELS, drivenFrom: 0, exhaust: 'pipe', bay: [0, 0.2, -1.45] },
}
