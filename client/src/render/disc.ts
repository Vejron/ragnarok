import { Group, Mesh, cylinderGeometry } from '@ragnarok/engine'
import { toonMaterial } from './toon'
import { ITEM_DISC_PUTTER } from '@/sim/items'
import { DISC_GRAVITY_SCALE, DISC_RADIUS, GRAVITY } from '@/sim/consts'

/** The colours of the two discs, sRGB: a driver is orange and a putter blue, neither lost in grass or snow. */
export const DISC_DRIVER_COLOR = 0xff6a1a
export const DISC_PUTTER_COLOR = 0x2a7fd6

/** The colour of the disc `item` is. */
export const discColor = (item: number) => (item === ITEM_DISC_PUTTER ? DISC_PUTTER_COLOR : DISC_DRIVER_COLOR)

let parts: ReturnType<typeof make> | null = null

function make() {
  return {
    // A driver is flat with a sharp rim; a putter is deeper and blunt.
    driver: cylinderGeometry(DISC_RADIUS * 0.8, DISC_RADIUS, 0.016, 20),
    putter: cylinderGeometry(DISC_RADIUS * 0.9, DISC_RADIUS, 0.026, 20),
    stamp: cylinderGeometry(0.028, 0.028, 0.003, 10),
    orange: toonMaterial({ color: DISC_DRIVER_COLOR }),
    blue: toonMaterial({ color: DISC_PUTTER_COLOR }),
    white: toonMaterial({ color: 0xf4f1e6 }),
  }
}

/**
 * A disc golf disc (`ITEM_DISC_DRIVER`, `ITEM_DISC_PUTTER`), lying flat about its centre with its top
 * up +Y. A pale stamp sits off its middle, so its spin shows.
 */
export function buildDisc(item: number): Group {
  parts ??= make()
  const putter = item === ITEM_DISC_PUTTER
  const group = new Group()
  group.add(new Mesh(putter ? parts.putter : parts.driver, putter ? parts.blue : parts.orange))
  const stamp = new Mesh(parts.stamp, parts.white)
  stamp.position.set(DISC_RADIUS * 0.42, putter ? 0.014 : 0.009, 0)
  group.add(stamp)
  return group
}

/** The most a disc is drawn tilted into its turn, radians. */
const MOST_BANK = 0.7
/** How much steeper than a real disc's the tilt is drawn: its turn is gentle, and should still be seen. */
const BANK_SHOWN = 3
/** How quickly the drawn tilt follows the turn, per second. */
const BANK_EASE = 8
/** Slower than this (m/s) a disc is drawn flat: it is sliding, or lying still. */
const FLAT_BELOW = 3

/**
 * How far a disc is tilted into its turn, radians, to its right for a positive one: eased from `bank`
 * towards the tilt that turns it at `turn` rad/s (to the right for a positive one) flying at `speed`
 * m/s, over `dt` seconds. Nothing but where a disc is and how fast it goes is replicated, so its tilt
 * is read off how its flight bends.
 */
export function discBank(bank: number, turn: number, speed: number, dt: number): number {
  const wanted = speed < FLAT_BELOW ? 0 : Math.max(-MOST_BANK, Math.min(MOST_BANK, Math.atan((speed * turn) / (GRAVITY * DISC_GRAVITY_SCALE)) * BANK_SHOWN))
  return bank + (wanted - bank) * Math.min(1, BANK_EASE * dt)
}

/** How far the smaller of the turns from heading `from` to heading `to` is, radians, to the right for a positive one. */
export function turned(from: number, to: number): number {
  let d = from - to
  while (d > Math.PI) d -= 2 * Math.PI
  while (d < -Math.PI) d += 2 * Math.PI
  return d
}
