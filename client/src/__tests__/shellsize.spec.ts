import { describe, expect, it } from 'vitest'
import { Rockets } from '@/render/rockets'
import { PROJECTILE_SHELL } from '@/net/codec'

/** The scale of the one projectile `rockets` draws. */
const scaleOf = (rockets: Rockets) => rockets.root.children[0]!.scale.x

describe('a tank shell in flight', () => {
  it('leaves the barrel at the size of the real round', () => {
    const rockets = new Rockets()
    rockets.place(1, PROJECTILE_SHELL, [0, 2, 0], [0, 0, -1600])
    expect(scaleOf(rockets)).toBeCloseTo(0.2)
    rockets.view({ x: 0, y: 3, z: 6 }, 70, 1080)
    expect(scaleOf(rockets)).toBeCloseTo(0.2)
  })

  it('grows as it draws away from the eye, up to the slug that is followed a kilometre off', () => {
    const rockets = new Rockets()
    rockets.place(1, PROJECTILE_SHELL, [0, 2, -60], [0, 0, -1600])
    rockets.view({ x: 0, y: 2, z: 0 }, 70, 1080)
    const mid = scaleOf(rockets)
    expect(mid).toBeGreaterThan(0.2)
    expect(mid).toBeLessThan(1)
    rockets.place(1, PROJECTILE_SHELL, [0, 2, -1000], [0, 0, -1600])
    rockets.view({ x: 0, y: 2, z: 0 }, 70, 1080)
    expect(scaleOf(rockets)).toBe(1)
  })

  it('is drawn smaller through a scope, which magnifies it', () => {
    const rockets = new Rockets()
    rockets.place(1, PROJECTILE_SHELL, [0, 2, -100], [0, 0, -1600])
    rockets.view({ x: 0, y: 2, z: 0 }, 70, 1080)
    const open = scaleOf(rockets)
    rockets.view({ x: 0, y: 2, z: 0 }, 15, 1080)
    expect(scaleOf(rockets)).toBeLessThan(open)
  })
})
