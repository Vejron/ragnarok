import { describe, expect, it } from 'vitest'
import { Quaternion, Vector3 } from '@ragnarok/engine'
import { lookAlong } from '@/math'

const along = (q: Quaternion, x: number, y: number, z: number) => new Vector3(x, y, z).applyQuaternion(q)

describe('lookAlong', () => {
  it('turns a camera to look along a direction with the given top', () => {
    // Climbing steeply, rolled a quarter turn to the right: the top of the screen faces east.
    const dir = new Vector3(0, 0.8, -0.6)
    const up = new Vector3(1, 0, 0)
    const q = lookAlong(new Quaternion(), dir, up)
    const forward = along(q, 0, 0, -1)
    const top = along(q, 0, 1, 0)
    expect(forward.x).toBeCloseTo(0, 5)
    expect(forward.y).toBeCloseTo(0.8, 5)
    expect(forward.z).toBeCloseTo(-0.6, 5)
    expect(top.x).toBeCloseTo(1, 5)
    expect(top.y).toBeCloseTo(0, 5)
  })

  it('looks straight up and over the top, which a yaw and pitch cannot', () => {
    // On its back at the top of a loop, flying north: looking south, with the ground at the top of the screen.
    const q = lookAlong(new Quaternion(), new Vector3(0, 0, 1), new Vector3(0, -1, 0))
    expect(along(q, 0, 0, -1).z).toBeCloseTo(1, 5)
    expect(along(q, 0, 1, 0).y).toBeCloseTo(-1, 5)
    expect(along(q, 1, 0, 0).x).toBeCloseTo(1, 5)
  })
})
