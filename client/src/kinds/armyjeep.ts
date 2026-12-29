/** The army jeep: four open seats under a roll cage, its passengers firing their own guns. */

import { KIND_ARMY_JEEP } from '@/net/codec'
import { CarModel, loadCarModel } from '@/render/car'
import { DRIVING_DISTANCE } from '@/render/scene'
import { SHELL_COOLDOWN_TICKS } from '@/sim/consts'
import { ARMY_JEEP_WHEELS } from '@/sim/slip'
import { DRIVE, RIDE_ALONG, type VehicleKind } from './kind'

export const ARMY_JEEP: VehicleKind = {
  kind: KIND_ARMY_JEEP,
  model: (id) => new CarModel('army_jeep', id),
  load: () => loadCarModel('army_jeep'),
  ride: { distance: DRIVING_DISTANCE, reload: SHELL_COOLDOWN_TICKS, seats: [{ rig: DRIVE, role: 'driver', board: 'E: drive the jeep', chase: true, gauges: ['boost'] }, RIDE_ALONG, RIDE_ALONG, RIDE_ALONG] },
  fx: { wheels: ARMY_JEEP_WHEELS, drivenFrom: 0, exhaust: 'pipe', bay: [0, 0.45, -1.1] },
}
