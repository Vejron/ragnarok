import type { PointLights } from '@ragnarok/engine'
import type { Blips } from '@/blips'
import { LIVE_GRENADE } from '@/render/looks'
import { halo, type Particles } from '@/render/particles'
import type { Rockets } from '@/render/rockets'
import type { SmokeScreens } from '@/render/smokescreen'
import type { ProjectileTrails } from '@/render/trails'
import type { FxWorld } from '@/render/tyres'
import { PROJECTILE_BOMB, PROJECTILE_DISC_DRIVER, PROJECTILE_DISC_PUTTER, PROJECTILE_FLARE, PROJECTILE_GOLF_BALL, PROJECTILE_GRENADE, PROJECTILE_ROCKET, PROJECTILE_SMOKE, PROJECTILE_TORPEDO } from '@/net/codec'
import type { Vec3 } from '@/sim/motor'
import type { VehicleSounds } from '@/vehicleaudio'
import type { Presenter, Frame } from '../presenter'
import type { Sampled } from '../others'
import type { Entity } from '../units'

/** A burning flare's light: warm white, strong enough to light a field from where it hangs. */
const FLARE_LIGHT = 0xffe8c8
const FLARE_INTENSITY = 2
const FLARE_LIGHT_RADIUS = 120

export interface ProjectileWorld {
  models: Rockets
  trails: ProjectileTrails
  /** Sparks and halos. */
  glow: Particles
  /** The clouds of smoke canisters. */
  screens: SmokeScreens
  lights: PointLights
  fx: () => FxWorld
  blips: Blips
  /** Launches and the sound of things in flight. */
  sounds: Pick<VehicleSounds, 'launch' | 'projectile'>
  /** Where to draw shot `id`, which the picture has at `x`, `y`, `z`: one fired from the vehicle the player drives leaves its drawn barrel. */
  carry: (id: number, x: number, y: number, z: number) => ArrayLike<number>
  /** Forgets shot `id`, no longer drawn. */
  gone: (id: number) => void
}

/** How a projectile first seen is heard leaving: a rocket or a torpedo lighting, a bomb off its rack, a grenade thrown. */
const LAUNCHED: Partial<Record<number, 'rocket' | 'bomb' | 'grenade'>> = {
  [PROJECTILE_ROCKET]: 'rocket',
  [PROJECTILE_TORPEDO]: 'rocket',
  [PROJECTILE_BOMB]: 'bomb',
  [PROJECTILE_GRENADE]: 'grenade',
  [PROJECTILE_SMOKE]: 'grenade',
}

/**
 * Rockets, shells, bombs and flares in flight: the model, its ribbon trail (a rocket's flame and smoke),
 * a flare's light, a live grenade's blink, a smoke canister's cloud. When one is no longer listed it ends where it was last drawn; its burst is a shot
 * event of its own.
 */
export class Projectiles implements Presenter<Frame> {
  private readonly seen = new Set<number>()
  /** The live grenades: where each is and how it flies, m/s. */
  readonly grenades = new Map<number, { at: Vec3; velocity: Vec3 }>()

  constructor(private readonly world: ProjectileWorld) {}

  wants(entity: Entity) {
    return entity.projectile !== undefined && entity.place !== undefined && entity.velocity !== undefined
  }

  update(id: number, { entity }: Sampled, frame: Frame) {
    const at = entity.place!
    const carried = this.world.carry(id, at.x, at.y, at.z)
    const x = carried[0]!
    const y = carried[1]!
    const z = carried[2]!
    const { vx, vy, vz } = entity.velocity!
    const kind = entity.projectile!.kind
    // Nobody is named as a rocket's shooter: the map marks it as gunfire from where it was first seen.
    // A golf ball is no gunfire, and nor is a disc: a disc new in the air may be the one the player just threw.
    if (!this.seen.has(id)) {
      this.seen.add(id)
      if (kind === PROJECTILE_DISC_DRIVER || kind === PROJECTILE_DISC_PUTTER) this.world.blips.sawDisc(id, x, y, z, frame.now)
      else if (kind !== PROJECTILE_GOLF_BALL) this.world.blips.fired(0, x, z, frame.now)
      // A helicopter's rocket pods, a plane's bomb rack and a thrown grenade send no shot of their own:
      // a new one in the air is heard leaving.
      const launched = LAUNCHED[kind]
      if (launched) this.world.sounds.launch([x, y, z], launched)
    }
    this.world.sounds.projectile(id, kind, x, y, z, vx, vy, vz)
    this.world.models.place(id, kind, [x, y, z], [vx, vy, vz])
    this.world.trails.follow('r', id, kind, x, y, z)
    if (kind === PROJECTILE_FLARE) this.burnFlare(id, x, y, z, frame)
    if (kind === PROJECTILE_GRENADE) {
      this.grenades.set(id, { at: [x, y, z], velocity: [vx, vy, vz] })
      this.blink([x, y, z], frame)
    }
    if (kind === PROJECTILE_SMOKE) this.world.screens.smoke(id, [x, y, z], [vx, vy, vz], frame.now / 1000, frame.dt)
  }

  remove(id: number) {
    this.world.models.remove(id)
    this.world.trails.end('r', id)
    this.world.screens.end(id)
    this.seen.delete(id)
    this.grenades.delete(id)
    this.world.gone(id)
  }

  /** A live grenade at `at` while its light is lit: a red ball and its glow, which live two frames, as a flare's halo does. */
  private blink(at: Vec3, { now, dt }: Frame) {
    const { every, lit, color, glow, size } = LIVE_GRENADE
    if ((now / 1000) % every >= lit) return
    const life = Math.max(dt, 1 / 240) * 2
    this.world.glow.spawn({ position: at, velocity: [0, 0, 0], life, size: [size * 1.4, size * 1.4], color, alpha: 1, glow })
    halo(this.world.fx().halo, at, size, life, color, glow)
  }

  /**
   * A burning flare, drawn each frame it is listed: a halo, sparks dripping off it, and a strong,
   * gently flickering light on everything below. The halo lives two frames, so it looks the same at any frame rate.
   */
  private burnFlare(id: number, x: number, y: number, z: number, frame: Frame) {
    const { now, dt } = frame
    const glow = this.world.glow
    const flicker = 0.85 + 0.15 * Math.sin(now * 0.031 + id) * Math.sin(now * 0.0117 + id * 2.3)
    this.world.lights.hold(x, y, z, { color: FLARE_LIGHT, intensity: FLARE_INTENSITY * flicker, radius: FLARE_LIGHT_RADIUS })
    const life = Math.max(dt, 1 / 240) * 2
    glow.spawn({ position: [x, y, z], velocity: [0, 0, 0], life, size: [1.6 * flicker, 1.4], color: 0xfff2dc, alpha: 0.6, glow: 2 })
    glow.spawn({ position: [x, y, z], velocity: [0, 0, 0], life, size: [0.5, 0.45], color: 0xffffff, alpha: 1, glow: 4 })
    halo(this.world.fx().halo, [x, y, z], 1.6 * flicker, life, 0xfff2dc, 6)
    if (Math.random() < dt * 10) {
      glow.spawn({
        position: [x, y, z],
        velocity: [(Math.random() - 0.5) * 1.5, -0.5 - Math.random(), (Math.random() - 0.5) * 1.5],
        life: 0.6 + Math.random() * 0.6,
        size: [0.14, 0.04],
        color: 0xffc46a,
        alpha: 1,
        gravity: 6,
        drag: 0.5,
        glow: 3,
      })
    }
  }
}
