/**
 * The sun's shadow, looked up in the shadow map and the horizon. Needs COMMON_WGSL before it, and
 * `shadowMap` (`texture_depth_2d`), `shadowSampler` (`sampler_comparison`, linear), `horizonMap`
 * (`texture_2d<f32>`, rg32float) and `blockerSampler` (`sampler`, nearest) bound by the shader that
 * includes it. Both functions are 0 in shadow
 * and 1 in the light.
 *
 * The near map is sharp and covers the square around the player; towards its edge the shadow blends
 * into the horizon's (passes/horizon.ts, docs/RENDERING.md#far-shadows), which covers a wider square round the
 * camera and fades to light towards its own edge. Neither ends in a line. Inside the near square the
 * horizon is not looked at: every pixel there would pay for it, and it added little.
 */
export const SUN_SHADOW_WGSL = /* wgsl */ `
// How far towards the near map's edge, as a share of the way from its centre, its shadow starts to give
// way to the horizon's (or to light, without far shadows): a wide band, so a tree's sharp trunk and crown
// melt into the horizon's soft blob rather than swapping for it.
const SHADOW_FADE_FROM = 0.6;
// How far towards the near map's edge its shadow stays as sharp as its filter makes it, as a share of
// the way from its centre: past it the edge softens, to \`SOFTEST_TEXELS\` where the band begins, so the
// near shadows are already nearly as soft as the far ones where the two meet.
const SHARP_UNTIL = 0.15;
// The widest the near map's filter grows, texels: the 5×5 filter's 9 taps spread a quarter further apart,
// as far as they go before their gaps show as stripes along a soft edge (the 3×3 filter's 4 taps striped
// at any spread). About 30 cm.
const SOFTEST_TEXELS = 6.25;
// How far towards the horizon map's edge its shadow starts to fade to light.
const HORIZON_FADE_FROM = 0.85;

// How much a far shadow's edge softens per metre between what casts it and what it falls on, metres of
// height: the sun's disc is about 0.0093 radians across, and a little more reads as distance.
const HORIZON_SPREAD = 0.015;
// The least softening, metres of height: about what a texel of the height map is worth to a low sun's line.
const HORIZON_SOFT = 0.4;

// Where \`world\` falls in the map \`m\` with texels \`texel\` metres wide: uv, and depth in z.
fn shadowAt(m: mat4x4f, texel: f32, world: vec3f, normal: vec3f) -> vec3f {
  // Normal offset: sample from a point pushed off the surface, which beats acne on slopes.
  let p = m * vec4f(world + normal * texel * 1.5, 1.0);
  return vec3f(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5, p.z - 0.0005);
}

// How far towards the map's edge \`c\` lies, across it or along the sun: 0 at its centre, 1 at its edge.
fn shadowEdge(c: vec3f) -> f32 {
  let d = abs(c * 2.0 - 1.0);
  return max(max(d.x, d.y), d.z);
}

// One bilinear compare tap of a filter: at \`offset\` texels from \`base\`, moved \`spread\` times as far
// from the point \`at\` the filter is centred on, which widens the kernel with the same taps.
fn shadowTap(map: texture_depth_2d, at: vec2f, base: vec2f, offset: vec2f, inv: vec2f, spread: f32, depth: f32) -> f32 {
  return textureSampleCompareLevel(map, shadowSampler, at + (base + offset * inv - at) * spread, depth);
}

// Castaño's filter over 3×3 texels in 4 bilinear taps, weighted so the kernel is a tent with no holes
// (at a \`spread\` of 1; wider, the same taps cover more).
fn shadowFilter3(map: texture_depth_2d, c: vec3f, spread: f32) -> f32 {
  let size = vec2f(textureDimensions(map));
  let inv = 1.0 / size;
  let uv = c.xy * size;
  let centre = floor(uv + 0.5);
  let st = uv + 0.5 - centre;
  let base = (centre - 0.5) * inv;
  let w0 = 3.0 - 2.0 * st;
  let w1 = 1.0 + 2.0 * st;
  let o0 = (2.0 - st) / w0 - 1.0;
  let o1 = st / w1 + 1.0;
  var sum = w0.x * w0.y * shadowTap(map, c.xy, base, vec2f(o0.x, o0.y), inv, spread, c.z);
  sum += w1.x * w0.y * shadowTap(map, c.xy, base, vec2f(o1.x, o0.y), inv, spread, c.z);
  sum += w0.x * w1.y * shadowTap(map, c.xy, base, vec2f(o0.x, o1.y), inv, spread, c.z);
  sum += w1.x * w1.y * shadowTap(map, c.xy, base, vec2f(o1.x, o1.y), inv, spread, c.z);
  return sum / 16.0;
}

// The same over 5×5 texels in 9 bilinear taps: a softer edge.
fn shadowFilter5(map: texture_depth_2d, c: vec3f, spread: f32) -> f32 {
  let size = vec2f(textureDimensions(map));
  let inv = 1.0 / size;
  let uv = c.xy * size;
  let centre = floor(uv + 0.5);
  let st = uv + 0.5 - centre;
  let base = (centre - 0.5) * inv;
  let w0 = 4.0 - 3.0 * st;
  let w1 = vec2f(7.0);
  let w2 = 1.0 + 3.0 * st;
  let o0 = (3.0 - 2.0 * st) / w0 - 2.0;
  let o1 = (3.0 + st) / w1;
  let o2 = st / w2 + 2.0;
  var sum = w0.x * w0.y * shadowTap(map, c.xy, base, vec2f(o0.x, o0.y), inv, spread, c.z);
  sum += w1.x * w0.y * shadowTap(map, c.xy, base, vec2f(o1.x, o0.y), inv, spread, c.z);
  sum += w2.x * w0.y * shadowTap(map, c.xy, base, vec2f(o2.x, o0.y), inv, spread, c.z);
  sum += w0.x * w1.y * shadowTap(map, c.xy, base, vec2f(o0.x, o1.y), inv, spread, c.z);
  sum += w1.x * w1.y * shadowTap(map, c.xy, base, vec2f(o1.x, o1.y), inv, spread, c.z);
  sum += w2.x * w1.y * shadowTap(map, c.xy, base, vec2f(o2.x, o1.y), inv, spread, c.z);
  sum += w0.x * w2.y * shadowTap(map, c.xy, base, vec2f(o0.x, o2.y), inv, spread, c.z);
  sum += w1.x * w2.y * shadowTap(map, c.xy, base, vec2f(o1.x, o2.y), inv, spread, c.z);
  sum += w2.x * w2.y * shadowTap(map, c.xy, base, vec2f(o2.x, o2.y), inv, spread, c.z);
  return sum / 144.0;
}

// One texel of the horizon's light at the height \`y\`: 1 over the sun's line there, 0 well under it.
fn horizonLight(texel: vec2i, y: f32) -> f32 {
  let h = textureLoad(horizonMap, texel, 0).xy;
  let soft = HORIZON_SOFT + h.y * HORIZON_SPREAD;
  return smoothstep(-soft, 0.0, y - h.x);
}

// The sun's horizon over the heights round the camera, blended between the four texels round
// \`world\`: 1 outside them.
fn horizonShadow(world: vec3f, normal: vec3f) -> f32 {
  let side = frame.horizon.z;
  let size = vec2i(textureDimensions(horizonMap));
  let p = world + normal * (side / f32(size.x)) * 1.5;
  let uv = (p.xz - frame.horizon.xy) / side + 0.5;
  let edge = max(abs(uv.x * 2.0 - 1.0), abs(uv.y * 2.0 - 1.0));
  if (edge >= 1.0) {
    return 1.0;
  }
  let at = uv * vec2f(size) - 0.5;
  let f = fract(at);
  let base = vec2i(floor(at));
  let last = size - 1;
  let a = horizonLight(clamp(base, vec2i(0), last), p.y);
  let b = horizonLight(clamp(base + vec2i(1, 0), vec2i(0), last), p.y);
  let c = horizonLight(clamp(base + vec2i(0, 1), vec2i(0), last), p.y);
  let d = horizonLight(clamp(base + vec2i(1, 1), vec2i(0), last), p.y);
  let light = mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
  return mix(light, 1.0, smoothstep(HORIZON_FADE_FROM, 1.0, edge));
}

// The near map, then the horizon past it. \`soft\` filters the near map by the blur radius; otherwise it
// takes one bilinear tap. The horizon is always the four texels round the point.
fn sunShadowFrom(world: vec3f, normal: vec3f, soft: bool) -> f32 {
  if (frame.shadow.z == 0.0) {
    return 1.0;
  }
  let near = shadowAt(frame.shadowMatrix, frame.shadow.x, world, normal);
  let nearEdge = shadowEdge(near);
  // Across the band the near map's shadow is crossfaded with the horizon's, which counts every caster:
  // a blend cannot darken what both hold twice.
  let past = smoothstep(SHADOW_FADE_FROM, 1.0, nearEdge);
  var lit = 1.0;
  if (nearEdge < 1.0) {
    if (!soft) {
      lit = textureSampleCompareLevel(shadowMap, shadowSampler, near.xy, near.z);
    } else {
      // The filter widens away from the player, so a tree's sharp trunk and crown are already soft where
      // the horizon's blob takes over. Wider than 3×3, the 5×5 filter is spread to the width.
      let width = select(3.0, 5.0, frame.shadow.y > 2.0);
      let texels = mix(width, max(width, SOFTEST_TEXELS), smoothstep(SHARP_UNTIL, SHADOW_FADE_FROM, nearEdge));
      if (texels > 3.0) {
        lit = shadowFilter5(shadowMap, near, texels / 5.0);
      } else {
        lit = shadowFilter3(shadowMap, near, 1.0);
      }
    }
  }
  if (past == 0.0) {
    return lit;
  }
  if (frame.horizon.w < 0.5) {
    return mix(lit, 1.0, past);
  }
  return mix(lit, horizonShadow(world, normal), past);
}

fn sunShadow(world: vec3f, normal: vec3f) -> f32 {
  return sunShadowFrom(world, normal, frame.shadow.w < 0.5);
}

// One hardware-compared tap (a 2×2 bilinear blend): harder edged, for surfaces that cover many pixels.
fn sunShadowTap(world: vec3f, normal: vec3f) -> f32 {
  return sunShadowFrom(world, normal, false);
}
`
