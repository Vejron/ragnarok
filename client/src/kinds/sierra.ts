/** The Ford Sierra: five seats in a rounded family hatchback. */

import { KIND_SIERRA } from '@/net/codec'
import { CarModel, loadCarModel } from '@/render/car'
import { DRIVING_DISTANCE } from '@/render/scene'
import { SIERRA_SEATS, SHELL_COOLDOWN_TICKS } from '@/sim/consts'
import { SIERRA_WHEELS } from '@/sim/slip'
import { DRIVE, RIDE_ALONG, type VehicleKind } from './kind'

export const SIERRA: VehicleKind = {
  kind: KIND_SIERRA,
  model: (id) => new CarModel('sierra', id),
  load: () => loadCarModel('sierra'),
  ride: {
    distance: DRIVING_DISTANCE,
    reload: SHELL_COOLDOWN_TICKS,
    seats: [{ rig: DRIVE, role: 'driver', board: 'E: drive the Ford Sierra', chase: true, gauges: ['boost'] }, ...Array.from({ length: SIERRA_SEATS - 1 }, () => RIDE_ALONG)],
  },
  fx: { wheels: SIERRA_WHEELS, drivenFrom: 2, exhaust: 'pipe', bay: [0, 0.2, -1.55] },
}
