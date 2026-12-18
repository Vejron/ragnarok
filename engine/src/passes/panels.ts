import type { TextureStore } from '../gpu/textures'
import type { Texture } from '../scene/texture'

/** How many floats a mark is: six vec4s (`looks::panel::Mark`). */
export const MARK_FLOATS = 24
/** Floats in the uniform: the view-projection, the eye and the exposure, and the flags. */
const UNIFORM_FLOATS = 16 + 4 + 4

/**
 * Panels hung in the world (`looks::panel`): the lines, letters and pictures a cockpit's dash prints
 * and shows, as the Quest's `hud_vs`/`hud_fs` in `crates/vkengine/src/shaders/world.wgsl` draw them,
 * mark for mark. Each line is a box round it drawn as two triangles, its edge worked out in the
 * pixel from how far it is from the line, so it is sharp however near it is seen. The colours are
 * what reaches the screen, as the Quest's skip its tone mapping: here they are divided by the frame's
 * exposure, which the output pass multiplies back.
 */
const PANELS_WGSL = /* wgsl */ `
struct Mark {
  centre: vec4f,
  along: vec4f,
  across: vec4f,
  colour: vec4f,
  shape: vec4f,
  fill: vec4f,
}

struct View {
  viewProj: mat4x4f,
  // The eye (world), and the exposure the output pass multiplies by.
  eye: vec4f,
  // x: 1 when the exposure is also the eye's adaptation's.
  flags: vec4f,
}

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var<storage, read> marks: array<Mark>;
@group(0) @binding(2) var atlas: texture_2d<f32>;
@group(0) @binding(3) var atlasSampler: sampler;
// The eye's adaptation (passes/exposure.ts): its exposure is element 1.
@group(0) @binding(4) var<storage, read> adaptation: array<f32, 4>;

struct Penned {
  @builtin(position) clip: vec4f,
  // Where this point is from the line's middle, along it and across it, metres.
  @location(0) local: vec2f,
  // Half its length, its breadth, its radius and its hollow band.
  @location(1) @interpolate(flat) shape: vec4f,
  @location(2) @interpolate(flat) colour: vec4f,
  // What it shows (the mark's shape.w) and what that carries.
  @location(3) @interpolate(flat) fill: vec4f,
  @location(4) @interpolate(flat) kind: f32,
}

// A line of a panel: a box round it, reaching a little past its edge for the edge to be smoothed in.
// A letter's or an icon's box is its cell, whose edge is already clear.
@vertex
fn vs(@builtin(vertex_index) vertex: u32, @builtin(instance_index) index: u32) -> Penned {
  let mark = marks[index];
  let corner = array<vec2f, 6>(vec2f(-1.0, -1.0), vec2f(1.0, -1.0), vec2f(1.0, 1.0), vec2f(-1.0, -1.0), vec2f(1.0, 1.0), vec2f(-1.0, 1.0))[vertex];
  let cell = mark.shape.w > 0.5 && mark.shape.w < 2.5;
  // Some two pixels at that distance, or more.
  let pad = select(max(length(mark.centre.xyz - view.eye.xyz) * 0.003, 0.0002), 0.0, cell);
  let reach = vec2f(mark.centre.w + mark.along.w + pad, mark.across.w + mark.along.w + pad);
  let local = corner * reach;
  let world = mark.centre.xyz + mark.along.xyz * local.x + mark.across.xyz * local.y;
  var out: Penned;
  out.clip = view.viewProj * vec4f(world, 1.0);
  out.local = local;
  out.shape = vec4f(mark.centre.w, mark.across.w, mark.along.w, mark.shape.x);
  out.colour = mark.colour;
  out.fill = mark.fill;
  out.kind = mark.shape.w;
  return out;
}

// The paper a map is drawn on, and a scope's dark glass, linear: the browser draws neither on a panel.
const PAPER = vec3f(0.820, 0.789, 0.701);
const LENS_DARK = vec3f(0.004, 0.006, 0.008);

@fragment
fn fs(in: Penned) -> @location(0) vec4f {
  let q = abs(in.local) - in.shape.xy;
  var edge = length(max(q, vec2f(0.0))) + min(max(q.x, q.y), 0.0) - in.shape.z;
  if (in.shape.w > 0.0) {
    edge = abs(edge + in.shape.w * 0.5) - in.shape.w * 0.5;
  }
  let pixel = max(length(fwidth(in.local)) * 0.7, 1e-6);
  let cover = clamp(0.5 - edge / pixel, 0.0, 1.0);

  // A letter or an icon: its cell, across the box.
  let across = clamp(in.local / max(in.shape.xy, vec2f(1e-6)) * 0.5 + 0.5, vec2f(0.0), vec2f(1.0));
  let at = mix(in.fill.xy, in.fill.zw, vec2f(across.x, 1.0 - across.y));
  let texel = textureSampleGrad(atlas, atlasSampler, at, dpdx(at), dpdy(at));
  // A letter's edge is where its distance is a half, smoothed over a pixel's change of it.
  let letter = clamp((texel.a - 0.5) / max(fwidth(texel.a), 1e-4) + 0.5, 0.0, 1.0);
  let picture = vec4f(pow(texel.rgb / max(texel.a, 1e-4), vec3f(2.2)), texel.a);

  var shown = vec4f(in.colour.rgb, in.colour.a * cover);
  if (in.kind > 3.5) {
    shown = vec4f(LENS_DARK * in.colour.rgb, in.colour.a * cover);
  } else if (in.kind > 2.5) {
    shown = vec4f(PAPER * in.colour.rgb, in.colour.a * cover);
  } else if (in.kind > 1.5) {
    shown = vec4f(picture.rgb * in.colour.rgb, picture.a * in.colour.a);
  } else if (in.kind > 0.5) {
    shown = vec4f(in.colour.rgb, in.colour.a * letter);
  }
  if (shown.a < 0.004) {
    discard;
  }
  let exposure = view.eye.w * select(1.0, adaptation[1], view.flags.x > 0.5);
  return vec4f(shown.rgb / max(exposure, 1e-4), shown.a);
}
`

/**
 * The panels of a frame: fill it before each `render` (`add`), which draws and empties it. Nothing is
 * drawn until `atlas` is set: the letters' atlas (`looks::panel::ATLAS_PICTURE`), linear.
 */
export class PanelLayer {
  atlas: Texture | null = null
  private data: Float32Array<ArrayBuffer> = new Float32Array(MARK_FLOATS * 256)
  /** How many marks it holds. */
  count = 0

  /** Adds `marks`, `MARK_FLOATS` floats each, to this frame's. */
  add(marks: Float32Array) {
    const need = this.count * MARK_FLOATS + marks.length
    if (need > this.data.length) {
      const grown = new Float32Array(Math.max(need, this.data.length * 2))
      grown.set(this.data.subarray(0, this.count * MARK_FLOATS))
      this.data = grown
    }
    this.data.set(marks, this.count * MARK_FLOATS)
    this.count += Math.floor(marks.length / MARK_FLOATS)
  }

  /** The marks added this frame. */
  get marks(): Float32Array<ArrayBuffer> {
    return this.data.subarray(0, this.count * MARK_FLOATS)
  }

  /** Whether there is anything to draw. */
  get drawn(): boolean {
    return this.count > 0 && this.atlas !== null
  }

  /** Empties it for the next frame. */
  begin() {
    this.count = 0
  }
}

/** Draws a `PanelLayer` in the effects pass, over the scene and behind what is nearer, at one sample. */
export class PanelPass {
  private readonly pipeline: GPURenderPipeline
  private readonly uniform: GPUBuffer
  private readonly data = new Float32Array(UNIFORM_FLOATS)
  private marks: GPUBuffer
  private group: GPUBindGroup | null = null
  private groupView: GPUTextureView | null = null

  constructor(
    private readonly device: GPUDevice, colorFormat: GPUTextureFormat, depthFormat: GPUTextureFormat,
    private readonly textures: TextureStore, private readonly adaptation: GPUBuffer,
  ) {
    const module = device.createShaderModule({ label: 'panels', code: PANELS_WGSL })
    this.pipeline = device.createRenderPipeline({
      label: 'panels',
      layout: 'auto',
      vertex: { module, entryPoint: 'vs' },
      fragment: {
        module,
        entryPoint: 'fs',
        targets: [{
          format: colorFormat,
          blend: {
            color: { srcFactor: 'src-alpha', dstFactor: 'one-minus-src-alpha', operation: 'add' },
            alpha: { srcFactor: 'zero', dstFactor: 'one', operation: 'add' },
          },
        }],
      },
      primitive: { topology: 'triangle-list' },
      depthStencil: { format: depthFormat, depthWriteEnabled: false, depthCompare: 'greater-equal' },
    })
    this.uniform = device.createBuffer({ label: 'panels', size: UNIFORM_FLOATS * 4, usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST })
    this.marks = this.makeMarks(256)
  }

  private makeMarks(count: number) {
    return this.device.createBuffer({ label: 'panel marks', size: count * MARK_FLOATS * 4, usage: GPUBufferUsage.STORAGE | GPUBufferUsage.COPY_DST })
  }

  /**
   * Draws `layer`'s marks into `pass` (the effects pass) seen through `viewProj` from `eye`, the output
   * pass multiplying by `exposure`, and by the eye's adaptation too when `adaptive`; empties the layer.
   * Returns the draw calls made.
   */
  draw(pass: GPURenderPassEncoder, layer: PanelLayer, viewProj: ArrayLike<number>, eye: readonly [number, number, number], exposure: number, adaptive: boolean): number {
    if (!layer.drawn) {
      layer.begin()
      return 0
    }
    const marks = layer.marks
    if (marks.byteLength > this.marks.size) {
      this.marks.destroy()
      this.marks = this.makeMarks(layer.count * 2)
      this.group = null
    }
    this.device.queue.writeBuffer(this.marks, 0, marks)
    const d = this.data
    d.set(viewProj, 0)
    d[16] = eye[0]; d[17] = eye[1]; d[18] = eye[2]; d[19] = exposure
    d[20] = adaptive ? 1 : 0
    this.device.queue.writeBuffer(this.uniform, 0, d)
    const view = this.textures.view(layer.atlas!)
    if (!this.group || view !== this.groupView) {
      this.groupView = view
      this.group = this.device.createBindGroup({
        label: 'panels',
        layout: this.pipeline.getBindGroupLayout(0),
        entries: [
          { binding: 0, resource: { buffer: this.uniform } },
          { binding: 1, resource: { buffer: this.marks } },
          { binding: 2, resource: view },
          { binding: 3, resource: this.textures.sampler(layer.atlas) },
          { binding: 4, resource: { buffer: this.adaptation } },
        ],
      })
    }
    pass.setPipeline(this.pipeline)
    pass.setBindGroup(0, this.group)
    pass.draw(6, layer.count)
    layer.begin()
    return 1
  }
}
