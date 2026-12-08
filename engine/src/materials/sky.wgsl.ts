import { ATMOSPHERE_WGSL } from '../scene/atmosphere'

/** Metres above the world's zero at which the cloud layer lies. */
export const CLOUD_HEIGHT = 1800
/** Metres the cloud map spans before it repeats. */
export const CLOUD_TILE = 6000
/** Texels a side of the cloud map's top level. */
export const CLOUD_MAP_SIZE = 256
/** Texels a side of the cloud field (`passes/sky.ts`): the clouds as they are this moment, over one tile. */
export const CLOUD_FIELD_SIZE = 512
/**
 * Seconds over which the clouds' shapes come round to where they began: the clouds' clock
 * (`Sky.cloudTime`) wraps over it, and every motion the field gives it is whole within it.
 */
export const CLOUD_CYCLE = 3600
/** Metres above the world's zero at which the thin, streaked cirrus lies, and the metres its streaks span before they repeat. */
export const CIRRUS_HEIGHT = 8000
export const CIRRUS_TILE = 12000

/**
 * The sky as every scene shader sees it (included in COMMON_WGSL): the atmosphere's radiance read from
 * the sky-view table (`passes/sky.ts`), the haze that colours the fog, the cloud layer and its shadow
 * on the ground, the sun, the moon and the stars. Needs the `Frame` struct before it.
 */
export const SKY_WGSL = /* wgsl */ `
${ATMOSPHERE_WGSL}

// The atmosphere's radiance around the eye for a sun of illuminance 1 (Hillaire's sky-view table).
@group(0) @binding(9) var skyView: texture_2d<f32>;
// The cloud map, all of it repeating: red is the broad cover, evened out so its values are spread
// uniformly over 0 to 1; green is finer detail; blue a slow noise that warps the cover and makes and
// melts clouds; alpha the cirrus's streaks, long along its first axis.
@group(0) @binding(10) var cloudMap: texture_2d<f32>;
@group(0) @binding(11) var skySampler: sampler;
@group(0) @binding(12) var cloudSampler: sampler;
// The cloud field, the clouds as they are this moment over one tile (\`passes/sky.ts\`): red the
// signed distance to the edge of the smoothed cover in metres (positive inside), which the domes rise
// over; green the same for the cover in all its detail, the outline; blue and alpha the unit way into
// the smoothed cloud along x and z.
@group(0) @binding(14) var cloudField: texture_2d<f32>;

const CLOUD_HEIGHT = ${CLOUD_HEIGHT.toFixed(1)};
const CLOUD_TILE = ${CLOUD_TILE.toFixed(1)};
const CLOUD_MAP_SIZE = ${CLOUD_MAP_SIZE.toFixed(1)};
const CIRRUS_HEIGHT = ${CIRRUS_HEIGHT.toFixed(1)};
const CIRRUS_TILE = ${CIRRUS_TILE.toFixed(1)};
// The most steps the ray takes through the cloud layer, each as far as the field says the nearest cloud is.
const CLOUD_STEPS = 10u;
// Twice the cloud layer's height over the radius of the world it curves around: a world much smaller
// than the Earth, so the clouds visibly bow down to the horizon some 40 km out.
const CLOUD_CURVE = 0.0045;
// The sun's and the moon's angular radii, radians: about twice and five times the real ones, so they read on screen.
const SUN_RADIUS = 0.0095;
const MOON_RADIUS = 0.022;
const MOON_COLOR = vec3f(0.92, 0.94, 1.0);
const LUMA = vec3f(0.2126, 0.7152, 0.0722);
// The haze's and the clouds' brightness past which their glare is held back, and how far above it they
// may still rise (see softCap): a large patch of sky far past white washes the picture out, and the
// light shafts' mask and the eye's adaptation read it as glare.
const HAZE_KNEE = 0.85;
const HAZE_ROOM = 0.35;
const CLOUD_KNEE = 1.0;
const CLOUD_ROOM = 0.45;

// \`c\` with its brightest channel above \`knee\` eased toward at most \`knee + room\`, keeping its hue. The
// brightest channel, not the luminance, as the output pass reads what burns white: a warm glow is mostly red.
fn softCap(c: vec3f, knee: f32, room: f32) -> vec3f {
  let l = max(c.r, max(c.g, c.b));
  if (l <= knee) {
    return c;
  }
  return c * (knee + room * (1.0 - exp(-(l - knee) / room))) / l;
}

// Where the sky-view table holds direction \`dir\`: across, the angle from the sun's bearing (fine near
// the sun); down, the angle from the zenith, fine near the horizon on both sides of it.
fn skyViewUv(dir: vec3f) -> vec2f {
  let r = ATMO_BOTTOM + ATMO_EYE;
  let horizon = sqrt(r * r - ATMO_BOTTOM * ATMO_BOTTOM);
  let beta = acos(horizon / r);
  let zenithHorizon = PI - beta;
  let zenith = acos(clamp(dir.y, -1.0, 1.0));
  var v: f32;
  if (zenith < zenithHorizon) {
    v = (1.0 - sqrt(max(1.0 - zenith / zenithHorizon, 0.0))) * 0.5;
  } else {
    v = sqrt(max((zenith - zenithHorizon) / beta, 0.0)) * 0.5 + 0.5;
  }
  let flatSun = frame.skySun.xz;
  let flatView = dir.xz;
  let lengths = length(flatSun) * length(flatView);
  let cosPhi = select(1.0, dot(flatSun, flatView) / lengths, lengths > 1e-6);
  return vec2f(sqrt(clamp(-cosPhi * 0.5 + 0.5, 0.0, 1.0)), v);
}

// The atmosphere along \`dir\`, tinted, with the night sky's glow under it.
fn skyAtmosphere(dir: vec3f) -> vec3f {
  let lut = textureSampleLevel(skyView, skySampler, skyViewUv(dir), 0.0).rgb;
  return lut * frame.skyTint.rgb + frame.skyNight.rgb;
}

// How grey the cloud cover makes the whole sky, 0 to 1.
fn overcast() -> f32 {
  return smoothstep(0.5, 0.92, frame.clouds.x) * 0.95;
}

// The sky toward \`dir\` with nothing in it, never looking below the horizon: what the fog fades to.
// The haze's glare round a low sun is many times brighter than the rest of the sky; past \`HAZE_KNEE\` it
// is held back (softCap), so it glows without washing the world out.
fn skyHaze(dir: vec3f) -> vec3f {
  let level = normalize(vec3f(dir.x, max(dir.y, 0.0), dir.z) + vec3f(0.0, 1e-4, 0.0));
  let c = softCap(skyAtmosphere(level), HAZE_KNEE, HAZE_ROOM);
  let grey = vec3f(dot(c, LUMA)) * vec3f(0.97, 0.99, 1.03);
  return mix(c, grey, overcast());
}

// What the cloud field holds at world \`xz\`, at its mip level \`lod\`: the signed distances to the edges
// of the smoothed cover and of the detailed one (metres, positive inside) and the unit way into the cloud.
fn cloudAt(xz: vec2f, lod: f32) -> vec4f {
  return textureSampleLevel(cloudField, cloudSampler, (xz + frame.clouds.yz) / CLOUD_TILE, lod);
}

// The shape the clouds take at the present cover: towering fair-weather cumulus with crisp edges under
// a light cover, broad stratocumulus as it fills, a flat soft overcast past it.
struct CloudForm {
  // How high the thickest cloud rises above the layer's flat base, metres.
  height: f32,
  // How far in from its edge a cloud reaches that height, metres: its dome's breadth.
  reach: f32,
  // How soft its edge is, metres.
  soft: f32,
}

fn cloudForm() -> CloudForm {
  let t = smoothstep(0.35, 0.85, frame.clouds.x);
  return CloudForm(mix(600.0, 150.0, t), mix(750.0, 1500.0, t), mix(25.0, 260.0, t));
}

// How high the cloud stands above the base, metres, \`s\` metres in from its edge: a dome a quarter of
// an ellipse across, standing up steeply from its edge and rounding over on top, as a cumulus does.
fn cloudTop(s: f32, form: CloudForm) -> f32 {
  let x = 1.0 - clamp(s / form.reach, 0.0, 1.0);
  return form.height * sqrt(1.0 - x * x);
}

// How far in from its edge the dome stands \`y\` metres above the base (cloudTop's inverse), metres.
fn cloudInset(y: f32, form: CloudForm) -> f32 {
  let k = min(y / form.height, 1.0);
  return form.reach * (1.0 - sqrt(1.0 - k * k));
}

// The least a cloud is thick, metres: a wisp outside the smoothed cover still has a body.
const CLOUD_WISP = 40.0;

// How far across a point \`y\` metres above the base is from the surface of the cloud field \`c\` describes,
// metres, negative outside: under the dome over the smoothed cover, and near the base inside the
// detailed outline, which higher up gives way to the dome (else its frayed edge would stand up the
// cloud's sides in streaks).
fn cloudGap(c: vec4f, y: f32, form: CloudForm) -> f32 {
  let dome = max(c.r - cloudInset(y, form), (CLOUD_WISP - y) * 3.0);
  return min(c.g + y * 2.0, dome);
}

// How much faster than the ray runs across the layer the gap to the surface can close as it climbs at
// \`rate\` metres a metre from \`y\` metres up: the dome draws in toward its top, and the outline gives way.
fn cloudClosing(y: f32, rate: f32, form: CloudForm) -> f32 {
  let k = min(y / form.height, 0.97);
  let inward = form.reach / form.height * k / sqrt(1.0 - k * k);
  return 1.0 + rate * max(inward, 3.0);
}

// How much of the light reaches \`world\` through the clouds, 0 to 1: the drifting shadows of the cloud
// layer, cast along the light (the sun, or the moon at night).
fn cloudShade(world: vec3f) -> f32 {
  let strength = frame.clouds.w;
  let l = frame.sunDir.xyz;
  if (strength <= 0.0 || frame.clouds.x <= 0.0 || l.y < 0.02) {
    return 1.0;
  }
  let t = max(CLOUD_HEIGHT - world.y, 0.0) / l.y;
  let xz = world.xz + l.xz * t;
  // A little blurred, as a shadow's edge is soft that far below its cloud; thin edges shade less than
  // the thick middles.
  let s = cloudAt(xz, 2.0).g;
  let soft = cloudForm().soft;
  return 1.0 - smoothstep(-soft - 80.0, soft + 220.0, s) * strength;
}

// How far along \`dir\` the eye meets the cloud layer, metres, bowed over a small world (see CLOUD_CURVE).
fn cloudDistance(dir: vec3f) -> f32 {
  let h = max(CLOUD_HEIGHT - frame.cameraPos.y, 50.0);
  let mu = max(dir.y, 0.0);
  return 2.0 * h / (mu + sqrt(mu * mu + CLOUD_CURVE));
}

// Where along the cloud map \`dir\` meets the layer, in texels of its top level: for the mip level, by derivatives.
fn cloudTexel(dir: vec3f) -> vec2f {
  let xz = frame.cameraPos.xz + dir.xz * cloudDistance(dir);
  return (xz + frame.clouds.yz) / CLOUD_TILE * CLOUD_MAP_SIZE;
}

// The cloud layer along \`dir\`, lit by the sun and the moon over the sky's glow: colour and cover.
// \`behind\` is the sky it is drawn over, which the furthest clouds fade into; \`lod\` the cloud map's mip
// level where the ray meets the layer.
//
// The field says how far in from its edge each point of the layer is (a signed distance), and a cloud
// rises from its flat base in a dome over the smoothed distance (\`cloudTop\`), inside its detailed
// outline. From any point, then, the field gives how far across the nearest cloud's surface lies
// (\`cloudGap\`), and the ray is traced through the layer by it: each step as far as that, so overhead
// it meets the base at once and toward the horizon it finds the sides and tops of clouds further on,
// landing on them rather than on fixed slices. Its nearest pass by a cloud it misses gives an edge as
// sharp as a pixel allows and no sharper.
fn cloudLayer(dir: vec3f, lod: f32, behind: vec3f) -> vec4f {
  if (dir.y <= 0.0 || frame.clouds.x <= 0.0) {
    return vec4f(0.0);
  }
  let form = cloudForm();
  let t = cloudDistance(dir);
  let base = frame.cameraPos.xz + dir.xz * t;
  // A field texel is half a map texel.
  let fieldLod = lod + 1.0;
  // How wide a pixel is up there, metres: an edge is softened over at least that, so it does not shimmer.
  let pixel = exp2(lod) * CLOUD_TILE / CLOUD_MAP_SIZE;
  let soft = max(form.soft, pixel * 0.7);
  // How many metres the ray climbs through the layer for each it runs across it. The layer bows away
  // over a small world, so far off the ray climbs through it faster than its own slope says.
  let h = max(CLOUD_HEIGHT - frame.cameraPos.y, 50.0);
  let climb = max(dir.y + CLOUD_CURVE * t / (2.0 * h), 0.02);
  let level = length(dir.xz);
  let across = select(vec2f(0.0), dir.xz / level, level > 1e-5);
  let rate = climb / max(level, 1e-5);

  var run = 0.0;
  var best = -1e9;
  var hitRun = 0.0;
  var hit = vec4f(0.0, -1e3, 0.0, 0.0);
  for (var i = 0u; i < CLOUD_STEPS; i++) {
    let y = run * rate;
    if (y > form.height) {
      break;
    }
    let c = cloudAt(base + across * run, fieldLod);
    let g = cloudGap(c, y, form);
    if (g > best) {
      best = g;
      hitRun = run;
      hit = c;
    }
    if (g > 0.0) {
      break;
    }
    // On by the distance to the surface, a little short of it, as the surface draws in while the ray climbs.
    run += max(-g * 0.8 / cloudClosing(y, rate, form), 15.0);
  }
  let alpha = smoothstep(-2.0 * soft, 0.0, best);
  if (alpha <= 0.002) {
    return vec4f(0.0);
  }
  let hitY = hitRun * rate;

  let s = max(hit.r, 0.0);
  let top = max(cloudTop(s, form), CLOUD_WISP);
  // Seen from under it, the flat base; from afar, the dome over it, rounding off toward the edge.
  let under = 1.0 - smoothstep(0.0, form.height * 0.12, hitY);
  let into = hit.ba;
  let x = 1.0 - clamp(s / form.reach, 0.0, 1.0);
  let slope = clamp(form.height / form.reach * x / sqrt(max(1.0 - x * x, 1e-4)), 0.0, 6.0);
  let dome = normalize(vec3f(-into.x * slope, 1.0, -into.y * slope));
  let normal = normalize(mix(dome, vec3f(0.0, -1.0, 0.0), under));

  let sun = frame.skySun.xyz;
  let sunFlat = select(vec2f(0.0), normalize(sun.xz), dot(sun.xz, sun.xz) > 1e-6);
  let sunClimb = sun.y / max(length(sun.xz), 0.05);
  let at = base + across * hitRun;
  // Light from above comes down through the cloud over the point; light from the side is cut off by the
  // clouds standing between it and the sun.
  let through = max(top - hitY, 0.0) / max(sun.y, 0.15);
  var blocked = 0.0;
  for (var j = 1u; j <= 2u; j++) {
    let d = f32(j) * f32(j) * 140.0;
    let c = cloudAt(at + sunFlat * d, fieldLod);
    blocked += clamp((cloudTop(c.r, form) - hitY - d * sunClimb) / form.height, 0.0, 1.0);
  }
  // How low the sun is: the glow of a sunset.
  let low = 1.0 - smoothstep(0.04, 0.4, sun.y);
  // A low sun shines in under the layer and lights the bases, the thin edges most, which glow.
  let glow = low * under * mix(0.3, 0.95, exp(-max(hit.g, 0.0) / 250.0));
  let reach = max(exp(-through / 700.0) * exp(-blocked * 1.2), glow);
  // Light scattered on and on through the cloud keeps a thick one from going black.
  let deep = exp(-through / 2500.0);
  // Under an overcast the light is spread flat through the whole layer.
  let facing = mix(mix(0.35 + 0.65 * max(dot(normal, sun), 0.0), 0.7, under), 0.65, overcast());
  let nu = max(dot(dir, sun), 0.0);
  // Light scattered forward through a thin edge: the silver lining toward the sun.
  let edge = exp(-max(hit.g, 0.0) / 45.0);
  let lining = 1.0 + edge * (1.8 * pow(nu, 12.0) + 0.6 * pow(nu, 3.0));
  // A thin edge seen with the sun behind the eye scatters little back at it: the dark rim round a lit cloud.
  let powder = 1.0 - 0.35 * edge * (1.0 - nu) * (1.0 - under);
  let lit = (reach * facing + 0.4 * deep) * lining * powder;
  // A little less saturated than the light itself: a red sun makes pink and orange clouds, not pure red ones.
  let light = mix(vec3f(dot(frame.skyLight.rgb, LUMA)), frame.skyLight.rgb, 0.82);
  let sunlight = light * lit * (1.0 + 0.5 * low);
  let moonlight = frame.sunColor.rgb * frame.skyLight.w * 0.35 * (reach * facing + 0.2);
  // The sky lights the tops more than the bases, which see the darker ground.
  let ambient = (skyAtmosphere(vec3f(0.0, 1.0, 0.0)) * 1.1 + frame.skyNight.rgb * 1.5) * mix(0.62, 1.08, normal.y * 0.5 + 0.5);
  var c = sunlight + moonlight + ambient;
  // Overcast is a flat grey, darker where it is thick.
  let thick = clamp(top / form.height, 0.0, 1.0);
  c = mix(c, vec3f(dot(c, LUMA)), overcast() * 0.9) * (1.0 - overcast() * (0.25 + 0.2 * thick));
  // Bright edges round the sun are held back as the haze is, so they glow without flooding the picture.
  c = softCap(c, CLOUD_KNEE, CLOUD_ROOM);
  // Far ones sink into the haze along the horizon.
  let far = smoothstep(4000.0, 60000.0, t);
  c = mix(c, behind, far * 0.8);
  return vec4f(c, alpha * mix(1.0, 0.55, far) * smoothstep(0.0, 0.04, dir.y));
}

// The thin cirrus high above the cloud layer along \`dir\`: colour and cover. Streaks drawn out along the
// wind aloft, in patches, most in fair weather and gone under an overcast.
fn cirrusLayer(dir: vec3f, lod: f32, behind: vec3f) -> vec4f {
  if (dir.y <= 0.0) {
    return vec4f(0.0);
  }
  let amount = 1.0 - smoothstep(0.5, 0.85, frame.clouds.x);
  if (amount <= 0.0) {
    return vec4f(0.0);
  }
  let h = max(CIRRUS_HEIGHT - frame.cameraPos.y, 500.0);
  let mu = dir.y;
  let t = 2.0 * h / (mu + sqrt(mu * mu + CLOUD_CURVE * h / CLOUD_HEIGHT));
  let p = frame.cameraPos.xz + dir.xz * t;
  let wind = frame.cloudWind.zw;
  let q = vec2f(dot(p, wind), dot(p, vec2f(-wind.y, wind.x))) + frame.cloudWind.xy;
  // The cloud map's level here from the cumulus's: further off, and on a tile twice the size.
  let level = clamp(lod + log2(t / max(cloudDistance(dir), 1.0)) - 1.0, 0.0, 7.0);
  let streak = textureSampleLevel(cloudMap, cloudSampler, q / CIRRUS_TILE, level).a;
  let patches = textureSampleLevel(cloudMap, cloudSampler, q / CIRRUS_TILE * 0.5 + vec2f(0.13, 0.61), level + 1.0).b;
  let a = smoothstep(0.52, 0.85, streak) * smoothstep(0.35, 0.7, patches) * amount * 0.55;
  if (a <= 0.002) {
    return vec4f(0.0);
  }
  let sun = frame.skySun.xyz;
  let nu = max(dot(dir, sun), 0.0);
  let light = mix(vec3f(dot(frame.skyLight.rgb, LUMA)), frame.skyLight.rgb, 0.9);
  let ambient = skyAtmosphere(vec3f(0.0, 1.0, 0.0)) * 1.2 + frame.skyNight.rgb * 1.5;
  // Ice crystals: bright, and brighter still near the sun.
  var c = light * (0.8 + 1.2 * pow(nu, 6.0)) + ambient + frame.sunColor.rgb * frame.skyLight.w * 0.3;
  c = softCap(c, CLOUD_KNEE, CLOUD_ROOM);
  let far = smoothstep(8000.0, 90000.0, t);
  c = mix(c, behind, far * 0.85);
  return vec4f(c, a * (1.0 - far * 0.7) * smoothstep(0.0, 0.06, dir.y));
}

fn starHash(p: vec3f) -> vec3f {
  var q = fract(p * vec3f(0.1031, 0.1030, 0.0973));
  q += dot(q, q.yxz + 33.33);
  return fract((q.xxy + q.yxx) * q.zyx);
}

// The night sky toward \`dir\`: stars that twinkle, and the faint band of the Milky Way. They turn with the
// night about a pole tilted 30° off the zenith toward -z.
fn starField(dir: vec3f) -> vec3f {
  let pole = vec3f(0.0, 0.866, -0.5);
  let a = frame.skyNight.w;
  let v = dir * cos(a) + cross(pole, dir) * sin(a) + pole * dot(pole, dir) * (1.0 - cos(a));
  let p = v * 110.0;
  let cell = floor(p);
  let h = starHash(cell);
  var c = vec3f(0.0);
  if (h.z < 0.22) {
    let centre = cell + 0.3 + 0.4 * starHash(cell + 17.0);
    let off = centre - p;
    let across = off - v * dot(off, v);
    let glow = exp(-dot(across, across) / 0.012);
    let bright = 0.05 + pow(h.x, 7.0) * 4.0;
    let twinkle = 0.75 + 0.25 * sin(frame.fog.w * (1.5 + h.y * 4.0) + h.x * 61.0);
    c = mix(vec3f(0.72, 0.84, 1.12), vec3f(1.12, 0.95, 0.75), h.y) * bright * twinkle * glow;
  }
  // The Milky Way: a band about a great circle, clumped by the cloud map.
  let band = dot(v, normalize(vec3f(0.35, 0.55, 0.76)));
  let dust = textureSampleLevel(cloudMap, cloudSampler, v.xz * 0.45 + v.y * 0.3, 1.0).r;
  c += vec3f(0.025, 0.03, 0.045) * exp(-band * band / 0.025) * (0.3 + dust * 1.2);
  return c;
}

// The sun's disc, darker at its limb, and the glare close round it, through the atmosphere's colour.
fn sunDisc(dir: vec3f) -> vec3f {
  let sun = frame.skySun.xyz;
  let c = dot(dir, sun);
  if (c <= 0.0) {
    return vec3f(0.0);
  }
  // The sine of the angle off the sun, exact where an arccosine of the dot product would be ragged.
  let s = length(cross(dir, sun)) / SUN_RADIUS;
  let disc = 1.0 - smoothstep(0.85, 1.0, s);
  let limb = 1.0 - 0.45 * (1.0 - sqrt(max(1.0 - s * s, 0.0)));
  let glare = pow(c, 3000.0) * 0.8 + pow(c, 220.0) * 0.06;
  return frame.skyLight.rgb * (disc * limb * frame.skySun.w + glare);
}

// The moon's disc lit from the side its phase says, with darker seas and a faint halo.
fn moonDisc(dir: vec3f) -> vec3f {
  let m = frame.moon.xyz;
  let c = dot(dir, m);
  if (c <= 0.0) {
    return vec3f(0.0);
  }
  let halo = MOON_COLOR * (pow(c, 400.0) * 0.12 + pow(c, 30.0) * 0.012);
  let s = length(cross(dir, m)) / MOON_RADIUS;
  if (s > 1.0) {
    return halo;
  }
  let side = select(vec3f(1.0, 0.0, 0.0), vec3f(0.0, 1.0, 0.0), abs(m.y) < 0.99);
  let right = normalize(cross(m, side));
  let upward = cross(right, m);
  let q = vec2f(dot(dir, right), dot(dir, upward)) / MOON_RADIUS;
  let z = sqrt(max(1.0 - dot(q, q), 0.0));
  let n = right * q.x + upward * q.y - m * z;
  let phase = frame.moon.w;
  let light = -m * cos(phase) + right * sin(phase);
  let lit = smoothstep(-0.04, 0.12, dot(n, light));
  let seas = textureSampleLevel(cloudMap, cloudSampler, q * 0.16 + vec2f(0.31, 0.57), 0.0).r;
  let albedo = mix(0.6, 1.0, smoothstep(0.3, 0.7, seas));
  let edge = 1.0 - smoothstep(0.9, 1.0, s);
  return MOON_COLOR * albedo * (lit * 2.2 + 0.03) * edge + halo;
}

// The sun's and the moon's discs toward \`dir\`, as bright as the sky shows them, before clouds cover them.
fn skyDiscs(dir: vec3f) -> vec3f {
  let above = smoothstep(-0.005, 0.02, dir.y);
  var c = vec3f(0.0);
  if (frame.skyLight.w > 0.0) {
    c += moonDisc(dir) * frame.skyLight.w * above * mix(0.25, 1.0, 1.0 - overcast());
  }
  // Behind a full overcast there is no sun to see.
  return c + sunDisc(dir) * above * (1.0 - smoothstep(0.6, 0.92, frame.clouds.x));
}

// The sky toward \`dir\` without the sun's and the moon's discs and before its glare is held back: the
// atmosphere, the stars, the clouds, a rainbow and lightning. Alpha is how much of a disc there would
// show through the clouds. \`lod\` is the cloud map's mip level there.
fn skyBackdrop(dir: vec3f, lod: f32) -> vec4f {
  let haze = skyHaze(dir);
  var c = haze;
  let above = smoothstep(-0.005, 0.02, dir.y);
  if (frame.skyTint.w > 0.0) {
    c += starField(dir) * frame.skyTint.w * above * (1.0 - overcast());
  }
  let cirrus = cirrusLayer(dir, lod, haze);
  c = mix(c, cirrus.rgb, cirrus.a);
  let cloud = cloudLayer(dir, lod, haze);
  c = mix(c, cloud.rgb, cloud.a);
  if (frame.weather.y > 0.0) {
    c += rainbow(dir) * above;
  }
  // Lightning lights the whole sky, the clouds most.
  c += frame.weather.z * vec3f(0.7, 0.75, 0.95) * (0.25 + cloud.a * 0.45);
  return vec4f(c, (1.0 - cloud.a) * (1.0 - cirrus.a * 0.5));
}

// The sky from its backdrop and the discs behind it, its glare held under where light burns white so
// lightning flashes rather than glows.
fn skyFrom(dir: vec3f, backdrop: vec4f) -> vec3f {
  return softCap(backdrop.rgb + skyDiscs(dir) * backdrop.a, CLOUD_KNEE, CLOUD_ROOM);
}

// Everything in the sky toward \`dir\`: the atmosphere, the stars, moon and sun, and the clouds over them.
// \`lod\` is the cloud map's mip level there.
fn skyColor(dir: vec3f, lod: f32) -> vec3f {
  return skyFrom(dir, skyBackdrop(dir, lod));
}

// Where \`dir\` lies in the sky panorama (\`passes/sky.ts\`): the upper half of the sphere folded flat
// into a square, a diamond at the zenith's centre and the horizon round its edge. Below the horizon is
// the horizon.
fn skyPanoramaUv(dir: vec3f) -> vec2f {
  let d = vec3f(dir.x, max(dir.y, 0.0), dir.z);
  let p = d.xz / max(abs(d.x) + d.y + abs(d.z), 1e-6);
  return vec2f(p.x + p.y, p.x - p.y) * 0.5 + 0.5;
}

// The direction a texel of the panorama looks, at \`uv\` (0 to 1): the inverse of \`skyPanoramaUv\`.
fn skyPanoramaDir(uv: vec2f) -> vec3f {
  let ab = uv * 2.0 - 1.0;
  let p = vec2f(ab.x + ab.y, ab.x - ab.y) * 0.5;
  return normalize(vec3f(p.x, max(0.0, 1.0 - abs(p.x) - abs(p.y)), p.y));
}

// The rainbow opposite the sun: the primary bow from violet at 40.6° to red at 42.3° from the point
// opposite it, a faint secondary with its colours reversed from 50° to 53.5°, and the sky a little
// brighter inside the bow than between the two.
fn rainbow(dir: vec3f) -> vec3f {
  let sun = frame.skySun.xyz;
  if (sun.y < 0.0) {
    return vec3f(0.0);
  }
  let angle = acos(clamp(dot(dir, -sun), -1.0, 1.0));
  let primary = (angle - 0.7086) / (0.7383 - 0.7086);
  let secondary = (0.9338 - angle) / (0.9338 - 0.8727);
  let light = dot(frame.skyLight.rgb, LUMA);
  var c = spectrum(primary) * band(primary) + spectrum(secondary) * band(secondary) * 0.35;
  c += vec3f(0.06) * (1.0 - smoothstep(0.55, 0.7086, angle)) * smoothstep(0.2, 0.6, angle);
  return c * light * frame.weather.y * 0.45;
}

// How much of a bow is at \`t\` across its width (0 its inner edge, 1 its outer), soft at both edges.
fn band(t: f32) -> f32 {
  return smoothstep(-0.25, 0.1, t) * (1.0 - smoothstep(0.9, 1.25, t));
}

// A rainbow's colour at \`t\` across it: violet, blue, green, yellow, red.
fn spectrum(t: f32) -> vec3f {
  let r = smoothstep(0.35, 0.75, t) + 0.35 * (1.0 - smoothstep(0.0, 0.2, t));
  let g = 1.0 - smoothstep(0.0, 0.42, abs(t - 0.55));
  let b = 1.0 - smoothstep(0.2, 0.55, t);
  return vec3f(r, g, b);
}


// How much of the view to \`world\` is fog, 0 to 1: the distance fog that hides the world's edge, with
// the low mist (exponential in height, integrated along the view) over it.
fn fogAmount(world: vec3f, viewDepth: f32) -> f32 {
  var f = smoothstep(frame.fog.x, frame.fog.y, viewDepth);
  let density = frame.heightFog.x;
  if (density > 0.0) {
    let v = world - frame.cameraPos.xyz;
    let k = frame.heightFog.z;
    let a = density * exp(-max(k * (frame.cameraPos.y - frame.heightFog.y), -8.0));
    let ky = k * v.y;
    let integral = a * length(v) * select((1.0 - exp(-ky)) / ky, 1.0, abs(ky) < 1e-3);
    f = 1.0 - (1.0 - f) * exp(-integral);
  }
  return f;
}

// What the fog toward \`world\` is coloured: the sky behind it when there is one, else the flat fog colour.
fn fogTint(world: vec3f) -> vec3f {
  if (frame.heightFog.w < 0.5) {
    return frame.fogColor.rgb;
  }
  return skyHaze(normalize(world - frame.cameraPos.xyz));
}
`
