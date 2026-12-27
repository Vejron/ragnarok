import { type Book, Effect, type EffectContext, Fog, Geometry, Material, Mesh, ParticleSystem, Scene } from '../../src'
import { BOOKS } from '../../src/fx/flipbook.wgsl'
import { orbit, setup } from '../common'
import { SKY } from '../shared/layout'

// The books of frames (`Flipbook`). `?sheet=colour` lays a book's frames out as they are drawn (fire over
// smoke), `?sheet=motion` their motion, `?sheet=facing` the way their surfaces face and `?sheet=parts`
// the four things a frame keeps. Without `sheet`, particles play it over a field: `?life=8` plays it
// slowly, to see the frames flow into each other, and `?night` puts the sun out. `&book=burst` (or
// `ball`, `fuel`, `fireAbove`, `smoke`, `smokeAbove`) says which book, `?radius=2` plays a small
// round's blast, and `?axis=x,y,z` lays the blast along that way.
const params = new URLSearchParams(location.search)
const sheet = params.get('sheet')
const book = (params.get('book') ?? 'ball') as Book
const pages = BOOKS.find((b) => b.name === book)!
const { canvas, renderer, camera } = await setup()
const scene = new Scene()
scene.background.setHex(sheet ? 0x20262c : SKY)
scene.toneMapping = 'neutral'

const SHEET_WGSL = /* wgsl */ `
@group(0) @binding(0) var colour: texture_2d_array<f32>;
@group(0) @binding(1) var motion: texture_2d_array<f32>;
@group(0) @binding(2) var reads: sampler;
@group(0) @binding(3) var<uniform> mode: vec4f;

struct Out {
  @builtin(position) clip: vec4f,
  @location(0) uv: vec2f,
}

@vertex
fn vs(@builtin(vertex_index) v: u32) -> Out {
  var out: Out;
  out.uv = vec2f(f32((v << 1u) & 2u), f32(v & 2u));
  out.clip = vec4f(out.uv * 2.0 - 1.0, 0.0, 1.0);
  return out;
}

@fragment
fn fs(in: Out) -> @location(0) vec4f {
  // Eight frames a row, the first at the top left, in a square in the middle of the view.
  let square = vec2f((in.uv.x - 0.5) * mode.y + 0.5, 1.0 - in.uv.y);
  if (square.x < 0.0 || square.x >= 1.0) {
    return vec4f(0.0, 0.0, 0.0, 1.0);
  }
  let cell = square * 8.0;
  let layer = i32(floor(cell.y)) * 8 + i32(floor(cell.x)) + i32(mode.z);
  if (layer >= i32(mode.z + mode.w)) {
    return vec4f(0.0, 0.0, 0.0, 1.0);
  }
  let uv = vec2f(fract(cell.x), 1.0 - fract(cell.y));
  let c = textureSampleLevel(colour, reads, uv, layer, 0.0);
  let m = textureSampleLevel(motion, reads, uv, layer, 0.0);
  let back = vec3f(0.05, 0.07, 0.09);
  if (mode.x == 1.0) {
    return vec4f(m.xy * 0.5 + 0.5, 0.5, 1.0);
  }
  if (mode.x == 2.0) {
    return vec4f((m.zw * 0.5 + 0.5) * c.a, c.a * 0.5, 1.0);
  }
  if (mode.x == 3.0) {
    // The fire's light, how open the surface is, its height and what it hides, a quarter of the frame each.
    let q = vec2i(floor(fract(cell) * 2.0));
    let v = textureSampleLevel(colour, reads, vec2f(fract(cell.x * 2.0), 1.0 - fract(cell.y * 2.0)), layer, 0.0);
    let pick = array<f32, 4>(v.r, v.g * v.a, v.b * v.a, v.a);
    return vec4f(vec3f(pick[q.y * 2 + q.x]), 1.0);
  }
  let facing = vec3f(m.zw, sqrt(max(1.0 - dot(m.zw, m.zw), 0.0)));
  let lit = (0.45 + 0.8 * clamp(dot(facing, normalize(vec3f(0.5, 0.7, 0.5))) * 0.5 + 0.5, 0.0, 1.0)) * mix(0.4, 1.0, c.g);
  let fire = vec3f(c.r * c.r, c.r * c.r * c.r * 0.7, c.r * c.r * c.r * c.r * c.r * 0.4) * 5.0;
  return vec4f(mix(back, vec3f(0.22) * lit, c.a) + fire, 1.0);
}
`

/** Every frame of the book, side by side over the whole view. */
class Sheet extends Effect {
  private gpu: { device: GPUDevice; pipeline: GPURenderPipeline; group: GPUBindGroup; buffer: GPUBuffer } | null = null

  constructor(private readonly mode: number, private readonly first: number, private readonly frames: number) {
    super()
  }

  prepare() {}

  draw(ctx: EffectContext, pass: GPURenderPassEncoder): number {
    if (this.gpu?.device !== ctx.device) {
      const device = ctx.device
      const module = device.createShaderModule({ label: 'flipbook sheet', code: SHEET_WGSL })
      const pipeline = device.createRenderPipeline({
        label: 'flipbook sheet',
        layout: 'auto',
        vertex: { module, entryPoint: 'vs' },
        fragment: { module, entryPoint: 'fs', targets: [{ format: ctx.colorFormat }] },
        depthStencil: { format: ctx.depthFormat, depthWriteEnabled: false, depthCompare: 'always' },
      })
      const buffer = device.createBuffer({ size: 16, usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST })
      const group = device.createBindGroup({
        layout: pipeline.getBindGroupLayout(0),
        entries: [
          { binding: 0, resource: ctx.flipbook.colour }, { binding: 1, resource: ctx.flipbook.motion },
          { binding: 2, resource: ctx.flipbook.sampler }, { binding: 3, resource: { buffer } },
        ],
      })
      this.gpu = { device, pipeline, group, buffer }
    }
    ctx.device.queue.writeBuffer(this.gpu.buffer, 0, new Float32Array([this.mode, canvas.width / canvas.height, this.first, this.frames]))
    pass.setPipeline(this.gpu.pipeline)
    pass.setBindGroup(0, this.gpu.group)
    pass.draw(3)
    return 1
  }
}

if (sheet) {
  scene.add(new Sheet(Math.max(0, ['colour', 'motion', 'facing', 'parts'].indexOf(sheet)), pages.first, pages.frames))
  camera.position.set(0, 0, 5)
  const frame = () => {
    renderer.render(scene, camera)
    requestAnimationFrame(frame)
  }
  requestAnimationFrame(frame)
} else {
  const night = params.has('night')
  scene.fog = new Fog(150, 600)
  scene.fog.color.setHex(night ? 0x05070a : SKY)
  if (night) scene.background.setHex(0x05070a)
  scene.hemisphere.sky.setHex(0xdff3ff)
  scene.hemisphere.ground.setHex(0x6b8f4e)
  scene.hemisphere.intensity = night ? 0.05 : 1
  scene.sun.intensity = night ? 0 : 2.4
  scene.sun.position.set(70, 80, 55)
  const ground = new Mesh(new Geometry({
    positions: new Float32Array([-80, 0, -80, 80, 0, -80, 80, 0, 80, -80, 0, 80]),
    indices: new Uint32Array([0, 2, 1, 0, 3, 2]),
  }), new Material({ color: 0x7fa65a }))
  ground.geometry.computeNormals()
  // A wall for the fire to meet, to see how it fades into what it touches.
  const wall = new Mesh(new Geometry({
    positions: new Float32Array([-2.5, 0, -7, -2.5, 6, -7, -2.5, 6, 7, -2.5, 0, 7]),
    indices: new Uint32Array([0, 1, 2, 0, 2, 3]),
  }), new Material({ color: 0x9a938a }))
  wall.geometry.computeNormals()
  scene.add(ground, wall)

  // Half the screen's size and a fixed order, as the game's pool for blasts is.
  const blasts = new ParticleSystem(512)
  blasts.halfResolution = true
  blasts.stableOrder = true
  scene.add(blasts)
  const life = Number(params.get('life') ?? 2)
  const still = params.get('at')
  const radius = Number(params.get('radius') ?? 5)
  const axis = (params.get('axis')?.split(',').map(Number) ?? [0, 1, 0]) as [number, number, number]

  /** A blast `radius` metres in reach on the ground at (x, z): the fire, and the smoke it leaves. */
  function blast(x: number, z: number, radius: number) {
    const rand = (low: number, high: number) => low + Math.random() * (high - low)
    for (let i = 0; i < 5; i++) {
      const heading = rand(0, Math.PI * 2)
      const out = i ? rand(0.2, 0.5) * radius : 0
      const big = i ? rand(0.9, 1.3) : 1.6
      blasts.spawn({
        position: [x + Math.cos(heading) * out, radius * rand(0.25, 0.4), z + Math.sin(heading) * out],
        velocity: [Math.cos(heading) * out * 0.8, rand(1, 2.5), Math.sin(heading) * out * 0.8],
        life: life * rand(0.8, 1.2),
        size: [radius * big * 0.9, radius * big * 1.5],
        color: 0x1a1a1a, colorEnd: 0x6a6a6a, glow: 9, alpha: 1, shape: 'book', book: pages.fire ? book : 'ball', axis,
        gravity: -0.8, drag: 1.5, spin: [-0.25, 0.25],
      })
    }
    for (let i = 0; i < 4; i++) {
      blasts.spawn({
        position: [x + rand(-1, 1) * radius / 5, radius * rand(0.3, 0.6), z + rand(-1, 1) * radius / 5],
        velocity: [rand(-0.8, 0.8), rand(2.5, 5) * Math.sqrt(radius / 5), rand(-0.8, 0.8)],
        life: life * rand(1.6, 2.4),
        size: [radius * 0.7, radius * rand(1.5, 2.1)],
        color: 0x55534f, colorEnd: 0xa8a6a2, alpha: 0.7, shape: 'book', book: book === 'smokeAbove' || book === 'fireAbove' ? 'smokeAbove' : 'smoke', axis: [0, 1, 0],
        gravity: -0.8, drag: 0.8, spin: [-0.2, 0.2], turbulence: 1,
      })
    }
    if (!night) return
    scene.lights.flash(x, radius * 0.5, z, { color: 0xffa04a, intensity: 6, radius: radius * 9, life: 0.7 })
  }

  const move = orbit(canvas, camera, 17, 5)
  let last = performance.now()
  let next = 0
  let frozen = false
  const frame = (now: number) => {
    let dt = Math.min(0.05, (now - last) / 1000)
    last = now
    const t = now / 1000
    if (still !== null) {
      // One blast, stopped `at` of the way through its life: something to hold still and look at.
      if (!frozen) {
        Math.random = (() => { let s = 7; return () => (s = (s * 16807) % 2147483647) / 2147483647 })()
        blast(0, 0, radius)
        dt = life * Number(still)
        frozen = true
      } else dt = 0
    } else if (t > next) {
      next = t + life * 1.3
      blast(0, 0, radius)
    }
    blasts.update(dt)
    scene.lights.update(dt)
    move(0)
    renderer.render(scene, camera)
    requestAnimationFrame(frame)
  }
  requestAnimationFrame(frame)
}
