import {
  HIMARS_AXLES_Z, HIMARS_MAX_STEER, HIMARS_RIDE_HEIGHT, HIMARS_TRACK_HALF, AMV_AXLES_Z, AMV_MAX_STEER, AMV_RIDE_HEIGHT, AMV_STEER_AXLES, AMV_TRACK_HALF, BUS_AXLE_Z, BUS_MAX_STEER, BUS_RIDE_HEIGHT, BUS_TRACK_HALF, EPA_AXLE_Z, EPA_MAX_STEER, EPA_RIDE_HEIGHT, EPA_TRACK_HALF, GOLF_CART_AXLE_Z, GOLF_CART_MAX_STEER, GOLF_CART_RIDE_HEIGHT, GOLF_CART_TRACK_HALF, RG32_AXLES_Z, RG32_MAX_STEER, RG32_RIDE_HEIGHT, RG32_TRACK_HALF, JEEP_AXLE_Z, JEEP_MAX_STEER, JEEP_RIDE_HEIGHT, JEEP_TRACK_HALF, SNOWMOBILE_AXLE_Z, SNOWMOBILE_MAX_STEER, SNOWMOBILE_RIDE_HEIGHT, SNOWMOBILE_TRACK_HALF, SNOWRACER_AXLE_Z, SNOWRACER_MAX_STEER, SNOWRACER_RIDE_HEIGHT, SNOWRACER_TRACK_HALF, SPORTS_AXLE_Z, SPORTS_MAX_STEER, SPORTS_RIDE_HEIGHT, SPORTS_TRACK_HALF,
  SAAB_900_AXLE_Z, SAAB_900_MAX_STEER, SAAB_900_RIDE_HEIGHT, SAAB_900_TRACK_HALF, SAAB_9000_AXLE_Z, SAAB_9000_MAX_STEER, SAAB_9000_RIDE_HEIGHT, SAAB_9000_TRACK_HALF, VOLVO_240_AXLE_Z, VOLVO_240_MAX_STEER, VOLVO_240_RIDE_HEIGHT, VOLVO_240_TRACK_HALF, VOLVO_740_AXLE_Z, VOLVO_740_MAX_STEER, VOLVO_740_RIDE_HEIGHT, VOLVO_740_TRACK_HALF, GTI_AXLE_Z, GTI_MAX_STEER, GTI_RIDE_HEIGHT, GTI_TRACK_HALF, TRANSPORTER_AXLE_Z, TRANSPORTER_MAX_STEER, TRANSPORTER_RIDE_HEIGHT, TRANSPORTER_TRACK_HALF, KADETT_AXLE_Z, KADETT_MAX_STEER, KADETT_RIDE_HEIGHT, KADETT_TRACK_HALF, OMEGA_AXLE_Z, OMEGA_MAX_STEER, OMEGA_RIDE_HEIGHT, OMEGA_TRACK_HALF, SIERRA_AXLE_Z, SIERRA_MAX_STEER, SIERRA_RIDE_HEIGHT, SIERRA_TRACK_HALF, ESCORT_AXLE_Z, ESCORT_MAX_STEER, ESCORT_RIDE_HEIGHT, ESCORT_TRACK_HALF,
  POLICE_CAR_AXLE_Z, POLICE_CAR_MAX_STEER, POLICE_CAR_RIDE_HEIGHT, POLICE_CAR_TRACK_HALF, AMBULANCE_AXLE_Z, AMBULANCE_MAX_STEER, AMBULANCE_RIDE_HEIGHT, AMBULANCE_TRACK_HALF, POLICE_VAN_AXLE_Z, POLICE_VAN_MAX_STEER, POLICE_VAN_RIDE_HEIGHT, POLICE_VAN_TRACK_HALF,
  BV206_AXLES_Z, BV206_RIDE_HEIGHT, BV206_TRACK_HALF, CARGO_PLANE_AXLES_Z, CARGO_PLANE_MAIN_FOOT, CARGO_PLANE_MAX_STEER, CARGO_PLANE_NOSE_FOOT, CARGO_PLANE_TRACK_HALF, PBV_AXLES_Z, PBV_RIDE_HEIGHT, PBV_TRACK_HALF, STRF_AXLES_Z, STRF_RIDE_HEIGHT, STRF_TRACK_HALF, STRV122_AXLES_Z, STRV122_RIDE_HEIGHT, STRV122_TRACK_HALF, STRV_AXLES_Z, STRV_RIDE_HEIGHT, STRV_TRACK_HALF, TANK_AXLES_Z, TANK_RIDE_HEIGHT, TANK_TRACK_HALF, PE2_AXLES_Z, PE2_MAIN_FOOT, PE2_MAX_STEER, PE2_TAIL_FOOT, PE2_TRACK_HALF, PLANE_AXLES_Z, PLANE_MAIN_FOOT, PLANE_MAX_STEER, PLANE_TAIL_FOOT, PLANE_TRACK_HALF, SPITFIRE_AXLES_Z, SPITFIRE_MAIN_FOOT, SPITFIRE_MAX_STEER, SPITFIRE_TAIL_FOOT, SPITFIRE_TRACK_HALF, SEAPLANE_AXLES_Z, SEAPLANE_FLOAT_HALF_TRACK, SEAPLANE_MAX_STEER, SEAPLANE_RIDE_HEIGHT,
  SCANNER_AXLE_Z, SCANNER_MAX_STEER, SCANNER_RIDE_HEIGHT, SCANNER_TRACK_HALF,
  ARMY_JEEP_AXLE_Z, ARMY_JEEP_MAX_STEER, ARMY_JEEP_RIDE_HEIGHT, ARMY_JEEP_TRACK_HALF,
} from './consts'
import { KIND_AMBULANCE, KIND_AMV, KIND_ARMY_JEEP, KIND_BUS, KIND_BV206, KIND_CARGO_PLANE, KIND_EPA, KIND_ESCORT, KIND_GOLF_CART, KIND_GTI, KIND_HIMARS, KIND_JEEP, KIND_KADETT, KIND_OMEGA, KIND_PBV, KIND_PE2, KIND_PLANE, KIND_POLICE_CAR, KIND_POLICE_VAN, KIND_SAAB_900, KIND_SAAB_9000, KIND_SCANNER, KIND_SEAPLANE, KIND_SIERRA, KIND_SNOWMOBILE, KIND_SNOWRACER, KIND_SPITFIRE, KIND_SPORTS, KIND_STRF, KIND_STRV, KIND_STRV122, KIND_TANK, KIND_RG32, KIND_TRANSPORTER, KIND_VOLVO_240, KIND_VOLVO_740 } from '@/net/codec'
import { marksOf, TYRES } from '@/render/looks'

/**
 * Where a vehicle's tyres meet the ground and how hard they are sliding, worked out from where the
 * vehicle is drawn. Only effects use it; the physics has its own wheels.
 */

export interface WheelLayout {
  /** Contact points in the body frame, front first, left before right. */
  contacts: readonly (readonly [number, number, number])[]
  /** How many of them, from the front, steer. */
  steered: number
  /** Front wheel angle at full lock, radians. */
  maxSteer: number
  /** How far each steered contact turns, as a share of `maxSteer`; all of it when left out. */
  shares?: readonly number[]
  /** Width of the mark a tyre leaves, metres. */
  width: number
}

function corners(track: number, front: number, back: number, ride: number): (readonly [number, number, number])[] {
  return [[-track, -ride, front], [track, -ride, front], [-track, -ride, back], [track, -ride, back]]
}

/** A car's four wheels; the walker, the hen, the drones and the mortar use the jeep's too (`kinds/`). */
export const JEEP_WHEELS: WheelLayout = { contacts: corners(JEEP_TRACK_HALF, -JEEP_AXLE_Z, JEEP_AXLE_Z, JEEP_RIDE_HEIGHT), steered: 2, maxSteer: JEEP_MAX_STEER, width: marksOf(KIND_JEEP) }
export const ARMY_JEEP_WHEELS: WheelLayout = { contacts: corners(ARMY_JEEP_TRACK_HALF, -ARMY_JEEP_AXLE_Z, ARMY_JEEP_AXLE_Z, ARMY_JEEP_RIDE_HEIGHT), steered: 2, maxSteer: ARMY_JEEP_MAX_STEER, width: marksOf(KIND_ARMY_JEEP) }
export const SPORTS_WHEELS: WheelLayout = { contacts: corners(SPORTS_TRACK_HALF, -SPORTS_AXLE_Z, SPORTS_AXLE_Z, SPORTS_RIDE_HEIGHT), steered: 2, maxSteer: SPORTS_MAX_STEER, width: marksOf(KIND_SPORTS) }
export const SCANNER_WHEELS: WheelLayout = { contacts: corners(SCANNER_TRACK_HALF, -SCANNER_AXLE_Z, SCANNER_AXLE_Z, SCANNER_RIDE_HEIGHT), steered: 2, maxSteer: SCANNER_MAX_STEER, width: marksOf(KIND_SCANNER) }
export const GOLF_CART_WHEELS: WheelLayout = { contacts: corners(GOLF_CART_TRACK_HALF, -GOLF_CART_AXLE_Z, GOLF_CART_AXLE_Z, GOLF_CART_RIDE_HEIGHT), steered: 2, maxSteer: GOLF_CART_MAX_STEER, width: marksOf(KIND_GOLF_CART) }
export const RG32_WHEELS: WheelLayout = { contacts: corners(RG32_TRACK_HALF, RG32_AXLES_Z[0], RG32_AXLES_Z[1], RG32_RIDE_HEIGHT), steered: 2, maxSteer: RG32_MAX_STEER, width: marksOf(KIND_RG32) }
/**
 * How far each of the first `steered` axles of `axles` (front first) turns, as a share of the front one's
 * lock: the server's `Spec::steer_share`, each in proportion to its distance from the middle of the axles
 * that do not steer.
 */
export function steerShares(axles: readonly number[], steered: number): number[] {
  const fixed = axles.slice(steered)
  if (fixed.length === 0) return axles.slice(0, steered).map(() => 1)
  const pivot = fixed.reduce((sum, z) => sum + z, 0) / fixed.length
  return axles.slice(0, steered).map((z) => (pivot - z) / (pivot - axles[0]!))
}

/** The AMV's front axles' shares of the lock. */
export const AMV_STEER_SHARES = steerShares(AMV_AXLES_Z, AMV_STEER_AXLES)

/** The AMV's eight wheels, two to each of its four axles: the front two pairs steer, as in the physics. */
export const AMV_WHEELS: WheelLayout = {
  contacts: AMV_AXLES_Z.flatMap((z) => [[-AMV_TRACK_HALF, -AMV_RIDE_HEIGHT, z] as const, [AMV_TRACK_HALF, -AMV_RIDE_HEIGHT, z] as const]),
  steered: 2 * AMV_STEER_AXLES,
  shares: AMV_STEER_SHARES.flatMap((share) => [share, share]),
  maxSteer: AMV_MAX_STEER,
  width: marksOf(KIND_AMV),
}
/** The HIMARS's six wheels, two to each of its three axles: the front pair steers. */
export const HIMARS_WHEELS: WheelLayout = {
  contacts: HIMARS_AXLES_Z.flatMap((z) => [[-HIMARS_TRACK_HALF, -HIMARS_RIDE_HEIGHT, z] as const, [HIMARS_TRACK_HALF, -HIMARS_RIDE_HEIGHT, z] as const]),
  steered: 2,
  maxSteer: HIMARS_MAX_STEER,
  width: marksOf(KIND_HIMARS),
}
export const EPA_WHEELS: WheelLayout = { contacts: corners(EPA_TRACK_HALF, -EPA_AXLE_Z, EPA_AXLE_Z, EPA_RIDE_HEIGHT), steered: 2, maxSteer: EPA_MAX_STEER, width: marksOf(KIND_EPA) }
/** The period cars of the traffic (VEHICLE-KINDS.md#period-cars). */
export const SAAB_900_WHEELS: WheelLayout = { contacts: corners(SAAB_900_TRACK_HALF, -SAAB_900_AXLE_Z, SAAB_900_AXLE_Z, SAAB_900_RIDE_HEIGHT), steered: 2, maxSteer: SAAB_900_MAX_STEER, width: marksOf(KIND_SAAB_900) }
export const SAAB_9000_WHEELS: WheelLayout = { contacts: corners(SAAB_9000_TRACK_HALF, -SAAB_9000_AXLE_Z, SAAB_9000_AXLE_Z, SAAB_9000_RIDE_HEIGHT), steered: 2, maxSteer: SAAB_9000_MAX_STEER, width: marksOf(KIND_SAAB_9000) }
export const VOLVO_240_WHEELS: WheelLayout = { contacts: corners(VOLVO_240_TRACK_HALF, -VOLVO_240_AXLE_Z, VOLVO_240_AXLE_Z, VOLVO_240_RIDE_HEIGHT), steered: 2, maxSteer: VOLVO_240_MAX_STEER, width: marksOf(KIND_VOLVO_240) }
export const VOLVO_740_WHEELS: WheelLayout = { contacts: corners(VOLVO_740_TRACK_HALF, -VOLVO_740_AXLE_Z, VOLVO_740_AXLE_Z, VOLVO_740_RIDE_HEIGHT), steered: 2, maxSteer: VOLVO_740_MAX_STEER, width: marksOf(KIND_VOLVO_740) }
export const GTI_WHEELS: WheelLayout = { contacts: corners(GTI_TRACK_HALF, -GTI_AXLE_Z, GTI_AXLE_Z, GTI_RIDE_HEIGHT), steered: 2, maxSteer: GTI_MAX_STEER, width: marksOf(KIND_GTI) }
export const TRANSPORTER_WHEELS: WheelLayout = { contacts: corners(TRANSPORTER_TRACK_HALF, -TRANSPORTER_AXLE_Z, TRANSPORTER_AXLE_Z, TRANSPORTER_RIDE_HEIGHT), steered: 2, maxSteer: TRANSPORTER_MAX_STEER, width: marksOf(KIND_TRANSPORTER) }
export const KADETT_WHEELS: WheelLayout = { contacts: corners(KADETT_TRACK_HALF, -KADETT_AXLE_Z, KADETT_AXLE_Z, KADETT_RIDE_HEIGHT), steered: 2, maxSteer: KADETT_MAX_STEER, width: marksOf(KIND_KADETT) }
export const OMEGA_WHEELS: WheelLayout = { contacts: corners(OMEGA_TRACK_HALF, -OMEGA_AXLE_Z, OMEGA_AXLE_Z, OMEGA_RIDE_HEIGHT), steered: 2, maxSteer: OMEGA_MAX_STEER, width: marksOf(KIND_OMEGA) }
export const SIERRA_WHEELS: WheelLayout = { contacts: corners(SIERRA_TRACK_HALF, -SIERRA_AXLE_Z, SIERRA_AXLE_Z, SIERRA_RIDE_HEIGHT), steered: 2, maxSteer: SIERRA_MAX_STEER, width: marksOf(KIND_SIERRA) }
export const ESCORT_WHEELS: WheelLayout = { contacts: corners(ESCORT_TRACK_HALF, -ESCORT_AXLE_Z, ESCORT_AXLE_Z, ESCORT_RIDE_HEIGHT), steered: 2, maxSteer: ESCORT_MAX_STEER, width: marksOf(KIND_ESCORT) }
export const POLICE_CAR_WHEELS: WheelLayout = { contacts: corners(POLICE_CAR_TRACK_HALF, -POLICE_CAR_AXLE_Z, POLICE_CAR_AXLE_Z, POLICE_CAR_RIDE_HEIGHT), steered: 2, maxSteer: POLICE_CAR_MAX_STEER, width: marksOf(KIND_POLICE_CAR) }
export const AMBULANCE_WHEELS: WheelLayout = { contacts: corners(AMBULANCE_TRACK_HALF, -AMBULANCE_AXLE_Z, AMBULANCE_AXLE_Z, AMBULANCE_RIDE_HEIGHT), steered: 2, maxSteer: AMBULANCE_MAX_STEER, width: marksOf(KIND_AMBULANCE) }
export const POLICE_VAN_WHEELS: WheelLayout = { contacts: corners(POLICE_VAN_TRACK_HALF, -POLICE_VAN_AXLE_Z, POLICE_VAN_AXLE_Z, POLICE_VAN_RIDE_HEIGHT), steered: 2, maxSteer: POLICE_VAN_MAX_STEER, width: marksOf(KIND_POLICE_VAN) }
export const BUS_WHEELS: WheelLayout = { contacts: corners(BUS_TRACK_HALF, -BUS_AXLE_Z, BUS_AXLE_Z, BUS_RIDE_HEIGHT), steered: 2, maxSteer: BUS_MAX_STEER, width: marksOf(KIND_BUS) }
/** The snowmobile's two skis, then its track: a wide mark from the middle of the sled to its tail. */
export const SNOWMOBILE_WHEELS: WheelLayout = {
  contacts: [[-SNOWMOBILE_TRACK_HALF, -SNOWMOBILE_RIDE_HEIGHT, -SNOWMOBILE_AXLE_Z], [SNOWMOBILE_TRACK_HALF, -SNOWMOBILE_RIDE_HEIGHT, -SNOWMOBILE_AXLE_Z], [-0.1, -SNOWMOBILE_RIDE_HEIGHT, SNOWMOBILE_AXLE_Z], [0.1, -SNOWMOBILE_RIDE_HEIGHT, SNOWMOBILE_AXLE_Z]],
  steered: 2,
  maxSteer: SNOWMOBILE_MAX_STEER,
  width: marksOf(KIND_SNOWMOBILE),
}
/** The snowracer's one steering ski in the middle, then its two runners: the physics' front pair both stand for the ski. */
export const SNOWRACER_WHEELS: WheelLayout = {
  contacts: [[0, -SNOWRACER_RIDE_HEIGHT, -SNOWRACER_AXLE_Z], [0, -SNOWRACER_RIDE_HEIGHT, -SNOWRACER_AXLE_Z], [-SNOWRACER_TRACK_HALF, -SNOWRACER_RIDE_HEIGHT, SNOWRACER_AXLE_Z], [SNOWRACER_TRACK_HALF, -SNOWRACER_RIDE_HEIGHT, SNOWRACER_AXLE_Z]],
  steered: 2,
  maxSteer: SNOWRACER_MAX_STEER,
  width: marksOf(KIND_SNOWRACER),
}
/** A track lays its mark from end to end; the corners stand in for it. */
export const TRACK_WHEELS: WheelLayout = { contacts: corners(TANK_TRACK_HALF, TANK_AXLES_Z[0], TANK_AXLES_Z[2], TANK_RIDE_HEIGHT), steered: 0, maxSteer: 0, width: marksOf(KIND_TANK) }
/** The Strv S's tracks: a shorter run on the ground than the tank's, under a hull that rides higher. */
export const STRV_TRACKS: WheelLayout = { contacts: corners(STRV_TRACK_HALF, STRV_AXLES_Z[0], STRV_AXLES_Z[2], STRV_RIDE_HEIGHT), steered: 0, maxSteer: 0, width: marksOf(KIND_STRV) }
/** The Strf 90's tracks: shorter and narrower than the tank's. */
/** The Strv 122's tracks: the widest in the game. */
export const STRV122_TRACKS: WheelLayout = { contacts: corners(STRV122_TRACK_HALF, STRV122_AXLES_Z[0], STRV122_AXLES_Z[2], STRV122_RIDE_HEIGHT), steered: 0, maxSteer: 0, width: marksOf(KIND_STRV122) }
/** The Strf 90's tracks: shorter and narrower than the tank's. */
export const STRF_TRACKS: WheelLayout = { contacts: corners(STRF_TRACK_HALF, STRF_AXLES_Z[0], STRF_AXLES_Z[2], STRF_RIDE_HEIGHT), steered: 0, maxSteer: 0, width: marksOf(KIND_STRF) }
/** The Pbv 302's tracks: narrow, under a hull that floats (afloat they mark nothing). */
export const PBV_TRACKS: WheelLayout = { contacts: corners(PBV_TRACK_HALF, PBV_AXLES_Z[0], PBV_AXLES_Z[2], PBV_RIDE_HEIGHT), steered: 0, maxSteer: 0, width: marksOf(KIND_PBV) }
/** The tracks of either of the Bv 206's cars, about that car's middle: wide for its weight. */
export const BV206_TRACKS: WheelLayout = { contacts: corners(BV206_TRACK_HALF, BV206_AXLES_Z[0], BV206_AXLES_Z[1], BV206_RIDE_HEIGHT), steered: 0, maxSteer: 0, width: marksOf(KIND_BV206) }

/** Two wheels on the axle, and the tail skid dragging a narrow mark behind, which stands far higher in the hull as it sits back on it. */
export const PLANE_WHEELS: WheelLayout = {
  contacts: [[-PLANE_TRACK_HALF, -PLANE_MAIN_FOOT, PLANE_AXLES_Z[0]], [PLANE_TRACK_HALF, -PLANE_MAIN_FOOT, PLANE_AXLES_Z[0]], [-0.05, -PLANE_TAIL_FOOT, PLANE_AXLES_Z[1]], [0.05, -PLANE_TAIL_FOOT, PLANE_AXLES_Z[1]]] as const,
  steered: 2,
  maxSteer: PLANE_MAX_STEER,
  width: marksOf(KIND_PLANE),
}

/** The Spitfire's: two main wheels, and the tail wheel, which stands far higher in the hull as it sits back on it. */
export const SPITFIRE_WHEELS: WheelLayout = {
  contacts: [[-SPITFIRE_TRACK_HALF, -SPITFIRE_MAIN_FOOT, SPITFIRE_AXLES_Z[0]], [SPITFIRE_TRACK_HALF, -SPITFIRE_MAIN_FOOT, SPITFIRE_AXLES_Z[0]], [-0.05, -SPITFIRE_TAIL_FOOT, SPITFIRE_AXLES_Z[1]], [0.05, -SPITFIRE_TAIL_FOOT, SPITFIRE_AXLES_Z[1]]] as const,
  steered: 2,
  maxSteer: SPITFIRE_MAX_STEER,
  width: marksOf(KIND_SPITFIRE),
}

/** The Pe-2's: two main wheels far apart under its engines, and the tail wheel, which stands higher in the hull. */
export const PE2_WHEELS: WheelLayout = {
  contacts: [[-PE2_TRACK_HALF, -PE2_MAIN_FOOT, PE2_AXLES_Z[0]], [PE2_TRACK_HALF, -PE2_MAIN_FOOT, PE2_AXLES_Z[0]], [-0.05, -PE2_TAIL_FOOT, PE2_AXLES_Z[1]], [0.05, -PE2_TAIL_FOOT, PE2_AXLES_Z[1]]] as const,
  steered: 2,
  maxSteer: PE2_MAX_STEER,
  width: marksOf(KIND_PE2),
}

/** The transport's: the pair in its nose, which steer, and the two pairs in the fairings at its sides. */
export const CARGO_PLANE_WHEELS: WheelLayout = {
  contacts: [[-0.2, -CARGO_PLANE_NOSE_FOOT, CARGO_PLANE_AXLES_Z[0]], [0.2, -CARGO_PLANE_NOSE_FOOT, CARGO_PLANE_AXLES_Z[0]], [-CARGO_PLANE_TRACK_HALF, -CARGO_PLANE_MAIN_FOOT, CARGO_PLANE_AXLES_Z[1]], [CARGO_PLANE_TRACK_HALF, -CARGO_PLANE_MAIN_FOOT, CARGO_PLANE_AXLES_Z[1]]] as const,
  steered: 2,
  maxSteer: CARGO_PLANE_MAX_STEER,
  width: marksOf(KIND_CARGO_PLANE),
}

/** The seaplane's small wheels, a pair on each pontoon. */
export const SEAPLANE_WHEELS: WheelLayout = {
  contacts: corners(SEAPLANE_FLOAT_HALF_TRACK, SEAPLANE_AXLES_Z[0], SEAPLANE_AXLES_Z[1], SEAPLANE_RIDE_HEIGHT),
  steered: 2,
  maxSteer: SEAPLANE_MAX_STEER,
  width: marksOf(KIND_SEAPLANE),
}

/** How hard a tyre is seen to slide (`looks::tyres::SLIP`, which says what each number is). */
const SLIP = TYRES.slip

/**
 * How hard a tyre is sliding, 0 gripping to 1 flat out: `sideways` is the speed of its contact
 * point across the wheel, `speed` the vehicle's along its nose and `accel` how fast that changes.
 * `driven` wheels also spin on a hard launch. As `looks::tyres::tyre_slip`, held to its cases
 * (`TYRES.slipChecks`) by `tyres.spec.ts`.
 */
export function tyreSlip(sideways: number, speed: number, accel: number, driven: boolean): number {
  const slide = Math.min(1, Math.max(0, (Math.abs(sideways) - SLIP.grip) / SLIP.slide))
  const braking = -accel * Math.sign(speed)
  const locked = Math.abs(speed) > SLIP.lockSpeed && braking > SLIP.lock ? Math.min(1, (braking - SLIP.lock) / SLIP.lockSpan + SLIP.lockFrom) : 0
  const spun = driven && Math.abs(speed) > SLIP.spinMoving && Math.abs(speed) < SLIP.spinSpeed && accel > SLIP.spin ? Math.min(1, (accel - SLIP.spin) / SLIP.spinSpan + SLIP.spinFrom) : 0
  return Math.max(slide, locked, spun)
}
