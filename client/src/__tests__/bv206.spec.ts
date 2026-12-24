import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { beforeAll, describe, expect, it } from 'vitest'
import { Matrix4, Quaternion, Vector3 } from '@ragnarok/engine'
import { boxOf } from './helpers'
import { KIND_BV206 } from '@/net/codec'
import { doorStep, seatFrame } from '@/entities/presenters/riders'
import { Bv206Model, parseBv206Model } from '@/render/bv206'
import { BV206_HALF_EXTENTS, BV206_JOINT, BV206_RIDE_HEIGHT } from '@/sim/consts'
import { VehicleDriver } from '@/sim/driver'
import { SimMotor, type VehiclePose } from '@/sim/motor'
import { carried, rearOf, type Turn } from '@/sim/rear'
import { seatHead, vehicleDef } from '@/sim/vehicles'
import { manifestBytes } from './worlds'

const STRAIGHT: Turn = [0, 0, 0, 1]
/** Bent half a radian to the right: its rear car is turned to the left of its front one, and so is out on its right. */
const RIGHT: Turn = [0, Math.sin(0.25), 0, Math.cos(0.25)]
/** Its front car turned a little and nose up, somewhere. */
const TURNED = new Quaternion().setFromAxisAngle(new Vector3(0.2, 0.97, 0.1).normalize(), 0.8)
const FRONT: Turn = [TURNED.x, TURNED.y, TURNED.z, TURNED.w]

beforeAll(async () => {
  const bytes = readFileSync(resolve(process.cwd(), 'public/models/bv206.glb'))
  const copy = new Uint8Array(bytes.length)
  copy.set(bytes)
  await parseBv206Model(copy.buffer)
})

describe('the Bv 206', () => {
  it('is drawn with its rear car where the game has it, bent about the joint', () => {
    const model = new Bv206Model(1)
    for (const bend of [STRAIGHT, RIGHT]) {
      model.setBend(bend)
      model.update([10, 2, 5], FRONT)
      model.root.updateMatrixWorld(true)
      const rear = model.root.getObjectByName('rear')!
      expect(rear.position.toArray()).toEqual([0, expect.closeTo(BV206_JOINT[1], 2), expect.closeTo(BV206_JOINT[2], 2)])
      // The rear car's middle, from its node on the joint.
      const drawn = new Vector3(0, -BV206_JOINT[1], 3.88 - BV206_JOINT[2]).applyMatrix4(new Matrix4().fromArray(rear.matrixWorld))
      const at = rearOf(KIND_BV206, 10, 2, 5, FRONT, bend)!
      expect(Math.hypot(drawn.x - at.x, drawn.y - at.y, drawn.z - at.z)).toBeLessThan(0.02)
    }
    model.dispose()
  })

  it('hangs its doors on the hinges the server has, and swings the back one out behind its rear car', () => {
    const model = new Bv206Model(1)
    model.setBend(STRAIGHT)
    model.update([0, 0, 0], STRAIGHT)
    model.root.updateMatrixWorld(true)
    const { doors } = vehicleDef(KIND_BV206)
    const node = (n: number) => model.root.getObjectByName(['door_FL', 'door_FR', 'door_B'][n]!)!
    doors.forEach((door, n) => node(n).getWorldPosition(new Vector3()).toArray().forEach((value, i) => expect(value).toBeCloseTo(door.pivot[i]!, 2)))
    // The free edges, wide open: the driver's door forwards and out to the left, the back one behind it.
    model.doors.swing({ left: 1, right: 0, back: 1, gone: 0b10 }, 10, null, new Vector3())
    model.root.updateMatrixWorld(true)
    const edge = (n: number, along: Vector3) => along.applyMatrix4(new Matrix4().fromArray(node(n).matrixWorld))
    expect(edge(0, new Vector3(0, 0, doors[0]!.length)).x).toBeLessThan(doors[0]!.hinge[0] - 0.7)
    expect(edge(2, new Vector3(doors[2]!.length, 0, 0)).z).toBeGreaterThan(doors[2]!.hinge[2] + 0.9)
    expect(node(1).visible).toBe(false)
    model.dispose()
  })

  it('seats and steps out the ward with its rear car, and the driver with its front one', () => {
    const model = new Bv206Model(1)
    model.setBend(RIGHT)
    model.update([10, 2, 5], FRONT)
    const rear = rearOf(KIND_BV206, 10, 2, 5, FRONT, RIGHT)!
    const [head, turn] = [new Vector3(), new Quaternion()]
    expect(seatFrame(model, KIND_BV206, 0, head, turn)).toBe(true)
    expect(head.distanceTo(new Vector3(...seatHead(KIND_BV206, 0)!).applyQuaternion(TURNED).add(new Vector3(10, 2, 5)))).toBeLessThan(1e-3)
    // The ward's seats and its door, from the rear car's own middle.
    const { at } = vehicleDef(KIND_BV206).rear!
    const onRear = ([x, y, z]: readonly [number, number, number]) => new Vector3(x - at[0], y - at[1], z - at[2]).applyQuaternion(new Quaternion(...rear.rotation)).add(new Vector3(rear.x, rear.y, rear.z))
    expect(seatFrame(model, KIND_BV206, 4, head, turn)).toBe(true)
    expect(head.distanceTo(onRear(seatHead(KIND_BV206, 4)!))).toBeLessThan(1e-3)
    rear.rotation.forEach((value, i) => expect([turn.x, turn.y, turn.z, turn.w][i]).toBeCloseTo(value, 4))
    const step = doorStep(model, KIND_BV206, 4, 0.5, { step: 0, side: 0, spot: new Vector3() })!
    expect(step.spot.distanceTo(onRear(vehicleDef(KIND_BV206).doors[2]!.spot))).toBeLessThan(1e-3)
    model.dispose()
  })

  it('rolls the wheels of the car that moves', () => {
    const model = new Bv206Model(1)
    const rolled = (name: string) => model.root.getObjectByName(name)!.rotation.x
    model.setBend(STRAIGHT)
    model.update([0, 1, 0], STRAIGHT)
    model.setBend(RIGHT)
    model.update([0, 1, 0], STRAIGHT)
    expect(rolled('wheel_L_1')).toBeCloseTo(0, 6)
    // The rear car swings to the left about the joint: its left track runs back and its right one on.
    expect(rolled('rear_wheel_L_1')).toBeGreaterThan(0.5)
    expect(rolled('rear_wheel_R_1')).toBeLessThan(-0.5)
    model.update([0, 1, -1], STRAIGHT)
    expect(rolled('wheel_L_1')).toBeLessThan(-3)
    model.dispose()
  })

  it('stands on the ground and is a little over 6.9 m long', () => {
    const model = new Bv206Model(1)
    model.update([0, BV206_RIDE_HEIGHT, 0], STRAIGHT)
    const { min, max } = boxOf(model.root)
    expect(min.y).toBeCloseTo(0, 1)
    expect(max.z - min.z).toBeGreaterThan(6.7)
    expect(max.z - min.z).toBeLessThan(7.3)
    model.dispose()
  })

  it('is solid where its bent rear car is drawn, for the predicted soldier', async () => {
    const motor = await SimMotor.create(manifestBytes(50, 100))
    const pose: VehiclePose = { id: 3, kind: KIND_BV206, x: 0, y: 10, z: 0, qx: 0, qy: 0, qz: 0, qw: 1, hp: 110, damage: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], air: null, fuel: 1, bend: RIGHT }
    motor.setVehicles([pose])
    const at = rearOf(KIND_BV206, 0, 10, 0, STRAIGHT, RIGHT)!
    expect(at.x).toBeGreaterThan(0.8)
    // Down onto the outer edge of its roof, which is past where it would be were it straight.
    const roof = motor.castRay([at.x + 0.5, 15, at.z], [0, -1, 0], 20)!
    expect(15 - roof.t).toBeCloseTo(10 + BV206_HALF_EXTENTS[1], 1)
    motor.dispose()
  })

  it('is predicted bent as the snapshot has it', async () => {
    const motor = await SimMotor.create(manifestBytes(50, 100))
    const driver = new VehicleDriver(motor)
    const pose: VehiclePose = { id: 3, kind: KIND_BV206, x: 0, y: 10, z: 0, qx: 0, qy: 0, qz: 0, qw: 1, hp: 110, damage: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], air: null, fuel: 1, bend: RIGHT }
    driver.reconcile(0, pose, { vx: 0, vy: 0, vz: 0, wx: 0, wy: 0, wz: 0, steer: 0, spin: 0 }, undefined, null, [], null, [0, 0, 0])
    driver.pose(1, 0)!.bend.forEach((value, i) => expect(value).toBeCloseTo(RIGHT[i]!, 3))
    driver.dispose()
    motor.dispose()
  })

  it('carries whoever stands on its rear roof round with that car', () => {
    const roof = (bend: Turn, x: number) => {
      const at = rearOf(KIND_BV206, x, 1, 0, FRONT, bend)!
      const up = new Vector3(0.3, BV206_HALF_EXTENTS[1], 0.4).applyQuaternion(new Quaternion(...at.rotation))
      return [at.x + up.x, at.y + up.y, at.z + up.z] as const
    }
    const stood = (bend: Turn, x: number) => ({ kind: KIND_BV206, x, y: 1, z: 0, rotation: FRONT, bend })
    carried(stood(STRAIGHT, 0), stood(RIGHT, 2), roof(STRAIGHT, 0)).forEach((value, i) => expect(value).toBeCloseTo(roof(RIGHT, 2)[i]!, 4))
  })
})
