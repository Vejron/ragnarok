import type { Vector3 } from '@ragnarok/engine'
import type { Apes } from './entities/apes'
import type { Avatars } from './entities/avatars'
import type { Sampled } from './entities/others'
import { FLAG_DEAD, PART_HEAD, PART_REGION } from './net/codec'
import { STANCE_DOWN } from './sim/consts'
import type { ChaseCam } from './render/chase'
import type { Gore } from './render/gore'
import { lying, type CharacterState, type Vec3 } from './sim/motor'
import type { People } from './render/people'
import type { Character } from './render/character'
import type { Ape } from './render/ape'
import type { ClientSim } from './sim/wasm/sim'

/** The local soldier this frame, for what is done to everyone drawn. */
export interface LocalBody {
  id: number | null
  state: CharacterState | undefined
  at: readonly number[] | null
  seated: boolean
  dead: boolean
}

/** What happens to soldiers' bodies, as drawn: bleeding where they are struck, coming apart as they die, and being thrown down. */
export class Bodies {
  /** Whether the local soldier was knocked down last frame. */
  private wasDown = false

  constructor(
    private readonly avatars: Avatars,
    private readonly gore: Gore,
    private readonly chase: ChaseCam,
    /** The apes (APE.md): those who play from a headset, thrown down as soldiers are. */
    private readonly apes: Apes | null = null,
    /** Lays the blood of someone shot in seat of vehicle `vehicle` on its inside (`spatterCar`). */
    private readonly inCar: (vehicle: number, at: Vector3, from: number, amount: number, head: boolean) => void = () => {},
  ) {}

  clear() {
    this.wasDown = false
  }

  /**
   * Shows the blood of everyone drawn this frame who was struck since the last, and throws off the
   * limb a killing blast took (`limbs`: nobody alive loses one).
   */
  wounds(sampled: ReadonlyMap<number, Sampled>, localId: number | null) {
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
        if (seated && avatar.seated) this.inCar(seated.vehicle, at, struck.yaw, struck.amount, (struck.part & PART_REGION) === PART_HEAD)
      }
      const taken = avatar.setLimbs(entity?.limbs?.lost ?? 0)
      if (taken && avatar.visible) this.gore.sever(avatar, taken)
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
        body.fallen(down, me.dead, me.at, [local.knock[0], local.vy, local.knock[1]], 0)
        drawn.push(body)
        continue
      }
      const entity = sampled.get(id)?.entity
      if (!entity?.place) continue
      const { x, y, z } = entity.place
      const dead = ((entity.flags?.flags ?? 0) & FLAG_DEAD) !== 0
      body.fallen(entity.flags?.stance === STANCE_DOWN, dead, [x, y, z], [entity.motion?.knock_x ?? 0, entity.motion?.vy ?? 0, entity.motion?.knock_z ?? 0], entity.limbs?.lost ?? 0)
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
