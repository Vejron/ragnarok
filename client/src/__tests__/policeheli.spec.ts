import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { beforeAll, describe, expect, it } from 'vitest'
import { Mesh } from '@ragnarok/engine'
import { inCockpit, triangleCount } from './helpers'
import { kindView } from '@/kinds'
import { KIND_POLICE_HELI } from '@/net/codec'
import { PoliceHeliModel, parsePoliceHeliModel } from '@/render/policeheli'
import { RotorModel } from '@/render/rotor'
import { aimsReticle, seatHint } from '@/seathints'
import {
  BUTTON_FIRE, BUTTON_SIREN, POLICE_HELI_GUN_LENGTH, POLICE_HELI_GUN_PITCH_MAX, POLICE_HELI_GUN_PITCH_MIN, POLICE_HELI_GUN_PIVOT, POLICE_HELI_GUN_SEAT,
  POLICE_HELI_GUN_YAW_CENTRE, POLICE_HELI_GUN_YAW_LIMIT, POLICE_HELI_LAMP, POLICE_HELI_ROTOR_HUB, POLICE_HELI_SEAT_HEADS, POLICE_HELI_TAIL_HUB,
} from '@/sim/consts'
import { crewGun, isRotorcraft, seatHead, vehicleDef } from '@/sim/vehicles'
import { touchButtons } from '@/touchbuttons'

const IDENTITY: [number, number, number, number] = [0, 0, 0, 1]
const turret = (yaw: number, pitch: number) => ({ yaw, pitch, shots: 0, range: 0, heat: 0, flags: 0 })

beforeAll(async () => {
  const bytes = readFileSync(resolve(process.cwd(), 'public/models/police_heli.glb'))
  // A copy made here, so it is an ArrayBuffer of the realm the loader checks against.
  const copy = new Uint8Array(bytes.length)
  copy.set(bytes)
  await parsePoliceHeliModel(copy.buffer)
})

describe('PoliceHeliModel', () => {
  it('has its rotors on the hubs the game has them on and is a helicopter', () => {
    const model = new PoliceHeliModel()
    expect(model).toBeInstanceOf(RotorModel)
    for (const [name, at] of [['rotor', POLICE_HELI_ROTOR_HUB], ['tail_rotor', POLICE_HELI_TAIL_HUB]] as const) {
      const node = model.root.getObjectByName(name)!
      at.forEach((v, i) => expect(node.position.toArray()[i], name).toBeCloseTo(v, 3))
    }
    model.dispose()
  })

  it('marks each seat where the server puts its occupant\'s head', () => {
    const model = new PoliceHeliModel()
    POLICE_HELI_SEAT_HEADS.forEach((head, seat) => {
      const marker = model.root.getObjectByName(`seat_${seat}`)!.position.toArray()
      head.forEach((v, i) => expect(marker[i], `seat ${seat}`).toBeCloseTo(v, 3))
    })
    model.dispose()
  })

  it('carries its door gun on the post, the gun turning in its cradle', () => {
    const model = new PoliceHeliModel()
    const cradle = model.root.getObjectByName('turret')!
    const gun = model.root.getObjectByName('gun')!
    expect(gun.parent).toBe(cradle)
    POLICE_HELI_GUN_PIVOT.forEach((v, i) => expect(cradle.position.toArray()[i]).toBeCloseTo(v, 3))
    expect(gun.position.length()).toBeCloseTo(0, 3)
    model.dispose()
  })

  it('points the gun out of the right-hand door before it is told anything, and where the server aims it after', () => {
    const model = new PoliceHeliModel()
    model.update([0, 0, 0], IDENTITY, 0, [0, 0])
    expect(model.barrel().direction.x).toBeGreaterThan(0.99)
    // Swung forward to the end of its arc and dipped: along the nose (-z), out to the right (+x) and down.
    const yaw = POLICE_HELI_GUN_YAW_CENTRE + POLICE_HELI_GUN_YAW_LIMIT
    model.update([0, 0, 0], IDENTITY, 0, [0, 7], turret(yaw, -0.5))
    const { origin, direction } = model.barrel()
    expect(direction.x).toBeCloseTo(-Math.sin(yaw) * Math.cos(-0.5), 3)
    expect(direction.y).toBeCloseTo(Math.sin(-0.5), 3)
    expect(direction.z).toBeCloseTo(-Math.cos(yaw) * Math.cos(-0.5), 3)
    POLICE_HELI_GUN_PIVOT.forEach((v, i) => expect(origin.toArray()[i]).toBeCloseTo(v, 3))
    expect(model.muzzle().distanceTo(origin)).toBeCloseTo(POLICE_HELI_GUN_LENGTH, 3)
    model.dispose()
  })

  it('flashes its two beacons in turn, from the roof', () => {
    const model = new PoliceHeliModel()
    model.update([5, 0, 0], IDENTITY, 0, [1, 0])
    expect(model.hasBeacons).toBe(true)
    const left = model.flash(0)!.clone()
    const right = model.flash(1)!.clone()
    expect(left.x).toBeLessThan(5)
    expect(right.x).toBeGreaterThan(5)
    expect(left.y).toBeGreaterThan(vehicleDef(KIND_POLICE_HELI).halfExtents[1])
    expect(model.flash(null)).toBeNull()
    model.dispose()
  })

  it('shines its searchlight from under the nose, ahead and down', () => {
    const model = new PoliceHeliModel()
    model.update([0, 20, 0], IDENTITY, 0, [1, 0])
    const { at, direction } = model.searchlight()
    expect(at.z).toBeLessThan(POLICE_HELI_LAMP[2])
    expect(at.y).toBeCloseTo(20 + POLICE_HELI_LAMP[1], 3)
    expect(direction.z).toBeLessThan(-0.9)
    expect(direction.y).toBeLessThan(-0.1)
    model.dispose()
  })

  it('stays low-poly and in a few draws, with glass to see its crew through', () => {
    const model = new PoliceHeliModel()
    expect(triangleCount(model.root)).toBeLessThan(2500)
    const meshes: Mesh[] = []
    // The pilot's cockpit is drawn only for the pilot, from their seat: not among everyone's draws.
    model.root.traverse((node) => {
      if (node instanceof Mesh && !inCockpit(node)) meshes.push(node)
    })
    expect(meshes.length).toBeLessThanOrEqual(12)
    expect(meshes.some((mesh) => mesh.material.opacity < 0.5)).toBe(true)
    model.dispose()
  })
})

describe('the police helicopter', () => {
  const { ride } = kindView(KIND_POLICE_HELI)
  const stats = { ammo: null, reload: 1, range: 0, canSwitchSeat: true, jammed: false, heat: 0.2 }

  it('seats a pilot and a door gunner, both seen, and only the gunner fires', () => {
    const def = vehicleDef(KIND_POLICE_HELI)
    expect(def).toMatchObject({ seats: 2, crew: 'glazed', gun: true, arms: false, gunners: [POLICE_HELI_GUN_SEAT] })
    expect(ride.seats.map((seat) => seat.role)).toEqual(['policePilot', 'gunner'])
    expect([0, 1].map((seat) => crewGun(KIND_POLICE_HELI, seat))).toEqual([false, false])
    expect(isRotorcraft(KIND_POLICE_HELI)).toBe(true)
    // The gunner sits inboard of the gun with it out of the door.
    const head = seatHead(KIND_POLICE_HELI, POLICE_HELI_GUN_SEAT, POLICE_HELI_GUN_YAW_CENTRE)!
    expect(head[0]).toBeLessThan(POLICE_HELI_GUN_PIVOT[0] - 0.5)
  })

  it('keeps the gunner\'s view within the arc about the right side that the server keeps the gun in', () => {
    expect(ride.seats[1]!.rig).toEqual({ name: 'gun', hull: [POLICE_HELI_GUN_YAW_LIMIT, POLICE_HELI_GUN_PITCH_MIN, POLICE_HELI_GUN_PITCH_MAX, POLICE_HELI_GUN_YAW_CENTRE] })
    expect(ride.seats[1]!.gauges).toEqual(['heat'])
    expect(aimsReticle('gunner')).toBe(true)
  })

  it('tells the pilot the siren key and gives a touch player a siren button, but no fire button', () => {
    expect(seatHint('policePilot', stats)).toContain('N siren')
    expect(seatHint('policePilot', stats)).not.toMatch(/fire|rocket/i)
    const buttons = touchButtons('policePilot', { canSwitch: true, winter: false, ammo: false })
    expect(buttons.some((button) => button.mask === BUTTON_FIRE)).toBe(false)
    expect(buttons.find((button) => button.mask === BUTTON_SIREN)?.label).toBe('SIREN')
  })
})
