import { COMMON_WGSL } from '../materials/common.wgsl'
import { CLOUD_CYCLE, CLOUD_FIELD_SIZE, CLOUD_MAP_SIZE, CLOUD_TILE } from '../materials/sky.wgsl'
import { ATMOSPHERE_WGSL } from '../scene/atmosphere'
import * as mat4 from '../math/mat4'
import type { Mat4 } from '../math/mat4'
import type { Sky } from '../scene/sky'

const TRANSMITTANCE_SIZE = [256, 64] as const
const MULTI_SCATTER_SIZE = 32
const SKY_VIEW_SIZE = [192, 108] as const
const LUT_FORMAT: GPUTextureFormat = 'rgba16float'
/** The sky-view table is rebuilt when the sun's height (the sine of its elevation) moves by more than this. */
const SUN_MOVE = 2e-4

/** What the table-building shaders share: the atmosphere's matter and the transmittance table's layout. */
const ATMOSPHERE_FUNCTIONS = /* wgsl */ `
${ATMOSPHERE_WGSL}
const PI = 3.141592653589793;

struct Medium {
  rayleigh: vec3f,
  mie: f32,
  extinction: vec3f,
}

// The air, haze and ozone at \`h\` km up.
fn medium(h: f32) -> Medium {
  let r = exp(-h / ATMO_RAYLEIGH_HEIGHT);
  let m = exp(-h / ATMO_MIE_HEIGHT);
  let o = max(0.0, 1.0 - abs(h - ATMO_OZONE_CENTRE) / ATMO_OZONE_WIDTH);
  return Medium(ATMO_RAYLEIGH * r, ATMO_MIE_SCATTER * m, ATMO_RAYLEIGH * r + vec3f(ATMO_MIE_EXTINCTION * m) + ATMO_OZONE * o);
}

// How far a ray from radius \`r\` at cosine \`mu\` to the vertical goes to the sphere of radius \`big\`, km, or -1.
fn toSphere(r: f32, mu: f32, big: f32) -> f32 {
  let disc = r * r * (mu * mu - 1.0) + big * big;
  if (disc < 0.0) {
    return -1.0;
  }
  let s = sqrt(disc);
  let near = -r * mu - s;
  if (near > 0.0) {
    return near;
  }
  let far = -r * mu + s;
  return select(-1.0, far, far > 0.0);
}

// The horizontal distance from the ground's horizon to the atmosphere's top, km.
fn topHorizon() -> f32 {
  return sqrt(ATMO_TOP * ATMO_TOP - ATMO_BOTTOM * ATMO_BOTTOM);
}

// Where the transmittance table holds radius \`r\` and cosine \`mu\` (Bruneton's layout: fine near the horizon and the ground).
fn transmittanceUv(r: f32, mu: f32) -> vec2f {
  let big = topHorizon();
  let rho = sqrt(max(r * r - ATMO_BOTTOM * ATMO_BOTTOM, 0.0));
  let disc = r * r * (mu * mu - 1.0) + ATMO_TOP * ATMO_TOP;
  let d = max(-r * mu + sqrt(max(disc, 0.0)), 0.0);
  let dMin = ATMO_TOP - r;
  let dMax = rho + big;
  return vec2f((d - dMin) / (dMax - dMin), rho / big);
}

fn cornetteShanks(nu: f32, g: f32) -> f32 {
  let k = 3.0 / (8.0 * PI) * (1.0 - g * g) / (2.0 + g * g);
  return k * (1.0 + nu * nu) / pow(1.0 + g * g - 2.0 * g * nu, 1.5);
}
`

/** The share of sunlight that gets through the atmosphere from its top to each radius and angle. */
const TRANSMITTANCE_WGSL = /* wgsl */ `
${ATMOSPHERE_FUNCTIONS}
@group(0) @binding(0) var table: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
  let size = textureDimensions(table);
  if (id.x >= size.x || id.y >= size.y) {
    return;
  }
  let uv = (vec2f(id.xy) + 0.5) / vec2f(size);
  let big = topHorizon();
  let rho = big * uv.y;
  let r = sqrt(rho * rho + ATMO_BOTTOM * ATMO_BOTTOM);
  let dMin = ATMO_TOP - r;
  let dMax = rho + big;
  let d = dMin + uv.x * (dMax - dMin);
  let mu = select(clamp((big * big - rho * rho - d * d) / (2.0 * r * d), -1.0, 1.0), 1.0, d < 1e-4);
  let steps = 40u;
  let dt = d / f32(steps);
  var depth = vec3f(0.0);
  for (var i = 0u; i < steps; i++) {
    let t = (f32(i) + 0.5) * dt;
    let h = sqrt(r * r + t * t + 2.0 * r * t * mu) - ATMO_BOTTOM;
    depth += medium(h).extinction * dt;
  }
  textureStore(table, id.xy, vec4f(exp(-depth), 1.0));
}
`

/** Reading the transmittance table, for the two shaders after it. */
const READ_TRANSMITTANCE = /* wgsl */ `
@group(0) @binding(1) var transmittanceTable: texture_2d<f32>;
@group(0) @binding(2) var tableSampler: sampler;

// Sunlight reaching radius \`r\` from cosine \`mu\` to the vertical: none where the ground is in the way.
fn sunTransmittance(r: f32, mu: f32) -> vec3f {
  if (toSphere(r, mu, ATMO_BOTTOM) > 0.0) {
    return vec3f(0.0);
  }
  return textureSampleLevel(transmittanceTable, tableSampler, transmittanceUv(r, mu), 0.0).rgb;
}
`

/**
 * Light scattered more than once, per radius and sun angle, for a sun of illuminance 1: Hillaire's
 * Ψ_ms, the second order of scattering summed as a geometric series (his section 5.5).
 */
const MULTI_SCATTER_WGSL = /* wgsl */ `
${ATMOSPHERE_FUNCTIONS}
@group(0) @binding(0) var table: texture_storage_2d<rgba16float, write>;
${READ_TRANSMITTANCE}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
  let size = textureDimensions(table);
  if (id.x >= size.x || id.y >= size.y) {
    return;
  }
  let uv = (vec2f(id.xy) + 0.5) / vec2f(size);
  let muS = uv.x * 2.0 - 1.0;
  let r = ATMO_BOTTOM + uv.y * (ATMO_TOP - ATMO_BOTTOM);
  let sun = vec3f(sqrt(max(1.0 - muS * muS, 0.0)), muS, 0.0);
  let origin = vec3f(0.0, r, 0.0);
  let around = 8u;
  let steps = 20u;
  var second = vec3f(0.0);
  var transfer = vec3f(0.0);
  for (var i = 0u; i < around; i++) {
    for (var j = 0u; j < around; j++) {
      let cosT = 1.0 - 2.0 * (f32(i) + 0.5) / f32(around);
      let sinT = sqrt(max(1.0 - cosT * cosT, 0.0));
      let phi = 2.0 * PI * (f32(j) + 0.5) / f32(around);
      let dir = vec3f(sinT * cos(phi), cosT, sinT * sin(phi));
      let ground = toSphere(r, dir.y, ATMO_BOTTOM);
      let reach = select(toSphere(r, dir.y, ATMO_TOP), ground, ground > 0.0);
      let dt = reach / f32(steps);
      var through = vec3f(1.0);
      for (var s = 0u; s < steps; s++) {
        let p = origin + dir * ((f32(s) + 0.5) * dt);
        let rr = length(p);
        let m = medium(rr - ATMO_BOTTOM);
        let scatter = m.rayleigh + vec3f(m.mie);
        let ext = max(m.extinction, vec3f(1e-7));
        let step = exp(-ext * dt);
        let light = scatter * sunTransmittance(rr, dot(p / rr, sun)) / (4.0 * PI);
        second += through * (light - light * step) / ext;
        transfer += through * (scatter - scatter * step) / ext;
        through *= step;
      }
      if (ground > 0.0) {
        let p = origin + dir * ground;
        let rr = length(p);
        let mu = dot(p / rr, sun);
        second += through * sunTransmittance(rr, mu) * ATMO_GROUND_ALBEDO / PI * max(mu, 0.0);
      }
    }
  }
  let n = f32(around * around);
  second /= n;
  transfer /= n;
  textureStore(table, id.xy, vec4f(second / (1.0 - transfer), 1.0));
}
`

/**
 * The sky's radiance around the eye for every direction, for a sun of illuminance 1 at the height in
 * `params.x` (the sine of its elevation): Hillaire's sky-view table. See `skyViewUv` in sky.wgsl.
 */
const SKY_VIEW_WGSL = /* wgsl */ `
${ATMOSPHERE_FUNCTIONS}
@group(0) @binding(0) var table: texture_storage_2d<rgba16float, write>;
${READ_TRANSMITTANCE}
@group(0) @binding(3) var multiScatterTable: texture_2d<f32>;
@group(0) @binding(4) var<uniform> params: vec4f;

fn multiScatter(r: f32, mu: f32) -> vec3f {
  let uv = vec2f(mu * 0.5 + 0.5, (r - ATMO_BOTTOM) / (ATMO_TOP - ATMO_BOTTOM));
  return textureSampleLevel(multiScatterTable, tableSampler, uv, 0.0).rgb;
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
  let size = textureDimensions(table);
  if (id.x >= size.x || id.y >= size.y) {
    return;
  }
  let uv = (vec2f(id.xy) + 0.5) / vec2f(size);
  let r = ATMO_BOTTOM + ATMO_EYE;
  let horizon = sqrt(r * r - ATMO_BOTTOM * ATMO_BOTTOM);
  let beta = acos(horizon / r);
  let zenithHorizon = PI - beta;
  var zenith: f32;
  if (uv.y < 0.5) {
    let c = 1.0 - 2.0 * uv.y;
    zenith = zenithHorizon * (1.0 - c * c);
  } else {
    let c = uv.y * 2.0 - 1.0;
    zenith = zenithHorizon + beta * c * c;
  }
  let cosPhi = -(uv.x * uv.x * 2.0 - 1.0);
  let sinPhi = sqrt(max(1.0 - cosPhi * cosPhi, 0.0));
  let sinZ = sin(zenith);
  let dir = vec3f(cosPhi * sinZ, cos(zenith), sinPhi * sinZ);
  let muS = params.x;
  let sun = vec3f(sqrt(max(1.0 - muS * muS, 0.0)), muS, 0.0);
  let nu = dot(dir, sun);
  let rayleighPhase = 3.0 / (16.0 * PI) * (1.0 + nu * nu);
  let miePhase = cornetteShanks(nu, ATMO_MIE_G);
  let ground = toSphere(r, dir.y, ATMO_BOTTOM);
  let reach = select(toSphere(r, dir.y, ATMO_TOP), ground, ground > 0.0);
  let origin = vec3f(0.0, r, 0.0);
  let steps = 32u;
  var light = vec3f(0.0);
  var through = vec3f(1.0);
  var before = 0.0;
  for (var i = 0u; i < steps; i++) {
    // Samples crowd towards the eye, where the air is thick.
    let after = reach * pow((f32(i) + 1.0) / f32(steps), 2.0);
    let dt = after - before;
    let p = origin + dir * (before + 0.3 * dt);
    before = after;
    let rr = length(p);
    let mu = dot(p / rr, sun);
    let m = medium(rr - ATMO_BOTTOM);
    let ext = max(m.extinction, vec3f(1e-7));
    let step = exp(-ext * dt);
    let s = (m.rayleigh * rayleighPhase + vec3f(m.mie * miePhase)) * sunTransmittance(rr, mu) + (m.rayleigh + vec3f(m.mie)) * multiScatter(rr, mu);
    light += through * (s - s * step) / ext;
    through *= step;
  }
  textureStore(table, id.xy, vec4f(light, 1.0));
}
`

/** How far the slow noise warps the broad cover, a share of the cloud tile: how much the clouds' shapes boil. */
const CLOUD_WARP = 0.035
/** How far the slow noise lifts or sinks the cover locally, on its 0 to 1 scale: how much clouds form and melt. */
const CLOUD_LIFE = 0.3
/** How far the fine detail lifts or sinks the cover, on its 0 to 1 scale: the clouds' ragged, billowing edges. */
const CLOUD_FINE = 0.14
/**
 * The share of the sky the field's clouds cover is the weather's cover raised to this: a little less
 * than the cover says, most so in fair weather (0.39 draws as 0.27, 0.73 as 0.64), while an overcast
 * still closes. The domes' sides, seen toward the horizon, fill in more of the sky than the cover alone.
 */
const CLOUD_SHARE = 1.4
/** The field is worked out again when the clouds' clock has run this many seconds, or the cover moved by this much. */
const FIELD_EVERY = 0.1
const FIELD_COVER_MOVE = 1e-3

/**
 * The cover's density over one tile at this moment, from the cloud map and the clouds' clock: the
 * broad cover warped by the slow noise, its warp turning with the clock, and lifted or sunk where two
 * copies of the slow noise turning against each other agree, so clouds form, swell and melt away; the
 * fine detail frays it. All
 * of it repeats over the tile, so the field does too, and every motion is whole within `CLOUD_CYCLE`.
 */
const CLOUD_DENSITY_WGSL = /* wgsl */ `
@group(0) @binding(0) var cloudMap: texture_2d<f32>;
@group(0) @binding(1) var mapSampler: sampler;
@group(0) @binding(2) var density: texture_storage_2d<r32float, write>;
// The clouds' clock (seconds, wrapped over CLOUD_CYCLE) and the cover (0 to 1).
@group(0) @binding(3) var<uniform> params: vec4f;

const TAU = 6.283185307179586;
const CYCLE = ${CLOUD_CYCLE.toFixed(1)};
const WARP = ${CLOUD_WARP};
const LIFE = ${CLOUD_LIFE};
const FINE = ${CLOUD_FINE};

// An offset going round a circle of \`radius\` (a share of the tile) \`turns\` whole times a cycle, from \`phase\`.
fn swirl(turns: f32, phase: f32, radius: f32) -> vec2f {
  let a = TAU * turns * params.x / CYCLE + phase;
  return vec2f(cos(a), sin(a)) * radius;
}

fn slow(uv: vec2f) -> f32 {
  return textureSampleLevel(cloudMap, mapSampler, uv, 0.0).b;
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
  let size = textureDimensions(density);
  if (id.x >= size.x || id.y >= size.y) {
    return;
  }
  let uv = (vec2f(id.xy) + 0.5) / vec2f(size);
  let warp = vec2f(slow(uv + swirl(2.0, 0.0, 0.21)), slow(uv + swirl(3.0, 1.7, 0.17) + vec2f(0.5, 0.25))) - 0.5;
  let broad = textureSampleLevel(cloudMap, mapSampler, uv + warp * WARP, 0.0).r;
  let grow = slow(uv * 2.0 + swirl(3.0, 0.4, 0.3)) + slow(uv * 2.0 - swirl(2.0, 2.1, 0.3) + vec2f(0.31, 0.17)) - 1.0;
  // The fine detail, warped three times as hard as it is three times as fine.
  let fine = textureSampleLevel(cloudMap, mapSampler, uv * 3.0 + vec2f(0.37, 0.71) + warp * WARP * 3.0, 0.0).g;
  textureStore(density, id.xy, vec4f(broad + grow * LIFE + (fine - 0.5) * FINE, 0.0, 0.0, 1.0));
}
`

/**
 * The density smoothed over a square some 280 m across, from which the clouds' domes rise: the fine
 * detail and the noise's finest octaves fray a cloud's outline, but a dome over them would stand in
 * spikes like a range of mountains.
 */
const CLOUD_BLUR_WGSL = /* wgsl */ `
@group(0) @binding(0) var density: texture_2d<f32>;
@group(0) @binding(1) var blurred: texture_storage_2d<r32float, write>;

// The taps either side and the texels between them.
const TAPS = 3;
const STRIDE = 4;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
  let size = vec2i(textureDimensions(density));
  if (i32(id.x) >= size.x || i32(id.y) >= size.y) {
    return;
  }
  var sum = 0.0;
  for (var y = -TAPS; y <= TAPS; y++) {
    for (var x = -TAPS; x <= TAPS; x++) {
      let q = vec2i(id.xy) + vec2i(x, y) * STRIDE;
      sum += textureLoad(density, (q % size + size) % size, 0).r;
    }
  }
  let n = f32((2 * TAPS + 1) * (2 * TAPS + 1));
  textureStore(blurred, id.xy, vec4f(sum / n, 0.0, 0.0, 1.0));
}
`

/**
 * The cloud field: red the signed distance to the edge of the smoothed cover (metres, positive inside),
 * which the domes rise over; green the same for the cover in all its detail, the outline; blue and
 * alpha the unit way into the smoothed cloud along x and z. A distance is the density's height over the
 * edge at the present cover divided by its slope, which for noise evened out as the cover is reads true
 * near an edge whatever the cover: no distance baked at one level could follow the weather.
 */
const CLOUD_SHAPE_WGSL = /* wgsl */ `
@group(0) @binding(0) var density: texture_2d<f32>;
@group(0) @binding(1) var blurred: texture_2d<f32>;
@group(0) @binding(2) var field: texture_storage_2d<rgba16float, write>;
@group(0) @binding(3) var<uniform> params: vec4f;

// Metres a field texel spans, the texels either side a slope is taken over, and the farthest distance kept, metres.
const TEXEL = ${(CLOUD_TILE / CLOUD_FIELD_SIZE).toFixed(4)};
const SPAN = 6;
const FAR = 900.0;
const SHARE = ${CLOUD_SHARE.toFixed(2)};

fn at(t: texture_2d<f32>, p: vec2i) -> f32 {
  let size = vec2i(textureDimensions(t));
  return textureLoad(t, (p % size + size) % size, 0).r;
}

// The slope of \`t\` at \`p\`, per metre.
fn slopeOf(t: texture_2d<f32>, p: vec2i) -> vec2f {
  let dx = vec2i(SPAN, 0);
  let dz = vec2i(0, SPAN);
  return vec2f(at(t, p + dx) - at(t, p - dx), at(t, p + dz) - at(t, p - dz)) / (2.0 * f32(SPAN) * TEXEL);
}

fn distanceTo(n: f32, slope: vec2f) -> f32 {
  return clamp((n - (1.0 - pow(params.y, SHARE))) / max(length(slope), 1e-6), -FAR, FAR);
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
  let size = textureDimensions(field);
  if (id.x >= size.x || id.y >= size.y) {
    return;
  }
  let p = vec2i(id.xy);
  let smoothSlope = slopeOf(blurred, p);
  let steep = length(smoothSlope);
  let into = select(vec2f(0.0), smoothSlope / steep, steep > 1e-7);
  textureStore(field, p, vec4f(distanceTo(at(blurred, p), smoothSlope), distanceTo(at(density, p), slopeOf(density, p)), into));
}
`

/** One mip level of the cloud field from the one above it: each texel the mean of four. */
const CLOUD_MIP_WGSL = /* wgsl */ `
@group(0) @binding(0) var above: texture_2d<f32>;
@group(0) @binding(1) var below: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
  let size = textureDimensions(below);
  if (id.x >= size.x || id.y >= size.y) {
    return;
  }
  let p = vec2i(id.xy) * 2;
  let sum = textureLoad(above, p, 0) + textureLoad(above, p + vec2i(1, 0), 0) + textureLoad(above, p + vec2i(0, 1), 0) + textureLoad(above, p + vec2i(1, 1), 0);
  textureStore(below, id.xy, sum * 0.25);
}
`

/** Texels a side of the sky panorama: the upper half of the sky, folded into a square (`skyPanoramaUv`). */
export const PANORAMA_SIZE = 256

/**
 * The sky panorama: the sky's backdrop in every direction above the horizon, once a frame, for what
 * mirrors the sky (water) to read in one sample where working the sky out cost every one of its pixels
 * as much as the sky's own. The discs of the sun and the moon are left out, being too small for its
 * texels, and alpha says how much of them would show: a reader adds them exactly (`skyFrom`).
 */
const PANORAMA_WGSL = /* wgsl */ `
${COMMON_WGSL}

@group(1) @binding(0) var panorama: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
  let size = textureDimensions(panorama);
  if (id.x >= size.x || id.y >= size.y) {
    return;
  }
  let uv = (vec2f(id.xy) + 0.5) / vec2f(size);
  // The clouds a little blurred, as rippled water shows them.
  textureStore(panorama, id.xy, skyBackdrop(skyPanoramaDir(uv), 2.0));
}
`

/** The sky drawn behind the world: a triangle over the screen at the far plane, so only where nothing else drew. */
const DRAW_WGSL = /* wgsl */ `
${COMMON_WGSL}

struct SkyDraw {
  // From clip space to a direction out of the camera, in the world's axes.
  outward: mat4x4f,
}
@group(1) @binding(0) var<uniform> draw: SkyDraw;

struct SkyOut {
  @builtin(position) clip: vec4f,
  @location(0) ndc: vec2f,
}

@vertex
fn vs(@builtin(vertex_index) i: u32) -> SkyOut {
  let uv = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
  var out: SkyOut;
  out.ndc = uv * 2.0 - 1.0;
  // Reversed depth: 0 is the far plane, so the depth test passes only where nothing was drawn.
  out.clip = vec4f(out.ndc, 0.0, 1.0);
  return out;
}

@fragment
fn fs(in: SkyOut) -> @location(0) vec4f {
  let near = draw.outward * vec4f(in.ndc, 1.0, 1.0);
  let dir = normalize(near.xyz / near.w);
  // The cloud map's mip level, from how many of its texels a pixel spans there: before any branch.
  let texel = cloudTexel(dir);
  let span = max(length(dpdx(texel)), length(dpdy(texel)));
  let lod = clamp(log2(max(span, 1e-4)), 0.0, 7.0);
  return vec4f(skyColor(dir, lod), 1.0);
}
`

/** The sky's shaders, for checking them outside a browser. */
export const SKY_SHADERS = { transmittance: TRANSMITTANCE_WGSL, multiScatter: MULTI_SCATTER_WGSL, skyView: SKY_VIEW_WGSL, panorama: PANORAMA_WGSL, draw: DRAW_WGSL, cloudDensity: CLOUD_DENSITY_WGSL, cloudBlur: CLOUD_BLUR_WGSL, cloudShape: CLOUD_SHAPE_WGSL, cloudMip: CLOUD_MIP_WGSL }

/**
 * The sky's GPU side: the atmosphere's lookup tables (transmittance and multiple scattering once, the
 * sky-view table again whenever the sun has moved), the cloud map, the cloud field worked out from it
 * as the clouds' clock runs, and the draw of the sky itself. Its views are bound in the scene group
 * (bindings 9 to 12 and 14) for every shader's fog, cloud shadows and reflections.
 */
export class SkyPass {
  readonly skyView: GPUTexture
  readonly cloudMap: GPUTexture
  /** The cloud field (`CLOUD_SHAPE_WGSL`) with its mip chain, and a view of all of it. */
  readonly cloudField: GPUTexture
  readonly cloudFieldView: GPUTextureView
  private readonly cloudDensity: GPUTexture
  private readonly cloudBlur: GPUTexture
  private readonly densityPipeline: GPUComputePipeline
  private readonly blurPipeline: GPUComputePipeline
  private readonly shapePipeline: GPUComputePipeline
  private readonly mipPipeline: GPUComputePipeline
  private readonly densityGroup: GPUBindGroup
  private readonly blurGroup: GPUBindGroup
  private readonly shapeGroup: GPUBindGroup
  private readonly mipGroups: GPUBindGroup[] = []
  private readonly fieldParams: GPUBuffer
  private readonly fieldData = new Float32Array(4)
  private fieldTime = NaN
  private fieldCover = NaN
  readonly skySampler: GPUSampler
  readonly cloudSampler: GPUSampler
  /** The sky panorama (\`PANORAMA_WGSL\`), redrawn by \`drawPanorama\`. */
  readonly panorama: GPUTexture
  private readonly panoramaPipeline: GPUComputePipeline
  private readonly panoramaGroup: GPUBindGroup
  private readonly transmittance: GPUTexture
  private readonly multiScatter: GPUTexture
  private readonly transmittancePipeline: GPUComputePipeline
  private readonly multiScatterPipeline: GPUComputePipeline
  private readonly skyViewPipeline: GPUComputePipeline
  private readonly transmittanceGroup: GPUBindGroup
  private readonly multiScatterGroup: GPUBindGroup
  private readonly skyViewGroup: GPUBindGroup
  private readonly params: GPUBuffer
  private readonly paramsData = new Float32Array(4)
  private readonly drawPipeline: GPURenderPipeline
  /** The way out of the camera through each pixel (`setView`), for each view the sky is drawn in: the screen's, and a scope's picture. */
  private readonly drawUniforms: GPUBuffer[]
  private readonly drawData = new Float32Array(16)
  private readonly turned = mat4.create()
  private readonly drawGroups: GPUBindGroup[]
  private built = false
  private sunHeight = NaN

  constructor(private readonly device: GPUDevice, sceneLayout: GPUBindGroupLayout, sampleCount: number, colorFormat: GPUTextureFormat, depthFormat: GPUTextureFormat) {
    const usage = GPUTextureUsage.STORAGE_BINDING | GPUTextureUsage.TEXTURE_BINDING
    this.transmittance = device.createTexture({ label: 'sky transmittance', size: TRANSMITTANCE_SIZE, format: LUT_FORMAT, usage })
    this.multiScatter = device.createTexture({ label: 'sky multiple scattering', size: [MULTI_SCATTER_SIZE, MULTI_SCATTER_SIZE], format: LUT_FORMAT, usage })
    this.skyView = device.createTexture({ label: 'sky view', size: SKY_VIEW_SIZE, format: LUT_FORMAT, usage })
    this.skySampler = device.createSampler({ magFilter: 'linear', minFilter: 'linear', addressModeU: 'clamp-to-edge', addressModeV: 'clamp-to-edge' })
    this.cloudSampler = device.createSampler({ magFilter: 'linear', minFilter: 'linear', mipmapFilter: 'linear', addressModeU: 'repeat', addressModeV: 'repeat' })
    this.cloudMap = makeCloudMap(device)
    this.params = device.createBuffer({ label: 'sky view params', size: 16, usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST })

    const compute = (label: string, code: string) =>
      device.createComputePipeline({ label, layout: 'auto', compute: { module: device.createShaderModule({ label, code }), entryPoint: 'main' } })
    this.transmittancePipeline = compute('sky transmittance', TRANSMITTANCE_WGSL)
    this.multiScatterPipeline = compute('sky multiple scattering', MULTI_SCATTER_WGSL)
    this.skyViewPipeline = compute('sky view', SKY_VIEW_WGSL)
    this.transmittanceGroup = device.createBindGroup({
      layout: this.transmittancePipeline.getBindGroupLayout(0),
      entries: [{ binding: 0, resource: this.transmittance.createView() }],
    })
    this.multiScatterGroup = device.createBindGroup({
      layout: this.multiScatterPipeline.getBindGroupLayout(0),
      entries: [
        { binding: 0, resource: this.multiScatter.createView() },
        { binding: 1, resource: this.transmittance.createView() },
        { binding: 2, resource: this.skySampler },
      ],
    })
    this.skyViewGroup = device.createBindGroup({
      layout: this.skyViewPipeline.getBindGroupLayout(0),
      entries: [
        { binding: 0, resource: this.skyView.createView() },
        { binding: 1, resource: this.transmittance.createView() },
        { binding: 2, resource: this.skySampler },
        { binding: 3, resource: this.multiScatter.createView() },
        { binding: 4, resource: { buffer: this.params } },
      ],
    })

    const drawLayout = device.createBindGroupLayout({
      label: 'sky draw',
      entries: [{ binding: 0, visibility: GPUShaderStage.FRAGMENT, buffer: { type: 'uniform' } }],
    })
    const module = device.createShaderModule({ label: 'sky', code: DRAW_WGSL })
    this.drawPipeline = device.createRenderPipeline({
      label: 'sky',
      layout: device.createPipelineLayout({ bindGroupLayouts: [sceneLayout, drawLayout] }),
      vertex: { module, entryPoint: 'vs' },
      fragment: { module, entryPoint: 'fs', targets: [{ format: colorFormat }] },
      primitive: { topology: 'triangle-list' },
      depthStencil: { format: depthFormat, depthWriteEnabled: false, depthCompare: 'greater-equal' },
      multisample: { count: sampleCount },
    })
    this.drawUniforms = [0, 1].map(() => device.createBuffer({ label: 'sky draw', size: 64, usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST }))
    this.panorama = device.createTexture({ label: 'sky panorama', size: [PANORAMA_SIZE, PANORAMA_SIZE], format: 'rgba16float', usage })
    const panoramaLayout = device.createBindGroupLayout({
      label: 'sky panorama',
      entries: [{ binding: 0, visibility: GPUShaderStage.COMPUTE, storageTexture: { access: 'write-only', format: 'rgba16float' } }],
    })
    this.panoramaPipeline = device.createComputePipeline({
      label: 'sky panorama',
      layout: device.createPipelineLayout({ bindGroupLayouts: [sceneLayout, panoramaLayout] }),
      compute: { module: device.createShaderModule({ label: 'sky panorama', code: PANORAMA_WGSL }), entryPoint: 'main' },
    })
    this.panoramaGroup = device.createBindGroup({ layout: panoramaLayout, entries: [{ binding: 0, resource: this.panorama.createView() }] })
    this.drawGroups = this.drawUniforms.map((buffer) => device.createBindGroup({ layout: drawLayout, entries: [{ binding: 0, resource: { buffer } }] }))

    const levels = Math.log2(CLOUD_FIELD_SIZE) + 1
    this.cloudDensity = device.createTexture({ label: 'cloud density', size: [CLOUD_FIELD_SIZE, CLOUD_FIELD_SIZE], format: 'r32float', usage })
    this.cloudBlur = device.createTexture({ label: 'cloud density smoothed', size: [CLOUD_FIELD_SIZE, CLOUD_FIELD_SIZE], format: 'r32float', usage })
    this.cloudField = device.createTexture({ label: 'cloud field', size: [CLOUD_FIELD_SIZE, CLOUD_FIELD_SIZE], format: 'rgba16float', mipLevelCount: levels, usage })
    this.cloudFieldView = this.cloudField.createView()
    this.fieldParams = device.createBuffer({ label: 'cloud field params', size: 16, usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST })
    this.densityPipeline = compute('cloud density', CLOUD_DENSITY_WGSL)
    this.blurPipeline = compute('cloud blur', CLOUD_BLUR_WGSL)
    this.shapePipeline = compute('cloud shape', CLOUD_SHAPE_WGSL)
    this.mipPipeline = compute('cloud field mip', CLOUD_MIP_WGSL)
    this.densityGroup = device.createBindGroup({
      layout: this.densityPipeline.getBindGroupLayout(0),
      entries: [
        { binding: 0, resource: this.cloudMap.createView() },
        { binding: 1, resource: this.cloudSampler },
        { binding: 2, resource: this.cloudDensity.createView() },
        { binding: 3, resource: { buffer: this.fieldParams } },
      ],
    })
    this.blurGroup = device.createBindGroup({
      layout: this.blurPipeline.getBindGroupLayout(0),
      entries: [
        { binding: 0, resource: this.cloudDensity.createView() },
        { binding: 1, resource: this.cloudBlur.createView() },
      ],
    })
    const level = (mip: number) => this.cloudField.createView({ baseMipLevel: mip, mipLevelCount: 1 })
    this.shapeGroup = device.createBindGroup({
      layout: this.shapePipeline.getBindGroupLayout(0),
      entries: [
        { binding: 0, resource: this.cloudDensity.createView() },
        { binding: 1, resource: this.cloudBlur.createView() },
        { binding: 2, resource: level(0) },
        { binding: 3, resource: { buffer: this.fieldParams } },
      ],
    })
    for (let mip = 1; mip < levels; mip++) {
      this.mipGroups.push(device.createBindGroup({
        layout: this.mipPipeline.getBindGroupLayout(0),
        entries: [
          { binding: 0, resource: level(mip - 1) },
          { binding: 1, resource: level(mip) },
        ],
      }))
    }
  }

  /**
   * Builds the fixed tables the first time, the sky-view table again if the sun has moved since, and
   * the cloud field again if the clouds' clock or their cover has.
   */
  update(encoder: GPUCommandEncoder, sky: Sky) {
    this.updateField(encoder, sky)
    const height = sky.sunDir.y / (Math.hypot(sky.sunDir.x, sky.sunDir.y, sky.sunDir.z) || 1)
    const rebuild = !this.built || !(Math.abs(height - this.sunHeight) < SUN_MOVE)
    if (!rebuild) return
    this.sunHeight = height
    this.paramsData[0] = height
    this.device.queue.writeBuffer(this.params, 0, this.paramsData)
    const pass = encoder.beginComputePass({ label: 'sky tables' })
    if (!this.built) {
      this.built = true
      pass.setPipeline(this.transmittancePipeline)
      pass.setBindGroup(0, this.transmittanceGroup)
      pass.dispatchWorkgroups(Math.ceil(TRANSMITTANCE_SIZE[0] / 8), Math.ceil(TRANSMITTANCE_SIZE[1] / 8))
      pass.setPipeline(this.multiScatterPipeline)
      pass.setBindGroup(0, this.multiScatterGroup)
      pass.dispatchWorkgroups(MULTI_SCATTER_SIZE / 8, MULTI_SCATTER_SIZE / 8)
    }
    pass.setPipeline(this.skyViewPipeline)
    pass.setBindGroup(0, this.skyViewGroup)
    pass.dispatchWorkgroups(Math.ceil(SKY_VIEW_SIZE[0] / 8), Math.ceil(SKY_VIEW_SIZE[1] / 8))
    pass.end()
  }

  /** Works the cloud field out again, with its mip chain, if the clouds' clock or cover has moved. */
  private updateField(encoder: GPUCommandEncoder, sky: Sky) {
    if (Math.abs(sky.cloudTime - this.fieldTime) < FIELD_EVERY && Math.abs(sky.coverage - this.fieldCover) < FIELD_COVER_MOVE) return
    this.fieldTime = sky.cloudTime
    this.fieldCover = sky.coverage
    this.fieldData[0] = sky.cloudTime
    this.fieldData[1] = sky.coverage
    this.device.queue.writeBuffer(this.fieldParams, 0, this.fieldData)
    const pass = encoder.beginComputePass({ label: 'cloud field' })
    const groups = CLOUD_FIELD_SIZE / 8
    pass.setPipeline(this.densityPipeline)
    pass.setBindGroup(0, this.densityGroup)
    pass.dispatchWorkgroups(groups, groups)
    pass.setPipeline(this.blurPipeline)
    pass.setBindGroup(0, this.blurGroup)
    pass.dispatchWorkgroups(groups, groups)
    pass.setPipeline(this.shapePipeline)
    pass.setBindGroup(0, this.shapeGroup)
    pass.dispatchWorkgroups(groups, groups)
    pass.setPipeline(this.mipPipeline)
    let width = CLOUD_FIELD_SIZE
    for (const group of this.mipGroups) {
      width /= 2
      pass.setBindGroup(0, group)
      pass.dispatchWorkgroups(Math.ceil(width / 8), Math.ceil(width / 8))
    }
    pass.end()
  }

  /**
   * Sets the camera for this frame's draw of `view`: 0 the screen's, 1 a scope's. The sky is drawn by the
   * way each pixel looks, which is worked out with the camera at the origin: taking where the camera is
   * from a point on its near plane, both far from the world's origin, leaves too little of a direction
   * for a near plane close by or a narrow view, and the sky shakes.
   */
  setView(camera: { view: Mat4; projection: Mat4 }, view = 0) {
    const turned = mat4.copy(this.turned, camera.view)
    turned[12] = turned[13] = turned[14] = 0
    if (mat4.invert(this.drawData, mat4.multiply(turned, camera.projection, turned)) === null) return
    this.device.queue.writeBuffer(this.drawUniforms[view]!, 0, this.drawData)
  }

  /** Redraws the sky panorama for this frame's sky (the scene group holds the frame's uniforms). */
  drawPanorama(encoder: GPUCommandEncoder, sceneGroup: GPUBindGroup) {
    const pass = encoder.beginComputePass({ label: 'sky panorama' })
    pass.setPipeline(this.panoramaPipeline)
    pass.setBindGroup(0, sceneGroup)
    pass.setBindGroup(1, this.panoramaGroup)
    pass.dispatchWorkgroups(PANORAMA_SIZE / 8, PANORAMA_SIZE / 8)
    pass.end()
  }

  /** Draws the sky into `pass` (after the opaque world, before anything translucent). */
  draw(pass: GPURenderPassEncoder, sceneGroup: GPUBindGroup, view = 0) {
    pass.setPipeline(this.drawPipeline)
    pass.setBindGroup(0, sceneGroup)
    pass.setBindGroup(1, this.drawGroups[view]!)
    pass.draw(3)
  }

  destroy() {
    this.transmittance.destroy()
    this.multiScatter.destroy()
    this.skyView.destroy()
    this.cloudMap.destroy()
    this.cloudDensity.destroy()
    this.cloudBlur.destroy()
    this.cloudField.destroy()
    this.panorama.destroy()
  }
}

/**
 * The cloud map, all of it repeating across the tile and made once on the CPU with its mip chain:
 * - red: broad, billowing cover, six octaves of value noise evened out so that a cover of c clouds
 *   over a share c of the sky;
 * - green: finer detail, four octaves;
 * - blue: a slow noise, three octaves from two cells across, that warps the cover and makes and melts
 *   clouds (`CLOUD_DENSITY_WGSL`) and gathers the cirrus in patches;
 * - alpha: the cirrus's streaks, four octaves from cells eight times as long across as down.
 */
function makeCloudMap(device: GPUDevice): GPUTexture {
  const size = CLOUD_MAP_SIZE
  const levels = Math.log2(size) + 1
  const texture = device.createTexture({
    label: 'cloud map',
    size: [size, size],
    format: 'rgba8unorm',
    mipLevelCount: levels,
    usage: GPUTextureUsage.TEXTURE_BINDING | GPUTextureUsage.COPY_DST,
  })
  const texels = cloudMapTexels()
  let width = size
  let start = 0
  for (let level = 0; level < levels; level++) {
    const bytes = width * width * 4
    device.queue.writeTexture({ texture, mipLevel: level }, texels, { offset: start, bytesPerRow: width * 4 }, [width, width])
    start += bytes
    width = Math.max(1, width / 2)
  }
  return texture
}

/**
 * The cloud map's texels (`makeCloudMap`): `CLOUD_MAP_SIZE`² of four bytes, then each smaller level down
 * to one texel. The Quest's engine makes the same (`vkengine::clouds::map`), held to it by the checks
 * `quest-sky.spec.ts` writes.
 */
export function cloudMapTexels(): Uint8Array<ArrayBuffer> {
  const size = CLOUD_MAP_SIZE
  const levels = Math.log2(size) + 1
  const broad = fbm(size, 4, 4, 6, 0x5eed)
  const fine = fbm(size, 8, 8, 4, 0xc10d)
  const slow = fbm(size, 2, 2, 3, 0x51e7)
  const streaks = fbm(size, 2, 16, 4, 0xc122)
  equalize(broad)
  stretch(fine)
  stretch(slow)
  stretch(streaks)
  let total = 0
  for (let width = size; width >= 1; width /= 2) total += width * width * 4
  const out = new Uint8Array(total)
  let width = size
  let start = 0
  let channels = [broad, fine, slow, streaks]
  for (let level = 0; level < levels; level++) {
    for (let i = 0; i < width * width; i++) {
      for (let c = 0; c < 4; c++) out[start + i * 4 + c] = Math.round(channels[c]![i]! * 255)
    }
    start += width * width * 4
    if (width > 1) {
      channels = channels.map((values) => halve(values, width))
      width /= 2
    }
  }
  return out
}

/**
 * Repeating fractal value noise over a `size`² grid: `octaves` octaves from `across` cells along x and
 * `down` along y, each twice as fine and half as strong.
 */
function fbm(size: number, across: number, down: number, octaves: number, seed: number): Float32Array {
  const out = new Float32Array(size * size)
  let amplitude = 1
  for (let o = 0; o < octaves; o++) {
    const px = across << o
    const py = down << o
    const lattice = new Float32Array(px * py)
    for (let i = 0; i < lattice.length; i++) lattice[i] = hash(i + seed * 7919 + o * 104729)
    const sx = px / size
    const sy = py / size
    for (let y = 0; y < size; y++) {
      const fy = y * sy
      const iy = Math.floor(fy)
      const ty = smooth(fy - iy)
      const y0 = (iy % py) * px
      const y1 = ((iy + 1) % py) * px
      for (let x = 0; x < size; x++) {
        const fx = x * sx
        const ix = Math.floor(fx)
        const tx = smooth(fx - ix)
        const x0 = ix % px
        const x1 = (ix + 1) % px
        const a = lattice[y0 + x0]!, b = lattice[y0 + x1]!, c = lattice[y1 + x0]!, d = lattice[y1 + x1]!
        out[y * size + x]! += amplitude * (a + (b - a) * tx + (c - a) * ty + (a - b - c + d) * tx * ty)
      }
    }
    amplitude *= 0.5
  }
  return out
}

function smooth(t: number) {
  return t * t * t * (t * (t * 6 - 15) + 10)
}

/** A hash of an integer, 0 to 1. */
function hash(n: number): number {
  let h = Math.imul(n ^ 0x9e3779b9, 0x85ebca6b)
  h ^= h >>> 13
  h = Math.imul(h, 0xc2b2ae35)
  h ^= h >>> 16
  return (h >>> 0) / 4294967296
}

/** Replaces each value by its rank, 0 to 1, so the values are spread evenly. */
function equalize(values: Float32Array) {
  const order = new Uint32Array(values.length)
  for (let i = 0; i < order.length; i++) order[i] = i
  order.sort((a, b) => values[a]! - values[b]!)
  const last = values.length - 1
  const ranks = new Float32Array(values.length)
  for (let i = 0; i < order.length; i++) ranks[order[i]!] = i / last
  values.set(ranks)
}

/** Stretches the values to fill 0 to 1. */
function stretch(values: Float32Array) {
  let lo = Infinity, hi = -Infinity
  for (const v of values) {
    lo = Math.min(lo, v)
    hi = Math.max(hi, v)
  }
  const range = hi - lo || 1
  for (let i = 0; i < values.length; i++) values[i] = (values[i]! - lo) / range
}

/** A `width`² grid averaged down to half its width. */
function halve(values: Float32Array, width: number): Float32Array {
  const half = width / 2
  const out = new Float32Array(half * half)
  for (let y = 0; y < half; y++) {
    for (let x = 0; x < half; x++) {
      const i = y * 2 * width + x * 2
      out[y * half + x] = (values[i]! + values[i + 1]! + values[i + width]! + values[i + width + 1]!) / 4
    }
  }
  return out
}
