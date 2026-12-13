// What drawing the Titans costs the browser, as the game does it each frame for each Titan drawn: its
// limbs read from everyone else as sampled (`TitanModel.setLimbs`), its parts placed by the WASM's
// `client_core::titan::Animated` (`update`), and what the presenters read of it then (its soles for
// wading, its searchlight, its footfalls and landing), with a gun's round now and then and its own
// pilot's look on one. Eight Titans walking, leaping and punching over 600 frames at 60 fps, fed as
// 30 Hz snapshots through the game's own `OthersView`; and the fists under mouse and keyboard
// (`TitanGuard`) over a minute of ticks. PARITY.md's step 3 has what the TypeScript took before it
// moved into `client_core::titan`, run alternately with this over the same frames. Skipped unless
// asked for:
//
//   npm run build:wasm -- --release && BENCH=1 npx vitest run titan.bench --silent=false
import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { expect, it } from 'vitest'
import { parseTitanModel, TitanModel } from '@/render/titan'
import { TitanGuard, titanHeadTurn } from '@/sim/wasm/sim'
import type { Components } from '@/net/components.generated'
import { BUTTON_ALT, BUTTON_FIRE, BUTTON_RUN, KIND_TITAN, TITAN_FIST_REST, TITAN_RIDE_HEIGHT } from '@/sim/consts'
import { SceneFeed } from './snapshots'

const TITANS = 8
const FRAMES = 600
/** How far behind the newest snapshot the picture is drawn, ticks, and a share of a tick, so most frames blend two. */
const BEHIND = 3.25

/** Where Titan `index` is at tick `tick`, metres, and how its hull is turned. */
function hull(index: number, tick: number): { position: [number, number, number]; rotation: [number, number, number, number] } {
  const phase = (tick + index * 37) % 300
  // A leap now and then out of standing, up 40 m and down again.
  const up = phase >= 240 ? 40 * Math.sin((Math.PI * (phase - 240)) / 60) : 0
  const yaw = 0.002 * tick + index
  return { position: [index * 120, TITAN_RIDE_HEIGHT + up, -40 - 0.3 * tick], rotation: [0, Math.sin(yaw / 2), 0, Math.cos(yaw / 2)] }
}

/** Titan `index`'s `titan` component at tick `tick`, as the wire has it: walking, swinging its fists, and in the air on a leap. */
function limbs(index: number, tick: number): NonNullable<Components['titan']> {
  const phase = (tick + index * 37) % 300
  const swing = Math.sin(tick * 0.05 + index)
  let step = 0
  let fly = -TITAN_RIDE_HEIGHT
  let fry = -TITAN_RIDE_HEIGHT
  let flz = 0
  let frz = 0
  if (phase >= 20 && phase < 80) {
    step = 1 + Math.round((99 * (phase - 20)) / 60)
    flz = 3 - (6 * (phase - 20)) / 60
  } else if (phase >= 80 && phase < 100) step = 202
  else if (phase >= 100 && phase < 160) {
    step = 101 + Math.round((99 * (phase - 100)) / 60)
    frz = 3 - (6 * (phase - 100)) / 60
  } else if (phase >= 160 && phase < 180) step = 201
  else if (phase >= 240) {
    step = 203
    fly = fry = -(TITAN_RIDE_HEIGHT - 2)
  }
  const cm = (m: number) => Math.round(m * 100)
  return {
    lx: cm(-TITAN_FIST_REST[0] + 2 * swing), ly: cm(TITAN_FIST_REST[1] + 6 * swing), lz: cm(TITAN_FIST_REST[2] - 10 + 8 * swing),
    rx: cm(TITAN_FIST_REST[0]), ry: cm(-2 + 3 * swing), rz: cm(-20 - 4 * swing),
    flx: cm(-5), fly: cm(fly), flz: cm(flz), frx: cm(5), fry: cm(fry), frz: cm(frz),
    flags: phase % 50 < 25 ? 1 : 0, step, weight: 128, head_yaw: Math.round(400 * swing), head_pitch: Math.round(-200 * swing),
  }
}

/** Every Titan's snapshot at tick `tick`. */
function scene(tick: number): Map<number, Components> {
  const out = new Map<number, Components>()
  for (let index = 0; index < TITANS; index++) {
    const { position, rotation } = hull(index, tick)
    const s = Math.sign(rotation[3]) || 1
    out.set(100 + index, {
      kind: { kind: KIND_TITAN },
      place: { x: Math.round(position[0] * 100), y: Math.round(position[1] * 100), z: Math.round(position[2] * 100) },
      orientation: { qx: Math.round(rotation[0] * s * 32767), qy: Math.round(rotation[1] * s * 32767), qz: Math.round(rotation[2] * s * 32767) },
      titan: limbs(index, tick),
    })
  }
  return out
}

/** The snapshots, one every other tick, made once. */
const SCENES = Array.from({ length: FRAMES / 2 + 4 }, (_, n) => scene(2 * n))

/** One pass over the frames with Titans made before it starts: the ms spent drawing them, and the footfalls and landings drawn. */
function pass(): { ms: number; steps: number; slams: number } {
  const feed = new SceneFeed()
  const models = Array.from({ length: TITANS }, (_, index) => new TitanModel(100 + index))
  let pushed = 0
  let ms = 0
  let steps = 0
  let slams = 0
  let checksum = 0
  for (let frame = 0; frame < FRAMES; frame++) {
    const tick = frame + 4
    while (pushed * 2 <= tick) feed.push(pushed * 2, SCENES[pushed++]!)
    const sampled = feed.sampleAll(tick - BEHIND)
    const begun = performance.now()
    for (let index = 0; index < TITANS; index++) {
      const model = models[index]!
      const entity = sampled.get(100 + index)!.entity
      const place = entity.place!
      const q = entity.orientation!
      const rotation: [number, number, number, number] = [q.qx, q.qy, q.qz, q.qw]
      model.setLimbs(feed.view.wasm)
      // Its own pilot, on the first, looks ahead and a little to the left.
      if (index === 0) {
        const [turnYaw, turnPitch] = titanHeadTurn(2 * Math.atan2(q.qy, q.qw) + 0.3 * Math.sin(frame * 0.03), -0.2, ...rotation)
        model.lookTo([turnYaw!, turnPitch!], false)
      }
      model.update([place.x, place.y, place.z], rotation)
      const soles = model.soles()
      const lamp = model.searchlight()
      const stepped = model.takeSteps()
      const slam = model.takeSlam()
      // A round every 24 ticks, as the gun's cooldown allows.
      if ((tick + index * 5) % 24 === 0) model.kick(1)
      steps += stepped.length
      slams += slam ? 1 : 0
      checksum += soles[0]!.y + lamp.at.x + (slam?.speed ?? 0)
    }
    ms += performance.now() - begun
  }
  for (const model of models) model.dispose()
  feed.view.clear()
  if (!Number.isFinite(checksum)) throw new Error('nothing drawn')
  return { ms, steps, slams }
}

it.skipIf(!process.env.BENCH)('the Titans drawn, and their fists under mouse and keyboard', { timeout: 600_000 }, () => {
  const glb = readFileSync(resolve(process.cwd(), 'public/models/titan.glb'))
  const bytes = new Uint8Array(glb.length)
  bytes.set(glb)
  parseTitanModel(bytes.buffer)
  // Each Titan comes down four times a cycle of 300 ticks, and lands from a leap once.
  const drawn = pass()
  expect(drawn.steps).toBe(32)
  expect(drawn.slams).toBe(16)

  const guard = new TitanGuard()
  const buttons = (tick: number) => [0, BUTTON_FIRE, BUTTON_RUN, BUTTON_RUN | BUTTON_FIRE, BUTTON_ALT, BUTTON_RUN | BUTTON_ALT][Math.floor(tick / 40) % 6]!
  const guarded = () => {
    const begun = performance.now()
    for (let tick = 0; tick < 3600; tick++) {
      const yaw = tick * 0.001
      guard.step(buttons(tick), 20 * Math.sin(tick * 0.01), TITAN_RIDE_HEIGHT - 10 + 8 * Math.sin(tick * 0.02), -40 + 30 * Math.cos(tick * 0.013), 0, TITAN_RIDE_HEIGHT, 0, 0, Math.sin(yaw), 0, Math.cos(yaw))
    }
    return performance.now() - begun
  }

  for (let warm = 0; warm < 2; warm++) {
    pass()
    guarded()
  }
  const runs = Array.from({ length: 7 }, () => pass().ms)
  const guards = Array.from({ length: 7 }, guarded)
  guard.free()
  const median = (values: number[]) => [...values].sort((a, b) => a - b)[Math.floor(values.length / 2)]!
  console.log(
    `${TITANS} Titans over ${FRAMES} frames: ${median(runs).toFixed(2)} ms (${((median(runs) / FRAMES / TITANS) * 1000).toFixed(1)} µs a Titan a frame), ` +
      `${Math.min(...runs).toFixed(2)}–${Math.max(...runs).toFixed(2)}, median of 7\n` +
      `the guard over 3600 ticks: ${median(guards).toFixed(2)} ms, median of 7`,
  )
})
