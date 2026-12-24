/**
 * Replicated entities in the game's units. Each field of a component names its unit in the Rust schema
 * (`UNITS` in `crates/shared/src/replicated.rs`), which says what the client turns it into and how it
 * blends between two snapshots:
 *
 * - `cm`, `mrad`, `quat` and `axis` are interpolated: positions, angles (the short way round), rotations
 *   (as a whole, normalised) and steering.
 * - Everything else (counters, flags, ids, health, gauges) is taken from the nearer snapshot.
 *
 * The converting and blending is Rust's, in the WASM (`client_core::entities`), which writes each entity
 * as numbers; the generated `readEntity` (`units.generated.ts`) reads them into an `Entity`. Nothing
 * knows any component by name, and a new component, or a new field, is converted, interpolated and read
 * as its units say.
 */

import type { Components } from '@/net/components.generated'

/** A rotation: a replicated quaternion's x, y, z with its `w` rebuilt. */
export interface Rotation {
  qx: number
  qy: number
  qz: number
  qw: number
}

/** An entity in the game's units: the components it has, every field scaled by its unit. */
export type Entity = Omit<Components, 'orientation' | 'bend'> & { orientation?: Rotation; bend?: Rotation }

/** A gun on a mount (`turret`), in the game's units: radians, and metres of range. */
export type Turret = NonNullable<Entity['turret']>
/** A gun on a turret's roof (`pintle`): radians from the turret, heat as 0..1. */
export type Pintle = NonNullable<Entity['pintle']>
export type Sub = NonNullable<Entity['sub']>
export type Titan = NonNullable<Entity['titan']>
/** A plane's pilot weapons and engine, or a hen's eggs (`arms`), heat as 0..1. */
export type Arms = NonNullable<Entity['arms']>
/**
 * The exact motion of the vehicle the local player drives, which its pose does not carry (`drive`, sent
 * to its driver alone): m/s, rad/s, the front wheels' angle (+ is right) and the yaw rate a tank has
 * ramped to (+ is clockwise).
 */
export type DriveState = NonNullable<Entity['drive']>
