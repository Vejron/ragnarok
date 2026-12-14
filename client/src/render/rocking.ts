import type { Flinch } from '@/sim/wasm/sim'

/** Anything with x, y and z: three's Vector3 or the engine's. */
type V = { x: number; y: number; z: number }
/** Where a model is drawn and how it is turned: its root node. */
interface Placed {
  position: V
  quaternion: V & { w: number }
}

/** How many numbers `Flinch.pose` writes, as `POSE` in `crates/sim-wasm/src/flinch.rs`: `[x, y, z, qx, qy, qz, qw]`. */
const POSE = 7

/**
 * Vehicles rocking from the rounds that strike them, as drawn (VEHICLES.md#scars-and-the-blow). The server pushes the
 * vehicle too, but its push reaches the picture a snapshot later and is slight on a Titan: this is the
 * blow as it lands. The spring is `client_core::flinch`, run in the WASM (`Flinch`), in each vehicle's
 * own frame, so it rocks with the vehicle as it turns; this hands it each blow in that frame and asks
 * it for the pose only of the vehicles struck and not yet come to rest.
 */
export class Rocking {
  private wasm: { flinch: Flinch; memory: WebAssembly.Memory; out: Float64Array } | null = null
  /** The vehicles struck that have not come to rest. */
  private readonly rocking = new Set<number>()

  /** Rocks the vehicles in `flinch`, its poses read from the module's `memory`. Until then none rocks. */
  attach(flinch: Flinch, memory: WebAssembly.Memory) {
    this.forget()
    this.wasm?.flinch.free()
    this.wasm = { flinch, memory, out: new Float64Array(memory.buffer, flinch.outPtr(), POSE) }
  }

  /**
   * A blow on vehicle `id`, of `size` (1 a tank), whose model `root` is drawn where it stands now: at
   * `at` in the world, from a round going along the unit `way` in the model's own frame, rocking it about
   * the point `down` metres under its origin. `strength` is 1 for a shell through it and less for anything
   * less (`looks::hull`).
   */
  hit(id: number, size: number, down: number, root: Placed, at: V, way: V, strength: number) {
    if (!this.wasm) return
    // Where it struck, in the model's frame: the world point less the origin, turned back.
    const { position: p, quaternion: q } = root
    const x = at.x - p.x
    const y = at.y - p.y
    const z = at.z - p.z
    const tx = 2 * (q.y * z - q.z * y)
    const ty = 2 * (q.z * x - q.x * z)
    const tz = 2 * (q.x * y - q.y * x)
    const lx = x - q.w * tx + (q.y * tz - q.z * ty)
    const ly = y - q.w * ty + (q.z * tx - q.x * tz)
    const lz = z - q.w * tz + (q.x * ty - q.y * tx)
    this.wasm.flinch.hit(id, size, 0, -down, 0, lx, ly, lz, way.x, way.y, way.z, strength)
    this.rocking.add(id)
  }

  /** Vehicle `id`'s pose as drawn, `position` and `rotation`, moved by its rocking after `dt` more seconds. Changes both in place. */
  pose(id: number, position: [number, number, number], rotation: [number, number, number, number], dt: number) {
    if (!this.wasm || !this.rocking.has(id)) return
    const { flinch, memory } = this.wasm
    if (!flinch.pose(id, position[0], position[1], position[2], rotation[0], rotation[1], rotation[2], rotation[3], dt)) {
      this.rocking.delete(id)
      return
    }
    // Made again once the module's memory has grown, which leaves the old view empty.
    if (this.wasm.out.buffer !== memory.buffer) this.wasm.out = new Float64Array(memory.buffer, flinch.outPtr(), POSE)
    const out = this.wasm.out
    position[0] = out[0]!
    position[1] = out[1]!
    position[2] = out[2]!
    rotation[0] = out[3]!
    rotation[1] = out[4]!
    rotation[2] = out[5]!
    rotation[3] = out[6]!
  }

  /** Forgets vehicle `id`, gone, or with none every vehicle: a new session. */
  forget(id?: number) {
    if (id === undefined) {
      this.rocking.clear()
      this.wasm?.flinch.clear()
    } else if (this.rocking.delete(id)) {
      this.wasm?.flinch.forget(id)
    }
  }
}
