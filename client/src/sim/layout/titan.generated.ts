// GENERATED from crates/sim-wasm/src/titan.rs by scripts/gen-consts.ts. Do not edit:
// change the Rust and run `npm run gen:consts`.

/**
 * Where each thing a frame says starts in `TitanFrames`' numbers, as `render/titan.ts` reads them.
 * Every part (`client_core::titan::Part`, in `Posed`'s order: the torso, the head, then the left arm
 * and leg's shoulder armour, upper arm, forearm, fist, thigh, shin and foot, then the right's), each where
 * it is and how it is turned in the hull's frame, x, y, z and x, y, z, w.
 */
export const PARTS = 0

/** How many numbers each part takes. */
export const PART = 7

/** The middle of each fist (left, right), x, y, z in the hull's frame, metres, where the arm reaches. */
export const FISTS = 112

/**
 * The gun's line: the point on it abreast of its fist and the way it points, x, y, z and x, y, z in the
 * hull's frame.
 */
export const GUN = 118

/**
 * Its thrusters' nozzles, on its back (left, right) and behind its calves (left, right): the middle of each
 * one's mouth and the way its flame goes, x, y, z and x, y, z in the hull's frame.
 */
export const NOZZLES = 124

/** How many nozzles it has. */
export const NOZZLE_COUNT = 4

/** The underside of each foot from the middle of the hull, x, y, z along the world's axes, metres. */
export const SOLES = 148

/** Whether each hand is closed, 1 or 0. */
export const CLOSED = 154

/** Whether each foot came down this frame, 1 or 0. */
export const FEET_DOWN = 156

/** How fast it was coming down when it landed out of the air this frame, m/s; NaN when it did not. */
export const LANDED = 158

/** How far the gun's barrels are turned about its line, radians. */
export const BARRELS = 159

/** How its head is turned from the hull, yaw and pitch, radians. */
export const HEAD = 160

/** Where its searchlight shines from and the way it points, x, y, z and x, y, z in the hull's frame. */
export const LAMP = 162

/** How many numbers a frame is. */
export const LEN = 168
