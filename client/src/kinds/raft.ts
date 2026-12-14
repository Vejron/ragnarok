/**
 * The raft: a small inflatable river-rafting boat for two. Its driver sits at the stern with a hand on
 * the big outboard's tiller; the other sits in the bow and fires their own gun. It floats, and the
 * outboard drives it (`Lift::Boat`, in the sim).
 */

import { KIND_RAFT } from '@/net/codec'
import { RAFT_MODEL, RaftModel } from '@/render/raft'
import { DRIVING_DISTANCE } from '@/render/scene'
import { DRIVE, RIDE_ALONG, type VehicleKind } from './kind'

export const RAFT: VehicleKind = {
  kind: KIND_RAFT,
  model: (id) => new RaftModel(id),
  load: RAFT_MODEL.load,
  ride: {
    distance: DRIVING_DISTANCE,
    reload: null,
    seats: [{ rig: DRIVE, role: 'driver', board: 'E: take the tiller', chase: true, gauges: ['boost'] }, RIDE_ALONG],
  },
  // No wheels: it carves a wake, and its propeller throws a rooster tail. Its motor is on the transom.
  fx: { wheels: null, drivenFrom: null, exhaust: 'pipe', bay: [0, 0.4, 2.0], floats: true, drive: 'outboard' },
}
