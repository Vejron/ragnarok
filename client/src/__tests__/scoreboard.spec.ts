import { describe, expect, it } from 'vitest'
import { FEED_LENGTH, FEED_MS, Scoreboard, sides } from '../scoreboard'

const kill = (killer: number, victim: number, killerKills = 1, victimDeaths = 1) => ({ killer, victim, weapon: 0, killerKills, victimDeaths })

describe('Scoreboard', () => {
  it('takes the totals the server sends rather than counting', () => {
    const board = new Scoreboard()
    board.kill(kill(7, 9, 4, 2), 0)
    expect([board.kills(7), board.deaths(9), board.kills(9)]).toEqual([4, 2, 0])
  })

  it('credits nobody when the world did it', () => {
    const board = new Scoreboard()
    board.kill(kill(0, 9, 0, 3), 0)
    expect(board.deaths(9)).toBe(3)
    expect(board.rows(null, []).map((row) => row.id)).toEqual([9])
  })

  it('marks the local player in the feed and expires old kills', () => {
    const board = new Scoreboard()
    board.kill(kill(7, 9), 1000)
    board.kill(kill(3, 7), 2000)
    expect(board.recent(2500, 7).map((e) => e.you)).toEqual(['killer', 'victim'])
    expect(board.recent(1000 + FEED_MS, 7)).toHaveLength(1)
  })

  it('keeps only the newest few kills', () => {
    const board = new Scoreboard()
    for (let i = 1; i <= FEED_LENGTH + 3; i++) board.kill(kill(i, 100), 0)
    expect(board.recent(0, null).map((e) => e.killer)).toEqual([4, 5, 6, 7, 8])
  })

  it('ranks by kills, then fewer deaths, then id, and includes you and those in view', () => {
    const board = new Scoreboard()
    board.replace([{ id: 1, kills: 2, deaths: 5, held: 0, cash: 0, rank: 0 }, { id: 2, kills: 2, deaths: 1, held: 0, cash: 0, rank: 0 }, { id: 3, kills: 9, deaths: 9, held: 0, cash: 0, rank: 0 }])
    expect(board.rows(8, [4]).map((r) => r.id)).toEqual([3, 2, 1, 4, 8])
    expect(board.rows(8, []).find((r) => r.id === 8)?.you).toBe(true)
  })

  it('forgets a player who left and clears on disconnect', () => {
    const board = new Scoreboard()
    board.replace([{ id: 1, kills: 2, deaths: 0, held: 0, cash: 0, rank: 0 }])
    board.forget(1)
    expect(board.kills(1)).toBe(0)
    board.kill(kill(2, 3), 0)
    board.clear()
    expect(board.recent(0, null)).toEqual([])
    expect(board.rows(null, [])).toEqual([])
  })

  it('keeps the backpack carrier\'s seconds with their kills', () => {
    const board = new Scoreboard()
    board.replace([{ id: 1, kills: 2, deaths: 0, held: 40, cash: 0, rank: 0 }])
    board.held(1, 45)
    board.held(2, 3)
    board.kill(kill(1, 2), 0)
    expect(board.rows(null, []).map((r) => [r.id, r.held])).toEqual([[1, 45], [2, 3]])
  })

  it('keeps what a courier has earned, as each delivery tells it', () => {
    const board = new Scoreboard()
    board.replace([{ id: 1, kills: 0, deaths: 0, held: 0, cash: 120, rank: 0 }])
    board.cash(1, 170)
    board.cash(2, 40)
    expect(board.rows(null, []).map((r) => [r.id, r.cash])).toEqual([[1, 170], [2, 40]])
    expect(board.cashOf(2)).toBe(40)
    expect(board.cashOf(null)).toBe(0)
  })
})

describe('ranks', () => {
  it('keeps what a player has risen to through later kills, and forgets it with them', () => {
    const board = new Scoreboard()
    board.replace([{ id: 1, kills: 4, deaths: 0, held: 0, cash: 0, rank: 5 }])
    board.promoted(1, 6)
    board.promoted(2, 1)
    board.kill(kill(1, 2, 5), 0)
    expect(board.rows(null, []).map((r) => [r.id, r.kills, r.rank])).toEqual([[1, 5, 6], [2, 0, 1]])
    board.forget(1)
    expect(board.rows(1, []).map((r) => [r.id, r.rank])).toEqual([[1, 0], [2, 1]])
  })
})

describe('sides', () => {
  const row = (id: number, kills: number, you = false) => ({ id, kills, deaths: 1, held: kills * 10, cash: kills * 5, rank: 0, you })

  it('splits by team with the local player\'s side first, then by kills', () => {
    const team = (id: number) => (id < 10 ? 0 : id < 20 ? 1 : 2)
    const split = sides([row(21, 9), row(11, 5), row(12, 4), row(1, 2, true)], team)
    expect(split.map((side) => [side.team, side.kills, side.deaths, side.held, side.cash, side.rows.map((r) => r.id)])).toEqual([
      [0, 2, 1, 20, 10, [1]],
      [1, 9, 2, 90, 45, [11, 12]],
      [2, 9, 1, 90, 45, [21]],
    ])
  })

  it('keeps a room of people as one side', () => {
    expect(sides([row(1, 3), row(2, 1, true)], () => 0)).toHaveLength(1)
  })
})
