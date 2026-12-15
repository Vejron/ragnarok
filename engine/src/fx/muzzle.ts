import { Color } from '../math/vec'
import { Effect, type EffectContext, ViewGroups } from './effect'
import { flipbookShrinkWgsl } from './flipbook.wgsl'
import { MUZZLE_BAKE_WGSL, MUZZLE_BOOK_SIZE, MUZZLE_CARD_FLOATS, MUZZLE_LAYERS, muzzleDrawWgsl } from './muzzle.wgsl'

type Vec3Like = readonly [number, number, number] | { x: number; y: number; z: number }

/**
 * A gun's flash at its muzzle, as `MuzzleFlashes` draws it: cards of a baked book of flames, a star
 * and a brake's jets, and a glow round them on the screen. Any part sized 0 is left out.
 */
export interface MuzzleFlash {
  /** The muzzle, where the flame leaves the bore. */
  at: Vec3Like
  /** The bore, the way the shot goes. */
  direction: Vec3Like
  /** How far the flame reaches along the bore and half its width, metres: the card seen from the side. */
  reach: number
  width: number
  /** Half the width of the star seen down the bore, metres. */
  star: number
  /** Half the width of a muzzle brake's jets across the bore, metres, `brakeAt` metres back from the muzzle; 0 for none. */
  brake?: number
  brakeAt?: number
  /** Radius of the glow round it in the world, metres (it is held to a few pixels at the least); 0 for none. */
  glow: number
  /** Its light: linear, and past 1 so that it burns. */
  color: Color
  /** The glow's light, linear. */
  glowColor: Color
  /** Seconds it lasts. It is drawn at full strength for one frame at the least, however short. */
  life: number
  /** Which of the book's four pictures of each kind (0 to 3), and its roll about the bore in radians. */
  variant: number
  roll: number
}

/** Kinds of card, as the shader numbers them. */
const SIDE = 0
const FRONT = 1
const BRAKE = 2
const GLOW = 3

/** The most flashes alive at once; the oldest goes for a new one past it. */
const MOST = 96
/** How much longer than at its birth a flame has grown by the end of its life. */
const GROWTH = 0.3

interface Live {
  flash: MuzzleFlash
  /** Seconds since it was first drawn, and whether it has been. */
  age: number
  drawn: boolean
}

/**
 * Muzzle flashes, drawn as games draw them: cards cut from a book of flames baked on the GPU when the
 * device is made (`MUZZLE_BAKE_WGSL`), a side view and a view down the bore crossed by the way the eye
 * looks, a new picture and roll each shot, coloured by their heat, and a glow on the screen round them.
 * A flash's life is counted from the first frame that draws it, so a short one is never missed
 * between two frames. All of a frame's flashes are a few dozen cards written afresh and drawn in two
 * calls.
 */
export class MuzzleFlashes extends Effect {
  private readonly live: Live[] = []
  private readonly data = new Float32Array(MOST * 4 * MUZZLE_CARD_FLOATS)
  /** How many records this frame has: cards, glows, and both as they are written. */
  private cards = 0
  private glows = 0
  private next = 0
  private gpu: {
    device: GPUDevice
    buffer: GPUBuffer
    book: GPUTexture
    baked: boolean
    layout: GPUBindGroupLayout
    cards: GPURenderPipeline
    glows: GPURenderPipeline
    group: GPUBindGroup
    key: string
    targets: number
  } | null = null

  spawn(flash: MuzzleFlash) {
    if (this.live.length >= MOST) this.live.shift()
    this.live.push({ flash, age: 0, drawn: false })
  }

  /** Ages the flashes by `dt` seconds; one drawn and past its life is gone. */
  update(dt: number) {
    let kept = 0
    for (const one of this.live) {
      if (one.drawn) one.age += dt
      if (!one.drawn || one.age < one.flash.life) this.live[kept++] = one
    }
    this.live.length = kept
  }

  get count() {
    return this.live.length
  }

  /** The flashes alive, oldest first. */
  get flashes(): readonly MuzzleFlash[] {
    return this.live.map((one) => one.flash)
  }

  override get idle() {
    return !this.live.length
  }

  prepare(ctx: EffectContext, encoder: GPUCommandEncoder) {
    const gpu = this.ensure(ctx)
    if (!gpu.baked) {
      this.bake(gpu, encoder)
      gpu.baked = true
    }
    this.cards = 0
    this.glows = 0
    if (!this.live.length) return
    // The cards first, then the glows, which draw with no depth test.
    this.next = 0
    for (const one of this.live) this.write(one, false)
    this.cards = this.next
    for (const one of this.live) this.write(one, true)
    this.glows = this.next - this.cards
    for (const one of this.live) one.drawn = true
    if (this.cards + this.glows) ctx.device.queue.writeBuffer(gpu.buffer, 0, this.data, 0, (this.cards + this.glows) * MUZZLE_CARD_FLOATS)
  }

  draw(ctx: EffectContext, pass: GPURenderPassEncoder): number {
    const gpu = this.gpu
    if (!gpu || !(this.cards + this.glows)) return 0
    pass.setBindGroup(0, ctx.sceneGroup)
    pass.setBindGroup(1, this.views.of(ctx, gpu.group, () => this.bound(ctx, gpu.layout, gpu.buffer, gpu.book)))
    let calls = 0
    if (this.cards) {
      pass.setPipeline(gpu.cards)
      pass.draw(6, this.cards, 0, 0)
      calls++
    }
    if (this.glows) {
      pass.setPipeline(gpu.glows)
      pass.draw(6, this.glows, 0, this.cards)
      calls++
    }
    return calls
  }

  /** Writes one flash's cards, or its glow, into the frame's records. */
  private write(one: Live, glow: boolean) {
    const f = one.flash
    const p = one.drawn ? Math.min(one.age / f.life, 1) : 0
    // Full at its first frame, and dying fast: most of its light is in the first third of its life.
    const strength = (1 - p) * (1 - p)
    if (strength <= 0) return
    const at = 'x' in f.at ? [f.at.x, f.at.y, f.at.z] : f.at
    let dx: number, dy: number, dz: number
    if ('x' in f.direction) { dx = f.direction.x; dy = f.direction.y; dz = f.direction.z } else { [dx, dy, dz] = f.direction }
    const l = Math.hypot(dx, dy, dz) || 1
    dx /= l; dy /= l; dz /= l
    const card = (kind: number, x: number, y: number, z: number, long: number, width: number) => {
      const c = kind === GLOW ? f.glowColor : f.color
      if (width <= 0 || this.next >= MOST * 4) return
      const o = this.next++ * MUZZLE_CARD_FLOATS
      const d = this.data
      d[o] = x; d[o + 1] = y; d[o + 2] = z; d[o + 3] = p
      d[o + 4] = dx; d[o + 5] = dy; d[o + 6] = dz; d[o + 7] = f.roll
      d[o + 8] = long; d[o + 9] = width; d[o + 10] = f.variant & 3; d[o + 11] = kind
      d[o + 12] = c.r; d[o + 13] = c.g; d[o + 14] = c.b; d[o + 15] = strength
    }
    if (glow) {
      // A little out along the flame, where most of its light is.
      const out = f.reach * 0.2
      card(GLOW, at[0]! + dx * out, at[1]! + dy * out, at[2]! + dz * out, 0, f.glow)
      return
    }
    const grown = 1 + GROWTH * p
    card(SIDE, at[0]!, at[1]!, at[2]!, f.reach * grown, f.width * grown)
    const out = f.star * 0.3
    card(FRONT, at[0]! + dx * out, at[1]! + dy * out, at[2]! + dz * out, 0, f.star * grown)
    const back = f.brakeAt ?? 0
    if (f.brake) card(BRAKE, at[0]! - dx * back, at[1]! - dy * back, at[2]! - dz * back, f.brake * 0.6, f.brake * grown)
  }

  private bake(gpu: NonNullable<typeof this.gpu>, encoder: GPUCommandEncoder) {
    const device = gpu.device
    const view = (mip: number) => gpu.book.createView({ dimension: '2d-array', baseMipLevel: mip, mipLevelCount: 1 })
    const pass = encoder.beginComputePass({ label: 'muzzle book' })
    const bake = device.createComputePipeline({ label: 'muzzle book', layout: 'auto', compute: { module: device.createShaderModule({ label: 'muzzle book', code: MUZZLE_BAKE_WGSL }), entryPoint: 'bake' } })
    pass.setPipeline(bake)
    pass.setBindGroup(0, device.createBindGroup({ layout: bake.getBindGroupLayout(0), entries: [{ binding: 0, resource: view(0) }] }))
    const groups = Math.ceil(MUZZLE_BOOK_SIZE / 8)
    pass.dispatchWorkgroups(groups, groups, MUZZLE_LAYERS)
    const shrink = device.createComputePipeline({ label: 'muzzle book shrink', layout: 'auto', compute: { module: device.createShaderModule({ label: 'muzzle book shrink', code: flipbookShrinkWgsl('rgba8unorm') }), entryPoint: 'shrink' } })
    pass.setPipeline(shrink)
    for (let level = 1; level < gpu.book.mipLevelCount; level++) {
      pass.setBindGroup(0, device.createBindGroup({ layout: shrink.getBindGroupLayout(0), entries: [{ binding: 0, resource: view(level - 1) }, { binding: 1, resource: view(level) }] }))
      const across = Math.ceil((MUZZLE_BOOK_SIZE >> level) / 8)
      pass.dispatchWorkgroups(across, across, MUZZLE_LAYERS)
    }
    pass.end()
  }

  private readonly views = new ViewGroups<GPUBindGroup>()

  /** The cards and the book, with the depth of the view `ctx` draws. */
  private bound(ctx: EffectContext, layout: GPUBindGroupLayout, buffer: GPUBuffer, book: GPUTexture): GPUBindGroup {
    const device = ctx.device
    return device.createBindGroup({
      layout,
      entries: [
        { binding: 0, resource: { buffer } },
        { binding: 1, resource: book.createView({ dimension: '2d-array' }) },
        { binding: 2, resource: device.createSampler({ label: 'muzzle book', magFilter: 'linear', minFilter: 'linear', mipmapFilter: 'linear' }) },
        { binding: 3, resource: ctx.depthView },
      ],
    })
  }

  private ensure(ctx: EffectContext) {
    // A new device (the old one was lost) needs everything made again, the book included.
    if (this.gpu && this.gpu.device !== ctx.device) this.gpu = null
    const device = ctx.device
    const multisampled = ctx.depthSamples > 1
    const key = `${ctx.sampleCount}|${multisampled}`
    const bound = (layout: GPUBindGroupLayout, buffer: GPUBuffer, book: GPUTexture) => this.bound(ctx, layout, buffer, book)
    if (this.gpu && this.gpu.key === key) {
      if (this.gpu.targets !== ctx.targetsVersion) {
        this.gpu.group = bound(this.gpu.layout, this.gpu.buffer, this.gpu.book)
        this.gpu.targets = ctx.targetsVersion
      }
      return this.gpu
    }
    const buffer = this.gpu?.buffer ?? device.createBuffer({ label: 'muzzle flashes', size: this.data.byteLength, usage: GPUBufferUsage.STORAGE | GPUBufferUsage.COPY_DST })
    const book = this.gpu?.book ?? device.createTexture({
      label: 'muzzle book', size: [MUZZLE_BOOK_SIZE, MUZZLE_BOOK_SIZE, MUZZLE_LAYERS], format: 'rgba8unorm',
      usage: GPUTextureUsage.TEXTURE_BINDING | GPUTextureUsage.STORAGE_BINDING, mipLevelCount: Math.log2(MUZZLE_BOOK_SIZE) + 1,
    })
    const layout = device.createBindGroupLayout({
      label: 'muzzle flashes',
      entries: [
        { binding: 0, visibility: GPUShaderStage.VERTEX, buffer: { type: 'read-only-storage' } },
        { binding: 1, visibility: GPUShaderStage.FRAGMENT, texture: { viewDimension: '2d-array' } },
        { binding: 2, visibility: GPUShaderStage.FRAGMENT, sampler: {} },
        { binding: 3, visibility: GPUShaderStage.VERTEX | GPUShaderStage.FRAGMENT, texture: { sampleType: 'depth', multisampled } },
      ],
    })
    const module = device.createShaderModule({ label: 'muzzle flashes', code: muzzleDrawWgsl(multisampled) })
    const pipelineLayout = device.createPipelineLayout({ bindGroupLayouts: [ctx.sceneLayout, layout] })
    // Light is added; the picture's alpha, which the ink reads, is left as it was.
    const pipeline = (label: string, depthCompare: GPUCompareFunction) => device.createRenderPipeline({
      label,
      layout: pipelineLayout,
      vertex: { module, entryPoint: 'vs' },
      fragment: {
        module,
        entryPoint: 'fs',
        targets: [{ format: ctx.colorFormat, blend: { color: { srcFactor: 'one', dstFactor: 'one' }, alpha: { srcFactor: 'zero', dstFactor: 'one' } } }],
      },
      primitive: { topology: 'triangle-list' },
      depthStencil: { format: ctx.depthFormat, depthWriteEnabled: false, depthCompare },
      multisample: { count: ctx.sampleCount },
    })
    this.gpu = {
      device, buffer, book, baked: this.gpu?.baked ?? false, layout,
      cards: pipeline('muzzle cards', 'greater-equal'), glows: pipeline('muzzle glows', 'always'),
      group: bound(layout, buffer, book), key, targets: ctx.targetsVersion,
    }
    return this.gpu
  }
}
