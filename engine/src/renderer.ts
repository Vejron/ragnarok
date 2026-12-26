import { BOUNDS_BYTES, Effect, type EffectContext } from './fx/effect'
import { Flipbook } from './fx/flipbook'
import { GeometryArena, VERTEX_LAYOUT, type GeometrySlot } from './gpu/arena'
import { BoneTable } from './gpu/bones'
import { CraterBuffers } from './gpu/craters'
import { ScarBuffers } from './gpu/scars'
import { LightBuffers } from './gpu/lights'
import { MaterialTable } from './gpu/materials'
import { ObjectTable } from './gpu/objects'
import { MaterialResources, type CustomProgram } from './gpu/resources'
import { TextureStore, type TextureSlot } from './gpu/textures'
import { GpuTimer } from './gpu/timer'
import { SHADOW_WGSL } from './materials/shadow.wgsl'
import { FAMILY_NAMES, familyHas, familyOf, type Family } from './materials/families'
import { NOISE_CELLS, noisePixels } from './materials/noise.wgsl'
import { standardWgsl } from './materials/standard.wgsl'
import { Frustum } from './math/frustum'
import * as mat4 from './math/mat4'
import { SkyPass } from './passes/sky'
import { LightShafts, type ShaftLight } from './passes/shafts'
import { EyeAdaptation } from './passes/exposure'
import { LensFlarePass, type FlareLight } from './passes/flare'
import { LampBeams } from './passes/beams'
import { HorizonPass } from './passes/horizon'
import { CLOUD_HEIGHT } from './materials/sky.wgsl'
import { transmittance } from './scene/atmosphere'
import { HudLayer, HudPass } from './hud/layer'
import { PanelLayer, PanelPass } from './passes/panels'
import { BOUNDS_SLOTS, HalfResolution } from './passes/halfres'
import { LIGHT_CELL, LightGrid } from './scene/lightgrid'
import { OUTPUT_WGSL } from './passes/output.wgsl'
import type { PerspectiveCamera } from './scene/camera'
import { ShaderMaterial, type Material } from './scene/material'
import { FADE_MARGIN, InstancedMesh, Mesh, levelAt } from './scene/mesh'
import type { Node } from './scene/node'
import { MAX_PART_LEVELS, Stretches, type MeshParts } from './scene/parts'
import { Craters } from './scene/craters'
import { Scars } from './scene/scars'
import type { Scene } from './scene/scene'
import { Texture } from './scene/texture'
import { SkinnedMesh } from './scene/skin'


/** Storage buffers the vertex stage needs for scars to dent vertices: the scene's six, the scar list and the particles' two. One past WebGPU's default 8. */
const VERTEX_SCAR_BUFFERS = 9
/** Where a mesh is drawn: with the world, held in front of the camera over it, or as an overlay over everything. */
type Layer = 'world' | 'held' | 'overlay'

/** Floats in the frame uniform block. Matches `Frame` in common.wgsl. */
const FRAME_FLOATS = 156

/**
 * The plane the water mirrors the scene in: `y` metres high at `(x, z)`, rising `slopeX` metres a metre
 * along x and `slopeZ` along z. A river falling along its course mirrors in a plane tilted with it.
 */
export interface MirrorPlane {
  x: number
  y: number
  z: number
  slopeX: number
  slopeZ: number
}
/**
 * A scope's view of the scene (`Renderer.scopeView`): where it looks from and how narrowly, as a camera
 * whose picture is square.
 */
export interface ScopeView {
  camera: PerspectiveCamera
}
/** A scope's picture is this many pixels a side, whatever the screen's size. */
export const SCOPE_SIZE = 512
/**
 * Casters smaller than this, metres of bounding radius, are left out of the far shadows' height map: what
 * they shade is far off, and there they would cost draws and show as nothing.
 */
const FAR_CASTER_MIN_RADIUS = 1.5
/** How far over and under the camera the height map reaches, metres: anything a world holds. */
const HEIGHT_REACH = 1500
/**
 * How far the sun must turn before the horizon is worked out again, radians: coarser than the shadow
 * map's step (`SunShadow.step`), since the pass costs about 0.3 ms and the far shadows it moves are soft
 * and far off. Every two seconds or so of the game's day.
 */
const HORIZON_STEP = 0.002
/** The sunlight on a white cloud against the atmosphere's tinted radiance for a sun of illuminance 1. */
const CLOUD_SUNLIGHT = 0.12
/** The sun's angular radius as drawn (`SUN_RADIUS` in sky.wgsl), radians: how wide the flare's visibility taps spread. */
const SUN_RADIUS = 0.0095
/** How much the moon's shafts count against the sun's, at full moonlight. */
const MOON_SHAFTS = 0.3
const HDR_FORMAT: GPUTextureFormat = 'rgba16float'
const DEPTH_FORMAT: GPUTextureFormat = 'depth32float'
/** The sun's shadow map: 16 bits over its depth range (400 m) are steps of 6 mm. */
const SHADOW_FORMAT: GPUTextureFormat = 'depth16unorm'

/**
 * The usage of an attachment that is cleared when its pass begins and discarded when it ends, and
 * used for nothing else: the multisampled colour, which only its resolve outlives. Where the browser
 * knows `TRANSIENT_ATTACHMENT`, a tiled GPU then gives it no memory at all (it lives in the tile);
 * elsewhere it is an attachment like any other.
 */
const passOnly = () => GPUTextureUsage.RENDER_ATTACHMENT | ((GPUTextureUsage as { TRANSIENT_ATTACHMENT?: number }).TRANSIENT_ATTACHMENT ?? 0)
/** The reflection holds nothing smaller than this share of the view's distance. */
const REFLECT_MIN_SIZE = 0.01

/**
 * Copies sample 0 of the multisampled scene depth into a single-sample depth texture, so what reads the
 * depth after the main pass (effects, shafts, beams, the flare) reads a quarter of the memory, and
 * the effects can draw at one sample a pixel onto the resolved image.
 */
const DEPTH_COPY_WGSL = /* wgsl */ `
@group(0) @binding(0) var depth: texture_depth_multisampled_2d;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
  let uv = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
  return vec4f(uv * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs(@builtin(position) pos: vec4f) -> @builtin(frag_depth) f32 {
  return textureLoad(depth, vec2i(pos.xy), 0);
}
`

export interface RendererOptions {
  /** Multisampling for the main pass: 4 (default) or 1. */
  sampleCount?: 1 | 4
  /** Called if the GPU device is lost (driver reset, tab backgrounded too long on some platforms). */
  onDeviceLost?: (info: GPUDeviceLostInfo) => void
}

/** What the last frame cost and drew. */
export class RenderStats {
  /** Draw calls in all passes. */
  drawCalls = 0
  /** Triangles in all passes. */
  triangles = 0
  /** Of `triangles`, those drawn into the shadow maps. */
  shadowTriangles = 0
  /** Instances drawn in all passes (an instanced mesh counts each instance). */
  instances = 0
  /** Object records alive, and how many were rewritten this frame (moved, retinted, new). */
  records = 0
  recordsWritten = 0
  shadowDraws = 0
  /** CPU time inside `render`, ms. */
  cpuMs = 0
  /** Bytes of geometry uploaded this frame: new meshes and changed vertices. */
  uploadBytes = 0
  /** Bytes of skinning matrices sent this frame, and in how many writes. */
  boneBytes = 0
  boneUploads = 0
  pipelines = 0
  materials = 0
  geometryBytes = 0
  /** Point and spot lights listed this frame (in view, on the light grid), and the cell entries they fill. */
  lights = 0
  lightEntries = 0
  /** Smoothed GPU ms per pass, when the device supports timestamp queries. */
  gpuMs: Record<string, number> = {}
  /** The eye's adaptation, read back now and then: the exposure it set and the average luminance it metered. */
  exposure = 1
  luminance = 0
}

/** One mesh (or one instanced mesh) to draw in a pass this frame. Pooled. */
interface DrawItem {
  mesh: Mesh
  slot: GeometrySlot
  /** Which of the arena's indices to draw: all of the slot's, or a stretch of them. */
  firstIndex: number
  indexCount: number
  /** First object record and how many (instances). */
  record: number
  count: number
  pipeline: number
  /** The material's resource bind group (textures, or a ShaderMaterial's uniforms). */
  group: number
  order: number
  /** 1 if its shader cuts pixels away (`pipelineCuts`), 0 if every pixel of its triangles is drawn. */
  cuts: number
  depth: number
  /**
   * Which of the mesh's instances to draw, when not all of them: `count` indices from `listFirst` in
   * `list`, each added to `record`. Null draws the first `count`.
   */
  list: Uint32Array | null
  listFirst: number
}

/** The pipeline a material was last given, and everything of the material and its place that picks one. */
/** Which of a material's draws a pipeline is for: its only one, depth only, shaded after that, or the mirror image's. */
type PipelineVariant = 0 | 1 | 2 | 3

interface PickedPipeline {
  version: number
  layer: Layer
  pipeline: number
  program: CustomProgram | null
  blend: Material['blend']
  side: Material['side']
  depthTest: boolean
  depthWrite: boolean
  depthBias: number
  depthBiasSlope: number
  /** Which of the standard shaders draws it; null for a ShaderMaterial. */
  family: Family | null
}

/** Where the lanes of each pass start among the `Stretches` a mesh's parts are gathered in: a lane a level, but one for the far shadows' heights. */
const PARTS_MAIN = 0
const PARTS_SHADOW = PARTS_MAIN + MAX_PART_LEVELS
const PARTS_HEIGHTS = PARTS_SHADOW + MAX_PART_LEVELS
const PARTS_MIRROR = PARTS_HEIGHTS + 1
const PARTS_SCOPE = PARTS_MIRROR + MAX_PART_LEVELS
const PARTS_LANES = PARTS_SCOPE + MAX_PART_LEVELS

/** A run of consecutive draw-list entries drawn with one call. */
interface Batch {
  pipeline: number
  group: number
  slot: GeometrySlot
  firstIndex: number
  indexCount: number
  first: number
  count: number
}

/** What a GPU calls reading textures kept in BC blocks. */
const BLOCKS: GPUFeatureName = 'texture-compression-bc'

/** The GPU a `Renderer` draws with. */
const chosenAdapter = () => navigator.gpu.requestAdapter({ powerPreference: 'high-performance' })

/** Whether a `Renderer` here reads textures kept in blocks (`LevelData`'s BC5); if not they are given as plain texels. */
export async function readsBlocks(): Promise<boolean> {
  return (navigator.gpu && (await chosenAdapter())?.features.has(BLOCKS)) ?? false
}

/**
 * Draws a `Scene` with WebGPU. All object transforms of a frame go into one storage buffer, all
 * materials live in another, and all geometry in one vertex and one index buffer, so a draw call is a
 * pipeline switch at most and then offsets. Meshes sharing geometry and render state become a single
 * instanced draw whatever their materials.
 */
export class Renderer {
  readonly stats = new RenderStats()
  readonly format: GPUTextureFormat
  readonly sampleCount: number
  width = 1
  height = 1
  /** Drawing-buffer pixels per CSS pixel, from the last `setSize`. */
  pixelRatio = 1
  /**
   * How much the output pass sharpens (0 none, up to 1), for a picture drawn at fewer pixels than the
   * screen has, which the browser stretches to fit and so softens.
   */
  sharpen = 0
  /** Tints lit surfaces by how many lights their light-grid cell lists, instead of lighting them. */
  showLightGrid = false
  /**
   * Draw what is opaque nearest first, in bands of `NEAR_BAND` metres, before sorting by state. A GPU
   * that shades triangles as they come (not a tiled one, which finds each pixel's front surface first)
   * shades every hidden layer drawn before the one in front of it; nearest first, most are rejected by
   * depth. A tiled GPU gains nothing by it (within 0.03 ms on Apple's) and the bands break up batches
   * (139 draws became 237 in a town), so `create` turns it on only where the adapter is not Apple's.
   */
  nearFirst = false
  /**
   * Multiplies the distances at which instanced meshes change to their coarser levels
   * (`InstancedMesh.levels`): under 1 they come nearer, for a slower GPU.
   */
  detail = 1
  /** Flat sprites drawn over the finished frame: fill it before each `render`, which draws and empties it. */
  hud = new HudLayer()
  private readonly hudPass: HudPass
  /** Panels hung in the world, a cockpit's dash: fill it before each `render`, which draws and empties it. */
  panels = new PanelLayer()
  private readonly panelPass: PanelPass
  private readonly lightGrid = new LightGrid()
  private readonly lightVisible = (x: number, y: number, z: number, radius: number) =>
    this.frustum.intersectsSphere(x, y, z, radius) || (this.reflectionOn && this.reflectionFrustum.intersectsSphere(x, y, z, radius)) ||
    (this.scopeOn && this.scopeFrustum.intersectsSphere(x, y, z, radius))
  private readonly outputData = new Float32Array(16)
  private readonly beams: LampBeams
  private beamsDrawn = false
  private readonly cameraAt: [number, number, number] = [0, 0, 0]
  private readonly cameraForward: [number, number, number] = [0, 0, -1]
  private readonly sky: SkyPass
  /** The blast's book of frames, baked over the first frames drawn. */
  private readonly flipbook: Flipbook
  private readonly shafts: LightShafts
  private readonly adaptation: EyeAdaptation
  private readonly flare: LensFlarePass
  private readonly shaftLight: ShaftLight = { u: 0, v: 0, strength: 0, length: 0, decay: 0 }
  private readonly flareLight: FlareLight = { x: 0, y: 0, strength: 0, r: 1, g: 1, b: 1, radius: 0 }
  private lastRender = 0
  private readonly inverseViewProj = mat4.create()
  /** The sunlight through the atmosphere at the cloud layer, for `sunlightHeight`. */
  private readonly sunlight = [1, 1, 1]
  private sunlightHeight = NaN
  /** Where in `mainBatches` the translucent draws start: the sky goes in before them. */
  private translucentFrom = 0

  private readonly context: GPUCanvasContext
  private readonly arena: GeometryArena
  private readonly materials: MaterialTable
  private readonly timer: GpuTimer
  private readonly frameData = new Float32Array(FRAME_FLOATS)
  private readonly frameBuffer: GPUBuffer
  private readonly objects: ObjectTable
  private readonly bones: BoneTable
  private readonly craters: CraterBuffers
  private readonly scars: ScarBuffers
  private readonly lights: LightBuffers
  private drawList = new Uint32Array(4096)
  private drawListBuffer: GPUBuffer
  private drawCount = 0
  private frameNumber = 0
  private readonly sceneLayout: GPUBindGroupLayout
  private readonly lightingLayout: GPUBindGroupLayout
  private readonly noise: GPUTextureView
  private readonly mainLayout: GPUPipelineLayout
  private readonly shadowLayout: GPUPipelineLayout
  /** The standard shader's modules by family, and those that clip the mirror image at the water apart. */
  private readonly standardModules = new Map<string, GPUShaderModule>()
  private readonly shadowModule: GPUShaderModule
  private readonly textures: TextureStore
  private readonly resources: MaterialResources
  private readonly pipelines: GPURenderPipeline[] = []
  /** Per pipeline: 'standard', a ShaderMaterial's ('custom', whose group 1 is the material's own), or one that also takes the lighting group at 2 ('shadowed'). */
  private readonly pipelineKind: ('standard' | 'custom' | 'shadowed')[] = []
  /** Per pipeline: whether its shader discards pixels or picks its own samples, so that a tiled GPU cannot tell beforehand what it covers. */
  private readonly pipelineCuts: boolean[] = []
  private readonly pipelineKeys = new Map<string, number>()
  /**
   * Each material's pipelines (its own, its depth pre-pass and its draw after that), with what of the
   * material each was picked by. Weak, so a material that is gone takes its entry with it.
   */
  private readonly materialPipelines = new WeakMap<Material, (PickedPipeline | undefined)[]>()
  private readonly shadowPipelines: GPURenderPipeline[]
  /** Draws the far shadows' casters into the height map, looking straight down: by the material's side, as the shadow's. */
  private readonly heightPipelines: GPURenderPipeline[]
  private readonly outputPipeline: GPURenderPipeline
  private readonly outputUniform: GPUBuffer
  private readonly linearSampler: GPUSampler
  private readonly comparisonSampler: GPUSampler
  private sceneGroup: GPUBindGroup | null = null
  private sceneGroupKey = ''
  private lightingGroup: GPUBindGroup | null = null
  private outputGroup: GPUBindGroup | null = null
  private colorTarget: GPUTexture | null = null
  private depthTarget: GPUTexture | null = null
  /**
   * The scene's depth at one sample a pixel: a copy of the multisampled depth's first sample, or the
   * depth target itself without multisampling. Everything after the main pass reads this one.
   */
  private sceneDepth: GPUTexture | null = null
  private readonly depthCopyPipeline: GPURenderPipeline | null = null
  private depthCopyGroup: GPUBindGroup | null = null
  private hdrTarget: GPUTexture | null = null
  private shadowMap: GPUTexture
  /** The far shadows' height map and the sun's horizon over it, 1 texel a side while far shadows are off. */
  private readonly horizon: HorizonPass
  private readonly frustum = new Frustum()
  private readonly shadowFrustum = new Frustum()
  private readonly shadowMatrix = mat4.create()
  private readonly heightFrustum = new Frustum()
  private readonly heightMatrix = mat4.create()
  private readonly lightView = mat4.create()
  private readonly lightProjection = mat4.create()
  /** The unit vector toward the sun that the shadow maps are drawn from: the sun's, moved on in steps. */
  private readonly shadowDir = new Float64Array([0, 1, 0])
  /** Whether shaded pixels look in the horizon map, whether the height map is redrawn this frame, and whether the horizon is worked out again. */
  private farShadowsOn = false
  private heightsDrawn = false
  private horizonStale = false
  /** The frame the height map was last drawn in, and where its centre stood then (world x, z), the height of its depth 0 and its side (m). */
  private heightsDrawnAt = -Infinity
  private readonly heightsAt = new Float64Array(4)
  /** The unit vector toward the sun the horizon was last worked out for. */
  private readonly horizonDir = new Float64Array(3)
  private readonly stack: Node[] = []
  private readonly pool: DrawItem[] = []
  private poolUsed = 0
  /** The frame's batches, kept from frame to frame as the draw items are. */
  private readonly batchPool: Batch[] = []
  private batchesUsed = 0
  /** This frame's lists of instances (`DrawItem.list`), handed out from the front. */
  private scratch = new Uint32Array(16384)
  private scratchUsed = 0
  private readonly levelSlots: GeometrySlot[] = []
  /** The same for the shadow pass, which draws a level's `shadow` where it has one. */
  private readonly levelShadowSlots: GeometrySlot[] = []
  /** How many instances each level's list holds so far: the view's lists, then the sun's. */
  private levelCounts = new Uint32Array(16)
  private levelFrom2 = new Float64Array(8)
  /** Per level, squared: where its fade band starts (Infinity for none) and where the one before it stops being drawn. */
  private levelFadeFrom2 = new Float64Array(8)
  private levelFadeTo2 = new Float64Array(8)
  private readonly opaque: DrawItem[] = []
  /** Depth-only draws of materials with `depthPrepass`, first in the main pass. */
  private readonly prepass: DrawItem[] = []
  /** Opaque draws that wait until the solid ones are in: those with a depth pre-pass, and those of a `renderOrder` over 0. */
  private readonly later: DrawItem[] = []
  private readonly transparent: DrawItem[] = []
  private readonly overlay: DrawItem[] = []
  /** Held meshes: the end of the main pass, over the scene but writing depth (`Mesh.held`). */
  private readonly held: DrawItem[] = []
  /** Where in `mainBatches` the overlay's draws start. */
  private overlayFrom = 0

  /**
   * The scene mirrored in the water's plane, for water to sample: RGB is the scene, alpha is where it drew
   * anything (the rest is sky). Drawn only while `reflectionPlane` is set; set it to null for no pass.
   * Draws opaque meshes only, within `reflectionRange` metres, at `reflectionScale` of the screen's size.
   */
  readonly reflection = new Texture({ data: new Uint8Array(4), width: 1, height: 1 }, { srgb: false, wrap: 'clamp', mipmaps: false })
  reflectionPlane: MirrorPlane | null = null
  /**
   * The sky above the horizon folded into a square, redrawn each frame there is a sky, for materials
   * that mirror it: sample it at `skyPanoramaUv(dir)` and pass that to `skyFrom(dir, sample)`.
   */
  readonly skyPanorama = new Texture({ data: new Uint8Array(4), width: 1, height: 1 }, { srgb: false, wrap: 'clamp', mipmaps: false })
  reflectionScale = 0.5
  reflectionRange = 300
  private reflectionOn = false
  /** The mirror's unit normal, pointing up, and its distance from the origin along it, metres (`reflectionPlane`'s). */
  private readonly mirrorNormal = new Float32Array(3)
  private mirrorOffset = 0
  private reflectionTarget: { width: number; height: number; color: GPUTexture | null; depth: GPUTexture; resolve: GPUTexture } | null = null
  private readonly reflectionFrame = new Float32Array(FRAME_FLOATS)
  private readonly reflectionFrameBuffer: GPUBuffer
  private reflectionGroup: GPUBindGroup | null = null
  private readonly reflectionFrustum = new Frustum()
  private readonly reflectionView = mat4.create()
  private readonly reflectionProjection = mat4.create()
  private readonly reflectionViewProjection = mat4.create()
  private readonly mirror = mat4.create()
  private readonly reflected: DrawItem[] = []
  private readonly reflectionBatches: Batch[] = []
  /**
   * The scene as a scope shows it, for the lens of a gun's sight to sample (RENDERING.md#the-scope):
   * `SCOPE_SIZE` pixels square, drawn from `scopeView`'s camera only while that is set, before the
   * main pass. It holds the world (the meshes of the `world` layer that are `inScope`), the sky, and
   * the effects that draw at full resolution (rounds in flight, sparks, flashes); not the smoke drawn
   * at half resolution, the lamps' beams or the sun's shafts. Levels of detail are the
   * screen's: each instance is drawn at the level its distance from the screen's camera picks.
   */
  readonly scopePicture = new Texture({ data: new Uint8Array(4), width: 1, height: 1 }, { srgb: false, wrap: 'clamp', mipmaps: false })
  scopeView: ScopeView | null = null
  /**
   * The field of view the distances of a mesh's parts (`MeshParts.from`) are meant for, degrees: through a
   * narrower one everything is seen larger, and they are as much further off.
   */
  nakedFov = 65
  private zoom = 1
  private scopeZoom = 1
  private scopeOn = false
  private scopeTarget: { color: GPUTexture | null; depth: GPUTexture; depthView: GPUTextureView; sceneDepth: GPUTexture; sceneDepthView: GPUTextureView; resolve: GPUTexture; copyGroup: GPUBindGroup | null } | null = null
  private readonly scopeFrame = new Float32Array(FRAME_FLOATS)
  private readonly scopeFrameBuffer: GPUBuffer
  private scopeGroup: GPUBindGroup | null = null
  private readonly scopeFrustum = new Frustum()
  private readonly scoped: DrawItem[] = []
  private readonly scopedTransparent: DrawItem[] = []
  private readonly scopeBatches: Batch[] = []
  /** Where in `scopeBatches` the translucent draws start. */
  private scopeTranslucentFrom = 0
  private readonly casters: DrawItem[] = []
  private readonly heightCasters: DrawItem[] = []
  private readonly effects: Effect[] = []
  /** Bumped when the render targets are recreated, for effects holding views of them. */
  private targetsVersion = 0
  private readonly halfResolution: HalfResolution
  private readonly mainBatches: Batch[] = []
  private readonly shadowBatches: Batch[] = []
  private readonly heightBatches: Batch[] = []
  private camX = 0
  private camY = 0
  private camZ = 0
  private shadowsOn = false
  /** Whether scars press vertices in (the device allows the vertex stage `VERTEX_SCAR_BUFFERS`), or only shade the dents. */
  readonly vertexScars: boolean

  static async create(canvas: HTMLCanvasElement, options: RendererOptions = {}): Promise<Renderer> {
    if (!navigator.gpu) throw new Error('WebGPU is not available in this browser')
    const adapter = await chosenAdapter()
    if (!adapter) throw new Error('No WebGPU adapter')
    const requiredFeatures: GPUFeatureName[] = []
    if (adapter.features.has('timestamp-query')) requiredFeatures.push('timestamp-query')
    // Textures kept in blocks (`LevelData`): a quarter of the memory. Every desktop GPU has it.
    if (adapter.features.has(BLOCKS)) requiredFeatures.push(BLOCKS)
    // The geometry arena is one vertex buffer; take what the GPU allows rather than the 256 MB default.
    // Scars dent vertices when the vertex stage may read one more storage buffer than the default 8:
    // asked for where the adapter has it (VERTEX_SCAR_BUFFERS).
    const requiredLimits = { maxBufferSize: adapter.limits.maxBufferSize, maxStorageBuffersPerShaderStage: Math.min(adapter.limits.maxStorageBuffersPerShaderStage, VERTEX_SCAR_BUFFERS) }
    const device = await adapter.requestDevice({ requiredFeatures, requiredLimits })
    const renderer = new Renderer(canvas, device, options)
    renderer.nearFirst = adapter.info.vendor !== 'apple'
    return renderer
  }

  constructor(readonly canvas: HTMLCanvasElement, readonly device: GPUDevice, options: RendererOptions = {}) {
    this.sampleCount = options.sampleCount ?? 4
    this.vertexScars = device.limits.maxStorageBuffersPerShaderStage >= VERTEX_SCAR_BUFFERS
    device.lost.then((info) => {
      if (options.onDeviceLost) options.onDeviceLost(info)
      else console.error(`WebGPU device lost: ${info.message}`)
    })
    device.addEventListener('uncapturederror', (event) => console.error('WebGPU:', (event as GPUUncapturedErrorEvent).error.message))

    const context = canvas.getContext('webgpu')
    if (!context) throw new Error('Could not get a WebGPU canvas context')
    this.context = context
    this.format = navigator.gpu.getPreferredCanvasFormat()
    context.configure({ device, format: this.format, alphaMode: 'opaque' })

    this.arena = new GeometryArena(device)
    this.materials = new MaterialTable(device)
    this.textures = new TextureStore(device)
    this.resources = new MaterialResources(device, this.textures)
    this.resources.watch = this.skyPanorama
    this.timer = new GpuTimer(device, 12)
    this.frameBuffer = device.createBuffer({ label: 'frame', size: FRAME_FLOATS * 4, usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST })
    this.reflectionFrameBuffer = device.createBuffer({ label: 'reflection frame', size: FRAME_FLOATS * 4, usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST })
    this.scopeFrameBuffer = device.createBuffer({ label: 'scope frame', size: FRAME_FLOATS * 4, usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST })
    this.objects = new ObjectTable(device)
    this.bones = new BoneTable(device)
    this.craters = new CraterBuffers(device, new Craters())
    this.scars = new ScarBuffers(device, new Scars())
    this.lights = new LightBuffers(device, this.lightGrid)
    this.drawListBuffer = this.makeDrawListBuffer(this.drawList.length)
    this.comparisonSampler = device.createSampler({ compare: 'less-equal', magFilter: 'linear', minFilter: 'linear' })
    this.shadowMap = this.makeShadowMap(1)
    this.horizon = new HorizonPass(device)
    this.flipbook = new Flipbook(device)

    // Compute sees the scene group too: the sky panorama is worked out from the frame's sky.
    const both = GPUShaderStage.VERTEX | GPUShaderStage.FRAGMENT | GPUShaderStage.COMPUTE
    const fragment = GPUShaderStage.FRAGMENT | GPUShaderStage.COMPUTE
    this.sceneLayout = device.createBindGroupLayout({
      label: 'scene',
      entries: [
        { binding: 0, visibility: both, buffer: { type: 'uniform' } },
        { binding: 1, visibility: both, buffer: { type: 'read-only-storage' } },
        { binding: 2, visibility: both, buffer: { type: 'read-only-storage' } },
        { binding: 3, visibility: GPUShaderStage.VERTEX, buffer: { type: 'read-only-storage' } },
        { binding: 4, visibility: GPUShaderStage.VERTEX, buffer: { type: 'read-only-storage' } },
        { binding: 5, visibility: both, buffer: { type: 'read-only-storage' } },
        { binding: 6, visibility: both, buffer: { type: 'read-only-storage' } },
        { binding: 7, visibility: GPUShaderStage.FRAGMENT, buffer: { type: 'read-only-storage' } },
        { binding: 8, visibility: GPUShaderStage.FRAGMENT, buffer: { type: 'read-only-storage' } },
        { binding: 9, visibility: fragment, texture: { sampleType: 'float' } },
        { binding: 10, visibility: fragment, texture: { sampleType: 'float' } },
        { binding: 11, visibility: fragment, sampler: { type: 'filtering' } },
        { binding: 12, visibility: fragment, sampler: { type: 'filtering' } },
        // The vertex stage reads it only where the device allows it a ninth storage buffer (particles bind two of their own).
        { binding: 13, visibility: this.vertexScars ? GPUShaderStage.VERTEX | GPUShaderStage.FRAGMENT : GPUShaderStage.FRAGMENT, buffer: { type: 'read-only-storage' } },
        // The cloud field the sky pass works out from the cloud map: the clouds as they are this moment.
        { binding: 14, visibility: fragment, texture: { sampleType: 'float' } },
        // The random numbers behind the surfaces' patterns (noise.wgsl).
        { binding: 15, visibility: fragment, texture: { sampleType: 'float' } },
      ],
    })
    const noise = device.createTexture({ label: 'noise', size: [NOISE_CELLS, NOISE_CELLS], format: 'rg8unorm', usage: GPUTextureUsage.TEXTURE_BINDING | GPUTextureUsage.COPY_DST })
    device.queue.writeTexture({ texture: noise }, noisePixels(), { bytesPerRow: NOISE_CELLS * 2 }, [NOISE_CELLS, NOISE_CELLS])
    this.noise = noise.createView()
    this.sky = new SkyPass(device, this.sceneLayout, this.sampleCount, HDR_FORMAT, DEPTH_FORMAT)
    this.skyPanorama.gpu = { texture: this.sky.panorama, view: this.sky.panorama.createView(), version: this.skyPanorama.version, device } satisfies TextureSlot
    this.lightingLayout = device.createBindGroupLayout({
      label: 'lighting',
      entries: [
        { binding: 1, visibility: GPUShaderStage.FRAGMENT, texture: { sampleType: 'depth' } },
        { binding: 2, visibility: GPUShaderStage.FRAGMENT, sampler: { type: 'comparison' } },
        { binding: 3, visibility: GPUShaderStage.FRAGMENT, texture: { sampleType: 'unfilterable-float' } },
      ],
    })
    this.mainLayout = device.createPipelineLayout({ bindGroupLayouts: [this.sceneLayout, this.lightingLayout, this.resources.texturesLayout] })
    this.shadowLayout = device.createPipelineLayout({ bindGroupLayouts: [this.sceneLayout] })
    // Parsed while the world loads; what mixes the families is rare enough to wait for.
    for (const family of FAMILY_NAMES) if (family !== 'any') this.standardFor(family, false)
    this.shadowModule = device.createShaderModule({ label: 'shadow', code: SHADOW_WGSL })
    const shadowPipelines = (entryPoint: string) => (['back', 'none'] as GPUCullMode[]).map((cullMode) =>
      device.createRenderPipeline({
        label: `shadow ${entryPoint} ${cullMode}`,
        layout: this.shadowLayout,
        vertex: { module: this.shadowModule, entryPoint, buffers: [VERTEX_LAYOUT] },
        primitive: { topology: 'triangle-list', cullMode },
        depthStencil: { format: SHADOW_FORMAT, depthWriteEnabled: true, depthCompare: 'less', depthBias: 1, depthBiasSlopeScale: 1.5 },
      }),
    )
    this.shadowPipelines = shadowPipelines('vs')
    // Seen from straight above, the highest surface is the nearest: depth \`less\` keeps it.
    this.heightPipelines = (['back', 'none'] as GPUCullMode[]).map(() =>
      device.createRenderPipeline({
        label: 'heights',
        layout: this.shadowLayout,
        vertex: { module: this.shadowModule, entryPoint: 'vsHeight', buffers: [VERTEX_LAYOUT] },
        primitive: { topology: 'triangle-list', cullMode: 'none' },
        depthStencil: { format: 'depth32float', depthWriteEnabled: true, depthCompare: 'less' },
      }),
    )

    if (this.sampleCount > 1) {
      const copy = device.createShaderModule({ label: 'depth copy', code: DEPTH_COPY_WGSL })
      this.depthCopyPipeline = device.createRenderPipeline({
        label: 'depth copy',
        layout: 'auto',
        vertex: { module: copy, entryPoint: 'vs' },
        fragment: { module: copy, entryPoint: 'fs', targets: [] },
        primitive: { topology: 'triangle-list' },
        depthStencil: { format: DEPTH_FORMAT, depthWriteEnabled: true, depthCompare: 'always' },
      })
    }
    const outputModule = device.createShaderModule({ label: 'output', code: OUTPUT_WGSL })
    this.outputPipeline = device.createRenderPipeline({
      label: 'output',
      layout: 'auto',
      vertex: { module: outputModule, entryPoint: 'vs' },
      fragment: { module: outputModule, entryPoint: 'fs', targets: [{ format: this.format }] },
      primitive: { topology: 'triangle-list' },
    })
    this.halfResolution = new HalfResolution(device, HDR_FORMAT, DEPTH_FORMAT)
    this.linearSampler = device.createSampler({ magFilter: 'linear', minFilter: 'linear' })
    this.outputUniform = device.createBuffer({ size: this.outputData.byteLength, usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST })
    this.shafts = new LightShafts(device, false)
    this.adaptation = new EyeAdaptation(device)
    this.flare = new LensFlarePass(device, this.format, false)
    this.beams = new LampBeams(device, false)
    this.hudPass = new HudPass(device, this.format, this.textures)
    this.panelPass = new PanelPass(device, HDR_FORMAT, DEPTH_FORMAT, this.textures, this.adaptation.state)
    this.setSize(canvas.clientWidth || 1, canvas.clientHeight || 1, 1)
  }

  /** Sizes the canvas's drawing buffer to `width`×`height` CSS pixels at `pixelRatio`. */
  setSize(width: number, height: number, pixelRatio = 1) {
    const w = Math.max(1, Math.floor(width * pixelRatio))
    const h = Math.max(1, Math.floor(height * pixelRatio))
    if (w === this.width && h === this.height && this.hdrTarget) return
    this.width = w
    this.height = h
    this.pixelRatio = pixelRatio
    this.canvas.width = w
    this.canvas.height = h
    this.colorTarget?.destroy()
    this.depthTarget?.destroy()
    if (this.sceneDepth !== this.depthTarget) this.sceneDepth?.destroy()
    this.hdrTarget?.destroy()
    const size = [w, h]
    this.colorTarget = this.sampleCount > 1
      ? this.device.createTexture({ label: 'msaa colour', size, format: HDR_FORMAT, sampleCount: this.sampleCount, usage: passOnly() })
      : null
    this.depthTarget = this.device.createTexture({
      label: 'depth',
      size,
      format: DEPTH_FORMAT,
      sampleCount: this.sampleCount,
      usage: GPUTextureUsage.RENDER_ATTACHMENT | GPUTextureUsage.TEXTURE_BINDING,
    })
    this.sceneDepth = this.sampleCount > 1
      ? this.device.createTexture({ label: 'scene depth', size, format: DEPTH_FORMAT, usage: GPUTextureUsage.RENDER_ATTACHMENT | GPUTextureUsage.TEXTURE_BINDING })
      : this.depthTarget
    this.depthCopyGroup = this.depthCopyPipeline
      ? this.device.createBindGroup({ layout: this.depthCopyPipeline.getBindGroupLayout(0), entries: [{ binding: 0, resource: this.depthTarget.createView() }] })
      : null
    this.targetsVersion++
    this.hdrTarget = this.device.createTexture({
      label: 'hdr',
      size,
      format: HDR_FORMAT,
      usage: GPUTextureUsage.RENDER_ATTACHMENT | GPUTextureUsage.TEXTURE_BINDING,
    })
    this.shafts.resize(w, h, this.hdrTarget, this.sceneDepth)
    this.adaptation.resize(this.hdrTarget)
    this.flare.resize(this.sceneDepth)
    this.beams.resize(w, h, this.sceneDepth)
    this.halfResolution.release()
    this.outputGroup = this.device.createBindGroup({
      layout: this.outputPipeline.getBindGroupLayout(0),
      entries: [
        { binding: 0, resource: { buffer: this.outputUniform } },
        { binding: 1, resource: this.hdrTarget.createView() },
        { binding: 2, resource: this.linearSampler },
        { binding: 3, resource: this.shafts.view! },
        { binding: 4, resource: { buffer: this.adaptation.state } },
        { binding: 5, resource: this.beams.view! },
      ],
    })
  }

  /** How many times larger than by the naked eye `camera` sees. */
  private zoomOf(camera: PerspectiveCamera): number {
    return Math.max(1, Math.tan((this.nakedFov * Math.PI) / 360) / Math.tan((camera.fov * Math.PI) / 360))
  }

  render(scene: Scene, camera: PerspectiveCamera) {
    const start = performance.now()
    const stats = this.stats
    const uploadedBefore = this.arena.uploaded
    this.frameNumber++
    scene.updateWorld()
    if (!camera.parent) camera.updateWorld()
    camera.updateMatrices()
    this.frustum.setFromMatrix(camera.viewProjection)
    this.camX = camera.matrixWorld[12]!
    this.camY = camera.matrixWorld[13]!
    this.camZ = camera.matrixWorld[14]!
    this.setupShadow(scene)
    this.setupReflection(camera)
    this.setupScope()
    this.zoom = this.zoomOf(camera)
    this.scopeZoom = this.scopeOn ? this.zoomOf(this.scopeView!.camera) : 1

    this.poolUsed = 0
    this.batchesUsed = 0
    this.scratchUsed = 0
    this.reflected.length = 0
    this.scoped.length = 0
    this.scopedTransparent.length = 0
    this.opaque.length = 0
    this.prepass.length = 0
    this.later.length = 0
    this.transparent.length = 0
    this.overlay.length = 0
    this.held.length = 0
    this.casters.length = 0
    this.heightCasters.length = 0
    this.effects.length = 0
    this.resources.watchSeen = false
    this.collect(scene)
    this.effects.sort((a, b) => a.renderOrder - b.renderOrder)
    this.opaque.sort(this.nearFirst ? byNearBandThenState : byStateThenGeometry)
    this.prepass.sort(this.nearFirst ? byNearBandThenState : byStateThenGeometry)
    this.later.sort(this.nearFirst ? byNearBandThenState : byStateThenGeometry)
    this.transparent.sort(byOrderThenFarToNear)
    this.overlay.sort(byOrderThenFarToNear)
    this.held.sort(byOrderThenFarToNear)
    this.casters.sort(byStateThenGeometry)
    this.heightCasters.sort(byStateThenGeometry)
    this.reflected.sort(byStateThenGeometry)
    this.scoped.sort(byStateThenGeometry)
    this.scopedTransparent.sort(byOrderThenFarToNear)

    this.drawCount = 0
    this.mainBatches.length = 0
    this.reflectionBatches.length = 0
    this.scopeBatches.length = 0
    this.shadowBatches.length = 0
    this.heightBatches.length = 0
    // Solid surfaces first, so that the leaves behind a house or a ridge fail the depth test before they
    // are cut out and shaded: a fifth of a frame in a street with a wood behind it.
    this.writeBatches(this.opaque, this.mainBatches, true)
    this.writeBatches(this.prepass, this.mainBatches, true)
    this.writeBatches(this.later, this.mainBatches, true)
    this.translucentFrom = this.mainBatches.length
    this.writeBatches(this.transparent, this.mainBatches, false)
    this.writeBatches(this.held, this.mainBatches, false)
    this.overlayFrom = this.mainBatches.length
    this.writeBatches(this.overlay, this.mainBatches, false)
    this.writeBatches(this.casters, this.shadowBatches, true)
    this.writeBatches(this.heightCasters, this.heightBatches, true)
    this.writeBatches(this.reflected, this.reflectionBatches, true)
    this.writeBatches(this.scoped, this.scopeBatches, true)
    this.scopeTranslucentFrom = this.scopeBatches.length
    this.writeBatches(this.scopedTransparent, this.scopeBatches, false)

    this.writeFrame(scene, camera)
    this.materials.flush()
    this.objects.flush()
    this.bones.flush()
    stats.boneBytes = this.bones.uploadedBytes
    stats.boneUploads = this.bones.uploads
    this.uploadDrawList()
    this.craters.upload(scene.craters)
    this.scars.upload(scene.scars)
    this.lights.upload(this.lightGrid)
    this.bindScene()

    const encoder = this.device.createCommandEncoder()
    this.timer.begin()
    stats.drawCalls = 0
    stats.triangles = 0
    stats.shadowTriangles = 0
    stats.shadowDraws = 0
    this.flipbook.bake(encoder)
    const effects = this.effectContext(camera)
    for (const effect of this.effects) effect.prepare(effects, encoder)
    const inverted = (scene.sky || scene.beams) && mat4.invert(this.inverseViewProj, camera.viewProjection) !== null
    if (scene.sky) {
      this.sky.update(encoder, scene.sky)
      this.sky.setView(camera)
      if (this.scopeOn) this.sky.setView(this.scopeView!.camera, 1)
      // The panorama is for what mirrors the sky (water): with none of it in view it is not drawn.
      if (this.resources.watchSeen) this.sky.drawPanorama(encoder, this.sceneGroup!)
    }
    if (this.shadowsOn) this.shadowPass(encoder)
    if (this.reflectionOn) this.reflectionPass(encoder, scene)
    if (this.scopeOn) this.scopePasses(encoder, scene, effects)
    this.mainPass(encoder, scene)
    if (this.depthCopyPipeline) this.depthCopyPass(encoder)
    // An effect with nothing alive draws nothing, and a pass with nothing to draw is left out: the
    // effects pass would reload and store the whole image for it.
    let half = false
    let full = this.overlayFrom < this.mainBatches.length || this.panels.drawn
    for (const effect of this.effects) {
      if (effect.idle) continue
      if (effect.halfResolution) half = true
      else full = true
    }
    if (half || full) {
      if (half) this.halfResolutionPass(encoder, effects)
      this.effectsPass(encoder, effects, half, scene)
    }
    this.panels.begin()
    const dt = this.lastRender ? (start - this.lastRender) / 1000 : 0
    this.lastRender = start
    this.adaptation.encode(encoder, scene.adaptation, dt, this.timer.pass('adaptation'))
    const light = this.placeLight(scene, camera)
    this.beamsDrawn = false
    if (inverted && scene.beams) {
      const v = camera.view
      this.cameraAt[0] = this.camX; this.cameraAt[1] = this.camY; this.cameraAt[2] = this.camZ
      this.cameraForward[0] = -v[2]!; this.cameraForward[1] = -v[6]!; this.cameraForward[2] = -v[10]!
      this.beamsDrawn = this.beams.encode(encoder, scene, this.inverseViewProj, this.cameraAt, this.cameraForward, camera.near, camera.far, this.timer.pass('beams'))
    }
    this.shafts.encode(encoder, light && scene.shafts ? this.shaftLight : null, this.width / this.height, (name) => this.timer.pass(name))
    const screen = this.context.getCurrentTexture().createView()
    this.outputPass(encoder, scene, camera, screen, light)
    this.timer.resolve(encoder)
    const reading = scene.adaptation !== null && this.frameNumber % 30 === 0 && this.adaptation.copyOut(encoder)
    // The geometry synced this frame is copied in from its staging buffers before the frame draws it.
    this.arena.flush()
    this.device.queue.submit([encoder.finish()])
    this.timer.read()
    if (reading) this.adaptation.read()
    stats.exposure = scene.adaptation ? this.adaptation.exposure : scene.exposure
    stats.luminance = this.adaptation.luminance
    for (const effect of this.effects) effect.afterSubmit()
    this.materials.collect()
    this.arena.collect()
    this.textures.collect()
    this.objects.sweep(this.frameNumber)
    this.bones.sweep(this.frameNumber)
    this.resources.sweep()

    stats.instances = this.drawCount
    stats.records = this.objects.count
    stats.recordsWritten = this.objects.written
    stats.pipelines = this.pipelines.length + this.shadowPipelines.length + this.heightPipelines.length + 2
    stats.materials = this.materials.count
    stats.geometryBytes = this.arena.usedBytes
    stats.lights = this.lightGrid.count
    stats.lightEntries = this.lightGrid.indexCount
    stats.gpuMs = this.timer.ms
    stats.uploadBytes = this.arena.uploaded - uploadedBefore
    stats.cpuMs = performance.now() - start
  }

  // ---- culling and sorting ----

  private collect(scene: Scene) {
    const stack = this.stack
    stack.length = 0
    stack.push(scene)
    while (stack.length) {
      const node = stack.pop()!
      if (!node.visible) continue
      if (node instanceof Mesh) this.consider(node)
      else if (node instanceof Effect) this.effects.push(node)
      const children = node.children
      for (let i = 0; i < children.length; i++) stack.push(children[i]!)
    }
  }

  private consider(mesh: Mesh) {
    if (mesh instanceof InstancedMesh && mesh.count <= 0) return
    const slot = this.arena.sync(mesh.geometry)
    if (!slot || !slot.indexCount) return
    let m = mesh.matrixWorld
    let bx: number, by: number, bz: number, br: number
    if (mesh instanceof SkinnedMesh) {
      // The bones place a skinned mesh: centre the bind-pose bounds on its root bone, with room to move.
      const root = mesh.skeleton.bones[0]
      if (root) m = root.matrixWorld
      const b = mesh.geometry.bounds
      bx = 0; by = 0; bz = 0; br = b.radius * 1.5 + Math.hypot(b.x, b.y, b.z)
    } else if (mesh instanceof InstancedMesh) {
      const b = instanceBounds(mesh)
      bx = b.x; by = b.y; bz = b.z; br = b.radius
    } else {
      const b = mesh.geometry.bounds
      bx = b.x; by = b.y; bz = b.z; br = b.radius
    }
    const cx = m[0]! * bx + m[4]! * by + m[8]! * bz + m[12]!
    const cy = m[1]! * bx + m[5]! * by + m[9]! * bz + m[13]!
    const cz = m[2]! * bx + m[6]! * by + m[10]! * bz + m[14]!
    const radius = br * mat4.maxScale(m)
    const material = mesh.material
    const inView = !mesh.frustumCulled || this.frustum.intersectsSphere(cx, cy, cz, radius)
    const layer: Layer = mesh.overlay ? 'overlay' : mesh.held ? 'held' : 'world'
    const casts = this.shadowsOn && mesh.castShadow && !material.transparent && layer === 'world'
    const inShadow = casts && (!mesh.frustumCulled || this.shadowFrustum.intersectsSphere(cx, cy, cz, radius))
    const inHeights = casts && this.heightsDrawn && (!mesh.frustumCulled || this.heightFrustum.intersectsSphere(cx, cy, cz, radius)) && holdsStill(mesh)
    const dx = cx - this.camX, dy = cy - this.camY, dz = cz - this.camZ
    const distance2 = dx * dx + dy * dy + dz * dz
    // Only what rises above the mirror, is near and big enough to show, and falls in the mirrored view.
    const mn = this.mirrorNormal
    const inReflection = this.reflectionOn && !material.transparent && layer === 'world' &&
      mn[0]! * cx + mn[1]! * cy + mn[2]! * cz - this.mirrorOffset + radius > 0 && distance2 < this.reflectionRange * this.reflectionRange &&
      radius * radius > distance2 * (REFLECT_MIN_SIZE * REFLECT_MIN_SIZE) &&
      (!mesh.frustumCulled || this.reflectionFrustum.intersectsSphere(cx, cy, cz, radius))
    // What a scope shows: the world in its narrow view, but for what the one looking through it holds.
    const inScope = this.scopeOn && layer === 'world' && mesh.inScope && (!mesh.frustumCulled || this.scopeFrustum.intersectsSphere(cx, cy, cz, radius))
    if (!inView && !inShadow && !inHeights && !inReflection && !inScope) return
    const bones =
      mesh instanceof SkinnedMesh ? this.bones.sync(mesh, this.frameNumber) + 1
      : mesh instanceof InstancedMesh && mesh.skin ? this.bones.syncSkin(mesh.skin, mesh.skin.count, this.frameNumber) + 1
      : 0
    const record = this.objects.sync(mesh, this.materials.sync(material), this.frameNumber, bones)
    if (mesh instanceof InstancedMesh && mesh.levels) {
      return this.considerLevels(mesh, mesh.levels, slot, record, layer, inView, inShadow, inHeights, inReflection, inScope, Math.max(0, Math.sqrt(distance2) - radius), distance2)
    }
    if (mesh.parts) return this.considerParts(mesh, mesh.parts, slot, record, layer, inView, inShadow, inHeights, inReflection, inScope, distance2)
    const count = mesh instanceof InstancedMesh ? mesh.count : 1
    if (inView || inReflection || inScope) {
      const group = material instanceof ShaderMaterial ? this.resources.custom(material) : this.resources.standard(material)
      const pipeline = this.pipelineFor(material, layer)
      if (inView) {
        const item = this.item(mesh, slot, record, count, pipeline, group)
        item.depth = distance2
        this.place(item, material, layer)
      }
      if (inReflection) this.reflected.push(this.item(mesh, slot, record, count, this.pipelineFor(material, layer, 3), group))
      if (inScope) this.placeScoped(this.item(mesh, slot, record, count, pipeline, group), material, distance2)
    }
    if (inShadow) this.casters.push(this.item(mesh, slot, record, count, material.side === 'front' ? 0 : 1, 0))
    // An instanced mesh's bounds are all of its instances, so only a lone mesh is judged by its size.
    if (inHeights && (mesh instanceof InstancedMesh || radius >= FAR_CASTER_MIN_RADIUS)) {
      this.heightCasters.push(this.item(mesh, slot, record, count, material.side === 'front' ? 0 : 1, 0))
    }
  }

  /** Queues a mesh's parts (`Mesh.parts`), each in the passes it is in and at the level its own distance picks. */
  private considerParts(mesh: Mesh, parts: MeshParts, slot: GeometrySlot, record: number, layer: Layer, inView: boolean, inShadow: boolean, inHeights: boolean, inReflection: boolean, inScope: boolean, distance2: number) {
    const material = mesh.material
    const seen = inView || inReflection || inScope
    const to = this.partsTo
    to.mesh = mesh
    to.slot = slot
    to.record = record
    to.layer = layer
    to.group = !seen ? 0 : material instanceof ShaderMaterial ? this.resources.custom(material) : this.resources.standard(material)
    to.pipeline = seen ? this.pipelineFor(material, layer) : 0
    to.mirrored = inReflection ? this.pipelineFor(material, layer, 3) : 0
    to.depth = distance2
    const m = mesh.matrixWorld
    const ox = m[12]!, oy = m[13]!, oz = m[14]!
    const x = this.camX - ox, y = this.camY - oy, z = this.camZ - oz
    const culled = mesh.frustumCulled
    const { boxes, runs, hidden } = parts
    const stretches = this.stretches
    const levels = parts.from.length
    for (let part = 0; part < parts.count; part++) {
      if (hidden[part]) continue
      const b = part * 6
      const x0 = boxes[b]! + ox, y0 = boxes[b + 1]! + oy, z0 = boxes[b + 2]! + oz
      const x1 = boxes[b + 3]! + ox, y1 = boxes[b + 4]! + oy, z1 = boxes[b + 5]! + oz
      const away2 = parts.distance2(part, x, y, z)
      const level = parts.levelAt(away2, this.zoom)
      const run = (part * levels + level) * 4
      if (inView && (!culled || this.frustum.intersectsBox(x0, y0, z0, x1, y1, z1))) stretches.add(PARTS_MAIN + level, runs[run]!, runs[run + 1]!)
      if (inShadow && (!culled || this.shadowFrustum.intersectsBox(x0, y0, z0, x1, y1, z1))) stretches.add(PARTS_SHADOW + level, runs[run + 2]!, runs[run + 3]!)
      if (inHeights && (!culled || this.heightFrustum.intersectsBox(x0, y0, z0, x1, y1, z1))) {
        // The map is kept while the eye moves about under it, so it has everything as from afar.
        const far = (part * levels + levels - 1) * 4
        stretches.add(PARTS_HEIGHTS, runs[far + 2]!, runs[far + 3]!)
      }
      if (inReflection && (!culled || this.reflectionFrustum.intersectsBox(x0, y0, z0, x1, y1, z1))) stretches.add(PARTS_MIRROR + level, runs[run]!, runs[run + 1]!)
      if (inScope && (!culled || this.scopeFrustum.intersectsBox(x0, y0, z0, x1, y1, z1))) {
        const closer = parts.levelAt(away2, this.scopeZoom)
        const at = (part * levels + closer) * 4
        stretches.add(PARTS_SCOPE + closer, runs[at]!, runs[at + 1]!)
      }
    }
    stretches.end()
  }

  /** What `considerParts` is queueing, for `queuePart`. */
  private readonly partsTo = { mesh: null as unknown as Mesh, slot: null as unknown as GeometrySlot, record: 0, layer: 'world' as Layer, group: 0, pipeline: 0, mirrored: 0, depth: 0 }
  /** A lane for each level in each pass, so that parts side by side at one level are one draw. */
  private readonly stretches = new Stretches(PARTS_LANES, (lane, first, count) => this.queuePart(lane, first, count))

  private queuePart(lane: number, first: number, count: number) {
    const to = this.partsTo
    const material = to.mesh.material
    const casts = lane >= PARTS_SHADOW && lane < PARTS_MIRROR
    const pipeline = casts ? (material.side === 'front' ? 0 : 1) : lane >= PARTS_MIRROR && lane < PARTS_SCOPE ? to.mirrored : to.pipeline
    const item = this.item(to.mesh, to.slot, to.record, 1, pipeline, casts ? 0 : to.group)
    item.firstIndex = to.slot.firstIndex + first
    item.indexCount = count
    item.depth = to.depth
    if (lane < PARTS_SHADOW) this.place(item, material, to.layer)
    else if (lane < PARTS_HEIGHTS) this.casters.push(item)
    else if (lane < PARTS_MIRROR) this.heightCasters.push(item)
    else if (lane < PARTS_SCOPE) this.reflected.push(item)
    else this.placeScoped(item, material, to.depth)
  }

  /**
   * An instanced mesh with levels of detail, already found to be in the view, the sun's or the
   * reflection's: each instance is tested on its own and listed under the level its distance picks.
   * The height map takes every instance in it at the coarsest level's shadow.
   * `nearest` is how close to the camera the mesh's bounds come, metres.
   */
  private considerLevels(
    mesh: InstancedMesh, levels: NonNullable<InstancedMesh['levels']>, slot: GeometrySlot, record: number, layer: Layer,
    inView: boolean, inShadow: boolean, inHeights: boolean, inReflection: boolean, inScope: boolean, nearest: number, distance2: number,
  ) {
    const material = mesh.material
    const last = levels.length
    const slots = this.levelSlots
    const shadowSlots = this.levelShadowSlots
    slots.length = 0
    shadowSlots.length = 0
    slots.push(slot)
    shadowSlots.push(slot)
    // A level whose geometry is empty falls back on the one before it.
    for (let i = 0; i < last; i++) {
      const level = levels[i]!
      const s = this.arena.sync(level.geometry)
      slots.push(s && s.indexCount ? s : slots[i]!)
      const shadow = level.shadow ? this.arena.sync(level.shadow) : s
      shadowSlots.push(shadow && shadow.indexCount ? shadow : shadowSlots[i]!)
    }
    const shadowPipeline = material.side === 'front' ? 0 : 1
    const shadowLevel = Math.min(mesh.shadowLevel, last)
    let pipeline = 0, group = 0
    if (inView || inReflection || inScope) {
      group = material instanceof ShaderMaterial ? this.resources.custom(material) : this.resources.standard(material)
      pipeline = this.pipelineFor(material, layer)
      // The mirror image is small and blurred by the water: all of the mesh at its coarsest.
      if (inReflection) this.reflected.push(this.item(mesh, slots[last]!, record, mesh.count, this.pipelineFor(material, layer, 3), group))
    }
    if (!inView && !inShadow && !inHeights && !inScope) return
    // All of it past the last change of level (and the fade into it): one draw of the whole mesh, with no instance looked at.
    const lastFade = last > 0 && levels[last - 1]!.fade ? FADE_MARGIN : 0
    if (last > 0 && levelAt(nearest * nearest, levels, this.detail) === last && nearest >= levels[last - 1]!.from * this.detail + lastFade) {
      if (inView) {
        const item = this.item(mesh, slots[last]!, record, mesh.count, pipeline, group)
        item.depth = distance2
        this.place(item, material, layer)
      }
      if (inScope) this.placeScoped(this.item(mesh, slots[last]!, record, mesh.count, pipeline, group), material, distance2)
      if (inShadow) this.casters.push(this.item(mesh, shadowSlots[last]!, record, mesh.count, shadowPipeline, 0))
      if (inHeights) this.heightCasters.push(this.item(mesh, shadowSlots[last]!, record, mesh.count, shadowPipeline, 0))
      return
    }
    const count = mesh.count
    const spheres = instanceSpheres(mesh)
    // Room for every instance in every level's list, for the view and then for the sun, in the height map's
    // one list, and then in every level's list for a scope.
    const lists = last + 1
    const farList = lists * 2
    const scopeLists = farList + 1
    const all = scopeLists + (inScope ? lists : 0)
    const first = this.reserve(all * count)
    const scratch = this.scratch
    if (this.levelCounts.length < all) this.levelCounts = new Uint32Array(all)
    const counts = this.levelCounts
    counts.fill(0)
    // Each level's distance, squared, so an instance's level is a compare or two.
    if (this.levelFrom2.length < last) this.levelFrom2 = new Float64Array(last)
    const from2 = this.levelFrom2
    if (this.levelFadeFrom2.length < last) {
      this.levelFadeFrom2 = new Float64Array(last)
      this.levelFadeTo2 = new Float64Array(last)
    }
    const fadeFrom2 = this.levelFadeFrom2, fadeTo2 = this.levelFadeTo2
    let fades = false
    for (let i = 0; i < last; i++) {
      const level = levels[i]!
      from2[i] = (level.from * this.detail) ** 2
      // Inside a fade band an instance is listed at both levels; the material dithers between them.
      fadeFrom2[i] = level.fade ? Math.max(0, (level.from - level.fade) * this.detail - FADE_MARGIN) ** 2 : Infinity
      fadeTo2[i] = level.fade ? (level.from * this.detail + FADE_MARGIN) ** 2 : -1
      if (level.fade) fades = true
    }
    const frustum = this.frustum, shadowFrustum = this.shadowFrustum, heightFrustum = this.heightFrustum, scopeFrustum = this.scopeFrustum
    const culled = mesh.frustumCulled
    for (let i = 0; i < count; i++) {
      const o = i * 4
      const r = spheres[o + 3]!
      // An instance scaled to nothing (a felled tree) is not there.
      if (r <= 0) continue
      const x = spheres[o]!, y = spheres[o + 1]!, z = spheres[o + 2]!
      const dx = x - this.camX, dy = y - this.camY, dz = z - this.camZ
      const d2 = dx * dx + dy * dy + dz * dz
      let level = 0
      while (level < last && d2 >= from2[level]!) level++
      if (inView && (!culled || frustum.intersectsSphere(x, y, z, r))) {
        scratch[first + level * count + counts[level]!++] = i
        if (fades) {
          const also = level < last && d2 >= fadeFrom2[level]! ? level + 1 : level > 0 && d2 < fadeTo2[level - 1]! ? level - 1 : -1
          if (also >= 0) scratch[first + also * count + counts[also]!++] = i
        }
      }
      // A scope's picture has it at the level the screen would, and at both through a fade: the materials
      // dither by the distance from the screen's camera, which the scope's is beside.
      if (inScope && (!culled || scopeFrustum.intersectsSphere(x, y, z, r))) {
        scratch[first + (scopeLists + level) * count + counts[scopeLists + level]!++] = i
        if (fades) {
          const also = level < last && d2 >= fadeFrom2[level]! ? level + 1 : level > 0 && d2 < fadeTo2[level - 1]! ? level - 1 : -1
          if (also >= 0) scratch[first + (scopeLists + also) * count + counts[scopeLists + also]!++] = i
        }
      }
      if (inShadow && (!culled || shadowFrustum.intersectsSphere(x, y, z, r))) {
        const cast = lists + Math.max(level, shadowLevel)
        scratch[first + cast * count + counts[cast]!++] = i
      }
      if (inHeights && r >= FAR_CASTER_MIN_RADIUS && (!culled || heightFrustum.intersectsSphere(x, y, z, r))) {
        scratch[first + farList * count + counts[farList]!++] = i
      }
    }
    for (let level = 0; level < lists; level++) {
      const seen = counts[level]!
      if (seen) {
        const item = this.item(mesh, slots[level]!, record, seen, pipeline, group)
        item.depth = distance2
        item.list = scratch
        item.listFirst = first + level * count
        this.place(item, material, layer)
      }
      const through = inScope ? counts[scopeLists + level]! : 0
      if (through) {
        const item = this.item(mesh, slots[level]!, record, through, pipeline, group)
        item.list = scratch
        item.listFirst = first + (scopeLists + level) * count
        this.placeScoped(item, material, distance2)
      }
      const cast = counts[lists + level]!
      if (cast) {
        const item = this.item(mesh, shadowSlots[level]!, record, cast, shadowPipeline, 0)
        item.list = scratch
        item.listFirst = first + (lists + level) * count
        this.casters.push(item)
      }
    }
    const far = counts[farList]!
    if (far) {
      const item = this.item(mesh, shadowSlots[last]!, record, far, shadowPipeline, 0)
      item.list = scratch
      item.listFirst = first + farList * count
      this.heightCasters.push(item)
    }
  }

  /**
   * Lists a draw in the view under its layer. A material with a depth pre-pass is listed twice: depth only
   * with the pre-pass, once everything solid is drawn, and shaded where its depth is equal after that.
   */
  private place(item: DrawItem, material: Material, layer: Layer) {
    if (layer === 'overlay') return this.overlay.push(item)
    if (layer === 'held') return this.held.push(item)
    if (material.transparent) return this.transparent.push(item)
    if (material instanceof ShaderMaterial && material.depthPrepass && layer === 'world') {
      const pre = this.item(item.mesh, item.slot, item.record, item.count, this.pipelineFor(material, layer, 1), item.group)
      pre.firstIndex = item.firstIndex
      pre.indexCount = item.indexCount
      pre.depth = item.depth
      pre.list = item.list
      pre.listFirst = item.listFirst
      this.prepass.push(pre)
      item.pipeline = this.pipelineFor(material, layer, 2)
      return this.later.push(item)
    }
    item.cuts = this.pipelineCuts[item.pipeline] ? 1 : 0
    if (item.order > 0) this.later.push(item)
    else this.opaque.push(item)
  }

  /** Lists a draw in a scope's picture: with the opaque ones, or far to near with the translucent. */
  private placeScoped(item: DrawItem, material: Material, distance2: number) {
    item.depth = distance2
    if (material.transparent) this.scopedTransparent.push(item)
    else this.scoped.push(item)
  }

  /** `entries` of `scratch` for this frame, as the index of the first. Lists handed out before a growth keep the old array. */
  private reserve(entries: number): number {
    if (this.scratchUsed + entries > this.scratch.length) {
      this.scratch = new Uint32Array(Math.max(this.scratch.length * 2, entries * 2))
      this.scratchUsed = 0
    }
    const first = this.scratchUsed
    this.scratchUsed += entries
    return first
  }

  private item(mesh: Mesh, slot: GeometrySlot, record: number, count: number, pipeline: number, group: number): DrawItem {
    let item = this.pool[this.poolUsed]
    if (!item) {
      item = { mesh, slot, firstIndex: 0, indexCount: 0, record, count, pipeline, group, order: 0, cuts: 0, depth: 0, list: null, listFirst: 0 }
      this.pool.push(item)
    }
    this.poolUsed++
    item.mesh = mesh
    item.slot = slot
    item.firstIndex = slot.firstIndex
    item.indexCount = slot.indexCount
    item.record = record
    item.count = count
    item.pipeline = pipeline
    item.group = group
    item.order = mesh.renderOrder
    item.cuts = 0
    item.depth = 0
    item.list = null
    item.listFirst = 0
    return item
  }

  /** Appends `items` to the draw list in order, merging runs that can share one draw when `merge` is set. */
  private writeBatches(items: DrawItem[], batches: Batch[], merge: boolean) {
    for (const item of items) {
      const first = this.drawCount
      const count = item.count
      if (first + count > this.drawList.length) {
        let size = this.drawList.length
        while (size < first + count) size *= 2
        const list = new Uint32Array(size)
        list.set(this.drawList)
        this.drawList = list
      }
      const list = this.drawList
      const some = item.list
      if (some) {
        const from = item.listFirst
        for (let i = 0; i < count; i++) list[first + i] = item.record + some[from + i]!
      } else {
        for (let i = 0; i < count; i++) list[first + i] = item.record + i
      }
      this.drawCount += count
      const last = batches[batches.length - 1]
      if (merge && last && last.pipeline === item.pipeline && last.group === item.group && last.slot === item.slot && last.firstIndex === item.firstIndex && last.indexCount === item.indexCount && last.first + last.count === first) {
        last.count += count
      } else {
        let batch = this.batchPool[this.batchesUsed]
        if (!batch) this.batchPool.push((batch = { pipeline: 0, group: 0, slot: item.slot, firstIndex: 0, indexCount: 0, first: 0, count: 0 }))
        this.batchesUsed++
        batch.pipeline = item.pipeline
        batch.group = item.group
        batch.slot = item.slot
        batch.firstIndex = item.firstIndex
        batch.indexCount = item.indexCount
        batch.first = first
        batch.count = count
        batches.push(batch)
      }
    }
  }

  // ---- pipelines ----

  /**
   * The pipeline for `material` in `layer`. `variant` 1 is its depth-only draw and 2 its draw after that
   * (`depthPrepass`); 3 is its draw in the mirror image, the only one that clips at the water.
   */
  private pipelineFor(material: Material, layer: Layer, prepass: PipelineVariant = 0): number {
    let picked = this.materialPipelines.get(material)
    if (!picked) this.materialPipelines.set(material, (picked = []))
    const cached = picked[prepass]
    if (cached && cached.version === material.version && cached.layer === layer) return cached.pipeline
    const program = material instanceof ShaderMaterial ? this.resources.program(material) : null
    const family = program === null ? familyOf(material) : null
    // A material whose uniforms move every frame has a new version every frame, but the same pipeline
    // while none of this changed: found by comparing, with no key built.
    if (
      cached && cached.layer === layer && cached.program === program && cached.blend === material.blend && cached.side === material.side &&
      cached.depthTest === material.depthTest && cached.depthWrite === material.depthWrite && cached.depthBias === material.depthBias && cached.depthBiasSlope === material.depthBiasSlope &&
      cached.family === family
    ) {
      cached.version = material.version
      return cached.pipeline
    }
    // An overlay ignores depth: it neither tests nor writes, which also lets it draw against a read-only depth.
    // A held mesh does not test either, but writes: what comes after is behind it.
    const state = layer !== 'world'
      ? `${material.blend}|${material.side}|${layer}`
      : `${material.blend}|${material.side}|${material.depthTest}|${material.depthWrite}|${material.depthBias}|${material.depthBiasSlope}`
    const key = program ? `${program.shader.key}|${state}|${prepass}` : `${family}|${state}|${prepass}`
    let pipeline = this.pipelineKeys.get(key)
    if (pipeline === undefined) {
      pipeline = this.pipelines.length
      const layout = program
        ? this.device.createPipelineLayout({ bindGroupLayouts: (material as ShaderMaterial).shadows ? [this.sceneLayout, program.groupLayout, this.lightingLayout] : [this.sceneLayout, program.groupLayout] })
        : this.mainLayout
      const module = program ? (prepass === 3 ? this.resources.mirrorModule(program) : program.module) : this.standardFor(family!, prepass === 3)
      this.pipelines.push(this.makePipeline(material, layer, program ? 'shader material' : state, module, layout, prepass))
      this.pipelineKind.push(program === null ? 'standard' : (material as ShaderMaterial).shadows ? 'shadowed' : 'custom')
      const own = material instanceof ShaderMaterial ? material : null
      this.pipelineCuts.push(own ? own.coverage || own.wgsl.includes('discard') : familyHas(family!, 'worn') || familyHas(family!, 'asphalt'))
      this.pipelineKeys.set(key, pipeline)
    }
    picked[prepass] = { version: material.version, layer, pipeline, program, blend: material.blend, side: material.side, depthTest: material.depthTest, depthWrite: material.depthWrite, depthBias: material.depthBias, depthBiasSlope: material.depthBiasSlope, family }
    return pipeline
  }

  /** The standard shader for `family`, clipped at the water for the mirror image or not. */
  private standardFor(family: Family, reflect: boolean): GPUShaderModule {
    const key = `standard ${family}${reflect ? ' mirrored' : ''}`
    let module = this.standardModules.get(key)
    if (!module) this.standardModules.set(key, (module = this.device.createShaderModule({ label: key, code: standardWgsl(family, this.vertexScars, reflect) })))
    return module
  }

  private makePipeline(m: Material, layer: Layer, label: string, module: GPUShaderModule, layout: GPUPipelineLayout, variant: PipelineVariant = 0): GPURenderPipeline {
    const prepass = variant === 3 ? 0 : variant
    let blend: GPUBlendState | undefined
    if (m.blend === 'alpha') {
      blend = {
        color: { srcFactor: 'src-alpha', dstFactor: 'one-minus-src-alpha' },
        alpha: { srcFactor: 'one', dstFactor: 'one-minus-src-alpha' },
      }
    } else if (m.blend === 'additive') {
      blend = {
        color: { srcFactor: 'src-alpha', dstFactor: 'one' },
        alpha: { srcFactor: 'src-alpha', dstFactor: 'one' },
      }
    }
    const samples = layer === 'overlay' ? 1 : this.sampleCount
    const constants: Record<string, number> = {}
    if (prepass) constants.PREPASS = prepass
    if (m instanceof ShaderMaterial && m.coverage) constants.SAMPLES = samples
    return this.device.createRenderPipeline({
      label,
      layout,
      vertex: { module, entryPoint: 'vs', buffers: [VERTEX_LAYOUT] },
      fragment: {
        module,
        entryPoint: 'fs',
        targets: [{ format: HDR_FORMAT, blend, writeMask: prepass === 1 ? 0 : GPUColorWrite.ALL }],
        constants,
      },
      primitive: { topology: 'triangle-list', cullMode: m.side === 'front' ? 'back' : m.side === 'back' ? 'front' : 'none' },
      depthStencil: {
        format: DEPTH_FORMAT,
        depthWriteEnabled: prepass === 2 ? false : layer === 'held' || (m.depthWrite && layer === 'world'),
        // Reversed depth: nearer is larger. After a depth pre-pass, only where it left this surface.
        depthCompare: prepass === 2 ? 'equal' : m.depthTest && layer === 'world' ? 'greater-equal' : 'always',
        // Positive bias pulls toward the camera, which with reversed depth means a larger value.
        depthBias: layer !== 'world' ? 0 : Math.round(m.depthBias),
        depthBiasSlopeScale: layer !== 'world' ? 0 : m.depthBiasSlope,
      },
      // The overlay draws in the effects pass, onto the resolved image.
      multisample: { count: samples },
    })
  }

  // ---- uniforms and bind groups ----

  private setupShadow(scene: Scene) {
    const sun = scene.sun
    const shadow = sun.shadow
    this.shadowsOn = shadow.enabled
    this.heightsDrawn = false
    this.horizonStale = false
    if (!shadow.enabled) {
      this.farShadowsOn = false
      return
    }
    if (this.shadowMap.width !== shadow.mapSize) {
      this.shadowMap.destroy()
      this.shadowMap = this.makeShadowMap(shadow.mapSize)
      this.lightingGroup = null
    }
    if (this.horizon.resize(shadow.far ? shadow.farMapSize : 1)) {
      this.lightingGroup = null
      this.heightsDrawnAt = -Infinity
    }
    // Far shadows just turned on draw their height map at once.
    if (!this.farShadowsOn) this.heightsDrawnAt = -Infinity
    this.farShadowsOn = shadow.far
    let dx = sun.position.x - sun.target.x, dy = sun.position.y - sun.target.y, dz = sun.position.z - sun.target.z
    const len = Math.hypot(dx, dy, dz) || 1
    dx /= len; dy /= len; dz /= len
    // The maps follow the sun in steps: drawn from a direction that changed a little every frame, every
    // edge would re-rasterise every frame and shimmer as the day goes on.
    const d = this.shadowDir
    if (d[0]! * dx + d[1]! * dy + d[2]! * dz < Math.cos(shadow.step)) {
      d[0] = dx; d[1] = dy; d[2] = dz
    }
    // Orient the light's view by direction alone and snap the centre to whole texels in that view, so the
    // shadow's edges do not crawl as the target moves.
    const sx = d[0]!, sy = d[1]!, sz = d[2]!
    mat4.lookAt(this.lightView, sx, sy, sz, 0, 0, 0, Math.abs(sy) > 0.99 ? 1 : 0, Math.abs(sy) > 0.99 ? 0 : 1, 0)
    const t = sun.target
    this.fitShadow(this.shadowMatrix, this.shadowFrustum, t.x, t.y, t.z, shadow.span, shadow.mapSize, shadow.depth)
    if (!shadow.far) return
    const h = this.horizonDir
    if (h[0]! * sx + h[1]! * sy + h[2]! * sz < Math.cos(HORIZON_STEP)) {
      h[0] = sx; h[1] = sy; h[2] = sz
      this.horizonStale = true
    }
    const at = this.heightsAt
    const strayed = Math.max(Math.abs(this.camX - at[0]!), Math.abs(this.camZ - at[1]!)) > shadow.farSpan / 8
    if (!strayed && this.frameNumber - this.heightsDrawnAt < shadow.farEvery) return
    this.heightsDrawn = true
    this.horizonStale = true
    h[0] = sx; h[1] = sy; h[2] = sz
    this.heightsDrawnAt = this.frameNumber
    // Centred on the camera, snapped to whole texels so the shadows' edges do not crawl as it moves.
    const texel = shadow.farSpan / shadow.farMapSize
    at[0] = Math.round(this.camX / texel) * texel
    at[1] = Math.round(this.camZ / texel) * texel
    at[2] = Math.round(this.camY) + HEIGHT_REACH
    at[3] = shadow.farSpan
    this.fitHeights(at[0]!, at[1]!, at[2]!, shadow.farSpan / 2)
  }

  /**
   * The height map's projection: looking straight down on the square `half` metres either side of
   * `(x, z)`, +x to the right and +z down the map, with depth 0 at the height `top` and 1 at
   * `2 × HEIGHT_REACH` metres below it.
   */
  private fitHeights(x: number, z: number, top: number, half: number) {
    const m = this.heightMatrix
    const range = 2 * HEIGHT_REACH
    m.fill(0)
    m[0] = 1 / half
    m[9] = -1 / half
    m[6] = -1 / range
    m[12] = -x / half
    m[13] = z / half
    m[14] = top / range
    m[15] = 1
    this.heightFrustum.setFromMatrix(m)
  }

  /** Fits a shadow map of `size` texels over `span` metres around `(x, y, z)`, `depth` metres either side of it along the sun, in the light's view. */
  private fitShadow(matrix: mat4.Mat4, frustum: Frustum, x: number, y: number, z: number, span: number, size: number, depth: number) {
    const v = this.lightView
    const texel = span / size
    const cx = Math.round((v[0]! * x + v[4]! * y + v[8]! * z + v[12]!) / texel) * texel
    const cy = Math.round((v[1]! * x + v[5]! * y + v[9]! * z + v[13]!) / texel) * texel
    const cz = v[2]! * x + v[6]! * y + v[10]! * z + v[14]!
    const half = span / 2
    mat4.orthographic(this.lightProjection, cx - half, cx + half, cy - half, cy + half, -cz - depth, -cz + depth)
    mat4.multiply(matrix, this.lightProjection, v)
    frustum.setFromMatrix(matrix)
  }

  private writeFrame(scene: Scene, camera: PerspectiveCamera) {
    const f = this.frameData
    f.set(camera.viewProjection, 0)
    f.set(camera.view, 16)
    f[32] = this.camX
    f[33] = this.camY
    f[34] = this.camZ
    const sun = scene.sun
    let dx = sun.position.x - sun.target.x, dy = sun.position.y - sun.target.y, dz = sun.position.z - sun.target.z
    const len = Math.hypot(dx, dy, dz) || 1
    f[36] = dx / len
    f[37] = dy / len
    f[38] = dz / len
    f[40] = sun.color.r * sun.intensity
    f[41] = sun.color.g * sun.intensity
    f[42] = sun.color.b * sun.intensity
    const hemi = scene.hemisphere
    f[44] = hemi.sky.r * hemi.intensity
    f[45] = hemi.sky.g * hemi.intensity
    f[46] = hemi.sky.b * hemi.intensity
    f[48] = hemi.ground.r * hemi.intensity
    f[49] = hemi.ground.g * hemi.intensity
    f[50] = hemi.ground.b * hemi.intensity
    const fog = scene.fog
    if (fog) {
      f[52] = fog.color.r
      f[53] = fog.color.g
      f[54] = fog.color.b
      f[56] = fog.near
      f[57] = fog.far
    }
    f[58] = fog ? 1 : 0
    f[59] = performance.now() / 1000
    f[60] = this.width
    f[61] = this.height
    f[62] = 1 / this.width
    f[63] = 1 / this.height
    f.set(this.shadowMatrix, 64)
    const shadow = sun.shadow
    f[80] = shadow.span / shadow.mapSize
    f[81] = shadow.radius
    f[82] = this.shadowsOn ? 1 : 0
    f[83] = shadow.taps === 1 ? 1 : 0
    f[84] = camera.near
    f[85] = camera.far
    f.set(this.heightMatrix, 128)
    f[144] = this.heightsAt[0]!
    f[145] = this.heightsAt[1]!
    f[146] = this.heightsAt[3]!
    f[147] = this.farShadowsOn ? 1 : 0
    this.writeLights(scene, f)
    this.writeSky(scene, f)
    // Beside the point-light count: whether this is the mirror image's pass, which cuts away what lies
    // under the mirror (`mirror`, after the far shadow).
    f[89] = 0
    f[90] = 0
    this.device.queue.writeBuffer(this.frameBuffer, 0, f)
    if (this.reflectionOn) {
      const r = this.reflectionFrame
      const n = this.mirrorNormal
      r.set(f)
      r.set(this.reflectionViewProjection, 0)
      r.set(this.reflectionView, 16)
      // The camera mirrored: as far under the plane as it is over it.
      const over = 2 * (n[0]! * this.camX + n[1]! * this.camY + n[2]! * this.camZ - this.mirrorOffset)
      r[32] = this.camX - over * n[0]!
      r[33] = this.camY - over * n[1]!
      r[34] = this.camZ - over * n[2]!
      r[90] = 1
      // Cut 5 cm under the plane, so the shore's edge meets the water.
      r[148] = n[0]!; r[149] = n[1]!; r[150] = n[2]!; r[151] = this.mirrorOffset - 0.05
      this.device.queue.writeBuffer(this.reflectionFrameBuffer, 0, r)
    }
    if (this.scopeOn) {
      const r = this.scopeFrame
      const scope = this.scopeView!.camera
      r.set(f)
      r.set(scope.viewProjection, 0)
      r.set(scope.view, 16)
      r[32] = scope.matrixWorld[12]!
      r[33] = scope.matrixWorld[13]!
      r[34] = scope.matrixWorld[14]!
      r[60] = SCOPE_SIZE
      r[61] = SCOPE_SIZE
      r[62] = 1 / SCOPE_SIZE
      r[63] = 1 / SCOPE_SIZE
      r[84] = scope.near
      r[85] = scope.far
      this.device.queue.writeBuffer(this.scopeFrameBuffer, 0, r)
    }
  }

  /** The sky's part of the frame block (see `Frame` in common.wgsl): all zero when there is none. */
  private writeSky(scene: Scene, f: Float32Array) {
    const sky = scene.sky
    if (!sky) {
      f.fill(0, 96, 128)
      f.fill(0, 152, 156)
      return
    }
    const s = sky.sunDir
    const length = Math.hypot(s.x, s.y, s.z) || 1
    f[96] = s.x / length
    f[97] = s.y / length
    f[98] = s.z / length
    f[99] = sky.sunDisc
    const height = s.y / length
    if (!(Math.abs(height - this.sunlightHeight) < 1e-4)) {
      this.sunlightHeight = height
      transmittance(height, this.sunlight, CLOUD_HEIGHT / 1000)
    }
    const tint = sky.tint
    // The tint's brightness only: its per-channel balance is the sky's, and a cloud in sunlight is white.
    const bright = (0.2126 * tint.r + 0.7152 * tint.g + 0.0722 * tint.b) * CLOUD_SUNLIGHT
    f[100] = this.sunlight[0]! * bright
    f[101] = this.sunlight[1]! * bright
    f[102] = this.sunlight[2]! * bright
    f[103] = sky.moon
    const m = sky.moonDir
    const moonLength = Math.hypot(m.x, m.y, m.z) || 1
    f[104] = m.x / moonLength
    f[105] = m.y / moonLength
    f[106] = m.z / moonLength
    f[107] = sky.moonPhase
    f[108] = sky.coverage
    f[109] = sky.drift[0]
    f[110] = sky.drift[1]
    f[111] = sky.cloudShadow
    f[112] = tint.r
    f[113] = tint.g
    f[114] = tint.b
    f[115] = sky.stars
    f[116] = sky.night.r
    f[117] = sky.night.g
    f[118] = sky.night.b
    f[119] = sky.starTurn
    f[120] = sky.fogDensity
    f[121] = sky.fogBase
    f[122] = sky.fogFalloff
    f[123] = 1
    f[124] = sky.wetness
    f[125] = sky.rainbow
    f[126] = sky.flash
    f[152] = sky.cirrusDrift[0]
    f[153] = sky.cirrusDrift[1]
    f[154] = sky.windDir[0]
    f[155] = sky.windDir[1]
  }

  /** Bins the scene's lights into the light grid around the camera, for every view drawn this frame. */
  private writeLights(scene: Scene, f: Float32Array) {
    const grid = this.lightGrid
    grid.build(scene.lights.live, this.camX, this.camY, this.camZ, this.lightVisible)
    f[88] = grid.count
    f[92] = grid.originX
    f[93] = grid.originZ
    f[94] = 1 / LIGHT_CELL
    f[95] = this.showLightGrid ? 1 : 0
  }

  private uploadDrawList() {
    if (this.drawList.length * 4 > this.drawListBuffer.size) {
      this.drawListBuffer.destroy()
      this.drawListBuffer = this.makeDrawListBuffer(this.drawList.length)
    }
    if (this.drawCount) this.device.queue.writeBuffer(this.drawListBuffer, 0, this.drawList, 0, this.drawCount)
  }

  private makeSceneGroup(frame: GPUBuffer): GPUBindGroup {
    return this.device.createBindGroup({
      label: 'scene',
      layout: this.sceneLayout,
      entries: [
        { binding: 0, resource: { buffer: frame } },
        { binding: 1, resource: { buffer: this.objects.buffer } },
        { binding: 2, resource: { buffer: this.materials.buffer } },
        { binding: 3, resource: { buffer: this.drawListBuffer } },
        { binding: 4, resource: { buffer: this.bones.buffer } },
        { binding: 5, resource: { buffer: this.craters.list } },
        { binding: 6, resource: { buffer: this.craters.grid } },
        { binding: 7, resource: { buffer: this.lights.records } },
        { binding: 8, resource: { buffer: this.lights.cells } },
        { binding: 9, resource: this.sky.skyView.createView() },
        { binding: 10, resource: this.sky.cloudMap.createView() },
        { binding: 11, resource: this.sky.skySampler },
        { binding: 12, resource: this.sky.cloudSampler },
        { binding: 13, resource: { buffer: this.scars.list } },
        { binding: 14, resource: this.sky.cloudFieldView },
        { binding: 15, resource: this.noise },
      ],
    })
  }

  private bindScene() {
    const key = `${this.objects.generation}:${this.materials.generation}:${this.bones.generation}:${this.drawListBuffer.size}`
    if (!this.sceneGroup || key !== this.sceneGroupKey) {
      this.sceneGroupKey = key
      this.sceneGroup = this.makeSceneGroup(this.frameBuffer)
      this.reflectionGroup = this.makeSceneGroup(this.reflectionFrameBuffer)
      this.scopeGroup = this.makeSceneGroup(this.scopeFrameBuffer)
    }
    if (!this.lightingGroup) {
      this.lightingGroup = this.device.createBindGroup({
        label: 'lighting',
        layout: this.lightingLayout,
        entries: [
          { binding: 1, resource: this.shadowMap.createView() },
          { binding: 2, resource: this.comparisonSampler },
          { binding: 3, resource: this.horizon.horizon.createView() },
        ],
      })
    }
  }

  // ---- passes ----

  private shadowPass(encoder: GPUCommandEncoder) {
    this.drawShadowMap(encoder, 'shadow', this.shadowMap, this.shadowBatches, this.shadowPipelines)
    if (this.heightsDrawn) this.drawShadowMap(encoder, 'heights', this.horizon.heights, this.heightBatches, this.heightPipelines)
    if (this.horizonStale) this.horizon.encode(encoder, this.horizonDir, this.heightsAt[3]!, this.heightsAt[2]!, 2 * HEIGHT_REACH, this.timer.pass('horizon'))
  }

  private drawShadowMap(encoder: GPUCommandEncoder, label: string, map: GPUTexture, batches: Batch[], pipelines: GPURenderPipeline[]) {
    const pass = encoder.beginRenderPass({
      label,
      colorAttachments: [],
      depthStencilAttachment: { view: map.createView(), depthClearValue: 1, depthLoadOp: 'clear', depthStoreOp: 'store' },
      timestampWrites: this.timer.pass(label),
    })
    pass.setBindGroup(0, this.sceneGroup!)
    pass.setVertexBuffer(0, this.arena.vertexBuffer)
    pass.setIndexBuffer(this.arena.indexBuffer, 'uint32')
    let current = -1
    for (const batch of batches) {
      if (batch.pipeline !== current) {
        pass.setPipeline(pipelines[batch.pipeline]!)
        current = batch.pipeline
      }
      pass.drawIndexed(batch.indexCount, batch.count, batch.firstIndex, batch.slot.baseVertex, batch.first)
      this.stats.drawCalls++
      this.stats.shadowDraws++
      this.stats.triangles += (batch.indexCount / 3) * batch.count
      this.stats.shadowTriangles += (batch.indexCount / 3) * batch.count
    }
    pass.end()
  }

  private effectContext(camera: PerspectiveCamera): EffectContext {
    return {
      device: this.device,
      sceneLayout: this.sceneLayout,
      sceneGroup: this.sceneGroup!,
      depthView: this.sceneDepth!.createView(),
      sampleCount: 1,
      depthSamples: 1,
      half: false,
      colorFormat: HDR_FORMAT,
      depthFormat: DEPTH_FORMAT,
      targetsVersion: this.targetsVersion,
      vertices: this.arena.vertexBuffer,
      indices: this.arena.indexBuffer,
      lights: {
        records: this.lights.records,
        cells: this.lights.cells,
        originX: this.lightGrid.originX,
        originZ: this.lightGrid.originZ,
        perCell: 1 / LIGHT_CELL,
        count: this.lightGrid.count,
      },
      flipbook: this.flipbook,
      viewProj: camera.viewProjection,
      view: 0,
    }
  }

  /** Mirrors the view in the reflection plane and sizes the target, or turns the reflection off. */
  private setupReflection(camera: PerspectiveCamera) {
    const plane = this.reflectionPlane
    this.reflectionOn = false
    if (!plane) return
    const n = this.mirrorNormal
    const length = Math.hypot(plane.slopeX, 1, plane.slopeZ)
    n[0] = -plane.slopeX / length
    n[1] = 1 / length
    n[2] = -plane.slopeZ / length
    const d = n[0]! * plane.x + n[1]! * plane.y + n[2]! * plane.z
    this.mirrorOffset = d
    // Under the surface there is nothing to mirror.
    this.reflectionOn = n[0]! * this.camX + n[1]! * this.camY + n[2]! * this.camZ > d
    if (!this.reflectionOn) return
    // A reflection in the plane n·p = d: p - 2 (n·p - d) n.
    const m = this.mirror
    mat4.identity(m)
    for (let c = 0; c < 3; c++) {
      for (let r = 0; r < 3; r++) m[c * 4 + r] = (c === r ? 1 : 0) - 2 * n[c]! * n[r]!
      m[12 + c] = 2 * d * n[c]!
    }
    mat4.multiply(this.reflectionView, camera.view, m)
    // A mirror reverses winding, and so does flipping the image: do both and the pipelines' culling still holds.
    // The water samples the result flipped back.
    const p = this.reflectionProjection
    p.set(camera.projection)
    p[0] = -p[0]!; p[4] = -p[4]!; p[8] = -p[8]!; p[12] = -p[12]!
    mat4.multiply(this.reflectionViewProjection, p, this.reflectionView)
    this.reflectionFrustum.setFromMatrix(this.reflectionViewProjection)
    this.ensureReflectionTarget()
  }

  private ensureReflectionTarget() {
    const width = Math.max(1, Math.round(this.width * this.reflectionScale))
    const height = Math.max(1, Math.round(this.height * this.reflectionScale))
    const t = this.reflectionTarget
    if (t && t.width === width && t.height === height) return
    t?.color?.destroy()
    t?.depth.destroy()
    t?.resolve.destroy()
    const size = [width, height]
    const msaa = this.sampleCount > 1
    const resolve = this.device.createTexture({ label: 'reflection', size, format: HDR_FORMAT, usage: GPUTextureUsage.RENDER_ATTACHMENT | GPUTextureUsage.TEXTURE_BINDING })
    this.reflectionTarget = {
      width,
      height,
      color: msaa ? this.device.createTexture({ label: 'reflection msaa', size, format: HDR_FORMAT, sampleCount: this.sampleCount, usage: passOnly() }) : null,
      depth: this.device.createTexture({ label: 'reflection depth', size, format: DEPTH_FORMAT, sampleCount: this.sampleCount, usage: passOnly() }),
      resolve,
    }
    // Hand the texture to whatever material samples `reflection`: its bind group is rebuilt when the version moves.
    this.reflection.version++
    this.reflection.gpu = { texture: resolve, view: resolve.createView(), version: this.reflection.version, device: this.device } satisfies TextureSlot
  }

  private reflectionPass(encoder: GPUCommandEncoder, scene: Scene) {
    const t = this.reflectionTarget!
    const bg = scene.background
    const pass = encoder.beginRenderPass({
      label: 'reflection',
      colorAttachments: [{
        view: (t.color ?? t.resolve).createView(),
        resolveTarget: t.color ? t.resolve.createView() : undefined,
        // Alpha 0 is sky: the water draws its own there.
        clearValue: { r: bg.r, g: bg.g, b: bg.b, a: 0 },
        loadOp: 'clear',
        storeOp: t.color ? 'discard' : 'store',
      }],
      depthStencilAttachment: { view: t.depth.createView(), depthClearValue: 0, depthLoadOp: 'clear', depthStoreOp: 'discard' },
    })
    this.drawBatches(pass, this.reflectionBatches, this.reflectionGroup!, 0, this.reflectionBatches.length)
    pass.end()
  }

  /** Readies the scope's camera and its target, or turns its picture off. */
  private setupScope() {
    const scope = this.scopeView
    this.scopeOn = scope !== null
    if (!scope) return
    const camera = scope.camera
    camera.aspect = 1
    if (!camera.parent) camera.updateWorld()
    camera.updateMatrices()
    this.scopeFrustum.setFromMatrix(camera.viewProjection)
    if (this.scopeTarget) return
    const size = [SCOPE_SIZE, SCOPE_SIZE]
    const msaa = this.sampleCount > 1
    const resolve = this.device.createTexture({ label: 'scope', size, format: HDR_FORMAT, usage: GPUTextureUsage.RENDER_ATTACHMENT | GPUTextureUsage.TEXTURE_BINDING })
    // The depth is kept for the effects drawn over the picture, as the screen's is: copied to one sample a pixel.
    const depth = this.device.createTexture({ label: 'scope depth', size, format: DEPTH_FORMAT, sampleCount: this.sampleCount, usage: GPUTextureUsage.RENDER_ATTACHMENT | GPUTextureUsage.TEXTURE_BINDING })
    const sceneDepth = msaa ? this.device.createTexture({ label: 'scope scene depth', size, format: DEPTH_FORMAT, usage: GPUTextureUsage.RENDER_ATTACHMENT | GPUTextureUsage.TEXTURE_BINDING }) : depth
    const depthView = depth.createView()
    this.scopeTarget = {
      color: msaa ? this.device.createTexture({ label: 'scope msaa', size, format: HDR_FORMAT, sampleCount: this.sampleCount, usage: passOnly() }) : null,
      depth,
      depthView,
      sceneDepth,
      sceneDepthView: msaa ? sceneDepth.createView() : depthView,
      resolve,
      copyGroup: this.depthCopyPipeline ? this.device.createBindGroup({ layout: this.depthCopyPipeline.getBindGroupLayout(0), entries: [{ binding: 0, resource: depthView }] }) : null,
    }
    this.scopePicture.version++
    this.scopePicture.gpu = { texture: resolve, view: resolve.createView(), version: this.scopePicture.version, device: this.device } satisfies TextureSlot
  }

  /**
   * A scope's picture: the world and the sky, multisampled and resolved as the pass ends, and then the
   * full-resolution effects over the resolved picture against its depth at one sample a pixel, as the
   * screen's are drawn. With no effect alive the depth is not kept and only the first pass runs.
   */
  private scopePasses(encoder: GPUCommandEncoder, scene: Scene, ctx: EffectContext) {
    const t = this.scopeTarget!
    const group = this.scopeGroup!
    let effects = false
    for (const effect of this.effects) if (!effect.idle && !effect.halfResolution) effects = true
    const bg = scene.background
    const pass = encoder.beginRenderPass({
      label: 'scope',
      colorAttachments: [{
        view: (t.color ?? t.resolve).createView(),
        resolveTarget: t.color ? t.resolve.createView() : undefined,
        clearValue: { r: bg.r, g: bg.g, b: bg.b, a: 1 },
        loadOp: 'clear',
        storeOp: t.color ? 'discard' : 'store',
      }],
      depthStencilAttachment: { view: t.depthView, depthClearValue: 0, depthLoadOp: 'clear', depthStoreOp: effects ? 'store' : 'discard' },
      timestampWrites: this.timer.pass('scope'),
    })
    this.drawBatches(pass, this.scopeBatches, group, 0, this.scopeTranslucentFrom)
    if (scene.sky) {
      this.sky.draw(pass, group, 1)
      this.stats.drawCalls++
    }
    this.drawBatches(pass, this.scopeBatches, group, this.scopeTranslucentFrom, this.scopeBatches.length)
    pass.end()
    if (!effects) return
    if (t.copyGroup) {
      const copy = encoder.beginRenderPass({
        label: 'scope depth copy',
        colorAttachments: [],
        depthStencilAttachment: { view: t.sceneDepthView, depthClearValue: 0, depthLoadOp: 'clear', depthStoreOp: 'store' },
      })
      copy.setPipeline(this.depthCopyPipeline!)
      copy.setBindGroup(0, t.copyGroup)
      copy.draw(3)
      copy.end()
    }
    const over = encoder.beginRenderPass({
      label: 'scope effects',
      colorAttachments: [{ view: t.resolve.createView(), loadOp: 'load', storeOp: 'store' }],
      depthStencilAttachment: { view: t.sceneDepthView, depthReadOnly: true },
      timestampWrites: this.timer.pass('scopeEffects'),
    })
    const through: EffectContext = { ...ctx, sceneGroup: group, depthView: t.sceneDepthView, viewProj: this.scopeView!.camera.viewProjection, view: 1 }
    for (const effect of this.effects) if (!effect.halfResolution) this.stats.drawCalls += effect.draw(through, over)
    over.end()
  }

  /**
   * The scene, multisampled and resolved as the pass ends: the multisampled colour is never written to
   * memory (on a tiled GPU it stays in the tile), only the resolved image and the depth are.
   */
  private mainPass(encoder: GPUCommandEncoder, scene: Scene) {
    const bg = scene.background
    const msaa = this.colorTarget !== null
    const pass = encoder.beginRenderPass({
      label: 'main',
      colorAttachments: [{
        view: msaa ? this.colorTarget!.createView() : this.hdrTarget!.createView(),
        resolveTarget: msaa ? this.hdrTarget!.createView() : undefined,
        clearValue: { r: bg.r, g: bg.g, b: bg.b, a: 1 },
        loadOp: 'clear',
        storeOp: msaa ? 'discard' : 'store',
      }],
      depthStencilAttachment: { view: this.depthTarget!.createView(), depthClearValue: 0, depthLoadOp: 'clear', depthStoreOp: 'store' },
      timestampWrites: this.timer.pass('main'),
    })
    // The sky goes in where nothing opaque drew, before anything translucent is laid over it. The overlay
    // waits for the effects pass.
    this.drawBatches(pass, this.mainBatches, this.sceneGroup!, 0, this.translucentFrom)
    if (scene.sky) {
      this.sky.draw(pass, this.sceneGroup!)
      this.stats.drawCalls++
    }
    this.drawBatches(pass, this.mainBatches, this.sceneGroup!, this.translucentFrom, this.overlayFrom)
    pass.end()
  }

  /** The multisampled depth's first sample into `sceneDepth`, for everything after the main pass. */
  private depthCopyPass(encoder: GPUCommandEncoder) {
    const pass = encoder.beginRenderPass({
      label: 'depth copy',
      colorAttachments: [],
      depthStencilAttachment: { view: this.sceneDepth!.createView(), depthClearValue: 0, depthLoadOp: 'clear', depthStoreOp: 'store' },
      timestampWrites: this.timer.pass('depthCopy'),
    })
    pass.setPipeline(this.depthCopyPipeline!)
    pass.setBindGroup(0, this.depthCopyGroup!)
    pass.draw(3)
    pass.end()
  }

  /** Draws `batches[from..to)` into `pass`, binding only what changes between them. */
  private drawBatches(pass: GPURenderPassEncoder, batches: Batch[], scene: GPUBindGroup, from: number, to: number) {
    pass.setBindGroup(0, scene)
    pass.setVertexBuffer(0, this.arena.vertexBuffer)
    pass.setIndexBuffer(this.arena.indexBuffer, 'uint32')
    let current = -1
    // What is bound at groups 1 and 2: -1 for the lighting group, else a resource group id.
    let group1 = -2
    let group2 = -2
    for (let i = from; i < to; i++) {
      const batch = batches[i]!
      if (batch.pipeline !== current) {
        pass.setPipeline(this.pipelines[batch.pipeline]!)
        current = batch.pipeline
      }
      const kind = this.pipelineKind[batch.pipeline]
      if (kind !== 'standard') {
        if (group1 !== batch.group) {
          pass.setBindGroup(1, this.resources.group(batch.group))
          group1 = batch.group
        }
        if (kind === 'shadowed' && group2 !== -1) {
          pass.setBindGroup(2, this.lightingGroup!)
          group2 = -1
        }
      } else {
        if (group1 !== -1) {
          pass.setBindGroup(1, this.lightingGroup!)
          group1 = -1
        }
        if (group2 !== batch.group) {
          pass.setBindGroup(2, this.resources.group(batch.group))
          group2 = batch.group
        }
      }
      pass.drawIndexed(batch.indexCount, batch.count, batch.firstIndex, batch.slot.baseVertex, batch.first)
      this.stats.drawCalls++
      this.stats.triangles += (batch.indexCount / 3) * batch.count
    }
  }

  /**
   * Particles and other effects, over everything else, at one sample a pixel onto the resolved image, with
   * the scene's single-sample depth bound read-only; then the overlay, which ignores depth.
   */
  private effectsPass(encoder: GPUCommandEncoder, ctx: EffectContext, composite: boolean, scene: Scene) {
    const pass = encoder.beginRenderPass({
      label: 'effects',
      colorAttachments: [{ view: this.hdrTarget!.createView(), loadOp: 'load', storeOp: 'store' }],
      depthStencilAttachment: { view: ctx.depthView, depthReadOnly: true },
      timestampWrites: this.timer.pass('effects'),
    })
    if (composite) {
      this.halfResolution.composite(pass, 1, DEPTH_FORMAT)
      this.stats.drawCalls++
    }
    if (this.panels.drawn) {
      this.cameraAt[0] = this.camX; this.cameraAt[1] = this.camY; this.cameraAt[2] = this.camZ
      this.stats.drawCalls += this.panelPass.draw(pass, this.panels, ctx.viewProj, this.cameraAt, scene.exposure, scene.adaptation !== null)
    }
    for (const effect of this.effects) if (!effect.halfResolution) this.stats.drawCalls += effect.draw(ctx, pass)
    if (this.overlayFrom < this.mainBatches.length) this.drawBatches(pass, this.mainBatches, this.sceneGroup!, this.overlayFrom, this.mainBatches.length)
    pass.end()
  }

  /**
   * The effects that ask for it, at half the screen's size, into a target cleared to nothing, tested
   * against the scene's depth at that size, which the pass makes first and keeps to itself.
   */
  private halfResolutionPass(encoder: GPUCommandEncoder, ctx: EffectContext) {
    this.halfResolution.ensure(this.width, this.height)
    // Where on the screen they are: each that can say has the GPU copy it in, and one that cannot makes it the whole screen.
    const bounds = this.halfResolution.bounds
    let slot = 0
    let whole = false
    for (const effect of this.effects) {
      if (!effect.halfResolution || effect.idle) continue
      if (slot >= BOUNDS_SLOTS - 1 || !effect.bounds(encoder, bounds, slot * BOUNDS_BYTES)) whole = true
      else slot++
    }
    this.halfResolution.frame(whole)
    const pass = encoder.beginRenderPass({
      label: 'effects half',
      colorAttachments: [{ view: this.halfResolution.view!, loadOp: 'clear', storeOp: 'store', clearValue: { r: 0, g: 0, b: 0, a: 0 } }],
      depthStencilAttachment: { view: this.halfResolution.depthView!, depthClearValue: 0, depthLoadOp: 'clear', depthStoreOp: 'discard' },
      timestampWrites: this.timer.pass('effectsHalf'),
    })
    this.halfResolution.nearest(pass, this.sceneDepth!)
    this.stats.drawCalls++
    const half: EffectContext = { ...ctx, sampleCount: 1, half: true, colorFormat: HDR_FORMAT }
    for (const effect of this.effects) if (effect.halfResolution) this.stats.drawCalls += effect.draw(half, pass)
    pass.end()
  }

  /**
   * Where the light that casts shafts and flares stands on screen this frame: the sun, or by night a
   * little of the moon. Fills `shaftLight` and `flareLight` and returns whether there is one at all.
   */
  private placeLight(scene: Scene, camera: PerspectiveCamera): boolean {
    const sky = scene.sky
    if (!sky || (!scene.shafts && !scene.flare)) return false
    const s = sky.sunDir
    const length = Math.hypot(s.x, s.y, s.z) || 1
    const sunUp = smoothstep(-0.02, 0.06, s.y / length)
    let dx: number, dy: number, dz: number, weight: number
    const light = this.flareLight
    if (sunUp > 0) {
      dx = s.x / length; dy = s.y / length; dz = s.z / length
      weight = sunUp
      const peak = Math.max(this.sunlight[0]!, this.sunlight[1]!, this.sunlight[2]!, 1e-6)
      light.r = this.sunlight[0]! / peak
      light.g = this.sunlight[1]! / peak
      light.b = this.sunlight[2]! / peak
    } else if (sky.moon > 0) {
      const m = sky.moonDir
      const l = Math.hypot(m.x, m.y, m.z) || 1
      dx = m.x / l; dy = m.y / l; dz = m.z / l
      weight = sky.moon * MOON_SHAFTS
      light.r = 0.75; light.g = 0.83; light.b = 1
    } else {
      return false
    }
    // A direction is a point at infinity: w = 0 into the view-projection.
    const m = camera.viewProjection
    const cw = m[3]! * dx + m[7]! * dy + m[11]! * dz
    if (cw <= 1e-4) return false
    const x = (m[0]! * dx + m[4]! * dy + m[8]! * dz) / cw
    const y = (m[1]! * dx + m[5]! * dy + m[9]! * dz) / cw
    const off = Math.max(Math.abs(x), Math.abs(y))
    // A heavy overcast hides the light: no shafts, no flare.
    weight *= 1 - smoothstep(0.6, 0.9, sky.coverage)
    const shafts = scene.shafts
    const shaft = this.shaftLight
    shaft.u = x * 0.5 + 0.5
    shaft.v = 0.5 - y * 0.5
    shaft.strength = shafts ? shafts.strength * weight * (1 - smoothstep(1, 1.7, off)) : 0
    shaft.length = shafts?.length ?? 0
    shaft.decay = shafts?.decay ?? 0
    light.x = x
    light.y = y
    // Only the sun flares; the moon's light is too faint to.
    light.strength = scene.flare && sunUp > 0 ? scene.flare.strength * weight * (1 - smoothstep(0.85, 1.15, off)) : 0
    light.radius = SUN_RADIUS / (2 * Math.tan((camera.fov * Math.PI) / 360))
    return shaft.strength > 0 || light.strength > 0
  }

  private outputPass(encoder: GPUCommandEncoder, scene: Scene, camera: PerspectiveCamera, screen: GPUTextureView, light: boolean) {
    const o = this.outputData
    o[0] = scene.toneMapping === 'neutral' ? 1 : 0
    o[1] = scene.exposure
    o[2] = scene.whiteHot
    o[3] = light && scene.shafts ? 1 : 0
    const grade = scene.grade
    o[4] = grade?.shadows.r ?? 1
    o[5] = grade?.shadows.g ?? 1
    o[6] = grade?.shadows.b ?? 1
    o[7] = grade?.saturation ?? 1
    o[8] = grade?.highlights.r ?? 1
    o[9] = grade?.highlights.g ?? 1
    o[10] = grade?.highlights.b ?? 1
    o[11] = scene.adaptation ? 1 : 0
    o[12] = grade?.vignette ?? 0
    o[13] = grade?.purkinje ?? 0
    o[14] = this.beamsDrawn ? 1 : 0
    o[15] = this.sharpen
    this.device.queue.writeBuffer(this.outputUniform, 0, o)
    const pass = encoder.beginRenderPass({
      label: 'output',
      colorAttachments: [{ view: screen, loadOp: 'clear', storeOp: 'store', clearValue: { r: 0, g: 0, b: 0, a: 1 } }],
      timestampWrites: this.timer.pass('output'),
    })
    pass.setPipeline(this.outputPipeline)
    pass.setBindGroup(0, this.outputGroup!)
    pass.draw(3)
    if (light && this.flareLight.strength > 0) this.stats.drawCalls += this.flare.draw(pass, this.flareLight, this.width / this.height)
    if (this.hud.size) this.stats.drawCalls += this.hudPass.draw(pass, this.hud)
    pass.end()
  }

  private makeDrawListBuffer(entries: number) {
    return this.device.createBuffer({
      label: 'draw list',
      size: entries * 4,
      usage: GPUBufferUsage.STORAGE | GPUBufferUsage.COPY_DST,
    })
  }

  private makeShadowMap(size: number) {
    return this.device.createTexture({
      label: 'shadow map',
      size: [size, size],
      format: SHADOW_FORMAT,
      usage: GPUTextureUsage.RENDER_ATTACHMENT | GPUTextureUsage.TEXTURE_BINDING,
    })
  }

  destroy() {
    this.sky.destroy()
    this.shafts.destroy()
    this.adaptation.destroy()
    this.flare.destroy()
    this.beams.destroy()
    this.horizon.destroy()
    this.device.destroy()
  }
}

/**
 * Whether `mesh` has held still since the height map was last drawn with it in reach: neither it nor (if
 * instanced) its instances changed. A mesh met for the first time counts as still, so a tile that has just
 * come in casts at once. Notes what it is now, for the next time.
 */
function holdsStill(mesh: Mesh): boolean {
  const version = mesh instanceof InstancedMesh ? mesh.version : 0
  const still = mesh.heightsWorld === -1 || (mesh.heightsWorld === mesh.worldVersion && mesh.heightsVersion === version)
  mesh.heightsWorld = mesh.worldVersion
  mesh.heightsVersion = version
  return still
}

function smoothstep(edge0: number, edge1: number, x: number) {
  const t = Math.min(1, Math.max(0, (x - edge0) / (edge1 - edge0)))
  return t * t * (3 - 2 * t)
}

/** How deep a band of `Renderer.nearFirst` is, metres: draws in one band still batch by state. */
const NEAR_BAND = 64

/** Nearest band first (`depth` is the distance to the mesh's middle, squared), then as `byStateThenGeometry`. */
function byNearBandThenState(a: DrawItem, b: DrawItem) {
  return a.order - b.order || Math.floor(Math.sqrt(a.depth) / NEAR_BAND) - Math.floor(Math.sqrt(b.depth) / NEAR_BAND) || a.cuts - b.cuts || a.pipeline - b.pipeline || a.group - b.group || a.firstIndex - b.firstIndex
}

/** By what is drawn over what, then what is solid before what is cut out, then so that draws alike lie together. */
function byStateThenGeometry(a: DrawItem, b: DrawItem) {
  return a.order - b.order || a.cuts - b.cuts || a.pipeline - b.pipeline || a.group - b.group || a.firstIndex - b.firstIndex
}

function byOrderThenFarToNear(a: DrawItem, b: DrawItem) {
  return a.order - b.order || b.depth - a.depth
}

/**
 * Each instance's bounding sphere in world space, four numbers an instance (x, y, z, radius), worked out
 * again only when the instances or the mesh's place change.
 */
function instanceSpheres(mesh: InstancedMesh): Float32Array {
  let out = mesh.spheres
  if (out && out.length >= mesh.count * 4 && mesh.spheresVersion === mesh.version && mesh.spheresWorld === mesh.worldVersion) return out
  if (!out || out.length < mesh.count * 4) out = mesh.spheres = new Float32Array(mesh.capacity * 4)
  const g = mesh.geometry.bounds
  const m = mesh.matrices
  const w = mesh.matrixWorld
  const worldScale = mat4.maxScale(w)
  for (let i = 0; i < mesh.count; i++) {
    const o = i * 16
    const x = m[o]! * g.x + m[o + 4]! * g.y + m[o + 8]! * g.z + m[o + 12]!
    const y = m[o + 1]! * g.x + m[o + 5]! * g.y + m[o + 9]! * g.z + m[o + 13]!
    const z = m[o + 2]! * g.x + m[o + 6]! * g.y + m[o + 10]! * g.z + m[o + 14]!
    const sx = m[o]! * m[o]! + m[o + 1]! * m[o + 1]! + m[o + 2]! * m[o + 2]!
    const sy = m[o + 4]! * m[o + 4]! + m[o + 5]! * m[o + 5]! + m[o + 6]! * m[o + 6]!
    const sz = m[o + 8]! * m[o + 8]! + m[o + 9]! * m[o + 9]! + m[o + 10]! * m[o + 10]!
    out[i * 4] = w[0]! * x + w[4]! * y + w[8]! * z + w[12]!
    out[i * 4 + 1] = w[1]! * x + w[5]! * y + w[9]! * z + w[13]!
    out[i * 4 + 2] = w[2]! * x + w[6]! * y + w[10]! * z + w[14]!
    out[i * 4 + 3] = g.radius * Math.sqrt(Math.max(sx, sy, sz)) * worldScale
  }
  mesh.spheresVersion = mesh.version
  mesh.spheresWorld = mesh.worldVersion
  return out
}

/** Bounds of all of an instanced mesh's instances in its own space, recomputed when it changes. */
function instanceBounds(mesh: InstancedMesh) {
  if (mesh.boundsVersion === mesh.version) return mesh.bounds
  const g = mesh.geometry.bounds
  const m = mesh.matrices
  let minX = Infinity, minY = Infinity, minZ = Infinity, maxX = -Infinity, maxY = -Infinity, maxZ = -Infinity
  let reach = 0
  for (let i = 0; i < mesh.count; i++) {
    const o = i * 16
    const x = m[o]! * g.x + m[o + 4]! * g.y + m[o + 8]! * g.z + m[o + 12]!
    const y = m[o + 1]! * g.x + m[o + 5]! * g.y + m[o + 9]! * g.z + m[o + 13]!
    const z = m[o + 2]! * g.x + m[o + 6]! * g.y + m[o + 10]! * g.z + m[o + 14]!
    minX = Math.min(minX, x); minY = Math.min(minY, y); minZ = Math.min(minZ, z)
    maxX = Math.max(maxX, x); maxY = Math.max(maxY, y); maxZ = Math.max(maxZ, z)
    reach = Math.max(reach, g.radius * mat4.maxScale(m.subarray(o, o + 16)))
  }
  const b = mesh.bounds
  b.x = (minX + maxX) / 2
  b.y = (minY + maxY) / 2
  b.z = (minZ + maxZ) / 2
  b.radius = Math.hypot(maxX - b.x, maxY - b.y, maxZ - b.z) + reach
  mesh.boundsVersion = mesh.version
  return b
}
