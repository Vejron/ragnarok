/** The tank: a driver, a gunner in the turret who looks down the gun's sight, and a machine gunner out of the roof hatch. */

import { KIND_TANK } from '@/net/codec'
import { loadTankModel, TankModel } from '@/render/tank'
import { TANK_DISTANCE } from '@/render/scene'
import { GUNNER_UP, SHELL_COOLDOWN_TICKS, TANK_AIM_BACK, TANK_BARREL_MAX, TANK_HALF_EXTENTS, TANK_TRACK_HALF, TANK_BARREL_MIN, TANK_MG_PITCH_MAX, TANK_MG_PITCH_MIN, TANK_MG_YAW_LIMIT } from '@/sim/consts'
import { TRACK_WHEELS } from '@/sim/slip'
import { DRIVE, type VehicleKind } from './kind'

export const TANK: VehicleKind = {
  kind: KIND_TANK,
  model: (id) => new TankModel(id),
  load: loadTankModel,
  ride: {
    distance: TANK_DISTANCE,
    reload: SHELL_COOLDOWN_TICKS,
    seats: [
      { rig: DRIVE, role: 'driver', board: 'E: drive the tank', chase: true, standIn: 1, gauges: ['boost'] },
      { rig: { name: 'gun', hull: [Math.PI, TANK_BARREL_MIN, TANK_BARREL_MAX], eye: [TANK_AIM_BACK, GUNNER_UP] }, role: 'gunner', board: 'E: man the gun', sight: true, gauges: ['ammo'] },
      { rig: { name: 'pintle', limit: TANK_MG_YAW_LIMIT, pitch: [TANK_MG_PITCH_MIN, TANK_MG_PITCH_MAX] }, role: 'roofgunner', board: 'E: man the machine gun', gauges: ['pintle'] },
    ],
  },
  fx: {
    wheels: TRACK_WHEELS,
    drivenFrom: 0,
    exhaust: 'pipe',
    bay: [0, 0.8, 2.4],
    // Two broad, low washes off the wide tracks: a tank does not pull hard, but it moves a lot of snow.
    roost: { at: [[-TANK_TRACK_HALF, TANK_HALF_EXTENTS[2] + 0.1], [TANK_TRACK_HALF, TANK_HALF_EXTENTS[2] + 0.1]], accel: [0.5, 3], width: 0.35, up: 3.5, power: 1.1 },
  },
}
