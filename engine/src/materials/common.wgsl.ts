import { CRATERS_WGSL } from './craters.wgsl'
import { SCARS_WGSL } from './scars.wgsl'
import { LIGHTS_WGSL } from './lights.wgsl'
import { NOISE_WGSL } from './noise.wgsl'
import { SKY_WGSL } from './sky.wgsl'

/**
 * Declarations shared by every scene shader: the per-frame uniforms and the object and material records.
 * The layouts must match their writers: FRAME_FLOATS in renderer.ts, OBJECT_FLOATS in gpu/objects.ts and
 * MATERIAL_FLOATS in gpu/materials.ts.
 */
export const COMMON_WGSL = /* wgsl */ `
struct Frame {
  viewProj: mat4x4f,
  view: mat4x4f,
  cameraPos: vec4f,
  // Unit vector toward the sun.
  sunDir: vec4f,
  // Colour times intensity.
  sunColor: vec4f,
  hemiSky: vec4f,
  hemiGround: vec4f,
  fogColor: vec4f,
  // near, far, on (0 or 1), time in seconds.
  fog: vec4f,
  // width, height, 1/width, 1/height in pixels.
  viewport: vec4f,
  shadowMatrix: mat4x4f,
  // texel size, blur radius in texels, on (0 or 1), one tap instead of the 3×3 filter (0 or 1).
  shadow: vec4f,
  // camera near, camera far, seconds since the last frame, unused.
  clip: vec4f,
  // Number of lights listed, unused, whether this is the mirror image's pass (0 or 1), unused.
  lightCount: vec4f,
  // The light grid's corner (world x, z), 1 / its cell size, whether to show its cells' counts instead (0 or 1).
  lightGrid: vec4f,
  // Unit vector toward the sun, below the horizon too, and the sun disc's brightness against the sunlight.
  skySun: vec4f,
  // The sunlight on a white cloud (linear rgb), and how much of the moon shows (0 to 1).
  skyLight: vec4f,
  // Unit vector toward the moon, and its phase angle in radians (0 full, π new).
  moon: vec4f,
  // Cloud cover (0 to 1), how far the wind has carried the clouds along x and z (m), how much sunlight a cloud's shadow takes.
  clouds: vec4f,
  // Multiplies the atmosphere's radiance (rgb), and how much of the stars show (0 to 1).
  skyTint: vec4f,
  // The night sky's own glow (linear rgb), and how far the stars have turned about the pole (radians).
  skyNight: vec4f,
  // Low mist: density per metre at its base, the base's height (m), its falloff per metre up, whether there is a sky (0 or 1).
  heightFog: vec4f,
  // How wet the world is from rain (0 to 1), how much of a rainbow shows (0 to 1), a lightning flash's brightness, unused.
  weather: vec4f,
  // The height map's projection, looking straight down: x and y across the square round the camera, depth
  // (top − height) / range, top and range the horizon pass's (passes/horizon.ts).
  heightMatrix: mat4x4f,
  // The horizon map's centre (world x, z) and side (m), and whether shadows carry on past the near map in it (0 or 1).
  horizon: vec4f,
  // The mirror image's pass cuts away what lies under the water's plane: the plane's unit normal, and
  // how far along it from the origin the cut lies (m). All zero in other passes.
  mirror: vec4f,
  // Where the cirrus stands, in metres along and across the wind aloft (Sky.cirrusDrift), and which way
  // that wind blows on average (a unit vector along x and z), which the cirrus streaks lie along.
  cloudWind: vec4f,
}

struct Object {
  model: mat4x4f,
  tint: vec4f,
  // material index, flags (OBJ_*), first bone + 1 (0 when not skinned), scar slot + 1 (0 when unscarred: Mesh.scars).
  misc: vec4u,
}

struct Material {
  // linear rgb, opacity.
  color: vec4f,
  // linear rgb, and in w the rim light (Material.rim).
  emissive: vec4f,
  // params: flags (MAT_*), the wear (Material.weathering) as a float's bits, the gloss (Material.gloss) as a
  // float's bits, and the weathering's seed (weathered.wgsl) as a float's bits.
  params: vec4u,
  // xy: added to the geometry's uv (Material.uvOffset), so a texture scrolls; zw spare.
  uvOffset: vec4f,
}

const MAT_LIT = 1u;
const MAT_VERTEX_COLORS = 2u;
const MAT_FOG = 4u;
const MAT_NORMAL_MAP = 8u;
const MAT_NORMAL_TONE = 16u;
const MAT_CRATERS = 32u;
const MAT_SNOW = 64u;
const MAT_MARSH = 128u;
const MAT_STONES = 256u;
const MAT_WORN = 512u;
const MAT_WALLS = 1024u;
const MAT_ASPHALT = 2048u;
const MAT_GROUND = 4096u;
const MAT_ROCK = 8192u;
const MAT_GLOW = 16384u;
const MAT_TERRAIN = 32768u;
const MAT_VESTS = 65536u;
const MAT_WEATHERED = 131072u;
const MAT_TANGENT_NORMALS = 262144u;
const MAT_GLASS = 524288u;
const MAT_SURFACE = 1048576u;
const MAT_MAP_CUSTOM = 2097152u;
const MAT_GRAIN = 4194304u;

// How much of the sun's light falls on a surface by the half-Lambert coordinate \`w\` (N·L × 0.5 + 0.5,
// 0 facing away, 1 facing it): from 0.38 in deep shade, rising straight to full light.
fn sunShare(w: f32) -> f32 {
  return mix(0.376, 1.0, clamp((w - 0.125) / 0.75, 0.0, 1.0));
}

// As \`sunShare\`, for the ground (Material.terrain): lower and flatter in shade and steepest across the
// middle, so a slope turned a little from the sun shows it. Straight lines through eight levels, written
// as ramps added up rather than as a table, as the Quest's shader has it.
fn groundShare(w: f32) -> f32 {
  let x = w * 8.0;
  return (90.0 + 10.0 * clamp(x - 0.5, 0.0, 1.0) + 15.0 * clamp(x - 1.5, 0.0, 1.0) + 25.0 * clamp(x - 2.5, 0.0, 1.0)
    + 40.0 * clamp(x - 3.5, 0.0, 1.0) + 28.0 * clamp(x - 4.5, 0.0, 1.0) + 27.0 * clamp(x - 5.5, 0.0, 1.0)
    + 20.0 * clamp(x - 6.5, 0.0, 1.0)) / 255.0;
}
const SNOW_COLOR = vec3f(0.93, 0.95, 0.98);
const SNOW_ROCK = vec3f(0.3, 0.31, 0.33);
const OBJ_RECEIVE_SHADOW = 1u;
const PI = 3.141592653589793;

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var<storage, read> objects: array<Object>;
@group(0) @binding(2) var<storage, read> materials: array<Material>;
// This frame's draws, in draw order: instance_index picks an entry, the entry picks the object record.
@group(0) @binding(3) var<storage, read> drawList: array<u32>;
// Skinning matrices (bone world × inverse bind) of every skinned mesh drawn this frame.
@group(0) @binding(4) var<storage, read> bones: array<mat4x4f>;

// How much of the last vertex skinned by \`modelMatrix\` follows bones the camera does not see
// (\`SkinnedMesh.hiddenBones\`), 0 to 1.
var<private> skinHidden: f32;

// The object's model matrix, or for a skinned object the weighted blend of its vertex's bones. A bone
// matrix carries whether the camera sees the bone in its first column's w: taken out into \`skinHidden\`.
fn modelMatrix(object: Object, joints: vec4u, weights: vec4f) -> mat4x4f {
  skinHidden = 0.0;
  if (object.misc.z == 0u) {
    return object.model;
  }
  let b = object.misc.z - 1u;
  var m = bones[b + joints.x] * weights.x + bones[b + joints.y] * weights.y + bones[b + joints.z] * weights.z + bones[b + joints.w] * weights.w;
  skinHidden = m[0].w;
  m[0].w = 0.0;
  return m;
}

// The inverse-transpose of the model's upper 3×3, up to scale: the cofactor matrix. Normals only need
// direction, so this handles non-uniform scale without a per-object normal matrix.
fn normalMatrix(m: mat4x4f) -> mat3x3f {
  let c0 = m[0].xyz;
  let c1 = m[1].xyz;
  let c2 = m[2].xyz;
  let cof = mat3x3f(cross(c1, c2), cross(c2, c0), cross(c0, c1));
  return cof * sign(dot(c0, cof[0]));
}

// A point in the world in the frame of an unskinned object with \`model\`, whose axes are square to one
// another (any rotation and scale, no shear): its own position there, without inverting the matrix.
fn toObject(m: mat4x4f, world: vec3f) -> vec3f {
  let q = world - m[3].xyz;
  return vec3f(dot(m[0].xyz, q) / dot(m[0].xyz, m[0].xyz), dot(m[1].xyz, q) / dot(m[1].xyz, m[1].xyz), dot(m[2].xyz, q) / dot(m[2].xyz, m[2].xyz));
}

${CRATERS_WGSL}
${SCARS_WGSL}
${LIGHTS_WGSL}
${SKY_WGSL}
${NOISE_WGSL}
`
