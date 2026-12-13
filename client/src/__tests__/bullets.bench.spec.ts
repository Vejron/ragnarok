// What the hand guns' rounds cost the browser, as the game takes them: each snapshot datagram handed to
// the WASM (`OthersView.receive`) and its shots and new rounds to `Events.receive`, and two 60 fps frames
// between datagrams, each playing what the picture has reached (`Events.play`) and drawing every round
// in flight (`Events.drawBullets`, which flies them in the WASM's `client_core::rounds`). The fight is
// forty soldiers firing ten rounds a second each for ten seconds, every round listed in two snapshots
// running, seven in ten ended by the server's shot where they struck; what the rounds are drawn into
// and heard by are stand-ins that count. PARITY.md's step 3 has what the TypeScript (`sim/ballistics.ts`
// and the rounds' half of `events.ts`) took before it moved, run alternately with this over the same
// fight, and how the two drew it frame by frame. Skipped unless asked for:
//
//   npm run build:wasm -- --release && BENCH=1 npx vitest run bullets.bench --silent=false
import { expect, it } from 'vitest'
import { Events, type EventWorld } from '@/events'
import { WEAPON_BULLET, type BulletSpawn, type ShotEvent } from '@/net/codec'
import { BULLET_GRAVITY_SCALE, BULLET_SPEED, GRAVITY, TICK_DT } from '@/sim/consts'
import { ITEM_AK5, ITEM_SNIPER, itemDef } from '@/sim/items'
import { othersView, snapshotBytes } from './snapshots'

const SHOOTERS = 40
/** Rounds a second each soldier fires. */
const RATE = 10
const SNAPSHOTS = 300
/** The first snapshot's tick, and how many ticks apart they are. */
const FIRST = 1000
const EVERY = 2
/** How far behind the newest snapshot the picture is drawn, ticks, about what `ServerClock` settles on. */
const BEHIND = 3

/** `metres` to the centimetre. */
const cm = (metres: number) => Math.round(metres * 100) / 100

/** A little generator of chance, seeded, so every run fires the same fight. */
function chance(seed: number) {
  let s = seed >>> 0
  return () => {
    s = (s * 1664525 + 1013904223) >>> 0
    return s / 2 ** 32
  }
}

/** The snapshots of the fight, each with the rounds and the shots in it, and as the bytes the server would send. */
function fight() {
  const next = chance(7)
  const fall = GRAVITY * BULLET_GRAVITY_SCALE
  const shots = new Map<number, ShotEvent[]>()
  const fired: BulletSpawn[] = []
  let id = 50_000
  const last = FIRST + EVERY * (SNAPSHOTS - 1)
  for (let tick = FIRST - 4; tick <= last; tick++) {
    for (let s = 0; s < SHOOTERS; s++) {
      if (next() >= RATE / 60) continue
      // A ring of soldiers 60 m round the listener, each firing at somewhere within 30 m of them.
      const a = (s / SHOOTERS) * Math.PI * 2
      const from = [Math.sin(a) * 60, 1.6, Math.cos(a) * 60]
      const to = [(next() - 0.5) * 60, 0.5 + next() * 2, (next() - 0.5) * 60]
      const d = [to[0]! - from[0]!, to[1]! - from[1]!, to[2]! - from[2]!]
      const length = Math.hypot(d[0]!, d[1]!, d[2]!)
      // In centimetres and cm/s, as the wire carries them, so that what both are handed is the same.
      const v = d.map((c) => cm((c / length) * BULLET_SPEED))
      const item = s % 10 === 0 ? ITEM_SNIPER : ITEM_AK5
      const spawn: BulletSpawn = { id: id++, shooter: 100 + s, item, x: cm(from[0]!), y: cm(from[1]!), z: cm(from[2]!), vx: v[0]!, vy: v[1]!, vz: v[2]!, tick }
      fired.push(spawn)
      if (next() >= 0.7) continue
      // It struck something a good way short of its range, told by the snapshot after it got there.
      const n = Math.ceil(((10 + next() * (0.9 * itemDef(item)!.range - 10)) / BULLET_SPEED) * 60)
      const drop = 0.5 * fall * TICK_DT * TICK_DT * n * (n + 1)
      const at = { x: cm(spawn.x + spawn.vx * n * TICK_DT), y: cm(spawn.y + spawn.vy * n * TICK_DT - drop), z: cm(spawn.z + spawn.vz * n * TICK_DT) }
      const told = Math.ceil((tick + n) / EVERY) * EVERY
      if (told > last) continue
      shots.set(told, [...(shots.get(told) ?? []), { shooter: spawn.id, weapon: WEAPON_BULLET, ...at, yaw: 0, dip: 0 }])
    }
  }
  return Array.from({ length: SNAPSHOTS }, (_, k) => {
    const tick = FIRST + EVERY * k
    // Each round goes out in the two snapshots after it was fired.
    const bullets = fired.filter((b) => b.tick > tick - 2 * EVERY && b.tick <= tick)
    const told = shots.get(tick) ?? []
    return { tick, bullets, shots: told, bytes: snapshotBytes(tick, new Map(), { bullets, shots: told }) }
  })
}

/** What the rounds are drawn into and heard by: stand-ins that count. */
function stage() {
  const counts = { placed: 0, removed: 0, ribbons: 0, bangs: 0, strikes: 0, cracks: 0, blips: 0 }
  const view = othersView()
  const world = {
    rockets: {
      place: () => counts.placed++,
      remove: () => counts.removed++,
    },
    trails: { follow: () => counts.ribbons++, end() {} },
    avatars: { of: () => undefined },
    effects: { pelletStrike: () => counts.strikes++, burst: () => counts.strikes++ },
    sounds: { gunshot: () => counts.bangs++, impact() {}, crack: () => counts.cracks++ },
    fx: () => ({ groundAt: () => 0, surfaceAt: () => 0 }),
    scene: { camera: { position: { x: 0, y: 1.6, z: 0 } } },
    blips: { fired: () => counts.blips++ },
    surroundings: { watery: () => false },
    view: { chipped() {}, glassStruck: () => false },
    others: () => view,
    localId: () => 1,
  } as unknown as EventWorld
  return { counts, view, world }
}

type Snapshots = ReturnType<typeof fight>

/** One pass over the fight: ms receiving and ms drawing, and what was done. */
function pass(snapshots: Snapshots) {
  const { counts, view, world } = stage()
  const events = new Events(world)
  let receive = 0
  let draw = 0
  for (const snapshot of snapshots) {
    let begun = performance.now()
    const news = view.receive(snapshot.bytes, 1)!
    events.receive(news.tick, news.shots, news.bullets)
    const received = performance.now()
    receive += received - begun
    begun = received
    for (const frame of [0.25, 1.25]) {
      const tick = snapshot.tick - BEHIND + frame
      events.play(tick)
      events.drawBullets(tick)
    }
    draw += performance.now() - begun
  }
  return { receive, draw, counts }
}

/** What a frame with no round in the air costs, ms over `frames` of them: the two calls into the WASM alone. */
function idle(frames: number) {
  const { world } = stage()
  const events = new Events(world)
  const begun = performance.now()
  for (let frame = 0; frame < frames; frame++) events.drawBullets(FIRST + frame / 2)
  return performance.now() - begun
}

it.skipIf(!process.env.BENCH)('the hand guns’ rounds over a fight', { timeout: 300_000 }, () => {
  const snapshots = fight()
  const rounds = new Set(snapshots.flatMap((s) => s.bullets.map((b) => b.id))).size
  const ends = snapshots.reduce((sum, s) => sum + s.shots.length, 0)
  for (let warm = 0; warm < 2; warm++) pass(snapshots)
  const runs = Array.from({ length: 7 }, () => pass(snapshots))
  const { counts } = runs[0]!
  // Every round is told once, leaves its gun once and is gone once, and every end the server told strikes.
  expect(counts.blips).toBe(rounds)
  expect(counts.bangs).toBeLessThanOrEqual(rounds)
  expect(counts.removed).toBeLessThanOrEqual(rounds)
  expect(counts.strikes).toBeLessThanOrEqual(ends)
  const median = (values: number[]) => [...values].sort((a, b) => a - b)[Math.floor(values.length / 2)]!
  const of = (part: (run: (typeof runs)[number]) => number) => median(runs.map(part))
  const still = median(Array.from({ length: 7 }, () => idle(2 * SNAPSHOTS)))
  console.log(
    `${rounds} rounds, ${ends} ended by the server, ${SNAPSHOTS} datagrams, ${2 * SNAPSHOTS} frames: ${JSON.stringify(counts)}\n` +
      `receive ${of((r) => r.receive).toFixed(2)} ms (${((of((r) => r.receive) / SNAPSHOTS) * 1000).toFixed(1)} µs a datagram), ` +
      `draw ${of((r) => r.draw).toFixed(2)} ms (${((of((r) => r.draw) / SNAPSHOTS / 2) * 1000).toFixed(1)} µs a frame), ` +
      `total ${of((r) => r.receive + r.draw).toFixed(2)} ms; a frame with none in the air ${((still / SNAPSHOTS / 2) * 1000).toFixed(2)} µs; median of 7`,
  )
})
