import { Color, FlashEffects, MuzzleFlashes } from '@ragnarok/engine'
import type { MuzzleProfile } from './gunfire'
import { tinted } from './groundlight'
import { dustCloud, halo, type ParticleSpec, type Particles } from './particles'
import { BLOOD, BOLT_GREEN, crowdShare } from './looks'

/** Anything with x, y and z: three's Vector3 or the engine's. */
type V = { x: number; y: number; z: number }
const sub = (a: V, b: V): V => ({ x: a.x - b.x, y: a.y - b.y, z: a.z - b.z })
const len = (a: V) => Math.hypot(a.x, a.y, a.z)
const add = (a: V, b: V, s = 1): V => ({ x: a.x + b.x * s, y: a.y + b.y * s, z: a.z + b.z * s })
const norm = (a: V): V => {
  const l = len(a) || 1
  return { x: a.x / l, y: a.y / l, z: a.z / l }
}
const spread = (): V => ({ x: Math.random() - 0.5, y: Math.random() - 0.5, z: Math.random() - 0.5 })
const rand = (low: number, high: number) => low + Math.random() * (high - low)
const pick = <T>(items: readonly T[]) => items[Math.floor(Math.random() * items.length)]!

/** Some number of a thing due at `rate` a second over `dt`, the fraction left to chance. */
const due = (rate: number, dt: number) => Math.floor(rate * dt + Math.random())
/** A level direction square to `d`, to throw things out of a gun's sides. */
const beside = (d: V): V => {
  const l = Math.hypot(d.x, d.z)
  return l > 1e-3 ? { x: d.z / l, y: 0, z: -d.x / l } : { x: 1, y: 0, z: 0 }
}

/** Further from the camera than this, metres, a shot is its flash alone; past `GUN_THIN` it has half its smoke and sparks. */
const GUN_RANGE = 200
const GUN_THIN = 80
/** Further than this, metres, a barrel's lingering smoke is not drawn. */
const WISP_RANGE = 120
/** A blast lifts dust off ground this near under the muzzle, metres. */
const DUST_HEIGHT = 4
/** Of several rounds between two frames, the smoke and sparks of at most this many are drawn. */
const MAX_SHOTS = 3

/** What a gun's shot needs of the world: where the camera and the ground are, and how much smoke there is already. */
export interface GunScene {
  camera: V
  groundAt(x: number, z: number): number
  smoke: { alive: number }
}
const SOOT = [0x161514, 0x0f0e0e, 0x1f1c1a] as const
const GRIT = [0xb8ad98, 0x9a948a, 0xa89f8c] as const
const SPARK = [0xffffff, 0xffe08a, 0xffa23a, 0xff6a1a] as const
/** A laser's beam, HDR so that it burns: the core white-hot, and the sheath round it a hard saturated red. */
const BEAM_CORE = new Color().set(7, 3.5, 2.6)
const BEAM_HOT = new Color().set(4, 0.16, 0.05)
const BEAM_HAZE = new Color().set(1.2, 0.02, 0.01)
const FLARE = new Color().set(2.5, 0.5, 0.3)
/** A rifle round's streak, HDR so that it burns white, and the glow round it. */
const TRACER_CORE = new Color().set(6, 5.2, 3.6)
const TRACER_HOT = new Color().set(3, 1.1, 0.25)
const TRACER_GLOW = new Color().set(1.6, 0.5, 0.1)
/** A backblast's fire, HDR so that it burns: the white-hot core and the orange of its tongue. */
const FLARE_CORE = new Color().set(6, 5, 3.4)
const FLARE_FIRE = new Color().set(4, 1.9, 0.6)
/**
 * A muzzle flash's light at its hottest, linear and far past white: the book's heat is turned to colour
 * by it, white-hot at the heart through yellow and orange to red at the rim (`MuzzleFlashes`).
 */
const FLASH_HEAT = [6, 4.5, 3.5] as const
/** The glow round a muzzle flash, linear: warmer than the flash's heart, as its rim is. */
const FLASH_GLOW = [1.5, 0.75, 0.28] as const
/** How long a flash lasts, seconds: so long, and so much more for each metre of its width. */
const FLASH_LIFE = [0.035, 0.015] as const
/** The share of shots whose flash is a weak one, as a gun's is now and then, and how weak. */
const WEAK_FLASHES = 0.2
const WEAK = 0.55
/** The fast grains' colours, white-hot to yellow, and the red they cool to. */
const GRAINS = [0xffffff, 0xfff0c0, 0xffd27a] as const
const GRAIN_COOL = 0xff5a14
/** A gun whose puffs of smoke swell this wide or wider, metres, blows every third of them as a billow from the blast's book. */
const BILLOW_PUFF = 3
/** How much wider than the puff it stands for a billow is drawn: the book's ball does not fill its square. */
const BILLOW_WIDER = 1.5

type Pool = Pick<Particles, 'spawn'>

/** The darkest a blast's ring over the ground gets by night, against its colour by day: the fire lights it. */
const RING_NIGHT = 0.08

/**
 * Short-lived shot effects in world space. A gun's flash at its muzzle is `MuzzleFlashes`, cards cut from
 * a baked book of flames. Other flashes, sparks, fire and smoke are particles, the same GPU
 * pools a vehicle's plume and a blast use: `glow` for light, `halo` for the glow round it, `smoke` for
 * what blocks it, `blast` for the billows of a big gun's smoke and `blood` for what comes out of a body. Spawning one writes a record and the GPU does the rest. Tracers, a laser's
 * beam, its lens flares and rings on the ground are records of `FlashEffects`, a formula of their age,
 * as a streak has no use for a particle's motion.
 */
export class Effects {
  readonly root: FlashEffects
  /** Guns' flashes at their muzzles. */
  readonly flashes = new MuzzleFlashes()
  /** The light on the ground against noon's (`Sky.tint`), which a blast's rings over the ground are dimmed by as they are born. */
  readonly light = new Color(1, 1, 1)
  private readonly smoke: Pool
  private readonly glow: Pool
  private readonly blood: Pool
  private readonly halo: Pool
  private readonly blast: Pool

  constructor(pools: { smoke: Pool; glow: Pool; blood: Pool; halo: Pool; blast: Pool }, capacity = 4096) {
    this.root = new FlashEffects(capacity)
    this.smoke = pools.smoke
    this.glow = pools.glow
    this.blood = pools.blood
    this.halo = pools.halo
    this.blast = pools.blast
  }

  /**
   * A gun going off at `muzzle` along `direction`, as its `gun` profile has it: the flash, a tongue of
   * flame along the bore, a bank of smoke blown out ahead that stalls, rolls and leans off downwind,
   * jets out of the sides of a muzzle brake, burning grains that arc away and bounce, and dust off the
   * ground under the blast. `fired` is how many rounds left since the last frame. Far off it is the
   * flash alone, and it thins when the air is already full of smoke. The shell is drawn in flight, the
   * light by whoever fires, and the barrel's smoke afterwards by `barrelSmoke`. `scoped` is a shot seen
   * down its own scope: no flash, which would fill the eye, and a third of the smoke, so the shooter
   * still sees where the round went.
   */
  gunfire(muzzle: V, direction: V, gun: MuzzleProfile, fired: number, scene: GunScene, scoped = false) {
    const d = norm(direction)
    this.muzzleFlare(muzzle, d, gun, scoped)
    const far = len(sub(muzzle, scene.camera))
    if (far > GUN_RANGE) return
    const alive = scene.smoke.alive
    const share = (scoped ? 0.3 : far > GUN_THIN ? 0.5 : 1) * crowdShare(alive) * Math.min(Math.max(fired, 1), MAX_SHOTS)
    const some = (count: number) => (count > 0 ? Math.max(1, Math.round(count * share)) : 0)
    // A big gun's bank is the stuff a blast's smoke is: every third puff of it is a billow from the blast's
    // book with no fire in it, which rolls, creases and tears into wisps among the puffs that fill the bank out.
    const billows = gun.puff >= BILLOW_PUFF
    let blown = 0
    const smoke = (at: V, velocity: readonly [number, number, number], life: number, size: number) => {
      const stuff = { position: at, velocity, life, color: pick(gun.tone), colorEnd: gun.tone[0], alpha: gun.alpha * rand(0.8, 1), gravity: -0.35, drag: 2.4, turbulence: 1.1, wind: 1 }
      if (billows && blown++ % 3 === 0) this.blast.spawn({ ...stuff, size: [size * 0.35 * BILLOW_WIDER, size * BILLOW_WIDER], spin: [-0.2, 0.2], shape: 'book', book: 'ball', glow: 0 })
      else this.smoke.spawn({ ...stuff, size: [size * 0.35, size], hold: true, spin: [-0.6, 0.6], shape: 'puff' })
    }
    for (let i = some(gun.flame * 1.5); i > 0; i--) {
      const v = add(d, spread(), 0.2)
      const speed = rand(6, 12)
      this.flame(add(muzzle, d, rand(0.2, gun.flame)), [v.x * speed, v.y * speed, v.z * speed], rand(0.15, 0.35), [gun.flash * 0.15, gun.flash * rand(0.35, 0.55)], pick([0xffc060, 0xff9a30, 0xffe090]))
    }
    // The smoke leaves already a third of its full width, the first of it blown furthest and fastest, and
    // all of it slows into a bank that swells where it stops.
    for (let i = some(gun.smoke); i > 0; i--) {
      const lead = Math.random()
      const v = add(d, spread(), 0.5)
      const speed = 3 + 11 * lead * lead
      smoke(add(add(muzzle, d, rand(0.2, 0.6) * gun.flame + lead), spread(), 0.4), [v.x * speed, v.y * speed + 0.4, v.z * speed], gun.hang * rand(0.6, 1), gun.puff * rand(0.7, 1.15))
    }
    const side = beside(d)
    for (const way of gun.brake > 0 ? [-1, 1] : []) {
      const port = add(add(muzzle, d, -0.25), side, way * 0.3)
      this.flame(port, [side.x * way * 9, 1, side.z * way * 9], rand(0.15, 0.25), [0.3, gun.flash * 0.3], 0xffc060)
      for (let i = some(gun.brake); i > 0; i--) {
        const speed = rand(4, 11)
        smoke(port, [side.x * way * speed + d.x * 1.5 + rand(-1, 1), rand(-0.6, 1.4), side.z * way * speed + d.z * 1.5 + rand(-1, 1)], gun.hang * rand(0.4, 0.7), gun.puff * rand(0.5, 0.75))
      }
    }
    // Burning grains of powder: most fast and hot in a narrow cone ahead, streaks of light gone in a
    // fifth of a second; a few slow ones that go on burning, arc down and bounce.
    for (let i = some(gun.sparks); i > 0; i--) {
      const v = norm(add(d, spread(), 0.25))
      const speed = rand(40, 90)
      this.glow.spawn({ position: add(muzzle, d, 0.05), velocity: [v.x * speed, v.y * speed, v.z * speed], life: rand(0.06, 0.2), size: [rand(0.004, 0.008), 0.003], color: pick(GRAINS), colorEnd: GRAIN_COOL, glow: 14, alpha: 1, gravity: 9.8, drag: 3, shape: 'spark' })
    }
    for (let i = some(gun.embers); i > 0; i--) {
      const v = norm(add(d, spread(), 0.8))
      const speed = rand(5, 15)
      this.glow.spawn({ position: add(muzzle, d, 0.05), velocity: [v.x * speed, v.y * speed + 1, v.z * speed], life: rand(0.5, 1.2), size: [0.01, 0.006], color: 0xffb04a, colorEnd: 0xff3a05, glow: 6, alpha: 1, gravity: 9.8, drag: 1.2, turbulence: 0.6, wind: 1, bounce: true, shape: 'spark' })
    }
    if (gun.dust > 0) {
      const under = add(muzzle, d, Math.min(2, gun.flame))
      const ground = scene.groundAt(under.x, under.z)
      const height = under.y - ground
      if (height < DUST_HEIGHT) dustCloud(this.smoke, { x: under.x, y: ground, z: under.z }, gun.dust * (1 - height / (DUST_HEIGHT * 1.5)), 1.4)
    }
  }

  /**
   * The flash of a shot at `muzzle` along `d`, sized by the gun's `flash`, `flame` and `star`: cards of
   * flame from the muzzle's book, seen from the side and down the bore, a new picture and roll each
   * shot and now and then a weak one, the jets out of a muzzle brake, and a glow round it all. Gone in a
   * few hundredths of a second, though always drawn for a frame. Down a scope it is the glow alone, and
   * faint, as the flash would fill the eye.
   */
  private muzzleFlare(muzzle: V, d: V, gun: MuzzleProfile, scoped: boolean) {
    // A gun that fires light has no flame: its glow alone.
    const light = gun.flame === 0 && gun.smoke === 0
    const bare = scoped || light
    const scale = rand(0.85, 1.15)
    const strength = Math.random() < WEAK_FLASHES ? WEAK : rand(0.85, 1.1)
    const glow = (scoped ? 0.15 : 1) * strength
    const [r, g, b] = FLASH_HEAT
    this.flashes.spawn({
      at: muzzle, direction: d,
      reach: bare ? 0 : Math.max(gun.flame * 1.6, gun.flash * 0.8) * scale,
      width: bare ? 0 : gun.flash * 0.25 * scale,
      star: bare ? 0 : gun.star * scale,
      brake: bare || gun.brake <= 0 ? 0 : gun.flash * 0.4 * scale,
      brakeAt: gun.flash * 0.05,
      glow: gun.flash * 0.7,
      color: new Color().set(r * strength, g * strength, b * strength),
      glowColor: new Color().set(FLASH_GLOW[0] * glow, FLASH_GLOW[1] * glow, FLASH_GLOW[2] * glow),
      life: FLASH_LIFE[0] + FLASH_LIFE[1] * gun.flash,
      variant: Math.floor(Math.random() * 4),
      roll: rand(0, Math.PI * 2),
    })
  }

  /**
   * A barrel that has fired, for the `dt` seconds just passed: smoke out of the muzzle at `muzzle` along
   * `direction`, pouring thick with a lick of flame while its `heat` is near 1 and thinning to a curl as
   * that runs down to 0. It is laid where the muzzle is now, so it follows a gun that turns.
   */
  barrelSmoke(muzzle: V, direction: V, heat: number, dt: number, gun: MuzzleProfile, scene: GunScene) {
    if (gun.wisps <= 0 || len(sub(muzzle, scene.camera)) > WISP_RANGE) return
    const d = norm(direction)
    for (let i = due(gun.wisps * (0.2 + 0.8 * heat * heat), dt); i > 0; i--) {
      const speed = rand(0.2, 0.6 + 2.5 * heat)
      this.smoke.spawn({
        position: add(muzzle, spread(), 0.12), velocity: [d.x * speed + rand(-0.2, 0.2), d.y * speed + rand(0.1, 0.5), d.z * speed + rand(-0.2, 0.2)],
        life: rand(1.6, 3), size: [gun.puff * 0.05, gun.puff * rand(0.25, 0.42)], color: pick(gun.tone), colorEnd: gun.tone[0], alpha: 0.3 + 0.4 * heat, hold: true,
        gravity: -0.5, drag: 1.4, turbulence: 0.9, wind: 1, spin: [-0.8, 0.8], shape: 'puff',
      })
    }
    if (heat > 0.85 && gun.flame > 0) {
      for (let i = due(12, dt); i > 0; i--) this.flame(muzzle, [d.x * 2, d.y * 2 + 1, d.z * 2], rand(0.15, 0.3), [0.15, gun.flash * 0.12], 0xff9a30)
    }
  }

  /** A rifle shot's round: a short streak flies from the muzzle to `to` and, when it ended on something, sparks there. The gun going off is `gunfire`. */
  tracer(from: V, to: V, hit: boolean) {
    const length = len(sub(to, from))
    if (length < 0.01) return
    const direction = norm(sub(to, from))
    // Thin, and a short segment on the move rather than a rod drawn the whole way: it reads as speed.
    const start = Math.min(1.5, length)
    const run = length - start
    if (run > 1) {
      const streak = Math.min(5, run)
      const life = Math.min(0.4, Math.max(0.05, run / 350))
      const at = add(from, direction, start + streak / 2)
      for (const [width, color] of [[0.2, TRACER_CORE], [0.55, TRACER_HOT]] as const) {
        this.root.spawn({ at, direction, along: run - streak, length: streak, size: 0.06 * width, life, color, bright: true, fade: 'late' })
      }
      // The glow round it: wide, faint and with no edge.
      this.root.spawn({ at, direction, along: run - streak, length: streak, size: 0.16, life, color: TRACER_GLOW, opacity: 0.4, bright: true, soft: true, fade: 'late' })
    }
    if (hit) this.sparks(to, 5, 0.9)
  }

  /** One frame of laser eyes charging at `eye`, `share` of the way: motes of light drawn in, a swelling glare, and arcs near the end. */
  laserCharge(eye: V, share: number, dt: number) {
    this.flash(eye, 0.6 + share * share * 3, 0.06, 0xff2a10, 3 + share * 2)
    this.flash(eye, 0.25 + share * share, 0.06, 0xfff0e0, 5, true)
    const motes = Math.round((30 + share * 150) * dt) + (Math.random() < 0.5 ? 1 : 0)
    for (let i = 0; i < motes; i++) {
      const direction = norm(spread())
      const reach = 1 + Math.random() * 2.5
      const life = 0.22 + Math.random() * 0.12
      this.root.spawn({ at: add(eye, direction, reach), direction: { x: -direction.x, y: -direction.y, z: -direction.z }, along: reach, length: 0.25 + share * 0.5, size: 0.025, life, color: i % 2 ? 0xffb060 : 0xff3a18, bright: true })
    }
    if (share > 0.6 && Math.random() < share * dt * 30) {
      const direction = norm(spread())
      this.root.spawn({ at: add(eye, direction, 0.45), direction, length: 0.9, size: 0.02, life: 0.05, color: 0xffe8d8, bright: true })
    }
  }

  /** The instant laser eyes light: a white-hot burst, a lens flare across the sky and a ball of sparks and smoke thrown off. */
  laserIgnite(eye: V) {
    this.flash(eye, 6, 0.35, 0xff3a18, 3)
    this.flash(eye, 2.4, 0.2, 0xffffff, 5, true)
    this.lensFlare(eye, 9, 0.3)
    for (let i = 0; i < 40; i++) {
      const direction = norm(spread())
      const speed = rand(8, 24)
      this.spark(eye, [direction.x * speed, direction.y * speed, direction.z * speed], rand(0.3, 0.65), rand(0.05, 0.09), i)
    }
    for (let i = 0; i < 5; i++) {
      const direction = norm(spread())
      this.drift(eye, [direction.x * 3, direction.y * 3 + 1, direction.z * 3], rand(1, 1.8), [0.3, rand(1.6, 2.4)], pick(SOOT), 0.4)
    }
  }

  /** One frame of a laser's beam from `from` to `to`: a white core in a red-hot sheath that throbs, with a flare in the eye and sparks along it. */
  laserBeam(from: V, to: V, dt: number) {
    const length = len(sub(to, from))
    if (length < 0.01) return
    const direction = norm(sub(to, from))
    const at = add(from, direction, length / 2)
    const throb = 1 + Math.sin(performance.now() / 22) * 0.18 + (Math.random() - 0.5) * 0.25
    const life = Math.max(0.04, dt * 1.6)
    this.root.spawn({ at, direction, length, size: 1.1 * throb, life, color: BEAM_HAZE, opacity: 0.3, bright: true, soft: true, fade: 'late' })
    this.root.spawn({ at, direction, length, size: 0.6 * throb, life, color: BEAM_HOT, opacity: 0.9, bright: true, soft: true, fade: 'late' })
    this.root.spawn({ at, direction, length, size: 0.22 * throb, life, color: BEAM_CORE, bright: true, soft: true, fade: 'late' })
    this.flash(from, 2.4 * throb, life, 0xff3010, 3)
    this.flash(from, 0.9 * throb, life, 0xffffff, 5, true)
    this.lensFlare(from, 4.5 * throb, life)
    if (Math.random() < dt * 40) {
      const spot = add(from, direction, Math.random() * Math.min(length, 80))
      this.spark(spot, [rand(-2, 2), rand(0, 3), rand(-2, 2)], rand(0.3, 0.5), 0.07, 2)
    }
  }

  /** Where a laser burns, every few hundredths of a second: a white-hot glare, a spray of molten metal, fire, and rising black smoke. */
  /** An Ion's blaster bolt leaving its muzzle: a green flash round a white-hot heart, and no smoke, for it fires light. */
  blasterFlash(muzzle: V, direction: V) {
    const d = norm(direction)
    this.flash(add(muzzle, d, 0.15), 0.5, 0.04, 0xffffff, 10, true)
    this.flash(add(muzzle, d, 0.3), 1.3, 0.07, BOLT_GREEN, 7)
  }

  /** An Ion's blaster bolt striking something: a green flash, a spray of green sparks and a wisp of smoke. */
  blasterStrike(at: V) {
    this.flash(at, 1.8, 0.1, BOLT_GREEN, 6)
    this.flash(at, 0.6, 0.06, 0xffffff, 8, true)
    for (let i = 0; i < 8; i++) {
      const v = spread()
      const speed = rand(4, 12)
      this.glow.spawn({ position: at, velocity: [v.x * speed, v.y * speed + 3, v.z * speed], life: rand(0.25, 0.6), size: [rand(0.05, 0.09), 0.02], color: 0xd8ffc8, colorEnd: BOLT_GREEN, glow: 6, stretch: 0.03, alpha: 1, gravity: 9.8, drag: 1.4, bounce: true })
    }
    this.drift(add(at, { x: 0, y: 1, z: 0 }, 0.2), [rand(-0.3, 0.3), rand(0.6, 1.2), rand(-0.3, 0.3)], rand(1.2, 2), [0.3, 1.1], pick(SOOT), 0.35)
  }

  laserBurn(at: V) {
    const above = add(at, { x: 0, y: 1, z: 0 }, 0.25)
    this.flash(above, 3.4, 0.16, 0xff4a18, 3)
    this.flash(above, 1.2, 0.1, 0xffffff, 5, true)
    this.lensFlare(above, 3.5, 0.1)
    this.sparks(above, 14, 2.2)
    for (let i = 0; i < 6; i++) {
      const heading = rand(0, Math.PI * 2)
      const out = rand(2, 7)
      this.glow.spawn({ position: above, velocity: [Math.cos(heading) * out, rand(4, 10), Math.sin(heading) * out], life: rand(0.8, 1.5), size: [rand(0.1, 0.18), 0.03], color: 0xffc060, colorEnd: 0xff3a05, glow: 6, stretch: 0.02, alpha: 1, gravity: 9.8, drag: 0.4, bounce: true })
    }
    for (let i = 0; i < 3; i++) this.flame(add(above, spread(), 0.8), [rand(-0.6, 0.6), rand(1.5, 3.5), rand(-0.6, 0.6)], rand(0.35, 0.6), [0.5, rand(1.4, 2)], i ? 0xff8a2a : 0xffc060)
    for (let i = 0; i < 6; i++) {
      this.smoke.spawn({
        position: add(above, spread(), 1.2),
        velocity: [rand(-0.6, 0.6), rand(2.2, 4.2), rand(-0.6, 0.6)],
        turbulence: 0.8,
        wind: 1,
        life: rand(3.2, 5.2),
        size: [rand(0.5, 0.8), rand(3.4, 5.4)],
        color: pick(SOOT),
        colorEnd: 0x55504a,
        alpha: 0.85,
        gravity: -0.9,
        drag: 0.55,
        spin: [-0.6, 0.6],
        shape: 'puff',
      })
    }
  }

  /** Heat coming off laser eyes that have just burnt. */
  laserSmoke(eye: V) {
    this.drift(add(eye, spread(), 0.2), [0, rand(1, 2), 0], rand(1, 1.6), [0.2, rand(1, 1.5)], 0x5a5656, 0.4)
  }

  /** A lens flare at `at`: a long level streak and a short upright one, `reach` metres out either way. */
  private lensFlare(at: V, reach: number, life: number) {
    for (const [direction, length, size] of [[{ x: 1, y: 0, z: 0 }, reach * 2, 0.09], [{ x: 0, y: 0, z: 1 }, reach * 2, 0.09], [{ x: 0, y: 1, z: 0 }, reach, 0.07]] as const) {
      this.root.spawn({ at, direction, length, size, life, color: FLARE, bright: true, soft: true })
    }
  }

  /**
   * Light `size` metres across at `at`, gone in `life` seconds and `glow` times over white, with its halo
   * round it. A white-hot `heart` inside a wider, coloured flash has none: the glow is the colour of the fire.
   */
  private flash(at: V, size: number, life: number, color: number, glow: number, heart = false) {
    this.glow.spawn({ position: at, velocity: [0, 0, 0], life, size: [size * 0.7, size], color, glow, alpha: 1, shape: 'glare' })
    if (!heart) halo(this.halo, at, size, life, color, glow)
  }

  /** A lick of fire: a hot puff that cools to a dark ember red. */
  private flame(at: V, velocity: readonly [number, number, number], life: number, size: [number, number], color: number) {
    this.smoke.spawn({ position: at, velocity, life, size, color, colorEnd: 0x4a1405, glow: 3, emissive: true, alpha: 0.9, gravity: -2.5, drag: 3, spin: [-2, 2], shape: 'puff' })
  }

  /** A puff that rises, swells and thins out, curling as it goes and leaning off with the wind. */
  private drift(at: V, velocity: readonly [number, number, number], life: number, size: [number, number], color: number, alpha: number, more?: Partial<ParticleSpec>) {
    this.smoke.spawn({ position: at, velocity, life, size, color, alpha, gravity: -0.6, drag: 1.2, turbulence: 0.6, wind: 1, spin: [-0.6, 0.6], shape: 'puff', ...more })
  }

  /**
   * One hot speck on an arc, a line of light blurred along its flight; `size` is how big a spark it
   * stands for (a few centimetres), of which the speck itself is an eighth. `i` picks its colour.
   */
  private spark(at: V, velocity: readonly [number, number, number], life: number, size: number, i: number) {
    this.glow.spawn({ position: at, velocity, life, size: [size * 0.125, size * 0.06], color: SPARK[i % SPARK.length]!, colorEnd: 0xff3a05, glow: 8, alpha: 1, gravity: 9.8, drag: 0.5, shape: 'spark' })
  }

  /** A flash and a spray of `count` bright specks thrown from `at`, drawn for `reach` of the usual reach. */
  private sparks(at: V, count: number, reach: number) {
    this.flash(at, 0.7, 0.08, 0xffffff, 8)
    for (let i = 0; i < count; i++) {
      const direction = norm({ x: Math.random() - 0.5, y: Math.random() * 0.9 + 0.1, z: Math.random() - 0.5 })
      const speed = rand(4, 8) * reach
      this.spark(at, [direction.x * speed, direction.y * speed, direction.z * speed], rand(0.18, 0.32), rand(0.04, 0.08), i)
    }
  }

  /**
   * A recoilless launcher's backblast out of its venturi at `vent`, along `direction`: a blinding flash,
   * a long cone of fire roaring back several metres, rolling fireballs in it that cool to embers, a
   * spray of burning grains and a bank of smoke left where it was.
   */
  backblast(vent: V, direction: V) {
    const d = norm(direction)
    this.flash(add(vent, d, 0.6), 2.6, 0.12, 0xfff0b8, 9, true)
    this.flash(add(vent, d, 1.8), 3.4, 0.2, 0xff9a3c, 6)
    // The cone: a wide tongue and a white-hot core down its middle, shooting out as they go.
    for (const [length, width, color, life] of [[4.5, 0.55, FLARE_FIRE, 0.12], [2.8, 0.22, FLARE_CORE, 0.08]] as const) {
      this.root.spawn({ at: add(vent, d, length / 2), direction: d, along: length * 0.4, length, size: width, life, color, bright: true, soft: true, fade: 'late' })
    }
    // Fireballs, the nearest small and fast, the furthest swelling as they slow.
    for (let i = 0; i < 14; i++) {
      const lead = Math.random()
      const jet = norm(add(d, spread(), 0.45))
      const speed = rand(8, 20) * (0.5 + lead)
      this.flame(add(vent, d, lead * 1.2), [jet.x * speed, jet.y * speed + 0.5, jet.z * speed], rand(0.2, 0.45), [rand(0.25, 0.4), rand(0.9, 1.6) * (0.6 + lead)], pick([0xffc060, 0xff9a30, 0xffe090, 0xff7a1a]))
    }
    for (let i = 0; i < 10; i++) {
      const jet = norm(add(d, spread(), 0.6))
      const speed = rand(7, 18)
      this.glow.spawn({ position: vent, velocity: [jet.x * speed, jet.y * speed, jet.z * speed], life: rand(0.12, 0.25), size: [rand(0.3, 0.55), 0.1], color: i % 2 ? 0xffb347 : 0xff7a1a, colorEnd: 0xff3a05, glow: 5, stretch: 0.02, alpha: 1, drag: 6 })
    }
    for (let i = 0; i < 8; i++) {
      const jet = norm(add(d, spread(), 0.7))
      const speed = rand(10, 24)
      this.spark(vent, [jet.x * speed, jet.y * speed + 1.5, jet.z * speed], rand(0.3, 0.7), rand(0.05, 0.09), i)
    }
    for (let i = 0; i < 5; i++) {
      const out = rand(1, 3.5)
      this.drift(add(add(vent, d, out), spread(), 0.5), [d.x * rand(1, 3), d.y * 2 + rand(0.4, 1), d.z * rand(1, 3)], rand(1.4, 2.4), [0.5, rand(1.8, 2.8)], pick([0x9a9895, 0x858380, 0x74726f]), 0.4, { hold: true, turbulence: 1 })
    }
  }

  /** One shotgun pellet landing: a few sparks and a small puff of grit. */
  pelletStrike(at: V) {
    this.sparks(at, 3, 0.7)
    this.drift(at, [rand(-0.4, 0.4), rand(0.4, 1), rand(-0.4, 0.4)], rand(0.4, 0.7), [0.15, rand(0.5, 0.8)], pick(GRIT), 0.4)
  }

  /** A round striking something: a spark and a puff. */
  strike(at: V) {
    this.flash(at, 1.2, 0.2, 0xffa21f, 6)
    this.drift(at, [rand(-0.5, 0.5), rand(0.4, 1.2), rand(-0.5, 0.5)], rand(0.5, 0.8), [0.2, rand(0.7, 1.1)], pick(GRIT), 0.4)
  }

  /**
   * Debris flung from where a round hit: red flecks off a body, sparks off a vehicle. A kill throws
   * more, harder.
   */
  impact(at: V, kind: 'body' | 'vehicle' | 'kill', away: V | null = null) {
    const count = kind === 'kill' ? 12 : 6
    for (let i = 0; i < count; i++) {
      let direction = norm({ x: Math.random() - 0.5, y: Math.random() * 0.8, z: Math.random() - 0.5 })
      if (away) direction = norm(add(direction, away, 0.8))
      const speed = (kind === 'kill' ? 7 : 4.5) * (0.5 + Math.random())
      const velocity = [direction.x * speed, direction.y * speed, direction.z * speed] as const
      if (kind === 'vehicle') {
        this.spark(at, velocity, rand(0.28, 0.48), rand(0.06, 0.1), i)
      } else {
        // Flecks 25 to 53 mm across, a kill's up to 74 mm: the largest drops there are, and still drops.
        const size = 0.035 * rand(0.7, 1.5) * (kind === 'kill' ? 1.4 : 1)
        this.blood.spawn({ position: at, velocity, life: rand(0.3, 0.5), size: [size, size * 0.8], color: BLOOD, alpha: 1, gravity: 9.8, drag: 0.5, stretch: 0.015, shape: 'drop' })
      }
    }
    this.flash(at, 0.6, 0.09, kind === 'vehicle' ? 0xffffff : 0xff6a50, 5)
  }

  /** A round striking a soldier at `at`, for the one who fired it: a pinpoint flash on the spot. */
  struck(at: V) {
    this.flash(at, 0.4, 0.08, 0xffffff, 8)
  }

  /**
   * A round going through armour at `at`, on a plate facing `outward`: a white-hot flash, molten
   * fragments blown back out of the hole and a wisp of smoke from it. `big` for a shell, which throws
   * more and further, against a bullet through a slit or a thin plate. `size` scales it all, for a
   * Titan's great plates.
   */
  pierce(at: V, outward: V, big: boolean, size = 1) {
    const out = norm(outward)
    const scale = (big ? 1 : 0.45) * size
    this.flash(at, 1.8 * scale, 0.1, 0xffffff, 10, true)
    this.flash(at, 1.4 * scale, 0.35, 0xff8a2a, 6)
    const count = Math.round((big ? 16 : 6) * Math.min(2, size))
    for (let i = 0; i < count; i++) {
      const direction = norm(add(out, spread(), 1.4))
      const speed = rand(6, 15) * scale
      this.spark(at, [direction.x * speed, direction.y * speed, direction.z * speed], rand(0.3, 0.65), rand(0.05, 0.1) * (big ? 1.3 : 1) * Math.sqrt(size), i)
    }
    this.drift(add(at, out, 0.15), [out.x, out.y + rand(0.6, 1.2), out.z], rand(1.3, 2), [0.3 * scale, rand(1.2, 1.8) * scale], 0x2c2a28, 0.5)
  }

  /**
   * Armour stopping a round at `at`, on a plate facing `outward`: sparks glancing off and a puff of grit.
   * `size` is 1 for a bullet; a shell's is larger, a shell's on a Titan larger still, with a flash of
   * fire and a gout of smoke off the plate.
   */
  deflect(at: V, outward: V, size = 1) {
    const out = norm(outward)
    this.flash(at, 0.5 * size, 0.07, 0xffffff, 8)
    if (size > 1.5) this.flash(at, 0.7 * size, 0.3, 0xff8a2a, 6)
    const count = Math.round(5 * Math.min(4, size))
    for (let i = 0; i < count; i++) {
      const direction = norm(add(out, spread(), 2))
      const speed = rand(5, 11) * Math.sqrt(size)
      this.spark(at, [direction.x * speed, direction.y * speed, direction.z * speed], rand(0.15, 0.27) * Math.sqrt(size), rand(0.03, 0.06) * Math.sqrt(size), i)
    }
    this.drift(at, [out.x * 0.6, out.y * 0.6 + 0.5, out.z * 0.6], rand(0.4, 0.6) * Math.sqrt(size), [0.12 * size, 0.7 * size], size > 1.5 ? 0x3a3734 : 0x9a948a, 0.4)
  }

  /** The white-hot flash of a blast at `at` with `fire` of a middling one's fire (`ExplosionProfile`); the fire, smoke and debris around it come from `explosion`. */
  burst(at: V, radius: number, fire = 1) {
    const wide = radius * Math.sqrt(fire)
    this.flash(at, wide * 1.7, 0.25, 0xff9a3c, 8)
    this.flash(at, wide * 1.1, 0.12, 0xfff0c0, 12, true)
  }

  /**
   * A pale ring racing out over the ground from a blast at `at` (already on the ground) to ~7 radii,
   * lying on the ground and what stands on it. By night it is dust in the fire's light and no more:
   * dimmed with the ground, though never under `RING_NIGHT` of its colour by day.
   */
  shockwave(at: V, radius: number) {
    this.root.spawn({ at, ring: true, life: 0.45 + radius * 0.04, size: radius * 0.3, grow: radius * 6, length: radius * 1.1, color: tinted(0xffe9c0, this.light, RING_NIGHT), opacity: 0.7, bright: true })
    // A fainter, slower echo of dust behind it.
    this.root.spawn({ at, ring: true, life: 0.8 + radius * 0.05, size: radius * 0.2, grow: radius * 4, length: radius * 1.6, color: tinted(0xcbbf9f, this.light, RING_NIGHT * 0.5), opacity: 0.35 })
  }

  /** A cloud of dust of about `size` metres across at `at`, swelling and rising as it thins. */
  dust(at: V, size: number) {
    dustCloud(this.smoke, at, size)
  }

  update(dt: number) {
    this.root.update(dt)
    this.flashes.update(dt)
  }

  dispose() {
    this.root.removeFromParent()
    this.flashes.removeFromParent()
  }
}
