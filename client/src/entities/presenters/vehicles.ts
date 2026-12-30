import { Quaternion, Vector3 } from '@ragnarok/engine'
import type { Node, PointLights } from '@ragnarok/engine'
import { ARMS_CUT, DAMAGE_WHEELS, KIND_CARGO_PLANE, KIND_PE2, KIND_PLANE, KIND_SEAPLANE, KIND_SPITFIRE, KIND_TITAN, THRUST_LIFT } from '@/net/codec'
import type { Debris } from '@/render/debris'
import type { Effects } from '@/render/effects'
import type { Rounds } from '@/render/rounds'
import type { Rocking } from '@/render/rocking'
import { HenModel } from '@/render/hen'
import { PlaneModel } from '@/render/plane'
import { RotorModel } from '@/render/rotor'
import { FOOTFALL } from '@/render/looks'
import { VehicleFx, slamDust, stepDust, type FxWorld } from '@/render/tyres'
import { kindView } from '@/kinds'
import type { KindModels } from '@/kinds/models'
import { missileLaunch, tubeSmoke } from '@/render/launch'
import { HimarsModel, TUBE_SMOKES as HIMARS_TUBE_SMOKES } from '@/render/himars'
import { isMissile } from '@/sim/kinds'
import { splash } from '@/render/splash'
import { SubmarineModel, TUBE_SMOKES, type SubView } from '@/render/submarine'
import { TankModel } from '@/render/tank'
import { Bv206Model } from '@/render/bv206'
import { SkuaModel } from '@/render/skua'
import { TitanModel } from '@/render/titan'
import { WalkerModel } from '@/render/walker'
import { CarModel, type VehicleModel } from '@/render/car'
import type { DrivenPose } from '@/sim/driver'
import { rearOf, type CarAt } from '@/sim/rear'
import type { DoorsOpen } from '@/render/hungdoors'
import type { VehiclePose } from '@/sim/motor'
import { TITAN_SLAM_FULL, TITAN_SLAM_RADIUS, TITAN_SLAM_RADIUS_FULL, TITAN_SLAM_SPEED, vehicleMaxHp } from '@/sim/consts'
import { isRotorcraft, vehicleDef } from '@/sim/vehicles'
import { HEARD_AS, type VehicleSounds } from '@/vehicleaudio'
import { GROUND_INDEX } from '@/sim/groundsound'
import type { Frame, Presenter } from '../presenter'
import type { Sampled } from '../others'
import type { Arms, Entity, Pintle, Sub, Turret } from '../units'
import type { Others } from '@/sim/wasm/sim'
import type { Seating } from './seating'

/** How far round a Titan's sole is in the water, metres: about half its 6.4 by 8.2 m. */
const TITAN_SOLE = 3.5
/** How fast a Titan's foot comes down into the water, m/s, for the height of its splash. */
const TITAN_STOMP = 12
/** How hard a Skua's footfall is heard, and the clank of its fold beginning: as a landing at this many m/s. */
const SKUA_FOOTFALL = 5
const SKUA_FOLD_CLANK = 7
/** How far round a Skua's foot is in the water, metres. */
const SKUA_FOOT = 1.2
/** How far round a walker's foot and a hen's are in the water, metres. */
const WALKER_FOOT = 0.7
const HEN_FOOT = 0.4

/** How far from the camera a car's wheels are drawn riding their springs, metres; further off they hang at rest. */
const SPRUNG_REACH = 80
/** Where each wheel's spring holds it this frame, for the car being drawn: room for a tank's twelve road wheels. */
const HEIGHTS = new Float32Array(16)

/** Damage parts of a vehicle that is not hurt. */
const UNHURT: readonly number[] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
/** Doors all shut and on. */
const SHUT: DoorsOpen = { left: 0, right: 0, back: 0, gone: 0 }

/** A vehicle as drawn this frame: where (predicted, for the one the local player drives), and its parts. */
export interface Placed {
  kind: number
  x: number
  y: number
  z: number
  /** Heading of the nose, soldier convention. */
  yaw: number
  rotation: readonly [number, number, number, number]
  /** Where its rear car is, for one built of two. */
  rear?: CarAt | null
  steer: number
  /** The player in each seat, 0 for an empty one (`Seating`). */
  seats: readonly number[]
  /** A car of the traffic with its driver at the wheel: boarding it drags them out. */
  manned?: boolean
  turret: Turret | null
  /** The roof gun, on a tank with one. */
  pintle: Pintle | null
  arms: Arms | null
  /** A submarine's periscope and tubes. */
  sub: Sub | null
  hp: number
  /** `VehicleState::damage`'s parts; all 0 while unhurt. */
  damage: readonly number[]
  /** Its doors standing open and come off, by their index (`Doors`, VEHICLES.md#doors). */
  doors: DoorsOpen
  /** `THRUST_*` nozzles firing, as drawn: the driver's own at once, from their prediction. */
  jets: number
  /** Air, stamina or battery left, 0..1, if it has any. */
  air: number | null
  /** How hard its driver works the engine, -1..1 (`Steer.throttle`). */
  throttle: number
  /** How its tyres turn against the ground, -1..1 (`Steer.slip`): + its driven tyres spinning, - its wheels locked. */
  slip: number
}

/** The vehicle the local player drives, which is drawn where it is predicted. */
export interface Driven {
  id: number
  pose: DrivenPose
  /** Its `THRUST_*` nozzles, as predicted. */
  jets: number
  /** How hard its driver works the engine, -1..1, from their newest input. */
  throttle: number
  /**
   * The lift axis of their newest input: an aeroplane's throttle, full (+1), cruise or cut (-1); the Ion's climb
   * (+1) or sink (-1); a helicopter's collective, 0..1.
   */
  lift: number
}

/** Hangs the panels printed on a cockpit's dials and a car's speedometer, for the frame about to be drawn. */
export interface Instruments {
  /**
   * The dash of a `kind`'s cockpit, its hull at `at` turned by `turn`, going at `speed`, m/s, rising at
   * `climb`, m/s, `height` metres over what is under it, the lever it flies with at `power` (0..1).
   */
  dash(kind: number, at: readonly [number, number, number], turn: readonly [number, number, number, number], speed: number, climb: number, height: number, power: number): void
  /** A car's speedometer, its needle turning at `pivot` in the car's frame, the car at `at` turned by `turn` and going at `speed`, m/s. */
  speedo(pivot: readonly [number, number, number], at: readonly [number, number, number], turn: readonly [number, number, number, number], speed: number): void
}

/** What vehicles are drawn into, and the local player's part in them. */
export interface VehicleWorld {
  root: Node
  /** The kinds' models as they come (`KindModels`). Without it, every one is here already. */
  models?: Pick<KindModels, 'ready' | 'want'>
  sounds: VehicleSounds
  effects: Effects
  /** Machine gun rounds in flight. */
  rounds: Rounds
  debris: Debris
  lights: PointLights
  fx: () => FxWorld
  /** Everyone else as last sampled, in the WASM (`OthersView.wasm`): where a Titan's limbs are read from. Without it a Titan hangs them. */
  others?: () => Others
  /**
   * Writes into `out` where each wheel's spring holds its centre on a vehicle of `kind` at `position`,
   * turned by `rotation`: its height in the vehicle's frame, metres, one for each wheel whose hub is
   * at `(x, z)` in `hubs` (`Motor.wheelHeights`). Without it, wheels stay where the model has them.
   */
  wheelHeights?: (kind: number, position: readonly [number, number, number], rotation: readonly [number, number, number, number], hubs: Float32Array, out: Float32Array) => void
  /**
   * How far below `(x, y, z)` the static world is (ground, a roof), straight down, metres: Infinity
   * when it is further than a Skua's legs could ever reach (`Motor.dropBelow`). Without it, the
   * ground's height is used, under any building.
   */
  dropBelow?: (x: number, y: number, z: number) => number
  /** The vehicle the local player drives this frame, if any. */
  driven: () => Driven | null
  /** The vehicle the local player sits in, if any. */
  seated: () => number | null
  /** The vehicle whose pilot's seat the local player looks out of in first person, if any: its cockpit is drawn. */
  piloting?: () => number | null
  /** Hangs the instruments' panels (`client_core::instruments`) for this frame: without it, none are drawn. */
  instruments?: Instruments
  /** Puts the ears where the camera is, before the engines are heard. */
  listen: () => void
  /** The local player's gun went off. */
  ownShot: () => void
  /** Something heavy came down at `at`: shakes the view by up to `strength`, the less the further off, out to `reach` metres. */
  shake?: (at: readonly [number, number, number], reach: number, strength: number) => void
  /** Vehicles rocking from the rounds that strike them, as drawn. */
  flinch?: Rocking
}

/**
 * Every vehicle: its model at its pose, its tyres' marks, smoke and spray, its engine's sound, and the
 * steps of anything that walks. What it carries is drawn by the presenters for those components
 * (`guns.ts`, `wear.ts`, `smoke.ts`, `jets.ts`), which run after this one and find the model and its
 * motion here.
 */
export class Vehicles implements Presenter<Frame> {
  /** This frame's vehicles, by id. */
  readonly placed = new Map<number, Placed>()
  private readonly models = new Map<number, VehicleModel>()
  private readonly motion = new Map<number, VehicleFx>()
  /** The marks and spray of the rear car of each vehicle built of two. */
  private readonly trailing = new Map<number, VehicleFx>()

  /** Where each Titan's soles were last frame, for how fast they swing through the water. */
  private readonly soles = new Map<number, Vector3[]>()

  constructor(private readonly world: VehicleWorld, private readonly seating: Seating) {}

  /**
   * A foot coming down at `at` (its sole, metres) into water, if there is any over it: a splash of a
   * foot `size` metres round coming down at `speed` m/s, and the ring it pushes out.
   */
  private stepIn(at: readonly [number, number, number], size: number, speed: number) {
    const fx = this.world.fx()
    const level = fx.waterAt?.(at[0], at[2])
    if (level === undefined || !Number.isFinite(level) || level <= at[1]) return
    splash(fx, { x: at[0], y: level, z: at[2] }, size, speed)
    // How deep it plunges, up to its own size: a Titan's foot shoves a wall of water out.
    fx.waves?.splash(at[0], at[2], size, Math.min(size * 0.4, level - at[1], 1.5), 1)
  }

  /** A Titan's weight comes down on the ground at `at`: a boom, dust driven out from under it, and a tremor. */
  private tread(at: readonly [number, number, number]) {
    this.world.sounds.titanStep(at)
    stepDust(this.world.fx(), at)
    this.world.shake?.(at, FOOTFALL.felt, FOOTFALL.shake)
  }

  /**
   * A Titan's feet wading: each sole under the surface is a hull pushed through the water as it swings,
   * so a stride through a lake shoves a bow wave ahead of the foot and lifts the water as it comes out.
   */
  private wade(id: number, model: TitanModel, dt: number) {
    const fx = this.world.fx()
    const soles = model.soles()
    const last = this.soles.get(id)
    this.soles.set(id, soles)
    if (!fx.waves || !last || dt <= 0) return
    soles.forEach((sole, foot) => {
      const level = fx.waterAt?.(sole.x, sole.z)
      if (level === undefined || !Number.isFinite(level) || level <= sole.y) return
      const before = last[foot]!
      const velocity = [(sole.x - before.x) / dt, (sole.z - before.z) / dt] as const
      fx.waves!.hull(`titan ${id} foot ${foot}`, {
        x: sole.x, z: sole.z, ahead: [velocity[0], velocity[1]], halfWidth: TITAN_SOLE, halfLength: TITAN_SOLE,
        depth: Math.min(1.5, level - sole.y), velocity, churn: 1,
      })
    })
  }

  /** Vehicle `id`'s model, while it is drawn. */
  model(id: number): VehicleModel | undefined {
    return this.models.get(id)
  }

  /** How vehicle `id` moves as drawn, and what its wheels touch. */
  fx(id: number): VehicleFx | undefined {
    return this.motion.get(id)
  }

  wants(entity: Entity) {
    return entity.orientation !== undefined && entity.place !== undefined && entity.kind !== undefined
  }

  begin() {
    this.placed.clear()
    this.world.listen()
  }

  update(id: number, sampled: Sampled, frame: Frame) {
    this.draw(id, sampled, frame)
  }

  /** What a submarine's raised periscope is seen from, to glint and throw its feather (`SubmarineModel.setSub`). */
  private subView(): SubView {
    const fx = this.world.fx()
    return { camera: fx.camera, waterAt: (x, z) => fx.waterAt?.(x, z) ?? Number.NaN }
  }

  /**
   * A submarine's tubes as they fire: the fire and smoke of each launch, its light and its roar, and
   * the smoke a tube goes on giving off afterwards. A tube under the water breaks the surface over it.
   */
  private launches(model: SubmarineModel, dt: number) {
    const fx = this.world.fx()
    const over = ({ x, y, z }: { x: number; y: number; z: number }) => {
      const level = fx.waterAt?.(x, z) ?? Number.NaN
      return level > y ? level : null
    }
    for (const tube of model.takeLaunches()) {
      const { at, up } = model.tubeMouth(tube)
      const surface = over(at)
      missileLaunch(fx, at, up, surface)
      const y = surface ?? at.y
      this.world.lights.flash(at.x, y + 1.5, at.z, { color: 0xffa040, intensity: 7, radius: 34, life: 0.5 })
      this.world.sounds.blast([at.x, y, at.z], 'small')
    }
    model.smoking.forEach((left, tube) => {
      if (left <= 0) return
      const { at, up } = model.tubeMouth(tube)
      if (over(at) === null) tubeSmoke(fx, at, up, left / TUBE_SMOKES, dt)
    })
  }

  /**
   * A HIMARS's tubes as they fire: the fire and smoke out of the mouth and back out of the tube's other end, its
   * light and its roar, and the smoke the tube goes on giving off afterwards.
   */
  private rockets(model: HimarsModel, dt: number) {
    const fx = this.world.fx()
    for (const cell of model.takeLaunches()) {
      const { mouth, back, direction } = model.tube(cell)
      missileLaunch(fx, mouth, direction, null)
      missileLaunch(fx, back, { x: -direction.x, y: -direction.y, z: -direction.z }, null)
      this.world.lights.flash(mouth.x, mouth.y, mouth.z, { color: 0xffa040, intensity: 7, radius: 34, life: 0.5 })
      this.world.sounds.blast([mouth.x, mouth.y, mouth.z], 'small')
    }
    if (!model.smoking) return
    const { mouth, direction } = model.tube(model.smoking.cell)
    tubeSmoke(fx, mouth, direction, model.smoking.left / HIMARS_TUBE_SMOKES, dt)
    model.smoking.left -= dt
    if (model.smoking.left <= 0) model.smoking = null
  }

  /** What the pilot's dials read in vehicle `id` of `kind` drawn `at`, its throttle at `throttle`. */
  private cockpitView(id: number, kind: number, at: readonly [number, number, number], throttle: number, lift: number) {
    const v = this.motion.get(id)?.velocity
    return { throttle, lift, speed: v ? v.length() : 0, height: Math.max(0, this.over(at) - vehicleDef(kind).halfExtents[1]) }
  }

  /** How high `at` is over the ground or the water under it, metres. */
  private over([x, y, z]: readonly [number, number, number]) {
    const fx = this.world.fx()
    const water = fx.waterAt?.(x, z) ?? Number.NaN
    return y - Math.max(fx.groundAt(x, z), Number.isNaN(water) ? -Infinity : water)
  }

  /**
   * Where each wheel's spring holds it on a car of `kind` drawn at `at`, turned by `turn`, in its
   * frame; null when it is too far off to see, and its wheels stand as modelled.
   */
  private heights(kind: number, hubs: Float32Array, at: readonly [number, number, number], turn: readonly [number, number, number, number]): Float32Array | null {
    const camera = this.world.fx().camera
    const near = Math.hypot(at[0] - camera.x, at[1] - camera.y, at[2] - camera.z) < SPRUNG_REACH
    if (!near || !this.world.wheelHeights) return null
    HEIGHTS.fill(Number.NaN)
    this.world.wheelHeights(kind, at, turn, hubs, HEIGHTS)
    return HEIGHTS
  }

  /** The model of vehicle `id`, new in sight, or none while its kind's is being fetched. */
  private build(id: number, kind: number): VehicleModel | undefined {
    const { models, root } = this.world
    if (models && !models.ready(kind)) {
      models.want(kind)
      return undefined
    }
    const model = kindView(kind).model(id)
    this.models.set(id, model)
    root.add(model.root)
    return model
  }

  private draw(id: number, { entity }: Sampled, frame: Frame) {
    const kind = entity.kind!.kind
    // A guided missile is a vehicle of its own, born at its launch: a Titan's shoulder tubes send no
    // shot, so it is heard leaving when it first appears (a submarine's tube and a HIMARS's also blast, `launches`, `rockets`).
    if (isMissile(kind) && !this.motion.has(id)) this.world.sounds.launch([entity.place!.x, entity.place!.y, entity.place!.z], 'rocket')
    // One whose model has not come yet is in the game, heard and ridden, and is drawn once it has.
    const model = this.models.get(id) ?? this.build(id, kind)
    const driven = this.world.driven()
    const mine = driven !== null && driven.id === id ? driven : null
    const place = entity.place!
    const q = entity.orientation!
    const position: [number, number, number] = mine ? [...mine.pose.position] : [place.x, place.y, place.z]
    const rotation = mine ? mine.pose.rotation : ([q.qx, q.qy, q.qz, q.qw] as const)
    const steer = mine ? mine.pose.steer : (entity.steer?.steer ?? 0)
    // How one built of two is bent at its joint.
    const { bend: bent } = entity
    const bend = bent ? (mine ? mine.pose.bend : ([bent.qx, bent.qy, bent.qz, bent.qw] as const)) : null
    const forward = new Vector3(0, 0, -1).applyQuaternion(new Quaternion(...rotation))
    const seats = this.seating.of(id, kind)
    const turret = entity.turret ?? null
    const pintle = entity.pintle ?? null
    const arms = entity.arms ?? null
    const jets = mine ? mine.jets : (entity.thrust?.flags ?? 0)
    const throttle = mine ? mine.throttle : (entity.steer?.throttle ?? 0)
    const [x, y, z] = position
    // A hen draws its wings and legs from its flags: the driver's own as predicted, at once.
    if (model instanceof HenModel) model.setFlags(jets)
    // A helicopter's rotor turns as fast as the physics has it turning: spinning up, drooping or autorotating.
    if (model instanceof RotorModel) model.setRotor(entity.thrust?.air ?? null)
    // A Titan's limbs are where the server has them, read from everyone else as sampled this frame.
    if (model instanceof TitanModel) model.setLimbs(this.world.others?.() ?? null)
    // A Skua is drawn folding to the kind it now is, its legs reaching the ground or the roof under it.
    if (model instanceof SkuaModel) model.setForm(kind, this.world.dropBelow?.(x, y, z) ?? y - this.world.fx().groundAt(x, z), jets)
    // An aeroplane whose wheels fold draws them up well clear of the ground, and a transport's ramp is as far open as the server says.
    if (model instanceof PlaneModel) {
      model.setHeight(this.over(position))
      model.setRamp(entity.doors?.back ?? 0)
    }
    // Rocked by the rounds striking it, about the ground under it; a Titan's legs bend to keep its feet
    // where they stand. Not the Titan its own pilot looks out of: the visor would swing through the view.
    const drawnAt: [number, number, number] = [x, y, z]
    const drawnTurn: [number, number, number, number] = [rotation[0], rotation[1], rotation[2], rotation[3]]
    if (!(mine && kind === KIND_TITAN)) this.world.flinch?.pose(id, drawnAt, drawnTurn, frame.dt)
    // A car's wheels spin where it stands, or stop dead under the brake, as its tyres slip.
    if (model instanceof CarModel) {
      model.setSlip(entity.steer?.slip ?? 0, throttle, frame.dt)
      // Its wheels ride their springs on the ground under the pose it is drawn at, near enough to see.
      if (model.hubPoints.length > 0) model.setHeights(this.heights(kind, model.hubPoints, drawnAt, drawnTurn), frame.dt)
    }
    if (model instanceof CarModel || model instanceof Bv206Model) {
      // Its speedometer reads what it is drawn going, which its riders see in first person, with
      // its face and the speed in figures printed on its panel.
      const speed = this.motion.get(id)?.velocity.length() ?? 0
      model.dash.read(speed)
      const pivot = model.dash.speedoPivot
      if (pivot && this.world.seated() === id) this.world.instruments?.speedo(pivot, drawnAt, drawnTurn, speed)
    }
    if (model instanceof Bv206Model) model.setBend(bend)
    model?.update(drawnAt, drawnTurn, steer, seats, turret, arms)
    if (model instanceof TankModel) model.setPintle(pintle)
    if (model instanceof TankModel || model instanceof Bv206Model) {
      // Its wheels are drawn plain from far off.
      const camera = this.world.fx().camera
      model.setDistance(Math.hypot(x - camera.x, y - camera.y, z - camera.z))
    }
    // A tank's road wheels ride their springs too, and its tracks bend with them.
    if (model instanceof TankModel) model.setHeights(model.hubPoints.length > 0 ? this.heights(kind, model.hubPoints, drawnAt, drawnTurn) : null, frame.dt)
    if (model instanceof Bv206Model) {
      // Each of its cars stands on its own.
      const rear = model.rides ? rearOf(kind, ...drawnAt, drawnTurn, bend) : null
      model.setHeights('front', model.rides ? this.heights(kind, model.hubPoints.front, drawnAt, drawnTurn) : null, frame.dt)
      model.setHeights('rear', rear && this.heights(kind, model.hubPoints.rear, [rear.x, rear.y, rear.z], rear.rotation), frame.dt)
    }
    if ((model instanceof PlaneModel || model instanceof RotorModel) && model.cockpit) {
      const pilot = this.world.piloting?.() === id
      const helicopter = model instanceof RotorModel
      // An aeroplane's lever stands in the notch its pilot holds: back cut, upright cruising, ahead full.
      const lever = kind === KIND_PLANE || kind === KIND_SEAPLANE || kind === KIND_SPITFIRE || kind === KIND_PE2 || kind === KIND_CARGO_PLANE ? ((mine?.lift ?? 0) + 1) / 2 : (entity.steer?.throttle ?? 0)
      // The lift lever: a helicopter's collective where its pilot left it, the Ion's held up to climb or down to sink.
      const lift = helicopter ? (mine?.lift ?? 0) : ((mine?.lift ?? 0) + 1) / 2
      const view = pilot ? this.cockpitView(id, kind, drawnAt, lever, lift) : null
      model.showCockpit(view)
      // The dash's panel: its dials' printed faces and figures, and the screen between them. The lever
      // it shows is the one the kind flies with: a helicopter's collective, else the throttle.
      if (view) this.world.instruments?.dash(kind, drawnAt, drawnTurn, view.speed, this.motion.get(id)?.velocity.y ?? 0, view.height, helicopter ? lift : lever)
    }
    if (model instanceof SubmarineModel) {
      model.setSub(entity.sub ?? null, frame.dt, this.subView())
      this.launches(model, frame.dt)
    }
    if (model instanceof HimarsModel) this.rockets(model, frame.dt)
    // A missile's motor lights what it flies over while it burns.
    if (isMissile(kind) && (seats[0] ?? 0) !== 0) this.world.lights.hold(x, y, z, { color: 0xff9a40, intensity: 3.5, radius: 22 })
    if (model instanceof WalkerModel || model instanceof HenModel) {
      for (const step of model.takeSteps()) {
        this.world.sounds.footstep(step.at, step.weight)
        this.stepIn(step.at, model instanceof WalkerModel ? WALKER_FOOT : HEN_FOOT, 2 + 3 * step.weight)
      }
    }
    if (model instanceof SkuaModel) {
      for (const step of model.takeSteps()) {
        this.world.sounds.thud(step.at, SKUA_FOOTFALL)
        this.stepIn(step.at, SKUA_FOOT, 4)
      }
      if (model.takeFold()) this.world.sounds.thud([x, y, z], SKUA_FOLD_CLANK)
    }
    if (model instanceof TitanModel) {
      for (const step of model.takeSteps()) {
        this.tread(step.at)
        this.stepIn(step.at, TITAN_SOLE, TITAN_STOMP)
      }
      this.wade(id, model, frame.dt)
      // Come down hard out of the air, the ground goes up around it and everything near shakes.
      const slam = model.takeSlam()
      // Come down in water, both feet throw it up and out.
      if (slam) this.stepIn(slam.at, TITAN_SOLE * 2, slam.speed)
      if (slam && slam.speed >= TITAN_SLAM_SPEED) {
        const power = Math.min(1, (slam.speed - TITAN_SLAM_SPEED) / (TITAN_SLAM_FULL - TITAN_SLAM_SPEED))
        const radius = TITAN_SLAM_RADIUS + (TITAN_SLAM_RADIUS_FULL - TITAN_SLAM_RADIUS) * power
        this.world.sounds.thud(slam.at, 3 * slam.speed)
        this.world.sounds.explosion(slam.at)
        slamDust(this.world.fx(), slam.at, radius)
        this.world.shake?.(slam.at, radius * 4, 0.3 + 0.5 * power)
      } else if (slam) this.tread(slam.at)
    }
    if (model instanceof HenModel) {
      const { beats, leapt, eggs } = model.takeEvents()
      if (leapt) this.world.sounds.bawk([x, y + 2, z])
      for (let k = 0; k < Math.min(beats, 2); k++) this.world.sounds.wingBeat([x, y, z])
      if (eggs > 0) this.world.sounds.plop([x, y - 1, z])
    }
    const placed: Placed = {
      kind, x, y, z, yaw: Math.atan2(-forward.x, -forward.z), rotation, rear: rearOf(kind, x, y, z, rotation, bend), steer, seats, manned: this.seating.manned(id), turret, pintle, arms, sub: entity.sub ?? null,
      hp: entity.health?.hp ?? 0, damage: entity.damage?.parts ?? UNHURT, doors: entity.doors ?? SHUT, jets, air: entity.thrust?.air ?? null, throttle, slip: entity.steer?.slip ?? 0,
    }
    this.placed.set(id, placed)
    this.tyres(id, placed, frame.dt, entity.arms ? (entity.arms.flags & ARMS_CUT) !== 0 : false)
  }

  remove(id: number) {
    this.models.get(id)?.dispose()
    this.models.delete(id)
    this.motion.get(id)?.lift(this.world.fx())
    this.motion.delete(id)
    this.trailing.get(id)?.lift(this.world.fx())
    this.trailing.delete(id)
    this.soles.delete(id)
    this.world.flinch?.forget(id)
    this.world.sounds.drop(id)
  }

  /** Skidmarks, tyre smoke, dust and exhaust for a vehicle drawn at its pose, and its engine heard. */
  private tyres(id: number, placed: Placed, dt: number, cut: boolean) {
    const { kind, seats, hp, damage } = placed
    let fx = this.motion.get(id)
    if (!fx || fx.kind !== kind) {
      fx = new VehicleFx(id, kind)
      this.motion.set(id, fx)
    }
    const position: [number, number, number] = [placed.x, placed.y, placed.z]
    // A towed gun has no engine, whoever sits at it.
    const powered = (seats[0] ?? 0) !== 0 && hp > 0 && !vehicleDef(kind).towed
    fx.wheelSlip = placed.slip
    fx.throttle = placed.throttle
    fx.update(this.world.fx(), position, placed.rotation, placed.steer, powered, dt)
    if (placed.rear) {
      const { x, y, z, rotation } = placed.rear
      let trailing = this.trailing.get(id)
      if (!trailing) this.trailing.set(id, (trailing = new VehicleFx(id, kind, true)))
      trailing.wheelSlip = placed.slip
      trailing.throttle = placed.throttle
      trailing.update(this.world.fx(), [x, y, z], rotation, 0, powered, dt)
    }
    // The driver's own car is drawn from its prediction, so what is heard follows the wheel at once.
    const landing = fx.takeLanding()
    if (landing > 0) this.world.sounds.thud(position, landing)
    // Its wheels' wear, a byte each, the front left lowest.
    const wheels = damage[DAMAGE_WHEELS]! | (damage[DAMAGE_WHEELS + 1]! << 8) | (damage[DAMAGE_WHEELS + 2]! << 16) | (damage[DAMAGE_WHEELS + 3]! * 0x1000000)
    const flags =
      (this.world.seated() === id ? HEARD_AS.OWN : 0) |
      (powered ? HEARD_AS.POWERED : 0) |
      (fx.hasWheels ? HEARD_AS.WHEELED : 0) |
      (fx.grounded ? HEARD_AS.TOUCHING : 0) |
      (fx.submerged ? HEARD_AS.SUBMERGED : 0) |
      (cut ? HEARD_AS.CUT : 0)
    const v = fx.smoothedVelocity
    this.world.sounds.vehicle(
      id,
      kind,
      placed.x,
      placed.y,
      placed.z,
      v.x,
      v.y,
      v.z,
      fx.forwardSpeed,
      fx.acceleration,
      fx.velocity.y,
      fx.yawRate,
      placed.throttle,
      // Locked wheels slide without running the revs away: the clutch is in.
      placed.slip < 0 ? 0 : fx.slip,
      hp,
      vehicleMaxHp(kind),
      wheels,
      flags,
      // A Titan in the air with its thrusters off is silent.
      kind === KIND_TITAN ? placed.jets & THRUST_LIFT : placed.jets,
      isRotorcraft(kind) ? (placed.air ?? 0) : NaN,
      GROUND_INDEX[fx.ground],
      fx.clearance,
    )
  }
}

/** Vehicle `id` as the newest snapshot has it, for the prediction of the soldier and of its driver. */
export function poseOf(id: number, entity: Entity): VehiclePose {
  const { x, y, z } = entity.place!
  const { qx, qy, qz, qw } = entity.orientation!
  const bend = entity.bend
  return { id, kind: entity.kind?.kind ?? 0, x, y, z, qx, qy, qz, qw, hp: entity.health?.hp ?? 0, damage: entity.damage?.parts ?? UNHURT, air: entity.thrust?.air ?? null, ...(bend ? { bend: [bend.qx, bend.qy, bend.qz, bend.qw] as const } : {}) }
}
