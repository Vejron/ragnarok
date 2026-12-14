import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { Matrix4, Quaternion, SkinnedMesh, Vector3 } from '@ragnarok/engine'
import { describe, expect, it } from 'vitest'
import { Character, Crowd, MAG_IN, parseCharacter } from '@/render/character'
import { boxOf, posed } from './helpers'
import { colorFor } from '@/profile'
import { LIMB_ARM_L } from '@/net/codec'
import { ITEM_AK5, ITEM_AT_RIFLE, ITEM_BANDAGE, ITEM_GRENADE, ITEM_NONE, ITEM_REVOLVER, ITEM_SHOTGUN, ITEM_SNIPER, fillsHands, itemDef } from '@/sim/items'
import { TICK_RATE } from '@/sim/consts'
import { PERSON, pickPerson } from '@/render/looks'

const file = resolve(process.cwd(), 'public/models/player.glb')

async function crowd() {
  const bytes = readFileSync(file)
  // A copy made here, so it is an ArrayBuffer of the realm the loader checks against.
  const copy = new Uint8Array(bytes.length)
  copy.set(bytes)
  const data = copy.buffer
  const c = new Crowd()
  c.asset = await parseCharacter(data)
  return posed(c)
}

/** Runs the character for `seconds`, moving at (vx, vz) while facing `yaw`. */
function run(person: Character, yaw: number, vx: number, vz: number, seconds = 1) {
  for (let t = 0; t < seconds; t += 1 / 60) person.update([0, 0.85, 0], yaw, vx, vz, true, 1 / 60)
}

/** How much a world matrix scales its X axis. */
const scaleOf = (m: ArrayLike<number>) => Math.hypot(m[0]!, m[1]!, m[2]!)

describe('Character on skis', () => {
  const visible = (c: Crowd, name: string) => {
    let shown = false
    c.root.traverse((node) => {
      if (node.name === name) shown = node.visible
    })
    return shown
  }

  it('has the skis-with-a-gun clips in every stance', async () => {
    const c = await crowd()
    for (const prefix of ['', 'pistol_', 'hold_', 'shoulder_', 'free_']) {
      for (const name of ['glide', 'skate', 'climb', 'tuck', 'plow', 'air']) expect(c.asset!.clips.has(`${prefix}armed_${name}`), prefix + name).toBe(true)
    }
    c.dispose()
  })

  it('shows the gun and blends the armed clips with a gun in hand', async () => {
    const c = await crowd()
    const person = new Character(c, 1)
    person.held = ITEM_AK5
    person.skis = true
    run(person, 0, 0, -6)
    expect(visible(c, 'weapon_ak5')).toBe(true)
    expect(person.blend.get('armed_glide')! + person.blend.get('armed_skate')!).toBeGreaterThan(0.8)
    expect(person.blend.get('ski_pole') ?? 0).toBeLessThan(0.05)
    c.dispose()
  })

  it('goes back to the poles with empty hands, gun put away', async () => {
    const c = await crowd()
    const person = new Character(c, 1)
    person.held = ITEM_AK5
    person.skis = true
    person.held = ITEM_NONE
    run(person, 0, 0, -6)
    expect(visible(c, 'weapon_ak5')).toBe(false)
    expect(person.blend.get('armed_glide') ?? 0).toBeLessThan(0.05)
    c.dispose()
  })

  it('counts what shoots as filling the hands', () => {
    expect(fillsHands(ITEM_AK5)).toBe(true)
    expect(fillsHands(ITEM_REVOLVER)).toBe(true)
    expect(fillsHands(ITEM_GRENADE)).toBe(false)
    expect(fillsHands(ITEM_NONE)).toBe(false)
  })
})

describe('Character holding things', () => {
  it('has a clip set per stance and a mesh and muzzle for each weapon', async () => {
    const c = await crowd()
    for (const prefix of ['pistol_', 'hold_']) {
      for (const name of ['idle', 'jump_air', 'walk_fwd', 'run_left', 'crouch_idle', 'crouch_back', 'crawl_idle', 'crawl_fwd', 'slide', 'sit', 'car_out', 'car_out_r']) {
        expect(c.asset!.clips.has(prefix + name), prefix + name).toBe(true)
      }
    }
    for (const name of ['weapon_ak5', 'weapon_sniper', 'weapon_shotgun', 'weapon_at_rifle', 'weapon_revolver', 'weapon_grenade', 'weapon_bandage', 'weapon_ak5_mag', 'mag_ak5', 'muzzle_ak5', 'muzzle_sniper', 'muzzle_shotgun', 'muzzle_at_rifle', 'muzzle_revolver', 'muzzle_carl_gustaf']) {
      expect(c.asset!.scene.getObjectByName(name), name).toBeTruthy()
    }
    c.dispose()
  })

  it('shows only the weapon in hand', async () => {
    const c = await crowd()
    const person = new Character(c, 1)
    const shown = () =>
      ['weapon_ak5', 'weapon_sniper', 'weapon_revolver', 'weapon_grenade', 'weapon_bandage'].filter((name) => {
        let visible = false
        c.root.traverse((node) => {
          if (node.name === name) visible = node.visible
        })
        return visible
      })
    expect(shown()).toEqual(['weapon_ak5'])
    person.held = ITEM_REVOLVER
    expect(shown()).toEqual(['weapon_revolver'])
    person.held = ITEM_GRENADE
    expect(shown()).toEqual(['weapon_grenade'])
    person.held = ITEM_BANDAGE
    expect(shown()).toEqual(['weapon_bandage'])
    person.held = ITEM_NONE
    expect(shown()).toEqual([])
    c.dispose()
  })

  it('blends into the stance of what it holds, and keeps the weights summing to one', async () => {
    const c = await crowd()
    const person = new Character(c, 1)
    run(person, 0, 0, 0)
    expect(person.blend.get('idle')!).toBeGreaterThan(0.9)
    person.held = ITEM_REVOLVER
    run(person, 0, 0, 0, 1)
    expect(person.blend.get('pistol_idle')!).toBeGreaterThan(0.9)
    run(person, 0, 0, -3, 1)
    expect(person.blend.get('pistol_walk_fwd')!).toBeGreaterThan(0.9)
    person.held = ITEM_GRENADE
    run(person, 0, 0, -7.5, 1)
    expect(person.blend.get('hold_run_fwd')!).toBeGreaterThan(0.9)
    let sum = 0
    for (const w of person.blend.values()) sum += w
    expect(sum).toBeCloseTo(1, 5)
    c.dispose()
  })

  it('shoots from a pistol at arm\'s length in front, and from nothing in a hands-low stance', async () => {
    const c = await crowd()
    const person = new Character(c, 1)
    person.held = ITEM_REVOLVER
    run(person, 0, 0, 0)
    const muzzle = person.muzzle()!
    expect(muzzle.z).toBeLessThan(-0.4)
    expect(muzzle.y).toBeGreaterThan(0.9)
    person.held = ITEM_AK5
    run(person, 0, 0, 0)
    expect(person.muzzle()).not.toBeNull()
    person.held = ITEM_BANDAGE
    expect(person.muzzle()).toBeNull()
    c.dispose()
  })
})

describe('Character', () => {
  it('has the clips the blend expects', async () => {
    const c = await crowd()
    for (const name of ['idle', 'jump_air', 'walk_fwd', 'walk_back', 'walk_left', 'walk_right', 'run_fwd', 'run_back', 'run_left', 'run_right', 'crouch_idle', 'crouch_fwd', 'crouch_back', 'crouch_left', 'crouch_right', 'crawl_idle', 'crawl_fwd', 'crawl_back', 'crawl_left', 'crawl_right', 'slide', 'swim_tread', 'swim_fwd', 'dive_idle', 'dive_fwd', 'zombie_idle', 'zombie_walk', 'zombie_claw', 'zombie_rise']) {
      expect(c.asset!.clips.has(name), name).toBe(true)
    }
    expect(c.asset!.scene.getObjectByName('muzzle_ak5')).toBeTruthy()
    c.dispose()
  })

  it('stands, shambles and claws in its own clips as a zombie, empty-handed, and crawls as a soldier does', async () => {
    const c = await crowd()
    const person = new Character(c, 1)
    person.held = ITEM_NONE
    person.zombie = true
    run(person, 0, 0, 0, 1.5)
    expect(person.blend.get('zombie_idle')).toBeGreaterThan(0.8)
    run(person, 0, 0, -1.2, 1.5)
    expect(person.blend.get('zombie_walk')).toBeGreaterThan(0.8)
    expect(person.blend.get('free_walk_fwd') ?? 0).toBeLessThan(0.05)
    person.clawing = true
    run(person, 0, 0, 0, 0.3)
    expect(person.blend.get('zombie_claw')).toBeGreaterThan(0.5)
    // Still said to be clawing, it does not start over: the claw plays out once, then it stands again.
    run(person, 0, 0, 0, 1.2)
    expect(person.blend.get('zombie_claw') ?? 0).toBeLessThan(0.05)
    for (let k = 0; k < 90; k++) person.update([0, 0.3, 0], 0, 0, -1.5, true, 1 / 60, 0, false, false, true)
    expect(person.blend.get('free_crawl_fwd')).toBeGreaterThan(0.8)
    person.zombie = false
    run(person, 0, 0, 0, 1.5)
    expect(person.blend.get('free_idle')).toBeGreaterThan(0.8)
    c.dispose()
  })

  it('climbs out of the grave in one clip while the server says so, then stands as a zombie', async () => {
    const c = await crowd()
    const person = new Character(c, 1)
    person.held = ITEM_NONE
    person.zombie = true
    person.graveRise = true
    run(person, 0, 0, 0, 0.1)
    expect(person.blend.get('zombie_rise')).toBe(1)
    // Still said to be rising, it does not start over, and walking does not take it out of the ground.
    person.graveRise = true
    run(person, 0, 0, -1.2, 2)
    expect(person.blend.get('zombie_rise')).toBe(1)
    person.graveRise = false
    run(person, 0, 0, 0, 1.5)
    expect(person.blend.get('zombie_idle')).toBeGreaterThan(0.8)
    expect(person.blend.get('zombie_rise') ?? 0).toBeLessThan(0.05)
    c.dispose()
  })

  it('treads water still, strokes on the move, and dives under the surface', async () => {
    const c = await crowd()
    const person = new Character(c, 1)
    const swim = (mode: 0 | 1 | 2, vx: number, vy = 0) => {
      person.swim = mode
      for (let k = 0; k < 90; k++) person.update([0, 0, 0], 0, vx, 0, true, 1 / 60, 0, false, false, false, false, vy)
    }
    swim(1, 0)
    expect(person.blend.get('swim_tread')).toBeGreaterThan(0.8)
    swim(1, 2)
    expect(person.blend.get('swim_fwd')).toBeGreaterThan(0.8)
    swim(2, 0)
    expect(person.blend.get('dive_idle')).toBeGreaterThan(0.8)
    swim(2, 1.5, -1)
    expect(person.blend.get('dive_fwd')).toBeGreaterThan(0.8)
    expect(person.blend.get('jump_air') ?? 0).toBeLessThan(0.05)
    swim(0, 0)
    expect(person.blend.get('idle')).toBeGreaterThan(0.5)
    c.dispose()
  })

  it('stands with its feet on the ground and the rifle out to its right', async () => {
    const c = await crowd()
    const person = new Character(c, 1)
    run(person, 0, 0, 0)
    const muzzle = person.muzzle()!
    // Yaw 0 faces -Z; the rifle points that way, on the +X (right) side, around chest height.
    expect(muzzle.z).toBeLessThan(-0.3)
    expect(muzzle.x).toBeGreaterThan(0.05)
    expect(muzzle.y).toBeGreaterThan(0.8)
    expect(muzzle.y).toBeLessThan(1.4)
    const box = boxOf(c.root)
    expect(box.min.y).toBeCloseTo(0, 1)
    c.dispose()
  })

  it('turns with its yaw', async () => {
    const c = await crowd()
    const person = new Character(c, 1)
    run(person, Math.PI / 2, 0, 0, 0.2)
    // Quarter turn to the left: forward is now -X.
    expect(person.muzzle()!.x).toBeLessThan(-0.3)
    c.dispose()
  })

  it('plays the strafe clip for sideways movement and the walk clip for forward movement', async () => {
    const c = await crowd()
    const person = new Character(c, 1)
    // Facing -Z, moving along +X is to the right: slowly, a sidestep.
    run(person, 0, 1.5, 0)
    expect(person.blend.get('walk_right')!).toBeGreaterThan(0.9)
    run(person, 0, -1.5, 0)
    expect(person.blend.get('walk_left')!).toBeGreaterThan(0.9)
    run(person, 0, 0, -3)
    expect(person.blend.get('walk_fwd')!).toBeGreaterThan(0.9)
    run(person, 0, 0, 3)
    expect(person.blend.get('walk_back')!).toBeGreaterThan(0.9)
    // Turning the body turns what counts as forward.
    run(person, Math.PI / 2, -3, 0)
    expect(person.blend.get('walk_fwd')!).toBeGreaterThan(0.9)
    run(person, 0, 0, -7.5)
    expect(person.blend.get('run_fwd')!).toBeGreaterThan(0.9)
    run(person, 0, 0, 0)
    expect(person.blend.get('idle')!).toBeGreaterThan(0.9)
    c.dispose()
  })

  it('turns its legs to run where it goes fast to the side, the gun still pointing where it looks', async () => {
    const c = await crowd()
    const person = new Character(c, 1)
    person.held = ITEM_AK5
    const object = (person as unknown as { object: import('@ragnarok/engine').Node }).object
    /** Where the legs face, the game's yaw (0 faces -Z, a turn to the right lowers it); the model faces +Z. */
    const legs = () => {
      const ahead = new Vector3(0, 0, 1).applyQuaternion(object.quaternion)
      return Math.atan2(-ahead.x, -ahead.z)
    }
    const bone = (name: string) => {
      c.root.updateWorldMatrix(true, true)
      return object.getObjectByName(name)!.getWorldPosition(new Vector3())
    }
    // Aimed at the rifle's aimed pace to the right, a sidestep.
    person.aiming = true
    run(person, 0, 2.4, 0, 2)
    expect(Math.abs(legs())).toBeLessThan(0.05)
    expect(person.blend.get('walk_right')!).toBeGreaterThan(0.9)
    // Walking to the right, looking ahead: the legs turn a quarter right, and step forward.
    person.aiming = false
    run(person, 0, 4, 0, 2)
    expect(legs()).toBeCloseTo(-Math.PI / 2, 1)
    expect(person.blend.get('walk_fwd')!).toBeGreaterThan(0.9)
    const gun = bone('muzzle_ak5').sub(bone('hand_R'))
    expect(Math.abs(Math.atan2(-gun.x, -gun.z))).toBeLessThan(0.25)
    // Going back and to the right, they turn left instead, to backpedal straight along it.
    run(person, 0, 4 * Math.SQRT1_2, 4 * Math.SQRT1_2, 2)
    expect(legs()).toBeCloseTo(Math.PI / 4, 1)
    expect(person.blend.get('walk_back')!).toBeGreaterThan(0.9)
    // Straight back, they backpedal facing the look.
    run(person, 0, 0, 4, 2)
    expect(Math.abs(legs())).toBeLessThan(0.05)
    c.dispose()
  })

  it('keeps the blend weights summing to one', async () => {
    const c = await crowd()
    const person = new Character(c, 1)
    for (let i = 0; i < 120; i++) {
      person.update([0, 0.85, 0], i * 0.05, Math.sin(i * 0.2) * 6, Math.cos(i * 0.13) * 6, i % 40 > 30, 1 / 60)
      let sum = 0
      for (const w of person.blend.values()) sum += w
      expect(sum).toBeCloseTo(1, 5)
    }
    c.dispose()
  })

  it('holds the pose it died in for its ragdoll to take, and hides one in a car', async () => {
    const c = await crowd()
    const person = new Character(c, 1)
    run(person, 0, 0, 0, 0.2)
    const head = () => {
      c.root.updateMatrixWorld(true)
      return c.root.getObjectByName('head')!.getWorldPosition(new Vector3()).y
    }
    const standing = head()
    person.dead = true
    run(person, 0, 0, 0, 1.5)
    // No clip lays it down: the ragdoll does (ragdoll.spec.ts).
    expect(head()).toBeCloseTo(standing, 2)
    person.hidden = true
    expect(person.visible).toBe(false)
    expect(person.muzzle()).toBeNull()
    person.hidden = false
    person.dead = false
    run(person, 0, 0, 0, 1)
    expect(head()).toBeGreaterThan(1.4)
    c.dispose()
  })

  it('counts and releases the characters it draws', async () => {
    const c = await crowd()
    const people = Array.from({ length: 10 }, (_, i) => new Character(c, i))
    expect(c.size).toBe(10)
    people.forEach((p) => p.dispose())
    expect(c.size).toBe(0)
    c.dispose()
  })

  it('climbs out of a car by its door from the seat to standing on the spot beside it', async () => {
    const c = await crowd()
    const person = new Character(c, 1)
    const seat = new Vector3(-0.38, 1.2, 0)
    const spot = new Vector3(-1.4, 0, 0.5)
    const upright = new Quaternion()
    const at = (step: number) => {
      // The first frame of a climb takes the step as it is; those after ease towards it.
      for (let t = 0; t < 1; t += 1 / 60) person.seat(seat, upright, 0, 0, 1 / 60, false, { step, side: -1, spot })
      c.root.updateMatrixWorld(true)
      return c.root.getObjectByName('head')!.getWorldPosition(new Vector3())
    }
    const start = at(0.01)
    expect(person.blend.get('car_out')!).toBeCloseTo(1, 3)
    expect(start.x).toBeCloseTo(seat.x, 1)
    expect(start.y).toBeLessThan(seat.y)
    const out = at(1)
    // Out over the spot (the head a hand's breadth off the feet, as standing), a head taller than sitting.
    expect(Math.hypot(out.x - spot.x, out.z - spot.z)).toBeLessThan(0.2)
    expect(out.y).toBeGreaterThan(start.y + 0.3)
    // Sitting still again: the sitting clip, back in the seat.
    for (let t = 0; t < 1; t += 1 / 60) person.seat(seat, upright, 0, 0, 1 / 60)
    expect(person.blend.get('sit')!).toBeGreaterThan(0.9)
    c.dispose()
  })

  it('sits with its head on the seat and turns its chest to where it aims', async () => {
    const c = await crowd()
    const person = new Character(c, 1)
    const seat = new Vector3(3, 1.5, -2)
    const upright = new Quaternion()
    const sit = (yaw: number) => {
      for (let t = 0; t < 1; t += 1 / 60) person.seat(seat, upright, yaw, 0, 1 / 60)
      c.root.updateMatrixWorld(true)
    }
    sit(0)
    expect(person.blend.get('sit')!).toBeGreaterThan(0.9)
    // The head bone is the base of the head, a little below its middle.
    const head = c.root.getObjectByName('head')!.getWorldPosition(new Vector3())
    expect(head.x).toBeCloseTo(seat.x, 1)
    expect(head.z).toBeCloseTo(seat.z, 1)
    expect(head.y).toBeGreaterThan(seat.y - 0.2)
    expect(head.y).toBeLessThan(seat.y)
    // Facing the vehicle's nose (-Z) the rifle points ahead; looking left, it swings to the left (-X).
    const ahead = person.muzzle()!.clone()
    expect(ahead.z).toBeLessThan(seat.z - 0.3)
    sit(Math.PI / 2)
    const left = person.muzzle()!.clone()
    expect(left.x).toBeLessThan(seat.x - 0.3)
    c.dispose()
  })

  it("keeps its feet up in a car's footwell, ahead of the seat, not through the floor", async () => {
    const c = await crowd()
    const person = new Character(c, 1)
    // A saloon's floor is 0.97 to 1.01 m under its seats' head points.
    const seat = new Vector3(3, 1.5, -2)
    for (let t = 0; t < 1; t += 1 / 60) person.seat(seat, new Quaternion(), 0, 0, 1 / 60)
    c.root.updateMatrixWorld(true)
    for (const name of ['foot_L', 'foot_R']) {
      // The foot bone is the ankle, about 0.09 m over the sole.
      const ankle = c.root.getObjectByName(name)!.getWorldPosition(new Vector3())
      expect(ankle.y).toBeGreaterThan(seat.y - 0.9)
      expect(ankle.z).toBeLessThan(seat.z - 0.4)
    }
    c.dispose()
  })

  it('crouches low, and shuffles sideways in the crouch strafe clips', async () => {
    const c = await crowd()
    const person = new Character(c, 1)
    const head = () => {
      c.root.updateMatrixWorld(true)
      return c.root.getObjectByName('head')!.getWorldPosition(new Vector3()).y
    }
    const crouched = (vx: number, vz: number, seconds = 1) => {
      for (let t = 0; t < seconds; t += 1 / 60) person.update([0, 0.85, 0], 0, vx, vz, true, 1 / 60, 0, true)
    }
    run(person, 0, 0, 0)
    const standing = head()
    crouched(0, 0)
    expect(person.blend.get('crouch_idle')!).toBeGreaterThan(0.9)
    expect(head()).toBeLessThan(standing - 0.2)
    crouched(2, 0)
    expect(person.blend.get('crouch_right')!).toBeGreaterThan(0.9)
    crouched(-2, 0)
    expect(person.blend.get('crouch_left')!).toBeGreaterThan(0.9)
    crouched(0, -2)
    expect(person.blend.get('crouch_fwd')!).toBeGreaterThan(0.9)
    // Standing up again returns to the normal clips.
    run(person, 0, 0, 0, 1)
    expect(person.blend.get('idle')!).toBeGreaterThan(0.9)
    expect(head()).toBeGreaterThan(standing - 0.05)
    c.dispose()
  })

  it('lies down into the crawl clips and crawls in them', async () => {
    const c = await crowd()
    const person = new Character(c, 1)
    const lying = (vx: number, vz: number, seconds = 1) => {
      for (let t = 0; t < seconds; t += 1 / 60) person.update([0, 0.3, 0], 0, vx, vz, true, 1 / 60, 0, false, false, true)
    }
    run(person, 0, 0, 0)
    lying(0, 0)
    expect(person.blend.get('crawl_idle')!).toBeGreaterThan(0.9)
    expect(person.blend.get('idle')!).toBeLessThan(0.05)
    lying(0, -1.5)
    expect(person.blend.get('crawl_fwd')!).toBeGreaterThan(0.9)
    expect(person.blend.get('crouch_fwd')!).toBeLessThan(0.05)
    // Getting up hands back to the standing clips.
    run(person, 0, 0, 0, 1)
    expect(person.blend.get('idle')!).toBeGreaterThan(0.9)
    expect(person.blend.get('crawl_idle')!).toBeLessThan(0.05)
    c.dispose()
  })

  it('slides along its heading, whatever way the camera faces', async () => {
    const c = await crowd()
    const person = new Character(c, 1)
    for (let t = 0; t < 1; t += 1 / 60) person.update([0, 0.85, 0], 0, 6, 0, true, 1 / 60, 0, true, true)
    expect(person.blend.get('slide')!).toBeGreaterThan(0.9)
    // Camera faces -Z, but it is sliding towards +X: the rifle points that way.
    expect(person.muzzle()!.x).toBeGreaterThan(0.3)
    c.dispose()
  })

  it('tilts the rifle with the aim', async () => {
    const c = await crowd()
    const person = new Character(c, 1)
    const aim = (pitch: number) => {
      for (let i = 0; i < 5; i++) person.update([0, 0.85, 0], 0, 0, 0, true, 1 / 60, pitch)
      return person.muzzle()!.y
    }
    expect(aim(0.5)).toBeGreaterThan(aim(0))
    expect(aim(-0.8)).toBeLessThan(aim(0))
    c.dispose()
  })
})

describe('Character coming alive', () => {
  /** Runs it in the air for `seconds`: falling at `vy`, under the canopy when `chute`. */
  function fly(person: Character, vy: number, chute: boolean, seconds = 1) {
    for (let t = 0; t < seconds; t += 1 / 60) person.update([0, 100, 0], 0, 0, 0, false, 1 / 60, 0, false, false, false, chute, vy)
  }

  it('has the falling clips', async () => {
    const c = await crowd()
    for (const name of ['freefall', 'chute']) expect(c.asset!.clips.has(name), name).toBe(true)
    c.dispose()
  })

  it('hangs in the harness under the canopy, and falls flat with it shut', async () => {
    const c = await crowd()
    const person = new Character(c, 1)
    fly(person, -5, true)
    expect(person.blend.get('chute')).toBeGreaterThan(0.9)
    fly(person, -30, false)
    expect(person.blend.get('freefall')).toBeGreaterThan(0.9)
    c.dispose()
  })

  it('jumps rather than falls for a short hop', async () => {
    const c = await crowd()
    const person = new Character(c, 1)
    fly(person, 2, false, 0.4)
    expect(person.blend.get('jump_air')).toBeGreaterThan(person.blend.get('freefall')!)
    c.dispose()
  })

  it('turns its chest and gun to a small look round, and its feet to a big one', async () => {
    const c = await crowd()
    const person = new Character(c, 1)
    run(person, 0, 0, 0, 0.5)
    const bearing = (at: Vector3) => Math.atan2(-at.x, -at.z)
    const ahead = bearing(person.muzzle()!)
    // A little to the left: the gun follows at once, the body stays.
    run(person, 0.5, 0, 0, 0.1)
    expect(bearing(person.muzzle()!) - ahead).toBeGreaterThan(0.3)
    expect(person.blend.get('idle')).toBeGreaterThan(0.8)
    // A half turn: it steps round.
    let stepped = 0
    for (let t = 0; t < 1; t += 1 / 60) {
      person.update([0, 0.85, 0], Math.PI - 0.01, 0, 0, true, 1 / 60)
      stepped = Math.max(stepped, (person.blend.get('walk_left') ?? 0) + (person.blend.get('walk_right') ?? 0))
    }
    expect(stepped).toBeGreaterThan(0.1)
    expect(person.muzzle()!.z).toBeGreaterThan(0.3)
    c.dispose()
  })

  it('flinches at a new hit, but not at the first word of an old one', async () => {
    const c = await crowd()
    const person = new Character(c, 1)
    run(person, 0, 0, 0, 0.5)
    const head = () => {
      const at = new Vector3()
      c.root.updateWorldMatrix(true, true)
      c.root.getObjectByName('head')!.getWorldPosition(at)
      return at.clone()
    }
    const still = head()
    person.setStruck({ count: 3, part: 16, amount: 30, yaw: 0 })
    run(person, 0, 0, 0, 0.05)
    expect(head().distanceTo(still)).toBeLessThan(0.02)
    person.setStruck({ count: 4, part: 16, amount: 30, yaw: 0 })
    run(person, 0, 0, 0, 0.08)
    // Shot from ahead, the head snaps back (+Z, as it faces -Z).
    expect(head().z - still.z).toBeGreaterThan(0.03)
    run(person, 0, 0, 0, 1.5)
    expect(head().distanceTo(still)).toBeLessThan(0.03)
    c.dispose()
  })

  it('pins a wound to the bone it is on, so it moves with the body', async () => {
    const c = await crowd()
    const person = new Character(c, 1)
    const rootOf = (who: Character) => (who as unknown as { object: import('@ragnarok/engine').Node }).object
    const stand = (x: number, yaw: number) => {
      for (let i = 0; i < 10; i++) person.update([x, 1, 0], yaw, 0, 0, true, 1 / 60)
    }
    stand(0, 0)
    rootOf(person).updateWorldMatrix(true, true)
    const shin = rootOf(person).getObjectByName('shin_L')!
    const knee = shin.getWorldPosition(new Vector3())
    const spot = knee.clone().add(new Vector3(0, -0.1, 0))
    const wound = person.pin(spot)
    expect(wound().distanceTo(spot)).toBeLessThan(1e-3)
    // Walked 5 m on, the wound is 5 m on.
    stand(5, 0)
    const moved = wound()
    expect(moved.x - spot.x).toBeCloseTo(5, 1)
    expect(moved.y).toBeCloseTo(spot.y, 1)
    // Turned about, it goes round with the leg, still on the shin.
    stand(5, Math.PI)
    const turned = wound()
    const shinNow = shin.getWorldPosition(new Vector3())
    expect(turned.distanceTo(shinNow)).toBeCloseTo(spot.distanceTo(knee), 2)
    expect(Math.sign(turned.x - 5)).toBe(-Math.sign(spot.x))
    person.dispose()
    c.dispose()
  })
})

describe('Character’s looks', () => {
  const BODIES = PERSON.people
  const ALL = Object.values(BODIES).flat()
  /** The model a character draws, which it keeps to itself. */
  const rootOf = (who: Character) => (who as unknown as { object: import('@ragnarok/engine').Node }).object
  /** The bodies it shows: the ones in its model, as those it does not wear are taken out of it. */
  const shown = (who: Character) => ALL.filter((name) => rootOf(who).getObjectByName(name)?.visible === true)
  /** The colour of its own material `name` (`outfit`, `gear` or `skin`), whether the body it wears has it or not. */
  const tint = (who: Character, name: 'outfit' | 'gear' | 'skin') => (who as unknown as Record<string, { color: { getHex(): number } }>)[name === 'gear' ? 'kit' : name]!.color.getHex()

  it('picks a person’s body, top and tone by their id as the Quest does', () => {
    for (const [id, salt, n, picked] of PERSON.pickChecks) expect(pickPerson(id!, salt!, n!), `${id} ${salt} ${n}`).toBe(picked)
  })

  it('has every body, and the joints the game moves by name', async () => {
    const c = await crowd()
    for (const name of [...ALL, 'hips', 'spine', 'chest', 'neck', 'head', 'upper_arm_L', 'forearm_R', 'hand_R', 'fingers_L', 'thumb_R', 'thigh_L', 'shin_R', 'foot_L', 'muzzle_ak5']) expect(c.asset!.scene.getObjectByName(name), name).toBeTruthy()
    c.dispose()
  })

  it('marks an officer’s and a medic’s shirt for the vest the gear paints over it, and no one else’s', async () => {
    const c = await crowd()
    /** The alphas of the colours of the body's gear, to two places. */
    const marks = (body: string) => {
      const found = new Set<number>()
      c.asset!.scene.getObjectByName(body)!.traverse((node) => {
        const colors = node instanceof SkinnedMesh && node.material.name === 'gear' ? node.geometry.colors : undefined
        for (let i = 3; colors && i < colors.length; i += 4) found.add(Math.round(colors[i]! * 100) / 100)
      })
      return [...found].sort()
    }
    for (const body of BODIES.officer) expect(marks(body), body).toEqual([0.5, 1])
    for (const body of BODIES.medic) expect(marks(body), body).toEqual([0.25, 1])
    for (const body of [...BODIES.soldier, ...BODIES.civilian]) expect(marks(body).every((a) => a === 1), body).toBe(true)
    // The gear's material paints the vest where the atlas's alpha says.
    const person = new Character(c, 1)
    expect((person as unknown as { kit: { vests: boolean } }).kit.vests).toBe(true)
    person.dispose()
    c.dispose()
  })

  it('shows one body of the look it wears, a uniform for an officer and a medic', async () => {
    const c = await crowd()
    for (let id = 1; id <= 6; id++) {
      const person = new Character(c, id)
      for (const look of ['soldier', 'officer', 'medic', 'civilian'] as const) {
        person.look = look
        expect(shown(person)).toEqual([person.dressed])
        expect(BODIES[look]).toContain(person.dressed)
      }
      person.dispose()
    }
    c.dispose()
  })

  it('dresses civilians in every body, with tops of their own and a skin of every tone, the same every time', async () => {
    const c = await crowd()
    const bodies = new Set<string>()
    const tops = new Set<number>()
    const skins = new Set<number>()
    const tones = new Set<string>()
    for (let id = 1; id <= 60; id++) {
      const person = new Character(c, id)
      person.look = 'civilian'
      bodies.add(person.dressed)
      tops.add(tint(person, 'outfit'))
      skins.add(tint(person, 'skin'))
      tones.add(person.skinName)
      // A woman's body wears a woman's skin.
      expect(person.skinName.endsWith(['body_civilian_blouse', 'body_civilian_sport', 'body_civilian_jeans'].includes(person.dressed) ? '_woman' : '_man')).toBe(true)
      const again = new Character(c, id)
      again.look = 'civilian'
      expect(shown(again)).toEqual(shown(person))
      expect(tint(again, 'outfit')).toBe(tint(person, 'outfit'))
      person.dispose()
      again.dispose()
    }
    expect([...bodies].sort()).toEqual([...BODIES.civilian].sort())
    expect(tops.size).toBeGreaterThan(5)
    // The skin is its texture's own colour, not tinted.
    expect([...skins]).toEqual([0xffffff])
    expect(tones.size).toBe(6)
    c.dispose()
  })

  it('wears the player’s colour on a soldier’s patches, but not on an officer’s uniform', async () => {
    const c = await crowd()
    const person = new Character(c, 1)
    person.setColor(0x123456)
    expect(tint(person, 'outfit')).toBe(0x123456)
    person.look = 'officer'
    person.setColor(0x654321)
    expect(tint(person, 'outfit')).toBe(0xffffff)
    person.look = 'soldier'
    expect(tint(person, 'outfit')).toBe(0x654321)
    c.dispose()
  })

  it('rises as a zombie in a civilian’s body, in rags with grey skin, and goes back to the uniform', async () => {
    const c = await crowd()
    const person = new Character(c, 5)
    const skin = tint(person, 'skin')
    person.zombie = true
    expect(BODIES.civilian).toContain(shown(person)[0])
    expect(tint(person, 'outfit')).not.toBe(colorFor(5))
    expect(tint(person, 'skin')).not.toBe(skin)
    person.zombie = false
    expect(BODIES.soldier).toContain(shown(person)[0])
    expect(tint(person, 'skin')).toBe(skin)
    c.dispose()
  })

  it('breaks up only the body it wears', async () => {
    const c = await crowd()
    const one = new Character(c, 1)
    one.held = ITEM_AK5
    run(one, 0, 0, 0, 0.1)
    const pieces = one.shatter()
    // Each limb comes off once for each of the materials it is made in, and no more: not from the bodies it does not wear.
    const perLimb = new Map<string, number>()
    for (const { key } of pieces) perLimb.set(key, (perLimb.get(key) ?? 0) + 1)
    expect([...perLimb.keys()].sort()).toEqual(['forearm_L', 'forearm_R', 'head', 'shin_L', 'shin_R', 'thigh_L', 'thigh_R', 'torso', 'upper_arm_L', 'upper_arm_R'])
    for (const count of perLimb.values()) expect(count).toBeLessThanOrEqual(3)
    c.dispose()
  })

  it('throws a lost arm cut through below the shoulder', async () => {
    const { splitLimbs } = await import('@/render/gibs')
    const c = await crowd()
    const one = new Character(c, 1)
    run(one, 0, 0, 0, 0.1)
    const root = (one as unknown as { object: import('@ragnarok/engine').Node }).object
    const meshes: SkinnedMesh[] = []
    root.traverse((node) => {
      if (node instanceof SkinnedMesh && node.name.startsWith('body_') && !node.name.includes('_lod')) meshes.push(node)
    })
    // The body's skin, the biggest of the parts it is drawn in.
    const mesh = meshes.filter((m) => m.visible).sort((a, b) => b.geometry.positions.length - a.geometry.positions.length)[0]!
    const bound = (name: string) => {
      const joint = mesh.skeleton.bones.findIndex((bone) => bone.name === name)
      const m = new Matrix4().fromArray(mesh.skeleton.inverseBind, joint * 16).invert().elements
      return m[12]!
    }
    // The arms stand out level along x as bound: the left one's forearm piece reaches up past the
    // elbow to the cut, below the shoulder.
    const [shoulder, cut, elbow] = [bound('upper_arm_L'), bound('stump_forearm_L'), bound('forearm_L')]
    expect(cut).toBeGreaterThan(shoulder)
    expect(cut).toBeLessThan(elbow)
    const forearm = splitLimbs(mesh).find((limb) => limb.key === 'forearm_L')!
    const p = forearm.geometry.positions
    let inner = Infinity
    for (let i = 0; i < p.length; i += 3) inner = Math.min(inner, p[i]! + forearm.centre.x)
    expect(inner).toBeLessThan(elbow - 0.05)
    expect(inner).toBeGreaterThan(shoulder)
    c.dispose()
  })
})

describe('Character losing limbs', () => {
  it('cuts a lost limb short to a stub with its bone standing out, drops the gun with the right forearm, and says what is new', async () => {
    const { LIMB_ARM_R, LIMB_BLEED_SHIFT, LIMB_LEG_L } = await import('@/net/codec')
    const c = await crowd()
    const person = new Character(c, 1)
    // The model it draws, which the character keeps to itself.
    const rootOf = (who: Character) => (who as unknown as { object: import('@ragnarok/engine').Node }).object
    const bone = (name: string) => rootOf(person).getObjectByName(name)!
    person.held = ITEM_AK5
    run(person, 0, 0, 0, 0.1)
    expect(bone('stump_thigh_L').scale.x, 'no end shows on a whole body').toBe(0)
    expect(person.setLimbs(LIMB_LEG_L), 'the first word is not news: they may have lost it before they came into view').toBe(0)
    run(person, 0, 0, 0, 0.1)
    // Halfway down the thigh: the thigh is squashed to half its length, the shin goes, the end shows.
    const thigh = bone('thigh_L')
    expect(thigh.scale.y).toBeGreaterThan(0.3)
    expect(thigh.scale.y).toBeLessThan(0.7)
    expect(thigh.scale.x).toBe(1)
    expect(bone('shin_L').scale.x).toBeLessThan(0.01)
    expect(bone('thigh_R').scale.y).toBe(1)
    rootOf(person).updateWorldMatrix(true, true)
    const end = scaleOf(bone('stump_thigh_L').matrixWorld) / scaleOf(rootOf(person).matrixWorld)
    expect(end, 'the end is its own size, not squashed with the stub').toBeCloseTo(1, 1)
    // The right arm goes, bleeding: that is new.
    expect(person.setLimbs(LIMB_LEG_L | LIMB_ARM_R | (LIMB_ARM_R << LIMB_BLEED_SHIFT))).toBe(LIMB_ARM_R)
    expect(person.limbs).toBe(LIMB_LEG_L | LIMB_ARM_R)
    run(person, 0, 0, 0, 0.1)
    expect(bone('upper_arm_R').scale.y, 'just below the shoulder').toBeLessThan(0.5)
    expect(bone('forearm_R').scale.x).toBeLessThan(0.01)
    rootOf(person).updateWorldMatrix(true, true)
    expect(scaleOf(bone('hand_R').matrixWorld) / scaleOf(rootOf(person).matrixWorld), 'the gun goes with the hand').toBeLessThan(0.01)
    // A burst leaves out what was already thrown, and throws the stubs.
    const keys = person.shatter().map((piece) => piece.key)
    expect(keys).not.toContain('shin_L')
    expect(keys).not.toContain('forearm_R')
    expect(keys).toContain('thigh_L')
    expect(keys).toContain('shin_R')
    // Respawned whole, from its next pose on.
    person.dead = true
    person.dead = false
    expect(person.limbs).toBe(0)
    run(person, 0, 0, 0, 1 / 60)
    expect(thigh.scale.y).toBe(1)
    expect(bone('stump_thigh_L').scale.x).toBe(0)
    person.dispose()
    c.dispose()
  })
})

describe('Character’s footsteps', () => {
  /** The steps taken over `seconds` moving at (vx, vz), on the ground or not. */
  function steps(person: Character, vx: number, vz: number, seconds = 3, grounded = true) {
    person.takeSteps()
    const taken: number[] = []
    for (let t = 0; t < seconds; t += 1 / 60) {
      person.update([0, 0.85, 0], 0, vx, vz, grounded, 1 / 60)
      taken.push(...person.takeSteps())
    }
    return taken
  }

  it('puts a foot down twice a stride, harder running than walking, and none standing still', async () => {
    const c = await crowd()
    const person = new Character(c, 1)
    steps(person, 0, 0, 1)
    expect(steps(person, 0, 0)).toEqual([])
    steps(person, 0, -3.8, 1)
    const walking = steps(person, 0, -3.8, 4)
    steps(person, 0, -7.3, 1)
    const running = steps(person, 0, -7.3, 4)
    expect(walking.length).toBeGreaterThan(4)
    expect(running.length).toBeGreaterThan(walking.length)
    expect(Math.min(...running)).toBeGreaterThan(Math.max(...walking))
    c.dispose()
  })

  it('takes no steps in the air, on skis or swimming', async () => {
    const c = await crowd()
    const person = new Character(c, 1)
    steps(person, 0, -5, 1, false)
    expect(steps(person, 0, -5, 3, false)).toEqual([])
    person.skis = true
    steps(person, 0, -5, 1)
    expect(steps(person, 0, -5)).toEqual([])
    person.skis = false
    person.swim = 1
    steps(person, 0, -1.5, 1)
    expect(steps(person, 0, -1.5)).toEqual([])
    c.dispose()
  })
})

describe('Character’s runtime layer', () => {
  /** The world place of `name` among the crowd's bones. */
  const where = (c: Crowd, name: string) => {
    let found: Vector3 | null = null
    c.root.updateWorldMatrix(true, true)
    c.root.traverse((node) => {
      if (node.name === name && !found) found = node.getWorldPosition(new Vector3())
    })
    return found! as Vector3
  }
  /** Stands it still facing -Z with its capsule centre at (x, y, z), for `seconds`. */
  const stand = (person: Character, at: [number, number, number], seconds: number, pitch = 0) => {
    for (let t = 0; t < seconds; t += 1 / 60) person.update(at, 0, 0, 0, true, 1 / 60, pitch)
  }

  it('stands each foot on the slope under it and lowers the hips onto the lower one', async () => {
    const flat = await crowd()
    flat.groundAt = () => 0
    const level = new Character(flat, 1)
    stand(level, [0, 0.85, 0], 1)
    const left = where(flat, 'foot_L')
    const right = where(flat, 'foot_R')
    const hips = where(flat, 'hips')
    flat.dispose()

    // Rising 0.3 m per metre along +X, across the way it faces: one foot stands higher than the other.
    const slope = (x: number) => 0.3 * x
    const c = await crowd()
    c.groundAt = (x) => slope(x)
    const person = new Character(c, 1)
    stand(person, [0, 0.85, 0], 1)
    for (const [name, before] of [['foot_L', left], ['foot_R', right]] as const) {
      const after = where(c, name)
      // As high over its own ground as it stood over the flat.
      expect(after.y - slope(after.x), name).toBeCloseTo(before.y, 1)
      expect(Math.abs(after.y - slope(after.x) - before.y), name).toBeLessThan(0.02)
    }
    expect(where(c, 'hips').y).toBeLessThan(hips.y - 0.01)
    c.dispose()
  })

  it('keeps off a floor the terrain is far below', async () => {
    const c = await crowd()
    // A first floor 3 m over the ground: the terrain says nothing about where the feet stand.
    c.groundAt = (x) => -3 + 0.3 * x
    const person = new Character(c, 1)
    stand(person, [0, 0.85, 0], 1)
    const left = where(c, 'foot_L')
    const right = where(c, 'foot_R')
    // The feet stand as they do on level ground, neither reaching down the slope far below.
    const level = await crowd()
    level.groundAt = () => -3
    stand(new Character(level, 1), [0, 0.85, 0], 1)
    expect(Math.abs(left.y - where(level, 'foot_L').y)).toBeLessThan(0.002)
    expect(Math.abs(right.y - where(level, 'foot_R').y)).toBeLessThan(0.002)
    c.dispose()
    level.dispose()
  })

  it('holds a planted foot still when the body shifts a little under it', async () => {
    const c = await crowd()
    c.groundAt = () => 0
    const person = new Character(c, 1)
    stand(person, [0, 0.85, 0], 1)
    const before = where(c, 'foot_L')
    // A small correction moves the body 6 cm; the planted feet stay where they were.
    stand(person, [0.06, 0.85, 0], 0.1)
    const after = where(c, 'foot_L')
    expect(Math.hypot(after.x - before.x, after.z - before.z)).toBeLessThan(0.01)
    c.dispose()
  })

  it('lets go of the feet at once when the body is moved a long way', async () => {
    const c = await crowd()
    c.groundAt = () => 0
    const person = new Character(c, 1)
    stand(person, [0, 0.85, 0], 1)
    // A respawn or a big correction: the feet go with the body, not back to where they stood.
    stand(person, [5, 0.85, 0], 1 / 60)
    const foot = where(c, 'foot_L')
    const hips = where(c, 'hips')
    // Under the body, in the rifle's stance, not 5 m back.
    expect(Math.hypot(foot.x - hips.x, foot.z - hips.z)).toBeLessThan(0.5)
    c.dispose()
  })

  it('keeps the left hand on an aimed rifle’s grip as it aims up and flinches', async () => {
    const c = await crowd()
    c.groundAt = () => 0
    const person = new Character(c, 1)
    person.held = ITEM_AK5
    person.aiming = true
    stand(person, [0, 0.85, 0], 1, 0.7)
    expect(where(c, 'hand_L').distanceTo(where(c, 'grip'))).toBeLessThan(0.005)
    person.flinch(LIMB_ARM_L, 0, 40)
    stand(person, [0, 0.85, 0], 0.05, 0.7)
    expect(where(c, 'hand_L').distanceTo(where(c, 'grip'))).toBeLessThan(0.005)
    c.dispose()
  })

  it('carries a rifle not aimed in the right hand alone, the left arm swinging as it walks', async () => {
    const c = await crowd()
    c.groundAt = () => 0
    const person = new Character(c, 1)
    person.held = ITEM_AK5
    // Walking on, the left hand off the gun and swinging back and forth against the hips.
    let nearest = Infinity
    let back = Infinity
    let ahead = -Infinity
    for (let t = 0; t < 2; t += 1 / 60) {
      person.update([0, 0.85, -3 * t], 0, 0, -3, true, 1 / 60)
      if (t < 1) continue
      nearest = Math.min(nearest, where(c, 'hand_L').distanceTo(where(c, 'grip')))
      // The game's yaw 0 faces -Z: how far ahead of the hips the hand is.
      const along = where(c, 'hips').z - where(c, 'hand_L').z
      back = Math.min(back, along)
      ahead = Math.max(ahead, along)
    }
    expect(nearest).toBeGreaterThan(0.1)
    expect(ahead - back).toBeGreaterThan(0.08)
    // Brought up to aim, the left hand is on the gun again.
    person.aiming = true
    stand(person, [0, 0.85, -6], 0.5)
    expect(where(c, 'hand_L').distanceTo(where(c, 'grip'))).toBeLessThan(0.005)
    c.dispose()
  })

  it('lays the left hand of an aimed rifle out along the gun, not where a free hand hangs', async () => {
    const c = await crowd()
    c.groundAt = () => 0
    const person = new Character(c, 1)
    person.held = ITEM_AK5
    person.aiming = true
    stand(person, [0, 0.85, 0], 1)
    const hand = where(c, 'hand_R')
    const line = where(c, 'muzzle_ak5').sub(hand).normalize()
    const grip = where(c, 'hand_L').sub(hand)
    const along = grip.dot(line)
    // Ahead of the right hand on the handguard, and near the gun's line rather than down at the hip.
    expect(along).toBeGreaterThan(0.15)
    expect(grip.sub(line.multiplyScalar(along)).length()).toBeLessThan(0.15)
    c.dispose()
  })

  it('strides out walking with a rifle aimed, the aim holding only the upper body', async () => {
    const c = await crowd()
    c.groundAt = () => 0
    const person = new Character(c, 1)
    person.held = ITEM_AK5
    person.aiming = true
    // At the AK5's aimed pace, 0.6 of walking speed.
    let widest = 0
    for (let t = 0; t < 3; t += 1 / 60) {
      person.update([0, 0.85, -2.4 * t], 0, 0, -2.4, true, 1 / 60)
      if (t < 1) continue
      const left = where(c, 'foot_L')
      widest = Math.max(widest, Math.abs(left.z - where(c, 'foot_R').z))
    }
    expect(widest).toBeGreaterThan(0.7)
    c.dispose()
  })

  it('moves the body through a clip snapped in rather than jumping it', async () => {
    const c = await crowd()
    c.groundAt = () => 0
    const person = new Character(c, 1)
    person.zombie = true
    stand(person, [0, 0.85, 0], 1)
    const before = where(c, 'head')
    // Climbing out of the grave snaps every other clip out at once.
    person.graveRise = true
    stand(person, [0, 0.85, 0], 1 / 60)
    const jump = where(c, 'head').distanceTo(before)
    expect(jump).toBeLessThan(0.05)
    c.dispose()
  })
})

describe('Character landing', () => {
  /** Falls for a third of a second at 6 m/s, then lands moving at (vx, vz), and runs `after` seconds on the ground. */
  const fall = (person: Character, vx: number, vz: number, after: number) => {
    for (let t = 0; t < 0.5; t += 1 / 60) person.update([0, 0.85, 0], 0, vx, vz, true, 1 / 60)
    for (let t = 0; t < 0.33; t += 1 / 60) person.update([0, 2, 0], 0, vx, vz, false, 1 / 60, 0, false, false, false, false, -6)
    for (let t = 0; t < after; t += 1 / 60) person.update([0, 0.85, 0], 0, vx, vz, true, 1 / 60)
  }

  it('squats under a fall it lands standing, gun in hand, and stands up again', async () => {
    const c = await crowd()
    const person = new Character(c, 1)
    person.held = ITEM_AK5
    fall(person, 0, 0, 0.2)
    expect(person.blend.get('jump_land')!).toBeGreaterThan(0.5)
    for (let t = 0; t < 1.5; t += 1 / 60) person.update([0, 0.85, 0], 0, 0, 0, true, 1 / 60)
    expect(person.blend.get('jump_land')!).toBeLessThan(0.02)
    expect(person.blend.get('idle')!).toBeGreaterThan(0.9)
    c.dispose()
  })

  it('runs on through a landing on the move', async () => {
    const c = await crowd()
    const person = new Character(c, 1)
    person.held = ITEM_AK5
    fall(person, 0, -4, 0.2)
    expect(person.blend.get('jump_land') ?? 0).toBeLessThan(0.05)
    c.dispose()
  })

  it('has a landing in every stance', async () => {
    const c = await crowd()
    for (const prefix of ['', 'pistol_', 'hold_', 'shoulder_', 'free_']) expect(c.asset!.clips.has(`${prefix}jump_land`), prefix).toBe(true)
    c.dispose()
  })
})

describe('Character’s gun handling', () => {
  /** The world place of `name` among the crowd's bones. */
  const where = (c: Crowd, name: string) => {
    let found: Vector3 | null = null
    c.root.updateWorldMatrix(true, true)
    c.root.traverse((node) => {
      if (node.name === name && !found) found = node.getWorldPosition(new Vector3())
    })
    return found! as Vector3
  }
  /** Whether a mesh named `name` is drawn, its parents and all. */
  const drawn = (c: Crowd, name: string) => {
    let shown = false
    c.root.traverse((node) => {
      if (node.name !== name) return
      let visible = true
      for (let n: typeof node | null = node; n; n = n.parent) visible &&= n.visible
      shown ||= visible
    })
    return shown
  }
  const stand = (person: Character, seconds: number, pitch = 0) => {
    for (let t = 0; t < seconds; t += 1 / 60) person.update([0, 0.85, 0], 0, 0, 0, true, 1 / 60, pitch)
  }

  it('has an aim overlay for each stance that holds a gun, and a reload for each gun that is reloaded', async () => {
    const c = await crowd()
    for (const name of ['aim', 'pistol_aim', 'shoulder_aim', 'reload', 'reload_shell', 'pistol_reload']) expect(c.asset!.clips.has(name), name).toBe(true)
    c.dispose()
  })

  it('brings the rifle up to the eye while aim is held, and lowers it again', async () => {
    const c = await crowd()
    c.groundAt = () => 0
    const person = new Character(c, 1)
    person.held = ITEM_AK5
    stand(person, 1)
    const low = person.muzzle()!.clone()
    person.aiming = true
    stand(person, 0.6)
    expect(person.raisedShown).toBeGreaterThan(0.95)
    const up = person.muzzle()!.clone()
    const head = where(c, 'head')
    // Up near the eye, a rifle's length ahead of it, and still pointing ahead.
    expect(up.y - low.y).toBeGreaterThan(0.2)
    // The bore, under the sights (0.1 m over it), which are at the eye: some 4 cm over the head's joint,
    // the base of the skull.
    expect(Math.abs(up.y + 0.1 - (head.y + 0.04))).toBeLessThan(0.04)
    expect(up.z).toBeLessThan(head.z - 0.5)
    person.aiming = false
    stand(person, 0.8)
    expect(person.raisedShown).toBeLessThan(0.05)
    c.dispose()
  })

  it('keeps the left hand on the rifle while it is up at the eye and as it kicks', async () => {
    const c = await crowd()
    c.groundAt = () => 0
    const person = new Character(c, 1)
    person.held = ITEM_AK5
    person.aiming = true
    stand(person, 0.8, 0.3)
    expect(where(c, 'hand_L').distanceTo(where(c, 'grip'))).toBeLessThan(0.005)
    person.fire()
    stand(person, 0.03, 0.3)
    expect(where(c, 'hand_L').distanceTo(where(c, 'grip'))).toBeLessThan(0.005)
    c.dispose()
  })

  it('kicks the gun back and its muzzle up when it fires, and settles it within a quarter of a second', async () => {
    // Against a twin that does not fire, so the idle's breathing is not taken for the kick.
    const [c, d] = [await crowd(), await crowd()]
    const [person, twin] = [new Character(c, 1), new Character(d, 1)]
    for (const p of [person, twin]) {
      p.held = ITEM_SNIPER
      stand(p, 1)
    }
    person.fire()
    for (const p of [person, twin]) stand(p, 0.04)
    const kicked = person.muzzle()!.clone().sub(twin.muzzle()!)
    // Back towards the shooter (+Z, as it faces -Z) and up.
    expect(kicked.z).toBeGreaterThan(0.03)
    expect(kicked.y).toBeGreaterThan(0.02)
    for (const p of [person, twin]) stand(p, 0.25)
    expect(person.muzzle()!.distanceTo(twin.muzzle()!)).toBeLessThan(0.005)
    c.dispose()
    d.dispose()
  })

  /** Plays a reload from its start until it has got to `progress`. */
  const reloadTo = (person: Character, progress: number) => {
    if (person.reload === null) person.reloadOn(true)
    for (let k = 0; k < 600 && person.reload! < progress; k++) stand(person, 1 / 60)
  }

  it('takes the left hand off the rifle through a reload, swaps the magazine into it and lays it back on aimed', async () => {
    const c = await crowd()
    c.groundAt = () => 0
    const person = new Character(c, 1)
    person.held = ITEM_AK5
    stand(person, 1)
    expect(drawn(c, 'weapon_ak5_mag')).toBe(true)
    expect(drawn(c, 'mag_ak5')).toBe(false)
    reloadTo(person, 0.5)
    // Between the pouch and the gun, a new magazine in the left hand and none in the gun.
    expect(drawn(c, 'weapon_ak5_mag')).toBe(false)
    expect(drawn(c, 'mag_ak5')).toBe(true)
    expect(where(c, 'hand_L').distanceTo(where(c, 'grip'))).toBeGreaterThan(0.1)
    reloadTo(person, 0.8)
    expect(drawn(c, 'weapon_ak5_mag')).toBe(true)
    expect(drawn(c, 'mag_ak5')).toBe(false)
    person.reloadOn(false)
    person.aiming = true
    stand(person, 0.5)
    expect(where(c, 'hand_L').distanceTo(where(c, 'grip'))).toBeLessThan(0.005)
    c.dispose()
  })

  it('lays the loose magazine where the gun’s own is at the moment it goes in', async () => {
    const c = await crowd()
    c.groundAt = () => 0
    const person = new Character(c, 1)
    person.held = ITEM_AK5
    stand(person, 0.5)
    // A frame short of it: a frame moves an AK5's reload on by 1/120.
    reloadTo(person, MAG_IN - 0.012)
    expect(person.reload!).toBeLessThan(MAG_IN)
    const loose = boxOf(c.root.getObjectByName('mag_ak5')!)
    // The gun's own, hidden until the next frame, measured where it is.
    c.root.getObjectByName('weapon_ak5_mag')!.visible = true
    const inGun = boxOf(c.root.getObjectByName('weapon_ak5_mag')!)
    expect(loose.min.distanceTo(inGun.min)).toBeLessThan(0.02)
    expect(loose.max.distanceTo(inGun.max)).toBeLessThan(0.02)
    c.dispose()
  })

  it('is heard working the gun through a reload: the magazine out and in, then the charging handle', async () => {
    const c = await crowd()
    const person = new Character(c, 1)
    person.held = ITEM_AK5
    person.reloadOn(true)
    const heard: string[] = []
    for (let k = 0; k < 200; k++) {
      stand(person, 1 / 60)
      heard.push(...person.takeHandling())
    }
    expect(heard).toEqual(['mag_out', 'mag_in', 'rack', 'release'])
    c.dispose()
  })

  it('takes as long to reload each gun as its reload clip runs', async () => {
    const c = await crowd()
    for (const [item, clip] of [[ITEM_AK5, 'reload'], [ITEM_SNIPER, 'reload'], [ITEM_AT_RIFLE, 'reload'], [ITEM_SHOTGUN, 'reload_shell'], [ITEM_REVOLVER, 'pistol_reload']] as const) {
      expect(itemDef(item)!.reloadTicks / TICK_RATE, clip).toBeCloseTo(c.asset!.clips.get(clip)!.duration, 2)
    }
    c.dispose()
  })

  it('runs a reload on by itself over the gun’s reload time, from when it began', async () => {
    const c = await crowd()
    const person = new Character(c, 1)
    person.held = ITEM_AK5
    person.reloadOn(true)
    stand(person, 1)
    // The AK5 takes 2 s.
    expect(person.reload!).toBeCloseTo(1 / 2, 1)
    person.reloadOn(true, 0.9)
    expect(person.reload!).toBeCloseTo(0.9, 5)
    person.reloadOn(false)
    expect(person.reload).toBeNull()
    c.dispose()
  })
})

describe('Character seen from its own eyes', () => {
  const stand = (person: Character, seconds: number) => {
    for (let t = 0; t < seconds; t += 1 / 60) person.update([0, 0.85, 0], 0, 0, 0, true, 1 / 60)
  }
  const skinned = (c: Crowd) => {
    const meshes: SkinnedMesh[] = []
    c.root.traverse((node) => {
      if (node instanceof SkinnedMesh) meshes.push(node)
    })
    return meshes
  }
  const hides = (mesh: SkinnedMesh, bone: string) => mesh.hiddenBones?.[mesh.skeleton.bones.findIndex((b) => b.name === bone)] === 1
  const where = (c: Crowd, name: string) => {
    const at = new Vector3()
    c.root.updateWorldMatrix(true, true)
    c.root.getObjectByName(name)?.getWorldPosition(at)
    return at
  }

  it('on foot shows only the forearms, the hands and what they hold, and the whole body again after', async () => {
    const c = await crowd()
    const person = new Character(c, 1)
    person.held = ITEM_AK5
    person.eyesInside = true
    stand(person, 0.1)
    const meshes = skinned(c)
    expect(meshes.length).toBeGreaterThan(0)
    for (const mesh of meshes) {
      for (const bone of ['head', 'neck', 'chest', 'hips', 'thigh_L', 'shin_R', 'upper_arm_R', 'clavicle_L']) expect(hides(mesh, bone), `${mesh.name} ${bone}`).toBe(true)
      for (const bone of ['forearm_L', 'hand_R', 'fingers_L', 'grip', 'muzzle_ak5']) expect(hides(mesh, bone), `${mesh.name} ${bone}`).toBe(false)
    }
    // The head is posed where it is, not folded away, so its shadow and lamp stay on it.
    c.root.updateWorldMatrix(true, true)
    expect(scaleOf(c.root.getObjectByName('neck')!.matrixWorld)).toBeGreaterThan(0.9)
    person.eyesInside = false
    stand(person, 0.1)
    for (const mesh of meshes) expect(mesh.hiddenBones).toBeNull()
    c.dispose()
  })

  it('sitting, hides only the head, as it always has', async () => {
    const c = await crowd()
    const person = new Character(c, 1)
    person.eyesInside = true
    for (let t = 0; t < 0.2; t += 1 / 60) person.seat(new Vector3(0, 1, 0), new Quaternion(), 0, 0, 1 / 60)
    for (const mesh of skinned(c)) expect(mesh.hiddenBones).toBeNull()
    c.root.updateWorldMatrix(true, true)
    expect(scaleOf(c.root.getObjectByName('neck')!.matrixWorld)).toBeLessThan(0.01)
    c.dispose()
  })

  it('holds a gun low and ready in the view rather than at the hip', async () => {
    const c = await crowd()
    c.groundAt = () => 0
    const person = new Character(c, 1)
    person.held = ITEM_AK5
    stand(person, 1)
    expect(person.raisedShown).toBeLessThan(0.05)
    person.eyesInside = true
    stand(person, 1)
    expect(person.raisedShown).toBeGreaterThan(0.3)
    expect(person.raisedShown).toBeLessThan(0.4)
    // Nothing with sights in hand, nothing is brought up.
    person.held = ITEM_BANDAGE
    stand(person, 1)
    expect(person.raisedShown).toBeLessThan(0.05)
    c.dispose()
  })

  it('puts the eye behind the sights of the rifle as it comes up, near where the head is', async () => {
    const c = await crowd()
    c.groundAt = () => 0
    const person = new Character(c, 1)
    person.held = ITEM_AK5
    person.eyesInside = true
    stand(person, 1)
    const forward = new Vector3(0, 0, -1)
    const up = new Vector3(0, 1, 0)
    // Held ready, the eye stays in the head.
    expect(person.sightEye(forward, up)).toBeNull()
    person.aiming = true
    stand(person, 0.8)
    const sights = person.sightEye(forward, up)!
    expect(sights.share).toBeGreaterThan(0.95)
    const muzzle = person.muzzle()!
    // Behind the muzzle and over the bore, by the rifle's sights.
    expect(sights.at.z - muzzle.z).toBeCloseTo(0.78, 3)
    expect(sights.at.y - muzzle.y).toBeCloseTo(0.125, 3)
    // Where an eye behind the stock would be: the head bone is the base of the skull, a little below and
    // behind it, and the arms hold the rifle a little out from the face.
    expect(sights.at.distanceTo(where(c, 'head'))).toBeLessThan(0.35)
    c.dispose()
  })
})
