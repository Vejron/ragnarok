import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { Group, Mesh, Vec3 } from '@ragnarok/engine'
import { beforeAll, describe, expect, it } from 'vitest'
import { Presenters, type Frame } from '@/entities/presenter'
import { Scanners, scannerAt } from '@/entities/presenters/scanner'
import { Seating } from '@/entities/presenters/seating'
import { Vehicles, type VehicleWorld } from '@/entities/presenters/vehicles'
import { EntityStore } from '@/entities/store'
import { FLAG_LAMP, KIND_SCANNER, KIND_SPORTS } from '@/net/codec'
import type { Components } from '@/net/components.generated'
import { parseCarModel } from '@/render/car'
import { Particles } from '@/render/particles'
import { Skidmarks } from '@/render/skidmarks'
import { SCANNER_LAMPS, SCANNER_SWEEP_MS } from '@/sim/consts'

beforeAll(async () => {
  for (const name of ['scanner', 'sports'] as const) {
    const bytes = readFileSync(resolve(process.cwd(), `public/models/${name}.glb`))
    const copy = new Uint8Array(bytes.length)
    copy.set(bytes)
    await parseCarModel(name, copy.buffer)
  }
})

/** A vehicle of `kind` at `x` metres with `hp` left, sending `flags` if any. */
const vehicle = (kind: number, x: number, flags = 0, hp = 100): Components => ({
  kind: { kind }, place: { x: x * 100, y: 100, z: 0 }, orientation: { qx: 0, qy: 0, qz: 0 }, steer: { steer: 0, throttle: 0, slip: 0 }, health: { hp },
  ...(flags ? { flags: { flags, stance: 0, held: 0 } } : {}),
})

function harness() {
  const held: { x: number; color: number }[] = []
  const fx = { smoke: new Particles(50), glow: new Particles(10, true), skids: new Skidmarks(10), groundAt: () => 0, surfaceAt: () => 0, camera: new Vec3(0, 5, 10) }
  const world: VehicleWorld = {
    root: new Group(),
    sounds: { begin() {}, end() {}, engine() {}, drop() {}, thud() {}, footstep() {} } as never,
    effects: {} as never,
    rounds: {} as never,
    debris: {} as never,
    lights: { hold: (x: number, _y: number, _z: number, light: { color: number }) => held.push({ x, color: light.color }) } as never,
    fx: () => fx as never,
    castRay: () => null,
    driven: () => null,
    seated: () => null,
    listen() {},
    ownShot() {},
  }
  const store = new EntityStore()
  const machines = new Presenters<Frame>()
  const vehicles = machines.add(new Vehicles(world, machines.add(new Seating())))
  machines.add(new Scanners(world, vehicles))
  /** One frame at `tick` with the frame's clock at `now` milliseconds; the lights it holds. */
  const draw = (now: number, tick = 1) => {
    held.length = 0
    machines.run(store.sampleAll(tick), { tick, dt: 1 / 60, now, localId: null })
    return held.slice()
  }
  /** Which of vehicle `id`'s scanner lamps are drawn glowing, the driver's side first. */
  const glowing = (id: number) => Array.from({ length: SCANNER_LAMPS }, (_, index) => {
    const lamp = vehicles.model(id)!.root.getObjectByName(`scanner_${index}`)
    return lamp instanceof Mesh && !lamp.material.lit
  })
  return { store, draw, glowing }
}

describe("a Sentinel's scanner", () => {
  it('sweeps from the driver\'s side to the other and back, one lamp lit at a time with a dimmer trail behind it', () => {
    const step = SCANNER_SWEEP_MS / SCANNER_LAMPS
    const lit = Array.from({ length: 2 * SCANNER_LAMPS }, (_, k) => scannerAt(k * step + 1, SCANNER_LAMPS))
    expect(lit.map((at) => at.lit)).toEqual([0, 1, 2, 3, 4, 5, 6, 7, 7, 6, 5, 4, 3, 2, 1, 0])
    // Going out, the trail is the lamps it has passed; coming back, the ones on the far side.
    expect(lit[3]!.trail).toEqual([2, 1])
    expect(lit[0]!.trail).toEqual([])
    expect(lit[10]!.trail).toEqual([6, 7])
    // And round again.
    expect(scannerAt(2 * SCANNER_SWEEP_MS + 1, SCANNER_LAMPS).lit).toBe(0)
  })

  it('runs while its lamps are on, throwing red light, and goes dark when they go off or it is wrecked', () => {
    const { store, draw, glowing } = harness()
    store.push(1, new Map([[1, vehicle(KIND_SCANNER, 0, FLAG_LAMP)]]), true)
    const step = SCANNER_SWEEP_MS / SCANNER_LAMPS
    const first = draw(1)
    expect(glowing(1)).toEqual([true, false, false, false, false, false, false, false])
    expect(first).toHaveLength(1)
    expect(first[0]!.color).toBe(0xff2a1a)
    // Three steps on, the light has moved towards the passenger's side with two lamps glowing behind it.
    const later = draw(3 * step + 1)
    expect(glowing(1)).toEqual([false, true, true, true, false, false, false, false])
    expect(later[0]!.x).toBeGreaterThan(first[0]!.x)

    store.push(2, new Map([[1, { ...vehicle(KIND_SCANNER, 0), flags: { flags: 0, stance: 0, held: 0 } }]]), true)
    expect(draw(5 * step, 2)).toHaveLength(0)
    expect(glowing(1).some(Boolean)).toBe(false)

    store.push(3, new Map([[1, vehicle(KIND_SCANNER, 0, FLAG_LAMP, 0)]]), true)
    expect(draw(6 * step, 3)).toHaveLength(0)
    expect(glowing(1).some(Boolean)).toBe(false)
  })

  it('is on no other car', () => {
    const { store, draw } = harness()
    store.push(1, new Map([[2, vehicle(KIND_SPORTS, 0, FLAG_LAMP)]]), true)
    expect(draw(1)).toHaveLength(0)
  })
})
