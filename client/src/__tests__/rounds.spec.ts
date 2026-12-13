// How the browser draws a vehicle's gun's rounds from what `client_core::mounted` says of them in the
// WASM (`Mounted`): where each round goes, and where it stops and sparks, is tested in
// `crates/client-core/src/mounted/tests.rs`.
import { describe, expect, it } from 'vitest'
import { BOLT, Rounds } from '@/render/rounds'
import { PROJECTILE_BULLET, WEAPON_AUTOCANNON, WEAPON_BLASTER } from '@/net/codec'
import { BULLET_SPEED } from '@/sim/consts'
import init, { Mounted } from '@/sim/wasm/sim'
import { flatMotor } from './worlds'

type V = { x: number; y: number; z: number }

/** Rounds drawn into stand-ins that keep what they were told, their arcs cast on a flat floor at y = 0. */
async function harness(attached = true) {
  const placed: { id: number; kind: number; at: number[]; velocity: number[] }[] = []
  const followed: { id: number; kind: number; at: number[] }[] = []
  const ended: number[] = []
  const removed: number[] = []
  const sparks: { at: V; kind: number }[] = []
  const models = { place: (id: number, kind: number, at: number[], velocity: number[]) => placed.push({ id, kind, at: [...at], velocity: [...velocity] }), remove: (id: number) => removed.push(id) }
  const trails = { follow: (group: string, id: number, kind: number, x: number, y: number, z: number) => group === 'm' && followed.push({ id, kind, at: [x, y, z] }), end: (_group: string, id: number) => ended.push(id) }
  const rounds = new Rounds(models as never, trails as never, (at, kind) => sparks.push({ at, kind }))
  const motor = await flatMotor()
  if (attached) rounds.attach(new Mounted(), motor.sim, (await init()).memory)
  return { rounds, placed, followed, ended, removed, sparks }
}

const MUZZLE = { x: 0, y: 2, z: 0 }
const AHEAD = { x: 0, y: 0, z: -1 }
const DOWN = { x: 0, y: -0.6, z: -0.8 }

describe('Rounds', () => {
  it('starts a round’s ribbon at the muzzle and draws it each frame by its own id, as its kind', async () => {
    const { rounds, placed, followed } = await harness()
    rounds.fire(4, MUZZLE, AHEAD, 400)
    rounds.fire(4, MUZZLE, AHEAD, 400, WEAPON_BLASTER)
    expect(rounds.count).toBe(2)
    expect(followed.map((f) => f.at)).toEqual([[0, 2, 0], [0, 2, 0]])
    const [bullet, bolt] = followed.map((f) => f.id) as [number, number]
    expect(bullet).toBeLessThan(0)
    expect(bolt).not.toBe(bullet)
    // A fifth of a second out, short of the wall round the world 100 m off.
    rounds.update(0.2)
    expect(placed.map((p) => [p.id, p.kind])).toEqual([[bullet, PROJECTILE_BULLET], [bolt, BOLT]])
    expect(placed[0]!.at[2]).toBeCloseTo(-BULLET_SPEED / 5, 2)
    expect(placed[0]!.velocity[2]).toBeCloseTo(-BULLET_SPEED, 2)
    expect(followed.slice(2).map((f) => [f.id, f.kind])).toEqual([[bullet, PROJECTILE_BULLET], [bolt, BOLT]])
  })

  it('ends a round fired into the floor there with one spark of its kind', async () => {
    const { rounds, ended, removed, sparks, followed } = await harness()
    rounds.fire(4, MUZZLE, DOWN, 400, WEAPON_BLASTER)
    const id = followed[0]!.id
    rounds.update(0.005)
    expect(sparks).toEqual([])
    rounds.update(0.05)
    expect(rounds.count).toBe(0)
    expect(sparks).toHaveLength(1)
    expect(sparks[0]!.kind).toBe(BOLT)
    expect(sparks[0]!.at.y).toBeCloseTo(0, 1)
    expect(followed[followed.length - 1]!.at[1]).toBeCloseTo(0, 1)
    expect([ended, removed]).toEqual([[id], [id]])
    rounds.update(0.1)
    expect(sparks).toHaveLength(1)
  })

  it('ends an autocannon’s round fired into the floor there without a spark, its burst being the server’s', async () => {
    const { rounds, ended, sparks } = await harness()
    rounds.fire(4, MUZZLE, DOWN, 400, WEAPON_AUTOCANNON)
    rounds.update(0.05)
    expect(rounds.count).toBe(0)
    expect(ended).toHaveLength(1)
    expect(sparks).toEqual([])
  })

  it('ends a round at the end of its gun’s range without a spark', async () => {
    const { rounds, ended, sparks } = await harness()
    rounds.fire(4, MUZZLE, AHEAD, 28)
    rounds.update(1)
    expect(rounds.count).toBe(0)
    expect(ended).toHaveLength(1)
    expect(sparks).toEqual([])
  })

  it('cuts its vehicle’s round short where the server says it hit, and sparks it there on arrival', async () => {
    const { rounds, sparks } = await harness()
    rounds.fire(4, MUZZLE, AHEAD, 300)
    const at = { x: 0.3, y: 2, z: -40 }
    rounds.struck(9, at)
    expect(sparks).toEqual([{ at, kind: PROJECTILE_BULLET }])
    rounds.struck(4, at)
    expect(sparks).toHaveLength(1)
    rounds.update(1)
    expect(sparks).toHaveLength(2)
    expect(sparks[1]!.at.z).toBeCloseTo(-40, 1)
  })

  it('sparks a hit with no round on its way there at once, as the kind given, unless it does not spark', async () => {
    const { rounds, sparks } = await harness()
    rounds.struck(4, { x: 5, y: 5, z: 5 }, BOLT)
    rounds.struck(4, { x: -5, y: 5, z: 5 })
    rounds.struck(4, { x: 50, y: 5, z: 5 }, PROJECTILE_BULLET, false)
    expect(sparks.map((s) => s.kind)).toEqual([BOLT, PROJECTILE_BULLET])
  })

  it('ends every ribbon when cleared', async () => {
    const { rounds, ended, removed, followed } = await harness()
    rounds.fire(4, MUZZLE, AHEAD, 400)
    rounds.fire(5, MUZZLE, AHEAD, 400)
    rounds.clear()
    const ids = followed.map((f) => f.id)
    expect([ended, removed]).toEqual([ids, ids])
    expect(rounds.count).toBe(0)
    rounds.update(0.1)
    expect(ended).toHaveLength(2)
  })

  it('draws nothing before it is attached to the physics', async () => {
    const { rounds, followed, placed, sparks } = await harness(false)
    rounds.fire(4, MUZZLE, AHEAD, 400)
    rounds.update(0.1)
    expect([followed, placed, rounds.count]).toEqual([[], [], 0])
    rounds.struck(4, { x: 5, y: 5, z: 5 })
    expect(sparks).toHaveLength(1)
  })
})
