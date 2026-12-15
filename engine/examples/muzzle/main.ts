import { Color, Fog, Material, Mesh, MuzzleFlashes, ParticleSystem, Scene, boxGeometry, planeGeometry } from '../../src'
import { setup, statsOverlay } from '../common'

// Muzzle flashes as the game draws them (client/src/render/effects.ts `muzzleFlare`): four rifles in a
// row, one firing across the view, one at 45° toward the eye, one straight at it and one away, each
// throwing its burning grains. `?freeze` draws one flash afresh every frame, for stills; `?day` lights
// the scene by day; `?scale=` sizes the flashes as a gun so many times a rifle's.
const params = new URLSearchParams(location.search)
const freeze = params.has('freeze')
const day = params.has('day')
const scale = Number(params.get('scale') ?? 1)
const { renderer, camera } = await setup()
const scene = new Scene()
const sky = day ? 0x9cc4e4 : 0x1a2230
scene.background.setHex(sky)
scene.fog = new Fog(80, 300)
scene.fog.color.setHex(sky)
scene.hemisphere.sky.setHex(day ? 0xdff3ff : 0x334055)
scene.hemisphere.ground.setHex(day ? 0x6b8f4e : 0x202820)
scene.sun.intensity = day ? 2.4 : 0.15
scene.sun.position.set(40, 60, 30)
scene.toneMapping = 'neutral'

const ground = new Mesh(planeGeometry(200, 200), new Material({ color: 0x5a6b48 }))
scene.add(ground)
const particles = new ParticleSystem(16384)
scene.add(particles)
const flashes = new MuzzleFlashes()
scene.add(flashes)

// The rifles, 3 m apart along x, 1.4 m up, each a barrel 0.8 m long ending at its muzzle. The camera is
// 6 m back along +z.
const ways = [[1, 0, 0], [0.7071, 0, 0.7071], [0, 0, 1], [0, 0, -1]] as const
const guns = ways.map((way, k) => {
  const muzzle = [-4.5 + k * 3, 1.4, 0] as const
  const barrel = new Mesh(boxGeometry(0.05, 0.05, 0.8), new Material({ color: 0x222222 }))
  barrel.position.set(muzzle[0] - way[0] * 0.4, muzzle[1], muzzle[2] - way[2] * 0.4)
  barrel.rotation.y = Math.atan2(way[0], way[2])
  scene.add(barrel)
  return { muzzle, way }
})
// `?at=k` looks at gun k from `?d=` metres.
const at = params.get('at')
const distance = Number(params.get('d') ?? 6)
const looked = -4.5 + Number(at ?? 0) * 3
camera.position.set(at === null ? 0 : looked, 1.6, distance)
camera.lookAt(at === null ? 0 : looked + 0.3, 1.4, 0)

const rand = (low: number, high: number) => low + Math.random() * (high - low)
/** A rifle's numbers from crates/looks (`RIFLE`), and the client's constants for its flash. */
const RIFLE = { flash: 0.8 * scale, flame: 0.35 * scale, star: 0.3 * scale, sparks: 8 }
function fire(muzzle: readonly number[], d: readonly number[]) {
  const size = rand(0.85, 1.15)
  const strength = rand(0.85, 1.1)
  flashes.spawn({
    at: muzzle as [number, number, number], direction: d as [number, number, number],
    reach: Math.max(RIFLE.flame * 1.6, RIFLE.flash * 0.8) * size, width: RIFLE.flash * 0.25 * size, star: RIFLE.star * size,
    glow: RIFLE.flash * 0.7, color: new Color().set(6 * strength, 4.5 * strength, 3.5 * strength), glowColor: new Color().set(2.2 * strength, 1.1 * strength, 0.4 * strength),
    life: freeze ? 1e-3 : 0.035 + 0.015 * RIFLE.flash, variant: Math.floor(Math.random() * 4), roll: rand(0, Math.PI * 2),
  })
  if (freeze) return
  for (let i = 0; i < RIFLE.sparks; i++) {
    const v = [d[0]! + (Math.random() - 0.5) * 0.25, d[1]! + (Math.random() - 0.5) * 0.25, d[2]! + (Math.random() - 0.5) * 0.25]
    const l = Math.hypot(v[0]!, v[1]!, v[2]!)
    const speed = rand(40, 90) / l
    particles.spawn({ position: muzzle as [number, number, number], velocity: [v[0]! * speed, v[1]! * speed, v[2]! * speed], life: rand(0.06, 0.2), size: [rand(0.004, 0.008), 0.003], color: 0xfff0c0, colorEnd: 0xff5a14, glow: 14, alpha: 1, gravity: 9.8, drag: 3, blend: 'additive', shape: 'spark' })
  }
}

const tick = statsOverlay(renderer, () => `flashes ${flashes.count}   particles ${particles.alive}`)
let last = performance.now()
let next = 0
const frame = (now: number) => {
  const dt = Math.min(0.05, (now - last) / 1000)
  last = now
  flashes.update(dt)
  particles.update(dt)
  if (freeze || now > next) {
    next = now + 110
    for (const gun of guns) fire(gun.muzzle, gun.way)
  }
  renderer.render(scene, camera)
  tick()
  requestAnimationFrame(frame)
}
requestAnimationFrame(frame)
