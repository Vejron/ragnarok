import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { Vector3 } from '@ragnarok/engine'
import { BLASTS, explosion } from '@/render/explosion'
import { Debris, type Trail } from '@/render/debris'
import { Group } from '@ragnarok/engine'
import type { FxWorld } from '@/render/tyres'

type Spawn = { velocity: readonly [number, number, number]; life: number; bounce?: boolean; gravity?: number; shape?: string; glow?: number; emissive?: boolean; hold?: boolean }

/**
 * Sets off a tank shell's blast whose shell was leaning `lean`, with `alive` particles of smoke in the
 * air already, and returns what it threw: the particles, the chunks' velocities, the materials of what
 * was thrown as meshes and the trails some of them were given.
 */
function blast(lean: readonly [number, number], alive = 0) {
  const particles: Spawn[] = []
  const chunks: Vector3[] = []
  const materials: unknown[] = []
  const trails: Trail[] = []
  const pool = { alive, spawn: (p: Spawn) => particles.push(p) }
  const halos: Spawn[] = []
  const billows: Spawn[] = []
  const world = {
    camera: new Vector3(0, 2, 20), smoke: pool, glow: pool, halo: { alive: 0, spawn: (p: Spawn) => halos.push(p) },
    blast: { alive: 0, spawn: (p: Spawn) => billows.push(p) }, surfaceAt: () => 0, groundAt: () => 0,
  }
  const debris = {
    throw: (mesh: { material: unknown }, velocity: Vector3, _spin: Vector3, _rest: number, _life: number, _owned: unknown[], _sink: number, trail: Trail | null = null) => {
      chunks.push(velocity)
      materials.push(mesh.material)
      if (trail) trails.push(trail)
    },
  }
  explosion(world as unknown as FxWorld, debris as unknown as Debris, new Vector3(0, 0, 0), 5.6, BLASTS.shell, lean)
  // The dirt and the falling sparks: what is thrown, not what billows or rises.
  const thrown = particles.filter((p) => p.gravity === 9.8)
  const mean = (of: (v: readonly [number, number, number]) => number) => thrown.reduce((sum, p) => sum + of(p.velocity), 0) / thrown.length
  return { thrown, chunks, materials, trails, halos, billows, particles, x: mean((v) => v[0]), y: mean((v) => v[1]), z: mean((v) => v[2]) }
}

describe('an explosion', () => {
  beforeEach(() => {
    // The same throws every run.
    let seed = 12345
    vi.spyOn(Math, 'random').mockImplementation(() => ((seed = (seed * 16807) % 2147483647) - 1) / 2147483646)
  })
  afterEach(() => vi.restoreAllMocks())

  it('throws its earth and sparks evenly all round for a shell from straight above', () => {
    const even = blast([0, 0])
    expect(even.thrown.length).toBeGreaterThan(40)
    expect(Math.abs(even.x)).toBeLessThan(2.5)
    expect(Math.abs(even.z)).toBeLessThan(2.5)
  })

  it('glows: one halo round its fire, and a fireball and its smoke played from the book of frames', () => {
    const { halos, billows } = blast([0, 0])
    expect(halos.length).toBe(1)
    expect(halos[0]!.shape).toBe('glare')
    // A few big pictures, not dozens of puffs: the fire from the blast's book, the smoke from the smoke's.
    const fire = billows.filter((p) => p.shape === 'flipbook')
    const smoke = billows.filter((p) => p.shape === 'smokebook')
    expect(fire.length).toBeGreaterThanOrEqual(4)
    expect(smoke.length).toBeGreaterThanOrEqual(3)
    expect(fire.length + smoke.length).toBe(billows.length)
    expect(billows.length).toBeLessThan(16)
  })

  it('throws fragments that draw threads of smoke behind them, and none into a room already full of smoke', () => {
    const { trails, particles, chunks } = blast([0, 0])
    expect(trails.length).toBeGreaterThanOrEqual(3)
    expect(trails.length).toBeLessThan(chunks.length)
    // Each leaves a puff where it is, often enough that the puffs run together.
    const before = particles.length
    for (const trail of trails) {
      expect(trail.every).toBeLessThan(0.02)
      expect(trail.until).toBeGreaterThan(0.5)
      trail.drop(new Vector3(3, 4, 5))
    }
    expect(particles.length).toBe(before + trails.length)
    expect(particles[particles.length - 1]!.shape).toBe('puff')
    expect(blast([0, 0], 900).trails.length).toBe(0)
  })

  it('leaves a haze of dust hanging over the ground when the rest has gone', () => {
    const haze = blast([0, 0]).particles.filter((p) => p.shape === 'puff' && p.hold && p.life >= 5)
    expect(haze.length).toBeGreaterThanOrEqual(1)
    expect(haze.length).toBeLessThanOrEqual(3)
  })

  it('makes no material for a chunk: those of one colour share one', () => {
    const first = blast([0, 0]).materials
    const second = blast([0, 0]).materials
    expect(new Set([...first, ...second]).size).toBeLessThanOrEqual(2)
  })

  it('throws them ahead of a shell that skimmed in, and lower', () => {
    const even = blast([0, 0])
    const east = blast([1, 0])
    expect(east.x).toBeGreaterThan(8)
    expect(Math.abs(east.z)).toBeLessThan(2.5)
    expect(east.y).toBeLessThan(even.y)
    // The chunks go the same way, taken together.
    expect(east.chunks.length).toBeGreaterThan(0)
    expect(east.chunks.reduce((sum, velocity) => sum + velocity.x, 0) / east.chunks.length).toBeGreaterThan(2)
  })
})

describe('a thrown piece with a trail', () => {
  it('leaves something behind it while it flies, at most once a frame, and nothing once it is old or has landed', () => {
    const debris = new Debris()
    const dropped: number[] = []
    debris.throw(new Group(), new Vector3(10, 10, 0), new Vector3(), 0.05, 8, [], 0, { every: 0.03, until: 0.5, drop: (at) => dropped.push(at.x) })
    for (let i = 0; i < 20; i++) debris.update(0.02)
    // 0.4 s of flight in frames of 0.02 s: one every other frame.
    expect(dropped.length).toBe(10)
    expect(dropped[1]!).toBeGreaterThan(dropped[0]!)
    for (let i = 0; i < 200; i++) debris.update(0.02)
    // Up to half a second old and no longer.
    expect(dropped.length).toBeLessThanOrEqual(13)
    // One that lies still leaves nothing.
    const still: number[] = []
    debris.throw(new Group(), new Vector3(0, 0, 0), new Vector3(), 0.05, 8, [], 0, { every: 0.03, until: 5, drop: (at) => still.push(at.x) })
    for (let i = 0; i < 50; i++) debris.update(0.02)
    expect(still.length).toBe(0)
  })
})
