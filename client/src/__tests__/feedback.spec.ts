import { describe, expect, it } from 'vitest'
import { HitFeedback, HIT_DEALT, HIT_TAKEN } from '../feedback'
import { hitTimes } from '@/sim/wasm/sim'

// How long each is shown, ms: `client_core::feedback`'s.
const [MARKER_MS, KILL_MARKER_MS, VIGNETTE_MS, ARC_MS] = Array.from(hitTimes()) as [number, number, number, number]

const dealt = (amount: number, kind = 0) => ({ role: HIT_DEALT, kind, amount, weapon: 0, bearing: null })
const taken = (amount: number, bearing: number | null) => ({ role: HIT_TAKEN, kind: 0, amount, weapon: 0, bearing })

describe('hit feedback', () => {
  it('shows a marker for a landed hit and lets it end', () => {
    const feedback = new HitFeedback()
    expect(feedback.view(0, 0).marker).toBeNull()
    feedback.receive(dealt(25), 1000)
    expect(feedback.view(1000 + MARKER_MS / 2, 0).marker).toMatchObject({ kill: false, amount: 25 })
    expect(feedback.view(1000 + MARKER_MS + 1, 0).marker).toBeNull()
  })

  it('points an arc at where harm came from, relative to the way you look', () => {
    const feedback = new HitFeedback()
    // Attacker straight ahead of a camera looking along bearing 0: arc at the top.
    feedback.receive(taken(10, 0), 0)
    expect(feedback.view(0, 0).arcs[0]!.angle).toBeCloseTo(0)
    // Turning left (+yaw) by 90 degrees puts that attacker on the right of the screen (clockwise, +).
    expect(feedback.view(0, Math.PI / 2).arcs[0]!.angle).toBeCloseTo(Math.PI / 2)
    // Behind: the arc is at the bottom, either side of ±π.
    expect(Math.abs(feedback.view(0, Math.PI).arcs[0]!.angle)).toBeCloseTo(Math.PI)
    expect(feedback.view(ARC_MS + 1, 0).arcs).toHaveLength(0)
  })

  it('draws no arc for harm with no direction', () => {
    const feedback = new HitFeedback()
    feedback.receive(taken(10, null), 0)
    expect(feedback.view(0, 0).arcs).toHaveLength(0)
  })
})
