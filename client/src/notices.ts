import { NOTICE_ALARM, NOTICE_LOST, NOTICE_OBJECTIVE, NOTICE_ORDER, NOTICE_SAY, NOTICE_WON } from './net/codec'

/** A message, and what it is: something said, an order called out to the player's side of a front, or the enemy (`NOTICE_*`). */
export interface Message {
  text: string
  kind: number
}

/** What the scenario has to say, as drawn. */
export interface NoticeView {
  /** What to do now; empty when nothing. */
  objective: string
  /** Recent messages, oldest first. */
  messages: Message[]
  /** Just won or lost, and how. */
  outcome: { won: boolean; text: string } | null
  /** What the player has just earned in a battle and what for, newest first, and how strongly each shows, 0..1. */
  earned: { merit: number; what: string; alpha: number }[]
}

/** How long a message shows, ms, and how many at once; and how long a win or a loss shows. */
export const MESSAGE_MS = 6000
export const MESSAGES = 3
export const OUTCOME_MS = 8000
/** How long what was earned shows, ms, the end of it fading, and how many at once. */
export const EARNED_MS = 5000
const EARNED_FADE_MS = 600
export const EARNED = 5

/** The objective, the recent messages and the end of a world's scenario, from its `notice` messages. */
export class Notices {
  private objective = ''
  private messages: (Message & { at: number })[] = []
  private outcome: { won: boolean; text: string; at: number } | null = null
  private earnings: { merit: number; what: string; at: number }[] = []

  clear() {
    this.objective = ''
    this.messages = []
    this.outcome = null
    this.earnings = []
  }

  /** The player has earned `merit` in a battle for `what`. */
  earned(merit: number, what: string, now: number) {
    this.earnings = [{ merit, what, at: now }, ...this.earnings].slice(0, EARNED)
  }

  receive(kind: number, text: string, now: number) {
    if (kind === NOTICE_SAY || kind === NOTICE_ORDER || kind === NOTICE_ALARM) {
      this.messages.push({ text, kind, at: now })
      this.messages = this.messages.slice(-MESSAGES)
    } else if (kind === NOTICE_OBJECTIVE) {
      this.objective = text
    } else if (kind === NOTICE_WON || kind === NOTICE_LOST) {
      this.objective = ''
      this.outcome = { won: kind === NOTICE_WON, text, at: now }
    }
  }

  view(now: number): NoticeView {
    this.messages = this.messages.filter((m) => now - m.at < MESSAGE_MS)
    if (this.outcome && now - this.outcome.at >= OUTCOME_MS) this.outcome = null
    this.earnings = this.earnings.filter((earned) => now - earned.at < EARNED_MS)
    return {
      objective: this.objective,
      messages: this.messages.map(({ text, kind }) => ({ text, kind })),
      outcome: this.outcome && { won: this.outcome.won, text: this.outcome.text },
      earned: this.earnings.map(({ merit, what, at }) => ({ merit, what, alpha: Math.min(1, (at + EARNED_MS - now) / EARNED_FADE_MS) })),
    }
  }
}
