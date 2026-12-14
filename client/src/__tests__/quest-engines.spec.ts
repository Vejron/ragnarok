import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { describe, expect, it } from 'vitest'
import { soundOf, type Motor } from '@/render/looks'
import { EngineSynth } from '@/sound/enginesynth'
import { GritSynth, type Grit } from '@/sound/gritsynth'
import { KIND_HELI, KIND_ION, KIND_JEEP, KIND_SNOWMOBILE, KIND_STRV122 } from '@/net/codec'

// Both clients hear each kind's engine from one table (`looks::engines`); the Quest makes the sound in Rust
// (`crates/quest/src/synth.rs`), held to the browser's by what the browser's synths give for the same
// inputs, written here. This spec fails when the file no longer says what the browser does;
// `UPDATE_QUEST_ENGINES=1 npx vitest run src/__tests__/quest-engines.spec.ts` writes them again.

/** The browser's own results the Quest's synths are held to. */
const CHECKS = resolve(process.cwd(), '../crates/quest/src/engines.checks.generated.json')
const RATE = 48_000

const round = (value: number) => Math.round(value * 1e6) / 1e6 || 0

const motor = (kind: number) => soundOf(kind).engine as Motor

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
  for (const [path, made] of [[CHECKS, () => `${JSON.stringify(checks())}\n`]] as const) {
    it(`${path.split('/').pop()} says what the browser's synths do`, () => {
      const text = made()
      if (process.env.UPDATE_QUEST_ENGINES) writeFileSync(path, text)
      expect(existsSync(path), `${path} is missing: run UPDATE_QUEST_ENGINES=1 npx vitest run src/__tests__/quest-engines.spec.ts`).toBe(true)
      expect(readFileSync(path, 'utf8') === text, `${path} is stale: run UPDATE_QUEST_ENGINES=1 npx vitest run src/__tests__/quest-engines.spec.ts`).toBe(true)
    })
  }
})
