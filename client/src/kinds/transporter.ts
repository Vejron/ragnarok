/** The VW Transporter: seven seats and a flat four chattering under the back floor. */

import { KIND_TRANSPORTER } from '@/net/codec'
import { CarModel, loadCarModel } from '@/render/car'
import { DRIVING_DISTANCE } from '@/render/scene'
import { TRANSPORTER_SEATS, SHELL_COOLDOWN_TICKS } from '@/sim/consts'
import { TRANSPORTER_WHEELS } from '@/sim/slip'
import { DRIVE, RIDE_ALONG, type VehicleKind } from './kind'

export const TRANSPORTER: VehicleKind = {
  kind: KIND_TRANSPORTER,
  model: (id) => new CarModel('transporter', id),
  load: () => loadCarModel('transporter'),
  ride: {
    distance: DRIVING_DISTANCE,
    reload: SHELL_COOLDOWN_TICKS,
    seats: [{ rig: DRIVE, role: 'driver', board: 'E: drive the VW Transporter', chase: true, gauges: ['boost'] }, ...Array.from({ length: TRANSPORTER_SEATS - 1 }, () => RIDE_ALONG)],
  },
  fx: { wheels: TRANSPORTER_WHEELS, drivenFrom: 2, exhaust: 'pipe', bay: [0, 0.1, 1.7] },
}
