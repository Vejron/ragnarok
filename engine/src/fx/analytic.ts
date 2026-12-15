import { COMMON_WGSL } from '../materials/common.wgsl'
import { Color } from '../math/vec'
import { Effect, type EffectContext, ViewGroups } from './effect'

type Vec3Like = readonly [number, number, number] | { x: number; y: number; z: number }

/**
 * One short-lived streak or ground ring whose whole life is a formula of its progress p (0..1):
 *
 *   position = at + direction × along × p
 *   radius   = size + grow × p
 *   opacity  = opacity × (1 − p), or × (1 − p³) with `fade: 'late'`
 *
 * Anything round in the air (flashes, sparks, smoke) is a particle (`ParticleSystem`), not one of these.
 */
export interface Flash {
  at: Vec3Like
  direction?: Vec3Like
  /** Seconds. */
  life: number
  along?: number
  /** Half the width of a streak, or a ring's radius at birth, metres. */
  size: number
  /** Radius gained by the end (negative shrinks). */
  grow?: number
  /** A streak's length along `direction`, or the thickness of a ring's band. */
  length: number
  /** sRGB hex or a linear Color (a linear one may run past 1, to burn white). */
  color: number | Color
  opacity?: number
  fade?: 'linear' | 'late'
  /**
   * A ring on the ground (a shockwave) of radius `size + grow × p` round `at`, whose band is `length`
   * metres thick at its outer edge, brightest there and fading inward. It is laid on whatever the view
   * shows within a few metres of `at`'s height (`RING_REACH`): up a slope, down into a ditch and round
   * the foot of a tree, and not as a flat sheet that hangs over low ground and is cut off by high.
   */
  ring?: boolean
  /** Ignores fog, so it keeps its colour at range and against a pale sky. */
  bright?: boolean
  /** A streak that falls away from its middle to nothing at its edges, rather than a flat bar. */
  soft?: boolean
}

/** Floats per record; matches `Flash` in the shader. */
const RECORD_FLOATS = 20
const FLAG_LATE = 1
const FLAG_BRIGHT = 2
const FLAG_RING = 8
const FLAG_SOFT = 16

/**
 * How far above and below its centre a ring still lies on what it meets, metres: so much, and so much
 * more for each metre of its radius. Over the outer half of that it fades.
 */
const RING_REACH = [1, 0.1] as const

const wgsl = (multisampled: boolean) => /* wgsl */ `
${COMMON_WGSL}

struct Flash {
  // xyz start, w birth time.
  at: vec4f,
  // xyz unit direction, w life.
  dir: vec4f,
  // size, grow, length, along.
  shape: vec4f,
  // linear rgb, opacity.
  color: vec4f,
  flags: f32,
}

struct Clock {
  now: f32,
}

@group(1) @binding(0) var<storage, read> flashes: array<Flash>;
@group(1) @binding(1) var<uniform> clock: Clock;
// The scene's depth, which a ring is laid on.
@group(1) @binding(2) var sceneDepth: ${multisampled ? 'texture_depth_multisampled_2d' : 'texture_depth_2d'};

struct Out {
  @builtin(position) clip: vec4f,
  @location(0) uv: vec2f,
  @location(1) color: vec4f,
  @location(2) viewDepth: f32,
  @location(3) @interpolate(flat) flags: u32,
  // A ring's band against its radius; a streak's half length in its own widths.
  @location(4) thick: f32,
  // A ring's: the way from the eye through this pixel, as long as takes it one metre into the view.
  @location(5) ray: vec3f,
  // A ring's centre and its radius, metres.
  @location(6) @interpolate(flat) ring: vec4f,
  // A ring's: how wide a pixel is on a surface one metre into the view, metres.
  @location(7) @interpolate(flat) pixel: f32,
}

// How far above and below its centre a ring of this radius lies on what it meets, metres.
fn ringReach(radius: f32) -> f32 {
  return ${RING_REACH[0].toFixed(1)} + radius * ${RING_REACH[1]};
}

// View distance of a reversed-depth buffer value.
fn linearDepth(d: f32) -> f32 {
  let near = frame.clip.x;
  let far = frame.clip.y;
  return near * far / (d * (far - near) + near);
}

@vertex
fn vs(@builtin(vertex_index) v: u32, @builtin(instance_index) i: u32) -> Out {
  let f = flashes[i];
  var out: Out;
  let p = (clock.now - f.at.w) / f.dir.w;
  if (p < 0.0 || p >= 1.0) {
    // Not born yet or already gone: collapse to nothing.
    out.clip = vec4f(0.0, 0.0, -1.0, 1.0);
    return out;
  }
  var corners = array<vec2f, 6>(vec2f(-1.0, -1.0), vec2f(1.0, -1.0), vec2f(1.0, 1.0), vec2f(-1.0, -1.0), vec2f(1.0, 1.0), vec2f(-1.0, 1.0));
  let corner = corners[v];
  let flags = u32(f.flags);
  let centre = f.at.xyz + f.dir.xyz * f.shape.w * p;
  let radius = max(f.shape.x + f.shape.y * p, 0.0);
  var world: vec3f;
  out.thick = 1.0;
  if ((flags & 8u) != 0u) {
    // A ring on the ground is laid on what the view shows there, which the fragment shader finds by
    // the scene's depth. So the quad is the part of the screen that the ring's box covers, in front
    // of everything: all of the screen when a corner of the box is beside or behind the eye.
    let reach = ringReach(radius);
    var low = vec2f(1.0);
    var high = vec2f(-1.0);
    var beside = false;
    for (var k = 0u; k < 8u; k++) {
      let to = vec3f(select(-radius, radius, (k & 1u) != 0u), select(-reach, reach, (k & 2u) != 0u), select(-radius, radius, (k & 4u) != 0u));
      let c = frame.viewProj * vec4f(centre + to, 1.0);
      beside = beside || c.w < 0.1;
      let at = c.xy / max(c.w, 0.1);
      low = min(low, at);
      high = max(high, at);
    }
    if (beside) {
      low = vec2f(-1.0);
      high = vec2f(1.0);
    }
    let on = mix(clamp(low, vec2f(-1.0), vec2f(1.0)), clamp(high, vec2f(-1.0), vec2f(1.0)), corner * 0.5 + 0.5);
    // The view's own axes in the world, and what the projection makes of them: a pixel's place on the
    // screen is then a way out from the eye.
    let right = vec3f(frame.view[0].x, frame.view[1].x, frame.view[2].x);
    let up = vec3f(frame.view[0].y, frame.view[1].y, frame.view[2].y);
    let ahead = -vec3f(frame.view[0].z, frame.view[1].z, frame.view[2].z);
    let across = (frame.viewProj * vec4f(right, 0.0)).x;
    let upward = (frame.viewProj * vec4f(up, 0.0)).y;
    let middle = (frame.viewProj * vec4f(ahead, 0.0)).xy;
    out.ray = right * ((on.x - middle.x) / across) + up * ((on.y - middle.y) / upward) + ahead;
    out.ring = vec4f(centre, radius);
    out.pixel = 2.0 / (abs(upward) * frame.viewport.y);
    out.thick = clamp(f.shape.z / max(radius, 1e-3), 0.02, 1.0);
    let fade = select(1.0 - p, 1.0 - p * p * p, (flags & 1u) != 0u);
    out.clip = vec4f(on, 1.0, 1.0);
    out.color = vec4f(f.color.rgb, f.color.a * fade);
    out.flags = flags;
    return out;
  } else {
    // A streak: long along its direction, as wide as its radius across the view. Seen end on it has
    // no side to face, and lies across the view.
    let toCamera = normalize(frame.cameraPos.xyz - centre);
    var side = cross(f.dir.xyz, toCamera);
    let right = vec3f(frame.view[0].x, frame.view[1].x, frame.view[2].x);
    side = select(normalize(side), right, length(side) < 1e-4);
    world = centre + f.dir.xyz * corner.y * f.shape.z * 0.5 + side * corner.x * radius;
    // Across it, and along it in its widths from either end: a soft streak's ends are rounded off.
    out.uv = vec2f(corner.x, corner.y * 0.5 * f.shape.z / max(radius, 1e-4));
    out.thick = 0.5 * f.shape.z / max(radius, 1e-4);
  }
  let fade = select(1.0 - p, 1.0 - p * p * p, (flags & 1u) != 0u);
  out.clip = frame.viewProj * vec4f(world, 1.0);
  out.color = vec4f(f.color.rgb, f.color.a * fade);
  out.viewDepth = -(frame.view * vec4f(centre, 1.0)).z;
  out.flags = flags;
  return out;
}

@fragment
fn fs(in: Out) -> @location(0) vec4f {
  var edge = 1.0;
  var depth = in.viewDepth;
  if ((in.flags & 8u) != 0u) {
    // Where the view's surface behind this pixel stands, and so how far out from the ring's centre
    // and how far above or below it.
    depth = linearDepth(textureLoad(sceneDepth, vec2i(in.clip.xy), 0));
    let off = frame.cameraPos.xyz + in.ray * depth - in.ring.xyz;
    let radius = max(in.ring.w, 1e-3);
    let r = length(off.xz) / radius;
    let level = 1.0 - smoothstep(0.5, 1.0, abs(off.y) / ringReach(radius));
    let inner = 1.0 - in.thick;
    let band = smoothstep(inner, 1.0 - in.thick * 0.1, r);
    // Its outer edge is smoothed over two pixels of that surface.
    let w = depth * in.pixel / radius;
    edge = band * band * (1.0 - smoothstep(1.0 - max(w * 2.0, 0.03), 1.0, r)) * level;
    if (edge < 0.004) {
      discard;
    }
  } else if ((in.flags & 16u) != 0u) {
    // Within a width of either end it rounds off as a capsule does; between them it falls off across.
    let past = max(abs(in.uv.y) - max(in.thick - 1.0, 0.0), 0.0);
    let r = min(length(vec2f(in.uv.x, past)), 1.0);
    edge = (1.0 - r) * (1.0 - r);
  }
  var rgb = in.color.rgb;
  if ((in.flags & 2u) == 0u && frame.fog.z > 0.0) {
    rgb = mix(rgb, frame.fogColor.rgb, smoothstep(frame.fog.x, frame.fog.y, depth));
  }
  return vec4f(rgb, in.color.a * edge);
}
`

/**
 * Short-lived tracer streaks and ground rings as GPU records in a ring. Each is
 * written once when spawned and then lives entirely in the shader, so a burst of dozens costs a few
 * hundred bytes of upload and no per-frame CPU work. All of them draw in one or two
 * calls. Call `update(dt)` once per frame to advance their clock.
 */
export class FlashEffects extends Effect {
  private readonly data: Float32Array<ArrayBuffer>
  /** Expiry time per slot, so the drawn range can skip what has gone. */
  private readonly expiry: Float32Array
  private head = 0
  private tail = 0
  private live = 0
  private time = 0
  private dirtyFrom = -1
  private dirtyCount = 0
  private readonly color = new Color()
  /** The clock's uniform as uploaded each frame: the time in its first float, seconds. */
  private readonly clockData = new Float32Array(4)
  /** What draws them. `key` is what the pipeline was made for, and `targets` the render targets the group reads the depth of. */
  private gpu: { device: GPUDevice; buffer: GPUBuffer; clock: GPUBuffer; layout: GPUBindGroupLayout; pipeline: GPURenderPipeline; group: GPUBindGroup; key: string; targets: number } | null = null

  constructor(readonly capacity = 8192) {
    super()
    this.data = new Float32Array(capacity * RECORD_FLOATS)
    this.expiry = new Float32Array(capacity)
  }

  update(dt: number) {
    this.time += dt
    while (this.live && this.expiry[this.tail]! <= this.time) {
      this.tail = (this.tail + 1) % this.capacity
      this.live--
    }
    // Rebase the clock while nothing is alive, so it never grows large enough to lose precision.
    if (!this.live && !this.dirtyCount) this.time = 0
  }

  spawn(flash: Flash) {
    if (this.live === this.capacity) {
      // Full: the oldest goes.
      this.tail = (this.tail + 1) % this.capacity
      this.live--
    }
    const i = this.head
    const o = i * RECORD_FLOATS
    const d = this.data
    const at = flash.at
    if ('x' in at) { d[o] = at.x; d[o + 1] = at.y; d[o + 2] = at.z } else { d[o] = at[0]; d[o + 1] = at[1]; d[o + 2] = at[2] }
    d[o + 3] = this.time
    let dx = 0, dy = 1, dz = 0
    const dir = flash.direction
    if (dir) {
      if ('x' in dir) { dx = dir.x; dy = dir.y; dz = dir.z } else { dx = dir[0]; dy = dir[1]; dz = dir[2] }
      const len = Math.hypot(dx, dy, dz) || 1
      dx /= len; dy /= len; dz /= len
    }
    d[o + 4] = dx; d[o + 5] = dy; d[o + 6] = dz
    d[o + 7] = Math.max(flash.life, 1e-3)
    d[o + 8] = flash.size
    d[o + 9] = flash.grow ?? 0
    d[o + 10] = flash.length
    d[o + 11] = flash.along ?? 0
    const c = typeof flash.color === 'number' ? this.color.setHex(flash.color) : flash.color
    d[o + 12] = c.r; d[o + 13] = c.g; d[o + 14] = c.b
    d[o + 15] = flash.opacity ?? 1
    d[o + 16] = (flash.fade === 'late' ? FLAG_LATE : 0) | (flash.bright ? FLAG_BRIGHT : 0) | (flash.ring ? FLAG_RING : 0) | (flash.soft ? FLAG_SOFT : 0)
    // Expiry only ever counts as "gone" from the tail; a long-lived record in the middle just stays drawn.
    this.expiry[i] = this.time + flash.life
    this.head = (i + 1) % this.capacity
    this.live++
    if (this.dirtyFrom < 0) this.dirtyFrom = i
    this.dirtyCount = Math.min(this.capacity, this.dirtyCount + 1)
  }

  /** How many records are in the drawn window. */
  get count() {
    return this.live
  }

  prepare(ctx: EffectContext) {
    const gpu = this.ensure(ctx)
    const queue = ctx.device.queue
    if (this.dirtyCount) {
      // The new records run from dirtyFrom, possibly wrapping past the end of the ring.
      const first = Math.min(this.dirtyCount, this.capacity - this.dirtyFrom)
      queue.writeBuffer(gpu.buffer, this.dirtyFrom * RECORD_FLOATS * 4, this.data, this.dirtyFrom * RECORD_FLOATS, first * RECORD_FLOATS)
      if (first < this.dirtyCount) queue.writeBuffer(gpu.buffer, 0, this.data, 0, (this.dirtyCount - first) * RECORD_FLOATS)
      this.dirtyFrom = -1
      this.dirtyCount = 0
    }
    this.clockData[0] = this.time
    queue.writeBuffer(gpu.clock, 0, this.clockData)
  }

  override get idle() {
    return !this.live
  }

  private readonly views = new ViewGroups<GPUBindGroup>()

  draw(ctx: EffectContext, pass: GPURenderPassEncoder): number {
    const gpu = this.gpu
    if (!gpu || !this.live) return 0
    pass.setPipeline(gpu.pipeline)
    pass.setBindGroup(0, ctx.sceneGroup)
    pass.setBindGroup(1, this.views.of(ctx, gpu.group, () => this.bound(ctx, gpu.layout, gpu.buffer, gpu.clock)))
    const end = this.tail + this.live
    if (end <= this.capacity) {
      pass.draw(6, this.live, 0, this.tail)
      return 1
    }
    pass.draw(6, this.capacity - this.tail, 0, this.tail)
    pass.draw(6, end - this.capacity, 0, 0)
    return 2
  }

  /** The records and the clock, with the depth of the view `ctx` draws. */
  private bound(ctx: EffectContext, layout: GPUBindGroupLayout, buffer: GPUBuffer, clock: GPUBuffer): GPUBindGroup {
    return ctx.device.createBindGroup({
      layout,
      entries: [
        { binding: 0, resource: { buffer } },
        { binding: 1, resource: { buffer: clock } },
        { binding: 2, resource: ctx.depthView },
      ],
    })
  }

  private ensure(ctx: EffectContext) {
    // A new device (the old one was lost) needs everything made again, records included.
    if (this.gpu && this.gpu.device !== ctx.device) this.gpu = null
    const device = ctx.device
    const multisampled = ctx.depthSamples > 1
    const key = `${ctx.sampleCount}|${multisampled}`
    // The scene's depth is another texture after a resize: the same pipeline, bound to the new one.
    const bound = (layout: GPUBindGroupLayout, buffer: GPUBuffer, clock: GPUBuffer) => this.bound(ctx, layout, buffer, clock)
    if (this.gpu && this.gpu.key === key) {
      if (this.gpu.targets !== ctx.targetsVersion) {
        this.gpu.group = bound(this.gpu.layout, this.gpu.buffer, this.gpu.clock)
        this.gpu.targets = ctx.targetsVersion
      }
      return this.gpu
    }
    const buffer = this.gpu?.buffer ?? device.createBuffer({ label: 'flashes', size: this.data.byteLength, usage: GPUBufferUsage.STORAGE | GPUBufferUsage.COPY_DST })
    const clock = this.gpu?.clock ?? device.createBuffer({ label: 'flash clock', size: 16, usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST })
    const layout = device.createBindGroupLayout({
      label: 'flashes',
      entries: [
        { binding: 0, visibility: GPUShaderStage.VERTEX, buffer: { type: 'read-only-storage' } },
        { binding: 1, visibility: GPUShaderStage.VERTEX, buffer: { type: 'uniform' } },
        { binding: 2, visibility: GPUShaderStage.FRAGMENT, texture: { sampleType: 'depth', multisampled } },
      ],
    })
    const module = device.createShaderModule({ label: 'flashes', code: wgsl(multisampled) })
    const pipeline = device.createRenderPipeline({
      label: 'flashes',
      layout: device.createPipelineLayout({ bindGroupLayouts: [ctx.sceneLayout, layout] }),
      vertex: { module, entryPoint: 'vs' },
      fragment: {
        module,
        entryPoint: 'fs',
        targets: [{
          format: ctx.colorFormat,
          blend: { color: { srcFactor: 'src-alpha', dstFactor: 'one-minus-src-alpha' }, alpha: { srcFactor: 'one', dstFactor: 'one-minus-src-alpha' } },
        }],
      },
      primitive: { topology: 'triangle-list' },
      depthStencil: { format: ctx.depthFormat, depthWriteEnabled: false, depthCompare: 'greater-equal' },
      multisample: { count: ctx.sampleCount },
    })
    // A fresh buffer has none of the records yet.
    if (!this.gpu && this.live) {
      this.dirtyFrom = this.tail
      this.dirtyCount = this.live
    }
    this.gpu = { device, buffer, clock, layout, pipeline, group: bound(layout, buffer, clock), key, targets: ctx.targetsVersion }
    return this.gpu
  }
}
