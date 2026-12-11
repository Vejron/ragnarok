#!/usr/bin/env node
// Checks the headset's voice chat (crates/quest/src/voice.rs) against the browser's (client/src/voice.ts):
// the browser's own code runs in headless Chrome, with Chrome's fake microphone (a beep), and the
// Rust side runs as `cargo run -p quest --example voicecheck`, saying a tone. This script is the
// server between them, relaying their signalling as the game's `Rtc` messages are relayed. It runs
// twice: once with the Rust side offering (the lower id) and once with Chrome offering, and passes
// when each side hears the other.
//
//   node scripts/voice-check.mjs
//
// Everything is on the loopback (Chrome's --allow-loopback-in-peer-connection), so the Mac's
// firewall is never asked about it.

import { spawn, execFileSync } from 'node:child_process'
import { createServer } from 'node:http'
import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, dirname } from 'node:path'
import { createInterface } from 'node:readline'
import { fileURLToPath } from 'node:url'

const root = join(dirname(fileURLToPath(import.meta.url)), '..')
const chrome = process.env.CHROME ?? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome'
let port = 9340
const RTC_JOIN = 3

const bundle = execFileSync(join(root, 'client/node_modules/.bin/esbuild'), [join(root, 'client/src/voice.ts'), '--bundle', '--format=iife', '--global-name=Voice', '--define:import.meta.env={}', '--log-level=error', `--tsconfig=${join(root, 'client/tsconfig.app.json')}`], {
  encoding: 'utf8',
})
execFileSync('cargo', ['build', '-q', '-p', 'quest', '--example', 'voicecheck'], { cwd: root, stdio: 'inherit' })
const rustBinary = join(root, 'target/debug/examples/voicecheck')

// A page on localhost is a secure context, which a microphone needs; about:blank is not.
const page = createServer((_, response) => response.end('<!doctype html><title>voice</title>')).listen(0, '127.0.0.1')
await new Promise((done) => page.once('listening', done))
const pageUrl = `http://localhost:${page.address().port}/`

const sleep = (ms) => new Promise((done) => setTimeout(done, ms))

async function connectPage() {
  for (let tries = 0; tries < 50; tries++) {
    try {
      const pages = await (await fetch(`http://127.0.0.1:${port}/json`)).json()
      const found = pages.find((p) => p.type === 'page' && p.url.startsWith(pageUrl))
      if (found) return found.webSocketDebuggerUrl
    } catch {}
    await sleep(200)
  }
  throw new Error('Chrome did not come up')
}

async function run(rustId, chromeId) {
  port++
  const profile = mkdtempSync(join(tmpdir(), 'voice-check-'))
  const browser = spawn(chrome, [
    '--headless=new',
    `--remote-debugging-port=${port}`,
    `--user-data-dir=${profile}`,
    '--use-fake-device-for-media-stream',
    '--use-fake-ui-for-media-stream',
    '--allow-loopback-in-peer-connection',
    '--autoplay-policy=no-user-gesture-required',
    pageUrl,
  ])
  const rust = spawn(rustBinary, [String(rustId), String(chromeId)], { cwd: root, stdio: ['pipe', 'pipe', 'inherit'] })
  try {
    const socket = new WebSocket(await connectPage())
    await new Promise((done) => socket.addEventListener('open', done))
    let next = 1
    const waiting = new Map()
    const call = (method, params = {}) =>
      new Promise((done) => {
        const id = next++
        waiting.set(id, done)
        socket.send(JSON.stringify({ id, method, params }))
      })
    const evaluate = async (expression) => {
      const answer = await call('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true })
      if (answer.result?.exceptionDetails) console.log('page:', answer.result.exceptionDetails.exception?.description ?? answer.result.exceptionDetails.text)
      return answer.result?.result?.value
    }
    const toRust = (from, kind, json) => rust.stdin.write(JSON.stringify({ from, kind, json }) + '\n')
    socket.addEventListener('message', (event) => {
      const message = JSON.parse(event.data)
      if (message.id && waiting.has(message.id)) waiting.get(message.id)(message)
      if (message.method === 'Runtime.bindingCalled' && message.params.name === 'signal') {
        const { peer, kind, json } = JSON.parse(message.params.payload)
        if (peer === rustId) toRust(chromeId, kind, json)
      }
    })
    // The page must have loaded before anything is put in it, or loading wipes it.
    while ((await evaluate(`location.href === ${JSON.stringify(pageUrl)} && document.readyState === 'complete'`)) !== true) await sleep(100)
    await call('Runtime.enable')
    await call('Runtime.addBinding', { name: 'signal' })
    await evaluate(bundle)
    await evaluate(`
      window.chat = new Voice.VoiceChat((peer, kind, json) => signal(JSON.stringify({ peer, kind, json })))
      chat.receive(${rustId}, ${RTC_JOIN}, '')
      chat.setTalking(true)
      setInterval(() => chat.update(${chromeId}), 50)
      true`)
    // The Rust side's signals for Chrome, and its status.
    let rustHeard = 0
    let rustUp = 0
    createInterface({ input: rust.stdout }).on('line', (line) => {
      if (line.startsWith('status ')) {
        const [, up, loudest] = line.split(' ')
        rustUp = Number(up)
        rustHeard = Math.max(rustHeard, Number(loudest))
        return
      }
      const { peer, kind, json } = JSON.parse(line)
      if (peer === chromeId) void evaluate(`chat.receive(${rustId}, ${kind}, ${JSON.stringify(json)}); true`)
    })
    rust.stdin.write('')
    toRust(chromeId, RTC_JOIN, '')
    let chromeHeard = null
    for (let second = 0; second < 20; second++) {
      await sleep(1000)
      chromeHeard = await evaluate(`(async () => {
        const peer = [...chat.peers.values()][0]
        if (!peer) return null
        const stats = await peer.connection.getStats()
        let packets = 0
        stats.forEach((s) => { if (s.type === 'inbound-rtp' && s.kind === 'audio') packets = s.packetsReceived })
        // What reaches the page's audio graph from the other side, by an analyser on its source.
        let loudest = 0
        if (peer.source) {
          if (!peer.analyser) {
            peer.analyser = peer.source.context.createAnalyser()
            peer.source.connect(peer.analyser)
          }
          const samples = new Float32Array(peer.analyser.fftSize)
          peer.analyser.getFloatTimeDomainData(samples)
          for (const sample of samples) loudest = Math.max(loudest, Math.abs(sample))
        }
        return { state: peer.connection.connectionState, packets, loudest, audio: peer.source?.context.state }
      })()`)
      console.log(`rust ${rustId} vs chrome ${chromeId}: rust connections up ${rustUp}, loudest heard ${rustHeard.toFixed(3)}; chrome`, JSON.stringify(chromeHeard), JSON.stringify(await evaluate('chat.status')))
      if (rustUp === 1 && rustHeard > 0.05 && chromeHeard?.loudest > 0.05) return true
    }
    return false
  } finally {
    rust.kill()
    browser.kill()
    await sleep(300)
    rmSync(profile, { recursive: true, force: true })
  }
}

const rustOffers = await run(1, 2)
const chromeOffers = await run(3, 2)
console.log(`rust offering: ${rustOffers ? 'heard both ways' : 'FAILED'}; chrome offering: ${chromeOffers ? 'heard both ways' : 'FAILED'}`)
page.close()
process.exit(rustOffers && chromeOffers ? 0 : 1)
