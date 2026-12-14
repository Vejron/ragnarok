/** The Strv S: one seat, whose driver aims the hull's fixed gun by turning it. */

import { KIND_STRV } from '@/net/codec'
import { STRV_DISTANCE } from '@/render/scene'
import { loadStrvModel, StrvModel } from '@/render/strvs'
import { SHELL_COOLDOWN_TICKS, STRV_HALF_EXTENTS, STRV_TRACK_HALF } from '@/sim/consts'
import { STRV_TRACKS } from '@/sim/slip'
import { type VehicleKind } from './kind'

export const STRV: VehicleKind = {
  kind: KIND_STRV,
  model: (id) => new StrvModel(id),
  load: loadStrvModel,
  ride: { distance: STRV_DISTANCE, reload: SHELL_COOLDOWN_TICKS, seats: [{ rig: { name: 'tanker' }, role: 'strv', board: 'E: drive the Strv S', chase: true, sight: true, gauges: ['ammo', 'boost'] }] },
  fx: {
    wheels: STRV_TRACKS,
    drivenFrom: 0,
    exhaust: 'pipe',
    bay: [0, 0.75, 2.6],
    roost: { at: [[-STRV_TRACK_HALF, STRV_HALF_EXTENTS[2] + 0.1], [STRV_TRACK_HALF, STRV_HALF_EXTENTS[2] + 0.1]], accel: [0.5, 3], width: 0.35, up: 3.5, power: 1.1 },
  },
}
