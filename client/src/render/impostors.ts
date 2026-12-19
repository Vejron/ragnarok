import type { Geometry } from '@ragnarok/engine'

/**
 * Tree impostors: pictures of each tree archetype from many directions, drawn from its own solid, so a
 * far tree can be one quad that shows the solid as it would look from there.
 *
 * The directions over the upper half of the sky are laid on a square by the hemi-octahedral map
 * (`encodeView`), and the square is cut into `IMPOSTOR_FRAMES` × `IMPOSTOR_FRAMES` views, its edge the
 * horizon and its middle straight down. Each view is an orthographic picture `IMPOSTOR_FRAME_PX` across of
 * the upright cylinder that holds the tree, in the tree's own unit space (crown radius 1, height 1), stretched
 * to fill the picture both ways (`frameExtent`). The foliage shader blends the three views nearest the
 * camera's direction. Lighting is left to it: the pictures hold the colour, the normal and the depth of
 * the surface under each pixel.
 *
 * The views are not spread evenly over the sky: a tree is mostly seen from the ground, so the rings of
 * the grid crowd toward the horizon (`RISE`), about 0°, 6°, 30° and 73° up rather than every 25°.
 */

/** Views along each side of a kind's grid of pictures. */
export const IMPOSTOR_FRAMES = 8
/** Pixels across one picture. */
export const IMPOSTOR_FRAME_PX = 64
/** Kinds along each side of the atlas. */
export const IMPOSTOR_TILES = 3
/** Pixels across the atlas. */
export const IMPOSTOR_ATLAS_PX = IMPOSTOR_FRAMES * IMPOSTOR_FRAME_PX * IMPOSTOR_TILES
/** Pixels over which a picture's coverage goes from none to whole across the silhouette. */
export const IMPOSTOR_SPREAD = 3
/** Pixels left empty round the cylinder a picture frames, so filtering finds the outline's far side inside the picture. */
export const IMPOSTOR_PAD = 2
/** How much wider a picture is than the cylinder it frames, for that margin. */
export const IMPOSTOR_MARGIN = IMPOSTOR_FRAME_PX / (IMPOSTOR_FRAME_PX - 2 * IMPOSTOR_PAD)

/**
 * How finely an atlas is drawn: the texels across a picture and across the atlas, and the spread and
 * the pad in those texels. A finer sheet has more of each alike, so a picture frames the same of its
 * tree (`IMPOSTOR_MARGIN`) and its coverage runs over the same stretch of it.
 */
export interface ImpostorSheet {
  framePx: number
  atlasPx: number
  spread: number
  pad: number
  /** How many texels of the leaves' picture a side a texel of a card spans, about (`sprayCut`). */
  leafBlock: number
}

/** The sheet with `times` the browser's texels each way across a picture. */
export function impostorSheet(times: number): ImpostorSheet {
  return { framePx: IMPOSTOR_FRAME_PX * times, atlasPx: IMPOSTOR_ATLAS_PX * times, spread: IMPOSTOR_SPREAD * times, pad: IMPOSTOR_PAD * times, leafBlock: 16 / times }
}
/** The browser's sheet, baked as the game starts and shown from 80 m. */
export const IMPOSTOR_SHEET = impostorSheet(1)
/**
 * The Quest's sheet, baked into its files (`quest-trees.spec.ts`): its trees are their impostors from
 * 30 m, where a picture of the browser's fineness is a blur.
 */
export const QUEST_IMPOSTOR_SHEET = impostorSheet(2)

type V3 = [number, number, number]

/**
 * Where on the grid square (each -1 to 1) a direction falls, `y` up. A direction below the horizon
 * is taken as on it: a tree is not seen from beneath. How far in from the edge a direction lies is the
 * square root of its share of height, so the rings near the edge are views from just above the horizon.
 */
export function encodeView(x: number, y: number, z: number): [number, number] {
  const level = Math.abs(x) + Math.abs(z)
  const up = Math.max(y, 0)
  if (level < 1e-9) return [0, 0]
  const reach = (1 - Math.sqrt(up / (level + up))) / level
  const px = x * reach
  const pz = z * reach
  return [px + pz, px - pz]
}

/** The unit direction at a point of the grid square: the inverse of `encodeView`. */
export function decodeView(a: number, b: number): V3 {
  const px = (a + b) / 2
  const pz = (a - b) / 2
  const inward = Math.max(0, 1 - Math.abs(px) - Math.abs(pz))
  const rise = inward * inward
  if (inward > 1 - 1e-9) return [0, 1, 0]
  const level = (1 - rise) / (1 - inward)
  const length = Math.hypot(px * level, rise, pz * level)
  return [px * level / length, rise / length, pz * level / length]
}

/** The direction picture `(i, j)` of a kind's grid is taken from. */
export function frameView(i: number, j: number): V3 {
  const step = 2 / (IMPOSTOR_FRAMES - 1)
  return decodeView(-1 + i * step, -1 + j * step)
}

/**
 * The picture's right and up for view `v`: right is level, up is square to it and to `v`. The foliage
 * shader works them out the same way.
 */
export function frameBasis(v: V3): { right: V3; up: V3 } {
  let rx = v[2], rz = -v[0]
  const length = Math.hypot(rx, rz)
  if (length < 1e-6) {
    rx = 1
    rz = 0
  } else {
    rx /= length
    rz /= length
  }
  // up = v × right
  const up: V3 = [v[1] * rz, v[2] * rx - v[0] * rz, -v[1] * rx]
  return { right: [rx, 0, rz], up }
}

/**
 * What a kind's pictures frame, in unit space: the middle of its bounds, and the radius and half height
 * of the upright cylinder about it that holds the tree. `radius` is its bounding sphere's, the scale of
 * the depth the pictures store.
 */
export interface ImpostorFrame {
  center: V3
  radius: number
  across: number
  half: number
}

/**
 * Half of what a picture taken from `v` spans across and up, in unit space: the cylinder's outline from
 * there and the margin. The foliage shader works it out the same way.
 */
export function frameExtent(v: V3, frame: ImpostorFrame): [number, number] {
  return [frame.across * IMPOSTOR_MARGIN, (frame.across * v[1] + frame.half * Math.hypot(v[0], v[2])) * IMPOSTOR_MARGIN]
}

/** The atlas: colour and coverage (sRGB), and normal and depth (linear), each its sheet's `atlasPx` square, RGBA8. */
export interface ImpostorAtlas {
  albedo: Uint8Array
  normalDepth: Uint8Array
}

/** The pixel at which kind tile `tile`'s picture `(i, j)` starts, column and row. */
export function frameOrigin(tile: number, i: number, j: number, framePx = IMPOSTOR_FRAME_PX): [number, number] {
  const kindPx = IMPOSTOR_FRAMES * framePx
  return [(tile % IMPOSTOR_TILES) * kindPx + i * framePx, Math.floor(tile / IMPOSTOR_TILES) * kindPx + j * framePx]
}

/** A linear colour channel (0 to 1) as an sRGB byte: the inverse of the engine's `Color.hex`. */
function srgbByte(linear: number, channel: number): number {
  // A part is one colour: most calls repeat the channel's last.
  if (linear === lastLinear[channel]) return lastByte[channel]!
  const c = Math.min(1, Math.max(0, linear))
  lastLinear[channel] = linear
  lastByte[channel] = Math.round((c <= 0.0031308 ? c * 12.92 : 1.055 * c ** (1 / 2.4) - 0.055) * 255)
  return lastByte[channel]!
}
const lastLinear = new Float64Array([-1, -1, -1])
const lastByte = new Uint8Array(3)

/** The edges of a mesh, each with the triangle either side of it (-1 where there is none). */
function edgesOf(triangles: number, vertex: (n: number) => number) {
  const found = new Map<number, number>()
  const a: number[] = [], b: number[] = [], left: number[] = [], right: number[] = []
  for (let t = 0; t < triangles; t++) {
    for (let k = 0; k < 3; k++) {
      const p = vertex(t * 3 + k), q = vertex(t * 3 + (k + 1) % 3)
      const key = Math.min(p, q) * 65536 + Math.max(p, q)
      const at = found.get(key)
      if (at === undefined) {
        found.set(key, a.length)
        a.push(p)
        b.push(q)
        left.push(t)
        right.push(-1)
      } else if (right[at] === -1) {
        right[at] = t
      }
    }
  }
  return { a, b, left, right }
}

/** The triangles of a solid that are cut out by a picture, as a crown's leaf cards are. */
export interface CutOut {
  /** Whether the vertex is such a triangle's corner. */
  card: (vertex: number) => boolean
  /** Whether the triangle shows at `u`, `v` of its picture, seen from as far off as an impostor is. */
  shows: (u: number, v: number) => boolean
  /** What the triangle's colour is multiplied by there, linear, for red, green or blue (`channel` 0 to 2); nothing if it is its own colour all over. */
  tint?: (u: number, v: number, channel: number) => number
}

/**
 * Takes kind tile `tile`'s pictures of `solid` into `atlas`, by drawing its own triangles, vertex colours
 * and smoothed normals, so the impostor shows just what the solid would and the fade between them is
 * hard to see. Triangles `cut` names are drawn only where they show. `atlas` is of `sheet`'s fineness.
 */
export function bakeImpostor(solid: Geometry, frame: ImpostorFrame, tile: number, atlas: ImpostorAtlas, cull = true, cut?: CutOut, sheet = IMPOSTOR_SHEET) {
  const size = sheet.atlasPx
  const px = sheet.framePx
  const spread = sheet.spread
  const [cx, cy, cz] = frame.center
  const positions = solid.positions
  const normals = solid.normals!
  const colors = solid.colors!
  const indices = solid.indices
  const triangles = indices ? indices.length / 3 : solid.vertexCount / 3
  const vertex = (n: number) => (indices ? indices[n]! : n)
  const count = solid.vertexCount
  const edges = edgesOf(triangles, vertex)
  const uvs = solid.uvs
  // Which triangles are cut out, and whether one shows where its corners weigh `wa`, `wb` and the rest.
  const carded = new Uint8Array(triangles)
  if (cut && uvs) for (let t = 0; t < triangles; t++) carded[t] = cut.card(vertex(t * 3)) ? 1 : 0
  const shows = (t: number, wa: number, wb: number) => {
    const a = vertex(t * 3) * 2, b = vertex(t * 3 + 1) * 2, c = vertex(t * 3 + 2) * 2
    const wc = 1 - wa - wb
    return cut!.shows(wa * uvs![a]! + wb * uvs![b]! + wc * uvs![c]!, wa * uvs![a + 1]! + wb * uvs![b + 1]! + wc * uvs![c + 1]!)
  }
  // Each vertex in the picture: pixel column and row, and how far toward the viewer it is.
  const sx = new Float32Array(count), sy = new Float32Array(count), sz = new Float32Array(count)
  const depth = new Float32Array(px * px)
  const nearest = new Int32Array(px * px)
  // The nearest surface under each pixel's middle: a triangle's index (in `nearest`), and its weights.
  const w = new Float32Array(px * px * 3)
  const inside = new Uint8Array(px * px)
  const toInside = new Int32Array(px * px)
  // How far each pixel's middle is from the outline, in pixels, up to the spread.
  const apart = new Float32Array(px * px)
  // Each triangle in the picture: whether it faces the viewer, and the box round it.
  const facing = new Uint8Array(triangles)
  const box = new Float32Array(triangles * 4)
  // The triangles toward the viewer whose box reaches each pixel of the picture, so a point is tested
  // against those alone: a leafy crown has thousands of triangles and its outline thousands of steps.
  const binStart = new Int32Array(px * px + 1)
  let binList = new Int32Array(0)
  /** Whether the point of the picture is on the tree: under a triangle that faces the viewer. */
  const covered = (x: number, y: number) => {
    if (x < 0 || y < 0 || x >= px || y >= px) return false
    const cell = Math.floor(y) * px + Math.floor(x)
    for (let k = binStart[cell]!; k < binStart[cell + 1]!; k++) {
      const t = binList[k]!
      if (x < box[t * 4]! || x > box[t * 4 + 1]! || y < box[t * 4 + 2]! || y > box[t * 4 + 3]!) continue
      const a = vertex(t * 3), b = vertex(t * 3 + 1), c = vertex(t * 3 + 2)
      const ax = sx[a]!, ay = sy[a]!, bx = sx[b]!, by = sy[b]!, qx = sx[c]!, qy = sy[c]!
      const area = (bx - ax) * (qy - ay) - (qx - ax) * (by - ay)
      const wa = ((bx - x) * (qy - y) - (qx - x) * (by - y)) / area
      const wb = ((qx - x) * (ay - y) - (ax - x) * (qy - y)) / area
      if (wa >= 0 && wb >= 0 && wa + wb <= 1 && (!carded[t] || shows(t, wa, wb))) return true
    }
    return false
  }
  for (let j = 0; j < IMPOSTOR_FRAMES; j++) {
    for (let i = 0; i < IMPOSTOR_FRAMES; i++) {
      const v = frameView(i, j)
      const { right, up } = frameBasis(v)
      const [wide, tall] = frameExtent(v, frame)
      for (let k = 0; k < count; k++) {
        const x = positions[k * 3]! - cx, y = positions[k * 3 + 1]! - cy, z = positions[k * 3 + 2]! - cz
        sx[k] = ((x * right[0] + y * right[1] + z * right[2]) / wide * 0.5 + 0.5) * px
        sy[k] = (0.5 - (x * up[0] + y * up[1] + z * up[2]) / tall * 0.5) * px
        sz[k] = x * v[0] + y * v[1] + z * v[2]
      }
      depth.fill(-Infinity)
      nearest.fill(-1)
      for (let t = 0; t < triangles; t++) {
        const a = vertex(t * 3), b = vertex(t * 3 + 1), c = vertex(t * 3 + 2)
        const ax = sx[a]!, ay = sy[a]!, bx = sx[b]!, by = sy[b]!, qx = sx[c]!, qy = sy[c]!
        const area = (bx - ax) * (qy - ay) - (qx - ax) * (by - ay)
        // Wound counter-clockwise seen from outside, so with rows downward a face toward the viewer has a negative area.
        facing[t] = area < -1e-9 ? 1 : 0
        box[t * 4] = Math.min(ax, bx, qx)
        box[t * 4 + 1] = Math.max(ax, bx, qx)
        box[t * 4 + 2] = Math.min(ay, by, qy)
        box[t * 4 + 3] = Math.max(ay, by, qy)
        if (Math.abs(area) < 1e-9 || (cull && area > 0)) continue
        const x0 = Math.max(0, Math.floor(box[t * 4]!)), x1 = Math.min(px - 1, Math.ceil(box[t * 4 + 1]!))
        const y0 = Math.max(0, Math.floor(box[t * 4 + 2]!)), y1 = Math.min(px - 1, Math.ceil(box[t * 4 + 3]!))
        for (let row = y0; row <= y1; row++) {
          const y = row + 0.5
          for (let col = x0; col <= x1; col++) {
            const x = col + 0.5
            const wa = ((bx - x) * (qy - y) - (qx - x) * (by - y)) / area
            const wb = ((qx - x) * (ay - y) - (ax - x) * (qy - y)) / area
            const wc = 1 - wa - wb
            if (wa < 0 || wb < 0 || wc < 0) continue
            if (carded[t] && !shows(t, wa, wb)) continue
            const z = wa * sz[a]! + wb * sz[b]! + wc * sz[c]!
            const at = row * px + col
            if (z <= depth[at]!) continue
            depth[at] = z
            nearest[at] = t
            w[at * 3] = wa
            w[at * 3 + 1] = wb
            w[at * 3 + 2] = wc
          }
        }
      }
      // Each facing triangle listed under every pixel its box touches: counted, then placed.
      binStart.fill(0)
      const cells = (t: number) => [
        Math.max(0, Math.floor(box[t * 4]!)), Math.min(px - 1, Math.floor(box[t * 4 + 1]!)),
        Math.max(0, Math.floor(box[t * 4 + 2]!)), Math.min(px - 1, Math.floor(box[t * 4 + 3]!)),
      ] as const
      for (let t = 0; t < triangles; t++) {
        if (!facing[t]) continue
        const [c0, c1, r0, r1] = cells(t)
        for (let row = r0; row <= r1; row++) for (let col = c0; col <= c1; col++) binStart[row * px + col + 1]!++
      }
      for (let at = 0; at < px * px; at++) binStart[at + 1]! += binStart[at]!
      if (binList.length < binStart[px * px]!) binList = new Int32Array(binStart[px * px]!)
      const fill = binStart.slice(0, px * px)
      for (let t = 0; t < triangles; t++) {
        if (!facing[t]) continue
        const [c0, c1, r0, r1] = cells(t)
        for (let row = r0; row <= r1; row++) for (let col = c0; col <= c1; col++) binList[fill[row * px + col]!++] = t
      }
      const [ox, oy] = frameOrigin(tile, i, j, px)
      const albedo = atlas.albedo, nd = atlas.normalDepth
      for (let at = 0; at < px * px; at++) inside[at] = nearest[at]! >= 0 ? 1 : 0
      nearestOf(inside, 1, px, toInside)
      // The coverage is a signed distance to the silhouette, so filtering keeps its edge smooth however
      // near the picture is drawn, and the mips do not thin it. The distance is to the outline itself, not
      // to the nearest pixel across it (which stepped along a slanting edge and had to be blurred, rounding
      // every corner): the outline is the edges between a face toward the viewer and one turned away, where
      // nothing else of the tree lies over them, walked a pixel at a time.
      apart.fill(spread)
      for (let e = 0; e < edges.a.length; e++) {
        const other = edges.right[e]!
        if ((other >= 0 ? facing[other]! : 0) === facing[edges.left[e]!]!) continue
        const ax = sx[edges.a[e]!]!, ay = sy[edges.a[e]!]!, bx = sx[edges.b[e]!]!, by = sy[edges.b[e]!]!
        const length = Math.hypot(bx - ax, by - ay)
        if (length < 1e-6) continue
        // A step to one side of the edge, to see what lies there.
        const nx = (by - ay) / length * 0.35, ny = (ax - bx) / length * 0.35
        const pieces = Math.ceil(length)
        for (let piece = 0; piece < pieces; piece++) {
          const x0 = ax + (bx - ax) * piece / pieces, y0 = ay + (by - ay) * piece / pieces
          const x1 = ax + (bx - ax) * (piece + 1) / pieces, y1 = ay + (by - ay) * (piece + 1) / pieces
          const mx = (x0 + x1) / 2, my = (y0 + y1) / 2
          // On the outline one side is tree and the other is not.
          if (covered(mx + nx, my + ny) === covered(mx - nx, my - ny)) continue
          const reach = spread + 0.5
          const c0 = Math.max(0, Math.floor(Math.min(x0, x1) - reach)), c1 = Math.min(px - 1, Math.floor(Math.max(x0, x1) + reach))
          const r0 = Math.max(0, Math.floor(Math.min(y0, y1) - reach)), r1 = Math.min(px - 1, Math.floor(Math.max(y0, y1) + reach))
          const dx = x1 - x0, dy = y1 - y0, along = dx * dx + dy * dy
          for (let row = r0; row <= r1; row++) {
            for (let col = c0; col <= c1; col++) {
              const qx = col + 0.5 - x0, qy = row + 0.5 - y0
              const t = Math.min(1, Math.max(0, (qx * dx + qy * dy) / along))
              const d = Math.hypot(qx - dx * t, qy - dy * t)
              const at = row * px + col
              if (d < apart[at]!) apart[at] = d
            }
          }
        }
      }
      // A cut-out triangle's outline is not along its edges: where a pixel of one is beside a pixel of
      // nothing, the outline is the side between the two.
      const reach = Math.ceil(spread)
      for (let at = 0; cut && at < px * px; at++) {
        if (!inside[at] || !carded[nearest[at]!]) continue
        const col = at % px, row = (at / px) | 0
        for (const [dc, dr] of [[1, 0], [-1, 0], [0, 1], [0, -1]] as const) {
          const c = col + dc, r = row + dr
          if (c >= 0 && r >= 0 && c < px && r < px && inside[r * px + c]) continue
          // The side's two ends.
          const x0 = col + 0.5 + dc * 0.5 - Math.abs(dr) * 0.5, y0 = row + 0.5 + dr * 0.5 - Math.abs(dc) * 0.5
          const dx = Math.abs(dr), dy = Math.abs(dc)
          for (let rr = Math.max(0, row - reach); rr <= Math.min(px - 1, row + reach); rr++) {
            for (let cc = Math.max(0, col - reach); cc <= Math.min(px - 1, col + reach); cc++) {
              const qx = cc + 0.5 - x0, qy = rr + 0.5 - y0
              const t = Math.min(1, Math.max(0, qx * dx + qy * dy))
              const d = Math.hypot(qx - dx * t, qy - dy * t)
              if (d < apart[rr * px + cc]!) apart[rr * px + cc] = d
            }
          }
        }
      }
      for (let at = 0; at < px * px; at++) {
        const out = ((oy + ((at / px) | 0)) * size + ox + (at % px)) * 4
        const on = inside[at] === 1
        albedo[out + 3] = Math.round((0.5 + (on ? apart[at]! : -apart[at]!) / (2 * spread)) * 255)
        // A pixel off the tree takes the colour, normal and depth of the nearest on it, so filtering at the
        // edge does not mix in something else.
        const from = on ? at : toInside[at]!
        if (from < 0) {
          albedo[out] = albedo[out + 1] = albedo[out + 2] = 0
          nd[out] = Math.round((v[0] * 0.5 + 0.5) * 255)
          nd[out + 1] = Math.round((v[1] * 0.5 + 0.5) * 255)
          nd[out + 2] = Math.round((v[2] * 0.5 + 0.5) * 255)
          nd[out + 3] = 128
          continue
        }
        const t = nearest[from]!
        const a = vertex(t * 3) * 3, b = vertex(t * 3 + 1) * 3, c = vertex(t * 3 + 2) * 3
        const wa = w[from * 3]!, wb = w[from * 3 + 1]!, wc = w[from * 3 + 2]!
        const nx = wa * normals[a]! + wb * normals[b]! + wc * normals[c]!
        const ny = wa * normals[a + 1]! + wb * normals[b + 1]! + wc * normals[c + 1]!
        const nz = wa * normals[a + 2]! + wb * normals[b + 2]! + wc * normals[c + 2]!
        const scale = 0.5 / (Math.sqrt(nx * nx + ny * ny + nz * nz) || 1)
        // A triangle is all one part, so one colour, but for what its picture makes of it.
        if (cut?.tint && carded[t]) {
          const u = wa * uvs![a / 3 * 2]! + wb * uvs![b / 3 * 2]! + wc * uvs![c / 3 * 2]!
          const down = wa * uvs![a / 3 * 2 + 1]! + wb * uvs![b / 3 * 2 + 1]! + wc * uvs![c / 3 * 2 + 1]!
          for (let channel = 0; channel < 3; channel++) albedo[out + channel] = srgbByte(colors[a + channel]! * cut.tint(u, down, channel), channel)
        } else {
          albedo[out] = srgbByte(colors[a]!, 0)
          albedo[out + 1] = srgbByte(colors[a + 1]!, 1)
          albedo[out + 2] = srgbByte(colors[a + 2]!, 2)
        }
        nd[out] = Math.round((nx * scale + 0.5) * 255)
        nd[out + 1] = Math.round((ny * scale + 0.5) * 255)
        nd[out + 2] = Math.round((nz * scale + 0.5) * 255)
        // How far in front of the picture's middle plane the surface is, in bounding radii.
        nd[out + 3] = Math.round(Math.min(1, Math.max(0, depth[from]! / frame.radius * 0.5 + 0.5)) * 255)
      }
    }
  }
}

/**
 * For each pixel of a `px` square, the nearest pixel (as an index) whose `mask` is `want`, or -1 if
 * there is none: two sweeps that hand each pixel its neighbours' nearest, close to the true nearest.
 */
function nearestOf(mask: Uint8Array, want: number, px: number, out: Int32Array) {
  for (let at = 0; at < px * px; at++) out[at] = mask[at] === want ? at : -1
  for (let pass = 0; pass < 2; pass++) {
    const step = pass === 0 ? 1 : -1
    const first = pass === 0 ? 0 : px - 1
    for (let y = first; y >= 0 && y < px; y += step) {
      for (let x = first; x >= 0 && x < px; x += step) {
        const at = y * px + x
        let best = out[at]!
        let bestD = best < 0 ? Infinity : ((best % px) - x) ** 2 + (((best / px) | 0) - y) ** 2
        if (bestD === 0) continue
        // The neighbours already swept: the row behind, and the one before on this row.
        for (let n = 0; n < 4; n++) {
          const nx = n === 3 ? x - step : x + (n - 1)
          const ny = n === 3 ? y : y - step
          if (nx < 0 || nx >= px || ny < 0 || ny >= px) continue
          const seed = out[ny * px + nx]!
          if (seed < 0) continue
          const d = ((seed % px) - x) ** 2 + (((seed / px) | 0) - y) ** 2
          if (d < bestD) {
            bestD = d
            best = seed
          }
        }
        out[at] = best
      }
    }
  }
}

/** An empty atlas of `sheet`'s fineness, to bake kinds into. */
export function emptyAtlas(sheet = IMPOSTOR_SHEET): ImpostorAtlas {
  const bytes = sheet.atlasPx * sheet.atlasPx * 4
  return { albedo: new Uint8Array(bytes), normalDepth: new Uint8Array(bytes) }
}
