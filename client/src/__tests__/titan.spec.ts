import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { beforeAll, describe, expect, it, vi } from 'vitest'
import { triangleCount } from './helpers'
import { Quaternion, Vector3 } from '@ragnarok/engine'
import { cockpitEye, headEye, parseTitanModel, titanLimbs, TitanModel } from '@/render/titan'
import { titanHeadTurn } from '@/sim/wasm/sim'
import { SceneFeed } from './snapshots'
import { kindView } from '@/kinds'
import { seatView } from '@/seats'
import { HANDS_GRIP_RIGHT, KIND_TITAN, THRUST_AIR, THRUST_LIFT } from '@/net/codec'
import { TITAN_EYE, TITAN_FIST_REST, TITAN_FOREARM_LENGTH, TITAN_GUN_BARRELS, TITAN_HEAD_DOWN, TITAN_HEAD_PIVOT, TITAN_HEAD_TURN, TITAN_UPPER_ARM_LENGTH, TITAN_RIDE_HEIGHT, TITAN_SHOULDER, TITAN_STEP_LIFT } from '@/sim/consts'
import { aimsReticle, seatHint } from '@/seathints'
import { vehicleDef } from '@/sim/vehicles'
import type { Titan } from '@/entities/units'

const IDENTITY: [number, number, number, number] = [0, 0, 0, 1]
const STANDING: [number, number, number] = [100, TITAN_RIDE_HEIGHT, -40]
/** Its limbs as the server sends them at rest: the fists hanging, the feet on the ground under the hips. */
const AT_REST: Titan = { lx: -TITAN_FIST_REST[0], ly: TITAN_FIST_REST[1], lz: TITAN_FIST_REST[2], rx: TITAN_FIST_REST[0], ry: TITAN_FIST_REST[1], rz: TITAN_FIST_REST[2], flx: -5, fly: -TITAN_RIDE_HEIGHT, flz: 0, frx: 5, fry: -TITAN_RIDE_HEIGHT, frz: 0, flags: 0, step: 0, weight: 0.5, head_yaw: 0, head_pitch: 0 }
/** A `titan` component's `step` with both feet off the ground (`Step::Airborne` on the server). */
const STEP_AIRBORNE = 203
/** Gives `titan` the limbs `limbs` says, as a snapshot drawn by itself has them. */
const told = (titan: TitanModel, limbs: Titan) => titan.setLimbs(titanLimbs(limbs))
/** How far `[yaw, pitch]` turns a Titan's head to follow a look along `yaw` and `pitch` from a hull turned by `rotation`. */
const headTurn = (yaw: number, pitch: number, rotation: [number, number, number, number]): [number, number] => {
  const [turnYaw, turnPitch] = titanHeadTurn(yaw, pitch, ...rotation)
  return [turnYaw!, turnPitch!]
}

beforeAll(async () => {
  const bytes = readFileSync(resolve(process.cwd(), 'public/models/titan.glb'))
  // A copy made here, so it is an ArrayBuffer of the realm the loader checks against.
  const copy = new Uint8Array(bytes.length)
  copy.set(bytes)
  await parseTitanModel(copy.buffer)
})

/** Where the node called `name` is in the world. */
function where(titan: TitanModel, name: string) {
  const node = titan.root.getObjectByName(name)!
  node.updateWorldMatrix(true, false)
  return new Vector3(node.matrixWorld[12]!, node.matrixWorld[13]!, node.matrixWorld[14]!)
}

describe('TitanModel', () => {
  it('is cheap enough to draw, is what its kind builds, and has a fist to move', () => {
    const titan = kindView(KIND_TITAN).model(1)
    expect(titan).toBeInstanceOf(TitanModel)
    // Its big plates are cut into a 1.2 m grid for the scars' dents to press in (build_titan.py's
    // DENT_GRID): about 25,000 triangles, which cost 0.06 ms more than the 3,000 of the plain boxes with
    // a Titan filling a 2268×1258 frame.
    expect(triangleCount(titan.root)).toBeLessThan(26_000)
    expect(vehicleDef(KIND_TITAN).fists).toBe(true)
    expect(vehicleDef(KIND_TITAN).board).not.toBeNull()
    titan.dispose()
  })

  /** The way the visor of `titan` faces in the world: the head's own -Z. */
  const visor = (titan: TitanModel) => {
    const head = titan.root.getObjectByName('head')!
    head.updateWorldMatrix(true, false)
    return new Vector3(-head.matrixWorld[8]!, -head.matrixWorld[9]!, -head.matrixWorld[10]!).normalize()
  }

  it('turns its head on its neck to where the server has it looking', () => {
    const titan = new TitanModel(0)
    told(titan, { ...AT_REST, head_yaw: 0.6, head_pitch: 0.3 })
    titan.update(STANDING, IDENTITY)
    // + yaw is to the left (-X), + pitch is up.
    const flat = Math.cos(0.3)
    expect(visor(titan).distanceTo(new Vector3(-Math.sin(0.6) * flat, Math.sin(0.3), -Math.cos(0.6) * flat))).toBeLessThan(1e-3)
    expect(where(titan, 'head').distanceTo(new Vector3(...TITAN_HEAD_PIVOT).add(new Vector3(...STANDING)))).toBeLessThan(1e-3)
    titan.dispose()
  })

  it('turns its own pilot\'s head to their look at once, as far as the neck allows, with the eye riding it', () => {
    const titan = new TitanModel(0)
    told(titan, AT_REST)
    // A hull facing 0.7 to the left, and a look 0.4 further left and 0.2 up.
    const turn = new Quaternion().setFromAxisAngle(new Vector3(0, 1, 0), 0.7)
    const rotation: [number, number, number, number] = [turn.x, turn.y, turn.z, turn.w]
    const head = headTurn(1.1, 0.2, rotation)
    expect(head[0]).toBeCloseTo(0.4)
    expect(head[1]).toBeCloseTo(0.2)
    titan.lookTo(head, true)
    titan.update(STANDING, rotation)
    expect(visor(titan).distanceTo(new Vector3(-Math.sin(1.1) * Math.cos(0.2), Math.sin(0.2), -Math.cos(1.1) * Math.cos(0.2)))).toBeLessThan(1e-3)
    // Looking behind and at its feet, the head stops where the neck does.
    const stopped = headTurn(0.7 + 2.5, -1.5, rotation)
    expect(stopped[0]).toBeCloseTo(TITAN_HEAD_TURN, 6)
    expect(stopped[1]).toBeCloseTo(-TITAN_HEAD_DOWN, 6)
    // The eye is at the visor when the head is straight, and swings round the neck with it.
    expect(headEye([0, 0]).distanceTo(new Vector3(...TITAN_EYE))).toBeLessThan(1e-6)
    const eye = headEye([Math.PI / 2, 0])
    expect(eye.distanceTo(new Vector3(TITAN_EYE[2], TITAN_EYE[1], 0))).toBeLessThan(1e-6)
    // With no word from the pilot the next frame, it is the server's again.
    titan.update(STANDING, rotation)
    expect(visor(titan).distanceTo(new Vector3(0, 0, -1).applyQuaternion(turn))).toBeLessThan(1e-3)
    titan.dispose()
  })

  it('keeps the cockpit eye at the visor and clear of its chest when its pilot looks down, and hides the head they sit in', () => {
    // Looking level, the eye is just out of the visor.
    const level = cockpitEye([0, 0], 0)
    expect(level.y).toBeCloseTo(TITAN_EYE[1], 6)
    expect(level.z).toBeLessThan(TITAN_EYE[2])
    expect(level.z).toBeGreaterThan(TITAN_EYE[2] - 1)
    // Looking all the way down, it stays at the visor's height and leans out ahead of the chest plates
    // (their front is 5.3 m ahead of the hull's middle, their top 7.8 m up), rather than sinking behind them.
    const down = cockpitEye([0, -TITAN_HEAD_DOWN], -1.45)
    expect(down.y).toBeCloseTo(TITAN_EYE[1], 6)
    expect(down.z).toBeLessThan(-6)
    // Turned to the side, it still rides round the neck, over the shoulder blocks (their top 11.2 m up).
    const side = cockpitEye([TITAN_HEAD_TURN, -TITAN_HEAD_DOWN], -1.45)
    expect(side.x).toBeLessThan(-4)
    expect(side.y).toBeGreaterThan(11.2)
    // The head is not drawn for the pilot looking out of it, and is again once they are not.
    const titan = new TitanModel(0)
    titan.lookTo([0, -1], true, true)
    titan.update(STANDING, IDENTITY)
    expect(titan.root.getObjectByName('head')!.visible).toBe(false)
    titan.update(STANDING, IDENTITY)
    expect(titan.root.getObjectByName('head')!.visible).toBe(true)
    titan.dispose()
  })

  it('shines its searchlight from its visor the way its head faces', () => {
    const titan = new TitanModel(0)
    told(titan, { ...AT_REST, head_yaw: 0.6, head_pitch: -0.4 })
    titan.update(STANDING, IDENTITY)
    const beam = titan.searchlight()
    expect(beam.direction.distanceTo(visor(titan))).toBeLessThan(1e-6)
    // It starts within a couple of metres of the pilot's eye, ahead of it.
    const eye = headEye([0.6, -0.4]).add(new Vector3(...STANDING))
    const out = beam.at.clone().sub(eye)
    expect(out.length()).toBeLessThan(2)
    expect(out.dot(beam.direction)).toBeGreaterThan(0.5)
    titan.dispose()
  })

  it('puts its fists where the server has them, turned and moved with its hull', () => {
    const titan = new TitanModel(0)
    const turn = new Quaternion().setFromAxisAngle(new Vector3(0, 1, 0), 0.7)
    const rotation: [number, number, number, number] = [turn.x, turn.y, turn.z, turn.w]
    const limbs: Titan = { ...AT_REST, rx: 8.5, ry: 2, rz: -20, flags: HANDS_GRIP_RIGHT }
    told(titan, limbs)
    titan.update(STANDING, rotation)
    const expected = new Vector3(8.5, 2, -20).applyQuaternion(turn).add(new Vector3(...STANDING))
    expect(titan.fistWorld(1).distanceTo(expected)).toBeLessThan(1e-3)
    expect(where(titan, 'fist_R').distanceTo(expected)).toBeLessThan(1e-3)
    // The arm between is whole: shoulder to elbow and elbow to fist are each as long as built.
    const shoulder = where(titan, 'upper_R')
    const elbow = where(titan, 'fore_R')
    expect(shoulder.distanceTo(new Vector3(...TITAN_SHOULDER).applyQuaternion(turn).add(new Vector3(...STANDING)))).toBeLessThan(1e-3)
    expect(shoulder.distanceTo(elbow)).toBeCloseTo(TITAN_UPPER_ARM_LENGTH, 3)
    expect(elbow.distanceTo(expected)).toBeCloseTo(TITAN_FOREARM_LENGTH, 3)
    // The closed hand shows its curled fingers, the open one its straight ones.
    expect(titan.root.getObjectByName('closed_R')!.visible).toBe(true)
    expect(titan.root.getObjectByName('open_R')!.visible).toBe(false)
    expect(titan.root.getObjectByName('open_L')!.visible).toBe(true)
    titan.dispose()
  })

  it('stands on the feet the server has planted, and thuds when one comes down', () => {
    const titan = new TitanModel(0)
    told(titan, AT_REST)
    titan.update(STANDING, IDENTITY)
    // The ankle is over the sole, and the knee is bent forward of the line from hip to ankle.
    const ankle = where(titan, 'foot_L')
    expect(ankle.x).toBeCloseTo(STANDING[0] - 5, 3)
    expect(ankle.y).toBeCloseTo(1.5, 3)
    expect(where(titan, 'shin_L').z).toBeLessThan(STANDING[2] - 1)
    expect(titan.takeSteps()).toEqual([])
    // The left foot swings ahead, lifted in the middle of its step; the right stays where it is.
    told(titan, { ...AT_REST, flz: -4, step: 1 + 50 })
    titan.update(STANDING, IDENTITY)
    expect(where(titan, 'foot_L').y).toBeGreaterThan(1.5 + 0.9 * TITAN_STEP_LIFT)
    expect(where(titan, 'foot_R').y).toBeCloseTo(1.5, 3)
    expect(titan.takeSteps()).toEqual([])
    // It comes down: that is a footfall, where it stands.
    told(titan, { ...AT_REST, flz: -8, step: 202 })
    titan.update(STANDING, IDENTITY)
    const steps = titan.takeSteps()
    expect(steps).toHaveLength(1)
    expect(steps[0]!.at[2]).toBeCloseTo(STANDING[2] - 8, 3)
    expect(where(titan, 'foot_L').y).toBeCloseTo(1.5, 3)
    titan.dispose()
  })

  it('keeps a planted foot pointing the way it was put down while the hull turns over it', () => {
    const titan = new TitanModel(0)
    told(titan, AT_REST)
    titan.update(STANDING, IDENTITY)
    const pointing = (name: string) => new Vector3(0, 0, -1).applyQuaternion(titan.root.getObjectByName(name)!.getWorldQuaternion(new Quaternion()))
    // The hull turns a quarter to the left with the right foot in the air: the left still points north.
    const turned = new Quaternion().setFromAxisAngle(new Vector3(0, 1, 0), Math.PI / 2)
    told(titan, { ...AT_REST, step: 101 + 99 })
    titan.update(STANDING, [turned.x, turned.y, turned.z, turned.w])
    expect(pointing('foot_L').z).toBeCloseTo(-1, 3)
    expect(pointing('foot_R').x).toBeCloseTo(-1, 3)
    titan.dispose()
  })

  it('burns under both feet while its thrusters fire, and reports a hard landing once', () => {
    const titan = new TitanModel(0)
    let clock = 1000
    const now = vi.spyOn(performance, 'now').mockImplementation(() => clock)
    const hanging = TITAN_RIDE_HEIGHT - 2
    const up = (height: number): [number, number, number] => [STANDING[0], STANDING[1] + height, STANDING[2]]
    told(titan, { ...AT_REST, fly: -hanging, fry: -hanging, step: STEP_AIRBORNE })
    titan.update(up(60), IDENTITY)
    expect(titan.jets(0)).toEqual([])
    expect(titan.jets(THRUST_AIR)).toEqual([])
    const jets = titan.jets(THRUST_AIR | THRUST_LIFT)
    expect(jets).toHaveLength(2)
    // One under each foot's sole, blowing down.
    expect(jets[0]!.at.x).toBeCloseTo(STANDING[0] - 5, 3)
    expect(jets[1]!.at.x).toBeCloseTo(STANDING[0] + 5, 3)
    expect(jets[0]!.at.y).toBeCloseTo(STANDING[1] + 60 - hanging, 3)
    expect(jets[0]!.direction.y).toBe(-1)
    // It comes down at 30 m/s and its feet meet the ground.
    for (let frame = 1; frame <= 4; frame++) {
      clock += 100
      titan.update(up(60 - 3 * frame), IDENTITY)
      expect(titan.takeSlam()).toBeNull()
    }
    clock += 100
    told(titan, AT_REST)
    titan.update(STANDING, IDENTITY)
    const slam = titan.takeSlam()
    expect(slam!.speed).toBeCloseTo(30, 3)
    expect(slam!.at[0]).toBeCloseTo(STANDING[0], 3)
    expect(slam!.at[1]).toBeCloseTo(0, 3)
    expect(slam!.at[2]).toBeCloseTo(STANDING[2], 3)
    expect(titan.takeSlam()).toBeNull()
    expect(seatView(KIND_TITAN, 0).gauges).toEqual(['air', 'heat', 'tubes'])
    now.mockRestore()
    titan.dispose()
  })

  it('hangs its arms until the server says where they are', () => {
    const titan = new TitanModel(0)
    titan.update(STANDING, IDENTITY)
    expect(titan.fistWorld(0).distanceTo(new Vector3(STANDING[0] - TITAN_FIST_REST[0], STANDING[1] + TITAN_FIST_REST[1], STANDING[2] + TITAN_FIST_REST[2]))).toBeLessThan(1e-3)
    titan.dispose()
  })

  it('reads its limbs from everyone else as last sampled, as the game draws it', () => {
    const feed = new SceneFeed()
    const titan = new TitanModel(9)
    feed.push(10, new Map([[9, { kind: { kind: KIND_TITAN }, place: { x: 0, y: 3320, z: 0 }, titan: { lx: -1050, ly: -2100, lz: -300, rx: 850, ry: 200, rz: -2000, flx: -500, fly: -3320, flz: 0, frx: 500, fry: -3320, frz: 0, flags: 0, step: 0, weight: 0, head_yaw: 0, head_pitch: 0 } }]]))
    feed.sampleAll(10)
    titan.setLimbs(feed.view.wasm)
    titan.update(STANDING, IDENTITY)
    expect(titan.fistWorld(1).distanceTo(new Vector3(8.5, 2, -20).add(new Vector3(...STANDING)))).toBeLessThan(1e-3)
    // Not drawn this frame, it hangs its arms.
    feed.view.remove(9)
    feed.sampleAll(11)
    titan.update(STANDING, IDENTITY)
    expect(titan.fistWorld(1).distanceTo(new Vector3(STANDING[0] + TITAN_FIST_REST[0], STANDING[1] + TITAN_FIST_REST[1], STANDING[2] + TITAN_FIST_REST[2]))).toBeLessThan(1e-3)
    titan.dispose()
  })

  it('turns its barrels on by one for each round its gun fires, and frees its frames in the WASM when it goes', () => {
    const titan = new TitanModel(0)
    let clock = 1000
    const now = vi.spyOn(performance, 'now').mockImplementation(() => clock)
    told(titan, AT_REST)
    titan.update(STANDING, IDENTITY)
    titan.kick(2)
    for (let frame = 0; frame < 60; frame++) {
      clock += 16
      titan.update(STANDING, IDENTITY)
    }
    const barrels = titan.root.getObjectByName('barrels_R')!
    const across = new Vector3(1, 0, 0).applyQuaternion(barrels.quaternion)
    expect(across.dot(new Vector3(1, 0, 0).applyQuaternion(new Quaternion().setFromAxisAngle(new Vector3(0, 1, 0), (2 * 2 * Math.PI) / TITAN_GUN_BARRELS)))).toBeGreaterThan(1 - 1e-5)
    now.mockRestore()
    titan.dispose()
    // Its frames are gone with it: the WASM refuses them now.
    expect(() => titan.kick(1)).toThrow()
  })
})

describe('a Titan\'s seat', () => {
  it('has a seat that aims with the reticle, and a line of keys', () => {
    const seat = seatView(KIND_TITAN, 0)
    expect(seat.rig.name).toBe('titan')
    expect(aimsReticle(seat.role)).toBe(true)
    const hint = seatHint(seat.role, { ammo: 'AP', reload: 1, range: 0, canSwitchSeat: false, jammed: false, heat: 0, tubes: { loaded: 3, clear: true } })
    expect(hint).toContain('punch')
    expect(hint).toContain('rotary cannon')
    expect(hint).toContain('3 missiles ready')
    expect(seat.gauges).toContain('tubes')
  })
})
