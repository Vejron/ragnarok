import { describe, expect, it } from 'vitest'
import { BasketChains, DRAW_REACH, LIVE_BASKETS, type ChainPhysics } from '@/sim/chains'
import { BASKET_HEIGHT, BASKET_RADIUS, BASKET_TRAY } from '@/sim/consts'
import { TREE_BASKET, type Tree } from '@/world'
import { flatMotor } from './worlds'

const basketAt = (x: number, z: number): Tree => ({ x, z, base: 0, height: BASKET_HEIGHT, crown: BASKET_RADIUS, kind: TREE_BASKET, solid: true, trunkRadius: BASKET_RADIUS, trunkHeight: BASKET_TRAY })

/** Physics that only notes what it is asked. */
function fake() {
  const calls: string[] = []
  const live = new Set<number>()
  const physics: ChainPhysics = {
    spawnChains: (key) => void (live.add(key), calls.push(`spawn ${key}`)),
    removeChains: (key) => void (live.delete(key), calls.push(`remove ${key}`)),
    strikeChains: (at) => void calls.push(at ? `strike ${at.map((v) => v.toFixed(1)).join(',')}` : 'strike none'),
    kickChains: (key) => void calls.push(`kick ${key}`),
    stepChains: () => true,
    chainPoints: () => false,
  }
  const chains = new BasketChains(physics, () => new Float32Array(2 * 3 * 3), 2, 3)
  return { chains, calls, live }
}

describe('the chains of the baskets', () => {
  it('are simulated for the few baskets nearest the player, and drawn for those a little further off', () => {
    const { chains, live } = fake()
    chains.addTile({ col: 0, row: 0 }, { trees: [0, 10, 20, 25, 28, 40, 500].map((x) => basketAt(x, 0)) })
    chains.update({ x: 0, y: 1, z: 0 }, [], 1 / 60)
    expect(live.size).toBe(LIVE_BASKETS)
    expect(chains.drawn.map((basket) => basket.foot[0])).toEqual([0, 10, 20, 25, 28, 40])
    expect(chains.drawn.filter((basket) => basket.live).map((basket) => basket.foot[0])).toEqual([0, 10, 20, 25])
    expect(chains.changed).toBe(true)
    // Nothing moved and nobody came or went: nothing to draw anew.
    chains.changed = false
    chains.update({ x: 0, y: 1, z: 0 }, [], 1 / 60)
    expect(chains.changed).toBe(false)
    // Walking off, the baskets left behind are let go and the ones ahead taken up.
    chains.update({ x: 500, y: 1, z: 0 }, [], 1 / 60)
    expect(chains.drawn.map((basket) => basket.foot[0])).toEqual([500])
    expect(live.size).toBe(1)
    expect(500 - 40).toBeGreaterThan(DRAW_REACH)
  })

  it('meet the disc that flies among them, and are kicked where a disc was caught', () => {
    const { chains, calls } = fake()
    chains.addTile({ col: 0, row: 0 }, { trees: [basketAt(0, 0), basketAt(20, 0)] })
    // A disc lying far from any basket is nothing to the chains; one at a basket's chains is.
    chains.update({ x: 0, y: 1, z: 5 }, [[1, { x: 9, y: 0.1, z: 3 }]], 1 / 60)
    expect(calls).toContain('strike none')
    calls.length = 0
    chains.update({ x: 0, y: 1, z: 5 }, [[1, { x: 20.3, y: 1, z: 0.2 }]], 1 / 60)
    expect(calls).toContain('strike 20.3,1.0,0.2')
    chains.kick({ x: 20, y: 1, z: 0 }, [5, 0, 0])
    expect(calls.filter((call) => call.startsWith('kick'))).toHaveLength(1)
    // A basket nobody is near has no chains to kick.
    chains.kick({ x: 300, y: 1, z: 0 }, [5, 0, 0])
    expect(calls.filter((call) => call.startsWith('kick'))).toHaveLength(1)
  })

  it('are taken down with their tile', () => {
    const { chains, live } = fake()
    chains.addTile({ col: 2, row: 3 }, { trees: [basketAt(0, 0)] })
    chains.update({ x: 0, y: 1, z: 0 }, [], 1 / 60)
    expect(live.size).toBe(1)
    chains.removeTile({ col: 2, row: 3 })
    expect(live.size).toBe(0)
    chains.update({ x: 0, y: 1, z: 0 }, [], 1 / 60)
    expect(chains.drawn).toEqual([])
  })

  it('hang at rest, swing when kicked and settle, in the real physics', async () => {
    const motor = await flatMotor()
    const chains = new BasketChains(motor)
    chains.addTile({ col: 0, row: 0 }, { trees: [basketAt(3, -4)] })
    const eye = { x: 0, y: 1, z: 0 }
    chains.update(eye, [], 1 / 60)
    const basket = chains.drawn[0]!
    expect(basket.points).toHaveLength(chains.ropes * chains.each * 3)
    const rest = Float32Array.from(basket.points)
    // Every point hangs between the tray and the band, inside the tray.
    for (let i = 0; i < rest.length; i += 3) {
      expect(Math.hypot(rest[i]! - 3, rest[i + 2]! + 4)).toBeLessThan(BASKET_RADIUS)
      expect(rest[i + 1]!).toBeGreaterThan(BASKET_TRAY)
      expect(rest[i + 1]!).toBeLessThan(BASKET_HEIGHT)
    }
    for (let i = 0; i < 360; i++) chains.update(eye, [], 1 / 60)
    chains.changed = false
    chains.update(eye, [], 1 / 60)
    expect(chains.changed, 'asleep: nothing to draw anew').toBe(false)
    const apart = (a: ArrayLike<number>, b: ArrayLike<number>) => Math.max(...Array.from(a, (v, i) => Math.abs(v - b[i]!)))
    expect(apart(basket.points, rest)).toBeLessThan(0.05)
    const hung = Float32Array.from(basket.points)
    chains.kick({ x: 3, y: 1, z: -4 }, [8, 0, 0])
    for (let i = 0; i < 6; i++) chains.update(eye, [], 1 / 60)
    expect(chains.changed).toBe(true)
    expect(apart(basket.points, hung)).toBeGreaterThan(0.03)
    for (let i = 0; i < 600; i++) chains.update(eye, [], 1 / 60)
    expect(apart(basket.points, hung)).toBeLessThan(0.03)
    motor.dispose()
  })
})
