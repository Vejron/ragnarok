/**
 * How a ball of burning gas swells, turns, burns and breaks up: one book of a blast's fire
 * (`FLIPBOOK_MARCH_WGSL`). Times are shares of the book, 0 to 1, and lengths the volume's units: the
 * frame is 2 across.
 */
export interface FireRecipe {
  /** The ball's radius at the flash, what it gains by the end, and how fast it gains it. */
  swell: readonly [small: number, gain: number, rate: number]
  /** How far the ball has rolled over by the end of the book, in turns or so, and how fast it does at the flash. */
  roll: readonly [turns: number, rate: number]
  /** How far the air's eddies have stirred the stuff by the end of the book. */
  stir: number
  /** How many times through the book a set of billows is laid down afresh. */
  renewals: number
  /** How hot it is at the flash and how fast that dies; how hot its creases stay; and when they begin to die and are out. */
  heat: readonly [flash: number, cooling: number, creases: number, dying: number, out: number]
  /** How far spikes of it are thrown out through its skin. */
  spikes: number
  /** When the noise begins to eat it to wisps. */
  eaten: number
  /** Seen from straight above and not from the side. */
  above: boolean
}

/** The ball of gas most blasts are: it swells, rolls over and darkens to soot with fire left in its creases. */
const BALL: FireRecipe = { swell: [0.2, 0.54, 11], roll: [0.6, 4], stir: 1.2, renewals: 2.5, heat: [1.6, 6, 0.3, 0.2, 0.5], spikes: 0, eaten: 0.4, above: false }

/** The books of a blast's fire, each a formula. */
export const FIRE_BOOKS = {
  ball: { frames: 48, recipe: BALL },
  // High explosive: flung out in spikes at once, its fire gone in the first fifth, and torn up soon after.
  burst: { frames: 32, recipe: { swell: [0.22, 0.34, 17], roll: [0.12, 4], stir: 1.0, renewals: 2, heat: [1.9, 11, 0.16, 0.08, 0.3], spikes: 0.95, eaten: 0.28, above: false } },
  // Fuel: slow to swell, rolling right over into a cap, and burning for two thirds of the book.
  fuel: { frames: 48, recipe: { swell: [0.17, 0.55, 5], roll: [1.15, 2.4], stir: 1.0, renewals: 3, heat: [1.5, 2.6, 0.5, 0.4, 0.85], spikes: 0, eaten: 0.55, above: false } },
  // The ball again, as it looks from the air over it.
  fireAbove: { frames: 32, recipe: { ...BALL, above: true } },
} as const satisfies Record<string, { frames: number; recipe: FireRecipe }>

/**
 * Frames in each of the smoke's two books: a cloud of hot smoke let go, which rises, rolls over, draws a
 * tail up under it and thins to wisps (`SmokeBake`), seen from the side and from straight above.
 */
export const FLIPBOOK_SMOKE_FRAMES = 32

/** A book of frames a particle can play (`ParticleSpec.book`). */
export type Book = keyof typeof FIRE_BOOKS | 'smoke' | 'smokeAbove'

/** Every book, in the order its layers come in the arrays, which is also the number a particle's flags hold. */
export const BOOKS: readonly { name: Book; first: number; frames: number; fire: boolean; upright: boolean }[] = (() => {
  const books = [
    // Those with no top, which can be turned any way: the burst is flung out alike all round, and what is seen from above has no up.
    ...(Object.keys(FIRE_BOOKS) as (keyof typeof FIRE_BOOKS)[]).map((name) => ({ name, frames: FIRE_BOOKS[name].frames, fire: true, upright: name === 'ball' || name === 'fuel' })),
    { name: 'smoke' as const, frames: FLIPBOOK_SMOKE_FRAMES, fire: false, upright: true },
    { name: 'smokeAbove' as const, frames: FLIPBOOK_SMOKE_FRAMES, fire: false, upright: false },
  ]
  let first = 0
  return books.map((book) => {
    const at = first
    first += book.frames
    return { ...book, first: at }
  })
})()

/** Layers in the arrays: every book's frames, one book after another. A device allows 256 unless asked for more. */
export const FLIPBOOK_LAYERS = BOOKS.reduce((sum, book) => sum + book.frames, 0)
/**
 * The frames of a fire's book lie closer together at its start, where the ball swells fastest: frame `k`
 * of `n` is this power of `k / (n - 1)` of the way through. The smoke's are evenly spaced.
 */
export const FLIPBOOK_WARP = 1.6
/** Texels across the picture of the air's swirls that bends each particle's frames its own way (`swirlTexels`). */
export const SWIRL_SIZE = 64
/** Texels across one frame. */
export const FLIPBOOK_SIZE = 128
/**
 * The furthest a frame's motion is stored, as a share of the frame's width: what moves further between
 * two frames is held to this.
 */
export const FLIPBOOK_MOTION = 0.05

/** How much a unit of gas a unit deep hides. */
const THICK = 11

const f = (n: number) => n.toFixed(3)

/** Bytes of the bake's uniform (`Bake` in the shaders): eight whole numbers and four rows of a recipe. */
export const FLIPBOOK_BAKE_BYTES = 96

/** Lays `recipe` out as the march reads it, after the eight whole numbers. */
export function recipeRow(recipe: FireRecipe): number[] {
  return [...recipe.swell, recipe.spikes, ...recipe.roll, recipe.stir, recipe.renewals, ...recipe.heat.slice(0, 4), recipe.heat[4], recipe.eaten, 0, 0]
}

/** Noise for the bakes: `noise` is gradient noise, and `billows` the round swellings of smoke made of it. */
export const FLIPBOOK_NOISE_WGSL = /* wgsl */ `
fn hash(p: vec3i) -> u32 {
  var h = (u32(p.x) * 0x8da6b343u) ^ (u32(p.y) * 0xd8163841u) ^ (u32(p.z) * 0xcb1ab31fu);
  h ^= h >> 13u;
  h *= 0x5bd1e995u;
  h ^= h >> 15u;
  return h;
}

// How far along a lattice point's own random direction \`f\` lies from it.
fn along(i: vec3i, f: vec3f) -> f32 {
  let h = hash(i);
  let g = vec3f(f32(h & 1023u), f32((h >> 10u) & 1023u), f32((h >> 20u) & 1023u)) / 511.5 - 1.0;
  return dot(normalize(g + vec3f(1e-4)), f);
}

// Gradient noise, about -1 to 1: it has no grain along the axes, which value noise shows as squares.
fn noise(p: vec3f) -> f32 {
  let i = vec3i(floor(p));
  let f = fract(p);
  let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
  let a = mix(along(i, f), along(i + vec3i(1, 0, 0), f - vec3f(1.0, 0.0, 0.0)), u.x);
  let b = mix(along(i + vec3i(0, 1, 0), f - vec3f(0.0, 1.0, 0.0)), along(i + vec3i(1, 1, 0), f - vec3f(1.0, 1.0, 0.0)), u.x);
  let c = mix(along(i + vec3i(0, 0, 1), f - vec3f(0.0, 0.0, 1.0)), along(i + vec3i(1, 0, 1), f - vec3f(1.0, 0.0, 1.0)), u.x);
  let d = mix(along(i + vec3i(0, 1, 1), f - vec3f(0.0, 1.0, 1.0)), along(i + vec3i(1, 1, 1), f - vec3f(1.0, 1.0, 1.0)), u.x);
  return mix(mix(a, b, u.y), mix(c, d, u.y), u.z) * 1.6;
}

// Billows, 0 to 1 and about 0.35 on average: round swellings with sharp creases between them, as
// smoke's are, in four sizes, each turned from the last so that no two line up.
fn billows(p: vec3f) -> f32 {
  let turn = mat3x3f(0.36, 0.48, -0.8, -0.8, 0.6, 0.0, 0.48, 0.64, 0.6);
  var sum = 0.0;
  var amp = 0.5;
  var q = p;
  for (var k = 0; k < 4; k++) {
    sum += amp * abs(noise(q));
    q = turn * q * 2.07 + vec3f(17.1, 3.7, 9.2);
    amp *= 0.5;
  }
  return clamp(sum / 0.9375 * 1.5, 0.0, 1.0);
}
`

/**
 * The first pass of a fire book's bake, by its recipe (`FireRecipe`): each frame is a ball of burning gas seen from the side, marched through
 * from the front. The ball swells fast and then slowly, rolls over as a rising ball of hot gas does and
 * is stirred by the air's eddies, its skin is pushed in and out by noise that swells and turns with it, its heat dies away from the outside in, and at the end the noise eats it to wisps.
 * A texel keeps the fire's light that reaches the eye, how much it hides, how far toward the eye its
 * surface stands, and which way what is seen there is moving. The smoke's book is not a formula but
 * gas set moving (`SmokeBake`), which writes the same.
 */
export const FLIPBOOK_MARCH_WGSL = /* wgsl */ `
struct Bake {
  // The layer this batch begins at, how many frames are in it, the frames in its book, texels across a
  // frame, the layer its book begins at, the layers from one of the batch to the next, and 1 for a book
  // seen from above.
  base: u32,
  count: u32,
  frames: u32,
  size: u32,
  first: u32,
  stride: u32,
  above: u32,
  pad: u32,
  // The recipe: the ball's radius at the flash, what it gains and how fast, and how far spikes of it reach.
  swell: vec4f,
  // How far it rolls over and how fast at the flash, how far it is stirred, and how often its billows are laid afresh.
  turn: vec4f,
  // How hot the flash is and how fast that dies, how hot its creases stay, and when they begin to die.
  heat: vec4f,
  // When they are out, and when the noise begins to eat it.
  end: vec4f,
}

@group(0) @binding(0) var<uniform> bake: Bake;
// The fire's light, the surface's height toward the eye (-1 to 1), what is hidden (0 to 1).
@group(0) @binding(1) var seen: texture_storage_2d_array<rgba16float, write>;
// Which way what is seen moves, in the volume's units a frame.
@group(0) @binding(2) var moved: texture_storage_2d_array<rgba16float, write>;

// Steps through the volume, front to back.
const STEPS = 56;
// How much a unit of gas a unit deep hides.
const THICK = ${f(THICK)};
// How the frames are spaced through the book.
const WARP = ${FLIPBOOK_WARP};

${FLIPBOOK_NOISE_WGSL}
// The ball's radius at \`s\` of the way through the book, in the volume's units (the frame is 2 across).
fn radius(s: f32) -> f32 {
  return bake.swell.x + bake.swell.y * (1.0 - exp(-bake.swell.z * s));
}

// How fast the radius grows, per unit of \`s\`.
fn growth(s: f32) -> f32 {
  return bake.swell.y * bake.swell.z * exp(-bake.swell.z * s);
}

// Steps in which the stuff at a point is followed back to where it began.
const CARRY = 6;

// The ball rolling over as a rising ball of hot gas does, a ring of spin round its upright axis
// (Hill's vortex): up through its middle, out over its top and down its sides. The air round it
// slides down past it as round any ball, less the further out, so the skin is not sheared off.
// In the ball's own units, where its radius is 1.
fn roll(q: vec3f) -> vec3f {
  let across = q.x * q.x + q.z * q.z;
  let r = sqrt(across + q.y * q.y);
  if (r < 1.0) {
    return vec3f(2.0 * q.x * q.y, 2.0 * (1.0 - 2.0 * across - q.y * q.y), 2.0 * q.z * q.y);
  }
  let fifth = 1.0 / (r * r * r * r * r);
  let outward = 2.0 * q.y * fifth;
  let down = -(2.0 / 3.0) * (2.0 * (1.0 - fifth * r * r) + 3.0 * across * fifth);
  return vec3f(q.x * outward, down, q.z * outward) * (1.0 - smoothstep(1.0, 1.9, r));
}

// One wave of an eddy: the air sliding to and fro across the wave's own direction, which squeezes
// nothing, so stuff carried by it curls and draws out and never bunches.
fn wave(q: vec3f, k: vec3f, axis: vec3f, phase: f32) -> vec3f {
  return normalize(cross(k, axis)) * sin(dot(k, q) + phase);
}

// The eddies of the air the ball swells into, two large and two small.
fn eddies(q: vec3f) -> vec3f {
  return wave(q, vec3f(2.1, 0.6, -1.2), vec3f(0.0, 1.0, 0.0), 0.7) * 0.5
    + wave(q, vec3f(-0.8, 2.4, 1.1), vec3f(1.0, 0.0, 0.0), 2.9) * 0.5
    + wave(q, vec3f(2.2, -2.7, 4.4), vec3f(0.0, 0.0, 1.0), 4.1) * 0.3
    + wave(q, vec3f(-3.9, 2.2, 3.1), vec3f(0.0, 1.0, 0.0), 5.6) * 0.25;
}

// How far the roll has gone at \`s\`, and how fast it goes there, per unit of \`s\`.
fn rolled(s: f32) -> f32 {
  return bake.turn.x * (1.0 - exp(-bake.turn.y * s));
}

fn rolling(s: f32) -> f32 {
  return bake.turn.x * bake.turn.y * exp(-bake.turn.y * s);
}

// Where the stuff now at \`q\` was \`since\` of the book ago: followed back against the roll and the eddies.
fn carried(q: vec3f, s: f32, since: f32) -> vec3f {
  var at = q;
  let byRoll = (rolled(s) - rolled(s - since)) / f32(CARRY);
  let byEddies = bake.turn.z * since / f32(CARRY);
  for (var k = 0; k < CARRY; k++) {
    at -= roll(at) * byRoll + eddies(at) * byEddies;
  }
  return at;
}

// The gas at \`p\`: how thick it is (0 to 1) and how hot (0 to 1).
fn gas(p: vec3f, s: f32) -> vec2f {
  // The stuff's own coordinates: it is carried outward as the ball swells, so its billows swell with it.
  var q = p / radius(s);
  if (length(q) > 1.9) {
    return vec2f(0.0);
  }
  // And it rolls over and is stirred. How deep in the ball the stuff here began is what its heat goes
  // by, so the heart is carried up through the top and burns there.
  let here = q;
  let deep = length(carried(q, s, s));
  // The ball is pulled out of round by the air's larger eddies, more as it ages.
  let pull = 0.12 + 0.25 * s;
  q += vec3f(noise(q * 0.9 + vec3f(5.2, 1.3, 8.1)), noise(q * 0.9 + vec3f(1.7, 9.2, 3.4)), noise(q * 0.9 + vec3f(8.3, 2.8, 6.6))) * pull;
  let r = length(q);
  // The billows turn over slowly through the book, into the depth, so they change without sliding.
  // They are carried by the roll and the eddies too, and so curl round each other. Carried all the way
  // from the flash they would be drawn out to threads, so there are two sets of them, each carried
  // only since it was last laid down afresh and faded in and out round that, one while the other is
  // at its fullest.
  var n = 0.0;
  var spread = 0.0;
  for (var lot = 0; lot < 2; lot++) {
    let turn = s * bake.turn.w + f32(lot) * 0.5;
    let since = min(fract(turn) / bake.turn.w, s);
    let share = 1.0 - abs(2.0 * fract(turn) - 1.0);
    let was = carried(here, s, since);
    n += share * billows(was * 1.35 + vec3f(3.1 + floor(turn) * 7.3, 7.7 + f32(lot) * 13.1, s * 1.1));
    spread += share * share;
  }
  // Two sets half and half are flatter than one: their swellings are given back their height.
  n = clamp(0.35 + (n - 0.35) / sqrt(spread), 0.0, 1.0);
  // The skin is smooth at the flash and ever more broken after it.
  let rough = mix(0.5, 1.3, smoothstep(0.0, 0.45, s));
  var inside = 1.0 - r + (n - 0.35) * rough;
  if (bake.swell.w > 0.0) {
    // Spikes flung out through the skin, each along its own way from the heart, so they lengthen as the
    // ball swells and taper as they go; and they are blunted as the air stops them.
    let way = normalize(here + vec3f(1e-4));
    let spike = max(noise(way * 2.7 + vec3f(4.7, 1.9, 8.3)), 0.0) + 0.6 * max(noise(way * 5.9 + vec3f(2.2, 6.1, 0.8)), 0.0);
    inside += bake.swell.w * (spike - 0.22) * (1.0 - 0.6 * smoothstep(0.2, 0.7, s));
  }
  var thick = smoothstep(0.0, 0.3, inside);
  // The end: the noise eats it from its thin places, and what is left thins.
  let late = smoothstep(bake.end.y, 1.0, s);
  thick *= smoothstep(late * 0.85 - 0.14, late * 0.85 + 0.12, n) * (1.0 - 0.6 * late);
  // Hot at the heart and where the billows have just turned out, and cooling: after a while only the
  // creases still burn.
  let fuel = bake.heat.x * exp(-bake.heat.y * s) + bake.heat.z * (1.0 - smoothstep(bake.heat.w, bake.end.x, s));
  // What the roll brings up from the heart is hottest in its creases too, and half as hot on its swellings.
  let hot = clamp((1.1 - deep * 0.85 + (0.35 - n) * 1.8) * fuel, 0.0, 1.0) * mix(1.0, 0.5, smoothstep(0.2, 0.55, n));
  return vec2f(thick, hot);
}

@compute @workgroup_size(8, 8, 1)
fn march(@builtin(global_invocation_id) id: vec3u) {
  if (id.x >= bake.size || id.y >= bake.size || id.z >= bake.count) {
    return;
  }
  // How far through the book this frame is, and how much of it goes by from one frame to the next here.
  let u = f32(bake.base - bake.first + id.z) / f32(bake.frames - 1u);
  let hop = 0.5 / f32(bake.frames - 1u);
  let s = pow(u, WARP);
  let gone = pow(u + hop, WARP) - pow(max(u - hop, 0.0), WARP);
  let xy = (vec2f(id.xy) + 0.5) / f32(bake.size) * 2.0 - 1.0;
  // Carried outward with the swelling ball: the speed of the stuff at a point is its place times this.
  let outward = growth(s) / radius(s) * gone;
  // And rolled and stirred: that speed, in the ball's own units, times this.
  let turned = radius(s) * gone;
  let step = 2.0 / f32(STEPS);
  var through = 1.0;
  var light = 0.0;
  var height = 0.0;
  var motion = vec2f(0.0);
  for (var k = 0; k < STEPS; k++) {
    let z = 1.0 - (f32(k) + 0.5) * step;
    // Seen from above, the depth into the view is down through the ball and the top of the frame is away to the back.
    var p = vec3f(xy, z);
    if (bake.above == 1u) {
      p = vec3f(xy.x, z, -xy.y);
    }
    let g = gas(p, s);
    if (g.x <= 0.0) {
      continue;
    }
    // Hot gas is thin and bright; cold it is soot that hides what is behind it.
    let hides = 1.0 - exp(-g.x * THICK * mix(1.0, 0.45, g.y) * step);
    let part = through * hides;
    light += part * g.y * g.y * 1.6;
    height += part * z;
    let q = p / radius(s);
    let going = p * outward + (roll(q) * rolling(s) + eddies(q) * bake.turn.z) * turned;
    motion += part * select(going.xy, vec2f(going.x, -going.z), bake.above == 1u);
    through *= 1.0 - hides;
    if (through < 0.01) {
      break;
    }
  }
  let cover = 1.0 - through;
  // Nothing reaches the frame's edge, where the billboard would cut it off straight.
  let rim = 1.0 - smoothstep(0.86, 0.99, length(xy));
  let weight = max(cover, 1e-4);
  textureStore(seen, id.xy, id.z, vec4f(min(light, 1.0) * rim, height / weight, cover * rim, 0.0));
  textureStore(moved, id.xy, id.z, vec4f(motion / weight, 0.0, 0.0));
}
`

/**
 * The second pass: the frames as they are kept. The surface's height becomes the way it faces, for the
 * sun to light, and how deep in a crease it lies, for the shade there.
 */
export const FLIPBOOK_FINISH_WGSL = /* wgsl */ `
struct Bake {
  base: u32,
  count: u32,
  frames: u32,
  size: u32,
  first: u32,
  stride: u32,
}

@group(0) @binding(0) var<uniform> bake: Bake;
@group(0) @binding(1) var seen: texture_2d_array<f32>;
@group(0) @binding(2) var moved: texture_2d_array<f32>;
// The fire's light, how open to the sky the surface is (0 in a crease, 1 on a swelling), its height toward the eye, what it hides.
@group(0) @binding(3) var colour: texture_storage_2d_array<rgba8unorm, write>;
// The motion to the next frame, in FLIPBOOK_MOTION of the frame's width, and the way the surface faces across the frame.
@group(0) @binding(4) var motion: texture_storage_2d_array<rgba8snorm, write>;

const MOTION = ${FLIPBOOK_MOTION};

// The surface's height at a texel, where there is one: where there is nothing it lies far back, so the
// edge of the ball faces outward.
fn heightAt(at: vec2i, layer: i32) -> f32 {
  let top = i32(bake.size) - 1;
  let t = textureLoad(seen, clamp(at, vec2i(0), vec2i(top)), layer, 0);
  return mix(-0.6, t.y, smoothstep(0.0, 0.5, t.z));
}

@compute @workgroup_size(8, 8, 1)
fn finish(@builtin(global_invocation_id) id: vec3u) {
  if (id.x >= bake.size || id.y >= bake.size || id.z >= bake.count) {
    return;
  }
  let at = vec2i(id.xy);
  let layer = i32(id.z);
  let t = textureLoad(seen, at, layer, 0);
  let m = textureLoad(moved, at, layer, 0).xy;
  let h = heightAt(at, layer);
  // The slope over two texels either way, in the volume's units: a texel is 2 / size of them.
  let span = 8.0 / f32(bake.size);
  let slope = vec2f(
    heightAt(at + vec2i(2, 0), layer) - heightAt(at - vec2i(2, 0), layer),
    heightAt(at + vec2i(0, 2), layer) - heightAt(at - vec2i(0, 2), layer)) / span;
  let normal = normalize(vec3f(-slope, 1.0));
  // A crease lies lower than what is round it.
  var around = 0.0;
  for (var k = 0; k < 8; k++) {
    let a = f32(k) * 0.7853982;
    around += heightAt(at + vec2i(round(vec2f(cos(a), sin(a)) * 5.0)), layer);
  }
  let open = clamp(0.6 + (h - around / 8.0) * 5.0, 0.0, 1.0);
  let to = bake.base + id.z * bake.stride;
  textureStore(colour, at, to, vec4f(t.x, open, clamp(t.y * 0.5 + 0.5, 0.0, 1.0), t.z));
  // From the volume's units (2 across the frame) to shares of the frame's width.
  textureStore(motion, at, to, vec4f(clamp(m * 0.5 / MOTION, vec2f(-1.0), vec2f(1.0)), normal.xy));
}
`

/** Halves every frame of one size into the next smaller. */
export function flipbookShrinkWgsl(format: 'rgba8unorm' | 'rgba8snorm') {
  return /* wgsl */ `
@group(0) @binding(0) var larger: texture_2d_array<f32>;
@group(0) @binding(1) var smaller: texture_storage_2d_array<${format}, write>;

@compute @workgroup_size(8, 8, 1)
fn shrink(@builtin(global_invocation_id) id: vec3u) {
  let size = textureDimensions(smaller);
  if (id.x >= size.x || id.y >= size.y || id.z >= textureNumLayers(smaller)) {
    return;
  }
  let at = vec2i(id.xy) * 2;
  let layer = i32(id.z);
  let sum = textureLoad(larger, at, layer, 0) + textureLoad(larger, at + vec2i(1, 0), layer, 0)
    + textureLoad(larger, at + vec2i(0, 1), layer, 0) + textureLoad(larger, at + vec2i(1, 1), layer, 0);
  textureStore(smaller, id.xy, layer, sum * 0.25);
}
`
}

/**
 * The air's swirls, for bending a particle's frames (`particles.wgsl.ts`): `size` texels square, each
 * two flows across the picture (x, y and x, y again, -127 to 127), and it repeats without a seam. Each
 * flow is the curl of a field of smooth hills, so it turns round them and squeezes nothing: a picture
 * pushed along it is swirled, not pinched. The two flows are unlike each other, and a particle turns
 * slowly from one to the other, so its swirls change where they stand and do not slide across it.
 */
export function swirlTexels(size: number): Int8Array<ArrayBuffer> {
  // A hill's height at each point of a lattice that repeats every `period` points.
  const hash = (x: number, y: number, seed: number) => {
    let h = Math.imul(x, 0x8da6b343) ^ Math.imul(y, 0xd8163841) ^ Math.imul(seed, 0xcb1ab31f)
    h = Math.imul(h ^ (h >>> 13), 0x5bd1e995)
    return ((h ^ (h >>> 15)) >>> 0) / 4294967295 * 2 - 1
  }
  const hills = (u: number, v: number, period: number, seed: number) => {
    const x = u * period, y = v * period
    const i = Math.floor(x), j = Math.floor(y)
    const smooth = (f: number) => f * f * f * (f * (f * 6 - 15) + 10)
    const a = smooth(x - i), b = smooth(y - j)
    const at = (p: number, q: number) => hash(((p % period) + period) % period, ((q % period) + period) % period, seed)
    return (at(i, j) * (1 - a) + at(i + 1, j) * a) * (1 - b) + (at(i, j + 1) * (1 - a) + at(i + 1, j + 1) * a) * b
  }
  // Four hills across and eight smaller ones over them.
  const height = (u: number, v: number, seed: number) => hills(u, v, 4, seed) + hills(u, v, 8, seed + 17) * 0.35
  const flows = new Float32Array(size * size * 4)
  let most = 0
  const step = 0.5 / size
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      const u = (x + 0.5) / size, v = (y + 0.5) / size
      for (let flow = 0; flow < 2; flow++) {
        const seed = 1 + flow * 101
        const o = (y * size + x) * 4 + flow * 2
        flows[o] = height(u, v + step, seed) - height(u, v - step, seed)
        flows[o + 1] = height(u - step, v, seed) - height(u + step, v, seed)
        most = Math.max(most, Math.hypot(flows[o]!, flows[o + 1]!))
      }
    }
  }
  const texels = new Int8Array(flows.length)
  flows.forEach((n, i) => (texels[i] = Math.round((n / most) * 127)))
  return texels
}
