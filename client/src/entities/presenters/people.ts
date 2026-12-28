import type { GunHandling } from '@/vehicleaudio'
import { Vector3 } from '@ragnarok/engine'
import { lookOf, type Character } from '@/render/character'
import type { Gripped } from '@/net/components.generated'
import { FLAG_AIMING, FLAG_CLAWING, FLAG_CROUCHING, FLAG_DEAD, FLAG_GROUNDED, FLAG_RELOADING, GRIP_NONE, KIND_APE, KIND_CIVILIAN, KIND_COMMANDER, KIND_MEDIC, KIND_OFFICER, KIND_SOLDIER, KIND_ZOMBIE, LIMB_LEGS } from '@/net/codec'
import { CARRY_BACKPACK, CARRY_PARCEL, CARRY_LAMP, CARRY_POLING, CARRY_SKIS, SLIDE_MIN_SPEED, STANCE_CHUTE, STANCE_DIVE, STANCE_DOWN, STANCE_PRONE, STANCE_RISE, STANCE_SURRENDER, STANCE_SWIM } from '@/sim/consts'
import type { Apes } from '../apes'
import type { Avatars } from '../avatars'
import { ghostly } from './ghosts'
import type { Frame, Presenter } from '../presenter'
import type { Sampled } from '../others'
import type { Entity } from '../units'

/** Someone standing about, for the grass they part and the voices that carry. */
export interface Nearby {
  id: number
  x: number
  y: number
  z: number
}

/**
 * The kinds drawn as a soldier with nothing in hand who is nobody's kill: a driver of the traffic out
 * of their car, a police officer and an ambulance medic.
 */
const BYSTANDERS = new Set([KIND_CIVILIAN, KIND_OFFICER, KIND_MEDIC])
/** The kinds of the players and of the bots that fight as they do: soldiers, an army's officers, apes and zombies. */
const FIGHTERS = new Set([KIND_SOLDIER, KIND_COMMANDER, KIND_APE, KIND_ZOMBIE])

export interface PeopleWorld {
  avatars: Avatars
  /** The apes (APE.md): who plays from a headset. */
  apes: Apes
  /** A contact shadow under a soldier whose capsule is centred at `(x, y, z)`. */
  blobFoot(x: number, y: number, z: number): void
  /** Splashes and ripples for someone at `(x, y, z)` moving at `speed`, m/s. */
  wade(id: number, x: number, y: number, z: number, speed: number, dt: number): void
  /** The light of `avatar`'s headlamp, if lit. */
  headlamp(avatar: Character): void
  /** A zombie at `(x, y, z)`, `clawing` or not, for its groans and the swish of its claws. */
  zombie(id: number, x: number, y: number, z: number, clawing: boolean, dt: number): void
  /**
   * How far the water at `(x, z)` has risen, metres, from server tick `tick` to the drawn water's now: a
   * swimmer is shown as of the render tick, a little behind the water.
   */
  rewave(x: number, z: number, tick: number): number
  /** The current at `(x, z)`, `[x, z]` m/s, that carries a swimmer there. */
  current(x: number, z: number): [number, number]
  /** A foot of someone whose capsule is centred at `(x, y, z)` coming down, `weight` 0 a shuffle to 1 a sprint. */
  footfall(x: number, y: number, z: number, weight: number): void
  /** A soldier at (x, y, z) working their gun: a reload's clicks (`GunHandling`). */
  handling(x: number, y: number, z: number, sound: GunHandling): void
  /** The grooves and spray of a skier at `(x, z)` going `(vx, vz)`. */
  skiRun(id: number, x: number, z: number, vx: number, vz: number, grounded: boolean, dt: number): void
}

/** Where an ape's palm is, for the soldier it holds. */
const PALM = new Vector3()

/**
 * Everyone else on foot: their soldier, running, crouching, lying down or hanging from a parachute as
 * their flags say, holding what they hold. One in an ape's hands (`gripped`, APE.md) hangs limp, the
 * limb or the head in each hand drawn to it once every ape is where it is this frame (`end`). Someone who plays from a headset is an ape, with a model
 * of its own (`Apes`). A zombie is a soldier too, drawn in rags and clawing when
 * its flags say so, as is an army's officer, in a cap, and a driver of the traffic who is out of their
 * car is one with nothing in hand, as are a police officer and an ambulance medic. A ghost is drawn by `Ghosts` instead. The local player is drawn from their prediction instead,
 * riders by `Riders`, in their seats, and those on a ski lift by `LiftRiders`, on its chairs.
 */
export class Soldiers implements Presenter<Frame> {
  /** Who stands about this frame; the vehicles add their riders. */
  readonly nearby: Nearby[] = []
  /** The ids drawn on foot this frame. */
  readonly inView: number[] = []
  /** Everyone drawn as a civilian, an officer or a medic so far: nobody's kill, and no one to list on the board. */
  readonly civilians = new Set<number>()
  /** Those in an ape's hands this frame, to be drawn to the hands once the apes are posed. */
  private readonly held: { avatar: Character; grip: Gripped }[] = []

  constructor(private readonly world: PeopleWorld) {}

  wants(entity: Entity, id: number, frame: Frame) {
    return id !== frame.localId && entity.kind !== undefined && (FIGHTERS.has(entity.kind.kind) || BYSTANDERS.has(entity.kind.kind)) && entity.orientation === undefined && entity.place !== undefined && entity.flags !== undefined && entity.lifted === undefined && !ghostly(entity.flags.stance)
  }

  begin() {
    this.nearby.length = 0
    this.inView.length = 0
    this.held.length = 0
  }

  update(id: number, { entity, velocity }: Sampled, frame: Frame) {
    const { x, z } = entity.place!
    const { flags, stance } = entity.flags!
    const dead = (flags & FLAG_DEAD) !== 0
    // A swimmer floats on the waves of the render tick; carried on to the water's now, they bob with it as drawn.
    const swimming = !dead && (stance === STANCE_SWIM || stance === STANCE_DIVE)
    const y = entity.place!.y + (swimming ? this.world.rewave(x, z, frame.tick) : 0)
    const grounded = (flags & FLAG_GROUNDED) !== 0
    const crouching = (flags & FLAG_CROUCHING) !== 0
    const knock = entity.motion ? Math.hypot(entity.motion.knock_x, entity.motion.knock_z) : 0
    this.inView.push(id)
    this.nearby.push({ id, x, y, z })
    // An ape (APE.md) is its own model, its arms where the server says its hands are.
    if (entity.kind!.kind === KIND_APE) {
      const ape = this.world.apes.draw(id)
      if (!ape) return
      ape.dead = dead
      ape.held = swimming ? 0 : (entity.flags?.held ?? 0)
      ape.update([x, y, z], entity.heading?.yaw ?? 0, entity.look?.pitch ?? 0, entity.reach, grounded, stance === STANCE_CHUTE, frame.dt)
      if (!dead && !swimming) this.world.blobFoot(x, y, z)
      if (!dead) this.world.wade(id, x, y, z, Math.hypot(velocity[0], velocity[1]), frame.dt)
      return
    }
    const avatar = this.world.avatars.draw(id)
    const zombie = entity.kind!.kind === KIND_ZOMBIE
    avatar.look = lookOf(entity.kind!.kind)
    avatar.zombie = zombie
    const clawing = zombie && (flags & FLAG_CLAWING) !== 0
    avatar.clawing = clawing
    const buried = zombie && !dead && stance === STANCE_RISE
    avatar.graveRise = buried
    if (zombie && !dead) this.world.zombie(id, x, y, z, clawing, frame.dt)
    const swim = stance === STANCE_DIVE ? 2 : stance === STANCE_SWIM ? 1 : 0
    avatar.swim = dead ? 0 : swim
    avatar.dead = dead
    if (BYSTANDERS.has(entity.kind!.kind)) this.civilians.add(id)
    avatar.held = entity.flags?.held ?? 0
    const worn = entity.carry?.what ?? 0
    avatar.pack = (worn & CARRY_BACKPACK) !== 0
    avatar.parcel = (worn & CARRY_PARCEL) !== 0
    avatar.skis = (worn & CARRY_SKIS) !== 0 && swim === 0
    avatar.lamp = (worn & CARRY_LAMP) !== 0 && !dead
    avatar.skiPoling = (worn & CARRY_POLING) !== 0
    avatar.surrendering = stance === STANCE_SURRENDER
    if (!dead && swim === 0 && !buried) this.world.blobFoot(x, y, z)
    // A swimmer strokes, and stirs the water, as fast as they go through it: the current carrying them is not theirs.
    const [cx, cz] = swimming ? this.world.current(x, z) : [0, 0]
    const vx = velocity[0] - cx
    const vz = velocity[1] - cz
    avatar.aiming = (flags & FLAG_AIMING) !== 0 && !dead
    avatar.reloadOn((flags & FLAG_RELOADING) !== 0 && !dead)
    avatar.limp = entity.gripped !== undefined && !dead
    if (entity.gripped && !dead) this.held.push({ avatar, grip: entity.gripped })
    // Knocked down, the server stands the capsule up unless the legs are gone (`Physics::knock_down`), and one
    // who dies so stays so until they respawn: laid down dead, they lie on the feet under its middle, not under the prone ball.
    const legless = ((entity.limbs?.lost ?? 0) & LIMB_LEGS) === LIMB_LEGS
    const prone = stance === STANCE_PRONE || (stance === STANCE_DOWN && (!dead || legless))
    avatar.update([x, y, z], entity.heading?.yaw ?? 0, vx, vz, grounded, frame.dt, entity.look?.pitch ?? 0, crouching,
      crouching && grounded && knock > SLIDE_MIN_SPEED, prone, stance === STANCE_CHUTE, entity.motion?.vy ?? 0)
    for (const weight of avatar.takeSteps()) if (!dead && !buried) this.world.footfall(x, y, z, weight)
    for (const sound of avatar.takeHandling()) this.world.handling(x, y, z, sound)
    if (!dead && !buried) this.world.wade(id, x, y, z, Math.hypot(vx, vz), frame.dt)
    this.world.headlamp(avatar)
    if (avatar.skis && !dead) this.world.skiRun(id, x, z, velocity[0], velocity[1], grounded, frame.dt)
  }

  end() {
    for (const { avatar, grip } of this.held) this.hang(avatar, grip)
    this.held.length = 0
  }

  /**
   * Draws what the ape of `grip` holds of soldier `avatar`, posed this frame, to the hands that hold
   * it, where they are drawn: a limb reaches to its hand, and the hand the soldier does not hang
   * from stretches what it pulls away, a limb or the head. Nothing is done until the ape is drawn.
   */
  hang(avatar: Character, grip: Gripped) {
    const ape = this.world.apes.drawn(grip.ape)
    if (!ape) return
    for (let hand = 0; hand < 2; hand++) {
      const part = hand === 0 ? grip.left : grip.right
      if (part === GRIP_NONE) continue
      avatar.pull(part, ape.palm(hand, PALM), hand !== grip.anchor)
    }
  }

  // A soldier not drawn in a frame is let go by `Avatars.sweep`: it may have taken a seat instead.
  remove() {}
}
