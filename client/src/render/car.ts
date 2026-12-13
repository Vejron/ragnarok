import { Color, Group, Material, Mesh, type Node, Matrix4, Vector3 } from '@ragnarok/engine'
import { parseModel, unlitMaterial } from './models'
import { GLASSY, PAINTED, litMaterial } from './lit'
import {
  AMV_MAX_STEER, AMV_SEATS, AMV_WHEEL_RADIUS, BUS_MAX_STEER, BUS_SEATS, BUS_WHEEL_RADIUS, EPA_MAX_STEER, EPA_SEATS, EPA_WHEEL_RADIUS, GOLF_CART_MAX_STEER, GOLF_CART_SEATS, GOLF_CART_WHEEL_RADIUS, TECHNICAL_MAX_STEER, TECHNICAL_SEATS, TECHNICAL_WHEEL_RADIUS, JEEP_MAX_STEER, JEEP_WHEEL_RADIUS, ROADSTER_MAX_STEER, ROADSTER_SEATS, ROADSTER_WHEEL_RADIUS, SCANNER_MAX_STEER, SCANNER_SEATS, SCANNER_WHEEL_RADIUS, SNOWMOBILE_MAX_STEER, SNOWMOBILE_SEATS, SNOWMOBILE_WHEEL_RADIUS, SNOWRACER_MAX_STEER, SNOWRACER_SEATS, SNOWRACER_WHEEL_RADIUS, SPORTS_MAX_STEER, SPORTS_SEATS,
  SPORTS_WHEEL_RADIUS, CAR_SEATS, CAR_DIAL_TOP, DIAL_SWEEP,
  SAAB_900_MAX_STEER, SAAB_900_SEATS, SAAB_900_WHEEL_RADIUS, SAAB_9000_MAX_STEER, SAAB_9000_SEATS, SAAB_9000_WHEEL_RADIUS, VOLVO_240_MAX_STEER, VOLVO_240_SEATS, VOLVO_240_WHEEL_RADIUS, VOLVO_740_MAX_STEER, VOLVO_740_SEATS, VOLVO_740_WHEEL_RADIUS, GTI_MAX_STEER, GTI_SEATS, GTI_WHEEL_RADIUS, TRANSPORTER_MAX_STEER, TRANSPORTER_SEATS, TRANSPORTER_WHEEL_RADIUS, KADETT_MAX_STEER, KADETT_SEATS, KADETT_WHEEL_RADIUS, OMEGA_MAX_STEER, OMEGA_SEATS, OMEGA_WHEEL_RADIUS, SIERRA_MAX_STEER, SIERRA_SEATS, SIERRA_WHEEL_RADIUS, ESCORT_MAX_STEER, ESCORT_SEATS, ESCORT_WHEEL_RADIUS,
  POLICE_CAR_MAX_STEER, POLICE_CAR_SEATS, POLICE_CAR_WHEEL_RADIUS, AMBULANCE_MAX_STEER, AMBULANCE_SEATS, AMBULANCE_WHEEL_RADIUS, POLICE_VAN_MAX_STEER, POLICE_VAN_SEATS, POLICE_VAN_WHEEL_RADIUS,
} from '@/sim/consts'
import { KIND_AMV, KIND_BUS, KIND_EPA, KIND_SAAB_900, KIND_SAAB_9000, KIND_VOLVO_240, KIND_VOLVO_740, KIND_GTI, KIND_TRANSPORTER, KIND_KADETT, KIND_OMEGA, KIND_SIERRA, KIND_ESCORT, KIND_POLICE_CAR, KIND_POLICE_VAN, KIND_AMBULANCE, KIND_GOLF_CART, KIND_JEEP, KIND_TECHNICAL, KIND_ROADSTER, KIND_SCANNER, KIND_SNOWMOBILE, KIND_SNOWRACER, KIND_SPORTS, THRUST_BOOST, THRUST_LIFT } from '@/net/codec'
import type { Arms, Turret } from '@/entities/units'
import { CarWear } from './carwear'
import type { Debris } from './debris'
import { halfExtentsOf } from '@/sim/kinds'
import { vehicleDef } from '@/sim/vehicles'
import { AMV_STEER_SHARES } from '@/sim/slip'
import { assetUrl } from '@/assets'
import { notSurface } from './hullmarks'
import { LightBar, lensOf } from './lightbar'

/** What `Game` needs from a vehicle's model, whatever the kind. */
export interface VehicleModel {
  readonly root: Node
  update(
    position: readonly [number, number, number],
    rotation: readonly [number, number, number, number],
    steer: number,
    seats: readonly number[],
    turret?: Turret | null,
    arms?: Arms | null,
  ): void
  dispose(): void
}

export type CarKind = 'jeep' | 'sports' | 'roadster' | 'snowmobile' | 'golf_cart' | 'technical' | 'snowracer' | 'bus' | 'amv' | 'epa' | 'saab_900' | 'saab_9000' | 'volvo_240' | 'volvo_740' | 'gti' | 'transporter' | 'kadett' | 'omega' | 'sierra' | 'escort' | 'police_car' | 'ambulance' | 'police_van' | 'scanner'

/**
 * Per-body facts the model needs: its vehicle kind, where its mesh is, how big its wheels are and how far
 * they steer (and how far its second axle steers, for one that steers two), the colour it is painted
 * when every one of the kind wears the same or the colours it came in from the factory, and how opaque
 * its glass is when it can be seen through.
 */
const KINDS: Record<CarKind, { kind: number; url: string; wheelRadius: number; maxSteer: number; seats: number; paint?: number; palette?: readonly number[]; secondSteer?: number; glass?: number }> = {
  // The Bronco's two-tones: tan, red, blue, brown and white over the tub.
  jeep: { kind: KIND_JEEP, url: assetUrl('models/jeep.glb'), wheelRadius: JEEP_WHEEL_RADIUS, maxSteer: JEEP_MAX_STEER, seats: CAR_SEATS, palette: [0xc79a5b, 0x9b2a22, 0x2d4a78, 0x5a3b26, 0xe8e2d2] },
  // Signal yellow, red, white, black and silver, as the Mantas came; clear glass, so its four are seen.
  sports: { kind: KIND_SPORTS, url: assetUrl('models/sports.glb'), wheelRadius: SPORTS_WHEEL_RADIUS, maxSteer: SPORTS_MAX_STEER, seats: SPORTS_SEATS, palette: [0xf0c419, 0xb3161c, 0xf0eee8, 0x151517, 0xa4a8ab], glass: 0.4 },
  // Bare brushed steel, whoever drives it, and clear glass, so the two under its gull wings are seen.
  roadster: { kind: KIND_ROADSTER, url: assetUrl('models/roadster.glb'), wheelRadius: ROADSTER_WHEEL_RADIUS, maxSteer: ROADSTER_MAX_STEER, seats: ROADSTER_SEATS, paint: 0xb9bdc1, glass: 0.4 },
  // Gloss black, whoever drives it, and clear glass, so the two inside are seen.
  scanner: { kind: KIND_SCANNER, url: assetUrl('models/scanner.glb'), wheelRadius: SCANNER_WHEEL_RADIUS, maxSteer: SCANNER_MAX_STEER, seats: SCANNER_SEATS, paint: 0x0e0f12, glass: 0.4 },
  // Its skis steer on the front pivots and do not roll; the idlers in its track do.
  snowmobile: { kind: KIND_SNOWMOBILE, url: assetUrl('models/snowmobile.glb'), wheelRadius: SNOWMOBILE_WHEEL_RADIUS, maxSteer: SNOWMOBILE_MAX_STEER, seats: SNOWMOBILE_SEATS },
  golf_cart: { kind: KIND_GOLF_CART, url: assetUrl('models/golf_cart.glb'), wheelRadius: GOLF_CART_WHEEL_RADIUS, maxSteer: GOLF_CART_MAX_STEER, seats: GOLF_CART_SEATS },
  // Clear glass front and back, so the two in its cab are seen through the windscreen as well as the doors.
  technical: { kind: KIND_TECHNICAL, url: assetUrl('models/technical.glb'), wheelRadius: TECHNICAL_WHEEL_RADIUS, maxSteer: TECHNICAL_MAX_STEER, seats: TECHNICAL_SEATS, glass: 0.4 },
  // One steering ski on its front pivot, and runners that are part of the body: nothing rolls.
  snowracer: { kind: KIND_SNOWRACER, url: assetUrl('models/snowracer.glb'), wheelRadius: SNOWRACER_WHEEL_RADIUS, maxSteer: SNOWRACER_MAX_STEER, seats: SNOWRACER_SEATS },
  // Clear glass in the windscreen, the back window and the doors, so the driver and the riders are seen through it.
  bus: { kind: KIND_BUS, url: assetUrl('models/bus.glb'), wheelRadius: BUS_WHEEL_RADIUS, maxSteer: BUS_MAX_STEER, seats: BUS_SEATS, glass: 0.4 },
  // Army green, whoever drives it.
  amv: { kind: KIND_AMV, url: assetUrl('models/amv.glb'), wheelRadius: AMV_WHEEL_RADIUS, maxSteer: AMV_MAX_STEER, seats: AMV_SEATS, paint: 0x5b6440, secondSteer: AMV_STEER_SHARES[1] },
  // Old white paint, as most of them wear, and clear glass, so the two in its cab are seen.
  epa: { kind: KIND_EPA, url: assetUrl('models/epa.glb'), wheelRadius: EPA_WHEEL_RADIUS, maxSteer: EPA_MAX_STEER, seats: EPA_SEATS, paint: 0xe9e6dc, glass: 0.4 },
  // Cherry red, silver, dark blue, racing green and beige.
  saab_900: { kind: KIND_SAAB_900, url: assetUrl('models/saab_900.glb'), wheelRadius: SAAB_900_WHEEL_RADIUS, maxSteer: SAAB_900_MAX_STEER, seats: SAAB_900_SEATS, palette: [0x8c1c22, 0xb9bcbf, 0x1f2a36, 0x2f4a3a, 0xd9cfae], glass: 0.4 },
  // Midnight blue, silver, burgundy, green and black.
  saab_9000: { kind: KIND_SAAB_9000, url: assetUrl('models/saab_9000.glb'), wheelRadius: SAAB_9000_WHEEL_RADIUS, maxSteer: SAAB_9000_MAX_STEER, seats: SAAB_9000_SEATS, palette: [0x1b2433, 0x9a9ea3, 0x5e1a1f, 0x3c4a3e, 0x111214], glass: 0.4 },
  // Navy, beige, dark red, white, olive and grey.
  volvo_240: { kind: KIND_VOLVO_240, url: assetUrl('models/volvo_240.glb'), wheelRadius: VOLVO_240_WHEEL_RADIUS, maxSteer: VOLVO_240_MAX_STEER, seats: VOLVO_240_SEATS, palette: [0x1e3252, 0xd8ccab, 0x7a1d1d, 0xe8e4d8, 0x4d5a3a, 0x8b8f92], glass: 0.4 },
  // Black, steel blue, silver, wine red and white.
  volvo_740: { kind: KIND_VOLVO_740, url: assetUrl('models/volvo_740.glb'), wheelRadius: VOLVO_740_WHEEL_RADIUS, maxSteer: VOLVO_740_MAX_STEER, seats: VOLVO_740_SEATS, palette: [0x2b2d30, 0x2a3b5c, 0xa8abad, 0x6b1e23, 0xe2ddd0], glass: 0.4 },
  // Tornado red, black, white, blue and grey.
  gti: { kind: KIND_GTI, url: assetUrl('models/gti.glb'), wheelRadius: GTI_WHEEL_RADIUS, maxSteer: GTI_MAX_STEER, seats: GTI_SEATS, palette: [0xb2141b, 0x0f0f10, 0xe9e7e1, 0x24365e, 0x7d8285], glass: 0.4 },
  // Beige, red, blue, white and olive.
  transporter: { kind: KIND_TRANSPORTER, url: assetUrl('models/transporter.glb'), wheelRadius: TRANSPORTER_WHEEL_RADIUS, maxSteer: TRANSPORTER_MAX_STEER, seats: TRANSPORTER_SEATS, palette: [0xd9cfae, 0x8a2a1d, 0x2f4f7a, 0xe8e4d8, 0x5d6b3a], glass: 0.4 },
  // White, signal yellow, blue, red and grey.
  kadett: { kind: KIND_KADETT, url: assetUrl('models/kadett.glb'), wheelRadius: KADETT_WHEEL_RADIUS, maxSteer: KADETT_MAX_STEER, seats: KADETT_SEATS, palette: [0xf2f0ea, 0xf0c419, 0x2c4f8c, 0xaa1f24, 0x8d9295], glass: 0.4 },
  // Graphite, dark blue, silver, maroon and white.
  omega: { kind: KIND_OMEGA, url: assetUrl('models/omega.glb'), wheelRadius: OMEGA_WHEEL_RADIUS, maxSteer: OMEGA_MAX_STEER, seats: OMEGA_SEATS, palette: [0x3a3f45, 0x1d2c4a, 0xa6a9ab, 0x4e1a22, 0xece9e1], glass: 0.4 },
  // Metallic blue, silver, red, white and black.
  sierra: { kind: KIND_SIERRA, url: assetUrl('models/sierra.glb'), wheelRadius: SIERRA_WHEEL_RADIUS, maxSteer: SIERRA_MAX_STEER, seats: SIERRA_SEATS, palette: [0x2b4f86, 0x9fa3a6, 0x7c1c20, 0xe6e2d6, 0x1a1b1d], glass: 0.4 },
  // Sand, pale blue, red, white and green.
  escort: { kind: KIND_ESCORT, url: assetUrl('models/escort.glb'), wheelRadius: ESCORT_WHEEL_RADIUS, maxSteer: ESCORT_MAX_STEER, seats: ESCORT_SEATS, palette: [0xc9b98d, 0x6f8e9e, 0xa7201f, 0xeeebe3, 0x3f5b3a], glass: 0.4 },
  // Police white, every one of them, under the blue stripe of its model.
  police_car: { kind: KIND_POLICE_CAR, url: assetUrl('models/police_car.glb'), wheelRadius: POLICE_CAR_WHEEL_RADIUS, maxSteer: POLICE_CAR_MAX_STEER, seats: POLICE_CAR_SEATS, paint: 0xf1f0ea, glass: 0.4 },
  police_van: { kind: KIND_POLICE_VAN, url: assetUrl('models/police_van.glb'), wheelRadius: POLICE_VAN_WHEEL_RADIUS, maxSteer: POLICE_VAN_MAX_STEER, seats: POLICE_VAN_SEATS, paint: 0xf1f0ea, glass: 0.4 },
  // Signal yellow below its white top and red stripe.
  ambulance: { kind: KIND_AMBULANCE, url: assetUrl('models/ambulance.glb'), wheelRadius: AMBULANCE_WHEEL_RADIUS, maxSteer: AMBULANCE_MAX_STEER, seats: AMBULANCE_SEATS, paint: 0xf2c81e, glass: 0.4 },
}

const BODY_COLORS = [0xff9f1c, 0x2ec4b6, 0xe71d36, 0x5aa9e6, 0xb5e48c, 0xf15bb5, 0xffd23f, 0x9d4edd]

/** A Sentinel's scanner lamp at full glow, and the two dimmer glows of the trail behind it. */
const SCANNER_LIT = [0xff2a1a, 0x8a1208, 0x4a0904].map((hex, step) => new Material({ color: Color.hex(hex), name: `scanner_lit_${step}`, lit: false }))

/**
 * The inside of a car's body, drawn only for a car the camera is in or right beside (`showInside`): the
 * backs of the body's own faces, in the grey of a roof lining. A body is a skin one face thick whose
 * fronts face out, so without it the roof, the posts and the sides are not there from the driver's seat.
 */
const LINING = litMaterial({ color: Color.hex(0x7d776c), name: 'lining', side: 'back' })
// Rounds and blood mark the body itself, not the lining over the same faces.
notSurface(LINING)
/** How far past the ends of its hull a car still shows its lining, metres: to someone leaning in at a window, not to the chase camera. */
const INSIDE_RANGE = 1.5
/** How many times further the steering wheel turns than the front wheels it steers. */
const STEERING_RATIO = 4
/** How fast a car's driven tyres' tread runs over the ground when they spin wholly where it stands, m/s. */
const SPIN_SURFACE = 12

const assets = new Map<CarKind, Node>()

/**
 * The materials a car's parts keep apart when the rest are merged into fewer draws (`parseModel`):
 * the tail lights and the windows, which `CarWear` swaps for broken and cracked ones when they are hit.
 * The paint and the unlit lamps are kept apart anyway.
 */
const CAR_KEEP = ['red', 'glass'] as const

/**
 * Parses `jeep.glb`, `sports.glb`, `roadster.glb`, `snowmobile.glb`, `golf_cart.glb`, `technical.glb`, `snowracer.glb`, `bus.glb`, `amv.glb`, `epa.glb` or one of the period cars' (built by `tools/vehicles/build_car.py`) for every `CarModel` of
 * that kind to share. Materials become flat lit ones to match the rest of the scene (`lamp` ones are
 * unlit, like a headlight); `paint` is replaced per car, and `glass` is see-through where the kind gives it an opacity.
 * Its plain parts are merged, a wheel's tyre and rim into one mesh and the body's trim into another, and
 * the wheels share one geometry a side, so a car is some ten meshes rather than twenty-five.
 */
export async function parseCarModel(kind: CarKind, data: ArrayBuffer) {
  const { glass } = KINDS[kind]
  assets.set(
    kind,
    parseModel(data, (source) => {
      if (source.name === 'lamp') return unlitMaterial(source)
      if (source.name === 'glass' && glass !== undefined) return litMaterial({ color: source.color, name: source.name, blend: 'alpha', opacity: glass, depthWrite: false, ...GLASSY })
      return null
    }, { merge: true, keep: CAR_KEEP }),
  )
}

export async function loadCarModels() {
  await Promise.all(
    (Object.keys(KINDS) as CarKind[]).map(async (kind) => {
      const { url } = KINDS[kind]
      const response = await fetch(url)
      if (!response.ok) throw new Error(`could not load ${url}: ${response.status}`)
      await parseCarModel(kind, await response.arrayBuffer())
    }),
  )
}

/** How far the headlights' beam is dipped below the nose: a rise over a run of 1. */
const BEAM_DIP = 0.08
/** How far ahead of the lamps' faces the beam starts, metres, so it does not light the bonnet behind them. */
const BEAM_AHEAD = 0.15

/**
 * The middle of `model`'s front lamps (`lamp` vertices ahead of its middle) in its frame, nudged forward
 * past their faces, or null if it has none.
 */
function frontLamps(model: Node): Vector3 | null {
  model.updateMatrixWorld(true)
  const toModel = new Matrix4().fromArray(model.matrixWorld).invert()
  const toFrame = new Matrix4()
  const v = new Vector3()
  const sum = new Vector3()
  let count = 0
  let front = Infinity
  model.traverse((node) => {
    if (!(node instanceof Mesh) || node.material.name !== 'lamp') return
    toFrame.multiplyMatrices(toModel, new Matrix4().fromArray(node.matrixWorld))
    const positions = node.geometry.positions
    for (let i = 0; i < positions.length; i += 3) {
      v.fromArray(positions, i).applyMatrix4(toFrame)
      if (v.z >= 0) continue
      sum.add(v)
      count++
      front = Math.min(front, v.z)
    }
  })
  if (count === 0) return null
  sum.divideScalar(count)
  return sum.setZ(front - BEAM_AHEAD)
}

/**
 * How quickly a drawn wheel follows its spring, seconds: the time it takes to close about two thirds
 * of the way to where its spring has it. Short enough to keep up with a kerb at speed, long enough
 * that a pose correction never jerks it.
 */
const WHEEL_FOLLOW = 0.04
/** Bodies whose runners or track are not drawn on springs. */
const RIGID: ReadonlySet<CarKind> = new Set(['snowmobile', 'snowracer'])

/** A cold-gas jet leaving one of a Sentinel's nozzles: where, and which way it blows, in world space. */
export interface Jet {
  at: Vector3
  direction: Vector3
}

/**
 * An open jeep, a low sports car a Sentinel or a Gullwing, from the glTF the Blender script builds. Wheels roll with the
 * speed the interpolator reports and the front pair steers (an eight-wheeler's first two pairs). Its riders are drawn sitting by `Game`,
 * their heads on the `seat_N` markers of the model (`VehicleDef.seatHeads`).
 */
export class CarModel implements VehicleModel {
  readonly root = new Group()
  /** The steered wheels' pivots, and each one's share of the lock. */
  private readonly frontPivots: { pivot: Node; share: number }[] = []
  /** Its wheels, each with how far it has rolled (radians), whether the engine drives it and whether it is on the front axle. */
  private readonly spinners: { node: Node; roll: number; driven: boolean; front: boolean }[] = []
  /**
   * What each wheel hangs from and rides up and down with its spring (its pivot, or the wheel itself
   * without one): where that sits in its parent as modelled, its height in the car's frame as
   * modelled (on springs settled under the car's weight on flat ground), and how far up from there
   * it is drawn now, metres.
   */
  private readonly hubs: { node: Node; rest: number; home: number; lift: number }[] = []
  /**
   * Where each of `hubs` is, `x` then `z` in the car's frame, for the springs to be read under
   * (`Motor.wheelHeights`); empty for a body not drawn on springs.
   */
  readonly hubPoints: Float32Array
  /** How tyres turn against the ground, -1..1 (`Steer.slip`), the throttle, and the frame's seconds, from `setSlip`. */
  private slip = 0
  private throttle = 0
  private dt = 0
  /** Each seat's head point in the car's frame, from the model's `seat_N` markers. */
  readonly seatMarkers: Vector3[] = []
  private readonly paint: Material
  private readonly wheelRadius: number
  private readonly maxSteer: number
  private placed = false
  private readonly last = new Vector3()
  private readonly forward = new Vector3()
  private readonly damage: CarWear
  /** A Sentinel's nozzles in the car's frame (`nozzle_rear_N` push it forward, `nozzle_lift_N` up). */
  private readonly nozzles: { at: Vector3; lift: boolean }[] = []
  /** Where the headlights shine from in the car's frame: just ahead of the middle of the front lamps. */
  private readonly lamps: Vector3 | null
  private readonly beam = { at: new Vector3(), direction: new Vector3() }
  /** The lenses of its light bar: none for a car without a bar. */
  private readonly beacons: LightBar
  private readonly beaconAt = new Vector3()
  /**
   * A Sentinel's scanner lamps across its nose, the driver's side (`scanner_0`) first: each one's
   * meshes with what they are drawn with dark, and its middle in the car's frame. Empty for any other car.
   */
  private readonly scanners: { meshes: { mesh: Mesh; dark: Material }[]; at: Vector3 }[] = []
  /** The steering wheel (`steering`), which turns about its column, the node's own Z; null for a car without one. */
  private readonly steering: Node | null
  /** The speedometer's needle (`needle_speed`), which turns about the dial's face, the node's own Z; null without one. */
  private readonly speedo: Node | null
  /** The body's opaque meshes, whose backs are its lining. */
  private readonly skins: Mesh[] = []
  /** The lining over each of `skins`, once the camera has first come close; null until then. */
  private linings: Mesh[] | null = null
  /** How far from the car's middle the camera still sees its lining, metres. */
  private readonly insideReach: number

  /** `name` is which of the car bodies it is. */
  constructor(name: CarKind, id: number) {
    const asset = assets.get(name)
    if (!asset) throw new Error('loadCarModels() must finish before cars are created')
    const { kind, wheelRadius, maxSteer, seats, paint: color, palette, secondSteer } = KINDS[name]
    const { drive } = vehicleDef(kind)
    this.wheelRadius = wheelRadius
    this.maxSteer = maxSteer
    const model = asset.clone()
    this.root.add(model)
    const paint = (this.paint = litMaterial({ color: color ?? (palette ?? BODY_COLORS)[id % (palette ?? BODY_COLORS).length]!, ...PAINTED }))
    model.traverse((node) => {
      if (node instanceof Mesh && node.material.name === 'paint') node.material = paint
      // An eight-wheeler's middle axles are `wheel_FL2` and so on.
      if (/^wheel_[FR][LR]2?$/.test(node.name)) {
        const front = node.name[6] === 'F'
        this.spinners.push({ node, roll: 0, driven: drive === 'all' || (drive === 'front') === front, front })
      }
      if (/^pivot_F[LR]$/.test(node.name)) this.frontPivots.push({ pivot: node, share: 1 })
      if (secondSteer !== undefined && /^pivot_F[LR]2$/.test(node.name)) this.frontPivots.push({ pivot: node, share: secondSteer })
      const nozzle = /^nozzle_(rear|lift)_\d+$/.exec(node.name)
      if (nozzle) this.nozzles.push({ at: new Vector3(node.position.x, node.position.y, node.position.z), lift: nozzle[1] === 'lift' })
    })

    model.getObjectByName('body')?.traverse((node) => {
      if (node instanceof Mesh && (node.material === paint || node.material.name === 'merged')) this.skins.push(node)
    })
    this.steering = model.getObjectByName('steering') ?? null
    this.speedo = model.getObjectByName('needle_speed') ?? null
    const points: number[] = []
    if (!RIGID.has(name)) {
      // The root stands at the origin until it is first placed, so the world is the car's frame here.
      this.root.updateMatrixWorld(true)
      const at = new Vector3()
      for (const { node: wheel } of this.spinners) {
        const node = wheel.parent?.name.startsWith('pivot_') ? wheel.parent : wheel
        at.set(0, 0, 0).applyMatrix4(new Matrix4().fromArray(node.matrixWorld))
        this.hubs.push({ node, rest: node.position.y, home: at.y, lift: 0 })
        points.push(at.x, at.z)
      }
    }
    this.hubPoints = new Float32Array(points)
    this.insideReach = halfExtentsOf(kind)[2] + INSIDE_RANGE

    this.damage = new CarWear(this.root, model, halfExtentsOf(kind), wheelRadius, paint, vehicleDef(kind).doors)
    this.lamps = frontLamps(model)
    this.beacons = new LightBar(model)
    for (let index = 0; ; index++) {
      const lamp = model.getObjectByName(`scanner_${index}`)
      if (!lamp) break
      this.scanners.push(lensOf(lamp))
    }

    for (let seat = 0; seat < seats; seat++) {
      const marker = model.getObjectByName(`seat_${seat}`)!.position
      this.seatMarkers.push(new Vector3(marker.x, marker.y, marker.z))
    }
  }

  /**
   * How its tyres turn against the ground for the next `update`, -1..1 (`Steer.slip`): its driven
   * wheels spin past what the car moves, up to 1, and locked ones roll less, stopping dead at -1 (all
   * of them against the car's travel, `throttle` braking, and only the rear on the handbrake). `dt`
   * is the frame's seconds.
   */
  setSlip(slip: number, throttle: number, dt: number) {
    this.slip = slip
    this.throttle = throttle
    this.dt = dt
  }

  /**
   * Where each wheel's spring holds its centre, its height in the car's frame, metres, in the order
   * of `hubPoints` (`Motor.wheelHeights`): the wheels follow it over `dt` seconds. Null lets them
   * back to where the model has them, settled on flat ground.
   */
  setHeights(heights: ArrayLike<number> | null, dt: number) {
    const follow = 1 - Math.exp(-dt / WHEEL_FOLLOW)
    this.hubs.forEach((hub, index) => {
      const height = heights?.[index] ?? Number.NaN
      const wanted = Number.isFinite(height) ? height - hub.home : 0
      const lift = hub.lift + (wanted - hub.lift) * follow
      if (lift === hub.lift) return
      hub.lift = lift
      hub.node.position.y = hub.rest + lift
    })
  }

  /** Turns the speedometer's needle to `speed`, m/s: clockwise as the driver looks at it, from down and to the left. */
  setSpeed(speed: number) {
    if (this.speedo) this.speedo.rotation.z = -(Math.max(0, Math.min(1, speed / CAR_DIAL_TOP)) - 0.5) * DIAL_SWEEP
  }

  /**
   * Places the car and animates it. The wheels roll by however far the car moved along its nose
   * since the last call (so reversing spins them backwards), and spin or stop as its tyres slip
   * (`setSlip`); `steer` is the front wheel fraction of full lock.
   */
  update(
    position: readonly [number, number, number],
    rotation: readonly [number, number, number, number],
    steer: number,
  ) {
    this.root.position.set(...position)
    this.root.quaternion.set(...rotation)
    this.forward.set(0, 0, -1).applyQuaternion(this.root.quaternion)
    const moved = this.placed ? this.forward.x * (position[0] - this.last.x) + this.forward.y * (position[1] - this.last.y) + this.forward.z * (position[2] - this.last.z) : 0
    this.last.set(position[0], position[1], position[2])
    this.placed = true
    const braking = this.throttle * moved < 0
    const spun = Math.max(0, this.slip) * SPIN_SURFACE * this.dt * (this.throttle < 0 ? -1 : 1)
    const locked = Math.max(0, -this.slip)
    for (const spinner of this.spinners) {
      let rolled = moved
      if (locked > 0 && (braking || !spinner.front)) rolled *= 1 - locked
      if (spinner.driven) rolled += spun
      spinner.roll -= rolled / this.wheelRadius
      spinner.node.rotation.x = spinner.roll
    }
    // Turning right (positive) is a clockwise yaw, which is a negative rotation about +Y.
    for (const { pivot, share } of this.frontPivots) pivot.rotation.y = -steer * this.maxSteer * share
    // Seen from the driver's seat, looking along the column at the wheel's face.
    if (this.steering) this.steering.rotation.z = -steer * this.maxSteer * STEERING_RATIO
  }

  /**
   * Draws the inside of the body while the camera at world `camera` is in the car or right beside it,
   * and not otherwise: call it each frame after `update` and `wear`. The lining is the body's own
   * geometry, dents and missing panels and all, so it costs no memory, and a car further off nothing at all.
   */
  showInside(camera: { x: number; y: number; z: number }) {
    const { x, y, z } = this.root.position
    const near = Math.hypot(camera.x - x, camera.y - y, camera.z - z) < this.insideReach
    if (!near && !this.linings) return
    this.linings ??= this.skins.map((skin) => {
      const lining = new Mesh(skin.geometry, LINING)
      lining.name = 'lining'
      lining.position.copy(skin.position)
      lining.quaternion.copy(skin.quaternion)
      lining.scale.copy(skin.scale)
      skin.parent!.add(lining)
      return lining
    })
    this.linings.forEach((lining, i) => {
      const skin = this.skins[i]!
      lining.geometry = skin.geometry
      lining.visible = near && skin.visible
    })
  }

  /** Whether the inside of its body is drawn: for tests. */
  get insideShown(): boolean {
    return this.linings?.some((lining) => lining.visible) ?? false
  }

  /**
   * The jets of the nozzles firing for `flags` (`THRUST_*`), where the car was last placed: the rear
   * ones blow out behind it, the lift ones straight down.
   */
  jets(flags: number): Jet[] {
    const jets: Jet[] = []
    for (const nozzle of this.nozzles) {
      if (!(flags & (nozzle.lift ? THRUST_LIFT : THRUST_BOOST))) continue
      const at = nozzle.at.clone().applyQuaternion(this.root.quaternion).add(this.root.position)
      const direction = new Vector3(0, nozzle.lift ? -1 : 0, nozzle.lift ? 0 : 1).applyQuaternion(this.root.quaternion)
      jets.push({ at, direction })
    }
    return jets
  }

  /**
   * Its headlights' beam where the car was last placed: from the front lamps, along the nose and dipped a
   * little toward the road. Null for a model without front lamps. The vectors are reused by the next call.
   */
  headlight(): { at: Vector3; direction: Vector3 } | null {
    if (!this.lamps) return null
    const q = this.root.quaternion
    this.beam.at.copy(this.lamps).applyQuaternion(q).add(this.root.position)
    this.beam.direction.set(0, -BEAM_DIP, -1).normalize().applyQuaternion(q)
    return this.beam
  }

  /** Whether it has a light bar to flash: a police car, a police van or an ambulance. */
  get hasBeacons(): boolean {
    return this.beacons.complete
  }

  /**
   * Shows the light bar with lens `lit` alight (0 the left, 1 the right) and the other dark, or both dark
   * for null. Returns where the lit lens is in the world, where the car was last placed, for the light it
   * throws: null with none lit, or for a car without a bar. The vector is reused by the next call.
   */
  flash(lit: 0 | 1 | null): Vector3 | null {
    return this.beacons.flash(lit, this.root)
  }

  /** How many lamps its scanner has: `SCANNER_LAMPS` on a Sentinel, 0 on any other car. */
  get scannerLamps(): number {
    return this.scanners.length
  }

  /**
   * Shows the scanner with lamp `lit` at full glow and the `trail` lamps it has just left (nearest
   * first) dimmer, the rest dark; all dark for null. Returns where the lit lamp is in the world, where
   * the car was last placed, for the light it throws: null with none lit, or for a car without a
   * scanner. The vector is reused by the next call.
   */
  scan(lit: number | null, trail: readonly number[] = []): Vector3 | null {
    this.scanners.forEach((lamp, index) => {
      // 0 for the lit lamp, 1 and on along its trail, -1 for a dark one.
      const step = lit === null ? -1 : index === lit ? 0 : trail.indexOf(index) < 0 ? -1 : trail.indexOf(index) + 1
      const glow = step < 0 ? undefined : SCANNER_LIT[Math.min(step, SCANNER_LIT.length - 1)]
      for (const { mesh, dark } of lamp.meshes) mesh.material = glow ?? dark
    })
    const lamp = lit === null ? undefined : this.scanners[lit]
    if (!lamp) return null
    return this.beaconAt.copy(lamp.at).applyQuaternion(this.root.quaternion).add(this.root.position)
  }

  /** The colour it was painted, for flying chips of it. */
  get paintColor(): number {
    return this.paint.color.getHex()
  }

  /** A crash at `world` (from the server's event): the dent it makes goes there. */
  noteImpact(world: Vector3) {
    this.damage.noteImpact(world)
  }

  /** Shows crash `damage` as the snapshot has it, charred once it has gone up (`wrecked`); parts that come off go into `debris`. */
  wear(damage: readonly number[], wrecked: boolean, debris: Debris | null, velocity: Vector3) {
    this.damage.update(damage, wrecked, debris, velocity)
  }

  /** Swings its doors as far open as the server says (`Doors.left`, `Doors.right`) and throws off those that have come off (`Doors.gone`). */
  swingDoors(left: number, right: number, gone: number, dt: number, debris: Debris | null, velocity: Vector3) {
    this.damage.swingDoors(left, right, gone, dt, debris, velocity)
  }

  /** How far each of its doors is open, radians: for tests. */
  get doorsOpen(): readonly number[] {
    return this.damage.doorsOpen
  }

  /** Frees what this car owns; the model's geometry and other materials are shared by every car of its kind. */
  dispose() {
    this.damage.dispose()
    this.paint.dispose()
    this.root.removeFromParent()
  }
}
