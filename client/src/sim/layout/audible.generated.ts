// GENERATED from crates/sim-wasm/src/audible.rs by scripts/gen-consts.ts. Do not edit:
// change the Rust and run `npm run gen:consts`.

/**
 * How many numbers a voice record holds: id, kind, flags (`audible::heard`), where it is heard
 * (three, the ear for the listener's own), rpm, load, engine, stutter, chop, chop level, chop tone,
 * squeal, squeal Hz, ground, ground Hz, the grit's rate, level, Hz, ring and length, hiss, grind, fire
 * and the crackle's level.
 */
export const VOICE = 26

/**
 * How many numbers a held record holds: id, sound (0 motor, 1 whistle, 2 bomb, 3 siren, 4 air raid), flags,
 * where it is (three), Hz and level.
 */
export const HELD = 8
