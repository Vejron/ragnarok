import { Color, ParticleSystem, type EmitSpec as EngineEmit, type ParticleSpec as EngineSpec } from '@ragnarok/engine'
import { tinted } from './groundlight'

/** How one particle moves and looks over its life. */
export interface ParticleSpec {
  position: { x: number; y: number; z: number } | readonly [number, number, number]
  velocity: readonly [number, number, number]
  /** Seconds. */
  life: number
  /** Diameter at birth and at death, metres. */
  size: [number, number]
  color: number
  /** Opacity at birth; it fades to nothing by the end. */
  alpha: number
  /** Keeps that opacity through the first half of its life and thins away over the second: smoke that hangs. */
  hold?: boolean
  /** Metres per second² pulling it down; negative floats it up. */
  gravity?: number
  /** Share of its speed lost per second. */
  drag?: number
  /** Bounces off the ground (a stone) instead of passing through it. */
  bounce?: boolean
  /** The colour it has cooled or aged to by the end of its life. */
  colorEnd?: number
  /** Radians per second it turns, or a [min, max] range. */
  spin?: number | readonly [number, number]
  /** Metres of extra length per m/s of speed, along its motion (sparks). */
  stretch?: number
  /** Multiplies the colour past 1, so it burns towards white. */
  glow?: number
  /** Fire rather than smoke: it is its own light, so neither the sun nor the night dims it. */
  emissive?: boolean
  /** Metres per second the air's churning carries it about, so that smoke rolls and curls. */
  turbulence?: number
  /** The share of the wind that carries it, 0 to 1. */
  wind?: number
  /**
   * `puff` gives smoke a billowy edge; `drop` is a bead of liquid that stays whole until it lands; `glare`
   * is light with no edge at all; `flipbook` plays the engine's book of a blast once over its life, fire
   * and then smoke: `glow` is how bright its fire burns and `color` the colour of its smoke; `smokebook`
   * plays the book of the smoke that stands after a blast, a cloud that rolls over and trails a tail.
   */
  shape?: 'round' | 'puff' | 'drop' | 'glare' | 'flipbook' | 'smokebook'
  /** Water: glows with the sun behind it and its drops glint (spray, mist). */
  scatter?: boolean
}

/** A burst: `count` particles from one spec, each rolled on the GPU from the ranges below. */
export interface EmitSpec extends Omit<ParticleSpec, 'life'> {
  count: number
  /** Seconds, or a [min, max] range. */
  life: number | readonly [number, number]
  /** Births scattered in a ball of this radius around `position`. */
  spread?: number
  /** Added velocity, uniform in ±this per axis. */
  jitter?: readonly [number, number, number]
  /** Added velocity in a random direction, at a speed up to this. */
  burst?: number
  /** Both sizes multiplied by a factor in this range. */
  scale?: readonly [number, number]
  /** Each particle's colour is a random mix between `color` and this. */
  color2?: number
}

/** The darkest a particle gets at night, against its colour by day, so smoke and dust stay readable. */
export const NIGHT_FLOOR = 0.05

/** A halo is this many times as wide as the light it is round, but reaches no more than `HALO_REACH` metres past it. */
const HALO_SPREAD = 4
const HALO_REACH = 3.5
/** A halo's brightness at its heart against that of its light. */
const HALO_STRENGTH = 0.16
/** A halo lasts this many times as long as its light, so that a flash dies away and does not blink. */
const HALO_LINGER = 1.6

/** How fast the wind carries smoke, m/s. Which way it blows is the game's wind (`sim/wind.ts`). */
export const WIND_SPEED = 1.2

/** The height field particles bounce on is sampled this far to a side of the camera, metres, at `CELL` spacing. */
const REACH = 128
const CELL = 2
const FIELD = (REACH * 2) / CELL
/** The field is resampled once the camera has moved this far from its centre, metres, or this often, seconds. */
const RESAMPLE_DISTANCE = 32
const RESAMPLE_SECONDS = 3

/**
 * A pool of soft round billboards in world space: tyre smoke, dust, gravel, spray and sparks. They are
 * simulated and drawn on the GPU (`ParticleSystem`): spawning one writes a 160-byte command, however
 * many are alive. When the pool is full new ones are dropped. The ground a bouncing particle lands on is
 * a height field sampled from `groundAt` around `focus`.
 */
export class Particles {
  readonly root: ParticleSystem
  readonly capacity: number
  /** Ground height under a point, for particles that bounce. */
  groundAt: (x: number, z: number) => number = () => 0
  /** The light on the ground against noon's (`Sky.tint`). Particles are not lit, so the plain ones are tinted by it as they are born. */
  readonly light = new Color()
  private readonly blend: 'alpha' | 'additive'
  /** When each live particle dies, by the clock below: a tally of what the GPU is holding, for budgets and tests. */
  private readonly deaths: number[] = []
  private clock = 0
  private bounces = false
  private field: Float32Array | null = null
  private fieldAt = { x: Infinity, z: Infinity, time: -Infinity }
  private focus = { x: 0, z: 0 }

  /** `stable` draws them in a fixed order, so big thick smoke does not shimmer (`ParticleSystem.stableOrder`). */
  constructor(capacity = 3000, additive = false, halfResolution = false, stable = false) {
    this.capacity = capacity
    this.blend = additive ? 'additive' : 'alpha'
    // The GPU pool is sized in blocks of 64.
    this.root = new ParticleSystem(Math.ceil(capacity / 64) * 64)
    // The particles are anywhere in the world, so there is no bounding sphere to cull by; effects draw after meshes.
    this.root.renderOrder = additive ? 3 : 2
    // Smoke is big soft overdraw; drawn at half the screen's size it costs a quarter and looks the same.
    this.root.halfResolution = halfResolution
    this.root.stableOrder = stable
  }

  /** How many particles are alive. */
  get alive() {
    this.reap()
    return this.deaths.length
  }

  spawn(spec: ParticleSpec) {
    // The tally only needs clearing of the dead when it looks full: reaping every spawn made each cost as much as there are alive.
    if (this.deaths.length >= this.capacity) this.reap()
    if (this.deaths.length >= this.capacity) return
    this.deaths.push(this.clock + spec.life)
    if (spec.bounce) this.bounces = true
    const dim = this.blend === 'alpha' && !spec.emissive ? (c: number) => tinted(c, this.light, NIGHT_FLOOR) : (c: number) => c
    const engine: EngineSpec = {
      position: spec.position,
      velocity: spec.velocity,
      life: spec.life,
      size: spec.size,
      color: dim(spec.color),
      alpha: spec.alpha,
      hold: spec.hold,
      gravity: spec.gravity,
      drag: spec.drag,
      bounce: spec.bounce,
      blend: this.blend,
      colorEnd: spec.colorEnd === undefined ? undefined : dim(spec.colorEnd),
      spin: spec.spin,
      stretch: spec.stretch,
      glow: spec.glow,
      emissive: spec.emissive,
      turbulence: spec.turbulence,
      wind: spec.wind,
      shape: spec.shape,
      scatter: spec.scatter,
    }
    this.root.spawn(engine)
  }

  /** `spec.count` particles in one command, their randomness rolled on the GPU: as many as fit in the pool. */
  emit(spec: EmitSpec) {
    if (this.deaths.length + spec.count > this.capacity) this.reap()
    const count = Math.min(spec.count, this.capacity - this.deaths.length)
    if (count <= 0) return
    const longest = typeof spec.life === 'number' ? spec.life : spec.life[1]
    for (let i = 0; i < count; i++) this.deaths.push(this.clock + longest)
    if (spec.bounce) this.bounces = true
    const dim = this.blend === 'alpha' && !spec.emissive ? (c: number) => tinted(c, this.light, NIGHT_FLOOR) : (c: number) => c
    const engine: EngineEmit = {
      ...spec,
      count,
      color: dim(spec.color),
      color2: spec.color2 === undefined ? undefined : dim(spec.color2),
      colorEnd: spec.colorEnd === undefined ? undefined : dim(spec.colorEnd),
      blend: this.blend,
    }
    this.root.emit(engine)
  }

  /** Which way the wind blows, a unit `[x, z]`: particles with a `wind` share are carried along it at `WIND_SPEED`. */
  blowing(direction: readonly [number, number]) {
    this.root.setWind(direction[0] * WIND_SPEED, 0, direction[1] * WIND_SPEED)
  }

  /** Where the camera is: the ground field for bouncing particles is kept around it. */
  follow(x: number, z: number) {
    this.focus.x = x
    this.focus.z = z
  }

  update(dt: number) {
    this.clock += dt
    this.root.update(dt)
    if (this.bounces) this.resample()
  }

  private reap() {
    // Deaths are not in order; a pool of a few thousand is cheap to filter when it is asked about.
    if (this.deaths.length === 0) return
    let kept = 0
    for (const death of this.deaths) if (death > this.clock) this.deaths[kept++] = death
    this.deaths.length = kept
  }

  private resample() {
    const moved = Math.hypot(this.focus.x - this.fieldAt.x, this.focus.z - this.fieldAt.z)
    if (moved < RESAMPLE_DISTANCE && this.clock - this.fieldAt.time < RESAMPLE_SECONDS) return
    const field = (this.field ??= new Float32Array(FIELD * FIELD))
    const x0 = Math.round((this.focus.x - REACH) / CELL) * CELL
    const z0 = Math.round((this.focus.z - REACH) / CELL) * CELL
    for (let row = 0; row < FIELD; row++) {
      for (let column = 0; column < FIELD; column++) field[row * FIELD + column] = this.groundAt(x0 + column * CELL, z0 + row * CELL) + 0.02
    }
    this.root.setGround(field, FIELD, FIELD, x0, z0, CELL)
    this.fieldAt = { x: this.focus.x, z: this.focus.z, time: this.clock }
  }

  dispose() {
    this.root.removeFromParent()
  }
}

/**
 * The glow round a light `size` metres across at `at`, of that `color` and `glow`, which is gone in
 * `life` seconds: a wide faint glare in `pool`, the additive pool drawn at half the screen's size. Each
 * bright thing brings its own, so the glow costs pixels only where something is burning.
 */
export function halo(pool: Pick<Particles, 'spawn'>, at: ParticleSpec['position'], size: number, life: number, color: number, glow: number) {
  const across = Math.min(size * HALO_SPREAD, size + HALO_REACH * 2)
  pool.spawn({ position: at, velocity: [0, 0, 0], life: life * HALO_LINGER, size: [across * 0.8, across], color, glow: glow * HALO_STRENGTH, alpha: 1, shape: 'glare' })
}

/** A lamp has its halo while it is nearer the eye than this, metres. */
export const LAMP_HALO_RANGE = 160
/** A lit lamp's colour, and how bright its halo's light counts as at full night. */
const LAMP_COLOR = 0xffe2b0
const LAMP_GLOW = 5

/**
 * The glow round a lamp `size` metres across at `at` that stays lit, `night` of the way to full night
 * (0 to 1): call it each frame the lamp is lit. Each frame's halo lives two frames of `dt` seconds,
 * so the lamp is as bright at any frame rate.
 */
export function lampHalo(pool: Pick<Particles, 'spawn'>, at: ParticleSpec['position'], size: number, night: number, dt: number) {
  halo(pool, at, size, Math.max(dt, 1 / 240) * 2, LAMP_COLOR, LAMP_GLOW * night)
}

/** A billow of dust about `size` metres across at `at`: soft, uneven puffs that swell, rise and thin out, not one round ball. */
export function dustCloud(smoke: Pick<Particles, 'spawn'>, at: { x: number; y: number; z: number }, size: number, linger = 1) {
  const rand = (min: number, max: number) => min + Math.random() * (max - min)
  // A lingering cloud is denser, lives longer and rolls out slower and lower.
  const count = Math.min(7 + Math.round(4 * (linger - 1)), 2 + Math.round(size * linger))
  const slow = 1 / Math.sqrt(linger)
  for (let i = 0; i < count; i++) {
    const r = size * 0.3
    smoke.spawn({
      position: [at.x + rand(-r, r), at.y + rand(0, r * 0.5), at.z + rand(-r, r)],
      velocity: [rand(-0.8, 0.8) * slow * 1.4, rand(0.3, 1.2) * slow, rand(-0.8, 0.8) * slow * 1.4],
      life: rand(1.6, 3) * linger,
      size: [size * 0.15, size * rand(0.35, 0.6)],
      color: i % 2 ? 0xb5a88c : 0xcbc2b0,
      colorEnd: 0x9a9080,
      alpha: 0.35,
      gravity: -0.15,
      drag: 1.4,
      turbulence: 0.5,
      wind: 1,
      spin: [-0.5, 0.5],
      shape: 'puff',
    })
  }
}
