import { describe, expect, it } from 'vitest'
import { NOTICE_ALARM, NOTICE_LOST, NOTICE_OBJECTIVE, NOTICE_ORDER, NOTICE_SAY, NOTICE_WON } from '@/net/codec'
import { EARNED, EARNED_MS, MESSAGE_MS, MESSAGES, Notices, OUTCOME_MS } from '@/notices'

describe('scenario notices', () => {
  it('keeps the objective until the next one and lets messages fade, the newest few at a time', () => {
    const notices = new Notices()
    notices.receive(NOTICE_OBJECTIVE, 'Clear the farm', 0)
    for (const [n, kind] of [NOTICE_SAY, NOTICE_SAY, NOTICE_ORDER, NOTICE_ALARM].entries()) notices.receive(kind, `message ${n}`, n)
    expect(notices.view(10)).toEqual({ objective: 'Clear the farm', messages: [{ text: 'message 1', kind: NOTICE_SAY }, { text: 'message 2', kind: NOTICE_ORDER }, { text: 'message 3', kind: NOTICE_ALARM }], outcome: null, earned: [] })
    expect(notices.view(10).messages).toHaveLength(MESSAGES)
    expect(notices.view(MESSAGE_MS + 10).messages).toEqual([])
    expect(notices.view(MESSAGE_MS + 10).objective).toBe('Clear the farm')
    notices.receive(NOTICE_OBJECTIVE, '', 20_000)
    expect(notices.view(20_000).objective).toBe('')
  })

  it('shows a win or a loss for a while, and the objective goes with it', () => {
    const notices = new Notices()
    notices.receive(NOTICE_OBJECTIVE, 'Hold the bridge', 0)
    notices.receive(NOTICE_WON, 'Held', 100)
    expect(notices.view(200)).toEqual({ objective: '', messages: [], outcome: { won: true, text: 'Held' }, earned: [] })
    expect(notices.view(100 + OUTCOME_MS).outcome).toBeNull()
    notices.receive(NOTICE_LOST, 'Out of time', 50_000)
    expect(notices.view(50_000).outcome).toEqual({ won: false, text: 'Out of time' })
  })

  it('lists what was just earned in a battle for a while, the newest first', () => {
    const notices = new Notices()
    notices.earned(5, 'Junction taken', 0)
    for (let n = 1; n < EARNED; n++) notices.earned(1, 'Soldier killed', 1000)
    expect(notices.view(1000).earned[EARNED - 1]).toEqual({ merit: 5, what: 'Junction taken', alpha: 1 })
    notices.earned(10, 'Tank destroyed', 2000)
    expect(notices.view(2000).earned.map((line) => line.merit)).toEqual([10, ...Array(EARNED - 1).fill(1)])
    expect(notices.view(2000 + EARNED_MS - 100).earned.map((line) => line.alpha < 1)).toEqual([true])
    expect(notices.view(2000 + EARNED_MS).earned).toEqual([])
  })
})
