import { Group, type Geometry, type Material, type Node, Quaternion, Vector3 } from '@ragnarok/engine'

/** What a piece leaves behind it as it flies: `drop` is called at its place every `every` seconds until it is `until` seconds old. */
export interface Trail {
  every: number
  until: number
  drop(at: { readonly x: number; readonly y: number; readonly z: number }): void
}

interface Piece {
  object: Node
  velocity: Vector3
  /** Angular velocity, rad/s, about world axes. */
  spin: Vector3
  /** Height of its centre above the ground when it lies there, metres. */
  rest: number
  age: number
  life: number
  /** Geometry and materials made for this piece alone, freed with it. */
  owned: readonly (Geometry | Material)[]
  /** Seconds at the end of its life it spends sinking into the ground rather than shrinking; 0 to shrink. */
  sink: number
  /** How far it sinks, metres: a little more than it is big. */
  depth: number
  scale: { x: number; y: number; z: number }
  trail: Trail | null
  /** Seconds flown since it last left something behind. */
  since: number
}

/** Seconds a piece takes to shrink away at the end of its life. */
const SHRINK = 1.0
/** Slower than this, m/s, a piece leaves no trail: it has landed, or hangs at the top of its arc. */
const TRAIL_SPEED = 2.5
const GRAVITY = 9.8

/**
 * Loose parts that come off vehicles: a bumper, a door, a wheel. Each is thrown, tumbles, bounces
 * on the ground and comes to rest, then shrinks away. Nothing collides with them; they are only
 * drawn.
 */
/** A piece landing slower than this, m/s, or lying lower than this when at rest (metres: about half its size), is not heard. */
const LANDING_SPEED = 4
const LANDING_REST = 0.15

export class Debris {
  readonly root = new Group()
  private readonly pieces: Piece[] = []
  private readonly turn = new Quaternion()
  private readonly axis = new Vector3()

  /** Ground height under a point. */
  groundAt: (x: number, z: number) => number = () => 0
  /** A piece about `size` metres across struck the ground at `(x, y, z)` at `speed` m/s: heard landing. */
  landed: (x: number, y: number, z: number, size: number, speed: number) => void = () => {}

  constructor(private readonly capacity = 40) {}

  get count() {
    return this.pieces.length
  }

  /**
   * Throws `object` (already placed in world space) with `velocity` and `spin`, for `life` seconds.
   * `owned` is geometry and materials made for it alone, freed when it goes. With `sink`, it spends its
   * last `sink` seconds sinking slowly into the ground instead of shrinking away. With `trail`, it
   * leaves something behind it while it flies (smoke, off a blast's fragments).
   */
  throw(object: Node, velocity: Vector3, spin: Vector3, rest: number, life = 8, owned: readonly (Geometry | Material)[] = [], sink = 0, trail: Trail | null = null) {
    if (this.pieces.length >= this.capacity) this.drop(0)
    this.root.add(object)
    const depth = rest * 2 + Math.max(object.scale.x, object.scale.y, object.scale.z) + 0.1
    this.pieces.push({ object, velocity: velocity.clone(), spin: spin.clone(), rest, age: 0, life, owned, sink, depth, scale: { x: object.scale.x, y: object.scale.y, z: object.scale.z }, trail, since: 0 })
  }

  private drop(index: number) {
    const [piece] = this.pieces.splice(index, 1)
    piece!.object.removeFromParent()
    for (const thing of piece!.owned) thing.dispose()
  }

  update(dt: number) {
    for (let i = this.pieces.length - 1; i >= 0; i--) {
      const piece = this.pieces[i]!
      piece.age += dt
      if (piece.age >= piece.life) {
        this.drop(i)
        continue
      }
      const { object, velocity, spin } = piece
      const left = piece.life - piece.age
      if (left < piece.sink) {
        object.position.y -= (dt / piece.sink) * piece.depth
        continue
      }
      velocity.y -= GRAVITY * dt
      object.position.addScaledVector(velocity, dt)
      const trail = piece.trail
      if (trail && piece.age < trail.until && velocity.lengthSq() > TRAIL_SPEED * TRAIL_SPEED) {
        piece.since += dt
        // One at most a frame: a long frame leaves a gap and not a clump.
        if (piece.since >= trail.every) {
          piece.since = 0
          trail.drop(object.position)
        }
      }
      const floor = this.groundAt(object.position.x, object.position.z) + piece.rest
      if (object.position.y < floor) {
        object.position.y = floor
        // Only a real blow is heard: not a small chip, and not one settling.
        if (-velocity.y > LANDING_SPEED && piece.rest >= LANDING_REST) this.landed(object.position.x, floor - piece.rest, object.position.z, piece.rest * 2, -velocity.y)
        velocity.y = Math.abs(velocity.y) > 1 ? Math.abs(velocity.y) * 0.3 : 0
        velocity.x *= 0.6
        velocity.z *= 0.6
        spin.multiplyScalar(0.6)
      }
      const rate = spin.length()
      if (rate > 1e-3) {
        this.turn.setFromAxisAngle(this.axis.copy(spin).divideScalar(rate), rate * dt)
        object.quaternion.premultiply(this.turn)
      }
      if (piece.sink === 0 && left < SHRINK) object.scale.set(piece.scale.x, piece.scale.y, piece.scale.z).multiplyScalar(Math.max(0.01, left / SHRINK))
    }
  }

  dispose() {
    while (this.pieces.length > 0) this.drop(0)
    this.root.removeFromParent()
  }
}
