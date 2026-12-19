import { Color, Geometry, Group, InstancedMesh, Mesh, ShaderMaterial, Texture, type DetailLevel, type Node, cylinderGeometry, icosphereGeometry, mat4 } from '@ragnarok/engine'
import { TREE_BIRCH, TREE_BASKET, TREE_SPRUCE, type Tree } from '@/world'
import { LEAF_SPRAY_PX, LEAF_SPRAY_SPREAD, LEAF_SPRAY_WIDTH, SPRAY_CLUSTER, SPRAY_PINE, SPRAY_SPRUCE, SPRAY_STRANDS, leafSpray, sprayCut, type SprayRegion } from './leafspray'
import { IMPOSTOR_ATLAS_PX, IMPOSTOR_FRAMES, IMPOSTOR_FRAME_PX, IMPOSTOR_MARGIN, IMPOSTOR_SHEET, IMPOSTOR_SPREAD, IMPOSTOR_TILES, bakeImpostor, emptyAtlas, type CutOut, type ImpostorAtlas, type ImpostorFrame } from './impostors'
import { buildRocks, isRock } from './rocks'
import type { Shore } from './shore'
import { winter } from './season'
import { WIND_HEADING } from '@/sim/wind'
import { TREE_YOUNG_SCALE } from '@/sim/consts'
import { TREES, treeTurn } from './looks'

/**
 * The tree archetypes. Each prototype is built in unit space (foot at the origin, `y` 0..1 over the
 * tree's height, crown radius 1) and placed per tree by scaling `(crown, height, crown)`, so the
 * trunk radii here are the real ones divided by the archetype's crown radius.
 */
const TRUNK_BARK = TREES.trunks.bark
const TRUNK_BIRCH = TREES.trunks.birch

export interface Part {
  /** `ellipsoid`: a low-poly sphere scaled by `(rx, ry, rz)`; `cone` and `trunk` span `y0..y1`. */
  shape: 'ellipsoid' | 'cone' | 'trunk'
  color: number
  y0: number
  y1?: number
  /** Ellipsoid radii in unit space; radius of the cone's base or the trunk. */
  rx?: number
  ry?: number
  x?: number
  z?: number
}

const PROTOTYPES: Record<number, Part[]> = Object.fromEntries(TREES.kinds as unknown as [number, Part[]][])

/**
 * Metres from the camera at which a tree changes how it is drawn: first from its solid to its impostor
 * (a picture of the solid from about where the camera is, `impostors.ts`), then to the same impostor
 * casting a cruder shadow. The view changes only at the first, and fades into it over `TREE_FADE`.
 * A forest is mostly far trees: drawn whole they were nine tenths of the frame's triangles. The
 * quality's `treeDetail` scales these.
 */
export const TREE_LEVELS_FROM: readonly number[] = TREES.levels
/** Metres before the impostor takes over in which the solid dissolves into it, pixel by pixel. */
export const TREE_FADE: number = TREES.fade
/** A tree's levels: the solid, and the impostor twice over. */
export const TREE_LEVELS = TREE_LEVELS_FROM.length + 1
/** The finest level a tree's shadow is cast from: trees take no shadow, so the two are never compared. */
const TREE_SHADOW_LEVEL = 1

/** How finely a tree is built: as seen near, for a middling tree's shadow, or for a far tree's. */
type Detail = 'full' | 'coarse' | 'shadow'

/** Sides of a cone and of a trunk at each detail. Only the full shape has its ends closed. */
const CONE_SIDES: Record<Detail, number> = { full: 12, coarse: 5, shadow: 6 }
const TRUNK_SIDES: Record<Detail, number> = { full: 6, coarse: 4, shadow: 3 }
/**
 * How much wider a coarse crown is made, so its outline covers about what the round one did: an
 * icosahedron's faces and a bipyramid's lie well inside the sphere their corners are on.
 */
const CROWN_SWELL: Record<Detail, number> = { full: 1, coarse: 1.08, shadow: 1.12 }

/** Eight triangles on the unit sphere, wound as the icosphere is. */
function octahedronGeometry(): Geometry {
  const positions = new Float32Array([1, 0, 0, -1, 0, 0, 0, 1, 0, 0, -1, 0, 0, 0, 1, 0, 0, -1])
  const indices: number[] = []
  for (const sx of [0, 1]) for (const sy of [2, 3]) for (const sz of [4, 5]) {
    const outward = (sx === 0) === ((sy === 2) === (sz === 4))
    indices.push(sx, outward ? sy : sz, outward ? sz : sy)
  }
  return new Geometry({ positions, indices: new Uint16Array(indices) })
}

/**
 * Twelve triangles on the unit sphere: a hexagon round the middle with a point above and below, wound
 * as the cone is. Seen from the sun it is a hexagon, round enough for a far tree's shadow, where the
 * octahedron it replaced cast a diamond.
 */
function bipyramidGeometry(): Geometry {
  const sides = 6
  const positions: number[] = []
  for (let i = 0; i < sides; i++) {
    const t = (i / sides) * Math.PI * 2
    positions.push(Math.sin(t), 0, Math.cos(t))
  }
  positions.push(0, 1, 0, 0, -1, 0)
  const indices: number[] = []
  for (let i = 0; i < sides; i++) {
    const next = (i + 1) % sides
    indices.push(sides, i, next, sides + 1, next, i)
  }
  return new Geometry({ positions: new Float32Array(positions), indices: new Uint16Array(indices) })
}

/** The side of a cylinder along Y, centred on the origin, without its ends; a cone when `top` is 0. */
function tubeGeometry(top: number, bottom: number, height: number, sides: number): Geometry {
  const positions: number[] = []
  const indices: number[] = []
  const half = height / 2
  for (let i = 0; i < sides; i++) {
    const t = (i / sides) * Math.PI * 2
    positions.push(bottom * Math.sin(t), -half, bottom * Math.cos(t))
  }
  if (top <= 0) {
    positions.push(0, half, 0)
    for (let i = 0; i < sides; i++) indices.push(sides, i, (i + 1) % sides)
  } else {
    for (let i = 0; i < sides; i++) {
      const t = (i / sides) * Math.PI * 2
      positions.push(top * Math.sin(t), half, top * Math.cos(t))
    }
    for (let i = 0; i < sides; i++) {
      const next = (i + 1) % sides
      indices.push(sides + i, i, next, sides + i, next, sides + next)
    }
  }
  return new Geometry({ positions: new Float32Array(positions), indices: new Uint16Array(indices) })
}

/**
 * The parts a tree is made of at `detail`. For a far tree's shadow its crowns are one crown round them
 * all, and its cones one cone, in the colour of the widest.
 */
function partsAt(parts: readonly Part[], detail: Detail): Part[] {
  if (detail !== 'shadow') return [...parts]
  const out = parts.filter((part) => part.shape === 'trunk')
  const crowns = parts.filter((part) => part.shape === 'ellipsoid')
  if (crowns.length) {
    const widest = crowns.reduce((a, b) => (b.rx! > a.rx! ? b : a))
    const low = Math.min(...crowns.map((part) => part.y0 - part.ry!))
    const high = Math.max(...crowns.map((part) => part.y0 + part.ry!))
    out.push({ ...widest, y0: (low + high) / 2, ry: (high - low) / 2 })
  }
  const cones = parts.filter((part) => part.shape === 'cone')
  if (cones.length) {
    const widest = cones.reduce((a, b) => (b.rx! > a.rx! ? b : a))
    out.push({ ...widest, y0: Math.min(...cones.map((part) => part.y0)), y1: Math.max(...cones.map((part) => part.y1!)) })
  }
  return out
}

function partGeometry(part: Part, detail: Detail): Geometry {
  let geometry: Geometry
  if (part.shape === 'ellipsoid') {
    // A low-poly sphere: 42 welded vertices and 80 triangles, so the crown reads as a few bold shapes.
    // Further off 20 triangles, and in a far tree's shadow 12.
    const swell = CROWN_SWELL[detail]
    const ball = detail === 'shadow' ? bipyramidGeometry() : icosphereGeometry(1, detail === 'full' ? 1 : 0)
    geometry = ball.scale(part.rx! * swell, part.ry! * swell, part.rx! * swell).translate(part.x ?? 0, part.y0, part.z ?? 0)
  } else {
    const height = part.y1! - part.y0
    const cone = part.shape === 'cone'
    // A cone is a cylinder that closes to a point at the top.
    const sides = cone ? CONE_SIDES[detail] : TRUNK_SIDES[detail]
    const top = cone ? 0 : part.rx! * 0.8
    geometry = detail === 'full' ? cylinderGeometry(top, part.rx!, height, sides) : tubeGeometry(top, part.rx!, height, sides)
    geometry.translate(0, part.y0 + height / 2, 0)
  }
  // Indexed and welded, so the parts merge and each vertex is shared: position + normal + colour.
  geometry.uvs = undefined
  geometry.computeNormals()
  const color = Color.hex(part.color)
  const count = geometry.vertexCount
  const colors = new Float32Array(count * 3)
  for (let i = 0; i < count; i++) colors.set([color.r, color.g, color.b], i * 3)
  geometry.colors = colors
  return geometry
}

/**
 * The kinds whose near solid has a leafy crown (`leafyCrown`), each with its usual height over its
 * crown radius (`trees::size` in osm-import). A tree is placed by scaling its unit space by `(crown,
 * height, crown)`, so the crown is built at that ratio for its clumps to be round in metres.
 */
const LEAFY: Partial<Record<number, { aspect: number; every: boolean } & CrownStyle>> = Object.fromEntries(TREES.leafy as unknown as [number, { aspect: number; every: boolean } & CrownStyle][])

/** A spruce's usual height over its crown radius, for its tiers (`spruceTiers`). */
const SPRUCE_ASPECT = TREES.spruce.aspect
/** How many tiers of branches a spruce's crown is, and how many branch tips round each tier's hem. */
const SPRUCE_TIERS = TREES.spruce.tiers
const SPRUCE_TIPS = TREES.spruce.tips
/** How a spruce's tiers are shaded: by tier and at random, and at a tip, a notch, the middle ring, the apex and underneath. */
const SPRUCE = TREES.spruce

/** How a leafy crown is made: its clumps, tufts and branches. */
interface CrownStyle {
  /** A clump's radius over the crown's smaller radius. */
  clump: number
  /** The most clumps, besides the core. */
  most: number
  /** Tufts tried over each clump (those facing inward are left out). */
  tufts: number
  /** The core's size over what fills the crown: under 1 leaves gaps between the clumps to see through. */
  core: number
  /** Branches from the trunk, into the lowest clumps. */
  limbs: number
  /** Strands of leaves hanging under each clump, as a birch's twigs do. */
  hang: number
  /** Leaf cards tried over each clump in place of its tufts, the strands then cards too (`LEAF_SPRAY`). */
  cards: number
  /** Further clumps of leaf cards alone, where `most` clumps leave a crown of cards thin. */
  more: number
  /** Whether its cards show a pine's bough of needles (`PINE_SPRAY`), not leaves. */
  needles: boolean
}

/** A crown's leaf cards (`looks::trees::LEAF_SPRAY`): their sizes over a clump's radius, and how far they lift off it. */
const SPRAY = TREES.leafSpray
const PINE_SPRAY = TREES.pineSpray
const SPRUCE_SPRAY = TREES.spruceSpray
/** How edge-on a leaf card is seen (a pixel's length over its width on the card) where it starts to go, and is gone. */
const EDGE_ON = [4, 8] as const
/**
 * A leaf card far off: the most texels its outline is cut over, so it stays an outline in the picture's
 * smaller copies, and how much of the alpha each smaller copy draws the outline out by.
 */
const FAR_CUT = { wide: 1.5, thin: 0.03 }

/** How a leafy crown's leaves are lit and laid out (`looks::trees::LEAVES`). */
const LEAVES = TREES.leaves
/** A tuft's reach over its clump's radius. */
const TUFT_REACH = LEAVES.tuft
/** How far a clump's surface is pushed in and out, over its radius: lumpy rather than round. */
const CLUMP_LUMPS = LEAVES.lumps
/**
 * How much of a leaf's light comes from its own clump's round shape, the rest from the whole crown's:
 * the many small faces shade as a few soft balls, as painted foliage does, rather than as facets.
 */
const CLUMP_SHADING = LEAVES.own

/** A small seeded random source, so every build of a kind is the same tree. */
function seeded(seed: number): () => number {
  let s = seed >>> 0
  return () => {
    s = (s * 1664525 + 1013904223) >>> 0
    return s / 4294967296
  }
}

/** `n` directions spread evenly over the sphere (a Fibonacci lattice), the first near the top. */
function spread(n: number): [number, number, number][] {
  const out: [number, number, number][] = []
  const turn = Math.PI * (3 - Math.sqrt(5))
  for (let i = 0; i < n; i++) {
    const y = 1 - ((i + 0.5) / n) * 2
    const r = Math.sqrt(1 - y * y)
    out.push([Math.cos(i * turn) * r, y, Math.sin(i * turn) * r])
  }
  return out
}

const normalise = (v: [number, number, number]): [number, number, number] => {
  const l = Math.hypot(v[0], v[1], v[2]) || 1
  return [v[0] / l, v[1] / l, v[2] / l]
}

/** Triangles with their own normals and colours, gathered into one geometry. */
class Builder {
  positions: number[] = []
  normals: number[] = []
  colors: number[] = []
  indices: number[] = []
  /** Each leaf card's corners' places in the leaves' picture, by the corner's number. */
  uvs = new Map<number, [number, number]>()

  /**
   * Adds a leaf card: `corners` are its four, the two at its root and then the two at its tip, showing
   * `region` of the leaves' picture. It is seen from both sides, each lit by the same normals.
   */
  addCard(corners: readonly Vec3[], region: SprayRegion, vertex: (p: Vec3) => { normal: Vec3; color: Vec3 }) {
    const first = this.positions.length / 3
    corners.forEach((p, i) => {
      const { normal, color } = vertex(p)
      this.positions.push(...p)
      this.normals.push(...normal)
      this.colors.push(...color)
      this.uvs.set(first + i, [region.u + (i % 2) * region.width, i < 2 ? 0 : 1])
    })
    this.indices.push(first, first + 1, first + 2, first + 2, first + 1, first + 3, first, first + 2, first + 1, first + 2, first + 3, first + 1)
  }

  /** Adds a shape's triangles; `vertex` gives each of its points its normal and colour. */
  add(points: ArrayLike<number>, indices: ArrayLike<number>, vertex: (p: [number, number, number]) => { normal: [number, number, number]; color: [number, number, number] }) {
    const first = this.positions.length / 3
    for (let i = 0; i < points.length; i += 3) {
      const p: [number, number, number] = [points[i]!, points[i + 1]!, points[i + 2]!]
      const { normal, color } = vertex(p)
      this.positions.push(...p)
      this.normals.push(...normal)
      this.colors.push(...color)
    }
    for (let i = 0; i < indices.length; i++) this.indices.push(first + indices[i]!)
  }

  /**
   * Adds triangles whose points come with their normals and colours, each triangle wound to face the
   * way its points' normals do (counter-clockwise seen from outside, as every part of a tree is).
   */
  addFaced(points: readonly number[], normals: readonly number[], colors: readonly number[], indices: readonly number[]) {
    const first = this.positions.length / 3
    this.positions.push(...points)
    this.normals.push(...normals)
    this.colors.push(...colors)
    for (let t = 0; t < indices.length; t += 3) {
      const a = indices[t]!, b = indices[t + 1]!, c = indices[t + 2]!
      const e1 = [points[b * 3]! - points[a * 3]!, points[b * 3 + 1]! - points[a * 3 + 1]!, points[b * 3 + 2]! - points[a * 3 + 2]!]
      const e2 = [points[c * 3]! - points[a * 3]!, points[c * 3 + 1]! - points[a * 3 + 1]!, points[c * 3 + 2]! - points[a * 3 + 2]!]
      const face = [e1[1]! * e2[2]! - e1[2]! * e2[1]!, e1[2]! * e2[0]! - e1[0]! * e2[2]!, e1[0]! * e2[1]! - e1[1]! * e2[0]!]
      let along = 0
      for (const v of [a, b, c]) for (let k = 0; k < 3; k++) along += face[k]! * normals[v * 3 + k]!
      this.indices.push(first + a, first + (along < 0 ? c : b), first + (along < 0 ? b : c))
    }
  }

  geometry(): Geometry {
    const geometry = new Geometry({
      positions: new Float32Array(this.positions),
      normals: new Float32Array(this.normals),
      colors: new Float32Array(this.colors),
      indices: new Uint16Array(this.indices),
    })
    if (this.uvs.size) {
      // A card's corner is told from every other point by its `v`, which is a whole one more (`CARD_V`).
      geometry.uvs = new Float32Array(geometry.vertexCount * 2)
      for (const [i, [u, v]] of this.uvs) geometry.uvs.set([u, v + CARD_V], i * 2)
    }
    return geometry
  }
}

/** A point in a tree's space. */
type Vec3 = [number, number, number]

/** What a leaf card's corner's `v` is raised by as its crown is built, until `treeGeometries` marks it. */
const CARD_V = 2

/**
 * A tube of bark along `path` (at least two points), `radii[i]` wide at each, with closed ends: a trunk
 * or a branch. Each ring has its first point twice, so its `uv.x` runs 0 to 1 round the tube without a
 * seam between, and the shader draws bark round the tube's own line however it leans or bends. Its
 * `uv.y` is its radius at its foot, the same all along it, from which the shader lays a birch's bark
 * round it in metres: one girth all the way up, so the pattern stretches as the tube tapers and never
 * breaks where a girth would round to another number of its cells.
 */
function barkTube(path: readonly Vec3[], radii: readonly number[], sides: number, color: number): Geometry {
  const positions: number[] = []
  const normals: number[] = []
  const uvs: number[] = []
  const indices: number[] = []
  const ring = sides + 1
  const tangents = path.map((_, i) => {
    const a = path[Math.max(0, i - 1)]!, b = path[Math.min(path.length - 1, i + 1)]!
    return normalise([b[0] - a[0], b[1] - a[1], b[2] - a[2]])
  })
  path.forEach((p, i) => {
    const axis = tangents[i]!
    const side = normalise(Math.abs(axis[1]) < 0.9 ? [axis[2], 0, -axis[0]] : [1, 0, 0])
    const other: Vec3 = [axis[1] * side[2] - axis[2] * side[1], axis[2] * side[0] - axis[0] * side[2], axis[0] * side[1] - axis[1] * side[0]]
    for (let k = 0; k <= sides; k++) {
      const t = (k / sides) * Math.PI * 2
      const n: Vec3 = [side[0] * Math.cos(t) + other[0] * Math.sin(t), side[1] * Math.cos(t) + other[1] * Math.sin(t), side[2] * Math.cos(t) + other[2] * Math.sin(t)]
      positions.push(p[0] + n[0] * radii[i]!, p[1] + n[1] * radii[i]!, p[2] + n[2] * radii[i]!)
      normals.push(...n)
      uvs.push(k / sides, radii[0]!)
    }
  })
  for (let i = 0; i + 1 < path.length; i++) {
    for (let k = 0; k < sides; k++) {
      const a = i * ring + k, b = a + 1, c = a + ring, d = c + 1
      indices.push(a, c, b, b, c, d)
    }
  }
  // The ends: a point in the middle of each end ring, facing along the tube.
  for (const [i, sign] of [[0, -1], [path.length - 1, 1]] as const) {
    const middle = positions.length / 3
    const p = path[i]!, axis = tangents[i]!
    positions.push(...p)
    normals.push(axis[0] * sign, axis[1] * sign, axis[2] * sign)
    uvs.push(0, radii[0]!)
    for (let k = 0; k < sides; k++) indices.push(middle, i * ring + k, i * ring + k + 1)
  }
  // Each triangle wound to face the way its points' normals do.
  for (let t = 0; t < indices.length; t += 3) {
    const [a, b, c] = [indices[t]!, indices[t + 1]!, indices[t + 2]!]
    const e1 = [positions[b * 3]! - positions[a * 3]!, positions[b * 3 + 1]! - positions[a * 3 + 1]!, positions[b * 3 + 2]! - positions[a * 3 + 2]!]
    const e2 = [positions[c * 3]! - positions[a * 3]!, positions[c * 3 + 1]! - positions[a * 3 + 1]!, positions[c * 3 + 2]! - positions[a * 3 + 2]!]
    const face = [e1[1]! * e2[2]! - e1[2]! * e2[1]!, e1[2]! * e2[0]! - e1[0]! * e2[2]!, e1[0]! * e2[1]! - e1[1]! * e2[0]!]
    let along = 0
    for (const v of [a, b, c]) for (let k = 0; k < 3; k++) along += face[k]! * normals[v * 3 + k]!
    if (along < 0) [indices[t + 1], indices[t + 2]] = [c, b]
  }
  const col = Color.hex(color)
  const count = positions.length / 3
  const colors = new Float32Array(count * 3)
  for (let i = 0; i < count; i++) colors.set([col.r, col.g, col.b], i * 3)
  return new Geometry({ positions: new Float32Array(positions), normals: new Float32Array(normals), uvs: new Float32Array(uvs), colors, indices: new Uint16Array(indices) })
}

/** Sides of a near tree's trunk and of its branches. */
const TRUNK_TUBE_SIDES = 7
const LIMB_SIDES = 5

/**
 * Where a near trunk's middle line is at `t` of its height (0 at the foot, 1 at its top), off the tree's
 * axis: a birch's bows gently to one side, others stand straight.
 */
type TrunkLine = (t: number) => [number, number]
const STRAIGHT: TrunkLine = () => [0, 0]

/** How thick a trunk drawn up to `top` is `t` of the way up, of its foot: it narrows, a leader reaching on into the crown more than the rest. */
function trunkTaper(part: Part, top: number, t: number): number {
  return 1 - t * (top > part.y1! ? 0.6 : 0.2)
}

/** A near tree's trunk from `part`, along `line`, reaching up to `top` (unit space) if that is above its own. */
function trunkTube(part: Part, line: TrunkLine, top = part.y1!): Geometry {
  const segments = line === STRAIGHT ? 1 : 6
  const path: Vec3[] = []
  const radii: number[] = []
  for (let i = 0; i <= segments; i++) {
    const t = i / segments
    const [x, z] = line(t)
    path.push([x, part.y0 + (top - part.y0) * t, z])
    radii.push(part.rx! * trunkTaper(part, top, t))
  }
  return barkTube(path, radii, TRUNK_TUBE_SIDES, part.color)
}

/**
 * A leafy crown in place of ellipsoid `part`, with branches from the trunk's top into it, in unit space.
 * It is built in metres over the crown radius (the tree's height is `aspect` of them) and squeezed into
 * unit space at the end, so the clumps are round on a tree of the usual size.
 *
 * The crown is a dark core with lumpy clumps over it, and each clump wears small flattened tufts on its
 * outward side, turned every way, whose points break its outline as leaves do. All of it is opaque, so
 * the GPU still shades each pixel once. Its light is painted: each point's normal is mostly its clump's
 * round one and partly the whole crown's, and its colour darkens toward the crown's middle and its
 * underside, so the clumps read as soft balls with shadowed gaps between them.
 */
/** The trunk a crown's branches grow from: its top (unit space), radius and colour, and its line. */
interface Trunk {
  top: number
  radius: number
  color: number
  /** Where the trunk as drawn is at height `y` (unit space), x and z, and how thick it is there. */
  at: (y: number) => [number, number, number]
}

function leafyCrown(part: Part, trunk: Trunk | null, aspect: number, seed: number, style: CrownStyle): Geometry {
  const random = seeded(seed)
  const rx = part.rx!
  const ry = part.ry! * aspect
  const centre: [number, number, number] = [part.x ?? 0, part.y0 * aspect, part.z ?? 0]
  const base = Color.hex(part.color)
  const clump = style.clump * Math.min(rx, ry)
  const build = new Builder()

  /** How far out in the crown `p` is (0 at its middle, 1 on its ellipsoid) and the crown's normal there. */
  const crownAt = (p: [number, number, number]) => {
    const d: [number, number, number] = [(p[0] - centre[0]) / rx, (p[1] - centre[1]) / ry, (p[2] - centre[2]) / rx]
    const out = Math.hypot(d[0], d[1], d[2])
    return { out, normal: normalise([d[0] / rx, d[1] / ry, d[2] / rx]), up: d[1] }
  }
  /** A leaf's colour: darker toward the crown's middle and underneath, a little warmer on top. */
  const leaf = (p: [number, number, number], shade: number): [number, number, number] => {
    const { out, up } = crownAt(p)
    const light = (LEAVES.inner + (1 - LEAVES.inner) * Math.min(1, Math.max(0, (out - LEAVES.from) / LEAVES.over))) * (LEAVES.below + (1 - LEAVES.below) * Math.max(-1, Math.min(1, up))) * shade
    const warm = Math.max(0, up) * LEAVES.warm
    return [base.r * light * (1 + warm), base.g * light, base.b * light * (1 - warm * 2)]
  }
  /** A point's normal: mostly its clump's round one, the rest the crown's. */
  const blended = (p: [number, number, number], middle: [number, number, number]) => {
    const own = normalise([p[0] - middle[0], p[1] - middle[1], p[2] - middle[2]])
    const crown = crownAt(p).normal
    return normalise([own[0] * CLUMP_SHADING + crown[0] * (1 - CLUMP_SHADING), own[1] * CLUMP_SHADING + crown[1] * (1 - CLUMP_SHADING), own[2] * CLUMP_SHADING + crown[2] * (1 - CLUMP_SHADING)])
  }

  /**
   * A leaf card rooted at `root`, growing `long` along `grow` and `wide` across, half to either side
   * along `side`, showing `region` of the leaves' picture. It is lit as its clump (round `middle`) is.
   */
  const card = (root: Vec3, grow: Vec3, side: Vec3, wide: number, long: number, region: SprayRegion, middle: Vec3, shade: number) => {
    const corners: Vec3[] = []
    for (const along of [0, long]) for (const off of [-0.5 * wide, 0.5 * wide]) corners.push([root[0] + grow[0] * along + side[0] * off, root[1] + grow[1] * along + side[1] * off, root[2] + grow[2] * along + side[2] * off])
    build.addCard(corners, region, (p) => ({ normal: blended(p, middle), color: leaf(p, shade) }))
  }

  /**
   * A clump's leaf cards: each rooted in the clump (round `middle`, `r` wide), lying over it as a shingle
   * does and lifted off it, its tip toward the ground more often than not, as a birch's twigs droop, or
   * toward the sky, as a pine's boughs turn up.
   * Those on the side toward the crown's middle are left out.
   */
  const cluster = (middle: Vec3, r: number, shade: number, chance: () => number) => {
    const outward = crownAt(middle).normal
    const [spray, region] = style.needles ? [PINE_SPRAY, SPRAY_PINE] : [SPRAY, SPRAY_CLUSTER]
    for (const t of spread(style.cards)) {
      if (t[0] * outward[0] + t[1] * outward[1] + t[2] * outward[2] < -0.3) continue
      const across = normalise(Math.abs(t[1]) < 0.9 ? [t[2], 0, -t[0]] : [1, 0, 0])
      const other: Vec3 = [t[1] * across[2] - t[2] * across[1], t[2] * across[0] - t[0] * across[2], t[0] * across[1] - t[1] * across[0]]
      const spin = chance() * Math.PI * 2
      const lift = spray.lift[0]! + (spray.lift[1]! - spray.lift[0]!) * chance()
      const flat: Vec3 = [across[0] * Math.cos(spin) + other[0] * Math.sin(spin), across[1] * Math.cos(spin) + other[1] * Math.sin(spin) - spray.droop, across[2] * Math.cos(spin) + other[2] * Math.sin(spin)]
      // Along the clump's surface, then lifted off it.
      const along = flat[0] * t[0] + flat[1] * t[1] + flat[2] * t[2]
      const lying = normalise([flat[0] - t[0] * along, flat[1] - t[1] * along, flat[2] - t[2] * along])
      const grow = normalise([lying[0] * Math.cos(lift) + t[0] * Math.sin(lift), lying[1] * Math.cos(lift) + t[1] * Math.sin(lift), lying[2] * Math.cos(lift) + t[2] * Math.sin(lift)])
      const wide = normalise([t[1] * grow[2] - t[2] * grow[1], t[2] * grow[0] - t[0] * grow[2], t[0] * grow[1] - t[1] * grow[0]])
      const side = r * spray.card * (0.8 + 0.4 * chance())
      const root: Vec3 = [middle[0] + t[0] * r * 0.45, middle[1] + t[1] * r * 0.45, middle[2] + t[2] * r * 0.45]
      card(root, grow, wide, side, side, region, middle, shade * 1.04)
    }
  }

  // The core fills the gaps between the clumps, deep inside and dark; a smaller one leaves some open.
  // A crown of leaf cards has none: between its cards are the branches and the sky.
  if (!style.cards) {
    const core = icosphereGeometry(1, 1)
    const corePoints = core.positions.slice()
    for (let i = 0; i < corePoints.length; i += 3) {
      corePoints[i] = corePoints[i]! * (rx - clump * 0.7) * style.core + centre[0]
      corePoints[i + 1] = corePoints[i + 1]! * (ry - clump * 0.7) * style.core + centre[1]
      corePoints[i + 2] = corePoints[i + 2]! * (rx - clump * 0.7) * style.core + centre[2]
    }
    build.add(corePoints, core.indices!, (p) => ({ normal: crownAt(p).normal, color: leaf(p, LEAVES.core) }))
  }

  // As many clumps as cover the crown's surface about once, the bottom left to the core.
  const area = 4 * Math.PI * Math.pow((rx * rx * rx * rx + 2 * rx * rx * ry * ry) / 3, 0.5)
  const count = Math.min(style.most, Math.max(5, Math.round((area / (Math.PI * clump * clump)) * 0.7)))
  const middles: [number, number, number][] = []
  const ball = icosphereGeometry(1, 1)
  const tuft = octahedronGeometry()
  for (const dir of spread(count)) {
    if (dir[1] < -0.7) continue
    const r = clump * (0.85 + 0.3 * random())
    const lean = normalise([dir[0] + (random() - 0.5) * LEAVES.lean, dir[1] + (random() - 0.5) * LEAVES.lean, dir[2] + (random() - 0.5) * LEAVES.lean])
    const middle: [number, number, number] = [
      centre[0] + lean[0] * (rx - r * LEAVES.inset),
      centre[1] + lean[1] * (ry - r * LEAVES.inset),
      centre[2] + lean[2] * (rx - r * LEAVES.inset),
    ]
    middles.push(middle)
    const shade = LEAVES.clump[0]! + LEAVES.clump[1]! * random()
    // The clump: a sphere pushed in and out at each of its corners.
    const points = ball.positions.slice()
    // Under cards there is no solid clump, only where one would be: the cards are the crown. They have
    // their own chances, so the clumps are in the same places with and without them.
    const chance = seeded(seed + 7907 * middles.length)
    for (let i = 0; i < points.length; i += 3) {
      const lump = r * (1 + CLUMP_LUMPS * (random() * 2 - 1))
      points[i] = points[i]! * lump + middle[0]
      points[i + 1] = points[i + 1]! * lump + middle[1]
      points[i + 2] = points[i + 2]! * lump + middle[2]
    }
    if (!style.cards) build.add(points, ball.indices!, (p) => ({ normal: blended(p, middle), color: leaf(p, shade) }))
    // Its tufts, on the side away from the crown's middle: the rest are hidden.
    const outward = crownAt(middle).normal
    for (const t of spread(style.tufts)) {
      if (t[0] * outward[0] + t[1] * outward[1] + t[2] * outward[2] < -0.25) continue
      const reach = r * TUFT_REACH * (0.8 + 0.4 * random())
      // A little flattened along the clump's surface and turned about it, so each shows its own points,
      // and stands half out of it: seen at the outline, its points break the edge as leaves do.
      const across = normalise(Math.abs(t[1]) < 0.9 ? [t[2], 0, -t[0]] : [1, 0, 0])
      const spin = random() * Math.PI
      const u: [number, number, number] = [
        across[0] * Math.cos(spin) + (t[1] * across[2] - t[2] * across[1]) * Math.sin(spin),
        across[1] * Math.cos(spin) + (t[2] * across[0] - t[0] * across[2]) * Math.sin(spin),
        across[2] * Math.cos(spin) + (t[0] * across[1] - t[1] * across[0]) * Math.sin(spin),
      ]
      const v: [number, number, number] = [t[1] * u[2] - t[2] * u[1], t[2] * u[0] - t[0] * u[2], t[0] * u[1] - t[1] * u[0]]
      const at: [number, number, number] = [middle[0] + t[0] * r, middle[1] + t[1] * r, middle[2] + t[2] * r]
      const flat = 0.6
      const tp = tuft.positions
      const placed = new Float32Array(tp.length)
      for (let i = 0; i < tp.length; i += 3) {
        const x = tp[i]! * reach, y = tp[i + 1]! * reach * flat, z = tp[i + 2]! * reach
        placed[i] = at[0] + u[0] * x + t[0] * y + v[0] * z
        placed[i + 1] = at[1] + u[1] * x + t[1] * y + v[1] * z
        placed[i + 2] = at[2] + u[2] * x + t[2] * y + v[2] * z
      }
      if (!style.cards) build.add(placed, tuft.indices!, (p) => ({ normal: blended(p, middle), color: leaf(p, shade * 1.04) }))
    }
    if (style.cards) cluster(middle, r, shade, chance)
    // Strands hanging from the clump's underside: long thin tufts, straight down.
    for (let k = 0; k < style.hang; k++) {
      const a = random() * Math.PI * 2
      const out = r * (0.3 + 0.45 * random())
      const long = r * (0.9 + 0.7 * random())
      const thin = r * 0.2
      const top: Vec3 = [middle[0] + Math.cos(a) * out, middle[1] - r * 0.55, middle[2] + Math.sin(a) * out]
      const tp = tuft.positions
      const placed = new Float32Array(tp.length)
      for (let i = 0; i < tp.length; i += 3) {
        placed[i] = top[0] + tp[i]! * thin
        placed[i + 1] = top[1] - long * 0.5 + tp[i + 1]! * long * 0.5
        placed[i + 2] = top[2] + tp[i + 2]! * thin
      }
      if (!style.cards) build.add(placed, tuft.indices!, (p) => ({ normal: blended(p, middle), color: leaf(p, shade) }))
      else {
        // A strand's card hangs from where the strand did, turned its own way and a little off plumb.
        const turn = chance() * Math.PI * 2
        const grow = normalise([(chance() - 0.5) * 0.3, -1, (chance() - 0.5) * 0.3])
        const length = r * (SPRAY.strand[0]! + (SPRAY.strand[1]! - SPRAY.strand[0]!) * chance())
        const hung: Vec3 = [top[0], top[1] + r * 0.25, top[2]]
        card(hung, grow, [Math.cos(turn), 0, Math.sin(turn)], length * 0.5, length, SPRAY_STRANDS[k % SPRAY_STRANDS.length]!, middle, shade)
      }
    }
  }

  // Where that many clumps leave a crown of cards thin, more of them, of cards alone and with their own
  // chances.
  if (style.cards) {
    spread(style.more).forEach((dir, k) => {
      if (dir[1] < -0.7) return
      const chance = seeded(seed + 104729 * (k + 1))
      const r = clump * (0.85 + 0.3 * chance())
      const lean = normalise([dir[0] + (chance() - 0.5) * LEAVES.lean, dir[1] + (chance() - 0.5) * LEAVES.lean, dir[2] + (chance() - 0.5) * LEAVES.lean])
      const middle: Vec3 = [centre[0] + lean[0] * (rx - r * LEAVES.inset), centre[1] + lean[1] * (ry - r * LEAVES.inset), centre[2] + lean[2] * (rx - r * LEAVES.inset)]
      cluster(middle, r, LEAVES.clump[0]! + LEAVES.clump[1]! * chance(), chance)
    })
  }

  const parts: Geometry[] = [build.geometry()]
  // Branches from the trunk up and out into the lowest clumps, each leaving the trunk somewhat below its
  // clump, as branches climb.
  if (trunk) {
    const top = trunk.top * aspect
    const low = [...middles].sort((a, b) => a[1] - b[1]).slice(0, style.limbs)
    for (const m of low) {
      const end: Vec3 = [centre[0] + (m[0] - centre[0]) * 0.8, centre[1] + (m[1] - centre[1]) * 0.8, centre[2] + (m[2] - centre[2]) * 0.8]
      const y = Math.min(top - trunk.radius * 2, Math.max(top * 0.4, end[1] - Math.hypot(end[0], end[2]) * 0.6))
      // It leaves the trunk where the trunk is at that height, and is thinner than it there.
      const [x, z, thick] = trunk.at(y / aspect)
      parts.push(barkTube([[x, y, z], end], [Math.min(trunk.radius * 0.6, thick * 0.7), Math.min(trunk.radius * 0.25, thick * 0.4)], LIMB_SIDES, trunk.color))
    }
  }
  return Geometry.merge(parts).scale(1, 1 / aspect, 1)
}

/** The solid a near tree of `kind` is drawn as: its parts, with each crown made leafy where the kind has it. */
function fullShape(kind: number, parts: readonly Part[]): Geometry {
  if (kind === TREE_SPRUCE) return spruceShape(parts)
  const leafy = LEAFY[kind]
  const trunkPart = parts.find((part) => part.shape === 'trunk')
  const others = parts.filter((part) => part.shape !== 'ellipsoid' && part !== trunkPart).map((part) => partGeometry(part, 'full'))
  if (!leafy) return Geometry.merge([...(trunkPart ? [trunkTube(trunkPart, STRAIGHT)] : []), ...others, ...parts.filter((part) => part.shape === 'ellipsoid').map((part) => partGeometry(part, 'full'))])
  const { aspect } = leafy
  const style: CrownStyle = leafy
  // One leafy crown, in place of the widest: its clumps already give it the lumps the smaller ones did.
  // A kind marked `every` makes each of its crowns leafy, the branches only into the widest.
  const ellipsoids = parts.filter((part) => part.shape === 'ellipsoid')
  const widest = ellipsoids.reduce((a, b) => (b.rx! > a.rx! ? b : a))
  const crowns = leafy.every ? ellipsoids : [widest]
  // A birch's trunk bows a little to one side, and its leader runs on up into the crown.
  const birch = kind === TREE_BIRCH
  const line: TrunkLine = birch ? (t) => [Math.sin(t * Math.PI) * BIRCH_BOW, Math.sin(t * Math.PI) * BIRCH_BOW * 0.4] : STRAIGHT
  const reach = birch ? BIRCH_LEADER : (trunkPart?.y1 ?? 0)
  const trunk: Trunk | null = trunkPart
    ? {
        top: trunkPart.y1!,
        radius: trunkPart.rx!,
        color: trunkPart.color,
        at: (y) => {
          const t = Math.min(1, Math.max(0, (y - trunkPart.y0) / (reach - trunkPart.y0)))
          return [...line(t), trunkPart.rx! * trunkTaper(trunkPart, reach, t)]
        },
      }
    : null
  return Geometry.merge([
    ...(trunkPart ? [trunkTube(trunkPart, line, reach)] : []),
    ...others,
    ...crowns.map((crown, i) => leafyCrown(crown, crown === widest ? trunk : null, aspect, kind * 7919 + 104729 + i * 31337, style)),
  ])
}

/** How far a birch's trunk bows off its axis at half its height, in crown radii. */
const BIRCH_BOW = TREES.birch.bow
/** How high a birch's leader reaches up into its crown, of the tree's height. */
const BIRCH_LEADER = TREES.birch.leader

/**
 * A spruce's near solid: its trunk, and in place of its cones `SPRUCE_TIERS` tiers of branches inside
 * the same outline, each a drooping skirt whose hem is cut into `SPRUCE_TIPS` branch tips, so the outline
 * is jagged as a spruce's is and not three smooth cones. Each tier is turned and its tips varied so no
 * two tiers line up. Built in metres at `SPRUCE_ASPECT` and squeezed into unit space, as a leafy crown is.
 *
 * Its light is painted as the leafy crown's: a tier's normals lean outward more than its slope does, so
 * it shades as one soft skirt, and its colour darkens up under the hem, toward the notches between the
 * tips and on the lower tiers, so each tier stands out from the shade of the one above.
 *
 * With rows of boughs (`SPRUCE_SPRAY`), each tier is leaf cards of a spruce's bough in place of its skirt,
 * lying from the trunk to past where its hem would be, close enough that nothing shows between them.
 */
function spruceShape(parts: readonly Part[]): Geometry {
  const random = seeded(TREE_SPRUCE * 7919 + 104729)
  const aspect = SPRUCE_ASPECT
  const cones = parts.filter((part) => part.shape === 'cone')
  const bottom = Math.min(...cones.map((part) => part.y0)) * aspect
  const top = Math.max(...cones.map((part) => part.y1!)) * aspect
  const width = Math.max(...cones.map((part) => part.rx!))
  const base = Color.hex(cones[0]!.color)
  const build = new Builder()
  const tall = top - bottom
  for (let tier = 0; tier < SPRUCE_TIERS; tier++) {
    const up = tier / SPRUCE_TIERS
    // The hem's height and reach: the tiers climb a little faster than they narrow, so they overlap.
    const hem = bottom + tall * up * 0.86
    const reach = width * (1 - up * 0.82) * (0.95 + 0.1 * random())
    const apex = tier === SPRUCE_TIERS - 1 ? top : Math.min(top, hem + tall * 0.34)
    const rise = apex - hem
    const droop = rise * 0.12
    const turn = random() * Math.PI * 2
    const shade = (SPRUCE.tier[0]! + SPRUCE.tier[1]! * up) * (SPRUCE.jitter[0]! + SPRUCE.jitter[1]! * random())
    const color = (light: number): [number, number, number] => [base.r * light * shade, base.g * light * shade, base.b * light * shade]
    const n = SPRUCE_TIPS
    const points: number[] = []
    const normals: number[] = []
    const colors: number[] = []
    const at = (r: number, y: number, a: number, normal: [number, number, number], light: number) => {
      points.push(Math.cos(a) * r, y, Math.sin(a) * r)
      normals.push(...normal)
      colors.push(...color(light))
    }
    // The hem: tips (even) out and down, notches (odd) in and up.
    const hemAt: [number, number, number][] = []
    for (let k = 0; k < n * 2; k++) {
      const a = turn + (k / (n * 2)) * Math.PI * 2
      const tip = k % 2 === 0
      const r = tip ? reach * (0.92 + 0.16 * random()) : reach * 0.74
      const y = tip ? hem - droop * (0.7 + 0.6 * random()) : hem + rise * 0.06
      hemAt.push([r, y, a])
      at(r, y, a, normalise([Math.cos(a), 0.55, Math.sin(a)]), tip ? SPRUCE.tip : SPRUCE.notch)
    }
    // The middle ring, sagging below the straight line from hem to apex as a branch's weight bends it.
    for (let k = 0; k < n; k++) {
      const a = turn + ((k * 2 + 1) / (n * 2)) * Math.PI * 2
      at(reach * 0.48, hem + rise * 0.4, a, normalise([Math.cos(a), 0.9, Math.sin(a)]), SPRUCE.ring)
    }
    const apexAt = n * 3
    at(0, apex, 0, [0, 1, 0], SPRUCE.apex)
    // The underside: the hem again, facing down and in shade, closing to a point under the tier.
    const belowAt = apexAt + 1
    for (const [r, y, a] of hemAt) at(r, y, a, normalise([Math.cos(a) * 0.4, -1, Math.sin(a) * 0.4]), SPRUCE.under)
    const under = belowAt + n * 2
    at(0, hem + rise * 0.18, 0, [0, -1, 0], SPRUCE.underPoint)
    const indices: number[] = []
    for (let k = 0; k < n; k++) {
      const tip = 2 * k, notch = 2 * k + 1, next = (2 * k + 2) % (n * 2)
      const mid = n * 2 + k, midNext = n * 2 + ((k + 1) % n)
      indices.push(mid, notch, tip, midNext, notch, mid, midNext, next, notch, apexAt, midNext, mid)
      indices.push(under, belowAt + tip, belowAt + notch, under, belowAt + notch, belowAt + next)
    }
    // The skirt is the tier with no rows of boughs, and what the Quest draws. Boughs take its place, with
    // their own chances, so the tiers are the same with and without them.
    if (!SPRUCE_SPRAY.rows) build.addFaced(points, normals, colors, indices)
    const chance = seeded(TREE_SPRUCE * 7919 + 15485863 * (tier + 1))
    const boughs = Math.max(5, Math.round(SPRUCE_SPRAY.boughs * (1 - up * 0.5)))
    // A bough is as long as its tier is wide, so the boughs are smaller up the tree, and where they are
    // too short to reach the tier below, more rings of them are stacked between this tier and the next.
    const small = Math.max(SPRUCE_SPRAY.smallest, 1 - up * 0.82)
    const rings = Math.round(1 / small)
    for (let ring = 0; ring < SPRUCE_SPRAY.rows * rings; ring++) {
      const row = ring % SPRUCE_SPRAY.rows
      const higher = Math.floor(ring / SPRUCE_SPRAY.rows) / rings / SPRUCE_TIERS
      const foot = hem + tall * 0.86 * higher
      // Narrower still over the last of the height, so the crown closes to a point under its leader.
      const out1 = reach * Math.max(0.2, (1 - (up + higher) * 0.82) / (1 - up * 0.82)) * Math.min(1, (1 - up - higher) / SPRUCE_SPRAY.point)
      for (let k = 0; k < boughs; k++) {
        const a = turn + ((k + ring * 0.5 + (chance() - 0.5) * 0.3) / boughs) * Math.PI * 2
        const out: Vec3 = [Math.cos(a), 0, Math.sin(a)]
        // The outer row runs from the trunk to a tip of the hem, the inner one shorter and from higher up.
        const far = out1 * (row === 0 ? 0.95 + 0.15 * chance() : SPRUCE_SPRAY.inner)
        const from = foot + rise * small * (row === 0 ? 0.8 : 1) * (0.9 + 0.2 * chance())
        const to = row === 0 ? foot - droop * small * (0.5 + chance()) : foot + rise * small * 0.22
        const root: Vec3 = [0, Math.min(from, top), 0]
        const long = Math.hypot(far, to - root[1])
        const grow: Vec3 = [(out[0] * far) / long, (to - root[1]) / long, (out[2] * far) / long]
        // Flat across the tier, then rolled about its length, one way and the next the other.
        const roll = SPRUCE_SPRAY.roll * (k % 2 === 0 ? 1 : -1) * (0.6 + 0.8 * chance())
        const across: Vec3 = [-out[2], 0, out[0]]
        const lifted: Vec3 = [grow[1] * across[2] - grow[2] * across[1], grow[2] * across[0] - grow[0] * across[2], grow[0] * across[1] - grow[1] * across[0]]
        const side: Vec3 = [across[0] * Math.cos(roll) + lifted[0] * Math.sin(roll), across[1] * Math.cos(roll) + lifted[1] * Math.sin(roll), across[2] * Math.cos(roll) + lifted[2] * Math.sin(roll)]
        const wide = long * SPRUCE_SPRAY.wide
        const corners: Vec3[] = []
        for (const along of [0, long]) for (const off of [-0.5 * wide, 0.5 * wide]) corners.push([root[0] + grow[0] * along + side[0] * off, root[1] + grow[1] * along + side[1] * off, root[2] + grow[2] * along + side[2] * off])
        build.addCard(corners, SPRAY_SPRUCE, (p) => {
          // Lit as the skirt was: leaning outward, lighter toward the tips, the inner row in the outer's shade.
          const r = Math.hypot(p[0], p[2])
          const tip = Math.min(1, r / reach)
          return { normal: normalise([p[0] / Math.max(r, 1e-6), 0.9 - 0.35 * tip, p[2] / Math.max(r, 1e-6)]), color: color((SPRUCE.ring + (SPRUCE.tip - SPRUCE.ring) * tip) * (row === 0 ? 1 : SPRUCE.notch)) }
        })
      }
    }
  }
  // The leader: narrow boughs standing on end through the top, crossed, so the tree ends in a point.
  if (SPRUCE_SPRAY.rows) {
    const [foot, tip] = [top - tall * SPRUCE_SPRAY.leader[0]!, top + tall * SPRUCE_SPRAY.leader[1]!]
    const wide = (tip - foot) * SPRUCE_SPRAY.leader[2]!
    const shade = SPRUCE.tier[0]! + SPRUCE.tier[1]!
    for (let k = 0; k < 3; k++) {
      const a = (k / 3) * Math.PI
      const corners: Vec3[] = []
      for (const y of [foot, tip]) for (const off of [-0.5 * wide, 0.5 * wide]) corners.push([Math.cos(a) * off, y, Math.sin(a) * off])
      build.addCard(corners, SPRAY_SPRUCE, (p) => {
        const r = Math.hypot(p[0], p[2])
        return { normal: normalise([p[0] / Math.max(r, 1e-6), 0.9, p[2] / Math.max(r, 1e-6)]), color: [base.r * shade, base.g * shade, base.b * shade] }
      })
    }
  }
  const crown = build.geometry().scale(1, 1 / aspect, 1)
  // Under boughs the trunk is seen from below, so it goes on up into them, where a skirt hides its end.
  const reach = SPRUCE_SPRAY.rows ? (bottom + tall * SPRUCE_SPRAY.trunk) / aspect : undefined
  return Geometry.merge([...parts.filter((part) => part.shape === 'trunk').map((part) => trunkTube(part, STRAIGHT, reach)), crown])
}

/** The archetypes in the order of their tiles in the impostor atlas. */
const KIND_TILES = Object.keys(PROTOTYPES).map(Number)

/** A kind's shapes and what its impostor's pictures frame. */
export interface TreeShapes {
  /** The solid, with the middle of its bounds in every vertex's `custom` (w 0), so the shader can fade it. */
  full: Geometry
  /** One quad, all four corners at the middle, which the foliage shader opens to face the camera. */
  impostor: Geometry
  /** What a tree casts its shadow with, at the impostor's two levels: the shadow pass runs no vertex code. */
  coarse: Geometry
  shadow: Geometry
  frame: ImpostorFrame
}

/**
 * The impostor's quad: `uv` is the corner (-1 to 1 across and up), and `custom` the scale of its
 * pictures' depth (unit space), the kind's tile in the atlas, and the radius and half height of the
 * upright cylinder about the middle that holds the tree, which the quad and the pictures are fitted to
 * (w, never 0, also says it is an impostor). A quad any bigger is pixels the shader works on only to
 * throw away.
 */
function impostorGeometry(frame: ImpostorFrame, tile: number): Geometry {
  const positions: number[] = []
  const uvs: number[] = []
  const custom: number[] = []
  for (const [u, v] of [[-1, -1], [1, -1], [1, 1], [-1, 1]] as const) {
    positions.push(...frame.center)
    uvs.push(u, v)
    custom.push(frame.radius, tile, frame.across, frame.half)
  }
  return new Geometry({
    positions: new Float32Array(positions),
    normals: new Float32Array([0, 1, 0, 0, 1, 0, 0, 1, 0, 0, 1, 0]),
    uvs: new Float32Array(uvs),
    custom: new Float32Array(custom),
    colors: new Float32Array(12).fill(1),
    indices: new Uint16Array([0, 1, 2, 0, 2, 3]),
    // Its corners move: it is culled by the solid's bounds.
    bounds: { x: frame.center[0], y: frame.center[1], z: frame.center[2], radius: frame.radius },
  })
}

/** What an impostor's pictures of `solid` frame: the upright cylinder about the middle of its bounds that holds it. */
export function frameAround(solid: Geometry): ImpostorFrame {
  const bounds = solid.bounds
  let across = 0, half = 0
  for (let i = 0; i < solid.vertexCount; i++) {
    const p = solid.positions
    across = Math.max(across, Math.hypot(p[i * 3]! - bounds.x, p[i * 3 + 2]! - bounds.z))
    half = Math.max(half, Math.abs(p[i * 3 + 1]! - bounds.y))
  }
  return { center: [bounds.x, bounds.y, bounds.z], radius: bounds.radius, across, half }
}

/** Tree `kind` built plainly from its parts (smooth crowns and cones), as the near solid was before leafy crowns. */
export function plainShape(kind: number): Geometry {
  return Geometry.merge((PROTOTYPES[kind] ?? PROTOTYPES[TREE_BIRCH]!).map((part) => partGeometry(part, 'full')))
}

/**
 * The shapes of tree `kind`. The solid's bounds are widened to hold the swollen shadow crowns too,
 * since every level is culled by them.
 */
export function treeGeometries(kind: number): TreeShapes {
  const parts = PROTOTYPES[kind] ?? PROTOTYPES[TREE_BIRCH]!
  const tile = Math.max(0, KIND_TILES.indexOf(PROTOTYPES[kind] ? kind : TREE_BIRCH))
  const shape = (detail: Detail) => Geometry.merge(partsAt(parts, detail).map((part) => partGeometry(part, detail)))
  const full = fullShape(kind, parts)
  const coarse = shape('coarse')
  const shadow = shape('shadow')
  const bounds = full.bounds
  const frame = frameAround(full)
  for (const other of [coarse, shadow]) {
    const b = other.bounds
    bounds.radius = Math.max(bounds.radius, Math.hypot(b.x - bounds.x, b.y - bounds.y, b.z - bounds.z) + b.radius)
  }
  full.custom = new Float32Array(full.vertexCount * 4)
  // Bark is told by its colour, trunk and branches alike, and marked for the shader's pattern.
  const brown = Color.hex(TRUNK_BARK), white = Color.hex(TRUNK_BIRCH)
  const colors = full.colors!
  // The colours are kept as 32-bit floats, so they are compared to within a hair.
  const same = (i: number, c: Color) => Math.abs(colors[i * 3]! - c.r) + Math.abs(colors[i * 3 + 1]! - c.g) + Math.abs(colors[i * 3 + 2]! - c.b) < 1e-5
  for (let i = 0; i < full.vertexCount; i++) {
    // A leaf card's corner is marked, and its `v` put back to its place in the leaves' picture.
    const card = full.uvs !== undefined && full.uvs[i * 2 + 1]! >= CARD_V
    if (card) full.uvs![i * 2 + 1]! -= CARD_V
    const wood = same(i, brown) ? BARK_PINE : same(i, white) ? BARK_BIRCH : card ? LEAF_CARD : 0
    full.custom.set([bounds.x, bounds.y, bounds.z, wood], i * 4)
  }
  return { full, impostor: impostorGeometry(frame, tile), coarse, shadow, frame }
}

/**
 * What a solid's `custom.w` says of its surface: 0 leaves and everything else, one of the barks the
 * foliage shader draws a pattern on (`pineBark`, `birchBark`), or a leaf card, which it cuts to the
 * leaves' outlines. An impostor's is above 0.
 */
export const BARK_PINE = -1
export const BARK_BIRCH = -2
export const LEAF_CARD = -3
/** Pine bark (\`looks::trees::PINE_BARK\`). */
const PINE = TREES.pineBark
/** A birch's bark (\`looks::trees::BIRCH_BARK\`). */
const BIRCH = TREES.birchBark
/** Three numbers as a WGSL vector. */
const vec3 = (v: readonly number[]): string => `vec3f(${v.map((x) => x.toFixed(4)).join(', ')})`

/** How far the wind leans a treetop, metres per metre of the tree's height, at a middling gust. */
const TREE_SWAY = 0.014
/** How far a leaf shivers in the wind at the top of a crown, metres. */
const LEAF_SHIVER = 0.03

/** Metres from the eye inside which foliage dissolves, so a view from inside a crown stays clear. */
const NEAR_FADE = 2.5

/**
 * The foliage's own shader: lit as the standard one is (`sunShare` of the sun, and the hemisphere),
 * and on leaves more between light and shade, a cool shadow side and a warm lit one, and the sun
 * showing through a crown's edges from behind it. Then a 4×4 ordered dither that removes pixels within `NEAR_FADE` of the camera and fades a tree from its solid to
 * its impostor. It is a material of its own so the shared mesh shader, and every other material, stays
 * as it was. Trees take no shadow.
 *
 * The fade: `extra[0].w` is how far into the band the tree is (0 to 1, the same for both, worked out from
 * the middle of its bounds). The impostor draws that share of each pixel's samples and the solid the
 * rest (`impostorSamples`), so the two blend as the frame resolves; with one sample a pixel, the dither
 * gives each pixel to one or the other.
 *
 * The impostor: `extra[0].xyz` is the pixel's place in the tree's unit space, from the middle of its
 * bounds, and `extra[1].xy` where the direction to the camera from there falls on the grid of pictures. The three pictures nearest that
 * direction are each met where the pixel's line of sight crosses the picture's plane, and blended by
 * how near they are (a dither picking one of them a pixel was cheaper, but the pictures are far enough
 * apart that it speckled); the surface found is lit as the solid's would be. The pictures' coverage says
 * how much of the pixel lies inside the outline, and that many of its samples are drawn, so the edge is
 * as smooth as a solid's. The quad keeps its own depth: writing the surface's cost more than a
 * millisecond in a forest, as it stops the GPU skipping hidden pixels.
 */
const FOLIAGE_WGSL = /* wgsl */ `
// How strongly sunlight from behind shows through a crown's edges, as a share of the sun's light.
const THROUGH = 0.45;
// The power the sun's share is raised to on leaves, for more between a crown's lit and shaded sides.
const LEAF_CONTRAST = 1.8;
const BAYER_AT = array<u32, 16>(0u, 8u, 2u, 10u, 12u, 4u, 14u, 6u, 3u, 11u, 1u, 9u, 15u, 7u, 13u, 5u);
const FRAMES = ${IMPOSTOR_FRAMES.toFixed(1)};
const FRAME_PX = ${IMPOSTOR_FRAME_PX.toFixed(1)};
const ATLAS_PX = ${IMPOSTOR_ATLAS_PX.toFixed(1)};
const TILES = ${IMPOSTOR_TILES.toFixed(1)};
const MARGIN = ${IMPOSTOR_MARGIN.toFixed(6)};
const SPREAD = ${IMPOSTOR_SPREAD.toFixed(1)};
// How much of a pixel must lie inside an impostor's outline for each of its four samples to be the tree's.
const EDGE_AT = array<f32, 4>(0.375, 0.125, 0.875, 0.625);
// The leaves' picture a crown's cards are cut from (leafspray.ts): its size, texels, and how many of
// them either side of an outline its alpha runs from none to whole.
const SPRAY_PX = vec2f(${LEAF_SPRAY_WIDTH.toFixed(1)}, ${LEAF_SPRAY_PX.toFixed(1)});
const SPRAY_SPREAD = ${LEAF_SPRAY_SPREAD.toFixed(1)};

// The barks, after Acurati's Procedural Materials (Bark Lit and BirchBark Lit, MIT licence, © 2026
// Acurati): a pine's on every brown trunk (\`looks::trees::PINE_BARK\`), a birch's on a white one
// (\`BIRCH_BARK\`). Each is laid round a trunk in metres, its girth one tile of it round and its repeat
// one tile up, every size of its cells rounded to a whole number to a tile so it closes on itself round
// the trunk. Their noise is value noise on those cells, hashed on floats.
const PINE_OUTER = ${vec3(PINE.outer)};
const PINE_INNER = ${vec3(PINE.inner)};
const PINE_FURROW = ${vec3(PINE.furrow)};
// A plate's width round the trunk in metres, how many times that it is long up it, how deep its
// furrows are and how much has flaked; how far a plate's lower edge lifts.
const PINE_LOOK = vec4f(${[PINE.width, PINE.stretch, PINE.furrows, PINE.flaking].map((x) => x.toFixed(3)).join(', ')});
const PINE_CURL = ${PINE.curl.toFixed(3)};
const PINE_REPEAT = ${PINE.repeat.toFixed(3)};
const PINE_FADE = vec2f(${PINE.fade.map((x) => x.toFixed(4)).join(', ')});
const BIRCH_UNDER = ${vec3(BIRCH.under)};
const BIRCH_DARK = ${vec3(BIRCH.dark)};
// How many lenticels, how much has peeled, how many scars.
const BIRCH_LOOK = vec3f(${[BIRCH.lenticels, BIRCH.peeling, BIRCH.scars].map((x) => x.toFixed(3)).join(', ')});
const BIRCH_FOOT = vec2f(${BIRCH.foot.map((x) => x.toFixed(3)).join(', ')});
const BIRCH_REPEAT = ${BIRCH.repeat.toFixed(3)};
const BIRCH_FADE = vec2f(${BIRCH.fade.map((x) => x.toFixed(4)).join(', ')});

// The tile the bark is laid in, metres round and up the trunk, and the tree's own number, which turns
// its hashes so no two trees wear one pattern.
var<private> barkTile: vec2f;
var<private> barkSeed: f32;

/** A cell at most one count outside 0 to \`count\`, wrapped into it. */
fn barkWrap(cell: vec2i, count: vec2i) -> vec2i {
  return select(select(cell, cell - count, cell >= count), cell + count, cell < vec2i(0));
}

/**
 * A number for a cell and a salt, whose fraction is the hash: the cell, salt and seed make one number
 * which two squarings spread over 0 to about 2400. Even for lattices up to about 640 cells across.
 */
fn barkChain(cell: vec2i, salt: f32) -> f32 {
  let phase = fract(salt * 0.3183099 + barkSeed);
  var n = fract(dot(vec2f(cell), vec2f(0.7548777, 0.5698403)) + phase);
  n *= n + 33.33;
  return 2.0 * n * n;
}

/** Two and three values 0 to 1 for a cell, unrelated to one another. */
fn barkHash2(cell: vec2i, salt: f32) -> vec2f {
  return fract(barkChain(cell, salt) * vec2f(1.0, 0.6180339));
}

fn barkHash3(cell: vec2i, salt: f32) -> vec3f {
  return fract(barkChain(cell, salt) * vec3f(1.0, 0.6180339, 0.4142136));
}

/** The cells about \`uv\` (0 to 1 over the tile) of a lattice of \`count\`, wrapped, and where in them it is, eased. */
struct BarkLattice {
  i0: vec2i,
  i1: vec2i,
  f: vec2f,
}

fn barkLattice(uv: vec2f, count: vec2i) -> BarkLattice {
  let x = uv * vec2f(count);
  let whole = floor(x);
  let f = x - whole;
  var l: BarkLattice;
  l.f = f * f * (3.0 - 2.0 * f);
  l.i0 = barkWrap(vec2i(whole), count);
  l.i1 = select(l.i0 + vec2i(1), vec2i(0), l.i0 + vec2i(1) >= count);
  return l;
}

/** Value noise, -1 to 1, repeating over the tile with \`count\` cells. */
fn barkNoise(uv: vec2f, count: vec2i, salt: f32) -> f32 {
  let l = barkLattice(uv, count);
  let a = fract(barkChain(l.i0, salt));
  let b = fract(barkChain(vec2i(l.i1.x, l.i0.y), salt));
  let c = fract(barkChain(vec2i(l.i0.x, l.i1.y), salt));
  let d = fract(barkChain(l.i1, salt));
  return mix(mix(a, b, l.f.x), mix(c, d, l.f.x), l.f.y) * 2.0 - 1.0;
}

/** Two noises on the same cells, each -1 to 1, for little more than one. */
fn barkNoise2(uv: vec2f, count: vec2i, salt: f32) -> vec2f {
  let l = barkLattice(uv, count);
  let a = barkHash2(l.i0, salt);
  let b = barkHash2(vec2i(l.i1.x, l.i0.y), salt);
  let c = barkHash2(vec2i(l.i0.x, l.i1.y), salt);
  let d = barkHash2(l.i1, salt);
  return mix(mix(a, b, l.f.x), mix(c, d, l.f.x), l.f.y) * 2.0 - 1.0;
}

/** How many cells of \`x\` by \`y\` metres the tile holds, a whole number each way. */
fn barkCells(x: f32, y: f32) -> vec2i {
  return max(vec2i(round(barkTile / vec2f(x, y))), vec2i(1));
}

/** 1 where a pixel \`reach\` metres across can show a thing \`size\` metres wide, 0 where it cannot. */
fn barkShows(size: f32, reach: f32) -> f32 {
  return 1.0 - smoothstep(0.35 * size, 0.8 * size, reach);
}

/**
 * A line \`halfWidth\` either side of its middle, \`off\` from it and \`soft\` at its edges: its profile
 * there, 0 to 1, and how much of it a pixel sees. A line thinner than a pixel is spread over about one
 * and keeps its area, not its contrast.
 */
fn barkLine(off: f32, halfWidth: f32, soft: f32, reach: f32) -> vec2f {
  let blur = 0.8 * reach;
  let seen = sqrt(halfWidth * halfWidth + blur * blur);
  let width = max(soft, blur);
  return vec2f(1.0 - smoothstep(seen - width, seen + width, off), halfWidth / seen);
}

/**
 * The cell of a scatter of points, one in each cell of a lattice of \`count\`, that \`uv\` lies in:
 * metres to its nearest border, where its point and the point across that border are (in uv), and its
 * own value 0 to 1. \`jitter\` 0 is a grid, 1 scatters each point over its whole cell.
 */
struct BarkCell {
  edge: f32,
  centre: vec2f,
  across: vec2f,
  value: f32,
}

fn barkVoronoi(uv: vec2f, count: vec2i, jitter: f32, salt: f32) -> BarkCell {
  let x = uv * vec2f(count);
  let home = vec2i(floor(x));
  let f = x - vec2f(home);
  let cell = barkTile / vec2f(count);
  // Each point's place from the pixel in cells, its value and its squared distance.
  var points: array<vec2f, 9>;
  var values: array<f32, 9>;
  var distances: array<f32, 9>;
  var best = 1e9;
  var nearest = 0;
  for (var k = 0; k < 9; k++) {
    let offset = vec2i(k % 3 - 1, k / 3 - 1);
    let h = barkHash3(barkWrap(home + offset, count), salt);
    let r = vec2f(offset) + 0.5 + (h.xy - 0.5) * jitter - f;
    points[k] = r;
    values[k] = h.z;
    distances[k] = dot(r, r);
    if (distances[k] < best) {
      best = distances[k];
      nearest = k;
    }
  }
  // The border to another point lies where the pixel is as far from both: (|r|² − |nearest|²) / 2 cells
  // along the line between them, whose length in metres is its length in cells over the cell's size.
  let mine = points[nearest];
  var edge2 = 1e9;
  var other = mine;
  for (var k = 0; k < 9; k++) {
    let away = (points[k] - mine) / cell;
    let gap = distances[k] - best;
    let border2 = gap * gap / (4.0 * max(dot(away, away), 1e-12));
    if (k != nearest && border2 < edge2) {
      edge2 = border2;
      other = points[k];
    }
  }
  var o: BarkCell;
  o.edge = sqrt(edge2);
  o.centre = uv + mine / vec2f(count);
  o.across = uv + other / vec2f(count);
  o.value = values[nearest];
  return o;
}

/**
 * Short lines round the trunk that thin to their ends, at most one in each cell of \`cell\` metres and
 * inside it: 1 on one. \`p\` is in metres.
 */
fn birchDash(p: vec2f, cell: vec2f, lengths: vec2f, widths: vec2f, amount: f32, salt: f32, reach: f32) -> f32 {
  let count = barkCells(cell.x, cell.y);
  let size = barkTile / vec2f(count);
  let at = p / size;
  let id = barkWrap(vec2i(floor(at)), count);
  let h = barkHash3(id, salt);
  let k = barkHash2(id, salt + 1.0);
  let halfLength = 0.5 * mix(lengths.x, lengths.y, k.x * k.x);
  let centre = vec2f(mix(halfLength, size.x - halfLength, h.x), (0.3 + 0.4 * h.y) * size.y);
  let d = fract(at) * size - centre;
  let t = saturate(abs(d.x) / halfLength);
  let width = mix(widths.x, widths.y, k.y) * (1.0 - t * t);
  let stroke = barkLine(abs(d.y), width, 0.0008, reach);
  return stroke.x * stroke.y * step(t, 0.999) * step(h.z, amount);
}

/** Where a branch was: a rough knot with wings that droop and thin from it, at most one in each cell. */
fn birchScar(p: vec2f, torn: vec2f, amount: f32, reach: f32) -> f32 {
  let count = barkCells(0.4, 0.4);
  let size = barkTile / vec2f(count);
  let at = p / size;
  let id = barkWrap(vec2i(floor(at)), count);
  let h = barkHash3(id, 71.0);
  let k = barkHash3(id, 72.0);
  if (h.z > amount) {
    return 0.0;
  }
  let halfLength = 0.022 + 0.1 * k.x * k.x;
  let d = (fract(at) - 0.36 - 0.28 * h.xy) * size + torn * halfLength * 0.3;
  let t = saturate(abs(d.x) / halfLength);
  let droop = d.y + halfLength * 0.5 * pow(max(t, 1e-4), 1.4);
  let thick = halfLength * (0.2 + 0.14 * k.y) * (1.0 - t) * (1.0 - t) + 0.003 * (1.0 - t);
  // The edges run high to low, so each is the low to high step taken from 1.
  let wings = (1.0 - smoothstep(0.7 * thick - reach, 1.3 * thick + reach, abs(droop))) * step(t, 0.999);
  let r = length(d / (halfLength * vec2f(0.24, 0.2 + 0.1 * k.z)));
  let soft = reach / (halfLength * 0.25);
  return max(wings, 1.0 - smoothstep(0.85 - soft, 1.2 + soft, r));
}

/** Bark at a pixel: its colour, linear, and its normal bent by the bark's relief. */
struct Bark {
  color: vec3f,
  normal: vec3f,
}

/**
 * A birch's bark over \`paper\` (the trunk's own colour, linear) at \`around\` (0 to 1 round its tube) and
 * \`up\` (metres up the tree from its foot), on a trunk \`girth\` metres round, for the tree numbered
 * \`seed\` (0 to 1), at \`world\` facing along \`normal\`. White paper with lenticels across it at two sizes,
 * strips peeled off to the bark under it with their edges curling and the black scars of old branches,
 * everything as soft as a pixel is wide; and at the foot black bark, split by fissures running up, that
 * reaches up the trunk in tongues to between \`BIRCH_FOOT\` metres. Where a pixel is too wide for the
 * paper's marks (\`BIRCH_FADE\`, metres) it is the paper's mean colour, and the foot still black.
 * Its relief is a height in metres, which bends the normal (\`barkNormal\`).
 */
@diagnostic(off, derivative_uniformity)
fn birchBark(paper: vec3f, around: f32, up: f32, girth: f32, seed: f32, normal: vec3f, world: vec3f) -> Bark {
  barkTile = vec2f(max(girth, 0.05), BIRCH_REPEAT);
  barkSeed = seed;
  let m = vec2f(around * barkTile.x, up);
  let dmx = dpdx(m);
  let dmy = dpdy(m);
  // Metres across a pixel.
  let reach = max(length(dmx), length(dmy));
  let far = smoothstep(BIRCH_FADE.x, BIRCH_FADE.y, reach);
  let uv = fract(m / barkTile);
  let p = uv * barkTile;
  let dark = paper * BIRCH_DARK;

  // The black foot, up to a line that wanders round the trunk and runs up in tongues along the fissures.
  var foot = 0.0;
  var fissure = 0.0;
  if (up < BIRCH_FOOT.y + 0.4) {
    let top = mix(BIRCH_FOOT.x, BIRCH_FOOT.y, 0.5 + 0.5 * barkNoise(uv, barkCells(0.25, BIRCH_REPEAT), 21.0))
      + 0.3 * barkNoise(uv, barkCells(0.05, 0.4), 22.0);
    foot = 1.0 - smoothstep(top - 0.02 - reach, top + 0.02 + reach, up);
    let ridge = barkNoise(uv, barkCells(0.03, 0.2), 23.0);
    fissure = 1.0 - smoothstep(0.0, 0.25 + 40.0 * reach, abs(ridge));
  }
  // The foot's grey plates between the black of its fissures, and its mean colour.
  let footColor = dark * mix(7.0, 1.2, fissure);
  let mean = mix(mix(paper, dark, 0.13), dark * 5.0, foot);
  var out: Bark;
  out.color = mean;
  out.normal = normal;
  if (far >= 1.0) {
    return out;
  }

  let fine = barkNoise2(uv, barkCells(0.012, 0.012), 55.0) * barkShows(0.012, reach);
  let lenticel = max(
    birchDash(p, vec2f(0.055, 0.02), vec2f(0.006, 0.024), vec2f(0.0006, 0.0015), 0.7 * BIRCH_LOOK.x, 100.0, reach),
    birchDash(p + vec2f(0.031, 0.0), vec2f(0.17, 0.08), vec2f(0.04, 0.14), vec2f(0.0017, 0.0042), 0.75 * BIRCH_LOOK.x, 200.0, reach));

  // Peeled strips, long round the trunk, their torn edges curling out.
  let sag = 0.022 * barkNoise(uv, barkCells(0.18, 0.07), 31.0);
  let sagging = uv + vec2f(0.0, sag / barkTile.y);
  let band = 0.6 * barkNoise(sagging, barkCells(0.4, 0.024), 33.0) + 0.3 * barkNoise(sagging, barkCells(0.2, 0.012), 34.0)
    + 0.22 * barkNoise(sagging, barkCells(0.05, 0.012), 37.0) + 0.06 * fine.x;
  let edge = mix(0.62, 0.16, BIRCH_LOOK.y);
  let peel = smoothstep(edge - reach, edge + 0.03 + reach, band);
  let curl = smoothstep(edge - 0.08, edge, band) * (1.0 - peel);

  let scar = birchScar(p, barkNoise2(uv, barkCells(0.035, 0.035), 61.0), 0.8 * BIRCH_LOOK.z, reach);
  let dash = lenticel * (1.0 - scar);
  let peeled = peel * (1.0 - scar);

  let swell = barkNoise(uv, barkCells(0.18, 0.05), 11.0);
  var height = 0.0007 * swell + 0.0005 * dash - 0.0008 * smoothstep(edge - 0.03, edge + 0.06 + reach, band) * (1.0 - scar) + 0.0011 * curl;
  height = mix(height, 0.0022 + 0.0015 * fine.y, scar);
  height = mix(height, 0.004 - 0.006 * fissure + 0.001 * fine.y, foot);

  // The paper lighter and darker, and pinker, in stretches, with faint streaks round the trunk.
  let tone = barkNoise2(uv, barkCells(0.35, 0.2), 81.0);
  var color = mix(paper * (1.0 + 0.12 * tone.x), paper * vec3f(0.98, 0.86, 0.76), saturate(1.2 * tone.y - 0.2));
  color *= 1.0 + 0.14 * barkNoise(uv, barkCells(0.12, 0.004), 85.0) * barkShows(0.004, reach);
  let beneath = paper * BIRCH_UNDER;
  color = mix(color, beneath, peeled);
  color = mix(color, mix(dark, beneath, 0.18), dash * 0.94);
  color = mix(color, dark * (0.75 + 1.6 * saturate(fine.x + 0.25)), scar);
  color = mix(color, footColor * (1.0 + 0.5 * fine.x), foot);
  out.color = mix(color, mean, far);

  // Relief that a pixel cannot show flattens, as a normal map's does in its mipmaps.
  out.normal = barkNormal(height, dmx, dmy, normal, world, (1.0 - far) / (1.0 + 150.0 * max(reach - 0.002, 0.0)));
  return out;
}

/**
 * Pine bark over \`trunk\` (the trunk's own colour, linear, which is the bark's mean) at \`around\`,
 * \`up\`, \`girth\`, \`seed\`, \`normal\` and \`world\` as \`birchBark\`'s: plates cut from a warped sheet,
 * longer up the trunk than round it and parted by dark furrows, flaked off in thin layers that step down
 * to the redder bark under them, their lower edges lifting. Where a pixel is too wide for any of it
 * (\`PINE_FADE\`, metres) it is the trunk's own colour.
 */
@diagnostic(off, derivative_uniformity)
fn pineBark(trunk: vec3f, around: f32, up: f32, girth: f32, seed: f32, normal: vec3f, world: vec3f) -> Bark {
  barkTile = vec2f(max(girth, 0.05), PINE_REPEAT);
  barkSeed = seed;
  let m = vec2f(around * barkTile.x, up);
  let dmx = dpdx(m);
  let dmy = dpdy(m);
  // Metres across a pixel.
  let reach = max(length(dmx), length(dmy));
  let far = smoothstep(PINE_FADE.x, PINE_FADE.y, reach);
  var out: Bark;
  out.color = trunk;
  out.normal = normal;
  if (far >= 1.0) {
    return out;
  }
  let uv = fract(m / barkTile);
  let width = PINE_LOOK.x;
  let stretch = PINE_LOOK.y;
  let grit = barkNoise2(uv, barkCells(0.012, 0.012), 25.0) * barkShows(0.012, reach);

  // The plates, cut from a warped sheet.
  let w = uv + 0.6 * barkNoise2(uv, barkCells(width, width * 1.5), 11.0) * width * vec2f(0.8, 0.5) / barkTile;
  let plate = barkVoronoi(w, barkCells(width, width * stretch), 0.9, 21.0);
  // Which way the nearest border runs, in the sheet squeezed along the trunk: the breaks across a plate
  // are thinner and shallower than the furrows up it.
  let towards = (plate.across - plate.centre) * barkTile / vec2f(1.0, stretch);
  let upright = abs(towards.x) * inverseSqrt(max(dot(towards, towards), 1e-12));
  let gap = width * (0.035 + 0.07 * fract(plate.value * 7.31)) * mix(0.5, 1.0, upright) * mix(0.3, 1.1, PINE_LOOK.z);
  let d = plate.edge + 0.065 * grit.x * width;
  let crack = barkLine(d, gap, 0.7 * gap + 0.00075, reach);
  // Nothing of a plate's own height is left at its border, where the next one's begins.
  let rise = smoothstep(0.0, gap * 2.5 + 0.004 + reach, d) * smoothstep(0.0, 0.003 + reach, plate.edge);
  let shade = fract(plate.value * 13.7);
  // The layers flaked off it, in steps.
  let layers = 6.3 * barkNoise(w, barkCells(width * 0.7, width * 1.4), 31.0) + plate.value * 3.0;
  let terrace = floor(layers) + smoothstep(0.7 - min(reach * 150.0, 0.6), 1.0, fract(layers));
  // A plate's lower edge lifts away from the trunk.
  let lower = saturate(-(w.y - plate.centre.y) * barkTile.y / stretch / (0.5 * width)) * rise;
  let height = -0.007 + (0.003 + 0.007 * PINE_LOOK.z) * rise * mix(0.75, 1.0, mix(upright, 1.0, rise))
    + 0.00065 * PINE_LOOK.w * terrace * rise * barkShows(0.008, reach) + 0.0035 * PINE_CURL * lower + 0.0009 * grit.x;
  let furrow = crack.x * crack.y * mix(0.6, 1.0, upright) * mix(0.55, 1.0, saturate(PINE_LOOK.z * 1.3));

  // Which layers show the bark under the outer one.
  let inner = step(0.66, fract(floor(layers) * 0.381 + shade * 0.6)) * PINE_LOOK.w;
  var color = mix(trunk * PINE_OUTER, trunk * PINE_INNER, inner * 0.85) * (0.78 + 0.44 * shade);
  color *= 1.0 + 0.4 * barkNoise(uv, barkCells(0.03, 0.03), 47.0) + 0.3 * grit.y;
  color = mix(color, trunk * PINE_FURROW, furrow);
  // Deep in a furrow the sky's light is shut out.
  color *= 1.0 - 0.45 * furrow;
  out.color = mix(color, trunk, far);
  out.normal = barkNormal(height, dmx, dmy, normal, world, (1.0 - far) / (1.0 + 80.0 * max(reach - 0.003, 0.0)));
  return out;
}

/**
 * \`normal\` bent by the slope of the bark's \`height\` (metres) round and up the trunk, worked out from how
 * the height and the bark's place on the trunk (\`dmx\`, \`dmy\`, metres) change to the next pixel across
 * and down, the slope scaled by \`flatten\`. \`world\` is the pixel's place. A quad of pixels is one triangle
 * of one trunk, so the slope is taken by all four though this is called where the GPU cannot prove it:
 * hence the diagnostic.
 */
@diagnostic(off, derivative_uniformity)
fn barkNormal(height: f32, dmx: vec2f, dmy: vec2f, normal: vec3f, world: vec3f, flatten: f32) -> vec3f {
  let change = vec2f(dpdx(height), dpdy(height));
  let det = dmx.x * dmy.y - dmx.y * dmy.x;
  if (abs(det) < 1e-12) {
    return normal;
  }
  let slope = clamp(vec2f(change.x * dmy.y - change.y * dmx.y, change.y * dmx.x - change.x * dmy.x) / det, vec2f(-2.0), vec2f(2.0)) * flatten;
  // Which ways round and up the trunk are in the world, from how the surface and the bark's place on it
  // change across the screen, flattened onto the surface.
  let dpx = dpdx(world);
  let dpy = dpdy(world);
  let aroundWay = (dpx * dmy.y - dpy * dmx.y) / det;
  let upWay = (dpy * dmx.x - dpx * dmy.x) / det;
  let roundOn = aroundWay - normal * dot(aroundWay, normal);
  let alongOn = upWay - normal * dot(upWay, normal);
  let tangents = vec2f(dot(roundOn, roundOn), dot(alongOn, alongOn));
  if (min(tangents.x, tangents.y) < 1e-12) {
    return normal;
  }
  return normalize(normal - slope.x * roundOn * inverseSqrt(tangents.x) - slope.y * alongOn * inverseSqrt(tangents.y));
}

/** The dither's place (0 to 15) at \`pixel\`. */
fn ditherAt(pixel: vec2u) -> u32 {
  // Copied to a variable first: WGSL only indexes a constant array with a constant.
  var bayer = BAYER_AT;
  return bayer[(pixel.y & 3u) * 4u + (pixel.x & 3u)];
}

/**
 * Which of a pixel's samples (a bit each) a tree \`fade\` of the way into its impostor draws as the
 * impostor; its solid draws the rest. With four samples a pixel the share is counted out in samples, the
 * dither rounding it either way and which sample goes first turning from pixel to pixel, so the two are
 * blended as the frame resolves. With one, the dither gives the whole pixel to one or the other.
 */
fn impostorSamples(fade: f32, pixel: vec2u, dither: f32) -> u32 {
  if (SAMPLES == 1u) {
    return select(0u, 1u, dither < fade);
  }
  let turn = pixel.x ^ (pixel.y << 1u);
  var mask = 0u;
  for (var i = 0u; i < 4u; i++) {
    if ((f32((i + turn) & 3u) + dither) * 0.25 < fade) {
      mask |= 1u << i;
    }
  }
  return mask;
}

/** The direction picture \`cell\` of a kind's grid was taken from (\`decodeView\` in impostors.ts). */
fn frameView(cell: vec2f) -> vec3f {
  let ab = cell / (FRAMES - 1.0) * 2.0 - 1.0;
  let p = vec2f(ab.x + ab.y, ab.x - ab.y) * 0.5;
  // How far in from the grid's edge, squared, is the direction's share of height: the rings crowd the horizon.
  let inward = max(0.0, 1.0 - abs(p.x) - abs(p.y));
  let rise = inward * inward;
  let level = p * ((1.0 - rise) / max(1.0 - inward, 1e-6));
  return normalize(vec3f(level.x, rise, level.y));
}

/** One picture's colour and coverage, normal and surface point (unit space, from the middle), weighted. */
struct Picture {
  albedo: vec4f,
  normal: vec3f,
  hit: vec3f,
}

/**
 * Picture \`cell\` as seen along \`sight\` from \`q\`, weighted by \`weight\` and its coverage there. \`whole\`
 * reads it wherever the line of sight falls and weighs it by \`weight\` alone: a texel off the tree holds
 * the colour, normal and depth of the nearest on it, so a pixel whose middle misses the tree but some of
 * whose samples are the tree's still finds the tree's surface (\`blend\`).
 */
fn picture(cell: vec2f, weight: f32, q: vec3f, sight: vec3f, fit: vec4f, lod: f32, whole: bool) -> Picture {
  var out: Picture;
  let v = frameView(cell);
  var right = vec3f(1.0, 0.0, 0.0);
  let level = vec2f(v.z, -v.x);
  if (dot(level, level) > 1e-12) {
    let r = normalize(level);
    right = vec3f(r.x, 0.0, r.y);
  }
  let up = cross(v, right);
  // Where the line of sight through the pixel crosses the picture's plane.
  let onPlane = q - sight * (dot(q, v) / max(dot(sight, v), 0.05));
  // The picture is stretched over the outline, from there, of the cylinder that holds the tree (\`frameExtent\`).
  let span = vec2f(fit.z, fit.z * v.y + fit.w * length(v.xz)) * MARGIN;
  let local = vec2f(dot(onPlane, right), dot(onPlane, up)) / span;
  if (weight <= 0.0 || (!whole && (abs(local.x) > 1.0 || abs(local.y) > 1.0))) {
    return out;
  }
  let inside = clamp(vec2f(local.x, -local.y) * 0.5 + 0.5, vec2f(0.5 / FRAME_PX), vec2f(1.0 - 0.5 / FRAME_PX));
  // The kind's tile reaches here interpolated, and some GPUs (NVIDIA's) bring a constant through a
  // hair off: 3 as 2.9999998, whose row and column are another kind's. Rounded, it is exact.
  let tile = round(fit.y);
  let tileAt = vec2f(tile % TILES, floor(tile / TILES)) * FRAMES;
  let uv = (tileAt + cell + inside) * (FRAME_PX / ATLAS_PX);
  let albedo = textureSampleLevel(impostorAlbedo, materialSampler, uv, lod);
  // Well off the tree: nothing more to read. Most of the quad is.
  if (albedo.a <= 0.0 && !whole) {
    return out;
  }
  let share = select(weight * albedo.a, weight, whole);
  // The depth pre-pass needs only the coverage.
  if (PREPASS == 1u) {
    out.albedo = vec4f(0.0, 0.0, 0.0, share);
    return out;
  }
  let nd = textureSampleLevel(impostorNormalDepth, materialSampler, uv, lod);
  out.albedo = vec4f(albedo.rgb * share, share);
  out.normal = (nd.rgb * 2.0 - 1.0) * share;
  out.hit = (onPlane + v * ((nd.a * 2.0 - 1.0) * fit.x)) * share;
  return out;
}

/**
 * The three pictures around the direction to the camera (\`g\`, where it falls on their grid), each
 * weighted by how near the direction is to it, added up: the albedo's alpha is the coverage.
 */
fn blend(g: vec2f, q: vec3f, sight: vec3f, fit: vec4f, lod: f32, whole: bool) -> Picture {
  let cell = clamp(floor(g), vec2f(0.0), vec2f(FRAMES - 2.0));
  let f = g - cell;
  var a: Picture;
  var b: Picture;
  var c: Picture;
  if (f.x + f.y < 1.0) {
    a = picture(cell, 1.0 - f.x - f.y, q, sight, fit, lod, whole);
    b = picture(cell + vec2f(1.0, 0.0), f.x, q, sight, fit, lod, whole);
    c = picture(cell + vec2f(0.0, 1.0), f.y, q, sight, fit, lod, whole);
  } else {
    a = picture(cell + vec2f(1.0, 1.0), f.x + f.y - 1.0, q, sight, fit, lod, whole);
    b = picture(cell + vec2f(0.0, 1.0), 1.0 - f.x, q, sight, fit, lod, whole);
    c = picture(cell + vec2f(1.0, 0.0), 1.0 - f.y, q, sight, fit, lod, whole);
  }
  var out: Picture;
  out.albedo = a.albedo + b.albedo + c.albedo;
  out.normal = a.normal + b.normal + c.normal;
  out.hit = a.hit + b.hit + c.hit;
  return out;
}

/** A world vector put into the tree's unit space: the inverse of \`treeToWorld\`. */
fn worldToTree(w: vec3f, e: vec4f) -> vec3f {
  return vec3f(e.x * w.x + e.y * w.z, e.z * w.y, e.x * w.z - e.y * w.x) / vec3f(e.w * e.w, e.z * e.z, e.w * e.w);
}

/** A vector in the tree's unit space put into the world: \`e\` is the model's first column's x and z, then height and crown. */
fn treeToWorld(u: vec3f, e: vec4f) -> vec3f {
  return vec3f(e.x * u.x - e.y * u.z, e.z * u.y, e.y * u.x + e.x * u.z);
}

fn surface(given: Surface) -> vec4f {
  // Before anything is discarded: how many texels of a picture a pixel spans, for the mip level.
  let texels = fwidth(given.uv) * (FRAME_PX * 0.5);
  let lod = clamp(log2(max(max(texels.x, texels.y), 1e-4)), 0.0, 3.0);
  // The same of the leaves' picture, for a leaf card.
  let sprayTexels = fwidth(given.uv) * SPRAY_PX;
  let sprayLod = clamp(log2(max(max(sprayTexels.x, sprayTexels.y), 1e-4)), 0.0, 6.0);
  // How much longer than wide a pixel is on the card: 1 seen face on, large seen along its edge.
  let sprayX = dpdx(given.uv) * SPRAY_PX;
  let sprayY = dpdy(given.uv) * SPRAY_PX;
  let sprayEdgeOn = max(dot(sprayX, sprayX), dot(sprayY, sprayY)) / max(abs(sprayX.x * sprayY.y - sprayX.y * sprayY.x), 1e-6);
  var s = given;
  let fade = s.extra[0].w;
  let pixel = vec2u(given.pixel);
  let dither = (f32(ditherAt(pixel)) + 0.5) / 16.0;
  let impostor = s.custom.w > 0.0;
  // After the depth pre-pass, a sample drawn at all is one the pre-pass kept: nothing to discard.
  let keep = PREPASS == 2u;
  let theirs = impostorSamples(fade, pixel, dither);
  if (impostor) {
    if (theirs == 0u && !keep) {
      discard;
    }
    let q = s.extra[0].xyz;
    let e = s.extra[2];
    // The pictures are picked by the direction to the camera from the tree's middle, the same over the
    // whole tree, but looked up along this pixel's own line of sight: a near tree is seen in perspective.
    let sight = normalize(worldToTree(frame.cameraPos.xyz - given.world, e));
    // The three pictures around the direction to the camera: where it falls on their grid.
    let g = s.extra[1].xy;
    var p = blend(g, q, sight, s.custom, lod, false);
    let cover = p.albedo.a;
    // The coverage is a distance to the silhouette, a half on it and \`SPREAD\` texels from none to whole:
    // how much of the pixel is inside the outline, and so which of its samples are the tree's.
    var mine = theirs;
    if (SAMPLES == 1u) {
      mine = select(mine, 0u, cover < 0.5);
    } else {
      let within = (cover - 0.5) * (2.0 * SPREAD) / max(0.5 * (texels.x + texels.y), 1e-3) + 0.5;
      var edges = EDGE_AT;
      for (var i = 0u; i < 4u; i++) {
        if (edges[i] >= within) {
          mine &= ~(1u << i);
        }
      }
    }
    if (!keep) {
      if (mine == 0u) {
        discard;
      }
      surfaceMask = mine;
    }
    if (PREPASS == 1u) {
      return vec4f(0.0);
    }
    // A small far tree spans many texels of its picture in a pixel, so the outline's distance can give it
    // samples of a pixel whose middle is off it, where every picture's coverage is nothing. Lit from
    // nothing, its normal would be no direction at all and its colour not a number (black on NVIDIA's
    // GPUs, a speck along every far treeline and blots in the water's mirror): it takes the nearest of the
    // tree instead.
    if (cover <= 0.0) {
      p = blend(g, q, sight, s.custom, lod, true);
    }
    let weight = max(p.albedo.a, 1e-4);
    let n = treeToWorld(p.normal / weight / vec3f(e.w * e.w, e.z * e.z, e.w * e.w), e);
    // Normals that cancel out face the camera rather than nowhere.
    s.normal = select(normalize(frame.cameraPos.xyz - given.world), normalize(n), dot(n, n) > 1e-12);
    s.world = given.world + treeToWorld(p.hit / weight - q, e);
    s.color = vec4f(s.color.rgb * p.albedo.rgb / weight, s.color.a);
  } else {
    var mine = ~theirs & ((1u << SAMPLES) - 1u);
    if (s.custom.w < -2.5) {
      // A leaf card: only what is inside a leaf's outline is drawn. The picture's alpha is a distance to
      // the outline, as an impostor's is, and counts out the pixel's samples the same way.
      let spray = textureSampleLevel(leafSpray, materialSampler, given.uv, sprayLod);
      // The smaller pictures lose what is thinner than their texels, so the outline is drawn out a little
      // with each: a crown keeps its cover far off.
      let inside = spray.a + ${FAR_CUT.thin.toFixed(3)} * sprayLod;
      if (SAMPLES == 1u) {
        mine = select(mine, 0u, inside < 0.5 || sprayEdgeOn > ${EDGE_ON[1].toFixed(1)});
      } else {
        // A pixel wider than the distance reaches still cuts at the outline, of the smaller picture read
        // there, rather than leaving half its samples all over the card. A card seen along its edge is
        // left out: its leaves would be streaks.
        let wide = clamp(0.5 * (sprayTexels.x + sprayTexels.y), 1e-3, ${FAR_CUT.wide.toFixed(1)});
        let within = (inside - 0.5) * (2.0 * SPRAY_SPREAD) / wide + 0.5 - smoothstep(${EDGE_ON[0].toFixed(1)}, ${EDGE_ON[1].toFixed(1)}, sprayEdgeOn);
        var edges = EDGE_AT;
        for (var i = 0u; i < 4u; i++) {
          if (edges[i] >= within) {
            mine &= ~(1u << i);
          }
        }
      }
      // The crown's colour there, times the leaf's own.
      s.color = vec4f(s.color.rgb * spray.rgb * 2.0, s.color.a);
    }
    if (!keep) {
      if (mine == 0u) {
        discard;
      }
      surfaceMask = mine;
    }
    // Where a fading solid really is: its corners were pressed toward the impostor's card.
    s.world = given.world + s.extra[1].xyz;
  }
  let eye = distance(s.world, frame.cameraPos.xyz) / ${NEAR_FADE.toFixed(1)};
  if (eye < dither && !keep) {
    discard;
  }
  if (PREPASS == 1u) {
    return vec4f(0.0);
  }
  // A trunk's bark, before the light: its relief bends the normal. A leaf card (under -2.5) has none.
  let bark = !impostor && s.custom.w > -2.5;
  if (bark && s.custom.w < -1.5) {
    let birch = birchBark(s.color.rgb, given.uv.x, s.extra[0].y, s.extra[2].x, s.extra[2].y, s.normal, s.world);
    s.color = vec4f(birch.color, s.color.a);
    s.normal = birch.normal;
  } else if (bark && s.custom.w < -0.5) {
    let pine = pineBark(s.color.rgb, given.uv.x, s.extra[0].y, s.extra[2].x, s.extra[2].y, s.normal, s.world);
    s.color = vec4f(pine.color, s.color.a);
    s.normal = pine.normal;
  }
  let wrap = clamp(dot(s.normal, frame.sunDir.xyz) * 0.5 + 0.5, 0.0, 1.0);
  let sun = sunShare(wrap);
  let hemi = mix(frame.hemiGround.rgb, frame.hemiSky.rgb, 0.5 * s.normal.y + 0.5);
  let albedo = under(s.color.rgb, s);
  // How much of a leaf this is, by its colour: green, not bark, snow or a flag.
  let leaf = smoothstep(0.0, 0.03, albedo.g - max(albedo.r, albedo.b));
  // Leaves in shade cool toward blue, leaves in the sun warm toward yellow.
  let tint = mix(vec3f(0.86, 0.96, 1.1), vec3f(1.05, 1.02, 0.88), smoothstep(0.35, 0.75, wrap));
  // Sun through the leaves: toward a sun behind the crown, its edges glow.
  let view = normalize(frame.cameraPos.xyz - s.world);
  let behind = pow(max(dot(-view, frame.sunDir.xyz), 0.0), 3.0);
  let edge = 1.0 - max(dot(s.normal, view), 0.0);
  let through = behind * (0.35 + 0.65 * edge) * THROUGH;
  // Leaves take the light with more between light and shade: a crown's lit side bright, its far side deep.
  let shaded = mix(sun, pow(sun, LEAF_CONTRAST), leaf);
  let lit = frame.sunColor.rgb * (shaded + through * leaf) + hemi + pointLight(s.world, s.normal);
  return vec4f(albedo * mix(vec3f(1.0), tint, leaf) / PI * lit, s.color.a);
}
`

/**
 * Opens an impostor's quad to face the camera and hands the fragment what it needs to find the tree
 * in its pictures; a solid stays where it is. Both work out how far into the fade they are.
 */
const IMPOSTOR_WGSL = /* wgsl */ `
/** Where on the grid of a kind's pictures (0 to its last, each way) a direction in unit space falls: \`encodeView\` in impostors.ts. */
fn viewCell(toward: vec3f) -> vec2f {
  let level = abs(toward.x) + abs(toward.z);
  let rise = max(toward.y, 0.0);
  let p = toward.xz * ((1.0 - sqrt(rise / max(level + rise, 1e-9))) / max(level, 1e-9));
  return (vec2f(p.x + p.y, p.x - p.y) * 0.5 + 0.5) * ${(IMPOSTOR_FRAMES - 1).toFixed(1)};
}

/**
 * How far the wind moves a point \`up\` of the way up a tree \`height\` metres tall standing at \`foot\`,
 * metres. The tree bends downwind, stiff at the foot and freest at the top, as a gust rolls downwind
 * across the trees and each tree swings on its own time, rocking a little across the wind too; the top
 * dips as it leans, so the trunk keeps about its length. A leaf (\`leaf\` 1) shivers on top of that,
 * each point its own way. \`params.wind\` is the wind's direction along x and z and how far it leans a
 * treetop, metres per metre of height.
 */
fn sway(at: vec3f, foot: vec3f, height: f32, up: f32, leaf: f32) -> vec3f {
  let strength = params.wind.z;
  if (strength <= 0.0) {
    return vec3f(0.0);
  }
  let wind = params.wind.xy;
  let time = frame.fog.w;
  let phase = dot(foot.xz, vec2f(0.37, 0.61));
  let gust = sin(dot(foot.xz, wind) * 0.06 - time * 0.8) * 0.5 + 0.5;
  let swing = sin(time * 1.1 + phase) * 0.35 + sin(time * 1.9 + phase * 1.7) * 0.15;
  let rock = vec2f(-wind.y, wind.x) * sin(time * 1.4 + phase * 2.3) * 0.25;
  let bend = clamp(up, 0.0, 1.0);
  let lean = (wind * (0.35 + 0.65 * gust + swing) + rock) * (bend * bend * height * strength);
  let dip = 0.5 * dot(lean, lean) / max(height * bend, 0.5);
  let shiver = sin(time * 7.0 + dot(at, vec3f(1.7, 2.3, 1.3))) * leaf * bend * ${LEAF_SHIVER.toFixed(3)};
  return vec3f(lean.x + shiver * 0.6, shiver * 0.3 - dip, lean.y + shiver * 0.5);
}

fn displace(world: vec3f, custom: vec4f, color: vec4f) -> vec3f {
  let c0 = vertexModel[0].xyz;
  let c1 = vertexModel[1].xyz;
  let c2 = vertexModel[2].xyz;
  let impostor = custom.w > 0.0;
  // The middle of the tree's bounds: an impostor's corners all start there, a solid carries it.
  var middle = world;
  if (!impostor) {
    middle = (vertexModel * vec4f(custom.xyz, 1.0)).xyz;
  }
  let band = max(params.fadeBand, 1e-3);
  let into = distance(middle, frame.cameraPos.xyz) - params.fadeFrom + band;
  var fade = clamp(into / band, 0.0, 1.0);
  // A solid's point in the tree's own frame, in metres from its foot: its height up the tree is the bark's.
  let fromFoot = world - vertexModel[3].xyz;
  vertexExtra[0] = vec4f(dot(c0, fromFoot) / length(c0), dot(c1, fromFoot) / length(c1), dot(c2, fromFoot) / length(c2), fade);
  let toward = normalize(frame.cameraPos.xyz - middle);
  let foot = vertexModel[3].xyz;
  let height = length(c1);
  if (!impostor) {
    // A trunk's girth, metres (\`barkTube\` gives its radius at its foot in the tree's unit space, whose
    // crown is 1 wide), and a number 0 to 1 of the tree's own: a birch's bark is laid round it by them.
    vertexExtra[2] = vec4f(vertexUv.y * length(c0) * 6.2831853, fract(dot(foot.xz, vec2f(0.6180339, 0.4142136))), 0.0, 0.0);
    // Swayed first, the bark's pattern above taken where the point stands still, so it stays on the trunk.
    // A leaf is told by its colour, as the fragment tells it.
    let leaf = smoothstep(0.0, 0.03, color.g - max(color.r, color.b));
    let moved = world + sway(world, foot, height, dot(c1, fromFoot) / (height * height), leaf);
    // Fading, the solid's pixels lie among the impostor's, which are on a flat card through the tree's
    // middle: the ink would draw a line at every step between the two. So the solid is pressed toward
    // that card, each corner slid along its own line of sight (it stays where it is on the screen), to a
    // twentieth of its depth either side, over the third of a band before the fade starts. Its light is
    // worked out where it really is.
    let press = clamp(into / (band / 3.0) + 1.0, 0.0, 1.0);
    if (press <= 0.0) {
      return moved;
    }
    let sight = moved - frame.cameraPos.xyz;
    let onCard = dot(middle - frame.cameraPos.xyz, toward) / dot(sight, toward);
    let pressed = frame.cameraPos.xyz + sight * mix(1.0, onCard, press * 0.95);
    vertexExtra[1] = vec4f(moved - pressed, 0.0);
    return pressed;
  }
  // The mirror on the water draws every tree as its impostor, whole.
  if (frame.lightCount.z > 0.5) {
    fade = 1.0;
  }
  let crown = length(c0);
  var right = vec3f(1.0, 0.0, 0.0);
  let level = vec2f(toward.z, -toward.x);
  if (dot(level, level) > 1e-12) {
    let r = normalize(level);
    right = vec3f(r.x, 0.0, r.y);
  }
  let up = cross(toward, right);
  // The outline of the upright cylinder that holds the tree. A near one, seen in perspective, spreads
  // past its outline on the plane through its middle.
  let reach = custom.x * max(crown, height);
  let near = reach / max(distance(middle, frame.cameraPos.xyz), reach * 1.2);
  let spread = 1.03 / sqrt(1.0 - near * near);
  let wide = custom.z * crown * spread;
  let tall = (custom.z * crown * length(up.xz) + custom.w * height * abs(up.y)) * spread;
  var corner = middle + right * (vertexUv.x * wide) + up * (vertexUv.y * tall);
  // Into unit space: the model's 3×3 is a turn and a scale, so its inverse is its transpose over the scales squared.
  let inverse = vec3f(1.0 / (crown * crown), 1.0 / (height * height), 1.0 / dot(c2, c2));
  let offset = corner - middle;
  vertexExtra[0] = vec4f(vec3f(dot(c0, offset), dot(c1, offset), dot(c2, offset)) * inverse, fade);
  vertexExtra[1] = vec4f(viewCell(vec3f(dot(c0, toward), dot(c1, toward), dot(c2, toward)) * inverse), 0.0, 0.0);
  vertexExtra[2] = vec4f(c0.x, c0.z, height, crown);
  // The card sways as the solid does, sheared by how high each corner is, so the fade between them holds.
  return corner + sway(corner, foot, height, dot(c1, corner - foot) / (height * height), 0.0);
}
`

/** Summer's colours: nothing lies on the leaves. */
const SUMMER_WGSL = /* wgsl */ `
fn under(color: vec3f, s: Surface) -> vec3f {
  return color;
}
`

/**
 * Winter's: faded needles and leaves, and snow on what faces the sky. The noise, in world space so no
 * two trees wear the same pattern, breaks the snow's edge into clumps, leaving crowns half covered.
 */
const WINTER_WGSL = /* wgsl */ `
fn under(color: vec3f, s: Surface) -> vec3f {
  let grey = dot(color, vec3f(0.3, 0.59, 0.11));
  let faded = mix(color, vec3f(grey), 0.6) * 0.7;
  let p = s.world * vec3f(2.3, 3.1, 2.3);
  let clumps = sin(p.x + sin(p.y * 1.3)) * sin(p.z + sin(p.y * 0.9)) * 0.5 + sin(p.y * 2.1 + p.x * 1.7) * 0.2;
  let cover = smoothstep(-0.12, 0.1, s.normal.y + clumps * 0.4);
  return mix(faded, vec3f(0.94, 0.96, 0.99), cover);
}
`

/** A kind's solid, and the levels that take over from it with the distances they do. */
interface Shapes {
  full: Geometry
  levels: DetailLevel[]
}

let shared: { geometries: Map<number, Shapes>; frames: Map<number, ImpostorFrame>; atlas: { albedo: Texture; normalDepth: Texture; spray: Texture }; material: ShaderMaterial; standalone: ShaderMaterial } | undefined
/** The quality's `treeDetail`, for the fade's distances. */
let treeDetail = 1

function foliage(atlas: { albedo: Texture; normalDepth: Texture; spray: Texture }, fadeFrom: number, fadeBand: number, sways = true) {
  return new ShaderMaterial({
    wgsl: FOLIAGE_WGSL + (winter ? WINTER_WGSL : SUMMER_WGSL),
    vertex: IMPOSTOR_WGSL,
    vertexColors: true,
    uniforms: { fadeFrom, fadeBand, wind: [Math.cos(WIND_HEADING), Math.sin(WIND_HEADING), sways ? TREE_SWAY : 0, 0] },
    textures: { impostorAlbedo: atlas.albedo, impostorNormalDepth: atlas.normalDepth, leafSpray: atlas.spray },
    // Impostors stack many deep in a forest, each pixel three pictures' reads: settle what is in front
    // first, then shade only that.
    depthPrepass: true,
    // The fade and the impostor's outline are counted out in samples.
    coverage: true,
  })
}

/**
 * A solid's leaf cards, for its impostor's pictures on `sheet`: each drawn as the rough shape of its
 * spray. On a sheet finer than the browser's the shape is fine enough to have the leaves' own light
 * and dark in it, as the solid's cards have near.
 */
function cutOut(solid: Geometry, sheet = IMPOSTOR_SHEET): CutOut {
  const { shows, tint } = sprayCut(sheet.leafBlock)
  return { card: (vertex) => solid.custom![vertex * 4 + 3] === LEAF_CARD, shows, tint: sheet.leafBlock < IMPOSTOR_SHEET.leafBlock ? tint : undefined }
}

/** The atlas a worker baked before the first tree was built, until `prototypes` takes it. */
let ahead: ImpostorAtlas | null = null

/** Every kind's impostor pictures, baked from its solid: half a second of work on the browser's sheet, with no scene or DOM in it. */
export function bakeTreeAtlas(sheet = IMPOSTOR_SHEET): ImpostorAtlas {
  const pixels = emptyAtlas(sheet)
  for (const kind of KIND_TILES) {
    const { full, frame } = treeGeometries(kind)
    bakeImpostor(full, frame, KIND_TILES.indexOf(kind), pixels, true, cutOut(full, sheet), sheet)
  }
  return pixels
}

/** Hands over an atlas baked elsewhere (`bakeTreeAtlas` in a worker), for the first tree built to use. */
export function adoptTreeAtlas(pixels: ImpostorAtlas) {
  if (!shared) ahead = pixels
}

function prototypes() {
  if (!shared) {
    const geometries = new Map<number, Shapes>()
    const frames = new Map<number, ImpostorFrame>()
    // Baked ahead in a worker (`bakeTreesAhead`) where there is one, else here and now.
    const pixels = ahead ?? emptyAtlas()
    const baked = ahead !== null
    ahead = null
    for (const kind of KIND_TILES) {
      const { full, impostor, coarse, shadow, frame } = treeGeometries(kind)
      frames.set(kind, frame)
      if (!baked) bakeImpostor(full, frame, KIND_TILES.indexOf(kind), pixels, true, cutOut(full))
      // The impostor is turned in the vertex shader, which the shadow pass does not run: it casts from solids.
      const levels: DetailLevel[] = [
        { geometry: impostor, from: TREE_LEVELS_FROM[0]!, fade: TREE_FADE, shadow: coarse },
        { geometry: impostor, from: TREE_LEVELS_FROM[1]!, shadow },
      ]
      geometries.set(kind, { full, levels })
    }
    // Nine megabytes each, baked once: only the GPU keeps them (`rebakeTreeImpostors` bakes them again for a new one).
    const texture = (data: Uint8Array, srgb: boolean) =>
      new Texture({ data, width: IMPOSTOR_ATLAS_PX, height: IMPOSTOR_ATLAS_PX }, { srgb, wrap: 'clamp', mipmaps: true, uploadOnce: true })
    // The leaves' picture is small and kept, so a new device is given it again with nothing baked.
    const spray = new Texture({ data: leafSpray(), width: LEAF_SPRAY_WIDTH, height: LEAF_SPRAY_PX }, { srgb: false, wrap: 'clamp', mipmaps: true })
    const atlas = { albedo: texture(pixels.albedo, true), normalDepth: texture(pixels.normalDepth, false), spray }
    shared = {
      geometries,
      frames,
      atlas,
      material: foliage(atlas, TREE_LEVELS_FROM[0]! * treeDetail, TREE_FADE * treeDetail),
      // A felled tree is a mesh of its own, drawn as a solid however far off.
      // A felled tree does not sway as it falls or lies.
      standalone: foliage(atlas, 1e9, 1, false),
    }
  }
  return shared
}

/** Moves the fade with the quality's `treeDetail`, which the renderer scales the levels by. */
/**
 * Bakes the trees' impostors again, for a new graphics device: the atlas's pixels were let go once
 * the old one had them.
 */
export function rebakeTreeImpostors() {
  if (!shared) return
  const pixels = emptyAtlas()
  for (const kind of KIND_TILES) bakeImpostor(shared.geometries.get(kind)!.full, shared.frames.get(kind)!, KIND_TILES.indexOf(kind), pixels, true, cutOut(shared.geometries.get(kind)!.full))
  for (const [texture, data] of [[shared.atlas.albedo, pixels.albedo], [shared.atlas.normalDepth, pixels.normalDepth]] as const) {
    texture.source = { data, width: IMPOSTOR_ATLAS_PX, height: IMPOSTOR_ATLAS_PX }
    texture.needsUpdate()
  }
}

/** Which way the wind blows, a unit \`[x, z]\`: the trees sway along it. */
export function setTreeWind(direction: readonly [number, number]) {
  if (!shared) return
  const wind = shared.material.uniforms.wind as number[]
  wind[0] = direction[0]
  wind[1] = direction[1]
  shared.material.needsUpdate()
}

export function setTreeDetail(detail: number) {
  treeDetail = detail
  if (!shared) return
  shared.material.uniforms.fadeFrom = TREE_LEVELS_FROM[0]! * detail
  shared.material.uniforms.fadeBand = TREE_FADE * detail
  shared.material.needsUpdate()
}

/** A turn about the vertical, from the position, so neighbours of one kind do not all look alike. */
function spin(tree: Tree): number {
  return treeTurn(tree.x, tree.z)
}

/**
 * One standalone mesh of `tree`, in a pivot at its foot, for a tree that is no longer an
 * instance: the pivot is where it turns as it falls. Geometry and material are the shared ones.
 */
export function standaloneTree(tree: Tree): { pivot: Group; mesh: Mesh } {
  const { geometries, standalone } = prototypes()
  const mesh = new Mesh((geometries.get(tree.kind) ?? geometries.get(TREE_BIRCH)!).full, standalone)
  mesh.quaternion.setFromAxisAngle(0, 1, 0, spin(tree))
  mesh.scale.set(tree.crown, tree.height, tree.crown)
  mesh.castShadow = true
  mesh.userData.sharedGeometry = true
  const pivot = new Group()
  pivot.position.set(tree.x, tree.base, tree.z)
  pivot.add(mesh)
  return { pivot, mesh }
}

/**
 * Tree number `index` of a tile drawn in `group` as it stands: its instance's slot and the matrix it was
 * built with, and the share of its size it is drawn at (1 whole, 0 gone, between for a tree growing
 * back). Null for one not drawn here.
 */
function treeInstance(group: Node, index: number): { mesh: InstancedMesh; slot: number; original: Float32Array; scales: Map<number, number> } | null {
  for (const child of group.children) {
    const slot = (child.userData.treeSlots as Map<number, number> | undefined)?.get(index)
    if (slot === undefined || !(child instanceof InstancedMesh)) continue
    const originals = (child.userData.treeOriginals ??= new Map<number, Float32Array>()) as Map<number, Float32Array>
    const scales = (child.userData.treeScales ??= new Map<number, number>()) as Map<number, number>
    let original = originals.get(index)
    if (!original) {
      original = child.matrices.slice(slot * 16, slot * 16 + 16)
      originals.set(index, original)
    }
    return { mesh: child, slot, original, scales }
  }
  return null
}

/**
 * Takes tree number `index` out of a tile's instanced trees drawn in `group`, to be felled. Returns
 * false if it is not standing there (felled already, or a sapling, which nothing fells).
 */
export function removeTreeInstance(group: Node, index: number): boolean {
  const tree = treeInstance(group, index)
  if (!tree || (tree.scales.get(index) ?? 1) < TREE_YOUNG_SCALE) return false
  setTreeScale(tree, index, 0)
  return true
}

/**
 * Draws tree number `index` of a tile drawn in `group` again, at `scale` of its size about its foot:
 * a sapling or a young tree growing back, or 1 for whole (DESTRUCTION.md#regrowth). Returns false if the tile
 * does not draw it.
 */
export function showTreeInstance(group: Node, index: number, scale: number): boolean {
  const tree = treeInstance(group, index)
  if (!tree) return false
  setTreeScale(tree, index, scale)
  return true
}

function setTreeScale(tree: NonNullable<ReturnType<typeof treeInstance>>, index: number, scale: number) {
  const m = tree.original.slice()
  // The upper 3 × 3 is turn and size; the foot (the translation) stays, so a tree felled is shrunk to
  // nothing where it stood and the mesh's bounds do not stretch to the origin.
  for (const k of [0, 1, 2, 4, 5, 6, 8, 9, 10]) m[k]! *= scale
  tree.mesh.setMatrixAt(tree.slot, m)
  tree.mesh.needsUpdate()
  if (scale >= 1) tree.scales.delete(index)
  else tree.scales.set(index, scale)
}

/**
 * One tile's trees: one instanced mesh per archetype present, so at most ten draw calls a level of
 * detail however many trees there are. The geometries and material are shared by all tiles (`disposeTile` leaves
 * them), only the instance buffers belong to the tile.
 */
export function buildTrees(trees: readonly Tree[], shore: Shore | null = null): InstancedMesh[] {
  if (trees.length === 0) return []
  const { geometries, material } = prototypes()
  const byKind = new Map<number, { tree: Tree; index: number }[]>()
  const rocks: { tree: Tree; index: number }[] = []
  trees.forEach((tree, index) => {
    if (isRock(tree.kind)) return void rocks.push({ tree, index })
    // A disc golf basket stands among the trees for its collider only: `render/baskets.ts` draws it.
    if (tree.kind === TREE_BASKET) return
    const list = byKind.get(tree.kind) ?? []
    list.push({ tree, index })
    byKind.set(tree.kind, list)
  })
  const matrix = mat4.create()
  const meshes: InstancedMesh[] = buildRocks(trees, rocks, shore)
  for (const [kind, list] of byKind) {
    const shapes = geometries.get(kind) ?? geometries.get(TREE_BIRCH)!
    const mesh = new InstancedMesh(shapes.full, material, list.length)
    // Each tree is culled on its own and drawn in the shape its own distance picks.
    mesh.levels = shapes.levels
    mesh.shadowLevel = TREE_SHADOW_LEVEL
    // Which instance is which tree of the tile, so one can be felled.
    const slots = new Map<number, number>()
    mesh.userData.treeSlots = slots
    list.forEach(({ tree, index }, i) => {
      slots.set(index, i)
      const half = spin(tree) / 2
      mesh.setMatrixAt(i, mat4.compose(matrix, tree.x, tree.base, tree.z, 0, Math.sin(half), 0, Math.cos(half), tree.crown, tree.height, tree.crown))
    })
    mesh.needsUpdate()
    mesh.castShadow = true
    mesh.receiveShadow = false
    mesh.userData.sharedGeometry = true
    meshes.push(mesh)
  }
  return meshes
}
