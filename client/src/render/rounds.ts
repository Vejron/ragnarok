import { PROJECTILE_BULLET, WEAPON_BLASTER, WEAPON_MG } from '@/net/codec'
import type { ClientSim, Mounted } from '@/sim/wasm/sim'
import type { Rockets } from './rockets'
import type { ProjectileTrails } from './trails'
import { ROUND } from '@/sim/layout/mounted.generated'
export { ROUND } from '@/sim/layout/mounted.generated'

/** Anything with x, y and z: three's Vector3 or the engine's. */
type V = { x: number; y: number; z: number }

/**
 * How many numbers a round is in what `Mounted.fly` writes, as `ROUND` in `crates/sim-wasm/src/mounted.rs`:
 * `[id, flags, x, y, z, vx, vy, vz, flown]`, where it is (or stopped), metres, how fast it goes there, m/s,
 * and how far it has flown, metres.
 */
/** A round's flags there: an Ion's bolt (`BOLT`), stopped in this frame (`ENDED`), sparking where it stopped (`SPARKS`). */
const FLAG_BOLT = 1
const FLAG_ENDED = 2
const FLAG_SPARKS = 4

/**
 * Not a `PROJECTILE_*` the server sends: how the client draws an Ion's blaster bolt, which the server
 * flies as a mounted gun's round. `Rockets` and `ProjectileTrails` draw it green.
 */
export const BOLT = 200

/**
 * A vehicle's gun's rounds in flight, drawn as a rifle's bullet is (the same slug and ribbon). Where
 * each goes is `client_core::mounted`, run in the WASM (`Mounted`): its arc is cast against the
 * client's physics as it is fired, so it stops on the first thing it meets and sparks there (an
 * autocannon's does not, its burst being the server's blast), or at the end of its gun's range, and `struck` cuts one short where the server says it hit something. A round's
 * mesh and ribbon are its id negated, below every server projectile's and bullet's, which are never
 * negative.
 */
export class Rounds {
  private wasm: { rounds: Mounted; sim: ClientSim; memory: WebAssembly.Memory } | null = null
  /** The mesh and ribbon ids of the rounds in flight. */
  private readonly live = new Set<number>()
  /** Where a round is and how fast it goes, handed to `Rockets.place`, which copies them. */
  private readonly at: [number, number, number] = [0, 0, 0]
  private readonly velocity: [number, number, number] = [0, 0, 0]

  constructor(private readonly models: Rockets, private readonly trails: ProjectileTrails, private readonly spark: (at: V, kind: number) => void) {}

  /** Flies the rounds in `rounds`, their arcs cast against `sim`, read from the module's `memory`. Until then none is drawn. */
  attach(rounds: Mounted, sim: ClientSim, memory: WebAssembly.Memory) {
    this.clear()
    this.wasm?.rounds.free()
    this.wasm = { rounds, sim, memory }
  }

  /**
   * Vehicle `vehicle`'s gun fired a round from `from` along the unit `direction`, which flies out to the
   * first thing it meets or the end of its `range`, metres, the firing vehicle passed through. `weapon`
   * is the gun's, as the server tells of its hits: `WEAPON_MG`, `WEAPON_BLASTER` (an Ion's, drawn as a
   * green bolt) or `WEAPON_AUTOCANNON` (which does not spark where it stops).
   */
  fire(vehicle: number, from: V, direction: V, range: number, weapon = WEAPON_MG) {
    if (!this.wasm) return
    const id = this.wasm.rounds.fire(this.wasm.sim, vehicle, from.x, from.y, from.z, direction.x, direction.y, direction.z, range, weapon)
    if (id === 0) return
    this.live.add(-id)
    // The ribbon starts at the muzzle, so it grows out of the barrel.
    this.trails.follow('m', -id, weapon === WEAPON_BLASTER ? BOLT : PROJECTILE_BULLET, from.x, from.y, from.z)
  }

  /**
   * The server says a round of `vehicle`'s hit at `at`: the round that is about there stops there, and
   * sparks on arrival if it `sparks` (not in water, nor an autocannon's, whose burst is a blast). With
   * none still on its way there, it sparks now, as a round of `kind` does.
   */
  struck(vehicle: number, at: V, kind = PROJECTILE_BULLET, sparks = true) {
    const seen = this.wasm?.rounds.struck(vehicle, at.x, at.y, at.z, sparks) ?? false
    if (!seen && sparks) this.spark(at, kind)
  }

  update(dt: number) {
    if (!this.wasm) return
    const { rounds, memory } = this.wasm
    const n = rounds.fly(dt)
    if (n === 0) return
    // Made afresh each frame: the module's memory may have grown since.
    const v = new Float64Array(memory.buffer, rounds.outPtr(), n * ROUND)
    const { at, velocity } = this
    for (let k = 0; k < n; k++) {
      const i = k * ROUND
      const id = -v[i]!
      const flags = v[i + 1]!
      const kind = flags & FLAG_BOLT ? BOLT : PROJECTILE_BULLET
      const x = v[i + 2]!
      const y = v[i + 3]!
      const z = v[i + 4]!
      this.trails.follow('m', id, kind, x, y, z)
      if (flags & FLAG_ENDED) {
        this.trails.end('m', id)
        this.models.remove(id)
        this.live.delete(id)
        if (flags & FLAG_SPARKS) this.spark({ x, y, z }, kind)
        continue
      }
      at[0] = x
      at[1] = y
      at[2] = z
      velocity[0] = v[i + 5]!
      velocity[1] = v[i + 6]!
      velocity[2] = v[i + 7]!
      this.models.place(id, kind, at, velocity)
    }
  }

  /** How many are in flight, for tests. */
  get count() {
    return this.wasm?.rounds.count ?? 0
  }

  clear() {
    for (const id of this.live) {
      this.trails.end('m', id)
      this.models.remove(id)
    }
    this.live.clear()
    this.wasm?.rounds.clear()
  }
}
