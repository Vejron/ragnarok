import { FLIPBOOK_SIZE } from './flipbook.wgsl'
import {
  SMOKE_CARRY_WGSL, SMOKE_DRIFT_WGSL, SMOKE_FINE, SMOKE_GRID, SMOKE_LEAD, SMOKE_MARCH_WGSL, SMOKE_PUSH_WGSL, SMOKE_SEED_WGSL, SMOKE_SOLVES, SMOKE_SOLVE_WGSL,
  SMOKE_SPIN_WGSL, SMOKE_SPREAD_WGSL, SMOKE_STEPS, SMOKE_STIR_WGSL, SMOKE_WEIGH_WGSL,
} from './smokebake.wgsl'

/**
 * The making of the smoke's book (`Flipbook`): a box of air with a ball of hot smoke let go in it, moved
 * on as air moves. The heat lifts the smoke, it rolls over into a ring as it climbs and draws a tail up
 * under it, and it thins to wisps. Nothing of that is laid down by a formula: each cell of the box
 * carries its flow, its smoke and its heat, and a step carries them along the flow, lifts what is hot,
 * and then takes out of the flow whatever would squeeze the air (a pressure, solved for). The smoke
 * and heat are kept twice as finely as the flow, so that the smoke keeps its edges. The box climbs
 * with the cloud, so the cloud stays in the frame.
 *
 * Each call of `step` moves the air on by one frame of the book and writes that frame as the blast's
 * formula writes its own, so the book's finishing pass takes it from there.
 */
export class SmokeBake {
  /** The flow (two, a step reads one and writes the other), the smoke and heat (two), the spin, and the pressure (two). */
  private readonly textures: GPUTexture[]
  /** Where the smoke's weight lies, counted on the GPU and read there: the box follows it. */
  private readonly weight: GPUBuffer
  private readonly params: GPUBuffer
  private readonly data = new Float32Array(4)
  private readonly pipelines: Record<'seed' | 'stir' | 'weigh' | 'spin' | 'carry' | 'drift' | 'spread' | 'solve' | 'push' | 'march', GPUComputePipeline>
  private readonly groups: {
    seed: GPUBindGroup; stir: GPUBindGroup; weigh: GPUBindGroup; spin: GPUBindGroup; carry: [GPUBindGroup, GPUBindGroup]
    drift: [GPUBindGroup, GPUBindGroup]; spread: GPUBindGroup; solve: [GPUBindGroup, GPUBindGroup]; push: GPUBindGroup; march: GPUBindGroup
  }
  /** Calls of `step` so far. */
  private calls = 0

  /** `seen` and `moved` are what the book's finishing pass reads: a frame is written into the first layer of each, and the same seen from above into the second. */
  constructor(private readonly device: GPUDevice, seen: GPUTextureView, moved: GPUTextureView) {
    const usage = GPUTextureUsage.TEXTURE_BINDING | GPUTextureUsage.STORAGE_BINDING
    this.textures = ['flow', 'flow', 'stuff', 'stuff', 'spin', 'pressure', 'pressure'].map((name) => {
      const cells = name === 'stuff' ? SMOKE_FINE : SMOKE_GRID
      return device.createTexture({ label: `smoke bake ${name}`, size: [cells, cells, cells], dimension: '3d', format: 'rgba16float', usage })
    })
    const [flow0, flow1, stuff0, stuff1, spin, pressure0, pressure1] = this.textures.map((t) => t.createView())
    this.weight = device.createBuffer({ label: 'smoke bake weight', size: 16, usage: GPUBufferUsage.STORAGE | GPUBufferUsage.COPY_DST })
    this.params = device.createBuffer({ label: 'smoke bake', size: 16, usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST })
    const sampler = device.createSampler({ label: 'smoke bake', magFilter: 'linear', minFilter: 'linear' })
    const pipeline = (label: string, code: string, entryPoint: string) => device.createComputePipeline({
      label: `smoke bake ${label}`, layout: 'auto', compute: { module: device.createShaderModule({ label: `smoke bake ${label}`, code }), entryPoint },
    })
    this.pipelines = {
      seed: pipeline('seed', SMOKE_SEED_WGSL, 'seed'),
      stir: pipeline('stir', SMOKE_STIR_WGSL, 'stir'),
      weigh: pipeline('weigh', SMOKE_WEIGH_WGSL, 'weigh'),
      spin: pipeline('spin', SMOKE_SPIN_WGSL, 'spin'),
      carry: pipeline('carry', SMOKE_CARRY_WGSL, 'carry'),
      drift: pipeline('drift', SMOKE_DRIFT_WGSL, 'drift'),
      spread: pipeline('spread', SMOKE_SPREAD_WGSL, 'spread'),
      solve: pipeline('solve', SMOKE_SOLVE_WGSL, 'solve'),
      push: pipeline('push', SMOKE_PUSH_WGSL, 'push'),
      march: pipeline('march', SMOKE_MARCH_WGSL, 'march'),
    }
    const group = (of: GPUComputePipeline, ...resources: GPUBindingResource[]) => device.createBindGroup({
      layout: of.getBindGroupLayout(0), entries: resources.map((resource, binding) => ({ binding, resource })),
    })
    const params = { buffer: this.params }, weight = { buffer: this.weight }
    const p = this.pipelines
    // A step: the spin of the first flow; the first flow carried by itself into the second, and the
    // smoke by it into the other smoke; the second flow's spreading, the pressure solved for it, and the
    // flow pushed back into the first. So the flow is always in the first, and the smoke changes places each step.
    this.groups = {
      seed: group(p.seed, stuff0!),
      stir: group(p.stir, flow0!),
      weigh: group(p.weigh, stuff0!, sampler, weight),
      spin: group(p.spin, flow0!, spin!),
      carry: [
        group(p.carry, params, flow0!, stuff0!, spin!, sampler, flow1!, weight),
        group(p.carry, params, flow0!, stuff1!, spin!, sampler, flow1!, weight),
      ],
      drift: [
        group(p.drift, params, flow0!, stuff0!, sampler, stuff1!, weight),
        group(p.drift, params, flow0!, stuff1!, sampler, stuff0!, weight),
      ],
      spread: group(p.spread, flow1!, pressure0!, pressure1!),
      solve: [group(p.solve, pressure1!, pressure0!), group(p.solve, pressure0!, pressure1!)],
      push: group(p.push, flow1!, pressure0!, flow0!),
      march: group(p.march, params, stuff0!, flow0!, sampler, seen, moved, weight),
    }
  }

  /** Calls of `step` before the one that writes the book's first frame. */
  static readonly lead = SMOKE_LEAD

  /**
   * Moves the air on by a frame of the book. After the lead it writes the frame too, which is `progress`
   * of the way through the book (0 to 1), and `after` is then called with the pass still open, for the
   * book's finishing of it.
   */
  step(encoder: GPUCommandEncoder, progress: number, after: (pass: GPUComputePassEncoder) => void) {
    const leading = this.calls < SMOKE_LEAD
    this.data.set([leading ? 0 : progress, SMOKE_STEPS])
    this.device.queue.writeBuffer(this.params, 0, this.data)
    encoder.clearBuffer(this.weight)
    const pass = encoder.beginComputePass({ label: 'smoke bake' })
    const run = (pipeline: GPUComputePipeline, group: GPUBindGroup, cells = SMOKE_GRID / 4) => {
      pass.setPipeline(pipeline)
      pass.setBindGroup(0, group)
      pass.dispatchWorkgroups(cells, cells, cells)
    }
    const p = this.pipelines, g = this.groups
    if (this.calls === 0) {
      run(p.seed, g.seed, SMOKE_FINE / 4)
      run(p.stir, g.stir)
    }
    run(p.weigh, g.weigh)
    for (let step = 0; step < SMOKE_STEPS; step++) {
      run(p.spin, g.spin)
      run(p.carry, g.carry[step % 2]!)
      run(p.drift, g.drift[step % 2]!, SMOKE_FINE / 4)
      run(p.spread, g.spread)
      for (let round = 0; round < SMOKE_SOLVES; round++) run(p.solve, g.solve[round % 2]!)
      run(p.push, g.push)
    }
    if (!leading) {
      const across = Math.ceil(FLIPBOOK_SIZE / 8)
      pass.setPipeline(p.march)
      pass.setBindGroup(0, g.march)
      pass.dispatchWorkgroups(across, across, 2)
      after(pass)
    }
    pass.end()
    this.calls++
  }

  destroy() {
    for (const texture of this.textures) texture.destroy()
    this.weight.destroy()
    this.params.destroy()
  }
}
