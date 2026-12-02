/**
 * The arcs drawn ahead of what the local player is about to throw, fire or drop: a grenade in hand, a
 * mortar's bomb, or a plane's bomb, where each would land if let go now.
 */

import { Matrix4, Vector3 } from '@ragnarok/engine'
import type { VehicleModel } from '@/render/car'
import { isLobGun, type LobGun } from '@/render/mortar'
import type { MortarArc } from '@/render/mortar-arc'
import { PlaneModel } from '@/render/plane'
import type { TrajectoryView } from '@/render/trajectory'
import type { VehicleFx } from '@/render/tyres'
import { BOMB_RADIUS, PLANE_BOMB_MIN_HEIGHT } from '@/sim/consts'
import { discArc } from '@/sim/disc'
import { dropTrajectory, throwTrajectory, type Trajectory } from '@/sim/grenade'
import type { SimMotor } from '@/sim/motor'
import type { SeatView } from '@/seats'

/** What the arcs are worked out from this frame. */
export interface Aim {
  motor: SimMotor | null
  /** The seat's arc, when seated. */
  arc: SeatView['arc'] | null
  /** A plane's pilot looks down the bomb sight: its bomb's landing shows as a ring rather than an arc. */
  bombsight: boolean
  /** The vehicle sat in: its model, its motion, and the bombs on its rack. */
  vehicle: { model: VehicleModel | undefined; motion: VehicleFx | undefined; bombs: number } | null
  /** A grenade in hand, free to throw: where from, and the look. */
  grenade: { eye: [number, number, number]; yaw: number; pitch: number } | null
  /** A disc golf disc in hand, free to throw: which, where from, the look, and whether it would be thrown high. */
  disc: { item: number; eye: [number, number, number]; yaw: number; pitch: number; high: boolean } | null
  groundAt: (x: number, z: number) => number
  /** Where the view is from: the arc's ribbon is turned to face it. */
  eye: { readonly x: number; readonly y: number; readonly z: number }
}

/** A disc's arc is sampled every this many ticks, and worked out anew at most every this many frames. */
const DISC_EVERY = 4
const DISC_FRAMES = 2

export class Arcs {
  /** The disc's arc last worked out, what it was worked out for, and the frames since. */
  private discKey = ''
  private discPath: Trajectory | null = null
  private discAge = 0

  constructor(private readonly trajectory: TrajectoryView, private readonly mortarArc: MortarArc) {}

  update({ motor, arc, bombsight, vehicle, grenade, disc, groundAt, eye }: Aim) {
    const castRay = (origin: [number, number, number], dir: [number, number, number], max: number) => motor!.castRay(origin, dir, max)
    const model = vehicle?.model
    const lob = motor && arc === 'mortar' && isLobGun(model) ? model : null
    const bombs = motor && arc === 'bombs' && vehicle ? this.bombPath(vehicle, castRay, groundAt) : null
    // Seen from above, through the bomb sight, the arc would be a line; the ring marks where it ends.
    if (bombsight && arc === 'bombs') this.mortarArc.set(bombs, BOMB_RADIUS)
    else this.mortarArc.set(lob ? this.mortarPath(lob, castRay) : null, lob?.lob.radius ?? 0)
    if (motor && arc === 'mortar') this.trajectory.set(null)
    else if (motor && arc === 'bombs' && vehicle) this.trajectory.set(bombsight ? null : bombs, eye)
    else if (motor && grenade) this.trajectory.set(throwTrajectory(castRay, grenade.eye, grenade.yaw, grenade.pitch), eye)
    else if (motor && disc) this.trajectory.set(this.discArc(motor, disc), eye)
    else this.trajectory.set(null)
    if (!disc) this.discKey = ''
  }

  /**
   * Where a full, pure throw of the disc in hand would fly and come to lie. The whole flight is stepped
   * for it (hundreds of rays), so it is kept while the aim stands still, and worked out anew at most
   * every other frame while it moves.
   */
  private discArc(motor: SimMotor, disc: NonNullable<Aim['disc']>): Trajectory | null {
    const key = `${disc.item}:${disc.high}:${disc.yaw.toFixed(3)}:${disc.pitch.toFixed(3)}:${disc.eye.map((v) => v.toFixed(1)).join(',')}`
    this.discAge++
    if (key !== this.discKey && (this.discKey === '' || this.discAge >= DISC_FRAMES)) {
      this.discKey = key
      this.discAge = 0
      this.discPath = discArc(motor.discPath(disc.item, disc.eye, disc.yaw, disc.pitch, disc.high, DISC_EVERY))
    }
    return this.discPath
  }

  /** For a mortar's gunner: where a bomb fired now would land, from the tube's muzzle at its bomb's muzzle speed. */
  private mortarPath(gun: LobGun, castRay: Parameters<typeof dropTrajectory>[0]) {
    const { origin, direction } = gun.barrel()
    const start = origin.clone().addScaledVector(direction, gun.lob.length)
    const velocity = direction.clone().multiplyScalar(gun.lob.speed)
    // Only where it first lands matters: the bomb flies its whole lifetime, as the real one does.
    return dropTrajectory(castRay, [start.x, start.y, start.z], [velocity.x, velocity.y, velocity.z], 3, gun.lob.ttl)
  }

  /** For a plane's pilot with bombs on the rack and room under them: where one let go now would land. */
  private bombPath(vehicle: NonNullable<Aim['vehicle']>, castRay: Parameters<typeof dropTrajectory>[0], groundAt: Aim['groundAt']) {
    const { model: plane, motion, bombs } = vehicle
    if (!(plane instanceof PlaneModel) || !motion || bombs === 0) return null
    plane.root.updateMatrixWorld(true)
    const start = new Vector3(...plane.bombPivot).applyMatrix4(new Matrix4().fromArray(plane.root.matrixWorld))
    if (start.y - groundAt(start.x, start.z) < PLANE_BOMB_MIN_HEIGHT) return null
    const velocity = motion.velocity
    return dropTrajectory(castRay, [start.x, start.y, start.z], [velocity.x, velocity.y, velocity.z])
  }
}
