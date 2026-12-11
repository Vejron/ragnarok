/**
 * A half-width, half-height target for effects whose cost is overdraw (smoke), and the pass that lays it
 * back over the image. The target holds premultiplied colour and coverage, cleared to nothing, so over
 * the scene it is `colour + scene * (1 - coverage)`.
 *
 * With it goes a depth of the same size, which the pass that draws the effects fills from the scene's
 * before it draws them (`nearest`), so the depth test throws out what the scene hides before a pixel
 * of it is started: smoke costs by the pixels it starts, whatever they then work out. That depth is
 * cleared when the pass begins and thrown away when it ends, so on a tiled GPU it is never in memory
 * at all, and nothing is loaded or stored for it.
 *
 * Both that depth and the laying over are drawn only where the effects are: each effect that can say
 * what part of the screen it touches (`Effect.bounds`) has the GPU write it into `bounds`, and the two
 * passes draw the rectangle round them all. A puff of smoke far off then costs next to nothing, where
 * the whole screen's worth of both passes was most of what it cost.
 */
import { BOUNDS_BYTES, BOUNDS_UNIT } from '../fx/effect'

/** How many effects' bounds `bounds` holds. The last is the renderer's own: the whole screen, when an effect cannot say. */
export const BOUNDS_SLOTS = 16

/**
 * A corner of the rectangle round every effect's bounds, widened by `MARGIN` pixels of the target:
 * a pixel of the screen takes from the target's pixels on either side of it.
 */
const BOUNDS_WGSL = /* wgsl */ `
const MARGIN = 2.0;

fn boundsCorner(i: u32, size: vec2f) -> vec4f {
  var low = vec2i(2147483647);
  var high = vec2i(-2147483647);
  for (var k = 0; k < ${BOUNDS_SLOTS}; k++) {
    low = min(low, bounds[k].xy);
    high = max(high, bounds[k].zw);
  }
  // Nothing to draw: the three corners on one point.
  if (any(low > high)) {
    return vec4f(0.0, 0.0, 0.0, 1.0);
  }
  let margin = MARGIN * 2.0 / size;
  let a = max(vec2f(low) / ${BOUNDS_UNIT}.0 - margin, vec2f(-1.0));
  let b = min(vec2f(high) / ${BOUNDS_UNIT}.0 + margin, vec2f(1.0));
  var corners = array<vec2f, 6>(vec2f(0.0, 0.0), vec2f(1.0, 0.0), vec2f(1.0, 1.0), vec2f(0.0, 0.0), vec2f(1.0, 1.0), vec2f(0.0, 1.0));
  return vec4f(mix(a, b, corners[i]), 0.0, 1.0);
}
`

const WGSL = /* wgsl */ `
@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var smp: sampler;
@group(0) @binding(2) var<uniform> bounds: array<vec4i, ${BOUNDS_SLOTS}>;
${BOUNDS_WGSL}
@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
  return boundsCorner(i, vec2f(textureDimensions(src)));
}

@fragment
fn fs(@builtin(position) pos: vec4f) -> @location(0) vec4f {
  let size = vec2f(textureDimensions(src)) * 2.0;
  return textureSampleLevel(src, smp, pos.xy / size, 0.0);
}
`

/**
 * The scene's depth at half its size. One pixel stands for four of the scene's and takes the nearest of
 * them (the largest, depth being reversed), so smoke is hidden a little too much at an edge rather than
 * drawn over the thing in front of it.
 */
const NEAREST_WGSL = /* wgsl */ `
@group(0) @binding(0) var depth: texture_depth_2d;
@group(0) @binding(1) var<uniform> bounds: array<vec4i, ${BOUNDS_SLOTS}>;
${BOUNDS_WGSL}
@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
  return boundsCorner(i, vec2f(textureDimensions(depth)) * 0.5);
}

struct Nearest {
  @builtin(frag_depth) depth: f32,
  @location(0) colour: vec4f,
}

@fragment
fn fs(@builtin(position) pos: vec4f) -> Nearest {
  let c = vec2i(pos.xy) * 2;
  // The last column or row of an odd-sized screen has no neighbour: it is read twice.
  let last = vec2i(textureDimensions(depth)) - 1;
  let e = min(c + 1, last);
  let nearest = max(max(textureLoad(depth, c, 0), textureLoad(depth, vec2i(e.x, c.y), 0)),
    max(textureLoad(depth, vec2i(c.x, e.y), 0), textureLoad(depth, e, 0)));
  return Nearest(nearest, vec4f(0.0));
}
`

export class HalfResolution {
  texture: GPUTexture | null = null
  view: GPUTextureView | null = null
  /** The scene's depth at the target's size (`nearest` fills it), for the pass that draws into the target to test against. */
  depthView: GPUTextureView | null = null
  private depth: GPUTexture | null = null
  private nearestPipeline: GPURenderPipeline | null = null
  private nearestGroup: GPUBindGroup | null = null
  /** The scene's depth `nearestGroup` reads. */
  private nearestOf: GPUTexture | null = null
  /** The effects' bounds this frame, `BOUNDS_SLOTS` of them (`Effect.bounds`): `frame` empties them, and the effects' copies fill them. */
  readonly bounds: GPUBuffer
  private readonly boundsReset = new Int32Array(BOUNDS_SLOTS * 4)
  private group: GPUBindGroup | null = null
  private pipeline: GPURenderPipeline | null = null
  private pipelineKey = ''
  private readonly layout: GPUBindGroupLayout
  private readonly sampler: GPUSampler
  private readonly module: GPUShaderModule

  constructor(private readonly device: GPUDevice, private readonly format: GPUTextureFormat, private readonly depthFormat: GPUTextureFormat) {
    this.layout = device.createBindGroupLayout({
      label: 'half resolution',
      entries: [
        // The vertex shader asks the target's size, to widen the rectangle by pixels of it.
        { binding: 0, visibility: GPUShaderStage.VERTEX | GPUShaderStage.FRAGMENT, texture: { sampleType: 'float' } },
        { binding: 1, visibility: GPUShaderStage.FRAGMENT, sampler: { type: 'filtering' } },
        { binding: 2, visibility: GPUShaderStage.VERTEX, buffer: { type: 'uniform' } },
      ],
    })
    this.bounds = device.createBuffer({ label: 'half resolution bounds', size: BOUNDS_SLOTS * BOUNDS_BYTES, usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST })
    this.sampler = device.createSampler({ magFilter: 'linear', minFilter: 'linear' })
    this.module = device.createShaderModule({ label: 'half resolution', code: WGSL })
  }

  /** The target for a screen of `width`×`height`; made on first use and when the size changes. */
  ensure(width: number, height: number) {
    const w = Math.max(1, Math.ceil(width / 2))
    const h = Math.max(1, Math.ceil(height / 2))
    if (this.texture && this.texture.width === w && this.texture.height === h) return
    this.texture?.destroy()
    this.texture = this.device.createTexture({
      label: 'half resolution',
      size: [w, h],
      format: this.format,
      usage: GPUTextureUsage.RENDER_ATTACHMENT | GPUTextureUsage.TEXTURE_BINDING,
    })
    this.view = this.texture.createView()
    this.depth?.destroy()
    this.depth = this.device.createTexture({
      label: 'half resolution depth',
      size: [w, h],
      format: this.depthFormat,
      usage: GPUTextureUsage.RENDER_ATTACHMENT,
    })
    this.depthView = this.depth.createView()
    this.group = this.device.createBindGroup({
      label: 'half resolution',
      layout: this.layout,
      entries: [{ binding: 0, resource: this.view }, { binding: 1, resource: this.sampler }, { binding: 2, resource: { buffer: this.bounds } }],
    })
  }

  /** Releases the target, for a resize; `ensure` makes the next one. */
  release() {
    this.texture?.destroy()
    this.texture = null
    this.view = null
    this.group = null
    this.depth?.destroy()
    this.depth = null
    this.depthView = null
  }

  /**
   * Empties `bounds` for a frame, before the effects' copies into it are recorded: every effect's to
   * nothing, and the last, the renderer's own, to the whole screen when `whole` (an effect could not say).
   */
  frame(whole: boolean) {
    const d = this.boundsReset
    for (let i = 0; i < d.length; i += 4) {
      const all = whole && i === d.length - 4
      d[i] = d[i + 1] = all ? -BOUNDS_UNIT : 2147483647
      d[i + 2] = d[i + 3] = all ? BOUNDS_UNIT : -2147483647
    }
    this.device.queue.writeBuffer(this.bounds, 0, d)
  }

  /**
   * Records, in the pass that draws into the target with `depthView` attached, the draw that fills that
   * depth from the scene's depth `scene` (one sample a pixel) where the effects' bounds are. It comes
   * before the effects' own draws, which are tested against it.
   */
  nearest(pass: GPURenderPassEncoder, scene: GPUTexture) {
    if (!this.nearestPipeline) {
      const module = this.device.createShaderModule({ label: 'half resolution depth', code: NEAREST_WGSL })
      this.nearestPipeline = this.device.createRenderPipeline({
        label: 'half resolution depth',
        layout: 'auto',
        vertex: { module, entryPoint: 'vs' },
        // The pass has the target as its colour, which this draw leaves alone.
        fragment: { module, entryPoint: 'fs', targets: [{ format: this.format, writeMask: 0 }] },
        primitive: { topology: 'triangle-list' },
        depthStencil: { format: this.depthFormat, depthWriteEnabled: true, depthCompare: 'always' },
      })
    }
    if (this.nearestOf !== scene) {
      this.nearestOf = scene
      this.nearestGroup = this.device.createBindGroup({
        label: 'half resolution depth',
        layout: this.nearestPipeline.getBindGroupLayout(0),
        entries: [{ binding: 0, resource: scene.createView() }, { binding: 1, resource: { buffer: this.bounds } }],
      })
    }
    pass.setPipeline(this.nearestPipeline)
    pass.setBindGroup(0, this.nearestGroup!)
    pass.draw(6)
  }

  /** Records the draw that blends the target over the pass's colour attachment, where the effects' bounds are. */
  composite(pass: GPURenderPassEncoder, sampleCount: number, depthFormat: GPUTextureFormat) {
    const key = `${sampleCount}|${depthFormat}`
    if (this.pipelineKey !== key) {
      this.pipelineKey = key
      this.pipeline = this.device.createRenderPipeline({
        label: 'half resolution composite',
        layout: this.device.createPipelineLayout({ bindGroupLayouts: [this.layout] }),
        vertex: { module: this.module, entryPoint: 'vs' },
        fragment: {
          module: this.module,
          entryPoint: 'fs',
          targets: [{
            format: this.format,
            blend: {
              color: { srcFactor: 'one', dstFactor: 'one-minus-src-alpha' },
              alpha: { srcFactor: 'one', dstFactor: 'one-minus-src-alpha' },
            },
          }],
        },
        // The effects pass holds the scene's depth read-only, so the pipeline has to declare it.
        depthStencil: { format: depthFormat, depthWriteEnabled: false, depthCompare: 'always' },
        multisample: { count: sampleCount },
      })
    }
    pass.setPipeline(this.pipeline!)
    pass.setBindGroup(0, this.group!)
    pass.draw(6)
  }
}
