import type { Node } from '@ragnarok/engine'
import { LyingBackpacks } from './backpack'
import { ModelFile } from './models'
import { lyingOf } from './looks'
import { KIND_PARCEL } from '@/net/codec'

/** A delivery's parcel (GAME-MODES.md#deliveries): the courier's insulated cube of a bag, teal with a white band and a lid strap. */

/** The bag's band, which the ring under it lying about wears too. */
export const PARCEL_TRIM = 0xf4f1e8

/**
 * `parcel.glb` (built by `tools/vehicles/build_prizes.py`): the bag as worn, 0.42 m wide, 0.44 m tall and
 * 0.34 m deep, its straps' side towards -Z (against the back of a soldier facing -Z), with its bottom at
 * the origin.
 */
export const PARCEL_MODEL = new ModelFile('parcel')

export const buildParcel = (): Node => PARCEL_MODEL.clone()

/** Parcels lying on the ground, dropped by couriers who died: bobbing over a pale ring, as the backpack does. */
export const lyingParcels = () => new LyingBackpacks(buildParcel, PARCEL_TRIM, lyingOf(KIND_PARCEL))
