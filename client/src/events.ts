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
  PROJECTILE_BULLET, WEAPON_AUTOCANNON, WEAPON_BLASTER, WEAPON_ROTARY, WEAPON_BOMB, WEAPON_BULLET, WEAPON_CRASH, WEAPON_DRONE, WEAPON_EGG, WEAPON_FLARE, WEAPON_GMLRS, WEAPON_GRENADE, WEAPON_LASER, WEAPON_LAUNCHER, WEAPON_LOITER, WEAPON_MG, WEAPON_MISSILE, WEAPON_MORTAR,
  KIND_TITAN, MARK_VITAL, WEAPON_AP, WEAPON_BASKET, WEAPON_CUP, WEAPON_DISC, WEAPON_GLASS, WEAPON_GOLF, WEAPON_SPLASH, WEAPON_PELLET, WEAPON_RICOCHET, WEAPON_ROCKET, WEAPON_SCRAPE, WEAPON_SHELL, WEAPON_SHOTGUN, WEAPON_SMASH, WEAPON_SNIPER, WEAPON_TORPEDO, WEAPON_TURRET, WEAPON_WRECK,
  type BulletSpawn, type HullMark, type ShotEvent,
} from '@/net/codec'
import { CarModel } from '@/render/car'
import { SURFACE_ASPHALT } from '@/sim/surface'
import type { ChaseCam } from '@/render/chase'
import type { DamageNumbers } from '@/render/damagenumbers'
import type { Debris } from '@/render/debris'
import type { Effects } from '@/render/effects'
import type { Scorchmarks } from '@/render/scorchmarks'
import type { Rocking } from '@/render/rocking'
import { locate, onGlass, type HullMarks, type MarkKind } from '@/render/hullmarks'
import { explosion } from '@/render/explosion'
import { BLASTS, COOK_OFFS, FOOTFALL, HULL, blastLights, blastOf, hullHit, sootCalibre, type ExplosionProfile } from '@/render/looks'
import { LAUNCHER, PISTOL, smallArmsOf, type MuzzleProfile } from '@/render/gunfire'
import type { Rockets } from '@/render/rockets'
import { BOLT, type Rounds } from '@/render/rounds'
import type { Scene } from '@/render/scene'
import { TitanModel } from '@/render/titan'
import { TuppModel } from '@/render/tupp'
import type { ProjectileTrails } from '@/render/trails'
import { crashBurst, scrapeSparks, type FxWorld } from '@/render/tyres'
import { vehicleDef } from '@/sim/vehicles'
import { EYE_HEIGHT, TITAN_RIDE_HEIGHT, TUPP_LASER_DAMAGE, TUPP_LASER_RANGE } from '@/sim/consts'
import { hitscanGunFor, hitscanItemFor, ITEM_AT_RIFLE, ITEM_SNIPER, itemDef } from '@/sim/items'
import type { Surroundings } from '@/surroundings'
import type { VehicleSounds } from '@/vehicleaudio'
import type { WorldView } from '@/worldview'
import { FLYING, ROUNDS_HEAD, STRUCK, type OthersView, type RoundLeft } from '@/entities/others'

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

/**
 * What is heard of the weapons that only go off where they land. How wide each blast is and how it looks
 * is `blastOf`'s (`crates/looks`, which the Quest reads too); a turret torn off its ring is not here, as it
 * is shown apart.
 */
const BLAST_HEARD: ReadonlyMap<number, 'small' | 'big' | 'explosion'> = new Map([
  [WEAPON_ROCKET, 'small'],
  [WEAPON_GRENADE, 'small'],
  [WEAPON_SHELL, 'big'],
  // A solid shot's little charge: a sharp crack rather than a fireball.
  [WEAPON_AP, 'small'],
  [WEAPON_MORTAR, 'big'],
  [WEAPON_ROTARY, 'big'],
  [WEAPON_WRECK, 'explosion'],
  [WEAPON_DRONE, 'small'],
  [WEAPON_LOITER, 'explosion'],
  [WEAPON_MISSILE, 'explosion'],
  [WEAPON_GMLRS, 'explosion'],
  [WEAPON_AUTOCANNON, 'small'],
  [WEAPON_BOMB, 'explosion'],
  [WEAPON_EGG, 'explosion'],
  // An Anvil's torpedo, as loud as a bomb.
  [WEAPON_TORPEDO, 'explosion'],
])

/** How weapon `weapon` goes off where it lands, and how it is heard; nothing for one that does not burst, or a turret torn off. */
function blastWith(weapon: number) {
  const sound = BLAST_HEARD.get(weapon)
  const blast = sound && blastOf(weapon)
  return blast && { ...blast, sound }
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
  flinch: Rocking
  blips: Blips
  avatars: Avatars
  vehicles: Vehicles
  wear: Wear
  /** The buildings and trees, which a local player's rounds chip. */
  view: WorldView
  chase: ChaseCam
  surroundings: Surroundings
  fx: () => FxWorld
  /** Everyone else, and the hand guns' rounds in flight with them (`OthersView.flyRounds`). */
  others: () => OthersView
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
  const { per, bounds } = HULL.size
  return Math.min(bounds[1], Math.max(bounds[0], Math.hypot(hx, hy, hz) / per))
}

export class Events {
  /** Shot and burst events wait here until the render tick reaches them, so they line up with what is drawn. */
  private pending: { tick: number; shot: ShotEvent }[] = []
  /** Marks rounds left on vehicles' armour, waiting likewise. */
  private marks: { tick: number; mark: HullMark }[] = []
  /** A round's place and heading as it is drawn, written over for each. */
  private readonly roundAt: [number, number, number] = [0, 0, 0]
  private readonly roundHeading: [number, number, number] = [0, 0, 0]
  /** Soldiers' barrels still smoking after their last shot, by player: how hot (1 at the most), the gun's profile and which way it last fired. */
  private readonly hot = new Map<number, { heat: number; gun: MuzzleProfile; direction: Vector3 }>()

  /** What is still to go off in the wrecks that burn: where, in how many seconds, and how big, metres. */
  private readonly cooking: { at: Vector3; due: number; radius: number }[] = []

  constructor(private readonly world: EventWorld) {}

  /**
   * Takes snapshot `tick`'s shots and the rounds new in it (`News`): the rounds themselves are flown in
   * the WASM, so here they are only marked on the map as fired.
   */
  receive(tick: number, shots: readonly ShotEvent[], bullets: readonly BulletSpawn[]) {
    for (const shot of shots) this.pending.push({ tick, shot })
    if (this.pending.length > MAX_PENDING) this.pending.splice(0, this.pending.length - MAX_PENDING)
    const now = bullets.length > 0 ? performance.now() : 0
    for (const spawn of bullets) this.world.blips.fired(spawn.shooter, spawn.x, spawn.z, now)
  }

  /** Marks left on vehicles' armour as of `tick` (`S_MARKS`), to show when the picture gets there. */
  receiveMarks(tick: number, marks: readonly HullMark[]) {
    for (const mark of marks) this.marks.push({ tick, mark })
    if (this.marks.length > MAX_PENDING) this.marks.splice(0, this.marks.length - MAX_PENDING)
  }

  /** Plays what the picture has reached by `renderTick`. */
  play(renderTick: number) {
    let played = 0
    while (played < this.pending.length && this.pending[played]!.tick <= renderTick) this.showShot(this.pending[played++]!.shot)
    if (played > 0) this.pending.splice(0, played)
    played = 0
    while (played < this.marks.length && this.marks[played]!.tick <= renderTick) this.showMark(this.marks[played++]!.mark)
    if (played > 0) this.marks.splice(0, played)
  }

  /**
   * A round meeting a vehicle's armour (VEHICLES.md#scars-and-the-blow): sparks off it, and a scar where it struck: a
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
    const hit = hullHit(mark.style)
    const vital = (mark.style & MARK_VITAL) !== 0
    const size = vehicleSize(placed.kind)
    const { big, heavy, calibre } = hit
    const kind: MarkKind = hit.met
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
    const strength = hit.strength
    const way = new Vector3(mark.dx, mark.dy, mark.dz).normalize()
    flinch.hit(mark.vehicle, size, placed.kind === KIND_TITAN ? TITAN_RIDE_HEIGHT : vehicleDef(placed.kind).halfExtents[1], model.root, struck.world, way, strength)
    if (model instanceof TitanModel) model.recoil(struck.parent, new Vector3(mark.dx, mark.dy, mark.dz).normalize(), strength)
    if (hit.jolt > 0 && this.aboard(mark.vehicle)) chase.kick(hit.jolt)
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
      const middle = new Vector3(placed.x, placed.y, placed.z)
      // Whichever of its cars is nearer, for one built of two.
      const { rear } = placed
      const behind = rear ? new Vector3(rear.x, rear.y, rear.z) : middle
      const centre = behind.distanceTo(at) < middle.distanceTo(at) ? behind : middle
      const distance = centre.distanceTo(at)
      if (distance > reach || distance < 1e-3) continue
      const unturn = new Quaternion(...placed.rotation).invert()
      const local = at.clone().sub(middle).applyQuaternion(unturn)
      const toward = centre.clone().sub(at).applyQuaternion(unturn).normalize()
      const struck = locate(placed.kind, model.root, local, toward, 0, radius)
      // Only a face the blast was near enough to char.
      if (struck.world.distanceTo(at) > radius * HULL.soot.within) continue
      const share = 1 - struck.world.distanceTo(at) / radius
      this.world.hullMarks.mark(id, model.root, struck, 'blast', sootCalibre(radius, share), false, Math.sqrt(vehicleSize(placed.kind)))
      this.world.flinch.hit(id, vehicleSize(placed.kind), placed.kind === KIND_TITAN ? TITAN_RIDE_HEIGHT : hy, model.root, struck.world, toward, HULL.soot.strength * share)
    }
  }

  /**
   * Draws every hand gun's round where it has got to by `renderTick` (`client_core::rounds`, through
   * `OthersView.flyRounds`): each leaving its gun is seen and heard going off, each in the air is placed
   * with its ribbon behind it, each that got to where it struck strikes there, and each that went by the
   * listener close is heard cracking by.
   */
  drawBullets(renderTick: number) {
    const { rockets, trails, sounds } = this.world
    const frame = this.world.others().flyRounds(renderTick, this.world.scene.camera.position, this.world.localId(), this.bulletLeft)
    const v = frame.v
    const at = this.roundAt
    const heading = this.roundHeading
    let i = ROUNDS_HEAD
    for (let n = 0; n < frame.flying; n++, i += FLYING) {
      const id = v[i]!
      at[0] = v[i + 1]!
      at[1] = v[i + 2]!
      at[2] = v[i + 3]!
      heading[0] = v[i + 4]!
      heading[1] = v[i + 5]!
      heading[2] = v[i + 6]!
      rockets.place(id, PROJECTILE_BULLET, at, heading)
      trails.follow('b', id, PROJECTILE_BULLET, at[0], at[1], at[2])
    }
    for (let n = 0; n < frame.struck; n++, i += STRUCK) {
      const id = v[i]!
      rockets.remove(id)
      trails.end('b', id)
      this.bulletStruck(v[i + 1]!, v[i + 2]!, v[i + 3]!, v[i + 4]!, v[i + 5]!)
    }
    for (let n = 0; n < frame.gone; n++, i++) {
      rockets.remove(v[i]!)
      trails.end('b', v[i]!)
    }
    for (let n = 0; n < frame.cracks; n++, i += 3) sounds.crack([v[i]!, v[i + 1]!, v[i + 2]!])
  }

  /**
   * A round flown here got to where the server said it struck, at `x`, `y`, `z`: sparks, or a sniper's or an
   * AT rifle's burst, and the sound of what it struck, unless that was water or a window; one of the local player's
   * own chips the wall.
   */
  private bulletStruck(shooter: number, item: number, x: number, y: number, z: number) {
    const { effects, view, surroundings } = this.world
    const to = new Vector3(x, y, z)
    const throughGlass = view.glassStruck(x, y, z)
    const heavy = item === ITEM_SNIPER || item === ITEM_AT_RIFLE
    if (!surroundings.watery(to, heavy ? 0.45 : 0.25)) {
      if (heavy) effects.burst(to, 0.8)
      else effects.pelletStrike(to)
      if (!throughGlass) this.struck(to)
    }
    if (shooter === this.world.localId() && !throughGlass) view.chipped(x, y, z, itemDef(item)?.damage ?? 0)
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
    this.hot.clear()
    this.cooking.length = 0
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
    const blast = blastWith(shot.weapon)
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
      // An autocannon's round was sent flying when the gun fired: it stops where it burst, which is its spark.
      if (shot.weapon === WEAPON_AUTOCANNON) this.world.rounds.struck(shot.shooter, to, PROJECTILE_BULLET, false)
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
      // The end of a round this client never flew (its spawn was lost, or it had run out of range):
      // only where it struck. Those it flew strike when they get there (`bulletStruck`).
      if (!surroundings.watery(to, 0.25)) {
        effects.pelletStrike(to)
        if (!throughGlass) this.struck(to)
      }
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
      // An Ion's bolt was sent flying when it fired; this is where it strikes something, green. It
      // stops there either way, and sparks unless it went into water.
      const wet = surroundings.watery(to, 0.25)
      this.world.rounds.struck(shot.shooter, to, BOLT, !wet)
      if (!wet) sounds.laserSizzle([to.x, to.y, to.z])
    } else if (shot.weapon === WEAPON_MG) {
      // The round was sent flying when the gun fired; this is where it strikes something.
      const wet = surroundings.watery(to, 0.25)
      this.world.rounds.struck(shot.shooter, to, PROJECTILE_BULLET, !wet)
      if (!wet) this.struck(to)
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
      const torn = blastOf(WEAPON_TURRET)!
      this.blast(to, torn.radius, torn.profile, [0, 0])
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
    } else if (shot.weapon === WEAPON_SMASH) {
      // A Titan going through a wall: a section of it comes down there.
      sounds.debris([to.x, to.y, to.z], FOOTFALL.smashed)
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
        if (shot.shooter !== local) this.soldierFired(shot.shooter, from, this.aim(from, to), smallArmsOf(hitscanItemFor(shot.weapon) ?? -1))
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
    this.goOff(at, radius, profile, lean)
    this.cook(at, radius, profile)
    // A shockwave racing out over the ground.
    const ground = scene.groundAt(at.x, at.z)
    // A rapid-fire gun's rounds throw no ring: one each round would repeat the same pattern several times a second.
    if (at.y - ground < radius && profile.ring) {
      effects.shockwave({ x: at.x, y: ground + 0.25, z: at.z }, radius)
      surroundings.grass?.blast(at.x, at.z, radius)
      surroundings.turf?.blast(at.x, at.z, radius)
      surroundings.crops?.blast(at.x, at.z, radius)
    }
    const distance = at.distanceTo(scene.camera.position)
    if (distance < radius * 8) chase.kick(Math.min(0.6, (radius / 8) * (1 - distance / (radius * 8))))
  }

  /** What is seen of a blast and no more: its flash, its layers, and its light. */
  private goOff(at: Vector3, radius: number, profile: ExplosionProfile, lean: readonly [number, number]) {
    this.world.effects.burst(at, radius, profile.fire)
    explosion(this.world.fx(), this.world.debris, at, radius, profile, lean)
    // A flash that lights the ground and what stands on it, and the fire burning on after it, dimmer and redder.
    for (const light of blastLights(radius, profile)) this.world.scene.scene.lights.flash(at.x, at.y + light.rise, at.z, light)
  }

  /** Lays up what is to go off again in a blast of `radius` metres at `at` (`COOK_OFFS`), if its kind has anything left in it. */
  private cook(at: Vector3, radius: number, profile: ExplosionProfile) {
    const [fewest, most] = profile.cooks
    const between = ([low, high]: readonly [number, number]) => low + Math.random() * (high - low)
    const count = fewest + Math.floor(Math.random() * (most - fewest + 1))
    for (let i = 0; i < count; i++) {
      const off = COOK_OFFS.off * radius
      const from = new Vector3(at.x + between([-off, off]), at.y + between([0, off]), at.z + between([-off, off]))
      this.cooking.push({ at: from, due: between(COOK_OFFS.after), radius: between(COOK_OFFS.size) * radius })
    }
  }

  /** Sets off what is due to go off in the burning wrecks, `dt` seconds on. It is only seen and heard: it hurts nobody. */
  cookOff(dt: number) {
    for (let i = this.cooking.length - 1; i >= 0; i--) {
      const { at, radius } = this.cooking[i]!
      if ((this.cooking[i]!.due -= dt) > 0) continue
      this.cooking.splice(i, 1)
      this.goOff(at, radius, BLASTS.cookOff, [0, 0])
      this.world.sounds.blast([at.x, at.y, at.z], 'small')
    }
  }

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

  /**
   * A round leaving its gun, as `OthersView.flyRounds` tells it: the shooter's arm and the flash at the
   * muzzle they are drawn with, and the shot heard there, or where it left if they are not drawn. Its
   * ribbon starts at the muzzle, so it grows out of the barrel. Answers the muzzle, which it is drawn
   * leaving from.
   */
  private readonly bulletLeft: RoundLeft = (id, shooter, item, v, at) => {
    const local = this.world.localId()
    // The local player's own gun kicked, and went off, when they fired it (`Game.fireFeedback`).
    if (shooter !== local) this.world.avatars.of(shooter)?.fire()
    const muzzle = this.muzzleOf(shooter)
    if (muzzle) {
      if (shooter !== local) this.soldierFired(shooter, muzzle, new Vector3(v[at + 6]!, v[at + 7]!, v[at + 8]!), smallArmsOf(item))
      this.world.trails.follow('b', id, PROJECTILE_BULLET, muzzle.x, muzzle.y, muzzle.z)
    }
    this.world.sounds.gunshot(muzzle ? [muzzle.x, muzzle.y, muzzle.z] : [v[at + 3]!, v[at + 4]!, v[at + 5]!], itemDef(item)?.sound ?? 'rifle')
    return muzzle
  }
}
