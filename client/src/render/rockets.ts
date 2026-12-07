import { Group, Material, Mesh, boxGeometry, cylinderGeometry, sphereGeometry, Vector3, type Node } from '@ragnarok/engine'
import { toonMaterial } from './toon'
import { buildDisc, discBank, turned } from './disc'
import { ITEM_DISC_DRIVER, ITEM_DISC_PUTTER } from '@/sim/items'
import { BOLT } from './rounds'

/** `PROJECTILE_GRENADE`, `PROJECTILE_SHELL` and `PROJECTILE_CANNON` in codec.ts. */
const GRENADE = 1
const SHELL = 2
/** A mortar bomb, drawn as a shell. */
const MORTAR = 6
const CANNON = 3
const BULLET = 4
const BOMB = 5
/** `PROJECTILE_EGG`: a hen's egg. */
const EGG = 7
/** `PROJECTILE_FLARE`: a burning flare, under its parachute once it sinks. */
const FLARE = 8
/** `PROJECTILE_HE`: a high-explosive tank shell, drawn as the armour-piercing one. */
const HE = 9
/** `PROJECTILE_BALL`: a ship's gun's round shot. */
const ROUND_SHOT = 10
/** `PROJECTILE_GOLF_BALL`. */
const GOLF_BALL = 11
/** `PROJECTILE_CANNON_AP`: an autocannon's armour-piercing round, drawn as the high-explosive one. */
const CANNON_AP = 12
/** `PROJECTILE_ROTARY`: a Titan's rotary cannon's heavy round, drawn as big as a mortar bomb. */
const ROTARY = 13
/** `PROJECTILE_AMV_BOMB`: a mortar carrier's bomb, drawn as the field mortar's. */
const AMV_BOMB = 14
/** `PROJECTILE_DISC_DRIVER` and `PROJECTILE_DISC_PUTTER`: disc golf discs. */
const DISC_DRIVER = 15
const DISC_PUTTER = 16
/** `PROJECTILE_SMOKE`: a tank's smoke canister, tumbling as it flies and lying where it lands. */
const SMOKE = 17
/** `PROJECTILE_TORPEDO`: an Anvil's torpedo, a glowing charge. */
const TORPEDO = 18
const isDisc = (kind: number) => kind === DISC_DRIVER || kind === DISC_PUTTER

/**
 * How a slug (a tank shell, a mortar bomb or a cannon round) is sized: at `true` scale it is about the size
 * of the real round, at scale 1 it is the fat slug that can be followed a kilometre off. It is drawn as small
 * as it can be while still `pixels` long on screen, so it leaves the barrel at the barrel's size and grows
 * only as it draws away from the eye.
 */
interface SlugSize {
  /** The scale at which the slug is about the real round's size. */
  true: number
  /** The least length on screen, pixels. */
  pixels: number
  /** The slug's length at scale 1, metres. */
  length: number
}
/** A tank shell or a mortar bomb: 0.6 m across at scale 1, so a fifth of that is a 120 mm round. */
const SHELL_SIZE: SlugSize = { true: 0.2, pixels: 14, length: 2.4 }
/** An autocannon round: 0.3 m across at scale 1, drawn no smaller than a 45 mm round so it stays a slug. */
const CANNON_SIZE: SlugSize = { true: 0.15, pixels: 10, length: 1 }
/** How each slug kind is sized, by `PROJECTILE_*`. */
const SLUG_SIZES: Partial<Record<number, SlugSize>> = {
  [SHELL]: SHELL_SIZE,
  [HE]: SHELL_SIZE,
  [MORTAR]: SHELL_SIZE,
  [AMV_BOMB]: SHELL_SIZE,
  [ROTARY]: SHELL_SIZE,
  [CANNON]: CANNON_SIZE,
  [CANNON_AP]: CANNON_SIZE,
}

/** The scale a slug sized by `size` is drawn at, `distance` metres from the eye, with `pixelsPerRadian` on screen. */
export function slugScale(size: SlugSize, distance: number, pixelsPerRadian: number): number {
  const wanted = (size.pixels * distance) / (pixelsPerRadian * size.length)
  return Math.min(1, Math.max(size.true, wanted))
}

/** A disc is drawn a little over its real size, so it can be followed in the air and found in the grass. */
const DISC_SHOWN = 1.25
/** How fast a disc in the air spins, rad/s. */
const DISC_SPIN = 28
/** A disc's nose follows this share of its climb or its fall. */
const DISC_PITCH = 0.5

/** How a disc is drawn: which way it last flew, how far it is tilted into its turn, and when that was. */
interface DiscPose {
  heading: number
  bank: number
  at: number
}

/** The projectiles in flight: a glowing missile or a tank shell pointed along its velocity, or a tumbling grenade. Their trails are `ProjectileTrails`. */
export class Rockets {
  readonly root = new Group()
  private readonly body = cylinderGeometry(0.09, 0.09, 0.8, 8)
  private readonly material = new Material({ color: 0xff8a2a, lit: false, fog: false })
  /** A tank shell: a fat hot slug with a long trail, big enough to follow at 140 m/s over a distance. */
  private readonly slug = cylinderGeometry(0.3, 0.3, 2.4, 10)
  private readonly slugMaterial = new Material({ color: 0xffb020, lit: false, fog: false })
  /** An autocannon round: the same slug, a third the size. */
  private readonly smallSlug = cylinderGeometry(0.15, 0.15, 1, 8)
  /** A gun's round: a thin white-hot core; its streak is a ribbon (`trails.ts`). */
  private readonly bullet = cylinderGeometry(0.014, 0.014, 1.2, 5)
  private readonly bulletMaterial = new Material({ color: 0xfff6dc, lit: false, fog: false })
  /** An Ion's blaster bolt: a rod of green light a couple of metres long; its glow is a ribbon (`trails.ts`). */
  private readonly bolt = cylinderGeometry(0.07, 0.07, 2.2, 6)
  private readonly boltMaterial = new Material({ color: 0x9cff9c, lit: false, fog: false })
  private readonly ball = sphereGeometry(0.1, 10, 8)
  /** A plane's bomb: a dark finned body that noses over as it falls. */
  private readonly bomb = cylinderGeometry(0.075, 0.05, 0.6, 8)
  private readonly fins = boxGeometry(0.2, 0.1, 0.02)
  private readonly bombMaterial = toonMaterial({ color: 0x2b2b26 })
  private readonly ballMaterial = toonMaterial({ color: 0x4f5d2e })
  /** Round shot: a black iron ball, as big as the real thing would be hard to follow, a little bigger. */
  private readonly roundShot = sphereGeometry(0.16, 10, 8)
  private readonly ironMaterial = toonMaterial({ color: 0x1e1f20 })
  /** A golf ball, drawn a little over its real size so it can be found in the grass. */
  private readonly golfBall = sphereGeometry(0.07, 10, 8)
  private readonly golfMaterial = toonMaterial({ color: 0xfafaf6 })
  /** A hen's egg: a giant cream one (`HEN_EGG_RADIUS` across the middle), taller than it is wide, and rocking as it rolls. */
  private readonly egg = sphereGeometry(0.35, 12, 9)
  private readonly eggMaterial = toonMaterial({ color: 0xf6efdc })
  /** A flare: a white-hot core (its glow and light are the game's), and a pale canopy above it while it sinks. */
  private readonly flare = sphereGeometry(0.12, 8, 6)
  private readonly flareMaterial = new Material({ color: 0xfff6e0, lit: false, fog: false })
  private readonly canopy = cylinderGeometry(0.08, 0.7, 0.4, 10)
  private readonly canopyMaterial = toonMaterial({ color: 0xe8e4d8 })
  /** An Anvil's torpedo: a white-hot heart in a red-orange glow, drawn big enough to see coming. Its tail is a ribbon (`trails.ts`). */
  private readonly torpedo = sphereGeometry(0.22, 12, 9)
  private readonly torpedoMaterial = new Material({ color: 0xfff0e0, lit: false, fog: false })
  private readonly torpedoGlow = sphereGeometry(0.5, 12, 9)
  private readonly torpedoGlowMaterial = new Material({ color: 0xff5a28, lit: false, fog: false, opacity: 0.45 })
  /** A smoke canister: a short olive tin, drawn a little over its size so it can be followed. */
  private readonly canister = cylinderGeometry(0.09, 0.09, 0.3, 8)
  private readonly meshes = new Map<number, Node>()
  private readonly discs = new Map<number, DiscPose>()
  private readonly kinds = new Map<number, number>()
  private readonly up = new Vector3(0, 1, 0)

  /** Places projectile `id`, creating it on first sight. `velocity` only gives a rocket's or a shell's heading. */
  place(id: number, kind: number, position: readonly [number, number, number], velocity: readonly [number, number, number]) {
    let mesh = this.meshes.get(id)
    if (!mesh) {
      if (kind === GRENADE) mesh = new Mesh(this.ball, this.ballMaterial)
      else if (kind === SMOKE) mesh = new Mesh(this.canister, this.ballMaterial)
      else if (kind === ROUND_SHOT) mesh = new Mesh(this.roundShot, this.ironMaterial)
      else if (kind === GOLF_BALL) mesh = new Mesh(this.golfBall, this.golfMaterial)
      else if (isDisc(kind)) {
        // The disc spins inside a frame that follows its flight.
        mesh = new Group()
        mesh.add(buildDisc(kind === DISC_PUTTER ? ITEM_DISC_PUTTER : ITEM_DISC_DRIVER))
        mesh.scale.setScalar(DISC_SHOWN)
      }
      else if (kind === FLARE) {
        mesh = new Mesh(this.flare, this.flareMaterial)
        const canopy = new Mesh(this.canopy, this.canopyMaterial)
        canopy.position.y = 1.4
        canopy.visible = false
        mesh.add(canopy)
      } else if (kind === EGG) {
        mesh = new Mesh(this.egg, this.eggMaterial)
        mesh.scale.set(1, 1.3, 1)
      } else if (kind === BOMB) {
        mesh = new Mesh(this.bomb, this.bombMaterial)
        for (const turn of [0, Math.PI / 2]) {
          const fin = new Mesh(this.fins, this.bombMaterial)
          fin.position.y = -0.3
          fin.rotation.y = turn
          mesh.add(fin)
        }
      } else if (kind === BULLET) {
        mesh = new Mesh(this.bullet, this.bulletMaterial)
      } else if (kind === BOLT) {
        mesh = new Mesh(this.bolt, this.boltMaterial)
      } else if (kind === TORPEDO) {
        mesh = new Mesh(this.torpedo, this.torpedoMaterial)
        mesh.add(new Mesh(this.torpedoGlow, this.torpedoGlowMaterial))
      } else if (kind === CANNON || kind === CANNON_AP) {
        mesh = new Mesh(this.smallSlug, this.slugMaterial)
      } else if (kind === SHELL || kind === HE || kind === MORTAR || kind === AMV_BOMB || kind === ROTARY) {
        mesh = new Mesh(this.slug, this.slugMaterial)
      } else mesh = new Mesh(this.body, this.material)
      // A slug's first frame is at the muzzle: it starts at the round's own size, and `view` grows it.
      const slug = SLUG_SIZES[kind]
      if (slug) mesh.scale.setScalar(slug.true)
      this.meshes.set(id, mesh)
      this.kinds.set(id, kind)
      this.root.add(mesh)
    }
    mesh.position.set(...position)
    if (kind === GOLF_BALL) return
    if (isDisc(kind)) {
      this.fly(id, mesh, velocity)
      return
    }
    if (kind === GRENADE) {
      mesh.rotation.x += 0.25
      return
    }
    if (kind === SMOKE) {
      // It tumbles in the air and lies on its side where it lands.
      if (Math.hypot(...velocity) > 0.1) mesh.rotation.x += 0.3
      else mesh.rotation.set(Math.PI / 2, 0, 0)
      return
    }
    if (kind === FLARE) {
      // The canopy is open while it sinks, swaying a little, and gone once it lies on the ground.
      const canopy = mesh.children[0]!
      canopy.visible = velocity[1] < -0.5
      const t = performance.now() / 1000 + id
      mesh.rotation.set(Math.sin(t * 0.9) * 0.08, 0, Math.sin(t * 0.7) * 0.08)
      return
    }
    if (kind === EGG) {
      // It rocks as it rolls, faster the faster it goes, and stands on end when still.
      const speed = Math.hypot(...velocity)
      mesh.rotation.z = Math.sin(performance.now() / 90) * Math.min(0.5, speed * 0.08)
      return
    }
    const heading = new Vector3(...velocity)
    if (heading.lengthSq() > 1e-6) mesh.quaternion.setFromUnitVectors(this.up, heading.normalize())
  }

  /**
   * Sizes the slugs in flight for this frame's view: each as small as the real round, but never shorter on screen
   * than its `SlugSize.pixels`. `eye` is the camera's position, `fov` its vertical field of view in degrees and
   * `height` the view's height in pixels, so a scope's narrow view draws a distant shell smaller.
   */
  view(eye: { readonly x: number; readonly y: number; readonly z: number }, fov: number, height: number) {
    const pixelsPerRadian = height / (2 * Math.tan((fov * Math.PI) / 360))
    for (const [id, mesh] of this.meshes) {
      const size = SLUG_SIZES[this.kinds.get(id) ?? -1]
      if (!size) continue
      const distance = Math.hypot(mesh.position.x - eye.x, mesh.position.y - eye.y, mesh.position.z - eye.z)
      mesh.scale.setScalar(slugScale(size, distance, pixelsPerRadian))
    }
  }

  /**
   * Turns disc `id` as it flies along `velocity`: flat to its flight with its nose a little up or down
   * with it, tilted into the turn its flight is making (`discBank`), and spinning. Lying still it is flat.
   */
  private fly(id: number, mesh: Node, velocity: readonly [number, number, number]) {
    const now = performance.now() / 1000
    const [vx, vy, vz] = velocity
    const level = Math.hypot(vx, vz)
    const speed = Math.hypot(level, vy)
    const pose = this.discs.get(id) ?? { heading: Math.atan2(-vx, -vz), bank: 0, at: now }
    this.discs.set(id, pose)
    const dt = Math.min(0.1, Math.max(0, now - pose.at))
    pose.at = now
    if (level > 0.5 && dt > 0) {
      const heading = Math.atan2(-vx, -vz)
      pose.bank = discBank(pose.bank, turned(pose.heading, heading) / dt, speed, dt)
      pose.heading = heading
    } else if (dt > 0) pose.bank = discBank(pose.bank, 0, 0, dt)
    const pitch = speed > 0.5 ? Math.atan2(vy, level) * DISC_PITCH : 0
    // Yaw first, then the nose, then the tilt: a positive tilt drops the right side, the frame's +X.
    mesh.rotation.set(pitch, pose.heading, -pose.bank, 'YXZ')
    const disc = mesh.children[0]!
    if (speed > 0.5) disc.rotation.y -= DISC_SPIN * dt
  }

  remove(id: number) {
    const mesh = this.meshes.get(id)
    if (!mesh) return
    mesh.removeFromParent()
    this.meshes.delete(id)
    this.kinds.delete(id)
    this.discs.delete(id)
  }

  has(id: number) {
    return this.meshes.has(id)
  }

  /** The golf ball drawn nearest `at`, within `radius` metres, or null: the one a club struck there. */
  nearestGolfBall(at: Vector3, radius: number): number | null {
    let found: number | null = null
    let best = radius
    for (const [id, mesh] of this.meshes) {
      if (this.kinds.get(id) !== GOLF_BALL) continue
      const distance = mesh.position.distanceTo(at)
      if (distance < best) [found, best] = [id, distance]
    }
    return found
  }

  /** The disc golf disc drawn nearest `at`, within `radius` metres, or null. */
  nearestDisc(at: { readonly x: number; readonly y: number; readonly z: number }, radius: number): number | null {
    let found: number | null = null
    let best = radius
    for (const [id, mesh] of this.meshes) {
      if (!isDisc(this.kinds.get(id) ?? -1)) continue
      const distance = Math.hypot(mesh.position.x - at.x, mesh.position.y - at.y, mesh.position.z - at.z)
      if (distance < best) [found, best] = [id, distance]
    }
    return found
  }

  /** Every disc drawn: its id and where it is. */
  *discsDrawn(): IterableIterator<[number, { readonly x: number; readonly y: number; readonly z: number }]> {
    for (const [id, mesh] of this.meshes) if (isDisc(this.kinds.get(id) ?? -1)) yield [id, mesh.position]
  }

  /** The kind (`PROJECTILE_*`) projectile `id` is drawn as, or null when it is gone. */
  kindOf(id: number): number | null {
    return this.kinds.get(id) ?? null
  }

  /** Where projectile `id` is drawn, or null when it is gone. */
  position(id: number): { readonly x: number; readonly y: number; readonly z: number } | null {
    return this.meshes.get(id)?.position ?? null
  }

  dispose() {
    this.meshes.clear()
    this.kinds.clear()
    this.discs.clear()
    this.body.dispose()
    this.material.dispose()
    this.slug.dispose()
    this.slugMaterial.dispose()
    this.smallSlug.dispose()
    this.bullet.dispose()
    this.bulletMaterial.dispose()
    this.ball.dispose()
    this.roundShot.dispose()
    this.ironMaterial.dispose()
    this.golfBall.dispose()
    this.golfMaterial.dispose()
    this.ballMaterial.dispose()
    this.egg.dispose()
    this.eggMaterial.dispose()
    this.flare.dispose()
    this.flareMaterial.dispose()
    this.canopy.dispose()
    this.canopyMaterial.dispose()
    this.bomb.dispose()
    this.fins.dispose()
    this.bombMaterial.dispose()
    this.root.removeFromParent()
  }
}
