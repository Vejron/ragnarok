import { Geometry, Group, InstancedMesh, boxGeometry, cylinderGeometry, mat4, type Material } from '@ragnarok/engine'
import { BASKET_BAND_RADIUS, BASKET_CHAINS_TOP, BASKET_HEIGHT, BASKET_POLE_RADIUS, BASKET_RADIUS, BASKET_TRAY, BASKET_TRAY_DEPTH } from '@/sim/consts'
import { TREE_BASKET, type DiscHole, type Tree } from '@/world'
import { painted } from './lines'
import { winter } from './season'
import { litMaterial } from './lit'

/*
 * Disc golf baskets and tees (GAME-MODES.md#disc-golf). A basket stands in the tiles as a tree of kind
 * `TREE_BASKET`, which makes it solid on the server and in the prediction, but it is no tree to look
 * at: it is drawn here, one instanced mesh a tile, to the sizes the server catches discs by
 * (`BASKET_*`). Its chains are drawn apart (`render/chains.ts`), as they move. The tees are the
 * manifest's (`WorldData.discGolf`): a pad on the ground at each, with a marker post beside it.
 */

const STEEL = 0x9aa1a6
const TRAY = 0x6f777c
const BAND = 0xf2c230
const PAD = 0x7d807c
const POST = 0x5d4a36
const MARK = 0xff6a1a

/** The upright bars of the tray's cage, and the straight pieces its rim is made of. */
const BARS = 12
const RIM_PIECES = 16

/** A ring of `pieces` straight bars `thick` metres square, `radius` out, lying level at height `y`. */
function ring(radius: number, y: number, thick: number, pieces: number, color: number): Geometry[] {
  const length = 2 * radius * Math.tan(Math.PI / pieces) + thick
  return Array.from({ length: pieces }, (_, i) => {
    const angle = (i / pieces) * Math.PI * 2
    return painted(boxGeometry(length, thick, thick).translate(0, 0, radius).rotateY(angle).translate(0, y, 0), color)
  })
}

/** A basket, its foot at the origin: the pole, the tray with its cage, and the band the chains hang from. */
export function basketGeometry(): Geometry {
  const rim = BASKET_TRAY + BASKET_TRAY_DEPTH
  const bars = Array.from({ length: BARS }, (_, i) => {
    const angle = ((i + 0.5) / BARS) * Math.PI * 2
    return painted(boxGeometry(0.012, BASKET_TRAY_DEPTH, 0.012).translate(0, BASKET_TRAY + BASKET_TRAY_DEPTH / 2, BASKET_RADIUS).rotateY(angle), TRAY)
  })
  return Geometry.merge([
    painted(cylinderGeometry(BASKET_POLE_RADIUS, BASKET_POLE_RADIUS * 1.2, BASKET_HEIGHT, 8).translate(0, BASKET_HEIGHT / 2, 0), STEEL),
    // The tray: a floor, a cage of bars round it and a rim on top of them.
    painted(cylinderGeometry(BASKET_RADIUS, BASKET_RADIUS * 0.8, 0.03, 16).translate(0, BASKET_TRAY - 0.015, 0), TRAY),
    ...bars,
    ...ring(BASKET_RADIUS, rim, 0.02, RIM_PIECES, STEEL),
    // The band: a yellow hoop over the chains, closed on top.
    painted(cylinderGeometry(BASKET_BAND_RADIUS, BASKET_BAND_RADIUS, BASKET_HEIGHT - BASKET_CHAINS_TOP, 16).translate(0, (BASKET_HEIGHT + BASKET_CHAINS_TOP) / 2, 0), BAND),
  ])
}

let shared: { basket: Geometry; tee: Geometry; material: Material } | undefined

function prototypes() {
  shared ??= { basket: basketGeometry(), tee: teeGeometry(), material: litMaterial({ vertexColors: true, snow: winter }) }
  return shared
}

/** One tile's baskets, among its `trees`: one instanced mesh, each basket culled on its own. */
export function buildBaskets(trees: readonly Tree[]): InstancedMesh[] {
  const baskets = trees.filter((tree) => tree.kind === TREE_BASKET)
  if (baskets.length === 0) return []
  const { basket, material } = prototypes()
  const mesh = new InstancedMesh(basket, material, baskets.length)
  const matrix = mat4.create()
  baskets.forEach((at, i) => mesh.setMatrixAt(i, mat4.compose(matrix, at.x, at.base, at.z, 0, 0, 0, 1, 1, 1, 1)))
  mesh.needsUpdate()
  mesh.levels = []
  mesh.castShadow = true
  mesh.receiveShadow = true
  mesh.userData.sharedGeometry = true
  mesh.userData.baskets = true
  return [mesh]
}

/** A tee pad's size, metres: across, and along the throw. */
const PAD_WIDTH = 1.6
const PAD_LENGTH = 3.2
/** Tees further than this from the eye are not drawn, metres. */
const TEE_REACH = 400

/** A tee, its middle at the origin and the hole away along -Z: a pad standing a little out of the ground, and a marked post at its back corner. */
function teeGeometry(): Geometry {
  const post = 1.1
  return Geometry.merge([
    // Proud of the ground by a hand's width, and deep enough to stay in it on a slope.
    painted(boxGeometry(PAD_WIDTH, 0.6, PAD_LENGTH).translate(0, -0.2, 0), PAD),
    painted(boxGeometry(0.09, post + 0.4, 0.09).translate(PAD_WIDTH / 2 + 0.25, (post - 0.4) / 2, PAD_LENGTH / 2), POST),
    painted(boxGeometry(0.11, 0.16, 0.11).translate(PAD_WIDTH / 2 + 0.25, post - 0.2, PAD_LENGTH / 2), MARK),
  ])
}

/** Where a tee is, metres, and which way its hole lies. */
interface Tee {
  x: number
  z: number
  yaw: number
}

/** Every tee of `holes`, turned towards its hole's first basket. */
export function teesOf(holes: readonly DiscHole[]): Tee[] {
  return holes.flatMap((hole) => {
    const basket = hole.baskets[0]
    if (!basket) return []
    // Turned about the vertical so the pad's -Z, the way of the throw, points at the basket.
    return hole.tees.map(([x, z]) => ({ x, z, yaw: Math.atan2(-(basket[0] - x), -(basket[1] - z)) }))
  })
}

/** The world's disc golf tees, drawn: all one instanced mesh, placed from the ground of the tiles that are loaded, as the bus stops are. */
export class TeePads {
  readonly root = new Group()
  private readonly tees: Tee[]
  private readonly mesh: InstancedMesh | null = null
  private readonly matrix = mat4.create()

  constructor(holes: readonly DiscHole[]) {
    this.tees = teesOf(holes)
    if (this.tees.length === 0) return
    const { tee, material } = prototypes()
    this.mesh = new InstancedMesh(tee, material, this.tees.length)
    this.mesh.count = 0
    this.mesh.receiveShadow = true
    this.mesh.userData.sharedGeometry = true
    this.root.add(this.mesh)
  }

  /** The height a tee's pad lies at: the highest ground under its middle and its corners, so no part of it is buried on a slope. Null where the ground is not loaded. */
  private level(tee: Tee, ground: (x: number, z: number) => number | null): number | null {
    const [sin, cos] = [Math.sin(tee.yaw), Math.cos(tee.yaw)]
    let top: number | null = ground(tee.x, tee.z)
    if (top === null) return null
    for (const [dx, dz] of [[-1, -1], [1, -1], [-1, 1], [1, 1]] as const) {
      const [lx, lz] = [(dx * PAD_WIDTH) / 2, (dz * PAD_LENGTH) / 2]
      // The pad's frame turned about the vertical by its yaw.
      const y = ground(tee.x + lx * cos + lz * sin, tee.z - lx * sin + lz * cos)
      if (y !== null) top = Math.max(top, y)
    }
    return top
  }

  /** Places every tee nearer the eye than `fog` metres whose ground is loaded: `ground` is its height, or null where the tile is not there yet. */
  update(eye: { x: number; z: number }, fog: number, ground: (x: number, z: number) => number | null) {
    const mesh = this.mesh
    if (!mesh) return
    let count = 0
    for (const tee of this.tees) {
      if (Math.hypot(tee.x - eye.x, tee.z - eye.z) > Math.min(TEE_REACH, fog)) continue
      const y = this.level(tee, ground)
      if (y === null) continue
      const half = tee.yaw / 2
      mat4.compose(this.matrix, tee.x, y, tee.z, 0, Math.sin(half), 0, Math.cos(half), 1, 1, 1)
      mesh.setMatrixAt(count++, this.matrix)
    }
    mesh.count = count
    mesh.needsUpdate()
  }
}
