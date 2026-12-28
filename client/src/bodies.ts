import type { Vector3 } from '@ragnarok/engine'
import type { Apes } from './entities/apes'
import type { Avatars } from './entities/avatars'
import type { Sampled } from './entities/others'
import type { Callouts } from './callouts'
import { FLAG_DEAD, LIMB_ALL, LIMB_LEGS, PART_HEAD } from './net/codec'
import { STANCE_DOWN } from './sim/consts'
import type { ChaseCam } from './render/chase'
import type { Gore } from './render/gore'
import { bleedingOf, limbName, lostOf } from './sim/limbs'
import { lying, type CharacterState, type Vec3 } from './sim/motor'
import type { People } from './render/people'
import type { Character } from './render/character'
import type { Ape } from './render/ape'
import type { ClientSim } from './sim/wasm/sim'

/** A limb that comes off this soon after the local player hurt its owner is called out as theirs, ms. */
const LIMB_CREDIT_MS = 1500
/** A bleeding stump drips this often, ms. */
const DRIP_MS = 250

/** The local soldier this frame, for what is done to everyone drawn. */
export interface LocalBody {
  id: number | null
  state: CharacterState | undefined
  at: readonly number[] | null
  seated: boolean
  dead: boolean
}

/** What happens to soldiers' bodies, as drawn: limbs coming off, stumps bleeding, and being thrown down. */
export class Bodies {
  /** When the local player last hurt each player, by id: a limb that comes off soon after was their doing. */
  private readonly dealtAt = new Map<number, number>()
  /** When each soldier's stumps last dripped, by avatar key. */
  private readonly drippedAt = new Map<number, number>()
  /** Whether the local soldier was knocked down last frame. */
  private wasDown = false

  constructor(
    private readonly avatars: Avatars,
    private readonly gore: Gore,
    private readonly callouts: Callouts,
    private readonly chase: ChaseCam,
    /** The apes (APE.md): those who play from a headset, thrown down as soldiers are. */
    private readonly apes: Apes | null = null,
    /** Lays the blood of someone shot in seat of vehicle `vehicle` on its inside (`spatterCar`). */
    private readonly inCar: (vehicle: number, at: Vector3, from: number, amount: number, head: boolean) => void = () => {},
  ) {}

  clear() {
    this.dealtAt.clear()
    this.drippedAt.clear()
    this.wasDown = false
  }

  /** The local player just hurt player `id`. */
  dealt(id: number, now: number) {
    this.dealtAt.set(id, now)
  }

  /** Player `id` left. */
  forget(id: number) {
    this.dealtAt.delete(id)
    this.drippedAt.delete(id)
  }

  /**
   * Tells every soldier drawn this frame which limbs it has lost. One that has just come off is thrown,
   * and called out to the local player if it was theirs or they did it; a stump that still bleeds drips.
   */
  limbs(sampled: ReadonlyMap<number, Sampled>, localId: number | null, now: number) {
    for (const key of this.avatars.drawn) {
      const id = key === 0 ? localId : key
      const avatar = id === null ? undefined : this.avatars.of(id)
      if (id === null || !avatar) continue
      const entity = sampled.get(id)?.entity
      const struck = entity?.struck
      if (avatar.setStruck(struck) && struck && avatar.visible) {
        const at = this.gore.hit(avatar, struck.part, struck.yaw, struck.amount, struck)
        // Shot in a seat, the blood lands on the inside of the vehicle too.
        const seated = entity?.seated
        if (seated && avatar.seated) this.inCar(seated.vehicle, at, struck.yaw, struck.amount, struck.part === PART_HEAD)
      }
      const wire = entity?.limbs?.lost ?? 0
      const gained = avatar.setLimbs(wire)
      if (gained) {
        if (avatar.visible) this.gore.sever(avatar, gained)
        const name = limbName(gained)
        if (key === 0) this.callouts.say({ text: `${name} gone! Bandage it`, tone: 'bad' }, now)
        else if (now - (this.dealtAt.get(id) ?? -Infinity) < LIMB_CREDIT_MS) this.callouts.say({ text: `${name} off!`, tone: 'good' }, now)
      }
      const bleeding = bleedingOf(wire)
      if (bleeding && avatar.visible && now - (this.drippedAt.get(key) ?? -Infinity) > DRIP_MS) {
        this.gore.drip(avatar, bleeding)
        this.drippedAt.set(key, now)
      }
      // A soldier with no legs crawls, and while a stump bleeds it drags a smear behind it.
      const legless = (lostOf(wire) & LIMB_LEGS) === LIMB_LEGS
      if (legless && bleeding && avatar.visible && !avatar.dead) this.gore.drag(`crawl${key}`, avatar)
      else this.gore.lift(`crawl${key}`)
    }
  }

  /**
   * Tells the ragdolls (`People.ragdolls`, SOLDIER.md#knockdown) of every soldier and ape drawn this frame,
   * knocked down, dying or neither, runs them on among the scenery of `sim` (none before the physics is
   * up) and poses those they move. The local player's own knockdown also jolts the camera, as hard as
   * they were thrown.
   */
  knockdowns(people: People, sim: ClientSim | null, sampled: ReadonlyMap<number, Sampled>, me: LocalBody, eye: Vec3, dt: number) {
    const drawn: Character[] = []
    for (const key of this.avatars.drawn) {
      const id = key === 0 ? me.id : key
      const body = id === null ? undefined : this.avatars.of(id)
      if (id === null || !body) continue
      if (key === 0) {
        const local = me.state
        if (!local || !me.at) continue
        const down = lying(local) && !me.seated
        if (down && !this.wasDown) this.chase.kick(Math.min(0.6, Math.hypot(local.knock[0], local.knock[1]) / 30))
        this.wasDown = down
        body.fallen(down, me.dead, me.at, [local.knock[0], local.vy, local.knock[1]], local.lost)
        drawn.push(body)
        continue
      }
      const entity = sampled.get(id)?.entity
      if (!entity?.place) continue
      const { x, y, z } = entity.place
      const dead = ((entity.flags?.flags ?? 0) & FLAG_DEAD) !== 0
      body.fallen(entity.flags?.stance === STANCE_DOWN, dead, [x, y, z], [entity.motion?.knock_x ?? 0, entity.motion?.vy ?? 0, entity.motion?.knock_z ?? 0], (entity.limbs?.lost ?? 0) & LIMB_ALL)
      drawn.push(body)
    }
    // An ape loses no limbs, and is seen only as others see it: nobody in the browser is one.
    const apes: Ape[] = []
    for (const [id, ape] of this.apes?.drawnNow() ?? []) {
      const entity = sampled.get(id)?.entity
      if (!entity?.place || entity.seated) continue
      const { x, y, z } = entity.place
      const dead = ((entity.flags?.flags ?? 0) & FLAG_DEAD) !== 0
      ape.fallen(entity.flags?.stance === STANCE_DOWN, dead, [x, y, z], [entity.motion?.knock_x ?? 0, entity.motion?.vy ?? 0, entity.motion?.knock_z ?? 0])
      apes.push(ape)
    }
    if (people.ragdolls(sim, eye, dt) === 0) return
    for (const body of drawn) body.driveRagdoll()
    for (const ape of apes) ape.driveRagdoll()
  }
}
