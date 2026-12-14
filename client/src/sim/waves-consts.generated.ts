// GENERATED from crates/shared/src/waves.rs by scripts/gen-consts.ts. Do not edit:
// change the Rust and run `npm run gen:consts`.

/** The waves die away towards the shore: none shallower than the first depth, metres, all of them deeper than the second. */
export const SHORE_DEPTHS = [0.3, 2.5] as const

/**
 * How wide open water must be for a swell to rise on it, in its wavelengths: none on water narrower
 * than the first, the whole swell on water wider than the second. Waves grow with the open water the
 * wind has to raise them over, so a pond has only the chop, a lake the shorter swells and the sea all of them.
 */
export const FETCH = [2.0, 8.0] as const

/** Open water this wide, metres, carries every swell: the sea, and what a world stores for it. */
export const OPEN_SEA = 1020.0

/** The loop, seconds and ticks. */
export const LOOP_SECONDS = 64

/**
 * White water: where a river runs fast its surface stands in waves, crests across the current. The
 * waves themselves are part of the river's level (the importer shapes it, WATER.md#a-rivers-surface) and stay
 * where they are; this is how they surge, rising and falling in place. The surge is this high
 * (metres, half crest to trough) where the current runs at the second speed, m/s, and there is none
 * below the first, which is also where the standing waves start.
 */
export const CHURN_HEIGHT = 0.1
export const CHURN_SPEEDS = [1.2, 2.6] as const
