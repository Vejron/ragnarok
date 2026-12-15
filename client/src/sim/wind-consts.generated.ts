// GENERATED from crates/shared/src/wind.rs by scripts/gen-consts.ts. Do not edit:
// change the Rust and run `npm run gen:consts`.

/** Which way the wind blows towards, radians from +X towards +Z: with the main swell. */
export const HEADING = 0.3

/** How far it veers either side of that, radians, and how long it takes to swing there and back, seconds. */
export const VEER = 0.6
export const LOOP_SECONDS = 512

/**
 * How hard the wind blows over the land, m/s, and how far its gusts take it either side of that, as a
 * share. A helicopter flies in it (the sim's `vehicle::flight`); the client has no need of it.
 */
export const SPEED = 6.0
export const GUSTS = 0.3
