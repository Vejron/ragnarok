import { describe, expect, it } from 'vitest'
import { Presenters, type Frame } from '@/entities/presenter'
import { Pickups } from '@/entities/presenters/pickups'
import { Soldiers } from '@/entities/presenters/people'
import { Ghosts } from '@/entities/presenters/ghosts'
import { GHOST_BLOCK_ENEMY, GHOST_FORM_TICKS, STANCE_DOWN, STANCE_FORM, STANCE_GHOST, STANCE_SWIM, TICK_MS } from '@/sim/consts'
import { Projectiles, type ProjectileWorld } from '@/entities/presenters/projectiles'
import { PROJECTILE_SMOKE } from '@/net/codec'
import { SceneFeed } from './snapshots'
import type { Components } from '@/net/components.generated'
import { FLAG_DEAD, FLAG_GROUNDED, GRIP_NONE, KIND_APE, KIND_CIVILIAN, KIND_COMMANDER, KIND_MEDIC, KIND_OFFICER, LIMB_ARM_R, LIMB_LEGS, PART_HEAD, PART_TORSO } from '@/net/codec'

const frame = (tick: number): Frame => ({ tick, dt: 1 / 60, now: tick * 16, localId: null })
const rocket = (x: number): Components => ({ projectile: { kind: 1 }, place: { x: x * 100, y: 500, z: 0 }, velocity: { vx: 3000, vy: 0, vz: 0 } })
const item = (x: number): Components => ({ pickup: { item: 3 }, place: { x: x * 100, y: 50, z: 0 } })

/** Stands in for what the projectiles draw into, and records what they are told. */
function projectileWorld() {
  const log: string[] = []
  /** What was heard: launches and the projectiles in flight. */
  const heard: string[] = []
  const world = {
    sounds: {
      launch: (_at: unknown, what: string) => heard.push(`launch ${what}`),
      projectile: (id: number) => heard.push(`flight ${id}`),
    },
    models: { place: (id: number, _kind: number, [x]: readonly number[]) => log.push(`place ${id} ${x}`), remove: (id: number) => log.push(`remove ${id}`) },
    trails: { follow: (_: string, id: number) => log.push(`trail ${id}`), end: (_: string, id: number) => log.push(`end trail ${id}`) },
    glow: { spawn: () => {} },
    screens: { smoke: (id: number) => log.push(`smoke ${id}`), end: (id: number) => log.push(`end smoke ${id}`) },
    lights: { hold: () => {} },
    fx: () => ({ halo: { spawn: () => {} } }),
    blips: { fired: (shooter: number, x: number) => log.push(`fired ${shooter} ${x}`) },
    carry: (_id: number, x: number, y: number, z: number) => [x, y, z],
    gone: () => {},
  } as unknown as ProjectileWorld
  return { log, heard, world }
}

describe('the projectile presenter', () => {
  it('hears a new one leave once, reports it in flight each frame, and no longer once it ends', () => {
    const store = new SceneFeed()
    const presenters = new Presenters<Frame>()
    const { heard, world } = projectileWorld()
    presenters.add(new Projectiles(world))
    store.push(10, new Map([[9, rocket(0)]]))
    store.push(12, new Map([[9, rocket(2)]]))
    store.push(14, new Map())
    for (const tick of [10, 11, 12]) presenters.run(store.sampleAll(tick), frame(tick))
    // Kind 1 is a grenade: thrown, then reported (silent, as `client_core::audible` has it) in flight, then gone.
    expect(heard.filter((h) => h.startsWith('launch'))).toEqual(['launch grenade'])
    const flying = heard.filter((h) => h.startsWith('flight')).length
    expect(flying).toBeGreaterThanOrEqual(2)
    presenters.run(store.sampleAll(15), frame(15))
    expect(heard.filter((h) => h.startsWith('flight')).length).toBe(flying)
  })

  it('keeps a smoke canister\'s cloud stocked each frame it is listed, and leaves it to thin once it is gone', () => {
    const store = new SceneFeed()
    const presenters = new Presenters<Frame>()
    const { log, world } = projectileWorld()
    presenters.add(new Projectiles(world))
    const canister: Components = { projectile: { kind: PROJECTILE_SMOKE }, place: { x: 100, y: 0, z: 0 }, velocity: { vx: 0, vy: 0, vz: 0 } }
    store.push(10, new Map([[9, canister]]))
    store.push(12, new Map([[9, canister]]))
    store.push(14, new Map())
    for (const tick of [11, 12, 14]) presenters.run(store.sampleAll(tick), frame(tick))
    expect(log.filter((line) => line.includes('smoke'))).toEqual(['smoke 9', 'smoke 9', 'end smoke 9'])
  })

  it('draws a shell in flight, marks it on the map once, and ends it where the picture reaches its end', () => {
    const store = new SceneFeed()
    const presenters = new Presenters<Frame>()
    const { log, world } = projectileWorld()
    presenters.add(new Projectiles(world))
    store.push(10, new Map([[9, rocket(0)]]))
    store.push(12, new Map([[9, rocket(2)]]))
    store.push(14, new Map())
    for (const tick of [11, 12, 13.9, 14]) presenters.run(store.sampleAll(tick), frame(tick))
    expect(log).toEqual([
      'fired 0 1', 'place 9 1', 'trail 9',
      'place 9 2', 'trail 9',
      'place 9 2', 'trail 9',
      'remove 9', 'end trail 9', 'end smoke 9',
    ])
  })
})

describe('the item presenter', () => {
  it('draws what lies about this frame, and lists it for the prompt', () => {
    const store = new SceneFeed()
    const presenters = new Presenters<Frame>()
    const drawn: number[][] = []
    const models = { set: (items: { id: number }[]) => drawn.push(items.map((i) => i.id)), update: () => {} }
    const lying = presenters.add(new Pickups(models as never))
    store.push(10, new Map([[4, item(1)], [5, item(2)], [6, rocket(0)]]))
    presenters.run(store.sampleAll(10), frame(10))
    expect(lying.lying).toEqual([{ id: 4, item: 3, x: 1, y: 0.5, z: 0 }, { id: 5, item: 3, x: 2, y: 0.5, z: 0 }])
    // Picked up: gone once the picture gets to the snapshot without it.
    store.push(12, new Map([[5, item(2)]]))
    presenters.run(store.sampleAll(12), frame(12))
    expect(drawn).toEqual([[4, 5], [5]])
  })
})

describe('the soldiers presenter', () => {
  /** Stands in for a soldier: records what it was last told. */
  const body = () => ({ dead: false, held: 0, pose: [] as unknown[], update(...args: unknown[]) { this.pose = args }, takeSteps: () => [], reloadOn() {}, takeHandling: () => [] })

  it('draws everyone else on foot as their flags say, and not the local player', () => {
    const bodies = new Map<number, ReturnType<typeof body>>()
    const avatars = { draw: (id: number) => bodies.get(id) ?? bodies.set(id, body()).get(id)! }
    const shadows: number[][] = []
    const presenters = new Presenters<Frame>()
    const soldiers = presenters.add(new Soldiers({ apes: { draw: () => null } as never, avatars: avatars as never, blobFoot: (x, y, z) => shadows.push([x, y, z]), rewave: () => 0, current: () => [0, 0], wade: () => {}, skiRun: () => {}, headlamp: () => {}, footfall: () => {}, handling: () => {}, zombie: () => {} }))
    const store = new SceneFeed()
    // Flags: grounded | crouching | holding item 2; lying down. And a dead one, and the local player.
    const crouched: Components = { kind: { kind: 0 }, place: { x: 100, y: 90, z: 0 }, heading: { yaw: 500 }, flags: { flags: 1 | 4, stance: 1, held: 2 }, motion: { vy: 0, knock_x: 900, knock_z: 0 } }
    const dead: Components = { ...crouched, place: { x: 300, y: 90, z: 0 }, flags: { flags: 2, stance: 0, held: 0 } }
    store.push(10, new Map([[3, crouched], [4, dead], [5, crouched], [6, { ...crouched, kind: { kind: 5 } }]]))
    presenters.run(store.sampleAll(10), { ...frame(10), localId: 5 })
    expect(soldiers.inView).toEqual([3, 4])
    expect(soldiers.nearby).toEqual([{ id: 3, x: 1, y: 0.9, z: 0 }, { id: 4, x: 3, y: 0.9, z: 0 }])
    expect(bodies.get(3)).toMatchObject({ dead: false, held: 2 })
    // Position, yaw, velocity, grounded, dt, pitch, crouching, sliding (knocked faster than a slide), prone, chute, vertical speed.
    expect(bodies.get(3)!.pose).toEqual([[1, 0.9, 0], 0.5, 0, 0, true, 1 / 60, 0, true, true, true, false, 0])
    expect(bodies.get(4)!.dead).toBe(true)
    expect(shadows).toEqual([[1, 0.9, 0]])
  })

  it('tells one killed while knocked down that it lies on its standing capsule, and one with no legs that it lies prone', () => {
    const bodies = new Map<number, ReturnType<typeof body>>()
    const avatars = { draw: (id: number) => bodies.get(id) ?? bodies.set(id, body()).get(id)! }
    const presenters = new Presenters<Frame>()
    presenters.add(new Soldiers({ apes: { draw: () => null } as never, avatars: avatars as never, blobFoot: () => {}, rewave: () => 0, current: () => [0, 0], wade: () => {}, skiRun: () => {}, headlamp: () => {}, footfall: () => {}, handling: () => {}, zombie: () => {} }))
    const down = (flags: number, lost: number): Components => ({ kind: { kind: 0 }, place: { x: 0, y: 90, z: 0 }, heading: { yaw: 0 }, flags: { flags, stance: STANCE_DOWN, held: 0 }, motion: { vy: 0, knock_x: 0, knock_z: 0 }, limbs: { lost } })
    const store = new SceneFeed()
    store.push(10, new Map([[3, down(FLAG_DEAD, 0)], [4, down(FLAG_DEAD, LIMB_LEGS)], [5, down(0, 0)]]))
    presenters.run(store.sampleAll(10), frame(10))
    const prone = (id: number) => bodies.get(id)!.pose[9]
    expect(prone(3)).toBe(false)
    expect(prone(4)).toBe(true)
    // Alive and knocked down, its ragdoll has it, and the gait is told it lies as before.
    expect(prone(5)).toBe(true)
  })

  it('gives someone who plays from a headset to the apes, with its hands, and not to the soldiers', () => {
    const soldiers: number[] = []
    const told: unknown[][] = []
    const ape = { dead: false, held: 0, update: (...args: unknown[]) => told.push(args) }
    const presenters = new Presenters<Frame>()
    presenters.add(new Soldiers({ apes: { draw: () => ape } as never, avatars: { draw: (id: number) => soldiers.push(id) } as never, blobFoot: () => {}, rewave: () => 0, current: () => [0, 0], wade: () => {}, skiRun: () => {}, headlamp: () => {}, footfall: () => {}, handling: () => {}, zombie: () => {} }))
    const store = new SceneFeed()
    // On its hands, the left one on something; grounded, a rifle in its slot.
    const onHands: Components = { kind: { kind: 61 }, place: { x: 100, y: 65, z: 0 }, heading: { yaw: 500 }, look: { pitch: 100 }, flags: { flags: 1, stance: 0, held: 2 }, reach: { lx: -30, ly: -55, lz: -45, rx: 30, ry: 20, rz: -40, flags: 1 } }
    store.push(10, new Map([[3, onHands]]))
    presenters.run(store.sampleAll(10), frame(10))
    expect(soldiers).toEqual([])
    expect(ape).toMatchObject({ dead: false, held: 2 })
    // Place, yaw, pitch, hands in metres, grounded, under a canopy, dt.
    expect(told).toEqual([[[1, 0.65, 0], 0.5, 0.1, { lx: -0.3, ly: -0.55, lz: -0.45, rx: 0.3, ry: 0.2, rz: -0.4, flags: 1 }, true, false, 1 / 60]])
  })
})

describe('a driver of the traffic', () => {
  it('drawn as a civilian is remembered as one, and a soldier is not', () => {
    const presenters = new Presenters<Frame>()
    const soldiers = presenters.add(new Soldiers({ apes: { draw: () => null } as never, avatars: { draw: () => ({ update() {}, takeSteps: () => [], reloadOn() {}, takeHandling: () => [] }) } as never, blobFoot: () => {}, rewave: () => 0, current: () => [0, 0], wade: () => {}, skiRun: () => {}, headlamp: () => {}, footfall: () => {}, handling: () => {}, zombie: () => {} }))
    const person = (kind: number): Components => ({ kind: { kind }, place: { x: 0, y: 90, z: 0 }, heading: { yaw: 0 }, flags: { flags: FLAG_GROUNDED, stance: 0, held: 0 } })
    const store = new SceneFeed()
    store.push(10, new Map([[3, person(KIND_CIVILIAN)], [4, person(0)]]))
    presenters.run(store.sampleAll(10), frame(10))
    expect([...soldiers.civilians]).toEqual([3])
  })

  it('has the company of a police officer and an ambulance medic, drawn on foot in their uniforms and remembered the same way', () => {
    const drawn: number[] = []
    const avatars = new Map<number, { look?: string }>()
    const avatar = (id: number) => {
      if (!avatars.has(id)) avatars.set(id, { update() {}, takeSteps: () => [], reloadOn() {}, takeHandling: () => [] } as { look?: string })
      return avatars.get(id)!
    }
    const presenters = new Presenters<Frame>()
    const soldiers = presenters.add(new Soldiers({ apes: { draw: () => null } as never, avatars: { draw: (id: number) => (drawn.push(id), avatar(id)) } as never, blobFoot: () => {}, rewave: () => 0, current: () => [0, 0], wade: () => {}, skiRun: () => {}, headlamp: () => {}, footfall: () => {}, handling: () => {}, zombie: () => {} }))
    const person = (kind: number): Components => ({ kind: { kind }, place: { x: 0, y: 90, z: 0 }, heading: { yaw: 0 }, flags: { flags: FLAG_GROUNDED, stance: 0, held: 0 } })
    const store = new SceneFeed()
    store.push(10, new Map([[3, person(KIND_OFFICER)], [4, person(KIND_MEDIC)], [5, person(0)], [6, person(KIND_COMMANDER)]]))
    presenters.run(store.sampleAll(10), frame(10))
    expect(drawn).toEqual([3, 4, 5, 6])
    // An army's officer is one of the fighters: somebody's kill, and on the board.
    expect([...soldiers.civilians]).toEqual([3, 4])
    expect([3, 4, 5, 6].map((id) => avatars.get(id)!.look)).toEqual(['officer', 'medic', 'soldier', 'commander'])
  })
})

describe('a soldier in an ape’s hands', () => {
  it('hangs limp, and has what each hand holds drawn to that palm once the ape is drawn, stretched only by the hand it does not hang from', () => {
    const log: string[] = []
    const avatars = new Map<number, { limp?: boolean }>()
    const avatar = (id: number) => {
      if (!avatars.has(id)) avatars.set(id, { update: () => log.push(`pose ${id}`), takeSteps: () => [], reloadOn() {}, takeHandling: () => [], pull: (part: number, to: { x: number }, stretch: boolean) => log.push(`pull ${id} part ${part} to ${to.x} ${stretch ? 'stretched' : 'reaching'}`) } as { limp?: boolean })
      return avatars.get(id)!
    }
    // The ape's palms are wherever it is asked for them: 1 m to the left and 2 m to the right.
    const ape = { palm: (hand: number, out: { x: number }) => ((out.x = hand === 0 ? -1 : 2), out) }
    const apes = { draw: () => (log.push('ape'), { update() {} }), drawn: (id: number) => (id === 1 && log.includes('ape') ? ape : null) }
    const presenters = new Presenters<Frame>()
    presenters.add(new Soldiers({ apes: apes as never, avatars: { draw: avatar } as never, blobFoot: () => {}, rewave: () => 0, current: () => [0, 0], wade: () => {}, skiRun: () => {}, headlamp: () => {}, footfall: () => {}, handling: () => {}, zombie: () => {} }))
    const person = (kind: number, more: Components = {}): Components => ({ kind: { kind }, place: { x: 0, y: 90, z: 0 }, heading: { yaw: 0 }, flags: { flags: FLAG_GROUNDED, stance: 0, held: 0 }, ...more })
    const store = new SceneFeed()
    // The left hand has their right arm and the right their head; they hang from the left. Soldier 4 is in nobody's hands,
    // and soldier 5 in those of an ape that is not drawn.
    store.push(10, new Map([
      [3, person(0, { gripped: { ape: 1, left: LIMB_ARM_R, right: PART_HEAD, anchor: 0 } })],
      [4, person(0)],
      [5, person(0, { gripped: { ape: 9, left: GRIP_NONE, right: PART_TORSO, anchor: 1 } })],
      [1, person(KIND_APE)],
    ]))
    presenters.run(store.sampleAll(10), frame(10))
    // Everyone is drawn in the order of their ids, the ape first here.
    expect(log).toEqual(['ape', 'pose 3', 'pose 4', 'pose 5', `pull 3 part ${LIMB_ARM_R} to -1 reaching`, `pull 3 part ${PART_HEAD} to 2 stretched`])
    expect([3, 4, 5].map((id) => avatars.get(id)!.limp)).toEqual([true, false, true])
    // Let go of, they are their own again.
    store.push(11, new Map([[3, person(0)], [1, person(KIND_APE)]]))
    log.length = 0
    presenters.run(store.sampleAll(11), frame(11))
    expect(log).toEqual(['ape', 'pose 3'])
    expect(avatars.get(3)!.limp).toBe(false)
  })
})

describe('a swimmer in a current', () => {
  it('strokes, and stirs the water, as fast as they go through it, not as fast as it carries them', () => {
    const poses = new Map<number, unknown[]>()
    const avatars = { draw: (id: number) => ({ update(...args: unknown[]) { poses.set(id, args) }, takeSteps: () => [], reloadOn() {}, takeHandling: () => [] }) }
    const wakes = new Map<number, number>()
    const presenters = new Presenters<Frame>()
    presenters.add(new Soldiers({ apes: { draw: () => null } as never, avatars: avatars as never, blobFoot: () => {}, rewave: () => 0, current: () => [2, 0.5], wade: (id, _x, _y, _z, speed) => wakes.set(id, speed), skiRun: () => {}, headlamp: () => {}, footfall: () => {}, handling: () => {}, zombie: () => {} }))
    // The same move east, once swimming in the river and once walking on its bank.
    const at = (x: number, stance: number): Components => ({ kind: { kind: 0 }, place: { x, y: 0, z: 0 }, heading: { yaw: 0 }, flags: { flags: 0, stance, held: 0 }, motion: { vy: 0, knock_x: 0, knock_z: 0 } })
    const store = new SceneFeed()
    store.push(10, new Map([[3, at(0, STANCE_SWIM)], [4, at(0, 0)]]))
    store.push(16, new Map([[3, at(50, STANCE_SWIM)], [4, at(50, 0)]]))
    presenters.run(store.sampleAll(13), frame(13))
    const [walkX, walkZ] = poses.get(4)!.slice(2, 4) as number[]
    const [swimX, swimZ] = poses.get(3)!.slice(2, 4) as number[]
    expect(walkX).toBeGreaterThan(1)
    expect(swimX).toBeCloseTo(walkX! - 2)
    expect(swimZ).toBeCloseTo(walkZ! - 0.5)
    expect(wakes.get(3)).toBeCloseTo(Math.hypot(swimX!, swimZ!))
  })
})

describe('the ghosts presenter', () => {
  it('draws a ghost as a cloud and not as a soldier, the local one from its prediction, and one taking shape as a swirl', () => {
    const log: string[] = []
    const presenters = new Presenters<Frame>()
    const soldiers = presenters.add(new Soldiers({ apes: { draw: () => null } as never, avatars: { draw: () => ({ update() {}, reloadOn() {}, takeHandling: () => [] }) } as never, blobFoot: () => {}, rewave: () => 0, current: () => [0, 0], wade: () => {}, skiRun: () => {}, headlamp: () => {}, footfall: () => {}, handling: () => {}, zombie: () => {} }))
    presenters.add(new Ghosts({
      draw: {
        flying: ([x], _velocity, _yaw, own, blocked) => log.push(`fly ${x} ${own ? 'own' : 'other'}${blocked ? ' blocked' : ''}`),
        forming: ([x], done) => log.push(`form ${x} ${done.toFixed(2)}`),
      },
      own: () => ({ at: [9, 2, 0], velocity: [0, 0, 0], yaw: 0 }),
      ownBlock: () => GHOST_BLOCK_ENEMY,
    }))
    const ghost = (x: number, stance: number): Components => ({ kind: { kind: 0 }, place: { x: x * 100, y: 300, z: 0 }, heading: { yaw: 0 }, flags: { flags: 2, stance, held: 0 }, motion: { vy: 0, knock_x: 0, knock_z: 0 } })
    const store = new SceneFeed()
    store.push(10, new Map([[3, ghost(1, STANCE_GHOST)], [4, ghost(2, STANCE_FORM)], [5, ghost(3, STANCE_GHOST)]]))
    presenters.run(store.sampleAll(10), { ...frame(10), localId: 5, now: 1000 })
    expect(soldiers.inView).toEqual([])
    presenters.run(store.sampleAll(10), { ...frame(10), localId: 5, now: 1000 + (GHOST_FORM_TICKS * TICK_MS) / 2 })
    expect(log).toEqual(['fly 1 other', 'form 2 0.00', 'fly 9 own blocked', 'fly 1 other', 'form 2 0.50', 'fly 9 own blocked'])
  })
})
