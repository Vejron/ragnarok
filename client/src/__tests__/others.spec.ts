import { decode, encode } from '@msgpack/msgpack'
import { describe, expect, it } from 'vitest'
import { Presenters, type Frame, type Presenter } from '@/entities/presenter'
import type { Entity } from '@/entities/units'
import { FLAG_CROWING, FLAG_DEAD, FLAG_GROUNDED, KIND_ROOSTER, TURRET_STOWED } from '@/net/codec'
import { SCHEMA, type Components } from '@/net/components.generated'
import messages from './messages.fixture.json'
import fixture from './scene.fixture.json'
import { othersView, SceneFeed, snapshotBytes } from './snapshots'

// How the WASM's numbers are read into what the game and its presenters use (`OthersView`). What the
// WASM makes of a snapshot, converted, kept and blended, is tested in Rust (`client_core::entities`);
// these check that the numbers read back as the objects they stand for.

/** A soldier at `x` metres facing `yaw` radians, as the wire has it. */
const person = (x: number, yaw = 0): Components => ({
  kind: { kind: 0 }, place: { x: Math.round(x * 100), y: 100, z: 0 }, heading: { yaw: Math.round(yaw * 1000) }, flags: { flags: 1, stance: 0, held: 0 },
})
const scene = (entries: [number, Components][]) => new Map(entries)

/** The fixture's snapshot (`messages.fixture.json`), on no baseline, so it is rebuilt from nothing. */
function fixtureSnapshot(): Uint8Array {
  const raw = decode(new Uint8Array(messages.snapshot)) as unknown[]
  raw[2] = 0
  return encode(raw)
}

describe('a snapshot read from the WASM', () => {
  it('drops one on a baseline not held, saying what it acknowledges and the rounds new in it', () => {
    const view = othersView()
    // Its round is new, and is flown all the same; its shots are lost with it.
    expect(view.receive(new Uint8Array(messages.snapshot), 1)).toEqual({
      tick: 1234, ack: 42, ride: 9, rebuilt: false, latest: false, own: null, shots: [], vehicles: [],
      bullets: [{ id: 77, shooter: 7, item: 2, x: 1.2, y: 1.65, z: -30, vx: 15, vy: -0.2, vz: -270, tick: 1233, reach: 400 }],
    })
    expect(view.baseline).toBe(0)
  })

  it('gives its shots and bullets, the player’s own entity and the vehicles in the game’s units', () => {
    const view = othersView()
    const news = view.receive(fixtureSnapshot(), 1)!
    expect(news).toMatchObject({ tick: 1234, ack: 42, ride: 9, rebuilt: true, latest: true })
    expect(view.baseline).toBe(1234)
    expect(news.shots).toEqual([
      { shooter: 7, weapon: 0, x: 15, y: 1.6, z: -42, yaw: 0.785, dip: 0.2 },
      { shooter: 1, weapon: 0, x: -0.2, y: 0.9, z: 310, yaw: 0, dip: 1 },
    ])
    expect(news.bullets).toEqual([{ id: 77, shooter: 7, item: 2, x: 1.2, y: 1.65, z: -30, vx: 15, vy: -0.2, vz: -270, tick: 1233, reach: 400 }])
    // The receiver, sent as differences, which on no baseline are the values themselves; with what only they are told.
    expect(news.own).toMatchObject({
      place: { x: 0.25, y: 0, z: 0 }, heading: { yaw: -0.12 }, motion: { vy: 6.5 },
      vitals: { hp: 73, progress: 128 / 255, parts: [50, 40, 40, 0, 40], breath: 1 },
      hotbar: { slots: [{ item: 2, count: 1, ammo: 17 }, { item: 0, count: 0, ammo: 0 }, { item: 3, count: 2, ammo: 0 }, { item: 0, count: 0, ammo: 0 }, { item: 0, count: 0, ammo: 0 }] },
    })
    // The tank the receiver drives, whole, with its motion; nobody is in its driver's seat.
    expect(news.vehicles).toHaveLength(1)
    const [tank] = news.vehicles
    expect(tank).toMatchObject({ id: 10, driven: false, velocity: [0, 0] })
    expect(tank!.entity).toMatchObject({
      place: { x: 3, y: 0.9, z: -20 }, steer: { steer: 32 / 127, throttle: -64 / 127, slip: 64 / 127 },
      turret: { yaw: -0.7, pitch: 0.25, shots: 3, range: 123.4, heat: 0, flags: TURRET_STOWED }, health: { hp: 250 }, kind: { kind: 2 },
      drive: { vx: 1.2, vy: -0.05, vz: -25, wx: 0.03, wy: -0.4, wz: 0.015, steer: 0.25, spin: -0.6 },
    })
    expect(tank!.entity.orientation!.qy).toBeCloseTo(700 / 32767, 9)
    expect(tank!.entity.orientation!.qw).toBeCloseTo(Math.sqrt(1 - (700 / 32767) ** 2), 9)
  })

  it('says which vehicles have a driver and how fast each went between its two newest snapshots', () => {
    const view = othersView()
    const car = (x: number): Components => ({ kind: { kind: 1 }, place: { x, y: 70, z: 0 }, orientation: { qx: 0, qy: 0, qz: 0 } })
    const driver: Components = { kind: { kind: 0 }, seated: { vehicle: 4, seat: 0, step: 0 } }
    view.receive(snapshotBytes(10, scene([[4, car(0)], [5, car(0)], [8, driver]])), 8)
    const news = view.receive(snapshotBytes(12, scene([[4, car(200)], [5, car(0)], [8, driver]])), 8)!
    expect(news.vehicles.map(({ id, driven, velocity }) => ({ id, driven, velocity }))).toEqual([{ id: 4, driven: true, velocity: [60, 0] }, { id: 5, driven: false, velocity: [0, 0] }])
    expect(news.own).toMatchObject({ seated: { vehicle: 4, seat: 0 } })
  })

  it('is nothing for a malformed one', () => {
    const view = othersView()
    expect(view.receive(new Uint8Array([0x99, 0x01, 0xc1]), 1)).toBeNull()
    expect(view.receive(encode([1, 5, 0, 0, 0, [[9, 1, 10, 20]], [], [], []]), 1)).toBeNull()
  })
})

describe('everyone else sampled from the WASM', () => {
  const wire = new Map(fixture.scene as [number, Components][])
  const sampled = (() => {
    const view = othersView()
    view.receive(new Uint8Array(fixture.snapshot), null)
    return view.sampleAll(10)
  })()
  const game = (id: number) => sampled.get(id)!.entity

  it('carries every family of the fixture scene, in the game’s units', () => {
    expect([...sampled.keys()].sort((a, b) => a - b)).toEqual([...wire.keys()].sort((a, b) => a - b))
    expect(game(1)).toMatchObject({ kind: { kind: 0 }, motion: { knock_x: 1.5 }, flags: { stance: 1 } })
    expect(game(2)).toMatchObject({ kind: { kind: KIND_ROOSTER }, flags: { flags: FLAG_GROUNDED | FLAG_CROWING } })
    expect(game(5).turret!.flags & TURRET_STOWED).toBe(TURRET_STOWED)
    expect(game(6)).toMatchObject({ arms: { bombs: 4 } })
    expect(game(12)).toMatchObject({ seated: { vehicle: 6, seat: 1, step: 0 }, look: { pitch: -0.04 } })
    expect(game(13)).toMatchObject({ seated: { vehicle: 7, seat: 0, step: 0 }, place: { x: 0.4 } })
    expect(game(8).health!.hp).toBe(0)
    expect(game(9)).toMatchObject({ projectile: { kind: 0 }, place: { x: 0.01, y: 20, z: 0.03 }, velocity: { vx: -40, vy: 0.5, vz: 0 } })
    expect(game(10)).toMatchObject({ pickup: { item: 7 }, place: { x: -0.05, y: 0.3, z: 0.05 } })
    expect(game(10).heading, 'a component it does not have').toBeUndefined()
  })

  it('reads an entity with every component, each field where the wire has it', () => {
    const all = game(70_000)
    const sent = wire.get(70_000)!
    // Every component is a property of every entity, so all of them share one shape.
    expect(Object.keys(all).sort()).toEqual(SCHEMA.map(({ name }) => name).sort())
    expect(Object.keys(game(10)).sort()).toEqual(SCHEMA.map(({ name }) => name).sort())
    for (const { name, fields } of SCHEMA) {
      const value = all[name as keyof Entity] as Record<string, unknown> | undefined
      expect(value, name).toBeDefined()
      for (const field of fields) expect(value![field.name], `${name}.${field.name}`).toBeDefined()
      // A component with no units reads as the wire has it.
      if (fields.every((field) => !field.unit && !field.struct?.some((member) => member.unit))) expect(value, name).toEqual(sent[name])
    }
    expect(all).toMatchObject({
      place: { x: -123.45, y: 6.78, z: 900 }, heading: { yaw: -3.141 }, steer: { steer: -1, throttle: 90 / 127 }, turret: { range: 6553.5, heat: 200 / 255 },
      seated: { vehicle: 70_000, seat: 2 }, look: { pitch: -1.57 }, gripped: { ape: 9, left: 255, right: 1, anchor: 1 },
      reach: { lx: -3, ly: 12, lz: -327.68, rx: 327.67 }, titan: { head_yaw: -0.7, weight: 64 / 255, step: 142 },
    })
    expect(all.orientation!.qx).toBeCloseTo(-1, 9)
    expect(all.orientation!.qw).toBe(0)
  })

  it('keeps one object for an entity drawn as the same snapshot, and makes a blend afresh', () => {
    const feed = new SceneFeed()
    feed.push(10, scene([[7, person(0)], [8, person(5)]]))
    feed.push(12, scene([[7, person(2)], [8, person(5)]]))
    const at = (tick: number) => {
      const out = feed.sampleAll(tick)
      return { walker: { ...out.get(7)! }, stander: { ...out.get(8)! } }
    }
    const first = at(11)
    expect(first.walker.entity.place!.x).toBeCloseTo(1)
    expect(first.walker.velocity).toEqual([60, 0])
    const second = at(11.5)
    expect(second.walker.entity.place!.x).toBeCloseTo(1.5)
    expect(second.walker.entity, 'a blend is made afresh').not.toBe(first.walker.entity)
    expect(second.stander.entity, 'unchanged, it is the object it was').toBe(first.stander.entity)
    expect(second.stander.velocity).toEqual([0, 0])
    const past = at(20)
    expect(past.walker.entity.place!.x).toBe(2)
    expect(past.walker.velocity, 'still outside the snapshots').toEqual([0, 0])
    expect(at(21).walker.entity, 'held as the newest snapshot').toBe(past.walker.entity)
  })

  it('hands out again what did not move of a blend, and makes afresh what did', () => {
    const feed = new SceneFeed()
    const walker = (x: number, hp: number): Components => ({ ...person(x), health: { hp }, hotbar: { slots: [2, 0, 3, 0, 0].map((item) => ({ item, count: 1, ammo: 0 })) } })
    feed.push(10, scene([[7, walker(0, 50)]]))
    feed.push(12, scene([[7, walker(2, 50)]]))
    feed.push(14, scene([[7, walker(4, 40)]]))
    const at = (tick: number) => feed.sampleAll(tick).get(7)!.entity
    const whole = at(10)
    const blend = at(10.5)
    expect(blend, 'a blend is made afresh').not.toBe(whole)
    expect(blend.place!.x).toBeCloseTo(0.5)
    expect(blend.place, 'what moved is made afresh').not.toBe(whole.place)
    expect(blend.kind).toBe(whole.kind)
    expect(blend.health).toBe(whole.health)
    expect(blend.hotbar).toBe(whole.hotbar)
    // On past the second snapshot, what did not change is still the object it was.
    expect(at(11.5).hotbar).toBe(whole.hotbar)
    expect(at(12.5).health).toBe(whole.health)
    // Between the second and the third the health changed: past the middle it is the third's, read afresh.
    const hurt = at(13.5)
    expect(hurt.health).toEqual({ hp: 40 })
    expect(at(13.75).health).toBe(hurt.health)
    expect(at(13.75).place!.x).toBeCloseTo(3.75)
  })

  it('forgets a player who left at once, and everything on a new connection', () => {
    const feed = new SceneFeed()
    feed.push(10, scene([[7, person(0)], [8, person(5)]]))
    expect([...feed.sampleAll(10).keys()]).toEqual([7, 8])
    feed.view.remove(8)
    expect([...feed.sampleAll(10).keys()]).toEqual([7])
    feed.view.clear()
    expect(feed.view.baseline).toBe(0)
    expect(feed.sampleAll(10).size).toBe(0)
    // A new session's ticks start over.
    feed.push(2, scene([[7, person(0)]]))
    expect([...feed.sampleAll(2).keys()]).toEqual([7])
  })

  it('reads a dead soldier’s flags as they are', () => {
    const feed = new SceneFeed()
    feed.push(10, scene([[3, { ...person(0), flags: { flags: FLAG_GROUNDED | FLAG_DEAD, stance: 0, held: 0 } }]]))
    expect(feed.sampleAll(10).get(3)!.entity.flags).toEqual({ flags: FLAG_GROUNDED | FLAG_DEAD, stance: 0, held: 0 })
  })
})

/** Records what it is told. */
class Recorder implements Presenter<Frame> {
  readonly log: string[] = []
  constructor(private readonly want: (e: Entity) => boolean) {}
  wants(e: Entity) {
    return this.want(e)
  }
  update(id: number) {
    this.log.push(`update ${id}`)
  }
  remove(id: number) {
    this.log.push(`remove ${id}`)
  }
}

describe('Presenters', () => {
  const frame = (tick: number): Frame => ({ tick, dt: 1 / 60, now: 0, localId: null })

  it('draw what each is for, and let go once when it goes or stops being what they are for', () => {
    const store = new SceneFeed()
    const presenters = new Presenters<Frame>()
    const standing = presenters.add(new Recorder((e) => e.flags!.flags === 1))
    const everyone = presenters.add(new Recorder(() => true))
    store.push(10, scene([[7, person(0)], [8, person(1)]]))
    presenters.run(store.sampleAll(10), frame(10))
    // 8 falls over, and 7 goes out of range.
    store.push(12, scene([[8, { ...person(1), flags: { flags: 0, stance: 0, held: 0 } }]]))
    presenters.run(store.sampleAll(12), frame(12))
    presenters.run(store.sampleAll(13), frame(13))
    expect(standing.log).toEqual(['update 7', 'update 8', 'remove 8', 'remove 7'])
    expect(everyone.log).toEqual(['update 7', 'update 8', 'update 8', 'remove 7', 'update 8'])
    presenters.clear()
    expect(everyone.log[everyone.log.length - 1]).toBe('remove 8')
  })
})
