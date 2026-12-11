import { Mesh, boxGeometry, Vector3, type Material } from '@ragnarok/engine'
import { litMaterial } from './lit'
import { SURFACE_ASPHALT, SURFACE_DIRT, SURFACE_MUD, SURFACE_MUD_DEEP, SURFACE_MUD_FAINT, SURFACE_SAND, SURFACE_WATER } from '@/sim/surface'
import type { Debris } from './debris'
import { halo } from './particles'
import type { FxWorld } from './tyres'

/** How much of each layer a kind of blast has; 1 is a grenade-sized one. */
export interface ExplosionProfile {
  /** Fireball and flame. */
  fire: number
  /** Sparks and embers thrown out. */
  sparks: number
  /** Smoke column that rises and lingers. */
  smoke: number
  /** Dirt thrown up and the dust ring along the ground. */
  dirt: number
  /** Solid chunks that tumble, drawn as meshes. */
  chunks: number
  /** Dark, greasy smoke and metal rather than dirt. */
  wreck?: boolean
  /**
   * False for a rapid-fire gun's small rounds: their dust is thrown out in a ragged spray rather than an
   * even ring, and no shockwave races over the ground, or the same ring repeats with every round.
   */
  ring?: boolean
}

export const BLASTS = {
  grenade: { fire: 1, sparks: 1, smoke: 1, dirt: 0.8, chunks: 0.5 },
  rocket: { fire: 1, sparks: 1.2, smoke: 1.2, dirt: 1, chunks: 0.7 },
  shell: { fire: 1.3, sparks: 1.3, smoke: 1.5, dirt: 1.6, chunks: 1.2 },
  cannon: { fire: 0.6, sparks: 1.6, smoke: 0.6, dirt: 0.6, chunks: 0.3 },
  /** An autocannon's 20-40 mm rounds, landing several a second: sparks and a puff of earth, no ring. */
  autocannon: { fire: 0.5, sparks: 1.4, smoke: 0.5, dirt: 0.45, chunks: 0.2, ring: false },
  bomb: { fire: 1.5, sparks: 1.4, smoke: 1.8, dirt: 1.8, chunks: 1.5 },
  wreck: { fire: 1.2, sparks: 1.1, smoke: 2, dirt: 0.5, chunks: 1, wreck: true },
} as const satisfies Record<string, ExplosionProfile>

/** Beyond this the sparks, smoke and debris are not worth drawing, metres. */
const FAR = 150
/** Beyond this the tumbling chunks (meshes) are skipped, metres. */
const CHUNK_RANGE = 80

const rand = (low: number, high: number) => low + Math.random() * (high - low)

/** Dust and dirt colour by what the blast landed on. */
const DIRT: Record<number, number> = {
  [SURFACE_ASPHALT]: 0x8d8d8d,
  [SURFACE_DIRT]: 0x7a5f3f,
  [SURFACE_SAND]: 0xd2bd88,
  [SURFACE_MUD_FAINT]: 0x4a3b28,
  [SURFACE_MUD]: 0x3e3122,
  [SURFACE_MUD_DEEP]: 0x33291c,
}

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
/** What dust hanging in the air pales toward: it scatters the light, where the ground it came from soaks it up. */
const DUST = 0xc4baa6

/** `color` a `share` of the way to `toward`, both sRGB hex. */
function blend(color: number, toward: number, share: number): number {
  const channel = (shift: number) => Math.round(((color >> shift) & 255) * (1 - share) + ((toward >> shift) & 255) * share) << shift
  return channel(16) | channel(8) | channel(0)
}

/**
 * A blast of `radius` metres at `at`, in layers: a fireball, sparks and embers on ballistic arcs, a
 * ring of dust along the ground, dirt (or metal, for a wreck) thrown up, fragments that fly clear of
 * it all trailing smoke, smoke that stands after the fire is gone and a haze of dust that hangs low after that.
 * Everything is particles or `debris`, so there is nothing to clean up.
 *
 * The fireball and the smoke are a few big billboards that play the engine's books (EXPLOSIONS.md).
 * A fireball (`shape: 'flipbook'`) is the whole of a ball of fire swelling, darkening and breaking
 * up, and a smoke (`shape: 'smokebook'`) a cloud that rolls over as it rises and trails a tail, so a
 * handful of them, leaning, mirrored, paced and swirled differently, is a blast. A small round's are
 * read from a smaller size of the books (`BOOK_DETAIL`), so its blast is a plain puff of fire and smoke.
 *
 * `lean` is the way the shell was flying over the ground (x, z), as long as the share of its flight
 * that lay along the ground: nothing for one from straight above, which throws evenly all round and
 * high; a unit for one skimming in, which throws its earth and sparks low and far ahead of it and
 * hardly any back the way it came.
 */
export function explosion(world: FxWorld, debris: Debris, at: Vector3, radius: number, profile: ExplosionProfile, lean: readonly [number, number]) {
  const distance = world.camera.distanceTo(at)
  if (distance > FAR) return
  // A crowded room thins its blasts before the pools start evicting each other. Smoke is drawn blended and
  // overlaps itself, so what it costs is the pixels it covers, and a few hundred big puffs is already a lot.
  const alive = world.smoke.alive
  const budget = alive > 1500 ? 0.4 : alive > 800 ? 0.65 : 1
  const count = (n: number, weight: number) => Math.max(1, Math.round(n * weight * budget))
  const scale = radius / 5
  const low = Math.hypot(lean[0], lean[1])
  /** How far ahead of the shell `heading` points: -1 back the way it came, 1 the way it was going, 0 for a shell from above. */
  const ahead = (heading: number) => Math.cos(heading) * lean[0] + Math.sin(heading) * lean[1]
  const surface = world.surfaceAt(at.x, at.z)
  const water = surface === SURFACE_WATER
  const earth = profile.wreck ? 0x2b2b2b : water ? 0xdfeaf0 : DIRT[surface] ?? 0x5a4a30

  // Fireball: the book of frames, a big one at the heart and smaller ones round it, each swelling out
  // white-hot, darkening to soot with fire left in its creases and breaking up (HDR, so the hottest
  // of it burns white), with a white-hot core and a glow round it that lasts as long as the fire.
  halo(world.halo, [at.x, at.y + radius * 0.3, at.z], radius * 1.2, 0.6, 0xff8a2a, 5 * Math.min(profile.fire, 1.5))
  for (let i = 0; i < count(4, profile.fire); i++) {
    const heading = rand(0, Math.PI * 2)
    const out = i ? radius * rand(0.15, 0.45) : 0
    const big = i ? rand(0.8, 1.2) : 1.5
    world.blast.spawn({
      position: [at.x + Math.cos(heading) * out, at.y + radius * rand(0.2, 0.35), at.z + Math.sin(heading) * out],
      // Carried a little the way the shell was going.
      velocity: [Math.cos(heading) * out * 0.8 + lean[0] * radius * 0.5, rand(1, 2.5) * scale, Math.sin(heading) * out * 0.8 + lean[1] * radius * 0.5],
      life: rand(1.7, 2.4),
      size: [radius * big * 0.9, radius * big * 1.5],
      // Its smoke: soot while the fire burns, greying as it thins.
      color: profile.wreck ? 0x0c0c0c : 0x1c1c1c,
      colorEnd: profile.wreck ? 0x3a3a3a : 0x8a8884,
      glow: 9,
      shape: 'flipbook',
      spin: [-0.25, 0.25],
      alpha: 1,
      gravity: -0.8,
      drag: 1.5,
    })
  }
  for (let i = 0; i < count(8, profile.fire); i++) {
    world.glow.spawn({
      position: at,
      velocity: [rand(-1, 1) * radius * 0.6, rand(0.5, 3) * scale, rand(-1, 1) * radius * 0.6],
      life: rand(0.18, 0.4),
      size: [radius * 0.45, radius * 0.9],
      color: i % 2 ? 0xfff6d8 : 0xffd27a,
      colorEnd: 0xff9a30,
      glow: 8,
      alpha: 0.9,
      drag: 3,
    })
  }

  // Sparks and embers: fast, hot, falling in arcs; some bounce off the ground and skitter.
  for (let i = 0; i < count(32, profile.sparks); i++) {
    const heading = rand(0, Math.PI * 2)
    const speed = rand(6, 22) * Math.sqrt(scale)
    const lift = rand(0.2, 1)
    world.glow.spawn({
      position: at,
      // Carried on the way the shell was going, so most of them shower ahead of it.
      velocity: [Math.cos(heading) * speed * (1 - lift * 0.5) + lean[0] * speed * 0.9, speed * lift, Math.sin(heading) * speed * (1 - lift * 0.5) + lean[1] * speed * 0.9],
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
  // A few embers that drift on the hot air instead of falling.
  for (let i = 0; i < count(6, profile.fire); i++) {
    world.glow.spawn({
      position: [at.x + rand(-1, 1), at.y + rand(0, 1), at.z + rand(-1, 1)],
      velocity: [rand(-2, 2), rand(2, 6) * scale, rand(-2, 2)],
      life: rand(1.2, 2.4),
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

  // Dust ring: low puffs thrown out along the ground, tinted by what it is. Without a ring they go out
  // at random headings, slower and unevenly, so rounds landing one after another never draw the same shape.
  const ring = profile.ring ?? true
  for (let i = 0; i < count(12, profile.dirt); i++) {
    const heading = ring ? (i / 12) * Math.PI * 2 + rand(-0.2, 0.2) : rand(0, Math.PI * 2)
    // The ring is pushed out furthest ahead of the shell and hardly at all behind it.
    const speed = (ring ? rand(4, 9) : rand(1, 6)) * Math.sqrt(scale) * (1 + 0.9 * ahead(heading))
    world.smoke.spawn({
      position: [at.x, world.groundAt(at.x, at.z) + 0.3, at.z],
      velocity: [Math.cos(heading) * speed, rand(0.2, 1.2), Math.sin(heading) * speed],
      life: rand(1.2, 2.2),
      size: [radius * 0.2, radius * rand(0.5, 0.8)],
      color: profile.wreck ? 0x4a4540 : water ? 0xffffff : earth,
      shape: 'puff',
      spin: [-0.8, 0.8],
      alpha: 0.5,
      drag: 1.8,
      gravity: -0.15,
    })
  }

  // Dirt (or wreck bits) thrown up and landing: small, hard, bouncing.
  for (let i = 0; i < count(10, profile.dirt); i++) {
    const heading = rand(0, Math.PI * 2)
    const out = rand(1, 7) * Math.sqrt(scale)
    // A shell from above throws its dirt high; one skimming in sprays it low and far ahead.
    const on = rand(4, 12) * Math.sqrt(scale)
    world.smoke.spawn({
      position: at,
      velocity: [Math.cos(heading) * out + lean[0] * on, rand(5, 14) * Math.sqrt(scale) * (1 - 0.45 * low), Math.sin(heading) * out + lean[1] * on],
      life: rand(1.5, 3),
      size: [rand(0.12, 0.28), 0.1],
      color: i % 3 === 0 && !profile.wreck ? 0x3d3022 : earth,
      alpha: 1,
      gravity: 9.8,
      bounce: true,
    })
  }

  // Smoke column: the book of smoke, rising out of the fireball and standing well after the flash has gone.
  for (let i = 0; i < count(3, profile.smoke); i++) {
    world.blast.spawn({
      position: [at.x + rand(-1, 1) * scale, at.y + radius * rand(0.3, 0.6), at.z + rand(-1, 1) * scale],
      velocity: [rand(-0.8, 0.8), rand(2.5, 5) * Math.sqrt(scale), rand(-0.8, 0.8)],
      life: rand(3.2, 4.8),
      size: [radius * 0.7, radius * rand(1.5, 2.1)],
      // Grey from the start, where the fireball's own is soot, and paler as it spreads and cools.
      color: profile.wreck ? 0x101010 : i % 2 ? 0x4c4a47 : 0x5e5c58,
      colorEnd: profile.wreck ? 0x4a4a4a : 0xa8a6a2,
      shape: 'smokebook',
      spin: [-0.2, 0.2],
      turbulence: 1,
      wind: 1,
      alpha: 0.7,
      gravity: -0.8,
      drag: 0.8,
    })
  }

  // The dust that hangs when the rest is gone: wide, faint and low, drifting off on the wind. Not after
  // a rapid-fire gun's rounds, each of whose would still hang when thirty more had landed, nor on water.
  if (ring && !water) {
    const ground = world.groundAt(at.x, at.z)
    for (let i = 0; i < count(1.3, profile.dirt); i++) {
      world.smoke.spawn({
        position: [at.x + rand(-0.5, 0.5) * radius, ground + radius * rand(0.15, 0.3), at.z + rand(-0.5, 0.5) * radius],
        velocity: [rand(-0.5, 0.5), rand(0.1, 0.35), rand(-0.5, 0.5)],
        life: rand(5, 8),
        size: [radius * 1.1, radius * rand(1.7, 2.3)],
        color: profile.wreck ? 0x3a3835 : blend(earth, DUST, 0.55),
        shape: 'puff',
        spin: [-0.15, 0.15],
        alpha: 0.3,
        hold: true,
        wind: 1,
        drag: 0.6,
        gravity: -0.04,
      })
    }
  }

  // Solid chunks that tumble and settle; skipped from far off, where they would be a speck.
  if (distance > CHUNK_RANGE) return
  for (let i = 0; i < count(3, profile.chunks); i++) {
    const heading = rand(0, Math.PI * 2)
    const out = rand(2, 7) * Math.sqrt(scale)
    const on = rand(3, 9) * Math.sqrt(scale)
    const size = rand(0.12, 0.35)
    const chunk = new Mesh(chunkGeometry, chunkMaterial(profile.wreck && i % 2 ? 0x555a60 : earth))
    chunk.scale.set(size * rand(0.8, 1.6), size * rand(0.5, 1), size * rand(0.8, 1.6))
    chunk.position.copy(at)
    debris.throw(
      chunk,
      new Vector3(Math.cos(heading) * out + lean[0] * on, rand(6, 13) * Math.sqrt(scale) * (1 - 0.4 * low), Math.sin(heading) * out + lean[1] * on),
      new Vector3(rand(-8, 8), rand(-8, 8), rand(-8, 8)),
      size * 0.4,
      // They lie a while, then sink into the ground from 6 s on, gone at 10 s.
      10,
      [],
      4,
    )
  }
  // Fragments: small, and thrown hard enough to fly clear of the fire and the smoke, each drawing a
  // thread of smoke behind it for the first second of its arc. None in a crowded room.
  if (budget < 1) return
  for (let i = 0; i < count(3, profile.chunks); i++) {
    const heading = rand(0, Math.PI * 2)
    const out = rand(8, 15) * Math.sqrt(scale)
    const on = rand(3, 9) * Math.sqrt(scale)
    const size = rand(0.08, 0.14)
    const fragment = new Mesh(chunkGeometry, chunkMaterial(0x2b2b2b))
    fragment.scale.set(size * rand(0.8, 1.6), size * rand(0.5, 1), size * rand(0.8, 1.6))
    fragment.position.copy(at)
    const thick = Math.sqrt(scale) * rand(0.8, 1.2)
    debris.throw(
      fragment,
      new Vector3(Math.cos(heading) * out + lean[0] * on, rand(7, 13) * Math.sqrt(scale) * (1 - 0.4 * low), Math.sin(heading) * out + lean[1] * on),
      new Vector3(rand(-8, 8), rand(-8, 8), rand(-8, 8)),
      size * 0.4,
      3,
      [],
      0,
      {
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
      },
    )
  }
}
