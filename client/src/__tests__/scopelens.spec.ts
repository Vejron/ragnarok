import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { Group, Texture, Vector3 } from '@ragnarok/engine'
import { describe, expect, it } from 'vitest'
import { Character, Crowd, parseCharacter } from '@/render/character'
import { LENS_ANGLE, ScopeLens, eyeRelief, pictureFov, sightOf } from '@/render/scopelens'
import { ITEM_AK5, ITEM_CARL_GUSTAF, ITEM_REVOLVER, ITEM_SNIPER, LOADOUT_ITEMS, itemDef } from '@/sim/items'
import { posed } from './helpers'

const picture = () => new Texture({ data: new Uint8Array(4), width: 1, height: 1 }, { srgb: false, wrap: 'clamp', mipmaps: false })

async function crowd() {
  const bytes = readFileSync(resolve(process.cwd(), 'public/models/player.glb'))
  // A copy made here, so it is an ArrayBuffer of the realm the loader checks against.
  const copy = new Uint8Array(bytes.length)
  copy.set(bytes)
  const c = new Crowd()
  c.asset = await parseCharacter(copy.buffer)
  return posed(c)
}

describe('a scope', () => {
  it('is on every item that can be scoped and on no other', () => {
    for (const item of LOADOUT_ITEMS) expect(sightOf(item) !== undefined, `item ${item}`).toBe(itemDef(item)!.scope)
    expect(sightOf(ITEM_REVOLVER)).toBeUndefined()
  })

  it('shows a thing as many times larger than beside it as it magnifies', () => {
    for (const item of [ITEM_SNIPER, ITEM_AK5, ITEM_CARL_GUSTAF]) {
      const sight = sightOf(item)!
      // From the eye the lens spans `LENS_ANGLE` each way, and its picture that over the magnification.
      expect(Math.atan(sight.radius / eyeRelief(sight))).toBeCloseTo(LENS_ANGLE, 6)
      expect((pictureFov(sight) * Math.PI) / 180).toBeCloseTo((2 * LENS_ANGLE) / sight.zoom, 6)
    }
    expect(sightOf(ITEM_SNIPER)!.zoom).toBeGreaterThan(sightOf(ITEM_AK5)!.zoom)
  })

  it('has its lens where the sight says from the muzzle, its crosshair upright however the gun is canted', () => {
    const bone = new Group()
    bone.position.set(3, 1.5, -2)
    // The gun points along the world's +z (the bone's y is back along the barrel, its z up), rolled 0.6 rad about its barrel.
    bone.rotation.set(-Math.PI / 2, 0, 0)
    bone.rotateY(0.6)
    const sight = sightOf(ITEM_SNIPER)!
    const lens = new ScopeLens(picture())
    lens.mount(bone, sight)
    const at = new Vector3()
    expect(lens.centre(at)).toBe(true)
    bone.updateWorldMatrix(true, true)
    const holder = bone.children[0]!
    // The lens's own up (its z) is the world's.
    const m = holder.matrixWorld
    expect(m[9]! / sight.radius).toBeCloseTo(1, 5)
    // Behind the muzzle by the sight's length, along the barrel.
    expect(-2 - at.z).toBeCloseTo(sight.back + 0.002, 5)
    lens.mount(null, undefined)
    expect(lens.centre(at)).toBe(false)
    expect(lens.through(1)).toBe(false)
  })

  it('takes its picture along the look from the eye a scoped shot leaves', () => {
    const lens = new ScopeLens(picture())
    lens.look([10, 2, 5], Math.PI / 2, 0.1)
    lens.camera.updateWorldMatrix(true, false)
    const m = lens.camera.matrixWorld
    // The camera looks down its -z: a quarter turn left is along -x, a little up.
    expect(-m[8]!).toBeCloseTo(-Math.cos(0.1), 5)
    expect(-m[9]!).toBeCloseTo(Math.sin(0.1), 5)
    expect([m[12], m[13], m[14]]).toEqual([10, 2, 5])
  })

  it('sits behind and over the muzzle of the rifle in a soldier\'s hands, in the tube the model has for it', async () => {
    const c = await crowd()
    const person = new Character(c, 1)
    for (const item of [ITEM_SNIPER, ITEM_AK5]) {
      person.held = item
      person.aiming = true
      for (let t = 0; t < 1; t += 1 / 60) person.update([0, 0.85, 0], 0, 0, 0, true, 1 / 60)
      const lens = new ScopeLens(picture())
      lens.mount(person.muzzleBone(), sightOf(item))
      const at = new Vector3()
      expect(lens.centre(at)).toBe(true)
      const muzzle = person.muzzle()!
      // Yaw 0 faces -z: the lens is back toward the eye, over the bore, about at the height of the eyes.
      expect(at.z - muzzle.z).toBeGreaterThan(0.6)
      expect(at.y).toBeGreaterThan(muzzle.y)
      expect(at.y).toBeGreaterThan(1.35)
      expect(at.y).toBeLessThan(1.8)
      expect(Math.abs(at.x - muzzle.x)).toBeLessThan(0.15)
      lens.mount(null, undefined)
    }
    c.dispose()
  })

  it('has the gun lie along the look about its lens, however far the body is behind the look', async () => {
    const c = await crowd()
    const person = new Character(c, 1)
    person.held = ITEM_SNIPER
    person.aiming = true
    for (let t = 0; t < 1; t += 1 / 60) person.update([0, 0.85, 0], 0, 0, 0, true, 1 / 60)
    const lens = new ScopeLens(picture())
    lens.mount(person.muzzleBone(), sightOf(ITEM_SNIPER))
    const before = new Vector3()
    lens.centre(before)
    // A look well off to the side of where the body faces, and up.
    const [yaw, pitch] = [0.5, 0.2]
    const look = new Vector3(-Math.sin(yaw) * Math.cos(pitch), Math.sin(pitch), -Math.cos(yaw) * Math.cos(pitch))
    person.layGunAlong(look, before, 1)
    const after = new Vector3()
    lens.centre(after)
    expect(after.distanceTo(before)).toBeLessThan(1e-4)
    // The muzzle is ahead of the lens along the look, under it by the scope's height over the bore.
    const reach = person.muzzle()!.sub(after)
    const sight = sightOf(ITEM_SNIPER)!
    expect(reach.dot(look)).toBeCloseTo(sight.back, 2)
    expect(Math.sqrt(reach.lengthSq() - reach.dot(look) ** 2)).toBeCloseTo(Math.hypot(sight.up, sight.left), 2)
    lens.mount(null, undefined)
    c.dispose()
  })
})
