import {
  BOOKS, FIRE_BOOKS, FLIPBOOK_BAKE_BYTES, FLIPBOOK_FINISH_WGSL, FLIPBOOK_LAYERS, FLIPBOOK_MARCH_WGSL, FLIPBOOK_SIZE, FLIPBOOK_SMOKE_FRAMES, SWIRL_SIZE, flipbookShrinkWgsl, recipeRow, swirlTexels,
} from './flipbook.wgsl'
import { SmokeBake } from './smokebake'

/** Frames of a fire's book baked in one of the game's frames. The smoke's is baked a frame in each, as its air must be moved on from one to the next. */
const BATCH = 8

/** The fire's frames in the batches they are baked in, none of two books. */
const BATCHES = BOOKS.filter((book) => book.fire).flatMap(({ name, first, frames }) =>
  Array.from({ length: Math.ceil(frames / BATCH) }, (_, k) => ({ recipe: FIRE_BOOKS[name as keyof typeof FIRE_BOOKS].recipe, first, frames, base: first + k * BATCH, count: Math.min(BATCH, frames - k * BATCH) })))
/** The first layer of the smoke's book, seen from the side. The same smoke seen from above is the book after it. */
const SMOKE_FIRST = BOOKS.find((book) => book.name === 'smoke')!.first

/**
 * Blasts as books of pictures, for particles to play (`shape: 'book'`): balls of fire that swell, darken
 * to smoke and break up, each by a recipe of its own (`FIRE_BOOKS`), and the smoke that stands after
 * them, a cloud that rolls over as it rises and trails a tail, which is not a formula but hot smoke let
 * go in a box of air (`SmokeBake`). Fire and smoke are each there from the side and from above. Every
 * frame has its motion beside it, so that the frames flow into each other and are not cross-faded. They
 * are worked out on the GPU, a few frames with each frame drawn after the device is made, so nothing is
 * downloaded and the first frame does not wait for it. Until a frame is baked it is empty, and a
 * particle showing it shows nothing.
 */
export class Flipbook {
  /** One layer a frame: the fire's light, how open the surface is, its height toward the eye, what it hides. */
  readonly colour: GPUTextureView
  /** One layer a frame: the motion to the next frame, and the way the surface faces across the frame. */
  readonly motion: GPUTextureView
  /** Reads the book: smoothed between texels and between its sizes, and held at a frame's edge. */
  readonly sampler: GPUSampler
  /** The air's swirls (`swirlTexels`), which bend each particle's frames its own way. */
  readonly swirl: GPUTextureView
  /** Reads the swirls: smoothed between texels, and repeating. */
  readonly swirlSampler: GPUSampler
  private readonly textures: GPUTexture[]
  /** What the march writes and the finish reads, a batch of frames at a time; gone once the book is whole. */
  private scratch: GPUTexture[] | null
  private readonly data = new Uint32Array(FLIPBOOK_BAKE_BYTES / 4)
  private readonly recipe = new Float32Array(this.data.buffer, 32)
  private readonly buffer: GPUBuffer
  private readonly marchPipeline: GPUComputePipeline
  private readonly finishPipeline: GPUComputePipeline
  private readonly marchGroup: GPUBindGroup
  private readonly finishGroup: GPUBindGroup
  /** The air the smoke's book is made of; gone once the book is whole. */
  private smoke: SmokeBake | null
  /** Frames drawn in which the smoke's air has only been set moving, before its first frame is written. */
  private led = 0
  /** Batches of the fire's frames baked, and frames of the smoke's book. */
  private burnt = 0
  private smoked = 0
  /** The frames' smaller sizes are made, and the books are whole. */
  private shrunk = false

  constructor(private readonly device: GPUDevice) {
    const levels = Math.log2(FLIPBOOK_SIZE) + 1
    const usage = GPUTextureUsage.TEXTURE_BINDING | GPUTextureUsage.STORAGE_BINDING
    this.textures = (['rgba8unorm', 'rgba8snorm'] as const).map((format) => device.createTexture({
      label: `flipbook ${format}`, size: [FLIPBOOK_SIZE, FLIPBOOK_SIZE, FLIPBOOK_LAYERS], format, usage, mipLevelCount: levels,
    }))
    this.colour = this.textures[0]!.createView({ dimension: '2d-array' })
    this.motion = this.textures[1]!.createView({ dimension: '2d-array' })
    this.sampler = device.createSampler({ label: 'flipbook', magFilter: 'linear', minFilter: 'linear', mipmapFilter: 'linear' })
    const swirl = device.createTexture({
      label: 'flipbook swirl', size: [SWIRL_SIZE, SWIRL_SIZE], format: 'rgba8snorm', usage: GPUTextureUsage.TEXTURE_BINDING | GPUTextureUsage.COPY_DST,
    })
    device.queue.writeTexture({ texture: swirl }, swirlTexels(SWIRL_SIZE), { bytesPerRow: SWIRL_SIZE * 4 }, [SWIRL_SIZE, SWIRL_SIZE])
    this.swirl = swirl.createView()
    this.swirlSampler = device.createSampler({ label: 'flipbook swirl', magFilter: 'linear', minFilter: 'linear', addressModeU: 'repeat', addressModeV: 'repeat' })
    this.scratch = [0, 1].map(() => device.createTexture({
      label: 'flipbook scratch', size: [FLIPBOOK_SIZE, FLIPBOOK_SIZE, BATCH], format: 'rgba16float', usage,
    }))
    this.buffer = device.createBuffer({ label: 'flipbook bake', size: FLIPBOOK_BAKE_BYTES, usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST })
    const pipeline = (label: string, code: string, entryPoint: string) => device.createComputePipeline({
      label, layout: 'auto', compute: { module: device.createShaderModule({ label, code }), entryPoint },
    })
    this.marchPipeline = pipeline('flipbook march', FLIPBOOK_MARCH_WGSL, 'march')
    this.finishPipeline = pipeline('flipbook finish', FLIPBOOK_FINISH_WGSL, 'finish')
    const scratch = this.scratch.map((t) => t.createView({ dimension: '2d-array' }))
    const largest = this.textures.map((t) => t.createView({ dimension: '2d-array', baseMipLevel: 0, mipLevelCount: 1 }))
    this.marchGroup = device.createBindGroup({
      layout: this.marchPipeline.getBindGroupLayout(0),
      entries: [{ binding: 0, resource: { buffer: this.buffer } }, { binding: 1, resource: scratch[0]! }, { binding: 2, resource: scratch[1]! }],
    })
    this.finishGroup = device.createBindGroup({
      layout: this.finishPipeline.getBindGroupLayout(0),
      entries: [
        { binding: 0, resource: { buffer: this.buffer } }, { binding: 1, resource: scratch[0]! }, { binding: 2, resource: scratch[1]! },
        { binding: 3, resource: largest[0]! }, { binding: 4, resource: largest[1]! },
      ],
    })
    this.smoke = new SmokeBake(device, scratch[0]!, scratch[1]!)
  }

  /** True once every frame and its smaller sizes are baked. */
  get whole() {
    return this.shrunk
  }

  /** Bakes the next frames, if any are left: call it once for each frame drawn. */
  bake(encoder: GPUCommandEncoder) {
    if (this.shrunk) {
      // The frame that used the scratch and the smoke's air has been submitted by now.
      if (this.scratch) for (const texture of this.scratch) texture.destroy()
      this.scratch = null
      this.smoke?.destroy()
      this.smoke = null
      return
    }
    const device = this.device
    const groups = Math.ceil(FLIPBOOK_SIZE / 8)
    // The batch's frames as they are kept, from what a march has written of them.
    const finish = (pass: GPUComputePassEncoder, count: number) => {
      pass.setPipeline(this.finishPipeline)
      pass.setBindGroup(0, this.finishGroup)
      pass.dispatchWorkgroups(groups, groups, count)
    }
    const batch = BATCHES[this.burnt]
    if (!batch && this.smoked < FLIPBOOK_SMOKE_FRAMES) {
      // The smoke's books: its air is moved on, and after the lead a frame of each is written each time.
      if (this.led < SmokeBake.lead) {
        this.led++
        this.smoke!.step(encoder, 0, () => {})
        return
      }
      this.data.set([SMOKE_FIRST + this.smoked, 2, FLIPBOOK_SMOKE_FRAMES, FLIPBOOK_SIZE, SMOKE_FIRST, FLIPBOOK_SMOKE_FRAMES, 0, 0])
      device.queue.writeBuffer(this.buffer, 0, this.data)
      this.smoke!.step(encoder, this.smoked / (FLIPBOOK_SMOKE_FRAMES - 1), (pass) => finish(pass, 2))
      this.smoked++
      return
    }
    const pass = encoder.beginComputePass({ label: 'flipbook' })
    if (batch) {
      const { recipe, first, frames, base, count } = batch
      this.data.set([base, count, frames, FLIPBOOK_SIZE, first, 1, recipe.above ? 1 : 0, 0])
      this.recipe.set(recipeRow(recipe))
      device.queue.writeBuffer(this.buffer, 0, this.data)
      pass.setPipeline(this.marchPipeline)
      pass.setBindGroup(0, this.marchGroup)
      pass.dispatchWorkgroups(groups, groups, count)
      finish(pass, count)
      this.burnt++
    } else {
      // Every frame is in: each size is halved into the next, all the frames at once.
      this.textures.forEach((texture, i) => {
        const shrink = device.createComputePipeline({
          label: 'flipbook shrink', layout: 'auto',
          compute: { module: device.createShaderModule({ label: 'flipbook shrink', code: flipbookShrinkWgsl(i ? 'rgba8snorm' : 'rgba8unorm') }), entryPoint: 'shrink' },
        })
        pass.setPipeline(shrink)
        for (let level = 1; level < texture.mipLevelCount; level++) {
          const view = (mip: number) => texture.createView({ dimension: '2d-array', baseMipLevel: mip, mipLevelCount: 1 })
          pass.setBindGroup(0, device.createBindGroup({
            layout: shrink.getBindGroupLayout(0),
            entries: [{ binding: 0, resource: view(level - 1) }, { binding: 1, resource: view(level) }],
          }))
          const across = Math.ceil((FLIPBOOK_SIZE >> level) / 8)
          pass.dispatchWorkgroups(across, across, FLIPBOOK_LAYERS)
        }
      })
      this.shrunk = true
    }
    pass.end()
  }
}
