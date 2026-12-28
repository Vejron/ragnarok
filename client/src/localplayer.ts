import type { Entity } from './entities/units'
import { CARRY_BACKPACK, CARRY_LAMP, CARRY_PARCEL, CARRY_SKIS, GHOST_BLOCK_NONE, PLAYER_MAX_HP, RESPAWN_TICKS, STANCE_FORM, STANCE_GHOST, TICK_MS } from './sim/consts'
import { emptyHotbar, HOTBAR_SLOTS, ITEM_NONE, type ItemSlot } from './sim/items'

const NOTHING: ItemSlot = { item: ITEM_NONE, count: 0, ammo: 0 }

/**
 * What the server tells the local player of themself alone, from their own entity's `[owner]`
 * components: their health and what they carry. One `reset` puts it all back.
 */
export class LocalPlayer {
  /** Zero is dead. */
  hp = PLAYER_MAX_HP
  /** `performance.now()` when they died, or null while alive. */
  diedAt: number | null = null
  hotbar: ItemSlot[] = emptyHotbar()
  /** How far a reload or a bandage has got. */
  progress = 0
  /** They carry the backpack, as their own `carry` last said: they walk faster. */
  carrying = false
  /** Carries a delivery's parcel (GAME-MODES.md#deliveries). */
  parcel = false
  /** They wear skis, as their own `carry` last said. */
  onSkis = false
  /** Their headlamp is on, as their own `carry` last said. */
  lamp = false
  /** Air left, 0..1 (`Vitals::breath`): less than 1 under the water and while getting it back. */
  breath = 1
  /** Whole seconds left as a ghost (`Vitals::ghost`), 0 when they are not one (SOLDIER.md#ghosts). */
  ghostLeft = 0
  /** How wanted by the police they are (`Vitals::wanted`, TRAFFIC.md#emergency-services): the stars, 0 to 5, and whether no police see them now. */
  wanted = 0
  unseen = false
  /** Why the ghost may not take shape here and now (`GHOST_BLOCK_*`). */
  ghostBlock = GHOST_BLOCK_NONE
  /** Flying as a ghost, as their own stance says. */
  ghost = false
  /** A ghost taking shape again, as their own stance says. */
  forming = false

  get alive() {
    return this.hp > 0
  }

  reset() {
    this.hp = PLAYER_MAX_HP
    this.diedAt = null
    this.hotbar = emptyHotbar()
    this.progress = 0
    this.carrying = false
    this.parcel = false
    this.onSkis = false
    this.lamp = false
    this.breath = 1
    this.ghostLeft = 0
    this.wanted = 0
    this.unseen = false
    this.ghostBlock = GHOST_BLOCK_NONE
    this.ghost = false
    this.forming = false
  }

  /** Takes what their own entity says now. */
  receive(own: Entity, now: number) {
    if (own.vitals) {
      this.setHealth(own.vitals.hp, now)
      this.progress = own.vitals.progress
      this.breath = own.vitals.breath / 255
      this.ghostLeft = own.vitals.ghost
      this.wanted = own.vitals.wanted & 7
      this.unseen = (own.vitals.wanted & 0x80) !== 0
      this.ghostBlock = own.vitals.block
    }
    this.ghost = own.flags?.stance === STANCE_GHOST
    this.forming = own.flags?.stance === STANCE_FORM
    if (own.hotbar) this.hotbar = [...own.hotbar.slots, ...emptyHotbar()].slice(0, HOTBAR_SLOTS)
    const worn = own.carry?.what ?? 0
    this.carrying = (worn & CARRY_BACKPACK) !== 0
    this.parcel = (worn & CARRY_PARCEL) !== 0
    this.onSkis = (worn & CARRY_SKIS) !== 0
    this.lamp = (worn & CARRY_LAMP) !== 0
  }

  private setHealth(hp: number, now: number) {
    if (hp === 0 && this.hp > 0) this.diedAt = now
    else if (hp > 0) this.diedAt = null
    this.hp = hp
  }

  /** What is in hotbar slot `slot`. */
  slot(slot: number): ItemSlot {
    return this.hotbar[slot] ?? NOTHING
  }

  /** Seconds until they are back, 0 while alive. */
  respawnIn(now: number) {
    return this.diedAt === null ? 0 : Math.max(0, (RESPAWN_TICKS * TICK_MS - (now - this.diedAt)) / 1000)
  }
}
