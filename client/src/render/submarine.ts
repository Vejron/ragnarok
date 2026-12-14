import { Group, Material as Plain, Mesh, Quat, Vec3, boxGeometry, cylinderGeometry, quadGeometry, type Node, type XYZ } from '@ragnarok/engine'
import type { VehicleModel } from './car'
import { ModelFile, parseModel, plainMaterial, unlitMaterial } from './models'
import { followSpeed, propOf, propSpeed } from './looks'
import type { Sub } from '@/entities/units'
import { KIND_SUBMARINE, SUB_MAST_UP } from '@/net/codec'
import { SUB_HALF_EXTENTS, SUB_MAST_HEIGHT, SUB_SAIL_HALF, SUB_SAIL_Z, SUB_TUBE_AT } from '@/sim/consts'

/** How its screw turns (`KindLook.prop`). */
const SCREW = propOf(KIND_SUBMARINE)

const [, HY] = SUB_HALF_EXTENTS
/** The sail's top, in the hull frame. */
const SAIL_TOP = HY + 2 * SUB_SAIL_HALF[1]
/** How far the periscope stands out of the sail when it is raised, metres, and how quickly it rises or sinks, per second. */
const MAST_OUT = SUB_MAST_HEIGHT - SAIL_TOP
const MAST_RATE = 2.5
/** How far a tube's round lid swings up from shut when the tube is empty, radians. */
const LID_OPEN = 1.7
/** How quickly a lid swings, per second. */
const LID_RATE = 4
/** How long a tube goes on smoking after its missile has left, seconds. */
export const TUBE_SMOKES = 3.5

/**
 * The lens's glint, which gives a raised periscope away from afar: its size up close, metres, and the
 * least it shrinks to on screen further off, as a share of its distance (about four pixels at 1080p).
 * Nearer the camera than `GLINT_HIDDEN` metres (the officer's own eye) it is not drawn.
 */
const GLINT_SIZE = 0.35
const GLINT_ANGLE = 0.0045
const GLINT_HIDDEN = 3
/** How bright the glint is seen from behind the lens, and how sharply it brightens towards straight down it, 0..1 and a power. */
const GLINT_BACK = 0.3
const GLINT_SHARP = 3
/**
 * The feather the mast throws where it cuts the water: the foam collar round it, metres across, and
 * the streak trailing behind, metres wide, metres long for each m/s it moves and at most.
 */
const COLLAR = 0.9
const STREAK_WIDTH = 0.7
const STREAK_PER_SPEED = 1.6
const STREAK_MOST = 14
/** Slower than this, m/s, the mast leaves no streak, only its collar. */
const STREAK_SPEED = 0.5

/**
 * `submarine.glb` (built by `tools/vehicles/build_submarine.py`): the boat, its screw (`prop`), its
 * periscope lowered into the sail (`periscope`) and the lids of its launch tubes (`lid_0` to `lid_3`). Its
 * running lights (`port_lamp`, `starboard_lamp`) are unlit.
 */
export const SUBMARINE_MODEL = new ModelFile('submarine', (data) => parseModel(data, (source) => (source.name.endsWith('_lamp') ? unlitMaterial(source) : plainMaterial(source)), { merge: true }))

const GLINT = quadGeometry(1, 1)
/** A flat disc of foam, and a flat streak a metre long running back from its front edge along +Z. */
const FOAM_DISC = cylinderGeometry(0.5, 0.5, 0.02, 14)
const FOAM_STREAK = boxGeometry(1, 0.02, 1)
FOAM_STREAK.translate(0, 0, 0.5)

/** Where the camera is and the water's surface under the mast, as `setSub` needs them to draw the glint and the feather. */
export interface SubView {
  camera: Readonly<XYZ>
  /** The water's surface height at a point, metres, not finite where there is none. */
  waterAt(x: number, z: number): number
}

const lensAt = new Vec3()
const lensFacing = new Vec3()
const mastAt = new Vec3()
const toCamera = new Vec3()
const facing = new Quat()
const unturn = new Quat()
const FACE = { x: 0, y: 0, z: 1 }

/**
 * A small diesel-electric submarine in the Swedish manner: a round grey hull, red under, with an
 * elliptical bow and a long tapering stern, a flat casing along its back, an aerofoil sail carrying
 * its diving planes, four tail fins in an X and a bronze screw. Its periscope rises out of the sail
 * while its officer is at it (`SUB_MAST_UP`) and turns with their look; behind the sail the round
 * lids of its four launch tubes stand open while a tube is empty and shut again once it is loaded,
 * and a tube that has just fired smokes for a while. The screw turns while its captain is aboard.
 */
export class SubmarineModel implements VehicleModel {
  readonly root = new Group()
  /** The periscope: its mast slides up and down inside the sail and turns about its own axis. */
  readonly periscope: Node
  private readonly screw: Node
  /** Each tube's lid, hinged at its forward edge. */
  readonly lids: Node[]
  /** The tubes that were loaded when it was last drawn, to tell a launch by; `null` before it has been. */
  private loaded: number | null = null
  private launched: number[] = []
  /** How long each tube still smokes from its last launch, seconds. */
  readonly smoking: number[] = SUB_TUBE_AT.map(() => 0)
  /** How far the periscope is out of the sail, 0..1, and each lid is open, 0..1, as drawn. */
  private raised = 0
  private readonly open = SUB_TUBE_AT.map(() => 0)
  private manned = false
  /** How fast its screw is drawn turning, rad/s. */
  private screwSpeed = 0
  private last = performance.now()
  /** The lens's glint, turned to the camera each frame; unfogged, so it shows as far as the submarine is sent. */
  readonly glint: Mesh
  private readonly shine = new Plain({ color: 0xfff4d8, emissive: 0xfff0c8, lit: false, blend: 'additive', opacity: 1, depthWrite: false, fog: false })
  /** The foam round the mast where it cuts the water, and the streak it trails as the boat moves. */
  readonly collar: Mesh
  readonly streak: Mesh
  private readonly foam = new Plain({ color: 0xf2f8fb, lit: false, blend: 'alpha', opacity: 0.85, depthWrite: false })
  /** Where the mast was last frame, in the world, to tell how fast it moves through the water. */
  private readonly mastWas = new Vec3()
  private mastKnown = false
  private wave = 0

  constructor(_id: number) {
    const model = SUBMARINE_MODEL.clone()
    this.root.add(model)
    this.screw = model.getObjectByName('prop')!
    this.periscope = model.getObjectByName('periscope')!
    this.lids = SUB_TUBE_AT.map((_, tube) => model.getObjectByName(`lid_${tube}`)!)

    // What gives the raised periscope away: the lens's glint and the feather of foam round the mast.
    this.glint = new Mesh(GLINT, this.shine)
    this.collar = new Mesh(FOAM_DISC, this.foam)
    this.streak = new Mesh(FOAM_STREAK, this.foam)
    for (const mesh of [this.glint, this.collar, this.streak]) {
      mesh.castShadow = false
      mesh.visible = false
      this.root.add(mesh)
    }
  }

  /**
   * Raises and turns the periscope and swings the lids from the snapshot's `sub`, easing over `dt`
   * seconds. Seen from `view`, a raised periscope glints and throws a feather of foam. Called after
   * `update`, so the hull is where it is drawn.
   */
  setSub(sub: Sub | null, dt: number, view: SubView | null = null) {
    const step = Math.min(1, Math.max(0, dt))
    // A tube that was loaded and is not any more has just fired.
    this.smoking.forEach((left, tube) => (this.smoking[tube] = Math.max(0, left - step)))
    if (sub !== null && this.loaded !== null) {
      for (let tube = 0; tube < SUB_TUBE_AT.length; tube++) {
        if ((this.loaded & ~sub.tubes & (1 << tube)) === 0) continue
        this.launched.push(tube)
        this.smoking[tube] = TUBE_SMOKES
      }
    }
    this.loaded = sub?.tubes ?? null
    const up = sub !== null && (sub.flags & SUB_MAST_UP) !== 0
    this.raised = up ? Math.min(1, this.raised + (MAST_RATE / MAST_OUT) * step) : Math.max(0, this.raised - (MAST_RATE / MAST_OUT) * step)
    this.periscope.position.y = SAIL_TOP - MAST_OUT + this.raised * MAST_OUT
    this.periscope.visible = this.raised > 0.01
    if (sub) this.periscope.rotation.y = sub.scope
    this.lids.forEach((lid, tube) => {
      const empty = sub !== null && (sub.tubes & (1 << tube)) === 0
      const was = this.open[tube]!
      this.open[tube] = empty ? Math.min(1, was + LID_RATE * step) : Math.max(0, was - LID_RATE * step)
      // Swung up and over towards the bow.
      lid.rotation.x = -this.open[tube]! * LID_OPEN
    })
    this.giveAway(view, step)
  }

  /** The tubes that have fired since this was last asked. */
  takeLaunches(): number[] {
    const launched = this.launched
    this.launched = []
    return launched
  }

  /** The mouth of `tube` in the world, as the boat is drawn, and the way it points. */
  tubeMouth(tube: number): { at: XYZ; up: XYZ } {
    const [x, y, z] = SUB_TUBE_AT[tube]!
    const at = mastAt.set(x, y, z).applyQuaternion(this.root.quaternion).add(this.root.position)
    const up = lensFacing.set(0, 1, 0).applyQuaternion(this.root.quaternion)
    return { at: { x: at.x, y: at.y, z: at.z }, up: { x: up.x, y: up.y, z: up.z } }
  }

  /**
   * The raised periscope seen from afar: its lens catches the light, brightest looking straight down
   * it and never smaller on screen than a few pixels, and where its mast cuts the water it wears a
   * collar of foam and trails a white streak as the boat moves.
   */
  private giveAway(view: SubView | null, dt: number) {
    if (this.raised <= 0.01 || view === null) {
      this.glint.visible = this.collar.visible = this.streak.visible = false
      this.mastKnown = false
      return
    }
    const { root } = this
    const yaw = this.periscope.rotation.y
    const sin = Math.sin(yaw), cos = Math.cos(yaw)
    const head = this.periscope.position.y + MAST_OUT + 0.08
    // The lens, in the hull's frame and then the world's, and the way it looks.
    const x = -0.22 * sin, z = SUB_SAIL_Z - 0.22 * cos
    lensAt.set(x, head, z).applyQuaternion(root.quaternion).add(root.position)
    lensFacing.set(-sin, 0, -cos).applyQuaternion(root.quaternion)
    toCamera.set(view.camera.x - lensAt.x, view.camera.y - lensAt.y, view.camera.z - lensAt.z)
    const distance = toCamera.length()
    this.glint.visible = distance > GLINT_HIDDEN
    if (this.glint.visible) {
      toCamera.multiplyScalar(1 / distance)
      const down = Math.max(0, lensFacing.x * toCamera.x + lensFacing.y * toCamera.y + lensFacing.z * toCamera.z)
      this.wave += dt * 7
      const twinkle = 0.85 + 0.15 * Math.sin(this.wave) * Math.sin(this.wave * 2.3)
      this.shine.opacity = this.raised * twinkle * (GLINT_BACK + (1 - GLINT_BACK) * down ** GLINT_SHARP)
      // Turned to the camera in the world, so in the hull's frame its turn undoes the hull's.
      facing.setFromUnitVectors(FACE, toCamera)
      this.glint.quaternion.copy(unturn.copy(root.quaternion).invert().multiply(facing))
      this.glint.position.set(x, head, z)
      this.glint.scale.setScalar(Math.max(GLINT_SIZE, distance * GLINT_ANGLE) * (0.6 + 0.4 * down))
    }

    // The feather, only while the water stands between the sail's top and the head: the mast alone cuts it.
    const mast = mastAt.set(0, 0, SUB_SAIL_Z).applyQuaternion(root.quaternion).add(root.position)
    const waterline = view.waterAt(mast.x, mast.z) - mast.y
    const wet = Number.isFinite(waterline) && waterline > SAIL_TOP && waterline < head
    const speed = this.mastKnown && dt > 0 ? Math.hypot(mast.x - this.mastWas.x, mast.z - this.mastWas.z) / dt : 0
    lensFacing.set(0, 0, -1).applyQuaternion(root.quaternion)
    const ahead = (mast.x - this.mastWas.x) * lensFacing.x + (mast.z - this.mastWas.z) * lensFacing.z >= 0
    this.mastWas.copy(mast)
    this.mastKnown = true
    this.collar.visible = wet
    this.streak.visible = wet && speed > STREAK_SPEED
    if (!wet) return
    // Wider further off, so it still reads as a white fleck at a few hundred metres.
    const spread = Math.max(1, (distance * GLINT_ANGLE) / STREAK_WIDTH)
    this.collar.position.set(0, waterline + 0.02, SUB_SAIL_Z)
    this.collar.scale.set(COLLAR * spread, 1, COLLAR * spread)
    if (this.streak.visible) {
      // It runs back from the mast the way the boat came.
      this.streak.position.set(0, waterline + 0.015, SUB_SAIL_Z)
      this.streak.rotation.y = ahead ? 0 : Math.PI
      this.streak.scale.set(STREAK_WIDTH * spread, 1, Math.min(STREAK_MOST, speed * STREAK_PER_SPEED))
    }
  }

  update(position: readonly [number, number, number], rotation: readonly [number, number, number, number], _steer: number, seats: readonly number[]) {
    this.root.position.set(...position)
    this.root.quaternion.set(...rotation)
    this.manned = (seats[0] ?? 0) !== 0
    const now = performance.now()
    const dt = Math.min(0.1, (now - this.last) / 1000)
    this.last = now
    // Its screw turns steadily while a captain is at the helm (`looks::spin`).
    const { up, down } = SCREW
    this.screwSpeed = followSpeed(this.screwSpeed, propSpeed(SCREW, this.manned, false, 0), up, down, dt)
    this.screw.rotation.z += this.screwSpeed * dt
  }

  /** Frees what this submarine owns; the model's shared parts stay. */
  dispose() {
    for (const material of [this.shine, this.foam]) material.dispose()
    this.root.removeFromParent()
  }
}
