import { Group, Mesh, type Material, type Node, Matrix4, Quaternion, Vector3 } from '@ragnarok/engine'
import { loadSurface, plainSurface } from './baked'
import { parseModel, parsePaintedModel, type Surface } from './models'
import { GLASSY, MATTE, PAINTED, litMaterial } from './lit'
import { PLANE_BOMB_PIVOT, PLANE_BOMBS, PLANE_REAR_LENGTH, KIND_PLANE } from '@/sim/consts'
import { ARMS_CUT } from '@/net/codec'
import type { Arms, Turret } from '@/entities/units'
import type { VehicleModel } from './car'
import { assetUrl } from '@/assets'
import { Cockpit, type CockpitView } from './cockpit'
import { coatsOf, followSpeed, lookOf, pick, propSpeed, slideBack, type Fold, type Gear, type Prop, type Slide } from './looks'

export const PLANE_MODEL_URL = assetUrl('models/plane.glb')

/** How far the control surfaces swing at full deflection, radians, and the turn rates that give it, rad/s. */
const SURFACE_THROW = 0.45
const PITCH_FULL = 1.0
const ROLL_FULL = 2.0
const YAW_FULL = 0.8
/** How quickly the surfaces follow the measured turn rates, per second. */
const SURFACE_EASE = 10
const GLASS_OPACITY = 0.45

/** What the Camel's surface is baked into: plain until it has loaded. */
export const PLANE_SURFACE = plainSurface()
let asset: Node | null = null

const fail = (name: string): never => {
  throw new Error(`an aeroplane's model has no ${name}`)
}

/**
 * Parses `plane.glb` (built by `tools/vehicles/build_plane.py`) for every `PlaneModel` to share. Its `airframe` is
 * painted from the model's picture, matt, over its baked surface.
 */
export async function parsePlaneModel(data: ArrayBuffer) {
  asset = await parsePictured(data, PLANE_SURFACE)
}

/** An aeroplane's `.glb` whose `airframe` is painted from its own picture, matt, over its baked `surface`; its glass see-through. */
export function parsePictured(data: ArrayBuffer, surface: Surface): Promise<Node> {
  return parsePaintedModel(
    data,
    (source) => planeGlass(source) ?? (source.map ? litMaterial({ color: source.color, name: source.name, map: source.map, ...MATTE }) : null),
    { merge: true, surface },
  )
}

/** An aeroplane's windscreen glass, see-through; nothing for its other materials. */
export function planeGlass(source: Material): Material | null {
  if (source.name !== 'glass') return null
  return litMaterial({ color: source.color, name: source.name, blend: 'alpha', opacity: GLASS_OPACITY, depthWrite: false, ...GLASSY })
}

/** An aeroplane's `.glb` as flat lit meshes, its windscreen glass see-through; `paint` is replaced per plane. */
export function parsePlaneAsset(data: ArrayBuffer): Node {
  return parseModel(data, planeGlass, { merge: true })
}

/**
 * Which aeroplane a `PlaneModel` draws: its parsed model, its kind, whose look (`looks.ts`) gives its paints and
 * its guns' slide, and where its bomb rack is in the hull frame.
 */
export interface PlaneLook {
  asset: Node | null
  kind: number
  bombPivot: readonly [number, number, number]
  /** How far ahead of their muzzles its forward guns cross its centre line, metres (`Aim::Converge`); left out for guns that point along the nose. */
  converge?: number
  /** How long its ring gun is from its pivot to its muzzle, metres; left out for the usual (`PLANE_REAR_LENGTH`). */
  ringLength?: number
  /** Which way its ring gun points until the server says, radians from the nose; left out for ahead. */
  ringRest?: number
  /** How many bombs it carries (`bomb_1` on, in the order they are let go last first); left out for the Camel's four. */
  bombs?: number
  /** Its guns fire green blaster bolts (`WEAPON_BLASTER`), not rounds: an Ion's or an Anvil's. */
  blasters?: boolean
}

export async function loadPlaneModel(url = PLANE_MODEL_URL) {
  const response = await fetch(url)
  if (!response.ok) throw new Error(`could not load ${url}: ${response.status}`)
  await parsePlaneModel(await response.arrayBuffer())
  void loadSurface('plane', PLANE_SURFACE)
}

/**
 * The Sopwith Camel: a pilot alone with two guns on the cowling and four small bombs under the belly. Any aeroplane
 * built with the same named parts is drawn by it too, with a gunner's ring behind if it has one (the seaplane,
 * `SeaplaneModel`; the Pe-2, `Pe2Model`). The propeller spins while seat 0 is taken and slows to a windmill on the blip
 * switch; the ring and its gun follow the snapshot's `Turret`; the control surfaces swing with how the plane is
 * turning, so everyone sees them work.
 */
export class PlaneModel implements VehicleModel {
  readonly root = new Group()
  /** The parts an aeroplane without one leaves out: an Ion has no propeller, control surfaces, ring gun or bombs. */
  private readonly props: Node[]
  private readonly guns: Node[]
  private readonly gunRests: number[]
  private readonly ring: Node | undefined
  private readonly ringGun: Node | undefined
  private readonly ringGunRest: number
  private readonly elevator: Node | undefined
  private readonly rudders: Node[]
  /** On the left and on the right: one, or a biplane's two. */
  private readonly ailerons: [Node[], Node[]]
  private readonly bombs: Node[]
  /** Its coat of paint, or null for one drawn in its model's own colours (the Camel, the Spitfire). */
  private readonly paint: Material | null
  /** How its propeller turns (`KindLook.prop`), or `null` for a kind drawn as a plane with none (the Ion, the Anvil). */
  private readonly propLook: Prop | null
  private propSpeed = 0
  private lastUpdate = performance.now()
  /** `performance.now()` of each forward gun's last round, and the ring gun's. */
  private readonly firedAt: number[]
  private ringFiredAt = -Infinity
  /** The orientation at the last update, to measure how fast it turns. */
  private readonly lastRotation = new Quaternion()
  private hasRotation = false
  /** How its wheels fold (`looks::gear`), for a model whose wheels do, and its parts that do so, in that order. */
  private readonly gear: Gear | null
  private readonly folds: Node[]
  /** How far its wheels are folded away, 0 down and 1 up. */
  private folded = 0
  /** How its ramp opens (`looks::gear`), for a model that has one, its parts that do so, in that order, and how far it is open. */
  private readonly ramp: Fold[]
  private readonly rampParts: Node[]
  private lowered = 0
  /** How high its middle is over the ground or the water, metres (`setHeight`). */
  private height = 0
  /** Smoothed turn rates in the plane's own frame, rad/s: + pitches up, + yaws left, + rolls right wing up. */
  readonly rates = new Vector3()
  /** Whoever sits at the ring, 0 for nobody. */
  gunner = 0
  /** Where its bombs leave the rack, in the hull frame. */
  readonly bombPivot: readonly [number, number, number]
  /** How far ahead of their muzzles its forward guns cross its centre line, metres, or null for guns along the nose. */
  readonly converge: number | null
  /** How long its ring gun is from its pivot to its muzzle, metres. */
  readonly ringLength: number
  private readonly ringRest: number
  /** Its guns, forward and ring, fire blaster bolts. */
  readonly blasters: boolean
  /** How its guns run back when they fire; null for one without any. */
  private readonly slide: Slide | null
  /** The pilot's cockpit, for a model that has one (the Ion's and the Anvil's). */
  readonly cockpit: Cockpit | null
  private readonly pivot = new Vector3()
  private readonly aim = new Vector3()
  private readonly matrix = new Matrix4()

  constructor(id: number, look: PlaneLook = { asset, kind: KIND_PLANE, bombPivot: PLANE_BOMB_PIVOT }) {
    if (!look.asset) throw new Error('the plane model must finish loading before planes are created')
    const model = look.asset.clone()
    this.root.add(model)
    this.bombPivot = look.bombPivot
    this.converge = look.converge ?? null
    this.ringLength = look.ringLength ?? PLANE_REAR_LENGTH
    this.ringRest = look.ringRest ?? 0
    this.blasters = look.blasters ?? false
    this.slide = lookOf(look.kind).slide
    this.propLook = lookOf(look.kind).prop
    const paint = lookOf(look.kind).paint ? litMaterial({ color: pick(coatsOf(look.kind), id), ...PAINTED }) : null
    this.paint = paint
    if (paint) {
      model.traverse((node) => {
        if (node instanceof Mesh && node.material.name === 'paint') node.material = paint
      })
    }
    const part = (name: string) => model.getObjectByName(name) ?? undefined
    const needed = (name: string) => part(name) ?? fail(name)
    // One propeller in the nose, or one on each side; and a rudder on its fin, or one on each of two.
    const found = (...names: string[]) => names.map(part).filter((node) => node !== undefined)
    this.props = found('prop', 'prop_L', 'prop_R')
    // Two forward guns; an Ion has two more (`gun_L2`, `gun_R2`), and they fire in that order. A transport has none.
    this.guns = found('gun_L', 'gun_R', 'gun_L2', 'gun_R2')
    this.firedAt = this.guns.map(() => -Infinity)
    this.gunRests = this.guns.map((gun) => gun.position.z)
    this.ring = part('turret')
    this.ringGun = part('gun')
    this.ringGunRest = this.ringGun?.position.z ?? 0
    this.elevator = part('elevator')
    this.rudders = found('rudder', 'rudder_L', 'rudder_R')
    this.ailerons = [found('aileron_L', 'aileron_L2'), found('aileron_R', 'aileron_R2')]
    this.bombs = found(...Array.from({ length: look.bombs ?? PLANE_BOMBS }, (_, k) => `bomb_${k + 1}`))
    this.cockpit = Cockpit.of(model)
    this.gear = lookOf(look.kind).gear
    this.folds = this.gear?.folds.map((fold) => needed(fold.node)) ?? []
    this.ramp = lookOf(look.kind).ramp
    this.rampParts = this.ramp.map((fold) => needed(fold.node))
  }

  /** How high its middle is over the ground or the water under it, metres: its wheels fold away well clear of it. */
  setHeight(height: number) {
    this.height = height
  }

  /** How far its ramp is open, 0 shut and 1 open. */
  setRamp(open: number) {
    this.lowered = open
  }

  /**
   * Places the plane and animates it. `turret` is the ring gun's angles in the hull frame; `arms` says
   * which bombs are still on the rack and whether the blip switch is in. `steer` is the front wheels'.
   */
  update(
    position: readonly [number, number, number],
    rotation: readonly [number, number, number, number],
    _steer: number,
    seats: readonly number[],
    turret?: Turret | null,
    arms?: Arms | null,
  ) {
    const now = performance.now()
    const dt = Math.min(0.1, (now - this.lastUpdate) / 1000)
    this.lastUpdate = now
    this.root.position.set(...position)
    this.root.quaternion.set(...rotation)
    this.measureRates(dt)

    // Its propellers turn while someone flies it and windmill with the blip switch in (`looks::spin`).
    const running = (seats[0] ?? 0) !== 0
    const cut = ((arms?.flags ?? 0) & ARMS_CUT) !== 0
    if (this.propLook) {
      const { up, down } = this.propLook
      this.propSpeed = followSpeed(this.propSpeed, propSpeed(this.propLook, running, cut, 0), up, down, dt)
      for (const prop of this.props) prop.rotation.z += this.propSpeed * dt
    }

    // The surfaces hang behind their hinges (+Z), so a + turn about X drops a trailing edge and one about Y
    // swings it right. Elevator up to pitch up, rudder to the side of the turn, and to roll the right wing
    // up its aileron goes down and the left one up.
    const ease = Math.min(1, SURFACE_EASE * dt)
    const throw_ = (rate: number, full: number) => Math.max(-1, Math.min(1, rate / full)) * SURFACE_THROW
    if (this.elevator) this.elevator.rotation.x += (-throw_(this.rates.x, PITCH_FULL) - this.elevator.rotation.x) * ease
    for (const rudder of this.rudders) rudder.rotation.y += (-throw_(this.rates.y, YAW_FULL) - rudder.rotation.y) * ease
    const roll = throw_(this.rates.z, ROLL_FULL)
    const [left, right] = this.ailerons
    for (const aileron of left) aileron.rotation.x += (-roll - aileron.rotation.x) * ease
    for (const aileron of right) aileron.rotation.x += (roll - aileron.rotation.x) * ease

    if (this.gear) this.fold(this.gear, dt)
    this.turn(this.ramp, this.rampParts, this.lowered)

    const bombs = arms?.bombs ?? this.bombs.length
    this.bombs.forEach((bomb, k) => (bomb.visible = k < bombs))

    if (this.ring) this.ring.rotation.y = turret?.yaw ?? this.ringRest
    const kick = (since: number) => (this.slide ? slideBack(this.slide, since) : 0)
    if (this.ringGun) {
      this.ringGun.rotation.x = turret?.pitch ?? 0
      this.ringGun.position.z = this.ringGunRest + kick((now - this.ringFiredAt) / 1000)
    }
    this.guns.forEach((gun, side) => (gun.position.z = this.gunRests[side]! + kick((now - this.firedAt[side]!) / 1000)))
    this.gunner = seats[1] ?? 0
  }

  /**
   * Shows the pilot's cockpit to the pilot looking out of it in first person, its stick leaning as the craft
   * turns and its lever and dials at `seen`, or hides it for `null`.
   */
  showCockpit(seen: Omit<CockpitView, 'stick'> | null) {
    if (!this.cockpit) return
    const lean = (rate: number, full: number) => Math.max(-1, Math.min(1, rate / full))
    this.cockpit.show(seen && { ...seen, stick: [lean(-this.rates.y, YAW_FULL), lean(-this.rates.x, PITCH_FULL)] })
  }

  /** Folds its wheels away well clear of the ground, and lets them down again for a landing. */
  private fold({ folds, over, seconds }: Gear, dt: number) {
    this.folded = followSpeed(this.folded, this.height > over ? 1 : 0, 1 / seconds, 1 / seconds, dt)
    this.turn(folds, this.folds, this.folded)
  }

  /** Turns `parts` as `folds` has them `share` of the way. */
  private turn(folds: readonly Fold[], parts: readonly Node[], share: number) {
    folds.forEach(({ axis, angle, from, to }, k) => {
      const turned = Math.max(0, Math.min(1, (share - from) / (to - from)))
      parts[k]!.quaternion.setFromAxisAngle(this.aim.set(...axis).normalize(), angle * turned)
    })
  }

  /** The turn rates from how the orientation changed since the last update, smoothed. */
  private measureRates(dt: number) {
    const now = this.root.quaternion
    if (this.hasRotation && dt > 1e-4) {
      // The change in the plane's own frame: last⁻¹ · now, as an axis and angle.
      const delta = this.lastRotation.clone().invert().multiply(new Quaternion(now.x, now.y, now.z, now.w))
      if (delta.w < 0) delta.set(-delta.x, -delta.y, -delta.z, -delta.w)
      const angle = 2 * Math.acos(Math.min(1, delta.w))
      const sin = Math.sqrt(Math.max(0, 1 - delta.w * delta.w))
      const measured = sin > 1e-6 ? new Vector3(delta.x, delta.y, delta.z).multiplyScalar(angle / sin / dt) : new Vector3()
      this.rates.lerp(measured, Math.min(1, dt * 8))
    }
    this.lastRotation.set(now.x, now.y, now.z, now.w)
    this.hasRotation = true
  }

  /** A forward gun fired round number `round`: the guns take turns, the left one (0) first. */
  recoil(round: number) {
    this.firedAt[round % this.guns.length] = performance.now()
  }

  /** The ring gun fired a round. */
  recoilRing() {
    this.ringFiredAt = performance.now()
  }

  /**
   * The forward gun that fires round number `round`, in world space as of the last `update`: its muzzle and the
   * unit direction it fires along.
   */
  forwardGun(round: number) {
    this.root.updateMatrixWorld(true)
    // One without any points along its nose.
    const gun = this.guns[round % this.guns.length] ?? this.root
    gun.getWorldPosition(this.pivot)
    if (this.converge === null) {
      this.aim.set(0, 0, -1).transformDirection(this.matrix.fromArray(this.root.matrixWorld))
    } else {
      // Toed in, as the server lays it, to where it crosses the centre line ahead.
      this.aim.copy(this.root.localToWorld(this.crossing(gun))).sub(this.pivot).normalize()
    }
    return { origin: this.pivot.clone(), direction: this.aim.clone() }
  }

  /** The point in the hull frame where forward gun `gun` crosses the centre line, `converge` metres ahead of its muzzle. */
  private crossing(gun: Node) {
    const at = this.root.worldToLocal(gun.getWorldPosition(new Vector3()))
    return at.set(0, 0, at.z - (this.converge ?? 0))
  }

  /**
   * Where in the world its forward guns point, as of the last `update`: where they cross, for guns that are
   * toed in, or else 150 m out along the nose from midway between the first two.
   */
  gunsPoint() {
    // Also brings the world matrices up to date.
    const { origin, direction } = this.forwardGun(0)
    if (this.converge !== null) return this.root.localToWorld(this.crossing(this.guns[0]!))
    return origin.lerp(this.forwardGun(1).origin, 0.5).addScaledVector(direction, 150)
  }

  /** The ring gun in world space as of the last `update`: its pivot and the unit aim direction. */
  barrel() {
    this.root.updateMatrixWorld(true)
    const gun = this.ringGun ?? this.root
    gun.getWorldPosition(this.pivot)
    this.aim.set(0, 0, -1).transformDirection(this.matrix.fromArray(gun.matrixWorld))
    return { origin: this.pivot.clone(), direction: this.aim.clone() }
  }

  /** Where the ring gun's rounds leave it in world space. */
  muzzle() {
    const { origin, direction } = this.barrel()
    return origin.addScaledVector(direction, this.ringLength)
  }

  /** Frees what this plane owns; the model's geometry and other materials are shared by every one. */
  dispose() {
    this.paint?.dispose()
    this.root.removeFromParent()
  }
}
