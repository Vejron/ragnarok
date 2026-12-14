import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { describe, expect, it } from 'vitest'
import { ATMOSPHERE, Adaptation, cloudMapTexels, cornetteShanks, skyRadiance, transmittance } from '@ragnarok/engine'
import { cloudDrift, cloudTime, createSky, skyAt } from '@/render/daynight'
import { SOFT, wintry, type Palette } from '@/render/look'

// The Quest's engine (`crates/vkengine`) has no atmosphere of its own: it reads the day baked here from
// the browser's, as a table of the light at each step of the day and a small picture of the sky at
// each, with the light scattered many times as the browser's GPU tables have it. This spec fails when the baked files no longer say what the browser's day does;
// `UPDATE_QUEST_SKY=1 npx vitest run src/__tests__/quest-sky.spec.ts` writes them again. It also writes
// the checks the Quest's own cloud map and drift are held to (`clouds.checks.generated.json`).

const OUT = resolve(process.cwd(), '../crates/vkengine/src/light')
const TABLE = resolve(OUT, 'table.generated.rs')
const SKY = resolve(OUT, 'sky.generated.bin')
/** What the Quest's clouds are held to (`vkengine::clouds`'s tests read it): the browser's cloud map and drift. */
const CLOUDS = resolve(OUT, '../clouds.checks.generated.json')

/** Steps in a day: one every quarter of an hour. */
const STEPS = 96
/** The sky's picture at one step: columns from the sun's bearing round to opposite it, rows from the horizon to straight up. */
const COLUMNS = 16
const ROWS = 16
/** Numbers in one step's row of the table (`Light::at` in `light/mod.rs` reads them in this order). */
const FIELDS = 32
/** How bright the sun's disc is against its light on the ground (`SUN_DISC` in `daynight.ts`). */
const SUN_DISC = 24
/** The clouds' height, km, and how bright sunlight on one is against the sky's tint (`CLOUD_HEIGHT` and `CLOUD_SUNLIGHT` in the engine). */
const CLOUD_KM = 1.8
const CLOUD_SUNLIGHT = 0.12

const luma = (r: number, g: number, b: number) => 0.2126 * r + 0.7152 * g + 0.0722 * b
const smoothstep = (a: number, b: number, x: number) => {
  const t = Math.min(1, Math.max(0, (x - a) / (b - a)))
  return t * t * (3 - 2 * t)
}

/** The light at `phase` for `palette`, as the engine's shaders take it: a surface's colour times these is what the eye gets. */
function lightAt(phase: number, palette: Palette): number[] {
  const sky = skyAt(phase, palette, createSky())
  // The browser's shaders divide the light by pi; here it is done once.
  const sun = sky.lightIntensity / Math.PI
  const hemi = sky.hemiIntensity / Math.PI
  // The atmosphere's radiance to the palette's colours: the palette's sky at noon, averaged round the horizon.
  const noon = horizonAtNoon()
  const balance = [0xff & (palette.sky >> 16), 0xff & (palette.sky >> 8), 0xff & palette.sky].map((c, i) => linear(c / 255) / noon[i]!)
  const up = sky.sunDir[1]
  const above = smoothstep(-0.02, 0.02, up)
  // What the eye's adaptation would settle at over open ground: the browser's curve on the ground's light.
  const adaptation = new Adaptation()
  const exposure = Math.min(adaptation.max, Math.max(1, luma(sky.tint.r, sky.tint.g, sky.tint.b) ** -adaptation.strength))
  const night = 0.7 * sky.night
  // The sunlight on a white cloud, as the engine's `writeSky` has it: what the air lets through to the
  // clouds' height, as bright as the tint, whose balance of colours is the sky's alone.
  const tint = balance.map((c) => c * sky.skyGain)
  const cloud = transmittance(up, [0, 0, 0], CLOUD_KM).map((c) => c * luma(tint[0]!, tint[1]!, tint[2]!) * CLOUD_SUNLIGHT)
  return [
    ...sky.lightDir,
    sky.lightColor.r * sun, sky.lightColor.g * sun, sky.lightColor.b * sun,
    sky.hemiSky.r * hemi, sky.hemiSky.g * hemi, sky.hemiSky.b * hemi,
    sky.hemiGround.r * hemi, sky.hemiGround.g * hemi, sky.hemiGround.b * hemi,
    balance[0]! * sky.skyGain, balance[1]! * sky.skyGain, balance[2]! * sky.skyGain,
    NIGHT_SKY[0]! * night, NIGHT_SKY[1]! * night, NIGHT_SKY[2]! * night,
    ...(up >= 0 ? [sky.lightColor.r, sky.lightColor.g, sky.lightColor.b] : [0, 0, 0]).map((c) => c * SUN_DISC * above),
    ...sky.sunDir,
    ...sky.moonDir,
    sky.moon,
    exposure,
    ...cloud,
  ]
}

/** `NIGHT_SKY` in `daynight.ts` (0x0b1630), linear. */
const NIGHT_SKY = [0x0b, 0x16, 0x30].map((c) => linear(c / 255))

function linear(c: number): number {
  return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4
}

/** The sun's direction at `phase`, as `skyAt` places it. */
function sunAt(phase: number): [number, number, number] {
  return [...skyAt(phase, SOFT, createSky()).sunDir]
}

let noonHorizon: number[] | undefined
/** The sky's radiance just above the horizon at noon, averaged round the compass (`horizonAround` in `daynight.ts`). */
function horizonAtNoon(): number[] {
  if (noonHorizon) return noonHorizon
  const sun = sunAt(0.5)
  const up = Math.sin((3 * Math.PI) / 180)
  const flat = Math.sqrt(1 - up * up)
  const sum = [0, 0, 0]
  const out = [0, 0, 0]
  for (let i = 0; i < 8; i++) {
    const a = (2 * Math.PI * i) / 8
    skyRadiance([Math.cos(a) * flat, up, Math.sin(a) * flat], sun, out)
    for (let c = 0; c < 3; c++) sum[c]! += out[c]! / 8
  }
  return (noonHorizon = sum)
}

const A = ATMOSPHERE

/** How far a ray from radius `r` at cosine `mu` to the vertical goes to the sphere of radius `big`, km, or -1 (`toSphere` in the engine). */
function toSphere(r: number, mu: number, big: number): number {
  const disc = r * r * (mu * mu - 1) + big * big
  if (disc < 0) return -1
  const root = Math.sqrt(disc)
  const near = -r * mu - root
  if (near > 0) return near
  const far = -r * mu + root
  return far > 0 ? far : -1
}

/** The air at `h` km up: what it scatters of each colour (air, then haze the same for all) and what it takes away. */
function medium(h: number, out: { rayleigh: number[]; mie: number; extinction: number[] }) {
  const r = Math.exp(-h / A.rayleighHeight)
  const m = Math.exp(-h / A.mieHeight)
  const o = Math.max(0, 1 - Math.abs(h - A.ozoneCentre) / A.ozoneWidth)
  out.mie = A.mieScatter * m
  for (let c = 0; c < 3; c++) {
    out.rayleigh[c] = A.rayleigh[c]! * r
    out.extinction[c] = Math.max(1e-7, A.rayleigh[c]! * r + A.mieExtinction * m + A.ozone[c]! * o)
  }
}

const MULTI = 32
let multiTable: Float32Array | undefined

/**
 * Light scattered more than once, per height and sun angle, for a sun of illuminance 1: the engine's
 * table (`MULTI_SCATTER_WGSL` in `engine/src/passes/sky.ts`), worked out here the same way.
 */
function multiScatterTable(): Float32Array {
  if (multiTable) return multiTable
  const table = new Float32Array(MULTI * MULTI * 3)
  const air = { rayleigh: [0, 0, 0], mie: 0, extinction: [0, 0, 0] }
  const through = [0, 0, 0]
  const sunlight = [0, 0, 0]
  const around = 8
  const steps = 20
  for (let y = 0; y < MULTI; y++) {
    for (let x = 0; x < MULTI; x++) {
      const muS = ((x + 0.5) / MULTI) * 2 - 1
      const r = A.bottom + ((y + 0.5) / MULTI) * (A.top - A.bottom)
      const sun = [Math.sqrt(Math.max(1 - muS * muS, 0)), muS]
      const second = [0, 0, 0]
      const transfer = [0, 0, 0]
      for (let i = 0; i < around; i++) {
        for (let j = 0; j < around; j++) {
          const cosT = 1 - (2 * (i + 0.5)) / around
          const sinT = Math.sqrt(Math.max(1 - cosT * cosT, 0))
          const phi = (2 * Math.PI * (j + 0.5)) / around
          const dir = [sinT * Math.cos(phi), cosT, sinT * Math.sin(phi)]
          const ground = toSphere(r, cosT, A.bottom)
          const reach = ground > 0 ? ground : toSphere(r, cosT, A.top)
          const dt = reach / steps
          through[0] = through[1] = through[2] = 1
          for (let k = 0; k <= steps; k++) {
            // The last round is the ground the ray ends on, if it does.
            const t = k < steps ? (k + 0.5) * dt : ground
            if (k === steps && ground <= 0) break
            const px = dir[0]! * t, py = r + dir[1]! * t, pz = dir[2]! * t
            const rr = Math.hypot(px, py, pz)
            const mu = (px * sun[0]! + py * sun[1]!) / rr
            transmittance(mu, sunlight, rr - A.bottom, 8)
            if (k === steps) {
              for (let c = 0; c < 3; c++) second[c]! += (through[c]! * sunlight[c]! * A.groundAlbedo * Math.max(mu, 0)) / Math.PI
              break
            }
            medium(rr - A.bottom, air)
            for (let c = 0; c < 3; c++) {
              const scatter = air.rayleigh[c]! + air.mie
              const step = Math.exp(-air.extinction[c]! * dt)
              const light = (scatter * sunlight[c]!) / (4 * Math.PI)
              second[c]! += (through[c]! * (light - light * step)) / air.extinction[c]!
              transfer[c]! += (through[c]! * (scatter - scatter * step)) / air.extinction[c]!
              through[c]! *= step
            }
          }
        }
      }
      const n = around * around
      for (let c = 0; c < 3; c++) table[(y * MULTI + x) * 3 + c] = second[c]! / n / (1 - transfer[c]! / n)
    }
  }
  return (multiTable = table)
}

/** The table read between its texels, as the GPU's sampler does, into `out`. */
function multiScatter(r: number, mu: number, out: number[]) {
  const table = multiScatterTable()
  const fx = Math.min(MULTI - 1, Math.max(0, (mu * 0.5 + 0.5) * MULTI - 0.5))
  const fy = Math.min(MULTI - 1, Math.max(0, ((r - A.bottom) / (A.top - A.bottom)) * MULTI - 0.5))
  const x0 = Math.floor(fx), y0 = Math.floor(fy)
  const x1 = Math.min(MULTI - 1, x0 + 1), y1 = Math.min(MULTI - 1, y0 + 1)
  const tx = fx - x0, ty = fy - y0
  for (let c = 0; c < 3; c++) {
    const at = (x: number, y: number) => table[(y * MULTI + x) * 3 + c]!
    out[c] = (at(x0, y0) * (1 - tx) + at(x1, y0) * tx) * (1 - ty) + (at(x0, y1) * (1 - tx) + at(x1, y1) * tx) * ty
  }
}

/**
 * The sky's radiance along `dir` with the sun toward `sun`, for a sun of illuminance 1, with the
 * light scattered many times: what the engine's sky-view table holds (`SKY_VIEW_WGSL`), which the
 * browser's sky is drawn from.
 */
function skyView(dir: readonly number[], sun: readonly number[], out: number[]): number[] {
  const r = A.bottom + A.eye
  const nu = dir[0]! * sun[0]! + dir[1]! * sun[1]! + dir[2]! * sun[2]!
  const rayleighPhase = (3 / (16 * Math.PI)) * (1 + nu * nu)
  const miePhase = cornetteShanks(nu, A.mieG)
  const ground = toSphere(r, dir[1]!, A.bottom)
  const reach = ground > 0 ? ground : toSphere(r, dir[1]!, A.top)
  const air = { rayleigh: [0, 0, 0], mie: 0, extinction: [0, 0, 0] }
  const sunlight = [0, 0, 0]
  const many = [0, 0, 0]
  const through = [1, 1, 1]
  const steps = 32
  out[0] = out[1] = out[2] = 0
  let before = 0
  for (let i = 0; i < steps; i++) {
    const after = reach * ((i + 1) / steps) ** 2
    const dt = after - before
    const t = before + 0.3 * dt
    before = after
    const px = dir[0]! * t, py = r + dir[1]! * t, pz = dir[2]! * t
    const rr = Math.hypot(px, py, pz)
    const mu = (px * sun[0]! + py * sun[1]! + pz * sun[2]!) / rr
    medium(rr - A.bottom, air)
    transmittance(mu, sunlight, rr - A.bottom, 16)
    multiScatter(rr, mu, many)
    for (let c = 0; c < 3; c++) {
      const step = Math.exp(-air.extinction[c]! * dt)
      const s = (air.rayleigh[c]! * rayleighPhase + air.mie * miePhase) * sunlight[c]! + (air.rayleigh[c]! + air.mie) * many[c]!
      out[c]! += (through[c]! * (s - s * step)) / air.extinction[c]!
      through[c]! *= step
    }
  }
  return out
}

/**
 * The atmosphere's radiance at every step of the day: for each, `ROWS` rows of `COLUMNS` texels of
 * red, green, blue and nothing. A column is a bearing from the sun's (0) to opposite it (the last),
 * and a row a height, its square root running evenly from the horizon to straight up, so the rows
 * crowd the horizon, where the sky changes fastest.
 */
function skies(): Float32Array {
  const out = new Float32Array(STEPS * ROWS * COLUMNS * 4)
  const rgb = [0, 0, 0]
  let at = 0
  for (let step = 0; step < STEPS; step++) {
    const sun = sunAt(step / STEPS)
    const bearing = Math.atan2(sun[2], sun[0])
    for (let row = 0; row < ROWS; row++) {
      const up = (row / (ROWS - 1)) ** 2
      const flat = Math.sqrt(1 - up * up)
      for (let column = 0; column < COLUMNS; column++) {
        const a = bearing + (Math.PI * column) / (COLUMNS - 1)
        skyView([Math.cos(a) * flat, up, Math.sin(a) * flat], sun, rgb)
        out[at++] = rgb[0]!
        out[at++] = rgb[1]!
        out[at++] = rgb[2]!
        out[at++] = 0
      }
    }
  }
  return out
}

/** A number as an IEEE half float's bits. */
function half(value: number): number {
  floatView[0] = value
  const bits = intView[0]!
  const sign = (bits >>> 16) & 0x8000
  const exponent = ((bits >>> 23) & 0xff) - 127 + 15
  const mantissa = bits & 0x7fffff
  if (exponent <= 0) return exponent < -10 ? sign : sign | ((mantissa | 0x800000) >>> (14 - exponent))
  if (exponent >= 31) return sign | 0x7c00
  return sign | (exponent << 10) | (mantissa >>> 13)
}

function unhalf(bits: number): number {
  const exponent = (bits >>> 10) & 0x1f
  const mantissa = bits & 0x3ff
  const sign = bits & 0x8000 ? -1 : 1
  return sign * (exponent === 0 ? mantissa * 2 ** -24 : (1 + mantissa / 1024) * 2 ** (exponent - 15))
}

const floatView = new Float32Array(1)
const intView = new Uint32Array(floatView.buffer)

function tableSource(tables: Record<string, number[][]>): string {
  const rows = (table: number[][]) => table.map((row) => `    [${row.map((v) => (Object.is(v, -0) ? 0 : v).toPrecision(6).replace(/\.?0+$/, '').replace(/^(-?\d+)$/, '$1.0')).join(', ')}],`).join('\n')
  return `// Generated by client/src/__tests__/quest-sky.spec.ts from the browser's day and night. Do not edit:
// run \`UPDATE_QUEST_SKY=1 npx vitest run src/__tests__/quest-sky.spec.ts\` in client/.

/// Steps in a day, evenly from midnight.
pub const STEPS: usize = ${STEPS};
/// The baked sky's size at one step, texels.
pub const SKY_COLUMNS: u32 = ${COLUMNS};
pub const SKY_ROWS: u32 = ${ROWS};
/// Numbers in one step's row.
pub const FIELDS: usize = ${FIELDS};

${Object.entries(tables).map(([name, table]) => `pub const ${name}: [[f32; FIELDS]; STEPS] = [\n${rows(table)}\n];`).join('\n\n')}
`
}

describe("the Quest's baked day", () => {
  const tables = {
    SUMMER: Array.from({ length: STEPS }, (_, step) => lightAt(step / STEPS, SOFT)),
    WINTER: Array.from({ length: STEPS }, (_, step) => lightAt(step / STEPS, wintry(SOFT))),
  }
  const sky = skies()
  const halves = new Uint16Array(sky.length)
  sky.forEach((v, i) => (halves[i] = half(v)))

  if (process.env.UPDATE_QUEST_SKY) {
    writeFileSync(TABLE, tableSource(tables))
    writeFileSync(SKY, new Uint8Array(halves.buffer))
  }

  it('has a row of the right length for every step', () => {
    for (const table of Object.values(tables)) for (const row of table) expect(row).toHaveLength(FIELDS)
  })

  it("is what the engine's table says", () => {
    expect(existsSync(TABLE)).toBe(true)
    const source = readFileSync(TABLE, 'utf8')
    for (const [name, table] of Object.entries(tables)) {
      const body = source.slice(source.indexOf(`pub const ${name}:`))
      const written = body.slice(body.indexOf('= [') + 3, body.indexOf('\n];')).match(/-?\d+\.\d+(?:e-?\d+)?|-?\d+e-?\d+/g)!.map(Number)
      expect(written).toHaveLength(STEPS * FIELDS)
      table.flat().forEach((v, i) => expect(Math.abs(written[i]! - v)).toBeLessThanOrEqual(1e-4 + Math.abs(v) * 1e-3))
    }
  })

  it("is the sky the engine's picture holds", () => {
    expect(existsSync(SKY)).toBe(true)
    const bytes = readFileSync(SKY)
    expect(bytes.length).toBe(halves.byteLength)
    const written = new Uint16Array(bytes.buffer, bytes.byteOffset, halves.length)
    for (let i = 0; i < halves.length; i++) {
      const [a, b] = [unhalf(written[i]!), sky[i]!]
      expect(Math.abs(a - b)).toBeLessThanOrEqual(1e-4 + Math.abs(b) * 0.01)
    }
  })
})

/** FNV-1a over `bytes`, 32 bits. */
function fnv(bytes: Uint8Array): number {
  let h = 0x811c9dc5
  for (const b of bytes) h = Math.imul(h ^ b, 0x01000193)
  return h >>> 0
}

/** The texels the Quest's cloud map is checked at, by level, x and y. */
const TEXELS: readonly (readonly [number, number, number])[] = [[0, 0, 0], [0, 17, 93], [0, 128, 128], [0, 255, 255], [0, 201, 3], [3, 5, 7], [6, 3, 1], [8, 0, 0]]
/** The moments of the server's clock the clouds' drift is checked at, seconds: the start, a little way in, across the wind's loop, a day in and weeks in. */
const MOMENTS = [0, 12.5, 1000.25, 3600, 86400.75, 4e6]

/** The browser's cloud map and its drift, as the checks the Quest's are held to. */
function cloudChecks(): string {
  const texels = cloudMapTexels()
  const levels: number[][] = []
  const starts: number[] = []
  let start = 0
  for (let side = 256; side >= 1; side /= 2) {
    starts.push(start)
    levels.push([side, fnv(texels.subarray(start, start + side * side * 4))])
    start += side * side * 4
  }
  const sampled = TEXELS.map(([level, x, y]) => {
    const side = levels[level]![0]!
    const at = starts[level]! + (y * side + x) * 4
    return [level, x, y, ...texels.subarray(at, at + 4)]
  })
  const drift: [number, number] = [0, 0]
  const cirrus: [number, number] = [0, 0]
  const drifts = MOMENTS.map((seconds) => {
    cloudDrift(seconds, drift, cirrus)
    return [seconds, ...drift, ...cirrus, cloudTime(seconds)]
  })
  const rows = (rows: number[][]) => rows.map((row) => `    [${row.join(', ')}]`).join(',\n')
  return `{
  "levels": [
${rows(levels)}
  ],
  "texels": [
${rows(sampled)}
  ],
  "drift": [
${rows(drifts)}
  ]
}
`
}

describe("the Quest's clouds", () => {
  const checks = cloudChecks()
  if (process.env.UPDATE_QUEST_SKY) writeFileSync(CLOUDS, checks)

  it("are held to the browser's cloud map and drift", () => {
    expect(existsSync(CLOUDS)).toBe(true)
    expect(readFileSync(CLOUDS, 'utf8')).toBe(checks)
  })
})
