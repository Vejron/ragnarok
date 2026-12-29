import { describe, expect, it } from 'vitest'
import { encode } from '@msgpack/msgpack'
import { decodeServer, tagOf, ALARM_ATTACK, NOTICE_OBJECTIVE, ORDER_RAID, encodeBye, encodeInput, encodeHands, encodePhone, encodePing, HANDS_GRIP_RIGHT, HANDS_REACH_RIGHT, encodeRtc, RTC_ICE, toMrad, DEATH_ROADKILL, PART_LUNGS, WEAPON_ROADKILL, WEAPON_SNIPER } from '@/net/codec'
import { S_SNAPSHOT } from '@/net/messages.generated'
import { BUTTON_FIRE, BUTTON_JUMP, BUTTON_RUN, BYE_REJOINING, DROP_COMING, JOB_CARRY, PHONE_CANCEL, PROTOCOL_VERSION, TEAM_BLUE, TEAM_RED, WHY_SNAPPED } from '@/sim/consts'
import fixture from './messages.fixture.json'

// `messages.fixture.json` holds every message as the Rust tests encode it (`crates/shared/src/protocol/tests.rs`).
// If these break, the generated codec and the Rust have drifted apart.
const bytes = (message: keyof typeof fixture) => new Uint8Array(fixture[message])

describe('codec', () => {
  it('encodes inputs exactly like the server expects', () => {
    const encoded = encodeInput(
      [
        { seq: 41, strafe: 127, forward: 0, yaw: 1571, buttons: 0, pitch: 300, view: 61000, slot: 0, collective: 0, hands: null },
        { seq: 42, strafe: -127, forward: 127, yaw: -1950, buttons: BUTTON_JUMP | BUTTON_RUN | BUTTON_FIRE, pitch: -150, view: 7, slot: 3, collective: 145, hands: [-350, -610, -400, 300, 750, -120] },
      ],
      1230,
    )
    expect([...encoded]).toEqual(fixture.input)
  })

  it('matches the voice signaling fixture and rejects a malformed one', () => {
    expect(decodeServer(bytes('rtc'))).toEqual({ type: 'rtc', peer: 5, kind: RTC_ICE, json: 'x' })
    expect(decodeServer(new Uint8Array([148, 9, 5, 2, 1]))).toBeNull()
    expect([...encodeRtc(5, RTC_ICE, 'x')]).toEqual(fixture.rtcOut)
  })

  it('matches the profiles fixture and rejects a malformed one', () => {
    expect(decodeServer(bytes('profiles'))).toEqual({
      type: 'profiles', players: [{ id: 7, name: 'Åsa', color: 3, team: 2, bot: true }, { id: 8, name: '', color: 0, team: 0, bot: false }],
    })
    expect(decodeServer(encode([11, [[7, 3, 3, 0, false]]]))).toBeNull()
    expect(decodeServer(encode([11, [[7, 'Åsa', 3, 0, 1]]])), 'a bot is true or false').toBeNull()
    expect(decodeServer(encode([11, [[7, 'Åsa', 3]]]))).toBeNull()
  })

  it('matches the notice, gates, backpack, jobs and delivered fixtures and rejects a malformed one', () => {
    expect(decodeServer(bytes('notice'))).toEqual({ type: 'notice', kind: NOTICE_OBJECTIVE, text: 'Go' })
    expect(decodeServer(bytes('gates'))).toEqual({ type: 'gates', live: true, gates: [{ col: 2, row: 3, index: 70_000, door: 300, open: true }, { col: 0, row: 1, index: 4, door: 0, open: false }] })
    expect(decodeServer(bytes('backpack'))).toEqual({ type: 'backpack', x: -123.45, z: 678.9, radius: 75, carrier: 9, held: 301 })
    expect(decodeServer(bytes('jobs'))).toEqual({
      type: 'jobs',
      offers: [{ id: 3, shopX: -123.45, shopZ: 678.9, houseX: 1000, houseZ: -0.05, pay: 87, par: 340 }],
      mine: [{ id: 2, stage: JOB_CARRY, x: 40, z: -700, pay: 51, left: -30 }],
    })
    expect(decodeServer(bytes('delivered'))).toEqual({ type: 'delivered', by: 4, courier: 9, job: 70000, pay: 87, cash: 1000 })
    expect(decodeServer(bytes('front'))).toEqual({
      type: 'front',
      blue: 'Umeås',
      red: 'Röda',
      places: [{ name: 'Åkern', x: -123.45, z: 678.9, poleX: -121, poleZ: 680, radius: 45, owner: TEAM_BLUE, taker: TEAM_RED, progress: 0.2, contested: true, home: TEAM_BLUE, alarm: ALARM_ATTACK }],
      left: 754,
      blueKills: 12,
      redKills: 9,
      outcome: 0,
      vehicles: [{ id: 70_000, kind: 2, x: 40, z: -700 }],
      seen: [{ id: 70_001, kind: 3, x: -3, z: 0.05 }],
      orders: [{ kind: ORDER_RAID, place: 13, x: -2010, z: 104, left: 45 }],
      next: 'Attack on Åkern',
      drop: DROP_COMING, dropX: -44, dropZ: 710, dropLeft: 95,
    })
    expect(decodeServer(encode([12, 1]))).toBeNull()
    expect(decodeServer(encode([12, 1, 5]))).toBeNull()
  })

  it('hands a snapshot on as the bytes that came, for the WASM to decode', () => {
    // What it says is read in the WASM (`others.spec.ts`); here it is only recognised by its tag.
    const snapshot = bytes('snapshot')
    const decoded = decodeServer(snapshot)
    expect(decoded).toEqual({ type: 'snapshot', bytes: snapshot })
    expect(decoded?.type === 'snapshot' && decoded.bytes, 'not copied').toBe(snapshot)
    expect(tagOf(snapshot)).toBe(S_SNAPSHOT)
    // An array of 16 items or more has a longer head; anything but an array, or a tag past a fixint, has no tag.
    expect(tagOf(new Uint8Array([0xdc, 0x00, 0x10, S_SNAPSHOT]))).toBe(S_SNAPSHOT)
    expect(tagOf(new Uint8Array([0x01, 0x01]))).toBeNull()
    expect(tagOf(new Uint8Array([0x92, 0xcc, 0x01]))).toBeNull()
    expect(tagOf(new Uint8Array([0x90]))).toBeNull()
    expect(tagOf(new Uint8Array([]))).toBeNull()
    expect(decodeServer(bytes('pong'))).toEqual({ type: 'pong', nonce: 5 })
  })

  it('rejects malformed messages', () => {
    expect(decodeServer(new Uint8Array([0xc1]))).toBeNull()
    expect(decodeServer(new Uint8Array([0x92, 0x09, 0x01]))).toBeNull()
    expect(decodeServer(new Uint8Array([0x93, 0x02, 0x01, 0x01]))).toBeNull()
  })

  it('decodes the welcome, pongs and leaving', () => {
    expect(decodeServer(bytes('welcome'))).toEqual({ type: 'welcome', version: PROTOCOL_VERSION, id: 70000, tickRate: 60, snapshotEvery: 2, worldHash: 0xdeadbeef, build: 0x12345678, rules: 0x0badcafe, dayStart: 250, daySeconds: 4528 })
    expect(decodeServer(bytes('pong'))).toEqual({ type: 'pong', nonce: 5 })
    expect(decodeServer(bytes('leave'))).toEqual({ type: 'leave', id: 9 })
    expect(decodeServer(encode([0, 1, 2, 3, 4]))).toBeNull()
  })

  it('decodes hits, with a bearing and without', () => {
    expect(decodeServer(bytes('hit'))).toEqual({ type: 'hit', role: 1, kind: 0, amount: 25, weapon: 0, bearing: -1.571, x: 1, y: 0.9, z: -2.5, target: 7, part: PART_LUNGS })
    expect(decodeServer(bytes('hitNowhere'))).toEqual({ type: 'hit', role: 0, kind: 2, amount: 100, weapon: WEAPON_SNIPER, bearing: null, x: 0, y: 0, z: 0, target: 0, part: 0 })
    expect(decodeServer(encode([8, 0, 0, 1, 0, 'x', 0, 0, 0, 0]))).toBeNull()
  })

  it('decodes kills and the score table', () => {
    expect(decodeServer(bytes('kill'))).toEqual({
      type: 'kill', killer: 7, victim: 3, weapon: WEAPON_ROADKILL, killerKills: 5, victimDeaths: 2, style: DEATH_ROADKILL, yaw: -1.571, power: 20,
    })
    expect(decodeServer(bytes('scores'))).toEqual({
      type: 'scores',
      scores: [{ id: 1, kills: 2, deaths: 3, held: 0, cash: 0, rank: 0 }, { id: 4, kills: 0, deaths: 900, held: 754, cash: 70_000, rank: 20 }],
    })
    expect(decodeServer(bytes('promoted'))).toEqual({ type: 'promoted', id: 70_000, rank: 11 })
    expect(decodeServer(bytes('earned'))).toEqual({ type: 'earned', merit: 5, what: 'Junction taken' })
    expect(decodeServer(bytes('toll'))).toEqual({ type: 'toll', losses: [{ kind: 2, blue: 4, red: 6, yours: 2 }, { kind: 0, blue: 41, red: 300, yours: 9 }], merit: 154 })
    expect(decodeServer(encode([4, 7, 3]))).toBeNull()
    expect(decodeServer(encode([5, [[1, 2]]]))).toBeNull()
  })

  it('round-trips pings and wraps angles', () => {
    expect([...encodePing(5)]).toEqual(fixture.ping)
    expect([...encodeBye(BYE_REJOINING, WHY_SNAPPED)]).toEqual(fixture.bye)
    // A Titan's pilot's hands, already in centimetres.
    expect([...encodeHands({ lx: -1000, ly: -1500, lz: -300, rx: 850, ry: 600, rz: -2400, flags: HANDS_GRIP_RIGHT | HANDS_REACH_RIGHT })]).toEqual(fixture.hands)
    expect([...encodePhone(PHONE_CANCEL, 70_000)]).toEqual(fixture.phone)
    expect(toMrad(Math.PI * 2 + 1)).toBe(1000)
    expect(Math.abs(toMrad(1e6))).toBeLessThanOrEqual(3142)
  })
})

describe('a reliable message bigger than a datagram', () => {
  it('still decodes: a joiner is told every cell of a collapsed tower', () => {
    // A big building's join catch-up: thousands of cells, well past the 1200-byte datagram size.
    const cells = Array.from({ length: 4000 }, (_, i) => 100_000 + i * 3)
    const decoded = decodeServer(encode([10, false, [[1, 8, 5, [0, 0, 0], cells, []]]]))
    expect(decoded).toEqual({ type: 'carved', live: false, buildings: [{ col: 1, row: 8, index: 5, point: [0, 0, 0], blasted: cells, fell: [] }] })
  })
})
