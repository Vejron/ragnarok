/**
 * The way the grass is combed at a place on the ground (world x and z, metres), as an angle from the x
 * axis, radians: still swathes a few metres across. The turf's blades droop this way and the sward's
 * strokes lie along it, so the one runs into the other.
 */
export const SWATHE_WGSL = /* wgsl */ `
fn grassSwathe(p: vec2f) -> f32 {
  return 2.2 * sin(p.x * 1.1 + 1.6 * sin(p.y * 0.7)) + 1.8 * sin(p.y * 0.9 - p.x * 0.4);
}
`

/**
 * Sward: grassy ground drawn as a mat of small blades, for where the turf's own blades are thin or gone
 * (GROUND-COVER.md#turf). Four layers of strokes at different sizes, each in its own grid turned to the others:
 * a stroke a cell, lying much the way the grass is combed there (`SWATHE_WGSL`), rooted a little dark in the
 * ground's shade and brighter and yellower at its tip, over darker gaps. The four multiply, so each layer's
 * contrast is about half the turf's blades'. All in world space, so nothing on it moves.
 *
 * A stroke is edged by how far its distance changes across the pixel, so it stays crisp without
 * shimmering, and each layer fades out once its cells are a few pixels across. A layer's colour
 * averages to the same as what it fades to, so no band shows where it goes.
 */
export const SWARD_WGSL = /* wgsl */ `
${SWATHE_WGSL}
// A stroke's shade at its root and its tip, and the gaps' between strokes, as shares of the ground's colour.
const SWARD_ROOT = 0.9;
const SWARD_TIP = 1.09;
const SWARD_GAP = 0.92;
// What a stroke's tip is multiplied by, on top of its brightness: young growth, yellower.
const SWARD_YOUNG = vec3f(1.03, 1.015, 0.92);
// Where along a stroke its area lies on average, from the root (0) to the tip (1), and the same for
// the square of it: a stroke tapers to a third of its width at the tip.
const SWARD_MEAN_ALONG = 0.41;
const SWARD_MEAN_ALONG2 = 0.244;

fn swardHash(c: vec2f, seed: f32) -> vec4f {
  var q = fract(vec4f(c.xy, c.yx + seed) * vec4f(0.1031, 0.1030, 0.0973, 0.1099));
  q += dot(q, q.wzxy + 33.33);
  return fract((q.xxyz + q.yzzw) * q.zywx);
}

// One layer: cells \`cell\` metres across, turned by \`turn\` radians, each holding a stroke \`reach\`
// long and \`width\` wide at its root (metres). \`fw\` is how far the pixel spans along x and z (fwidth).
// \`combed\` is the way the grass is combed there, of length 1. Returns the ground's colour multiplied as this layer covers it.
fn swardLayer(p: vec2f, fw: vec2f, combed: vec2f, cell: f32, turn: f32, reach: f32, width: f32, seed: f32) -> vec3f {
  let cs = cos(turn);
  let sn = sin(turn);
  let q = vec2f(cs * p.x - sn * p.y, sn * p.x + cs * p.y) / cell;
  let id = floor(q);
  let f = q - id - 0.5;
  let h = swardHash(id, seed);
  let along = reach / cell;
  // Along the swathe, turned to the cell's own frame, and up to some 35 degrees off it either way.
  let lie = vec2f(cs * combed.x - sn * combed.y, sn * combed.x + cs * combed.y);
  let dir = normalize(lie + vec2f(-lie.y, lie.x) * ((h.z - 0.5) * 1.4));
  // Its middle a little off the cell's, and the whole stroke inside the cell.
  let mid = (h.xy - 0.5) * max(0.0, 0.9 - along) * 0.7;
  let root = mid - dir * along * 0.5;
  let s = clamp(dot(f - root, dir) / along, 0.0, 1.0);
  let off = f - (root + dir * s * along);
  let d = length(off) * cell;
  // The pixel's span across the stroke, in world metres: the cell's frame turned back to the world's.
  let n = off / max(length(off), 1e-5);
  let nw = vec2f(cs * n.x + sn * n.y, -sn * n.x + cs * n.y);
  let aa = max(dot(abs(nw), fw), 1e-4);
  let edge = width * 0.5 * (1.0 - 0.67 * s);
  let cover = clamp((edge - d) / aa + 0.5, 0.0, 1.0);
  let bright = 0.85 + 0.3 * h.w;
  let stroke = mix(SWARD_ROOT, SWARD_TIP, s) * bright * mix(vec3f(1.0), SWARD_YOUNG, s * s);
  let look = mix(vec3f(SWARD_GAP), stroke, cover);
  // The share of the cell strokes cover, and what the layer averages to: what it fades to.
  let share = reach * width * (1.0 - 0.67 * 0.5) / (cell * cell);
  let meanStroke = mix(SWARD_ROOT, SWARD_TIP, SWARD_MEAN_ALONG) * mix(vec3f(1.0), SWARD_YOUNG, SWARD_MEAN_ALONG2);
  let mean = mix(vec3f(SWARD_GAP), meanStroke, share);
  let fade = 1.0 - smoothstep(cell * 0.12, cell * 0.35, max(fw.x, fw.y));
  return mix(vec3f(1.0), look / mean, fade);
}

// Grassy ground at \`p\` (world x, z), seen with the pixel spanning \`fw\` metres along x and z.
fn swardLook(p: vec2f, fw: vec2f) -> vec3f {
  // Once for all four layers: worked out in each, the angles cost more than the strokes.
  let swathe = grassSwathe(p);
  let combed = vec2f(cos(swathe), sin(swathe));
  return swardLayer(p, fw, combed, 0.07, 0.0, 0.06, 0.016, 1.0)
    * swardLayer(p, fw, combed, 0.09, 0.41, 0.075, 0.019, 3.0)
    * swardLayer(p, fw, combed, 0.13, 0.97, 0.11, 0.024, 7.0)
    * swardLayer(p, fw, combed, 0.22, 1.51, 0.18, 0.034, 13.0);
}
`
