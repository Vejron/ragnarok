// What a vehicle's gun's rounds cost the browser, as the game takes them: each round fired as its gun's
// counter rises (`Rounds.fire`, which casts its arc against the client's physics in the WASM's
// `client_core::mounted`), the server's word of a hit handed on (`Rounds.struck`), and every round drawn
// each frame (`Rounds.update`). The fight is twelve guns round the fixture world's middle firing at its
// houses and the ground for ten seconds at 60 fps, at their own rates, their counters rising with every
// other frame's snapshot so that rounds leave in bursts; the server tells of every round that meets
// something (an autocannon's as a burst, which does not spark) and of one in four of the rest struck
// halfway, a frame or two either side of when the picture gets there, each round's end timed by its
// arc. What the rounds are drawn into is stand-ins that count. PARITY.md's step 3 has what the
// TypeScript (`render/rounds.ts`'s `arcTime` and its `Rounds`) took before it moved, run alternately
// with this over the same fight of 1356 rounds and 1237 hits told, and how the two drew it frame by
// frame; an autocannon's round has since stopped sparking where it meets something, so this draws
// fewer sparks than either did then. Skipped unless asked for:
//
//   npm run build:wasm -- --release && BENCH=1 npx vitest run rounds.bench --silent=false
import { readFileSync, readdirSync } from 'node:fs'
import { resolve } from 'node:path'
import { expect, it } from 'vitest'
import { BOLT, ROUND, Rounds } from '@/render/rounds'
import { PROJECTILE_BULLET, WEAPON_AUTOCANNON, WEAPON_BLASTER, WEAPON_MG } from '@/net/codec'
import { BULLET_SPEED, CB90_MG_RANGE, ION_GUN_RANGE, PBV_CANNON_RANGE, PLANE_GUN_RANGE, TANK_MG_RANGE, TECHNICAL_MG_RANGE } from '@/sim/consts'
import { SimMotor } from '@/sim/motor'
import init, { Mounted } from '@/sim/wasm/sim'

const root = resolve(process.cwd(), '../fixtures/world')
const FRAMES = 600
const DT = 1 / 60
/** Each gun's rounds a second, its range, metres, and its weapon. */
const GUNS: [number, number, number][] = [
  [4, TECHNICAL_MG_RANGE, WEAPON_MG],
  [10, TANK_MG_RANGE, WEAPON_MG],
  [12, ION_GUN_RANGE, WEAPON_BLASTER],
  [10, PBV_CANNON_RANGE, WEAPON_AUTOCANNON],
  [20, CB90_MG_RANGE, WEAPON_MG],
  [12, PLANE_GUN_RANGE, WEAPON_MG],
  [4, TECHNICAL_MG_RANGE, WEAPON_MG],
  [10, TANK_MG_RANGE, WEAPON_MG],
  [12, ION_GUN_RANGE, WEAPON_BLASTER],
  [10, PBV_CANNON_RANGE, WEAPON_AUTOCANNON],
  [20, CB90_MG_RANGE, WEAPON_MG],
  [12, PLANE_GUN_RANGE, WEAPON_MG],
]

type V = { x: number; y: number; z: number }
interface Shot { vehicle: number; from: V; direction: V; range: number; weapon: number }
/** A hit the server tells of: where, how its spark is drawn, and whether it sparks (not an autocannon's burst). */
interface Hit { vehicle: number; at: V; kind: number; sparks: boolean }

/** A little generator of chance, seeded, so every run fires the same fight. */
function chance(seed: number) {
  let s = seed >>> 0
  return () => {
    s = (s * 1664525 + 1013904223) >>> 0
    return s / 2 ** 32
  }
}

async function world() {
  const motor = await SimMotor.create(new Uint8Array(readFileSync(resolve(root, 'world.msgpack'))))
  for (const name of readdirSync(resolve(root, 'tiles')).filter((n) => n.endsWith('.msgpack'))) {
    const [col, row] = name.replace('.msgpack', '').split('_').map(Number) as [number, number]
    motor.addTile({ col, row }, new Uint8Array(readFileSync(resolve(root, 'tiles', name))))
  }
  motor.buildBuildings(0, 0, Infinity, 0)
  return motor
}

/** The fight: what each frame fires and what the server tells of it, where and when each round stops worked out by flying it alone. */
function fight(motor: SimMotor, memory: WebAssembly.Memory) {
  const next = chance(11)
  const ground = (x: number, z: number) => 60 - (motor.castRay([x, 60, z], [0, -1, 0], 120)?.t ?? 60)
  const alone = new Mounted()
  /**
   * Where a round stops, how long it flies to there, s (its arc's own time, from how far it flew), and
   * whether it met something: flown as a machine gun's, which sparks on whatever it meets.
   */
  const flown = (shot: Shot) => {
    alone.fire(motor.sim, shot.vehicle, shot.from.x, shot.from.y, shot.from.z, shot.direction.x, shot.direction.y, shot.direction.z, shot.range, WEAPON_MG)
    for (;;) {
      if (alone.fly(DT) === 0) return null
      const v = new Float64Array(memory.buffer, alone.outPtr(), ROUND)
      // Ended (2), and sparking (4) where it met something.
      if (v[1]! & 2) return { at: { x: v[2]!, y: v[3]!, z: v[4]! }, time: v[8]! / BULLET_SPEED, hit: (v[1]! & 4) !== 0 }
    }
  }
  const fires: Shot[][] = Array.from({ length: FRAMES }, () => [])
  const hits: Hit[][] = Array.from({ length: FRAMES }, () => [])
  const owed = GUNS.map(() => 0)
  // Each gun on a ring 70 m round the middle, 3 m over the ground, sweeping its aim over the houses there.
  const guns = GUNS.map((_, g) => {
    const a = (g / GUNS.length) * Math.PI * 2
    const [x, z] = [Math.sin(a) * 70, Math.cos(a) * 70]
    return { x, y: ground(x, z) + 3, z }
  })
  let rounds = 0
  let met = 0
  for (let frame = 0; frame < FRAMES; frame += 2) {
    for (let g = 0; g < GUNS.length; g++) {
      const [rate, range, weapon] = GUNS[g]!
      const kind = weapon === WEAPON_BLASTER ? BOLT : PROJECTILE_BULLET
      owed[g]! += rate * 2 * DT
      const count = Math.min(4, Math.floor(owed[g]!))
      owed[g]! -= Math.floor(owed[g]!)
      const from = guns[g]!
      // Where it is laid this while: somewhere within 40 m of the middle, from the ground to 10 m up.
      const tx = Math.sin(frame / 90 + g) * 40
      const tz = Math.cos(frame / 70 + 2 * g) * 40
      const target = { x: tx, y: ground(tx, tz) + ((frame / 30 + g) % 10), z: tz }
      for (let k = 0; k < count; k++) {
        const d = { x: target.x - from.x + (next() - 0.5) * 2, y: target.y - from.y + (next() - 0.5) * 2, z: target.z - from.z + (next() - 0.5) * 2 }
        const length = Math.hypot(d.x, d.y, d.z)
        const direction = { x: d.x / length, y: d.y / length, z: d.z / length }
        const shot = { vehicle: 100 + g, from, direction, range, weapon }
        fires[frame]!.push(shot)
        rounds++
        const end = flown(shot)
        if (!end) continue
        // Told a frame or two either side of when the picture gets there.
        const jitter = Math.floor(next() * 4) - 2
        const tell = (at: V, t: number) => hits[Math.max(frame, frame + Math.round(t / DT) + jitter)]?.push({ vehicle: shot.vehicle, at, kind, sparks: weapon !== WEAPON_AUTOCANNON })
        if (end.hit) {
          met++
          tell(end.at, end.time)
        } else if (next() < 0.25) tell({ x: (from.x + end.at.x) / 2, y: (from.y + end.at.y) / 2, z: (from.z + end.at.z) / 2 }, end.time / 2)
      }
    }
  }
  alone.free()
  return { fires, hits, rounds, met }
}

type Fight = ReturnType<typeof fight>

/** One pass over the fight: ms firing (and taking the server's hits) and ms drawing, and what was drawn. */
function pass(motor: SimMotor, memory: WebAssembly.Memory, { fires, hits }: Fight) {
  const counts = { placed: 0, ribbons: 0, ended: 0, removed: 0, sparks: 0 }
  const models = { place: () => counts.placed++, remove: () => counts.removed++ }
  const trails = { follow: () => counts.ribbons++, end: () => counts.ended++ }
  const rounds = new Rounds(models as never, trails as never, () => counts.sparks++)
  rounds.attach(new Mounted(), motor.sim, memory)
  let firing = 0
  let drawing = 0
  for (let f = 0; f < FRAMES; f++) {
    const begun = performance.now()
    for (const hit of hits[f]!) rounds.struck(hit.vehicle, hit.at, hit.kind, hit.sparks)
    for (const shot of fires[f]!) rounds.fire(shot.vehicle, shot.from, shot.direction, shot.range, shot.weapon)
    const fired = performance.now()
    rounds.update(DT)
    firing += fired - begun
    drawing += performance.now() - fired
  }
  rounds.clear()
  return { ms: firing + drawing, firing, drawing, counts }
}

const median = (xs: number[]) => [...xs].sort((a, b) => a - b)[xs.length >> 1]!

it.skipIf(!process.env.BENCH)('a vehicle’s gun’s rounds over a fight', { timeout: 300_000 }, async () => {
  const motor = await world()
  const { memory } = await init()
  const shots = fight(motor, memory)
  for (let warm = 0; warm < 2; warm++) pass(motor, memory, shots)
  const runs = Array.from({ length: 7 }, () => pass(motor, memory, shots))
  const { counts } = runs[0]!
  // Every round fired leaves its gun and ends once.
  expect(counts.ended).toBe(shots.rounds)
  expect(counts.removed).toBe(shots.rounds)
  const told = shots.hits.reduce((sum, h) => sum + h.length, 0)
  console.log(`${shots.rounds} rounds, ${shots.met} meeting something, ${told} hits told; ${counts.placed} rounds drawn over ${FRAMES} frames, ${counts.sparks} sparks`)
  console.log(`${median(runs.map((p) => p.ms)).toFixed(2)} ms (${runs.map((p) => p.ms.toFixed(1)).join(' ')}): firing ${median(runs.map((p) => p.firing)).toFixed(2)}, drawing ${median(runs.map((p) => p.drawing)).toFixed(2)}`)
})
