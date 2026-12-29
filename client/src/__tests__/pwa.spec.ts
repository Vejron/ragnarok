import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { otherBuild } from '@/build'
import { updateNow } from '@/pwa'
import { worldHash } from '@/world'

const numberOf = (id: string) => worldHash(new TextEncoder().encode(id))

/** What `build.txt` answers, or an error for no answer. */
const answer = (text: string | Error, ok = true) =>
  vi.stubGlobal('fetch', vi.fn(async () => {
    if (text instanceof Error) throw text
    return { ok, text: async () => text }
  }))

beforeEach(() => sessionStorage.clear())
afterEach(() => {
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
})

describe('a page and the build the server hands out', () => {
  it('knows it is an old one by the number `welcome` would name the new one by', async () => {
    answer('mb2\n')
    expect(await otherBuild(numberOf('ma1'))).toBe(numberOf('mb2'))
    expect(await otherBuild(numberOf('mb2'))).toBeNull()
  })

  it('goes on when it cannot tell: no answer, no such file, or a page in its place', async () => {
    for (const [text, ok] of [[new Error('offline'), true], ['gone', false], ['<!doctype html>', true]] as const) {
      answer(text, ok)
      expect(await otherBuild(numberOf('ma1'))).toBeNull()
    }
  })

  it('reloads once for each thing the server runs, however they take turns, and not round and round', async () => {
    // jsdom says that it does not reload pages.
    vi.spyOn(console, 'error').mockImplementation(() => {})
    // A build the service worker cannot fetch: found out as the page opens, and by its protocol at `welcome`.
    const went: boolean[] = []
    for (let load = 0; load < 3; load++) for (const reason of ['build 7', 'protocol 90']) went.push(await updateNow(reason))
    expect(went).toEqual([true, true, false, false, false, false])
  })
})
