import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { describe, expect, it } from 'vitest'
import { KINDS, kindView } from '@/kinds'
import { Revs, mixOf, type Motor, type SoundInput } from '@/sim/engine'
import { EngineSynth } from '@/sound/enginesynth'
import { GritSynth, type Grit } from '@/sound/gritsynth'
import { KIND_HELI, KIND_ION, KIND_JEEP, KIND_PLANE, KIND_SNOWMOBILE, KIND_STRV122, KIND_SUBMARINE, KIND_CB90 } from '@/net/codec'

// The Quest (`crates/quest`) makes its vehicles' sound as the browser does, in Rust (`crates/quest/src/revs.rs`
// and `synth.rs`): each kind's engine is read from the table written here from `kinds/`, and the port is held
// to the browser's by what the browser's synths, revs and mix give for the same inputs, written beside it.
// This spec fails when the file no longer says what the browser does;
// `UPDATE_QUEST_ENGINES=1 npx vitest run src/__tests__/quest-engines.spec.ts` writes it again.

/** The table the app reads, and the browser's own results the port's tests hold it to. */
const TABLE = resolve(process.cwd(), '../crates/quest/src/engines.generated.json')
const CHECKS = resolve(process.cwd(), '../crates/quest/src/engines.checks.generated.json')
const RATE = 48_000

const round = (value: number) => Math.round(value * 1e6) / 1e6 || 0

/** Every vehicle kind's sound: the filter its chop goes through and its engine, `null` for none. */
function kinds() {
  return KINDS.map(({ kind, sound }) => ({
    kind,
    chop: sound.chop,
    engine: sound.engine.name === 'none' ? null : { ...sound.engine, tracks: sound.engine.tracks === true },
  }))
}

const motor = (kind: number) => kindView(kind).sound.engine as Motor

/** An engine at steps of revs and load, a block of samples each, as the worklet renders it. */
function synth(kind: number, seed: number, steps: [number, number][]) {
  const { synth: spec, redline } = motor(kind)
  const engine = new EngineSynth(spec, redline, RATE, seed)
  const out: number[] = []
  for (const [rpm, load] of steps) {
    const block = new Float32Array(256)
    engine.render(block, rpm, load)
    out.push(...Array.from(block, round))
  }
  return { kind, seed, steps, block: 256, out }
}

function grit(seed: number, steps: Grit[]) {
  const synth = new GritSynth(RATE, seed)
  const out: number[] = []
  for (const step of steps) {
    const block = new Float32Array(256)
    synth.render(block, step)
    out.push(...Array.from(block, round))
  }
  return { seed, steps, block: 256, out }
}

const still: SoundInput = { kind: KIND_JEEP, speed: 0, accel: 0, climb: 0, throttle: 0, powered: true, hp: 100, maxHp: 100, slip: 0, ground: 'tarmac', grounded: true, yawRate: 0, wheels: null }

/** The revs of `kind` driven by `inputs`, a frame of `dt` seconds each, and what is heard of it each frame. */
function drive(kind: number, inputs: SoundInput[], dt = 1 / 60) {
  const revs = new Revs()
  const engine = motor(kind)
  return {
    kind,
    dt,
    inputs,
    // Every frame is driven; every fourth is written, to keep the file small.
    every: 4,
    out: inputs.flatMap((input, frame) => {
      const state = revs.step(engine, input, dt)
      if (frame % 4 !== 0) return []
      const mix = mixOf(input, engine, state)
      return [{ rpm: round(state.rpm), load: round(state.load), gear: state.gear, mix: Object.fromEntries(Object.entries(mix).map(([key, value]) => [key, typeof value === 'number' ? round(value) : value])) }]
    }),
  }
}

/** `frames` frames of `kind` going from `from` to `to` m/s with `throttle`, otherwise as `rest`. */
const run = (kind: number, frames: number, from: number, to: number, throttle: number, rest: Partial<SoundInput> = {}): SoundInput[] =>
  Array.from({ length: frames }, (_, i) => ({ ...still, kind, speed: from + ((to - from) * i) / frames, accel: ((to - from) / frames) * 60, throttle, ...rest }))

function checks() {
  return {
    synths: [
      synth(KIND_JEEP, 3, [[900, 0], [2500, 0.6], [5200, 1], [5200, 0]]),
      synth(KIND_SNOWMOBILE, 5, [[2000, 0.2], [7000, 1], [7000, 0]]),
      synth(KIND_HELI, 7, [[6000, 0.5], [6200, 0.9]]),
      synth(KIND_ION, 9, [[800, 0.3], [1900, 1]]),
      synth(KIND_STRV122, 11, [[700, 0.2], [2300, 1]]),
    ],
    grits: [
      grit(13, [{ rate: 600, level: 0.4, hz: 2600, ring: 0.6, length: 3 }, { rate: 30, level: 0.5, hz: 420, ring: 1.2, length: 26 }, { rate: 2, level: 0.3, hz: 320, ring: 0.3, length: 60 }]),
    ],
    drives: [
      // A car pulls away through its gears, lifts, and stops with a skid; then it flies off a jump.
      drive(KIND_JEEP, [...run(KIND_JEEP, 240, 0, 28, 1), ...run(KIND_JEEP, 60, 28, 26, 0), ...run(KIND_JEEP, 40, 10, 2, -1, { slip: 0.7, ground: 'gravel' }), ...run(KIND_JEEP, 30, 12, 12, 1, { grounded: false })]),
      // A snowmobile's belt on snow, and a tank turning on the spot with a wheel gone.
      drive(KIND_SNOWMOBILE, run(KIND_SNOWMOBILE, 120, 0, 20, 0.8, { ground: 'snow' })),
      drive(KIND_STRV122, run(KIND_STRV122, 90, 0, 2, 0.5, { yawRate: 0.8, ground: 'grass', wheels: [0, 255, 130, 0], hp: 300, maxHp: 1000 })),
      // A helicopter's rotor spinning up, a plane climbing with its blip switch in, a boat and a submarine under.
      drive(KIND_HELI, run(KIND_HELI, 90, 0, 30, 0.6, { grounded: false, climb: 3, rotor: 0.9 })),
      drive(KIND_PLANE, [...run(KIND_PLANE, 60, 20, 40, 0.5, { grounded: false, climb: 4 }), ...run(KIND_PLANE, 30, 40, 40, -1, { grounded: false, cut: true })]),
      drive(KIND_CB90, run(KIND_CB90, 90, 0, 15, 1, { ground: 'water' })),
      drive(KIND_SUBMARINE, run(KIND_SUBMARINE, 60, 0, 6, 1, { ground: 'water', submerged: true })),
      // Switched off it runs down, and a wreck burns.
      drive(KIND_JEEP, [...run(KIND_JEEP, 30, 10, 10, 1), ...run(KIND_JEEP, 30, 10, 8, 0, { powered: false }), ...run(KIND_JEEP, 5, 0, 0, 0, { powered: false, hp: 0 })]),
    ],
  }
}

describe("the Quest's engines", () => {
  for (const [path, made] of [[TABLE, kinds], [CHECKS, checks]] as const) {
    it(`${path.split('/').pop()} says what the browser's kinds, synths, revs and mix do`, () => {
      const text = `${JSON.stringify(made())}\n`
      if (process.env.UPDATE_QUEST_ENGINES) writeFileSync(path, text)
      expect(existsSync(path), `${path} is missing: run UPDATE_QUEST_ENGINES=1 npx vitest run src/__tests__/quest-engines.spec.ts`).toBe(true)
      expect(readFileSync(path, 'utf8') === text, `${path} is stale: run UPDATE_QUEST_ENGINES=1 npx vitest run src/__tests__/quest-engines.spec.ts`).toBe(true)
    })
  }
})
