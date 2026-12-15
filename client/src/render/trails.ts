import { Ribbons, type RibbonStyle } from '@ragnarok/engine'
import { WIND_SPEED } from './particles'
import { SHEATH, TRACERS, tracerOf, type TracerName } from './looks'
import { BOLT } from './rounds'

/**
 * The glow round a hot streak: a wide, faint ribbon in the colour the streak cools to, laid along with
 * it. It is what makes a tracer a soft line of light and not a hard-edged one.
 */
const sheath = (hot: RibbonStyle): RibbonStyle => ({
  ...hot,
  color: hot.colorEnd ?? hot.color,
  width: hot.width * SHEATH.width,
  trueWidth: hot.trueWidth === undefined ? undefined : hot.trueWidth * SHEATH.width,
  minPixels: hot.minPixels === undefined ? undefined : hot.minPixels * SHEATH.width,
  glow: (hot.glow ?? 1) * SHEATH.glow,
  soft: true,
})
/** A ribbon as `looks::tracers` lays it: whether a hot one has a sheath round it. */
type LaidStyle = RibbonStyle & { sheath?: boolean }
/** A list of ribbons with a sheath added for each additive one that wants one. */
const glowing = (styles: LaidStyle[]): RibbonStyle[] => [...styles, ...styles.filter((style) => style.blend === 'additive' && style.sheath).map(sheath)]

/** Each tracer's ribbons as they are laid (`crates/looks/src/tracers.rs`), sheaths and all. */
const LAID = new Map((Object.keys(TRACERS) as TracerName[]).map((name) => [TRACERS[name], glowing(TRACERS[name])]))

/** The ribbons a `PROJECTILE_*`, or an Ion's `BOLT`, leaves. */
function stylesFor(kind: number): RibbonStyle[] {
  return LAID.get(kind === BOLT ? TRACERS.bolt : tracerOf(kind))!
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
