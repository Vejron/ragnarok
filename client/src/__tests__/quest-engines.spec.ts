import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { describe, expect, it } from 'vitest'
import { KINDS, kindView } from '@/kinds'
import type { Motor } from '@/kinds/engines'
import { EngineSynth, type SynthSpec } from '@/sound/enginesynth'
import { GritSynth, type Grit } from '@/sound/gritsynth'
import { KIND_HELI, KIND_ION, KIND_JEEP, KIND_SNOWMOBILE, KIND_STRV122 } from '@/net/codec'

// Both clients hear each kind's engine from one table (`client_core::audible`), written here as Rust from
// `kinds/`, where the engines are authored; the Quest makes the sound in Rust (`crates/quest/src/synth.rs`),
// held to the browser's by what the browser's synths give for the same inputs, written beside it.
// This spec fails when a file no longer says what the browser does;
// `UPDATE_QUEST_ENGINES=1 npx vitest run src/__tests__/quest-engines.spec.ts` writes them again.

/** The table both clients read, and the browser's own results the Quest's synths are held to. */
const TABLE = resolve(process.cwd(), '../crates/client-core/src/audible/engines.generated.rs')
const CHECKS = resolve(process.cwd(), '../crates/quest/src/engines.checks.generated.json')
const RATE = 48_000

const round = (value: number) => Math.round(value * 1e6) / 1e6 || 0

/** A number as a Rust `f64` literal. */
const f64 = (value: number) => (Number.isInteger(value) ? value.toFixed(1) : String(value))

/** An engine's synth as a Rust `SynthSpec`. */
function synthSpec(spec: SynthSpec) {
  const { howl } = spec
  return (
    `SynthSpec { cylinders: ${f64(spec.cylinders)}, stroke: ${spec.stroke}, firing: ${spec.firing ? `Some(&[${spec.firing.map(f64).join(', ')}])` : 'None'}, ` +
    `imbalance: ${f64(spec.imbalance)}, jitter: ${f64(spec.jitter)}, pulse: ${f64(spec.pulse)}, knock: ${f64(spec.knock)}, pipe: ${f64(spec.pipe)}, ` +
    `resonance: ${f64(spec.resonance)}, body: ${f64(spec.body)}, intake: ${f64(spec.intake)}, mech: ${f64(spec.mech)}, crackle: ${f64(spec.crackle)}, ` +
    `whine: ${f64(spec.whine)}, whine_ratio: ${f64(spec.whineRatio)}, roar: ${f64(spec.roar)}, roar_hz: ${f64(spec.roarHz)}, gain: ${f64(spec.gain)}, howl: ` +
    (howl
      ? `Some(Howl { level: ${f64(howl.level)}, ratio: ${f64(howl.ratio)}, detune: ${f64(howl.detune)}, formants: [${howl.formants.map(f64).join(', ')}], q: ${f64(howl.q)}, breath: ${f64(howl.breath)}, waver: ${f64(howl.waver)}, depth: ${f64(howl.depth)} })`
      : 'None') +
    ' }'
  )
}

/** Every vehicle kind's sound, as the Rust table: the filter its chop goes through and its engine, `None` for none. */
function kinds() {
  const rows = KINDS.map(({ kind, sound }) => {
    const { engine } = sound
    const chop = `Chop { kind: ChopFilter::${sound.chop.type === 'bandpass' ? 'Bandpass' : 'Lowpass'}, hz: ${f64(sound.chop.hz)} }`
    const motor =
      engine.name === 'none'
        ? 'None'
        : `Some(Motor { name: Drive::${engine.name[0]!.toUpperCase()}${engine.name.slice(1)}, synth: ${synthSpec(engine.synth)}, idle: ${f64(engine.idle)}, redline: ${f64(engine.redline)}, ` +
          `spin: ${f64(engine.spin)}, shifts: &[${engine.shifts.map(f64).join(', ')}], top: ${f64(engine.top)}, level: ${f64(engine.level)}, tracks: ${engine.tracks === true} })`
    return `    KindSound { kind: ${kind}, chop: ${chop}, engine: ${motor} },`
  })
  return (
    '// Written by `client/src/__tests__/quest-engines.spec.ts` from the browser\'s `kinds/`: do not edit.\n' +
    '// `UPDATE_QUEST_ENGINES=1 npx vitest run src/__tests__/quest-engines.spec.ts` writes it again.\n\n' +
    'use super::revs::{Chop, ChopFilter, Drive, Howl, KindSound, Motor, SynthSpec};\n\n' +
    '/// Every vehicle kind\'s sound, as the browser\'s `kinds/` have it.\n' +
    `pub const KINDS: &[KindSound] = &[\n${rows.join('\n')}\n];`
  )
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
  }
}

describe("the Quest's engines", () => {
  for (const [path, made] of [[TABLE, () => `${kinds()}\n`], [CHECKS, () => `${JSON.stringify(checks())}\n`]] as const) {
    it(`${path.split('/').pop()} says what the browser's kinds and synths do`, () => {
      const text = made()
      if (process.env.UPDATE_QUEST_ENGINES) writeFileSync(path, text)
      expect(existsSync(path), `${path} is missing: run UPDATE_QUEST_ENGINES=1 npx vitest run src/__tests__/quest-engines.spec.ts`).toBe(true)
      expect(readFileSync(path, 'utf8') === text, `${path} is stale: run UPDATE_QUEST_ENGINES=1 npx vitest run src/__tests__/quest-engines.spec.ts`).toBe(true)
    })
  }
})
