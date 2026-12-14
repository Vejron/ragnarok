// What the people cost the browser's main thread, each soldier's whole `Character.update` and the far
// crowd's flush, on the gait in the WASM (`client_core::figure::gait` through `People`). 205 soldiers as chaos has them: 15 within the runtime layer's range (5 to 35 m, feet on
// flat ground, the left hand on the gun) and 190 far (50 to 150 m), walking, running, strafing and
// crouching round circles, a quarter aiming, some reloading and firing, for 600 frames at 60 fps, posed
// every frame, second or fourth by distance as the game's high quality has them (`animateRadius` 60 m).
// The median of seven runs. Then sixteen soldiers all near on sloped, bumpy ground, the runtime layer
// (`client_core::figure::ik`) laid on each in the WASM, seven runs. Skipped unless asked for:
//
//   npm run build:wasm -- --release && BENCH=1 npx vitest run figure.bench --silent=false
import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { expect, it } from 'vitest'
import { Character, Crowd, animationFocus, parseCharacter } from '@/render/character'
import { ITEM_AK5, ITEM_REVOLVER } from '@/sim/items'
import init, { People } from '@/sim/wasm/sim'

const NEAR = 15
const SOLDIERS = 205
const FRAMES = 600
const DT = 1 / 60
const RUNS = 7

type Ground = (x: number, z: number) => number
const flat: Ground = () => 0
/** Sloped and bumpy, in singles as the terrain's heights are, so the feet have work to do. */
const bumpy: Ground = (x, z) => Math.fround(0.05 * x + 0.03 * z + 0.1 * Math.sin(x) * Math.cos(z))

async function crowd(memory: WebAssembly.Memory, soldiers = SOLDIERS, ground = flat) {
  const bytes = readFileSync(resolve(process.cwd(), 'public/models/player.glb'))
  const copy = new Uint8Array(bytes.length)
  copy.set(bytes)
  const c = new Crowd()
  c.use(await parseCharacter(copy.buffer))
  c.groundAt = ground
  c.posed(People, memory)
  const people = Array.from({ length: soldiers }, (_, i) => {
    const person = new Character(c, 1000 + i)
    person.held = i % 5 === 0 ? ITEM_REVOLVER : ITEM_AK5
    person.aiming = i % 4 === 0
    if (i % 9 === 0) person.reloadOn(true)
    return person
  })
  return { c, people, ground }
}

/** Every soldier's move each frame: round a circle of its own, the first `near` 5 to 35 m from the camera and the rest 50 to 150 m. */
function frame(people: Character[], f: number, near: number, ground: Ground) {
  animationFocus.frame = f
  people.forEach((person, i) => {
    const distance = i < near ? 5 + (30 * i) / near : 50 + (100 * (i - near)) / (SOLDIERS - near)
    const bearing = (i * 2.399963) % (2 * Math.PI)
    const speed = [0, 1.5, 3, 5.5][i % 4]!
    const angle = (f * DT * speed) / 4 + i
    const x = Math.cos(bearing) * distance + Math.cos(angle) * 4
    const z = Math.sin(bearing) * distance + Math.sin(angle) * 4
    const vx = -Math.sin(angle) * speed
    const vz = Math.cos(angle) * speed
    const yaw = i % 3 === 0 ? Math.atan2(-vx, -vz) + 1.2 : Math.atan2(-vx, -vz)
    if (i % 4 === 0 && f % 20 === i % 20) person.fire()
    person.update([x, ground(x, z) + 0.85, z], yaw, vx, vz, true, DT, Math.sin(f / 50 + i) * 0.3, i % 7 === 0)
  })
}

/** Milliseconds `FRAMES` frames of the crowd take, the first `near` of them near. */
function run({ c, people, ground }: Awaited<ReturnType<typeof crowd>>, near = NEAR): number {
  const start = performance.now()
  for (let f = 0; f < FRAMES; f++) {
    frame(people, f, near, ground)
    c.flush()
  }
  return performance.now() - start
}

const median = (xs: number[]) => [...xs].sort((a, b) => a - b)[xs.length >> 1]!

it.skipIf(!process.env.BENCH)('two hundred and five soldiers', { timeout: 600_000 }, async () => {
  const { memory } = await init()
  Object.assign(animationFocus, { x: 0, y: 0, z: 0, radius: 60, zoom: 1, frame: 0 })
  const crowded = await crowd(memory)
  // Warmed up.
  run(crowded)
  const times = Array.from({ length: RUNS }, () => run(crowded))
  expect(crowded.c.far!.drawn).toBeGreaterThan(SOLDIERS - NEAR - 10)
  const ms = median(times)
  console.log(`${SOLDIERS} soldiers (${NEAR} near), ${FRAMES} frames: ${ms.toFixed(0)} ms (${times.map((x) => x.toFixed(0)).join(' ')}), ${((ms * 1000) / FRAMES / SOLDIERS).toFixed(2)} µs a soldier a frame`)
  crowded.c.dispose()
})

it.skipIf(!process.env.BENCH)('sixteen soldiers near, the runtime layer laid on each', { timeout: 600_000 }, async () => {
  const { memory } = await init()
  Object.assign(animationFocus, { x: 0, y: 0, z: 0, radius: 60, zoom: 1, frame: 0 })
  const soldiers = 16
  const near = await crowd(memory, soldiers, bumpy)
  // Warmed up.
  run(near, soldiers)
  const times = Array.from({ length: RUNS }, () => run(near, soldiers))
  const ms = median(times)
  console.log(`${soldiers} soldiers near, ${FRAMES} frames: ${ms.toFixed(0)} ms (${times.map((x) => x.toFixed(0)).join(' ')}), ${((ms * 1000) / FRAMES / soldiers).toFixed(2)} µs a soldier a frame`)
  near.c.dispose()
})
