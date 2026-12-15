import { TICK_RATE } from './consts'

/**
 * The wind, mirroring `crates/shared/src/wind.rs`: which way it blows at a server tick. The sim flies
 * helicopters in the Rust one; this one blows rain, smoke, trees, grass and clouds. `wind.spec.ts` holds
 * the two together.
 */

/** Which way the wind blows towards on average (radians from +X towards +Z), how far it veers either side, and over how long. */
export const WIND_HEADING = 0.3
const VEER = 0.6
const LOOP_SECONDS = 512
export const WIND_LOOP_TICKS = LOOP_SECONDS * TICK_RATE

/** Which way the wind blows at server tick `tick` (fractional between ticks), a unit `[x, z]`. */
export function wind(tick: number): [number, number] {
  const t = (((tick % WIND_LOOP_TICKS) + WIND_LOOP_TICKS) % WIND_LOOP_TICKS) / TICK_RATE
  const heading = WIND_HEADING + VEER * Math.sin((Math.PI * 2 * t) / LOOP_SECONDS)
  return [Math.cos(heading), Math.sin(heading)]
}

/** Which way the wind blows now, as the game last set it from the server's tick: what the scene is blown by. */
export const sceneWind: { blowing: readonly [number, number] } = { blowing: [1, 0] }
