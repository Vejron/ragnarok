/**
 * The HIMARS: a rocket launcher on a six-wheeled truck. Its driver never fires and its gunner never drives. The
 * gunner lays the pack from behind and above it, by holding aim while the truck stands still, and then flies
 * each rocket (`GMLRS`) from its nose.
 */

import { KIND_HIMARS } from '@/net/codec'
import { loadCarModel } from '@/render/car'
import { HimarsModel } from '@/render/himars'
import { HIMARS_DISTANCE } from '@/render/scene'
import { HIMARS_AIM_BACK, HIMARS_AIM_UP, HIMARS_COOLDOWN_TICKS, HIMARS_PITCH_MAX, HIMARS_RELOAD_TICKS, HIMARS_ROCKETS, HIMARS_SEAT_HEADS } from '@/sim/consts'
import { HIMARS_WHEELS } from '@/sim/slip'
import { DRIVE, type VehicleKind } from './kind'

/** How far down the gunner may look, radians: lower than the pack goes, to see what is close by. */
const LOOK_DOWN = -0.5

export const HIMARS: VehicleKind = {
  kind: KIND_HIMARS,
  model: (id) => new HimarsModel(id),
  load: () => loadCarModel('himars'),
  ride: {
    distance: HIMARS_DISTANCE,
    reload: HIMARS_COOLDOWN_TICKS,
    refill: HIMARS_RELOAD_TICKS,
    rack: HIMARS_ROCKETS,
    seats: [
      { rig: DRIVE, role: 'driver', board: 'E: drive the HIMARS', chase: true, gauges: ['boost'], eye: HIMARS_SEAT_HEADS[0] },
      { rig: { name: 'gun', hull: [Math.PI, LOOK_DOWN, HIMARS_PITCH_MAX], inside: HIMARS_SEAT_HEADS[1], eye: [HIMARS_AIM_BACK, HIMARS_AIM_UP, true] }, role: 'launcher', board: 'E: man the rocket launcher', gauges: ['tubes'] },
    ],
  },
  // A big diesel under the cab, its stack behind it on the left.
  fx: { wheels: HIMARS_WHEELS, drivenFrom: 0, exhaust: 'pipe', bay: [-0.78, 1.8, -1.55] },
}
