import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { beforeAll, describe, expect, it, vi } from 'vitest'
import { boxOf, triangleCount } from './helpers'
import { HeliModel, parseHeliModel } from '@/render/heli'
import { Vector3 } from '@ragnarok/engine'
import { HELI_HALF_EXTENTS, HELI_POD_PIVOTS, HELI_ROTOR_HUB, HELI_ROTOR_RADIUS } from '@/sim/consts'

const IDENTITY: [number, number, number, number] = [0, 0, 0, 1]

beforeAll(async () => {
  const bytes = readFileSync(resolve(process.cwd(), 'public/models/heli.glb'))
  // A copy made here, so it is an ArrayBuffer of the realm the loader checks against.
  const copy = new Uint8Array(bytes.length)
  copy.set(bytes)
  await parseHeliModel(copy.buffer)
})

function named(heli: HeliModel, name: string) {
  return heli.root.getObjectByName(name)!
}

describe('HeliModel', () => {
  it('has a rotor on the game’s hub as wide as the game’s, a tail rotor, and no gun', () => {
    const heli = new HeliModel()
    const rotor = named(heli, 'rotor')
    expect(rotor.position.y).toBeCloseTo(HELI_ROTOR_HUB, 2)
    const blades = boxOf(rotor)
    expect(Math.max(blades.max.x, -blades.min.x, blades.max.z, -blades.min.z)).toBeCloseTo(HELI_ROTOR_RADIUS, 1)
    expect(named(heli, 'tail_rotor')).toBeTruthy()
    expect(heli.root.getObjectByName('turret')).toBeFalsy()
    expect(heli.root.getObjectByName('gun')).toBeFalsy()
    heli.dispose()
  })

  it('stands its skids on the bottom of the game’s box and its pods’ mouths where the rockets leave', () => {
    const heli = new HeliModel()
    const hull = boxOf(named(heli, 'hull'))
    expect(hull.min.y).toBeCloseTo(-HELI_HALF_EXTENTS[1], 2)
    // Each pod's front is level with its mouth, and round it.
    for (const [x, y, z] of HELI_POD_PIVOTS) {
      expect(Math.abs(x)).toBeLessThan(hull.max.x)
      expect(Math.abs(y)).toBeLessThan(HELI_HALF_EXTENTS[1])
      expect(z).toBeGreaterThan(hull.min.z)
    }
    heli.dispose()
  })

  it('has a cockpit for its pilot with a collective and no throttle, hidden until they look out of it', () => {
    const heli = new HeliModel()
    expect(named(heli, 'cockpit').visible).toBe(false)
    expect(heli.root.getObjectByName('throttle')).toBeFalsy()
    heli.showCockpit({ throttle: 0, lift: 0, speed: 0, height: 0 })
    expect(named(heli, 'cockpit').visible).toBe(true)
    // Right down, the collective's arm, running ahead from its hinge, swings down from where it was built.
    expect(new Vector3(0, 0, -1).applyQuaternion(named(heli, 'lift_lever').quaternion).y).toBeLessThan(-0.3)
    heli.showCockpit(null)
    expect(named(heli, 'cockpit').visible).toBe(false)
    heli.dispose()
  })

  it('stays low-poly, its pilot’s cockpit and all', () => {
    const heli = new HeliModel()
    const triangles = triangleCount(heli.root)
    expect(triangles).toBeLessThan(2500)
    heli.dispose()
  })

  it('turns its rotor as fast as the physics says, whoever sits in it', () => {
    let now = 1000
    const clock = vi.spyOn(performance, 'now').mockImplementation(() => now)
    const heli = new HeliModel()
    const rotor = named(heli, 'rotor')
    // A pilot aboard, but the rotor not yet turning: it stays still.
    heli.setRotor(0)
    for (let k = 0; k < 30; k++, now += 16) heli.update([0, 0, 0], IDENTITY, 0, [3, 0], null)
    expect(rotor.rotation.y).toBe(0)
    // Nobody aboard, but still turning (autorotating, or spinning down): it turns.
    heli.setRotor(0.8)
    for (let k = 0; k < 30; k++, now += 16) heli.update([0, 0, 0], IDENTITY, 0, [0, 0], null)
    expect(Math.abs(rotor.rotation.y)).toBeGreaterThan(0)
    heli.dispose()
    clock.mockRestore()
  })
})
