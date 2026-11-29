import { describe, expect, it } from 'vitest'
import { RTC_JOIN, RTC_OFFER } from '@/net/codec'
import { VoiceChat } from '@/voice'

describe('VoiceChat', () => {
  it('learns its channel mates from the server, even before it knows its own id', async () => {
    const voice = new VoiceChat(() => {})
    await voice.receive(7, RTC_JOIN, '')
    await voice.receive(9, RTC_JOIN, '')
    expect([...voice.channelMates]).toEqual([7, 9])
  })

  it('forgets a mate who leaves, and the whole channel on a fresh session', async () => {
    const voice = new VoiceChat(() => {})
    await voice.receive(7, RTC_JOIN, '')
    await voice.receive(9, RTC_JOIN, '')
    voice.forget(7)
    expect([...voice.channelMates]).toEqual([9])
    voice.reset()
    expect(voice.channelMates.size).toBe(0)
  })

  it('ignores an offer from someone not on the channel', async () => {
    const sent: number[] = []
    const voice = new VoiceChat((_, kind) => sent.push(kind))
    voice.update(10)
    await voice.receive(3, RTC_OFFER, '{"type":"offer","sdp":""}')
    expect(sent).toEqual([])
    expect(voice.status.peers).toBe(0)
  })

  it('reports its channel, and the microphone off until turned on', () => {
    const voice = new VoiceChat(() => {})
    voice.channel = 'AB12'
    expect(voice.status).toMatchObject({ channel: 'AB12', talking: false, peers: 0 })
  })
})
