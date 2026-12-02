import { Color, Geometry, Mesh, ShaderMaterial, type GeometryData } from '@ragnarok/engine'
import type { TileGround } from '@/sim/terrain'
import { line_meshes } from '@/sim/wasm/sim'
import type { Line } from '@/world'
import { winter } from './season'
import { toonMaterial } from './toon'

/*
 * Fences, walls and power lines (`TileData.lines`): posts, poles and walls as one solid mesh a tile,
 * the wires as ribbons that turn to face the eye, and a game fence's netting as panels drawn by the
 * shader. A wire is never drawn thinner than about a pixel: where it would be, it is drawn that wide
 * and as much fainter, so it fades with distance instead of breaking into dashes.
 *
 * The meshes are made in Rust (`crates/worldmesh/src/lines.rs`, through the WebAssembly module): a fence
 * has a post at each point of its line and a wall a block between each two, and the piece between two
 * points is what breaks (`linePieceIndex`), left out once broken. The materials and their shaders are
 * here, and `Wires` for the ski lifts' cables.
 */

type V3 = [number, number, number]

/** A wire's radius is its colour's alpha times this, metres (`RADIUS_SCALE` in `lines.rs`). */
const RADIUS_SCALE = 0.02
/** Half the least width a wire is drawn at, pixels. */
const MIN_HALF_PX = 0.7
/** How far a wire swings in the breeze mid-span, metres. */
const SWAY = 0.12
/** The netting's steel. */
const STEEL = 0x8c9294

/** No piece is broken. */
const WHOLE: ReadonlySet<number> = new Set()

/** A part in `color`, without uvs, so the parts merge. */
export function painted(geometry: Geometry, color: number): Geometry {
  geometry.uvs = undefined
  const c = Color.hex(color)
  const colors = new Float32Array(geometry.vertexCount * 3)
  for (let i = 0; i < geometry.vertexCount; i++) colors.set([c.r, c.g, c.b], i * 3)
  geometry.colors = colors
  return geometry
}

/** Wire ribbons: each vertex on the wire's centre line, pushed out to the side in the shader. */
export class Wires {
  positions: number[] = []
  colors: number[] = []
  custom: number[] = []
  indices: number[] = []

  /** A wire from `a` to `b`, sagging `sag` metres mid-span, of `radius` metres. */
  add(a: V3, b: V3, sag: number, radius: number, color: number, sections: number) {
    const c = Color.hex(color)
    const first = this.positions.length / 3
    for (let i = 0; i <= sections; i++) {
      const t = i / sections
      const drop = 4 * sag * t * (1 - t)
      const p: V3 = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t - drop, a[2] + (b[2] - a[2]) * t]
      // The slope of the sagging wire here, and how free it is to swing.
      const tangent: V3 = [b[0] - a[0], b[1] - a[1] - 4 * sag * (1 - 2 * t), b[2] - a[2]]
      const swing = sag > 0 ? 4 * t * (1 - t) : 0
      for (const side of [-1, 1]) {
        this.positions.push(...p)
        this.colors.push(c.r, c.g, c.b, radius / RADIUS_SCALE)
        this.custom.push(...tangent, side * (1 + swing))
      }
      if (i > 0) {
        const k = first + (i - 1) * 2
        this.indices.push(k, k + 1, k + 2, k + 1, k + 3, k + 2)
      }
    }
  }

  geometry(): Geometry | null {
    if (this.indices.length === 0) return null
    const count = this.positions.length / 3
    const normals = new Float32Array(count * 3)
    for (let i = 0; i < count; i++) normals[i * 3 + 1] = 1
    const geometry = new Geometry({
      positions: Float32Array.from(this.positions),
      normals,
      colors: Float32Array.from(this.colors),
      custom: Float32Array.from(this.custom),
      indices: Uint32Array.from(this.indices),
    })
    // Pushed out to a pixel's width in the shader, and swung by the wind: far past the centre lines.
    geometry.bounds = { ...geometry.bounds, radius: geometry.bounds.radius + 3 }
    return geometry
  }
}

/**
 * The ribbons' shader. `displace` swings a wire in the breeze, most mid-span, then pushes each vertex
 * out across the wire, square to the eye, by the wire's radius or half a pixel and a bit, whichever is
 * more; the fragment works out the same width and draws the wire as faint as it is narrower than that.
 */
const WIRE_COMMON_WGSL = /* wgsl */ `
fn wireAcross(along: vec3f, at: vec3f) -> vec3f {
  let across = cross(along, frame.cameraPos.xyz - at);
  return across / max(length(across), 1e-5);
}

// Half the width a wire of \`radius\` is drawn at, at \`at\`: never under ${MIN_HALF_PX} px.
fn wireHalf(at: vec3f, across: vec3f, radius: f32) -> f32 {
  let c0 = frame.viewProj * vec4f(at, 1.0);
  let c1 = frame.viewProj * vec4f(at + across * 0.05, 1.0);
  if (c0.w < 0.05 || c1.w < 0.05) {
    return radius;
  }
  let pixels = length((c1.xy / c1.w - c0.xy / c0.w) * frame.viewport.xy) * 0.5 / 0.05;
  return max(radius, ${MIN_HALF_PX.toFixed(2)} / max(pixels, 1e-3));
}
`

const WIRE_VERTEX_WGSL = /* wgsl */ `
${WIRE_COMMON_WGSL}

fn displace(world: vec3f, custom: vec4f, color: vec4f) -> vec3f {
  let side = sign(custom.w);
  let swing = abs(custom.w) - 1.0;
  let along = normalize(custom.xyz);
  let aside = normalize(vec3f(-along.z, 0.0, along.x) + vec3f(1e-6, 0.0, 0.0));
  let t = frame.fog.w;
  let gust = sin(t * 0.8 + dot(world.xz, vec2f(0.031, 0.047))) * 0.7 + sin(t * 1.9 + world.x * 0.11) * 0.3;
  let p = world + aside * swing * ${SWAY.toFixed(2)} * gust;
  let across = wireAcross(along, p);
  return p + across * side * wireHalf(p, across, color.a * ${RADIUS_SCALE});
}
`

// \`wireAcross\` and \`wireHalf\` come with the vertex code: the two are one module.
const WIRE_WGSL = /* wgsl */ `
fn surface(s: Surface) -> vec4f {
  let along = normalize(s.custom.xyz);
  let radius = s.color.a * ${RADIUS_SCALE};
  let cover = clamp(radius / wireHalf(s.world, wireAcross(along, s.world), radius), 0.0, 1.0);
  // Round: lit whichever way it faces, unless the sun shines along it.
  let sun = 1.0 - abs(dot(along, frame.sunDir.xyz));
  let shade = sunShadowTap(s.world, vec3f(0.0, 1.0, 0.0));
  let lit = frame.sunColor.rgb * (0.3 + 0.55 * sun) * shade + mix(frame.hemiGround.rgb, frame.hemiSky.rgb, 0.7);
  // Gone where the distance fog is whole, rather than drawn in its colour: past the fog the ground a
  // wire hangs over is not drawn (a ski lift's cable runs far beyond it), and a fogged wire on its own
  // would be a line of clear sky across the clouds.
  let seen = select(1.0, 1.0 - smoothstep(frame.fog.x, frame.fog.y, s.viewDepth), frame.fog.z != 0.0);
  return vec4f(s.color.rgb / PI * lit, pow(cover, 0.75) * seen);
}
`

/**
 * Wire netting, graduated as a game fence's is: the rows close together at the foot, where small
 * animals would get through, and wider toward the top; uprights every 15 cm. Each wire is as wide as
 * it covers of the pixel, and past where the wires blur together the netting is a faint grey veil.
 */
const NET_WGSL = /* wgsl */ `
fn netLines(coord: f32, width: f32) -> f32 {
  let w = max(fwidth(coord), 1e-4);
  let f = abs(fract(coord + 0.5) - 0.5);
  let sharp = clamp((width * 0.5 - f) / w + 0.5, 0.0, 1.0);
  return mix(sharp, width, smoothstep(0.35, 1.0, w));
}

fn surface(s: Surface) -> vec4f {
  let h = max(s.uv.y, 0.0);
  let spacing = 0.08 * (0.4 + h);
  let rows = netLines(log(1.0 + h / 0.4) / 0.08, 0.004 / spacing);
  let uprights = netLines(s.uv.x / 0.15, 0.004 / 0.15);
  let veil = 0.1 * smoothstep(4.0, 40.0, s.viewDepth);
  let cover = max(max(rows, uprights), veil);
  let shade = sunShadowTap(s.world, vec3f(0.0, 1.0, 0.0));
  let lit = frame.sunColor.rgb * 0.6 * shade + mix(frame.hemiGround.rgb, frame.hemiSky.rgb, 0.6);
  return vec4f(s.color.rgb / PI * lit, cover);
}
`

let materials: { solid: ReturnType<typeof toonMaterial>; wire: ShaderMaterial; net: ShaderMaterial } | undefined

/** The materials of every tile's lines, made once: solid parts with vertex colours, wires and netting. */
export function lineMaterials() {
  materials ??= {
    solid: toonMaterial({ vertexColors: true, snow: winter }),
    wire: new ShaderMaterial({ wgsl: WIRE_WGSL, vertex: WIRE_VERTEX_WGSL, vertexColors: true, blend: 'alpha', side: 'double', shadows: true }),
    net: new ShaderMaterial({ wgsl: NET_WGSL, color: STEEL, blend: 'alpha', side: 'double', shadows: true }),
  }
  return materials
}

/** A tile's fences, walls and power lines as arrays (`lineBuffers`): its posts, poles and walls, its wires, its netting; each null where there is none. */
export interface LineBuffers {
  solid: GeometryData | null
  wire: GeometryData | null
  net: GeometryData | null
}

/**
 * The meshes of a tile's fences, walls and power lines: one of posts, poles and walls, one of wires
 * and one of netting, each only if there is any. The materials are shared by every tile. The pieces
 * in `gone` (`linePieceIndex`) are broken and not drawn. `made` is their arrays when the tile worker
 * made them (`lineBuffers`); without, they are made here.
 */
export function buildLines(lines: readonly Line[] | undefined, ground: TileGround | null, gone: ReadonlySet<number> = WHOLE, made?: LineBuffers | null): Mesh[] {
  const buffers = made !== undefined ? made : lineBuffers(lines, ground, gone)
  if (!buffers) return []
  const { solid, wire, net: netting } = lineMaterials()
  const meshes: Mesh[] = []
  if (buffers.solid) {
    const mesh = new Mesh(new Geometry(buffers.solid), solid)
    mesh.castShadow = true
    mesh.receiveShadow = true
    meshes.push(mesh)
  }
  if (buffers.wire) meshes.push(new Mesh(new Geometry(buffers.wire), wire))
  if (buffers.net) meshes.push(new Mesh(new Geometry(buffers.net), netting))
  // So that the tile's lines can be drawn again without the pieces that break (`rebuildLines`).
  for (const mesh of meshes) mesh.userData.lines = true
  return meshes
}

/** The arrays of `buffers`, so they move to the other thread instead of being copied. */
export function lineTransferables(buffers: LineBuffers): ArrayBuffer[] {
  return [buffers.solid, buffers.wire, buffers.net].flatMap((data) => (data ? [data.positions, data.normals, data.uvs, data.colors, data.custom, data.indices] : [])).flatMap((array) => (array ? [array.buffer as ArrayBuffer] : []))
}

/**
 * A tile's fences, walls and power lines as arrays, as `buildLines` draws them, standing on `ground`
 * (null where the world is flat), without the pieces in `gone`: made in Rust (`line_meshes`), so the
 * tile worker makes them. Null when it has none. The lines go to the Rust flattened to
 * `[kind, end, n, x, z…, base…]` each.
 */
export function lineBuffers(lines: readonly Line[] | undefined, ground: TileGround | null, gone: ReadonlySet<number> = WHOLE): LineBuffers | null {
  if (!lines || lines.length === 0) return null
  const flat: number[] = []
  for (const line of lines) {
    flat.push(line.kind, line.end ? 1 : 0, line.points.length)
    for (const [x, z] of line.points) flat.push(x, z)
    for (let i = 0; i < line.points.length; i++) flat.push(line.base[i] ?? 0)
  }
  const made = line_meshes(ground?.heights ?? NO_HEIGHTS, ground?.side ?? 0, ground?.x0 ?? 0, ground?.z0 ?? 0, ground?.cell ?? 1, Float64Array.from(flat), Uint32Array.from(gone))
  if (!made) return null
  try {
    const mesh = (i: number): GeometryData | null => {
      if (!made.has(i)) return null
      const b = made.bounds(i)
      const data: GeometryData = { positions: made.takePositions(i), normals: made.takeNormals(i), indices: made.takeIndices(i), bounds: { x: b[0]!, y: b[1]!, z: b[2]!, radius: b[3]! } }
      const colors = made.takeColors(i)
      const custom = made.takeCustom(i)
      const uvs = made.takeUvs(i)
      if (colors) data.colors = colors
      if (custom) data.custom = custom
      if (uvs) data.uvs = uvs
      return data
    }
    return { solid: mesh(0), wire: mesh(1), net: mesh(2) }
  } finally {
    made.free()
  }
}

const NO_HEIGHTS = new Float32Array()
