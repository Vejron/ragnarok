/**
 * Everyone and everything else, as the game and its presenters read them. The work is Rust's, in the
 * WASM (`Others`, `crates/sim-wasm/src/others.rs`, on `client_core::entities`): each snapshot datagram
 * is handed over as the bytes that came, rebuilt on its baseline and kept per entity, and every entity
 * is sampled at the render tick, blended between the snapshots either side as each field's unit says.
 * This reads what it writes into objects.
 *
 * Both answers are numbers in the WASM's memory. An entity is a head of `HEAD` numbers, `[id, mask bits
 * 0..32, mask bits 32.., serial, vx, vz, count]`, then `count` numbers: each component it has in wire-id
 * order with its fields in the game's units, read by the generated `readEntity`. An entity drawn as one
 * snapshot unchanged carries that snapshot's `serial`, and the object made for it is kept and handed out
 * again; one blended between two (`serial` 0) is made afresh. When the serial is the one it was drawn as
 * last frame, the WASM writes no numbers for it (`count` 0) and the object stands. An entity made afresh
 * is read against the object made for it before: a component whose numbers are the same is that
 * object's again, so a blend makes anew only the entity and what moved, not a moving soldier's kind,
 * health and hotbar each frame.
 *
 * The hand guns' rounds in flight are held in the WASM too (`client_core::rounds`): each snapshot's are
 * heard there as it arrives, and a frame asks which have left their guns (`roundsLeaving`) and then flies
 * them all (`flyRounds`), reading back where each is drawn, which struck, which are gone and where one
 * went by the listener.
 */

import type { Others } from '@/sim/wasm/sim'
import type { BulletSpawn, ShotEvent } from '@/net/codec'
import type { Entity } from './units'
import { readEntity } from './units.generated'
import { LEAVING, ROUNDS_HEAD, FLYING, STRUCK } from '@/sim/layout/others.generated'
export { LEAVING, ROUNDS_HEAD, FLYING, STRUCK } from '@/sim/layout/others.generated'

/** How many numbers lead each entity. As `HEAD` in `crates/client-core/src/entities.rs`. */
const HEAD = 7
/** How many numbers lead a snapshot's news, a shot and a bullet. As `NEWS_HEAD`, `SHOT` and `BULLET` there. */
const NEWS_HEAD = 9
const SHOT = 7
const BULLET = 11
/**
 * How many numbers a round leaving its gun is, how many lead a frame of rounds flown, and how many a
 * round in the air and one that struck are. As `LEAVING`, `ROUNDS_HEAD`, `FLYING` and `STRUCK` in
 * `crates/sim-wasm/src/others.rs`.
 */

/**
 * A frame of the rounds flown (`OthersView.flyRounds`): `v` is `ROUNDS_HEAD` numbers, then `flying`
 * rounds in the air of `FLYING` numbers each, `[id, x, y, z, hx, hy, hz]` (where each is drawn, metres,
 * and its heading, a unit vector); `struck` of `STRUCK` each, `[id, shooter, item, x, y, z]` (where it
 * struck); `gone` ids of the rounds gone out of range; and `cracks` of 3 each, where someone else's
 * round went by the listener, metres. Written over by the next call: read it, do not keep it.
 */
export interface RoundsFrame {
  v: Float64Array
  flying: number
  struck: number
  gone: number
  cracks: number
}

/**
 * A round leaving its gun: `v` holds it at `at` as `[id, shooter, item, x, y, z, hx, hy, hz]` (where it
 * left, metres, and the way it went). Answers where its shooter's gun is drawn, which it is drawn
 * leaving from, or null.
 */
export type RoundLeft = (id: number, shooter: number, item: number, v: Float64Array, at: number) => { x: number; y: number; z: number } | null

/**
 * An entity drawn at a render tick: its state there, and how it moves across the ground. It is the
 * view's own, written over the next time that entity is sampled (every frame): read it, do not keep it.
 */
export interface Sampled {
  entity: Entity
  /** Horizontal velocity `[x, z]`, m/s, between the snapshots either side; zero outside them. */
  velocity: [number, number]
}

/** An entity with a place and a rotation in a snapshot: a vehicle, as the snapshot has it. */
export interface Vehicle {
  id: number
  entity: Entity
  /** Horizontal velocity `[x, z]`, m/s, between its two newest snapshots; zero with fewer. */
  velocity: [number, number]
  /** Someone sits in its driver's seat. */
  driven: boolean
}

/** What the game reads of one snapshot as it arrives. */
export interface News {
  tick: number
  /** The newest input the server had applied. */
  ack: number
  /** The vehicle the player stands on, 0 for none. */
  ride: number
  /** It named a baseline held, and was rebuilt and kept. A dropped snapshot has nothing below but its new bullets. */
  rebuilt: boolean
  /** The newest snapshot so far: datagrams can arrive out of order. */
  latest: boolean
  /** The player's own entity, with what only they are told, if the snapshot lists it. */
  own: Entity | null
  /** What went off. The ends of the rounds the WASM flies are not here: `flyRounds` says where they struck. */
  shots: ShotEvent[]
  /** The rounds new in it, also when it was dropped: a round is listed in a few snapshots running. */
  bullets: BulletSpawn[]
  vehicles: Vehicle[]
}

const STILL: [number, number] = [0, 0]

interface Slot {
  /** The serial of the snapshot `sampled.entity` was made from; 0 for a blend. */
  serial: number
  sampled: Sampled
  moving: [number, number]
  /** The frame it was last sampled in. */
  seen: number
}

/** No hull to carry a shot from: the player drives nothing. */
const NO_HULL = new Float64Array(0)

export class OthersView {
  /** `sampleAll`'s answer, refilled by each call: every entity drawn this frame, by id. */
  readonly sampled = new Map<number, Sampled>()
  private readonly slots = new Map<number, Slot>()
  private frame = 0
  /** The rounds leaving this frame, copied out of the WASM, and where each is drawn leaving from (NaN for none). */
  private leaving = new Float64Array(LEAVING * 16)
  private muzzles = new Float64Array(3 * 16)
  /** `flyRounds`' answer, copied out of the WASM, so that nothing done while it is read can move it. */
  private readonly rounds: RoundsFrame = { v: new Float64Array(64), flying: 0, struck: 0, gone: 0, cracks: 0 }
  /** `carryShell`'s answer. */
  private readonly carried = new Float64Array(3)

  constructor(
    private readonly others: Others,
    private readonly memory: WebAssembly.Memory,
  ) {}

  /**
   * Takes one snapshot datagram as it came, for the local player `own` (null before the welcome):
   * what the game reads of it, or null when it is malformed.
   */
  receive(bytes: Uint8Array, own: number | null): News | null {
    const result = this.others.receive(bytes, own ?? undefined)
    if (result < 0) return null
    const v = new Float64Array(this.memory.buffer, this.others.newsPtr(), this.others.newsLen())
    const news: News = { tick: v[0]!, ack: v[1]!, ride: v[2]!, rebuilt: v[3] === 1, latest: v[4] === 1, own: null, shots: [], bullets: [], vehicles: [] }
    let at = NEWS_HEAD
    for (let n = v[5]!; n > 0; n--, at += SHOT) {
      news.shots.push({ shooter: v[at]!, weapon: v[at + 1]!, x: v[at + 2]!, y: v[at + 3]!, z: v[at + 4]!, yaw: v[at + 5]!, dip: v[at + 6]! })
    }
    for (let n = v[6]!; n > 0; n--, at += BULLET) {
      news.bullets.push({ id: v[at]!, shooter: v[at + 1]!, item: v[at + 2]!, x: v[at + 3]!, y: v[at + 4]!, z: v[at + 5]!, vx: v[at + 6]!, vy: v[at + 7]!, vz: v[at + 8]!, tick: v[at + 9]!, reach: v[at + 10]! })
    }
    if (v[7] === 1) {
      news.own = readEntity(v, at + HEAD, v[at + 1]!, v[at + 2]!)
      at += HEAD + v[at + 6]!
    }
    for (let n = v[8]!; n > 0; n--) {
      const driven = v[at++] === 1
      news.vehicles.push({ id: v[at]!, entity: readEntity(v, at + HEAD, v[at + 1]!, v[at + 2]!), velocity: [v[at + 4]!, v[at + 5]!], driven })
      at += HEAD + v[at + 6]!
    }
    return news
  }

  /**
   * Where to draw shot `id` (a rocket, shell or bomb), which the picture has at `x`, `y`, `z`: leaving
   * the drawn barrel of the vehicle the player drives, `hull` (as sampled and as drawn, each `[x, y, z,
   * qx, qy, qz, qw]`), or where it is. The answer is written over by the next call.
   */
  carryShell(id: number, x: number, y: number, z: number, hull: Float64Array | null): Float64Array {
    this.others.carryShell(id, x, y, z, hull ?? NO_HULL, this.carried)
    return this.carried
  }

  /** Forgets shot `id`, no longer drawn. */
  shellGone(id: number) {
    this.others.shellGone(id)
  }

  /** The WASM's own `Others`, for what is read of an entity inside it: a Titan's limbs (`TitanModel.setLimbs`). */
  get wasm(): Others {
    return this.others
  }

  /** The tick of the newest snapshot rebuilt, to acknowledge with every input: 0 until there is one. */
  get baseline(): number {
    return this.others.baseline
  }

  /**
   * Every entity at render tick `tick`, by id, ending the ones whose end the picture has reached: they
   * are forgotten and not listed. The map is `sampled`, refilled by the next call.
   */
  sampleAll(tick: number): ReadonlyMap<number, Sampled> {
    this.others.sampleAll(tick)
    const out = this.sampled
    out.clear()
    const frame = ++this.frame
    const v = new Float64Array(this.memory.buffer, this.others.outPtr(), this.others.outLen())
    for (let at = 0; at < v.length; ) {
      const id = v[at]!
      const serial = v[at + 3]!
      const vx = v[at + 4]!
      const count = v[at + 6]!
      let slot = this.slots.get(id)
      if (count > 0) {
        if (slot) {
          slot.sampled.entity = readEntity(v, at + HEAD, v[at + 1]!, v[at + 2]!, slot.sampled.entity)
          slot.serial = serial
        } else {
          const entity = readEntity(v, at + HEAD, v[at + 1]!, v[at + 2]!)
          this.slots.set(id, (slot = { serial, sampled: { entity, velocity: STILL }, moving: [0, 0], seen: frame }))
        }
      } else if (!slot || slot.serial !== serial) throw new Error(`entity ${id} was sent as kept, but is not held as it`)
      slot.seen = frame
      if (Number.isNaN(vx)) slot.sampled.velocity = STILL
      else {
        slot.moving[0] = vx
        slot.moving[1] = v[at + 5]!
        slot.sampled.velocity = slot.moving
      }
      out.set(id, slot.sampled)
      at += HEAD + count
    }
    // Forget the ones that have gone, now and then.
    if (this.slots.size > out.size + 64) for (const [id, slot] of this.slots) if (slot.seen !== frame) this.slots.delete(id)
    return out
  }

  /**
   * Flies the rounds to render tick `tick`, heard at `ear` (the listener's head, metres) by player `own`.
   * `left` is told of each round whose firing the picture has just reached, once, and answers where its
   * shooter's gun is drawn. The answer is written over by the next call.
   */
  flyRounds(tick: number, ear: { x: number; y: number; z: number }, own: number | null, left: RoundLeft): RoundsFrame {
    const count = this.others.roundsLeaving(tick)
    if (count > 0) {
      if (this.leaving.length < count * LEAVING) {
        this.leaving = new Float64Array(count * LEAVING * 2)
        this.muzzles = new Float64Array(count * 3 * 2)
      }
      const leaving = this.leaving
      leaving.set(new Float64Array(this.memory.buffer, this.others.roundsPtr(), count * LEAVING))
      for (let n = 0, at = 0; n < count; n++, at += LEAVING) {
        const muzzle = left(leaving[at]!, leaving[at + 1]!, leaving[at + 2]!, leaving, at)
        this.muzzles[3 * n] = muzzle ? muzzle.x : NaN
        this.muzzles[3 * n + 1] = muzzle ? muzzle.y : NaN
        this.muzzles[3 * n + 2] = muzzle ? muzzle.z : NaN
      }
    }
    const length = this.others.flyRounds(tick, ear.x, ear.y, ear.z, own ?? undefined, this.muzzles.subarray(0, 3 * count))
    const out = this.rounds
    if (out.v.length < length) out.v = new Float64Array(length * 2)
    out.v.set(new Float64Array(this.memory.buffer, this.others.roundsPtr(), length))
    out.flying = out.v[0]!
    out.struck = out.v[1]!
    out.gone = out.v[2]!
    out.cracks = out.v[3]!
    return out
  }

  /** Forgets entity `id` at once: a player who left. */
  remove(id: number) {
    this.others.remove(id)
    this.slots.delete(id)
    this.sampled.delete(id)
  }

  /** Forgets the baselines and the rounds in flight, for a new session's first snapshot, which names none: the server's ticks start over. */
  forgetBaselines() {
    this.others.forgetBaselines()
  }

  /** Forgets everything, for a new connection. */
  clear() {
    this.others.reset()
    this.slots.clear()
    this.sampled.clear()
  }
}
