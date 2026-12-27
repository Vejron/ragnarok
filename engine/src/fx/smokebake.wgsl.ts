import { FLIPBOOK_NOISE_WGSL, FLIPBOOK_SIZE } from './flipbook.wgsl'

/** Cells across the box of air the smoke's book is made in, for the air's flow: the box is the frame's volume, 2 units across. */
export const SMOKE_GRID = 64
/**
 * Cells across the same box for the smoke and its heat, which are kept twice as finely as the flow that
 * carries them: carrying smooths what is carried, by a cell's width or so over the book, and the
 * smoke's edges and threads are what is seen.
 */
export const SMOKE_FINE = 128
/** Steps the air is moved on between two frames of the book. Even, so the smoke is back in the first of its two textures at each frame. */
export const SMOKE_STEPS = 6
/** Rounds of the pressure's solving in each step. Odd, so the pressure ends in the first of its two textures. */
export const SMOKE_SOLVES = 19
/** Frames' worth of steps before the book's first frame, for the cloud to be moving in it. */
export const SMOKE_LEAD = 2

/**
 * What every pass of the smoke's bake knows. Speeds are in the flow's cells a step. `flow` is the air's
 * speed at each of its cells, and `stuff` the smoke (0 to about 1) and the heat (the same) at each of theirs.
 */
const COMMON = /* wgsl */ `
const N = ${SMOKE_GRID};
const FINE = ${SMOKE_FINE};

struct Sim {
  // How far through the book this frame is, 0 to 1, and the steps between two frames.
  progress: f32,
  steps: f32,
  pad0: f32,
  pad1: f32,
}

fn within(at: vec3i) -> bool {
  return all(at >= vec3i(0)) && all(at < vec3i(N));
}

fn held(at: vec3i) -> vec3i {
  return clamp(at, vec3i(0), vec3i(N - 1));
}
`

/**
 * The speed the box follows the cloud at, cells a step: the cloud climbs, and the box climbs with it so
 * that it stays in the frame. From where the smoke's weight lies (`weight`: its sum, and its sums times
 * x and times y, as `SMOKE_WEIGH_WGSL` counts them), toward the frame's middle across and a little
 * above it upward, as the tail hangs under.
 */
const FOLLOW = /* wgsl */ `
// The share of the way to its place the cloud is brought in one frame of the book, and the fastest the box moves, cells a step.
const FOLLOW = 0.6;
const FOLLOW_MOST = 1.5;

fn following() -> vec3f {
  let mass = f32(weight[0]);
  if (mass < 1.0) {
    return vec3f(0.0);
  }
  let centre = vec2f(f32(weight[1]), f32(weight[2])) / mass + 0.5;
  let off = centre - vec2f(0.5, 0.54) * f32(N);
  return vec3f(clamp(off * FOLLOW / sim.steps, vec2f(-FOLLOW_MOST), vec2f(FOLLOW_MOST)), 0.0);
}
`

/**
 * The cloud the smoke's book begins with: a ball of hot smoke with billows on it, hotter in some of
 * them than in others, and a thinner, cooler tail under it.
 */
const CLOUD = /* wgsl */ `
${FLIPBOOK_NOISE_WGSL}

// The smoke and the heat at \`p\`, in the volume's units: -1 to 1, y up.
fn cloud(p: vec3f) -> vec2f {
  // The head, 0.5 units in radius and a little above the middle.
  let q = p - vec3f(0.0, 0.1, 0.0);
  let n = billows(p * 2.3 + vec3f(3.1, 7.7, 1.9));
  let head = smoothstep(0.0, 0.4, 1.0 - length(q) / 0.5 + (n - 0.35) * 1.0);
  // The tail: a column under the head, narrowing downward and gone 0.8 units under its middle.
  let down = clamp(-q.y / 0.8, 0.0, 1.0);
  let across = length(q.xz + vec2f(noise(p * 1.9 + vec3f(4.4, 0.3, 2.2)), noise(p * 1.9 + vec3f(7.1, 5.5, 0.6))) * 0.12);
  let tail = smoothstep(0.0, 0.5, 1.0 - across / mix(0.3, 0.14, down) + (n - 0.35) * 0.9) * (1.0 - smoothstep(0.6, 1.0, down)) * step(q.y, 0.0);
  let smoke = max(head, tail * 0.75);
  // Each billow has its own heat, so they climb at their own speeds and the cloud is torn into lumps. The tail has cooled.
  let lumps = billows(p * 3.1 + vec3f(9.4, 2.2, 5.1));
  return vec2f(smoke, max(head * (0.45 + 1.5 * lumps), tail * 0.2));
}
`

/** The smoke and heat of the cloud the book begins with, in still air. */
export const SMOKE_SEED_WGSL = /* wgsl */ `
${COMMON}
@group(0) @binding(0) var stuffOut: texture_storage_3d<rgba16float, write>;

${CLOUD}

@compute @workgroup_size(4, 4, 4)
fn seed(@builtin(global_invocation_id) id: vec3u) {
  let p = (vec3f(id) + 0.5) / f32(FINE) * 2.0 - 1.0;
  textureStore(stuffOut, id, vec4f(cloud(p), 0.0, 0.0));
}
`

/** The air of that cloud: already stirring. The first step makes of this a flow that squeezes nothing. */
export const SMOKE_STIR_WGSL = /* wgsl */ `
${COMMON}
@group(0) @binding(0) var flowOut: texture_storage_3d<rgba16float, write>;

${CLOUD}

@compute @workgroup_size(4, 4, 4)
fn stir(@builtin(global_invocation_id) id: vec3u) {
  let p = (vec3f(id) + 0.5) / f32(N) * 2.0 - 1.0;
  let eddies = vec3f(noise(p * 2.6 + vec3f(5.2, 1.3, 8.1)), noise(p * 2.6 + vec3f(1.7, 9.2, 3.4)), noise(p * 2.6 + vec3f(8.3, 2.8, 6.6)));
  textureStore(flowOut, id, vec4f(eddies * 0.5 * cloud(p).x, 0.0));
}
`

/** Where the smoke's weight lies: its sum over the box and its sums times x and times y, in 64ths. */
export const SMOKE_WEIGH_WGSL = /* wgsl */ `
${COMMON}
@group(0) @binding(0) var stuff: texture_3d<f32>;
@group(0) @binding(1) var smoothly: sampler;
@group(0) @binding(2) var<storage, read_write> weight: array<atomic<u32>, 4>;

@compute @workgroup_size(4, 4, 4)
fn weigh(@builtin(global_invocation_id) id: vec3u) {
  // Counted over the flow's cells: at the middle of one, the smoke read smoothly is the mean of its eight cells there.
  let m = u32(clamp(textureSampleLevel(stuff, smoothly, (vec3f(id) + 0.5) / f32(N), 0.0).x, 0.0, 2.0) * 64.0);
  if (m == 0u) {
    return;
  }
  atomicAdd(&weight[0], m);
  atomicAdd(&weight[1], m * id.x);
  atomicAdd(&weight[2], m * id.y);
}
`

/** The air's spin at each cell (the curl of its flow), and how strong it is. */
export const SMOKE_SPIN_WGSL = /* wgsl */ `
${COMMON}
@group(0) @binding(0) var flow: texture_3d<f32>;
@group(0) @binding(1) var spinOut: texture_storage_3d<rgba16float, write>;

fn at(c: vec3i) -> vec3f {
  return textureLoad(flow, held(c), 0).xyz;
}

@compute @workgroup_size(4, 4, 4)
fn spin(@builtin(global_invocation_id) id: vec3u) {
  let c = vec3i(id);
  let dx = at(c + vec3i(1, 0, 0)) - at(c - vec3i(1, 0, 0));
  let dy = at(c + vec3i(0, 1, 0)) - at(c - vec3i(0, 1, 0));
  let dz = at(c + vec3i(0, 0, 1)) - at(c - vec3i(0, 0, 1));
  let w = 0.5 * vec3f(dy.z - dz.y, dz.x - dx.z, dx.y - dy.x);
  textureStore(spinOut, id, vec4f(w, length(w)));
}
`

/**
 * A step of the air's flow: each cell takes the flow of the air that is carried to it, and then heat
 * lifts it, the weight of its smoke sinks it, and its eddies are spun up again where the carrying has
 * smoothed them away.
 */
export const SMOKE_CARRY_WGSL = /* wgsl */ `
${COMMON}
@group(0) @binding(0) var<uniform> sim: Sim;
@group(0) @binding(1) var flow: texture_3d<f32>;
@group(0) @binding(2) var stuff: texture_3d<f32>;
@group(0) @binding(3) var spun: texture_3d<f32>;
@group(0) @binding(4) var smoothly: sampler;
@group(0) @binding(5) var flowOut: texture_storage_3d<rgba16float, write>;
@group(0) @binding(6) var<storage, read> weight: array<u32, 4>;

${FOLLOW}

// What a unit of heat adds to the air's climb in a step, and a unit of smoke takes from it, cells a step.
const LIFT = 0.035;
const WEIGH = 0.003;
// The share of its speed the air keeps through a step.
const DRAG = 0.998;
// How hard the eddies are spun up again: cells a step, for each unit of spin.
const SPIN_UP = 0.3;
fn strength(c: vec3i) -> f32 {
  return textureLoad(spun, held(c), 0).w;
}

@compute @workgroup_size(4, 4, 4)
fn carry(@builtin(global_invocation_id) id: vec3u) {
  let c = vec3i(id);
  let v = textureLoad(flow, c, 0).xyz;
  // Where the air now here was a step ago, in the box that climbs with the cloud. Air from outside the box is still and clear.
  let source = vec3f(id) + 0.5 - (v - following());
  var speed = vec3f(0.0);
  if (all(source > vec3f(0.0)) && all(source < vec3f(f32(N)))) {
    speed = textureSampleLevel(flow, smoothly, source / f32(N), 0.0).xyz;
  }
  // The smoke and heat here: the mean of this cell's eight of theirs.
  let s = textureSampleLevel(stuff, smoothly, (vec3f(id) + 0.5) / f32(N), 0.0).xy;
  // The eddies spun up: a push round each place of strong spin, toward what turns it faster.
  let w = textureLoad(spun, c, 0);
  let toward = vec3f(
    strength(c + vec3i(1, 0, 0)) - strength(c - vec3i(1, 0, 0)),
    strength(c + vec3i(0, 1, 0)) - strength(c - vec3i(0, 1, 0)),
    strength(c + vec3i(0, 0, 1)) - strength(c - vec3i(0, 0, 1)));
  let steep = length(toward);
  if (steep > 1e-5) {
    speed += SPIN_UP * cross(toward / steep, w.xyz);
  }
  speed.y += LIFT * s.y - WEIGH * s.x;
  speed *= DRAG;
  textureStore(flowOut, id, vec4f(speed, 0.0));
}
`

/**
 * A step of the smoke and its heat: each of their cells takes those of the air that the flow carries
 * to it. The heat cools and the smoke thins, to wisps by the end of the book.
 */
export const SMOKE_DRIFT_WGSL = /* wgsl */ `
${COMMON}
@group(0) @binding(0) var<uniform> sim: Sim;
@group(0) @binding(1) var flow: texture_3d<f32>;
@group(0) @binding(2) var stuff: texture_3d<f32>;
@group(0) @binding(3) var smoothly: sampler;
@group(0) @binding(4) var stuffOut: texture_storage_3d<rgba16float, write>;
@group(0) @binding(5) var<storage, read> weight: array<u32, 4>;

${FOLLOW}

// The share of its heat the air keeps through a step.
const COOL = 0.993;
// The share of its smoke the air keeps through a step, and what it loses besides by the book's end,
// which takes the thin places first and leaves wisps.
const KEEP = 0.9985;
const THIN = 0.0035;

@compute @workgroup_size(4, 4, 4)
fn drift(@builtin(global_invocation_id) id: vec3u) {
  // This cell's place in the box, 0 to 1, and where the air now here was a step ago. Air from outside the box is clear.
  let here = (vec3f(id) + 0.5) / f32(FINE);
  let source = here - (textureSampleLevel(flow, smoothly, here, 0.0).xyz - following()) / f32(N);
  var s = vec2f(0.0);
  if (all(source > vec3f(0.0)) && all(source < vec3f(1.0))) {
    s = textureSampleLevel(stuff, smoothly, source, 0.0).xy;
  }
  let late = smoothstep(0.55, 1.0, sim.progress);
  textureStore(stuffOut, id, vec4f(max(s.x * KEEP - THIN * late, 0.0), s.y * COOL, 0.0, 0.0));
}
`

/**
 * How much more air leaves each cell than enters it, beside the pressure of the step before, which is
 * where the solving of this step's begins.
 */
export const SMOKE_SPREAD_WGSL = /* wgsl */ `
${COMMON}
@group(0) @binding(0) var flow: texture_3d<f32>;
@group(0) @binding(1) var pressure: texture_3d<f32>;
@group(0) @binding(2) var pressureOut: texture_storage_3d<rgba16float, write>;

fn at(c: vec3i) -> vec3f {
  return textureLoad(flow, held(c), 0).xyz;
}

@compute @workgroup_size(4, 4, 4)
fn spread(@builtin(global_invocation_id) id: vec3u) {
  let c = vec3i(id);
  let out = 0.5 * (at(c + vec3i(1, 0, 0)).x - at(c - vec3i(1, 0, 0)).x
    + at(c + vec3i(0, 1, 0)).y - at(c - vec3i(0, 1, 0)).y
    + at(c + vec3i(0, 0, 1)).z - at(c - vec3i(0, 0, 1)).z);
  textureStore(pressureOut, id, vec4f(textureLoad(pressure, c, 0).x, out, 0.0, 0.0));
}
`

/** A round of the pressure's solving (Jacobi): each cell's from its six neighbours'. Outside the box the pressure is nothing, so air passes its walls freely. */
export const SMOKE_SOLVE_WGSL = /* wgsl */ `
${COMMON}
@group(0) @binding(0) var pressure: texture_3d<f32>;
@group(0) @binding(1) var pressureOut: texture_storage_3d<rgba16float, write>;

fn at(c: vec3i) -> f32 {
  if (!within(c)) {
    return 0.0;
  }
  return textureLoad(pressure, c, 0).x;
}

@compute @workgroup_size(4, 4, 4)
fn solve(@builtin(global_invocation_id) id: vec3u) {
  let c = vec3i(id);
  let out = textureLoad(pressure, c, 0).y;
  let sum = at(c + vec3i(1, 0, 0)) + at(c - vec3i(1, 0, 0)) + at(c + vec3i(0, 1, 0)) + at(c - vec3i(0, 1, 0)) + at(c + vec3i(0, 0, 1)) + at(c - vec3i(0, 0, 1));
  textureStore(pressureOut, id, vec4f((sum - out) / 6.0, out, 0.0, 0.0));
}
`

/** The end of a step: the pressure pushes the flow until no cell gains or loses air. */
export const SMOKE_PUSH_WGSL = /* wgsl */ `
${COMMON}
@group(0) @binding(0) var flow: texture_3d<f32>;
@group(0) @binding(1) var pressure: texture_3d<f32>;
@group(0) @binding(2) var flowOut: texture_storage_3d<rgba16float, write>;

fn at(c: vec3i) -> f32 {
  if (!within(c)) {
    return 0.0;
  }
  return textureLoad(pressure, c, 0).x;
}

@compute @workgroup_size(4, 4, 4)
fn push(@builtin(global_invocation_id) id: vec3u) {
  let c = vec3i(id);
  let slope = 0.5 * vec3f(
    at(c + vec3i(1, 0, 0)) - at(c - vec3i(1, 0, 0)),
    at(c + vec3i(0, 1, 0)) - at(c - vec3i(0, 1, 0)),
    at(c + vec3i(0, 0, 1)) - at(c - vec3i(0, 0, 1)));
  textureStore(flowOut, id, vec4f(textureLoad(flow, c, 0).xyz - slope, 0.0));
}
`

/**
 * A frame of each of the smoke's books from the air as it stands: the box seen from the side and marched
 * through from the front, as the blast's formula is (`FLIPBOOK_MARCH_WGSL`), and written as that writes,
 * into the first of the batch's frames; and seen from straight above, into the second. The motion is the air's own, less the box's climb.
 */
export const SMOKE_MARCH_WGSL = /* wgsl */ `
${COMMON}
@group(0) @binding(0) var<uniform> sim: Sim;
@group(0) @binding(1) var stuff: texture_3d<f32>;
@group(0) @binding(2) var flow: texture_3d<f32>;
@group(0) @binding(3) var smoothly: sampler;
@group(0) @binding(4) var seen: texture_storage_2d_array<rgba16float, write>;
@group(0) @binding(5) var moved: texture_storage_2d_array<rgba16float, write>;
@group(0) @binding(6) var<storage, read> weight: array<u32, 4>;

${FOLLOW}

// Texels across a frame, and steps through the box, front to back.
const SIZE = ${FLIPBOOK_SIZE}u;
const STEPS = 96;
// How much a unit of smoke a unit deep hides.
const THICK = 9.0;

@compute @workgroup_size(8, 8, 1)
fn march(@builtin(global_invocation_id) id: vec3u) {
  if (id.x >= SIZE || id.y >= SIZE) {
    return;
  }
  let xy = (vec2f(id.xy) + 0.5) / f32(SIZE) * 2.0 - 1.0;
  // From above, the depth into the view is down through the box and the top of the frame is away to the back.
  let above = id.z == 1u;
  let follow = following();
  let step = 2.0 / f32(STEPS);
  var through = 1.0;
  var height = 0.0;
  var motion = vec2f(0.0);
  for (var k = 0; k < STEPS; k++) {
    let z = 1.0 - (f32(k) + 0.5) * step;
    let uvw = select(vec3f(xy, z), vec3f(xy.x, z, -xy.y), above) * 0.5 + 0.5;
    let smoke = textureSampleLevel(stuff, smoothly, uvw, 0.0).x;
    if (smoke <= 0.003) {
      continue;
    }
    let hides = 1.0 - exp(-smoke * THICK * step);
    let part = through * hides;
    height += part * z;
    let going = textureSampleLevel(flow, smoothly, uvw, 0.0).xyz - follow;
    motion += part * select(going.xy, vec2f(going.x, -going.z), above);
    through *= 1.0 - hides;
    if (through < 0.01) {
      break;
    }
  }
  let cover = 1.0 - through;
  // Nothing reaches the frame's edge, where the billboard would cut it off straight.
  let rim = 1.0 - smoothstep(0.86, 0.99, length(xy));
  let part = max(cover, 1e-4);
  // From cells a step to the volume's units a frame.
  let scale = sim.steps * 2.0 / f32(N);
  textureStore(seen, id.xy, id.z, vec4f(0.0, height / part, cover * rim, 0.0));
  textureStore(moved, id.xy, id.z, vec4f(motion / part * scale, 0.0, 0.0));
}
`
