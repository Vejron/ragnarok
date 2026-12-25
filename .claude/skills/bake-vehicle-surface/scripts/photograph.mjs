/**
 * Photographs a vehicle in the real game, from the same places every time: starts a Vite and a headless
 * Chrome of its own, stands the model on the ground, saves a PNG a view and stops both again.
 *
 *   node photograph.mjs <kind> <out dir> [--tag new] [--views front,rear,side] [--at x,y,h:x,y,h[:fov]]
 *                       [--time 0.42] [--js file.js] [--world grubbe]
 *
 *   <kind>   the kind's constant without its KIND_, as `bv206` or `strv122`
 *   --at     one more view, `at`: the eye and what it looks at, in the builder's metres (x right, y forward,
 *            h above the ground), and how wide it sees, degrees. Given more than once, `at1`, `at2` and so on
 *   --js     the body of an async function run in the page before the pictures, given `v` (the model) and `g`
 *            (`__game`): to open its doors, bend it or mark it
 */
import { spawn } from 'node:child_process'
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const [kind, out, ...rest] = process.argv.slice(2)
if (!kind || !out) throw new Error('usage: photograph.mjs <kind> <out dir> [options]')
const option = (name, otherwise) => (rest.includes(name) ? rest[rest.indexOf(name) + 1] : otherwise)
const client = resolve(fileURLToPath(import.meta.url), '../../../../../client')
const VITE = 5287
const CHROME = 9333
const noon = Number(option('--time', '0.42'))

/** Each view: where the eye is off the vehicle's middle, in shares of its longer half (right, forward, up), how wide it sees and the time of day. */
const VIEWS = {
  front: [-0.95, 1.75, 0.45, 42, noon],
  rear: [0.95, -1.75, 0.45, 42, noon],
  left: [-2.3, 0, 0.2, 42, noon],
  right: [2.3, 0, 0.2, 42, noon],
  close: [-0.75, 0.7, 0.2, 42, noon],
  above: [0.8, -1.1, 1.6, 42, noon],
  low: [-0.95, 1.75, 0.45, 42, 0.27],
  night: [-0.95, 1.75, 0.45, 42, 0],
  mid: [-2.5, 3.6, 0.6, 42, noon],
  far: [1, -13, 5, 42, noon],
}
const views = option('--views', option('--at') ? '' : 'front,rear,left,right,close').split(',').filter(Boolean)
for (const view of views) if (!VIEWS[view]) throw new Error(`no view ${view}: there are ${Object.keys(VIEWS).join(', ')}`)

for (const port of [VITE, CHROME]) {
  const taken = await fetch(`http://127.0.0.1:${port}/`).then(() => true, () => false)
  if (taken) throw new Error(`port ${port} is taken: another run, or one left behind`)
}
const profile = mkdtempSync(join(tmpdir(), 'photograph-'))
const started = [
  spawn(process.execPath, [join(client, 'node_modules/vite/bin/vite.js'), '--port', `${VITE}`, '--strictPort', '--host', '127.0.0.1'], {
    cwd: client,
    env: { ...process.env, VITE_WORLD_BASE: `/worlds/${option('--world', 'grubbe')}/` },
    stdio: 'ignore',
  }),
  spawn(
    '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
    ['--headless=new', `--remote-debugging-port=${CHROME}`, `--user-data-dir=${profile}`, '--enable-unsafe-webgpu', '--use-angle=metal', '--window-size=1600,1000', 'about:blank'],
    { stdio: 'ignore' },
  ),
]
const pause = (ms) => new Promise((done) => setTimeout(done, ms))
/** Asks until `ask` gives something, for a minute at most. */
async function until(what, ask) {
  for (let i = 0; i < 120; i++) {
    const answer = await ask().catch(() => null)
    if (answer) return answer
    await pause(500)
  }
  throw new Error(`waited a minute for ${what}`)
}

/** Runs in the page: stands the vehicle in front of where one starts and hands the camera to `__look`. */
async function stand(name, before) {
  const g = window.__game
  const consts = await import('/src/sim/consts.ts')
  const { kindView } = await import('/src/kinds/index.ts')
  const number = consts[`KIND_${name.toUpperCase()}`]
  if (number === undefined) throw new Error(`no KIND_${name.toUpperCase()}`)
  const row = kindView(number)
  await row.load?.()
  const v = row.model(1)
  const place = (at, turn) => v.update(at, turn, 0, [], null, null)
  // Its own bounds, standing at nought.
  place([0, 0, 0], [0, 0, 0, 1])
  v.setDistance?.(0)
  v.root.updateMatrixWorld(true)
  const low = [Infinity, Infinity, Infinity]
  const high = [-Infinity, -Infinity, -Infinity]
  v.root.traverse((node) => {
    node.receiveShadow = true
    const p = node.geometry?.positions
    if (!p || !node.visible) return
    const m = node.matrixWorld
    for (let i = 0; i < p.length; i += 3) {
      for (let k = 0; k < 3; k++) {
        const c = m[k] * p[i] + m[k + 4] * p[i + 1] + m[k + 8] * p[i + 2] + m[k + 12]
        low[k] = Math.min(low[k], c)
        high[k] = Math.max(high[k], c)
      }
    }
  })
  const half = Math.max(high[0] - low[0], high[2] - low[2]) / 2
  const yaw = g.input.yaw
  const ahead = [-Math.sin(yaw), -Math.cos(yaw)]
  const eye = g.scene.camera.position
  const at = [eye.x + ahead[0] * (half + 9), 0, eye.z + ahead[1] * (half + 9)]
  // Facing whoever looks, on the highest ground under it.
  const turn = yaw + Math.PI
  const world = (x, y, z) => [at[0] + x * Math.cos(turn) + z * Math.sin(turn), at[1] + y, at[2] - x * Math.sin(turn) + z * Math.cos(turn)]
  let ground = -Infinity
  for (const x of [low[0], high[0]]) for (const z of [low[2], 0, high[2]]) { const [wx, , wz] = world(x, 0, z); ground = Math.max(ground, g.terrain.heightAt(wx, wz)) }
  at[1] = ground - low[1]
  const facing = [0, Math.sin(turn / 2), 0, Math.cos(turn / 2)]
  // Twice, so that its wheels and tracks take this as standing still.
  place(at, facing)
  place(at, facing)
  g.scene.scene.add(v.root)
  const style = document.createElement('style')
  g.scene.canvas.dataset.photograph = ''
  style.textContent = 'body * { visibility: hidden !important } canvas[data-photograph] { visibility: visible !important }'
  document.head.append(style)
  if (before) await new Function('v', 'g', `return (async () => {${before}\n})()`)(v, g)

  const middle = [(low[0] + high[0]) / 2, (low[1] + high[1]) / 2, (low[2] + high[2]) / 2]
  let look = null
  let drawn = 0
  const draw = g.scene.render.bind(g.scene)
  g.scene.render = (...given) => {
    const camera = g.scene.camera
    if (look) {
      camera.fov = look.fov
      camera.position.set(...look.from)
      camera.lookAt(...look.to)
      camera.updateMatrixWorld(true)
    }
    draw(...given)
    drawn++
  }
  window.__look = async ({ off, exact, fov, time }) => {
    const built = ([x, y, h]) => world(x, h + low[1], -y)
    look = exact
      ? { from: built(exact[0]), to: built(exact[1]), fov }
      : { from: world(middle[0] + off[0] * half, middle[1] + off[2] * half, middle[2] - off[1] * half), to: world(...middle), fov }
    g.scene.setTimeOfDay(time)
    const before = drawn
    await new Promise((done) => setTimeout(done, 700))
    if (drawn < before + 3) throw new Error('the game has stopped drawing')
  }
  // Its baked pictures come in by a worker of their own, after the model.
  await new Promise((done) => setTimeout(done, 1500))
  const size = [high[0] - low[0], high[1] - low[1], high[2] - low[2]].map((c) => c.toFixed(2))
  const baked = new Set()
  v.root.traverse((node) => node.material?.surface && baked.add(node.material.surface.source))
  return `${size[0]} m wide, ${size[1]} tall, ${size[2]} long, its origin ${(-low[1]).toFixed(2)} up; ` + ([...baked].map((s) => `surface ${s.width} ${s.format}`).join() || 'no baked surface')
}

let failed = null
try {
  const page = await until('Chrome', async () => (await (await fetch(`http://127.0.0.1:${CHROME}/json`)).json()).find((p) => p.type === 'page'))
  await until('Vite', () => fetch(`http://127.0.0.1:${VITE}/`))
  const socket = new WebSocket(page.webSocketDebuggerUrl)
  await new Promise((open) => (socket.onopen = open))
  const waiting = new Map()
  let id = 0
  socket.onmessage = ({ data }) => {
    const message = JSON.parse(data)
    waiting.get(message.id)?.(message.result ?? message)
    waiting.delete(message.id)
    if (message.method === 'Runtime.consoleAPICalled' && ['error', 'warning'].includes(message.params.type)) heard.add(message.params.args.map((a) => a.value ?? a.description).join(' ').slice(0, 300))
  }
  const heard = new Set()
  const send = (method, params = {}) => new Promise((done) => (waiting.set(++id, done), socket.send(JSON.stringify({ id, method, params }))))
  const run = async (expression) => {
    const { result, exceptionDetails } = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true })
    if (exceptionDetails) throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text)
    return result?.value
  }
  await send('Runtime.enable')
  await send('Page.navigate', { url: `http://127.0.0.1:${VITE}/` })
  await until('the game', () => run('!!(window.__game?.scene && __game.terrain && __game.tiles)'))
  await pause(3000)
  const js = option('--js')
  console.log(await run(`(${stand})(${JSON.stringify(kind)}, ${JSON.stringify(js ? readFileSync(js, 'utf8') : '')})`))

  mkdirSync(out, { recursive: true })
  const asked = views.map((name) => [name, { off: VIEWS[name].slice(0, 3), fov: VIEWS[name][3], time: VIEWS[name][4] }])
  const places = rest.filter((_, i) => rest[i - 1] === '--at')
  places.forEach((place, i) => {
    const [from, to, fov = '42'] = place.split(':')
    asked.push([places.length > 1 ? `at${i + 1}` : 'at', { exact: [from, to].map((p) => p.split(',').map(Number)), fov: Number(fov), time: noon }])
  })
  for (const [name, view] of asked) {
    await run(`__look(${JSON.stringify(view)})`)
    const file = resolve(out, `${option('--tag', kind)}_${name}.png`)
    writeFileSync(file, Buffer.from((await send('Page.captureScreenshot', { format: 'png' })).data, 'base64'))
    console.log(file)
  }
  for (const line of heard) if (/shader|WGSL|surface|validation/i.test(line)) console.log('page:', line)
  socket.close()
} catch (error) {
  failed = error
} finally {
  for (const child of started) child.kill()
  await pause(1000)
  rmSync(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 300 })
}
if (failed) console.error(failed.message)
process.exit(failed ? 1 : 0)
