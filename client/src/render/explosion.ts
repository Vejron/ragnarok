import { type Book, Mesh, boxGeometry, Vector3, type Material } from '@ragnarok/engine'
import { litMaterial } from './lit'
import { SURFACE_ASPHALT, SURFACE_WATER } from '@/sim/surface'
import type { Debris } from './debris'
import { halo } from './particles'
import { winter } from './season'
import type { FxWorld } from './tyres'
import { BLAST_VARY, GROUND, STRUCK_HIGH, blend, crowdShare, facing, slowed, soilOf, type ExplosionProfile, type Soil } from './looks'

export { BLASTS, type ExplosionProfile } from './looks'

/** Beyond this the sparks, earth and debris are not worth drawing, metres: only the fire and the smoke of a blast `FAR_RADIUS` metres in radius or more. */
const FAR = 150
const FAR_RADIUS = 5
/** Beyond this nothing of a blast is drawn, metres. The server tells of none further off (`INTEREST_RADIUS`), but for a drone's pilot. */
const FARTHEST = 400
/** Beyond this the tumbling chunks (meshes) are skipped, metres. */
const CHUNK_RANGE = 80
/** How nearly along a blast's own way the eye must look to see it from its top and not from its side: the cosine of the angle between them. */
const FROM_ABOVE = 0.74

/** The most fire a blast's roll can give it, as a weight: what the widest of them may cover of the screen. */
const MOST_FIRE = 1.5

type V3 = [number, number, number]
const UP: V3 = [0, 1, 0]

const rand = (low: number, high: number) => low + Math.random() * (high - low)
const within = ([low, high]: readonly [number, number]) => rand(low, high)
const dot = (a: V3, b: V3) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2]

const chunkGeometry = boxGeometry(1, 1, 1)
/** The chunks' materials, one a colour and shared by every chunk of it, so a blast makes none. */
const chunkMaterials = new Map<number, Material>()

function chunkMaterial(color: number): Material {
  let material = chunkMaterials.get(color)
  if (!material) chunkMaterials.set(color, (material = litMaterial({ color })))
  return material
}

/** How often a flying fragment leaves a puff of smoke behind it, seconds: with every frame, so the puffs run together into a thread. */
const TRAIL_EVERY = 0.015

/** `color` made `by` times as bright. */
function shade(color: number, by: number): number {
  const channel = (shift: number) => Math.min(255, Math.round(((color >> shift) & 255) * by)) << shift
  return channel(16) | channel(8) | channel(0)
}

/** One blast, as each of its layers is told of it. */
interface Blast {
  world: FxWorld
  at: Vector3
  radius: number
  profile: ExplosionProfile
  /** The radius against 5 m, how much faster what it throws goes for it (its root), and how much longer it all takes. */
  scale: number
  root: number
  slow: number
  /** Whether it went off on the ground, and not on a wall or a hull over it. */
  grounded: boolean
  /** Which way it goes (`facing`), and two ways across what it went off on. */
  way: V3
  across: [V3, V3]
  /** The way its shell flew over the ground, as `explosion` is told; nothing off a wall, which throws all of it back. */
  lean: readonly [number, number]
  water: boolean
  /** Whether there is snow on what it went off on: all but the ploughed roads in a winter world. */
  snow: boolean
  /** What it throws up, and its colour. */
  soil: Soil
  earth: number
  /** What was rolled for this blast alone (`BLAST_VARY`), and the way it is thrown further than another, as long as how much further. */
  fire: number
  height: number
  spread: number
  tint: number
  side: V3
  /** The way from it to the eye, a unit vector. */
  eye: V3
  /** `n` of something the profile has `weight` of, thinned in a crowded room: one at the least. */
  count(n: number, weight: number): number
}

/** A way out of a blast: `out` of the way across what it went off on, at `heading` round it, and `up` of the way it goes. */
function thrown(b: Blast, heading: number, out: number, up: number): V3 {
  const [u, v] = b.across
  const x = Math.cos(heading) * out, z = Math.sin(heading) * out
  return [u[0] * x + v[0] * z + b.way[0] * up, u[1] * x + v[1] * z + b.way[1] * up, u[2] * x + v[2] * z + b.way[2] * up]
}

/** The normal of the ground at (x, z), a unit vector: over a couple of metres, so that no single stone tips a blast. */
function normalAt(world: FxWorld, x: number, z: number): V3 {
  const reach = 1.5
  const dx = world.groundAt(x - reach, z) - world.groundAt(x + reach, z)
  const dz = world.groundAt(x, z - reach) - world.groundAt(x, z + reach)
  const length = Math.hypot(dx, reach * 2, dz)
  return [dx / length, (reach * 2) / length, dz / length]
}

/** Two unit vectors square to `n` and to each other. */
function squareTo(n: V3): [V3, V3] {
  const [a, b, c]: V3 = Math.abs(n[1]) > 0.9 ? [1, 0, 0] : UP
  const u: V3 = [b * n[2] - c * n[1], c * n[0] - a * n[2], a * n[1] - b * n[0]]
  const length = Math.hypot(...u)
  u[0] /= length; u[1] /= length; u[2] /= length
  return [u, [n[1] * u[2] - n[2] * u[1], n[2] * u[0] - n[0] * u[2], n[0] * u[1] - n[1] * u[0]]]
}

/**
 * A blast of `radius` metres at `at`, in layers: a fireball, for some a jet of fire through it, sparks
 * and embers on ballistic arcs, a fan of earth thrown up in fingers, a skirt of dust along the ground,
 * clods, smoke that climbs after the fire is gone, a haze that hangs low after that, and chunks and
 * fragments that fly clear of it all. How much of each and in what shape is its `profile`'s
 * (`looks::blasts::Blast`), how far it differs from the last of its kind is rolled here once for all of
 * it, and what it throws up is the ground's own (`Soil`). Everything is particles or `debris`, so there is
 * nothing to clean up. Far off only the fire and the smoke are drawn.
 *
 * The fireball and the smoke are a few big billboards that play the engine's books (EFFECTS.md#blasts):
 * a handful of them, leaning, mirrored, paced and swirled differently, is a blast. Looked at along the
 * way the blast goes, as from a drone over it or facing a wall that is hit, they play the books seen from
 * above.
 *
 * `lean` is the way the shell was flying over the ground (x, z), as long as the share of its flight
 * that lay along the ground: nothing for one from straight above, which throws evenly all round and
 * high; a unit for one skimming in, which throws its earth and sparks low and far ahead of it and
 * hardly any back the way it came. One that met a wall or a hull throws them back at who fired it.
 */
export function explosion(world: FxWorld, debris: Debris, at: Vector3, radius: number, profile: ExplosionProfile, lean: readonly [number, number]) {
  const distance = world.camera.distanceTo(at)
  if (distance > FARTHEST || (distance > FAR && radius < FAR_RADIUS)) return
  // A crowded room thins its blasts before the pools start evicting each other. Smoke is drawn blended and
  // overlaps itself, so what it costs is the pixels it covers, and a few hundred big puffs is already a lot.
  const budget = crowdShare(world.smoke.alive)
  const grounded = at.y - world.groundAt(at.x, at.z) < STRUCK_HIGH
  const normal = grounded ? normalAt(world, at.x, at.z) : null
  const way = facing(normal, lean)
  const surface = world.surfaceAt(at.x, at.z)
  const water = grounded && surface === SURFACE_WATER
  const soil = grounded ? soilOf(surface) : GROUND.struck
  const heading = rand(0, Math.PI * 2)
  const aside = within(BLAST_VARY.lopsided)
  const scale = radius / 5
  const b: Blast = {
    world, at, radius, profile, scale, root: Math.sqrt(scale), slow: slowed(radius), grounded, way, across: squareTo(normal ?? way), lean: grounded ? lean : [0, 0], water, soil,
    snow: winter && grounded && !water && !profile.wreck && surface !== SURFACE_ASPHALT,
    earth: profile.wreck ? GROUND.wreck : water ? GROUND.water : soil.color,
    fire: within(BLAST_VARY.fire), height: within(BLAST_VARY.height), spread: within(BLAST_VARY.spread), tint: within(BLAST_VARY.tint),
    side: [0, 0, 0],
    eye: [(world.camera.x - at.x) / Math.max(distance, 0.01), (world.camera.y - at.y) / Math.max(distance, 0.01), (world.camera.z - at.z) / Math.max(distance, 0.01)],
    count: (n, weight) => Math.max(1, Math.round(n * weight * budget)),
  }
  b.side = thrown(b, heading, aside, 0)

  if (distance > FAR) {
    fireball(b, 1)
    column(b, 2)
    return
  }
  fireball(b, b.count(4, Math.min(profile.fire * b.fire, MOST_FIRE)))
  flash(b)
  if (profile.jet > 0) jet(b)
  sparks(b)
  if (profile.fingers > 0) fan(b)
  skirt(b)
  clods(b)
  column(b, b.count(3, profile.smoke))
  // Not after a rapid-fire gun's rounds, each of whose would still hang when thirty more had landed, nor on water.
  if (profile.ring && !water) haze(b)
  // Solid chunks are skipped from far off, where they would be a speck.
  if (distance < CHUNK_RANGE) chunks(b, debris, budget >= 1)
}

/** The book a fire of `kind` or the smoke plays, going `way`, as the eye sees it: from its side, its top along `way`, or from above. */
function bookOf(kind: ExplosionProfile['kind'] | 'smoke', way: V3, eye: V3): { book: Book; axis?: V3 } {
  // A burst is flung out alike every way, so it has no top.
  if (kind === 'burst') return { book: 'burst' }
  if (Math.abs(dot(way, eye)) > FROM_ABOVE) return { book: kind === 'smoke' ? 'smokeAbove' : 'fireAbove' }
  return { book: kind, axis: way }
}

/**
 * The fireball: the book of its kind of fire, a big one at the heart and smaller ones round it, each
 * swelling out white-hot, darkening to soot and breaking up (HDR, so the hottest of it burns white).
 * High explosive's are flung further and burn out at once, and fuel's climb as they roll.
 */
function fireball(b: Blast, count: number) {
  const { world, at, radius, profile, way, lean, side } = b
  const fuel = profile.kind === 'fuel', burst = profile.kind === 'burst'
  const book = bookOf(profile.kind, way, b.eye)
  // Its smoke is soot while the fire burns and greys as it thins; the less it burns, the darker it is.
  const dark = b.tint * (0.6 + 0.4 * b.fire)
  for (let i = 0; i < count; i++) {
    const heading = rand(0, Math.PI * 2)
    // The biggest at the heart stands over the rest, and those furthest out lie lowest: a dome, not a wall.
    const far = i ? Math.random() : 0
    const out = i ? radius * (0.2 + 0.35 * far) * b.spread : 0
    const big = i ? rand(1.05, 1.3) - 0.45 * far : burst ? 1.35 : 1.5
    const up = radius * (fuel ? rand(0.15, 0.6) : i ? 0.35 - 0.3 * far : 0.45)
    const [x, y, z] = thrown(b, heading, out, up)
    const carry = burst ? 0.4 : 0.8
    world.blast.spawn({
      position: [at.x + x + side[0] * radius * 0.3, at.y + y + side[1] * radius * 0.3, at.z + z + side[2] * radius * 0.3],
      // Carried a little the way the shell was going.
      velocity: [(x + lean[0] * radius * 0.5) * carry, y * carry + rand(0.5, 2) * b.root * (fuel ? 1.6 : 1), (z + lean[1] * radius * 0.5) * carry],
      life: profile.burn * b.slow * rand(0.8, 1.2),
      size: [radius * big * (burst ? 0.8 : fuel ? 0.75 : 0.9), radius * big * (burst ? 1.35 : fuel ? 1.6 : 1.5)],
      color: shade(profile.wreck ? 0x0c0c0c : 0x1c1c1c, dark),
      colorEnd: shade(profile.wreck ? 0x343332 : burst ? profile.smokeColor[1] : 0x8a8884, dark),
      glow: 9 * Math.min(b.fire, 1.15),
      shape: 'book',
      ...book,
      spin: [-0.25, 0.25],
      alpha: 1,
      gravity: fuel ? -1.6 : -0.8,
      drag: 1.5,
    })
  }
}

/** How wide the white-hot core of a fire opens, against the blast's radius, and how long it lasts, seconds: high explosive's is a wink, and fuel has hardly any. */
const CORE = { burst: { wide: 0.6, life: 0.13 }, ball: { wide: 0.65, life: 0.18 }, fuel: { wide: 0.55, life: 0.2 } } as const

/** The white-hot core of a blast (`CORE`), and a glow round it that fades with the fire. */
function flash(b: Blast) {
  const { world, at, radius, profile, way, scale } = b
  const core = CORE[profile.kind]
  halo(world.halo, [at.x + way[0] * radius * 0.3, at.y + way[1] * radius * 0.3, at.z + way[2] * radius * 0.3], radius * 1.2, 0.3 * profile.burn * b.slow, 0xff8a2a, 5 * Math.min(profile.fire * b.fire, 1.5))
  for (let i = 0; i < b.count(6, profile.fire); i++) {
    const [x, y, z] = thrown(b, rand(0, Math.PI * 2), rand(0, 0.8) * radius, rand(0.5, 3) * scale)
    world.glow.spawn({
      position: at,
      velocity: [x, y, z],
      life: core.life * b.slow * rand(0.7, 1.4),
      size: [radius * core.wide * 0.6, radius * core.wide],
      color: i % 2 ? 0xfff6d8 : 0xffd27a,
      colorEnd: 0xff9a30,
      glow: 8,
      alpha: 0.9,
      drag: 3,
    })
  }
}

/** A jet of white-hot fire out of a blast the way it goes, with grains of it flying on ahead as lines of light. */
function jet(b: Blast) {
  const { world, at, radius, profile, way } = b
  const reach = profile.jet * radius * rand(0.8, 1.2)
  // The air stops it within a fifth of a second or so, so it goes as far as its speed over its drag.
  const drag = 7
  for (let i = 0; i < b.count(8, 1); i++) {
    const share = (i + 1) / 8
    const wide = 0.12 * (1.2 - share)
    const [x, y, z] = thrown(b, rand(0, Math.PI * 2), wide, 1)
    const speed = reach * share * drag
    world.glow.spawn({
      position: at,
      velocity: [x * speed, y * speed, z * speed],
      life: rand(0.22, 0.42) * b.slow,
      size: [radius * 0.12, radius * (0.42 - 0.22 * share)],
      color: 0xfff2d0,
      colorEnd: 0xff7a1e,
      glow: 7,
      stretch: 0.03,
      alpha: 0.9,
      drag,
    })
  }
  for (let i = 0; i < b.count(16, 1); i++) {
    const [x, y, z] = thrown(b, rand(0, Math.PI * 2), rand(0, 0.4), 1)
    const speed = rand(18, 55) * b.root
    world.glow.spawn({
      position: [at.x + way[0] * 0.3, at.y + way[1] * 0.3, at.z + way[2] * 0.3],
      velocity: [x * speed, y * speed, z * speed],
      life: rand(0.2, 0.7),
      size: [0.05, 0.03],
      color: 0xfff0c0,
      colorEnd: 0xff6a1a,
      glow: 7,
      shape: 'spark',
      alpha: 1,
      gravity: 9,
      drag: 1.6,
    })
  }
}

/** Sparks, hot and falling in arcs, some of which bounce off the ground and skitter, and a few embers that drift up on the hot air. */
function sparks(b: Blast) {
  const { world, at, profile, scale, lean } = b
  for (let i = 0; i < b.count(32, profile.sparks * b.soil.sparks); i++) {
    const speed = rand(6, 22) * b.root
    const lift = rand(0.2, 1)
    const [x, y, z] = thrown(b, rand(0, Math.PI * 2), 1 - lift * 0.5, lift)
    world.glow.spawn({
      position: at,
      // Carried on the way the shell was going, so most of them shower ahead of it.
      velocity: [(x + lean[0] * 0.9) * speed, y * speed, (z + lean[1] * 0.9) * speed],
      life: rand(0.4, 1.3),
      size: [rand(0.07, 0.13), 0.02],
      color: i % 4 === 0 ? 0xffffff : i % 4 === 1 ? 0xffe08a : i % 4 === 2 ? 0xffa23a : 0xff6a1a,
      colorEnd: 0xff3a05,
      glow: 6,
      stretch: 0.045,
      alpha: 1,
      gravity: 9.8,
      drag: 0.5,
      bounce: i % 3 === 0,
    })
  }
  for (let i = 0; i < b.count(6, profile.fire); i++) {
    world.glow.spawn({
      position: [at.x + rand(-1, 1), at.y + rand(0, 1), at.z + rand(-1, 1)],
      velocity: [rand(-2, 2), rand(2, 6) * scale, rand(-2, 2)],
      life: rand(1.2, 2.4) * b.slow,
      size: [0.12, 0.03],
      color: 0xffb04a,
      colorEnd: 0xff2a00,
      glow: 4,
      spin: [-6, 6],
      alpha: 0.9,
      gravity: -0.6,
      drag: 1,
    })
  }
}

/** What pulls the fan's earth down, m/s²: more than its weight, so that it is thrown up hard and is soon down again. */
const FAN_FALL = 13
/** The places along a finger its puffs are thrown to, as shares of its height: they spread along it as it goes. */
const FINGER = [0.45, 0.7, 0.95] as const

/**
 * The fan of earth: fingers of it thrown up the way the blast goes, each a few puffs along one line
 * with the thinnest furthest out, drawn out along their way while they are fast. They slow, thin away
 * as they stand, and what is left of them falls back as a curtain. They lie where they are in the world, and so look different from every side.
 */
function fan(b: Blast) {
  const { world, at, radius, profile, side, earth } = b
  const [reach, open] = profile.fan
  const fingers = b.count(profile.fingers, b.soil.clods * rand(0.8, 1.2))
  const turn = rand(0, Math.PI * 2)
  for (let i = 0; i < fingers; i++) {
    const heading = turn + ((i + rand(-0.4, 0.4)) / fingers) * Math.PI * 2
    // Anywhere from the middle of the fan to its rim, more of them near the rim.
    const tilt = Math.min(1.35, open * b.spread * Math.sqrt(Math.random()) * 1.5)
    const [x, y, z] = thrown(b, heading, Math.sin(tilt), Math.cos(tilt))
    const height = Math.max(0.5, reach * radius * b.height * rand(0.6, 1.15) * (1 + 0.8 * (x * side[0] + y * side[1] + z * side[2])))
    // As fast as what is thrown that high must leave, and a little for the air it goes through.
    const speed = Math.sqrt(2 * FAN_FALL * height) * 1.25
    const color = b.snow && i % 3 ? GROUND.snow.color : shade(earth, rand(0.65, 1.1))
    for (const share of FINGER) {
      const wide = radius * (0.5 - 0.25 * share) * rand(0.85, 1.2)
      world.smoke.spawn({
        position: at,
        velocity: [x * speed * share, y * speed * share, z * speed * share],
        life: ((1.5 * speed * share) / FAN_FALL) * rand(0.85, 1.2) + 0.4,
        size: [wide * 0.35, wide],
        color,
        colorEnd: blend(color, GROUND.dust, 0.35),
        shape: 'puff',
        stretch: 0.2,
        alpha: 1,
        gravity: FAN_FALL,
        drag: 0.35,
      })
    }
  }
}

/**
 * The skirt: low puffs thrown out across what the blast went off on, tinted by what it is. Without a ring
 * they go out at random headings, slower and unevenly, so rounds landing one after another never draw the
 * same shape.
 */
function skirt(b: Blast) {
  const { world, at, radius, profile, lean, side, water } = b
  const { ring } = profile
  const { dust } = b.soil
  const count = b.count(12, profile.dirt * Math.min(dust, 1.2))
  const [u, v] = b.across
  for (let i = 0; i < count; i++) {
    const heading = ring ? (i / count) * Math.PI * 2 + rand(-0.2, 0.2) : rand(0, Math.PI * 2)
    const out = (n: 0 | 1 | 2) => u[n] * Math.cos(heading) + v[n] * Math.sin(heading)
    const [x, y, z] = [out(0), out(1), out(2)]
    // It is pushed out furthest ahead of the shell and hardly at all behind it.
    const ahead = x * lean[0] + z * lean[1] + (x * side[0] + y * side[1] + z * side[2]) * 0.8
    // An even ring of it runs out past the fire however big that is.
    const speed = (ring ? rand(1.1, 2.1) * radius : rand(1, 6) * b.root) * Math.max(0.1, 1 + 0.9 * ahead)
    world.smoke.spawn({
      position: b.grounded ? [at.x, world.groundAt(at.x, at.z) + 0.3, at.z] : at,
      velocity: [x * speed, y * speed + rand(0.2, 1.2), z * speed],
      life: rand(1.2, 2.2) * b.slow,
      size: [radius * 0.2, radius * rand(0.45, 0.75) * Math.sqrt(dust)],
      color: profile.wreck ? 0x4a4540 : water ? 0xffffff : b.snow && i % 2 ? GROUND.snow.color : b.earth,
      shape: 'puff',
      spin: [-0.8, 0.8],
      alpha: Math.min(0.8, 0.5 * dust),
      drag: 1.8,
      gravity: -0.15,
    })
  }
}

/** Clods (or a wreck's bits) thrown up and landing: small, hard, bouncing. */
function clods(b: Blast) {
  const { world, at, profile, lean, earth } = b
  const low = Math.hypot(lean[0], lean[1])
  for (let i = 0; i < b.count(10, profile.dirt * b.soil.clods); i++) {
    // A shell from above throws them high; one skimming in sprays them low and far ahead.
    const [x, y, z] = thrown(b, rand(0, Math.PI * 2), rand(1, 7) * b.root, rand(5, 14) * b.root * (1 - 0.45 * low))
    const on = rand(4, 12) * b.root
    world.smoke.spawn({
      position: at,
      velocity: [x + lean[0] * on, y, z + lean[1] * on],
      life: rand(1.5, 3),
      size: [rand(0.12, 0.28), 0.1],
      color: i % 3 === 0 && !profile.wreck ? shade(earth, 0.65) : earth,
      alpha: 1,
      gravity: 9.8,
      bounce: true,
    })
  }
}

/**
 * The smoke: the book of smoke, climbing out of the fireball one cloud over another, the widest at the
 * top, and standing well after the flash has gone. A low column is a bank, a tall one a stem and a cap.
 */
function column(b: Blast, count: number) {
  const { world, at, radius, profile, scale, way, side } = b
  const book = bookOf('smoke', UP, b.eye)
  // The air slows it so gently that it is still climbing out of the fire as the fire dies.
  const drag = 0.45
  const tall = profile.column * b.height
  for (let i = 0; i < count; i++) {
    // How far up the column this cloud ends: spread evenly, so a tall one is not left with a gap in it.
    const share = (i + rand(0.6, 1)) / count
    const climb = tall * radius * share
    // It leaves the way the blast goes and leans on that way as it climbs.
    const on = climb * 0.35
    world.blast.spawn({
      position: [at.x + way[0] * radius * 0.4 + rand(-1, 1) * scale, at.y + radius * rand(0.25, 0.5), at.z + way[2] * radius * 0.4 + rand(-1, 1) * scale],
      velocity: [(way[0] * on + side[0] * radius * 0.3) * drag + rand(-0.8, 0.8), climb * drag * 1.1, (way[2] * on + side[2] * radius * 0.3) * drag + rand(-0.8, 0.8)],
      life: rand(3, 4.4) * b.slow * (0.85 + 0.3 * share),
      size: [radius * 0.7, radius * (1.2 + 0.7 * share) * rand(0.85, 1.15)],
      // Its colour from the start, where the fireball's own is soot, and paler as it spreads and cools.
      color: shade(profile.smokeColor[0], b.tint * (i % 2 ? 0.88 : 1.08)),
      colorEnd: shade(profile.smokeColor[1], 0.5 + 0.5 * b.tint),
      shape: 'book',
      ...book,
      spin: [-0.2, 0.2],
      turbulence: 1,
      wind: 1,
      alpha: profile.wreck ? 0.85 : 0.75,
      gravity: -0.5,
      drag,
    })
  }
}

/** The dust that hangs when the rest is gone: wide, faint and low, drifting off on the wind. */
function haze(b: Blast) {
  const { world, at, radius, profile, earth, grounded } = b
  const ground = grounded ? world.groundAt(at.x, at.z) : at.y - radius * 0.2
  const color = profile.wreck ? GROUND.wreckHaze : b.snow ? GROUND.snow.color : blend(earth, GROUND.dust, GROUND.hazeShare)
  for (let i = 0; i < b.count(1.3, profile.dirt * Math.min(b.soil.dust, 1.2)); i++) {
    world.smoke.spawn({
      position: [at.x + rand(-0.5, 0.5) * radius, ground + radius * rand(0.15, 0.3), at.z + rand(-0.5, 0.5) * radius],
      velocity: [rand(-0.5, 0.5), rand(0.1, 0.35), rand(-0.5, 0.5)],
      life: rand(5, 8),
      size: [radius * 1.1, radius * rand(1.6, 2.2)],
      color,
      shape: 'puff',
      spin: [-0.15, 0.15],
      alpha: Math.min(0.5, 0.3 * b.soil.dust),
      hold: true,
      wind: 1,
      drag: 0.6,
      gravity: -0.04,
    })
  }
}

/**
 * Solid chunks that tumble and settle; and, if `trails`, fragments: small, and thrown hard enough to fly
 * clear of the fire and the smoke, each drawing a thread of smoke behind it for the first second of its arc.
 */
function chunks(b: Blast, debris: Debris, trails: boolean) {
  const { world, at, profile, root, lean, earth } = b
  const low = Math.hypot(lean[0], lean[1])
  const spin = () => new Vector3(rand(-8, 8), rand(-8, 8), rand(-8, 8))
  const throwing = (out: number, up: number) => {
    const [x, y, z] = thrown(b, rand(0, Math.PI * 2), out * root, up * root * (1 - 0.4 * low))
    const on = rand(3, 9) * root
    return new Vector3(x + lean[0] * on, y, z + lean[1] * on)
  }
  for (let i = 0; i < b.count(3, profile.chunks); i++) {
    const size = rand(0.12, 0.35)
    const chunk = new Mesh(chunkGeometry, chunkMaterial(profile.wreck && i % 2 ? 0x555a60 : earth))
    chunk.scale.set(size * rand(0.8, 1.6), size * rand(0.5, 1), size * rand(0.8, 1.6))
    chunk.position.copy(at)
    // They lie a while, then sink into the ground from 6 s on, gone at 10 s.
    debris.throw(chunk, throwing(rand(2, 7), rand(6, 13)), spin(), size * 0.4, 10, [], 4)
  }
  if (!trails) return
  for (let i = 0; i < b.count(3, profile.chunks); i++) {
    const size = rand(0.08, 0.14)
    const fragment = new Mesh(chunkGeometry, chunkMaterial(0x2b2b2b))
    fragment.scale.set(size * rand(0.8, 1.6), size * rand(0.5, 1), size * rand(0.8, 1.6))
    fragment.position.copy(at)
    const thick = root * rand(0.8, 1.2)
    debris.throw(fragment, throwing(rand(8, 15), rand(7, 13)), spin(), size * 0.4, 3, [], 0, {
      every: TRAIL_EVERY,
      until: rand(0.8, 1.3),
      drop: (from) => world.smoke.spawn({
        position: [from.x, from.y, from.z],
        velocity: [rand(-0.3, 0.3), rand(0, 0.5), rand(-0.3, 0.3)],
        life: rand(0.9, 1.5),
        size: [0.5 * thick, rand(1, 1.5) * thick],
        color: profile.wreck ? 0x161616 : 0x2a2826,
        colorEnd: 0x77746f,
        shape: 'puff',
        spin: [-1, 1],
        alpha: 0.8,
        hold: true,
        wind: 1,
        drag: 2,
        gravity: -0.3,
      }),
    })
  }
}
