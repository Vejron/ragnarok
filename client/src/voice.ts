import { RTC_ANSWER, RTC_ICE, RTC_JOIN, RTC_OFFER } from './net/codec'
import { audioContext } from './audio'

/**
 * Channel voice chat. Everyone who set the same voice channel code on the settings page hears
 * everyone else on it, wherever they are on the map, at full volume. The server introduces the
 * players on a channel to each other (`RTC_JOIN`) and relays their signaling (`Rtc`); each pair then
 * holds a WebRTC connection of its own, so the voice goes peer to peer and never through the server.
 * The microphone is a toggle (V, or TALK on a touch screen).
 */

/** A connection not up after this long is torn down and tried again. */
const STALL_MS = 12000

export type MicState = 'idle' | 'asking' | 'ready' | 'denied' | 'unavailable'

export interface VoiceStatus {
  /** The voice channel code from the settings page, or null for no voice. */
  channel: string | null
  mic: MicState
  /** The microphone is on and sending. */
  talking: boolean
  /** Connections that are up, i.e. voices that can be heard. */
  peers: number
}

/** STUN finds the way through NATs. A TURN server for the few that need a relay goes in `VITE_ICE_SERVERS`. */
function iceServers(): RTCIceServer[] {
  try {
    const configured = import.meta.env.VITE_ICE_SERVERS as string | undefined
    if (configured) return JSON.parse(configured) as RTCIceServer[]
  } catch {
    console.warn('VITE_ICE_SERVERS is not valid JSON')
  }
  return [{ urls: 'stun:stun.l.google.com:19302' }]
}

interface Peer {
  id: number
  connection: RTCPeerConnection
  /**
   * The one audio transceiver. The offerer adds it; the answerer takes the one its remote offer
   * creates, since `setRemoteDescription` never pairs an offered m-line with an `addTransceiver`
   * one, and a transceiver of its own would sit unnegotiated with the microphone on it.
   */
  transceiver: RTCRtpTransceiver | null
  gain: GainNode
  source: MediaStreamAudioSourceNode | null
  /** Chrome only feeds a remote stream to WebAudio while a media element holds it. */
  element: HTMLAudioElement | null
  /** ICE candidates that arrived before the offer they belong to. */
  queued: RTCIceCandidateInit[]
  remoteSet: boolean
  openedAt: number
}

export class VoiceChat {
  private readonly peers = new Map<number, Peer>()
  /** The players the server said are on our channel (`RTC_JOIN`), until they leave. */
  private readonly members = new Set<number>()
  private mic: MediaStreamTrack | null = null
  private micState: MicState = typeof navigator !== 'undefined' && typeof navigator.mediaDevices?.getUserMedia === 'function' ? 'idle' : 'unavailable'
  private talking = false
  private self: number | null = null
  /** The channel this session joined with (`profileQuery`), for the HUD. */
  channel: string | null = null
  private disposed = false

  constructor(
    /** Sends a signaling message to a player through the server. */
    private readonly signal: (peer: number, kind: number, json: string) => void,
  ) {}

  get status(): VoiceStatus {
    let up = 0
    for (const peer of this.peers.values()) if (peer.connection.connectionState === 'connected') up++
    return { channel: this.channel, mic: this.micState, talking: this.talking && this.micState === 'ready', peers: up }
  }

  /** The players on our channel, for tests and the HUD. */
  get channelMates(): ReadonlySet<number> {
    return this.members
  }

  /** A fresh session (`welcome`): the server introduces the channel again, so forget who was on it. */
  reset() {
    this.closeAll()
    this.members.clear()
  }

  /** Called every frame with the local player's id: opens a connection to each channel mate who has none. */
  update(self: number | null) {
    if (this.disposed) return
    if (self !== this.self) {
      this.closeAll()
      this.self = self
    }
    if (self === null) return
    // A handshake that never completes (a lost offer, a NAT in the way) is retried from scratch.
    const now = Date.now()
    for (const peer of [...this.peers.values()]) if (peer.connection.connectionState !== 'connected' && now - peer.openedAt > STALL_MS) this.close(peer.id)
    // The lower id offers; the higher one waits for it.
    for (const id of this.members) if (id !== self && !this.peers.has(id) && self < id) this.open(id, true)
  }

  /** Turns the microphone on or off. Turning it on the first time asks for the microphone. */
  setTalking(talking: boolean) {
    this.talking = talking
    if (talking && this.micState === 'idle') void this.enableMic()
    if (this.mic) this.mic.enabled = talking
  }

  /** A signaling message from `from`, relayed by the server. */
  async receive(from: number, kind: number, json: string) {
    if (this.disposed) return
    // An introduction can arrive before the first frame knows our id, so it is kept regardless.
    if (kind === RTC_JOIN) {
      this.members.add(from)
      return
    }
    if (this.self === null || from === this.self) return
    let data: unknown
    try {
      data = JSON.parse(json)
    } catch {
      return
    }
    try {
      if (kind === RTC_OFFER) {
        // Only the lower id offers, and the server only relays within a channel.
        if (from > this.self || !this.members.has(from)) return
        // A second offer on a live connection is a fresh start from the other side.
        if (this.peers.get(from)?.remoteSet) this.close(from)
        const peer = this.peers.get(from) ?? this.open(from, false)
        if (!peer) return
        await peer.connection.setRemoteDescription(data as RTCSessionDescriptionInit)
        peer.remoteSet = true
        const transceiver = peer.connection.getTransceivers()[0]
        if (!transceiver) throw new Error('offer carried no audio')
        // Offered m-lines come up recvonly; sending back is what makes the other side hear us.
        transceiver.direction = 'sendrecv'
        if (this.mic) await transceiver.sender.replaceTrack(this.mic)
        peer.transceiver = transceiver
        await this.flush(peer)
        const answer = await peer.connection.createAnswer()
        await peer.connection.setLocalDescription(answer)
        this.signal(from, RTC_ANSWER, JSON.stringify(peer.connection.localDescription))
      } else if (kind === RTC_ANSWER) {
        const peer = this.peers.get(from)
        if (!peer || peer.remoteSet || peer.connection.signalingState !== 'have-local-offer') return
        await peer.connection.setRemoteDescription(data as RTCSessionDescriptionInit)
        peer.remoteSet = true
        await this.flush(peer)
      } else if (kind === RTC_ICE) {
        const peer = this.peers.get(from)
        if (!peer) return
        if (peer.remoteSet) await peer.connection.addIceCandidate(data as RTCIceCandidateInit)
        else if (peer.queued.length < 64) peer.queued.push(data as RTCIceCandidateInit)
      }
    } catch (error) {
      console.warn('voice signaling failed', from, error)
      this.close(from)
    }
  }

  /** A player left the game. */
  forget(id: number) {
    this.members.delete(id)
    this.close(id)
  }

  dispose() {
    this.disposed = true
    this.reset()
    this.mic?.stop()
    this.mic = null
  }

  private async enableMic() {
    this.micState = 'asking'
    try {
      const stream = await navigator.mediaDevices.getUserMedia({ audio: { echoCancellation: true, noiseSuppression: true, autoGainControl: true } })
      if (this.disposed) {
        stream.getTracks().forEach((track) => track.stop())
        return
      }
      this.mic = stream.getAudioTracks()[0] ?? null
      if (!this.mic) {
        this.micState = 'unavailable'
        return
      }
      this.mic.enabled = this.talking
      this.micState = 'ready'
      // Connections made before the microphone was allowed carry it from now on, without renegotiating.
      for (const peer of this.peers.values()) void peer.transceiver?.sender.replaceTrack(this.mic)
    } catch {
      this.micState = 'denied'
    }
  }

  private open(id: number, offer: boolean): Peer | null {
    const ctx = audioContext()
    if (!ctx || typeof RTCPeerConnection === 'undefined' || this.peers.has(id)) return this.peers.get(id) ?? null
    const connection = new RTCPeerConnection({ iceServers: iceServers() })
    const transceiver = offer ? connection.addTransceiver(this.mic ?? 'audio', { direction: 'sendrecv' }) : null
    const gain = ctx.createGain()
    gain.connect(ctx.destination)
    const peer: Peer = { id, connection, transceiver, gain, source: null, element: null, queued: [], remoteSet: false, openedAt: Date.now() }
    this.peers.set(id, peer)

    connection.onicecandidate = (event) => {
      if (event.candidate && this.peers.get(id) === peer) this.signal(id, RTC_ICE, JSON.stringify(event.candidate))
    }
    connection.ontrack = (event) => {
      const stream = event.streams[0] ?? new MediaStream([event.track])
      const element = new Audio()
      element.srcObject = stream
      element.muted = true
      peer.element = element
      void element.play().catch(() => {})
      peer.source = ctx.createMediaStreamSource(stream)
      peer.source.connect(gain)
    }
    connection.onconnectionstatechange = () => {
      const state = connection.connectionState
      if ((state === 'failed' || state === 'closed') && this.peers.get(id) === peer) this.close(id)
    }
    if (offer) void this.makeOffer(peer)
    return peer
  }

  private async makeOffer(peer: Peer) {
    try {
      const offer = await peer.connection.createOffer()
      await peer.connection.setLocalDescription(offer)
      this.signal(peer.id, RTC_OFFER, JSON.stringify(peer.connection.localDescription))
    } catch (error) {
      console.warn('voice offer failed', peer.id, error)
      this.close(peer.id)
    }
  }

  private async flush(peer: Peer) {
    for (const candidate of peer.queued.splice(0)) await peer.connection.addIceCandidate(candidate).catch(() => {})
  }

  private close(id: number) {
    const peer = this.peers.get(id)
    if (!peer) return
    this.peers.delete(id)
    peer.connection.onicecandidate = null
    peer.connection.ontrack = null
    peer.connection.onconnectionstatechange = null
    peer.connection.close()
    peer.source?.disconnect()
    peer.gain.disconnect()
    if (peer.element) peer.element.srcObject = null
  }

  private closeAll() {
    for (const id of [...this.peers.keys()]) this.close(id)
  }
}
