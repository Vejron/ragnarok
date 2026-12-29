/** The EPA traktor: a driver and a passenger in a cut-down saloon, its big engine held to 30 km/h. */

import { KIND_EPA } from '@/net/codec'
import { CarModel, loadCarModel } from '@/render/car'
import { DRIVING_DISTANCE } from '@/render/scene'
import { SHELL_COOLDOWN_TICKS } from '@/sim/consts'
import { EPA_WHEELS } from '@/sim/slip'
import { DRIVE, RIDE_ALONG, type VehicleKind } from './kind'

export const EPA: VehicleKind = {
  kind: KIND_EPA,
  model: (id) => new CarModel('epa', id),
  load: () => loadCarModel('epa'),
  ride: { distance: DRIVING_DISTANCE, reload: SHELL_COOLDOWN_TICKS, seats: [{ rig: DRIVE, role: 'driver', board: 'E: drive the EPA traktor', chase: true, gauges: ['boost'] }, { ...RIDE_ALONG }] },
  fx: { wheels: EPA_WHEELS, drivenFrom: 2, exhaust: 'pipe', bay: [0, 0.05, -1.6] },
}
