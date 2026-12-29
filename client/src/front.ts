/**
 * A battle (GAME-MODES.md#the-battle), as the client hears of it: the bases and the points between them, who
 * holds each, the clock, and where the player's own side has its vehicles. The server says it all in
 * one `front` message; nothing is worked out here.
 */

import type { ServerMessage } from '@/net/codec'
import { DROP_AWAY, DROP_COMING, DROP_NONE, DROP_READY, TEAM_BLUE, TEAM_RED } from '@/sim/consts'

export type Front = Extract<ServerMessage, { type: 'front' }>

/** What a battle has cost each side, with the player's own share of it and the merit it has earned them (GAME-MODES.md#ranks). */
export type Toll = Extract<ServerMessage, { type: 'toll' }>

/** What the HUD and the maps show of it: the message, and the side the player is on. */
export interface FrontView extends Front {
  side: number
}

/** A side a player may ask for as they join, as the server's `side=` takes it. */
export type SideName = 'blue' | 'red'

/** The colours the sides are drawn in, on the bar and the maps: their outfits'. */
export const SIDE_COLORS: Record<number, number> = { [TEAM_BLUE]: 0x3a86ff, [TEAM_RED]: 0xff5a5f }
/** What nobody holds. */
export const NOBODY = 0x9aa5ad
/** A ring round what is fought over, and one blinking round what the enemy is on its way to. */
export const FOUGHT = 0xf3a712
/** Whether a ring that blinks shows at `now` ms. */
export const blinks = (now: number) => now % 900 < 550


/** How the air drop of the reader's side stands (GAME-MODES.md#the-air-drop), in the words of the button that calls it, and whether it can be; null in a battle without one. */
export function dropWords({ drop, dropLeft }: Pick<Front, 'drop' | 'dropLeft'>): { words: string; ready: boolean } | null {
  if (drop === DROP_NONE) return null
  if (drop === DROP_READY) return { words: 'Air drop', ready: true }
  if (drop === DROP_COMING) return { words: `Air drop ${clock(dropLeft)}`, ready: false }
  return { words: drop === DROP_AWAY ? 'No plane yet' : 'Air drop used', ready: false }
}

/** `seconds` as minutes and seconds, 1:05. */
export const clock = (seconds: number) => `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`

/** What side `team` of the battle `front` is called; without one, by its colour. */
export const sideName = (team: number, front?: Front | null) => (team === TEAM_BLUE ? (front?.blue ?? 'Blue') : team === TEAM_RED ? (front?.red ?? 'Red') : `Team ${team}`)

export const sideColor = (team: number) => SIDE_COLORS[team] ?? NOBODY
/** The side `team` fights in a battle: 0 for a team that is neither. */
export const enemyOf = (team: number) => (team === TEAM_BLUE ? TEAM_RED : team === TEAM_RED ? TEAM_BLUE : 0)
export const sideOf = (team: number): SideName | null => (team === TEAM_BLUE ? 'blue' : team === TEAM_RED ? 'red' : null)
