/** The Sentinel: a long, low black coupé with a red scanner sweeping across its nose and cold-gas thrusters under it. */

import { KIND_SCANNER } from '@/net/codec'
import { CarModel, loadCarModel } from '@/render/car'
import { DRIVING_DISTANCE } from '@/render/scene'
import { SHELL_COOLDOWN_TICKS } from '@/sim/consts'
import { SCANNER_WHEELS } from '@/sim/slip'
import { DRIVE, RIDE_ALONG, type VehicleKind } from './kind'

export const SCANNER: VehicleKind = {
  kind: KIND_SCANNER,
  model: (id) => new CarModel('scanner', id),
  load: () => loadCarModel('scanner'),
  ride: {
    distance: DRIVING_DISTANCE,
    reload: SHELL_COOLDOWN_TICKS,
    seats: [{ rig: DRIVE, role: 'stunt', board: 'E: drive the Sentinel', chase: true, gauges: ['air'] }, RIDE_ALONG],
  },
  // Nothing comes out of it but its thrusters' air.
  fx: { wheels: SCANNER_WHEELS, drivenFrom: 2, exhaust: null, bay: [0, 0.7, -1.5] },
}
