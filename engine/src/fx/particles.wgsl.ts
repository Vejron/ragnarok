import { COMMON_WGSL } from '../materials/common.wgsl'
import { LIGHT_CELL_MAX, LIGHT_GRID } from '../scene/lightgrid'
import { BOUNDS_UNIT } from './effect'
import { BOOKS, FLIPBOOK_MOTION, FLIPBOOK_SIZE, FLIPBOOK_WARP } from './flipbook.wgsl'

/** Per-particle state, shared by the compute and render shaders. */
const PARTICLE_STRUCT = /* wgsl */ `
struct Particle {
  // xyz position, w age in seconds.
  posAge: vec4f,
  // xyz velocity, w lifetime in seconds.
  velLife: vec4f,
  // linear rgb, opacity at birth.
  color: vec4f,
  // size at birth, size at death, gravity, drag.
  size: vec4f,
  // alive (0 or 1), flags (PF_*), spin in radians per second (f32 bits), rotation at birth (f32 bits).
  state: vec4u,
  // linear rgb at death, unused.
  colorEnd: vec4f,
  // stretch (metres of length per m/s of speed), HDR glow multiplier, turbulence (m/s of swirl), the share of the wind that carries it.
  look: vec4f,
  // The light the frame's point lights throw on it (linear rgb), unused.
  lit: vec4f,
}

const PF_BOUNCE = 1u;
const PF_ADDITIVE = 2u;
const PF_NO_FOG = 4u;
const PF_PUFF = 8u;
const PF_DROP = 16u;
const PF_GLARE = 32u;
const PF_HOLD = 64u;
const PF_SCATTER = 128u;
const PF_EMISSIVE = 256u;
// It plays a book of frames: the one whose number is in the bits from BOOK_BITS up.
const PF_BOOK = 512u;
// Its book's top points along the way in the top sixteen bits of its flags (\`axisOf\`) and not up the screen.
const PF_AXIS = 1024u;
// A spark: a line of light as thin as it is (but never under a pixel), drawn out behind it by how far
// it crosses the view in a shutter's time.
const PF_SPARK = 2048u;
const BOOK_BITS = 12u;

// The number of the book of frames a particle with these flags plays.
fn bookOf(flags: u32) -> u32 {
  return (flags >> BOOK_BITS) & 7u;
}
`

/**
 * Emission and simulation. Emit commands are expanded one thread per new particle: each finds its
 * command by binary search over the commands' first-particle offsets, pops a free slot off the dead
 * stack and rolls its own random values from the command's seed. Simulation is one thread per slot:
 * live particles integrate and are appended to their blend class's draw list; expired ones are pushed
 * back onto the dead stack.
 */
export const PARTICLE_COMPUTE_WGSL = /* wgsl */ `
${PARTICLE_STRUCT}

struct Command {
  // position, random radius around it.
  a: vec4f,
  // velocity, random-direction speed up to w.
  b: vec4f,
  // per-axis velocity jitter (±), drag.
  c: vec4f,
  // life min, life max, size at birth, size at death.
  d: vec4f,
  // size scale min, size scale max, opacity, gravity.
  e: vec4f,
  // count, first particle index, seed, flags.
  f: vec4u,
  // rgb, and the share of the wind that carries it.
  colorA: vec4f,
  colorB: vec4f,
  // colour at death, HDR glow multiplier.
  g: vec4f,
  // spin min, spin max (radians per second), stretch, turbulence (m/s).
  h: vec4f,
}

struct Sim {
  dt: f32,
  commandCount: u32,
  spawnCount: u32,
  capacity: u32,
  // ground origin x, origin z, cell size, on (0 or 1).
  ground: vec4f,
  // The wind (m/s), and the seconds simulated so far.
  wind: vec4f,
  // The light grid's corner (world x, z), 1 / its cell size, the number of lights listed.
  lights: vec4f,
  // The view and projection the frame is drawn with.
  viewProj: mat4x4f,
  // 1 when the part of the screen the particles touch is wanted (\`Counters\`), three unused.
  bounds: vec4f,
}

struct Counters {
  dead: atomic<i32>,
  // The part of the screen the live particles' billboards can touch this frame (\`Effect.bounds\`): the
  // least x and y and the greatest, in BOUNDS_UNITs of the screen's -1 to 1.
  lowX: atomic<i32>,
  lowY: atomic<i32>,
  highX: atomic<i32>,
  highY: atomic<i32>,
}

@group(0) @binding(0) var<uniform> sim: Sim;
@group(0) @binding(1) var<storage, read_write> particles: array<Particle>;
@group(0) @binding(2) var<storage, read_write> deadList: array<u32>;
@group(0) @binding(3) var<storage, read_write> counters: Counters;
@group(0) @binding(4) var<storage, read_write> args: array<atomic<u32>, 8>;
@group(0) @binding(5) var<storage, read_write> alive: array<u32>;
@group(0) @binding(6) var<storage, read> commands: array<Command>;
@group(0) @binding(7) var groundHeights: texture_2d<f32>;
// The frame's point lights and their grid over the ground (scene/lightgrid.ts), as the scene shaders read them.
@group(0) @binding(8) var<storage, read> lightRecords: array<vec4f>;
@group(0) @binding(9) var<storage, read> lightCells: array<u32>;

// A bit for each book of frames that has a top and stands on its foot; the others are turned any way.
const UPRIGHT = ${BOOKS.reduce((bits, book, k) => bits | (book.upright ? 1 << k : 0), 0)}u;
const LIGHT_GRID = ${LIGHT_GRID}i;
const LIGHT_CELL_MAX = ${LIGHT_CELL_MAX}u;

fn pcg(v: u32) -> u32 {
  let state = v * 747796405u + 2891336453u;
  let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
  return (word >> 22u) ^ word;
}

fn random(seed: u32, k: u32, n: u32) -> f32 {
  return f32(pcg(seed ^ pcg(k * 7919u + n * 104729u))) / 4294967295.0;
}

fn unitVector(seed: u32, k: u32, n: u32) -> vec3f {
  let z = random(seed, k, n) * 2.0 - 1.0;
  let a = random(seed, k, n + 1u) * 6.2831853;
  let r = sqrt(max(0.0, 1.0 - z * z));
  return vec3f(r * cos(a), z, r * sin(a));
}

@compute @workgroup_size(64)
fn emit(@builtin(global_invocation_id) id: vec3u) {
  let i = id.x;
  if (i >= sim.spawnCount) {
    return;
  }
  var lo = 0u;
  var hi = sim.commandCount - 1u;
  while (lo < hi) {
    let mid = (lo + hi + 1u) / 2u;
    if (commands[mid].f.y <= i) {
      lo = mid;
    } else {
      hi = mid - 1u;
    }
  }
  let c = commands[lo];
  let k = i - c.f.y;
  let top = atomicSub(&counters.dead, 1);
  if (top <= 0) {
    // Pool full: this particle is dropped.
    atomicAdd(&counters.dead, 1);
    return;
  }
  let slot = deadList[u32(top - 1)];
  let seed = c.f.z;
  let radius = c.a.w * pow(random(seed, k, 0u), 1.0 / 3.0);
  let position = c.a.xyz + unitVector(seed, k, 1u) * radius;
  let jitter = (vec3f(random(seed, k, 3u), random(seed, k, 4u), random(seed, k, 5u)) * 2.0 - 1.0) * c.c.xyz;
  let velocity = c.b.xyz + jitter + unitVector(seed, k, 6u) * c.b.w * random(seed, k, 8u);
  let life = mix(c.d.x, c.d.y, random(seed, k, 9u));
  let scale = mix(c.e.x, c.e.y, random(seed, k, 10u));
  let color = mix(c.colorA.rgb, c.colorB.rgb, random(seed, k, 11u));
  var p: Particle;
  p.posAge = vec4f(position, 0.0);
  p.velLife = vec4f(velocity, max(life, 0.001));
  p.color = vec4f(color, c.e.z);
  p.size = vec4f(c.d.z * scale, c.d.w * scale, c.e.w, c.c.w);
  let spin = mix(c.h.x, c.h.y, random(seed, k, 12u));
  var rotation = random(seed, k, 13u) * 6.2831853;
  if ((c.f.w & PF_BOOK) != 0u && ((UPRIGHT >> bookOf(c.f.w)) & 1u) != 0u) {
    // The book has a top, where its fire rolls over, and stands on its foot: it leans, by up to a third of a radian.
    rotation = (rotation / 6.2831853 - 0.5) * 0.7;
  }
  p.state = vec4u(1u, c.f.w, bitcast<u32>(spin), bitcast<u32>(rotation));
  p.colorEnd = vec4f(c.g.rgb, 0.0);
  p.look = vec4f(c.h.z, c.g.w, c.h.w, c.colorA.w);
  p.lit = vec4f(0.0);
  particles[slot] = p;
}

fn groundHeight(x: f32, z: f32) -> f32 {
  if (sim.ground.w == 0.0) {
    return -1e9;
  }
  let size = vec2f(textureDimensions(groundHeights));
  let g = (vec2f(x, z) - sim.ground.xy) / sim.ground.z;
  if (any(g < vec2f(0.0)) || any(g > size - 1.0)) {
    return -1e9;
  }
  let i = vec2u(floor(g));
  let f = fract(g);
  let j = min(i + 1u, vec2u(size - 1.0));
  let h00 = textureLoad(groundHeights, i, 0).r;
  let h10 = textureLoad(groundHeights, vec2u(j.x, i.y), 0).r;
  let h01 = textureLoad(groundHeights, vec2u(i.x, j.y), 0).r;
  let h11 = textureLoad(groundHeights, j, 0).r;
  return mix(mix(h00, h10, f.x), mix(h01, h11, f.x), f.y);
}

// The air's own churning at a point, a unit or so in size: two sizes of eddy, each a flow with no
// divergence (so smoke carried by it rolls and folds without bunching up), drifting as time passes.
fn swirl(p: vec3f, time: f32) -> vec3f {
  let a = p * 1.7 + vec3f(0.31, 0.47, 0.23) * time;
  let b = p * 4.3 + vec3f(0.9, 1.3, 0.7) * time;
  // Each part is free of its own axis, which is what keeps the flow from gathering or thinning.
  return vec3f(sin(a.z) + cos(a.y), sin(a.x) + cos(a.z), sin(a.y) + cos(a.x)) * 0.5
    + vec3f(cos(b.z) - sin(b.y), cos(b.x) - sin(b.z), cos(b.y) - sin(b.x)) * 0.25;
}

// The light the frame's point and spot lights throw on smoke at \`world\`: all of each, as smoke
// scatters light from any side.
fn lightAt(world: vec3f) -> vec3f {
  if (sim.lights.w < 0.5) {
    return vec3f(0.0);
  }
  let cell = vec2i(floor((world.xz - sim.lights.xy) * sim.lights.z));
  if (any(cell < vec2i(0)) || any(cell >= vec2i(LIGHT_GRID))) {
    return vec3f(0.0);
  }
  let packed = lightCells[u32(cell.y * LIGHT_GRID + cell.x)];
  let first = u32(LIGHT_GRID * LIGHT_GRID) + (packed >> 8u);
  let count = min(packed & 0xffu, LIGHT_CELL_MAX);
  var sum = vec3f(0.0);
  for (var k = 0u; k < count; k++) {
    let i = lightCells[first + k] * 3u;
    let at = lightRecords[i];
    let to = at.xyz - world;
    let d = length(to);
    if (d < at.w) {
      let color = lightRecords[i + 1u];
      let spot = lightRecords[i + 2u];
      let fall = 1.0 - d / at.w;
      let cone = smoothstep(color.w, spot.w, dot(-to / max(d, 1e-3), spot.xyz));
      sum += color.rgb * fall * fall * cone;
    }
  }
  return sum;
}

const BOUNDS_UNIT = ${BOUNDS_UNIT}.0;
// How many times wider than it is a far drop is drawn at most (the render shader's DROP_WIDEN).
const BOUNDS_DROP = 8.0;

// Widens the pool's bounds on the screen to take in a particle at \`pos\` moving at \`speed\` m/s: the
// square its billboard is drawn in at its largest, whichever way it is turned, and the length it is
// drawn out to. Never too small, and the whole screen for one the eye is inside of.
fn bound(pos: vec3f, speed: f32, p: Particle) {
  var r = max(p.size.x, p.size.y) * 0.71 + p.look.x * speed * 0.5;
  if ((p.state.y & PF_DROP) != 0u) {
    r *= BOUNDS_DROP;
  }
  let m = sim.viewProj;
  let c = m * vec4f(pos, 1.0);
  // The nearest and the farthest of it into the view. Wholly behind the eye, it touches nothing.
  let near = c.w - r;
  let far = c.w + r;
  if (far <= 0.01) {
    return;
  }
  var low = vec2f(-1.0);
  var high = vec2f(1.0);
  if (near > 0.01) {
    // How far a metre across the view moves a point before the divide, each way.
    let reach = vec2f(length(vec3f(m[0].x, m[1].x, m[2].x)), length(vec3f(m[0].y, m[1].y, m[2].y))) * r;
    let a = c.xy - reach;
    let b = c.xy + reach;
    low = min(a / near, a / far);
    high = max(b / near, b / far);
    if (any(low > vec2f(1.0)) || any(high < vec2f(-1.0))) {
      return;
    }
    low = max(low, vec2f(-1.0));
    high = min(high, vec2f(1.0));
  }
  let l = vec2i(floor(low * BOUNDS_UNIT));
  let h = vec2i(ceil(high * BOUNDS_UNIT));
  atomicMin(&counters.lowX, l.x);
  atomicMin(&counters.lowY, l.y);
  atomicMax(&counters.highX, h.x);
  atomicMax(&counters.highY, h.y);
}

@compute @workgroup_size(64)
fn simulate(@builtin(global_invocation_id) id: vec3u) {
  let i = id.x;
  if (i >= sim.capacity) {
    return;
  }
  var p = particles[i];
  if (p.state.x == 0u) {
    return;
  }
  let dt = sim.dt;
  let age = p.posAge.w + dt;
  if (age >= p.velLife.w) {
    particles[i].state.x = 0u;
    let d = atomicAdd(&counters.dead, 1);
    deadList[u32(d)] = i;
    return;
  }
  // Drag is a share per second of its speed through the air, which moves with the wind as far as this
  // particle is carried by it; then gravity. The air's churning carries it without changing its speed.
  let air = sim.wind.xyz * p.look.w;
  let keep = max(0.0, 1.0 - p.size.w * dt);
  var v = air + (p.velLife.xyz - air) * keep;
  v.y -= p.size.z * dt;
  var pos = p.posAge.xyz + v * dt;
  if (p.look.z > 0.0) {
    pos += swirl(pos, sim.wind.w) * p.look.z * dt;
  }
  if ((p.state.y & PF_BOUNCE) != 0u) {
    let ground = groundHeight(pos.x, pos.z) + 0.02;
    if (pos.y < ground) {
      pos.y = ground;
      v = vec3f(v.x * 0.5, abs(v.y) * 0.3, v.z * 0.5);
    }
  }
  particles[i].posAge = vec4f(pos, age);
  particles[i].velLife = vec4f(v, p.velLife.w);
  if ((p.state.y & (PF_ADDITIVE | PF_PUFF | PF_EMISSIVE)) == PF_PUFF || (p.state.y & PF_BOOK) != 0u) {
    particles[i].lit = vec4f(lightAt(pos), 0.0);
  }
  if (sim.bounds.x > 0.5) {
    bound(pos, length(v), p);
  }
  let blend = select(0u, 1u, (p.state.y & PF_ADDITIVE) != 0u);
  let n = atomicAdd(&args[blend * 4u + 1u], 1u);
  alive[blend * sim.capacity + n] = i;
}
`

/**
 * Billboards built from the particle buffer: no vertex attributes, six vertices per particle. `stable`
 * draws every slot of the pool in slot order rather than the live list, whose order the GPU's appends
 * shuffle each frame (see `ParticleSystem.stableOrder`); a dead slot, or one of the other blend class
 * (`BLEND`, set per pipeline), is drawn as nothing.
 */
export function particleRenderWgsl(multisampled: boolean, half = false, stable = false) {
  // At half resolution one pixel stands for four of the scene's: the nearest depth of the four, as the
  // depth the pass tests against has it, so smoke is hidden a little too much at an edge rather than
  // drawn over the thing in front of it.
  const sceneDepth = half
    ? `let c = vec2i(in.clip.xy) * 2;
  let d = max(max(textureLoad(sceneDepth, c, 0), textureLoad(sceneDepth, c + vec2i(1, 0), 0)),
    max(textureLoad(sceneDepth, c + vec2i(0, 1), 0), textureLoad(sceneDepth, c + vec2i(1, 1), 0)));
  let scene = linearDepth(d);`
    : 'let scene = linearDepth(textureLoad(sceneDepth, vec2i(in.clip.xy), 0));'
  return /* wgsl */ `
${COMMON_WGSL}
${PARTICLE_STRUCT}

@group(1) @binding(0) var<storage, read> particles: array<Particle>;
// This blend class's live particles (the binding starts at the class's part of the list).
@group(1) @binding(1) var<storage, read> alive: array<u32>;
@group(1) @binding(2) var sceneDepth: ${multisampled ? 'texture_depth_multisampled_2d' : 'texture_depth_2d'};
// The books of frames (\`Flipbook\`), a layer a frame: what is seen, and its motion and facing.
@group(1) @binding(3) var bookColour: texture_2d_array<f32>;
@group(1) @binding(4) var bookMotion: texture_2d_array<f32>;
@group(1) @binding(5) var bookSampler: sampler;
// The air's swirls (\`swirlTexels\`): two flows across the picture, which repeats.
@group(1) @binding(6) var swirl: texture_2d<f32>;
@group(1) @binding(7) var swirlSampler: sampler;
// The blend class this pipeline draws: 0 alpha, 1 additive.
override BLEND: u32 = 0u;

// A book's particle this many metres across or more is read at the book's full size. A smaller one is
// read from a smaller size, half the texels for half the metres: a billow is so many metres across
// whatever the blast, so a small blast has few of them and a small round's is a plain puff.
const BOOK_DETAIL = 10.0;
// The heat of a book's fire at which it begins to hide what is behind it, and at which it hides it all.
const FIRE_BODY = vec2f(0.06, 0.55);
// How far the air's swirls push a frame's picture at the end of a particle's life, in frame widths
// (half that at its start), how many of the swirls' pictures lie across a frame, and how fast a
// particle turns from one of the two flows to the other, radians per second.
const SWIRL_REACH = 0.035;
const SWIRL_ACROSS = 0.45;
const SWIRL_TURN = 1.1;
// Texels across a frame of the book, and the furthest a frame's motion is stored, in frame widths.
const BOOK_SIZE = ${FLIPBOOK_SIZE}.0;
const BOOK_MOTION = ${FLIPBOOK_MOTION};
// How many of the screen's pixels one of this target's stands for, across.
const TARGET_PIXEL = ${half ? '2.0' : '1.0'};

struct Out {
  @builtin(position) clip: vec4f,
  @location(0) uv: vec2f,
  @location(1) color: vec4f,
  @location(2) viewDepth: f32,
  @location(3) @interpolate(flat) flags: u32,
  @location(4) size: f32,
  @location(5) @interpolate(flat) seed: f32,
  @location(6) rot: vec2f,
  // The point lights' light on it, and the way to the sun in the view's frame with how much of it shades the puff.
  @location(7) lit: vec3f,
  @location(8) @interpolate(flat) sun: vec4f,
  // A drop's length along its flight over its width, and its width on screen in pixels. For a
  // flipbook, its age in seconds and how far through its life it is.
  @location(9) @interpolate(flat) drop: vec2f,
  // A flipbook's frame as a layer of the arrays (whole layers and the share of the way to the next), how bright its fire burns,
  // which size of the book is read, and 1 or -1 for the book as it is or mirrored.
  @location(10) @interpolate(flat) book: vec4f,
  // The last layer of the book it plays.
  @location(11) @interpolate(flat) last: i32,
}

// The way a book's top points (PF_AXIS), in the world: an octahedron folded out flat about its upper
// point, a byte each way (\`packAxis\` in particles.ts).
fn axisOf(flags: u32) -> vec3f {
  let q = vec2f(f32((flags >> 16u) & 0xffu), f32(flags >> 24u)) / 127.5 - 1.0;
  let y = 1.0 - abs(q.x) - abs(q.y);
  if (y >= 0.0) {
    return normalize(vec3f(q.x, y, q.y));
  }
  return normalize(vec3f((1.0 - abs(q.y)) * select(-1.0, 1.0, q.x >= 0.0), y, (1.0 - abs(q.x)) * select(-1.0, 1.0, q.y >= 0.0)));
}

// The fewest pixels across a drop is drawn: a smaller one is drawn this wide and fainter, so that it
// neither flickers nor is lost between the pixels.
const DROP_PIXELS = 1.5;
// How many times wider than it is a far drop is drawn at most, to be DROP_PIXELS across.
const DROP_WIDEN = 8.0;
// Half the width of a drop's head, in its billboard's widths: a little inside the quad's edge, so the edge is smoothed and not cut.
const DROP_RADIUS = 0.45;
// The fewest pixels across a spark is drawn, so a thin streak is not broken into dashes where it
// crosses the pixels at a slant; a thinner one is fainter by as much, down to SPARK_FAINTEST.
const SPARK_PIXELS = 2.0;
const SPARK_FAINTEST = 0.3;
// The shutter a spark's streak is the blur of, seconds: what a camera at 60 frames a second sees.
const SPARK_SHUTTER = 1.0 / 60.0;

@vertex
fn vs(@builtin(vertex_index) v: u32, @builtin(instance_index) instance: u32) -> Out {
  let index = ${stable ? 'instance' : 'alive[instance]'};
  let p = particles[index];
  ${stable ? `if (p.state.x == 0u || select(0u, 1u, (p.state.y & PF_ADDITIVE) != 0u) != BLEND) {
    var gone: Out;
    gone.clip = vec4f(2.0, 2.0, 2.0, 1.0);
    return gone;
  }` : ''}
  var corners = array<vec2f, 6>(vec2f(-0.5, -0.5), vec2f(0.5, -0.5), vec2f(0.5, 0.5), vec2f(-0.5, -0.5), vec2f(0.5, 0.5), vec2f(-0.5, 0.5));
  let corner = corners[v];
  let t = p.posAge.w / p.velLife.w;
  let size = mix(p.size.x, p.size.y, t);
  // Camera right and up are the view matrix's first two rows.
  let right = vec3f(frame.view[0].x, frame.view[1].x, frame.view[2].x);
  let up = vec3f(frame.view[0].y, frame.view[1].y, frame.view[2].y);
  var angle = bitcast<f32>(p.state.w) + bitcast<f32>(p.state.z) * p.posAge.w;
  if ((p.state.y & PF_AXIS) != 0u) {
    // Turned from straight up the screen to the way its axis points on it; one pointing at the eye points nowhere.
    let way = (frame.view * vec4f(axisOf(p.state.y), 0.0)).xy;
    if (dot(way, way) > 1e-3) {
      angle += atan2(-way.x, way.y);
    }
  }
  // How much of the view's height half of it covers.
  let centre = frame.viewProj * vec4f(p.posAge.xyz, 1.0);
  let top = frame.viewProj * vec4f(p.posAge.xyz + up * size * 0.5, 1.0);
  let cover = abs(top.y - centre.y) / max(centre.w, 0.01);
  let bead = (p.state.y & PF_DROP) != 0u;
  // The width it is drawn at, metres: a drop's is never under DROP_PIXELS on the screen.
  let spark = (p.state.y & PF_SPARK) != 0u;
  var width = size;
  if (bead) {
    width = size * clamp(DROP_PIXELS / max(cover * frame.viewport.y, 1e-3), 1.0, DROP_WIDEN);
  }
  if (spark) {
    width = size * max(SPARK_PIXELS / max(cover * frame.viewport.y, 1e-3), 1.0);
  }
  var local = corner * width;
  var rot = vec2f(cos(angle), sin(angle));
  var aspect = 1.0;
  let stretch = p.look.x;
  if (spark) {
    // Its head where it is, and its streak behind it as far as it crossed the view in a shutter's time,
    // or since it was born if that is sooner: it was not there before. One flying at the eye is a point.
    let vv = (frame.view * vec4f(p.velLife.xyz, 0.0)).xy;
    let l = length(vv);
    let axis = select(vec2f(1.0, 0.0), vv / max(l, 1e-4), l > 1e-4);
    let side = vec2f(-axis.y, axis.x);
    let len = width + l * min(SPARK_SHUTTER, p.posAge.w);
    local = axis * (corner.x * len - (len - width) * 0.5) + side * (corner.y * width);
    rot = axis;
    aspect = len / width;
  } else if (stretch > 0.0) {
    // Velocity-aligned: long along the particle's motion across the screen, size wide.
    let vv = (frame.view * vec4f(p.velLife.xyz, 0.0)).xy;
    let speed = length(p.velLife.xyz);
    let l = length(vv);
    if (l > 1e-4) {
      let axis = vv / l;
      let side = vec2f(-axis.y, axis.x);
      // A drop is drawn out by what it moves across the view, as an exposure blurs it: one coming
      // straight at the eye stays round.
      let len = width + stretch * select(speed, l, bead);
      local = axis * (corner.x * len) + side * (corner.y * width);
      // A drop is shaded in its own frame, so it keeps the way it flies; a puff's noise does not turn.
      rot = select(vec2f(1.0, 0.0), axis, bead);
      aspect = len / width;
    } else if (bead) {
      rot = vec2f(1.0, 0.0);
    }
  } else {
    local = vec2f(corner.x * rot.x - corner.y * rot.y, corner.x * rot.y + corner.y * rot.x) * width;
  }
  let world = p.posAge.xyz + right * local.x + up * local.y;
  var out: Out;
  out.clip = frame.viewProj * vec4f(world, 1.0);
  out.uv = corner + 0.5;
  let flip = (p.state.y & PF_BOOK) != 0u;
  // Its book: the first of its layers, its frames, how they are spaced through it, and 1 if it is smoke's.
  var books = array<vec4f, ${BOOKS.length}>(${BOOKS.map((book) => `vec4f(${book.first}.0, ${book.frames}.0, ${book.fire ? FLIPBOOK_WARP : 1}, ${book.fire ? 0 : 1})`).join(', ')});
  let book = books[min(bookOf(p.state.y), ${BOOKS.length - 1}u)];
  // A flipbook's colour is its smoke's, and its glow its fire's alone.
  let rgb = mix(p.color.rgb, p.colorEnd.rgb, t) * select(p.look.y, 1.0, flip);
  // Fades in over the first tenth of its life and out over the rest.
  // A puff that has swallowed the screen is all overdraw and no picture: fade it out as it nears doing so.
  let near = 1.0 - smoothstep(0.7, 1.4, cover);
  var fade = min(1.0, t * 10.0) * (1.0 - t);
  if ((p.state.y & PF_HOLD) != 0u) {
    // Smoke that hangs: there within a tenth of a second, as thick as it came for the first half of its
    // life, and thinning away over the second.
    fade = min(1.0, p.posAge.w * 10.0) * (1.0 - smoothstep(0.5, 1.0, t));
  }
  if ((p.state.y & PF_DROP) != 0u) {
    // Liquid stays whole all the way: it is gone only where it lands, at the end of its life.
    // One drawn wider than it is, to be seen at all, is fainter, though by less than it is widened:
    // a hit must still show its blood from across a field.
    fade = (1.0 - smoothstep(0.92, 1.0, t)) * sqrt(size / width);
  }
  if (spark) {
    // Hottest as it leaves, and dimming fast; one drawn wider than it is, to be seen, is fainter by as much.
    fade = (1.0 - t) * (1.0 - t) * max(size / width, SPARK_FAINTEST);
  }
  if (flip) {
    // The book has its own beginning and end: it is there at once, and its last frames are already wisps.
    fade = 1.0 - smoothstep(0.9, 1.0, t);
    if (book.w == 1.0) {
      // The smoke's book begins as a whole cloud, so it comes out of the fire over the first sixth of its life.
      fade *= min(1.0, t * 6.0);
    }
  }
  out.color = vec4f(rgb, p.color.a * fade * near);
  // The size of the book whose texels are nearest the size of this target's pixels.
  let across = cover * frame.viewport.y / TARGET_PIXEL;
  // No two play the book at quite the same pace: one burns out early and hangs as smoke, another is slow to swell.
  let pace = mix(0.75, 1.35, fract(f32(index % 97u) * 0.7548777));
  let layer = book.x + pow(t, pace / book.z) * (book.y - 1.0);
  out.last = i32(book.x + book.y) - 1;
  let coarser = clamp(log2(BOOK_DETAIL / max(size, 0.01)), 0.0, 3.0);
  out.book = vec4f(layer, p.look.y, max(log2(BOOK_SIZE / max(across, 1.0)), 0.0) + coarser, select(1.0, -1.0, (index & 1u) != 0u));
  // One faded out altogether is not drawn at all: all its corners on one point outside the view, so no
  // pixel is spent on it. Standing in a smoke screen, most of the puffs round the eye are these.
  if (near <= 0.0) {
    out.clip = vec4f(2.0, 2.0, 2.0, 1.0);
  }
  out.seed = f32(index % 97u);
  out.rot = rot;
  out.viewDepth = -(frame.view * vec4f(p.posAge.xyz, 1.0)).z;
  ${half ? `// The depth test throws out what the scene hides before a pixel of it is started, which is what smoke
  // costs by. A puff is hidden where a surface is nearer than its billboard, which is where it is drawn.
  // A book's own surface swells up to half its size toward the eye, and a glare shows on what stands
  // within its reach in front of it: those are tested that much nearer the eye than they stand.
  var before = select(0.0, size * 0.5, flip);
  if ((p.state.y & PF_GLARE) != 0u) {
    before = clamp(size * 0.5, 0.05, GLARE_REACH);
  }
  if (before > 0.0 && near > 0.0) {
    // Depth is a matter of the distance into the view alone, so any point that far in gives it.
    let ahead = -vec3f(frame.view[0].z, frame.view[1].z, frame.view[2].z);
    let nearer = frame.viewProj * vec4f(frame.cameraPos.xyz + ahead * max(out.viewDepth - before, frame.clip.x * 1.01), 1.0);
    out.clip.z = nearer.z / nearer.w * out.clip.w;
  }` : ''}
  out.flags = p.state.y;
  out.size = size;
  out.drop = select(vec2f(aspect, width / size * cover * frame.viewport.y), vec2f(p.posAge.w, t), flip);
  out.lit = p.lit.rgb;
  // By night the ground light has already darkened the smoke, and there is no side to light.
  out.sun = vec4f((frame.view * vec4f(frame.sunDir.xyz, 0.0)).xyz, clamp(frame.sunDir.y * 5.0, 0.0, 1.0));
  return out;
}

// How much of a point light's strength shows on the smoke it reaches.
const LIT = 0.25;
// How far in front of a glare a surface must stand to hide it, metres.
const GLARE_REACH = 0.5;
// The opacity under which a glare's pixel is not drawn.
const GLARE_FLOOR = 0.0004;

// View distance of a reversed-depth buffer value.
fn linearDepth(d: f32) -> f32 {
  let near = frame.clip.x;
  let far = frame.clip.y;
  return near * far / (d * (far - near) + near);
}

// How bright a book's smoke is on its side away from the sun and on its side toward it, against its
// own colour, and how much its thin edges gain with the sun behind them.
const SMOKE_SHADE = vec3f(0.42, 1.35, 0.5);
// The same two sides for a puff, which has no creases of its own to darken it; how far its noise
// turns its facing toward or away from the sun; and how bright it is where that noise makes a crease.
const PUFF_SHADE = vec4f(0.45, 1.25, 0.9, 0.78);
// How much of the hue a book's smoke takes from a light a puff takes: a puff may be white (a smoke
// screen, steam, spray), and white shows a tint that grey smoke hides.
const PUFF_HUE = 0.5;

// A light's colour without its brightness, and three fifths of the way from white to it: what it tints smoke by.
fn hue(light: vec3f) -> vec3f {
  return mix(vec3f(1.0), light / max(dot(light, vec3f(0.2126, 0.7152, 0.0722)), 1e-3), 0.6);
}

// A hash without sin: a puff evaluates this eight times a pixel, and sin made smoke the most expensive thing on screen.
fn hash(p: vec2f) -> f32 {
  var q = fract(vec3f(p.x, p.y, p.x) * 0.1031);
  q += dot(q, q.yzx + 33.33);
  return fract((q.x + q.y) * q.z);
}

fn noise(p: vec2f) -> f32 {
  let i = floor(p);
  let f = fract(p);
  let u = f * f * (3.0 - 2.0 * f);
  return mix(mix(hash(i), hash(i + vec2f(1.0, 0.0)), u.x), mix(hash(i + vec2f(0.0, 1.0)), hash(i + vec2f(1.0, 1.0)), u.x), u.y);
}

@fragment
fn fs(in: Out) -> @location(0) vec4f {
  var edge = smoothstep(0.5, 0.15, length(in.uv - 0.5));
  var shade = vec3f(1.0);
  if ((in.flags & PF_PUFF) != 0u) {
    // Billowy edge: noise in the particle's own (spinning) frame, so each puff is a different cloud.
    let q = in.uv - 0.5;
    let r = vec2f(q.x * in.rot.x + q.y * in.rot.y, -q.x * in.rot.y + q.y * in.rot.x);
    // Past 0.67 the noise cannot bring the edge back, so the corners of the quad skip it.
    let d = length(q);
    if (d > 0.67) {
      discard;
    }
    let n = noise(r * 7.0 + in.seed);
    // The noise pushes the edge out past the quad's sides (0.5 from the middle), where it would be cut
    // off straight: a big puff showed its billboard. It is thinned to nothing just inside them.
    let square = max(abs(q.x), abs(q.y));
    edge = smoothstep(0.5, 0.12, d + (n - 0.5) * 0.34) * smoothstep(0.5, 0.4, square);
    if ((in.flags & (PF_ADDITIVE | PF_EMISSIVE)) == 0u) {
      // Smoke has a body: a ball's normal over the puff, lumpy with its noise, lit as a book's smoke is
      // (below): the sun's hue on the side toward it, the sky's on the side away, and its thin rim
      // bright when the sun is behind it. Where its noise runs low it is a crease, and darker.
      let s = vec2f(q.x * in.rot.x - q.y * in.rot.y, q.x * in.rot.y + q.y * in.rot.x) * 2.0;
      let nz = sqrt(max(1.0 - dot(s, s), 0.0));
      let toward = dot(vec3f(s, nz), in.sun.xyz) + (n - 0.5) * PUFF_SHADE.z;
      let rim = (1.0 - nz) * (1.0 - nz) * max(-in.sun.z, 0.0);
      let sunward = clamp(toward * 0.5 + 0.5, 0.0, 1.0);
      let sunny = mix(vec3f(1.0), hue(frame.sunColor.rgb), PUFF_HUE);
      let sides = mix(mix(vec3f(1.0), hue(frame.hemiSky.rgb), PUFF_HUE) * PUFF_SHADE.x, sunny * PUFF_SHADE.y, sunward * sunward * (3.0 - 2.0 * sunward));
      let crease = mix(PUFF_SHADE.w, 1.0, smoothstep(0.15, 0.65, n));
      shade = (mix(vec3f(1.0), sides + sunny * rim * SMOKE_SHADE.z, in.sun.w) + in.lit * LIT) * crease;
    }
  }
  var shine = 0.0;
  if ((in.flags & PF_DROP) != 0u) {
    // A bead of liquid, measured in its own widths: x along its flight from the middle of its round
    // head, y across it. Slow, it is a ball. Fast, it is drawn out into a tail behind the head, which
    // thins toward its end and, when long, parts into smaller beads.
    let streak = in.drop.x;
    let x = (in.uv.x - 0.5) * streak - (streak * 0.5 - 0.5);
    let y = in.uv.y - 0.5;
    // An edge one pixel wide, however near or far.
    let d = length(vec2f(x, y)) - DROP_RADIUS;
    edge = clamp(0.5 - d * in.drop.y, 0.0, 1.0);
    var nx = x / DROP_RADIUS;
    var ny = y / DROP_RADIUS;
    if (streak > 1.2 && x < 0.0) {
      // How far along the tail: 0 at its end, 1 at the head.
      let reach = streak - 0.55;
      let s = clamp(1.0 + x / reach, 0.0, 1.0);
      // Whole, it is a neck that thins quickly behind the head to a thread. Where the noise along it
      // runs high it swells into a bead, smaller the farther back. The longer the tail and the farther
      // from the head, the more of it is beads alone, with nothing between them. The noise is laid
      // from the head back, so the beads keep their places as the drop slows.
      let neck = 0.22 + 0.63 * s * s * s;
      let swell = clamp((noise(vec2f(x * 0.9 + in.seed * 3.7, in.seed * 1.3)) - 0.42) * 4.0, 0.0, 1.0);
      let beads = sqrt(swell * (2.0 - swell)) * (0.35 + 0.35 * s);
      let part = smoothstep(2.5, 5.0, streak) * (1.0 - s * s);
      // Rounded off at its end, over a third of a width.
      let thick = DROP_RADIUS * mix(neck, beads, part) * smoothstep(1.2, 2.0, streak) * sqrt(min(1.0, s * reach * 3.0));
      let across = abs(y) - thick;
      if (across < d) {
        // A thread under half a pixel thick thins away to nothing, as between two beads.
        edge = max(edge, clamp(0.5 - across * in.drop.y, 0.0, 1.0) * min(thick * in.drop.y * 2.0, 1.0));
        nx = 0.0;
        ny = clamp(y / max(thick, 1e-3), -1.0, 1.0);
      }
    }
    // Its surface as a ball's or a thread's, turned into the view's frame: lit on the side toward the
    // sun, darker through its thick middle than at its thin rim, with the sun's glint where it mirrors it.
    let turned = vec2f(in.rot.x * nx - in.rot.y * ny, in.rot.y * nx + in.rot.x * ny);
    let nz = sqrt(max(1.0 - nx * nx - ny * ny, 0.0));
    let normal = vec3f(turned, nz);
    let rim = 1.0 - nz;
    shade = vec3f(mix(1.0, 0.5 + 0.6 * max(dot(normal, in.sun.xyz), 0.0), in.sun.w) * (0.8 + 0.6 * rim * rim));
    let halfway = normalize(in.sun.xyz + vec3f(0.0, 0.0, 1.001));
    shine = pow(max(dot(normal, halfway), 0.0), 40.0) * in.sun.w;
  }
  if ((in.flags & PF_SPARK) != 0u) {
    // A line with rounded ends, measured in its widths: x along its streak (the head at the far end),
    // y across it. It is brightest at its head and cools toward its tail.
    let streak = in.drop.x;
    let x = (in.uv.x - 0.5) * streak;
    let y = in.uv.y - 0.5;
    let h = max(streak * 0.5 - 0.5, 0.0);
    let d = length(vec2f(max(abs(x) - h, 0.0), y)) * 2.0;
    let along = clamp((x + streak * 0.5) / max(streak, 1e-3), 0.0, 1.0);
    edge = max(1.0 - d, 0.0) * max(1.0 - d, 0.0) * mix(0.35, 1.0, along * along) * 2.0;
  }
  if ((in.flags & PF_GLARE) != 0u) {
    // Light: the cube of the distance from its edge, so no edge is ever seen.
    let g = max(1.0 - length(in.uv - 0.5) * 2.0, 0.0);
    edge = g * g * g;
  }
  // A flipbook's fire, added to what its smoke hides; where its surface stands, metres from the eye;
  // and over how many metres it fades into what it meets.
  var fire = vec3f(0.0);
  var depth = in.viewDepth;
  var reach = in.size * 0.5;
  if ((in.flags & PF_BOOK) != 0u) {
    let whole = floor(in.book.x);
    let part = in.book.x - whole;
    let i0 = i32(whole);
    let i1 = min(i0 + 1, in.last);
    let mirror = in.book.w;
    // Three numbers of this particle's own, 0 to 1, by which it differs from the others that play the book.
    let own = fract(vec3f(in.seed) * vec3f(0.6180340, 0.3247180, 0.2207441));
    // The book swirled by the air, each particle by its own piece of it and none at the frame's edge:
    // its picture is pushed along a flow that turns slowly from one of the swirls' two to the other, so
    // the same frames are not the same outline twice, and they go on curling when the book itself has slowed.
    let centred = in.uv - 0.5;
    let flows = textureSampleLevel(swirl, swirlSampler, centred * (SWIRL_ACROSS * mix(0.8, 1.25, own.y)) + own.xz * 7.0, 0.0);
    let turn = in.drop.x * SWIRL_TURN * mix(0.7, 1.3, own.x) + own.z * 6.2831853;
    let push = (1.0 - min(dot(centred, centred) * 4.0, 1.0)) * SWIRL_REACH * (0.5 + 0.5 * in.drop.y);
    let bent = in.uv + (flows.xy * cos(turn) + flows.zw * sin(turn)) * push;
    let uv = vec2f(0.5 + (bent.x - 0.5) * mirror, bent.y);
    // Each frame is read where its motion says this pixel's stuff was, or will be: the earlier frame
    // carried forward and the later one back, so the two agree and the mix of them flows.
    let m0 = textureSampleLevel(bookMotion, bookSampler, uv, i0, in.book.z);
    let m1 = textureSampleLevel(bookMotion, bookSampler, uv, i1, in.book.z);
    let a = textureSampleLevel(bookColour, bookSampler, uv - m0.xy * (BOOK_MOTION * part), i0, in.book.z);
    let b = textureSampleLevel(bookColour, bookSampler, uv + m1.xy * (BOOK_MOTION * (1.0 - part)), i1, in.book.z);
    let c = mix(a, b, part);
    // Some are thinner than the book and torn sooner into wisps, by up to a fifth of its cover.
    let thin = own.y * 0.2;
    edge = clamp((c.a - thin) / (1.0 - thin), 0.0, 1.0);
    // The way the surface faces, turned as the billboard is: lit on the side toward the sun, and
    // darker in its creases than on its swellings.
    let n = mix(m0.zw, m1.zw, part) * vec2f(mirror, 1.0);
    let s = vec2f(n.x * in.rot.x - n.y * in.rot.y, n.x * in.rot.y + n.y * in.rot.x);
    let nz = sqrt(max(1.0 - dot(s, s), 0.0));
    let toward = dot(vec3f(s, nz), in.sun.xyz);
    // The side toward the sun takes the sun's hue and the side away from it the sky's, as a cloud's
    // sides do; how bright the day is, is in the particle's colour already. Thin smoke with the sun
    // behind it lets the light through, so the cloud's edges are bright against it.
    let sunward = clamp(toward * 0.5 + 0.5, 0.0, 1.0);
    let sides = mix(hue(frame.hemiSky.rgb) * SMOKE_SHADE.x, hue(frame.sunColor.rgb) * SMOKE_SHADE.y, sunward * sunward * (3.0 - 2.0 * sunward));
    let through = 4.0 * c.a * (1.0 - c.a) * max(-in.sun.z, 0.0) * SMOKE_SHADE.z;
    shade = (mix(vec3f(1.0), sides + hue(frame.sunColor.rgb) * through, in.sun.w) + in.lit * LIT) * mix(0.4, 1.0, c.g);
    // Fire by its heat: a dull red where it is dying, orange, then yellow, and past that the output burns it white.
    // And some burn hotter than others.
    let heat = c.r * mix(0.8, 1.1, own.z);
    let hotter = heat * heat;
    fire = vec3f(hotter, hotter * heat * 0.7, hotter * hotter * heat * 0.4) * in.book.y * in.color.a;
    // Fire has a body: where it burns it hides what is behind it, as its soot does, and is not a film
    // of light laid over the trees.
    edge = max(edge, smoothstep(FIRE_BODY.x, FIRE_BODY.y, heat));
    depth = in.viewDepth - (c.b * 2.0 - 1.0) * in.size * 0.5;
    reach = in.size * 0.15;
  }
  var alpha = in.color.a * edge;
  // What is too faint to see is not drawn. A glare is held to a far lower bar: its light is added, and
  // by night the eye's adaptation would show where it was cut off as a ring.
  if (alpha < select(0.01, GLARE_FLOOR, (in.flags & PF_GLARE) != 0u) && fire.r < 0.01) {
    discard;
  }
  // Soft particles: fade out where the billboard nears what is behind it instead of cutting into it.
  ${sceneDepth}
  var soft = clamp((scene - depth) / max(reach, 0.05), 0.0, 1.0);
  if ((in.flags & PF_GLARE) != 0u) {
    // Light is not a body that a surface cuts into: it shows whole on the wall it is cast from, and is
    // only lost behind something that stands GLARE_REACH in front of it.
    let reach = clamp(in.size * 0.5, 0.05, GLARE_REACH);
    soft = clamp((scene - in.viewDepth + reach) / reach, 0.0, 1.0);
  }
  alpha *= soft;
  fire *= soft;
  if ((in.flags & PF_SCATTER) != 0u) {
    // Water scatters sunlight forward (Henyey-Greenstein, g = 0.5, times 4 pi): about 0.5 seen from the
    // side, 6 looking into the sun, so spray and mist blaze against the light and drops glint in it.
    let toward = -in.sun.z;
    let phase = 0.75 / pow(1.25 - toward, 1.5);
    shine = shine * (1.0 + phase * 0.5) + phase * 0.25 * in.sun.w;
  }
  var rgb = in.color.rgb * shade + in.lit * LIT * 0.08 + frame.sunColor.rgb * shine * 0.15;
  if ((in.flags & PF_NO_FOG) == 0u && frame.fog.z > 0.0) {
    let f = smoothstep(frame.fog.x, frame.fog.y, in.viewDepth);
    if ((in.flags & PF_ADDITIVE) != 0u) {
      // Light added through fog fades away rather than turning fog-coloured.
      alpha *= 1.0 - f;
    } else {
      rgb = mix(rgb, frame.fogColor.rgb, f);
      fire *= 1.0 - f;
    }
  }
  if ((in.flags & PF_ADDITIVE) != 0u) {
    return vec4f(rgb, alpha);
  }
  // The alpha class is blended already multiplied by its opacity, with a flipbook's fire added over it.
  return vec4f(rgb * alpha + fire, alpha);
}
`
}
