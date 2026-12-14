import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { describe, expect, it } from 'vitest'
import { Blips, DISC_CLAIM_MS } from '@/blips'
import { Character, Crowd, parseCharacter } from '@/render/character'
import { buildDisc, discBank, turned } from '@/render/disc'
import { backswingPhase } from '@/render/golfclub'
import { Rockets } from '@/render/rockets'
import { PROJECTILE_DISC_DRIVER, PROJECTILE_GOLF_BALL } from '@/net/codec'
import { DISC_DRIVER_SPEED, DISC_RADIUS, GOLF_CURVE_FRAMES, GOLF_MISS_FRAMES, GOLF_PURE_FRAMES } from '@/sim/consts'
import { calledThrow, discArc } from '@/sim/disc'
import { ITEM_DISC_DRIVER, ITEM_DISC_PUTTER, itemDef } from '@/sim/items'
import { boxOf, posed } from './helpers'
import { flatMotor } from './worlds'

describe('a disc golf disc', () => {
  it('is an item of its own kind, thrown on the meter and never used up', () => {
    for (const item of [ITEM_DISC_DRIVER, ITEM_DISC_PUTTER]) expect(itemDef(item)).toMatchObject({ kind: 'disc', stance: 'hold', damage: 0, stack: 1 })
    expect(itemDef(ITEM_DISC_DRIVER)!.name).toBe('Driver disc')
    expect(itemDef(ITEM_DISC_PUTTER)!.name).toBe('Putter disc')
  })

  it('is drawn as wide as it is, and thin', () => {
    for (const item of [ITEM_DISC_DRIVER, ITEM_DISC_PUTTER]) {
      const box = boxOf(buildDisc(item))
      expect(box.max.x - box.min.x).toBeCloseTo(DISC_RADIUS * 2, 2)
      expect(box.max.y - box.min.y).toBeLessThan(0.04)
    }
  })

  it('is tilted into the turn its flight makes, and lies flat once it is slow', () => {
    let bank = 0
    // Turning right at full speed: the right side drops, a little more each frame, and no further than it may.
    for (let i = 0; i < 120; i++) bank = discBank(bank, 0.3, DISC_DRIVER_SPEED, 1 / 60)
    expect(bank).toBeGreaterThan(0.3)
    expect(bank).toBeLessThanOrEqual(0.7)
    const right = bank
    for (let i = 0; i < 120; i++) bank = discBank(bank, -0.3, DISC_DRIVER_SPEED, 1 / 60)
    expect(bank).toBeCloseTo(-right, 2)
    for (let i = 0; i < 120; i++) bank = discBank(bank, -0.3, 1, 1 / 60)
    expect(Math.abs(bank)).toBeLessThan(0.01)
    // A heading that goes down is a turn to the right, the short way round.
    expect(turned(0.2, 0.1)).toBeCloseTo(0.1)
    expect(turned(-3.1, 3.1)).toBeCloseTo(2 * Math.PI - 6.2)
  })

  it('in flight is flat to the ground, banked into a turn, and found as the nearest disc', () => {
    const rockets = new Rockets()
    rockets.place(7, PROJECTILE_DISC_DRIVER, [0, 2, 0], [0, 0, -20])
    rockets.place(8, PROJECTILE_GOLF_BALL, [0.5, 2, 0], [0, 0, -20])
    expect(rockets.nearestDisc({ x: 1, y: 2, z: 0 }, 3)).toBe(7)
    expect(rockets.nearestDisc({ x: 10, y: 2, z: 0 }, 3)).toBeNull()
    expect([...rockets.discsDrawn()].map(([id]) => id)).toEqual([7])
    expect(rockets.kindOf(7)).toBe(PROJECTILE_DISC_DRIVER)
    rockets.remove(7)
    expect(rockets.nearestDisc({ x: 0, y: 2, z: 0 }, 3)).toBeNull()
    rockets.dispose()
  })
})

describe('a throw', () => {
  const strike = (power: number, curve: number, mishit = false) => ({ power, curve, mishit })

  it('is called by how it was let go: early a hyzer, late an anhyzer, far off a mishit', () => {
    expect(calledThrow(strike(0.8, 0))).toBe('Pure')
    expect(calledThrow(strike(1.1, 0))).toBe('Full send, pure!')
    expect(calledThrow(strike(1, -1 / GOLF_CURVE_FRAMES))).toBe('Slight hyzer')
    expect(calledThrow(strike(1, -1))).toBe('Hyzer')
    expect(calledThrow(strike(1, 0.5))).toBe('Slight anhyzer')
    expect(calledThrow(strike(1.1, 2))).toBe('Anhyzer')
    expect(calledThrow(strike(0.4, -1, true))).toBe('Early release')
    expect(calledThrow(strike(0.4, 1, true))).toBe('Griplock')
    expect(GOLF_MISS_FRAMES).toBeGreaterThan(GOLF_PURE_FRAMES + GOLF_CURVE_FRAMES)
  })

  it('has an arc out of the WASM: the flight, the skid, and a ring where the disc comes to lie', async () => {
    const motor = await flatMotor()
    const eye: [number, number, number] = [0, 1.5, 0]
    const drive = discArc(motor.discPath(ITEM_DISC_DRIVER, eye, 0, 0, false, 4))!
    const putt = discArc(motor.discPath(ITEM_DISC_PUTTER, eye, 0, 0, false, 4))!
    const lie = drive.firstImpact!
    // The server's own flight (`a_full_drive_flies_about_ninety_metres_and_a_putt_a_quarter_of_it`): along -Z, a little left.
    expect(-lie[2]).toBeGreaterThan(80)
    expect(-lie[2]).toBeLessThan(110)
    expect(lie[0]).toBeLessThan(0)
    expect(-putt.firstImpact![2]).toBeGreaterThan(18)
    expect(-putt.firstImpact![2]).toBeLessThan(30)
    expect(drive.points.length).toBeLessThanOrEqual(100)
    expect(drive.flying).toBeGreaterThan(10)
    expect(drive.flying).toBeLessThan(drive.points.length)
    // Thrown high it climbs higher, and an item that is no disc has no arc.
    const high = discArc(motor.discPath(ITEM_DISC_DRIVER, eye, 0, 0, true, 4))!
    const top = (points: readonly (readonly number[])[]) => Math.max(...points.map((p) => p[1]!))
    expect(top(high.points)).toBeGreaterThan(top(drive.points) + 3)
    expect(discArc(motor.discPath(1, eye, 0, 0, false, 4))).toBeNull()
    motor.dispose()
  })

  it('is followed on the map once its disc is seen near the hand, and no other disc is', () => {
    const blips = new Blips()
    expect(blips.sawDisc(4, 0, 1, 0, 0)).toBe(false)
    blips.threwDisc(0, 1, 0, 1000)
    expect(blips.awaitingDisc(1100)).toBe(true)
    expect(blips.sawDisc(5, 40, 1, 0, 1100)).toBe(false)
    expect(blips.sawDisc(6, 0.5, 1.2, -0.4, 1100)).toBe(true)
    expect(blips.disc).toBe(6)
    expect(blips.awaitingDisc(1100)).toBe(false)
    // A throw whose disc never shows is given up on.
    blips.threwDisc(0, 1, 0, 2000)
    expect(blips.disc).toBeNull()
    expect(blips.sawDisc(7, 0, 1, 0, 2000 + DISC_CLAIM_MS + 1)).toBe(false)
  })
})

describe('a soldier with a disc', () => {
  const file = resolve(process.cwd(), 'public/models/player.glb')

  async function crowd() {
    const bytes = readFileSync(file)
    const copy = new Uint8Array(bytes.length)
    copy.set(bytes)
    const c = new Crowd()
    c.asset = await parseCharacter(copy.buffer)
    return posed(c)
  }

  const stand = (person: Character, seconds: number) => {
    for (let t = 0; t < seconds; t += 1 / 60) person.update([0, 0.85, 0], 0, 0, 0, true, 1 / 60)
  }
  const handDisc = (person: Character) => (person as unknown as { disc: { visible: boolean } | null }).disc

  it('carries it as anything else, reaches back as the throw is charged, and lets go of it at the release', async () => {
    const c = await crowd()
    // One clip for every stance, as the golf swing is.
    expect(c.asset!.clips.has('disc_throw')).toBe(true)
    const person = new Character(c, 1)
    person.held = ITEM_DISC_DRIVER
    stand(person, 1)
    expect(person.blend.get('disc_throw') ?? 0).toBeLessThan(0.05)
    expect(person.blend.get('golf_swing') ?? 0).toBe(0)
    expect(handDisc(person)!.visible).toBe(true)
    // Charging: the reach back.
    for (let t = 0; t < 0.6; t += 1 / 60) {
      person.clubPose = backswingPhase(1)
      person.update([0, 0.85, 0], 0, 0, 0, true, 1 / 60)
    }
    expect(person.blend.get('disc_throw')!).toBeGreaterThan(0.8)
    expect(handDisc(person)!.visible).toBe(true)
    // Thrown: by the follow-through the disc has left the hand, and it is back when the throw is over.
    person.swing()
    stand(person, 0.35)
    expect(handDisc(person)!.visible).toBe(false)
    stand(person, 3)
    expect(handDisc(person)!.visible).toBe(true)
    expect(person.blend.get('disc_throw') ?? 0).toBeLessThan(0.05)
    person.dispose()
    c.dispose()
  })

  it('throws from the top, with no wind-up, when the throw is first heard of as the disc leaves', async () => {
    const c = await crowd()
    const person = new Character(c, 1)
    person.held = ITEM_DISC_PUTTER
    stand(person, 0.5)
    person.swing(true)
    stand(person, 0.2)
    expect(handDisc(person)!.visible).toBe(false)
    person.dispose()
    c.dispose()
  })
})
