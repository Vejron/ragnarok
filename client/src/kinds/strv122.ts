/** The Strv 122: a driver, a gunner in the turret who looks down the 120 mm gun's sight, and a commander out of the roof hatch on a machine gun. */

import { KIND_STRV122 } from '@/net/codec'
import { loadStrv122Model, Strv122Model } from '@/render/strv122'
import { STRV122_DISTANCE } from '@/render/scene'
import { SHELL_COOLDOWN_TICKS, STRV122_BARREL_MAX, STRV122_BARREL_MIN, STRV122_HALF_EXTENTS, STRV122_MAX_SPEED, STRV122_MG_PITCH_MAX, STRV122_MG_PITCH_MIN, STRV122_MG_YAW_LIMIT, STRV122_TRACK_HALF } from '@/sim/consts'
import { STRV122_TRACKS } from '@/sim/slip'
import { DIESEL_V12 } from './engines'
import { DRIVE, type VehicleKind } from './kind'

export const STRV122: VehicleKind = {
  kind: KIND_STRV122,
  model: (id) => new Strv122Model(id),
  load: loadStrv122Model,
  ride: {
    distance: STRV122_DISTANCE,
    reload: SHELL_COOLDOWN_TICKS,
    seats: [
      { rig: DRIVE, role: 'driver', board: 'E: drive the Strv 122', chase: true, standIn: 1, gauges: ['boost'], enclosed: true },
      { rig: { name: 'gun', hull: [Math.PI, STRV122_BARREL_MIN, STRV122_BARREL_MAX] }, role: 'gunner', board: 'E: man the gun', sight: true, gauges: ['ammo'], enclosed: true },
      { rig: { name: 'pintle', limit: STRV122_MG_YAW_LIMIT, pitch: [STRV122_MG_PITCH_MIN, STRV122_MG_PITCH_MAX] }, role: 'roofgunner', board: 'E: man the machine gun', gauges: ['pintle'] },
    ],
  },
  sound: {
    chop: { type: 'bandpass', hz: 700 },
    // A turbocharged V12 diesel through a four-speed automatic: quick to rev and smooth.
    engine: { name: 'gears', synth: DIESEL_V12, idle: 550, redline: 2600, spin: 2.2, shifts: [0, 0.2, 0.42, 0.68], top: STRV122_MAX_SPEED, level: 0.55, tracks: true },
  },
  fx: {
    wheels: STRV122_TRACKS,
    drivenFrom: 0,
    exhaust: 'pipe',
    bay: [0, 0.8, 2.6],
    // Two broad, low washes off the wide tracks.
    roost: { at: [[-STRV122_TRACK_HALF, STRV122_HALF_EXTENTS[2] + 0.1], [STRV122_TRACK_HALF, STRV122_HALF_EXTENTS[2] + 0.1]], accel: [0.5, 3], width: 0.35, up: 3.5, power: 1.1 },
  },
}
