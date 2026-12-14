/** A submarine's guided missile: flown from its nose by the officer who fired it. */

import { KIND_MISSILE } from '@/net/codec'
import { MISSILE_MODEL, MissileModel } from '@/render/missile'
import { LOITER_DISTANCE } from '@/render/scene'
import { MISSILE_RANGE } from '@/sim/consts'
import { type VehicleKind } from './kind'

export const MISSILE: VehicleKind = {
  kind: KIND_MISSILE,
  model: (id) => new MissileModel(id),
  load: MISSILE_MODEL.load,
  // Its look may be steep, to dive onto what it is flown at.
  ride: { distance: LOITER_DISTANCE, reload: null, seats: [{ rig: { name: 'fpv', pitch: [-1.4, 1.0], link: MISSILE_RANGE }, role: 'missile' }] },
  fx: { wheels: null, drivenFrom: null, exhaust: 'rocket', bay: [0, 0, 0.8] },
}
