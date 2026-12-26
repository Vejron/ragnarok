/** How many random numbers a side the noise map holds: the noise repeats after as many of its cells. */
export const NOISE_CELLS = 256

/** A number from 0 to 255 for lattice point `(x, y)`, the same every time. */
function lattice(x: number, y: number): number {
  let h = Math.imul(x, 0x8da6b343) ^ Math.imul(y, 0xd8163841)
  h = Math.imul(h ^ (h >>> 13), 0x5bd1e995)
  return (h ^ (h >>> 15)) >>> 24
}

/** How far over the next layer of solid noise lies in the noise map, cells across and down. */
const LAYER = [37, 17] as const

/**
 * The noise map: for each point of a lattice `NOISE_CELLS` a side, which repeats, a random byte in red and,
 * in green, the one `LAYER` further over, so that one read has two layers of solid noise.
 */
export function noisePixels(): Uint8Array<ArrayBuffer> {
  const wrap = NOISE_CELLS - 1
  const out = new Uint8Array(NOISE_CELLS * NOISE_CELLS * 2)
  for (let y = 0; y < NOISE_CELLS; y++) {
    for (let x = 0; x < NOISE_CELLS; x++) {
      const at = (y * NOISE_CELLS + x) * 2
      out[at] = lattice(x, y)
      out[at + 1] = lattice((x + LAYER[0]) & wrap, (y + LAYER[1]) & wrap)
    }
  }
  return out
}

/**
 * Smooth noise from the noise map, for the patterns of the ground, roads, walls and worn metal. One filtered read
 * gives what is otherwise four hashes and three blends: the read lands between the four random numbers
 * where the blend's own curve would. Needs `cloudSampler`, which repeats, and the map at group 0 binding 15.
 */
export const NOISE_WGSL = /* wgsl */ `
@group(0) @binding(15) var noiseMap: texture_2d<f32>;

// A random number, 0 to 1, for the lattice point \`(ix, iz)\`: finer than the map's, and it never repeats.
fn noiseHash(ix: i32, iz: i32) -> f32 {
  var h = (bitcast<u32>(ix) * 0x8da6b343u) ^ (bitcast<u32>(iz) * 0xd8163841u);
  h = (h ^ (h >> 13u)) * 0x5bd1e995u;
  h = h ^ (h >> 15u);
  return f32(h >> 8u) / 16777216.0;
}

// Four random numbers, 0 to 1 in steps of 1/255, for the lattice point \`(ix, iz)\`, in one read. Points next
// to each other share some: leave every other one out, or tell them apart by a number of their own.
fn noiseFour(ix: i32, iz: i32) -> vec4f {
  return textureGather(0, noiseMap, cloudSampler, vec2f(vec2i(ix, iz) & vec2i(${NOISE_CELLS - 1})) / ${NOISE_CELLS}.0);
}

// Smooth noise at \`p\`, 0 to 1, a cell a unit.
fn noiseValue(p: vec2f) -> f32 {
  let cell = floor(p);
  let f = p - cell;
  return textureSampleLevel(noiseMap, cloudSampler, (cell + f * f * (3.0 - 2.0 * f) + 0.5) / ${NOISE_CELLS}.0, 0.0).r;
}

// \`noiseValue\` at \`p\` with its slope, from the same four numbers: (value, d/dx, d/dz).
fn noiseSlope(p: vec2f) -> vec3f {
  let cell = floor(p);
  let f = p - cell;
  let u = f * f * (3.0 - 2.0 * f);
  let du = 6.0 * f * (1.0 - f);
  // The four round the point, from the far left anticlockwise.
  let q = textureGather(0, noiseMap, cloudSampler, (cell + 1.0) / ${NOISE_CELLS}.0);
  let k = q.w - q.z - q.x + q.y;
  return vec3f(q.w + (q.z - q.w) * u.x + (q.x - q.w) * u.y + k * u.x * u.y, du.x * (q.z - q.w + k * u.y), du.y * (q.x - q.w + k * u.x));
}

// Smooth noise in space at \`p\`, 0 to 1, a cell a unit: the two layers \`p\` is between, in one read.
fn noiseSolid(p: vec3f) -> f32 {
  let cell = floor(p);
  let f = p - cell;
  let u = f * f * (3.0 - 2.0 * f);
  let layers = textureSampleLevel(noiseMap, cloudSampler, (cell.xy + u.xy + cell.z * vec2f(${LAYER[0]}.0, ${LAYER[1]}.0) + 0.5) / ${NOISE_CELLS}.0, 0.0).rg;
  return mix(layers.r, layers.g, u.z);
}
`
