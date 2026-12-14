// GENERATED from crates/sim-wasm/src/lib.rs by scripts/gen-consts.ts. Do not edit:
// change the Rust and run `npm run gen:consts`.

/**
 * How car controls travel in a `Float32Array`: `[throttle, steer, handbrake, lift, powered, aimed,
 * aim yaw, aim pitch, boost, hop, bombsight]`, flags as 0 or 1.
 */
export const CONTROLS_LEN = 11

/**
 * How a car's state travels: `[x, y, z, qx, qy, qz, qw, vx, vy, vz, wx, wy, wz, steer, spin, tank,
 * firing, steer fraction]`; `tank` is NaN for a kind without one.
 */
export const CAR_STATE_LEN = 18
