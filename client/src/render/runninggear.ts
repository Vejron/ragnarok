import { Mesh, Vector3, type Material, type Node } from '@ragnarok/engine'
import { wrapAngle } from '@/net/codec'
import { FAR_WHEELS, type Tracks } from './looks'
import { linksPerMetre, trackMaterial } from './tracks'

/**
 * The tracks and road wheels of one tracked hull, turned by how it is drawn moving. Wheels roll with the
 * movement of each track (so turning on the spot rolls them in opposite directions), and each track's
 * links run round with them (`tracks.ts`), the sprocket's teeth staying between the links. A vehicle
 * built of two cars has one for each, the rear car's nodes named with `prefix` before the usual names.
 */
export class RunningGear {
  /**
   * The wheels of each side, and how far each turns for a turn of a road wheel (its `gearing` in the
   * model, written by `tracked_wheels` in tools/vehicles/common.py): the track goes round the sprocket
   * and the idler on its own thickness, and the sprocket turns a tooth for each link that goes by.
   */
  private readonly spinners: { node: Node; side: number; gearing: number }[] = []
  /** Its wheels as drawn from further off than `FAR_WHEELS`: plain discs that do not turn (`wheel_far`). */
  private readonly farWheels: Node | null
  /** Each side's track, its own material scrolled by how far that side has rolled (`tracks.ts`). */
  private readonly tracks: { material: Material; side: number; perMetre: number }[] = []
  private roll = { left: 0, right: 0 }
  private placed = false
  private lastYaw = 0
  private readonly last = new Vector3()
  private readonly forward = new Vector3()

  /** The running gear in `model`, its links drawn as `look` has them, on wheels of `wheelRadius` and tracks `trackHalf` out, metres. */
  constructor(model: Node, look: Tracks | null, private readonly wheelRadius: number, private readonly trackHalf: number, prefix = '') {
    const wheels = new RegExp(`^${prefix}wheel_([LR])_`)
    const tracks = new RegExp(`^${prefix}track_([LR])$`)
    model.traverse((node) => {
      const wheel = wheels.exec(node.name)
      if (wheel) this.spinners.push({ node, side: wheel[1] === 'L' ? -1 : 1, gearing: typeof node.userData.gearing === 'number' ? node.userData.gearing : 1 })
      const track = tracks.exec(node.name)
      if (track && node instanceof Mesh && look) {
        node.material = trackMaterial(look)
        this.tracks.push({ material: node.material, side: track[1] === 'L' ? -1 : 1, perMetre: linksPerMetre(node.geometry) })
      }
    })
    this.farWheels = model.getObjectByName(`${prefix}wheel_far`) ?? null
    this.setDistance(0)
  }

  /** Rolls the wheels and tracks as far as the hull, now at `position` and turned by `turn`, has gone since it was last drawn. */
  follow(position: { x: number; y: number; z: number }, turn: { x: number; y: number; z: number; w: number }) {
    this.forward.set(0, 0, -1).applyQuaternion(turn)
    const yaw = Math.atan2(-this.forward.x, -this.forward.z)
    if (this.placed) {
      const ahead = this.forward.x * (position.x - this.last.x) + this.forward.y * (position.y - this.last.y) + this.forward.z * (position.z - this.last.z)
      const turned = wrapAngle(yaw - this.lastYaw) * this.trackHalf
      // Turning left (+yaw) holds the left track back and drives the right one on.
      this.roll.left -= (ahead - turned) / this.wheelRadius
      this.roll.right -= (ahead + turned) / this.wheelRadius
    }
    this.last.set(position.x, position.y, position.z)
    this.lastYaw = yaw
    this.placed = true
    for (const { node, side, gearing } of this.spinners) node.rotation.x = (side < 0 ? this.roll.left : this.roll.right) * gearing
    // The links run round each loop as far as its wheels' rims do: the ground run back as the hull goes on.
    for (const { material, side, perMetre } of this.tracks) {
      const ahead = -(side < 0 ? this.roll.left : this.roll.right) * this.wheelRadius * perMetre
      // Kept within one turn of the texture, where a float's steps are fine.
      const offset = ahead - Math.floor(ahead)
      if (offset === material.uvOffset[0]) continue
      material.uvOffset[0] = offset
      material.needsUpdate()
    }
  }

  /**
   * Draws the wheels for an eye `metres` off: the turning wheels near, and from further than
   * `FAR_WHEELS` the model's coarse ones in their place, which stand still.
   */
  setDistance(metres: number) {
    if (!this.farWheels) return
    const far = metres > FAR_WHEELS
    this.farWheels.visible = far
    for (const { node } of this.spinners) node.visible = !far
  }

  /** Frees the tracks' own materials. */
  dispose() {
    for (const { material } of this.tracks) material.dispose()
  }
}
