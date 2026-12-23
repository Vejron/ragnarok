import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest'
import { readModels } from './helpers'
import { RAFT_MODEL, RaftModel } from '@/render/raft'
import { RAFT_MOTOR_SWING, RAFT_TURN_RATE } from '@/sim/consts'

/** The raft's rotation turned `yaw` radians about +Y, as a quaternion. */
const turned = (yaw: number): [number, number, number, number] => [0, Math.sin(yaw / 2), 0, Math.cos(yaw / 2)]

/** Draws `raft` for `frames` frames 1/60 s apart, turning at `rate` rad/s and going `speed` m/s north. */
function sail(raft: RaftModel, frames: number, rate: number, speed: number, seats: readonly number[]) {
  let clock = 1000
  const now = vi.spyOn(performance, 'now').mockImplementation(() => clock)
  for (let k = 0; k <= frames; k++) {
    raft.update([0, 0, (-speed * k) / 60], turned((rate * k) / 60), 0, seats)
    clock += 1000 / 60
  }
  now.mockRestore()
}

const outboard = (raft: RaftModel) => (raft as unknown as { motor: { rotation: { y: number } } }).motor.rotation.y
const propeller = (raft: RaftModel) => (raft as unknown as { prop: { rotation: { z: number } } }).prop.rotation.z

beforeAll(() => readModels(RAFT_MODEL))
afterEach(() => vi.restoreAllMocks())

describe('RaftModel', () => {
  it('swings its outboard the way its driver turns it, and holds it straight let be', () => {
    const right = new RaftModel(1)
    // Turning right is the yaw falling: the propeller swings out to the right (+Y turn of the motor).
    sail(right, 60, -RAFT_TURN_RATE, 8, [5, 0])
    expect(outboard(right)).toBeGreaterThan(0.6 * RAFT_MOTOR_SWING)
    const left = new RaftModel(2)
    sail(left, 60, RAFT_TURN_RATE, 8, [5, 0])
    expect(outboard(left)).toBeLessThan(-0.6 * RAFT_MOTOR_SWING)
    const straight = new RaftModel(3)
    sail(straight, 60, 0, 8, [5, 0])
    expect(Math.abs(outboard(straight))).toBeLessThan(1e-6)
    for (const raft of [right, left, straight]) raft.dispose()
  })

  it('spins its propeller only while someone has the tiller', () => {
    const manned = new RaftModel(1)
    sail(manned, 7, 0, 5, [5, 0])
    expect(propeller(manned)).not.toBe(0)
    const empty = new RaftModel(1)
    sail(empty, 7, 0, 5, [0, 6])
    expect(propeller(empty)).toBe(0)
    for (const raft of [manned, empty]) raft.dispose()
  })
})
