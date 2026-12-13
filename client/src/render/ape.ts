import { Animator, Group, Mesh, SkinnedMesh, Matrix4, Quaternion, Vector3, parseGlb, type Action, type AnimationClip, type Node } from '@ragnarok/engine'
import { RAGDOLLS } from './looks'
import { APE_CENTRE, APE_EASE, APE_ELBOW, APE_LAID, REACH_LEFT, REACH_RIGHT, STAND_CENTRE } from '@/sim/consts'
import { assetUrl } from '@/assets'
import { weaponOf, type CharacterAsset } from './character'
import { turnWorld } from './ik'
import { FIGURE, litMaterial } from './lit'
import { bend } from './bend'
import type { RagdollBody } from '@/sim/ragdoll'
import { GETUP_BLEND, carry, drive, easeUp, letGo, ragdollSegments, type Carried } from './rigdoll'

const MODEL_URL = assetUrl('models/ape.glb')

/** The ape's model (APE.md): its scene and its clips by name. */
export interface ApeAsset {
  scene: Node
  clips: Map<string, AnimationClip>
}

/** Where an ape's hands are from its place, metres along the world's axes, and which are on something (`REACH_*`). */
export interface Reach {
  lx: number
  ly: number
  lz: number
  rx: number
  ry: number
  rz: number
  flags: number
}

/** Parses a GLB of the ape. Its one material becomes a flat lit one in the colours baked into the mesh. */
export function parseApe(data: ArrayBuffer): ApeAsset {
  const gltf = parseGlb(data)
  gltf.scene.traverse((node) => {
    if (!(node instanceof Mesh)) return
    node.material = litMaterial({ vertexColors: true, name: node.material.name, ...FIGURE })
    node.castShadow = true
    // A skinned mesh's bounds are those of its rest pose, and an ape's arms go everywhere.
    node.frustumCulled = false
  })
  return { scene: gltf.scene, clips: new Map(gltf.clips.map((clip) => [clip.name, clip])) }
}

/** The clips an ape's body is in: stood on the ground, in the air, held up by its arms, and in a seat. */
const CLIPS = ['idle', 'air', 'hang', 'sit'] as const
/** How far the middle of an ape's head is from its joint, along the head, metres: what goes on a seat's head point. */
const HEAD_MIDDLE = 0.1
/** How far the head's ragdoll segment runs along the head, metres: to the top of its crest. */
const HEAD_LENGTH = RAGDOLLS.apeHeadLength
const SIDES = [
  { name: 'L', sign: 1, bit: REACH_LEFT },
  { name: 'R', sign: -1, bit: REACH_RIGHT },
] as const
const AXIS_Y = new Vector3(0, 1, 0)
const AXIS_Z = new Vector3(0, 0, 1)
const AXIS_X = new Vector3(1, 0, 0)
const ONE = new Vector3(1, 1, 1)
const NO_TURN = new Quaternion()
const S = {
  shoulder: new Vector3(), elbow: new Vector3(), palm: new Vector3(), target: new Vector3(), pole: new Vector3(), joint: new Vector3(), end: new Vector3(),
  from: new Vector3(), to: new Vector3(), turn: new Quaternion(), q: new Quaternion(), m: new Matrix4(),
}

/**
 * A weapon of the soldier's model as one rigid piece: its mesh, and the matrix that takes the mesh as
 * it was bound to where the soldier's hold has it, in the soldier's model with the right palm at the
 * origin. There its barrel lies along the model's +z.
 */
interface Piece {
  mesh: SkinnedMesh
  held: Matrix4
}

/**
 * Every ape in the scene: the model they are clones of, and the soldier's weapons for their hands.
 * Nothing is drawn of an ape until the model has come (`load`).
 */
export class Troop {
  readonly root = new Group()
  asset: ApeAsset | null = null
  private readonly pieces = new Map<number, Piece | null>()
  /** The soldier's model, whose weapons an ape holds. */
  soldier: CharacterAsset | null = null

  async load(url = MODEL_URL) {
    const response = await fetch(url)
    if (!response.ok) throw new Error(`could not load ${url}: ${response.status}`)
    this.asset = parseApe(await response.arrayBuffer())
  }

  /** The weapon item `item` is drawn as, cut from the soldier's model once; null if it has none. */
  piece(item: number): Piece | null {
    const known = this.pieces.get(item)
    if (known !== undefined) return known
    const made = this.cut(item)
    this.pieces.set(item, made)
    return made
  }

  private cut(item: number): Piece | null {
    const weapon = weaponOf(item)
    const soldier = this.soldier
    const clip = weapon && soldier?.clips.get(weapon.idle)
    if (!weapon || !soldier || !clip) return null
    // A soldier of its own, stood at the origin in the clip that holds this weapon still.
    const posed = soldier.scene.clone()
    const animator = new Animator(posed, [clip])
    const action = animator.action(clip.name)!
    action.timeScale = 0
    action.weight = 1
    animator.update(0)
    posed.updateWorldMatrix(true, true)
    const mesh = posed.getObjectByName(weapon.mesh)
    const palm = posed.getObjectByName('palm_R')
    if (!(mesh instanceof SkinnedMesh) || !palm || !mesh.geometry.joints) return null
    // A weapon is one rigid piece: every vertex of it follows the bone its first one does.
    const bone = mesh.geometry.joints[0]!
    const carried = mesh.skeleton.bones[bone]
    if (!carried) return null
    const at = palm.getWorldPosition(new Vector3())
    const held = new Matrix4().compose(at.negate(), NO_TURN, ONE).multiply(new Matrix4().fromArray(carried.matrixWorld)).multiply(new Matrix4().fromArray(mesh.skeleton.inverseBind, bone * 16))
    return { mesh, held }
  }

  dispose() {
    this.asset?.scene.traverse((node) => {
      if (!(node instanceof Mesh)) return
      node.geometry.dispose()
      node.material.dispose()
    })
    this.root.removeFromParent()
  }
}

/**
 * One ape (APE.md): a headset's player, as everyone else sees them. Its body is in one of three
 * clips, stood on the ground, in the air, or held up by its arms, and each arm is bent from where
 * the clip has its shoulder to where the server says its hand is. Off its hands (under a canopy, in
 * water, in a seat, dead) the arms are the clip's. Knocked down or dying it is a ragdoll (`Ragdolls`,
 * KNOCKDOWN.md), as a soldier is, and once up it eases out of how the ragdoll left it into its clips.
 */
export class Ape implements RagdollBody {
  readonly object: Node
  /** The middle of its body, as last placed or as its ragdoll has it. */
  readonly position = new Vector3()
  private isDead = false
  /** Bones by name, for its ragdoll. */
  private readonly bones = new Map<string, Node>()
  /** Knocked down or dying: the ragdoll's parts drive these bones. */
  private doll: Carried | null = null
  /** Dead and lying still as its ragdoll left it, until it respawns. */
  private still = false
  /** Just up from a ragdoll: how long since, seconds, and where each bone it drove was left. */
  private rising: { time: number; from: Matrix4[] } | null = null
  /** What it holds (`ITEM_*`), drawn in its right hand along the way it looks. */
  held = 0
  private readonly animator: Animator
  private readonly actions: Action[]
  private readonly weights = [1, 0, 0, 0]
  private clock = 0
  private fresh = true
  private readonly arms: { upper: Node; fore: Node; palm: Node; sign: number; bit: number }[] = []
  private readonly head: Node | null
  private weapon: Mesh | null = null
  private weaponOf = 0
  private piece: Piece | null = null

  constructor(private readonly troop: Troop) {
    const asset = troop.asset
    if (!asset) throw new Error('Troop.load() must finish before apes are created')
    this.object = asset.scene.clone()
    troop.root.add(this.object)
    this.animator = new Animator(this.object, CLIPS.map((name) => asset.clips.get(name)!))
    this.actions = CLIPS.map((name) => {
      const action = this.animator.action(name)!
      // The weights and times are set by hand each frame.
      action.timeScale = 0
      return action
    })
    for (const side of SIDES) {
      const bone = (name: string) => this.object.getObjectByName(`${name}_${side.name}`)
      const [upper, fore, palm] = [bone('upper_arm'), bone('forearm'), bone('palm')]
      if (upper && fore && palm) this.arms.push({ upper, fore, palm, sign: side.sign, bit: side.bit })
    }
    this.head = this.object.getObjectByName('head') ?? null
    this.object.traverse((node) => {
      if (node.name) this.bones.set(node.name, node)
    })
  }

  /** Dead: a ragdoll throws it down, or without one it lies on its side on the ground. */
  get dead() {
    return this.isDead
  }

  set dead(dead: boolean) {
    if (dead === this.isDead) return
    this.isDead = dead
    // Respawned: no longer lying where it fell.
    if (!dead) {
      this.doll = null
      this.still = false
      this.rising = null
    }
  }

  /** Drawn: what a ragdoll can be made of. */
  get intact() {
    return this.object.visible
  }

  /** Whether it lies dead as its ragdoll left it. */
  get frozen() {
    return this.still
  }

  /** Whether a ragdoll is driving it. */
  get ragdolled() {
    return this.doll !== null
  }

  ragdollSegments() {
    return ragdollSegments(this.object, this.bones, HEAD_LENGTH, this.position)
  }

  startRagdoll(pose: ArrayLike<number>) {
    this.doll = carry(this.object, this.bones, pose)
    this.rising = null
    this.still = false
  }

  driveRagdoll(pose: ArrayLike<number>) {
    if (!this.doll || pose.length < 3) return
    // The model's root goes along over the pelvis, so it is where the body is.
    this.object.position.set(pose[0]!, pose[1]! - STAND_CENTRE, pose[2]!)
    this.position.set(pose[0]!, pose[1]!, pose[2]!)
    this.object.updateWorldMatrix(true, true)
    drive(this.doll, pose)
  }

  freezeRagdoll() {
    if (!this.doll) return
    this.doll = null
    this.still = true
  }

  /** The ragdoll lets go. Alive, it eases out of how the ragdoll left it into its clips: an ape has no clip of getting up. */
  endRagdoll(rise = true) {
    const doll = this.doll
    if (!doll) return
    this.doll = null
    if (rise && !this.isDead) this.rising = { time: 0, from: letGo(this.object, this.bones, doll).from }
  }

  /** An ape has no gore, so no killing blow's throw: it falls as it was moving. */
  takeThrow() {
    return null
  }

  /** Moves the body's clips on by `dt` seconds towards clip `wanted` of `CLIPS`, and poses it. */
  private pose(wanted: number, dt: number) {
    this.clock += dt
    const share = this.fresh ? 1 : 1 - Math.exp(-APE_EASE * dt)
    this.fresh = false
    for (let i = 0; i < this.actions.length; i++) {
      this.weights[i]! += ((i === wanted ? 1 : 0) - this.weights[i]!) * share
      const action = this.actions[i]!
      action.weight = this.weights[i]!
      action.time = this.clock % Math.max(action.clip.duration, 1e-3)
    }
    this.animator.update(0)
  }

  /**
   * Draws the ape on foot at `place`, the middle of its capsule, facing `yaw` (0 faces -z) and looking
   * `pitch` up. On its hands `reach` says where they are and `place` is the middle of an ape's capsule;
   * off them it is a soldier's. `hung` is under a canopy.
   */
  update(place: readonly [number, number, number], yaw: number, pitch: number, reach: Reach | undefined, grounded: boolean, hung: boolean, dt: number) {
    this.object.visible = true
    // A ragdoll poses it (`driveRagdoll`), or it lies as its ragdoll left it; nothing here does.
    if (this.doll || this.still) {
      this.hold(yaw, pitch)
      return
    }
    this.position.set(place[0], place[1], place[2])
    const touching = reach ? reach.flags & (REACH_LEFT | REACH_RIGHT) : 0
    this.pose(this.dead || (grounded && !hung) ? 0 : hung || touching !== 0 ? 2 : 1, dt)
    const stood = reach ? APE_CENTRE : STAND_CENTRE
    // The model faces +Z; the game's yaw 0 faces -Z.
    this.object.quaternion.setFromAxisAngle(AXIS_Y, yaw + Math.PI)
    this.object.position.set(place[0], place[1] - stood, place[2])
    if (this.dead) {
      // Rolled over about the way it faces, and laid on the ground.
      this.object.quaternion.multiply(S.q.setFromAxisAngle(AXIS_Z, Math.PI / 2))
      this.object.position.y += APE_LAID
    }
    this.object.visible = true
    this.object.updateWorldMatrix(true, true)
    if (reach && !this.dead) {
      this.bendArm(0, place[0] + reach.lx, place[1] + reach.ly, place[2] + reach.lz)
      this.bendArm(1, place[0] + reach.rx, place[1] + reach.ry, place[2] + reach.rz)
    }
    if (this.rising) {
      easeUp(this.object, this.bones, this.rising.from, this.rising.time)
      this.rising.time += dt
      if (this.rising.time >= GETUP_BLEND) this.rising = null
    }
    this.hold(yaw, pitch)
  }

  /**
   * Draws the ape sat in a seat whose head point is `head` in a vehicle turned by `rotation`, the
   * middle of its own head on it, looking `yaw` and `pitch`.
   */
  seat(head: Vector3, rotation: Quaternion, yaw: number, pitch: number, dt: number) {
    this.rising = null
    this.pose(3, dt)
    // The model faces +Z; the vehicle's nose is its -Z.
    this.object.quaternion.copy(rotation).multiply(S.q.setFromAxisAngle(AXIS_Y, Math.PI))
    this.object.position.set(0, 0, 0)
    this.object.visible = true
    this.object.updateWorldMatrix(true, true)
    // The middle of its own head goes where the seat's head point is: a bone runs along its own +Y.
    const own = this.head ? this.head.localToWorld(S.from.set(0, HEAD_MIDDLE, 0)) : S.from.set(0, 1, 0)
    this.object.position.copy(head).sub(own)
    this.object.updateWorldMatrix(true, true)
    this.hold(yaw, pitch)
  }

  /** Bends arm `index` so its palm is at the point given, in the world, as near as it reaches. */
  private bendArm(index: number, x: number, y: number, z: number) {
    const arm = this.arms[index]
    if (!arm) return
    const shoulder = arm.upper.getWorldPosition(S.shoulder)
    const elbow = arm.fore.getWorldPosition(S.elbow)
    const palm = arm.palm.getWorldPosition(S.palm)
    const pole = S.pole.set(APE_ELBOW[0] * arm.sign, APE_ELBOW[1], APE_ELBOW[2]).applyQuaternion(this.object.quaternion)
    bend(shoulder, S.target.set(x, y, z), shoulder.distanceTo(elbow), elbow.distanceTo(palm), pole, S.joint, S.end)
    // The upper arm and all that hangs off it turn about the shoulder, then the forearm about the elbow.
    S.turn.setFromUnitVectors(S.from.subVectors(elbow, shoulder).normalize(), S.to.subVectors(S.joint, shoulder).normalize())
    turnWorld(arm.upper, S.turn)
    arm.upper.updateWorldMatrix(false, true)
    arm.fore.getWorldPosition(elbow)
    arm.palm.getWorldPosition(palm)
    S.turn.setFromUnitVectors(S.from.subVectors(palm, elbow).normalize(), S.to.subVectors(S.end, elbow).normalize())
    turnWorld(arm.fore, S.turn)
    arm.fore.updateWorldMatrix(false, true)
  }

  /** Puts what it holds at its right palm, its barrel along `yaw` and `pitch`. */
  private hold(yaw: number, pitch: number) {
    const item = this.isDead || this.doll || this.still ? 0 : this.held
    if (item !== this.weaponOf) {
      this.weaponOf = item
      this.weapon?.removeFromParent()
      this.piece = this.troop.piece(item)
      this.weapon = this.piece ? new Mesh(this.piece.mesh.geometry, this.piece.mesh.material) : null
      if (this.weapon) {
        this.weapon.castShadow = true
        this.weapon.frustumCulled = false
        this.troop.root.add(this.weapon)
      }
    }
    const palm = this.arms[1]?.palm
    if (!this.weapon || !this.piece || !palm) return
    const at = palm.getWorldPosition(S.palm)
    // The soldier's hold has the barrel along the model's +z: turned to the yaw, and tipped up by the pitch.
    S.turn.setFromAxisAngle(AXIS_Y, yaw + Math.PI).multiply(S.q.setFromAxisAngle(AXIS_X, -pitch))
    S.m.compose(at, S.turn, ONE).multiply(this.piece.held)
    this.weapon.setFromMatrix(S.m.elements)
  }

  /** Where the palm of hand `hand` (0 the left, 1 the right) is drawn now, in the world. */
  palm(hand: number, out = new Vector3()): Vector3 {
    const arm = this.arms[hand]
    if (!arm) return out.copy(this.object.position)
    return arm.palm.getWorldPosition(out)
  }

  /** The world position of joint `name`, for a test. */
  at(name: string, out = new Vector3()): Vector3 {
    this.object.updateWorldMatrix(true, true)
    return this.object.getObjectByName(name)!.getWorldPosition(out)
  }

  /** How much of each clip of `idle`, `air`, `hang` and `sit` the body is in. */
  get blend(): readonly number[] {
    return this.weights
  }

  dispose() {
    this.object.removeFromParent()
    this.weapon?.removeFromParent()
  }
}
