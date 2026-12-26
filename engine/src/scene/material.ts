import { Color } from '../math/vec'
import type { Texture } from './texture'

let nextId = 1

export type Blend = 'opaque' | 'alpha' | 'additive'

/** How a vehicle is worn (`MaterialParams.weathering`). */
export interface Weathering {
  wear: number
  seed: number
}
export type Side = 'front' | 'back' | 'double'

export interface MaterialParams {
  name?: string
  /** Lit by the sun and hemisphere, or plain colour. */
  lit?: boolean
  color?: Color | number
  opacity?: number
  emissive?: Color | number
  vertexColors?: boolean
  /** Multiplies the colour; sampled at the geometry's uv, or as `mapCustom` says. */
  map?: Texture | null
  /**
   * The `map` is sampled at the geometry's custom x and y, not its uv: a camouflage's place on a model whose uvs
   * are its baked `surface`'s. Not with what else reads the custom attribute (`weathering`, `walls` and the ribbons).
   */
  mapCustom?: boolean
  /** An object-space normal map (as three's ObjectSpaceNormalMap): the texel is the normal in the mesh's own space. */
  normalMap?: Texture | null
  /**
   * The normal map is in tangent space, as most are: red along the uv's u, green along its v and blue out
   * of the face. The frame is worked out per pixel from how the uv runs over the surface, so the geometry
   * needs no tangents.
   */
  tangentNormals?: boolean
  /**
   * How the surface takes the light, baked: red is how open to the sky it is (ambient occlusion), green
   * how rough. Its `normalMap` goes with it, in tangent space, and holds the normal's x and y alone. The
   * roughness then takes the place of `gloss`. Not with `stones`, whose place it takes.
   */
  surface?: Texture | null
  /** Added to the geometry's uv before the maps are sampled, in uv units: change it each frame to scroll them. */
  uvOffset?: [number, number]
  /** The normal map's alpha scales the colour: alpha × 2, so 0.5 leaves it as it is (baked shading, say). */
  normalMapTone?: boolean
  /** Marked by the scene's craters (`Scene.craters`): their slope, char and rims drawn on it. For the ground. */
  craters?: boolean
  /** Snow lies on it: whatever faces up enough turns white, in the shader, so steep rock and walls stay bare. */
  snow?: boolean
  /**
   * Marsh in places: the normal map packs the normal's x and z in red and green and how wet the ground
   * is in blue, and the wet ground grows tussocks, peat and pools in the shader. For the terrain.
   */
  marsh?: boolean
  /**
   * Stony ground: red is how much of the ground is under stones, green is set where they are a boulder
   * field's blocks rather than cobbles. Sampled at the geometry's uv; the stones are drawn in the shader.
   */
  stones?: Texture | null
  /**
   * The grain of the ground, laid over its colour at three sizes (grain.wgsl): a picture of grass where the
   * ground is green and one of soil where it is not, both repeating, of how the ground tips (red and green),
   * how light it is (blue) and which way its colour leans (alpha), about a half. Null for none.
   */
  grain?: { turf: Texture; soil: Texture } | null
  /**
   * Bare rock: the `stones` map's alpha is how much of the ground is rock, and the shader draws its
   * joints and grain near the eye (`rock.wgsl`). Needs `stones`.
   */
  rock?: boolean
  /**
   * A worn path's ribbon: the geometry's custom x runs -1 to 1 across it and y is how ragged its edges
   * are (0 to 1). The edges break up into the ground beside it and the dirt is mottled, in the shader.
   */
  worn?: boolean
  /**
   * A paved road's ribbon: the geometry's custom x runs -1 to 1 across it. The asphalt's mottling,
   * patches, grit and cracks are drawn in the shader, and its edges crumble a little.
   */
  asphalt?: boolean
  /**
   * A worn or asphalt ribbon laid on a tile's ground: `map` is the colour of the ground under it (the
   * tile's cover map), not its own, and the geometry's custom z is the ground's tone there and w the
   * ribbon's half width, metres. Its edges fade into that ground rather than end on a line.
   */
  ground?: boolean
  /**
   * Building walls and roofs: the geometry's custom x picks a surface pattern drawn in the shader, in
   * world space along each face (`WALL_*` kinds in walls.wgsl.ts): boards, brick, render, roof tiles,
   * sheet metal or felt. 0 leaves the face plain. The texture holds a repeating picture for each, in layers
   * (`WALL_SIZES`), of how it tips (red and green, about a half), how light it is (blue, about a half) and
   * how much of it is mortar (alpha).
   */
  walls?: Texture | null
  /**
   * Lamps behind it: the geometry's custom x scales `emissive` at each vertex, from 0 for none, and
   * what glows is opaque by as much. So one mesh of window panes has some lit and the rest dark, and
   * `emissive` alone turns every lamp up or down.
   */
  glow?: boolean
  /**
   * A rim light, 0 for none to 1: a hard band of the sky's and sun's light round the outline,
   * where the surface turns away from the eye, so a figure stands out from what is behind it.
   */
  rim?: number
  /**
   * A highlight, 0 for none to 1: one hard-edged spot of sunlight where the surface mirrors the
   * sun toward the eye, as on paint, glass or a helmet. Only where the sun is not shadowed.
   */
  gloss?: number
  /**
   * Glass: it mirrors the sky, and the ground under the horizon, by a share that grows from little seen
   * square on to most of it seen along the surface, and the sun in one small, blinding glint. What is
   * mirrored is laid over what is seen through, so a pane is clearest looked straight through.
   */
  glass?: boolean
  /**
   * Lit as the ground is: deeper in shade where it turns from the sun, so slopes read as hills. For the
   * terrain and what lies on it (`groundLight` in the client lights grass and water the same way).
   */
  terrain?: boolean
  /**
   * Paints a high-visibility vest over a shirt marked with a role in its vertex colours' alpha (0.5 an
   * officer, 0.25 a medic), where the alpha of the map says the vest's parts are: the people's model
   * (tools/character/people.py, `ROLE` and `VEST`).
   */
  vests?: boolean
  /**
   * Worn by the field (weathered.wgsl): chipped and rusted edges, streaks, dirt in the creases and dust.
   * `wear` is how much, 0 to 1; `seed`, 0 to 1, places the chips and streaks. Needs the geometry's custom attribute to say where its creases are (as the
   * client's `creaseData` writes it); `null` for none.
   */
  weathering?: Weathering | null
  blend?: Blend
  side?: Side
  depthTest?: boolean
  depthWrite?: boolean
  /** Pushes the surface toward the camera in depth-buffer units, to draw decals over what they lie on. */
  depthBias?: number
  depthBiasSlope?: number
  fog?: boolean
}

/**
 * What a surface looks like. Materials are data: each one is a record in a storage buffer that every
 * draw can index, so a scene with a thousand materials still draws with a handful of pipelines. Only the
 * render-state fields (blend, side, depth) pick the pipeline; the rest can change per frame for free.
 * After changing a field, call `needsUpdate()`.
 */
export class Material {
  readonly id = nextId++
  name: string
  lit: boolean
  readonly color: Color
  opacity: number
  readonly emissive: Color
  vertexColors: boolean
  map: Texture | null
  mapCustom: boolean
  normalMap: Texture | null
  normalMapTone: boolean
  tangentNormals: boolean
  surface: Texture | null
  readonly uvOffset: [number, number]
  craters: boolean
  snow: boolean
  marsh: boolean
  stones: Texture | null
  rock: boolean
  grain: { turf: Texture; soil: Texture } | null
  worn: boolean
  asphalt: boolean
  ground: boolean
  walls: Texture | null
  glow: boolean
  rim: number
  gloss: number
  glass: boolean
  terrain: boolean
  vests: boolean
  weathering: Weathering | null
  blend: Blend
  side: Side
  depthTest: boolean
  depthWrite: boolean
  depthBias: number
  depthBiasSlope: number
  fog: boolean
  /** Bumped by `needsUpdate`. */
  version = 0
  /** @internal the renderer's slot in the material buffer. */
  gpu: unknown = undefined
  disposed = false

  constructor(params: MaterialParams = {}) {
    this.name = params.name ?? ''
    this.lit = params.lit ?? true
    this.color = toColor(params.color ?? 0xffffff)
    this.opacity = params.opacity ?? 1
    this.emissive = toColor(params.emissive ?? 0x000000)
    this.vertexColors = params.vertexColors ?? false
    this.map = params.map ?? null
    this.mapCustom = params.mapCustom ?? false
    this.normalMap = params.normalMap ?? null
    this.normalMapTone = params.normalMapTone ?? false
    this.tangentNormals = params.tangentNormals ?? false
    this.surface = params.surface ?? null
    this.uvOffset = params.uvOffset ? [params.uvOffset[0], params.uvOffset[1]] : [0, 0]
    this.craters = params.craters ?? false
    this.snow = params.snow ?? false
    this.marsh = params.marsh ?? false
    this.stones = params.stones ?? null
    this.rock = params.rock ?? false
    this.grain = params.grain ?? null
    this.worn = params.worn ?? false
    this.asphalt = params.asphalt ?? false
    this.ground = params.ground ?? false
    this.walls = params.walls ?? null
    this.glow = params.glow ?? false
    this.rim = params.rim ?? 0
    this.gloss = params.gloss ?? 0
    this.glass = params.glass ?? false
    this.terrain = params.terrain ?? false
    this.vests = params.vests ?? false
    this.weathering = params.weathering ? { ...params.weathering } : null
    this.blend = params.blend ?? 'opaque'
    this.side = params.side ?? 'front'
    this.depthTest = params.depthTest ?? true
    this.depthWrite = params.depthWrite ?? this.blend === 'opaque'
    this.depthBias = params.depthBias ?? 0
    this.depthBiasSlope = params.depthBiasSlope ?? 0
    this.fog = params.fog ?? true
  }

  /** A material with the same settings, which changes independently. */
  clone(): Material {
    const copy = new Material(this.params())
    copy.name = this.name
    return copy
  }

  /** @internal this material's settings in constructor form. */
  protected params(): MaterialParams {
    return {
      lit: this.lit,
      color: this.color,
      opacity: this.opacity,
      emissive: this.emissive,
      vertexColors: this.vertexColors,
      map: this.map,
      mapCustom: this.mapCustom,
      normalMap: this.normalMap,
      normalMapTone: this.normalMapTone,
      tangentNormals: this.tangentNormals,
      surface: this.surface,
      uvOffset: this.uvOffset,
      craters: this.craters,
      snow: this.snow,
      marsh: this.marsh,
      stones: this.stones,
      rock: this.rock,
      grain: this.grain,
      worn: this.worn,
      asphalt: this.asphalt,
      ground: this.ground,
      walls: this.walls,
      glow: this.glow,
      rim: this.rim,
      gloss: this.gloss,
      glass: this.glass,
      terrain: this.terrain,
      vests: this.vests,
      weathering: this.weathering,
      blend: this.blend,
      side: this.side,
      depthTest: this.depthTest,
      depthWrite: this.depthWrite,
      depthBias: this.depthBias,
      depthBiasSlope: this.depthBiasSlope,
      fog: this.fog,
    }
  }

  get transparent() {
    return this.blend !== 'opaque'
  }

  needsUpdate() {
    this.version++
  }

  dispose() {
    this.disposed = true
    this.version++
  }
}

function toColor(c: Color | number): Color {
  return typeof c === 'number' ? Color.hex(c) : new Color(c.r, c.g, c.b)
}

/** A uniform value of a ShaderMaterial: a number is an f32, a Color a vec3f, an array of 2 to 4 numbers a vecNf. */
export type UniformValue = number | Color | [number, number] | [number, number, number] | [number, number, number, number]

export interface ShaderMaterialParams extends Omit<MaterialParams, 'lit' | 'map' | 'normalMap' | 'terrain'> {
  /**
   * WGSL defining `fn surface(s: Surface) -> vec4f`, the fragment's linear colour and alpha before fog.
   * `Surface` has `world`, `normal` (unit, facing the viewer), `color` (material colour × tint × vertex
   * colour), `uv`, `custom` (the geometry's custom attribute), `front`, `viewDepth` and `extra` (what the
   * material's `vertex` code wrote to `vertexExtra`, interpolated; zeros without it). Uniforms are
   * fields of `params`; textures are bound by their names, with `materialSampler` to sample them. The
   * frame's `frame.cameraPos`, `frame.sunDir`, `frame.fog.w` (seconds) and the rest are in scope too.
   */
  wgsl: string
  /**
   * WGSL defining `fn displace(world: vec3f, custom: vec4f, color: vec4f) -> vec3f`, which moves each
   * vertex in world space before it is projected; `custom` is the vertex's own attribute, `color` its
   * colour as the fragment gets it (material × instance tint × vertex colour). `vertexModel` (the
   * object's or instance's model matrix) and `vertexUv` (the vertex's uv) are in scope as well.
   * It sees `params`, `frame` and the material's textures too (sampled with `textureSampleLevel`). Moved vertices can leave the geometry's bounds: pad them, or turn
   * the mesh's `frustumCulled` off. Shadows are cast from the unmoved vertices.
   */
  vertex?: string
  uniforms?: Record<string, UniformValue>
  textures?: Record<string, Texture>
  /**
   * Binds the sun's shadow map and puts `fn sunShadow(world: vec3f, normal: vec3f) -> f32` (3×3 PCF, as
   * standard materials take it) and the cheaper single-tap `sunShadowTap` in scope: 0 in shadow, 1 lit.
   */
  shadows?: boolean
  /**
   * Draws the material twice in the main pass: first depth only (`PREPASS` is 1, and `surface` should
   * only decide what it discards, and return), then shaded where its depth won (`PREPASS` is 2, and it
   * need discard nothing). For alpha-tested surfaces stacked many deep, such as tree impostors, where
   * shading every layer costs far more than drawing the shape twice. The reflection draws it once.
   */
  depthPrepass?: boolean
  /**
   * Lets `surface` say which of a pixel's samples it covers, by setting `surfaceMask` (a bit a sample,
   * all of them unless it is set). `SAMPLES` is how many there are, 1 without multisampling. Two
   * surfaces that share a pixel's samples between them are blended as the pass resolves, where a
   * `discard` gives each pixel wholly to one: a cross-fade without a screen-door pattern, or an
   * alpha-tested edge that is anti-aliased.
   */
  coverage?: boolean
}

/**
 * A material with its own fragment code. It draws with its own pipeline, so it does not batch with
 * standard materials, but meshes sharing one ShaderMaterial and geometry still draw as one call.
 * Change `uniforms` values freely and call `needsUpdate()` to send them.
 */
export class ShaderMaterial extends Material {
  readonly wgsl: string
  readonly vertex: string | undefined
  readonly uniforms: Record<string, UniformValue>
  readonly textures: Record<string, Texture>
  readonly shadows: boolean
  readonly depthPrepass: boolean
  readonly coverage: boolean

  constructor(params: ShaderMaterialParams) {
    super({ ...params, lit: false })
    this.wgsl = params.wgsl
    this.vertex = params.vertex
    this.uniforms = { ...params.uniforms }
    this.textures = { ...params.textures }
    this.shadows = params.shadows ?? false
    this.depthPrepass = params.depthPrepass ?? false
    this.coverage = params.coverage ?? false
  }
}
