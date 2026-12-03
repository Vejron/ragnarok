import { describe, expect, it } from 'vitest'
import { touchButtons } from '@/touchbuttons'
import type { HudStats } from '@/hud'
import { BUTTON_ALT, BUTTON_AMMO, BUTTON_JUMP, BUTTON_RUN } from '@/sim/consts'

const SEATS: HudStats['seat'][] = [null, 'driver', 'stunt', 'sled', 'helm', 'pilot', 'airPilot', 'rider', 'aviator', 'walker', 'hen', 'tupp', 'strv', 'mortar', 'drone', 'loiter', 'passenger', 'gunner', 'roofgunner']

describe('touch buttons', () => {
  it('gives every button a cell of its own, in every seat', () => {
    for (const seat of SEATS) {
      for (const context of [{ canSwitch: true, winter: true, ammo: true, boost: true, smoke: true }, { canSwitch: false, winter: false, ammo: false }]) {
        const cells = touchButtons(seat, context).map((b) => `${b.col},${b.row}`)
        expect(new Set(cells).size, `${seat}`).toBe(cells.length)
      }
    }
  })

  it('lets a touch player aim on foot and at a gun, and swap rounds where there are two', () => {
    const off = { canSwitch: false, winter: false, ammo: false }
    expect(touchButtons(null, off).some((b) => b.mask === BUTTON_ALT && b.mode === 'hold')).toBe(true)
    expect(touchButtons('gunner', off).some((b) => b.mask === BUTTON_ALT)).toBe(true)
    expect(touchButtons('strv', { ...off, ammo: true }).some((b) => b.mask === BUTTON_AMMO)).toBe(true)
    expect(touchButtons('driver', off).some((b) => b.mask === BUTTON_AMMO)).toBe(false)
  })

  it('shows skis only in winter, and a seat switch only with a free seat', () => {
    expect(touchButtons(null, { canSwitch: false, winter: true, ammo: false }).some((b) => b.id === 'skis')).toBe(true)
    expect(touchButtons(null, { canSwitch: false, winter: false, ammo: false }).some((b) => b.id === 'skis')).toBe(false)
    expect(touchButtons('driver', { canSwitch: true, winter: false, ammo: false }).some((b) => b.id === 'seat')).toBe(true)
    expect(touchButtons('driver', { canSwitch: false, winter: false, ammo: false }).some((b) => b.id === 'seat')).toBe(false)
  })

  it('gives the driver of anything that boosts a BOOST button on run, and nobody else', () => {
    const off = { canSwitch: false, winter: false, ammo: false }
    for (const seat of ['driver', 'strv', 'coxswain', 'sled'] as const) {
      expect(touchButtons(seat, { ...off, boost: true }).find((b) => b.mask === BUTTON_RUN)?.label, seat).toBe('BOOST')
    }
    expect(touchButtons('driver', off).some((b) => b.mask === BUTTON_RUN)).toBe(false)
    // The Sentinel's run is its hop, and its jump the brake as on any car.
    expect(touchButtons('stunt', off).find((b) => b.mask === BUTTON_RUN)?.label).toBe('HOP')
    expect(touchButtons('stunt', off).find((b) => b.mask === BUTTON_JUMP)?.label).toBe('BRAKE')
  })
})
