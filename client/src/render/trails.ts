import { Ribbons, type RibbonStyle } from '@ragnarok/engine'
import { WIND_SPEED } from './particles'
import { DISC_DRIVER_COLOR, DISC_PUTTER_COLOR } from './disc'
import { BOLT_GREEN } from './effects'
import { BOLT } from './rounds'
import { PROJECTILE_AMV_BOMB, PROJECTILE_ROTARY, PROJECTILE_BALL, PROJECTILE_GOLF_BALL, PROJECTILE_BOMB, PROJECTILE_BULLET, PROJECTILE_CANNON, PROJECTILE_CANNON_AP, PROJECTILE_DISC_DRIVER, PROJECTILE_DISC_PUTTER, PROJECTILE_EGG, PROJECTILE_FLARE, PROJECTILE_GRENADE, PROJECTILE_HE, PROJECTILE_MORTAR, PROJECTILE_ROCKET, PROJECTILE_SHELL, PROJECTILE_SMOKE, PROJECTILE_TORPEDO } from '@/net/codec'

/** A hot streak's sheath is this many times as wide as the streak, and this share as bright along its middle. */
const SHEATH_WIDTH = 5
const SHEATH_GLOW = 0.12

/**
 * The glow round a hot streak: a wide, faint ribbon in the colour the streak cools to, laid along with
 * it. It is what makes a tracer a soft line of light and not a hard-edged one.
 */
const sheath = (hot: RibbonStyle): RibbonStyle => ({
  ...hot,
  color: hot.colorEnd ?? hot.color,
  width: hot.width * SHEATH_WIDTH,
  trueWidth: hot.trueWidth === undefined ? undefined : hot.trueWidth * SHEATH_WIDTH,
  minPixels: hot.minPixels === undefined ? undefined : hot.minPixels * SHEATH_WIDTH,
  glow: (hot.glow ?? 1) * SHEATH_GLOW,
  soft: true,
})
/** A list of ribbons with a sheath added for each additive one. */
const glowing = (styles: RibbonStyle[]): RibbonStyle[] => [...styles, ...styles.filter((style) => style.blend === 'additive').map(sheath)]

/** A white-hot core and a pale smoke line behind a rocket: the flame is short, the smoke hangs. */
const ROCKET = glowing([
  { color: 0xd8d8d2, colorEnd: 0x8a8a86, alpha: 0.5, life: 2.4, width: 0.45, taper: 4, step: 0.6, wander: 0.9, drift: 1 },
  { color: 0xfff4c8, colorEnd: 0xff5a10, glow: 6, alpha: 1, life: 0.3, width: 0.5, taper: 0.1, blend: 'additive', fog: false, step: 0.35 },
])
/**
 * A tank or mortar shell: a hot streak, and a wake of smoke that widens, kinks and drifts off where it hangs.
 * The streak is as wide as the round up close and widens only as it draws away from the eye, as the shell itself does.
 */
const SHELL = glowing([
  { color: 0x6a6a68, colorEnd: 0x9a9a96, alpha: 0.42, life: 3, width: 0.6, taper: 4, step: 1.5, wander: 1.1, drift: 1 },
  { color: 0xffd890, colorEnd: 0xff4a10, glow: 4, alpha: 1, life: 0.28, width: 0.55, trueWidth: 0.12, minPixels: 6, taper: 0.1, blend: 'additive', fog: false, step: 0.5 },
])
/** An autocannon's or a rotary cannon's round: a hot streak and a thin, short wisp behind it. */
const CANNON = glowing([
  { color: 0x7a7a78, colorEnd: 0xa4a4a0, alpha: 0.22, life: 0.9, width: 0.22, taper: 3, step: 2.5, wander: 0.4, drift: 1 },
  { color: 0xffe0a0, colorEnd: 0xff5a10, glow: 5, alpha: 1, life: 0.16, width: 0.24, trueWidth: 0.05, minPixels: 4, taper: 0.1, blend: 'additive', fog: false, step: 0.4 },
])
/** An Ion's blaster bolt: a short, thick streak, white-green at its heart and green round it, and no smoke. */
const BOLT_STREAK = glowing([
  { color: 0xd8ffd0, colorEnd: BOLT_GREEN, glow: 9, alpha: 1, life: 0.06, width: 0.22, trueWidth: 0.12, minPixels: 5, taper: 0.1, blend: 'additive', fog: false, step: 0.4 },
])
/** An Anvil's torpedo: a long red-orange tail of light that fades as it hangs, and no smoke. */
const TORPEDO = glowing([
  { color: 0xffd0a0, colorEnd: 0xff3a18, glow: 7, alpha: 1, life: 0.5, width: 0.7, taper: 0.2, blend: 'additive', fog: false, step: 0.4 },
])
const BULLET = glowing([
  { color: 0xfff6d0, colorEnd: 0xff8a20, glow: 7, alpha: 1, life: 0.1, width: 0.07, taper: 0.2, blend: 'additive', fog: false, step: 0.6 },
])
/** Round shot: no tracer, only a thin grey smudge of powder smoke behind the iron. */
const BALL: RibbonStyle[] = [{ color: 0x8a8a86, colorEnd: 0xb4b4ae, alpha: 0.28, life: 0.9, width: 0.3, taper: 2.5, step: 0.6, wander: 0.4, drift: 1 }]
const BOMB: RibbonStyle[] = [{ color: 0x707070, colorEnd: 0x9a9a9a, alpha: 0.25, life: 1.2, width: 0.15, taper: 3, step: 0.5 }]
/** A golf ball in flight: a faint white streak, to follow it against the sky. */
const GOLF: RibbonStyle[] = [{ color: 0xffffff, colorEnd: 0xe8ecef, alpha: 0.35, life: 0.6, width: 0.05, taper: 1.5, step: 0.5 }]
/** A disc golf disc in flight: a faint streak of its own colour, to follow its line through the trees. */
const DISC_DRIVER: RibbonStyle[] = [{ color: DISC_DRIVER_COLOR, colorEnd: 0xffd0a8, alpha: 0.4, life: 0.8, width: 0.06, taper: 1.5, step: 0.4 }]
const DISC_PUTTER: RibbonStyle[] = [{ color: DISC_PUTTER_COLOR, colorEnd: 0xb8d8f4, alpha: 0.4, life: 0.8, width: 0.06, taper: 1.5, step: 0.4 }]
const GRENADE: RibbonStyle[] = [{ color: 0x909090, colorEnd: 0xb0b0b0, alpha: 0.22, life: 0.7, width: 0.08, taper: 2, step: 0.4 }]
/** A smoke canister's arc: a white streak that hangs a moment, the screen's first smoke. */
const SMOKE: RibbonStyle[] = [{ color: 0xeceae4, colorEnd: 0xd0cec8, alpha: 0.45, life: 2.5, width: 0.25, taper: 2, step: 0.4, wander: 0.6, drift: 0.4 }]

/** A flare's climb: a hot streak and a pale smoke line that hangs where it went up. */
const FLARE = glowing([
  { color: 0xe6e2da, colorEnd: 0xa8a6a0, alpha: 0.4, life: 6, width: 0.35, taper: 3, step: 0.8, wander: 1.4, drift: 1 },
  { color: 0xfff2d0, colorEnd: 0xff7020, glow: 6, alpha: 1, life: 0.35, width: 0.3, taper: 0.1, blend: 'additive', fog: false, step: 0.4 },
])

function stylesFor(kind: number): RibbonStyle[] {
  if (kind === PROJECTILE_FLARE) return FLARE
  if (kind === PROJECTILE_SMOKE) return SMOKE
  if (kind === PROJECTILE_ROCKET) return ROCKET
  if (kind === PROJECTILE_TORPEDO) return TORPEDO
  if (kind === PROJECTILE_SHELL || kind === PROJECTILE_HE || kind === PROJECTILE_MORTAR || kind === PROJECTILE_AMV_BOMB) return SHELL
  if (kind === PROJECTILE_CANNON || kind === PROJECTILE_CANNON_AP || kind === PROJECTILE_ROTARY) return CANNON
  if (kind === PROJECTILE_BULLET) return BULLET
  if (kind === BOLT) return BOLT_STREAK
  if (kind === PROJECTILE_BOMB) return BOMB
  if (kind === PROJECTILE_BALL) return BALL
  if (kind === PROJECTILE_GOLF_BALL) return GOLF
  if (kind === PROJECTILE_DISC_DRIVER) return DISC_DRIVER
  if (kind === PROJECTILE_DISC_PUTTER) return DISC_PUTTER
  // A hen's egg leaves the grenade's faint wake.
  if (kind === PROJECTILE_GRENADE || kind === PROJECTILE_EGG) return GRENADE
  return ROCKET
}

/** Ribbon trails behind the projectiles in flight: exhaust, tracer fire and wakes, fading where they were laid. */
export class ProjectileTrails {
  readonly root = new Ribbons(8192)
  /** The kind each live projectile was last followed as, to end its ribbons with the right keys. */
  private readonly kinds = new Map<string, number>()

  /** Extends projectile `id`'s trail to its current position. `group` keeps rocket, bullet and machine gun round ids apart. */
  follow(group: 'r' | 'b' | 'm', id: number, kind: number, x: number, y: number, z: number) {
    const styles = stylesFor(kind)
    const key = `${group}${id}`
    this.kinds.set(key, kind)
    for (let i = 0; i < styles.length; i++) this.root.extend(`${key}:${i}`, x, y, z, styles[i]!)
  }

  /** The projectile is gone: its trails stay and fade. */
  end(group: 'r' | 'b' | 'm', id: number) {
    const key = `${group}${id}`
    const kind = this.kinds.get(key)
    if (kind === undefined) return
    this.kinds.delete(key)
    for (let i = 0; i < stylesFor(kind).length; i++) this.root.end(`${key}:${i}`)
  }

  /** Which way the wind blows, a unit `[x, z]`: the smoke of a trail drifts off along it. */
  blowing(direction: readonly [number, number]) {
    this.root.setWind(direction[0] * WIND_SPEED, 0, direction[1] * WIND_SPEED)
  }

  update(dt: number) {
    this.root.update(dt)
  }

  dispose() {
    this.root.removeFromParent()
  }
}
