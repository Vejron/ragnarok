import { afterEach, describe, expect, it, vi } from 'vitest'
import { KindModels } from '@/kinds/models'

/** Models that come when `arrive` says so, asked for by kind; kinds 1 and 2 share one. */
function shelf() {
  const asked: string[] = []
  const waiting = new Map<string, { resolve: () => void; reject: (error: Error) => void }>()
  const model = (name: string) => () => {
    asked.push(name)
    return new Promise<void>((resolve, reject) => waiting.set(name, { resolve, reject }))
  }
  const shared = model('shared')
  const loads = [undefined, shared, shared, model('three'), model('four'), model('five')]
  let now = 0
  const models = new KindModels((kind) => loads[kind], () => now)
  const settle = () => new Promise((resolve) => setTimeout(resolve))
  return {
    models, asked,
    arrive: (name: string) => (waiting.get(name)!.resolve(), settle()),
    fail: (name: string) => (waiting.get(name)!.reject(new Error('no line')), settle()),
    later: (ms: number) => (now += ms),
  }
}

afterEach(() => vi.restoreAllMocks())

describe('the vehicles\' models as they come', () => {
  it('are fetched once however many kinds share one and however often it is wanted', async () => {
    const { models, asked, arrive } = shelf()
    expect(models.ready(0), 'a kind with no model of its own').toBe(true)
    for (let frame = 0; frame < 3; frame++) for (const kind of [1, 2]) if (!models.ready(kind)) models.want(kind)
    expect(asked).toEqual(['shared'])
    await arrive('shared')
    expect([models.ready(1), models.ready(2), models.ready(3)]).toEqual([true, true, false])
  })

  it('come two at a time behind the game, and one that is seen does not wait its turn', async () => {
    const { models, asked, arrive } = shelf()
    let all = false
    void models.rest([0, 1, 2, 3, 4, 5]).then(() => (all = true))
    expect(asked).toEqual(['shared', 'three'])
    models.want(5)
    expect(asked).toEqual(['shared', 'three', 'five'])
    await arrive('shared')
    expect(asked).toEqual(['shared', 'three', 'five', 'four'])
    for (const name of ['three', 'four', 'five']) await arrive(name)
    expect(asked).toHaveLength(4)
    expect(all).toBe(true)
  })

  it('are asked for again some seconds after one did not load, while it is in sight', async () => {
    vi.spyOn(console, 'warn').mockImplementation(() => {})
    const { models, asked, fail, arrive, later } = shelf()
    models.want(3)
    await fail('three')
    models.want(3)
    expect(asked).toEqual(['three'])
    later(5000)
    models.want(3)
    expect(asked).toEqual(['three', 'three'])
    await arrive('three')
    expect(models.ready(3)).toBe(true)
  })
})
