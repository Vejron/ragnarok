import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { describe, expect, it } from 'vitest'
import { Vector3 } from '@ragnarok/engine'
import { Character, Crowd, parseCharacter } from '@/render/character'
import { GETUP_TICKS, STANDING_Y } from '@/sim/consts'
import { DEATH_BODY } from '@/net/codec'
import { flatMotor } from './worlds'
import { posed } from './helpers'

// Who gets a ragdoll, the throws, the cap and getting up are `client_core::figure::ragdoll`'s, and its
// Rust tests hold them. These hold the browser's side of it: a `Character` told what is seen of it
// (`fallen`, `killed`), run by the people's ragdolls (`People.ragdolls`) and posed by them
// (`driveRagdoll`), as `Bodies.knockdowns` does each frame.

const file = resolve(process.cwd(), 'public/models/player.glb')

async function crowd() {
  const bytes = readFileSync(file)
  const copy = new Uint8Array(bytes.length)
  copy.set(bytes)
  const c = new Crowd()
  c.asset = await parseCharacter(copy.buffer)
  return await posed(c)
}

describe('A ragdolled soldier', () => {
  it('is thrown, lands, and gets up again where it lies', async () => {
    const c = await crowd()
    const motor = await flatMotor()
    const person = new Character(c, 1)
    const people = c.people!
    const hips = () => (person as unknown as { bones: Map<string, import('@ragnarok/engine').Node> }).bones.get('hips')!.getWorldPosition(new Vector3())
    let at: [number, number, number] = [0, STANDING_Y, 0]
    const frame = (down: boolean) => {
      person.update(at, 0, 0, 0, true, 1 / 60)
      person.fallen(down, false, at, [8, 5, 0], 0)
      if (people.ragdolls(motor.sim, [0, 5, 10], 1 / 60) > 0) person.driveRagdoll()
    }
    for (let i = 0; i < 10; i++) frame(false)
    const standing = hips()
    // Thrown along +x; the server's capsule slides there too.
    for (let i = 0; i < 120; i++) {
      at = [Math.min(4, i * 0.08), STANDING_Y, 0]
      frame(true)
    }
    expect(person.ragdolled).toBe(true)
    const lying = hips()
    expect(lying.x).toBeGreaterThan(2.5)
    expect(lying.y).toBeLessThan(standing.y - 0.4)
    // Up again: through the get-up clip and back on its feet over the capsule.
    // A frame is a tick, and getting up takes `GETUP_TICKS`.
    for (let i = 0; i < GETUP_TICKS + 30; i++) frame(false)
    expect(person.ragdolled).toBe(false)
    const up = hips()
    expect(up.y).toBeCloseTo(standing.y, 1)
    expect(Math.hypot(up.x - at[0], up.z - at[2])).toBeLessThan(0.3)
    expect(person.blend.get('getup_back') ?? 0).toBeLessThan(0.5)
    expect(person.blend.get('getup_front') ?? 0).toBeLessThan(0.5)
    motor.dispose()
    person.dispose()
    c.dispose()
  })

  it('killed, flies back off its feet as a ragdoll, comes to rest lying down and is frozen as it lies', async () => {
    const c = await crowd()
    const motor = await flatMotor()
    const person = new Character(c, 1)
    const people = c.people!
    const hips = () => (person as unknown as { bones: Map<string, import('@ragnarok/engine').Node> }).bones.get('hips')!.getWorldPosition(new Vector3())
    const at: [number, number, number] = [0, STANDING_Y, 0]
    const frame = (dead: boolean) => {
      person.update(at, 0, 0, 0, true, 1 / 60)
      person.fallen(false, dead, at, [0, 0, 0], 0)
      if (people.ragdolls(motor.sim, [0, 5, 10], 1 / 60) > 0) person.driveRagdoll()
    }
    for (let i = 0; i < 10; i++) frame(false)
    const standing = hips()
    // A round from the front (-z), going towards +z (a yaw of π), knocks it back along +z.
    person.dead = true
    person.killed(DEATH_BODY, Math.PI, 4.3)
    frame(true)
    expect(person.ragdolled).toBe(true)
    // How it tumbles hangs on the last digit of the pose it is thrown from, which a rebuild of the model
    // changes: it has lain still in four seconds or in ten.
    for (let i = 0; i < 900 && person.ragdolled; i++) frame(true)
    expect(person.ragdolled).toBe(false)
    expect(person.frozen).toBe(true)
    const lying = hips()
    expect(lying.z).toBeGreaterThan(0.5)
    expect(lying.y).toBeLessThan(standing.y - 0.4)
    // Frozen, it stays as it lies.
    for (let i = 0; i < 30; i++) frame(true)
    expect(hips().distanceTo(lying)).toBeLessThan(1e-4)
    // Respawned: on its feet again.
    person.dead = false
    for (let i = 0; i < 10; i++) frame(false)
    expect(person.frozen).toBe(false)
    expect(hips().y).toBeCloseTo(standing.y, 1)
    motor.dispose()
    person.dispose()
    c.dispose()
  })

  it('first seen dead, is laid down at once rather than thrown', async () => {
    const c = await crowd()
    const motor = await flatMotor()
    const person = new Character(c, 1)
    const people = c.people!
    const hips = () => (person as unknown as { bones: Map<string, import('@ragnarok/engine').Node> }).bones.get('hips')!.getWorldPosition(new Vector3())
    const at: [number, number, number] = [0, STANDING_Y, 0]
    person.dead = true
    for (let i = 0; i < 5; i++) {
      person.update(at, 0, 0, 0, true, 1 / 60)
      person.fallen(false, true, at, [0, 0, 0], 0)
      if (people.ragdolls(motor.sim, [0, 5, 10], 1 / 60) > 0) person.driveRagdoll()
      expect(person.ragdolled).toBe(false)
    }
    expect(hips().y).toBeLessThan(STANDING_Y - 0.5)
    motor.dispose()
    person.dispose()
    c.dispose()
  })
})
