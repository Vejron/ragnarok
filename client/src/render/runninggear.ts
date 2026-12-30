import { Mesh, Vector3, type Geometry, type Material, type Node } from '@ragnarok/engine'
import { wrapAngle } from '@/net/codec'
import { FAR_WHEELS, type Tracks } from './looks'
import { smoothstep } from '@/math'
import { WHEEL_FOLLOW } from './car'
import { BendingTrack, linksPerMetre, trackMaterial } from './tracks'

/** From how far off the wheels start to be drawn back towards where they are modelled, metres, to be there when the plain ones take over. */
const RIDE_FADE = FAR_WHEELS - 10
/** How far a wheel moves before the track is bent after it, metres. */
const BENT = 0.001

/** How low `geometry` reaches, metres. */
function lowest(geometry: Geometry) {
  let low = Infinity
  for (let i = 1; i < geometry.positions.length; i += 3) low = Math.min(low, geometry.positions[i]!)
  return low
}

/**
 * The tracks and road wheels of one tracked hull, turned by how it is drawn moving. Wheels roll with the
 * movement of each track (so turning on the spot rolls them in opposite directions), and each track's
 * links run round with them (`tracks.ts`), the sprocket's teeth staying between the links. A vehicle
 * built of two cars has one for each, the rear car's nodes named with `prefix` before the usual names.
 *
 * On a kind drawn on its springs (`settled`) the road wheels ride up and down with the ground under them and
 * the track bends with them (`setHeights`); the sprocket and the idler stay on the hull.
 *
 * A side whose track has been shot off (`setOff`) is drawn without it, and without the road wheels that went
 * with it: the others stand on the ground themselves and roll as it goes by, and the sprocket and the idler are still.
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
  private readonly tracks: { mesh: Mesh; part: Geometry; material: Material; side: number; perMetre: number }[] = []
  /** The sides whose track is off, left then right. */
  private readonly bare = [false, false]
  /** How far its road wheels come down with no track under them, metres. */
  private drop = 0
  private roll = { left: 0, right: 0 }
  private placed = false
  private lastYaw = 0
  private readonly last = new Vector3()
  private readonly forward = new Vector3()
  /**
   * Its road wheels, when they are drawn on their springs: where each is modelled, its height in the hull's
   * frame, and how far up from there it is drawn now, metres.
   */
  private readonly hubs: { node: Node; home: number; lift: number }[] = []
  /** Each side's road wheels (of `hubs`), left then right, front first, and which of them are off, a bit each. */
  private readonly road: Node[][] = [[], []]
  private readonly off = [0, 0]
  /** Where each of `hubs` is, `x` then `z` in the hull's frame, for the springs to be read under (`Motor.wheelHeights`). */
  readonly hubPoints: Float32Array
  /** The track of each side, which of `hubs` its wheels are, front first, and how far up it was last bent to each. */
  private readonly bending: { track: BendingTrack; wheels: number[]; lifts: Float32Array }[] = []
  /** How much of their riding is drawn at the distance it is seen from: 1 near, 0 where the plain wheels take over. */
  private near = 1
  /** How far off it was last seen from, metres. */
  private metres = 0

  /**
   * The running gear in `model`, its links drawn as `look` has them, on wheels of `wheelRadius` and tracks `trackHalf` out, metres.
   * `settled` is how high in the hull's frame the physics has a wheel's middle on flat ground, for a kind drawn on
   * its springs; without it the wheels stay where they are modelled.
   */
  constructor(model: Node, look: Tracks | null, private readonly wheelRadius: number, private readonly trackHalf: number, prefix = '', private readonly settled: number | null = null) {
    const wheels = new RegExp(`^${prefix}wheel_([LR])_`)
    const tracks = new RegExp(`^${prefix}track_([LR])$`)
    model.traverse((node) => {
      // A wheel of several materials is a node with a mesh for each, named as it is: they turn with it.
      const wheel = node.parent && wheels.test(node.parent.name) ? null : wheels.exec(node.name)
      if (wheel) this.spinners.push({ node, side: wheel[1] === 'L' ? -1 : 1, gearing: typeof node.userData.gearing === 'number' ? node.userData.gearing : 1 })
      const track = tracks.exec(node.name)
      if (track && node instanceof Mesh && look) {
        node.material = trackMaterial(look)
        this.tracks.push({ mesh: node, part: node.geometry, material: node.material, side: track[1] === 'L' ? -1 : 1, perMetre: linksPerMetre(node.geometry) })
      }
    })
    this.farWheels = model.getObjectByName(`${prefix}wheel_far`) ?? null
    // The sprocket and the idler have a gearing of their own; the rest are road wheels.
    if (settled !== null) for (const { node } of this.spinners) if (node.userData.gearing === undefined) this.hubs.push({ node, home: node.position.y, lift: 0 })
    this.hubPoints = Float32Array.from(this.hubs.flatMap(({ node }) => [node.position.x, node.position.z]))
    for (const [letter, side] of [['L', -1], ['R', 1]] as const) {
      const mesh = model.getObjectByName(`${prefix}track_${letter}`)
      const wheels = this.hubs.map((_, index) => index).filter((index) => this.hubs[index]!.node.position.x * side > 0)
      if (!(mesh instanceof Mesh) || wheels.length === 0) continue
      wheels.sort((a, b) => this.hubs[a]!.node.position.z - this.hubs[b]!.node.position.z)
      this.road[side < 0 ? 0 : 1]!.push(...wheels.map((index) => this.hubs[index]!.node))
      this.drop = this.hubs[wheels[0]!]!.home - wheelRadius - lowest(mesh.geometry)
      const road = wheels.map((index) => ({ y: this.hubs[index]!.home, z: this.hubs[index]!.node.position.z, radius: wheelRadius }))
      this.bending.push({ track: new BendingTrack(mesh, road), wheels, lifts: new Float32Array(wheels.length) })
    }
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
    for (const { node, side, gearing } of this.spinners) {
      // With no track round them the sprocket and the idler have nothing to turn with.
      if (node.userData.gearing !== undefined && this.bare[side < 0 ? 0 : 1]) continue
      node.rotation.x = (side < 0 ? this.roll.left : this.roll.right) * gearing
    }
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

  /** Whether its wheels are drawn on their springs, near enough to see. */
  get rides() {
    return this.hubs.length > 0 && this.near > 0
  }

  /**
   * Where each road wheel's spring holds its middle, its height in the hull's frame, metres, in the order of
   * `hubPoints` (`Motor.wheelHeights`): the wheels follow it over `dt` seconds, and the track bends with them.
   * Null lets them back to where they are modelled, settled on flat ground.
   */
  setHeights(heights: ArrayLike<number> | null, dt: number) {
    const follow = 1 - Math.exp(-dt / WHEEL_FOLLOW)
    this.hubs.forEach((hub, index) => {
      const height = heights?.[index] ?? Number.NaN
      const bare = this.bare[hub.node.position.x < 0 ? 0 : 1] ? this.drop : 0
      const wanted = (Number.isFinite(height) ? height - this.settled! - bare : 0) * this.near
      hub.lift += (wanted - hub.lift) * follow
      hub.node.position.y = hub.home + hub.lift
    })
    for (const { track, wheels, lifts } of this.bending) {
      if (wheels.every((index, at) => Math.abs(this.hubs[index]!.lift - lifts[at]!) < BENT)) continue
      wheels.forEach((index, at) => (lifts[at] = this.hubs[index]!.lift))
      track.bend(lifts)
    }
  }

  /** How many road wheels it has a side. */
  get roadWheels() {
    return this.road[0]!.length
  }

  /** The track of `side` (0 left, 1 right): where it is on the vehicle, and its shape as modelled. */
  trackOf(side: number): { mesh: Mesh; part: Geometry } | undefined {
    return this.tracks.find((track) => track.side < 0 === (side === 0))
  }

  /**
   * Shows the track of `side` (0 left, 1 right) as on or off, and its road wheels but for those in `wheels`, a bit
   * each, the front one lowest. Returns the wheels that have come off since it was last told.
   */
  setOff(side: number, track: boolean, wheels: number): Node[] {
    if (this.bare[side] === track && this.off[side] === wheels) return []
    const lost = this.road[side]!.filter((_, index) => (wheels & ~this.off[side]! & (1 << index)) !== 0)
    this.bare[side] = track
    this.off[side] = wheels
    const part = this.trackOf(side)
    if (part) part.mesh.visible = !track
    this.setDistance(this.metres)
    return lost
  }

  /**
   * Draws the wheels for an eye `metres` off: the turning wheels near, and from further than
   * `FAR_WHEELS` the model's coarse ones in their place, which stand still. Those are all one part, so a
   * hull with a wheel off keeps its own at any distance.
   */
  setDistance(metres: number) {
    this.metres = metres
    this.near = 1 - smoothstep(RIDE_FADE, FAR_WHEELS, metres)
    const far = metres > FAR_WHEELS && this.farWheels !== null && this.off[0] === 0 && this.off[1] === 0
    if (this.farWheels) this.farWheels.visible = far
    for (const { node } of this.spinners) node.visible = !far
    this.road.forEach((road, side) => road.forEach((node, index) => (node.visible &&= (this.off[side]! & (1 << index)) === 0)))
  }

  /** Frees the tracks' own materials and shapes. */
  dispose() {
    for (const { track } of this.bending) track.dispose()
    for (const { material } of this.tracks) material.dispose()
  }
}
