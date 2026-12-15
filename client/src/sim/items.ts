/**
 * The items of `crates/shared/src/items.rs`. The table is built from `tables.generated.json`, which the
 * Rust tests write from the server's (`UPDATE_PARITY=1 cargo test -p shared parity`), and the `ITEM_*`
 * ids and constants are generated (`items-consts.generated.ts`).
 */

import { AIM_SPREAD_SCALE, BUTTON_ALT, ONE_ARM_SPREAD, TICK_RATE } from './consts'
import tables from './tables.generated.json'
import {
  HOTBAR_SLOTS, ITEM_NONE, ITEM_REVOLVER, ITEM_AK5, ITEM_GRENADE, ITEM_BANDAGE, ITEM_SNIPER, ITEM_GOLDEN_EGG,
  ITEM_SHOTGUN, ITEM_DRONE, ITEM_LOITER, ITEM_FLARE, ITEM_BRICKS, ITEM_CARL_GUSTAF, ITEM_AT_RIFLE, ITEM_DRIVER,
  ITEM_PUTTER, ITEM_DISC_DRIVER, ITEM_DISC_PUTTER,
} from './items-consts.generated'
export * from './items-consts.generated'

export type ItemKind = 'gun' | 'grenade' | 'heal' | 'drone' | 'flare' | 'build' | 'launcher' | 'club' | 'disc'

export interface ItemDef {
  name: string
  kind: ItemKind
  /** Held fire keeps shooting; otherwise each shot needs a fresh press. */
  auto: boolean
  /** Hitscan damage, or health restored by a heal. */
  damage: number
  cooldownTicks: number
  /** Rounds in a full magazine; zero for items that do not reload. */
  mag: number
  reloadTicks: number
  range: number
  /** Walking speed multiplier while aim is held with this gun in hand. */
  aimSpeed: number
  /** Can be scoped (aim held): first-person zoom, and the shot goes true along the look direction. */
  scope: boolean
  stack: number
  /** What the player holds it as: picks the pose and the model. */
  stance: 'rifle' | 'pistol' | 'hold' | 'shoulder'
  /** The `WEAPON_*` id its shot and kill events carry (`codec.ts`; not imported here, which would be a cycle). */
  weapon: number
  /** Fires a round that flies and hits on arrival, rather than a hitscan. */
  projectile: boolean
  /** Which gunshot sample a shot of it plays. */
  sound: 'rifle' | 'revolver' | 'sniper' | 'shotgun'
  /** Hitscan rays one trigger pull fires; each does `damage`. */
  pellets: number
  /** Full damage up to `falloffStart` metres, then down to `falloffMin` (a fraction) at `falloffEnd`. Mirrors `Falloff`. */
  falloffStart: number
  falloffEnd: number
  falloffMin: number
  /** The cone a bot's shots, or a shotgun's further pellets, scatter over, radians. Mirrors `spread`. */
  spread: number
  /** How each shot climbs the shooter's aim: up, to the left, and give or take either way, radians. Mirrors `Recoil`. */
  recoilRise: number
  recoilLeft: number
  recoilJitter: number
}

/** The server's rows, as the generated table has them. */
type ItemRow = ItemDef & { id: number }

const DEFS: Record<number, ItemDef> = Object.fromEntries(
  (tables.items as ItemRow[]).map(({ id, ...row }) => [id, row]),
)

/** What a soldier carries, a slot each, unless their player chose otherwise. */
export const STANDARD_LOADOUT: readonly number[] = tables.standardLoadout

/** The items a player can start with: all but what only a rooster gives. Mirrors `can_start_with`. */
export const LOADOUT_ITEMS: readonly number[] = Object.keys(DEFS).map(Number).filter((item) => item !== ITEM_GOLDEN_EGG)

/** The definition of `item`; undefined for an empty slot or an unknown id. */
export const itemDef = (item: number): ItemDef | undefined => DEFS[item]

/** The hitscan gun whose shots carry `weapon` in a shot event, or undefined (a tank shell, a rocket, a sniper round in flight...). */
export const hitscanGunFor = (weapon: number): ItemDef | undefined =>
  Object.values(DEFS).find((d) => d.kind === 'gun' && !d.projectile && d.weapon === weapon)

/** The item of the hitscan gun that fires `weapon`, for how its shot looks; undefined if none does. */
export const hitscanItemFor = (weapon: number): number | undefined => {
  const gun = hitscanGunFor(weapon)
  if (!gun) return undefined
  const found = Object.entries(DEFS).find(([, d]) => d === gun)
  return found ? Number(found[0]) : undefined
}

/** The damage of one round of `def` after it flew `distance` metres. Mirrors `Falloff::apply`: never under 1. */
export const falloffDamage = (def: ItemDef, distance: number): number => {
  if (def.damage === 0) return 0
  const span = def.falloffEnd - def.falloffStart
  const along = distance <= def.falloffStart ? 0 : span > 0 ? Math.min(1, (distance - def.falloffStart) / span) : 1
  return Math.max(1, Math.round(def.damage * (1 - (1 - def.falloffMin) * along)))
}

/** Walking speed multiplier for `item` in hand with `buttons`: a gun or a launcher slows its holder while aim is held. Mirrors `aim_speed_scale`. */
export const aimSpeedScale = (item: number, buttons: number): number => {
  const d = DEFS[item]
  return (d?.kind === 'gun' || d?.kind === 'launcher') && (buttons & BUTTON_ALT) !== 0 ? d.aimSpeed : 1
}

/** Whether `item` in hand leaves none for ski poles: anything that shoots. Mirrors `fills_hands`. */
export const fillsHands = (item: number): boolean => {
  const kind = DEFS[item]?.kind
  return kind === 'gun' || kind === 'launcher' || kind === 'flare'
}

/** Ticks a bandage takes to apply. */
/**
 * The cone a shotgun's further pellets scatter over, as the crosshair shows it; 0 for a gun of one round,
 * which a player fires true. Mirrors the server's `effective_spread`.
 */
export const pelletSpread = (def: ItemDef, aimHeld: boolean, oneArm: boolean): number => {
  if (def.pellets <= 1) return 0
  if (oneArm) return def.spread + ONE_ARM_SPREAD
  return aimHeld ? def.spread * AIM_SPREAD_SCALE : def.spread
}

export const BANDAGE_TICKS = 2 * TICK_RATE
export const GRENADE_FUSE_TICKS = 3 * TICK_RATE
/** FPV drones: how long one flies, how far from its pilot, and what its charge does. Mirrors `DRONE_*` in items.rs. */
export const DRONE_ENERGY_TICKS = 25 * TICK_RATE
/** Loitering drones, the same. Mirrors `LOITER_*` in items.rs. */
export const LOITER_ENERGY_TICKS = 60 * TICK_RATE
/** Flares: how long one burns and how fast it sinks under its parachute. Mirrors `FLARE_*` in items.rs. */
export const FLARE_BURN_TICKS = 20 * TICK_RATE
/** The most pitch the server will accept, radians. */
export const MAX_AIM_PITCH = 1.5

/** One hotbar slot as the server reports it. */
export interface ItemSlot {
  item: number
  count: number
  /** Rounds left in the magazine, for a gun. */
  ammo: number
}

export const emptyHotbar = (): ItemSlot[] => Array.from({ length: HOTBAR_SLOTS }, () => ({ item: ITEM_NONE, count: 0, ammo: 0 }))
