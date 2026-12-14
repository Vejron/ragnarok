/**
 * The sun's horizon over the heights round the camera: the far shadows (`SunShadow.far`,
 * `docs/RENDERING.md#far-shadows`). The renderer draws the casters that hold still into `heights`, a top-down
 * depth map of how high the tallest thing stands at each texel; this pass then works out, for each
 * texel, how high a point there must stand to see the sun past everything between it and the sun, and
 * how far off the thing that would hide it is. A shaded point compares its own height with the first,
 * and softens its shadow's edge by the second, as a penumbra widens with distance from what casts it.
 *
 * It runs only when the height map has been redrawn or the sun has stepped on, not every frame.
 */

/**
 * How much each step toward the sun grows with the distance already gone: near steps are a texel, far
 * ones wider, where only hills are tall enough to cast and a texel's detail would not show.
 */
const GROWTH = 0.06
/** The most that anything round the camera stands over what it shades, metres: how far toward the sun the march need go, by the sun's height. */
const RELIEF = 400

const WGSL = /* wgsl */ `
struct Params {
  // A unit vector along the ground toward the sun (x, z), how far a line to the sun climbs per metre
  // along the ground, the texel's size (m).
  sun: vec4f,
  // The height of depth 0 in the height map and the metres its depth spans (m), how far toward the sun to
  // look (m), unused.
  heights: vec4f,
}

@group(0) @binding(0) var heights: texture_depth_2d;
@group(0) @binding(1) var<uniform> params: Params;

@vertex
fn vs(@builtin(vertex_index) index: u32) -> @builtin(position) vec4f {
  let uv = vec2f(f32((index << 1u) & 2u), f32(index & 2u));
  return vec4f(uv * 2.0 - 1.0, 0.0, 1.0);
}

// The height the sun's line from here must clear, metres (very low with nothing in the way), and how far
// along the ground towards the sun the thing that sets it stands, metres.
@fragment
fn fs(@builtin(position) position: vec4f) -> @location(0) vec2f {
  let size = vec2i(textureDimensions(heights));
  let toward = params.sun.xy / params.sun.w;
  let climb = params.sun.z;
  let texel = params.sun.w;
  var lit = -1e30;
  var off = 0.0;
  var t = texel;
  loop {
    if (t > params.heights.z) {
      break;
    }
    let q = vec2i(floor(position.xy + toward * t));
    if (any(q < vec2i(0)) || any(q >= size)) {
      break;
    }
    let depth = textureLoad(heights, q, 0);
    // Depth 1 is the clear value: nothing stands there.
    if (depth < 1.0) {
      let h = params.heights.x - depth * params.heights.y - t * climb;
      if (h > lit) {
        lit = h;
        off = t;
      }
    }
    t += texel + t * ${GROWTH};
  }
  return vec2f(lit, off);
}
`

export class HorizonPass {
  /** How high the casters that hold still stand, seen from straight above: depth (top − height) / range, 1 where nothing is. */
  heights: GPUTexture
  /** Per texel: the height a point must stand at to see the sun (m), and how far off what hides it stands (m). */
  horizon: GPUTexture
  private readonly pipeline: GPURenderPipeline
  private readonly uniform: GPUBuffer
  private readonly params = new Float32Array(8)
  private group: GPUBindGroup | null = null

  constructor(private readonly device: GPUDevice) {
    const module = device.createShaderModule({ label: 'horizon', code: WGSL })
    this.pipeline = device.createRenderPipeline({
      label: 'horizon',
      layout: 'auto',
      vertex: { module, entryPoint: 'vs' },
      fragment: { module, entryPoint: 'fs', targets: [{ format: 'rg32float' }] },
      primitive: { topology: 'triangle-list' },
    })
    this.uniform = device.createBuffer({ label: 'horizon', size: this.params.byteLength, usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST })
    this.heights = this.makeHeights(1)
    this.horizon = this.makeHorizon(1)
  }

  /** Makes the maps `size` texels a side; returns whether they were made anew (and so hold nothing yet). */
  resize(size: number): boolean {
    if (this.heights.width === size) return false
    this.heights.destroy()
    this.horizon.destroy()
    this.heights = this.makeHeights(size)
    this.horizon = this.makeHorizon(size)
    this.group = null
    return true
  }

  /**
   * Works the horizon out from the height map, for the sun along `sun` (a unit vector toward it), the
   * map `span` metres a side with depth 0 at `top` and 1 at `top − range`, metres.
   */
  encode(encoder: GPUCommandEncoder, sun: ArrayLike<number>, span: number, top: number, range: number, timestampWrites?: GPURenderPassTimestampWrites) {
    const p = this.params
    const across = Math.max(Math.hypot(sun[0]!, sun[2]!), 1e-4)
    const climb = Math.max(sun[1]!, 0.01) / across
    p[0] = across > 1e-4 ? sun[0]! / across : 1
    p[1] = across > 1e-4 ? sun[2]! / across : 0
    p[2] = climb
    p[3] = span / this.heights.width
    p[4] = top
    p[5] = range
    p[6] = Math.min(span, RELIEF / climb)
    this.device.queue.writeBuffer(this.uniform, 0, p)
    this.group ??= this.device.createBindGroup({
      label: 'horizon',
      layout: this.pipeline.getBindGroupLayout(0),
      entries: [
        { binding: 0, resource: this.heights.createView() },
        { binding: 1, resource: { buffer: this.uniform } },
      ],
    })
    const pass = encoder.beginRenderPass({
      label: 'horizon',
      colorAttachments: [{ view: this.horizon.createView(), loadOp: 'clear', clearValue: [-1e30, 0, 0, 0], storeOp: 'store' }],
      timestampWrites,
    })
    pass.setPipeline(this.pipeline)
    pass.setBindGroup(0, this.group)
    pass.draw(3)
    pass.end()
  }

  destroy() {
    this.heights.destroy()
    this.horizon.destroy()
    this.uniform.destroy()
  }

  private makeHeights(size: number) {
    return this.device.createTexture({
      label: 'heights',
      size: [size, size],
      format: 'depth32float',
      usage: GPUTextureUsage.RENDER_ATTACHMENT | GPUTextureUsage.TEXTURE_BINDING,
    })
  }

  private makeHorizon(size: number) {
    return this.device.createTexture({
      label: 'horizon',
      size: [size, size],
      format: 'rg32float',
      usage: GPUTextureUsage.RENDER_ATTACHMENT | GPUTextureUsage.TEXTURE_BINDING,
    })
  }
}
