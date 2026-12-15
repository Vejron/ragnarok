import { COMMON_WGSL } from '../materials/common.wgsl'

/** Texels across a layer of the muzzle's book. */
export const MUZZLE_BOOK_SIZE = 256
/**
 * The book's layers, each holding four pictures, one in each channel: a flash seen from the side, a
 * flash seen down the bore, and the jets out of a muzzle brake's ports.
 */
export const MUZZLE_SIDE = 0
export const MUZZLE_FRONT = 1
export const MUZZLE_BRAKE = 2
export const MUZZLE_LAYERS = 3

/** What one of the flashes' records is, in floats; matches `Card` below. */
export const MUZZLE_CARD_FLOATS = 16

/** The noise both the bake and nothing else use: smooth value noise and its sum over octaves. */
const NOISE_WGSL = /* wgsl */ `
fn hash2(p: vec2f) -> f32 {
  var q = fract(vec3f(p.x, p.y, p.x) * 0.1031);
  q += dot(q, q.yzx + 33.33);
  return fract((q.x + q.y) * q.z);
}

fn noise2(p: vec2f) -> f32 {
  let i = floor(p);
  let f = fract(p);
  let u = f * f * (3.0 - 2.0 * f);
  return mix(mix(hash2(i), hash2(i + vec2f(1.0, 0.0)), u.x), mix(hash2(i + vec2f(0.0, 1.0)), hash2(i + vec2f(1.0, 1.0)), u.x), u.y);
}

fn fbm(p: vec2f) -> f32 {
  var sum = 0.0;
  var weight = 0.5;
  var q = p;
  for (var i = 0; i < 4; i++) {
    sum += noise2(q) * weight;
    q = q * 2.03 + vec2f(17.1, 9.7);
    weight *= 0.5;
  }
  return sum / 0.9375;
}
`

/**
 * Bakes the muzzle's book: each layer's four pictures, one to a channel, as heat from 0 to 1, stored
 * as its square root so the faint rims are not banded. Every picture falls to nothing well inside its
 * square, so a card's edge is never seen.
 *
 * The side's x runs from the muzzle (0) to the flame's tip (1) and its y across the bore (0.5 is the
 * bore). The front's square is centred on the bore. The brake's is centred on the ports, its y across
 * the bore, the jets going out either way.
 */
export const MUZZLE_BAKE_WGSL = /* wgsl */ `
${NOISE_WGSL}

@group(0) @binding(0) var book: texture_storage_2d_array<rgba8unorm, write>;

// A flame seen from the side, the bore along x: a white-hot neck out of the muzzle, a bright knot where
// the gas first chokes (the shock's diamond), and past it a wider plume torn by the air into ragged
// licks and gaps, cooling toward its tip. A few thin spikes sweep forward out of the neck, the star's
// petals seen edge on.
fn side(uv: vec2f, seed: f32) -> f32 {
  let x = uv.x;
  let y = (uv.y - 0.5) * 2.0;
  // The plume is warped by the air, more the further it has gone.
  let warp = vec2f(fbm(vec2f(x * 4.0 + seed * 5.0, y * 3.0)), fbm(vec2f(x * 4.0 - seed * 3.0, y * 3.0 + 7.0))) - 0.5;
  let q = vec2f(x, y) + warp * vec2f(0.08, 0.22) * smoothstep(0.05, 0.5, x);
  // Its width along the bore, as a share of the square's half height: the neck, the knot and the plume.
  let tip = mix(0.8, 0.94, hash2(vec2f(seed, 3.0)));
  let at = mix(0.14, 0.22, hash2(vec2f(seed, 5.0)));
  let neck = 0.07 + 0.12 * smoothstep(0.0, at, q.x);
  let knot = 0.2 * exp(-pow((q.x - at) / 0.05, 2.0));
  let swell = clamp((q.x - at * 0.6) / (tip - at * 0.6), 0.0, 1.0);
  let plume = mix(0.38, 0.56, hash2(vec2f(seed, 7.0))) * pow(sin(swell * 3.14159), 0.7) * (1.0 - swell * 0.35);
  let width = max(max(neck, knot), plume);
  let across = abs(q.y) / max(width, 1e-3);
  // Torn into licks along the flow, and into gaps the further out and the further off the bore.
  let flow = fbm(vec2f(q.x * 5.0 - seed * 9.0, q.y * 6.0 + seed));
  let torn = smoothstep(0.3, 0.65, flow + (1.0 - across) * 0.45 - smoothstep(0.25, 1.0, x) * 0.35);
  var heat = (1.0 - smoothstep(0.25, 1.0, across)) * torn * mix(0.85, 0.35, smoothstep(at, tip, x));
  // The neck and the knot burn hottest, down the bore.
  heat = max(heat, exp(-pow(y / 0.07, 2.0)) * (1.0 - smoothstep(0.0, at * 1.4, x)));
  heat = max(heat, exp(-pow((x - at) / 0.04, 2.0) - pow(y / 0.1, 2.0)));
  // The petals edge on: thin spikes swept forward out of the neck, tapering to points.
  for (var k = 0; k < 4; k++) {
    let h = hash2(vec2f(seed * 3.1, f32(k) + 11.0));
    let sweep = mix(0.5, 1.4, h) * select(-1.0, 1.0, k % 2 == 0);
    let reach = mix(0.2, 0.42, hash2(vec2f(seed, f32(k) + 21.0)));
    let along = clamp(x / reach, 0.0, 1.0);
    let off = abs(y - sweep * x) / mix(0.05, 0.004, along);
    heat = max(heat, (1.0 - smoothstep(0.2, 1.0, off)) * (1.0 - along) * 0.9 * step(x, reach));
  }
  // It comes out of the muzzle over the first few texels, and is gone before the square's edges.
  let window = smoothstep(0.0, 0.025, x) * (1.0 - smoothstep(0.86, 0.97, x)) * (1.0 - smoothstep(0.8, 0.95, abs(y)));
  return clamp(heat * window, 0.0, 1.0);
}

// A flash seen down the bore: a white-hot heart, a softer disc round it, and a star of ragged petals
// that taper to points, of uneven lengths, as many as the flash hider has slots, with shorter ones
// between them.
fn front(uv: vec2f, seed: f32, petals: f32) -> f32 {
  let p = (uv - 0.5) * 2.0;
  let r = length(p);
  let a = atan2(p.y, p.x) + hash2(vec2f(seed, 1.0)) * 6.2831853;
  var heat = exp(-r * r * 40.0) + 0.35 * exp(-r * r * 9.0);
  for (var layer = 0; layer < 2; layer++) {
    let count = petals * f32(layer + 1);
    let shift = f32(layer) * 0.5;
    // Which petal this angle belongs to, and how far round from its middle, in petals.
    let at = a * count / 6.2831853 + shift;
    let which = floor(at + 0.5);
    let off = abs(at - which);
    let reach = mix(0.5, 0.92, hash2(vec2f(seed * 7.0 + f32(layer) * 3.0, which))) * select(1.0, 0.45, layer == 1);
    let ragged = fbm(vec2f(r * 9.0 + seed * 5.0, which * 2.7 + f32(layer) * 11.0));
    let pr = clamp(r / reach, 0.0, 1.0);
    // Wide at the heart and narrowing to a point, its edges eaten ragged.
    let width = mix(0.22, 0.015, pow(pr, 0.8)) * mix(0.55, 1.35, ragged) * select(1.0, 1.6, layer == 1);
    let petal = (1.0 - smoothstep(width * 0.25, width, off)) * (1.0 - smoothstep(0.8, 1.0, pr + (ragged - 0.5) * 0.25));
    heat = max(heat, petal * mix(1.0, 0.4, pr) * select(1.0, 0.6, layer == 1));
  }
  return clamp(heat * (1.0 - smoothstep(0.85, 0.97, r)), 0.0, 1.0);
}

// A muzzle brake's ports blowing out either side, across the bore: two short fans of fire, swept a
// little back, from a hot spot at each port.
fn brake(uv: vec2f, seed: f32) -> f32 {
  let p = (uv - 0.5) * 2.0;
  let out = abs(p.y);
  let back = p.x + out * 0.25;
  let ragged = fbm(vec2f(out * 5.0 + seed * 3.0, p.x * 4.0 + select(0.0, 9.0, p.y < 0.0)));
  let width = (0.12 + out * 0.45) * mix(0.7, 1.3, ragged);
  let fan = (1.0 - smoothstep(width * 0.4, width, abs(back))) * (1.0 - smoothstep(0.4, 0.85, out + (ragged - 0.5) * 0.25));
  let port = exp(-(p.x * p.x + (out - 0.08) * (out - 0.08)) * 120.0);
  let heat = max(fan * mix(1.0, 0.4, out), port);
  return clamp(heat * (1.0 - smoothstep(0.85, 0.97, max(abs(p.x), out))), 0.0, 1.0);
}

@compute @workgroup_size(8, 8, 1)
fn bake(@builtin(global_invocation_id) id: vec3u) {
  let size = textureDimensions(book);
  if (id.x >= size.x || id.y >= size.y || id.z >= ${MUZZLE_LAYERS}u) {
    return;
  }
  let uv = (vec2f(id.xy) + 0.5) / vec2f(size);
  var heat = vec4f(0.0);
  for (var k = 0; k < 4; k++) {
    let seed = f32(k) * 1.618 + 0.37;
    var h = 0.0;
    if (id.z == ${MUZZLE_SIDE}u) {
      h = side(uv, seed);
    } else if (id.z == ${MUZZLE_FRONT}u) {
      // Four, five, six and eight slots.
      var petals = array<f32, 4>(4.0, 5.0, 6.0, 8.0);
      h = front(uv, seed, petals[k]);
    } else {
      h = brake(uv, seed);
    }
    heat[k] = sqrt(h);
  }
  textureStore(book, id.xy, id.z, heat);
}
`

/**
 * Draws the flashes: each record is a card of the book or a glow on the screen.
 *
 * - A side card stands along the bore and turns about it to face the eye, the flash as seen from the
 *   side. A front card faces down the bore, at a roll of its own, the star as seen from in front. A
 *   flash has both, and each shows as much as the eye looks along or across the bore, so it reads from
 *   any side. A brake card lies level across the ports, as a brake blows.
 * - A glow is a disc of light round the flash, laid on the screen rather than in the world, so no
 *   surface cuts it and it is never lost for being near the eye. It is the bloom a flash would have,
 *   with no bloom pass to pay for. Whether the flash itself is hidden is read from the scene's depth
 *   round its centre.
 *
 * Every card is tested a little nearer the eye than it stands, and fades where the scene's surface
 * nears it, so the gun that fires it or a wall at the muzzle does not cut it off.
 */
export const muzzleDrawWgsl = (multisampled: boolean) => /* wgsl */ `
${COMMON_WGSL}

struct Card {
  // Where its base is (the muzzle for a side card, the middle of a front card or of a glow), and how far through its life it is, 0 to 1 (its strength, in its colour, says what the shader needs of that).
  at: vec4f,
  // The bore (a unit vector), and its roll in radians.
  dir: vec4f,
  // Length along the bore and half its width, metres (a glow's radius is its width); which of the
  // layer's four pictures (0 to 3); its kind (0 side, 1 front, 2 brake, 3 glow).
  shape: vec4f,
  // Its light, linear rgb past 1, and how much of it shows (0 to 1).
  color: vec4f,
}

@group(1) @binding(0) var<storage, read> cards: array<Card>;
@group(1) @binding(1) var book: texture_2d_array<f32>;
@group(1) @binding(2) var bookSampler: sampler;
@group(1) @binding(3) var sceneDepth: ${multisampled ? 'texture_depth_multisampled_2d' : 'texture_depth_2d'};

struct Out {
  @builtin(position) clip: vec4f,
  @location(0) uv: vec2f,
  @location(1) color: vec4f,
  @location(2) viewDepth: f32,
  @location(3) @interpolate(flat) pick: vec4f,
  @location(4) @interpolate(flat) kind: u32,
  @location(5) @interpolate(flat) reach: f32,
}

// How much nearer the eye a card is tested than it stands, metres: the gun under the muzzle is no
// more than this in front of it.
const PULL = 0.15;
// A glow's radius on the screen is never less than this many pixels, nor more than this share of the
// screen's height.
const GLOW_PIXELS = 10.0;
const GLOW_MOST = 0.12;
// How far in front of a glow's flash a surface must stand to hide it, metres.
const GLOW_HIDDEN = 0.4;
// How far apart the depth is read round a glow's centre, pixels.
const GLOW_TAPS = 3.0;

fn linearDepth(d: f32) -> f32 {
  let near = frame.clip.x;
  let far = frame.clip.y;
  return near * far / (d * (far - near) + near);
}

fn sceneAt(p: vec2i) -> f32 {
  let size = vec2i(textureDimensions(sceneDepth));
  return linearDepth(textureLoad(sceneDepth, clamp(p, vec2i(0), size - 1), 0));
}

@vertex
fn vs(@builtin(vertex_index) v: u32, @builtin(instance_index) i: u32) -> Out {
  let c = cards[i];
  var out: Out;
  var corners = array<vec2f, 6>(vec2f(-1.0, -1.0), vec2f(1.0, -1.0), vec2f(1.0, 1.0), vec2f(-1.0, -1.0), vec2f(1.0, 1.0), vec2f(-1.0, 1.0));
  let corner = corners[v];
  let kind = u32(c.shape.w);
  let dir = c.dir.xyz;
  let long = c.shape.x;
  let width = c.shape.y;
  let right = vec3f(frame.view[0].x, frame.view[1].x, frame.view[2].x);
  let up = vec3f(frame.view[0].y, frame.view[1].y, frame.view[2].y);
  out.kind = kind;
  out.uv = corner * 0.5 + 0.5;
  let channel = u32(c.shape.z) & 3u;
  out.pick = vec4f(f32(channel == 0u), f32(channel == 1u), f32(channel == 2u), f32(channel == 3u));
  var world: vec3f;
  if (kind == 3u) {
    // A glow: a disc on the screen round the flash, as wide as it is in the world but never so small as
    // to vanish nor so large as to fill the view. How much of it shows is how much of the flash is not
    // behind something.
    let centre = frame.viewProj * vec4f(c.at.xyz, 1.0);
    if (centre.w < frame.clip.x) {
      out.clip = vec4f(2.0, 2.0, 2.0, 1.0);
      return out;
    }
    let ndc = centre.xy / centre.w;
    let pixel = vec2f(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5) * frame.viewport.xy;
    var seen = 0.0;
    var taps = array<vec2f, 5>(vec2f(0.0), vec2f(1.0, 0.0), vec2f(-1.0, 0.0), vec2f(0.0, 1.0), vec2f(0.0, -1.0));
    for (var k = 0; k < 5; k++) {
      let at = pixel + taps[k] * GLOW_TAPS;
      let inside = all(at >= vec2f(0.0)) && all(at < frame.viewport.xy);
      seen += select(0.0, select(0.0, 1.0, sceneAt(vec2i(at)) > centre.w - GLOW_HIDDEN), inside);
    }
    seen *= 0.2;
    let top = frame.viewProj * vec4f(c.at.xyz + up * width, 1.0);
    let radius = clamp(abs(top.y / top.w - ndc.y), GLOW_PIXELS * 2.0 / frame.viewport.y, GLOW_MOST * 2.0);
    let aspect = frame.viewport.y / frame.viewport.x;
    out.clip = vec4f(ndc + corner * vec2f(radius * aspect, radius), 0.0, 1.0);
    out.color = vec4f(c.color.rgb, c.color.a * seen);
    if (seen <= 0.0) {
      out.clip = vec4f(2.0, 2.0, 2.0, 1.0);
    }
    return out;
  }
  // How straight the eye looks along the bore, 0 across it to 1 down it.
  let toEye = normalize(frame.cameraPos.xyz - c.at.xyz);
  let look = smoothstep(0.55, 0.95, abs(dot(toEye, dir)));
  if (kind == 1u) {
    // Square to the bore, at its roll.
    var a = cross(dir, vec3f(0.0, 1.0, 0.0));
    a = select(normalize(a), vec3f(1.0, 0.0, 0.0), length(a) < 1e-3);
    let b = cross(dir, a);
    let s = sin(c.dir.w);
    let k = cos(c.dir.w);
    let u = a * k + b * s;
    let w = b * k - a * s;
    world = c.at.xyz + (u * corner.x + w * corner.y) * width;
    out.color = vec4f(c.color.rgb, c.color.a * smoothstep(0.2, 0.85, abs(dot(toEye, dir))));
  } else if (kind == 2u) {
    // A brake blows out level, either side of the barrel: the card lies in the level plane through
    // the bore, fixed in the world, and fades as it turns edge on to the eye.
    var level = cross(dir, vec3f(0.0, 1.0, 0.0));
    level = select(normalize(level), right, length(level) < 1e-3);
    world = c.at.xyz + dir * corner.x * 0.5 * long + level * corner.y * width;
    let facing = abs(dot(toEye, cross(dir, level)));
    out.color = vec4f(c.color.rgb, c.color.a * smoothstep(0.1, 0.5, facing));
  } else {
    // Along the bore, turned about it to face the eye; seen straight down the bore it has no side to
    // face, and lies across the view instead.
    var side = cross(dir, toEye);
    side = select(normalize(side), right, length(side) < 1e-3);
    // Its x runs from the muzzle out.
    let along = corner.x * 0.5 + 0.5;
    // A roll past a half turn mirrors it, so each picture is two.
    let mirror = select(1.0, -1.0, c.dir.w > 3.14159);
    world = c.at.xyz + dir * along * long + side * corner.y * width * mirror;
    out.color = vec4f(c.color.rgb, c.color.a * (1.0 - look * 0.85));
  }
  out.clip = frame.viewProj * vec4f(world, 1.0);
  out.viewDepth = -(frame.view * vec4f(world, 1.0)).z;
  out.reach = max(width * 0.6, 0.05);
  // Tested nearer the eye than it stands: depth goes with the distance into the view alone.
  let ahead = -vec3f(frame.view[0].z, frame.view[1].z, frame.view[2].z);
  let nearer = frame.viewProj * vec4f(frame.cameraPos.xyz + ahead * max(out.viewDepth - PULL, frame.clip.x * 1.01), 1.0);
  out.clip.z = nearer.z / nearer.w * out.clip.w;
  return out;
}

@fragment
fn fs(in: Out) -> @location(0) vec4f {
  // Read before anything branches, as a read that picks its size by the pixels round it must be. A
  // glow reads one too, which it does not use.
  let stored = dot(textureSample(book, bookSampler, in.uv, min(i32(in.kind), ${MUZZLE_LAYERS - 1})), in.pick);
  if (in.kind == 3u) {
    // Light round a flash falls away as a lens's glare does: a tight bright core in a wide faint skirt.
    let r = min(length(in.uv - 0.5) * 2.0, 1.0);
    let skirt = (exp(-r * r * 5.0) - exp(-5.0)) / (1.0 - exp(-5.0));
    let glow = skirt * (0.3 + 0.7 * exp(-r * 8.0));
    return vec4f(in.color.rgb * glow * in.color.a, 0.0);
  }
  let heat = stored * stored;
  // Heat to light: white-hot where it is hottest, through yellow and orange to a dull red at the rim.
  // The output burns what is far past white whiter still.
  let light = in.color.rgb * vec3f(pow(heat, 1.3), pow(heat, 2.5), pow(heat, 5.0));
  let scene = sceneAt(vec2i(in.clip.xy));
  let soft = clamp((scene - in.viewDepth + PULL) / in.reach, 0.0, 1.0);
  var alpha = in.color.a * soft;
  if (frame.fog.z > 0.0) {
    alpha *= 1.0 - smoothstep(frame.fog.x, frame.fog.y, in.viewDepth);
  }
  return vec4f(light * alpha, 0.0);
}
`
