// How long a cold start takes, and where it goes (docs/PERFORMANCE.md#cold-start-load-benchmjs).
//
// Builds the client as a deploy does (the release WASM, `vite build`), serves it over HTTP/2 with
// brotli as the game's server does, and loads it in headless Chrome with an empty cache and no
// service worker, `--runs` times. The game leaves a `load.<stage>` measure in the page's performance
// timeline for each stage of its start (`src/loading.ts`); this prints when each began and ended, the
// median over the runs, and what was downloaded before the first frame and before the game could join
// a server (`joinable`).
//
//   node client/scripts/load-bench.mjs [--world umea] [--runs 5] [--down <Mbit/s>] [--latency <ms>]
//                                      [--cpu <times>] [--warm]
//                                      [--label <name>] [--out <dir>] [--no-build] [--quality high]
//                                      [--shot <png> --shot-at <ms>]
//
// `--warm` measures a reload instead: the page is loaded once with its caches and its service worker, as
// a player's browser does, and then reloaded `--runs` times. It lists every request that reached the
// server, and fails if one was for a file named by its content, which a browser that has it never asks
// for again.
//
// `--cpu` slows the page's main thread that many times, as a weaker machine would. Chrome does not slow
// workers with it, so what a worker does (`trees`, the bake of the trees' impostors) takes as long as ever.
//
// `--down` and `--latency` hold the page's own requests to a slower line (Chrome's network emulation).
// A worker's requests are not held back, and nor is the time to open a connection, so a throttled run
// is a comparison between builds, not a prediction of a real line.
//
// `--shot` saves a picture of the page `--shot-at` ms into the last run, to see the loading screen.
//
// The build goes to `<out>/load-dist` (default `bench-out/`, untracked) and leaves the release WASM in
// `src/sim/wasm`; `npm run build:wasm` puts the development one back. `--no-build` reuses the last build.
import { execFileSync, spawn } from 'node:child_process'
import { createHash, X509Certificate } from 'node:crypto'
import { existsSync, mkdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { createSecureServer } from 'node:http2'
import { dirname, extname, join, normalize, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { brotliCompressSync, constants } from 'node:zlib'

const args = process.argv.slice(2)
const option = (name, fallback) => {
  const i = args.indexOf(`--${name}`)
  return i >= 0 && i + 1 < args.length && !args[i + 1].startsWith('--') ? args[i + 1] : fallback
}
const client = resolve(dirname(fileURLToPath(import.meta.url)), '..')
const worlds = resolve(client, '..', 'worlds')
const out = resolve(option('out', join(client, 'bench-out')))
const dist = join(out, 'load-dist')
const world = option('world', 'umea')
const runs = Number(option('runs', 5))
const down = Number(option('down', 0))
const latency = Number(option('latency', 0))
const cpu = Number(option('cpu', 1))
const warm = args.includes('--warm')
const label = option('label', warm ? 'reload' : 'load')
const shot = option('shot', null)
const shotAt = Number(option('shot-at', 1500))
const port = 5289
const debugPort = 9337
mkdirSync(out, { recursive: true })
const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
const windows = process.platform === 'win32'
if (!existsSync(join(worlds, world, 'world.msgpack'))) throw new Error(`no world at worlds/${world}`)

// ---- The build ----

if (!args.includes('--no-build') || !existsSync(join(dist, 'index.html'))) {
  const run = (cmd, argv, env = {}) => execFileSync(windows ? `${cmd}.cmd` : cmd, argv, { cwd: client, stdio: ['ignore', 'ignore', 'inherit'], env: { ...process.env, ...env }, shell: windows })
  console.log('building the client…')
  run('npm', ['run', 'build:wasm', '--', '--release'])
  run('npx', ['vite', 'build', '--outDir', dist, '--emptyOutDir'], { VITE_WORLD_BASE: `/worlds/${world}/` })
}

// ---- The server: the build and the world, over HTTP/2 with brotli, as the game's server sends them ----

const cert = join(out, 'load-bench-cert.pem')
const key = join(out, 'load-bench-key.pem')
if (!existsSync(cert)) {
  execFileSync('openssl', ['req', '-x509', '-newkey', 'rsa:2048', '-nodes', '-keyout', key, '-out', cert, '-days', '3650', '-subj', '/CN=localhost'], { stdio: 'ignore' })
}
const TYPES = {
  '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.wasm': 'application/wasm', '.json': 'application/json',
  '.msgpack': 'application/msgpack', '.glb': 'model/gltf-binary', '.webp': 'image/webp', '.png': 'image/png', '.svg': 'image/svg+xml',
  '.ico': 'image/x-icon', '.m4a': 'audio/mp4', '.webmanifest': 'application/manifest+json', '.txt': 'text/plain',
}
/** What `precompress.mjs` compresses for a deploy. */
const PACKED = new Set(['.js', '.mjs', '.css', '.html', '.wasm', '.json', '.msgpack', '.glb', '.svg', '.webmanifest', '.txt', '.xml', '.ico'])
/** Each file's brotli copy, made the first time it is asked for: the unmeasured first load makes them all. */
const packed = new Map()
/** Whether a request names its content, and so is kept for good: `cache_policy` in the server's `main.rs`. */
const namesItsContent = (url) => url.pathname.startsWith('/assets/') || url.searchParams.has('h')
/** Every request that reached the server since this was last emptied: its address, the answer and the bytes sent. */
let served = []
const server = createSecureServer({ key: readFileSync(key), cert: readFileSync(cert), allowHTTP1: true }, (req, res) => {
  const asked = new URL(req.url ?? '/', 'https://localhost')
  let path = decodeURIComponent(asked.pathname)
  if (path === '/') path = '/index.html'
  const file = path.startsWith('/worlds/') ? normalize(join(worlds, path.slice('/worlds/'.length))) : normalize(join(dist, path))
  if (!(file.startsWith(worlds) || file.startsWith(dist)) || !existsSync(file) || !statSync(file).isFile()) {
    res.statusCode = 404
    served.push({ url: asked, status: 404, bytes: 0 })
    return res.end()
  }
  // As the server's `cache_policy` has it.
  const { size, mtimeMs } = statSync(file)
  const etag = `"${size.toString(16)}-${Math.round(mtimeMs).toString(16)}"`
  res.setHeader('cache-control', namesItsContent(asked) ? 'public, max-age=31536000, immutable' : 'no-cache')
  res.setHeader('etag', etag)
  res.setHeader('vary', 'accept-encoding')
  if (req.headers['if-none-match'] === etag) {
    res.statusCode = 304
    served.push({ url: asked, status: 304, bytes: 0 })
    return res.end()
  }
  const ext = extname(file).toLowerCase()
  res.setHeader('content-type', TYPES[ext] ?? 'application/octet-stream')
  let body = readFileSync(file)
  if (PACKED.has(ext) && body.length >= 1024 && String(req.headers['accept-encoding'] ?? '').includes('br')) {
    if (!packed.has(file)) {
      const quality = file.includes('/tiles/') ? 9 : 11
      packed.set(file, brotliCompressSync(body, { params: { [constants.BROTLI_PARAM_QUALITY]: quality, [constants.BROTLI_PARAM_SIZE_HINT]: body.length } }))
    }
    body = packed.get(file)
    res.setHeader('content-encoding', 'br')
  }
  res.setHeader('content-length', body.length)
  served.push({ url: asked, status: 200, bytes: req.method === 'HEAD' ? 0 : body.length })
  res.end(req.method === 'HEAD' ? undefined : body)
})
await new Promise((r) => server.listen(port, '127.0.0.1', r))
const url = `https://localhost:${port}/`

// ---- Chrome ----

// Chrome keeps nothing it got over a connection with a bad certificate, unless it was told which one to expect.
const spki = createHash('sha256').update(new X509Certificate(readFileSync(cert)).publicKey.export({ type: 'spki', format: 'der' })).digest('base64')
const profile = join(out, 'profile-load')
rmSync(profile, { recursive: true, force: true })
const chromePath = windows ? 'C:/Program Files/Google/Chrome/Application/chrome.exe' : '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome'
const chrome = spawn(chromePath, [
  '--headless=new', '--enable-unsafe-webgpu', ...(windows ? [] : ['--use-angle=metal']), `--remote-debugging-port=${debugPort}`,
  `--user-data-dir=${profile}`, '--window-size=1512,982', '--force-device-scale-factor=1', `--ignore-certificate-errors-spki-list=${spki}`,
  '--no-first-run', '--mute-audio', '--disable-background-timer-throttling', '--disable-renderer-backgrounding', 'about:blank',
], { stdio: 'ignore' })
const stop = () => {
  chrome.kill()
  server.close()
}
process.on('exit', stop)

let ws
for (let i = 0; i < 50 && !ws; i++) {
  await sleep(200)
  try {
    const list = await (await fetch(`http://127.0.0.1:${debugPort}/json`)).json()
    const target = list.find((t) => t.type === 'page')
    if (target) ws = new WebSocket(target.webSocketDebuggerUrl)
  } catch {}
}
if (!ws) throw new Error('Chrome did not start')
await new Promise((r) => ws.addEventListener('open', r))
let id = 0
const pending = new Map()
const errors = []
ws.addEventListener('message', (event) => {
  const msg = JSON.parse(event.data)
  if (msg.id && pending.has(msg.id)) { pending.get(msg.id)(msg); pending.delete(msg.id) }
  if (msg.method === 'Runtime.consoleAPICalled' && msg.params.type === 'error') errors.push(msg.params.args.map((a) => a.value ?? a.description ?? '').join(' '))
  if (msg.method === 'Runtime.exceptionThrown') errors.push(msg.params.exceptionDetails.exception?.description ?? msg.params.exceptionDetails.text)
})
const send = (method, params = {}) => new Promise((r) => {
  const i = ++id
  pending.set(i, r)
  ws.send(JSON.stringify({ id: i, method, params }))
})
const evaluate = async (expression) => {
  const reply = await Promise.race([send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true }), sleep(5000).then(() => ({}))])
  return reply.result?.result?.value
}
await send('Runtime.enable')
await send('Page.enable')
await send('Network.enable')
// More than the 250 entries a page keeps: a start fetches a few hundred files.
await send('Page.addScriptToEvaluateOnNewDocument', { source: 'performance.setResourceTimingBufferSize(4000)' })
if (!warm) {
  await send('Network.setBypassServiceWorker', { bypass: true })
  await send('Network.setCacheDisabled', { cacheDisabled: true })
}

/** What the page has measured once it is all there: the first frame shown, the trees baked, the game free to join and the vehicles' models come. */
const DONE = ['shown', 'trees', 'joinable', 'vehicles']

/**
 * Loads the page and waits for its first frame to be on the screen and it to be ready to join. Afresh, with
 * nothing kept from before, or with `reload` as the browser's own button does. Returns its `load.*` measures and
 * what it fetched.
 */
async function load(picture, reload = false) {
  if (!reload) {
    await send('Page.navigate', { url: 'about:blank' })
    // What the game itself keeps (`caches`) goes too, but not its settings.
    await send('Storage.clearDataForOrigin', { origin: url.slice(0, -1), storageTypes: 'cache_storage,service_workers,indexeddb' })
    await send('Network.clearBrowserCache')
  }
  served = []
  const started = Date.now()
  // Marked, so that the page being left is not taken for the one that comes.
  if (reload) await evaluate(`performance.clearMeasures(); 1`)
  send(reload ? 'Page.reload' : 'Page.navigate', reload ? {} : { url })
  let taken = !picture
  for (let i = 0; i < 1200; i++) {
    await sleep(100)
    if (!taken && Date.now() - started >= shotAt) {
      taken = true
      const reply = await send('Page.captureScreenshot', { format: 'png' })
      writeFileSync(picture, Buffer.from(reply.result.data, 'base64'))
    }
    // The picture may be asked for after the first frame, to see what that frame left for later.
    if (taken && (await evaluate(`${JSON.stringify(DONE)}.every((name) => performance.getEntriesByName('load.' + name).length > 0)`))) break
    if (i === 1199) throw new Error(`The game did not start: ${errors.slice(0, 5).join(' | ')}`)
  }
  return JSON.parse(await evaluate(`(() => {
    const stages = performance.getEntriesByType('measure').filter((m) => m.name.startsWith('load.')).map((m) => ({ name: m.name.slice(5), start: m.startTime, end: m.startTime + m.duration }))
    const nav = performance.getEntriesByType('navigation')[0]
    const fetchedBy = (name) => {
      const at = stages.find((s) => s.name === name).end
      const fetched = performance.getEntriesByType('resource').filter((r) => r.responseEnd <= at)
      return {
        requests: fetched.length,
        wire: fetched.reduce((sum, r) => sum + r.encodedBodySize, nav.encodedBodySize),
        raw: fetched.reduce((sum, r) => sum + r.decodedBodySize, nav.decodedBodySize),
      }
    }
    return JSON.stringify({
      stages,
      script: stages.reduce((first, s) => (s.start > 0 ? Math.min(first, s.start) : first), Infinity),
      ...fetchedBy('first-frame'),
      joinable: fetchedBy('joinable'),
    })
  })()`))
}

// The first load is not measured: it makes the server's brotli copies, and sets the quality the rest run at.
await load(null)
await evaluate(`localStorage.setItem('ragnarok.quality', '${option('quality', 'high')}'); 1`)
if (down > 0 || latency > 0) {
  const bytes = down > 0 ? (down * 1e6) / 8 : -1
  await send('Network.emulateNetworkConditions', { offline: false, latency, downloadThroughput: bytes, uploadThroughput: bytes })
}
if (cpu > 1) await send('Emulation.setCPUThrottlingRate', { rate: cpu })
/**
 * Waits until nothing has been asked of the server for a while: the service worker installed, the last models
 * fetched. The page's tries to join a game, which this does not run, go on for ever and are not counted.
 */
const quiet = async () => {
  const files = () => served.filter((r) => r.url.pathname !== '/local-certificate-hash').length
  for (let before = -1; before !== files(); ) {
    before = files()
    await sleep(3000)
  }
}
if (warm) {
  // The first visit fills the browser's caches, and the second the service worker's, which had not taken over before.
  await load(null)
  await quiet()
  await load(null, true)
  await quiet()
}
const results = []
/** What reached the server on every measured load together. */
const reached = []
for (let run = 0; run < runs; run++) {
  results.push(await load(run === runs - 1 ? shot : null, warm))
  if (warm) await quiet()
  reached.push(...served)
}

// ---- The report ----

const median = (values) => {
  const sorted = [...values].sort((a, b) => a - b)
  return sorted.length % 2 ? sorted[(sorted.length - 1) / 2] : (sorted[sorted.length / 2 - 1] + sorted[sorted.length / 2]) / 2
}
const names = [...new Set(results.flatMap((r) => r.stages.map((s) => s.name)))]
const of = (name, field) => median(results.map((r) => r.stages.find((s) => s.name === name)?.[field] ?? NaN))
const ms = (value) => `${Math.round(value)}`.padStart(7)
const slowed = cpu > 1 ? `, main thread ${cpu} times slower` : ''
const line = down > 0 || latency > 0 ? `${down || 'unlimited'} Mbit/s, ${latency} ms` : 'unthrottled'
console.log(`\n${label}: worlds/${world}, ${runs} ${warm ? 'reloads' : 'cold loads'}, ${line}${slowed}; medians, ms since the page was asked for\n`)
console.log(`${'stage'.padEnd(14)}${'start'.padStart(7)}${'end'.padStart(7)}${'took'.padStart(7)}`)
console.log(`${'script runs'.padEnd(14)}${ms(0)}${ms(median(results.map((r) => r.script)))}${ms(median(results.map((r) => r.script)))}`)
const rows = names.map((name) => ({ name, start: of(name, 'start'), end: of(name, 'end') })).sort((a, b) => a.end - b.end || a.start - b.start)
for (const row of rows) console.log(`${row.name.padEnd(14)}${ms(row.start)}${ms(row.end)}${ms(row.end - row.start)}`)
const mb = (bytes) => `${(bytes / 1048576).toFixed(2)} MB`
console.log(`\nbefore the first frame: ${median(results.map((r) => r.requests))} requests, ${mb(median(results.map((r) => r.wire)))} on the wire, ${mb(median(results.map((r) => r.raw)))} unpacked`)
console.log(`before it could join: ${median(results.map((r) => r.joinable.requests))} requests, ${mb(median(results.map((r) => r.joinable.wire)))} on the wire, ${mb(median(results.map((r) => r.joinable.raw)))} unpacked`)
console.log(`first frame, each run: ${results.map((r) => Math.round(r.stages.find((s) => s.name === 'first-frame').end)).join(', ')} ms`)
if (errors.length) console.log(`\npage errors:\n  ${[...new Set(errors)].slice(0, 8).join('\n  ')}`)
let kept = true
if (warm) {
  const asked = new Map()
  for (const { url: { pathname, search }, status, bytes } of reached) {
    const key = `${status} ${pathname}${search}`
    const row = asked.get(key) ?? { times: 0, bytes: 0 }
    asked.set(key, { times: row.times + 1, bytes: row.bytes + bytes })
  }
  console.log(`\nreached the server over ${runs} reloads (${mb(reached.reduce((sum, r) => sum + r.bytes, 0))}):`)
  for (const [key, { times, bytes }] of [...asked].sort((a, b) => b[1].bytes - a[1].bytes)) console.log(`  ${key}  ${times} times, ${bytes} bytes`)
  const again = [...new Set(reached.filter((r) => namesItsContent(r.url)).map((r) => r.url.pathname))]
  kept = again.length === 0
  if (!kept) console.error(`\nfetched again though kept for good: ${again.join(', ')}`)
}
writeFileSync(join(out, `${label}.json`), JSON.stringify({ world, runs, down, latency, cpu, warm, results }, null, 1))
ws.close()
stop()
process.exit(kept ? 0 : 1)
