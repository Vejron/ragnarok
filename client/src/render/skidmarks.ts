import { Color, Geometry, Mesh, ShaderMaterial, Vector3 } from '@ragnarok/engine'
import { GROUND_LIGHT_WGSL } from './groundlight'
import { TYRES } from './looks'

/** Seconds a mark takes to fade away (`crates/looks/src/tyres.rs`, as the rest of these). */
export const SKID_LIFE = TYRES.markLife
/** Shortest piece of a mark, metres: a wheel lays a new quad once it has moved this far. */
const MIN_STEP = TYRES.markStep
/** A wheel that jumps further than this between marks starts a new strip (a respawn, a teleport). */
const MAX_STEP = TYRES.markJump
/** Height of the mark above the ground it is laid on, metres. */
const LIFT = TYRES.markLift

// Each vertex carries its tint (colour and alpha) as a vertex colour and its birth time in `custom.x`.
// Lit as the flat ground under it is, so a mark darkens with the road at night and shows in headlights.
const WGSL = /* wgsl */ `
${GROUND_LIGHT_WGSL}

fn surface(s: Surface) -> vec4f {
  let age = clamp((params.now - s.custom.x) / params.life, 0.0, 1.0);
  let lit = groundLight(s.world, vec3f(0.0, 1.0, 0.0), 1.0);
  return vec4f(s.color.rgb / PI * lit, s.color.a * (1.0 - age));
}
`

/** Where a wheel's mark last ended: the two corners of its last edge and the point between them on the ground. */
interface Track {
  left: Vector3
  right: Vector3
  centre: Vector3
}

/** The corners of the edge being laid, worked out in place each call. */
const LEFT = new Vector3()
const RIGHT = new Vector3()

/**
 * Tyre marks on the ground: strips of quads, one strip per wheel, in a ring buffer of `capacity`
 * quads. Each mark fades out over `SKID_LIFE` seconds (in the shader, so nothing is touched per
 * frame) and its quad is reused once the ring comes round again.
 */
export class Skidmarks {
  readonly root: Mesh
  private readonly geometry: Geometry
  private readonly material: ShaderMaterial
  private readonly positions: Float32Array
  private readonly tints: Float32Array
  private readonly births: Float32Array
  /** Each wheel's track by its key, and tracks lifted, kept to be used again so marking makes no garbage. */
  private readonly tracks = new Map<number, Track>()
  private readonly spare: Track[] = []
  private readonly color = new Color()
  private next = 0
  private written = 0
  private time = 0

  constructor(readonly capacity = TYRES.marksKept, private readonly life = SKID_LIFE) {
    this.positions = new Float32Array(capacity * 4 * 3)
    this.tints = new Float32Array(capacity * 4 * 4)
    // Born long ago, so unused quads are fully faded.
    this.births = new Float32Array(capacity * 4).fill(-1e6)
    const index = new Uint32Array(capacity * 6)
    for (let quad = 0; quad < capacity; quad++) {
      const v = quad * 4
      index.set([v, v + 1, v + 2, v + 2, v + 1, v + 3], quad * 6)
    }
    // The geometry's custom attribute is four floats per vertex; the birth time is its x.
    this.geometry = new Geometry({ positions: this.positions, colors: this.tints, custom: new Float32Array(capacity * 4 * 4), indices: index })
    this.material = new ShaderMaterial({
      wgsl: WGSL,
      uniforms: { now: 0, life },
      vertexColors: true,
      blend: 'alpha',
      depthWrite: false,
      // Lifted off the ground it is laid on, in depth as well as in height.
      depthBias: 4,
      depthBiasSlope: 2,
      side: 'double',
    })
    this.root = new Mesh(this.geometry, this.material)
    this.root.frustumCulled = false
    this.root.renderOrder = 1
    for (let v = 0; v < capacity * 4; v++) this.geometry.custom![v * 4] = this.births[v]!
  }

  /** Quads laid so far, for tests; at most `capacity` are visible at once. */
  get laid() {
    return this.written
  }

  /**
   * Wheel `track` (a key of the caller's, one for each wheel) is marking the ground at `centre`, `width`
   * metres across along `side` (a unit vector), with `color` at `alpha`. Joins on to the wheel's last
   * mark if it has one.
   */
  mark(track: number, centre: Vector3, side: Vector3, width: number, color: number, alpha: number) {
    const left = LEFT.copy(centre).addScaledVector(side, -width / 2)
    const right = RIGHT.copy(centre).addScaledVector(side, width / 2)
    left.y += LIFT
    right.y += LIFT
    let last = this.tracks.get(track)
    if (last) {
      const step = last.centre.distanceTo(centre)
      if (step < MIN_STEP) return
      if (step <= MAX_STEP) this.quad(last.left, last.right, left, right, color, alpha)
    } else {
      last = this.spare.pop() ?? { left: new Vector3(), right: new Vector3(), centre: new Vector3() }
      this.tracks.set(track, last)
    }
    last.left.copy(left)
    last.right.copy(right)
    last.centre.copy(centre)
  }

  /** Wheel `track` stopped marking; its next mark starts a new strip. */
  lift(track: number) {
    const last = this.tracks.get(track)
    if (!last) return
    this.tracks.delete(track)
    this.spare.push(last)
  }

  private quad(a: Vector3, b: Vector3, c: Vector3, d: Vector3, color: number, alpha: number) {
    const quad = this.next
    this.next = (this.next + 1) % this.capacity
    this.written++
    this.color.setHex(color)
    this.corner(quad * 4, a, alpha)
    this.corner(quad * 4 + 1, b, alpha)
    this.corner(quad * 4 + 2, c, alpha)
    this.corner(quad * 4 + 3, d, alpha)
    // Only this quad's four vertices go to the GPU.
    this.geometry.needsUpdateRange(quad * 4, 4)
  }

  /** Writes vertex `v` at `at`, tinted the colour last set at `alpha`, born now. */
  private corner(v: number, at: Vector3, alpha: number) {
    const { positions, tints, color } = this
    positions[v * 3] = at.x
    positions[v * 3 + 1] = at.y
    positions[v * 3 + 2] = at.z
    tints[v * 4] = color.r
    tints[v * 4 + 1] = color.g
    tints[v * 4 + 2] = color.b
    tints[v * 4 + 3] = alpha
    this.births[v] = this.time
    this.geometry.custom![v * 4] = this.time
  }

  /** How faded quad `index` is now, 0 fresh to 1 gone, for tests. */
  ageOf(index: number) {
    return Math.min(1, Math.max(0, (this.time - this.births[index * 4]!) / this.life))
  }

  update(dt: number) {
    this.time += dt
    this.material.uniforms.now = this.time
    this.material.needsUpdate()
  }

  dispose() {
    this.geometry.dispose()
    this.material.dispose()
    this.root.removeFromParent()
  }
}
