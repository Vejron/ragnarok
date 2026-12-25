import { Geometry, Texture, type PixelData } from '@ragnarok/engine'

/**
 * The lattice of each splinter colour's coarsest octave across a tile: cells along, cells up, and how
 * many cells a row is slid along per tile up, which leans the splinters diagonally and still wraps.
 */
const LATTICES = [
  [7, 7, 3],
  [5, 6, 2],
  [6, 6, 3],
] as const
/** How much of the tile each splinter colour covers where it is laid, in order: khaki, dark green, black. */
const COVERAGE = [0.34, 0.375, 0.2] as const
/** How strongly the finer octave breaks a splinter's straight edges into jags. */
const JAG = 0.45
/** Samples a pixel is split into along each side, so the hard edges are smoothed over one pixel. */
const SUPERSAMPLE = 3

/** An integer hash of a lattice point, 0..1. */
function hash(x: number, y: number, seed: number) {
  let h = Math.imul(x, 374761393) ^ Math.imul(y, 668265263) ^ Math.imul(seed, 2147483647)
  h = Math.imul(h ^ (h >>> 13), 1274126177)
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296
}

/**
 * Noise that is linear over each triangle of a lattice of `pu` × `pv` cells, at (a, b) in cells: each
 * cell is cut along one diagonal or the other by chance, so the field's contours are straight lines
 * that turn at the triangles' edges, the splinters of a Swedish M90. The lattice wraps along after `pu`
 * cells and up after `pv`, slid `slide` cells along with each wrap up, so a sheared tile still tiles.
 */
function splinter(a: number, b: number, pu: number, pv: number, slide: number, seed: number) {
  const x0 = Math.floor(a), y0 = Math.floor(b)
  const fx = a - x0, fy = b - y0
  const at = (x: number, y: number, salt = 0) => {
    const wraps = Math.floor(y / pv)
    return hash((((x - wraps * slide) % pu) + pu) % pu, y - wraps * pv, seed + salt)
  }
  const h00 = at(x0, y0), h10 = at(x0 + 1, y0), h01 = at(x0, y0 + 1), h11 = at(x0 + 1, y0 + 1)
  if (at(x0, y0, 17) < 0.5) {
    // Cut from the cell's top left to its bottom right.
    return fx + fy < 1 ? h00 + (h10 - h00) * fx + (h01 - h00) * fy : h11 + (h01 - h11) * (1 - fx) + (h10 - h11) * (1 - fy)
  }
  // Cut from the cell's bottom left to its top right.
  return fx > fy ? h00 + (h10 - h00) * fx + (h11 - h10) * fy : h00 + (h01 - h00) * fy + (h11 - h01) * fx
}

/** Two octaves of splinter noise at (u, v) in tiles on lattice `lattice`, the cells slid along as `v` rises. */
function shards(u: number, v: number, lattice: readonly [number, number, number], seed: number) {
  const [nu, nv, slide] = lattice
  const coarse = splinter(u * nu + v * slide, v * nv, nu, nv, slide, seed)
  const fine = splinter(u * nu * 2 + v * slide * 2, v * nv * 2, nu * 2, nv * 2, slide * 2, seed + 101)
  return coarse + fine * JAG
}

/**
 * A tiling M90 splinter camouflage, `size` pixels square: `scheme[0]` as the base coat, with each later
 * colour laid over it in hard-edged angular shards that lean one way, as the Swedish army paints them.
 */
export function camoPixels(scheme: readonly number[], seed = 1, size = 256): PixelData {
  const unpack = (c: number) => [(c >> 16) & 0xff, (c >> 8) & 0xff, c & 0xff] as const
  const samples = size * SUPERSAMPLE
  // Which colour each sample is, by the last layer that covers it.
  const colour = new Uint8Array(samples * samples)
  const field = new Float32Array(samples * samples)
  scheme.slice(1).forEach((_, index) => {
    const s = seed * 7919 + index * 31
    const lattice = LATTICES[index % LATTICES.length]!
    for (let y = 0; y < samples; y++) {
      for (let x = 0; x < samples; x++) field[y * samples + x] = shards((x + 0.5) / samples, (y + 0.5) / samples, lattice, s)
    }
    // The edge sits at the quantile that leaves the layer's coverage above it, whatever the noise's range.
    const sorted = Float32Array.from(field).sort()
    const cover = COVERAGE[index] ?? COVERAGE[COVERAGE.length - 1]!
    const edge = sorted[Math.min(sorted.length - 1, Math.floor(sorted.length * (1 - cover)))]!
    for (let i = 0; i < field.length; i++) if (field[i]! >= edge) colour[i] = index + 1
  })
  const colours = scheme.map(unpack)
  const data = new Uint8Array(size * size * 4)
  const n = SUPERSAMPLE * SUPERSAMPLE
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      let r = 0, g = 0, b = 0
      for (let sy = 0; sy < SUPERSAMPLE; sy++) {
        for (let sx = 0; sx < SUPERSAMPLE; sx++) {
          const c = colours[colour[(y * SUPERSAMPLE + sy) * samples + x * SUPERSAMPLE + sx]!]!
          r += c[0]; g += c[1]; b += c[2]
        }
      }
      const i = (y * size + x) * 4
      data[i] = Math.round(r / n)
      data[i + 1] = Math.round(g / n)
      data[i + 2] = Math.round(b / n)
      data[i + 3] = 255
    }
  }
  return { data, width: size, height: size }
}

const textures = new Map<string, Texture>()

/** The camo texture of `scheme` (base coat first), made on first use and shared by every tank painted so. */
export function camoTexture(scheme: readonly number[]): Texture {
  const key = scheme.join()
  let texture = textures.get(key)
  if (!texture) {
    texture = new Texture(camoPixels(scheme, textures.size + 1), { wrap: 'repeat', anisotropy: 4 })
    textures.set(key, texture)
  }
  return texture
}

/**
 * The same triangles with uvs projected from the box round them: each triangle takes the plane its
 * face most nearly faces and its uv is the other two coordinates, `metresPerTile` to a tile. Every
 * corner of a triangle shares one projection, so none smears across two.
 */
export function boxUvs(geometry: Geometry, metresPerTile = 5): Geometry {
  const flat = geometry.toNonIndexed()
  flat.uvs = projected(flat.positions, metresPerTile)
  if (!flat.normals) flat.computeNormals()
  return flat
}

/**
 * As `boxUvs`, for a model whose uvs are its baked surface's: they stay, and the camo's go in the custom
 * attribute's x and y, where a material with `mapCustom` reads its map.
 */
export function boxCustom(geometry: Geometry, metresPerTile = 5): Geometry {
  const flat = geometry.toNonIndexed()
  const uvs = projected(flat.positions, metresPerTile)
  const custom = new Float32Array(uvs.length * 2)
  for (let v = 0; v < uvs.length / 2; v++) custom.set([uvs[v * 2]!, uvs[v * 2 + 1]!], v * 4)
  flat.custom = custom
  return flat
}

/** The uvs of `boxUvs` for the corners `p` of loose triangles. */
function projected(p: Float32Array, metresPerTile: number) {
  const uvs = new Float32Array((p.length / 3) * 2)
  for (let t = 0; t < p.length; t += 9) {
    const ax = p[t + 3]! - p[t]!, ay = p[t + 4]! - p[t + 1]!, az = p[t + 5]! - p[t + 2]!
    const bx = p[t + 6]! - p[t]!, by = p[t + 7]! - p[t + 1]!, bz = p[t + 8]! - p[t + 2]!
    const nx = Math.abs(ay * bz - az * by), ny = Math.abs(az * bx - ax * bz), nz = Math.abs(ax * by - ay * bx)
    // The coordinates the face spreads over: drop the axis it faces along.
    const [a, b] = nx >= ny && nx >= nz ? [2, 1] : ny >= nz ? [0, 2] : [0, 1]
    for (let corner = 0; corner < 3; corner++) {
      const v = t + corner * 3
      const uv = (t / 9) * 6 + corner * 2
      uvs[uv] = p[v + a]! / metresPerTile
      uvs[uv + 1] = p[v + b]! / metresPerTile
    }
  }
  return uvs
}
