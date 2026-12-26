import { KIND_GMLRS, KIND_MISSILE } from './consts'
import { vehicleDef } from './vehicles'

/** Half extents of a vehicle kind's chassis box. Unknown kinds are jeeps. */
export function halfExtentsOf(kind: number | undefined): readonly [number, number, number] {
  return vehicleDef(kind).halfExtents
}

/** Whether `kind` is a guided missile, flown from its nose by whoever launched it: a submarine's, or a HIMARS's rocket. */
export const isMissile = (kind: number | undefined) => kind === KIND_MISSILE || kind === KIND_GMLRS
