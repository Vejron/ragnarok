import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { Mesh, Vector3 } from '@ragnarok/engine'
import { beforeAll, describe, expect, it, vi } from 'vitest'
import { boxOf, triangleCount } from './helpers'
import { kindView } from '@/kinds'
import { seatHint } from '@/seathints'
import { touchButtons } from '@/touchbuttons'
import { KIND_ION } from '@/net/codec'
import { IonModel, parseIonModel } from '@/render/ion'
import { PlaneModel } from '@/render/plane'
import { ION_GUN_CONVERGE, ION_GUN_PIVOTS, ION_PANEL_HALF, ION_SEATS, ION_WING_X, SPEED_DIAL_TOP } from '@/sim/consts'
import { vehicleDef } from '@/sim/vehicles'

const IDENTITY: [number, number, number, number] = [0, 0, 0, 1]

beforeAll(async () => {
  const bytes = readFileSync(resolve(process.cwd(), 'public/models/ion.glb'))
  // A copy made here, so it is an ArrayBuffer of the realm the loader checks against.
  const copy = new Uint8Array(bytes.length)
  copy.set(bytes)
  await parseIonModel(copy.buffer)
})

describe('IonModel', () => {
  it('is drawn as a plane is, its four blasters on the game’s muzzles in the order they fire and nothing of a plane’s it lacks', () => {
    const ion = new IonModel(1)
    expect(ion).toBeInstanceOf(PlaneModel)
    ion.update([0, 0, 0], IDENTITY, 0, [0])
    ion.root.updateMatrixWorld(true)
    ION_GUN_PIVOTS.forEach((pivot, round) => {
      const { origin, direction } = ion.forwardGun(round)
      pivot.forEach((v, i) => expect(origin.toArray()[i]).toBeCloseTo(v, 3))
      expect(direction.z).toBeCloseTo(-1)
    })
    for (const name of ['prop', 'elevator', 'rudder', 'turret', 'bomb_1']) expect(ion.root.getObjectByName(name), name).toBeFalsy()
    ion.dispose()
  })

  it('hides its cockpit but from the pilot, and there leans the lever with the throttle and turns the needles with the readings', () => {
    const ion = new IonModel(1)
    const node = (name: string) => ion.root.getObjectByName(name)!
    expect(node('cockpit').visible).toBe(false)
    ion.showCockpit({ throttle: 1, lift: 1, speed: SPEED_DIAL_TOP, height: 0 })
    expect(node('cockpit').visible).toBe(true)
    // Full throttle leans the lever's top ahead (-z), and a fast needle over to the right as the pilot sees it.
    expect(new Vector3(0, 1, 0).applyQuaternion(node('throttle').quaternion).z).toBeLessThan(-0.3)
    // Held up to climb, the lift lever's arm, running ahead from its hinge, swings up.
    expect(new Vector3(0, 0, -1).applyQuaternion(node('lift_lever').quaternion).y).toBeGreaterThan(0.3)
    expect(new Vector3(0, 0.8, -0.6).applyQuaternion(node('needle_speed').quaternion).x).toBeGreaterThan(0.5)
    // On the ground the height needle rests at the bottom of its scale, to the left.
    expect(new Vector3(0, 0.8, -0.6).applyQuaternion(node('needle_height').quaternion).x).toBeLessThan(-0.5)
    ion.showCockpit(null)
    expect(node('cockpit').visible).toBe(false)
    ion.dispose()
  })

  it('toes its blasters in, as the server lays them, so the four bolts cross on the centre line ahead', () => {
    const ion = new IonModel(1)
    ion.update([10, 2, -4], [0, Math.sin(0.3), 0, Math.cos(0.3)], 0, [0])
    const crossing = ion.gunsPoint()
    const local = ion.root.worldToLocal(crossing.clone())
    expect(local.x).toBeCloseTo(0, 3)
    expect(local.y).toBeCloseTo(0, 3)
    expect(local.z).toBeCloseTo(ION_GUN_PIVOTS[0][2] - ION_GUN_CONVERGE, 3)
    ION_GUN_PIVOTS.forEach((_, round) => {
      const { origin, direction } = ion.forwardGun(round)
      const reaches = origin.clone().addScaledVector(direction, origin.distanceTo(crossing))
      expect(reaches.distanceTo(crossing)).toBeLessThan(1e-3)
    })
    ion.dispose()
  })

  it('carries each blaster on its wing, so the guns come off with a wing that is shot away', () => {
    const ion = new IonModel(1)
    const within = (gun: string, wing: string) => {
      let node = ion.root.getObjectByName(gun)?.parent
      while (node && node.name !== wing) node = node.parent
      return node !== undefined && node !== null
    }
    for (const gun of ['gun_L', 'gun_L2']) expect(within(gun, 'wing_L'), gun).toBe(true)
    for (const gun of ['gun_R', 'gun_R2']) expect(within(gun, 'wing_R'), gun).toBe(true)
    ion.dispose()
  })

  it('stays low-poly, its pilot’s cockpit and all', () => {
    const ion = new IonModel(1)
    expect(triangleCount(ion.root)).toBeLessThan(2600)
    ion.dispose()
  })

  it('has its wings where the physics stands it on them, leaning in over and under the ball', () => {
    const ion = new IonModel(1)
    ion.update([0, 0, 0], IDENTITY, 0, [0])
    const box = boxOf(ion.root)
    expect(box.min.y).toBeCloseTo(-ION_PANEL_HALF[1], 1)
    // The wings lean in from where they meet the pylons, so that is as far out as it reaches.
    expect(box.max.x).toBeCloseTo(ION_WING_X + 0.15, 1)
    expect(box.max.y).toBeCloseTo(ION_PANEL_HALF[1], 1)
    const wing = ion.root.getObjectByName('wing_R')!
    expect(wing.getWorldPosition(new Vector3()).x).toBeCloseTo(ION_WING_X, 3)
    ion.dispose()
  })

  it('glows at its engine ports only while someone flies it', () => {
    const ion = new IonModel(1)
    const lit = () => ion.root.children.filter((node) => node instanceof Mesh && node.visible).length
    ion.update([0, 0, 0], IDENTITY, 0, [0])
    const parked = lit()
    // Half a second of frames with a pilot in it.
    let now = performance.now()
    const clock = vi.spyOn(performance, 'now').mockImplementation(() => (now += 1000 / 60))
    for (let k = 0; k < 30; k++) ion.update([0, 0, 0], IDENTITY, 0, [7])
    clock.mockRestore()
    expect(parked).toBe(0)
    expect(lit()).toBe(2)
    ion.dispose()
  })
})

describe('the Ion as a kind', () => {
  it('is flown from one seat with a plane’s view and no bomb sight', () => {
    const view = kindView(KIND_ION)
    expect(view.kind).toBe(KIND_ION)
    expect(view.ride.seats).toHaveLength(ION_SEATS)
    expect(view.ride.seats[0]!.rig.name).toBe('aviator')
    expect(view.ride.seats[0]!.arc).toBeUndefined()
    expect(vehicleDef(KIND_ION).arms).toBe(true)
  })

  it('looks out from the middle of its window, level with it', () => {
    const eye = kindView(KIND_ION).ride.seats[0]!.eye!
    expect(eye[0]).toBe(0)
    expect(eye[1]).toBe(0)
  })

  it('shows its own keys, not a plane’s, and climbs and sinks on the touch buttons', () => {
    expect(kindView(KIND_ION).ride.seats[0]!.role).toBe('fighter')
    const hint = seatHint('fighter', { ammo: null, reload: 1, range: 0, canSwitchSeat: false, jammed: false, heat: 0 })!
    expect(hint).toContain('W/S throttle')
    expect(hint).toContain('A/D strafe')
    expect(hint).not.toMatch(/bomb/i)
    const labels = touchButtons('fighter', { canSwitch: false, winter: false, ammo: false }).map((button) => button.label)
    expect(labels).toEqual(expect.arrayContaining(['FIRE', 'UP', 'DOWN']))
    expect(labels).not.toContain('BOMB')
  })
})
