/**
 * The phone's map app (GAME-MODES.md#the-phone): the world's map tiles round the reader, with the marks every map
 * shows, a battle's places by name, a scale bar and north. It follows the reader until dragged; a drag pans, the
 * wheel or the buttons zoom, and the centre button follows the reader again. In a front it calls the side's air drop,
 * by two taps on its button, since there is one a round (GAME-MODES.md#the-air-drop).
 */

import { paintMap, scaleLength, type MapMarks } from '@/hud/map'
import type { MapTiles } from '@/hud/maptiles'
import { dropWords, type FrontView } from '@/front'
import { PHONE_AIRDROP, TEAM_BLUE, TEAM_RED } from '@/sim/consts'
import { APP_H, APP_TOP, INK, SCREEN_W, button, font, rounded, text, type Region } from './ui'

/** Pixels a metre at first: about 800 m across the screen, the neighbourhood round the reader. */
export const START_PER_METRE = SCREEN_W / 800
/** The zoom's limits, pixels a metre: from about 8 km across to about 130 m. */
export const MIN_PER_METRE = SCREEN_W / 8000
export const MAX_PER_METRE = SCREEN_W / 130
/** Each notch of the wheel, or tap of a zoom button, zooms by this much: about ten steps end to end. */
const ZOOM_STEP = 1.5625
/** The marks are drawn this much larger than on the minimap: the phone's pixels are small in view. */
const MARK_SCALE = 2.2
/** A battle's places have their names on the map until it shows more than this across, metres. */
const NAMED_WITHIN = 5000
/** How long the air drop's button waits for its second tap, ms. */
const CONFIRM = 4000
/** The air drop's button, and as it asks for its second tap. */
const DROP = '#4a5a2c'
const DROP_SURE = '#d9480f'

/** The zoom after `notches` (positive zooms out), within its limits. */
export function zoomed(perMetre: number, notches: number): number {
  return Math.max(MIN_PER_METRE, Math.min(MAX_PER_METRE, perMetre / ZOOM_STEP ** notches))
}

/**
 * The names of a battle's places, which are what they are called out by, over a map centred on (`cx`, `cz`): under each, or in a front
 * beside it, on the side away from the enemy.
 */
function names(g: CanvasRenderingContext2D, { places }: FrontView, cx: number, cz: number, perMetre: number) {
  const east = places[0]!.x > places[places.length - 1]!.x ? TEAM_BLUE : TEAM_RED
  g.font = font(20, 800)
  g.textBaseline = 'middle'
  g.lineJoin = 'round'
  g.lineWidth = 5
  g.strokeStyle = 'rgba(255, 255, 255, 0.9)'
  g.fillStyle = INK
  for (const { name, x, z, radius, home } of places) {
    const side = home === 0 ? 0 : home === east ? 1 : -1
    const clear = Math.max(4 * MARK_SCALE, radius * perMetre) + 8
    const at = [SCREEN_W / 2 + (x - cx) * perMetre + side * clear, APP_H / 2 + (z - cz) * perMetre + (side ? 0 : clear + 8)] as const
    g.textAlign = side === 0 ? 'center' : side > 0 ? 'left' : 'right'
    g.strokeText(name, ...at)
    g.fillText(name, ...at)
  }
}

export class MapApp {
  perMetre = START_PER_METRE
  /** Following the reader, or held where a drag left it (`centre`). */
  follow = true
  centre: [number, number] = [0, 0]
  /** When the air drop's button was last tapped the first time, `performance.now()`. */
  private asked = -Infinity

  /** Where the map is centred now. */
  middle(marks: MapMarks): [number, number] {
    return this.follow ? [marks.x, marks.z] : this.centre
  }

  /** Pans by a drag of `(dx, dy)` screen pixels. */
  pan(dx: number, dy: number, marks: MapMarks) {
    const [cx, cz] = this.middle(marks)
    this.centre = [cx - dx / this.perMetre, cz - dy / this.perMetre]
    this.follow = false
  }

  zoom(notches: number) {
    this.perMetre = zoomed(this.perMetre, notches)
  }

  draw(g: CanvasRenderingContext2D, regions: Region[], tiles: MapTiles, marks: MapMarks, job: string | null, tap: (action: number, job: number) => void = () => {}) {
    const [cx, cz] = this.middle(marks)
    g.save()
    g.translate(0, APP_TOP)
    g.beginPath()
    g.rect(0, 0, SCREEN_W, APP_H)
    g.clip()
    paintMap(g, tiles, cx, cz, this.perMetre, SCREEN_W, APP_H, marks, MARK_SCALE)
    if (marks.front && SCREEN_W / this.perMetre < NAMED_WITHIN) names(g, marks.front, cx, cz, this.perMetre)
    g.restore()

    // Where the job in hand sends the reader, along the top.
    if (job) {
      rounded(g, 16, APP_TOP + 16, SCREEN_W - 32, 64, 32, 'rgba(20, 163, 143, 0.95)')
      text(g, job, SCREEN_W / 2, APP_TOP + 49, 26, '#fff', { weight: 800, align: 'center', max: SCREEN_W - 64 })
    }

    // Zoom, and back to following the reader, up the right side, clear of the thumbs.
    const right = SCREEN_W - 24 - 72
    const zoomTop = APP_TOP + APP_H * 0.36
    button(g, regions, right, zoomTop, 72, 72, '+', () => this.zoom(-1), { fill: 'rgba(255, 255, 255, 0.94)', color: INK, size: 44 })
    button(g, regions, right, zoomTop + 84, 72, 72, '−', () => this.zoom(1), { fill: 'rgba(255, 255, 255, 0.94)', color: INK, size: 44 })
    if (!this.follow) button(g, regions, right, zoomTop + 168, 72, 72, '◎', () => (this.follow = true), { fill: 'rgba(255, 255, 255, 0.94)', color: INK, size: 40 })
    const bottom = APP_TOP + APP_H - 16

    // The scale bar, bottom left.
    const across = SCREEN_W / this.perMetre
    const length = scaleLength(across)
    const bar = length * this.perMetre
    const [bx, by] = [56, bottom]
    rounded(g, bx - 16, by - 64, bar + 32, 64, 14, 'rgba(255, 255, 255, 0.85)')
    g.fillStyle = INK
    g.fillRect(bx, by - 20, bar, 5)
    g.fillRect(bx, by - 30, 4, 15)
    g.fillRect(bx + bar - 4, by - 30, 4, 15)
    text(g, length >= 1000 ? `${length / 1000} km` : `${length} m`, bx + bar / 2, by - 44, 22, INK, { weight: 800, align: 'center' })

    // The air drop, bottom right: the first tap asks, the second calls it.
    const drop = marks.front && dropWords(marks.front)
    if (drop) {
      const sure = drop.ready && performance.now() - this.asked < CONFIRM
      const press = () => {
        this.asked = sure ? -Infinity : performance.now()
        if (sure) tap(PHONE_AIRDROP, 0)
      }
      button(g, regions, SCREEN_W - 24 - 250, bottom - 72, 250, 72, sure ? 'Drop it here?' : drop.words, press, { fill: sure ? DROP_SURE : DROP, color: drop.ready ? '#fff' : INK, enabled: drop.ready, size: 27 })
    }

    // North, top right, under the job's line.
    const [nx, ny] = [SCREEN_W - 52, APP_TOP + (job ? 130 : 56)]
    g.fillStyle = INK
    g.beginPath()
    g.moveTo(nx, ny - 22)
    g.lineTo(nx + 13, ny + 14)
    g.lineTo(nx, ny + 5)
    g.lineTo(nx - 13, ny + 14)
    g.closePath()
    g.fill()
    text(g, 'N', nx, ny + 36, 24, INK, { weight: 800, align: 'center' })
  }
}
