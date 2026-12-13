// What everyone else costs the browser over a recorded snapshot stream, as the game does it: each
// datagram handed to the WASM as the bytes that came (`OthersView.receive`: decoded, rebuilt on its
// baseline, kept, and what `Game.onSnapshot` reads of it made into objects), and between datagrams every
// entity sampled at two render ticks, as two 60 fps frames do (`OthersView.sampleAll`), with what the
// presenters read touched. The stream is ten seconds of one client's datagrams in a crowded room,
// written by the server's `writes_a_snapshot_stream_for_the_replica_bench`. PARITY.md's step 5 has
// what the TypeScript took before it moved into `client_core::entities`. Skipped unless asked for:
//
//   STREAM_OUT=<file> cargo test --release -p server -- --ignored --nocapture writes_a_snapshot_stream
//   npm run build:wasm -- --release && BENCH=1 STREAM=<file> npx vitest run replica.bench --silent=false
import { existsSync, readFileSync } from 'node:fs'
import { expect, it } from 'vitest'
import type { Sampled } from '@/entities/others'
import { othersView } from './snapshots'

const path = process.env.STREAM ?? ''

/** The stream's datagrams, each in a buffer of its own as the transport hands them over. */
function datagrams(bytes: Uint8Array): Uint8Array[] {
  const out: Uint8Array[] = []
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength)
  for (let at = 0; at + 4 <= bytes.length; ) {
    const length = view.getUint32(at, true)
    out.push(bytes.slice(at + 4, at + 4 + length))
    at += 4 + length
  }
  return out
}

/** How far behind the newest snapshot the picture is drawn, ticks, about what `ServerClock` settles on. */
const BEHIND = 3

it.skipIf(!process.env.BENCH || !path || !existsSync(path))('everyone else over a snapshot stream', { timeout: 300_000 }, () => {
  const stream = datagrams(new Uint8Array(readFileSync(path)))
  // The receiving player: the one entity sent with its `[owner]` components.
  const localId = (() => {
    const probe = othersView()
    for (const bytes of stream) {
      const news = probe.receive(bytes, null)
      if (!news?.rebuilt) continue
      for (const [id, { entity }] of probe.sampleAll(news.tick)) if (entity.vitals) return id
    }
    return null
  })()

  let touched = 0
  let sampledCount = 0
  let dropped = 0
  /** What the presenters read of every entity sampled, summed so that nothing is optimised away. */
  const touch = (sampled: ReadonlyMap<number, Sampled>) => {
    for (const { entity } of sampled.values()) {
      const place = entity.place
      if (place) touched += place.x + place.y + place.z
      touched += (entity.heading?.yaw ?? 0) + (entity.orientation?.qx ?? 0) + (entity.turret?.yaw ?? 0)
    }
    sampledCount += sampled.size
  }

  /** One pass over the whole stream with a fresh view: ms receiving, ms sampling. */
  const pass = () => {
    const view = othersView()
    let receive = 0
    let sample = 0
    let newest = 0
    for (const bytes of stream) {
      let begun = performance.now()
      const news = view.receive(bytes, localId)
      if (news?.rebuilt) {
        touched += (news.own?.vitals?.hp ?? 0) + news.vehicles.length + news.shots.length
        newest = Math.max(newest, news.tick)
      } else dropped++
      const received = performance.now()
      receive += received - begun
      // Two frames at 60 fps before the next datagram, 30 Hz.
      begun = received
      for (const frame of [0.25, 1.25]) touch(view.sampleAll(newest - BEHIND + frame))
      sample += performance.now() - begun
    }
    view.clear()
    return { receive, sample }
  }

  for (let warm = 0; warm < 2; warm++) pass()
  expect(dropped, 'every snapshot named a baseline held').toBe(0)
  sampledCount = 0
  const runs = Array.from({ length: 7 }, pass)
  const median = (values: number[]) => [...values].sort((a, b) => a - b)[Math.floor(values.length / 2)]!
  const of = (part: (run: (typeof runs)[number]) => number) => median(runs.map(part))
  const bytes = stream.reduce((sum, d) => sum + d.length, 0)
  console.log(
    `${stream.length} datagrams (${(bytes / stream.length).toFixed(0)} bytes average), ${(sampledCount / 7 / stream.length / 2).toFixed(1)} entities sampled a frame\n` +
      `receive ${of((r) => r.receive).toFixed(2)} ms (${((of((r) => r.receive) / stream.length) * 1000).toFixed(1)} µs a datagram), ` +
      `sample ${of((r) => r.sample).toFixed(2)} ms (${((of((r) => r.sample) / stream.length / 2) * 1000).toFixed(1)} µs a frame), ` +
      `total ${of((r) => r.receive + r.sample).toFixed(2)} ms, median of 7 (checksum ${touched.toFixed(0)})`,
  )
})
