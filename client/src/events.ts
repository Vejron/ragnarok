/**
 * What happens rather than what is: shots, blasts, crashes and bullets, as the server reports them in
 * each snapshot, and the hits the local player lands. Each is played when the picture reaches the tick
 * it happened on, so it lines up with what is drawn.
 */

import { Quaternion, Vector3 } from '@ragnarok/engine'
import type { Avatars } from '@/entities/avatars'
import type { Vehicles } from '@/entities/presenters/vehicles'
import type { Wear } from '@/entities/presenters/wear'
import type { Blips } from '@/blips'
import { HIT_DEER, HIT_KILL, HIT_ROOSTER, HIT_VEHICLE } from '@/feedback'
import {
  PROJECTILE_BULLET, WEAPON_AUTOCANNON, WEAPON_BLASTER, WEAPON_ROTARY, WEAPON_BOMB, WEAPON_BULLET, WEAPON_CRASH, WEAPON_DRONE, WEAPON_EGG, WEAPON_FLARE, WEAPON_GRENADE, WEAPON_LASER, WEAPON_LAUNCHER, WEAPON_LOITER, WEAPON_MG, WEAPON_MISSILE, WEAPON_MORTAR,
  KIND_TITAN, MARK_GLANCE, MARK_HEAVY, MARK_PIERCED, MARK_SCUFF, MARK_VITAL, WEAPON_AP, WEAPON_BALL, WEAPON_BASKET, WEAPON_CUP, WEAPON_DISC, WEAPON_GLASS, WEAPON_GOLF, WEAPON_SPLASH, WEAPON_PELLET, WEAPON_RICOCHET, WEAPON_ROCKET, WEAPON_SCRAPE, WEAPON_SHELL, WEAPON_SHOTGUN, WEAPON_SNIPER, WEAPON_TORPEDO, WEAPON_TURRET, WEAPON_WRECK,
  type BulletSpawn, type HullMark, type ShotEvent,
} from '@/net/codec'
import { CarModel } from '@/render/car'
import { SURFACE_ASPHALT } from '@/sim/surface'
import type { ChaseCam } from '@/render/chase'
import type { DamageNumbers } from '@/render/damagenumbers'
import type { Debris } from '@/render/debris'
import type { Effects } from '@/render/effects'
import type { Scorchmarks } from '@/render/scorchmarks'
import type { Flinch } from '@/render/flinch'
import { locate, onGlass, type HullMarks, type MarkKind } from '@/render/hullmarks'
import { BLASTS, explosion, type ExplosionProfile } from '@/render/explosion'
import { LAUNCHER, PISTOL, RIFLE, SHOTGUN, smallArmsOf, type MuzzleProfile } from '@/render/gunfire'
import type { Rockets } from '@/render/rockets'
import { BOLT, type Rounds } from '@/render/rounds'
import type { Scene } from '@/render/scene'
import { TitanModel } from '@/render/titan'
import { TuppModel } from '@/render/tupp'
import type { ProjectileTrails } from '@/render/trails'
import { crashBurst, scrapeSparks, type FxWorld } from '@/render/tyres'
import { bulletLifeTicks, bulletPosition, bulletTicksTo, bulletVelocity } from '@/sim/ballistics'
import { vehicleDef } from '@/sim/vehicles'
import { AP_BLAST_RADIUS, BALL_BLAST_RADIUS, BOMB_RADIUS, CANNON_RADIUS, EXPLOSION_RADIUS, EYE_HEIGHT, MISSILE_BLAST_RADIUS, MORTAR_RADIUS, ROCKET_BLAST_RADIUS, TICK_RATE, TORPEDO_BLAST_RADIUS, TITAN_RIDE_HEIGHT, TITAN_ROUND_RADIUS, TUPP_LASER_DAMAGE, TUPP_LASER_RANGE, WRECK_BLAST_RADIUS } from '@/sim/consts'
import { DRONE_BLAST_RADIUS, GRENADE_BLAST_RADIUS, hitscanGunFor, ITEM_SNIPER, itemDef, LOITER_BLAST_RADIUS } from '@/sim/items'
import type { Surroundings } from '@/surroundings'
import type { VehicleSounds } from '@/vehicleaudio'
import type { WorldView } from '@/worldview'

/** A vehicle with no motion on record. */
const STILL = new Vector3()
/** A laser's burn on the ground, metres across, and how far above the ground a hit still counts as on it. */
const SCORCH_RADIUS = 1.4
const SCORCH_HEIGHT = 0.6
/** Events wait at most this many deep for the picture to reach them. */
const MAX_PENDING = 64
/** From a Carl Gustaf's muzzle back to its venturi, metres: where the backblast leaves. */
const LAUNCHER_LENGTH = 1.05
/** The shots whose end is a round striking something: a bullet, a burst of MG, a pellet, a sniper's round or any hitscan gun's. */
function breaksGlass(weapon: number): boolean {
  return weapon === WEAPON_BULLET || weapon === WEAPON_MG || weapon === WEAPON_PELLET || weapon === WEAPON_SNIPER || hitscanGunFor(weapon) !== null
}

/** How hard a Carl Gustaf shakes its own shooter's view (`ChaseCam.kick`): trauma 0.7 is about a 17 cm shake. */
const LAUNCHER_KICK = 0.7

/** Weapons that only go off where they land: how wide, how it looks and what is heard. */
const BLAST_OF: ReadonlyMap<number, { radius: number; profile: ExplosionProfile; sound: 'small' | 'big' | 'explosion' }> = new Map([
  [WEAPON_ROCKET, { radius: ROCKET_BLAST_RADIUS, profile: BLASTS.rocket, sound: 'small' }],
  [WEAPON_GRENADE, { radius: GRENADE_BLAST_RADIUS, profile: BLASTS.grenade, sound: 'small' }],
  [WEAPON_SHELL, { radius: EXPLOSION_RADIUS, profile: BLASTS.shell, sound: 'big' }],
  // A solid shot's little charge: a sharp crack rather than a fireball.
  [WEAPON_AP, { radius: AP_BLAST_RADIUS, profile: BLASTS.cannon, sound: 'small' }],
  [WEAPON_MORTAR, { radius: MORTAR_RADIUS, profile: BLASTS.shell, sound: 'big' }],
  // A Titan's rotary cannon's heavy round: a shell's fireball, smaller than a mortar bomb's.
  [WEAPON_ROTARY, { radius: TITAN_ROUND_RADIUS, profile: BLASTS.shell, sound: 'big' }],
  // Round shot: iron, and a little powder where it lands.
  [WEAPON_BALL, { radius: BALL_BLAST_RADIUS, profile: BLASTS.cannon, sound: 'small' }],
  [WEAPON_WRECK, { radius: WRECK_BLAST_RADIUS, profile: BLASTS.wreck, sound: 'explosion' }],
  [WEAPON_DRONE, { radius: DRONE_BLAST_RADIUS, profile: BLASTS.grenade, sound: 'small' }],
  [WEAPON_LOITER, { radius: LOITER_BLAST_RADIUS, profile: BLASTS.shell, sound: 'explosion' }],
  [WEAPON_MISSILE, { radius: MISSILE_BLAST_RADIUS, profile: BLASTS.shell, sound: 'explosion' }],
  [WEAPON_AUTOCANNON, { radius: CANNON_RADIUS, profile: BLASTS.autocannon, sound: 'small' }],
  // A hen's egg goes off like a plane's bomb, and as wide.
  [WEAPON_BOMB, { radius: BOMB_RADIUS, profile: BLASTS.bomb, sound: 'explosion' }],
  [WEAPON_EGG, { radius: BOMB_RADIUS, profile: BLASTS.bomb, sound: 'explosion' }],
  // An Anvil's torpedo: a shell's fireball, and as loud as a bomb.
  [WEAPON_TORPEDO, { radius: TORPEDO_BLAST_RADIUS, profile: BLASTS.shell, sound: 'explosion' }],
])

/** A bullet in flight on this client. */
interface LiveBullet {
  spawn: BulletSpawn
  /** Ticks it flies before it gives up. */
  life: number
  /** Ticks after firing at which its end event says it stopped, once known. */
  endTicks: number | null
  /** Its first frame has played: arm, flash and sound. */
  shown: boolean
  /** Muzzle minus eye, closing as it flies. */
  offset: Vector3 | null
  /** Where it was drawn last frame, and whether it has cracked past the listener yet. */
  last?: readonly number[]
  cracked?: boolean
}

/** A round passing closer than this to the listener, metres, is heard cracking by. */
const CRACK_DISTANCE = 6

/** Where the segment `from`–`to` passes within `CRACK_DISTANCE` of `ear`, or null if it does not. */
function passing(from: readonly number[], to: readonly number[], ear: { x: number; y: number; z: number }): [number, number, number] | null {
  const d = [to[0]! - from[0]!, to[1]! - from[1]!, to[2]! - from[2]!]
  const length = d[0]! * d[0]! + d[1]! * d[1]! + d[2]! * d[2]!
  const along = length > 0 ? Math.min(1, Math.max(0, ((ear.x - from[0]!) * d[0]! + (ear.y - from[1]!) * d[1]! + (ear.z - from[2]!) * d[2]!) / length)) : 0
  const p: [number, number, number] = [from[0]! + d[0]! * along, from[1]! + d[1]! * along, from[2]! + d[2]! * along]
  return Math.hypot(p[0] - ear.x, p[1] - ear.y, p[2] - ear.z) < CRACK_DISTANCE ? p : null
}

/** The speed (m/s) a basket's chains are struck at, along the way the disc that met them flew. */
const BASKET_KICK_SPEED = 9
/** How far from a club's head (metres) the ball it struck can be drawn when the swing is played. */
const STRUCK_BALL_RADIUS = 2.5

/** What events are drawn and heard in, and who the local player is. */
export interface EventWorld {
  scene: Scene
  effects: Effects
  scorches: Scorchmarks
  sounds: VehicleSounds
  debris: Debris
  damageNumbers: DamageNumbers
  rockets: Rockets
  trails: ProjectileTrails
  /** Machine gun rounds in flight. */
  rounds: Rounds
  /** Dents, scorches, holes and gouges on armoured vehicles. */
  hullMarks: HullMarks
  /** Vehicles rocking from the rounds that strike them. */
  flinch: Flinch
  blips: Blips
  avatars: Avatars
  vehicles: Vehicles
  wear: Wear
  /** The buildings and trees, which a local player's rounds chip. */
  view: WorldView
  chase: ChaseCam
  surroundings: Surroundings
  fx: () => FxWorld
  localId: () => number | null
  /** The vehicle the local player drives, if any. */
  driving: () => number | null
  /** The local player struck golf ball `id`. */
  struckGolfBall: (id: number) => void
  /** The local player threw a disc, which left their hand at `at`. */
  threwDisc: (at: Vector3) => void
  /** A disc flying at `velocity` (m/s) met a basket's chains, the middle of them at `at`. */
  basketStruck: (at: Vector3, velocity: [number, number, number]) => void
}

/** How big a vehicle of `kind` is against a tank (1), for how far its marks reach and how it rocks: from its hull's size. */
export function vehicleSize(kind: number) {
  const [hx, hy, hz] = vehicleDef(kind).halfExtents
  return Math.min(3, Math.max(0.5, Math.hypot(hx, hy, hz) / 4.2))
}

export class Events {
  /** Shot and burst events wait here until the render tick reaches them, so they line up with what is drawn. */
  private pending: { tick: number; shot: ShotEvent }[] = []
  /** Marks rounds left on vehicles' armour, waiting likewise. */
  private marks: { tick: number; mark: HullMark }[] = []
  /** Bullets in flight, flown from their spawn alone (`sim/ballistics.ts`); the server lists none after announcing them. */
  private readonly bullets = new Map<number, LiveBullet>()
  /** Bullets already seen, with the tick they were fired on: a spawn is sent twice and must not start a second round. */
  private readonly seenBullets = new Map<number, number>()
  /** Soldiers' barrels still smoking after their last shot, by player: how hot (1 at the most), the gun's profile and which way it last fired. */
  private readonly hot = new Map<number, { heat: number; gun: MuzzleProfile; direction: Vector3 }>()

  constructor(private readonly world: EventWorld) {}

  /** Takes snapshot `tick`'s shots and bullets. */
  receive(tick: number, shots: readonly ShotEvent[], bullets: readonly BulletSpawn[]) {
    for (const shot of shots) this.pending.push({ tick, shot })
    if (this.pending.length > MAX_PENDING) this.pending.splice(0, this.pending.length - MAX_PENDING)
    this.noteBullets(tick, bullets)
  }

  /** Marks left on vehicles' armour as of `tick` (`S_MARKS`), to show when the picture gets there. */
  receiveMarks(tick: number, marks: readonly HullMark[]) {
    for (const mark of marks) this.marks.push({ tick, mark })
    if (this.marks.length > MAX_PENDING) this.marks.splice(0, this.marks.length - MAX_PENDING)
  }

  /** Plays what the picture has reached by `renderTick`, and draws the bullets in flight. */
  play(renderTick: number) {
    let played = 0
    while (played < this.pending.length && this.pending[played]!.tick <= renderTick) this.showShot(this.pending[played++]!.shot)
    if (played > 0) this.pending.splice(0, played)
    played = 0
    while (played < this.marks.length && this.marks[played]!.tick <= renderTick) this.showMark(this.marks[played++]!.mark)
    if (played > 0) this.marks.splice(0, played)
  }

  /**
   * A round meeting a vehicle's armour (HULL-DAMAGE.md): sparks off it, and a scar where it struck: a
   * gouge where it glanced, a scorched dent where the plate stopped a shell, a hole where it went
   * through. A shell's blow rocks the vehicle and jolts its crew. The server says where in the vehicle's
   * own frame and which way the round went, so it is put on the vehicle as it is drawn now.
   */
  private showMark(mark: HullMark) {
    const { effects, sounds, vehicles, chase, flinch } = this.world
    const placed = vehicles.placed.get(mark.vehicle)
    const model = vehicles.model(mark.vehicle)
    if (!placed || !model) return
    const struck = locate(placed.kind, model.root, mark, { x: mark.dx / 127, y: mark.dy / 127, z: mark.dz / 127 })
    const at: [number, number, number] = [struck.world.x, struck.world.y, struck.world.z]
    const style = mark.style & ~(MARK_VITAL | MARK_HEAVY)
    const vital = (mark.style & MARK_VITAL) !== 0
    const size = vehicleSize(placed.kind)
    const big = style === MARK_PIERCED
    // A shell's (or a cannon's) mark, as against a bullet's.
    const heavy = big || (mark.style & MARK_HEAVY) !== 0
    const kind: MarkKind = style === MARK_GLANCE ? 'glance' : style === MARK_SCUFF ? 'scuff' : 'hole'
    const calibre = kind === 'hole' ? (big ? 1.2 : 0.4) : heavy ? 1 : 0.8
    this.world.hullMarks.mark(mark.vehicle, model.root, struck, kind, calibre, vital, size, !heavy)
    if (kind === 'glance') {
      if (heavy) effects.deflect(struck.world, struck.outward, 2 * size)
      else effects.strike(struck.world)
      sounds.ricochet(at)
    } else if (kind === 'hole' && !heavy && onGlass(struck)) {
      // A bullet through a car's glass: it breaks, with no sparks.
      sounds.glass(at, 1)
    } else if (kind === 'hole') {
      effects.pierce(struck.world, struck.outward, big, big ? size : 1)
      sounds.pierce(at, big)
    } else {
      effects.deflect(struck.world, struck.outward, heavy ? 2.5 * size : 1)
      sounds.ricochet(at)
    }
    // The blow: it rocks the vehicle as drawn, about the ground under it, and jolts whoever is aboard.
    const strength = kind === 'hole' ? (big ? 1 : 0.15) : heavy ? (kind === 'scuff' ? 0.85 : 0.35) : 0.03
    const root = model.root
    const up = new Vector3(0, 1, 0).applyQuaternion(root.quaternion)
    const pivot = root.position.clone().addScaledVector(up, -(placed.kind === KIND_TITAN ? TITAN_RIDE_HEIGHT : vehicleDef(placed.kind).halfExtents[1]))
    const way = new Vector3(mark.dx, mark.dy, mark.dz).normalize().applyQuaternion(root.quaternion)
    flinch.hit(mark.vehicle, size, pivot, struck.world, way, strength)
    if (model instanceof TitanModel) model.recoil(struck.parent, new Vector3(mark.dx, mark.dy, mark.dz).normalize(), strength)
    if (heavy && this.aboard(mark.vehicle)) chase.kick(kind === 'hole' ? 0.35 : kind === 'scuff' ? 0.22 : 0.1)
  }

  /** Whether the local player rides vehicle `id`. */
  private aboard(id: number) {
    const local = this.world.localId()
    if (this.world.driving() === id) return true
    return local !== null && (this.world.vehicles.placed.get(id)?.seats.includes(local) ?? false)
  }

  /**
   * A blast going off by vehicles: soot on the faces of each it reaches, nearest the blast, as wide as
   * the blast is. The vehicles it struck are marked by the server's own marks; this is the scorch of a
   * near miss.
   */
  private scorchNear(at: Vector3, radius: number) {
    const { vehicles } = this.world
    for (const [id, placed] of vehicles.placed) {
      const model = vehicles.model(id)
      if (!model) continue
      const [hx, hy, hz] = vehicleDef(placed.kind).halfExtents
      const reach = radius + Math.hypot(hx, hy, hz)
      const centre = new Vector3(placed.x, placed.y, placed.z)
      const distance = centre.distanceTo(at)
      if (distance > reach || distance < 1e-3) continue
      const unturn = new Quaternion(...placed.rotation).invert()
      const local = at.clone().sub(centre).applyQuaternion(unturn)
      const toward = local.clone().negate().normalize()
      const struck = locate(placed.kind, model.root, local, toward, 0, radius)
      // Only a face the blast was near enough to char.
      if (struck.world.distanceTo(at) > radius * 0.9) continue
      const share = 1 - struck.world.distanceTo(at) / radius
      this.world.hullMarks.mark(id, model.root, struck, 'blast', (radius / 7) * (0.6 + 0.6 * share), false, Math.sqrt(vehicleSize(placed.kind)))
      this.world.flinch.hit(id, vehicleSize(placed.kind), centre.clone().setY(centre.y - (placed.kind === KIND_TITAN ? TITAN_RIDE_HEIGHT : hy)), struck.world, toward.clone().applyQuaternion(new Quaternion(...placed.rotation)), 0.5 * share)
    }
  }

  /** Draws every bullet where it has got to by `renderTick`, and ends the ones that have arrived. */
  drawBullets(renderTick: number) {
    const { rockets, trails } = this.world
    for (const [id, bullet] of this.bullets) {
      const n = renderTick - bullet.spawn.tick
      if (n < 0) continue
      if (n >= Math.min(bullet.life, bullet.endTicks ?? Infinity)) {
        rockets.remove(id)
        trails.end('b', id)
        this.bullets.delete(id)
        continue
      }
      const at = bulletPosition(bullet.spawn, n)
      if (!bullet.shown) {
        bullet.shown = true
        this.bulletLeft(bullet, at)
      }
      // Someone else's round going by close: the snap of it, once.
      if (bullet.last && !bullet.cracked && bullet.spawn.shooter !== this.world.localId()) {
        const by = passing(bullet.last, at, this.world.scene.camera.position)
        if (by) {
          bullet.cracked = true
          this.world.sounds.crack(by)
        }
      }
      bullet.last = at
      // It leaves the eye, but is drawn leaving the barrel: the difference closes over the first 25 m.
      if (bullet.offset) {
        const flown = n * Math.hypot(bullet.spawn.vx, bullet.spawn.vy, bullet.spawn.vz) / TICK_RATE
        const keep = Math.max(0, 1 - flown / 25)
        at[0] += bullet.offset.x * keep
        at[1] += bullet.offset.y * keep
        at[2] += bullet.offset.z * keep
      }
      rockets.place(id, PROJECTILE_BULLET, at, bulletVelocity(bullet.spawn, n))
      // The ribbon starts where the round is first drawn, so it grows out of the barrel.
      trails.follow('b', id, PROJECTILE_BULLET, at[0], at[1], at[2])
    }
  }

  /**
   * What a hit the local player landed looks like in the world: a number on the spot, and a pinpoint
   * flash there on a soldier (whose blood comes from `struck`), nothing more on a vehicle (the shot
   * itself sparked off it), or flying debris off anything else.
   */
  hit(hit: { kind: number; amount: number; x: number; y: number; z: number; target: number }) {
    const { scene, effects, damageNumbers, avatars } = this.world
    const at = new Vector3(hit.x, hit.y, hit.z)
    const kind = hit.kind === HIT_KILL ? 'kill' : hit.kind === HIT_VEHICLE ? 'vehicle' : hit.kind === HIT_ROOSTER ? 'rooster' : hit.kind === HIT_DEER ? 'deer' : 'body'
    damageNumbers.spawn(at, hit.amount, kind, scene.camera)
    const soldier = avatars.of(hit.target)
    if (soldier && (kind === 'body' || kind === 'kill')) {
      // The blood comes from `struck`, as everyone sees it; the shooter also sees the very spot.
      effects.struck(at)
      soldier.flash()
      return
    }
    // A deer bleeds where it was struck.
    if (kind === 'deer') {
      effects.struck(at)
      return
    }
    // A vehicle already threw its sparks where the round landed (the shot, or the blast): only the number.
    if (kind === 'vehicle') return
    // Debris flies back towards the shooter, as it would from a round that came in.
    const back = scene.camera.position.clone().sub(at).normalize()
    effects.impact(at, kind === 'kill' ? 'kill' : 'body', back)
  }

  /** Forgets everything pending and in flight: a disconnect. */
  clear() {
    this.pending = []
    this.marks = []
    this.bullets.clear()
    this.seenBullets.clear()
    this.hot.clear()
  }

  /** Where a player's rifle leaves: the end of the barrel it is drawn holding, else its eye (unless `eye` is false). */
  private muzzleOf(shooter: number, eye = true): Vector3 | null {
    const avatar = this.world.avatars.of(shooter)
    if (!avatar || !avatar.visible) return null
    return avatar.muzzle() ?? (eye ? avatar.position.clone().add(new Vector3(0, EYE_HEIGHT, 0)) : null)
  }

  private showShot(shot: ShotEvent) {
    const { effects, scorches, sounds, avatars, vehicles, view, surroundings, chase, scene } = this.world
    const local = this.world.localId()
    const to = new Vector3(shot.x, shot.y, shot.z)
    const blast = BLAST_OF.get(shot.weapon)
    // A round that ended on a window breaks its pane, whoever fired (the shot is told to everyone), and marks nothing on the wall round it.
    const throughGlass = !blast && breaksGlass(shot.weapon) && view.glassStruck(shot.x, shot.y, shot.z)
    if (blast) {
      // The way the shell was flying over the ground, as long as the share of its flight that lay along it.
      const along = 1 - shot.dip
      this.blast(to, blast.radius, blast.profile, [-Math.sin(shot.yaw) * along, -Math.cos(shot.yaw) * along])
      this.scorchNear(to, blast.radius)
      const at: [number, number, number] = [to.x, to.y, to.z]
      if (blast.sound === 'explosion') sounds.explosion(at)
      else sounds.blast(at, blast.sound)
    } else if (shot.weapon === WEAPON_FLARE) {
      // The flare itself is a projectile; this is the gun going off.
      avatars.of(shot.shooter)?.fire()
      const from = this.muzzleOf(shot.shooter) ?? to
      this.soldierFired(shot.shooter, from, this.aim(from, to), PISTOL)
      sounds.gunshot([from.x, from.y, from.z], 'revolver')
    } else if (shot.weapon === WEAPON_LAUNCHER) {
      // A Carl Gustaf going off: the rocket is a projectile of its own; this is the flash at the
      // muzzle and the backblast out of the venturi behind the shooter's shoulder.
      const avatar = avatars.of(shot.shooter)
      avatar?.fire()
      const from = this.muzzleOf(shot.shooter) ?? to
      const eye = avatar ? avatar.position.clone().add(new Vector3(0, EYE_HEIGHT, 0)) : from
      const along = to.clone().sub(eye)
      const forward = along.lengthSq() > 1e-4 ? along.normalize() : new Vector3(0, 0, -1)
      const back = forward.clone().negate()
      const venturi = from.clone().addScaledVector(back, LAUNCHER_LENGTH)
      effects.gunfire(from, forward, LAUNCHER, 1, this.world.fx())
      effects.backblast(venturi, back)
      effects.dust(venturi.clone().addScaledVector(back, 1.5), 2.5)
      scene.scene.lights.flash(from.x, from.y, from.z, LAUNCHER.light)
      this.world.blips.fired(shot.shooter, from.x, from.z, performance.now())
      sounds.blast([from.x, from.y, from.z], 'small')
      if (shot.shooter === local) chase.kick(LAUNCHER_KICK)
    } else if (shot.weapon === WEAPON_BULLET) {
      // A bullet ended here; `shooter` is its id. It is drawn until it gets there.
      const bullet = this.bullets.get(shot.shooter)
      if (bullet) bullet.endTicks = bulletTicksTo(bullet.spawn, [shot.x, shot.y, shot.z])
      const sniper = bullet?.spawn.item === ITEM_SNIPER
      if (!surroundings.watery(to, sniper ? 0.45 : 0.25)) {
        if (sniper) effects.burst(to, 0.8)
        else effects.pelletStrike(to)
        if (!throughGlass) this.struck(to)
      }
      if (bullet?.spawn.shooter === local && !throughGlass) view.chipped(to.x, to.y, to.z, itemDef(bullet.spawn.item)?.damage ?? 0)
    } else if (shot.weapon === WEAPON_LASER) {
      // The beam is drawn every frame, from the eyes; this is where it ends, and what it does there.
      const tupp = vehicles.model(shot.shooter)
      if (!(tupp instanceof TuppModel)) return
      tupp.beamEnd = to
      if (this.world.driving() === shot.shooter) chase.kick(0.08)
      else if (to.distanceTo(scene.camera.position) < 30) chase.kick(0.05)
      if (tupp.barrel().origin.distanceTo(to) >= TUPP_LASER_RANGE - 1 || surroundings.watery(to, 0.25)) {
        tupp.scorched = null
        return
      }
      effects.laserBurn(to)
      // A burn only where it struck the ground itself, not a hull or a wall, and joined to the one before.
      const onGround = to.y - scene.groundAt(to.x, to.z) < SCORCH_HEIGHT
      if (onGround) scorches.sweep(tupp.scorched, to, SCORCH_RADIUS)
      tupp.scorched = onGround ? to.clone() : null
      scene.scene.lights.flash(to.x, to.y, to.z, { color: 0xff4020, intensity: 3, radius: 10, life: 0.09 })
      sounds.laserSizzle([to.x, to.y, to.z])
      if (this.world.driving() === shot.shooter && !throughGlass) view.chipped(to.x, to.y, to.z, TUPP_LASER_DAMAGE)
    } else if (shot.weapon === WEAPON_BLASTER) {
      // An Ion's bolt was sent flying when it fired; this is where it strikes something, green.
      if (!surroundings.watery(to, 0.25)) {
        this.world.rounds.struck(to, BOLT)
        sounds.laserSizzle([to.x, to.y, to.z])
      }
    } else if (shot.weapon === WEAPON_MG) {
      // The round was sent flying when the gun fired; this is where it strikes something.
      if (!surroundings.watery(to, 0.25)) {
        this.world.rounds.struck(to)
        this.struck(to)
      }
    } else if (shot.weapon === WEAPON_PELLET) {
      // A further pellet of a spread: the blast and the sound came with the first.
      const pellets = hitscanGunFor(WEAPON_SHOTGUN)
      const from = this.muzzleOf(shot.shooter)
      if (!pellets || (from && from.distanceTo(to) >= pellets.range - 1)) return
      if (!surroundings.watery(to, 0.2)) {
        effects.pelletStrike(to)
        if (!throughGlass) this.struck(to)
      }
      if (shot.shooter === local && !throughGlass) view.chipped(to.x, to.y, to.z, pellets.damage)
    } else if (shot.weapon === WEAPON_GOLF) {
      // A club swung, its head at the ball it struck, or at the feet where there was none. The local
      // player's own swing started when they let go.
      // The local player's own ball is followed on the map, and a drive by the camera. By the tick the event is played, the ball
      // has flown a tick from the club (over a metre off a driver), so it is looked for round about.
      if (shot.shooter !== local) avatars.of(shot.shooter)?.swing()
      const struck = this.world.rockets.nearestGolfBall(to, STRUCK_BALL_RADIUS)
      if (struck !== null && shot.shooter === local) this.world.struckGolfBall(struck)
      sounds.golfSwing([to.x, to.y, to.z], struck !== null)
      if (struck !== null) effects.dust(to, 0.4)
    } else if (shot.weapon === WEAPON_GLASS) {
      // A round went through a window's glass here: the server's collider has the window open, so it flew on.
      view.glassStruck(to.x, to.y, to.z)
    } else if (shot.weapon === WEAPON_CUP) {
      sounds.golfCup([to.x, to.y, to.z])
    } else if (shot.weapon === WEAPON_DISC) {
      // A disc thrown, from the hand. The local player's own throw started when the meter struck; the
      // disc is theirs to follow on the map, and a drive by the camera.
      if (shot.shooter !== local) avatars.of(shot.shooter)?.swing(true)
      else this.world.threwDisc(to)
      sounds.discThrow([to.x, to.y, to.z])
    } else if (shot.weapon === WEAPON_BASKET) {
      // A disc into a basket's chains: they ring, and swing the way it flew. A disc caught is slow
      // enough for the server to have kept it, so the chains are given a putt's speed along its heading.
      const flat = 1 - shot.dip
      const drop = -Math.sqrt(Math.max(0, 1 - flat * flat))
      const velocity: [number, number, number] = [-Math.sin(shot.yaw) * flat * BASKET_KICK_SPEED, drop * BASKET_KICK_SPEED, -Math.cos(shot.yaw) * flat * BASKET_KICK_SPEED]
      this.world.basketStruck(to, velocity)
      sounds.basketChains([to.x, to.y, to.z])
    } else if (shot.weapon === WEAPON_SPLASH) {
      // A round came down in open water: a tall column where it went in, whatever burst there.
      surroundings.watery(to, 1.6, 22)
    } else if (shot.weapon === WEAPON_RICOCHET) {
      // A shell or round glanced off armor: sparks and a ping, and no blast.
      effects.strike(to)
      sounds.ricochet([to.x, to.y, to.z])
    } else if (shot.weapon === WEAPON_TURRET) {
      this.world.wear.shedTurret(shot.shooter)
      this.blast(to, CANNON_RADIUS, BLASTS.cannon, [0, 0])
      sounds.turretOff([to.x, to.y, to.z])
    } else if (shot.weapon === WEAPON_CRASH) {
      const car = vehicles.model(shot.shooter)
      const velocity = vehicles.fx(shot.shooter)?.velocity ?? STILL
      if (car instanceof CarModel) car.noteImpact(to)
      crashBurst(this.world.fx(), to, car instanceof CarModel ? car.paintColor : 0x555555, velocity)
      sounds.crash([to.x, to.y, to.z], vehicles.fx(shot.shooter)?.impactSpeed ?? 0)
      // Felt hard by its driver, a little by anyone close by.
      if (this.world.driving() === shot.shooter) chase.kick(0.7)
      else if (to.distanceTo(scene.camera.position) < 20) chase.kick(0.15)
    } else if (shot.weapon === WEAPON_SCRAPE) {
      scrapeSparks(this.world.fx(), to, vehicles.fx(shot.shooter)?.velocity ?? STILL)
      sounds.scrape(shot.shooter)
    } else if (shot.weapon === WEAPON_SNIPER) {
      // The round is drawn in flight; this is where it landed.
      if (!surroundings.watery(to, 0.45)) {
        effects.burst(to, 0.8)
        if (!throughGlass) this.struck(to)
      }
    } else {
      const gun = hitscanGunFor(shot.weapon)
      if (!gun) return
      const from = this.muzzleOf(shot.shooter)
      // The local player's own gun kicked when they fired it (`Game.fireFeedback`).
      if (shot.shooter !== this.world.localId()) avatars.of(shot.shooter)?.fire()
      if (from) {
        this.world.blips.fired(shot.shooter, from.x, from.z, performance.now())
        const landed = from.distanceTo(to) < gun.range - 1
        // The local player's own shot went off when they fired it (`Game.fireFeedback`).
        if (shot.shooter !== local) this.soldierFired(shot.shooter, from, this.aim(from, to), gun.pellets > 1 ? SHOTGUN : RIFLE)
        if (gun.pellets > 1) {
          // No rays for a spread: each pellet is drawn where it landed.
          if (landed && !surroundings.watery(to, 0.2)) {
            effects.pelletStrike(to)
            if (!throughGlass) this.struck(to)
          }
        } else {
          effects.tracer(from, to, landed)
          if (landed && !surroundings.watery(to, 0.25) && !throughGlass) this.struck(to)
        }
      }
      const at = from ?? to
      sounds.gunshot([at.x, at.y, at.z], gun.sound)
      if (shot.shooter === local && !throughGlass && from && from.distanceTo(to) < gun.range - 1) view.chipped(to.x, to.y, to.z, gun.damage)
    }
  }

  /**
   * A soldier's gun going off at `muzzle` along `direction`, as its `gun` profile has it: the flash and
   * smoke (`Effects.gunfire`), the light it throws on what is round it, and heat in the barrel, which
   * smokes after a long burst. `scoped` is the local player's own shot down a scope.
   */
  soldierFired(shooter: number, muzzle: Vector3, direction: Vector3, gun: MuzzleProfile, scoped = false) {
    const { effects, scene } = this.world
    effects.gunfire(muzzle, direction, gun, 1, this.world.fx(), scoped)
    if (!scoped) scene.scene.lights.flash(muzzle.x, muzzle.y, muzzle.z, gun.light)
    if (gun.heat <= 0) return
    const hot = this.hot.get(shooter)
    this.hot.set(shooter, { heat: Math.min(1, (hot?.heat ?? 0) + gun.heat), gun, direction: direction.clone() })
  }

  /** Smoke out of the barrels of soldiers who have fired, for the `dt` seconds just passed, cooling as it goes; none from a gun not drawn. */
  smokeBarrels(dt: number) {
    for (const [shooter, hot] of this.hot) {
      const muzzle = this.muzzleOf(shooter, false)
      if (muzzle) this.world.effects.barrelSmoke(muzzle, hot.direction, hot.heat, dt, hot.gun, this.world.fx())
      hot.heat -= dt / hot.gun.linger
      if (hot.heat <= 0) this.hot.delete(shooter)
    }
  }

  /** Which way a gun fired from `from` at `to`: along it, or straight up when `to` is too near to tell. */
  private aim(from: Vector3, to: Vector3): Vector3 {
    const along = to.clone().sub(from)
    return along.lengthSq() > 1e-2 ? along.normalize() : new Vector3(0, 1, 0)
  }

  /**
   * A heavy blast: the layered fire, sparks, dust and debris, a flash, and a shove of the camera if it is
   * close. `lean` is the way its shell was flying over the ground (`explosion`), which its earth is thrown along.
   */
  private blast(at: Vector3, radius: number, profile: ExplosionProfile, lean: readonly [number, number]) {
    const { scene, effects, chase, surroundings } = this.world
    // The windows near it go first, over water too: a house on the shore still loses its glass.
    this.world.view.glassBlast([at.x, at.y, at.z], radius)
    // On water it is a column of spray, not fire and dirt.
    if (surroundings.watery(at, radius * 0.45, 14)) {
      const distance = at.distanceTo(scene.camera.position)
      if (distance < radius * 8) chase.kick(Math.min(0.4, (radius / 10) * (1 - distance / (radius * 8))))
      return
    }
    effects.burst(at, radius)
    explosion(this.world.fx(), this.world.debris, at, radius, profile, lean)
    // A flash that lights the ground and what stands on it, and a shockwave racing out over the ground.
    const reach = Math.min(2, Math.max(0.6, radius / 5))
    scene.scene.lights.flash(at.x, at.y + 1.5, at.z, { color: 0xffa040, intensity: 5 * reach, radius: radius * 8, life: 0.6 })
    // The fire burns on after the flash: a dimmer, redder light from inside it, on its own smoke and the ground under it.
    scene.scene.lights.flash(at.x, at.y + radius * 0.4, at.z, { color: 0xff7a28, intensity: 1.8 * reach * Math.min(profile.fire, 1.5), radius: radius * 4, life: 1.6 })
    const ground = scene.groundAt(at.x, at.z)
    // A rapid-fire gun's rounds throw no ring: one each round would repeat the same pattern several times a second.
    if (at.y - ground < radius && (profile.ring ?? true)) {
      effects.shockwave({ x: at.x, y: ground + 0.25, z: at.z }, radius)
      surroundings.grass?.blast(at.x, at.z, radius)
      surroundings.turf?.blast(at.x, at.z, radius)
      surroundings.crops?.blast(at.x, at.z, radius)
    }
    const distance = at.distanceTo(scene.camera.position)
    if (distance < radius * 8) chase.kick(Math.min(0.6, (radius / 8) * (1 - distance / (radius * 8))))
  }

  /** Starts the bullets of a snapshot that are new; each is sent in two, in case one is lost. */
  private noteBullets(tick: number, spawns: readonly BulletSpawn[]) {
    for (const spawn of spawns) {
      if (this.seenBullets.has(spawn.id)) continue
      this.seenBullets.set(spawn.id, spawn.tick)
      this.world.blips.fired(spawn.shooter, spawn.x, spawn.z, performance.now())
      this.bullets.set(spawn.id, { spawn, life: bulletLifeTicks(spawn), endTicks: null, shown: false, offset: null })
    }
    if (this.seenBullets.size > 256) {
      for (const [id, fired] of this.seenBullets) if (tick - fired > 300) this.seenBullets.delete(id)
    }
  }

  /** The moment a bullet is first drawn: the shooter's arm, a flash at the muzzle and the shot's sound. */
  /**
   * A round striking something at `to`, heard by what it struck: earth on the open ground, stone off
   * a road or anything standing above the ground (a wall, a rock).
   */
  private struck(to: Vector3) {
    const fx = this.world.fx()
    const above = to.y - fx.groundAt(to.x, to.z)
    const stone = above > 0.4 || fx.surfaceAt(to.x, to.z) === SURFACE_ASPHALT
    this.world.sounds.impact([to.x, to.y, to.z], stone ? 'stone' : 'dirt')
  }

  private bulletLeft(bullet: LiveBullet, at: readonly number[]) {
    const { shooter, item } = bullet.spawn
    const gun = itemDef(item)
    // The local player's own gun kicked when they fired it (`Game.fireFeedback`).
    if (shooter !== this.world.localId()) this.world.avatars.of(shooter)?.fire()
    const muzzle = this.muzzleOf(shooter)
    if (muzzle) {
      bullet.offset = muzzle.clone().sub(new Vector3(at[0], at[1], at[2]))
      // The local player's own shot went off when they fired it (`Game.fireFeedback`).
      if (shooter !== this.world.localId()) this.soldierFired(shooter, muzzle, new Vector3(bullet.spawn.vx, bullet.spawn.vy, bullet.spawn.vz).normalize(), smallArmsOf(item))
    }
    const heard = muzzle ?? new Vector3(at[0], at[1], at[2])
    this.world.sounds.gunshot([heard.x, heard.y, heard.z], gun?.sound ?? 'rifle')
  }
}
