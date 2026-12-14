import { beforeAll, describe, expect, it } from 'vitest'
import { Quaternion, Vector3 } from '@ragnarok/engine'
import { Rocking } from '@/render/rocking'
import init, { Flinch } from '@/sim/wasm/sim'

let memory: WebAssembly.Memory
beforeAll(async () => {
  memory = (await init()).memory
})

/** A vehicle drawn at `(10, 2, -5)`, turned `yaw` radians about +y, rocking in `rocking`; its pose after `frames` at 60 fps. */
function posed(rocking: Rocking, yaw: number, frames: number) {
  const turn = new Quaternion().setFromAxisAngle(new Vector3(0, 1, 0), yaw)
  const position: [number, number, number] = [10, 2, -5]
  const rotation: [number, number, number, number] = [turn.x, turn.y, turn.z, turn.w]
  for (let i = 0; i < frames; i++) {
    position.splice(0, 3, 10, 2, -5)
    rotation.splice(0, 4, turn.x, turn.y, turn.z, turn.w)
    rocking.pose(1, position, rotation, 1 / 60)
  }
  return { position, rotation }
}

describe('a vehicle struck by a round, as drawn', () => {
  it('is struck where the round met it in its own frame, and its top leans the way the round went', () => {
    const rocking = new Rocking()
    rocking.attach(new Flinch(), memory)
    const yaw = Math.PI / 2
    const turn = new Quaternion().setFromAxisAngle(new Vector3(0, 1, 0), yaw)
    const root = { position: new Vector3(10, 2, -5), quaternion: turn }
    // High on its own left (-x) side, the round going along its own +x.
    const at = new Vector3(-1.5, 1, 0).applyQuaternion(turn).add(root.position)
    rocking.hit(1, 1, 1, root, at, { x: 1, y: 0, z: 0 }, 1)
    const { rotation } = posed(rocking, yaw, 6)
    const top = new Vector3(0, 1, 0).applyQuaternion(new Quaternion(...rotation))
    const way = new Vector3(1, 0, 0).applyQuaternion(turn)
    expect(top.dot(way)).toBeGreaterThan(1e-3)
    expect(Math.abs(top.x - top.dot(way) * way.x) + Math.abs(top.z - top.dot(way) * way.z)).toBeLessThan(top.dot(way) * 0.2)
  })

  it('comes to rest and is drawn as it is, and one never struck or forgotten is never moved', () => {
    const rocking = new Rocking()
    rocking.attach(new Flinch(), memory)
    rocking.hit(1, 1, 1, { position: new Vector3(10, 2, -5), quaternion: new Quaternion() }, { x: 10, y: 4, z: -5 }, { x: 0, y: 0, z: 1 }, 1)
    expect(posed(rocking, 0, 1).rotation[3]).toBeLessThan(1)
    expect(posed(rocking, 0, 600)).toMatchObject({ position: [10, 2, -5], rotation: [0, 0, 0, 1] })
    rocking.hit(1, 1, 1, { position: new Vector3(10, 2, -5), quaternion: new Quaternion() }, { x: 10, y: 4, z: -5 }, { x: 0, y: 0, z: 1 }, 1)
    rocking.forget(1)
    expect(posed(rocking, 0, 1)).toMatchObject({ position: [10, 2, -5], rotation: [0, 0, 0, 1] })
  })
})
