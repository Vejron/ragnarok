import { BUTTON_ALT, BUTTON_AMMO, BUTTON_CHUTE, BUTTON_CROUCH, BUTTON_FIRE, BUTTON_FOLD, BUTTON_JUMP, BUTTON_PRONE, BUTTON_RELOAD, BUTTON_RUN, BUTTON_SIREN, BUTTON_SKIS, BUTTON_SMOKE, BUTTON_USE } from './sim/consts'
import type { HudStats } from './hud'

type Seat = HudStats['seat']

/**
 * One of the touch screen's round buttons. `hold` is held like a key while the finger stays; `tap` is
 * pressed once; `toggle` is pressed once and lit while `on` says so. `col` and `row` count from the
 * bottom-right corner of the grid the buttons sit on.
 */
export interface TouchButton {
  id: string
  label: string
  mode: 'hold' | 'tap' | 'toggle'
  /** The `BUTTON_*` it presses; 0 for one the component handles itself (holstering). */
  mask: number
  col: number
  row: number
  tone?: 'fire' | 'reload'
  big?: boolean
}

export interface TouchContext {
  canSwitch: boolean
  winter: boolean
  /** A gun with two kinds of round is in hand. */
  ammo: boolean
  /** The seat drives something that boosts on run. */
  boost?: boolean
  /** The seat throws smoke (a tank's gunner, or its driver alone in it). */
  smoke?: boolean
  /** The seat fires torpedoes on aim (an Anvil's pilot). */
  torpedoes?: boolean
  /** The seat pilots a machine with two forms (a Skua's). */
  folds?: boolean
}

/** Seats that aim down the middle of the screen with a sight or over the shoulder, as right mouse does. */
const AIMS = new Set<Seat>(['gunner', 'tankDriver', 'roofgunner', 'coxswain', 'strv', 'walker', 'titan', 'tupp', 'passenger', 'periscope'])

/** Seats with nothing to fire, which get no fire button. */
const UNARMED = new Set<Seat>(['airPilot', 'policePilot', 'rider'])
/** Seats that fly a helicopter, or the Ion or the Anvil, whose jump and run climb and sink. */
const PILOTS = new Set<Seat>(['pilot', 'airPilot', 'policePilot', 'fighter'])

const jumpLabel = (seat: Seat) =>
  seat === 'driver' || seat === 'tankDriver' || seat === 'sled' || seat === 'stunt' ? 'BRAKE' : seat === 'hen' || seat === 'tupp' ? 'FLAP' : seat === 'titan' ? 'THRUST' : seat === 'aviator' ? 'FASTER' : PILOTS.has(seat) || seat === 'drone' || seat === 'captain' ? 'UP' : 'JUMP'
const fireLabel = (seat: Seat) => (seat === 'drone' || seat === 'loiter' || seat === 'missile' ? 'BOOM' : seat === 'periscope' ? 'LAUNCH' : seat === 'hen' ? 'EGG' : seat === 'tupp' ? 'LASER' : 'FIRE')

/** The buttons for `seat` (null on foot), each in a cell of its own. */
export function touchButtons(seat: Seat, { canSwitch, winter, ammo, boost = false, smoke = false, torpedoes = false, folds = false }: TouchContext): TouchButton[] {
  const buttons: TouchButton[] = []
  if (!UNARMED.has(seat)) buttons.push({ id: 'fire', label: fireLabel(seat), mode: 'hold', mask: BUTTON_FIRE, col: 0, row: 0, tone: 'fire', big: true })
  // A rider has nothing for jump to work.
  if (seat !== 'rider') buttons.push({ id: 'jump', label: jumpLabel(seat), mode: 'hold', mask: BUTTON_JUMP, col: 0, row: 1 })
  buttons.push(
    { id: 'use', label: seat === 'drone' || seat === 'loiter' || seat === 'missile' ? 'RECALL' : 'USE', mode: 'tap', mask: BUTTON_USE, col: 0, row: 2 },
  )
  if (seat === null) {
    buttons.push(
      { id: 'aim', label: 'AIM', mode: 'hold', mask: BUTTON_ALT, col: 1, row: 0 },
      { id: 'reload', label: 'RELOAD', mode: 'tap', mask: BUTTON_RELOAD, col: 2, row: 0, tone: 'reload' },
      { id: 'crouch', label: 'CROUCH', mode: 'hold', mask: BUTTON_CROUCH, col: 1, row: 1 },
      // Lying down is a toggle, as Z is.
      { id: 'prone', label: 'PRONE', mode: 'toggle', mask: BUTTON_PRONE, col: 2, row: 1 },
      { id: 'holster', label: 'HANDS', mode: 'toggle', mask: 0, col: 1, row: 2 },
      { id: 'chute', label: 'CHUTE', mode: 'tap', mask: BUTTON_CHUTE, col: 2, row: 2 },
    )
    if (winter) buttons.push({ id: 'skis', label: 'SKIS', mode: 'tap', mask: BUTTON_SKIS, col: 3, row: 2 })
    return buttons
  }
  if (AIMS.has(seat)) buttons.push({ id: 'aim', label: 'AIM', mode: 'hold', mask: BUTTON_ALT, col: 1, row: 0 })
  // A loitering drone's camera swap is aim, as right-click is.
  if (seat === 'loiter') buttons.push({ id: 'cam', label: 'CAM', mode: 'hold', mask: BUTTON_ALT, col: 1, row: 0 })
  // A plane's pilot holds it to look down the bomb sight.
  if (seat === 'aviator') buttons.push({ id: 'sight', label: 'SIGHT', mode: 'hold', mask: BUTTON_ALT, col: 1, row: 0 })
  if (seat === 'passenger') buttons.push({ id: 'reload', label: canSwitch ? 'RELOAD / SEAT' : 'RELOAD', mode: 'tap', mask: BUTTON_RELOAD, col: 2, row: 0, tone: 'reload' })
  else if (canSwitch) buttons.push({ id: 'seat', label: 'SEAT', mode: 'tap', mask: BUTTON_RELOAD, col: 2, row: 0, tone: 'reload' })
  if (PILOTS.has(seat) || seat === 'drone' || seat === 'captain' || seat === 'aviator' || seat === 'stunt' || boost) {
    buttons.push({ id: 'sink', label: seat === 'aviator' ? 'SLOWER' : seat === 'stunt' ? 'HOP' : boost ? 'BOOST' : 'DOWN', mode: 'hold', mask: BUTTON_RUN, col: 1, row: 1 })
  }
  if (seat === 'aviator') buttons.push({ id: 'crouch', label: 'BOMB', mode: 'hold', mask: BUTTON_CROUCH, col: 2, row: 1 })
  if (torpedoes) buttons.push({ id: 'torpedo', label: 'TORP', mode: 'hold', mask: BUTTON_ALT, col: 1, row: 0 })
  if (ammo) buttons.push({ id: 'ammo', label: 'AMMO', mode: 'tap', mask: BUTTON_AMMO, col: 1, row: 2 })
  if (smoke) buttons.push({ id: 'smoke', label: 'SMOKE', mode: 'tap', mask: BUTTON_SMOKE, col: 2, row: 2 })
  // A Skua's pilot: its missiles, and its other form.
  if (folds) buttons.push({ id: 'missile', label: 'MISSILE', mode: 'tap', mask: BUTTON_CHUTE, col: 2, row: 1 }, { id: 'fold', label: 'FOLD', mode: 'tap', mask: BUTTON_FOLD, col: 2, row: 2 })
  if (seat === 'policePilot') buttons.push({ id: 'siren', label: 'SIREN', mode: 'tap', mask: BUTTON_SIREN, col: 1, row: 2 })
  return buttons
}
