import { Texture, type Geometry, type Material, type Mesh, type PixelData } from '@ragnarok/engine'
import { smoothstep } from '@/math'
import { litMaterial, MATTE } from './lit'
import type { Tracks } from './looks'

/**
 * A tracked vehicle's tracks as linked shoes moving round its wheels: a texture of one link, drawn here
 * from its look (`looks::tracks`), repeats round each track part of the model (`track_L`, `track_R`,
 * built by `track` in tools/vehicles/common.py), and its material's uv offset scrolls it as that side rolls.
 *
 * The part's uv: u is how far round the loop a point is, in links; v where the face lies across the
 * texture, in three bands (as the engine sees it, glTF's v being Blender's flipped): the links' ends on
 * the track's two sides, the inside the road wheels run on, and the tread on the ground.
 */
const ENDS: readonly [number, number] = [0, 0.125]
const INSIDE: readonly [number, number] = [0.125, 0.5]
const TREAD: readonly [number, number] = [0.5, 1]
export const TRACK_BANDS = { ends: ENDS, inside: INSIDE, tread: TREAD }

/** Texels along one link and across all three bands. */
const ALONG = 64
const ACROSS = 256
/** How steep the relief looks in the normal map: the height's change over a texel, times this. */
const RELIEF = 10

/** An integer hash of a texel, 0..1. */
function hash(x: number, y: number, seed: number) {
  let h = Math.imul(x, 374761393) ^ Math.imul(y, 668265263) ^ Math.imul(seed, 2147483647)
  h = Math.imul(h ^ (h >>> 13), 1274126177)
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296
}

/** Smooth noise over cells `cell` texels wide, wrapping along the link (`ALONG` texels), 0..1. */
function smooth(x: number, y: number, cell: number, seed: number) {
  const u = x / cell, v = y / cell
  const x0 = Math.floor(u), y0 = Math.floor(v)
  const fx = u - x0, fy = v - y0
  const sx = fx * fx * (3 - 2 * fx), sy = fy * fy * (3 - 2 * fy)
  const wrap = ALONG / cell
  const at = (i: number, j: number) => hash(((i % wrap) + wrap) % wrap, j, seed)
  const top = at(x0, y0) + (at(x0 + 1, y0) - at(x0, y0)) * sx
  const bottom = at(x0, y0 + 1) + (at(x0 + 1, y0 + 1) - at(x0, y0 + 1)) * sx
  return top + (bottom - top) * sy
}

/** A rounded box's height: 1 inside [u0, u1] × [v0, v1] (shares of the link and of the band), falling to 0 over `edge`. */
function block(u: number, v: number, u0: number, u1: number, v0: number, v1: number, edge = 0.04) {
  return Math.min(smoothstep(u0, u0 + edge, u), 1 - smoothstep(u1 - edge, u1, u), smoothstep(v0, v0 + edge, v), 1 - smoothstep(v1 - edge, v1, v))
}

interface Surface {
  /** How high the surface stands, 0 to 1. */
  height: number
  /** How much of it is rubber, 0 to 1. */
  rubber: number
}

/**
 * The surface of one link at `u` along it (0 to 1, a pin at each end) and `v` across the band `band`
 * (0 to 1). The links meet in a gap at u = 0.
 */
function surface(tracks: Tracks, band: 'ends' | 'inside' | 'tread', u: number, v: number): Surface {
  // The gap where two links hinge on their pin.
  const link = block(u, 0.5, 0.06, 0.94, 0, 1, 0.05)
  if (band === 'ends') {
    // The end of each link, and the round boss of its pin standing out in the gap.
    const pin = 1 - smoothstep(0.08, 0.13, Math.hypot(Math.min(u, 1 - u) * 0.5, (v - 0.5) * 0.35))
    return { height: Math.max(link * 0.55 * block(u, v, 0, 1, 0.12, 0.88, 0.2), pin * 0.8), rubber: 0 }
  }
  if (band === 'inside') {
    // A flat path for the road wheels, and the guide horns standing up between them.
    const horns = tracks.guides === 1 ? [[0.42, 0.58]] : [[0.3, 0.38], [0.62, 0.7]]
    const horn = Math.max(...horns.map(([v0, v1]) => block(u, v, 0.18, 0.82, v0!, v1!, 0.05)))
    const pins = block(u, v, 0, 0.12, 0.02, 0.98, 0.02) + block(u, v, 0.88, 1, 0.02, 0.98, 0.02)
    return { height: Math.max(link * 0.45, horn, Math.min(pins, 1) * 0.3), rubber: 0 }
  }
  // The tread: a pin's end connector at each side and across the middle, then the shoe.
  const connectors = Math.max(block(u, v, 0, 0.14, 0, 0.12, 0.03), block(u, v, 0, 0.14, 0.88, 1, 0.03), block(u, v, 0.86, 1, 0, 0.12, 0.03), block(u, v, 0.86, 1, 0.88, 1, 0.03))
  if (tracks.pads) {
    // Two rubber pads on the steel shoe, either side of the middle.
    const pads = Math.max(block(u, v, 0.16, 0.84, 0.1, 0.46, 0.06), block(u, v, 0.16, 0.84, 0.54, 0.9, 0.06))
    return { height: Math.max(link * 0.4, pads * 0.85, connectors * 0.65), rubber: pads }
  }
  // A cast shoe with a grouser across it and two hollows cast into it either side of the middle.
  const grouser = block(u, v, 0.4, 0.6, 0.04, 0.96, 0.06)
  const hollows = Math.max(block(u, v, 0.14, 0.36, 0.2, 0.42, 0.05), block(u, v, 0.14, 0.36, 0.58, 0.8, 0.05), block(u, v, 0.64, 0.86, 0.2, 0.42, 0.05), block(u, v, 0.64, 0.86, 0.58, 0.8, 0.05))
  return { height: Math.max(link * (0.5 - hollows * 0.2), grouser, connectors * 0.6), rubber: 0 }
}

function unpack(c: number) {
  return [(c >> 16) & 0xff, (c >> 8) & 0xff, c & 0xff] as const
}

/**
 * A link's colour and normal maps, `ALONG` × `ACROSS` texels: the height of `surface` gives both, the
 * normal by its slope, and the colour as steel worn bright where it stands up and caked with mud in the
 * gaps and hollows, rubber on the pads.
 */
export function trackPixels(tracks: Tracks, seed = 1): { color: PixelData; normal: PixelData } {
  const heights = new Float32Array(ALONG * ACROSS)
  const rubber = new Float32Array(ALONG * ACROSS)
  for (let y = 0; y < ACROSS; y++) {
    const v = (y + 0.5) / ACROSS
    const [band, [v0, v1]] = v < ENDS[1] ? (['ends', ENDS] as const) : v < INSIDE[1] ? (['inside', INSIDE] as const) : (['tread', TREAD] as const)
    for (let x = 0; x < ALONG; x++) {
      const s = surface(tracks, band, (x + 0.5) / ALONG, (v - v0) / (v1 - v0))
      heights[y * ALONG + x] = s.height
      rubber[y * ALONG + x] = s.rubber
    }
  }
  const color = new Uint8Array(ALONG * ACROSS * 4)
  const normal = new Uint8Array(ALONG * ACROSS * 4)
  const steel = unpack(tracks.steel), pad = unpack(tracks.rubber), mud = unpack(tracks.mud)
  const at = (x: number, y: number) => heights[Math.min(Math.max(y, 0), ACROSS - 1) * ALONG + ((x + ALONG) % ALONG)]!
  for (let y = 0; y < ACROSS; y++) {
    for (let x = 0; x < ALONG; x++) {
      const i = y * ALONG + x
      const h = heights[i]!
      // The slope, in height per texel, along u and along v: wrapping along the link, clamped across.
      const du = (at(x + 1, y) - at(x - 1, y)) / 2
      const dv = (at(x, y + 1) - at(x, y - 1)) / 2
      const nx = -du * RELIEF, ny = -dv * RELIEF
      const length = Math.hypot(nx, ny, 1)
      normal[i * 4] = Math.round((nx / length * 0.5 + 0.5) * 255)
      normal[i * 4 + 1] = Math.round((ny / length * 0.5 + 0.5) * 255)
      normal[i * 4 + 2] = Math.round((1 / length * 0.5 + 0.5) * 255)
      normal[i * 4 + 3] = 255
      // Mud lies in what is low, in clods, and the deepest of it is in shadow; edges that stand up are
      // worn to bright steel.
      const grain = smooth(x, y, 4, seed) * 0.6 + smooth(x, y, 2, seed + 3) * 0.4
      const caked = (1 - smoothstep(0.15, 0.45, h)) * (0.35 + 0.45 * grain)
      const deep = 0.45 + 0.55 * smoothstep(0.0, 0.4, h)
      const top = smoothstep(0.6, 0.95, h) * (1 - rubber[i]!)
      const polished = Math.max(smoothstep(0.08, 0.2, Math.hypot(du, dv)) * 0.5, 0.35) * top
      const shade = 0.85 + 0.3 * smooth(x, y, 8, seed + 7)
      for (let c = 0; c < 3; c++) {
        let value = (steel[c]! + (pad[c]! - steel[c]!) * rubber[i]!) * shade
        value += (mud[c]! - value) * caked
        value += (Math.min(steel[c]! * 2.2, 255) - value) * polished
        value *= deep
        color[i * 4 + c] = Math.round(Math.min(Math.max(value, 0), 255))
      }
      color[i * 4 + 3] = 255
    }
  }
  return { color: { data: color, width: ALONG, height: ACROSS }, normal: { data: normal, width: ALONG, height: ACROSS } }
}

const textures = new Map<Tracks, { map: Texture; normal: Texture }>()

/** The colour and normal maps of links that look like `tracks`, made on first use and shared. */
export function trackTextures(tracks: Tracks) {
  let pair = textures.get(tracks)
  if (!pair) {
    const { color, normal } = trackPixels(tracks, textures.size + 1)
    pair = { map: new Texture(color, { wrap: 'repeat', anisotropy: 4 }), normal: new Texture(normal, { wrap: 'repeat', anisotropy: 4, srgb: false }) }
    textures.set(tracks, pair)
  }
  return pair
}

/** A material for one side's track, its own so that its maps scroll apart from the other side's. */
export function trackMaterial(tracks: Tracks): Material {
  const { map, normal } = trackTextures(tracks)
  return litMaterial({ map, normalMap: normal, tangentNormals: true, ...MATTE, name: 'track' })
}

const perMetre = new WeakMap<Geometry, number>()

/**
 * How many links of a track part's texture go by for each metre its tread moves: the links over the
 * length of the outside of its loop. Read off the edges that run round the loop on the tread (those
 * along which v stays the same and u changes), the outermost of which give the fewest per metre.
 */
export function linksPerMetre(geometry: Geometry): number {
  let found = perMetre.get(geometry)
  if (found !== undefined) return found
  const p = geometry.positions
  const uv = geometry.uvs
  if (!uv) throw new Error('a track part has no uvs')
  const corner = (t: number, c: number) => (geometry.indices ? geometry.indices[t * 3 + c]! : t * 3 + c)
  found = Infinity
  const triangles = (geometry.indices ? geometry.indices.length : p.length / 3) / 3
  for (let t = 0; t < triangles; t++) {
    for (let c = 0; c < 3; c++) {
      const a = corner(t, c), b = corner(t, (c + 1) % 3)
      const du = Math.abs(uv[a * 2]! - uv[b * 2]!), dv = Math.abs(uv[a * 2 + 1]! - uv[b * 2 + 1]!)
      if (dv > 1e-5 || du < 1e-5) continue
      const metres = Math.hypot(p[a * 3]! - p[b * 3]!, p[a * 3 + 1]! - p[b * 3 + 1]!, p[a * 3 + 2]! - p[b * 3 + 2]!)
      if (metres > 1e-5) found = Math.min(found, du / metres)
    }
  }
  if (!Number.isFinite(found)) throw new Error('a track part has no edge round its loop')
  perMetre.set(geometry, found)
  return found
}

/** How far to either side of a road wheel's middle the track lies flat under it, metres (`TRACK_FLAT` in tools/vehicles/common.py). */
const FLAT = 0.15
/** How far past a road wheel's rim the track lying round it reaches, metres: its own thickness and a little. */
const ROUND = 0.1

/** A road wheel a track lies under: its axle's height and place along the hull, and its radius, metres. */
export interface RoadWheel {
  y: number
  z: number
  radius: number
}

/** The corners of a track part that ride with its road wheels: each one's index, the two wheels it lies between, and how much of the second it follows. */
interface Riding {
  corners: Uint32Array
  wheels: Uint8Array
  shares: Float32Array
  /** The corners from the first to the last of them, which are sent again when they move. */
  first: number
  count: number
}

/**
 * Which corners of a track part ride with `wheels` (front first): those round a wheel go with it, those on the
 * run between two go partly with either, and the rest, up over the sprocket and the idler and back along the
 * top, stay with the hull.
 */
function riding(geometry: Geometry, wheels: readonly RoadWheel[]): Riding {
  const corners: number[] = [], between: number[] = [], shares: number[] = []
  const p = geometry.positions
  const last = wheels.length - 1
  for (let i = 0; i < p.length / 3; i++) {
    const y = p[i * 3 + 1]!, z = p[i * 3 + 2]!
    let next = wheels.findIndex((wheel) => wheel.z >= z)
    if (next < 0) next = last
    const at = Math.max(next - 1, 0)
    const before = wheels[at]!, after = wheels[next]!
    if (z < wheels[0]!.z || z > wheels[last]!.z) {
      // Past the end wheels only what lies round them rides.
      const end = z < wheels[0]!.z ? 0 : last
      const wheel = wheels[end]!
      if (Math.hypot(y - wheel.y, z - wheel.z) > wheel.radius + ROUND) continue
      corners.push(i)
      between.push(end, end)
      shares.push(0)
      continue
    }
    if (y > before.y) continue
    const run = after.z - before.z - 2 * FLAT
    corners.push(i)
    between.push(at, next)
    shares.push(run > 0 ? Math.min(Math.max((z - before.z - FLAT) / run, 0), 1) : 0)
  }
  const first = corners[0] ?? 0
  return { corners: Uint32Array.from(corners), wheels: Uint8Array.from(between), shares: Float32Array.from(shares), first, count: (corners[corners.length - 1] ?? -1) + 1 - first }
}

const ridings = new WeakMap<Geometry, Riding>()

/**
 * One vehicle's track bending with its road wheels. Its part of the model is shared by every vehicle of the
 * kind until its own wheels first leave where they are modelled, and is a copy of its own from then on.
 */
export class BendingTrack {
  private readonly shared: Geometry
  private own: Geometry | null = null

  /** `wheels` are the road wheels on this side, front first, as modelled. */
  constructor(private readonly mesh: Mesh, private readonly wheels: readonly RoadWheel[]) {
    this.shared = mesh.geometry
  }

  /** Lays the track under its wheels, each `lifts` metres up from where it is modelled (down, below 0). */
  bend(lifts: ArrayLike<number>) {
    let ride = ridings.get(this.shared)
    if (!ride) ridings.set(this.shared, (ride = riding(this.shared, this.wheels)))
    if (!this.own) {
      this.own = this.shared.clone()
      // It hangs and rides up outside the box it was modelled in.
      this.own.bounds.radius += 0.3
      this.mesh.geometry = this.own
    }
    const rest = this.shared.positions, p = this.own.positions
    for (let k = 0; k < ride.corners.length; k++) {
      const i = ride.corners[k]! * 3 + 1
      const a = lifts[ride.wheels[k * 2]!]!, b = lifts[ride.wheels[k * 2 + 1]!]!
      p[i] = rest[i]! + a + (b - a) * ride.shares[k]!
    }
    // Out of view nothing takes what changed, so it is asked for once.
    if (this.own.dirtyRanges.length === 0) this.own.needsUpdateRange(ride.first, ride.count)
  }

  /** Frees its own copy. */
  dispose() {
    this.own?.dispose()
  }
}
