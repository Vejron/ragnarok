import { Geometry, Group, Material, Mesh, ringGeometry } from '@ragnarok/engine'
import type { Trajectory } from '@/sim/grenade'

/** Points a path can have: the fuse in ticks over the sampling stride, with room to spare. */
const MAX_POINTS = 100
/** Drawn over everything, so a wall or a car in front of the arc never hides it. */
const ON_TOP = 999
/** The ribbon's width as a share of how far it is from the eye, so it looks as wide near and far, and the least and most it is, metres. */
const WIDTH_PER_METRE = 0.008
const WIDTH_LEAST = 0.045
const WIDTH_MOST = 0.6
/** The ribbon's colour in flight, linear, and how solid it is there and along the bounce and roll after the first landing. */
const COLOUR: [number, number, number] = [1, 0.93, 0.72]
const FLIGHT_ALPHA = 0.85
const ROLL_ALPHA = 0.3
/** The ribbon comes in over this many points from the hand, so it does not cover what is held. */
const FADE_IN = 3

type Point = { readonly x: number; readonly y: number; readonly z: number }

/**
 * The arc of what is about to be thrown or dropped (a grenade, a disc, a plane's bomb), drawn while it
 * is in hand or on the rack: a ribbon along the path, turned to face the eye all the way, bright up to
 * where it first lands and fainter for the bounce and roll after it, with a ring where it ends up.
 */
export class TrajectoryView {
  readonly root = new Group()
  private readonly positions = new Float32Array(MAX_POINTS * 2 * 3)
  private readonly colors = new Float32Array(MAX_POINTS * 2 * 4)
  private readonly geometry: Geometry
  private readonly material = new Material({ vertexColors: true, lit: false, blend: 'alpha', depthTest: false, depthWrite: false, fog: false, side: 'double' })
  private readonly ribbon: Mesh
  private readonly ring = ringGeometry(0.28, 0.42, 24)
  private readonly ringMaterial = new Material({ color: 0xffd54a, lit: false, blend: 'alpha', opacity: 1, depthTest: false, depthWrite: false, fog: false, side: 'double' })
  private readonly landing: Mesh

  constructor() {
    // Two vertices a point, one each side of the path, and two triangles between each pair of points.
    const indices = new Uint32Array((MAX_POINTS - 1) * 6)
    for (let i = 0; i < MAX_POINTS - 1; i++) indices.set([i * 2, i * 2 + 1, i * 2 + 2, i * 2 + 1, i * 2 + 3, i * 2 + 2], i * 6)
    this.geometry = new Geometry({ positions: this.positions, indices })
    this.geometry.colors = this.colors
    this.ribbon = new Mesh(this.geometry, this.material)
    this.ribbon.renderOrder = ON_TOP
    this.ribbon.frustumCulled = false
    this.root.add(this.ribbon)
    this.landing = new Mesh(this.ring, this.ringMaterial)
    this.landing.rotation.x = -Math.PI / 2
    this.landing.renderOrder = ON_TOP
    this.landing.frustumCulled = false
    this.landing.visible = false
    this.root.add(this.landing)
    this.root.visible = false
  }

  /** How many points of the last path shown are drawn, for tests. */
  shown = 0

  /** Shows `path` as seen from `eye`, or hides the view when it is null. Call every frame: the ribbon is turned to the eye. */
  set(path: Trajectory | null, eye: Point = { x: 0, y: 0, z: 0 }) {
    this.root.visible = path !== null
    if (!path) return
    const points = path.points
    const count = Math.min(points.length, MAX_POINTS)
    this.shown = count
    for (let i = 0; i < MAX_POINTS; i++) {
      // Points past the path's end lie on its last one: triangles of no size.
      const k = Math.min(i, count - 1)
      const [x, y, z] = points[k]!
      const before = points[Math.max(k - 1, 0)]!
      const after = points[Math.min(k + 1, count - 1)]!
      // Along the path, and across it as the eye sees it.
      const [tx, ty, tz] = [after[0] - before[0], after[1] - before[1], after[2] - before[2]]
      const [ex, ey, ez] = [eye.x - x, eye.y - y, eye.z - z]
      let [sx, sy, sz] = [ty * ez - tz * ey, tz * ex - tx * ez, tx * ey - ty * ex]
      const length = Math.hypot(sx, sy, sz)
      // Seen end on (or a path of one point) it has no side: level across the path will do.
      if (length < 1e-6) [sx, sy, sz] = [1, 0, 0]
      else [sx, sy, sz] = [sx / length, sy / length, sz / length]
      const half = Math.min(WIDTH_MOST, Math.max(WIDTH_LEAST, Math.hypot(ex, ey, ez) * WIDTH_PER_METRE)) / 2
      this.positions.set([x + sx * half, y + sy * half, z + sz * half, x - sx * half, y - sy * half, z - sz * half], i * 6)
      const alpha = i >= count ? 0 : (k < path.flying ? FLIGHT_ALPHA : ROLL_ALPHA) * Math.min(1, k / FADE_IN)
      this.colors.set([...COLOUR, alpha, ...COLOUR, alpha], i * 8)
    }
    this.geometry.needsUpdate()
    this.landing.visible = path.firstImpact !== null
    if (path.firstImpact) this.landing.position.set(path.firstImpact[0], path.firstImpact[1] + 0.05, path.firstImpact[2])
  }

  dispose() {
    this.geometry.dispose()
    this.material.dispose()
    this.ring.dispose()
    this.ringMaterial.dispose()
    this.root.removeFromParent()
  }
}
