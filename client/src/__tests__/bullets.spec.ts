import { decode, encode } from '@msgpack/msgpack'
import { describe, expect, it } from 'vitest'
import { Vector3 } from '@ragnarok/engine'
import { Events, type EventWorld } from '@/events'
import { WEAPON_BULLET, type BulletSpawn, type ShotEvent } from '@/net/codec'
import { ITEM_AK5, ITEM_SNIPER, itemDef } from '@/sim/items'
import { othersView, snapshotBytes } from './snapshots'

// How the hand guns' rounds the WASM flies (`client_core::rounds`, tested in Rust) are drawn and heard
// by `Events`: what is told of each round leaving, flying, striking and going by, fed as snapshot bytes
// through the game's own `OthersView`.

/** Events drawn into stand-ins that record what is done, with soldier `drawn` holding a gun whose muzzle is at `muzzle`. */
function events(local: number | null = null, drawn?: { id: number; muzzle: Vector3 }) {
  const log: string[] = []
  const view = othersView()
  const avatar = drawn && { visible: true, position: new Vector3(), muzzle: () => drawn.muzzle.clone(), fire: () => log.push(`arm ${drawn.id}`) }
  const at = (p: readonly number[] | { x: number; y: number; z: number }) => ('x' in p ? [p.x, p.y, p.z] : p).map((c) => +c.toFixed(2)).join(',')
  const world = {
    rockets: { place: (id: number, _kind: number, p: readonly number[]) => log.push(`place ${id} ${at(p)}`), remove: (id: number) => log.push(`remove ${id}`) },
    trails: { follow: (_: string, id: number, _kind: number, x: number, y: number, z: number) => log.push(`ribbon ${id} ${at([x, y, z])}`), end() {} },
    avatars: { of: (id: number) => (id === drawn?.id ? avatar : undefined) },
    effects: {
      pelletStrike: (p: Vector3) => log.push(`strike ${at(p)}`),
      burst: (p: Vector3) => log.push(`burst ${at(p)}`),
      gunfire: (p: Vector3, d: Vector3) => log.push(`flash ${at(p)} along ${at(d)}`),
    },
    sounds: { gunshot: (p: number[], sound: string) => log.push(`bang ${sound} ${at(p)}`), impact() {}, crack: (p: number[]) => log.push(`crack ${at(p)}`) },
    fx: () => ({ groundAt: () => 0, surfaceAt: () => 0 }),
    scene: { camera: { position: { x: 0, y: 0, z: 50 } }, scene: { lights: { flash() {} } } },
    blips: { fired: (shooter: number) => log.push(`blip ${shooter}`) },
    surroundings: { watery: () => false },
    view: { chipped: (_x: number, _y: number, _z: number, damage: number) => log.push(`chip ${damage}`), glassStruck: () => false },
    others: () => view,
    localId: () => local,
  } as unknown as EventWorld
  const e = new Events(world)
  /** Snapshot `tick` with `bullets` and `shots`, as the game takes it. */
  const receive = (tick: number, bullets: BulletSpawn[], shots: ShotEvent[] = []) => {
    const news = view.receive(snapshotBytes(tick, new Map(), { bullets, shots }), local)!
    e.receive(news.tick, news.shots, news.bullets)
    return news
  }
  return { log, events: e, view, receive }
}

/** A rifle round fired level along -z from 1.5 m up at 300 m/s, on tick 100. */
const spawn: BulletSpawn = { id: 4, shooter: 3, item: ITEM_AK5, x: 0, y: 1.5, z: 0, vx: 0, vy: 0, vz: -300, tick: 100, reach: 0 }
/** Round `id`'s end `z` metres along its line. */
const end = (id: number, z: number): ShotEvent => ({ shooter: id, weapon: WEAPON_BULLET, x: 0, y: 1.5, z, yaw: 0, dip: 1 })

describe('the hand guns’ rounds', () => {
  it('start once though each is sent twice, and end where the server says they struck when they get there', () => {
    const { log, events: e, receive } = events()
    receive(100, [spawn])
    expect(receive(102, [spawn], [end(4, -20)]).shots, 'its end is the WASM’s, not a shot to play').toEqual([])
    e.drawBullets(101)
    e.play(102)
    e.drawBullets(103)
    // 20 m at 300 m/s is 4 ticks: drawn at 101 and 103, there by 104.5.
    e.drawBullets(104.5)
    e.drawBullets(106)
    expect(log).toEqual(['blip 3', 'bang rifle 0,1.5,0', 'place 4 0,1.5,-5', 'ribbon 4 0,1.5,-5', 'place 4 0,1.49,-15', 'ribbon 4 0,1.49,-15', 'remove 4', 'strike 0,1.5,-20'])
  })

  it('leave the muzzle their shooter is drawn with, armed, flashed and heard once, the ribbon growing out of the barrel', () => {
    const { log, events: e, receive } = events(null, { id: 3, muzzle: new Vector3(0.5, 1.5, 0) })
    receive(100, [spawn], [end(4, -25)])
    e.drawBullets(100)
    e.drawBullets(100.5)
    expect(log).toEqual([
      'blip 3', 'arm 3', 'flash 0.5,1.5,0 along 0,0,-1', 'ribbon 4 0.5,1.5,0', 'bang rifle 0.5,1.5,0',
      'place 4 0.5,1.5,0', 'ribbon 4 0.5,1.5,0',
      // 2.5 m on, a tenth of the way to where it strikes, on the straight line from the muzzle to there.
      'place 4 0.45,1.5,-2.5', 'ribbon 4 0.45,1.5,-2.5',
    ])
  })

  it('strike with a sniper’s burst for a sniper’s round, and chip the wall only for the local player’s own', () => {
    const { log, events: e, receive } = events(3)
    receive(100, [{ ...spawn, item: ITEM_SNIPER }, { ...spawn, id: 5, shooter: 8 }], [end(4, -9), end(5, -12)])
    e.drawBullets(100)
    log.length = 0
    e.drawBullets(103)
    expect(log).toEqual(['remove 4', 'burst 0,1.5,-9', `chip ${itemDef(ITEM_SNIPER)!.damage}`, 'remove 5', 'strike 0,1.5,-12'])
  })

  it('play the end of a round never flown as a shot, at its tick', () => {
    const { log, events: e, receive } = events()
    expect(receive(102, [], [end(99, -30)]).shots).toEqual([end(99, -30)])
    e.play(101)
    expect(log).toEqual([])
    e.play(102)
    expect(log).toEqual(['strike 0,1.5,-30'])
  })

  it('crack by the listener when someone else’s goes by close', () => {
    const { log, events: e, receive } = events()
    // Along +x, 2 m in front of the listener's head, 50 m behind where the others are fired.
    receive(100, [{ ...spawn, x: -3, y: 0, z: 48, vx: 300, vz: 0 }])
    e.drawBullets(100)
    e.drawBullets(101)
    e.drawBullets(102)
    expect(log.filter((line) => line.startsWith('crack'))).toEqual(['crack 0,0,48'])
  })

  it('are told of from a snapshot dropped on a baseline not held, and marked on the map', () => {
    const { log, events: e, view } = events()
    const raw = decode(snapshotBytes(100, new Map(), { bullets: [spawn] })) as unknown[]
    raw[2] = 98
    const news = view.receive(encode(raw), 1)!
    expect(news.rebuilt).toBe(false)
    expect(news.bullets).toEqual([spawn])
    e.receive(news.tick, news.shots, news.bullets)
    e.drawBullets(101)
    expect(log).toEqual(['blip 3', 'bang rifle 0,1.5,0', 'place 4 0,1.5,-5', 'ribbon 4 0,1.5,-5'])
  })
})
