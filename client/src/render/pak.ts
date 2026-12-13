import { type Node } from '@ragnarok/engine'
import { TowedGun, gunModel } from './towedgun'
import type { VehicleModel } from './car'
import type { Turret } from '@/entities/units'
import { TURRET_STOWED } from '@/net/codec'
import { PAK_AXLES_Z, PAK_SEAT_HEAD, PAK_TONGUE_Z, PAK_WHEEL_RADIUS } from '@/sim/consts'
import { lerp } from '@/math'

/** The road wheels' axle (`axles` in `pak.rs`; the second is the trails' spades). */
const AXLE_Z = PAK_AXLES_Z[0]
/** Wheel centres under the hull (the hard point less the suspension's rest). */
const WHEEL_Y = -0.3
/** Where the wheels stand, in the hull frame. */
const GROUND_Y = WHEEL_Y - PAK_WHEEL_RADIUS
/** The barrel runs back on its recoil slide and is pushed home again, seconds and metres. */
const RECOIL_SECONDS = 0.45
const RECOIL_STROKE = 0.55
/** Closing or opening the trails, seconds. */
export const STOW_SECONDS = 1.2
/** Each trail's hinge on the axle carriage, its x mirrored for the right trail. */
const HINGE: [number, number, number] = [0.16, -0.28, AXLE_Z + 0.15]
/** Where the closed trails meet: the towing eye the car's joint holds (`PAK_TONGUE_Z`). */
const EYE: [number, number, number] = [0, 0, PAK_TONGUE_Z]
const TRAIL_LENGTH = Math.hypot(EYE[0] - HINGE[0], EYE[1] - HINGE[1], EYE[2] - HINGE[2])
/** A trail's yaw at its hinge closed, in to the eye, and spread out to fire (the right one's; mirrored for the left). */
const TRAIL_CLOSED = Math.atan2(EYE[0] - HINGE[0], EYE[2] - HINGE[2])
const TRAIL_OPEN = 0.4
/** A trail's pitch closed (up to the hitch) and open (down so the spade bites the ground). */
const TRAIL_RAISED = Math.asin((EYE[1] - HINGE[1]) / TRAIL_LENGTH)
const TRAIL_DOWN = -Math.asin((HINGE[1] - (GROUND_Y + 0.08)) / TRAIL_LENGTH)

/** `pak.glb` (built by `tools/vehicles/build_guns.py`), set up to fire. */
export const PAK_MODEL = gunModel('pak')

const smooth = (from: number, to: number, x: number) => {
  const t = Math.min(1, Math.max(0, (x - from) / (to - from)))
  return t * t * (3 - 2 * t)
}

/** One split trail: the yaw at its hinge, the pitch inside it, and the spade folding at its tip. */
interface Trail {
  readonly yaw: Node
  readonly pitch: Node
  readonly spade: Node
  /** +1 for the right trail, -1 for the left. */
  readonly side: number
}

/**
 * The Pak 38 anti-tank gun: two disc wheels on one axle, two split trails back to the spades, and a
 * long 5 cm barrel with a double-baffle muzzle brake behind a spaced shield. The upper carriage turns
 * with the gun's traverse, shield and all, and the cradle lifts with its elevation, so the barrel's
 * line is the server's aim.
 *
 * Hitched (`TURRET_STOWED`) the barrel comes back to the centre line, level, and the trails close and
 * lift into the towing eye, so it travels muzzle-last behind the car. Let go, the trails spread again.
 */
export class PakModel extends TowedGun implements VehicleModel {
  private readonly trails: Trail[]

  constructor(_id: number) {
    super(PAK_MODEL)
    this.spinners.push(this.named('wheel_L'), this.named('wheel_R'))
    this.trails = [-1, 1].map((side) => {
      const label = side < 0 ? 'L' : 'R'
      return { yaw: this.named(`trail_${label}`), pitch: this.named(`pitch_${label}`), spade: this.named(`spade_${label}`), side }
    })
    this.seat.position.set(...PAK_SEAT_HEAD)
    this.mount.add(this.seat)
  }

  /**
   * Places the gun and lays it. `turret` is the gun's traverse (hull frame), its elevation and whether
   * it is hitched. Its gunner is drawn kneeling behind the shield by `Game` (`seatFrame`).
   */
  update(
    position: readonly [number, number, number],
    rotation: readonly [number, number, number, number],
    _steer: number,
    _seats: readonly number[],
    turret?: Turret | null,
  ) {
    this.root.position.set(...position)
    this.root.quaternion.set(...rotation)
    this.forward.set(0, 0, -1).applyQuaternion(this.root.quaternion)
    const now = performance.now()
    const stowed = turret && (turret.flags & TURRET_STOWED) !== 0 ? 1 : 0
    if (this.placed) {
      // Wheels turn with the ground they roll over: it is towed muzzle-last, so they run backwards then.
      const ahead = this.forward.x * (position[0] - this.last.x) + this.forward.y * (position[1] - this.last.y) + this.forward.z * (position[2] - this.last.z)
      this.roll -= ahead / PAK_WHEEL_RADIUS
      const step = Math.max(0, now - this.updatedAt) / 1000 / STOW_SECONDS
      this.stow = stowed > this.stow ? Math.min(stowed, this.stow + step) : Math.max(stowed, this.stow - step)
    } else {
      // One first seen already hitched (or already set up) is drawn that way, not folding.
      this.stow = stowed
    }
    this.last.set(position[0], position[1], position[2])
    this.updatedAt = now
    this.placed = true
    for (const wheel of this.spinners) wheel.rotation.x = this.roll

    // The barrel comes to the centre line first, then the trails close.
    const gun = smooth(0, 0.4, this.stow)
    const legs = smooth(0.3, 1, this.stow)
    this.mount.rotation.y = lerp(turret?.yaw ?? 0, 0, gun)
    this.elevation.rotation.x = lerp(turret?.pitch ?? 0, 0, gun)
    for (const trail of this.trails) {
      trail.yaw.rotation.y = trail.side * lerp(TRAIL_OPEN, TRAIL_CLOSED, legs)
      // Positive pitch about X tips the +Z tip down; the raised one is a negative turn.
      trail.pitch.rotation.x = lerp(-TRAIL_DOWN, -TRAIL_RAISED, legs)
      // Upright to dig in, or folded flat under the trail.
      trail.spade.rotation.x = lerp(TRAIL_DOWN, Math.PI / 2, legs)
    }

    // The barrel runs back along its own line and is pushed home.
    const since = (now - this.firedAt) / 1000
    this.recoiling.position.z = since < RECOIL_SECONDS ? RECOIL_STROKE * (1 - since / RECOIL_SECONDS) ** 2 : 0
  }
}
