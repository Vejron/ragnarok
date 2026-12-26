/** What the minimap marks besides the player: allies where they are, and where others just fired. */

import { KIND_AMBULANCE, KIND_POLICE_CAR, KIND_POLICE_VAN } from './net/codec'

/** One mark, in world metres (x east, z south). */
export interface Blip {
  x: number
  z: number
  /** CSS colour. */
  color: string
  /** An ally, shown while in view, someone who fired, the golf ball the player last struck or the disc they last threw, or a police car or an ambulance in view. */
  kind: 'ally' | 'shot' | 'ball' | 'disc' | 'police' | 'ambulance'
  /** 1 when new, falling to 0 as it goes. */
  strength: number
}

/** How long a shot stays on the map, ms, and how many are kept. */
export const SHOT_MS = 4000
export const MAX_SHOTS = 24
/** A shot fired by nobody known (a shell or a rocket) this near the player is taken to be theirs. */
export const OWN_SHOT_RADIUS = 10
/** A disc first seen within this of where the player threw one (metres), this soon after (ms), is theirs. */
export const DISC_CLAIM_RADIUS = 5
export const DISC_CLAIM_MS = 600
/** Shots this close together, by the same shooter, are one mark. */
const SAME_MARK = 5

/** Who a mark is for: the colours and sides the profiles say. */
export interface Sides {
  /** The colour of the side of a battle a player is on, which their marks wear whoever looks; null for one on neither. */
  battleColorOf(id: number): string | null
  colorOf(id: number): string
  isBot(id: number): boolean
  allies(a: number, b: number): boolean
}

export const BOT_COLOR = '#e63946'
export const UNKNOWN_COLOR = '#ff9f1c'
/** An ally's mark where there is no battle, whose sides have colours of their own (`SIDE_COLORS`). */
export const ALLY_COLOR = '#2ec4b6'
/** A police car's or a police van's mark, the blue of its stripe, and an ambulance's, the red of its own. */
export const POLICE_COLOR = '#2456c8'
export const AMBULANCE_COLOR = '#d62839'

/**
 * A mark for every police car and ambulance among `vehicles` (those replicated to this client, as
 * drawn) that is not a wreck: the map shows the law coming, and help.
 */
export function emergencyBlips(vehicles: Iterable<{ kind: number; x: number; z: number; hp: number }>): Blip[] {
  const blips: Blip[] = []
  for (const { kind, x, z, hp } of vehicles) {
    if (hp <= 0) continue
    if (kind === KIND_POLICE_CAR || kind === KIND_POLICE_VAN) blips.push({ x, z, color: POLICE_COLOR, kind: 'police', strength: 1 })
    else if (kind === KIND_AMBULANCE) blips.push({ x, z, color: AMBULANCE_COLOR, kind: 'ambulance', strength: 1 })
  }
  return blips
}

export class Blips {
  private shots: { shooter: number; x: number; z: number; at: number }[] = []
  /** The projectile id of the golf ball the player last struck, marked while it is about. */
  golfBall: number | null = null
  /** The projectile id of the disc golf disc the player last threw, marked while it is about. */
  disc: number | null = null
  /** A throw of the player's whose disc has not been seen yet: where it left the hand, and until when (ms) a disc first seen near there is taken to be it. */
  private thrown: { x: number; y: number; z: number; until: number } | null = null

  clear() {
    this.shots = []
    this.golfBall = null
    this.disc = null
    this.thrown = null
  }

  /**
   * The player threw a disc from `(x, y, z)` at `now`. Its projectile may only be drawn a frame or two
   * later, so the next disc first seen near there is theirs (`sawDisc`).
   */
  threwDisc(x: number, y: number, z: number, now: number) {
    this.disc = null
    this.thrown = { x, y, z, until: now + DISC_CLAIM_MS }
  }

  /** Whether a disc the player threw has yet to be seen, at `now`. */
  awaitingDisc(now: number): boolean {
    return this.thrown !== null && now <= this.thrown.until
  }

  /** Disc `id` was first drawn at `(x, y, z)` at `now`: the player's, if they have just thrown one from near there. Says whether it is. */
  sawDisc(id: number, x: number, y: number, z: number, now: number): boolean {
    const thrown = this.thrown
    if (!thrown || now > thrown.until || Math.hypot(x - thrown.x, y - thrown.y, z - thrown.z) > DISC_CLAIM_RADIUS) return false
    this.disc = id
    this.thrown = null
    return true
  }

  /** `shooter` fired from `(x, z)` at `now`; 0 when nobody is known, as for a shell or a rocket. */
  fired(shooter: number, x: number, z: number, now: number) {
    const near = this.shots.find((shot) => shot.shooter === shooter && Math.hypot(shot.x - x, shot.z - z) < SAME_MARK)
    if (near) Object.assign(near, { x, z, at: now })
    else this.shots.push({ shooter, x, z, at: now })
    if (this.shots.length > MAX_SHOTS) this.shots.shift()
  }

  /**
   * The marks at `now` for player `localId` at `(x, z)`: `allies` where they stand, and every shot
   * not by them or their side.
   */
  view(now: number, localId: number | null, x: number, z: number, allies: readonly { id: number; x: number; z: number }[], sides: Sides): Blip[] {
    this.shots = this.shots.filter((shot) => now - shot.at < SHOT_MS)
    const blips: Blip[] = allies.map((ally) => ({ x: ally.x, z: ally.z, color: sides.battleColorOf(ally.id) ?? ALLY_COLOR, kind: 'ally', strength: 1 }))
    for (const shot of this.shots) {
      if (shot.shooter === localId) continue
      if (shot.shooter === 0 && Math.hypot(shot.x - x, shot.z - z) < OWN_SHOT_RADIUS) continue
      if (localId !== null && shot.shooter !== 0 && sides.allies(localId, shot.shooter)) continue
      const color = shot.shooter === 0 ? UNKNOWN_COLOR : (sides.battleColorOf(shot.shooter) ?? (sides.isBot(shot.shooter) ? BOT_COLOR : sides.colorOf(shot.shooter)))
      blips.push({ x: shot.x, z: shot.z, color, kind: 'shot', strength: 1 - (now - shot.at) / SHOT_MS })
    }
    return blips
  }
}
