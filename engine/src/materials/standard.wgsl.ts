import { COMMON_WGSL } from './common.wgsl'
import { familyHas, type Family, type PART } from './families'
import { MARSH_WGSL } from './marsh.wgsl'
import { ROCK_WGSL } from './rock.wgsl'
import { STONES_WGSL } from './stones.wgsl'
import { SUN_SHADOW_WGSL } from './sunshadow.wgsl'
import { vertexWgsl } from './vertex.wgsl'
import { WALLS_WGSL, WALL_KINDS } from './walls.wgsl'
import { WORN_WGSL } from './worn.wgsl'
import { ASPHALT_WGSL } from './asphalt.wgsl'
import { GRAIN_WGSL } from './grain.wgsl'
import { WET_WGSL } from './wet.wgsl'
import { WEATHERED_WGSL } from './weathered.wgsl'

/**
 * The shader for every ordinary mesh of one `family` (`families.ts`), lit as base / π × (sun × sunShare(N·L) × shadow + hemisphere),
 * then linear fog. Unlit materials skip the
 * lighting. One shader for both keeps lit and unlit meshes in the same batches. Within a family the
 * material's flags say what it has; what the family never has is not in the text. With `vertexScars`,
 * scars press a damaged mesh's vertices in as well as shading its dents.
 *
 * A shader that can discard loses a tiled GPU's hidden-surface removal for
 * everything drawn with it (every hidden layer is shaded, and a constant that is false does not bring it
 * back: the statement must be gone), so what discards is written in only for the draws that need it:
 * `reflect` for the mirror image, cut off at the water, and the roads for the ragged edges of worn paths
 * and asphalt.
 */
export const standardWgsl = (family: Family, vertexScars: boolean, reflect = false) => {
  /** `code` where the family has any of `parts`, and `otherwise` where it has none. */
  const when = (parts: keyof typeof PART | readonly (keyof typeof PART)[], code: string, otherwise = '') =>
    (typeof parts === 'string' ? [parts] : parts).some((part) => familyHas(family, part)) ? code : otherwise
  return /* wgsl */ `
${COMMON_WGSL}
${vertexWgsl(false, vertexScars && familyHas(family, 'scars'))}

// Group 1 holds what the shadow pass must not see bound: it renders into the shadow map.
@group(1) @binding(1) var shadowMap: texture_depth_2d;
@group(1) @binding(2) var shadowSampler: sampler_comparison;
@group(1) @binding(3) var horizonMap: texture_2d<f32>;

// Group 2 is the material's textures; materials without them share a white map and a flat normal map.
@group(2) @binding(0) var colorMap: texture_2d<f32>;
@group(2) @binding(1) var normalMap: texture_2d<f32>;
@group(2) @binding(2) var mapSampler: sampler;
@group(2) @binding(3) var stonesMap: texture_2d<f32>;
${when(['grain', 'walls'], '// For the pictures that repeat over the ground and over walls.\n@group(2) @binding(6) var repeatSampler: sampler;')}

${SUN_SHADOW_WGSL}
${MARSH_WGSL}
${WET_WGSL}
${when(['asphalt', 'walls', 'stones'], ASPHALT_WGSL)}
${when('stones', STONES_WGSL + ROCK_WGSL)}
${when('worn', WORN_WGSL)}
${when('grain', GRAIN_WGSL)}
${when('walls', WALLS_WGSL)}
${when('weathering', WEATHERED_WGSL)}

// The craters' marks (linear colours): bare earth in the bowl, char, and the soil thrown out round the rim.
const CRATER_EARTH = vec3f(0.22, 0.14, 0.075);
// The same earth freshly turned up: dark and damp, until it dries.
const CRATER_EARTH_DAMP = vec3f(0.115, 0.07, 0.04);
const CRATER_CHAR = vec3f(0.03, 0.026, 0.022);
const CRATER_SOIL = vec3f(0.3, 0.22, 0.14);
// A fresh crater's embers, bright enough to burn towards white.
const CRATER_EMBER = vec3f(3.0, 0.8, 0.15);
// The light the embers throw on the bowl round them: too faint to see in daylight, plain in the dark.
const CRATER_GLOW = vec3f(0.1, 0.028, 0.006);
// How much deeper than they are craters are drawn (their slope and shadow).
const CRATER_SLOPE = 1.4;
// A scarred mesh's bare metal (where paint is torn off) and its char (scars.wgsl).
const SCAR_BARE = vec3f(0.46, 0.46, 0.48);
const SCAR_CHAR = vec3f(0.018, 0.016, 0.014);
const SCAR_HOLE_RGB = vec3f(0.004, 0.003, 0.003);
// Cracks in broken glass (scars.wgsl): pale, as the light catches them.
const SCAR_CRACK_RGB = vec3f(0.82, 0.86, 0.88);
// Blood thrown onto a surface (scars.wgsl): dark, nearly dried red.
const SCAR_BLOOD_RGB = vec3f(0.22, 0.012, 0.01);
// How strongly a dent's slope shades it against the sun, beyond what the light's fall-off shows.
const SCAR_RELIEF = 2.4;
// The rim light (Material.rim): how far the surface must be turned from the eye before it is at
// half strength (1 is edge-on), how gradually it comes in on either side of that, and how much of
// the sky's and the sun's light it takes. Soft, so it lights a figure's edges without laying flat
// patches over a face's gentle curves.
const RIM_FROM = 0.62;
const RIM_SOFT = 0.3;
const RIM_SKY = 0.22;
const RIM_SUN = 0.3;
${when('vests', /* wgsl */ `// A high-visibility vest (Material.vests), linear: an officer's yellow and a medic's green-yellow, the
// reflective bands' grey and the medic's white cross, as the people's build names them (dummy.py's
// HIVIS, HIVIS_GREEN, SHINE, WHITE). The vest is its own flat cloth: none of the shirt's pattern shows
// through it.
const VEST_POLICE = vec3f(0.716, 0.723, 0.042);
const VEST_MEDIC = vec3f(0.578, 0.73, 0.045);
const VEST_BAND = vec3f(0.491, 0.533, 0.584);
const VEST_CROSS = vec3f(0.807, 0.807, 0.776);

// The colour of the vest's part \`step\` (fifths of the picture's alpha: 4 the vest, 3 the cross on its
// back, 2 a reflective band; people.py's \`VEST\`) on a shirt marked for \`role\` (its vertex alpha:
// about 0.5 an officer, 0.25 a medic). An officer's vest has no cross.
fn vestPart(role: f32, step: f32) -> vec3f {
  if (step > 3.5) {
    return select(VEST_MEDIC, VEST_POLICE, role > 0.375);
  }
  if (step > 2.5) {
    return select(VEST_CROSS, VEST_POLICE, role > 0.375);
  }
  return VEST_BAND;
}

// \`cloth\` with a vest painted over it on a shirt marked for \`role\`, where the picture's alpha is
// \`level\`: between two parts it blends their colours, as the alpha is blended between the
// picture's pixels, so the vest's edges are smooth.
fn vested(cloth: vec3f, role: f32, level: f32) -> vec3f {
  if (role > 0.9) {
    return cloth;
  }
  let t = clamp(level * 5.0, 2.0, 5.0);
  let below = floor(t);
  let lower = vestPart(role, below);
  let upper = select(vestPart(role, below + 1.0), cloth, below + 1.0 > 4.5);
  return select(mix(lower, upper, t - below), cloth, t > 4.999);
}

// What the lace, the crossed belts and the cuffs of a blue coat are, linear (\`looks::figure::COAT_YELLOW\`).
const COAT_YELLOW = vec3f(0.888, 0.468, 0.032);

// A soldier's uniform, painted \`cloth\`, with its coat dyed \`dye\`. The picture's alpha, \`level\`, says what is
// dyed (uniform.py's \`DYE\`): 1 the coat, 0.6 a cuff, which is but on a blue coat, and 0.2 what is painted as it is.
// On a blue coat what is painted as light as lace is yellow, on any other white. Read between the picture's
// pixels each goes over into the next, and none through a third.
fn dyed(cloth: vec3f, dye: vec3f, level: f32) -> vec3f {
  let coat = 2.0 * clamp((level - 0.2) / 0.8, 0.0, 1.0);
  let blue = dye.b > max(4.0 * dye.r, dye.g);
  let lace = smoothstep(0.16, 0.3, min(cloth.r, min(cloth.g, cloth.b)));
  let painted = select(cloth, cloth * mix(vec3f(1.0), COAT_YELLOW, lace), blue);
  return mix(painted, cloth * dye, clamp(select(coat, coat - 1.0, blue), 0.0, 1.0));
}
`)}
${when('normals', /* wgsl */ `// The face normal \`n\` (world, unit) bent by \`mapped\`, a tangent-space normal (x along the uv's u, y along
// its v, z out of the face), in a frame worked out from how the world position and the uv change across
// the pixel (a cotangent frame), so the geometry needs no tangents.
fn tangentNormal(n: vec3f, mapped: vec3f, dWorldX: vec3f, dWorldY: vec3f, dUvX: vec2f, dUvY: vec2f) -> vec3f {
  let acrossY = cross(dWorldY, n);
  let acrossX = cross(n, dWorldX);
  let t = acrossY * dUvX.x + acrossX * dUvY.x;
  let b = acrossY * dUvX.y + acrossX * dUvY.y;
  let size = max(dot(t, t), dot(b, b));
  if (size < 1e-20) {
    return n;
  }
  let scale = inverseSqrt(size);
  return normalize(t * (scale * mapped.x) + b * (scale * mapped.y) + n * mapped.z);
}
`)}
// The highlight (Material.gloss): how tight the spot is, and how bright at full gloss.
const GLOSS_POWER = 48.0;
const GLOSS_STRENGTH = 0.45;
// The highlight of a baked surface (Material.surface): how tight the spot is on the roughest and on the
// smoothest, and how much of the sky's light the smoothest mirrors seen along it.
const SHINE_ROUGH = 6.0;
const SHINE_SMOOTH = 160.0;
const SHEEN = 0.5;
// How much steeper a baked surface's relief is drawn than it is, as the sun here falls off softly; and how
// much of all the light its shut-in places lose besides the sky's, so that they read in the sun as well.
const SURFACE_RELIEF = 2.2;
const SURFACE_SHUT = 0.55;

${when('glass', /* wgsl */ `// Glass (Material.glass): the share of what is round it that it mirrors seen square on and seen along
// it (Schlick's curve, steeper than real glass's so a pane reads as glass from across a field); how
// much of the light on it the glass itself sends back, as its colour lit (little: it tints what is
// seen through it rather than covering it); how much its colour tints what it mirrors; how much light the ground it mirrors under the horizon
// sends back; how high the far woods it mirrors stand over the horizon on average, as the rise of a
// ray over its run, and how much of the light on them they send back; and its glint of the sun, how
// tight and how bright. These are the Quest's too (\`GLASS_*\` in \`crates/vkengine/src/shaders/bodies.slang\`).
const GLASS_FACE = 0.12;
const GLASS_EDGE = 0.9;
const GLASS_BODY = 0.3;
const GLASS_TINT = 0.7;
const GLASS_GROUND = 0.18;
const GLASS_WOODS = 0.05;
const GLASS_WOODS_ALBEDO = 0.08;
const GLINT_POWER = 900.0;
const GLINT_STRENGTH = 3.0;

// What glass mirrors along the unit \`ray\`: the sky and its clouds, over a far line of woods along the
// horizon, ragged as it goes round, and under it the ground, dark close by and paler toward the
// horizon in the haze. Woods and ground are lit as the world is, by the sun and the sky.
fn glassMirror(ray: vec3f) -> vec3f {
  let light = (frame.sunColor.rgb * max(frame.sunDir.y, 0.0) + frame.hemiSky.rgb) / PI;
  let haze = skyHaze(vec3f(ray.x, 0.0, ray.z));
  let ground = mix(light * GLASS_GROUND, haze, 0.35 * smoothstep(-0.35, 0.0, ray.y));
  let round = atan2(ray.z, ray.x);
  let woods = max(GLASS_WOODS + 0.03 * sin(round * 7.0) + 0.018 * sin(round * 19.0 + 1.3) + 0.01 * sin(round * 43.0 + 2.1), 0.004);
  if (ray.y < woods - 0.01) {
    return ground;
  }
  let far = mix(ground, mix(light * GLASS_WOODS_ALBEDO, haze, 0.5), smoothstep(-0.004, 0.004, ray.y));
  return mix(far, skyColor(ray, 3.0), smoothstep(woods - 0.004, woods + 0.004, ray.y));
}
`)}
@fragment
fn fs(in: VertexOut, @builtin(front_facing) front: bool) -> @location(0) vec4f {
  let material = materials[in.ids.x];
  let flags = material.params.x;
  // Sampled before any branching: implicit-derivative sampling must be in uniform control flow.
  let texel = ${when('map', 'textureSample(colorMap, mapSampler, select(in.uv, in.custom.xy, (flags & MAT_MAP_CUSTOM) != 0u))', 'vec4f(1.0)')};
  let normalTexel = ${when('normals', 'textureSample(normalMap, mapSampler, in.uv)', 'vec4f(0.5, 0.5, 1.0, 0.5)')};
  let stonesTexel = ${when(['stones', 'surface'], 'textureSample(stonesMap, mapSampler, in.uv)', 'vec4f(0.0)')};
  // Metres a pixel spans on the surface, for the craters' rim lines: a derivative, so taken up here too.
  let groundSpan = fwidth(in.world.xz);
  let pixel = length(groundSpan) * 0.7071;
  // The same on any face, upright ones too, for walls' patterns.
  // How the surface and its uv run across the pixel, for that and a tangent-space normal map's frame.
  let dWorldX = dpdx(in.world);
  let dWorldY = dpdy(in.world);
  let dUvX = dpdx(in.uv);
  let dUvY = dpdy(in.uv);
  let facePixel = length(abs(dWorldX) + abs(dWorldY)) * 0.6;
  let marshy = ${when('marsh', '(flags & MAT_MARSH) != 0u', 'false')};
  // A marsh's map has no room for the normal's y: it is the rest of a unit vector, as a heightfield's always points up.
  let packed = normalTexel.xy * 2.0 - 1.0;
  let mapped = select(normalTexel.xyz * 2.0 - 1.0, vec3f(packed.x, sqrt(max(0.0, 1.0 - dot(packed, packed))), packed.y), marshy);
  // A baked surface's normal has no room for its z either; with it, how open to the sky it is and how rough.
  let surfaced = ${when('surface', '(flags & MAT_SURFACE) != 0u', 'false')};
  let open = select(1.0, stonesTexel.r, surfaced);
  let rough = stonesTexel.g;
  // Mirroring for a reflection: what is under the water plane is not part of the picture.
${reflect ? `  if (frame.lightCount.z > 0.5 && dot(in.world, frame.mirror.xyz) < frame.mirror.w) {
    discard;
  }` : ''}
  // A ribbon on the ground reads the ground's colour from its map, toned as the ground is, and keeps its own.
  let onGround = (flags & MAT_GROUND) != 0u;
  let ground = texel.rgb * in.custom.z;
  var rgb = select(in.color.rgb * texel.rgb, in.color.rgb, onGround);
  let vests = (flags & MAT_VESTS) != 0u;
${when('vests', `  if (vests) {
    // The uniform is marked 0.75 (uniform.py's \`MARK\`).
    if (in.color.a > 0.6 && in.color.a < 0.9) {
      rgb = dyed(texel.rgb, in.color.rgb, texel.a);
    } else {
      rgb = vested(rgb, in.color.a, texel.a);
    }
  }`)}
${when('tone', `  if ((flags & MAT_NORMAL_TONE) != 0u) {
    rgb *= normalTexel.a * 2.0;
  }`)}
  // How a wall's pattern tips it, and how smooth it is.
  var wall = vec4f(0.0);
  // How the ground's grain, its stones and its rock tip it.
  var tilt = vec2f(0.0);
${when('grain', `  if ((flags & MAT_GRAIN) != 0u) {
    // Grassy ground is told by its colour: green over red and blue, which farmland, sand, paving and rock are not. A path is bare.
    let green = select(smoothstep(0.02, 0.07, texel.g - max(texel.r, texel.b)), 0.0, onGround);
    let grain = grainLook(rgb, in.world.xz, dWorldX.xz, dWorldY.xz, green);
    rgb = grain.rgb;
    tilt = grain.tilt;
  }`)}
${when('walls', `  if ((flags & MAT_WALLS) != 0u && in.custom.x > 0.5) {
    // Custom x is the pattern, over ${WALL_KINDS} the colour of the corner boards (WALL_TRIMS), and in its fraction the plinth; the uv is the wall's two ends.
    let pattern = floor(in.custom.x + 0.001);
    let trim = floor(pattern / ${WALL_KINDS}.0);
    let look = wallsLook(rgb, in.world, normalize(in.normal), pattern - trim * ${WALL_KINDS}.0, facePixel, in.custom.y, in.custom.z, max(in.custom.x - pattern, 0.0), trim, in.uv, in.custom.w, dWorldX, dWorldY);
    rgb = look.rgb;
    wall = vec4f(look.tilt, look.shine);
  }`)}
${when('worn', `  if ((flags & MAT_WORN) != 0u) {
    let worn = wornLook(rgb, in.world.xz, in.custom, pixel, ground, onGround);
    if (!worn.keep) {
      discard;
    }
    rgb = worn.rgb;
  }`)}
${when('asphalt', `  if ((flags & MAT_ASPHALT) != 0u) {
    // Asphalt carries where it is along and across the road in custom.y and z, and its tone only in its colour.
    let tone = in.color.g / max(material.color.g, 1e-3);
    let asphalt = asphaltLook(rgb, in.world.xz, in.custom.x, in.custom.y, in.custom.z, in.custom.w, pixel, texel.rgb * tone, onGround);
    if (!asphalt.keep) {
      discard;
    }
    rgb = asphalt.rgb;
  }`)}
  // How much of the material's own light this pixel gives off: all of it, but for a pane with no lamp behind it.
  var lamp = 1.0;
  var marks = CraterMark(vec2f(0.0), 0.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0);
${when('craters', `  if ((flags & MAT_CRATERS) != 0u) {
    marks = craterMarks(in.world.xz, pixel, CRATER_SLOPE);
    rgb = mix(rgb, mix(CRATER_EARTH, CRATER_EARTH_DAMP, marks.damp), marks.earth);
    rgb = mix(rgb, CRATER_SOIL, marks.soil * 0.5);
    rgb = mix(rgb, CRATER_CHAR, marks.char);
  }`)}
  var marsh = MarshLook(rgb, 0.0, 0.0);
${when('marsh', `  if (marshy && normalTexel.b > 0.004) {
    marsh = marshLook(rgb, in.world.xz, normalTexel.b, pixel);
    // A crater's earth is thrown over the marsh; snow and ice cover the pools.
    let dry = select(1.0 - marks.earth, 0.0, (flags & MAT_SNOW) != 0u);
    rgb = mix(rgb, marsh.rgb, 1.0 - marks.earth);
    marsh.pool *= dry;
    marsh.sheen *= dry;
  }`)}
  // How wet the shore is.
  var wet = 0.0;
${when('stones', `  if ((flags & MAT_STONES) != 0u && stonesTexel.r > 0.004) {
    // Where the client lays its stones over these (\`Stones\`, out to 16 m, flattening from 7 m).
    let carpet = 1.0 - smoothstep(7.0, 16.0, distance(in.world.xz, frame.cameraPos.xz));
    let stones = stonesLook(rgb, in.world.xz, stonesTexel.r, stonesTexel.g > 0.5, pixel, carpet);
    // A crater's earth is thrown over the stones too.
    rgb = mix(stones.rgb, rgb, marks.earth);
    tilt += stones.tilt * (1.0 - marks.earth);
  }
  // Bare rock (rock.wgsl): the stones' map has in alpha how much of the ground is rock.
  if ((flags & MAT_ROCK) != 0u && stonesTexel.a > 0.004) {
    let above = stonesTexel.b * 4.0 - 1.0;
    let rock = rockLook(rgb, in.world.xz, stonesTexel.a * (1.0 - marks.earth), pixel, above);
    rgb = rock.rgb;
    tilt += rock.tilt;
  }
  // The shore: the stones' map has in blue how far over the water near it the ground is (-1 to 3 m,
  // the client's \`SHORE_ABOVE\`). Up to about 0.3 m it is wet, darker and with a sheen, its edge
  // uneven as the waves leave it.
  if ((flags & MAT_STONES) != 0u && stonesTexel.b < 0.999) {
    let above = stonesTexel.b * 4.0 - 1.0 + (noiseValue(in.world.xz * 0.9) - 0.5) * 0.14;
    wet = (1.0 - smoothstep(0.2, 0.36, above)) * (1.0 - marks.earth);
    rgb *= mix(1.0, 0.6, wet);
  }`)}
  // A vehicle worn by the field (weathered.wgsl), in the mesh's own frame, under its scars.
  var weatherBare = 0.0;
${when('weathering', `  if ((flags & MAT_WEATHERED) != 0u) {
    let m = objects[in.ids.z].model;
    let worldNormal = normalize(in.normal) * select(-1.0, 1.0, front);
    let localNormal = normalize(vec3f(dot(m[0].xyz, worldNormal), dot(m[1].xyz, worldNormal), dot(m[2].xyz, worldNormal)));
    let weather = weatheredLook(rgb, toObject(m, in.world), localNormal, in.custom, bitcast<f32>(material.params.y), bitcast<f32>(material.params.w), facePixel);
    rgb = weather.rgb;
    weatherBare = weather.bare;
  }`)}
  // Scars (scars.wgsl): a damaged mesh's dents, soot, holes and gouges, worked out in its own frame.
  var scar = ScarLook(vec3f(0.0), 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, vec3f(0.0), 0.0, vec3f(0.0));
  // The dents' slope in the world: the cofactor matrix over the determinant is the inverse-transpose.
  var scarSlope = vec3f(0.0);
${when('scars', `  let scarObject = objects[in.ids.z];
  let scarred = scarObject.misc.w != 0u && scarObject.misc.z == 0u;
  if (scarred) {
    let m = scarObject.model;
    let worldNormal = normalize(in.normal) * select(-1.0, 1.0, front);
    let localNormal = normalize(vec3f(dot(m[0].xyz, worldNormal), dot(m[1].xyz, worldNormal), dot(m[2].xyz, worldNormal)));
    let localUp = normalize(vec3f(m[0].y / dot(m[0].xyz, m[0].xyz), m[1].y / dot(m[1].xyz, m[1].xyz), m[2].y / dot(m[2].xyz, m[2].xyz)));
    scar = scarLook(scarObject.misc.w, toObject(m, in.world), localNormal, localUp, frame.fog.w);
    let det = abs(dot(m[0].xyz, cross(m[1].xyz, m[2].xyz)));
    let g = normalMatrix(m) * scar.slope / max(det, 1e-8);
    scarSlope = g - worldNormal * dot(g, worldNormal);
    rgb = mix(rgb, SCAR_BARE, scar.bare);
    rgb *= 1.0 - scar.soot * 0.8;
    rgb = mix(rgb, SCAR_CHAR, scar.char);
    rgb = mix(rgb, scar.temper, scar.temperAmount);
    rgb = mix(rgb, SCAR_CRACK_RGB, scar.crack);
    rgb = mix(rgb, SCAR_BLOOD_RGB, scar.blood);
    rgb = mix(rgb, SCAR_HOLE_RGB, scar.hole);
    // The dent's relief: the side of it turned to the sun lit, the far side in shade, more than the light's fall-off alone.
    rgb *= scar.shade * clamp(1.0 - SCAR_RELIEF * dot(scarSlope, frame.sunDir.xyz), 0.35, 1.8);
  }`)}
  // Glass's mirror (its colour, and in w how much of the pane it covers) and its glint of the sun.
  var mirrored = vec4f(0.0);
  var glint = vec3f(0.0);
  if ((flags & MAT_LIT) != 0u) {
    var n = normalize(in.normal);
${when('normals', `    if ((flags & MAT_NORMAL_MAP) != 0u) {
      if ((flags & MAT_TANGENT_NORMALS) != 0u) {
        n = tangentNormal(n, select(mapped, vec3f(packed * SURFACE_RELIEF, sqrt(max(0.0, 1.0 - dot(packed, packed)))), surfaced), dWorldX, dWorldY, dUvX, dUvY);
      } else {
        n = normalize(normalMatrix(objects[in.ids.z].model) * mapped);
      }
    }`)}
${when('scars', `    // The dents' slope tips the normal.
    n = normalize(n - scarSlope);`)}
${when('craters', `    // A heightfield's normal goes as (-dh/dx, 1, -dh/dz): the craters' slope tips it.
    n = normalize(n - vec3f(marks.slope.x, 0.0, marks.slope.y) * n.y + vec3f(tilt.x, 0.0, tilt.y) * n.y);`)}
    if (!front) {
      n = -n;
    }
${when('marsh', `    if (marsh.pool > 0.0) {
      n = normalize(mix(n, marshRipple(in.world.xz, frame.fog.w), marsh.pool));
    }`)}
    if ((flags & MAT_SNOW) != 0u) {
      // Keeps what the ground's tone did to the colour below it, so snow still shows the relief.
      let tone = select(1.0, mix(1.0, normalTexel.a * 2.0, 0.5), (flags & MAT_NORMAL_TONE) != 0u);
      // Ground the snow has slid off is bare rock, whatever the summer's cover was; a wall is its own colour.
      let bare = select(rgb, mix(SNOW_ROCK * tone, rgb, marks.earth), (flags & MAT_NORMAL_TONE) != 0u);
      let lying = smoothstep(0.6, 0.82, n.y) * (1.0 - marks.earth);
      rgb = mix(bare, SNOW_COLOR * tone, 0.94 * lying);
      wall *= 1.0 - lying;
    }
${when('walls', `    // Under the snow: that lies on the roof, not on each tile.
    n = normalize(n + select(-wall.xyz, wall.xyz, front));`)}
    // Rain: wet surfaces are darker, and puddles darker still, before they are lit.
    let rain = select(wetness(n, in.world), vec2f(0.0), (flags & MAT_SNOW) != 0u || !front);
    rgb *= (1.0 - 0.35 * rain.x) * (1.0 - 0.4 * rain.y);
    let dotNL = dot(n, frame.sunDir.xyz);
    let w = clamp(dotNL * 0.5 + 0.5, 0.0, 1.0);
    let sunlit = select(sunShare(w), groundShare(w), (flags & MAT_TERRAIN) != 0u);
    var shadow = marks.sun;
    if ((in.ids.y & OBJ_RECEIVE_SHADOW) != 0u) {
      shadow *= sunShadow(in.world, n) * cloudShade(in.world);
    }
    let hemi = mix(frame.hemiGround.rgb, frame.hemiSky.rgb, 0.5 * n.y + 0.5) * marks.sky * open;
    rgb *= 1.0 - SURFACE_SHUT * (1.0 - open);
    let albedo = rgb;
    rgb = rgb / PI * (frame.sunColor.rgb * sunlit * shadow + hemi + pointLight(in.world, n));
${when(['shine', 'surface', 'walls'], `    let rim = material.emissive.w;
    let gloss = bitcast<f32>(material.params.z);
    if (rim + gloss + wall.w > 0.0 || surfaced) {
      let toEye = normalize(frame.cameraPos.xyz - in.world);
      if (rim > 0.0) {
        // Light growing toward the outline, as wide on a far figure as on a near one (it goes by the
        // normal, not by pixels), lit by the sky and more on the side toward the sun.
        let turned = 1.0 - max(dot(n, toEye), 0.0);
        let band = smoothstep(RIM_FROM - RIM_SOFT, RIM_FROM + RIM_SOFT, turned);
        let sunward = smoothstep(-0.3, 0.5, dotNL) * shadow;
        rgb += albedo * band * rim * (frame.hemiSky.rgb * RIM_SKY * open + frame.sunColor.rgb * sunward * RIM_SUN);
      }
      if (surfaced || wall.w > 0.0) {
        // The same spot, wide and faint where the surface is rough and small and bright where it is smooth, and
        // the sky mirrored along it. Soot and char take the shine off.
        let smoothness = select(wall.w, 1.0 - rough, surfaced) * (1.0 - max(max(scar.soot, scar.char), max(scar.hole, scar.blood)));
        let toSun = normalize(frame.sunDir.xyz + toEye);
        let mirror = pow(max(dot(n, toSun), 0.0), mix(SHINE_ROUGH, SHINE_SMOOTH, smoothness * smoothness));
        let spot = smoothstep(0.05, mix(1.2, 0.7, smoothness), mirror) * smoothstep(0.0, 0.15, dotNL);
        rgb += frame.sunColor.rgb * spot * smoothness * smoothness * shadow * GLOSS_STRENGTH;
        let along = pow(1.0 - max(dot(n, toEye), 0.0), 4.0);
        rgb += frame.hemiSky.rgb / PI * along * smoothness * smoothness * open * SHEEN;
      } else if (gloss > 0.0) {
        // One hard-edged spot where the surface mirrors the sun toward the eye.
        let toSun = normalize(frame.sunDir.xyz + toEye);
        let mirror = pow(max(dot(n, toSun), 0.0), GLOSS_POWER);
        rgb += frame.sunColor.rgb * smoothstep(0.45, 0.6, mirror) * gloss * shadow * GLOSS_STRENGTH;
      }
    }`)}
${when('glass', `    if ((flags & MAT_GLASS) != 0u) {
      let toEye = normalize(frame.cameraPos.xyz - in.world);
      let facing = clamp(dot(n, toEye), 0.0, 1.0);
      let share = GLASS_FACE + (GLASS_EDGE - GLASS_FACE) * pow(1.0 - facing, 3.0);
      rgb *= GLASS_BODY;
      // A tinted pane, as a gold canopy, mirrors in its own colour.
      let tint = mix(vec3f(1.0), albedo / max(max(albedo.r, max(albedo.g, albedo.b)), 1e-3), GLASS_TINT);
      mirrored = vec4f(glassMirror(reflect(-toEye, n)) * tint, share);
      let half = normalize(frame.sunDir.xyz + toEye);
      glint = frame.sunColor.rgb * smoothstep(0.3, 0.7, pow(max(dot(n, half), 0.0), GLINT_POWER)) * shadow * GLINT_STRENGTH;
    }`)}
${when('glow', `    // Lamps behind a pane (MAT_GLOW): each vertex says how much of the material's light it has.
    if ((flags & MAT_GLOW) != 0u) {
      lamp = in.custom.x;
    }`)}
    rgb += material.emissive.rgb * lamp;
${when('stones', `    if (wet > 0.0) {
      rgb += marshShine(n, in.world, 0.0, wet * 0.8, shadow);
    }`)}
${when(['scars', 'weathering'], `    let bare = max(scar.bare, weatherBare * (1.0 - scar.soot));
    if (bare > 0.0) {
      // Bare metal glints in the sun where paint is torn or worn off it.
      let toEye = normalize(frame.cameraPos.xyz - in.world);
      let half = normalize(frame.sunDir.xyz + toEye);
      rgb += frame.sunColor.rgb * pow(max(dot(n, half), 0.0), 48.0) * bare * shadow * 0.3;
    }`)}
    if (rain.x + rain.y > 0.0) {
      rgb += wetSheen(n, in.world, rain);
    }
${when('marsh', `    if (marsh.pool + marsh.sheen > 0.0) {
      rgb += marshShine(n, in.world, marsh.pool, marsh.sheen, shadow);
    }`)}
  }
  rgb += CRATER_EMBER * marks.heat + CRATER_GLOW * marks.glow + scar.heat;
  // Broken glass is opaque where it is cracked or holed, however clear the pane round it.
  var alpha = max(in.color.a * texel.a, max(max(scar.crack * 0.9, scar.blood * 0.85), scar.hole));
  // A vest's marks are not see-through: their alpha only says where they are.
${when('vests', `  if (vests) {
    alpha = 1.0;
  }`)}
  // A lit pane is as opaque as it is bright: the lamp is seen, not the dark room through it.
${when('glow', `  if ((flags & MAT_GLOW) != 0u) {
    alpha = max(alpha, min(lamp * max(material.emissive.r, max(material.emissive.g, material.emissive.b)), 1.0));
  }`)}
  // Glass: what it mirrors is laid over what is seen through it, and the glint over both, whole
  // however clear the pane. Where it is cracked or holed it mirrors nothing.
${when('glass', `  if (mirrored.w > 0.0) {
    let share = mirrored.w * (1.0 - max(scar.crack, scar.hole));
    let over = alpha + share - alpha * share;
    rgb = (rgb * alpha * (1.0 - share) + mirrored.rgb * share + glint) / max(over, 0.05);
    alpha = over;
  }`)}
  return vec4f(applyFog(rgb, flags, in.viewDepth, in.world), alpha);
}
`
}
