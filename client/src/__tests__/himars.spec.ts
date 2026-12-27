import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { beforeAll, describe, expect, it } from 'vitest'
import { type Node, Vector3 } from '@ragnarok/engine'
import { HIMARS } from '@/kinds/himars'
import { parseCarModel } from '@/render/car'
import { HimarsModel } from '@/render/himars'
import { seatHint } from '@/seathints'
import { HIMARS_AXLES_Z, HIMARS_CELLS, HIMARS_HINGE, HIMARS_MAX_STEER, HIMARS_PITCH_MAX, HIMARS_RIDE_HEIGHT, HIMARS_RING, HIMARS_ROCKETS, HIMARS_SEAT_HEADS, HIMARS_TRACK_HALF, HIMARS_WHEEL_RADIUS } from '@/sim/consts'
import { triangleCount } from './helpers'

const IDENTITY = [0, 0, 0, 1] as const
const named = (root: Node, name: string) => root.getObjectByName(name)!
const pack = (yaw: number, pitch: number) => ({ yaw, pitch, shots: 0, range: 0, heat: 0, flags: 0 })
const holding = (bombs: number) => ({ shots: 0, heat: 0, rear_heat: 0, bombs, flags: 0 })

beforeAll(async () => {
  const bytes = readFileSync(resolve(process.cwd(), 'public/models/himars.glb'))
  const copy = new Uint8Array(bytes.length)
  copy.set(bytes)
  await parseCarModel('himars', copy.buffer)
})

describe('the HIMARS', () => {
  it('stands on six wheels where the physics has them, steers the front pair and seats its crew where the server does', () => {
    const himars = new HimarsModel(1)
    himars.update([0, 0, 0], IDENTITY, 1)
    himars.root.updateMatrixWorld(true)
    for (const [axle, z] of [['F', HIMARS_AXLES_Z[0]], ['R2', HIMARS_AXLES_Z[1]], ['R', HIMARS_AXLES_Z[2]]] as const) {
      for (const [side, x] of [['L', -HIMARS_TRACK_HALF], ['R', HIMARS_TRACK_HALF]] as const) {
        const tag = axle[0] + side + axle.slice(1)
        const at = named(himars.root, `wheel_${tag}`).getWorldPosition(new Vector3())
        expect(at.x).toBeCloseTo(x, 3)
        expect(at.z).toBeCloseTo(z, 3)
        expect(at.y - HIMARS_WHEEL_RADIUS).toBeCloseTo(-HIMARS_RIDE_HEIGHT, 3)
        expect(named(himars.root, `pivot_${tag}`).rotation.y).toBeCloseTo(axle === 'F' ? -HIMARS_MAX_STEER : 0)
      }
    }
    himars.seatMarkers.forEach((marker, seat) => marker.toArray().forEach((v, i) => expect(v).toBeCloseTo(HIMARS_SEAT_HEADS[seat]![i]!, 3)))
    expect(triangleCount(himars.root)).toBeLessThan(6000)
    himars.dispose()
  })

  it('has each tube open where the server starts its rocket, however the pack is laid', () => {
    const himars = new HimarsModel(1)
    const [yaw, pitch] = [2.0, 0.6]
    himars.update([0, 0, 0], IDENTITY, 0, [0, 0], pack(yaw, pitch), holding(HIMARS_ROCKETS))
    HIMARS_CELLS.forEach(([x, y, z], cell) => {
      // Tipped up about the hinge, and swung round the ring with it (`gunnery::pivot`).
      const up = HIMARS_HINGE[1] + y * Math.cos(pitch) - z * Math.sin(pitch)
      const back = HIMARS_HINGE[2] + y * Math.sin(pitch) + z * Math.cos(pitch)
      const { mouth, direction } = himars.tube(cell)
      expect(mouth.x).toBeCloseTo(HIMARS_RING[0] + x * Math.cos(yaw) + back * Math.sin(yaw), 3)
      expect(mouth.y).toBeCloseTo(HIMARS_RING[1] + up, 3)
      expect(mouth.z).toBeCloseTo(HIMARS_RING[2] - x * Math.sin(yaw) + back * Math.cos(yaw), 3)
      expect(direction.y).toBeCloseTo(Math.sin(pitch))
      expect(direction.x).toBeCloseTo(-Math.sin(yaw) * Math.cos(pitch))
      // The lid is over that mouth.
      const lid = himars.lids[cell]!.getWorldPosition(new Vector3())
      expect(Math.hypot(lid.x - mouth.x, lid.y - mouth.y, lid.z - mouth.z)).toBeLessThan(0.01)
    })
    himars.dispose()
  })

  it('keeps the rods of its rams running into their cylinders all the way up', () => {
    const himars = new HimarsModel(1)
    const [ram, rod] = [named(himars.root, 'ram'), named(himars.root, 'rod')]
    for (const pitch of [0, 0.3, HIMARS_PITCH_MAX]) {
      himars.update([0, 0, 0], IDENTITY, 0, [0, 0], pack(0.4, pitch))
      himars.root.updateMatrixWorld(true)
      const [foot, eye] = [ram.getWorldPosition(new Vector3()), rod.getWorldPosition(new Vector3())]
      const line = eye.clone().sub(foot).normalize()
      const along = (node: Node) => node.localToWorld(new Vector3(0, 0, -1)).sub(node.getWorldPosition(new Vector3()))
      expect(along(ram).dot(line)).toBeCloseTo(1, 4)
      expect(along(rod).dot(line)).toBeCloseTo(-1, 4)
    }
    himars.dispose()
  })

  it('opens a tube for each rocket that goes, tells of each launch once, and shuts them all on a new pack', () => {
    const himars = new HimarsModel(1)
    const draw = (left: number) => himars.update([0, 0, 0], IDENTITY, 0, [0, 0], pack(0, 0.4), holding(left))
    const shut = () => himars.lids.map((lid) => lid.visible)
    // First seen with two already gone: they are not heard now.
    draw(4)
    expect(shut()).toEqual([false, false, true, true, true, true])
    expect(himars.takeLaunches()).toEqual([])
    draw(3)
    expect(himars.takeLaunches()).toEqual([2])
    expect(himars.takeLaunches()).toEqual([])
    draw(HIMARS_ROCKETS)
    expect(shut()).toEqual(HIMARS_CELLS.map(() => true))
    expect(himars.takeLaunches()).toEqual([])
    himars.dispose()
  })

  it('tells its gunner to stop the truck before anything else, and how many rockets are left', () => {
    const { role } = HIMARS.ride.seats[1]!
    const stats = { ammo: null, reload: 1, range: 0, canSwitchSeat: true, jammed: false, heat: null }
    expect(seatHint(role, { ...stats, tubes: { loaded: 6, clear: false } })).toMatch(/^Stop the truck.*6 rockets left/)
    expect(seatHint(role, { ...stats, tubes: { loaded: 1, clear: true } })).toMatch(/^Hold right mouse to raise.*1 rocket left/)
    expect(seatHint(role, { ...stats, tubes: { loaded: 0, clear: true } })).toContain('loading a new pack')
  })
})
