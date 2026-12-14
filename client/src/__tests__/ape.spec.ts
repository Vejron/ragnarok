import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { Quaternion, Vector3, type Node } from '@ragnarok/engine'
import { describe, expect, it } from 'vitest'
import { Ape, Troop, parseApe } from '@/render/ape'
import { Character, Crowd, parseCharacter } from '@/render/character'
import { Apes } from '@/entities/apes'
import { Avatars } from '@/entities/avatars'
import { Presenters, type Frame } from '@/entities/presenter'
import { Soldiers } from '@/entities/presenters/people'
import { SceneFeed } from './snapshots'
import type { Components, Gripped } from '@/net/components.generated'
import { FLAG_GROUNDED, GRIP_NONE, KIND_APE, KIND_SOLDIER, LIMB_ARM_L, LIMB_LEG_R, PART_HEAD, PART_TORSO } from '@/net/codec'
import { APE_CENTRE, REACH_LEFT, STAND_CENTRE } from '@/sim/consts'
import { ITEM_AK5 } from '@/sim/items'
import { posed } from './helpers'
import { flatMotor } from './worlds'

/** A model's bytes, in an ArrayBuffer of the realm the loader checks against. */
function bytes(name: string) {
  const file = readFileSync(resolve(process.cwd(), 'public/models', name))
  const copy = new Uint8Array(file.length)
  copy.set(file)
  return copy.buffer
}

async function troop() {
  const made = new Troop()
  made.asset = parseApe(bytes('ape.glb'))
  made.soldier = await parseCharacter(bytes('player.glb'))
  return made
}

const DT = 1 / 60

describe('an ape', () => {
  it('has its palms where its hands are said to be, whichever way it faces', async () => {
    const apes = await troop()
    for (const yaw of [0, 1.2, -2.5]) {
      const ape = new Ape(apes)
      // The left hand on the ground ahead and the right up by its shoulder, from the middle of a
      // capsule that faces `yaw`: ahead is -z turned by the yaw.
      const turned = (x: number, y: number, z: number) => new Vector3(x, y, z).applyQuaternion(new Quaternion().setFromAxisAngle(new Vector3(0, 1, 0), yaw))
      const [left, right] = [turned(-0.3, -0.55, -0.45), turned(0.4, 0.6, -0.1)]
      const place = [10, 3 + APE_CENTRE, -4] as const
      ape.update(place, yaw, 0, { lx: left.x, ly: left.y, lz: left.z, rx: right.x, ry: right.y, rz: right.z, flags: REACH_LEFT }, true, false, DT)
      for (const [name, hand] of [['palm_L', left], ['palm_R', right]] as const) {
        const palm = ape.at(name)
        expect(palm.distanceTo(new Vector3(place[0] + hand.x, place[1] + hand.y, place[2] + hand.z)), `${name} at yaw ${yaw}`).toBeLessThan(0.01)
      }
      // Its feet are on the ground under its capsule, and its head over it.
      expect(ape.object.position.y).toBeCloseTo(3)
      expect(ape.at('head').y).toBeGreaterThan(3 + APE_CENTRE)
    }
  })

  it('stands on the ground, hangs by a hand that is on something, and is in the air with none', async () => {
    const ape = new Ape(await troop())
    const hands = (flags: number) => ({ lx: -0.3, ly: -0.5, lz: -0.3, rx: 0.3, ry: -0.5, rz: -0.3, flags })
    const run = (grounded: boolean, flags: number) => {
      for (let i = 0; i < 60; i++) ape.update([0, APE_CENTRE, 0], 0, 0, hands(flags), grounded, false, DT)
      return ape.blend.map((weight) => Math.round(weight))
    }
    expect(run(true, 0)).toEqual([1, 0, 0, 0])
    expect(run(false, REACH_LEFT)).toEqual([0, 0, 1, 0])
    expect(run(false, 0)).toEqual([0, 1, 0, 0])
  })

  it('off its hands stands on a soldier’s feet, hangs under a canopy, and dead lies on its side by the ground', async () => {
    const ape = new Ape(await troop())
    for (let i = 0; i < 60; i++) ape.update([0, 40 + STAND_CENTRE, 0], 0, 0, undefined, false, true, DT)
    expect(ape.object.position.y).toBeCloseTo(40)
    expect(ape.blend.map((weight) => Math.round(weight))).toEqual([0, 0, 1, 0])
    ape.dead = true
    ape.update([0, STAND_CENTRE, 0], 0, 0, undefined, true, false, DT)
    const head = ape.at('head')
    expect(head.y).toBeGreaterThan(0)
    expect(head.y).toBeLessThan(0.6)
    expect(Math.abs(head.x)).toBeGreaterThan(0.6)
  })

  it('sits in a seat with the middle of its head on the seat’s head point, its knees ahead of its hips', async () => {
    const ape = new Ape(await troop())
    const head = new Vector3(0.4, 1.6, -0.2)
    // A hull turned a quarter to the left: its nose, -z, along -x.
    const hull = new Quaternion().setFromAxisAngle(new Vector3(0, 1, 0), Math.PI / 2)
    for (let i = 0; i < 60; i++) ape.seat(head, hull, Math.PI / 2, 0, DT)
    expect(ape.blend.map((weight) => Math.round(weight))).toEqual([0, 0, 0, 1])
    ape.object.updateWorldMatrix(true, true)
    const middle = ape.object.getObjectByName('head')!.localToWorld(new Vector3(0, 0.1, 0))
    expect(middle.distanceTo(head)).toBeLessThan(1e-3)
    const hips = ape.at('hips')
    const knee = ape.at('shin_L')
    expect(hips.x - knee.x).toBeGreaterThan(0.15)
    expect(Math.abs(knee.y - hips.y)).toBeLessThan(0.12)
    expect(head.y - hips.y).toBeGreaterThan(0.55)
  })

  it('holds its gun at its right palm, the barrel the way it looks', async () => {
    const apes = await troop()
    const ape = new Ape(apes)
    ape.held = ITEM_AK5
    const hands = { lx: -0.3, ly: -0.5, lz: -0.3, rx: 0.3, ry: 0.1, rz: -0.4, flags: 0 }
    // Facing +x (a yaw of -π/2), level.
    ape.update([0, APE_CENTRE, 0], -Math.PI / 2, 0, hands, true, false, DT)
    const gun = apes.root.children.find((node) => node !== ape.object)!
    expect(gun).toBeDefined()
    const piece = apes.piece(ITEM_AK5)!
    // The middle of the gun as it was bound, taken to where it is drawn: ahead of the palm, about level with it.
    const bounds = piece.mesh.geometry.bounds
    gun.updateWorldMatrix(true, false)
    const middle = gun.localToWorld(new Vector3(bounds.x, bounds.y, bounds.z))
    const palm = ape.at('palm_R')
    expect(middle.x - palm.x).toBeGreaterThan(0.05)
    expect(Math.abs(middle.z - palm.z)).toBeLessThan(0.15)
    expect(Math.abs(middle.y - palm.y)).toBeLessThan(0.25)
    // Put away, it is gone.
    ape.held = 0
    ape.update([0, APE_CENTRE, 0], -Math.PI / 2, 0, hands, true, false, DT)
    expect(apes.root.children).toEqual([ape.object])
  })
})

/** The world as the soldiers presenter draws it, with the real models: an ape (entity 1) and a soldier (entity 2). */
async function hands() {
  const apes = new Apes(await troop())
  const crowd = new Crowd()
  crowd.asset = await parseCharacter(bytes('player.glb'))
  await posed(crowd)
  const avatars = new Avatars(crowd)
  const presenters = new Presenters<Frame>()
  presenters.add(new Soldiers({ apes, avatars, blobFoot: () => {}, rewave: () => 0, current: () => [0, 0], wade: () => {}, skiRun: () => {}, headlamp: () => {}, footfall: () => {}, handling: () => {}, zombie: () => {} }))
  const store = new SceneFeed()
  let tick = 10
  /**
   * Draws a frame: the ape at the origin facing -z with its hands at `left` and `right` from the middle
   * of its capsule, metres, and the soldier 0.7 m ahead of it, facing the same way, `gripped` or not.
   */
  const draw = (left: readonly number[], right: readonly number[], gripped: Gripped | undefined, flags = 0) => {
    const cm = (v: number) => Math.round(v * 100)
    const ape: Components = { kind: { kind: KIND_APE }, place: { x: 0, y: cm(APE_CENTRE), z: 0 }, heading: { yaw: 0 }, flags: { flags: FLAG_GROUNDED, stance: 0, held: 0 }, reach: { lx: cm(left[0]!), ly: cm(left[1]!), lz: cm(left[2]!), rx: cm(right[0]!), ry: cm(right[1]!), rz: cm(right[2]!), flags: 0 } }
    const soldier: Components = { kind: { kind: KIND_SOLDIER }, place: { x: 0, y: cm(STAND_CENTRE), z: -70 }, heading: { yaw: 0 }, flags: { flags, stance: 0, held: 0 }, ...(gripped ? { gripped } : {}) }
    // The soldier is listed first: it is drawn before the ape whose hands it is in.
    store.push(tick, new Map([[2, soldier], [1, ape]]))
    apes.begin()
    avatars.begin()
    presenters.run(store.sampleAll(tick), { tick, dt: DT, now: tick * 16, localId: null })
    tick += 1
  }
  const soldier = () => avatars.of(2)!
  const bone = (name: string) => (soldier() as unknown as { object: Node }).object.getObjectByName(name)!
  const at = (name: string) => bone(name).getWorldPosition(new Vector3())
  return { draw, soldier, bone, at, ape: () => apes.drawn(1)! }
}

/** The right hand on the soldier's chest, which they hang from, from the middle of the ape. */
const CHEST = [0.1, STAND_CENTRE - APE_CENTRE + 0.2, -0.55] as const

describe('an ape knocked down', () => {
  /** A troop whose apes' ragdolls are the people's, and the flat world they fall in. */
  async function rigged() {
    const apes = new Troop()
    apes.use(bytes('ape.glb'))
    apes.soldier = await parseCharacter(bytes('player.glb'))
    const crowd = new Crowd()
    crowd.asset = await parseCharacter(bytes('player.glb'))
    const made = await posed(crowd)
    apes.people = () => made.people
    const motor = await flatMotor()
    const people = made.people!
    /** A frame as the game has it: the ape drawn, told what is seen of it, and its ragdoll run and posed. */
    const frame = (ape: Ape, place: [number, number, number], reach: Parameters<Ape['update']>[3], down: boolean, dead: boolean, velocity: [number, number, number]) => {
      ape.update(place, 0, 0, reach, true, false, DT)
      ape.fallen(down, dead, place, velocity)
      if (people.ragdolls(motor.sim, [0, 5, 10], DT) > 0) ape.driveRagdoll()
    }
    const dispose = () => {
      motor.dispose()
      made.dispose()
    }
    return { apes, frame, dispose }
  }

  it('is posed by its ragdoll and not by its clips, puts its gun away, and eases back into its clips once up', async () => {
    const { apes, frame, dispose } = await rigged()
    const ape = new Ape(apes)
    const reach = { lx: -0.3, ly: -0.5, lz: -0.3, rx: 0.3, ry: -0.5, rz: -0.3, flags: REACH_LEFT }
    ape.held = ITEM_AK5
    let place: [number, number, number] = [0, APE_CENTRE, 0]
    for (let i = 0; i < 5; i++) frame(ape, place, reach, false, false, [0, 0, 0])
    const head = ape.at('head')
    expect(apes.root.children.length).toBe(2)
    // Thrown along +x, the server's capsule sliding there too: the ragdoll carries it, not its clips.
    for (let i = 0; i < 90; i++) {
      place = [Math.min(3, i * 0.06), APE_CENTRE, 0]
      frame(ape, place, reach, true, false, [6, 2, 0])
    }
    expect(ape.ragdolled).toBe(true)
    expect(ape.at('head').x).toBeGreaterThan(head.x + 1.5)
    expect(ape.at('head').y).toBeLessThan(head.y - 0.3)
    expect(apes.root.children).toEqual([ape.object])
    // Up again, it starts from where the ragdoll left it and is back in its clips in a moment.
    const lying = ape.at('head')
    frame(ape, place, reach, false, false, [0, 0, 0])
    expect(ape.ragdolled).toBe(false)
    expect(ape.at('head').distanceTo(lying)).toBeLessThan(0.3)
    for (let i = 0; i < 30; i++) frame(ape, place, reach, false, false, [0, 0, 0])
    expect(ape.at('head').distanceTo(head.clone().add(new Vector3(place[0], 0, 0)))).toBeLessThan(0.05)
    expect(apes.root.children.length).toBe(2)
    dispose()
  })

  it('dead, lies as its ragdoll left it until it respawns', async () => {
    const { apes, frame, dispose } = await rigged()
    const ape = new Ape(apes)
    const place: [number, number, number] = [0, STAND_CENTRE, 0]
    for (let i = 0; i < 5; i++) frame(ape, place, undefined, false, false, [0, 0, 0])
    const standing = ape.at('head')
    ape.dead = true
    for (let i = 0; i < 900 && !ape.frozen; i++) frame(ape, place, undefined, false, true, [3, 1, 0])
    expect(ape.frozen).toBe(true)
    const lying = ape.at('head')
    expect(lying.y).toBeLessThan(1)
    for (let i = 0; i < 30; i++) frame(ape, place, undefined, false, true, [0, 0, 0])
    expect(ape.at('head').distanceTo(lying)).toBeLessThan(1e-4)
    ape.dead = false
    frame(ape, place, undefined, false, false, [0, 0, 0])
    expect(ape.frozen).toBe(false)
    expect(ape.at('head').distanceTo(standing)).toBeLessThan(0.05)
    dispose()
  })
})

describe('a soldier in an ape’s hands', () => {
  it('has the hand of the arm that is held in the ape’s palm, also when the palm is farther off than the arm is long', async () => {
    const world = await hands()
    const grip = { ape: 1, left: LIMB_ARM_L, right: PART_TORSO, anchor: 1 }
    // Held out to their left within the arm's length, then pulled a metre from them.
    for (const reach of [0.45, 1.0]) {
      for (let i = 0; i < 5; i++) world.draw([-0.2 - reach, CHEST[1] + 0.2, -0.7], CHEST, grip)
      const shoulder = world.at('upper_arm_L')
      const palm = world.ape().at('palm_L')
      const arm = world.at('forearm_L').distanceTo(shoulder) + world.at('hand_L').distanceTo(world.at('forearm_L'))
      expect(world.at('hand_L').distanceTo(palm), `held ${reach} m out`).toBeLessThan(0.02)
      if (reach < 0.5) {
        expect(shoulder.distanceTo(palm)).toBeLessThan(0.6)
        expect(world.bone('upper_arm_L').scale.y).toBe(1)
      } else {
        // The arm is longer than it was made, stretched along itself, and the hand at the end of it is not.
        expect(arm).toBeGreaterThan(0.8)
        expect(world.bone('upper_arm_L').scale.y).toBeGreaterThan(1.2)
        expect(world.bone('upper_arm_L').scale.x).toBe(1)
        expect(world.bone('hand_L').scale.y).toBeLessThan(1)
      }
    }
  })

  it('has the foot of the leg that is held in the ape’s palm, stretched to it when it is pulled away', async () => {
    const world = await hands()
    const grip = { ape: 1, left: PART_TORSO, right: LIMB_LEG_R, anchor: 0 }
    const chest = [-CHEST[0], CHEST[1], CHEST[2]]
    for (const out of [0.3, 1.0]) {
      for (let i = 0; i < 5; i++) world.draw(chest, [0.1 + out, -APE_CENTRE + 0.5, -0.7], grip)
      expect(world.at('foot_R').distanceTo(world.ape().at('palm_R')), `held ${out} m out`).toBeLessThan(0.02)
    }
    // Stretched along: the leg, 0.84 m from hip to ankle, reaches further than it is long.
    expect(world.bone('thigh_R').scale.y).toBeGreaterThan(1.05)
  })

  it('reaches to the one hand it hangs from by a limb, but is not stretched by it', async () => {
    const world = await hands()
    world.draw([-0.6, CHEST[1] + 0.3, -0.7], [0.3, 0, -0.2], { ape: 1, left: LIMB_ARM_L, right: GRIP_NONE, anchor: 0 })
    expect(world.at('hand_L').distanceTo(world.ape().at('palm_L'))).toBeLessThan(0.02)
    // Out of the arm's reach, the hand they hang from does not draw the arm out.
    world.draw([-1.3, CHEST[1] + 0.3, -0.7], [0.3, 0, -0.2], { ape: 1, left: LIMB_ARM_L, right: GRIP_NONE, anchor: 0 })
    expect(world.bone('upper_arm_L').scale.y).toBe(1)
    expect(world.at('hand_L').distanceTo(world.ape().at('palm_L'))).toBeGreaterThan(0.1)
  })

  it('has its head drawn after the hand that pulls it away, on a neck that gives', async () => {
    const world = await hands()
    const grip = { ape: 1, left: PART_HEAD, right: PART_TORSO, anchor: 1 }
    const middle = () => {
      world.bone('head').updateWorldMatrix(true, false)
      return world.bone('head').localToWorld(new Vector3(0, 0.075, 0))
    }
    // On the head, the hand moves nothing.
    world.draw([0, 0, -0.2], CHEST, undefined)
    const rest = middle()
    const on = [rest.x, rest.y - APE_CENTRE + 0.05, rest.z]
    world.draw(on, CHEST, grip)
    expect(middle().distanceTo(rest)).toBeLessThan(0.03)
    expect(world.bone('neck').scale.y).toBe(1)
    // Lifted off it and back as far as the ape's arm goes, the head comes after it.
    for (let i = 0; i < 5; i++) world.draw([on[0]!, on[1]! + 0.4, on[2]! + 0.2], CHEST, grip)
    const palm = world.ape().at('palm_L')
    expect(rest.distanceTo(palm)).toBeGreaterThan(0.3)
    expect(middle().distanceTo(palm)).toBeLessThan(0.15)
    expect(world.bone('neck').scale.y).toBeGreaterThan(1.5)
  })

  it('is held as it stands, neither walking nor falling whatever its flags say', async () => {
    const world = await hands()
    const grip = { ape: 1, left: GRIP_NONE, right: PART_TORSO, anchor: 1 }
    for (let i = 0; i < 90; i++) world.draw([-0.3, 0, -0.2], CHEST, grip, 0)
    // `free_` is the stance of empty hands.
    const blend = world.soldier().blend
    expect(blend.get('free_idle')).toBeGreaterThan(0.9)
    expect(world.soldier().limp).toBe(true)
  })

  it('is as it would be with no ape by when it is not gripped, and is its own size again once let go of', async () => {
    const world = await hands()
    const grip = { ape: 1, left: LIMB_ARM_L, right: PART_TORSO, anchor: 1 }
    const pulled = [-1.2, CHEST[1] + 0.2, -0.7]
    // Never gripped, the hands beside them do nothing: it is posed as a soldier alone is.
    world.draw(pulled, CHEST, undefined, FLAG_GROUNDED)
    const crowd = new Crowd()
    crowd.asset = await parseCharacter(bytes('player.glb'))
    await posed(crowd)
    const alone = new Character(crowd, 2)
    alone.held = 0
    alone.update([0, STAND_CENTRE, -0.7], 0, 0, 0, true, DT)
    const aloneRoot = (alone as unknown as { object: Node }).object
    for (const name of ['hand_L', 'hand_R', 'foot_L', 'foot_R', 'head']) {
      expect(world.at(name).distanceTo(aloneRoot.getObjectByName(name)!.getWorldPosition(new Vector3())), name).toBeLessThan(1e-6)
    }
    // Stretched, then let go of.
    world.draw(pulled, CHEST, grip)
    expect(world.bone('upper_arm_L').scale.y).toBeGreaterThan(1.1)
    world.draw(pulled, CHEST, undefined)
    for (const name of ['upper_arm_L', 'forearm_L', 'hand_L', 'neck', 'head']) {
      const { x, y, z } = world.bone(name).scale
      expect([x, y, z], name).toEqual([1, 1, 1])
    }
    expect(world.soldier().limp).toBe(false)
  })
})
