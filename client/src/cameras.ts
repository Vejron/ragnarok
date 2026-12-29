/**
 * Where the camera goes while the local player sits in a vehicle: one rig per way of following
 * (`Rig` in `seats.ts`), picked by the seat. A rig is entered when the player takes the seat (it turns
 * the look to where the seat points), placed every frame, and left when they get up, so what each
 * remembers between frames is its own rather than a flag per seat in the game loop.
 */

import { Quaternion, Vector3 } from '@ragnarok/engine'
import { lookDir } from '@/aimline'
import { clamp } from '@/math'
import { wrapAngle } from '@/net/codec'
import type { Placed } from '@/entities/presenters/vehicles'
import type { Turret } from '@/entities/units'
import type { VehicleModel } from '@/render/car'
import type { ChaseView } from '@/render/chase'
import { isLobGun } from '@/render/mortar'
import { CAMERA_HEIGHT, PLANE_CAMERA_HEIGHT, PLANE_DISTANCE, AIM_DISTANCE_SCALE, TITAN_AIM_UP, TITAN_PIVOT_UP, type Scene, type Zoom } from '@/render/scene'
import { StrvModel } from '@/render/strvs'
import { Cb90Model } from '@/render/cb90'
import { SkuaModel } from '@/render/skua'
import { cockpitEye, TitanModel } from '@/render/titan'
import { titanHeadTurn } from '@/sim/wasm/sim'
import { TankModel } from '@/render/tank'
import type { VehicleFx } from '@/render/tyres'
import { TuppModel } from '@/render/tupp'
import { WalkerModel } from '@/render/walker'
import { PASSENGER_DISTANCE, ROOF_AIM_BACK, ROOF_AIM_UP, STRV_AIM_BACK, STRV_AIM_UP, WALKER_AIM_BACK, WALKER_AIM_UP, SKUA_TORSO_LIMIT, SKUA_ARM_PITCH_MIN, SKUA_ARM_PITCH_MAX, PASSENGER_HEIGHT, PASSENGER_SHOULDER, GRAVITY, PLANE_CRUISE_SPEED, SIGHT_EYE_UP, STRV_BARREL_MAX, STRV_BARREL_MIN, SUB_MAST_HEIGHT, SUB_SAIL_Z, TITAN_HEAD_TURN, TITAN_HEAD_UP, TUPP_HEAD_LIMIT, TUPP_HEAD_PITCH_MAX, TUPP_HEAD_PITCH_MIN, WALKER_GUN_PITCH_MAX, WALKER_GUN_PITCH_MIN, WALKER_TORSO_LIMIT } from '@/sim/consts'
import type { InputController } from '@/sim/input'
import type { CarAt } from '@/sim/rear'
import { vehicleDef } from '@/sim/vehicles'
import { layTube } from '@/sim/lob'
import type { Rig, SeatView } from '@/seats'

/** How quickly a plane's camera follows the mouse's aim, per second, how far it pulls back at cruise speed (m) and how much of the plane's roll it takes. */
const PLANE_VIEW_EASE = 5
const PLANE_PULLBACK = 3
const PLANE_VIEW_ROLL = 0.3
/** How quickly the view behind an aircraft rolls after the roll it wants, per second, and the height of the aircraft's top (its up's y) above which the view keeps mostly to the horizon: past it, rolling on to its side or back, the view rolls with it. */
const PLANE_VIEW_ROLL_EASE = 4
const PLANE_VIEW_UPRIGHT = 0.3
/**
 * A plane's bomb sight: how far under the plane's centre its lens is, metres, and the shallowest it
 * tilts, radians below the horizon (about 20°). It tilts down to straight below.
 */
const BOMBSIGHT_EYE_DOWN = 1.2
const BOMBSIGHT_MIN_TILT = 0.35
/** How quickly a helicopter pilot's view follows the mouse, per second, and how far up or down it may look, radians. */
const PILOT_VIEW_EASE = 8
const PILOT_PITCH = 1.2
/** How far the view shakes passing through translational lift, metres, and how fast, per second. */
const ETL_SHUDDER = 0.05
const ETL_SHUDDER_HZ = 11
/** The sight sits this far above the gun's pivot, on the mantlet. */
const SIGHT_RAY_START = 6
const SIGHT_RANGE_MAX = 1500
/** How quickly a mortar's view swings between behind the gun and over it, per second. */
const LAY_EASE = 6
/** How far the view over a mortar looks down, radians: nearly straight down, with up on the screen the bearing it was laid along. */
const LAY_PITCH = -1.48
/** How high the view over a mortar's mark hangs, metres. It follows the mark, not the gun, so it need not rise to keep both on the screen. */
const LAY_HEIGHT = 90
/** The ray that finds the ground under a mortar's mark starts this far above the gun, metres, and looks twice as far down. */
const LAY_RAY_UP = 300

/** `0` at `low`, `1` at `high`, smoothly in between. */
const smoothstep = (low: number, high: number, x: number) => {
  const t = Math.min(1, Math.max(0, (x - low) / (high - low)))
  return t * t * (3 - 2 * t)
}

/** How far through the band of translational lift around `etl` m/s a speed is, as the sim's `clean_band`. */
export const etlBand = (speed: number, etl: number) => smoothstep(0.3 * etl, 0.6 * etl, speed) * (1 - smoothstep(0.8 * etl, 1.3 * etl, speed))

/**
 * How a Titan's head is turned from its hull, `[yaw, pitch]` in radians (+ left, + up), to follow a look
 * along `yaw` and `pitch` from a hull turned by `rotation`, within what its neck allows
 * (`client_core::titan::head_turn`, as the server's `titans::turn_head` turns it).
 */
function headTurn(yaw: number, pitch: number, rotation: readonly [number, number, number, number]): [number, number] {
  const [turnYaw, turnPitch] = titanHeadTurn(yaw, pitch, ...rotation)
  return [turnYaw!, turnPitch!]
}

/** A mounted gun the camera can sit behind: a tank's, a helicopter's nose gun, a plane's ring, a Pak's. */
interface Barrel {
  root: VehicleModel['root']
  barrel(): { origin: Vector3; direction: Vector3 }
}
const hasBarrel = (model: VehicleModel | undefined): model is VehicleModel & Barrel => model !== undefined && 'barrel' in model

/** What a rig is told each frame about the seat the local player is in. */
export interface Seated {
  now: number
  dt: number
  vehicle: number
  seat: SeatView
  ride: Placed
  model: VehicleModel | undefined
  motion: VehicleFx | undefined
  /** How far behind the vehicle the camera sits. */
  distance: number
  /** Aim held at a gun with a sight. */
  sighted: boolean
  /** Looking down a scoped gun in hand. */
  scoped: boolean
  /** How far the camera has eased in over the shoulder, 0..1. */
  aimBlend: number
  /** The chase camera's lean, distance and shake, for a seat that has it. */
  chase: ChaseView | null
  /** Aim is held (the right mouse button, or on screen). */
  aimHeld: boolean
  /** Where the local player's head is, when they show in their seat. */
  head: Vector3 | null
  /** The rear car of a vehicle built of two, for a seat in that; null for any other. */
  behind?: CarAt | null
  /** Looking in first person (B): from the seat's eye, or through a gun's sight. */
  firstPerson: boolean
}

/** How far a periscope tilts up or down, radians, and how far over its head the eye is, metres, clear of its own lens. */
const PERISCOPE_PITCH = 0.35
const PERISCOPE_EYE_UP = 0.15

/** How far down a Titan's pilot looks from its cockpit, radians: further than its head turns (69°, `TITAN_HEAD_DOWN`), to see its own feet and fists. */
const COCKPIT_DOWN = 1.45

/**
 * In first person, where the eye is in a hull whose crew does not show and whose seat names no `eye`:
 * this far over the top of its box, metres, and this share of its half-length ahead of the middle, as a
 * head out of a hatch would be.
 */
const HATCH_UP = 0.3
const HATCH_AHEAD = 0.4

const UP = new Vector3(0, 1, 0)
const RIGHT = new Vector3(1, 0, 0)

type RigName = Rig['name']

interface RigImpl {
  /** The player takes the seat. */
  enter?(c: Seated): void
  frame(c: Seated): void
  /** The player leaves the seat. */
  leave?(now: number): void
}

export class Cameras {
  /** Which of a loitering drone's two cameras its pilot watches; aim (right-click) swaps them. */
  loiterCam: 'forward' | 'down' = 'forward'
  /** `performance.now()` when the local player's drone feed last cut out, for a burst of static. */
  feedLostAt = -Infinity
  /** The local player, flying a plane, looks down its bomb sight (aim held). */
  bombsighting = false
  /** Where a field mortar's gunner laying it from above has put the mark, or null when nobody is. */
  layMark: Vector3 | null = null
  private wasAimHeld = false
  /** The seat the camera is in, by vehicle and seat, and its rig. */
  private current: { key: string; name: RigName; rig: RigImpl } | null = null
  private readonly rigs: Record<RigName, RigImpl>

  constructor(
    private readonly scene: Scene,
    private readonly input: InputController,
    private readonly castRay: (origin: [number, number, number], direction: [number, number, number], max: number) => { t: number } | null,
  ) {
    this.rigs = { drive: this.drive(), gun: this.gun(), fpv: this.fpv(), aviator: this.aviator(), pilot: this.pilot(), tanker: this.tanker(), walker: this.walker(), titan: this.titan(), pintle: this.pintle(), mortar: this.mortar(), passenger: this.passenger(), periscope: this.periscope() }
  }

  /** The rig the camera is in, if the local player is seated. */
  get rig(): RigName | null {
    return this.current?.name ?? null
  }

  /**
   * The lens for the frame: a drone's (its belly camera, on a loitering drone's pilot's fresh aim
   * press), a gun's sight, a scope, or aiming over the shoulder. `onFoot` is the view behind the shoulder
   * of somebody on foot, which has a lens of its own, aiming or not.
   */
  zoom(seat: SeatView | null, aimHeld: boolean, sighted: boolean, scoped: boolean, aiming: boolean, onFoot = false): Zoom {
    const fpv = seat?.rig.name === 'fpv' ? seat.rig : null
    if (fpv?.belly && aimHeld && !this.wasAimHeld) this.loiterCam = this.loiterCam === 'forward' ? 'down' : 'forward'
    this.wasAimHeld = aimHeld
    if (fpv) return fpv.belly && this.loiterCam === 'down' ? 'down' : 'fpv'
    // A plane with a bomb rack looks down its bomb sight; an Ion has none.
    if (seat?.rig.name === 'aviator' && seat.arc === 'bombs' && aimHeld) return 'down'
    return sighted ? 'sight' : scoped ? 'scope' : onFoot ? 'foot' : aiming ? 'aim' : 'none'
  }

  /** Places the camera for the local player in seat `index` of vehicle `c.vehicle`. */
  seated(c: Seated, index: number) {
    const key = `${c.vehicle}:${index}`
    const name = c.seat.rig.name
    if (this.current?.key !== key || this.current.name !== name) {
      this.leave(c.now)
      this.current = { key, name, rig: this.rigs[name] }
      this.current.rig.enter?.(c)
    }
    this.scene.gunsight.hide()
    this.current.rig.frame(c)
  }

  /** The local player is not seated: whatever rig they were in is left. */
  leave(now: number) {
    this.current?.rig.leave?.(now)
    this.current = null
    this.scene.gunsight.hide()
  }

  /**
   * Behind the vehicle, easing round behind it when the mouse rests; the chase camera leans, pulls back and
   * shakes. In first person, from the seat's eye: the look turns, tilts and rolls with the hull, and eases
   * back ahead when the mouse rests.
   */
  private drive(): RigImpl {
    // The way the hull faced a frame ago, radians, or null on taking the seat.
    let facing: number | null = null
    return {
      enter: () => {
        facing = null
      },
      frame: (c) => {
        const { ride, dt, distance, chase } = c
        const { yaw: ahead } = c.behind ?? ride
        const turned = facing === null ? 0 : wrapAngle(ahead - facing)
        facing = ahead
        if (c.firstPerson) {
          this.input.yaw += turned
          this.input.followYaw(ahead, dt)
          this.fromHull(c, this.seatEye(c))
          return
        }
        this.input.followYaw(ride.yaw, dt)
        const yaw = this.input.yaw + (chase?.lean ?? 0)
        this.scene.follow([ride.x, ride.y + 0.4, ride.z], yaw, this.input.pitch, distance + (chase?.distance ?? 0), 0, CAMERA_HEIGHT, chase?.shake)
      },
    }
  }

  /** Behind and above a mounted gun, looking along the barrel's line, and kept within its travel. */
  private gun(): RigImpl {
    let aimed = false
    return {
      enter: () => {
        aimed = false
      },
      frame: (c) => {
        const { ride, model, seat, sighted } = c
        if (seat.rig.name !== 'gun' || !hasBarrel(model)) return this.rigs.drive.frame(c)
        const rig = seat.rig
        if (!aimed && ride.turret) {
          // Take the seat looking where the barrel points.
          this.lookAlong(model, ride.turret)
          aimed = true
        }
        this.limitGun(model, rig.hull[0], rig.hull[1], rig.hull[2], rig.hull[3] ?? 0)
        const { origin } = model.barrel()
        const [back, up, level] = rig.eye ?? []
        if (sighted) this.sightFrom(origin, this.input.yaw, this.input.pitch)
        else if (c.firstPerson && rig.inside) this.fromGlass(model, rig.inside)
        else if (c.firstPerson) this.overSight(origin)
        else this.scene.aimFrom([origin.x, origin.y, origin.z], this.input.yaw, this.input.pitch, back, up, level)
      },
    }
  }

  /** Through a drone's camera: the look is where it heads, so it turns to follow, and the view banks with it. */
  private fpv(): RigImpl {
    let hidden: VehicleModel | null = null
    return {
      enter: ({ ride }) => {
        this.input.yaw = ride.yaw
        this.input.pitch = 0
        this.loiterCam = 'forward'
      },
      frame: ({ ride, model, seat }) => {
        if (seat.rig.name !== 'fpv') return
        const belly = seat.rig.belly === true
        this.input.clampPitch(seat.rig.pitch[0], seat.rig.pitch[1])
        let bank = 0
        // A loitering drone's cameras sit in its nose and under its belly; an FPV drone's is at its centre.
        const eye = new Vector3(0, belly ? (this.loiterCam === 'down' ? -0.35 : 0) : 0.05, belly && this.loiterCam === 'forward' ? -1.7 : 0)
        if (model) {
          const right = new Vector3(1, 0, 0).applyQuaternion(model.root.quaternion)
          const top = new Vector3(0, 1, 0).applyQuaternion(model.root.quaternion)
          bank = -Math.atan2(-right.y, top.y)
          eye.applyQuaternion(model.root.quaternion)
          // Its own frame would fill the lens.
          model.root.visible = false
          hidden = model
        }
        const at = [ride.x + eye.x, ride.y + eye.y, ride.z + eye.z]
        // The belly camera looks straight down with the drone's heading up the screen; it does not bank.
        if (belly && this.loiterCam === 'down') this.scene.downFrom(at, ride.yaw)
        else this.scene.fpvFrom(at, this.input.yaw, this.input.pitch, bank)
      },
      leave: (now) => {
        this.feedLostAt = now
        // The link is gone but the drone may still be falling: it shows again.
        if (hidden) hidden.root.visible = true
        hidden = null
      },
    }
  }

  /**
   * Through a submarine's periscope: the eye is at its head over the sail, turning all the way round
   * with the look and tilting a little. It sees the murk once the head is under the water.
   */
  private periscope(): RigImpl {
    return {
      enter: ({ ride }) => {
        // Back from flying a missile, or first taking it: look the way the periscope already faces.
        this.input.yaw = ride.yaw + (ride.sub?.scope ?? 0)
        this.input.pitch = 0
      },
      frame: ({ ride, model }) => {
        this.input.clampPitch(-PERISCOPE_PITCH, PERISCOPE_PITCH)
        const head = new Vector3(0, SUB_MAST_HEIGHT + PERISCOPE_EYE_UP, SUB_SAIL_Z)
        if (model) head.applyQuaternion(model.root.quaternion)
        this.scene.scopeFrom([ride.x + head.x, ride.y + head.y, ride.z + head.z], this.input.yaw, this.input.pitch)
      },
    }
  }

  /**
   * Behind a plane or a space fighter. The mouse is the aim and moves at once; the aircraft turns to
   * follow it, and the camera follows the aim at an easy pace, so the circle drifts across the screen as
   * it catches up. The aim is a frame of its own, turned by the mouse about the screen's axes rather
   * than the world's, and its top leans after the aircraft's: pulled back far enough it goes over the
   * top, and the aircraft follows it round a loop. What is sent is still the aim's world yaw and pitch.
   */
  private aviator(): RigImpl {
    // The aim and the top of the screen as it sees it, unit vectors at right angles.
    const look = new Vector3(0, 0, -1)
    const lookUp = new Vector3(0, 1, 0)
    // Where the camera points, easing after the aim, and its top.
    const view = new Vector3(0, 0, -1)
    const viewUp = new Vector3(0, 1, 0)
    // The yaw and pitch last written to the input, so the mouse's move since is what it added to them.
    const sent = [0, 0]
    // The aim must be set again from the input's yaw and pitch, as after the bomb sight.
    let fresh = true
    const turn = new Quaternion()
    const axis = new Vector3()
    const top = new Vector3()
    const wanted = new Vector3()
    // The bomb sight's tilt, radians below the horizon (negative), and the plane hidden while looking through it.
    let tilt = 0
    let hidden: VehicleModel | null = null
    const unsight = () => {
      if (hidden) hidden.root.visible = true
      hidden = null
      this.bombsighting = false
    }
    const send = () => {
      sent[0] = this.input.yaw = Math.atan2(-look.x, -look.z)
      sent[1] = this.input.pitch = Math.asin(clamp(look.y, -1, 1))
    }
    const aimFrom = (yaw: number, pitch: number) => {
      const [x, y, z] = lookDir(yaw, pitch)
      look.set(x, y, z)
      lookUp.copy(UP).addScaledVector(look, -look.y).normalize()
      view.copy(look)
      viewUp.copy(lookUp)
      send()
    }
    return {
      enter: ({ ride }) => {
        this.input.setFreePitch(true)
        aimFrom(ride.yaw, 0)
        fresh = false
      },
      frame: (c) => {
        const { ride, model, motion, dt } = c
        if (c.aimHeld && c.seat.arc === 'bombs') {
          if (!this.bombsighting) {
            // It opens tilted onto where a bomb let go now lands: it falls for √(2h/g) and carries the plane's speed.
            const height = Math.max(1, ride.y - this.scene.groundAt(ride.x, ride.z))
            const ahead = Math.max(0, motion?.forwardSpeed ?? 0) * Math.sqrt((2 * height) / GRAVITY)
            tilt = -Math.atan2(height, ahead)
            this.input.pitch = 0
            this.bombsighting = true
          }
          // The mouse tilts the sight up and down; the plane flies itself level meanwhile, so the look is
          // held dead ahead, ready to fly on straight when the sight is let go.
          tilt = clamp(tilt + this.input.pitch, -Math.PI / 2, -BOMBSIGHT_MIN_TILT)
          this.input.pitch = 0
          this.input.yaw = ride.yaw
          fresh = true
          if (model) {
            model.root.visible = false
            hidden = model
          }
          this.scene.downFrom([ride.x, ride.y - BOMBSIGHT_EYE_DOWN, ride.z], ride.yaw, tilt)
          return
        }
        if (this.bombsighting) unsight()
        if (fresh) {
          aimFrom(this.input.yaw, this.input.pitch)
          fresh = false
        }
        // The mouse turns the aim about the screen's own axes: across about its top, and up about its right.
        const yawBy = wrapAngle(this.input.yaw - sent[0]!)
        const pitchBy = this.input.pitch - sent[1]!
        if (yawBy !== 0) look.applyQuaternion(turn.setFromAxisAngle(lookUp, yawBy))
        if (pitchBy !== 0) {
          turn.setFromAxisAngle(axis.crossVectors(look, lookUp).normalize(), pitchBy)
          look.applyQuaternion(turn)
          lookUp.applyQuaternion(turn)
        }
        // Its top rolls after the one wanted, about the aim: in first person the aircraft's own. Behind it,
        // only part of the aircraft's roll while it flies the right way up, and all of it as it goes past
        // its side and over its back, so the view follows it round a loop.
        top.copy(UP).applyQuaternion(model?.root.quaternion ?? new Quaternion(...ride.rotation))
        if (!c.firstPerson) {
          const upright = clamp(top.y / PLANE_VIEW_UPRIGHT, 0, 1)
          top.multiplyScalar(PLANE_VIEW_ROLL).addScaledVector(UP, (1 - PLANE_VIEW_ROLL) * upright)
        }
        wanted.copy(top).addScaledVector(look, -top.dot(look))
        if (wanted.length() > 0.1) {
          const off = Math.atan2(look.dot(axis.crossVectors(lookUp, wanted)), lookUp.dot(wanted))
          lookUp.applyQuaternion(turn.setFromAxisAngle(look, off * (1 - Math.exp(-PLANE_VIEW_ROLL_EASE * dt))))
        }
        look.normalize()
        lookUp.addScaledVector(look, -lookUp.dot(look)).normalize()
        send()
        const ease = 1 - Math.exp(-PLANE_VIEW_EASE * dt)
        view.lerp(look, ease).normalize()
        viewUp.copy(lookUp).addScaledVector(view, -lookUp.dot(view)).normalize()
        // In first person, from the pilot's seat, along the same easy view.
        if (c.firstPerson) {
          this.scene.fpvAlong(this.seatEye(c), view, viewUp)
          return
        }
        // A little further back the faster it goes.
        const fast = Math.min(1, Math.max(0, (motion?.forwardSpeed ?? 0) / PLANE_CRUISE_SPEED))
        this.scene.chaseAlong([ride.x, ride.y, ride.z], view, viewUp, PLANE_DISTANCE + PLANE_PULLBACK * fast, PLANE_CAMERA_HEIGHT)
      },
      leave: () => {
        unsight()
        this.input.setFreePitch(false)
        fresh = true
      },
    }
  }

  /**
   * Behind a helicopter, looking where the mouse looks: its pedals turn the nose towards that, so the
   * view does not ease back behind the hull the way a car's does. The view takes none of its lean.
   */
  private pilot(): RigImpl {
    const view: [number, number] = [0, 0]
    return {
      enter: ({ ride }) => {
        this.input.yaw = ride.yaw
        this.input.pitch = 0
        view[0] = ride.yaw
        view[1] = 0
      },
      frame: (c) => {
        const { ride, dt, distance, motion, now } = c
        this.input.clampPitch(-PILOT_PITCH, PILOT_PITCH)
        const ease = 1 - Math.exp(-PILOT_VIEW_EASE * dt)
        view[0] += wrapAngle(this.input.yaw - view[0]) * ease
        view[1] += (this.input.pitch - view[1]) * ease
        // In first person, from the pilot's seat, along the same easy view, rolled with the airframe.
        if (c.firstPerson) {
          this.scene.fpvFrom(this.seatEye(c), view[0], view[1], this.bank(c))
          return
        }
        // The airframe shudders as the rotor flies into clean air (the ground speed stands in for the airspeed).
        const speed = motion ? Math.hypot(motion.velocity.x, motion.velocity.z) : 0
        const rotor = vehicleDef(ride.kind).rotor
        const shudder = rotor ? ETL_SHUDDER * etlBand(speed, rotor.etlSpeed) : 0
        const phase = (now / 1000) * ETL_SHUDDER_HZ * Math.PI * 2
        const shake = shudder > 0 ? [shudder * Math.sin(phase), shudder * Math.sin(phase * 1.37 + 1), 0] : undefined
        this.scene.follow([ride.x, ride.y + 0.4, ride.z], view[0], view[1], distance, 0, CAMERA_HEIGHT, shake)
      },
    }
  }

  /**
   * Behind a Strv S's gun, which points along the hull that A/D turn. The mouse looks freely around it
   * and the view eases back behind the barrel when it rests, so the middle of the screen is where the
   * gun points again.
   */
  private tanker(): RigImpl {
    return {
      enter: ({ ride }) => {
        this.input.yaw = ride.yaw
      },
      frame: (c) => {
        const { ride, model, seat, sighted, dt, distance } = c
        const rig: { pitch?: readonly [number, number]; eye?: readonly [number, number] } = seat.rig.name === 'tanker' ? seat.rig : {}
        if (!sighted) this.input.followYaw(ride.yaw, dt)
        const [min, max] = rig.pitch ?? [STRV_BARREL_MIN, STRV_BARREL_MAX]
        this.input.clampPitch(min, max)
        const barrel = model instanceof StrvModel ? model.barrel() : model instanceof Cb90Model ? model.pintleBarrel() : null
        if (barrel) {
          const { origin, direction } = barrel
          const [back, up] = rig.eye ?? [STRV_AIM_BACK, STRV_AIM_UP]
          // The hull aims the gun sideways, so the sight looks the way it points.
          if (sighted) this.input.yaw = Math.atan2(-direction.x, -direction.z)
          if (sighted) this.sightFrom(origin, this.input.yaw, this.input.pitch)
          else if (c.firstPerson) this.overSight(origin)
          else this.scene.aimFrom([origin.x, origin.y, origin.z], this.input.yaw, this.input.pitch, back, up)
        } else if (c.firstPerson) {
          this.fromHull(c, this.seatEye(c))
        } else {
          this.scene.follow([ride.x, ride.y + 0.4, ride.z], this.input.yaw, this.input.pitch, distance, 0, CAMERA_HEIGHT)
        }
      },
    }
  }

  /** Behind a walker's guns or a tupp's eyes: the look is the aim, free of the legs' heading, within the upper body's or the head's travel of it. */
  private walker(): RigImpl {
    return {
      enter: ({ ride }) => {
        this.input.yaw = ride.yaw
        this.input.pitch = 0
      },
      frame: (c) => {
        const { ride, model, distance } = c
        if (model instanceof SkuaModel) {
          // Behind and above its shoulders, twice as far back as a walker's eye, as the server lays its cannon.
          this.limitGun(model, SKUA_TORSO_LIMIT, SKUA_ARM_PITCH_MIN, SKUA_ARM_PITCH_MAX)
          const { origin } = model.barrel()
          if (c.firstPerson) this.overSight(origin)
          else this.scene.aimFrom([origin.x, origin.y, origin.z], this.input.yaw, this.input.pitch, 2 * WALKER_AIM_BACK, WALKER_AIM_UP)
        } else if (model instanceof WalkerModel || model instanceof TuppModel) {
          if (model instanceof WalkerModel) this.limitGun(model, WALKER_TORSO_LIMIT, WALKER_GUN_PITCH_MIN, WALKER_GUN_PITCH_MAX)
          else this.limitGun(model, TUPP_HEAD_LIMIT, TUPP_HEAD_PITCH_MIN, TUPP_HEAD_PITCH_MAX)
          // Behind and above the guns, looking along their line, so the middle of the screen is where they point.
          const { origin } = model.barrel()
          if (c.firstPerson) this.overSight(origin)
          else this.scene.aimFrom([origin.x, origin.y, origin.z], this.input.yaw, this.input.pitch, WALKER_AIM_BACK, WALKER_AIM_UP)
        } else if (c.firstPerson) {
          this.fromHull(c, this.seatEye(c))
        } else {
          this.scene.follow([ride.x, ride.y + 0.4, ride.z], this.input.yaw, this.input.pitch, distance, 0, CAMERA_HEIGHT)
        }
      },
    }
  }

  /**
   * Behind and above a Titan's shoulders: the look is free of where its legs face, and its fists go to
   * what the middle of the screen is on. Its head turns to the look, as far as its neck allows, and an
   * eye in the head (B) rides round with it.
   */
  private titan(): RigImpl {
    // The way the Titan faced a frame ago, radians.
    let facing = 0
    return {
      enter: ({ ride }) => {
        this.input.yaw = ride.yaw
        this.input.pitch = -0.2
        facing = ride.yaw
      },
      frame: (c) => {
        const { ride, distance, model } = c
        const turned = wrapAngle(ride.yaw - facing)
        facing = ride.yaw
        const titan = model instanceof TitanModel ? model : null
        // From its head (B): the eye leans and crouches with the hull and rides round the neck with the
        // head, the look turns with the hull and is the pilot's as far as the neck turns, and the fists
        // still go to the middle of the screen.
        if (c.firstPerson) {
          this.input.yaw = ride.yaw + clamp(wrapAngle(this.input.yaw + turned - ride.yaw), -TITAN_HEAD_TURN, TITAN_HEAD_TURN)
          this.input.clampPitch(-COCKPIT_DOWN, TITAN_HEAD_UP)
          const head = headTurn(this.input.yaw, this.input.pitch, ride.rotation)
          titan?.lookTo(head, true, true)
          const eye = cockpitEye(head, this.input.pitch).applyQuaternion(new Quaternion(...ride.rotation))
          this.scene.scopeFrom([ride.x + eye.x, ride.y + eye.y, ride.z + eye.z], this.input.yaw, this.input.pitch)
          return
        }
        titan?.lookTo(headTurn(this.input.yaw, this.input.pitch, ride.rotation), false)
        this.scene.aimFrom([ride.x, ride.y + TITAN_PIVOT_UP, ride.z], this.input.yaw, this.input.pitch, distance, TITAN_AIM_UP)
      },
    }
  }

  /** Behind a gun on a turret's roof, looking along its line, and kept within its travel of the turret, which pushes the look along when it swings away. */
  private pintle(): RigImpl {
    let aimed = false
    return {
      enter: () => {
        aimed = false
      },
      frame: (c) => {
        const { ride, model, seat } = c
        const barrel = model instanceof TankModel ? model.pintleBarrel() : null
        if (seat.rig.name !== 'pintle' || !barrel || !ride.turret) return this.rigs.drive.frame(c)
        const turret = ride.yaw + ride.turret.yaw
        if (!aimed && ride.pintle) {
          // Take the seat looking where the gun points.
          this.input.yaw = turret + ride.pintle.yaw
          this.input.pitch = ride.pintle.pitch
          aimed = true
        }
        this.input.yaw = turret + clamp(wrapAngle(this.input.yaw - turret), -seat.rig.limit, seat.rig.limit)
        this.input.clampPitch(seat.rig.pitch[0], seat.rig.pitch[1])
        const { origin } = barrel
        if (c.firstPerson) this.overSight(origin)
        else this.scene.aimFrom([origin.x, origin.y, origin.z], this.input.yaw, this.input.pitch, ROOF_AIM_BACK, ROOF_AIM_UP)
      },
    }
  }

  /**
   * Behind a mortar: the mouse sets the bearing, the mount turns to face it, and W and S set the range.
   * With aim held the view rises over a mark on the ground and looks down at it, and the mouse moves the mark over the ground
   * instead: up on the screen (the bearing when aim was taken) is farther, and the tube is laid to land on
   * the mark, its bearing in the look's yaw and its elevation in `layPitch` (`sim/lob`). Letting go swings
   * the view back behind the gun along the bearing, and the dial keeps the range laid.
   */
  private mortar(): RigImpl {
    /** 0 behind the gun, 1 over it. */
    let blend = 0
    let laying = false
    /** The bearing up on the screen while laying, radians. */
    let up = 0
    /** The mark, in the world: it stays put when the gun is shoved back by its own recoil. */
    const mark = new Vector3()
    /** The look's yaw as this rig last set it, so the mouse's turn since can be read off. */
    let setYaw = 0
    /** The look's pitch when aim was taken, given back when it is let go. */
    let lookPitch = 0
    const height = LAY_HEIGHT
    const stop = () => {
      if (laying) this.input.pitch = lookPitch
      laying = false
      this.input.layPitch = null
      this.layMark = null
    }
    return {
      enter: ({ ride }) => {
        blend = 0
        stop()
        if (ride.turret) this.input.yaw = ride.yaw + ride.turret.yaw
      },
      frame: ({ ride, dt, distance, aimHeld, model, head, firstPerson }) => {
        const at = new Vector3(ride.x, ride.y + 0.4, ride.z)
        const gun = isLobGun(model) && ride.turret ? { model, turret: ride.turret } : null
        if (aimHeld && gun && !laying) {
          laying = true
          up = ride.yaw + gun.turret.yaw
          const range = gun.turret.range || gun.model.lob.start
          mark.set(at.x - Math.sin(up) * range, at.y, at.z - Math.cos(up) * range)
          lookPitch = this.input.pitch
          this.input.pitch = 0
          setYaw = this.input.yaw
        } else if (laying && !(aimHeld && gun)) stop()
        if (laying && gun) {
          // The mouse's turn since the last frame moves the mark as it would the middle of a camera this high
          // tilting: right on the screen for a turn right, farther for a tilt up. The look is then put back.
          const turn = wrapAngle(this.input.yaw - setYaw)
          const tilt = this.input.pitch
          this.input.pitch = 0
          const right = -turn * height
          const ahead = tilt * height
          mark.x += Math.cos(up) * right - Math.sin(up) * ahead
          mark.z += -Math.sin(up) * right - Math.cos(up) * ahead
          const pivot = gun.model.barrel().origin
          const dx = mark.x - pivot.x
          const dz = mark.z - pivot.z
          const along = Math.hypot(dx, dz) || 1
          const kept = clamp(along, gun.model.lob.min, gun.model.lob.max)
          mark.x = pivot.x + (dx / along) * kept
          mark.z = pivot.z + (dz / along) * kept
          // What the bomb would land on there: a ray straight down, so a roof counts.
          const top = pivot.y + LAY_RAY_UP
          const hit = this.castRay([mark.x, top, mark.z], [0, -1, 0], LAY_RAY_UP * 2)
          mark.y = hit ? top - hit.t : this.scene.groundAt(mark.x, mark.z)
          const lay = layTube(gun.model.lob, [pivot.x, pivot.y, pivot.z], [mark.x, mark.y, mark.z])
          this.input.yaw = lay.yaw
          setYaw = lay.yaw
          this.input.layPitch = lay.pitch
          this.layMark = mark.clone()
        }
        blend += ((laying ? 1 : 0) - blend) * Math.min(1, dt * LAY_EASE)
        if (blend < 1e-3) {
          blend = 0
          // In first person, from the crew's eyes behind it.
          if (firstPerson && head) this.scene.scopeFrom([head.x, head.y, head.z], this.input.yaw, this.input.pitch)
          else this.scene.follow([at.x, at.y, at.z], this.input.yaw, this.input.pitch, distance, 0, CAMERA_HEIGHT)
          return
        }
        const look = laying ? lookPitch : this.input.pitch
        // Over the mark, so the reticle stays in the middle of the screen; the gun may be off it.
        const centre = at.clone().lerp(mark, blend)
        this.scene.follow(
          [centre.x, centre.y, centre.z],
          this.input.yaw + wrapAngle(up - this.input.yaw) * blend,
          look + (LAY_PITCH - look) * blend,
          distance + (height - distance) * blend,
          0,
          CAMERA_HEIGHT * (1 - blend),
        )
      },
      leave: () => {
        stop()
        blend = 0
      },
    }
  }

  /** Free to look all round and shoot: over their own shoulder, as on foot, from where they sit, or in first person from their eyes. */
  private passenger(): RigImpl {
    return {
      frame: (c) => {
        const { head, scoped, aimBlend } = c
        if (!head) return this.rigs.drive.frame(c)
        const at = [head.x, head.y, head.z]
        if (scoped || c.firstPerson) this.scene.scopeFrom(at, this.input.yaw, this.input.pitch)
        else this.scene.overShoulder(at, this.input.yaw, this.input.pitch, PASSENGER_DISTANCE * (1 - (1 - AIM_DISTANCE_SCALE) * aimBlend), PASSENGER_SHOULDER, PASSENGER_HEIGHT)
      },
    }
  }

  /**
   * Points the look where a hull-mounted gun does. The gun's angles are in the hull frame, the look is in
   * the world's, so the hull's orientation turns one into the other.
   */
  private lookAlong(mount: Barrel, gun: Turret) {
    const flat = Math.cos(gun.pitch)
    const local = new Vector3(-Math.sin(gun.yaw) * flat, Math.sin(gun.pitch), -Math.cos(gun.yaw) * flat)
    const world = local.applyQuaternion(mount.root.quaternion)
    this.input.yaw = Math.atan2(-world.x, -world.z)
    this.input.pitch = Math.asin(clamp(world.y, -1, 1))
  }

  /**
   * Keeps the look within a mounted gun's travel, which is in the hull's frame: the same limits the
   * server applies, so the view never points somewhere the gun cannot follow.
   */
  private limitGun(mount: Pick<Barrel, 'root'>, yawLimit: number, pitchMin: number, pitchMax: number, centre = 0) {
    const flat = Math.cos(this.input.pitch)
    const world = new Vector3(-Math.sin(this.input.yaw) * flat, Math.sin(this.input.pitch), -Math.cos(this.input.yaw) * flat)
    const local = world.applyQuaternion(new Quaternion().copy(mount.root.quaternion).invert())
    // Seen from the middle of the arc, so an arc about the side does not wrap at the tail.
    const yaw = centre + clamp(wrapAngle(Math.atan2(-local.x, -local.z) - centre), -yawLimit, yawLimit)
    const pitch = clamp(Math.asin(clamp(local.y, -1, 1)), pitchMin, pitchMax)
    const limited = new Vector3(-Math.sin(yaw) * Math.cos(pitch), Math.sin(pitch), -Math.cos(yaw) * Math.cos(pitch)).applyQuaternion(mount.root.quaternion)
    this.input.yaw = Math.atan2(-limited.x, -limited.z)
    this.input.pitch = Math.asin(clamp(limited.y, -1, 1))
  }

  /**
   * In first person at a mounted gun: the sight's eye, `SIGHT_EYE_UP` over its pivot at `origin`, looking
   * along the look at the gun's usual field of view. The server lays the gun from the same eye
   * (`gunnery::wanted`), so the middle of the screen is what it is laid on.
   */
  private overSight(origin: Vector3) {
    this.scene.scopeFrom([origin.x, origin.y + SIGHT_EYE_UP, origin.z], this.input.yaw, this.input.pitch)
  }

  /**
   * In first person from a seat in a glass nose: the eye is fixed in the hull at `inside`, and the view
   * keeps to the look, level with the world. The server lays the gun from the same eye
   * (`gunnery::wanted`).
   */
  private fromGlass(model: Pick<Barrel, 'root'>, inside: readonly [number, number, number]) {
    const eye = new Vector3(...inside).applyQuaternion(model.root.quaternion).add(model.root.position)
    this.scene.scopeFrom([eye.x, eye.y, eye.z], this.input.yaw, this.input.pitch)
  }

  /**
   * Where the eye of whoever sits in the seat is, in the world: their head when they show, else the seat's
   * own `eye` in the hull, else over the top of the hull a little ahead of its middle, as from a hatch.
   */
  private seatEye({ head, ride, model, seat }: Seated): [number, number, number] {
    if (head) return [head.x, head.y, head.z]
    const [, hy, hz] = vehicleDef(ride.kind).halfExtents
    const local = new Vector3(...(seat.eye ?? [0, hy + HATCH_UP, -hz * HATCH_AHEAD]))
    const rotation = model?.root.quaternion ?? new Quaternion(...ride.rotation)
    const at = model?.root.position ?? { x: ride.x, y: ride.y, z: ride.z }
    local.applyQuaternion(rotation)
    return [at.x + local.x, at.y + local.y, at.z + local.z]
  }

  /** How far the hull is rolled, radians, + to the right. */
  private bank({ model, ride }: Seated): number {
    const rotation = model?.root.quaternion ?? new Quaternion(...ride.rotation)
    const right = RIGHT.clone().applyQuaternion(rotation)
    const top = UP.clone().applyQuaternion(rotation)
    return -Math.atan2(-right.y, top.y)
  }

  /**
   * From `eye`, fixed to the hull: the look's turn from the way the hull faces and its pitch are taken in
   * the hull's frame, so the view climbs, dips and rolls with it, as from a seat inside.
   */
  private fromHull({ model, ride, behind }: Seated, eye: readonly number[]) {
    const rotation = behind ? new Quaternion(...behind.rotation) : (model?.root.quaternion ?? new Quaternion(...ride.rotation))
    this.scene.scopeFrom(eye, this.input.yaw, this.input.pitch)
    const turn = new Quaternion().setFromAxisAngle(UP, wrapAngle(this.input.yaw - (behind ?? ride).yaw))
    const tilt = new Quaternion().setFromAxisAngle(RIGHT, this.input.pitch)
    this.scene.camera.quaternion.copy(rotation).multiply(turn).multiply(tilt)
  }

  /**
   * Through a gun's sight: an eye `SIGHT_EYE_UP` over the gun's pivot at `origin`, looking along the look,
   * the crosshair in the middle and the range to what it is on. The server lays the gun on what that eye's
   * ray meets, raised for the shell's fall (`gunnery::wanted`), so the crosshair is where it lands.
   */
  private sightFrom(origin: Vector3, yaw: number, pitch: number) {
    const eye: [number, number, number] = [origin.x, origin.y + SIGHT_EYE_UP, origin.z]
    this.scene.scopeFrom(eye, yaw, pitch)
    const look = lookDir(yaw, pitch)
    // The ray starts past the muzzle, so it does not find the gun's own hull.
    const start: [number, number, number] = [eye[0] + look[0] * SIGHT_RAY_START, eye[1] + look[1] * SIGHT_RAY_START, eye[2] + look[2] * SIGHT_RAY_START]
    const hit = this.castRay(start, look, SIGHT_RANGE_MAX)
    this.scene.gunsight.show(this.scene.camera.fov, hit ? hit.t + SIGHT_RAY_START : null)
  }
}
