/**
 * Building surfaces (`MAT_WALLS`): a pattern on each wall and roof, picked by the geometry's custom x
 * and laid out in world space along the face, so it needs no uvs and lines up across a building's
 * triangles. Each is a layer of one texture (`Material.walls`), of how the surface tips, how light it is and
 * where its mortar is (`crates/worldmesh/src/surfaces/walls.rs` bakes them), and the shader gives every board, brick and
 * tile its own shade over it.
 */

/**
 * The colours a boarded house's corner boards are painted (linear `[r, g, b]`): the white of window
 * frames first, then cream, grey, dark green, oxblood and blue-grey. A wall's vertices name one by its
 * place here (`wallsLook`'s \`trim\`), so whoever paints the frames picks from this list too.
 */
export const WALL_TRIMS: readonly (readonly [number, number, number])[] = [
  [0.86, 0.84, 0.78],
  [0.8, 0.72, 0.52],
  [0.5, 0.51, 0.5],
  [0.05, 0.15, 0.085],
  [0.2, 0.035, 0.03],
  [0.17, 0.25, 0.33],
]

/** How many patterns a vertex's custom x can name: the corner boards' colour is in what is over this (`wallsLook`). */
export const WALL_KINDS = 16

/** How far the picture of each pattern, 1 to 9, reaches along the wall and up it (across the roof and down it), metres. */
export const WALL_SIZES: readonly (readonly [number, number])[] = [
  [1.52, 4.0],
  [4.0, 1.32],
  [2.0, 1.8],
  [3.0, 3.0],
  [1.76, 1.98],
  [2.0, 2.0],
  [2.0, 2.0],
  [3.0, 2.88],
  [1.92, 1.8],
]

/** How a pattern's boards, bricks and tiles are laid, and how it shines. */
interface Laying {
  /** How long and high each is, metres, 0 for as long as the wall. */
  cell: readonly [number, number]
  /** How far along each course starts from the one below, a share of one. */
  stagger: number
  /** How far their shades spread, on the building where they do least and how much more where most. */
  spread: readonly [number, number]
  /** How smooth it is, 0 for as dull as chalk to 1. */
  shine: number
}

const LAYINGS: readonly Laying[] = [
  { cell: [0.19, 0], stagger: 0, spread: [0.06, 0.1], shine: 0.2 },
  { cell: [0, 0.165], stagger: 0, spread: [0.03, 0.07], shine: 0.25 },
  { cell: [0.25, 0.075], stagger: 0.5, spread: [0.12, 0.18], shine: 0 },
  { cell: [0, 0], stagger: 0, spread: [0, 0], shine: 0 },
  { cell: [0.22, 0.33], stagger: 0, spread: [0.085, 0.11], shine: 0.35 },
  { cell: [0.5, 0], stagger: 0, spread: [0.02, 0.03], shine: 0.6 },
  { cell: [1, 0], stagger: 0, spread: [0.04, 0.04], shine: 0.15 },
  { cell: [0.6, 0.32], stagger: 1 / 3, spread: [0.05, 0.08], shine: 0 },
  { cell: [0.12, 0.18], stagger: 0.5, spread: [0.12, 0.16], shine: 0.1 },
]

const f = (v: number) => (Number.isInteger(v) ? v.toFixed(1) : `${v}`)
const inverse = (v: number) => f(v > 0 ? 1 / v : 0)
const table = (type: string, values: readonly string[]) => `array<${type}, ${values.length}>(${values.join(', ')})`

export const WALLS_WGSL = /* wgsl */ `
@group(2) @binding(7) var wallMap: texture_2d_array<f32>;

// The kinds, as custom x: plain, upright boards (falu red houses), lap boards, brick, render, roof tiles, sheet metal, felt, cut stone, wooden shingles,
// and a bridge's deck (its roof): asphalt, timber planks or a railway's ballast.
const ROOF_TILES = 5.0;
const ROOF_SHEET = 6.0;
const ROOF_FELT = 7.0;
// Cut stone (French limestone and sandstone): a wall, numbered after the roofs.
const WALL_ASHLAR = 8.0;
// Wooden shingles: short courses of narrow, uneven shakes.
const ROOF_SHINGLES = 9.0;
// A bridge's deck: the road's asphalt (\`asphaltLook\`), or planks laid across a footbridge.
const ROOF_ASPHALT = 10.0;
const ROOF_PLANKS = 11.0;
// A railway bridge's deck: the bed of crushed stone its track lies on.
const ROOF_BALLAST = 12.0;
// Mortar, a share of the brick's colour pulled towards this grey.
const WALL_MORTAR = vec3f(0.5, 0.48, 0.44);

// Each pattern's picture (WALL_SIZES): one over how far it reaches along and up, and one over each cell's length and height.
const WALL_TIMES = ${table('vec2f', WALL_SIZES.map(([x, y]) => `vec2f(${inverse(x)}, ${inverse(y)})`))};
const WALL_CELLS = ${table('vec2f', LAYINGS.map(({ cell: [x, y] }) => `vec2f(${inverse(x)}, ${inverse(y)})`))};
const WALL_STAGGERS = ${table('f32', LAYINGS.map((l) => f(l.stagger)))};
const WALL_SPREADS = ${table('vec2f', LAYINGS.map(({ spread: [x, y] }) => `vec2f(${f(x)}, ${f(y)})`))};
const WALL_SHINES = ${table('f32', LAYINGS.map((l) => f(l.shine)))};
// How much of a picture's slopes is taken into the wall's normal: more than there is, as the sun here falls off softly.
const WALL_RELIEF = 1.3;

// A tone a little either side of 1 for each whole cell \`(i, j)\`, fading to 1 where cells are under a pixel.
fn wallTone(i: f32, j: f32, spread: f32, size: f32, pixel: f32) -> f32 {
  let t = noiseHash(i32(i), i32(j) + 7919) - 0.5;
  return 1.0 + t * spread * (1.0 - smoothstep(size * 0.1, size * 0.35, pixel));
}

struct WallLook {
  rgb: vec3f,
  // How the surface tips there, to be added to the face's normal, and how smooth it is (0 to 1).
  tilt: vec3f,
  shine: f32,
}

// How much of a pixel at \`x\` (metres along) is covered by lines \`width\` wide every \`period\`: antialiased,
// and evening out into width / period as the lines close up under a pixel.
fn wallSeam(x: f32, period: f32, width: f32, pixel: f32) -> f32 {
  let d = abs(fract(x / period + 0.5) - 0.5) * period;
  let sharp = 1.0 - smoothstep(width * 0.5 - pixel * 0.5, width * 0.5 + pixel * 0.5, d);
  return mix(sharp, width / period, smoothstep(period * 0.07, period * 0.25, pixel));
}

// Four numbers from 0 to 1 of building \`seed\`'s own (a whole number, 1 to 65535) for \`channel\`: the
// same over the whole building, and each says nothing of the others. One hash gives all four, so a
// building's eight numbers cost a pixel two.
fn wallOwn(seed: i32, channel: i32) -> vec4f {
  return fract(noiseHash(seed, channel * 7919 + 13) * vec4f(1.0, 23.0, 517.0, 9001.0));
}

// A plinth: cast concrete, a little mottled. And the damp that darkens a wall's foot, its moss, the
// grey that paint weathers to and the rust that runs down a sheet roof (linear colours).
const WALL_PLINTH = vec3f(0.33, 0.32, 0.3);
const WALL_MOSS = vec3f(0.1, 0.15, 0.045);
const WALL_WEATHERED = vec3f(0.42, 0.4, 0.37);
const WALL_RUST = vec3f(0.23, 0.09, 0.035);

// The colours of corner boards (WALL_TRIMS), and how wide one is on each of the two walls it covers, metres.
const WALL_TRIMS = array<vec3f, ${WALL_TRIMS.length}>(${WALL_TRIMS.map(([r, g, b]) => `vec3f(${r}, ${g}, ${b})`).join(', ')});
const WALL_CORNER = 0.13;

// How much darker a wall is at its foot, where the ground beside it shuts out half the sky, and how
// far up it that fades out, metres. It matches the darkening painted on the ground at its foot.
const WALL_FOOT_SHADE = 0.3;
const WALL_FOOT_REACH = 1.6;
// How much darker it is right under the edge of the roof, which shuts out the sky above it, and how far down
// that fades out, metres (\`OVER_REACH\` in the buildings' eaves is as far as a wall is told of its roof).
const WALL_EAVE_SHADE = 0.38;
const WALL_EAVE_REACH = 1.1;
// And in an inner corner, where another wall stands out beside it, and how far along it that reaches.
const WALL_INNER_SHADE = 0.3;
const WALL_INNER_REACH = 1.3;

// Pattern \`kind\` (1 to 9) on \`rgb\` at \`world\` on a face with unit normal \`n\`, for a building whose own numbers
// are \`build\` (where its boards start, their width, how far their shades spread, and its mortar): so two houses
// side by side do not line up. \`along\` and \`up\` are the directions the face is measured along, each as long
// as makes a metre on the face a metre; \`dx\` and \`dy\` how \`world\` changes across the pixel.
fn wallPattern(rgb: vec3f, world: vec3f, n: vec3f, along: vec3f, up: vec3f, kind: f32, pixel: f32, build: vec4f, dx: vec3f, dy: vec3f) -> WallLook {
  let k = i32(kind + 0.5) - 1;
  // Boards are wider on one house than on the next.
  let wide = select(1.0, 0.84 + 0.32 * build.y, k < 2);
  let q = (vec2f(dot(world, along), dot(world, up)) + vec2f(build.x * 7.0, 0.0)) / wide;
  let cells = WALL_CELLS[k];
  let row = floor(q.y * cells.y);
  let column = floor(q.x * cells.x + fract(row * WALL_STAGGERS[k] + 0.01));
  let chance = noiseHash(i32(column), i32(row) + 7919);
  // Each board, brick and tile has a shade of its own, until they are under a pixel.
  let finest = 1.0 / max(max(cells.x, cells.y), 0.1);
  let spread = WALL_SPREADS[k].x + WALL_SPREADS[k].y * build.z;
  let tone = 1.0 + (chance - 0.5) * spread * (1.0 - smoothstep(finest * 0.1, finest * 0.35, pixel));
  // A board that runs as long as the wall has its grain start somewhere else than the next one's.
  let slide = select(vec2f(0.0), vec2f(chance), (cells == vec2f(0.0)) & (cells.yx > vec2f(0.0)) & vec2<bool>(k < 2));
  let times = WALL_TIMES[k];
  let texel = textureSampleGrad(wallMap, repeatSampler, q * times + slide, k, vec2f(dot(dx, along), dot(dx, up)) * times / wide, vec2f(dot(dy, along), dot(dy, up)) * times / wide);
  let slope = (texel.xy * 2.0 - 1.0) * WALL_RELIEF;
  let laid = mix(rgb * tone, mix(rgb, WALL_MORTAR * (0.7 + 0.6 * build.w), 0.6), texel.a * 0.8) * texel.b * 2.0;
  return WallLook(laid, along * slope.x + (up - n * dot(up, n)) * slope.y, WALL_SHINES[k]);
}

// Moss on an old roof of tiles, shingles or felt: in patches, thicker on the slopes turned from the sun
// (north is -z), on a building of \`age\` past its middle years and near enough to show it.
fn roofMoss(rgb: vec3f, world: vec3f, n: vec3f, age: f32, own: i32, pixel: f32) -> vec3f {
  if (age < 0.55 || pixel > 0.3) {
    return rgb;
  }
  let patches = noiseValue(world.xz * 0.8 + vec2f(f32(own & 255), 9.0));
  let shaded = 0.45 + 0.55 * smoothstep(-0.2, 0.5, -n.z);
  let moss = (age - 0.55) * 2.2 * shaded * smoothstep(0.4, 0.8, patches) * (1.0 - smoothstep(0.12, 0.3, pixel));
  return mix(rgb, WALL_MOSS, moss * 0.6);
}

// A bridge's deck: its road's asphalt, a railway's ballast or a footbridge's planks.
fn deckLook(rgb: vec3f, world: vec3f, kind: f32, pixel: f32) -> vec3f {
  // A roadway as the road on the ground is drawn but with no crumbling edge: it runs between kerbs.
  if (kind < ROOF_ASPHALT + 0.5) {
    // No line along the deck is known here: its patches lie square to the world, and it has no paint.
    return asphaltLook(rgb, world.xz, 0.0, world.x, world.z, 30.0, pixel, vec3f(0.0), false).rgb;
  }
  if (kind > ROOF_BALLAST - 0.5) {
    // Faint stones 7 cm across, evening out where they are under a pixel: the track's bed on the
    // ground either side is nearly plain, and the deck's must not show as a patch in it.
    let stone = floor(world.xz / 0.07);
    return rgb * wallTone(stone.x, stone.y, 0.06, 0.07, pixel);
  }
  // Planks 20 cm wide running along z, a dark gap between them; each 2.4 m long, the joints staggered,
  // each its own shade and with grain along it.
  let board = floor(world.x / 0.2);
  let plank = floor((world.z + 0.83 * board) / 2.4);
  let gap = wallSeam(world.x, 0.2, 0.014, pixel);
  let grain = mix(1.0, 0.9 + 0.14 * noiseValue(vec2f(world.x * 30.0, world.z * 0.8)), 1.0 - smoothstep(0.004, 0.02, pixel));
  return rgb * wallTone(board, plank, 0.18, 0.2, pixel) * grain * (1.0 - 0.55 * gap);
}

// \`rgb\` on the face at \`world\` with unit normal \`n\`, of pattern \`kind\`; \`pixel\` the metres a pixel
// spans there. \`seed\` is the building's own number as a share of 65535 (0 for none), which gives its
// paint a tint of its own, its boards their width and its walls and roof their age; \`foot\` the height
// of the foot of its walls and \`plinth\` how far over that its plinth stands (metres, 0 for none).
// \`trim\` is 0, or one more than the place in WALL_TRIMS of the colour of the boards over the wall's
// corners, and \`marks\` how far along the wall its two ends are from here (metres), one that is an
// inner corner as far under -1. \`eave\` is how far over the foot the roof's edge is above here (0 for none).
fn wallsLook(rgb0: vec3f, world: vec3f, n: vec3f, kind: f32, pixel: f32, seed: f32, foot: f32, plinth: f32, trim: f32, marks: vec2f, eave: f32, dx: vec3f, dy: vec3f) -> WallLook {
  if (kind > ROOF_ASPHALT - 0.5) {
    return WallLook(deckLook(rgb0, world, kind, pixel), vec3f(0.0), 0.0);
  }
  let level = sqrt(n.x * n.x + n.z * n.z);
  let upright = kind < ROOF_TILES - 0.5 || abs(kind - WALL_ASHLAR) < 0.5;
  let own = i32(seed * 65535.0 + 0.5);
  var rgb = rgb0;
  // How weathered the building is, 0 new to 1 old: most are in between.
  var age = 0.0;
  // Its own numbers: where its boards start, their width, how far their shades spread, its mortar.
  var build = vec4f(0.0, 0.5, 0.5, 0.5);
  // The tone of its plinth.
  var base = 0.5;
  if (own != 0) {
    let paint = wallOwn(own, 1);
    build = wallOwn(own, 2);
    age = paint.z;
    base = paint.w;
    // Its paint is a little lighter or darker, warmer or cooler than the next house's of the same colour.
    let warm = (paint.y - 0.5) * 0.08;
    rgb *= (0.92 + 0.16 * paint.x) * vec3f(1.0 + warm, 1.0, 1.0 - warm);
  }
  // Wall faces that are not upright stay plain.
  if (upright && level < 0.7) {
    return WallLook(rgb, vec3f(0.0), 0.0);
  }
  // A wall is measured along it horizontally, and up. A roof across the slope, and down it as far along the
  // surface as it goes; a flat one along the map.
  let flat = !upright && level < 0.08;
  let facing = select(vec2f(n.x, n.z) / max(level, 1e-4), vec2f(0.0, 1.0), flat);
  let along = vec3f(-facing.y, 0.0, facing.x);
  let down = vec3f(facing.x, 0.0, facing.y) / max(abs(n.y), 0.25);
  var look = wallPattern(rgb, world, n, along, select(down, vec3f(0.0, 1.0, 0.0), upright), select(kind, ROOF_FELT, flat), pixel, build, dx, dy);
  if (!upright) {
    if (abs(kind - ROOF_SHEET) > 0.5 || flat) {
      look.rgb = roofMoss(look.rgb, world, n, age, own, pixel);
    } else if (age > 0.6 && pixel < 0.3) {
      // An old sheet roof rusts in streaks down the slope, and is dull where it does.
      let streak = noiseValue(vec2f(dot(world, along) * 2.6, dot(world, down) * 0.22) + vec2f(f32(own & 255), 5.0));
      let rust = (age - 0.6) * 1.8 * smoothstep(0.55, 0.9, streak) * (1.0 - smoothstep(0.12, 0.3, pixel));
      look.rgb = mix(look.rgb, WALL_RUST, rust);
      look.shine *= 1.0 - rust;
    }
    return look;
  }
  let across = dot(world, along);
  let up = world.y;
  // How far over the top of the plinth this is: under it the wall is the plinth's concrete.
  let over = up - foot - plinth;
  // The ground and what stands on it shut out part of the sky near a wall's foot.
  var shade = 1.0 - WALL_FOOT_SHADE * (1.0 - smoothstep(0.0, WALL_FOOT_REACH, up - foot));
  // So does the roof that stands out over its top, and a wall that stands out beside it.
  if (eave > 0.0) {
    let under = saturate((foot + eave - up) / WALL_EAVE_REACH);
    shade *= 1.0 - WALL_EAVE_SHADE * (1.0 - under) * (1.0 - under);
  }
  let inner = marks < vec2f(-0.5);
  let ends = select(marks, -1.0 - marks, inner);
  let beside = select(vec2f(1.0), saturate(ends / WALL_INNER_REACH), inner);
  shade *= 1.0 - WALL_INNER_SHADE * (1.0 - beside.x) * (1.0 - beside.x);
  shade *= 1.0 - WALL_INNER_SHADE * (1.0 - beside.y) * (1.0 - beside.y);
  if (trim > 0.5) {
    // A board over each corner of a boarded house, from the plinth to the eaves, in the colour of its
    // window frames. From afar it thins out to the share of a pixel it covers.
    let end = min(ends.x, ends.y);
    if (end < WALL_CORNER + pixel) {
      let board = WALL_TRIMS[i32(trim - 0.5)] * (0.94 + 0.08 * build.z);
      let covered = 1.0 - smoothstep(WALL_CORNER - pixel * 0.5, WALL_CORNER + pixel * 0.5, end);
      // The shadow its edge throws on the wall beside it.
      look.rgb *= 1.0 - 0.4 * (1.0 - smoothstep(0.0, 0.012 + pixel, abs(end - WALL_CORNER - 0.006))) * (1.0 - smoothstep(0.02, 0.06, pixel));
      look.rgb = mix(look.rgb, board, covered * min(1.0, WALL_CORNER / max(pixel, 0.001)));
      look.tilt *= 1.0 - covered;
    }
  }
  // Weather, on the older half of the houses and near enough to show: paint gone thin and grey in patches.
  if (age > 0.5 && pixel < 0.12) {
    let patches = noiseValue(vec2f(across * 0.45, up * 0.3) + vec2f(f32(own & 255), 0.0));
    let thin = (age - 0.5) * smoothstep(0.45, 0.8, patches) * (1.0 - smoothstep(0.04, 0.12, pixel));
    look.rgb = mix(look.rgb, WALL_WEATHERED * dot(look.rgb, vec3f(0.5)) * 2.0, thin * 0.8);
    look.shine *= 1.0 - thin;
  }
  if (plinth > 0.0) {
    // Damp and dirt splashed up from the ground darken the first metre over the plinth, the more the older;
    // a line of shadow lies under the lowest board; and below it is the plinth.
    look.rgb *= 1.0 - (0.08 + 0.2 * age) * (1.0 - smoothstep(0.0, 0.9, over));
    look.rgb *= 1.0 - 0.4 * (1.0 - smoothstep(0.0, 0.03 + pixel, over));
    let wall = smoothstep(-pixel, pixel, over);
    if (wall < 1.0) {
      // Cast concrete: plain from afar, a little mottled near to.
      let poured = mix(0.9 + 0.2 * noiseValue(vec2f(across, up) * 2.1), 1.0, smoothstep(0.03, 0.1, pixel));
      look.rgb = mix(WALL_PLINTH * (0.85 + 0.3 * base) * poured, look.rgb, wall);
      look.tilt *= wall;
      look.shine *= wall;
    }
  }
  look.rgb *= shade;
  return look;
}
`
