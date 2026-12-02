import { afterEach, describe, expect, it } from 'vitest'
import { InputController } from '@/sim/input'
import { BUTTON_ALT, BUTTON_CROUCH, BUTTON_FIRE, BUTTON_JUMP, BUTTON_PRONE, BUTTON_RELOAD, BUTTON_SKIS, BUTTON_SLIDE, BUTTON_USE } from '@/sim/consts'
import { SLOT_NONE } from '@/sim/items'

const press = (code: string) => window.dispatchEvent(new KeyboardEvent('keydown', { code }))
const release = (code: string) => window.dispatchEvent(new KeyboardEvent('keyup', { code }))

describe('InputController hotbar', () => {
  let input: InputController | null = null
  const make = () => (input = new InputController(document.createElement('div')))
  afterEach(() => input?.dispose())

  it('X slings what is in hand and brings the same slot back', () => {
    const i = make()
    press('Digit3')
    release('Digit3')
    press('KeyX')
    release('KeyX')
    expect(i.sample().slot).toBe(SLOT_NONE)
    press('KeyX')
    release('KeyX')
    expect(i.sample().slot).toBe(2)
  })

  it('picking a slot takes the hands out of the holster', () => {
    const i = make()
    press('KeyX')
    release('KeyX')
    press('Digit2')
    release('Digit2')
    expect(i.sample().slot).toBe(1)
  })

  it('K sends the ski switch once', () => {
    const i = make()
    press('KeyK')
    expect(i.sample().buttons & BUTTON_SKIS).toBeTruthy()
    expect(i.sample().buttons & BUTTON_SKIS).toBe(0)
    release('KeyK')
  })

  it('starts on the first slot and follows the number keys', () => {
    const i = make()
    expect(i.sample().slot).toBe(0)
    press('Digit3')
    expect(i.sample().slot).toBe(2)
    press('Digit5')
    expect(i.sample().slot).toBe(4)
    press('Digit1')
    expect(i.sample().slot).toBe(0)
  })

  it('ignores keys with no slot and slots out of range', () => {
    const i = make()
    press('Digit9')
    press('Digit0')
    expect(i.sample().slot).toBe(0)
    i.selectSlot(7)
    i.selectSlot(-1)
    i.selectSlot(1.5)
    expect(i.sample().slot).toBe(0)
    i.selectSlot(3)
    expect(i.sample().slot).toBe(3)
  })

  it('steps through crouching, lying down and standing with C on foot', () => {
    const i = make()
    const stance = () => {
      const buttons = i.sample().buttons
      return (buttons & BUTTON_PRONE ? 'prone' : '') + (buttons & BUTTON_CROUCH ? 'crouch' : '') || 'stand'
    }
    expect(stance()).toBe('stand')
    for (const next of ['crouch', 'prone', 'stand', 'crouch']) {
      press('KeyC')
      release('KeyC')
      // It stays so with C let go, frame after frame.
      expect(stance()).toBe(next)
      expect(stance()).toBe(next)
    }
    // Starting to run gets up out of a crouch, and jumping out of lying down.
    press('ShiftLeft')
    release('ShiftLeft')
    expect(stance()).toBe('stand')
    press('KeyC')
    press('KeyC')
    press('Space')
    release('Space')
    expect(stance()).toBe('stand')
    // Taking a seat stands up.
    press('KeyC')
    i.standUp()
    expect(stance()).toBe('stand')
  })

  it('slides on C while running, and stays crouched once it has run out', () => {
    const i = make()
    press('ShiftLeft')
    press('KeyC')
    release('KeyC')
    expect(i.sample().buttons & (BUTTON_CROUCH | BUTTON_SLIDE)).toBe(BUTTON_CROUCH | BUTTON_SLIDE)
    expect(i.sample().buttons & BUTTON_SLIDE).toBe(0)
    release('ShiftLeft')
    expect(i.crouched).toBe(true)
  })

  it('holds C as a key in a seat, for what a vehicle does with it', () => {
    const i = make()
    i.seated = true
    press('KeyC')
    expect(i.sample().buttons & BUTTON_CROUCH).toBeTruthy()
    expect(i.sample().buttons & BUTTON_CROUCH).toBeTruthy()
    release('KeyC')
    expect(i.sample().buttons & (BUTTON_CROUCH | BUTTON_PRONE)).toBe(0)
  })

  it('in a plane, the trigger lets go a bomb while the bomb sight is held, and fires the guns otherwise', () => {
    const i = make()
    i.seated = true
    i.bombsight = true
    press('KeyF')
    expect(i.sample().buttons & (BUTTON_FIRE | BUTTON_CROUCH)).toBe(BUTTON_FIRE)
    i.hold(BUTTON_ALT, true)
    expect(i.sample().buttons & (BUTTON_FIRE | BUTTON_CROUCH | BUTTON_ALT)).toBe(BUTTON_CROUCH | BUTTON_ALT)
    i.hold(BUTTON_ALT, false)
    // Anywhere but a plane's pilot seat, aim and trigger are themselves.
    i.bombsight = false
    i.hold(BUTTON_ALT, true)
    expect(i.sample().buttons & (BUTTON_FIRE | BUTTON_CROUCH | BUTTON_ALT)).toBe(BUTTON_FIRE | BUTTON_ALT)
    release('KeyF')
  })

  it('toggles prone with Z, and gets up on jump or Ctrl', () => {
    const i = make()
    press('KeyZ')
    release('KeyZ')
    expect(i.sample().buttons & BUTTON_PRONE).toBeTruthy()
    expect(i.sample().buttons & BUTTON_PRONE).toBeTruthy()
    press('KeyZ')
    release('KeyZ')
    expect(i.sample().buttons & BUTTON_PRONE).toBe(0)
    press('KeyZ')
    release('KeyZ')
    press('Space')
    release('Space')
    expect(i.sample().buttons & BUTTON_PRONE).toBe(0)
    press('KeyZ')
    release('KeyZ')
    press('ControlLeft')
    const crouched = i.sample().buttons
    expect(crouched & BUTTON_PRONE).toBe(0)
    expect(crouched & BUTTON_CROUCH).toBeTruthy()
    release('ControlLeft')
    press('KeyZ')
    release('KeyZ')
    i.standUp()
    expect(i.sample().buttons & BUTTON_PRONE).toBe(0)
  })

  it('toggles prone from the on-screen button', () => {
    const i = make()
    i.tap(BUTTON_PRONE)
    expect(i.prone).toBe(true)
    expect(i.sample().buttons & BUTTON_PRONE).toBeTruthy()
    i.tap(BUTTON_PRONE)
    expect(i.prone).toBe(false)
    i.tap(BUTTON_PRONE)
    i.hold(BUTTON_JUMP, true)
    expect(i.prone).toBe(false)
  })

  it('sends reload and use for a single frame, and fire for as long as it is held', () => {
    const i = make()
    press('KeyR')
    press('KeyE')
    const first = i.sample().buttons
    expect(first & BUTTON_RELOAD).toBeTruthy()
    expect(first & BUTTON_USE).toBeTruthy()
    expect(i.sample().buttons & (BUTTON_RELOAD | BUTTON_USE)).toBe(0)
    press('KeyF')
    expect(i.sample().buttons & BUTTON_FIRE).toBeTruthy()
    expect(i.sample().buttons & BUTTON_FIRE).toBeTruthy()
    release('KeyF')
    expect(i.sample().buttons & BUTTON_FIRE).toBe(0)
  })
})

describe('InputController aim', () => {
  it('holds aim while the right button is down, only with the pointer captured', () => {
    const element = document.createElement('div')
    const i = new InputController(element)
    const mouse = (type: string, button: number) => document.dispatchEvent(new MouseEvent(type, { button }))
    mouse('mousedown', 2)
    expect(i.sample().buttons & BUTTON_ALT).toBe(0)
    Object.defineProperty(document, 'pointerLockElement', { value: element, configurable: true })
    mouse('mousedown', 2)
    expect(i.aimHeld).toBe(true)
    expect(i.sample().buttons & BUTTON_ALT).toBeTruthy()
    expect(i.sample().buttons & BUTTON_ALT).toBeTruthy()
    mouse('mouseup', 2)
    expect(i.aimHeld).toBe(false)
    expect(i.sample().buttons & BUTTON_ALT).toBe(0)
    Object.defineProperty(document, 'pointerLockElement', { value: null, configurable: true })
    i.dispose()
  })

  it('turns the camera more slowly while scoped', () => {
    const i = new InputController(document.createElement('div'))
    i.yaw = 0
    i.lookBy(100, 0)
    const full = i.yaw
    i.yaw = 0
    i.lookScale = 0.3
    i.lookBy(100, 0)
    expect(i.yaw / full).toBeCloseTo(0.3)
    i.dispose()
  })
})
