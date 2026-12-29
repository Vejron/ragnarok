/** The bus: a driver at the front, who on a world with bus lines is the server's, and twelve passengers. */

import { KIND_BUS } from '@/net/codec'
import { CarModel, loadCarModel } from '@/render/car'
import { DRIVING_DISTANCE } from '@/render/scene'
import { SHELL_COOLDOWN_TICKS } from '@/sim/consts'
import { BUS_WHEELS } from '@/sim/slip'
import { DRIVE, RIDE_ALONG, type VehicleKind } from './kind'

export const BUS: VehicleKind = {
  kind: KIND_BUS,
  model: (id) => new CarModel('bus', id),
  load: () => loadCarModel('bus'),
  // Twelve metres of bus want the camera further back than a car does. Every seat past the driver's is a passenger's.
  ride: { distance: DRIVING_DISTANCE * 2, reload: SHELL_COOLDOWN_TICKS, seats: [{ rig: DRIVE, role: 'driver', board: 'E: drive the bus', chase: true, gauges: ['boost'] }, { ...RIDE_ALONG, board: 'E: board the bus' }] },
  fx: { wheels: BUS_WHEELS, drivenFrom: 2, exhaust: 'pipe', bay: [0, 0.0, 5.3] },
}
