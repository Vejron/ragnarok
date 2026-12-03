/** The Sentinel: a long, low black coupé with a red scanner sweeping across its nose and cold-gas thrusters under it. */

import { KIND_SCANNER } from '@/net/codec'
import { CarModel, loadCarModels } from '@/render/car'
import { DRIVING_DISTANCE } from '@/render/scene'
import { SCANNER_MAX_SPEED, SHELL_COOLDOWN_TICKS } from '@/sim/consts'
import { SCANNER_WHEELS } from '@/sim/slip'
import { ELECTRIC } from './engines'
import { PLAIN_CHOP, DRIVE, RIDE_ALONG, type VehicleKind } from './kind'

export const SCANNER: VehicleKind = {
  kind: KIND_SCANNER,
  model: (id) => new CarModel('scanner', id),
  load: loadCarModels,
  ride: {
    distance: DRIVING_DISTANCE,
    reload: SHELL_COOLDOWN_TICKS,
    seats: [{ rig: DRIVE, role: 'stunt', board: 'E: drive the Sentinel', chase: true, gauges: ['air'] }, RIDE_ALONG],
  },
  sound: {
    chop: PLAIN_CHOP,
    // A turbine-smooth electric drive: a clean whine and its gears' hiss, no combustion, and one gear.
    engine: { name: 'electric', synth: ELECTRIC, idle: 0, redline: 16000, spin: 0.5, shifts: [0], top: SCANNER_MAX_SPEED, level: 0.25 },
  },
  // Nothing comes out of it but its thrusters' air.
  fx: { wheels: SCANNER_WHEELS, drivenFrom: 2, exhaust: null, bay: [0, 0.7, -1.5] },
}
