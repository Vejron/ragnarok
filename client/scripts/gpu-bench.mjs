// What a frame costs the GPU at a Retina laptop's size, view by view.
//
// Drives the real game in headless Chrome (WebGPU over Metal) with a 1512×982 window at device scale 2,
// so the drawing buffer is 3024×1964 at quality `high` (or `--quality`), the size of a 14" MacBook Pro's screen. At each
// view it stops the game's loop and times `frames` renders to `onSubmittedWorkDone`: whole frames to the
// GPU's finish, which headless Metal measures honestly where its per-pass timers do not. Variants
// (something turned off) are timed alternately with the full frame, `rounds` times, and the medians
// printed, so drift over the run falls on both alike.
//
//   node client/scripts/gpu-bench.mjs [--out <dir>] [--url <url>] [--world <name>] [--views a,b]
//                                     [--at 'name=x,z,yaw,pitch,above']
//                                     [--breakdown] [--parts a,b] [--extra 'name=<js>'] [--shoot]
//                                     [--rounds 5] [--frames 60] [--scale 2] [--label <name>]
//                                     [--quality high] [--against <url>]
//
// `--at` adds a view of your own: standing `above` metres over the ground (or a river's bed) at x, z,
// looking along `yaw` and `pitch`, at midday. It is timed with the named views, or alone with `--views name`.
//
// `--against` loads another build of the client from its own server beside this one, in a Chrome of its
// own (a window behind another is not drawn), and times it in turn with this one, as `against`: how a
// change is measured before and after.
//
// With no `--url` it starts Vite on port 5287 and loads `worlds/<--world>/`, or the world the editor
// activated (`worlds/active.json`). `--breakdown` also times the frame with each costly part turned off. Each view's
// screenshot goes to `--out` (default `bench-out/`, untracked) with the timings as JSON.
import { spawn } from 'node:child_process'
import { mkdirSync, writeFileSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const args = process.argv.slice(2)
const option = (name, fallback) => {
  const i = args.indexOf(`--${name}`)
  return i >= 0 && i + 1 < args.length && !args[i + 1].startsWith('--') ? args[i + 1] : fallback
}
const flag = (name) => args.includes(`--${name}`)
const client = resolve(dirname(fileURLToPath(import.meta.url)), '..')
const out = resolve(option('out', join(client, 'bench-out')))
const rounds = Number(option('rounds', 5))
const frames = Number(option('frames', 60))
const scale = Number(option('scale', 2))
const label = option('label', 'run')
const port = 5287
let url = option('url', null)
const against = option('against', null)
const world = option('world', null)
mkdirSync(out, { recursive: true })
const sleep = (ms) => new Promise((r) => setTimeout(r, ms))

/** Views: where the soldier stands, which way the camera looks, and the hour (`setTimeOfDay`). */
const VIEWS = {
  // The spawn: forest on the active world's start.
  forest: { phase: 0.5, yaw: 0, pitch: 0.05, place: null },
  // The highest ground near the spawn, looking out over the land: the most distance and impostors.
  vista: { phase: 0.45, yaw: 2.2, pitch: 0.12, place: 'hill' },
  // A shore, looking over water: the reflection pass.
  water: { phase: 0.55, yaw: null, pitch: 0.08, place: 'shore' },
  // Standing in a field of wheat, looking across it: the stalks near, the lid over the far side.
  field: { phase: 0.5, yaw: 0, pitch: 0.0, place: 'field' },
  // The spawn, looking down at the ground: whatever is put further along that line is in view and hidden.
  ground: { phase: 0.5, yaw: 0, pitch: -1.2, place: null },
  // The spawn at night with the headlamp on: the lights, beams, stars.
  night: { phase: 0.02, yaw: 0.3, pitch: 0.0, place: null, lamp: true },
  // Umeå's own places. A street of houses, the nearest a few metres off.
  street: { phase: 0.5, yaw: 2.53, pitch: 0.0, place: [-770.3, -2698.7, 1], world: 'umea' },
  // Blocks of flats along both sides of a road.
  centre: { phase: 0.5, yaw: 0.21, pitch: 0.08, place: [220.8, -973.4, 1], world: 'umea' },
  // Open grass out to 150 m and more.
  meadow: { phase: 0.5, yaw: 2.36, pitch: -0.05, place: [1388, -3612, 1], world: 'umea' },
  // Standing on a painted road, looking down along it.
  road: { phase: 0.5, yaw: -1.67, pitch: -0.4, place: [-1014, -3172.8, 1], world: 'umea' },
  // Boulders close by, and birch and pine trunks.
  rocks: { phase: 0.5, yaw: 0, pitch: -0.2, place: [-1477.4, -999.5, 1], world: 'umea' },
}

for (const [i, a] of args.entries()) {
  if (a !== '--at') continue
  const [name, numbers] = args[i + 1].split('=')
  const [x, z, yaw, pitch, above = 4] = numbers.split(',').map(Number)
  VIEWS[name] = { phase: 0.5, yaw, pitch, place: [x, z, above] }
}

/** What `--breakdown` turns off, one at a time: [name, JS that turns it off and returns an undo]. */
const PARTS = [
  ['shadows', `(() => { const s = e.sun.shadow; s.enabled = false; return () => { s.enabled = true } })()`],
  ['reflection', `(() => { const p = r.reflectionPlane; r.reflectionPlane = null; return () => { r.reflectionPlane = p } })()`],
  ['sky', `(() => { const k = e.sky; e.sky = null; return () => { e.sky = k } })()`],
  ['shafts+flare', `(() => { const a = e.shafts, b = e.flare; e.shafts = null; e.flare = null; return () => { e.shafts = a; e.flare = b } })()`],
  ['effects', `(() => { const hid = []; const walk = (n) => { if (n.prepare && n.draw && n.visible) { n.visible = false; hid.push(n) } n.children.forEach(walk) }; walk(e); return () => hid.forEach((n) => { n.visible = true }) })()`],
  ['trees', `(() => { const hid = []; const walk = (n) => { if (n.levels && n.visible) { n.visible = false; hid.push(n) } n.children.forEach(walk) }; walk(e); return () => hid.forEach((n) => { n.visible = true }) })()`],
  ['grass', `(() => { const hid = []; const walk = (n) => { if (n.visible && /grass/i.test(n.name ?? '')) { n.visible = false; hid.push(n) } n.children.forEach(walk) }; walk(e); return () => hid.forEach((n) => { n.visible = true }) })()`],
  ['buildings', `(() => { const hid = []; const walk = (n) => { if (n.visible && (n.userData.merged || n.userData.glass)) { n.visible = false; hid.push(n) } n.children.forEach(walk) }; walk(e); return () => hid.forEach((n) => { n.visible = true }) })()`],
  ['terrain', `(() => { const hid = []; const walk = (n) => { if (n.visible && n.userData.ground) { n.visible = false; hid.push(n) } n.children.forEach(walk) }; walk(e); return () => hid.forEach((n) => { n.visible = true }) })()`],
  ['crops', `(() => { const hid = []; const walk = (n) => { if (n.visible && /crops/i.test(n.name ?? '')) { n.visible = false; hid.push(n) } n.children.forEach(walk) }; walk(e); return () => hid.forEach((n) => { n.visible = true }) })()`],
]

/**
 * JS that draws the trees with their levels of detail scaled by `detail` (as the quality's `treeDetail`
 * does: the renderer's `detail` and the foliage's fade move together), and returns an undo.
 */
const treesAt = (detail) => `(() => {
  const was = r.detail, found = new Set()
  const walk = (n) => { if (n.levels && n.material?.uniforms?.fadeFrom !== undefined) found.add(n.material); n.children.forEach(walk) }
  walk(e)
  const set = (scale) => found.forEach((m) => { m.uniforms.fadeFrom *= scale; m.uniforms.fadeBand *= scale; m.needsUpdate() })
  set(${detail} / was)
  r.detail = ${detail}
  return () => { set(was / ${detail}); r.detail = was }
})()`

/**
 * A firefight in front of the camera, two hundredths of a second on, when every flash is at its
 * brightest: four tank guns and three rifles firing across the view and a shell bursting 25 m ahead.
 * `halos` is whether the lights have their halos (`halo` in `render/particles.ts`): the two variants'
 * difference is what the glow costs. The undo runs every particle to its end.
 */
const firefight = (halos) => `(async () => {
  const halos = ${halos}
  const { CANNON, RIFLE } = await import('/src/render/gunfire.ts')
  const { explosion, BLASTS } = await import('/src/render/explosion.ts')
  const c = g.scene.camera, p = c.position, f = c.getWorldDirection({ x: 0, y: 0, z: 0 })
  const fl = Math.hypot(f.x, f.z) || 1, fx = f.x / fl, fz = f.z / fl, rx = -fz, rz = fx
  const random = Math.random
  let seed = 7
  Math.random = () => (seed = (seed * 1664525 + 1013904223) >>> 0) / 4294967296
  const spawn = g.halo.spawn
  if (!halos) g.halo.spawn = () => {}
  const shot = (gun, ahead, side, up) => g.effects.gunfire({ x: p.x + fx * ahead + rx * side, y: p.y + up, z: p.z + fz * ahead + rz * side }, { x: rx, y: 0.05, z: rz }, gun, 1, g.fxWorld)
  for (const side of [-9, -3, 3, 9]) shot(CANNON, 14, side, 0.5)
  for (const side of [-2, 0, 2]) shot(RIFLE, 6, side, -0.2)
  const at = p.clone()
  at.x += fx * 25; at.z += fz * 25; at.y = g.scene.groundAt(at.x, at.z) + 0.3
  g.effects.burst(at, 5, BLASTS.shell.fire)
  explosion(g.fxWorld, g.debris, at, 5, BLASTS.shell, [0, 0])
  Math.random = random
  g.halo.spawn = spawn
  const pools = [g.smoke, g.glow, g.halo, g.blast]
  for (const pool of pools) pool.update(0.02)
  g.scene.render()
  return () => { g.debris.update(100); g.effects.update(100); for (const pool of pools) pool.update(100); g.scene.render(); g.scene.render() }
})()`

/**
 * A blast 18 m ahead of the camera, a tank shell's unless another is named, `seconds` on: at 0.15 the
 * shell's fireball is at its brightest, and at 1.5 the fire is out and its smoke stands at its widest,
 * with the threads its fragments drew still in the air. `buried`, the shell bursts 22 m along the camera's own line of sight,
 * for the `ground` view, which looks down: it is then in the middle of the view and under the ground,
 * which hides every pixel of it as a house or a ridge hides a blast behind it. The undo runs every
 * particle and fragment to its end.
 */
const blast = (seconds, buried = false, kind = 'shell', radius = 7) => `(async () => {
  const { explosion, BLASTS } = await import('/src/render/explosion.ts')
  const c = g.scene.camera, p = c.position, f = c.getWorldDirection({ x: 0, y: 0, z: 0 })
  const fl = Math.hypot(f.x, f.z) || 1
  const random = Math.random
  let seed = 7
  Math.random = () => (seed = (seed * 1664525 + 1013904223) >>> 0) / 4294967296
  const at = p.clone()
  if (${buried}) { at.x += f.x * 22; at.y += f.y * 22; at.z += f.z * 22 }
  else { at.x += f.x / fl * 18; at.z += f.z / fl * 18; at.y = g.scene.groundAt(at.x, at.z) + 0.3 }
  g.effects.burst(at, ${radius}, BLASTS.${kind}.fire)
  const world = ${buried} ? Object.create(g.fxWorld, { groundAt: { value: () => at.y - 0.3 } }) : g.fxWorld
  explosion(world, g.debris, at, ${radius}, BLASTS.${kind}, [0, 0])
  Math.random = random
  const pools = [g.smoke, g.glow, g.halo, g.blast]
  // In steps of a frame's length while its fragments fly, so that they leave their smoke as they would,
  // each drawn: a pool moves on only as it is drawn, by the last step it was given.
  const steps = Math.ceil(${seconds} / 0.016)
  for (let k = 0; k < steps; k++) {
    g.debris.update(${seconds} / steps)
    for (const pool of pools) pool.update(${seconds} / steps)
    g.scene.render()
  }
  return () => { g.debris.update(100); g.effects.update(100); for (const pool of pools) pool.update(100); g.scene.render(); g.scene.render() }
})()`

/**
 * A barrage: twelve tank shells in pairs every quarter of a second, 12 to 40 m ahead of the camera,
 * a fifth of a second after the last pair has landed, when the first shells' smoke stands and the
 * last ones' fire burns. The undo runs every particle and fragment to its end.
 */
const barrage = `(async () => {
  const { explosion, BLASTS } = await import('/src/render/explosion.ts')
  const c = g.scene.camera, p = c.position, f = c.getWorldDirection({ x: 0, y: 0, z: 0 })
  const fl = Math.hypot(f.x, f.z) || 1, fx = f.x / fl, fz = f.z / fl, rx = -fz, rz = fx
  const random = Math.random
  let seed = 7
  Math.random = () => (seed = (seed * 1664525 + 1013904223) >>> 0) / 4294967296
  const pools = [g.smoke, g.glow, g.halo, g.blast]
  const steps = 88
  for (let k = 0; k < steps; k++) {
    if (k % 15 === 0) {
      for (let n = 0; n < 2; n++) {
        const ahead = 12 + Math.random() * 28, side = (Math.random() - 0.5) * 30
        const at = p.clone()
        at.x += fx * ahead + rx * side; at.z += fz * ahead + rz * side; at.y = g.scene.groundAt(at.x, at.z) + 0.3
        g.effects.burst(at, 7, BLASTS.shell.fire)
        explosion(g.fxWorld, g.debris, at, 7, BLASTS.shell, [0, 0])
      }
    }
    g.debris.update(0.0167)
    g.effects.update(0.0167)
    for (const pool of pools) pool.update(0.0167)
    g.scene.render()
  }
  Math.random = random
  return () => { g.debris.update(100); g.effects.update(100); for (const pool of pools) pool.update(100); g.scene.render(); g.scene.render() }
})()`

/**
 * One small puff 60 m ahead in the game's pool `pool`: next to nothing drawn, so what is timed is
 * what its passes cost whenever anything in them is alive. In `smoke` that is the half-resolution
 * pass, the laying of it over the image and the effects pass that is laid in; in `glow`, which is
 * drawn at full size, the effects pass alone. The undo runs it to its end.
 */
const smokeFloor = (pool) => `(() => {
  const c = g.scene.camera, p = c.position, f = c.getWorldDirection({ x: 0, y: 0, z: 0 })
  const fl = Math.hypot(f.x, f.z) || 1
  const x = p.x + f.x / fl * 60, z = p.z + f.z / fl * 60
  g.${pool}.spawn({ position: [x, g.scene.groundAt(x, z) + 2, z], velocity: [0, 0, 0], life: 1000, size: [0.5, 0.5], color: 0x808080, alpha: 0.5, shape: 'puff', hold: true })
  g.${pool}.update(0.5)
  g.scene.render()
  return () => { g.${pool}.update(2000); g.scene.render(); g.scene.render() }
})()`

/**
 * The two rings of a tank shell's blast 18 m ahead, 0.4 s on, when the first has passed the camera:
 * the eye is inside both, so each is worked out for every pixel of the screen. The undo runs them out.
 */
const rings = `(async () => {
  const c = g.scene.camera, p = c.position, f = c.getWorldDirection({ x: 0, y: 0, z: 0 })
  const fl = Math.hypot(f.x, f.z) || 1
  const x = p.x + f.x / fl * 18, z = p.z + f.z / fl * 18
  g.effects.shockwave({ x, y: g.scene.groundAt(x, z) + 0.25, z }, 7)
  g.effects.update(0.4)
  g.scene.render()
  return () => { g.effects.update(100); g.scene.render(); g.scene.render() }
})()`

/** What `--parts` can also name, though `--breakdown` leaves them out: the frame drawn another way. */
const WAYS = [
  // Every tree as its solid, and every tree past a few metres as its impostor.
  ['solids', treesAt(20)],
  ['impostors', treesAt(0.1)],
  // The trees' levels twice as far out.
  ['trees2x', treesAt(2)],
  // Something added, as `gunsmoke` below is: its number is what it costs, negated.
  ['firefight', firefight(true)],
  ['firefightBare', firefight(false)],
  // Added too: a shell's blast filling the middle of the view, as fire and then as smoke.
  ['blast', blast(0.15)],
  ['blastSmoke', blast(1.5)],
  // The biggest of them, a rocket artillery round's, and a vehicle going up, each when its fire is at its widest.
  ['blastHeavy', blast(0.6, false, 'heavy', 13)],
  ['blastWreck', blast(0.6, false, 'wreck', 6)],
  // The same fire and smoke with the land in front of all of it, for the `ground` view: what a blast costs that nobody sees.
  ['blastBuried', blast(0.15, true)],
  ['blastSmokeBuried', blast(1.5, true)],
  ['barrage', barrage],
  ['smokeFloor', smokeFloor('smoke')],
  ['sparkFloor', smokeFloor('glow')],
  ['haloFloor', smokeFloor('halo')],
  // Added too: the rings its pressure sends out over the ground.
  ['blastRings', rings],
  // Not something turned off but something added, so its number is how much it costs, negated: a
  // volley of four tank guns firing across the view 14 m ahead and one at the camera's own muzzle,
  // six tenths of a second on, when the smoke has rolled out, a third of it billows from the blast's
  // book. The undo runs every particle to its end.
  ['gunsmoke', `(async () => {
    const { CANNON } = await import('/src/render/gunfire.ts')
    const c = g.scene.camera, p = c.position, f = c.getWorldDirection({ x: 0, y: 0, z: 0 })
    const fl = Math.hypot(f.x, f.z) || 1, fx = f.x / fl, fz = f.z / fl, rx = -fz, rz = fx
    const random = Math.random
    let seed = 7
    Math.random = () => (seed = (seed * 1664525 + 1013904223) >>> 0) / 4294967296
    const shot = (ahead, side, up) => g.effects.gunfire({ x: p.x + fx * ahead + rx * side, y: p.y + up, z: p.z + fz * ahead + rz * side }, { x: rx, y: 0.05, z: rz }, CANNON, 1, g.fxWorld)
    for (const side of [-9, -3, 3, 9]) shot(14, side, 0.5)
    shot(3, -1.5, -0.3)
    Math.random = random
    // The flashes and their halos are stepped with the smoke, so that six tenths of a second on they
    // are out, and run to their end with it: left alive they would be drawn in every part timed after this one.
    const pools = [g.smoke, g.glow, g.blast, g.halo]
    for (let k = 0; k < 6; k++) { g.effects.update(0.1); for (const pool of pools) pool.update(0.1); g.scene.render() }
    return () => { g.effects.update(100); for (const pool of pools) pool.update(100); g.scene.render(); g.scene.render() }
  })()`],
  // Added too: a tank's salvo of smoke standing full across the view 25 m ahead, and the camera in
  // the middle of one canister's cloud, each twelve seconds on, when the clouds are as thick as they get.
  ['smokescreen', smokeScreen([[25, -9], [25, -3], [25, 3], [25, 9]])],
  ['insmoke', smokeScreen([[0, 0]])],
  // The same salvo under the ground, for the `ground` view: what a screen behind a ridge costs.
  ['smokescreenBuried', smokeScreen([[30, -9], [30, -3], [30, 3], [30, 9]], true)],
]

/**
 * Smoke canisters lying `[ahead, side]` metres from the camera, their clouds grown for twelve seconds.
 * `buried`, `ahead` is along the camera's own line of sight, for the `ground` view, which looks down:
 * the clouds are then in view and under the ground, which hides them.
 */
function smokeScreen(spots, buried = false) {
  return `(() => {
    const c = g.scene.camera, p = c.position, f = c.getWorldDirection({ x: 0, y: 0, z: 0 })
    const fl = Math.hypot(f.x, f.z) || 1, fx = f.x / fl, fz = f.z / fl, rx = -fz, rz = fx
    const random = Math.random
    let seed = 11
    Math.random = () => (seed = (seed * 1664525 + 1013904223) >>> 0) / 4294967296
    const spots = ${JSON.stringify(spots)}.map(([ahead, side], i) => {
      if (${buried}) return { id: 900000 + i, at: [p.x + f.x * ahead + rx * side, p.y + f.y * ahead, p.z + f.z * ahead + rz * side] }
      const x = p.x + fx * ahead + rx * side, z = p.z + fz * ahead + rz * side
      return { id: 900000 + i, at: [x, g.scene.groundAt(x, z), z] }
    })
    const eye = { x: p.x, z: p.z }
    for (let k = 0; k < 120; k++) {
      for (const s of spots) g.screens.smoke(s.id, s.at, [0, 0, 0], 1000 + k * 0.1, 0.1)
      g.screens.update(eye, 0.1)
    }
    Math.random = random
    g.scene.render()
    return () => { for (const s of spots) g.screens.end(s.id); g.screens.update(eye, 100); g.scene.render(); g.scene.render() }
  })()`
}

// ---- Vite and Chrome ----

let vite = null
if (!url) {
  url = `http://127.0.0.1:${port}/`
  let up = false
  try { up = (await fetch(url)).ok } catch {}
  if (!up) {
    const env = world ? { ...process.env, VITE_WORLD_BASE: `/worlds/${world}/` } : process.env
    vite = spawn('npx', ['vite', '--port', String(port), '--strictPort', '--host', '127.0.0.1'], { cwd: client, stdio: 'ignore', env })
    for (let i = 0; i < 100 && !up; i++) {
      await sleep(300)
      try { up = (await fetch(url)).ok } catch {}
    }
    if (!up) throw new Error('Vite did not start')
  }
}

// On Windows Chrome's WebGPU runs over D3D12, its default; on a Mac over Metal.
const windows = process.platform === 'win32'
const chromePath = windows ? 'C:/Program Files/Google/Chrome/Application/chrome.exe' : '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome'
const chromes = []
const stop = () => { for (const chrome of chromes) chrome.kill(); vite?.kill() }
process.on('exit', stop)

/** Starts Chrome with a profile and a DevTools port of its own, and returns its page's address. */
async function startChrome(profile, debugPort) {
  chromes.push(spawn(chromePath, [
    '--headless=new', '--enable-unsafe-webgpu', ...(windows ? [] : ['--use-angle=metal']), `--remote-debugging-port=${debugPort}`,
    `--user-data-dir=${join(out, profile)}`, '--window-size=1512,982', `--force-device-scale-factor=${scale}`,
    '--no-first-run', '--mute-audio', '--disable-background-timer-throttling', '--disable-renderer-backgrounding', 'about:blank',
  ], { stdio: 'ignore' }))
  for (let i = 0; i < 50; i++) {
    await sleep(200)
    try {
      const page = (await (await fetch(`http://127.0.0.1:${debugPort}/json`)).json()).find((t) => t.type === 'page')
      if (page) return page.webSocketDebuggerUrl
    } catch {}
  }
  throw new Error('Chrome did not start')
}

// ---- In the page ----

/** `window.__bench`: goes to a view, stops and starts the game's loop, and times frames. */
const IN_PAGE = `(() => {
  const g = window.__game
  const sleep = (ms) => new Promise((f) => setTimeout(f, ms))
  // The predictor's state is a new object every tick: it is read afresh, not kept.
  const state = { get position() { return g.predictor.state.position } }
  const start = [state.position[0], state.position[2]]
  const place = (x, z, above = 1) => g.predictor.place(x, g.terrain.heightAt(x, z) + above, z)
  window.__bench = {
    async view(v) {
      g.scene.setTimeOfDay(v.phase)
      if (g.player) g.player.lamp = !!v.lamp
      let yaw = v.yaw
      place(start[0], start[1])
      await sleep(300)
      if (v.place === 'hill') {
        let best = [start[0], start[1], -1e9]
        for (let x = -350; x <= 350; x += 10) for (let z = -350; z <= 350; z += 10) {
          const h = g.terrain.heightAt(start[0] + x, start[1] + z)
          if (Number.isFinite(h) && h > best[2]) best = [start[0] + x, start[1] + z, h]
        }
        place(best[0], best[1])
      } else if (Array.isArray(v.place)) {
        place(v.place[0], v.place[1], v.place[2])
        // The tiles there must come in before the ground's height is known: placed again once they have.
        await g.tiles.prime(v.place[0], v.place[1])
        place(v.place[0], v.place[1], v.place[2])
      } else if (v.place === 'shore') {
        const wet = (x, z) => { const w = g.fxWorld.waterAt?.(x, z); return typeof w === 'number' && w > g.terrain.heightAt(x, z) + 0.3 }
        let found = null
        // Out from the spawn 250 m at a time, east and west by turns.
        for (let step = 0; step <= 8 && !found; step++) {
          if (step) { place(start[0] + (step % 2 ? 1 : -1) * Math.ceil(step / 2) * 250, start[1]); await sleep(2500) }
          const p = state.position
          for (let r = 10; r < 400 && !found; r += 10) for (let a = 0; a < 48 && !found; a++) {
            const x = p[0] + Math.cos(a / 48 * 6.283) * r, z = p[2] + Math.sin(a / 48 * 6.283) * r
            if (wet(x, z)) found = [x, z, p[0], p[2]]
          }
        }
        if (!found) return 'no water'
        let [x, z, sx, sz] = found
        const dx = sx - x, dz = sz - z, l = Math.hypot(dx, dz)
        for (let t = 0; t < l; t += 2) {
          const qx = x + dx / l * t, qz = z + dz / l * t
          if (!wet(qx, qz)) { x = qx + dx / l * 6; z = qz + dz / l * 6; break }
        }
        place(x, z, 4)
        yaw = Math.atan2(dx / l, dz / l)
      } else if (v.place === 'field') {
        // The nearest spot with wheat 25 m every way round it.
        const sown = (x, z) => (g.crops?.shadeAt(x, z) ?? 0) > 0
        const deep = (x, z) => sown(x, z) && [[25, 0], [-25, 0], [0, 25], [0, -25]].every(([dx, dz]) => sown(x + dx, z + dz))
        let found = null
        // Out from the spawn 250 m at a time, east and west by turns, as for a shore.
        for (let step = 0; step <= 12 && !found; step++) {
          if (step) { place(start[0] + (step % 2 ? 1 : -1) * Math.ceil(step / 2) * 250, start[1]); await sleep(2500) }
          const p = state.position
          for (let r = 0; r < 400 && !found; r += 10) for (let a = 0; a < 48 && !found; a++) {
            const x = p[0] + Math.cos(a / 48 * 6.283) * r, z = p[2] + Math.sin(a / 48 * 6.283) * r
            if (deep(x, z)) found = [x, z]
          }
        }
        if (!found) return 'no field'
        place(found[0], found[1])
      }
      g.input.yaw = yaw
      g.input.pitch = v.pitch
      // Let the tiles round the new place load, and what grows and stands on them be laid out: until what
      // is drawn has kept to within a hundredth for a second and a half with no tile's ground or buildings
      // still being made again for how far off they now are, or ten seconds have gone.
      await g.tiles.prime(state.position[0], state.position[2])
      const making = () => g.view.relevelling.size + g.view.remeshing.size
      for (let i = 0, steady = 0, last = 0; i < 20 && steady < 3; i++) {
        await sleep(500)
        const now = g.scene.renderer.stats.triangles
        steady = Math.abs(now - last) < last * 0.01 && making() === 0 ? steady + 1 : 0
        last = now
      }
      return 'ok'
    },
    pause() {
      cancelAnimationFrame(g.frameHandle)
      g.scene.setRenderScale(1)
      const r = g.scene.renderer
      return r.width + 'x' + r.height
    },
    resume() {
      g.frameHandle = requestAnimationFrame((t) => g.frame(t))
    },
    async time(n) {
      const s = g.scene, r = s.renderer
      // Twice to settle: targets made, pipelines compiled.
      s.render(); s.render()
      await r.device.queue.onSubmittedWorkDone()
      const t = performance.now()
      for (let i = 0; i < n; i++) s.render()
      await r.device.queue.onSubmittedWorkDone()
      return (performance.now() - t) / n
    },
    // After a variant's undo: frames drawn one at a time until the pools it filled have read back that
    // they are empty (a count read every tenth frame, which lands only between tasks). Until then they
    // are still simulated and drawn, with their passes, and the next variant would be timed with them.
    async settle() {
      for (let i = 0; i < 24; i++) {
        g.scene.render()
        await g.scene.renderer.device.queue.onSubmittedWorkDone()
        await new Promise((done) => setTimeout(done))
      }
    },
    stats() {
      g.scene.render()
      const st = g.scene.renderer.stats
      return { draws: st.drawCalls, triangles: Math.round(st.triangles), cpuMs: +st.cpuMs.toFixed(2) }
    },
  }
  return 1
})()`

/** A DevTools connection: `send` asks and waits, `on` hears events. */
async function connect(address) {
  const ws = new WebSocket(address)
  await new Promise((r) => ws.addEventListener('open', r))
  let id = 0
  const pending = new Map(), heard = []
  ws.addEventListener('message', (event) => {
    const msg = JSON.parse(event.data)
    if (msg.id && pending.has(msg.id)) { pending.get(msg.id)(msg); pending.delete(msg.id) }
    else for (const f of heard) f(msg)
  })
  // Every call gives up after two minutes rather than hang the run on a reply lost to a navigation.
  const send = (method, params = {}) => new Promise((r) => {
    const i = ++id
    const timer = setTimeout(() => { pending.delete(i); console.log(`no reply to ${method}`); r({}) }, 120000)
    pending.set(i, (msg) => { clearTimeout(timer); r(msg) })
    ws.send(JSON.stringify({ id: i, method, params }))
  })
  return { send, on: (f) => heard.push(f), close: () => ws.close() }
}

const errors = []

/** Opens the game at `url` in a Chrome of its own and waits until it draws. */
async function openGame(url, profile, debugPort) {
  const tab = await connect(await startChrome(profile, debugPort))
  tab.on((msg) => {
    if (msg.method === 'Runtime.consoleAPICalled' && msg.params.type === 'error') {
      errors.push(msg.params.args.map((a) => a.value ?? a.description ?? '').join(' '))
    }
    if (msg.method === 'Runtime.exceptionThrown') errors.push(msg.params.exceptionDetails.exception?.description ?? msg.params.exceptionDetails.text)
  })
  const evaluate = async (expression, timeout = 0) => {
    const asked = tab.send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true })
    // A reply can be lost when the page navigates under it: polls give up and ask again.
    const reply = await (timeout ? Promise.race([asked, sleep(timeout).then(() => ({}))]) : asked)
    if (reply.result?.exceptionDetails) throw new Error(reply.result.exceptionDetails.exception?.description ?? reply.result.exceptionDetails.text)
    return reply.result?.result?.value
  }
  await tab.send('Runtime.enable')
  await tab.send('Page.enable')
  tab.send('Page.navigate', { url })
  await sleep(3000)
  await evaluate(`localStorage.setItem('ragnarok.quality', '${option('quality', 'high')}'); 1`, 5000)
  tab.send('Page.navigate', { url })
  await sleep(1000)
  let ready = false
  for (let i = 0; i < 80 && !ready; i++) {
    await sleep(500)
    ready = await evaluate('!!(window.__game?.scene?.renderer && window.__game.scene.renderer.stats.drawCalls > 50)', 3000)
  }
  if (!ready) {
    const shown = await evaluate('document.visibilityState + ": " + document.body.innerText.slice(0, 200)', 3000)
    throw new Error(`The game at ${url} did not start (${shown}): ${errors.slice(0, 5).join(' | ')}`)
  }
  await sleep(3000)
  await evaluate(`(() => { const s = document.createElement('style'); s.textContent = '* { visibility: hidden !important; backdrop-filter: none !important; } canvas { visibility: visible !important; }'; document.head.appendChild(s); return 1 })()`)
  await evaluate(IN_PAGE)
  return { evaluate, close: tab.close }
}

const [game, other] = await Promise.all([openGame(url, 'profile', 9334), against ? openGame(against, 'profile-against', 9335) : null])
const games = other ? [game, other] : [game]
const evaluate = game.evaluate

/**
 * Saves the canvas as `<file>.png`: drawn and read back in one task, so the picture is the frame just
 * drawn (the page's own screenshot waits on the compositor, which a heavy world can stall).
 */
async function shoot(file, evaluate = game.evaluate) {
  // Fetched a piece at a time: Node's WebSocket drops the connection on a message of more than about 4 MB,
  // which a Retina-sized picture is, and every call after it would then wait out its two minutes.
  const length = await evaluate(`(() => { const s = window.__game.scene; s.render(); window.__shot = s.canvas.toDataURL('image/png').split(',')[1]; return window.__shot.length })()`, 30000)
  if (typeof length !== 'number') return
  let data = ''
  for (let at = 0; at < length; at += SHOT_PIECE) data += await evaluate(`window.__shot.slice(${at}, ${at + SHOT_PIECE})`, 30000)
  await evaluate('(() => { window.__shot = null; return 1 })()')
  writeFileSync(join(out, `${file}.png`), Buffer.from(data, 'base64'))
}

/** How much of a screenshot's base64 is fetched in one reply, characters. */
const SHOT_PIECE = 1 << 20

const median = (a) => a.slice().sort((x, y) => x - y)[a.length >> 1]
const views = (option('views', null)?.split(',') ?? Object.keys(VIEWS)).filter((v) => VIEWS[v] && (!VIEWS[v].world || VIEWS[v].world === world))
// `--parts a,b` limits the breakdown to those (or names one of `WAYS`); `--extra name=<js returning an undo>` adds one of your own.
const only = option('parts', null)?.split(',')
const extra = args.flatMap((a, i) => (a === '--extra' ? [args[i + 1].split(/=(.*)/s).slice(0, 2)] : []))
const variants = [['full', null], ...(flag('breakdown') || only ? PARTS.filter(([p]) => !only || only.includes(p)) : []), ...WAYS.filter(([w]) => only?.includes(w)), ...extra]
const results = {}
for (const name of views) {
  if (flag('verbose')) console.log(`${name}: placing`)
  const [placed] = await Promise.all(games.map((g) => g.evaluate(`window.__bench.view(${JSON.stringify(VIEWS[name])})`)))
  if (flag('verbose')) console.log(`${name}: ${placed}`)
  if (placed !== 'ok') {
    console.log(`${name}: ${placed}`)
    continue
  }
  if (!flag('no-shots')) {
    await shoot(`${label}-${name}`)
    if (other) await shoot(`${label}-${name}-against`, other.evaluate)
  }
  const [size] = await Promise.all(games.map((g) => g.evaluate('window.__bench.pause()')))
  const times = Object.fromEntries([...variants.map(([v]) => v), ...(other ? ['against'] : [])].map((v) => [v, []]))
  for (let round = 0; round < rounds; round++) {
    for (const [variant, off] of variants) {
      const ms = await evaluate(`(async () => {
        const g = window.__game, r = g.scene.renderer, e = g.scene.scene
        const undo = await ${off ?? 'null'}
        try { return await window.__bench.time(${frames}) } finally { undo?.(); await window.__bench.settle() }
      })()`)
      times[variant].push(ms)
      if (flag('verbose')) console.log(`  ${variant} ${ms?.toFixed?.(2)}`)
    }
    if (other) times.against.push(await other.evaluate(`window.__bench.time(${frames})`))
  }
  const stats = await evaluate('window.__bench.stats()')
  // `--shoot`: a screenshot of each variant too, to see what it changes, and what it draws.
  const drawn = {}
  if (flag('shoot')) {
    for (const [variant, off] of variants.slice(1)) {
      await evaluate(`(() => { const g = window.__game, r = g.scene.renderer, e = g.scene.scene; window.__undo = ${off}; return Promise.resolve(window.__undo).then((undo) => { window.__undo = undo; return 1 }) })()`)
      await shoot(`${label}-${name}-${variant}`)
      drawn[variant] = await evaluate('window.__bench.stats()')
      await evaluate('(() => { window.__undo?.(); return 1 })()')
    }
  }
  const statsAgainst = other ? await other.evaluate('window.__bench.stats()') : undefined
  await Promise.all(games.map((g) => g.evaluate('window.__bench.resume()')))
  const full = median(times.full)
  results[name] = { size, stats, statsAgainst, drawn, ms: Object.fromEntries(Object.entries(times).map(([v, t]) => [v, +median(t).toFixed(3)])) }
  const parts = Object.entries(results[name].ms).filter(([v]) => v !== 'full' && v !== 'against').map(([v, ms]) => `${v} −${(full - ms).toFixed(2)}`)
  console.log(`${name.padEnd(7)} ${size}  ${full.toFixed(2)} ms  (${stats.draws} draws, ${(stats.triangles / 1e6).toFixed(2)} M tris)${other ? `, against ${median(times.against).toFixed(2)} ms (${statsAgainst.draws} draws, ${(statsAgainst.triangles / 1e6).toFixed(2)} M tris)` : ''}${parts.length ? `\n        ${parts.join('  ')}` : ''}`)
}
writeFileSync(join(out, `${label}.json`), JSON.stringify({ label, rounds, frames, scale, results, errors: errors.slice(0, 20) }, null, 2))
if (errors.length) console.log(`console errors:\n  ${errors.slice(0, 8).join('\n  ')}`)
for (const g of games) g.close()
stop()
process.exit(0)
