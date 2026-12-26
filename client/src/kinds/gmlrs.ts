/** A HIMARS's guided rocket: flown from its nose by the gunner who fired it, faster and further than a submarine's missile. */

import { KIND_GMLRS } from '@/net/codec'
import { GMLRS_MODEL, MissileModel } from '@/render/missile'
import { LOITER_DISTANCE } from '@/render/scene'
import { GMLRS_RANGE } from '@/sim/consts'
import { type VehicleKind } from './kind'

export const GMLRS: VehicleKind = {
  kind: KIND_GMLRS,
  model: (id) => new MissileModel(id, GMLRS_MODEL),
  load: GMLRS_MODEL.load,
  // Its look may be steep, to dive onto what it is flown at.
  ride: { distance: LOITER_DISTANCE, reload: null, seats: [{ rig: { name: 'fpv', pitch: [-1.4, 1.0], link: GMLRS_RANGE }, role: 'missile' }] },
  fx: { wheels: null, drivenFrom: null, exhaust: 'rocket', bay: [0, 0, 1.5] },
}
