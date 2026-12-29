/** The sports car, an Opel Manta: four seats behind glass, rear-wheel drive, and a backfire when the driver lifts off. */

import { KIND_SPORTS } from '@/net/codec'
import { CarModel, loadCarModel } from '@/render/car'
import { DRIVING_DISTANCE } from '@/render/scene'
import { SHELL_COOLDOWN_TICKS, SPORTS_SEATS } from '@/sim/consts'
import { SPORTS_WHEELS } from '@/sim/slip'
import { DRIVE, RIDE_ALONG, type VehicleKind } from './kind'

export const SPORTS: VehicleKind = {
  kind: KIND_SPORTS,
  model: (id) => new CarModel('sports', id),
  load: () => loadCarModel('sports'),
  ride: { distance: DRIVING_DISTANCE, reload: SHELL_COOLDOWN_TICKS, seats: [{ rig: DRIVE, role: 'driver', board: 'E: drive the Opel Manta', chase: true, gauges: ['boost'] }, ...Array.from({ length: SPORTS_SEATS - 1 }, () => RIDE_ALONG)] },
  fx: { wheels: SPORTS_WHEELS, drivenFrom: 2, exhaust: 'pipe', backfire: true, bay: [0, 0.2, -1.6] },
}
