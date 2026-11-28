import { describe, expect, it } from 'vitest'
import { TrajectoryView } from '@/render/trajectory'
import type { Trajectory } from '@/sim/grenade'
import type { Vec3 } from '@/sim/motor'

/** A straight path of `count` points a metre apart along -Z at eye height, the first `flying` of them in the air. */
function path(count: number, flying: number): Trajectory {
  const points: Vec3[] = Array.from({ length: count }, (_, i) => [0, 1, -i])
  const end = points[count - 1]!
  return { points, flying, firstImpact: end, burst: end }
}

type Inside = { positions: Float32Array; colors: Float32Array; landing: { visible: boolean; position: { x: number; y: number; z: number } } }

describe('the aiming arc', () => {
  it('is a ribbon along the path, across the line of sight, wider the further it is from the eye', () => {
    const view = new TrajectoryView()
    view.set(path(40, 30), { x: 0, y: 2, z: 5 })
    const { positions } = view as unknown as Inside
    expect(view.root.visible).toBe(true)
    expect(view.shown).toBe(40)
    const width = (i: number) => Math.hypot(positions[i * 6]! - positions[i * 6 + 3]!, positions[i * 6 + 1]! - positions[i * 6 + 4]!, positions[i * 6 + 2]! - positions[i * 6 + 5]!)
    // The path runs away from an eye above and behind it: the ribbon lies across it, left to right.
    expect(Math.abs(positions[10 * 6]! - positions[10 * 6 + 3]!)).toBeCloseTo(width(10), 4)
    expect(width(39)).toBeGreaterThan(width(2) * 2)
    // Each pair of vertices straddles its point.
    expect((positions[10 * 6 + 2]! + positions[10 * 6 + 5]!) / 2).toBeCloseTo(-10)
  })

  it('is bright in flight, faint after the first landing, comes in from the hand, and ends at the ring', () => {
    const view = new TrajectoryView()
    view.set(path(40, 30), { x: 3, y: 2, z: 5 })
    const { colors, positions, landing } = view as unknown as Inside
    const alpha = (i: number) => colors[i * 8 + 3]!
    expect(alpha(0)).toBe(0)
    expect(alpha(10)).toBeGreaterThan(0.8)
    expect(alpha(35)).toBeGreaterThan(0.1)
    expect(alpha(35)).toBeLessThan(alpha(10) / 2)
    // Past the path's end there is nothing: clear, and of no size.
    expect(alpha(60)).toBe(0)
    expect(Array.from(positions.slice(60 * 6, 60 * 6 + 3))).toEqual(Array.from(positions.slice(99 * 6, 99 * 6 + 3)))
    expect(landing.visible).toBe(true)
    expect(landing.position.z).toBe(-39)
    view.set(null)
    expect(view.root.visible).toBe(false)
  })
})
