// GENERATED from crates/shared/src/replicated.rs by its tests. Do not edit: change the Rust and
// run `UPDATE_PARITY=1 cargo test -p shared`. What each component means is documented there.

/** What a field's integer counts (`UNITS` in the Rust): how the client turns it into its own units, and blends it. */
export type Unit = 'cm' | 'mrad' | 'quat' | 'axis' | 'byte' | 'dm'

export interface ItemSlot {
  item: number
  count: number
  ammo: number
}

export interface Place {
  x: number
  y: number
  z: number
}

export interface Heading {
  yaw: number
}

export interface Look {
  pitch: number
}

export interface Motion {
  vy: number
  knock_x: number
  knock_z: number
}

export interface Orientation {
  qx: number
  qy: number
  qz: number
}

export interface Steer {
  steer: number
  throttle: number
  slip: number
}

export interface Flags {
  flags: number
  stance: number
  held: number
}

export interface Drive {
  vx: number
  vy: number
  vz: number
  wx: number
  wy: number
  wz: number
  steer: number
  spin: number
}

export interface Vitals {
  hp: number
  progress: number
  spent: number
  winded: number
  parts: number[]
  down: number
  strain: number
  breath: number
  ghost: number
  block: number
  wanted: number
}

export interface Velocity {
  vx: number
  vy: number
  vz: number
}

export interface Turret {
  yaw: number
  pitch: number
  shots: number
  range: number
  heat: number
  flags: number
}

export interface Thrust {
  air: number
  flags: number
}

export interface Titan {
  lx: number
  ly: number
  lz: number
  rx: number
  ry: number
  rz: number
  flx: number
  fly: number
  flz: number
  frx: number
  fry: number
  frz: number
  flags: number
  step: number
  weight: number
  head_yaw: number
  head_pitch: number
}

export interface Hotbar {
  slots: ItemSlot[]
}

export interface Arms {
  shots: number
  heat: number
  rear_heat: number
  bombs: number
  flags: number
}

export interface Struck {
  count: number
  part: number
  amount: number
  yaw: number
  x: number
  y: number
  z: number
}

export interface Health {
  hp: number
}

export interface Kind {
  kind: number
}

export interface Projectile {
  kind: number
}

export interface Pickup {
  item: number
}

export interface Seated {
  vehicle: number
  seat: number
  step: number
}

export interface Fuel {
  level: number
}

export interface Damage {
  parts: number[]
}

export interface Limbs {
  lost: number
}

export interface Carry {
  what: number
}

export interface Pintle {
  yaw: number
  pitch: number
  shots: number
  heat: number
  flags: number
}

export interface Fell {
  style: number
}

export interface Sub {
  tubes: number
  scope: number
  flags: number
}

export interface Lifted {
  lift: number
  chair: number
  seat: number
}

export interface Held {
  vehicle: number
  hand: number
}

export interface Doors {
  left: number
  right: number
  back: number
  gone: number
}

export interface Reach {
  lx: number
  ly: number
  lz: number
  rx: number
  ry: number
  rz: number
  flags: number
}

export interface Gripped {
  ape: number
  left: number
  right: number
  anchor: number
}

export interface Side {
  team: number
}

export interface Bend {
  qx: number
  qy: number
  qz: number
}

export interface Swing {
  wx: number
  wy: number
  wz: number
}

/** An entity as it is replicated: the components it has. */
export interface Components {
  place?: Place
  heading?: Heading
  look?: Look
  motion?: Motion
  orientation?: Orientation
  steer?: Steer
  flags?: Flags
  drive?: Drive
  vitals?: Vitals
  velocity?: Velocity
  turret?: Turret
  thrust?: Thrust
  titan?: Titan
  hotbar?: Hotbar
  arms?: Arms
  struck?: Struck
  health?: Health
  kind?: Kind
  projectile?: Projectile
  pickup?: Pickup
  seated?: Seated
  fuel?: Fuel
  damage?: Damage
  limbs?: Limbs
  carry?: Carry
  pintle?: Pintle
  fell?: Fell
  sub?: Sub
  lifted?: Lifted
  held?: Held
  doors?: Doors
  reach?: Reach
  gripped?: Gripped
  side?: Side
  bend?: Bend
  swing?: Swing
}

export type ComponentName = keyof Components

/** A field, in wire order: its unit if it has one, and the struct's fields if it holds a list of structs. */
export interface FieldSchema {
  name: string
  unit?: Unit
  struct?: readonly FieldSchema[]
}

/** Every component in wire-id order: its bit, whether it is sent as a difference and only to its owner, and its fields. */
export const SCHEMA: readonly { id: number; name: ComponentName; diff: boolean; owner: boolean; fields: readonly FieldSchema[] }[] = [
  { id: 0, name: 'place', diff: true, owner: false, fields: [{ name: 'x', unit: 'cm' }, { name: 'y', unit: 'cm' }, { name: 'z', unit: 'cm' }] },
  { id: 1, name: 'heading', diff: true, owner: false, fields: [{ name: 'yaw', unit: 'mrad' }] },
  { id: 2, name: 'look', diff: true, owner: false, fields: [{ name: 'pitch', unit: 'mrad' }] },
  { id: 3, name: 'motion', diff: true, owner: false, fields: [{ name: 'vy', unit: 'cm' }, { name: 'knock_x', unit: 'cm' }, { name: 'knock_z', unit: 'cm' }] },
  { id: 4, name: 'orientation', diff: true, owner: false, fields: [{ name: 'qx', unit: 'quat' }, { name: 'qy', unit: 'quat' }, { name: 'qz', unit: 'quat' }] },
  { id: 5, name: 'steer', diff: true, owner: false, fields: [{ name: 'steer', unit: 'axis' }, { name: 'throttle', unit: 'axis' }, { name: 'slip', unit: 'axis' }] },
  { id: 6, name: 'flags', diff: false, owner: false, fields: [{ name: 'flags' }, { name: 'stance' }, { name: 'held' }] },
  { id: 7, name: 'drive', diff: false, owner: true, fields: [{ name: 'vx', unit: 'cm' }, { name: 'vy', unit: 'cm' }, { name: 'vz', unit: 'cm' }, { name: 'wx', unit: 'mrad' }, { name: 'wy', unit: 'mrad' }, { name: 'wz', unit: 'mrad' }, { name: 'steer', unit: 'mrad' }, { name: 'spin', unit: 'mrad' }] },
  { id: 8, name: 'vitals', diff: false, owner: true, fields: [{ name: 'hp' }, { name: 'progress', unit: 'byte' }, { name: 'spent' }, { name: 'winded' }, { name: 'parts' }, { name: 'down' }, { name: 'strain' }, { name: 'breath', unit: 'byte' }, { name: 'ghost' }, { name: 'block' }, { name: 'wanted' }] },
  { id: 9, name: 'velocity', diff: true, owner: false, fields: [{ name: 'vx', unit: 'cm' }, { name: 'vy', unit: 'cm' }, { name: 'vz', unit: 'cm' }] },
  { id: 10, name: 'turret', diff: false, owner: false, fields: [{ name: 'yaw', unit: 'mrad' }, { name: 'pitch', unit: 'mrad' }, { name: 'shots' }, { name: 'range', unit: 'dm' }, { name: 'heat', unit: 'byte' }, { name: 'flags' }] },
  { id: 11, name: 'thrust', diff: false, owner: false, fields: [{ name: 'air', unit: 'byte' }, { name: 'flags' }] },
  { id: 12, name: 'titan', diff: false, owner: false, fields: [{ name: 'lx', unit: 'cm' }, { name: 'ly', unit: 'cm' }, { name: 'lz', unit: 'cm' }, { name: 'rx', unit: 'cm' }, { name: 'ry', unit: 'cm' }, { name: 'rz', unit: 'cm' }, { name: 'flx', unit: 'cm' }, { name: 'fly', unit: 'cm' }, { name: 'flz', unit: 'cm' }, { name: 'frx', unit: 'cm' }, { name: 'fry', unit: 'cm' }, { name: 'frz', unit: 'cm' }, { name: 'flags' }, { name: 'step' }, { name: 'weight', unit: 'byte' }, { name: 'head_yaw', unit: 'mrad' }, { name: 'head_pitch', unit: 'mrad' }] },
  { id: 13, name: 'hotbar', diff: false, owner: true, fields: [{ name: 'slots', struct: [{ name: 'item' }, { name: 'count' }, { name: 'ammo' }] }] },
  { id: 14, name: 'arms', diff: false, owner: false, fields: [{ name: 'shots' }, { name: 'heat', unit: 'byte' }, { name: 'rear_heat', unit: 'byte' }, { name: 'bombs' }, { name: 'flags' }] },
  { id: 15, name: 'struck', diff: false, owner: false, fields: [{ name: 'count' }, { name: 'part' }, { name: 'amount' }, { name: 'yaw', unit: 'mrad' }, { name: 'x', unit: 'cm' }, { name: 'y', unit: 'cm' }, { name: 'z', unit: 'cm' }] },
  { id: 16, name: 'health', diff: false, owner: false, fields: [{ name: 'hp' }] },
  { id: 17, name: 'kind', diff: false, owner: false, fields: [{ name: 'kind' }] },
  { id: 18, name: 'projectile', diff: false, owner: false, fields: [{ name: 'kind' }] },
  { id: 19, name: 'pickup', diff: false, owner: false, fields: [{ name: 'item' }] },
  { id: 20, name: 'seated', diff: false, owner: false, fields: [{ name: 'vehicle' }, { name: 'seat' }, { name: 'step', unit: 'byte' }] },
  { id: 21, name: 'fuel', diff: false, owner: false, fields: [{ name: 'level', unit: 'byte' }] },
  { id: 22, name: 'damage', diff: false, owner: false, fields: [{ name: 'parts' }] },
  { id: 23, name: 'limbs', diff: false, owner: false, fields: [{ name: 'lost' }] },
  { id: 24, name: 'carry', diff: false, owner: false, fields: [{ name: 'what' }] },
  { id: 25, name: 'pintle', diff: false, owner: false, fields: [{ name: 'yaw', unit: 'mrad' }, { name: 'pitch', unit: 'mrad' }, { name: 'shots' }, { name: 'heat', unit: 'byte' }, { name: 'flags' }] },
  { id: 26, name: 'fell', diff: false, owner: false, fields: [{ name: 'style' }] },
  { id: 27, name: 'sub', diff: false, owner: false, fields: [{ name: 'tubes' }, { name: 'scope', unit: 'mrad' }, { name: 'flags' }] },
  { id: 28, name: 'lifted', diff: false, owner: false, fields: [{ name: 'lift' }, { name: 'chair' }, { name: 'seat' }] },
  { id: 29, name: 'held', diff: false, owner: false, fields: [{ name: 'vehicle' }, { name: 'hand' }] },
  { id: 30, name: 'doors', diff: false, owner: false, fields: [{ name: 'left', unit: 'byte' }, { name: 'right', unit: 'byte' }, { name: 'back', unit: 'byte' }, { name: 'gone' }] },
  { id: 31, name: 'reach', diff: false, owner: false, fields: [{ name: 'lx', unit: 'cm' }, { name: 'ly', unit: 'cm' }, { name: 'lz', unit: 'cm' }, { name: 'rx', unit: 'cm' }, { name: 'ry', unit: 'cm' }, { name: 'rz', unit: 'cm' }, { name: 'flags' }] },
  { id: 32, name: 'gripped', diff: false, owner: false, fields: [{ name: 'ape' }, { name: 'left' }, { name: 'right' }, { name: 'anchor' }] },
  { id: 33, name: 'side', diff: false, owner: false, fields: [{ name: 'team' }] },
  { id: 34, name: 'bend', diff: true, owner: false, fields: [{ name: 'qx', unit: 'quat' }, { name: 'qy', unit: 'quat' }, { name: 'qz', unit: 'quat' }] },
  { id: 35, name: 'swing', diff: false, owner: true, fields: [{ name: 'wx', unit: 'mrad' }, { name: 'wy', unit: 'mrad' }, { name: 'wz', unit: 'mrad' }] },
]
