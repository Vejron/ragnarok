import { describe, expect, it } from 'vitest'
import { EngineSynth, type SynthSpec } from '@/sound/enginesynth'
import { GritSynth } from '@/sound/gritsynth'
import { KIND_HELI, KIND_ION, KIND_JEEP, KIND_MISSILE, KIND_SNOWMOBILE, KIND_TANK, KIND_TECHNICAL } from '@/sim/consts'
import { soundOf, type Motor } from '@/render/looks'

/** The engine kind `kind` carries, as `looks::engines` has it. */
const synthOf = (kind: number) => (soundOf(kind).engine as Motor).synth
const METEOR_V12 = synthOf(KIND_TANK)
const TWO_STROKE_TWIN = synthOf(KIND_SNOWMOBILE)
const DIESEL_FOUR = synthOf(KIND_TECHNICAL)
/** A loud V8: the jeep's, with a shorter pipe and much more crackle. */
const PETROL_V8 = { ...synthOf(KIND_JEEP), crackle: 0.9, pipe: 1.1, body: 400 }
const TURBOSHAFT = synthOf(KIND_HELI)
const ROCKET = synthOf(KIND_MISSILE)
const ION_ENGINES = synthOf(KIND_ION)

const RATE = 48000

/** `seconds` of `spec` at `rpm` and `load`, in 128-sample blocks as the worklet renders, after a second to settle. */
function render(spec: SynthSpec, redline: number, rpm: number, load: number, seconds = 0.5, seed = 1) {
  const synth = new EngineSynth(spec, redline, RATE, seed)
  const block = new Float32Array(128)
  for (let i = 0; i < RATE / 128; i++) synth.render(block, rpm, load)
  const out = new Float32Array(Math.round((RATE * seconds) / 128) * 128)
  for (let at = 0; at < out.length; at += 128) {
    synth.render(block, rpm, load)
    out.set(block, at)
  }
  return out
}

/** The lag, in samples, within `[low, high]` at which `x` best matches itself. */
function period(x: Float32Array, low: number, high: number) {
  let best = low
  let most = -Infinity
  for (let lag = low; lag <= high; lag++) {
    let sum = 0
    for (let i = 0; i + lag < x.length; i++) sum += x[i]! * x[i + lag]!
    if (sum > most) {
      most = sum
      best = lag
    }
  }
  return best
}

const rms = (x: Float32Array) => Math.sqrt(x.reduce((sum, v) => sum + v * v, 0) / x.length)

describe('EngineSynth', () => {
  it('fires at the rate its cylinders and revs give', () => {
    // An even V12 four-stroke at 1800 rpm fires 30 × 12 / 2 = 180 times a second; a twin two-stroke at
    // 6000 rpm, 100 × 2 = 200.
    for (const [spec, rpm, hz] of [
      [{ ...METEOR_V12, imbalance: 0, jitter: 0 }, 1800, 180],
      [{ ...TWO_STROKE_TWIN, imbalance: 0, jitter: 0 }, 6000, 200],
      [{ ...DIESEL_FOUR, imbalance: 0, jitter: 0 }, 2400, 80],
    ] as const) {
      const x = render(spec, 8000, rpm, 0.7)
      const expected = RATE / hz
      expect(Math.abs(period(x, Math.round(expected * 0.6), Math.round(expected * 1.4)) - expected) / expected).toBeLessThan(0.04)
    }
  })

  it('is the same every time for a seed, and different for another', () => {
    expect(render(PETROL_V8, 7200, 3000, 0.5, 0.1, 3)).toEqual(render(PETROL_V8, 7200, 3000, 0.5, 0.1, 3))
    expect(render(PETROL_V8, 7200, 3000, 0.5, 0.1, 3)).not.toEqual(render(PETROL_V8, 7200, 3000, 0.5, 0.1, 4))
  })

  it('never clips or breaks, from standstill to past the redline, on and off the throttle', () => {
    for (const [spec, redline] of [[METEOR_V12, 2550], [PETROL_V8, 7200], [TWO_STROKE_TWIN, 8200], [TURBOSHAFT, 30000], [ROCKET, 6000], [ION_ENGINES, 2600]] as const) {
      for (const rpm of [0, redline * 0.3, redline * 1.2])
        for (const load of [0, 1]) {
          const x = render(spec, redline, rpm, load, 0.1)
          expect(x.every((v) => Number.isFinite(v) && Math.abs(v) < 1)).toBe(true)
        }
    }
    // Stopped, it is silent.
    expect(rms(render(METEOR_V12, 2550, 0, 0, 0.1))).toBeLessThan(1e-3)
  })
})

describe('GritSynth', () => {
  it('is silent with no grains and crunches with them', () => {
    const synth = new GritSynth(RATE)
    const out = new Float32Array(RATE / 4)
    synth.render(out, { rate: 0, level: 1, hz: 2000, ring: 0.6, length: 3 })
    expect(rms(out)).toBeLessThan(1e-4)
    synth.render(out, { rate: 300, level: 0.6, hz: 2600, ring: 0.6, length: 3 })
    expect(rms(out)).toBeGreaterThan(0.01)
    expect(out.every((v) => Number.isFinite(v) && Math.abs(v) < 1)).toBe(true)
  })

  it('stays stable at the edges of its range', () => {
    const synth = new GritSynth(RATE)
    const out = new Float32Array(RATE / 4)
    synth.render(out, { rate: 2000, level: 1, hz: 20000, ring: 2, length: 50 })
    expect(out.every((v) => Number.isFinite(v) && Math.abs(v) < 1)).toBe(true)
  })
})
