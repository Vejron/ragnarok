/**
 * The grain of the ground (`Material.grain`): tufts on grassy ground, clods and stones on bare. Two
 * pictures that repeat, each texel with how the ground tips there, how light it is and which way its
 * colour leans, all averaging to nothing (the client bakes them: `crates/worldmesh/src/surfaces.rs`). They
 * are read at three sizes, turned to each other, so that there is grain at any distance: a stroke of grass at
 * the feet is a tuft across the field and a drift of longer grass beyond that.
 */
export const GRAIN_WGSL = /* wgsl */ `
@group(2) @binding(4) var turfMap: texture_2d<f32>;
@group(2) @binding(5) var soilMap: texture_2d<f32>;

// How far a picture reaches at each of the three sizes, metres, and how much of each shows.
const GRAIN_SIZES = vec3f(2.4, 17.0, 118.0);
const GRAIN_SHARES = vec3f(0.6, 0.6, 0.5);
// How many texels the two larger sizes are blurred over at the least, of soil and of turf: sharp, a stone would be a
// pale disc a metre wide and a stroke of grass a straw as long. What is left is the clods and the tufts.
const GRAIN_SOFT = vec2f(24.0, 3.0);
// How much of the grain's tipping is taken into the ground's normal.
const GRAIN_TILT = 0.4;
// What the grass's tips are over its roots: young growth, yellower. And how much greyer stones are than soil.
const GRAIN_YOUNG = vec3f(0.1, 0.05, -0.2);
const GRAIN_GREY = 0.35;

struct GrainLook {
  rgb: vec3f,
  // How far the ground's normal tips along x and z.
  tilt: vec2f,
}

// One size of the grain at \`p\`, \`size\` metres a picture and turned by the angle with cosine and sine \`turn\`:
// how it tips in the world, how light it is and its tint, 0 for as painted. \`dx\` and \`dy\` are how \`p\` changes across the pixel.
fn grainRead(p: vec2f, dx: vec2f, dy: vec2f, size: f32, turn: vec2f, turf: bool, soft: f32) -> vec4f {
  let turned = mat2x2f(turn.x, turn.y, -turn.y, turn.x);
  let uv = turned * p / size;
  // No sharper than \`soft\` texels, however near.
  let least = soft / 512.0;
  var du = turned * dx / size;
  var dv = turned * dy / size;
  du *= max(1.0, least / max(length(du), 1e-6));
  dv *= max(1.0, least / max(length(dv), 1e-6));
  var texel: vec4f;
  if (turf) {
    texel = textureSampleGrad(turfMap, repeatSampler, uv, du, dv);
  } else {
    texel = textureSampleGrad(soilMap, repeatSampler, uv, du, dv);
  }
  let t = texel * 2.0 - 1.0;
  return vec4f(t.xy * turned, t.zw);
}

// The ground's colour \`rgb\` at world \`p\` with its grain, grassy where \`green\` (0 to 1) says.
fn grainLook(rgb: vec3f, p: vec2f, dx: vec2f, dy: vec2f, green: f32) -> GrainLook {
  let turf = green > 0.5;
  // Neither picture shows where the one gives way to the other.
  let share = GRAIN_SHARES * smoothstep(0.0, 0.35, abs(green - 0.5));
  let soft = select(GRAIN_SOFT.x, GRAIN_SOFT.y, turf);
  var sum = share.y * grainRead(p, dx, dy, GRAIN_SIZES.y, vec2f(0.8253, 0.5646), turf, soft) + share.z * grainRead(p, dx, dy, GRAIN_SIZES.z, vec2f(0.2675, 0.9636), turf, soft);
  // The smallest is even long before it is a pixel wide.
  if (dot(dx, dx) + dot(dy, dy) < 0.36) {
    sum += share.x * grainRead(p, dx, dy, GRAIN_SIZES.x, vec2f(1.0, 0.0), turf, 0.0);
  }
  let lit = rgb * max(1.0 + sum.z, 0.2);
  let grey = vec3f(dot(lit, vec3f(0.3, 0.6, 0.1)));
  return GrainLook(select(mix(lit, grey, clamp(sum.w * GRAIN_GREY, 0.0, 1.0)), lit * (1.0 + sum.w * GRAIN_YOUNG), turf), sum.xy * GRAIN_TILT);
}
`
