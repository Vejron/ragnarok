import type { HudStats } from '@/hud'
import { BACKPACK_NAME, type BackpackView } from '@/backpack'
import { clockOf, houseName, money, shopName, type DeliveryView } from '@/deliveries'
import { NOTICE_ALARM, NOTICE_ORDER, WEAPON_AP, WEAPON_AUTOCANNON, WEAPON_ROTARY, WEAPON_BOMB, WEAPON_DROWN, WEAPON_EGG, WEAPON_FALL, WEAPON_GRENADE, WEAPON_REVOLVER, WEAPON_ROCKET, WEAPON_SHELL, WEAPON_WRECK } from '@/net/codec'
import { FOUGHT, NOBODY, blinks, clock, enemyOf, sideColor, sideName, type FrontView, type Toll } from '@/front'
import { colorFor, isBot, isZombie, nameFor } from '@/profile'
import { seatHint } from '@/seathints'
import { BATTLE_DRAW, DROP_COMING, GHOST_BLOCK_ENEMY, GHOST_BLOCK_FRONT, GHOST_BLOCK_GROUND, GHOST_BLOCK_SOON, GHOST_KEEPOUT, JOB_CARRY, JOB_FETCH, KIND_SOLDIER, TEAM_BLUE, TEAM_RED } from '@/sim/consts'
import { RANKS, rankOf, towardsNext } from '@/sim/ranks'
import { vehicleDef } from '@/sim/vehicles'
import { miniBottom, miniSize } from './map'
import { GREEN_CSS, INK as INK_LINE, INK_CSS as INK, MARGIN, RED, TEAL, TEXT, type Painter, type TextStyle } from './paint'

const ORANGE = 0xff8c00
/** What the enemy is seen to be up to is told in white on this. */
const ALARM = 0xc62828
/** How long a seat's keys, the objective and the backpack's news are shown in full before they shrink or fade, ms. */
const FRESH_MS = 6000
const OBJECTIVE_MS = 8000
/** A seat's keys, once they have been read: faded, still there to look up. */
const HINT_FADED = 0.45
/** The widest a seat's keys run before they wrap, layout pixels. */
const HINT_WIDTH = 640
/** Room kept clear for the bottom-right gauge column when a seat's keys wrap. */
const CORNER_WIDTH = 176
/** What the touch buttons are called, for prompts that name a key. */
const TOUCH_KEYS: Record<string, string> = { E: 'USE', G: 'CHUTE' }

const who = (id: number) => (id === 0 ? 'the fall' : nameFor(id))
/** The line under the objective in a world with the backpack: who has it. */
export const backpackLine = (b: BackpackView) =>
  b.yours ? `You carry the ${BACKPACK_NAME}: you heal, and run twice as fast on foot` : b.carrier === null ? `The ${BACKPACK_NAME} is up for grabs: find it in the orange circle` : `${nameFor(b.carrier)} has the ${BACKPACK_NAME}`
/** The courier's bag's colour (`render/parcel.ts`), for the line of the job in hand. */
const BAG = 0x14a38f

/** The line under the objective while the player has a delivery job: where to go, how far, and for what. */
export function deliveryLine(d: DeliveryView, x: number, z: number): string | null {
  const job = d.job
  if (!job) return null
  const far = `${Math.round(Math.hypot(job.x - x, job.z - z))} m`
  if (job.stage === JOB_FETCH) return `Pick up the order at ${shopName(job.id)} · ${far}`
  if (job.stage === JOB_CARRY) return `Deliver to ${houseName(job.id)} · ${far} · ${money(job.pay)} · ${clockOf(job.left)}`
  return `Your order for ${houseName(job.id)} is lost: get it back · ${far}`
}

/** The short form of `backpackLine`, once the news is a few seconds old. */
const backpackShort = (b: BackpackView) => (b.yours ? `You carry the ${BACKPACK_NAME}` : b.carrier === null ? `${BACKPACK_NAME}: up for grabs` : `${nameFor(b.carrier)} has the ${BACKPACK_NAME}`)
/** A prompt with its key renamed for the touch buttons ("E: take" → "USE: take"). */
export const touchPrompt = (prompt: string) => prompt.replace(/^([A-Z]):/, (whole, key: string) => (TOUCH_KEYS[key] ? `${TOUCH_KEYS[key]}:` : whole))
/** A side's heading on the scoreboard. */
const heading = (team: number, s: HudStats) => (team === 0 ? 'People' : sideName(team, s.front))
/** What the kill feed shows between killer and victim. */
const mark = (weapon: number) =>
  weapon === WEAPON_SHELL || weapon === WEAPON_AP || weapon === WEAPON_AUTOCANNON || weapon === WEAPON_ROTARY || weapon === WEAPON_ROCKET || weapon === WEAPON_GRENADE || weapon === WEAPON_WRECK || weapon === WEAPON_BOMB || weapon === WEAPON_EGG
    ? '💥'
    : weapon === WEAPON_REVOLVER ? '›‹' : '›'

/** A run of text pieces and colour dots laid out left to right. */
type Piece = { text: string; style: TextStyle } | { dot: number } | { tag: string } | { rank: number }

const TAG: TextStyle = { size: TEXT.xs, weight: 700, color: '#fff', tracking: 0.05 }

function pieceWidth(p: Painter, piece: Piece): number {
  if ('dot' in piece || 'rank' in piece) return 18
  if ('tag' in piece) return p.measure(piece.tag, TAG) + 16
  return p.measure(piece.text, piece.style)
}

function drawPieces(p: Painter, pieces: Piece[], x: number, cy: number) {
  for (const piece of pieces) {
    if ('dot' in piece) p.dot(x + 7, cy, 5, piece.dot)
    else if ('rank' in piece) p.insignia(piece.rank, x, cy, 25)
    else if ('tag' in piece) {
      const w = p.measure(piece.tag, TAG)
      p.box(x + 6, cy - 7, w + 10, 14, 4, 0x1d2b36)
      p.label(piece.tag, x + 11, cy, TAG)
    } else p.label(piece.text, x, cy, piece.style)
    x += pieceWidth(p, piece)
  }
}

/** `text` broken at spaces into lines no wider than `width`, as `measure` has it. */
export function wrap(measure: (text: string) => number, text: string, width: number): string[] {
  const lines: string[] = []
  let line = ''
  for (const word of text.split(' ')) {
    const next = line ? `${line} ${word}` : word
    if (line && measure(next) > width) {
      lines.push(line)
      line = word
    } else line = next
  }
  if (line) lines.push(line)
  return lines
}

/** How strongly a seat's keys are shown `since` ms after they were last new: in full, then faded. */
export const hintAlpha = (since: number) => (since < FRESH_MS ? 1 : since < FRESH_MS + 600 ? 1 - ((since - FRESH_MS) / 600) * (1 - HINT_FADED) : HINT_FADED)

/** Lines centred at `cx`, `top` down, in a box: returns the box's height. */
function block(p: Painter, lines: string[], cx: number, top: number, style: TextStyle, fill: number, fillAlpha: number, ring: number | null, alpha = 1): number {
  const lineH = Math.ceil(style.size * 1.3)
  const w = Math.max(...lines.map((line) => p.measure(line, style))) + 28
  const h = lines.length * lineH + 12
  p.box(cx - w / 2, top, w, h, 10, fill, fillAlpha * alpha, ring === null ? 0 : 2, ring ?? 0, alpha)
  lines.forEach((line, k) => p.label(line, cx, top + 6 + lineH * (k + 0.5), style, 'center', alpha))
  return h
}

/**
 * The panels of text: status pills, prompts, a seat's keys, the scenario's notices, the kill feed, the
 * scoreboard, death and the outcome. It remembers when things last changed, so news can be shown in full
 * and then made smaller.
 */
export class Panels {
  private seatKey = ''
  private seatSince = 0
  private objective = ''
  private objectiveSince = 0
  private backpack = ''
  private backpackSince = 0

  draw(p: Painter, s: HudStats, now: number) {
    let pillsBottom = status(p, s)
    // A battle that is over shows what it cost, with the outcome over it.
    const over = s.front?.outcome && s.toll ? { front: s.front, toll: s.toll } : null
    // Friends under a dot and the enemy's vehicles under an arrowhead, each in its own side's colour.
    const side = s.front?.side ?? 0
    for (const friend of s.friends ?? []) {
      const [x, y] = [friend.x * p.width, friend.y * p.height]
      p.dot(x, y, 4.5, 0xffffff, friend.alpha)
      p.dot(x, y, 3.2, sideColor(side), friend.alpha)
    }
    for (const foe of s.foes ?? []) {
      const [x, y] = [foe.x * p.width, foe.y * p.height]
      for (const [width, color] of [[6, 0xffffff], [3.2, sideColor(enemyOf(side))]] as const) {
        p.line(x - 7, y - 7, x, y, width, color, foe.alpha)
        p.line(x + 7, y - 7, x, y, width, color, foe.alpha)
      }
    }
    if (s.front && s.toll) pillsBottom = rankPill(p, s.toll, pillsBottom + 8)
    const rankBottom = pillsBottom
    // On a wide screen the front has the top to itself, between the pills and the map. The scoreboard covers it, and
    // on a low screen what an ended battle cost takes its room.
    const low = p.height < LOW
    if (s.front && !s.board.length && !(over && low)) pillsBottom = Math.max(pillsBottom, frontBar(p, s.front, now, p.width > WIDE ? 12 : pillsBottom + 10))
    // What was just earned goes under the rank, or on a narrow screen under the front, whose room it is once the battle is over.
    const wide = p.width > WIDE
    const earnedBottom = wide || !over ? earnings(p, s.notices.earned, (wide ? rankBottom : pillsBottom) + 6) : pillsBottom
    if (s.prompt) {
      const text = s.touch ? touchPrompt(s.prompt) : s.prompt
      const style: TextStyle = { size: 16, weight: 800, color: INK }
      const w = p.measure(text, style) + 36
      const y = p.height * 0.82 - 36
      p.pill(p.width / 2 - w / 2, y, w, 36, 0xffffff, 0.9)
      p.label(text, p.width / 2, y + 18, style, 'center')
    }
    this.hint(p, s, now)
    if (over) {
      // Its table says enough: whoever is down stays so until the next one.
    } else if (s.ghost && !s.notices.outcome) ghostTitle(p, s.ghost, s.touch)
    else if (s.dead && !s.notices.outcome) {
      p.rect(0, 0, p.width, p.height, 0x961414, 0.35)
      title(p, 'ELIMINATED', `Rising as a ghost in ${Math.ceil(s.respawnIn)}`)
    } else if (s.doomedIn !== null) {
      // The vehicle you sit in is burning: the screen pulses, faster as it nears going up.
      const pulse = 0.5 + 0.5 * Math.sin(now / (s.doomedIn > 1 ? 160 : 80))
      p.rect(0, 0, p.width, p.height, 0xe0501e, 0.15 + 0.15 * pulse)
      title(p, 'GET OUT', s.doomedIn > 0 ? `It goes up in ${Math.ceil(s.doomedIn)}` : 'It is going up')
    }
    this.scenario(p, s, now, pillsBottom + 10)
    if (s.notices.outcome) {
      const won = s.notices.outcome.won
      p.rect(0, 0, p.width, p.height, won ? 0x147850 : 0x961414, 0.3)
      if (!over) title(p, won ? 'VICTORY' : 'DEFEAT', s.notices.outcome.text)
    }
    if (over && !s.board.length) summary(p, over.front, over.toll, s.notices.outcome, low ? 8 : pillsBottom + 16)
    // On a touch screen the minimap's corner is the gauges', so the feed goes under the pills.
    feed(p, s, s.touch ? Math.max(pillsBottom, earnedBottom) + 10 : miniBottom(p.width, p.height) + 10)
    if (s.board.length) board(p, s)
  }

  /** A seat's keys at the bottom: in full when the seat is new, then faded; above the hotbar when it is shown. */
  private hint(p: Painter, s: HudStats, now: number) {
    const hint = !s.touch ? seatHint(s.seat, s) : null
    const key = `${s.seat}|${s.canSwitchSeat}|${s.folds}`
    if (key !== this.seatKey) {
      this.seatKey = key
      this.seatSince = now
    }
    if (!hint) return
    const style: TextStyle = { size: TEXT.sm, weight: 700, color: INK }
    const lines = wrap((t) => p.measure(t, style), hint, Math.max(240, Math.min(HINT_WIDTH, p.width - 2 * (MARGIN + CORNER_WIDTH))))
    const lineH = Math.ceil(style.size * 1.3)
    const h = lines.length * lineH + 12
    // The hotbar's slots stand 44 px off the bottom; its progress bar a little above them.
    const bottom = s.hands ? p.height - 44 - 16 : p.height - 12
    block(p, lines, p.width / 2, bottom - h, style, 0xffffff, 0.85, null, hintAlpha(now - this.seatSince))
  }

  /** Under the top pills, centred: warnings, the objective, who has the backpack, and the scenario's messages. */
  private scenario(p: Painter, s: HudStats, now: number, top: number) {
    if (s.notices.objective !== this.objective) {
      this.objective = s.notices.objective
      this.objectiveSince = now
    }
    const carried = s.backpack ? backpackLine(s.backpack) : ''
    if (carried !== this.backpack) {
      this.backpack = carried
      this.backpackSince = now
    }
    const width = p.width - 2 * MARGIN
    let y = top
    const put = (text: string, style: TextStyle, fill: number, fillAlpha: number, ring: number | null) => {
      y += block(p, wrap((t) => p.measure(t, style), text, width - 28), p.width / 2, y, style, fill, fillAlpha, ring) + 4
    }
    if (s.warning) put(s.warning, { size: 14, weight: 700, color: INK }, 0xffe066, 1, null)
    if (s.notices.objective) {
      const fresh = now - this.objectiveSince < OBJECTIVE_MS
      put(s.notices.objective, { size: fresh ? TEXT.md : TEXT.sm, weight: fresh ? 800 : 700, color: INK }, 0xffffff, fresh ? 0.85 : 0.7, TEAL)
    }
    if (s.backpack) {
      const yours = s.backpack.yours
      const fresh = now - this.backpackSince < FRESH_MS
      put(fresh ? carried : backpackShort(s.backpack), { size: fresh ? 16 : TEXT.sm, weight: 700, color: yours ? '#fff' : INK }, yours ? ORANGE : 0xffffff, yours ? 1 : 0.85, ORANGE)
    }
    const delivery = s.delivery && deliveryLine(s.delivery, s.x, s.z)
    if (delivery) put(delivery, { size: TEXT.sm, weight: 700, color: '#fff' }, BAG, 0.95, null)
    for (const { text, kind } of s.notices.messages) {
      const alarm = kind === NOTICE_ALARM
      put(text, { size: 14, weight: 700, color: alarm ? '#fff' : INK }, alarm ? ALARM : 0xffffff, alarm ? 0.92 : 0.85, kind === NOTICE_ORDER ? sideColor(s.front?.side ?? 0) : null)
    }
  }
}

/** A screen this wide has room for the front between the pills and the minimap, layout pixels. */
const WIDE = 900
/** A screen lower than this has no room for the front over a battle's losses, and sets their rows closer over the scoreboard, layout pixels. */
const LOW = 520

/** How far apart the front's places stand along its bar where there is room, the border between the halves of a front, and what the kills take beside them, at the least and where there is room, layout pixels. */
const STEP = 34
const BORDER = 20
const BESIDE = [84, 150] as const

/** Where each of the front's places stands along a bar at most `room` wide, from the first, with the border between the halves of a front; how wide the bar is; and how far apart they are but for that. */
export function alongBar(places: readonly { home: number }[], room: number): { along: number[]; width: number; step: number } {
  const borders: number[] = places.map((place, n) => (n > 0 && place.home !== places[n - 1]!.home ? BORDER : 0))
  const gaps = Math.max(1, places.length - 1)
  const spare = room - borders.reduce((sum, border) => sum + border, 0)
  const beside = Math.max(BESIDE[0], Math.min(BESIDE[1], spare - STEP * gaps))
  const step = Math.min(STEP, (spare - beside) / gaps)
  let at = -step
  const along = places.map((_, n) => (at += step + borders[n]!))
  return { along, width: along[along.length - 1]! + beside, step }
}

/**
 * The front along the top: the bases as squares and the points between them as discs in the colours of who
 * holds them, with a bar under each being taken and a ring blinking round each the enemy is on its way to, each
 * side's kills at its end, the clock, and the name of what is being fought over; and under it the attack that
 * is about to set out, and how long it is until the side's air drop. Returns where it ends, downwards.
 */
function frontBar(p: Painter, front: FrontView, now: number, top: number): number {
  // Clear of the minimap on a wide screen, which has the bar beside it.
  const { along, width: w, step } = alongBar(front.places, p.width - (p.width > WIDE ? 2 * (miniSize(p.width, p.height) + 28) : 2 * MARGIN))
  const inner = along[along.length - 1]!
  const h = 58
  const r = Math.min(9, step * 0.45)
  const x = p.width / 2 - inner / 2
  const y = top + 22
  p.box(p.width / 2 - w / 2, top, w, h, 12, 0xffffff, 0.88, 2, sideColor(front.side), 0.9)
  front.places.forEach((place, n) => {
    // The line between them breaks at the border.
    if (n > 0 && place.home === front.places[n - 1]!.home) p.line(x + along[n - 1]!, y, x + along[n]!, y, 2, INK_LINE, 0.25)
  })
  front.places.forEach((place, n) => {
    const at = x + along[n]!
    const color = sideColor(place.owner)
    if (n === 0 || n === front.places.length - 1) p.round(at - r, y - r, 2 * r, 2 * r, 4, color)
    else p.dot(at, y, r, color)
    if (place.contested) p.ring(at, y, r + 3, 2, FOUGHT)
    else if (place.alarm && blinks(now)) p.ring(at, y, r + 3.5, 3, FOUGHT)
    if (place.taker) {
      p.rect(at - 12, y + 13, 24, 4, NOBODY, 0.5)
      p.rect(at - 12, y + 13, 24 * place.progress, 4, sideColor(place.taker))
    }
  })
  const kills: TextStyle = { size: TEXT.md, weight: 800, color: INK }
  p.label(String(front.blueKills), x - 20, y, kills, 'right')
  p.label(String(front.redKills), x + inner + 20, y, kills)
  const fought = front.places.filter((place) => place.taker || place.contested).map((place) => place.name)
  const over = front.outcome === BATTLE_DRAW ? 'Draw' : front.outcome ? `${sideName(front.outcome, front)} won` : null
  const small: TextStyle = { size: TEXT.xs, weight: 700, color: INK }
  // As many of the names as there is room for.
  let line = [clock(front.left), ...fought].join(' · ')
  for (let named = fought.length - 1; named >= 0 && p.measure(line, small) > w - 24; named--) line = [clock(front.left), ...fought.slice(0, named), `${fought.length - named} more`].join(' · ')
  p.label(over ?? line, p.width / 2, top + h - 10, small, 'center')
  if (over) return top + h
  const style: TextStyle = { size: TEXT.sm, weight: 700, color: '#fff' }
  let foot = top + h
  for (const words of [front.next, front.drop === DROP_COMING ? `Air drop in ${clock(front.dropLeft)}` : '']) {
    if (!words) continue
    const wide = p.measure(words, style) + 24
    p.pill(p.width / 2 - wide / 2, foot + 5, wide, 24, sideColor(front.side), 0.95)
    p.label(words, p.width / 2, foot + 17, style, 'center')
    foot += 29
  }
  return foot
}

/**
 * A ghost's title, high on the screen so the world shows under it: the seconds it has left, and the
 * keys, with why it may not take shape here when it may not. Taking shape, only that.
 */
function ghostTitle(p: Painter, ghost: NonNullable<HudStats['ghost']>, touch: boolean) {
  p.rect(0, 0, p.width, p.height, 0x1a0f2e, 0.25)
  const size = Math.max(28, Math.min(56, p.width * 0.06))
  const y = p.height * 0.2
  const heading = ghost.forming ? 'TAKING SHAPE' : `GHOST · ${ghost.left}`
  p.label(heading, p.width / 2, y, { size, weight: 800, color: '#e6dcff', shadow: true, tracking: 0.08 }, 'center')
  if (ghost.forming) return
  const [use, chute] = touch ? ['Use', 'Chute'] : ['E', 'G']
  const why = GHOST_WHY[ghost.block]
  const line = why ? `${why} · ${chute}: drop at your entry point` : `${use}: take shape here · ${chute}: drop at your entry point`
  p.label(line, p.width / 2, y + size * 0.8, { size: 18, weight: 700, color: why ? '#ffb4b4' : '#fff', shadow: true }, 'center')
}

/** Why a ghost may not take shape, by `GHOST_BLOCK_*`. */
const GHOST_WHY: Record<number, string> = {
  [GHOST_BLOCK_SOON]: 'Gathering yourself…',
  [GHOST_BLOCK_ENEMY]: `An enemy is within ${GHOST_KEEPOUT} m`,
  [GHOST_BLOCK_GROUND]: 'No ground to stand on here',
  [GHOST_BLOCK_FRONT]: 'Only in your base, or on a point your side holds with no enemy on it',
}

const titleSize = (p: Painter) => Math.max(32, Math.min(72, p.width * 0.08, p.height * 0.1))

function title(p: Painter, heading: string, line: string, cy = p.height / 2) {
  const size = titleSize(p)
  p.label(heading, p.width / 2, cy - size * 0.35, { size, weight: 800, color: '#fff', shadow: true, tracking: 0.08 }, 'center')
  p.label(line, p.width / 2, cy + size * 0.45, { size: 20, weight: 700, color: '#fff', shadow: true }, 'center')
}

/**
 * The top-left pills: the connection and the voice; with the network numbers on (F3), also ping, players,
 * the tally and the sync line. Returns where the pills end, downwards.
 */
function status(p: Painter, s: HudStats): number {
  const pills: { text: string; color: string; weight?: number; alpha?: number }[] = []
  const state = s.status === 'CONNECTED' ? 'ONLINE' : s.status === 'CONNECTING' ? 'CONNECTING' : 'SOLO'
  pills.push({ text: state, color: s.status === 'CONNECTED' ? GREEN_CSS : s.status === 'CONNECTING' ? '#b26b00' : '#b3261e' })
  // Wanted: a star for each, of five, faint while no police see them (TRAFFIC.md#emergency-services).
  if (s.wanted) pills.push({ text: `WANTED ${'★'.repeat(s.wanted.stars)}${'☆'.repeat(5 - s.wanted.stars)}`, color: '#b3261e', alpha: s.wanted.unseen ? 0.45 : 1 })
  if (s.netStats && s.rtt !== null) pills.push({ text: `${Math.round(s.rtt)} ms`, color: INK })
  if (s.netStats) pills.push({ text: `${s.players} ${s.players === 1 ? 'player' : 'players'} in view`, color: INK })
  if (s.status === 'CONNECTED' && s.voice.channel !== null && s.voice.mic !== 'unavailable') {
    const mic = s.voice.mic === 'denied' ? 'mic blocked' : s.voice.talking ? 'mic on' : s.touch ? 'mic off' : 'mic off · V'
    const peers = `${s.voice.peers} ${s.voice.peers === 1 ? 'other' : 'others'}`
    pills.push({ text: `voice ${s.voice.channel} · ${mic} · ${peers}`, color: s.voice.talking ? GREEN_CSS : INK })
  }
  if (s.netStats && s.status === 'CONNECTED') pills.push({ text: `${s.kills} kills · ${s.deaths} deaths`, color: INK })
  if (s.netStats) pills.push({ text: `tiles ${s.tiles} · interp ${Math.round(s.interpDelayMs)} ms · fix ${s.correction.toFixed(2)} m · unacked ${s.pending} · link ${s.link}`, color: INK, weight: 600 })
  // Wrap before the minimap, which a touch screen does without.
  const limit = s.touch ? p.width - 12 : p.width - 12 - (miniSize(p.width, p.height) + 4) - 12
  let x = 12
  let y = 12
  for (const pill of pills) {
    const style: TextStyle = { size: TEXT.sm, weight: pill.weight ?? 700, color: pill.color }
    const w = p.measure(pill.text, style) + 20
    if (x > 12 && x + w > limit) {
      x = 12
      y += 32
    }
    p.pill(x, y, w, 24, 0xffffff, 0.85 * (pill.alpha ?? 1))
    p.label(pill.text, x + 10, y + 12, style, 'left', pill.alpha ?? 1)
    x += w + 8
  }
  return y + 24
}

/** The kill feed from `top` down, oldest first: on the right under the minimap, or on a touch screen on the left. */
function feed(p: Painter, s: HudStats, top: number) {
  const style: TextStyle = { size: TEXT.sm, weight: 700, color: INK }
  const mine: TextStyle = { ...style, weight: 900 }
  let y = top
  for (const entry of s.feed) {
    const pieces: Piece[] = []
    if (entry.killer !== 0) {
      pieces.push({ dot: colorFor(entry.killer) }, { text: who(entry.killer), style: entry.you === 'killer' ? mine : style })
      if (isBot(entry.killer) && !isZombie(entry.killer)) pieces.push({ tag: 'BOT' })
      if (entry.you === 'killer') pieces.push({ tag: 'YOU' })
      pieces.push({ text: `  ${mark(entry.weapon)}  `, style: { ...style, weight: 800 } })
    }
    pieces.push({ dot: colorFor(entry.victim) }, { text: who(entry.victim), style: entry.you === 'victim' ? mine : style })
    if (isBot(entry.victim)) pieces.push({ tag: 'BOT' })
    if (entry.you === 'victim') pieces.push({ tag: 'YOU' })
    if (entry.killer === 0) pieces.push({ text: entry.weapon === WEAPON_DROWN ? ' drowned' : entry.weapon === WEAPON_FALL ? ' fell to their death' : ` took ${who(0)}`, style })
    const w = pieces.reduce((sum, piece) => sum + pieceWidth(p, piece), 0) + 20
    const x = s.touch ? 12 : p.width - 12 - w
    const ring = entry.you === 'killer' ? TEAL : entry.you === 'victim' ? RED : null
    p.pill(x, y, w, 24, 0xffffff, 0.85, ring === null ? 0 : 2, ring ?? 0, 1)
    drawPieces(p, pieces, x + 10, y + 12)
    y += 28
  }
}

/** The player's own rank in a battle, under the pills: its insignia, its name and how far it is to the next. Returns where it ends, downwards. */
function rankPill(p: Painter, toll: Toll, top: number): number {
  const rank = rankOf(toll.merit)
  const style: TextStyle = { size: TEXT.md, weight: 800, color: INK }
  const name = RANKS[rank]!.name
  const w = 34 + Math.max(96, p.measure(name, style)) + 12
  p.box(12, top, w, 42, 10, 0xffffff, 0.85)
  p.insignia(rank, 18, top + 21, 34)
  p.label(name, 44, top + 16, style)
  p.round(44, top + 29, w - 44, 4, 2, INK_LINE, 0.15)
  p.round(44, top + 29, (w - 44) * towardsNext(toll.merit), 4, 2, 0xc99700)
  return top + 42
}

/** What the player has just earned in a battle and what for, `top` down. Returns where it ends. */
function earnings(p: Painter, earned: HudStats['notices']['earned'], top: number): number {
  const merit: TextStyle = { size: TEXT.md, weight: 900, color: GREEN_CSS }
  const style: TextStyle = { size: TEXT.sm, weight: 700, color: INK }
  let y = top
  for (const line of earned) {
    const number = `+${line.merit}`
    const from = 22 + p.measure(number, merit) + 6
    p.pill(12, y, from + p.measure(line.what, style) + 10 - 12, 24, 0xffffff, 0.85 * line.alpha)
    p.label(number, 22, y + 12, merit, 'left', line.alpha)
    p.label(line.what, from, y + 12, style, 'left', line.alpha)
    y += 28
  }
  return earned.length ? y - 4 : top
}

/** What a side has lost is counted by: a kind of vehicle, or its soldiers. */
const lossName = (kind: number) => (kind === KIND_SOLDIER ? 'Men' : vehicleDef(kind).name)

/** The table of a battle's losses: how wide its columns are, and how high its rows, its heading and the line of the player's rank under them. */
const LOSS = { name: 104, side: 116, yours: 64, row: 22, foot: 34 } as const
const LOSS_WIDTH = 32 + LOSS.name + 2 * LOSS.side + LOSS.yours
const lossHeading = (p: Painter, front: FrontView) => [TEAM_BLUE, TEAM_RED].map((team) => wrap((t) => p.measure(t, LOSS_HEAD), sideName(team, front), LOSS.side - 22))
const LOSS_HEAD: TextStyle = { size: TEXT.xs, weight: 800, color: INK }
const LOSS_HEAD_LINE = 14

/** How high the table of losses is with rows of `row`. */
function lossesHeight(p: Painter, front: FrontView, toll: Toll, row: number = LOSS.row): number {
  return 20 + Math.max(...lossHeading(p, front).map((lines) => lines.length)) * LOSS_HEAD_LINE + toll.losses.length * row + LOSS.foot
}

/** What each side of a battle has lost, how much of the enemy's losses the player caused, and the player's rank: centred, `top` down. */
function losses(p: Painter, front: FrontView, toll: Toll, top: number, row: number = LOSS.row) {
  const width = Math.min(LOSS_WIDTH, p.width - 16)
  const x = (p.width - width) / 2
  const height = lossesHeight(p, front, toll, row)
  p.box(x, top, width, height, 14, 0xffffff, 0.92)
  const right = [LOSS.yours + LOSS.side, LOSS.yours, 0].map((from) => x + width - 16 - from) as [number, number, number]
  const names = lossHeading(p, front)
  const headBottom = top + 8 + Math.max(...names.map((lines) => lines.length)) * LOSS_HEAD_LINE
  p.label('Lost', x + 16, headBottom - LOSS_HEAD_LINE / 2, LOSS_HEAD)
  p.label('By you', right[2], headBottom - LOSS_HEAD_LINE / 2, LOSS_HEAD, 'right')
  names.forEach((lines, side) => {
    lines.forEach((line, k) => p.label(line, right[side]!, headBottom - LOSS_HEAD_LINE * (lines.length - k - 0.5), LOSS_HEAD, 'right'))
    p.round(right[side]! - 30, headBottom + 2, 30, 3, 1.5, sideColor(side === 0 ? TEAM_BLUE : TEAM_RED))
  })
  const size = row < 18 ? TEXT.xs : TEXT.md
  const cell: TextStyle = { size, weight: 700, color: INK }
  const faint: TextStyle = { ...cell, color: 'rgba(29, 43, 54, 0.4)' }
  const mine: TextStyle = { ...cell, weight: 800, color: GREEN_CSS }
  toll.losses.forEach((loss, n) => {
    const y = headBottom + 8 + row * (n + 0.5)
    p.label(lossName(loss.kind), x + 16, y, cell)
    ;[loss.blue, loss.red, loss.yours].forEach((count, k) => p.label(count ? String(count) : '–', right[k]!, y, !count ? faint : k === 2 ? mine : cell, 'right'))
  })
  const rank = rankOf(toll.merit)
  const next = RANKS[rank + 1]
  const y = top + height - LOSS.foot / 2
  p.rect(x + 16, top + height - LOSS.foot, width - 32, 1, 0x1d2b36, 0.15)
  p.insignia(rank, x + 16, y, 26)
  const named = p.label(RANKS[rank]!.name, x + 38, y, { size: TEXT.md, weight: 800, color: INK })
  if (next) {
    const left = next.merit - toll.merit
    const line = `${left} ${left === 1 ? 'point' : 'points'} to ${next.name.toLowerCase()}`
    const style: TextStyle = { size: TEXT.sm, weight: 700, color: 'rgba(29, 43, 54, 0.7)' }
    if (38 + named + 12 + p.measure(line, style) + 16 <= width) p.label(line, x + width - 16, y, style, 'right')
  }
}

/** A battle that is over: who won, for as long as that is told, and under it what it cost. Below `least`, and with its rows closer on a low screen. */
function summary(p: Painter, front: FrontView, toll: Toll, outcome: HudStats['notices']['outcome'], least: number) {
  const over = titleSize(p) * 1.6
  // Clear of the hotbar.
  const room = p.height - 64 - least - over
  const row = Math.max(12, Math.min(LOSS.row, LOSS.row - (lossesHeight(p, front, toll) - room) / toll.losses.length))
  const spare = p.height - over - lossesHeight(p, front, toll, row)
  const top = Math.max(least, Math.min(spare / 2, spare - 64))
  if (outcome) title(p, outcome.won ? 'VICTORY' : 'DEFEAT', outcome.text, top + over * 0.45)
  losses(p, front, toll, top + over, row)
}

/** The scoreboard, while Tab is held: every player by side, in a battle under what it has cost. */
function board(p: Painter, s: HudStats) {
  const head: TextStyle = { size: TEXT.sm, weight: 700, color: 'rgba(29, 43, 54, 0.7)' }
  const sideStyle: TextStyle = { size: TEXT.sm, weight: 700, color: INK }
  const cell = (you: boolean): TextStyle => ({ size: 16, weight: you ? 800 : 700, color: you ? GREEN_CSS : INK })
  type Tally = { kills: number; deaths: number; held: number; cash: number }
  const columns: { name: string; value: (t: Tally) => string }[] = [
    { name: 'Kills', value: (t) => String(t.kills) },
    { name: 'Deaths', value: (t) => String(t.deaths) },
    ...(s.backpack ? [{ name: 'Backpack', value: (t: Tally) => clock(t.held) }] : []),
    ...(s.delivery ? [{ name: 'Cash', value: (t: Tally) => money(t.cash) }] : []),
  ]
  // Everyone wears their rank in a battle, the space of a dot wide.
  const ranked = s.front ? 18 : 0
  const nameOf = (id: number, you: boolean) => (you ? `${nameFor(id)} (you)` : nameFor(id))
  let nameWidth = p.measure('Player', head)
  if (s.board.length > 1) for (const side of s.board) nameWidth = Math.max(nameWidth, p.measure(heading(side.team, s), sideStyle))
  for (const side of s.board) for (const row of side.rows) nameWidth = Math.max(nameWidth, 18 + ranked + p.measure(nameOf(row.id, row.you), cell(row.you)) + (isBot(row.id) ? p.measure('BOT', TAG) + 16 : 0))
  const colWidth = 76
  const width = Math.max(320, 16 * 2 + nameWidth + 16 + columns.length * colWidth)
  const rowH = 28
  const rows = s.board.reduce((n, side) => n + side.rows.length + (s.board.length > 1 ? 1 : 0), 1)
  // A long board stops at the screen's edge, with a line for those left out.
  const lossRow = p.height < LOW ? 14 : LOSS.row
  const above = s.front && s.toll ? lossesHeight(p, s.front, s.toll, lossRow) + 8 : 0
  const room = Math.max(3, Math.floor((p.height - 2 * MARGIN - 20 - above) / rowH))
  const more = rows > room
  const players = s.board.reduce((n, side) => n + side.rows.length, 0)
  let drawn = 0
  const height = 20 + Math.min(rows, room) * rowH + (s.board.length > 1 ? s.board.length * 6 : 0)
  const x = p.width / 2 - width / 2
  let y = Math.max(MARGIN, (p.height - height - above) / 2)
  if (s.front && s.toll) losses(p, s.front, s.toll, y, lossRow)
  y += above
  const bottom = y + height - 10 - (more ? rowH : 0)
  p.box(x, y, width, height, 14, 0xffffff, 0.92)
  const right = (k: number) => x + width - 16 - (columns.length - 1 - k) * colWidth
  y += 10
  p.label('Player', x + 16, y + rowH / 2, head)
  columns.forEach((column, k) => p.label(column.name, right(k), y + rowH / 2, head, 'right'))
  y += rowH
  for (const side of s.board) {
    if (y + rowH > bottom + 0.5) break
    if (s.board.length > 1) {
      y += 6
      p.label(heading(side.team, s), x + 16, y + rowH / 2, sideStyle)
      columns.forEach((column, k) => p.label(column.value(side), right(k), y + rowH / 2, sideStyle, 'right'))
      p.rect(x + 16, y + rowH - 1, width - 32, 1, 0x1d2b36, 0.15)
      y += rowH
    }
    for (const row of side.rows) {
      if (y + rowH > bottom + 0.5) break
      const style = cell(row.you)
      const pieces: Piece[] = [{ dot: colorFor(row.id) }, ...(ranked ? [{ rank: row.rank }] : []), { text: nameOf(row.id, row.you), style }]
      if (isBot(row.id)) pieces.push({ tag: 'BOT' })
      drawPieces(p, pieces, x + 16, y + rowH / 2)
      columns.forEach((column, k) => p.label(column.value(row), right(k), y + rowH / 2, style, 'right'))
      y += rowH
      drawn++
    }
  }
  if (more) p.label(`+${players - drawn} more`, x + 16, y + rowH / 2, head)
}
