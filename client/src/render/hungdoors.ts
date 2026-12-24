import { Vector3, type Node } from '@ragnarok/engine'
import type { Door } from '@/sim/vehicles'
import type { Debris } from './debris'
import { WEAR } from './looks'
import { throwNode } from './thrown'

/** The nodes a model's doors hang in, by their index in `VehicleDef.doors`: the driver's on the left, the passenger's, and the back one. */
const DOORS = ['door_FL', 'door_FR', 'door_B'] as const

/** How fast a drawn door follows the server's, per second, what share of the vehicle's velocity one torn off standing open keeps, and how hard a wreck's are blown off, m/s (`looks::wear`). */
const { doorFollow: DOOR_FOLLOW, tornKeeps: TORN_KEEPS, wreckOut: WRECK_OUT, wreckUp: WRECK_UP } = WEAR

/** How far open each door stands, as shares of its swing, and the bits of those that have come off (`Doors`). */
export interface DoorsOpen {
  left: number
  right: number
  back: number
  gone: number
}

/** A model's doors that swing on their hinges and come off (VEHICLES.md#doors). */
export class HungDoors {
  private readonly doors: { node: Node; def: Door; side: number; angle: number; gone: boolean; bit: number }[] = []
  /** Whether the vehicle has gone up and blown them all off: they stay off until it is renewed. */
  private blown = false
  /** Scratch: the velocity a torn-off door is thrown with. */
  private readonly leftBehind = new Vector3()

  constructor(private readonly root: Node, model: Node, defs: readonly Door[]) {
    defs.forEach((def, n) => {
      const node = model.getObjectByName(DOORS[n]!)
      if (node) this.doors.push({ node, def, side: def.hinge[0] < 0 ? -1 : 1, angle: 0, gone: false, bit: 1 << n })
    })
  }

  /** Whether it has any. */
  get any(): boolean {
    return this.doors.length > 0
  }

  /** How far each door is open, radians: for tests. */
  get angles(): readonly number[] {
    return this.doors.map((door) => door.angle)
  }

  /**
   * Swings each door over `dt` seconds towards how far open the server says it is, and throws off into
   * `debris` any that has come off; one put back by a repair hangs again.
   */
  swing(open: DoorsOpen, dt: number, debris: Debris | null, velocity: Vector3) {
    if (this.blown) return
    const follow = 1 - Math.exp(-DOOR_FOLLOW * dt)
    const shares = [open.left, open.right, open.back]
    this.doors.forEach((door, n) => {
      const { node, def, side } = door
      if (open.gone & door.bit) {
        if (door.gone) return
        // One that was standing open was torn off by what it snagged on, and stays there; a shut one
        // is thrown off with the vehicle.
        const torn = door.angle > 0.2 * def.swing
        this.shed(n, debris, torn ? this.leftBehind.copy(velocity).multiplyScalar(TORN_KEEPS) : velocity)
        return
      }
      if (door.gone) {
        door.gone = false
        node.visible = true
      }
      const want = shares[n]! * def.swing
      const next = door.angle + (want - door.angle) * follow
      door.angle = Math.abs(want - next) < 1e-3 ? want : next
      // One hung on the left swings out to the left, a turn the other way from the right one's: about
      // +Y on an upright hinge, about the car's length (+Z) for a gull wing, which lifts up and out.
      if (def.hang === 'roof') node.rotation.z = side * door.angle
      else node.rotation.y = side * door.angle
    })
  }

  /** Blows off every door still on as the vehicle goes up, harder than a crash throws them, or puts them back once it is renewed. */
  blow(wrecked: boolean, debris: Debris | null, velocity: Vector3) {
    if (wrecked === this.blown) return
    this.blown = wrecked
    this.doors.forEach((door, n) => {
      if (!wrecked) {
        door.node.visible = true
        door.gone = false
      } else if (!door.gone) this.shed(n, debris, velocity, WRECK_OUT, WRECK_UP)
    })
  }

  /** Hides door `n` and throws a copy of it off, out from the wall it hangs in. */
  private shed(n: number, debris: Debris | null, velocity: Vector3, out?: readonly number[], up?: readonly number[]) {
    const door = this.doors[n]!
    door.gone = true
    door.node.visible = false
    if (!debris) return
    const away = door.def.hang === 'back' ? new Vector3(0, 0.4, 1) : new Vector3(door.side, 0.4, 0)
    throwNode(this.root, door.node, debris, { away, velocity, rest: 0.05, out, up })
  }
}
