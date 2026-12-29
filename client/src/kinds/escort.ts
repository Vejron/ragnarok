/** The Ford Escort: five seats in a small, slow hatchback. */

import { KIND_ESCORT } from '@/net/codec'
import { CarModel, loadCarModel } from '@/render/car'
import { DRIVING_DISTANCE } from '@/render/scene'
import { ESCORT_SEATS, SHELL_COOLDOWN_TICKS } from '@/sim/consts'
import { ESCORT_WHEELS } from '@/sim/slip'
import { DRIVE, RIDE_ALONG, type VehicleKind } from './kind'

export const ESCORT: VehicleKind = {
  kind: KIND_ESCORT,
  model: (id) => new CarModel('escort', id),
  load: () => loadCarModel('escort'),
  ride: {
    distance: DRIVING_DISTANCE,
    reload: SHELL_COOLDOWN_TICKS,
    seats: [{ rig: DRIVE, role: 'driver', board: 'E: drive the Ford Escort', chase: true, gauges: ['boost'] }, ...Array.from({ length: ESCORT_SEATS - 1 }, () => RIDE_ALONG)],
  },
  fx: { wheels: ESCORT_WHEELS, drivenFrom: 0, exhaust: 'pipe', bay: [0, 0.2, -1.45] },
}
