/** The Saab 900 Turbo: four seats behind its wraparound glass, and a turbo that whistles in once the revs are up. */

import { KIND_SAAB_900 } from '@/net/codec'
import { CarModel, loadCarModel } from '@/render/car'
import { DRIVING_DISTANCE } from '@/render/scene'
import { SAAB_900_SEATS, SHELL_COOLDOWN_TICKS } from '@/sim/consts'
import { SAAB_900_WHEELS } from '@/sim/slip'
import { DRIVE, RIDE_ALONG, type VehicleKind } from './kind'

export const SAAB_900: VehicleKind = {
  kind: KIND_SAAB_900,
  model: (id) => new CarModel('saab_900', id),
  load: () => loadCarModel('saab_900'),
  ride: {
    distance: DRIVING_DISTANCE,
    reload: SHELL_COOLDOWN_TICKS,
    seats: [{ rig: DRIVE, role: 'driver', board: 'E: drive the Saab 900 Turbo', chase: true, gauges: ['boost'] }, ...Array.from({ length: SAAB_900_SEATS - 1 }, () => RIDE_ALONG)],
  },
  fx: { wheels: SAAB_900_WHEELS, drivenFrom: 0, exhaust: 'pipe', bay: [0, 0.2, -1.65] },
}
