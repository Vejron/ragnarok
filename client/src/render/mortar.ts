import { type Node, type Vector3 } from '@ragnarok/engine'
import { TowedGun, gunModel } from './towedgun'
import type { VehicleModel } from './car'
import type { Turret } from '@/entities/units'
import { TURRET_STOWED } from '@/net/codec'
import { MORTAR_SEAT_HEAD, MORTAR_WHEEL_RADIUS } from '@/sim/consts'
import { lerp } from '@/math'
import { MORTAR_LOB, type Lob } from '@/sim/lob'

/** Wheel centres under the hull (the hard point less the suspension's rest). */
const WHEEL_Y = -0.55
/** Where the wheels stand, in the hull frame. */
const GROUND_Y = WHEEL_Y - MORTAR_WHEEL_RADIUS
/** The barrel slides back and eases home over this long, seconds and metres. */
const RECOIL_SECONDS = 0.6
const RECOIL_STROKE = 0.5
/** A full fold from firing to travel, or back, seconds. */
export const STOW_SECONDS = 1.8
/** Each trail's hinge on the carriage, its x mirrored for the right trail. */
const HINGE: [number, number, number] = [0.3, -0.3, -0.3]
/** Where the closed trails meet: at the tow end, by the tongue anchor the car's joint holds (`tongue_anchor`). */
const TIP: [number, number, number] = [0, -0.1, -1.75]
const TRAIL_LENGTH = Math.hypot(TIP[0] - HINGE[0], TIP[1] - HINGE[1], TIP[2] - HINGE[2])
/** A trail's yaw at its hinge closed (the left one's; mirrored for the right), and how far out it opens. */
const TRAIL_CLOSED = Math.atan2(HINGE[0] - TIP[0], -(TIP[2] - HINGE[2]))
const TRAIL_OPEN = -0.28
/** A trail's pitch closed (up to the hitch) and open (down so the spade bites the ground). */
const TRAIL_RAISED = Math.asin((TIP[1] - HINGE[1]) / TRAIL_LENGTH)
const TRAIL_DOWN = -Math.asin((HINGE[1] - (GROUND_Y + 0.05)) / TRAIL_LENGTH)
/** The firing pad's height down on the ground and drawn up under the carriage. */
const PAD_DOWN = GROUND_Y + 0.04
const PAD_UP = -0.42
/** Where the barrel lies in its travel lock: swung round over the rear, level. */
const TRAVEL_YAW = Math.PI
const TRAVEL_PITCH = 0

/** `mortar.glb` (built by `tools/vehicles/build_guns.py`), set up to fire. */
export const MORTAR_MODEL = gunModel('mortar')

const smooth = (from: number, to: number, x: number) => {
  const t = Math.min(1, Math.max(0, (x - from) / (to - from)))
  return t * t * (3 - 2 * t)
}
const wrap = (angle: number) => Math.atan2(Math.sin(angle), Math.cos(angle))

/** One split trail: the yaw at its hinge, the pitch inside it, and the spade folding at its tip. */
interface Trail {
  readonly yaw: Node
  readonly pitch: Node
  readonly spade: Node
  /** +1 for the right trail, -1 for the left. */
  readonly side: number
}

/** A model with a mortar's tubes, which its gunner lays with the range dial (`Aim::Lob`): its dial, and the tube as drawn. */
export interface LobGun {
  readonly lob: Lob
  barrel(): { origin: Vector3; direction: Vector3 }
}

/** Whether `model` is a mortar's: the field mortar, or a mortar carrier. */
export function isLobGun(model: unknown): model is LobGun {
  return typeof model === 'object' && model !== null && 'lob' in model
}

/**
 * The field gun, drawn after the Swedish Haubits 77: a low carriage on tandem wheels, two split trails
 * forward to the tow end, and a long barrel in a cradle on a turning upper carriage with its own power
 * unit. The mount turns with the gun's traverse and the cradle lifts with its elevation, so the barrel's
 * line is the server's aim.
 *
 * Hitched (`TURRET_STOWED`) it folds for travel: the barrel swings round onto the lock over the rear,
 * then the trails close into a tow bar at the hitch and the firing pad lifts. Let go, it unfolds the same
 * way backwards. The fold is only drawn: the server fires only an unhitched gun.
 */
export class MortarModel extends TowedGun implements VehicleModel, LobGun {
  readonly lob = MORTAR_LOB
  private readonly pad: Node
  private readonly trails: Trail[]

  constructor(_id: number) {
    super(MORTAR_MODEL)
    this.spinners.push(...['FL', 'FR', 'RL', 'RR'].map((wheel) => this.named(`wheel_${wheel}`)))
    this.pad = this.named('pad')
    this.trails = [-1, 1].map((side) => {
      const label = side < 0 ? 'L' : 'R'
      return { yaw: this.named(`trail_${label}`), pitch: this.named(`pitch_${label}`), spade: this.named(`spade_${label}`), side }
    })
    this.seat.position.set(...MORTAR_SEAT_HEAD)
    this.mount.add(this.seat)
  }

  /**
   * Places the mortar and aims it. `turret` is the mount's yaw (hull frame), the elevation and whether
   * the gun is hitched. Its gunner is drawn sitting on the mount by `Game` (`seatFrame`).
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
      // Wheels turn with the ground they roll over.
      const ahead = this.forward.x * (position[0] - this.last.x) + this.forward.y * (position[1] - this.last.y) + this.forward.z * (position[2] - this.last.z)
      this.roll -= ahead / MORTAR_WHEEL_RADIUS
      const step = Math.max(0, now - this.updatedAt) / 1000 / STOW_SECONDS
      this.stow = stowed > this.stow ? Math.min(stowed, this.stow + step) : Math.max(stowed, this.stow - step)
    } else {
      // One first seen already hitched (or already set up) is drawn that way, not unfolding.
      this.stow = stowed
    }
    this.last.set(position[0], position[1], position[2])
    this.updatedAt = now
    this.placed = true
    for (const wheel of this.spinners) wheel.rotation.x = this.roll

    // Folding, the gun goes first and the trails follow; unfolding runs the same way back.
    const gun = smooth(0, 0.55, this.stow)
    const legs = smooth(0.45, 1, this.stow)
    const yaw = turret?.yaw ?? 0
    const pitch = turret?.pitch ?? 0
    this.mount.rotation.y = yaw + wrap(TRAVEL_YAW - yaw) * gun
    this.elevation.rotation.x = lerp(pitch, TRAVEL_PITCH, gun)
    for (const trail of this.trails) {
      trail.yaw.rotation.y = trail.side * lerp(TRAIL_OPEN, TRAIL_CLOSED, legs)
      trail.pitch.rotation.x = lerp(TRAIL_DOWN, TRAIL_RAISED, legs)
      // Upright to dig in, or folded back flat under the trail.
      trail.spade.rotation.x = lerp(-TRAIL_DOWN, -Math.PI / 2, legs)
    }
    this.pad.position.y = lerp(PAD_DOWN, PAD_UP, legs)

    // The barrel slides back along its own line and eases home.
    const since = (now - this.firedAt) / 1000
    this.recoiling.position.z = since < RECOIL_SECONDS ? RECOIL_STROKE * (1 - since / RECOIL_SECONDS) ** 2 : 0
  }
}
