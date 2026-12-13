import { TowedGun, gunModel } from './towedgun'
import type { VehicleModel } from './car'
import type { Turret } from '@/entities/units'
import { SHIP_GUN_SEAT_HEAD } from '@/sim/consts'

/** The gun and its carriage run back on the deck when it fires and are hauled out again, seconds and metres. */
const RECOIL_SECONDS = 0.9
const RECOIL_STROKE = 0.45
/** The trucks' radius, metres, which they turn by as the carriage runs back. */
const TRUCK_RADIUS = 0.15

/** `ship_gun.glb` (built by `tools/vehicles/build_guns.py`), run out and laid level. */
export const SHIP_GUN_MODEL = gunModel('ship_gun')

/**
 * A ship's long gun on its truck carriage: two oak cheeks on four small wheels, an iron barrel resting
 * in them on its trunnions, laid by its gunner within its port's travel. The whole carriage traverses
 * on the deck and the barrel elevates on its quoin, so its line is the server's aim; it fixes nothing
 * to the ship, which it is drawn on as its own vehicle. Fired, gun and carriage run back on their trucks
 * against the breeching and are run out again.
 */
export class ShipGunModel extends TowedGun implements VehicleModel {
  constructor(_id: number) {
    super(SHIP_GUN_MODEL)
    this.spinners.push(...['FL', 'FR', 'RL', 'RR'].map((truck) => this.named(`truck_${truck}`)))
    this.seat.position.set(...SHIP_GUN_SEAT_HEAD)
    this.mount.add(this.seat)
  }

  /** Places the gun on the deck and lays it: `turret` is its traverse (hull frame) and its elevation. */
  update(
    position: readonly [number, number, number],
    rotation: readonly [number, number, number, number],
    _steer: number,
    _seats: readonly number[],
    turret?: Turret | null,
  ) {
    this.root.position.set(...position)
    this.root.quaternion.set(...rotation)
    this.mount.rotation.y = turret?.yaw ?? 0
    this.elevation.rotation.x = turret?.pitch ?? 0
    // It runs back fast, and is hauled out again slowly.
    const since = (performance.now() - this.firedAt) / 1000
    const back = since < RECOIL_SECONDS ? RECOIL_STROKE * (since < 0.12 ? since / 0.12 : 1 - (since - 0.12) / (RECOIL_SECONDS - 0.12)) : 0
    this.recoiling.position.z = back
    for (const truck of this.spinners) truck.rotation.x = -back / TRUCK_RADIUS
  }
}
