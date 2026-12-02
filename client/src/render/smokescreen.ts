import { SMOKE_BLOOM_TICKS, SMOKE_RADIUS, SMOKE_RISE, SMOKE_THIN_TICKS, SMOKE_TICKS, TICK_RATE } from '@/sim/consts'
import { Particles } from './particles'

/** Puffs the screens may hold between them: a few tanks' salvos at once. */
const POOL = 1536
/** Puffs a second a canister keeps its cloud stocked with at full size. */
const PUFFS = 4
/** Seconds a puff hangs. With `PUFFS`, about 35 stand in a cloud at once. */
const LIFE: readonly [number, number] = [7, 10]
/** A puff's width against the cloud's radius, at birth and at death. */
const BORN = 0.8
const GROWN = 1.4
/** How opaque a puff is: many overlap, so the thick of a cloud is solid and its edge thin. */
const ALPHA = 0.65
/** The smoke's colour, before the light of the hour tints it: a white with a little grey. */
const WHITE = 0xe2e0da
const GREY = 0xc6c4be
/** A canister in the air trails a thin wisp: puffs a second, and their width, metres. */
const WISP = 30
const WISP_SIZE = 0.6
/** A canister first seen at rest is one already smoking: its cloud is stocked at once with this many puffs. */
const STOCKED = 40

/**
 * A smoke canister's cloud `age` seconds after it was thrown: its radius, metres, and how high its
 * middle stands over the canister. It grows over `SMOKE_BLOOM_TICKS` and thins over the last
 * `SMOKE_THIN_TICKS` of `SMOKE_TICKS`. Mirrors `smoke_cloud` in the server's `bots/senses.rs`, so the
 * screen drawn is the one the bots cannot see through.
 */
export function smokeCloud(age: number): { radius: number; rise: number } {
  const grown = Math.min(1, Math.max(0, age) / (SMOKE_BLOOM_TICKS / TICK_RATE))
  const left = Math.min(1, Math.max(0, SMOKE_TICKS / TICK_RATE - age) / (SMOKE_THIN_TICKS / TICK_RATE))
  return { radius: SMOKE_RADIUS * Math.sqrt(grown) * left, rise: SMOKE_RISE * grown }
}

/** One canister as the screens know it: when it was first seen (seconds), and the share of a puff owed. */
interface Canister {
  born: number
  owed: number
}

/**
 * The clouds of the smoke canisters tanks throw (`PROJECTILE_SMOKE`): big, slow, white puffs kept
 * stocked within each cloud's ball while its canister is listed, in a pool of their own drawn at half
 * resolution, as all smoke is. A screen does not crowd the explosions' smoke out of theirs. When a
 * canister goes out its puffs live on and thin away.
 */
export class SmokeScreens {
  // Drawn in a fixed order: a screen is thick, overlapping puffs, which blended in a new order each frame shimmer.
  private readonly pool = new Particles(POOL, false, true, true)
  private readonly canisters = new Map<number, Canister>()

  get root() {
    return this.pool.root
  }

  /** The light on the ground against noon's (`Scene.groundLight`): the puffs are tinted by it as they are born. */
  get light() {
    return this.pool.light
  }

  /** Puffs alive. */
  get alive() {
    return this.pool.alive
  }

  /**
   * Canister `id` at `at`, moving at `velocity`, at `now` seconds: called each frame it is listed. In
   * the air it trails a wisp; at rest its cloud grows to its full size.
   */
  smoke(id: number, at: readonly [number, number, number], velocity: readonly [number, number, number], now: number, dt: number) {
    let canister = this.canisters.get(id)
    const resting = Math.hypot(...velocity) < 0.1
    if (!canister) {
      // A canister first seen lying still was thrown before it came in sight: count it as grown.
      const grown = resting ? SMOKE_BLOOM_TICKS / TICK_RATE : 0
      canister = { born: now - grown, owed: 0 }
      this.canisters.set(id, canister)
      if (resting) this.puff(at, now - canister.born, STOCKED)
    }
    if (!resting) {
      canister.owed += WISP * dt
      const count = Math.floor(canister.owed)
      canister.owed -= count
      if (count > 0) this.pool.emit({ count, position: at, velocity: [0, 0.3, 0], jitter: [0.2, 0.2, 0.2], life: [1.2, 2], size: [WISP_SIZE * 0.5, WISP_SIZE * 3], color: WHITE, alpha: 0.4, shape: 'puff', turbulence: 0.3 })
      return
    }
    canister.owed += PUFFS * dt
    const count = Math.floor(canister.owed)
    canister.owed -= count
    if (count > 0) this.puff(at, now - canister.born, count)
  }

  /** Canister `id` is gone: its cloud is left to thin away. */
  end(id: number) {
    this.canisters.delete(id)
  }

  update(eye: { x: number; z: number }, dt: number) {
    this.pool.follow(eye.x, eye.z)
    this.pool.update(dt)
  }

  dispose() {
    this.pool.dispose()
  }

  /** `count` puffs in the cloud of a canister at `at`, `age` seconds after it was thrown. */
  private puff(at: readonly [number, number, number], age: number, count: number) {
    const { radius, rise } = smokeCloud(age)
    if (radius <= 0.5) return
    this.pool.emit({
      count,
      position: [at[0], at[1] + rise, at[2]],
      spread: radius * 0.6,
      velocity: [0, 0.1, 0],
      jitter: [0.25, 0.1, 0.25],
      life: LIFE,
      size: [radius * BORN, radius * GROWN],
      color: WHITE,
      color2: GREY,
      colorEnd: GREY,
      alpha: ALPHA,
      hold: true,
      drag: 0.6,
      turbulence: 0.25,
      spin: [-0.06, 0.06],
      shape: 'puff',
    })
  }
}
