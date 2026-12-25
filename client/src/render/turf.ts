import { Geometry, Group, InstancedMesh, ShaderMaterial, SWATHE_WGSL, Texture, type Color } from '@ragnarok/engine'
import { GROUND_LIGHT_WGSL } from './groundlight'
import { FLOOR_GRASS, GRASS_LEAN_WGSL, PALETTE, PALETTE_WET, leanUniforms, patchAt, writeBends, BLASTS, type Bender, type GrassBlast } from './grass'
import { GARDEN_SHADE, SHADE_FLOORS } from './grassmask'
import { groundColorAt } from './terrainmesh'
import { COVER_GARDEN, COVER_PARK, COVER_WOOD } from '@/world'

/**
 * Turf: the dense carpet of grass on lawns, parks, meadows and forest floors (GROUND-COVER.md#turf). Hundreds
 * of blades a square metre near the eye, thinning to none some tens of metres off, where the painted
 * ground carries on alone.
 *
 * No blade is built on the CPU. One geometry of blades in a square cell is drawn at every cell round
 * the camera (an `InstancedMesh`, each cell an instance), and the vertex shader makes each blade from
 * where its root falls in the world: the ground's height there, how tall the grass grows and its colour
 * come from the field (`TurfField`), two small textures that follow the camera, and its facing, lean
 * and tone from a hash of the root. So walking through miles of it builds nothing.
 *
 * Nothing pops. Every blade has a rank, and with distance the blades ranked past what that distance
 * keeps shrink to nothing while the ones left grow wider. A cell further off is drawn with a geometry
 * that holds only the first of the blades (`InstancedMesh.levels`), which by then are all that show.
 */

/** Side of a cell of blades, metres. */
export const TURF_CELL = 2
/** Metres between the field's samples. */
export const FIELD_TEXEL = 0.5
/** Samples along a side of the field: 80 m of ground, which must hold the turf's reach either side of the camera. */
export const FIELD_SIDE = 160
/** The tallest turf, metres: the field holds a blade's height as a share of it. */
export const TURF_MAX = 0.6
/** The lowest ground the field can hold and the span of heights above it, metres, over its 24 bits. */
const HEIGHT_MIN = -1024
const HEIGHT_SPAN = 4096
/** Samples the camera moves before the field is shifted under it: the margin past the reach must cover it. */
const FIELD_STEP = 4
/** Most samples filled in a frame: a whole field takes a dozen frames, a step's strips one. */
const FIELD_BUDGET = 2600

/** How tall turf grows on ground of each `PALETTE` shade, metres; 0 where another growth stands (a marsh's sedge). */
function turfHeight(shade: number, x: number, z: number): number {
  if ((PALETTE_WET[shade] ?? 0) > 0) return 0
  // A lawn is mown.
  if (shade === GARDEN_SHADE) return 0.09
  const floor = SHADE_FLOORS[shade]
  // Thin and low under trees, by how much light the stand lets down.
  if (floor !== undefined) return 0.1 + 0.16 * FLOOR_GRASS[floor]!
  // A park is kept; a meadow grows as it likes, taller in its thick patches.
  if (shade === 2) return 0.16
  return 0.2 + 0.26 * patchAt(x, z)
}

/**
 * The cover each `PALETTE` shade's ground is painted as (null for open meadow), where the blades are the
 * paint's own colour: they take its drifts too. A forest's floor is no colour of its grass.
 */
const SHADE_COVERS: Record<number, number | null> = { 1: null, 2: COVER_PARK, 3: COVER_WOOD, [GARDEN_SHADE]: COVER_GARDEN }

/** The colour (sRGB hex) of the blades on ground of `shade` at `(x, z)`. */
function bladeColor(shade: number, x: number, z: number): number {
  const cover = SHADE_COVERS[shade]
  return cover === undefined ? (PALETTE[shade] as Color).getHex() : groundColorAt(cover, x, z)
}

/** What grows at a point of the ground: the `PALETTE` shade (0 for nothing) and the ground's height there, metres (null where it is not loaded). */
export interface TurfGround {
  shadeAt(x: number, z: number): number
  heightAt(x: number, z: number): number | null
}

/**
 * The ground the blades stand on, as the vertex shader reads it: a square of samples that follows
 * the camera, addressed by wrapping (the sample at world index `i` is at `i mod FIELD_SIDE`), so moving
 * rewrites only the strips that came into it. `heights` holds the ground's height over three bytes
 * and how tall the grass grows in the fourth; `colours` the blades' colour (sRGB).
 */
export class TurfField {
  readonly heights = new Uint8Array(FIELD_SIDE * FIELD_SIDE * 4)
  readonly colours = new Uint8Array(FIELD_SIDE * FIELD_SIDE * 4)
  /** The world index of the field's lowest sample along x and z. */
  private ox = 0
  private oz = 0
  private placed = false
  /** Rectangles of world indices still to fill: x0, z0, x1, z1 (the last two exclusive). */
  private readonly pending: [number, number, number, number][] = []

  constructor(private readonly ground: TurfGround) {}

  /** Where sample `(ix, iz)` (world indices) is kept. */
  private at(ix: number, iz: number) {
    const mx = ((ix % FIELD_SIDE) + FIELD_SIDE) % FIELD_SIDE
    const mz = ((iz % FIELD_SIDE) + FIELD_SIDE) % FIELD_SIDE
    return (mz * FIELD_SIDE + mx) * 4
  }

  private holds(ix: number, iz: number) {
    return this.placed && ix >= this.ox && iz >= this.oz && ix < this.ox + FIELD_SIDE && iz < this.oz + FIELD_SIDE
  }

  /** Whether everything asked of the field has been filled in. */
  get settled() {
    return this.pending.length === 0
  }

  /**
   * Keeps the field about the camera at `(x, z)`. The ground that came into it grows nothing until it
   * is filled (`work`). True when the field moved.
   */
  centre(x: number, z: number): boolean {
    const wx = Math.floor(x / FIELD_TEXEL) - FIELD_SIDE / 2
    const wz = Math.floor(z / FIELD_TEXEL) - FIELD_SIDE / 2
    if (this.placed && Math.abs(wx - this.ox) < FIELD_STEP && Math.abs(wz - this.oz) < FIELD_STEP) return false
    const [px, pz, had] = [this.ox, this.oz, this.placed]
    this.ox = wx
    this.oz = wz
    this.placed = true
    // What the old field did not hold: bare for now, and to be filled.
    for (let iz = wz; iz < wz + FIELD_SIDE; iz++) {
      for (let ix = wx; ix < wx + FIELD_SIDE; ix++) {
        if (had && ix >= px && iz >= pz && ix < px + FIELD_SIDE && iz < pz + FIELD_SIDE) continue
        this.heights[this.at(ix, iz) + 3] = 0
      }
    }
    if (!had || Math.abs(wx - px) >= FIELD_SIDE || Math.abs(wz - pz) >= FIELD_SIDE) {
      this.pending.length = 0
      this.pending.push([wx, wz, wx + FIELD_SIDE, wz + FIELD_SIDE])
      return true
    }
    // The strip that came in along x, over the whole of z; then what came in along z beside it.
    if (wx > px) this.pending.push([px + FIELD_SIDE, wz, wx + FIELD_SIDE, wz + FIELD_SIDE])
    if (wx < px) this.pending.push([wx, wz, px, wz + FIELD_SIDE])
    const x0 = Math.max(wx, px), x1 = Math.min(wx, px) + FIELD_SIDE
    if (wz > pz) this.pending.push([x0, pz + FIELD_SIDE, x1, wz + FIELD_SIDE])
    if (wz < pz) this.pending.push([x0, wz, x1, pz])
    return true
  }

  /** The ground changed between `(x0, z0)` and `(x1, z1)`, metres: that much of the field is filled again. */
  invalidate(x0: number, z0: number, x1: number, z1: number) {
    if (!this.placed) return
    const ix0 = Math.max(this.ox, Math.floor(x0 / FIELD_TEXEL) - 1), iz0 = Math.max(this.oz, Math.floor(z0 / FIELD_TEXEL) - 1)
    const ix1 = Math.min(this.ox + FIELD_SIDE, Math.ceil(x1 / FIELD_TEXEL) + 2), iz1 = Math.min(this.oz + FIELD_SIDE, Math.ceil(z1 / FIELD_TEXEL) + 2)
    if (ix0 < ix1 && iz0 < iz1) this.pending.push([ix0, iz0, ix1, iz1])
  }

  /** Fills up to `budget` of the samples waiting, nearest asked first. True when any sample changed. */
  work(budget = FIELD_BUDGET): boolean {
    let changed = false
    while (budget > 0 && this.pending.length > 0) {
      const rect = this.pending[0]!
      const [x0, , x1] = rect
      // A row at a time, so a rectangle too big for the frame is carried on from where it stopped.
      while (budget > 0 && rect[1] < rect[3]) {
        const iz = rect[1]++
        for (let ix = x0; ix < x1; ix++) {
          if (!this.holds(ix, iz)) continue
          this.fill(ix, iz)
          changed = true
          budget--
        }
      }
      if (rect[1] >= rect[3]) this.pending.shift()
    }
    return changed
  }

  private fill(ix: number, iz: number) {
    const x = ix * FIELD_TEXEL, z = iz * FIELD_TEXEL
    const o = this.at(ix, iz)
    const y = this.ground.heightAt(x, z)
    const shade = y === null ? 0 : this.ground.shadeAt(x, z)
    const packed = Math.round(((Math.min(Math.max(y ?? 0, HEIGHT_MIN), HEIGHT_MIN + HEIGHT_SPAN) - HEIGHT_MIN) / HEIGHT_SPAN) * 0xffffff)
    this.heights[o] = packed >>> 16
    this.heights[o + 1] = (packed >>> 8) & 255
    this.heights[o + 2] = packed & 255
    this.heights[o + 3] = shade === 0 ? 0 : Math.max(1, Math.round((turfHeight(shade, x, z) / TURF_MAX) * 255))
    // Bare: a blade at the grass's edge that would take its colour here is none, not the colour of what the
    // field held here before it moved.
    if (shade === 0) {
      this.colours[o + 3] = 0
      return
    }
    const hex = bladeColor(shade, x, z)
    this.colours[o] = hex >>> 16
    this.colours[o + 1] = (hex >>> 8) & 255
    this.colours[o + 2] = hex & 255
    this.colours[o + 3] = 255
  }

  /** How tall the grass grows at sample `(ix, iz)` (world indices), metres; 0 outside the field. */
  bladeAt(ix: number, iz: number): number {
    return this.holds(ix, iz) ? (this.heights[this.at(ix, iz) + 3]! / 255) * TURF_MAX : 0
  }

  /** The ground's height at sample `(ix, iz)` (world indices), metres, as the shader reads it. */
  groundAt(ix: number, iz: number): number {
    const o = this.at(ix, iz)
    return (((this.heights[o]! << 16) | (this.heights[o + 1]! << 8) | this.heights[o + 2]!) / 0xffffff) * HEIGHT_SPAN + HEIGHT_MIN
  }
}

/** How much turf there is: the full carpet, or a thinner and nearer one for phones and tablets. */
export interface TurfDensity {
  /** Blades a square metre, within `full` of the camera. */
  perMetre: number
  /** Metres from the camera within which every blade shows; past it they thin as the square of the distance. */
  full: number
  /** Metres from the camera at which the last blades have shrunk to nothing. */
  far: number
}

export const TURF_FULL: TurfDensity = { perMetre: 320, full: 6, far: 34 }
export const TURF_LITE: TurfDensity = { perMetre: 140, full: 5, far: 22 }

/**
 * The shares of a cell's blades its three levels of detail hold, and how many segments a blade has at
 * each under its tip. A level takes over where the thinning has left no more than its share.
 */
const LEVELS = [{ share: 1, segments: 2 }, { share: 1 / 3, segments: 1 }, { share: 1 / 10, segments: 1 }] as const
/** Metres a level's change is kept back past where the thinning allows it: a cell is judged by its middle, its blades by their roots. */
const LEVEL_MARGIN = 2.5

/** How far from the camera the blades ranked under `share` are the only ones left, metres: where a level holding that share may take over. */
export function levelFrom(density: TurfDensity, share: number): number {
  return density.full / Math.sqrt(share) + LEVEL_MARGIN
}

/**
 * A cell's blades: the first `share` of `perMetre` a square metre, each of `segments` quads under a
 * tip. The roots follow a low-discrepancy sequence, so any first share of them is spread evenly over
 * the cell. A vertex is its root (the position, on the cell's floor) and, in `custom`, which side of
 * the blade it is on (-1, 0 at the tip, 1), how far up it (0 to 1), the blade's rank and its own draw.
 */
export function cellGeometry(perMetre: number, share: number, segments: number): Geometry {
  const total = Math.round(perMetre * TURF_CELL * TURF_CELL)
  const count = Math.max(1, Math.round(total * share))
  const perBlade = segments * 2 + 1
  const positions = new Float32Array(count * perBlade * 3)
  const normals = new Float32Array(count * perBlade * 3)
  const custom = new Float32Array(count * perBlade * 4)
  const indices = new Uint32Array(count * (segments * 2 - 1) * 3)
  let v = 0, n = 0
  for (let i = 0; i < count; i++) {
    const x = ((0.5 + i * 0.7548776662466927) % 1) * TURF_CELL
    const z = ((0.5 + i * 0.5698402909980532) % 1) * TURF_CELL
    const draw = (i * 0.6180339887498949) % 1
    const first = v
    const put = (side: number, along: number) => {
      positions[v * 3] = x
      positions[v * 3 + 2] = z
      normals[v * 3 + 1] = 1
      custom.set([side, along, i / total, draw], v * 4)
      v++
    }
    for (let s = 0; s < segments; s++) {
      put(-1, s / segments)
      put(1, s / segments)
    }
    put(0, 1)
    for (let s = 0; s < segments - 1; s++) {
      const a = first + s * 2
      indices.set([a, a + 1, a + 2, a + 1, a + 3, a + 2], n)
      n += 6
    }
    const top = first + (segments - 1) * 2
    indices.set([top, top + 1, top + 2], n)
    n += 3
  }
  // The blades stand up out of the cell and lean out of it: the bounds take that in.
  return new Geometry({ positions, normals, custom, indices, bounds: { x: TURF_CELL / 2, y: TURF_MAX / 2, z: TURF_CELL / 2, radius: Math.SQRT2 * (TURF_CELL / 2) + TURF_MAX } })
}

/**
 * The blades' vertex shader. `displace` finds the blade's root in the world, reads the field there
 * (the ground's height and slope, how tall the grass grows, its colour) and builds the blade about
 * the root: its facing, height, droop and tone from a hash of where it stands, thinned and widened
 * with distance, and leant by the wind, the movers and the blasts (`GRASS_LEAN_WGSL`).
 *
 * Neighbouring blades droop much the same way, in still swathes a few metres across, so the carpet reads
 * as combed rather than as so many blades.
 *
 * To the fragment: `extra[0]` is how burnt and how far up the blade it is shaded as; `extra[1]` the
 * ground's normal and the blade's tone; `extra[2]` its colour and how much a gust combs it. With distance
 * every blade is shaded more as the height that has the ground's own colour (`TURF_EVEN`), and its tone goes
 * to 1, so the last blades melt into the painted ground.
 */
const TURF_VERTEX_WGSL = /* wgsl */ `
${SWATHE_WGSL}
${GRASS_LEAN_WGSL}

const TURF_SIDE = ${FIELD_SIDE};
// How far up a blade its shade is the ground's own colour: where \`params.tone\` crosses 1.
const TURF_EVEN = 0.63;

fn turfHash(p: vec2f) -> vec4f {
  var q = fract(p.xyxy * vec4f(0.1031, 0.1030, 0.0973, 0.1099));
  q += dot(q, q.wzxy + 33.33);
  return fract((q.xxyz + q.yzzw) * q.zywx);
}

fn turfWrap(i: vec2i) -> vec2i {
  return ((i % TURF_SIDE) + TURF_SIDE) % TURF_SIDE;
}

// The ground's height, metres, of a sample of the field's heights.
fn turfGround(t: vec4f) -> f32 {
  let b = round(t.rgb * 255.0);
  return (b.r * 65536.0 + b.g * 256.0 + b.b) * ${(HEIGHT_SPAN / 0xffffff).toExponential(9)} + ${HEIGHT_MIN.toFixed(1)};
}

fn displace(world: vec3f, custom: vec4f, color: vec4f) -> vec3f {
  let side = custom.x;
  let along = custom.y;
  let rank = custom.z;
  let hash = turfHash(floor(world.xz * 64.0) + custom.ww * 97.0);
  // Well off the sequence's lattice: blades that lean alike would show its rows, far off most of all.
  let root = world.xz + (hash.xy - 0.5) * 0.3;
  let f = root / ${FIELD_TEXEL.toFixed(2)};
  let cell = vec2i(floor(f));
  let w = f - floor(f);
  let t00 = textureLoad(turfHeights, turfWrap(cell), 0);
  let t10 = textureLoad(turfHeights, turfWrap(cell + vec2i(1, 0)), 0);
  let t01 = textureLoad(turfHeights, turfWrap(cell + vec2i(0, 1)), 0);
  let t11 = textureLoad(turfHeights, turfWrap(cell + vec2i(1, 1)), 0);
  let g00 = turfGround(t00);
  let g10 = turfGround(t10);
  let g01 = turfGround(t01);
  let g11 = turfGround(t11);
  let y = mix(mix(g00, g10, w.x), mix(g01, g11, w.x), w.y);
  let grown = mix(mix(t00.a, t10.a, w.x), mix(t01.a, t11.a, w.x), w.y) * ${TURF_MAX.toFixed(2)};
  // The slope, from the same four samples.
  let slope = vec2f(mix(g10 - g00, g11 - g01, w.y), mix(g01 - g00, g11 - g10, w.x)) / ${FIELD_TEXEL.toFixed(2)};
  let ground = normalize(vec3f(-slope.x, 1.0, -slope.y));
  // The colour of the nearest sample but one picked by the blade's own draw: where two covers meet,
  // their blades mingle.
  let tint = textureLoad(turfColours, turfWrap(vec2i(floor(f + hash.zw))), 0);

  let eye = distance(root, frame.cameraPos.xz);
  let kept = min(1.0, pow(params.fade.z / max(eye, 0.01), 2.0));
  let grow = (1.0 - smoothstep(kept * 0.6, kept, rank)) * (1.0 - smoothstep(params.fade.x, params.fade.y, eye));
  // A root a little under the ground, so no gap shows where the ground's own mesh runs lower.
  let base = vec3f(root.x, y - 0.03, root.y);
  let crater = craterGrass(root);
  let gust = sin(dot(root, params.wind.xy) * 0.09 - frame.fog.w * 1.3) * 0.5 + 0.5;
  let melt = smoothstep(params.fade.z, params.fade.y * 0.8, eye);
  vertexExtra[0] = vec4f(crater.z, mix(along, TURF_EVEN, melt), 0.0, 0.0);
  vertexExtra[1] = vec4f(ground, mix(0.94 + 0.12 * hash.z, 1.0, melt));
  vertexExtra[2] = vec4f(tint.rgb, gust);
  let facing = hash.x * 6.2832;
  // Nothing grows here, or the distance has taken this blade: all its vertices on one point.
  let h = grown * (0.85 + 0.35 * hash.y) * grow;
  if (h <= 0.001 || tint.a < 0.5) {
    return base;
  }
  // Fewer blades further off, each wider, so the carpet stays closed.
  let wide = clamp(eye / params.fade.z, 1.0, 3.2);
  let across = vec2f(cos(facing), sin(facing));
  let width = params.shape.x * (0.7 + 0.6 * hash.w) * wide * (1.0 - 0.45 * along) * min(1.0, h * 6.0 + 0.3);
  var p = base + vec3f(across.x, 0.0, across.y) * (side * width * 0.5) + vec3f(0.0, along * h + 0.03, 0.0);
  // Its droop, mostly its swathe's and a little to the side it faces, and what the wind, the movers and
  // the craters add to it.
  let swathe = grassSwathe(root);
  let droop = vec2f(cos(swathe), sin(swathe)) * params.shape.y + vec2f(-across.y, across.x) * (params.shape.z * hash.w);
  let lean = droop + grassLean(root, hash.x * 6.2832) + crater.xy;
  let amount = length(lean);
  if (along <= 0.0 || amount < 1e-4) {
    return p;
  }
  // Bent through angle a, a blade of height h has its tip at h·sin a out and h·cos a up; the levels
  // below follow the square of their height, which curves the blade.
  let a = min(atan(amount), 1.35);
  let out = lean / amount * sin(a) * h * along * along;
  return p + vec3f(out.x, -(1.0 - cos(a)) * h * along * along, out.y);
}
`

/**
 * The blades' colour. Lit as the ground they stand on is (by its normal, in its shadows), so the
 * carpet shades as one surface, then: a little darker at the root and brighter at the tip, which is the
 * shade the grass casts into itself; and a glow through the blade when the sun is behind it.
 */
const TURF_WGSL = /* wgsl */ `
${GROUND_LIGHT_WGSL}

fn surface(s: Surface) -> vec4f {
  let burnt = s.extra[0].x;
  // Clamped: with multisampling a pixel whose middle lies off a blade thinner than itself is shaded
  // there, out past the blade's root, where how far up it has run below 0, and pow() of that is NaN,
  // which the bloom draws as a white speck.
  let t = clamp(s.extra[0].y, 0.0, 1.0);
  let gust = s.extra[2].w;
  let ground = normalize(s.extra[1].xyz);
  let shadow = sunShadowTap(s.world, ground);
  let lit = groundLight(s.world, ground, shadow);
  var c = s.extra[2].rgb * s.extra[1].w;
  // The depths of the grass are darker and its tips catch the light; a gust lays the blades over, paler.
  c *= mix(params.tone.x, params.tone.y, pow(t, 1.4)) * (1.0 + params.tone.w * smoothstep(0.55, 0.9, gust) * t);
  // Young growth at the tip is yellower than the old blade under it.
  c *= mix(vec3f(1.0), vec3f(1.08, 1.04, 0.8), t * t);
  c = mix(c, vec3f(0.035, 0.028, 0.02), burnt * (0.6 + 0.4 * t));
  var rgb = c / PI * lit;
  let toEye = normalize(frame.cameraPos.xyz - s.world);
  let sun = frame.sunDir.xyz;
  let direct = frame.sunColor.rgb * shadow * cloudShade(s.world) * smoothstep(0.0, 0.15, sun.y);
  // The sun through the blade: warm, toward the tip, when looking into the light.
  let through = pow(max(dot(-toEye, sun), 0.0), 3.0) * t * params.tone.z;
  rgb += c / PI * direct * through * vec3f(1.15, 1.0, 0.45);
  return vec4f(rgb, 1.0);
}
`

/** The dense grass round the camera. */
export class Turf {
  readonly root = new Group()
  readonly field: TurfField
  private readonly heights: Texture
  private readonly colours: Texture
  private readonly material: ShaderMaterial
  private mesh: InstancedMesh | null = null
  private density: TurfDensity = TURF_FULL
  /** What the renderer multiplies the levels' distances by (`Renderer.detail`): taken out again, as the thinning does not follow it. */
  private detail = 1
  private enabled = true
  /** The cell the camera was in when the cells were last listed. */
  private listedX = NaN
  private listedZ = NaN
  private relist = true
  private readonly blasts: GrassBlast[] = Array.from({ length: BLASTS }, () => [0, 0, -1000, 0])
  private nextBlast = 0
  private readonly picked: Bender[] = []

  constructor(ground: TurfGround) {
    this.root.name = 'turf'
    this.field = new TurfField(ground)
    this.heights = new Texture({ data: this.field.heights, width: FIELD_SIDE, height: FIELD_SIDE }, { srgb: false, filter: 'nearest', wrap: 'repeat' })
    this.colours = new Texture({ data: this.field.colours, width: FIELD_SIDE, height: FIELD_SIDE }, { srgb: true, filter: 'nearest', wrap: 'repeat' })
    this.material = new ShaderMaterial({
      wgsl: TURF_WGSL,
      vertex: TURF_VERTEX_WGSL,
      uniforms: {
        ...leanUniforms(0.22),
        fade: [0, 0, 1, 0],
        // A blade's width at its root (m), its swathe's droop (tip offset per metre of blade) and the most of its own.
        shape: [0.025, 0.5, 0.45, 0],
        // What the root and the tip keep of the colour, the glow of the sun through a blade, and how much paler a gust lays it.
        tone: [0.82, 1.16, 0.9, 0.12],
      },
      textures: { turfHeights: this.heights, turfColours: this.colours },
      side: 'double',
      shadows: true,
      inkless: true,
    })
    this.build()
  }

  /** Makes the cells' mesh for the density: its three levels, and room for every cell within reach. */
  private build() {
    if (this.mesh) {
      this.root.remove(this.mesh)
      this.mesh.geometry.dispose()
      for (const level of this.mesh.levels ?? []) level.geometry.dispose()
    }
    const { perMetre, full, far } = this.density
    const [near, ...coarser] = LEVELS.map((level) => cellGeometry(perMetre, level.share, level.segments))
    const across = Math.ceil((far * 2) / TURF_CELL) + 2
    const mesh = new InstancedMesh(near!, this.material, across * across)
    mesh.levels = coarser.map((geometry, i) => ({ geometry, from: levelFrom(this.density, LEVELS[i + 1]!.share) / this.detail }))
    mesh.count = 0
    mesh.receiveShadow = true
    this.mesh = mesh
    this.root.add(mesh)
    this.material.uniforms.fade = [far * 0.72, far, full, 0]
    this.material.needsUpdate()
    this.relist = true
  }

  setDensity(density: TurfDensity, detail = 1) {
    if (density === this.density && detail === this.detail) return
    this.density = density
    this.detail = detail
    this.build()
  }

  setEnabled(on: boolean) {
    this.enabled = on
    this.root.visible = on
    this.relist = true
  }

  /** The ground changed between `(x0, z0)` and `(x1, z1)`, metres: a tile came or went, a crater was dug. */
  invalidate(x0: number, z0: number, x1: number, z1: number) {
    this.field.invalidate(x0, z0, x1, z1)
  }

  /** Which way the wind blows, a unit `[x, z]`. */
  blowing(direction: readonly [number, number]) {
    const wind = this.material.uniforms.wind as number[]
    wind[0] = direction[0]
    wind[1] = direction[1]
    this.material.needsUpdate()
  }

  /** A blast at `(x, z)` on the ground: its shock flattens the grass out to three times `radius`. */
  blast(x: number, z: number, radius: number) {
    this.blasts[this.nextBlast] = [x, z, performance.now() / 1000, radius]
    this.nextBlast = (this.nextBlast + 1) % BLASTS
  }

  /** Keeps the field and the cells about the camera at `(x, z)`, and hands the shader this frame's benders. */
  update(x: number, z: number, benders: readonly Bender[]) {
    if (!this.enabled || !this.mesh) return
    const moved = this.field.centre(x, z)
    if (this.field.work()) {
      this.heights.needsUpdate()
      this.colours.needsUpdate()
      this.relist = true
    }
    const cx = Math.floor(x / TURF_CELL), cz = Math.floor(z / TURF_CELL)
    if (moved || this.relist || cx !== this.listedX || cz !== this.listedZ) {
      this.listedX = cx
      this.listedZ = cz
      this.relist = false
      this.list(x, z, cx, cz)
    }
    if (writeBends(this.material.uniforms, x, z, this.density.far, benders, this.blasts, this.picked)) this.material.needsUpdate()
  }

  /** Lists the cells within reach of the camera that have any grass, each at its ground's height. */
  private list(x: number, z: number, cx: number, cz: number) {
    const mesh = this.mesh!
    // A cell further than the reach as the camera stands may be within it before the cells are listed again.
    const far = this.density.far + TURF_CELL
    const reach = Math.ceil(far / TURF_CELL)
    const per = TURF_CELL / FIELD_TEXEL
    let count = 0
    for (let j = cz - reach; j <= cz + reach; j++) {
      for (let i = cx - reach; i <= cx + reach; i++) {
        const dx = Math.max(i * TURF_CELL - x, 0, x - (i + 1) * TURF_CELL)
        const dz = Math.max(j * TURF_CELL - z, 0, z - (j + 1) * TURF_CELL)
        if (dx * dx + dz * dz > far * far || count >= mesh.capacity) continue
        let grows = false
        for (let b = 0; b <= per && !grows; b++) for (let a = 0; a <= per && !grows; a++) grows = this.field.bladeAt(i * per + a, j * per + b) > 0
        if (!grows) continue
        const m = mesh.matrices
        const o = count * 16
        m[o + 12] = i * TURF_CELL
        m[o + 13] = this.field.groundAt(i * per + per / 2, j * per + per / 2)
        m[o + 14] = j * TURF_CELL
        count++
      }
    }
    mesh.count = count
    mesh.needsUpdate()
  }

  dispose() {
    if (this.mesh) {
      this.mesh.geometry.dispose()
      for (const level of this.mesh.levels ?? []) level.geometry.dispose()
    }
    this.material.dispose()
  }
}
