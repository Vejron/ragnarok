/** The Opel Omega: five seats and a smooth six that cruises fast. */

import { KIND_OMEGA } from '@/net/codec'
import { CarModel, loadCarModel } from '@/render/car'
import { DRIVING_DISTANCE } from '@/render/scene'
import { OMEGA_SEATS, SHELL_COOLDOWN_TICKS } from '@/sim/consts'
import { OMEGA_WHEELS } from '@/sim/slip'
import { DRIVE, RIDE_ALONG, type VehicleKind } from './kind'

export const OMEGA: VehicleKind = {
  kind: KIND_OMEGA,
  model: (id) => new CarModel('omega', id),
  load: () => loadCarModel('omega'),
  ride: {
    distance: DRIVING_DISTANCE,
    reload: SHELL_COOLDOWN_TICKS,
    seats: [{ rig: DRIVE, role: 'driver', board: 'E: drive the Opel Omega', chase: true, gauges: ['boost'] }, ...Array.from({ length: OMEGA_SEATS - 1 }, () => RIDE_ALONG)],
  },
  fx: { wheels: OMEGA_WHEELS, drivenFrom: 2, exhaust: 'pipe', bay: [0, 0.2, -1.65] },
}
