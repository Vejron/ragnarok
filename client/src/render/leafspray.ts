import looks from './looks.generated.json'

/**
 * The picture a crown's leaf cards are cut from (`looks::trees::LEAF_SPRAY`): three sprays of leaves
 * side by side, each a twig with leaves down both its sides, a pine's bough of needles
 * (`PINE_SPRAY`) and two of a spruce's (`SPRUCE_SPRAY`), drawn here once with no image file. A card of a tree's crown (`leafyCrown` in
 * trees.ts) shows one of them, and the foliage shader draws only the pixels inside a leaf, a needle or
 * a twig.
 *
 * A spray grows from the middle of its region's top row (`v` 0) toward its bottom (`v` 1). The colour is
 * what the crown's own colour is multiplied by, halved to fit a byte (a leaf lighter than the crown's
 * colour is above a half), and every texel has that of the leaf nearest it, so the picture's smaller
 * copies do not darken at the outlines. The alpha is how far inside an outline the texel is, a half on
 * it and `SPREAD` texels either side from none to whole, as the tree impostors' is: an outline stays
 * sharp however near the eye.
 */
const SPRAY = looks.trees.leafSpray
const PINE = looks.trees.pineSpray
const SPRUCE = looks.trees.spruceSpray

/** The side of the cluster's square, texels: the picture is four of them wide and one high. */
export const LEAF_SPRAY_PX = SPRAY.px
export const LEAF_SPRAY_WIDTH = SPRAY.px * 4
/** Texels either side of an outline over which the alpha runs from none to whole. */
export const LEAF_SPRAY_SPREAD = SPRAY.spread

/** A spray's place in the picture: where its region starts and how wide it is, of the picture's width. */
export interface SprayRegion {
  u: number
  width: number
}
/** The cluster, a square, the two strands, each half as wide as long, the pine's bough, a square, and the spruce's two, the full one and the old one, each half as wide as long. */
export const SPRAY_CLUSTER: SprayRegion = { u: 0, width: 0.25 }
export const SPRAY_STRANDS: readonly SprayRegion[] = [{ u: 0.25, width: 0.125 }, { u: 0.375, width: 0.125 }]
export const SPRAY_PINE: SprayRegion = { u: 0.5, width: 0.25 }
export const SPRAY_SPRUCE: readonly [SprayRegion, SprayRegion] = [{ u: 0.75, width: 0.125 }, { u: 0.875, width: 0.125 }]

/** A leaf: where its stalk leaves the twig, the way it points (radians from straight down the region), its length and its colour. */
interface Leaf {
  x: number
  y: number
  angle: number
  length: number
  tint: [number, number, number]
}

/** A length of twig, from one point to another, and half its thickness. */
interface Twig {
  ax: number
  ay: number
  bx: number
  by: number
  radius: number
}

/** A needle: from its foot on the twig to its point, half its width at the foot, and its colour. */
interface Needle {
  ax: number
  ay: number
  bx: number
  by: number
  half: number
  tint: [number, number, number]
}

/** A spray: what `draw` draws. */
interface Spray {
  leaves: Leaf[]
  twigs: Twig[]
  needles: Needle[]
}

/** What a twig's colour is of the crown's: dark and brown. */
const TWIG_TINT: [number, number, number] = [0.6, 0.34, 0.3]
/** What a yellowed leaf's colour is of the crown's. */
const YELLOWED: [number, number, number] = [1.9, 1.4, 0.4]
/** How far of its length a leaf's stalk is, before its blade begins. */
const STALK = 0.14

/** A small seeded random source, so the picture is the same every time. */
function seeded(seed: number): () => number {
  let s = seed >>> 0
  return () => {
    s = (s * 1664525 + 1013904223) >>> 0
    return s / 4294967296
  }
}

/** Half a leaf's width `u` of the way along its blade, of its length. */
function halfWidth(u: number): number {
  const [a, b] = SPRAY.blade as [number, number]
  const widest = a / (a + b)
  const at = (t: number) => Math.pow(t, a) * Math.pow(1 - t, b)
  return u <= 0 || u >= 1 ? 0 : (0.5 * SPRAY.width * at(u)) / at(widest)
}

/**
 * A twig from (`x`, `y`) along `heading` (radians from straight down the region), `long`, with
 * `leaves` leaves down it, on one side and then the other, and one at its tip.
 */
function twig(x: number, y: number, heading: number, long: number, leaves: number, random: () => number, into: Spray) {
  // It wanders a little: three straight lengths.
  let [px, py, way] = [x, y, heading]
  const points: [number, number, number][] = [[px, py, way]]
  for (let i = 0; i < 3; i++) {
    way = heading + (random() - 0.5) * 0.35
    const nx = px + Math.sin(way) * (long / 3), ny = py + Math.cos(way) * (long / 3)
    into.twigs.push({ ax: px, ay: py, bx: nx, by: ny, radius: 0.006 * (1 - i * 0.2) })
    ;[px, py] = [nx, ny]
    points.push([px, py, way])
  }
  for (let i = 0; i < leaves; i++) {
    // Where on the twig, from a little past its root to its tip.
    const t = leaves === 1 ? 1 : 0.18 + (0.82 * i) / (leaves - 1)
    const at = Math.min(2.999, t * 3)
    const k = Math.floor(at), f = at - k
    const [ax, ay] = points[k]!, [bx, by, along] = points[k + 1]!
    const last = i === leaves - 1
    const side = i % 2 === 0 ? 1 : -1
    const angle = along + (last ? (random() - 0.5) * 0.3 : side * (0.6 + 0.5 * random()))
    const length = SPRAY.length * (SPRAY.sizes[0]! + (SPRAY.sizes[1]! - SPRAY.sizes[0]!) * random())
    const tone = 1 + SPRAY.tone * (random() * 2 - 1)
    const yellowed = random() < SPRAY.yellowed
    // A hue of its own: a little toward yellow or toward blue.
    const hue = (random() - 0.5) * 0.16
    const tint: [number, number, number] = yellowed ? [YELLOWED[0] * tone, YELLOWED[1] * tone, YELLOWED[2] * tone] : [tone * (1 + hue), tone, tone * (1 - hue * 2)]
    into.leaves.push({ x: ax + (bx - ax) * f, y: ay + (by - ay) * f, angle, length, tint })
  }
}

/** The cluster: a twig straight out and two either side of it, fanned. */
function cluster(random: () => number) {
  const into: Spray = { leaves: [], twigs: [], needles: [] }
  const n = SPRAY.leaves[0]!
  twig(0.5, 0.01, 0, 0.72, n + 2, random, into)
  for (const side of [-1, 1]) {
    twig(0.5, 0.04, side * 0.5, 0.58, n, random, into)
    twig(0.5, 0.07, side * 1.05, 0.34, n - 2, random, into)
  }
  return into
}

/** A strand: one long twig, hanging. */
function strand(random: () => number) {
  const into: Spray = { leaves: [], twigs: [], needles: [] }
  twig(0.25, 0.01, 0, 0.74, SPRAY.leaves[1]!, random, into)
  return into
}

/**
 * A pine's bough: a twig straight out and one either side of it, each with a brush of needles at its end
 * and one half way, and one more at the root. A brush's needles fan round its twig's way, so its middle
 * is thick with them and its rim is their points.
 */
function bough(random: () => number): Spray {
  const into: Spray = { leaves: [], twigs: [], needles: [] }
  const brush = (x: number, y: number, heading: number) => {
    for (let k = 0; k < PINE.needles; k++) {
      const angle = heading + (k / (PINE.needles - 1) - 0.5) * 2 * PINE.fan + (random() - 0.5) * 0.2
      const length = PINE.length * (PINE.shortest + (1 - PINE.shortest) * random())
      const tone = 1 + PINE.tone * (random() * 2 - 1)
      const hue = (random() - 0.5) * 0.14
      into.needles.push({ ax: x, ay: y, bx: x + Math.sin(angle) * length, by: y + Math.cos(angle) * length, half: PINE.width * 0.5, tint: [tone * (1 + hue), tone, tone * (1 - hue * 2)] })
    }
  }
  const twigs: [number, number, number, number][] = [[0.5, 0.01, 0, 0.6], [0.5, 0.12, -0.7, 0.42], [0.5, 0.12, 0.7, 0.42]]
  const ends: [number, number, number][] = [[0.5, 0.1, 0]]
  for (const [x, y, heading, long] of twigs) {
    const [bx, by] = [x + Math.sin(heading) * long, y + Math.cos(heading) * long]
    into.twigs.push({ ax: x, ay: y, bx, by, radius: 0.008 })
    ends.push([(x + bx) / 2, (y + by) / 2, heading], [bx, by, heading])
  }
  for (const [x, y, heading] of ends.slice(0, PINE.brushes)) brush(x, y, heading)
  return into
}

/**
 * A spruce's bough, its limb down the middle of a region half as wide as it is long: `twigs` twigs hang
 * from each side of it, close as a comb's teeth, no two as long, shorter toward its tip and by the trunk.
 * Every twig is a cord of short needles that lie forward along it, lighter toward its end, as the year's
 * growth is. Over the first `bare` of its length it is bare wood.
 */
function frond(twigs: number, bare: number, random: () => number): Spray {
  const into: Spray = { leaves: [], twigs: [], needles: [] }
  // Nothing comes nearer the region's edges than this.
  const [least, most, end] = [0.02, 0.48, 0.98]
  const comb = (x: number, y: number, heading: number, long: number, radius: number, from = 0) => {
    const [bx, by] = [x + Math.sin(heading) * long, y + Math.cos(heading) * long]
    into.twigs.push({ ax: x, ay: y, bx, by, radius })
    const count = Math.max(2, Math.round((SPRUCE.needles * long) / 0.1))
    for (let k = Math.floor(from * count); k < count; k++) {
      const f = (k + 0.5) / count
      for (const side of [-1, 0, 1]) {
        const angle = heading + side * (SPRUCE.lean + 0.25 * random()) + (random() - 0.5) * 0.2
        const length = SPRUCE.length * (0.8 + 0.4 * random())
        const tone = (1 + SPRUCE.tone * (random() * 2 - 1)) * (0.5 + 0.85 * f)
        const hue = (random() - 0.5) * 0.1 + 0.08 * f
        const [nx, ny] = [x + (bx - x) * f, y + (by - y) * f]
        const [tx, ty] = [nx + Math.sin(angle) * length, ny + Math.cos(angle) * length]
        if (tx < least || tx > most || ty > end) continue
        into.needles.push({ ax: nx, ay: ny, bx: tx, by: ty, half: SPRUCE.width * 0.5, tint: [tone * (1 + hue), tone, tone * (1 - hue * 2)] })
      }
    }
  }
  const long = 0.93
  comb(0.25, 0.01, 0, long, 0.008, bare)
  for (let i = 0; i < twigs; i++) {
    for (const side of [-1, 1]) {
      const f = bare + (1 - bare) * ((i + 0.3 + 0.4 * random()) / twigs)
      // As wide as the region a third of the way out, drawn in to the trunk and to the tip.
      const reach = 0.2 * Math.min(1, 0.45 + (f - bare) * 2.2) * Math.min(1, (1.08 - f) / 0.5)
      const heading = side * (1.0 - 0.45 * f + 0.2 * (random() - 0.5))
      const [y, length] = [0.01 + long * f, (reach * (0.5 + 0.55 * random())) / Math.sin(Math.abs(heading))]
      comb(0.25, y, heading, Math.min(length, (0.95 - y) / Math.cos(heading)), 0.0035)
    }
  }
  return into
}

/**
 * Draws a spray into the region of `pixels` starting `x0` texels across and `wide` texels wide. Its
 * leaves and twigs are in squares (the picture's height is 1).
 */
function draw(pixels: Uint8Array, x0: number, wide: number, spray: Spray) {
  const px = LEAF_SPRAY_PX
  const leaves = spray.leaves.map((leaf) => ({ ...leaf, sin: Math.sin(leaf.angle), cos: Math.cos(leaf.angle) }))
  // The needles near each square of the region, there being hundreds: one further off than `NEAR` gives
  // a texel neither cover nor, in the smaller copies, a colour that shows.
  const cells = Math.ceil(wide / CELL), rows = Math.ceil(px / CELL)
  const near: Needle[][] = Array.from({ length: cells * rows }, () => [])
  for (const n of spray.needles) {
    const cell = (v: number) => Math.floor((v * px) / CELL)
    for (let cy = Math.max(0, cell(Math.min(n.ay, n.by) - NEAR)); cy <= Math.min(rows - 1, cell(Math.max(n.ay, n.by) + NEAR)); cy++) {
      for (let cx = Math.max(0, cell(Math.min(n.ax, n.bx) - NEAR)); cx <= Math.min(cells - 1, cell(Math.max(n.ax, n.bx) + NEAR)); cx++) near[cy * cells + cx]!.push(n)
    }
  }
  for (let j = 0; j < px; j++) {
    for (let i = 0; i < wide; i++) {
      const x = (i + 0.5) / px, y = (j + 0.5) / px
      // The shape this texel is furthest inside, or nearest to: how far (squares, inside above 0) and its colour.
      let best = -1e9
      let tint = TWIG_TINT
      let shade = 1
      for (const t of spray.twigs) {
        const ex = t.bx - t.ax, ey = t.by - t.ay
        const f = Math.max(0, Math.min(1, ((x - t.ax) * ex + (y - t.ay) * ey) / (ex * ex + ey * ey)))
        const d = t.radius - Math.hypot(x - t.ax - ex * f, y - t.ay - ey * f)
        if (d > best) [best, tint, shade] = [d, TWIG_TINT, 1]
      }
      for (const leaf of leaves) {
        const dx = x - leaf.x, dy = y - leaf.y
        // No nearer than this, whatever its shape: most leaves are skipped here.
        if (leaf.length - Math.hypot(dx, dy) < best) continue
        // Along the leaf from its stalk's foot, and across it, in its lengths.
        const along = (dx * leaf.sin + dy * leaf.cos) / leaf.length
        const across = (dx * leaf.cos - dy * leaf.sin) / leaf.length
        const u = (along - STALK) / (1 - STALK)
        let d: number
        if (u <= 0) d = 0.012 - Math.hypot(Math.min(0, along), across)
        else if (u >= 1) d = -Math.hypot(along - 1, across)
        else {
          // Inside the blade's outline by this much across the leaf, over how steeply the outline runs
          // there: about the distance to it, even by the stalk where the blade widens fast.
          const slope = (halfWidth(u + 0.01) - halfWidth(u - 0.01)) / 0.02
          d = Math.max((halfWidth(u) * (1 - STALK) - Math.abs(across)) / Math.hypot(1, slope), u < 0.2 ? 0.012 - Math.abs(across) : -1e9)
        }
        d *= leaf.length
        if (d > best) {
          best = d
          tint = leaf.tint
          // One half a little lighter than the other, a pale midrib, and lighter toward the tip.
          const midrib = u > 0 && Math.abs(across) < 0.014 ? 1.22 : 1
          shade = (1 + SPRAY.fold * Math.sign(across)) * midrib * (0.9 + 0.2 * Math.max(0, Math.min(1, u)))
        }
      }
      for (const n of near[Math.floor(j / CELL) * cells + Math.floor(i / CELL)]!) {
        const ex = n.bx - n.ax, ey = n.by - n.ay
        // No nearer than this, wherever on it: most needles are skipped here.
        if (n.half - Math.max(0, Math.hypot(x - n.ax, y - n.ay) - Math.hypot(ex, ey)) < best) continue
        const f = Math.max(0, Math.min(1, ((x - n.ax) * ex + (y - n.ay) * ey) / (ex * ex + ey * ey)))
        // It narrows to its point, and is lighter there.
        const d = n.half * (1 - 0.8 * f) - Math.hypot(x - n.ax - ex * f, y - n.ay - ey * f)
        if (d > best) [best, tint, shade] = [d, n.tint, 0.8 + 0.4 * f]
      }
      const o = (j * LEAF_SPRAY_WIDTH + x0 + i) * 4
      for (let c = 0; c < 3; c++) pixels[o + c] = Math.max(0, Math.min(255, Math.round(tint[c]! * shade * 127.5)))
      pixels[o + 3] = Math.max(0, Math.min(255, Math.round((0.5 + (best * px) / (2 * LEAF_SPRAY_SPREAD)) * 255)))
    }
  }
}

/** The side of the squares `draw` sorts needles into, texels, and how far off one a needle still counts, of the picture's height. */
const CELL = 16
const NEAR = 0.06

/** The picture, drawn the first time it is asked for. */
let drawn: Uint8Array | undefined
export function leafSpray(): Uint8Array {
  return (drawn ??= bakeLeafSpray())
}

/** Hands over the picture drawn elsewhere (`bakeLeafSpray` in a worker), for `leafSpray` to give without drawing it. */
export function adoptLeafSpray(pixels: Uint8Array) {
  drawn ??= pixels
}

/** The share of a square that must be leaf for a card to show there from far off. */
const SHOWS_FROM = 0.3
/** For each size of square, the share of each that is leaf, and after them the leaves' mean red, green and blue in each. */
const counted = new Map<number, Float32Array>()

/** What `sprayCut` has counted in the picture's squares of `block` texels a side. */
function squares(block: number): Float32Array {
  let found = counted.get(block)
  if (!found) {
    const [wide, high] = [LEAF_SPRAY_WIDTH / block, LEAF_SPRAY_PX / block]
    const pixels = leafSpray()
    found = new Float32Array(wide * high * 4)
    for (let y = 0; y < LEAF_SPRAY_PX; y++) {
      for (let x = 0; x < LEAF_SPRAY_WIDTH; x++) {
        const from = (y * LEAF_SPRAY_WIDTH + x) * 4
        if (pixels[from + 3]! < 128) continue
        const square = Math.floor(y / block) * wide + Math.floor(x / block)
        found[square]! += 1
        for (let channel = 0; channel < 3; channel++) found[wide * high * (1 + channel) + square]! += pixels[from + channel]! * 2 / 255
      }
    }
    for (let square = 0; square < wide * high; square++) {
      for (let channel = 0; channel < 3; channel++) found[wide * high * (1 + channel) + square] = found[square]! > 0 ? found[wide * high * (1 + channel) + square]! / found[square]! : 1
      found[square]! /= block * block
    }
    counted.set(block, found)
  }
  return found
}

/**
 * A leaf card as a tree's impostor pictures it, where a texel of the picture spans about `block` texels
 * a side of the leaves' own and a leaf may be smaller than it. The card `shows` at `u`, `v` of the
 * leaves' picture where enough of the square round there is leaf: it is then the rough shape of its
 * spray, not its square. Its `tint` is what the leaves in that square multiply the crown's colour by.
 */
export function sprayCut(block: number): { shows: (u: number, v: number) => boolean; tint: (u: number, v: number, channel: number) => number } {
  const [wide, high] = [LEAF_SPRAY_WIDTH / block, LEAF_SPRAY_PX / block]
  const found = squares(block)
  const square = (u: number, v: number) => Math.min(high - 1, Math.max(0, Math.floor(v * high))) * wide + Math.min(wide - 1, Math.max(0, Math.floor(u * wide)))
  return { shows: (u, v) => found[square(u, v)]! >= SHOWS_FROM, tint: (u, v, channel) => found[wide * high * (1 + channel) + square(u, v)]! }
}

/** The picture: `LEAF_SPRAY_WIDTH` by `LEAF_SPRAY_PX` texels of red, green, blue and alpha. */
export function bakeLeafSpray(): Uint8Array {
  const pixels = new Uint8Array(LEAF_SPRAY_WIDTH * LEAF_SPRAY_PX * 4)
  const random = seeded(0x1eaf)
  draw(pixels, 0, LEAF_SPRAY_PX, cluster(random))
  for (const region of SPRAY_STRANDS) draw(pixels, region.u * LEAF_SPRAY_WIDTH, region.width * LEAF_SPRAY_WIDTH, strand(random))
  draw(pixels, SPRAY_PINE.u * LEAF_SPRAY_WIDTH, SPRAY_PINE.width * LEAF_SPRAY_WIDTH, bough(random))
  SPRAY_SPRUCE.forEach((region, i) => draw(pixels, region.u * LEAF_SPRAY_WIDTH, region.width * LEAF_SPRAY_WIDTH, frond(SPRUCE.twigs[i]!, i * SPRUCE.bare, random)))
  // The leaves' colours average the crown's own, and so do the needles': far off, where a card is a few
  // pixels, it is the colour its crown's impostor has.
  for (const [from, to] of [[0, SPRAY_PINE.u * LEAF_SPRAY_WIDTH], [SPRAY_PINE.u * LEAF_SPRAY_WIDTH, SPRAY_SPRUCE[0].u * LEAF_SPRAY_WIDTH], [SPRAY_SPRUCE[0].u * LEAF_SPRAY_WIDTH, LEAF_SPRAY_WIDTH]] as const) {
    const each = (does: (o: number) => void) => {
      for (let y = 0; y < LEAF_SPRAY_PX; y++) for (let x = from; x < to; x++) does((y * LEAF_SPRAY_WIDTH + x) * 4)
    }
    let sum = 0, count = 0
    each((o) => {
      if (pixels[o + 3]! < 128) return
      sum += (pixels[o]! + pixels[o + 1]! + pixels[o + 2]!) / 3
      count++
    })
    const scale = 127.5 / (sum / count)
    each((o) => {
      for (let c = 0; c < 3; c++) pixels[o + c] = Math.min(255, Math.round(pixels[o + c]! * scale))
    })
  }
  return pixels
}
