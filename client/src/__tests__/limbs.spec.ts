import { describe, expect, it } from 'vitest'
import { LIMB_ARM_R, LIMB_BLEED_SHIFT, LIMB_LEG_L, LIMB_LEG_R } from '@/net/codec'
import { bleedingOf, limbName, lostOf } from '@/sim/limbs'

describe('limbs as the snapshot carries them', () => {
  it('splits what is lost from what still bleeds, and names a leg before an arm', () => {
    const wire = LIMB_LEG_R | LIMB_ARM_R | (LIMB_ARM_R << LIMB_BLEED_SHIFT)
    expect(lostOf(wire)).toBe(LIMB_LEG_R | LIMB_ARM_R)
    expect(bleedingOf(wire)).toBe(LIMB_ARM_R)
    expect(limbName(LIMB_ARM_R | LIMB_LEG_R)).toBe('Right leg')
    expect(limbName(LIMB_LEG_L)).toBe('Left leg')
  })
})
