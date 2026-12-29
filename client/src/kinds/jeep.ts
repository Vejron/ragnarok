/** The jeep, a Ford Bronco with its top off: four open seats, its passengers firing their own guns. */

import { KIND_JEEP } from '@/net/codec'
import { CarModel, loadCarModel } from '@/render/car'
import { DRIVING_DISTANCE } from '@/render/scene'
import { SHELL_COOLDOWN_TICKS } from '@/sim/consts'
import { JEEP_WHEELS } from '@/sim/slip'
import { DRIVE, RIDE_ALONG, type VehicleKind } from './kind'

export const JEEP: VehicleKind = {
  kind: KIND_JEEP,
  model: (id) => new CarModel('jeep', id),
  load: () => loadCarModel('jeep'),
  ride: { distance: DRIVING_DISTANCE, reload: SHELL_COOLDOWN_TICKS, seats: [{ rig: DRIVE, role: 'driver', board: 'E: drive the Ford Bronco', chase: true, gauges: ['boost'] }, RIDE_ALONG, RIDE_ALONG, RIDE_ALONG] },
  fx: { wheels: JEEP_WHEELS, drivenFrom: 0, exhaust: 'pipe', bay: [0, 0.75, -1.35] },
}
