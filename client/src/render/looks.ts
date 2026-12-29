import type { RibbonStyle } from '@ragnarok/engine'
import type { SynthSpec } from '@/sound/enginesynth'
import { KIND_JEEP } from '@/sim/consts'
import looks from './looks.generated.json'

/**
 * How things are drawn, written once in Rust for both clients (`crates/looks`, docs/PARITY.md) and read
 * here from the copy `UPDATE_PARITY=1 cargo test -p looks` writes. The Quest reads the same tables.
 */

/** Colours are sRGB numbers (0xrrggbb). */
type Rgb = number
type Point = readonly [number, number, number]

/**
 * What a kind's paint is: one coat, camouflage (a base coat and three colours laid over it), or a Titan's
 * armour and the colour under it. Which a vehicle wears goes by its id. `null` is drawn as modelled.
 */
export type Paint = { coats: readonly Rgb[] } | { camo: readonly (readonly [Rgb, Rgb, Rgb, Rgb])[] } | null

/** How a kind's main gun runs back on its slide when it fires and is pushed home again. */
export interface Slide {
  /** How far back the gun is at the shot, metres. */
  stroke: number
  /** How long it takes to come home, seconds. */
  seconds: number
  /** Whether it comes home fast at first and slower at the end (a cannon), or at one speed (a machine gun). */
  eased: boolean
  /** Whether it runs back along its barrel's own line, or level in its turret's frame. */
  along: boolean
}

/** How a vehicle kind is drawn, beyond its model. */
export interface KindLook {
  kind: number
  paint: Paint
  /** Its main gun's slide, or `null` for one that does not run back or whose model runs its own. */
  slide: Slide | null
  /** Whether it has lamps its driver can switch on. */
  lamps: boolean
  /** How a shot of the gun it counts in its `turret` looks at the muzzle (`muzzleNamed`), or `null`. */
  gun: MuzzleName | null
  /** How wide a mark each of its tyres or tracks leaves on the ground, metres. */
  marks: number
  /** How its rotors turn, for a helicopter: the main rotor's governed speed, rad/s, and the tail rotor's share of it. */
  rotor: Rotor | null
  /** How its propeller or screw turns, for a kind whose model has one (`prop`). */
  prop: Prop | null
  /** Its searchlight, for a helicopter: fixed under its nose. */
  searchlight: Searchlight | null
  /** Its seats inside a closed hull, cabin or cockpit, a bit each by index (`enclosedSeat`). */
  enclosed: number
  /** How worn its armour looks, or `null` for one drawn clean (`weatherOf`). */
  weathering: Weathering | null
  /** What its tracks' links look like (`tracks.ts`), or `null` for a kind that runs on none. */
  tracks: Tracks | null
  /** How its wheels fold away in flight, or `null` for a kind whose legs do not fold. */
  gear: Gear | null
  /** How its ramp opens (`doors.back`), a turn for each part of it; none for a kind without one. */
  ramp: Fold[]
}

/** A part that turns about its node (`looks::gear::Fold`): by `angle` radians about the unit vector `axis`, in its share of the whole from `from` to `to`. */
export interface Fold {
  node: string
  axis: Point
  angle: number
  from: number
  to: number
}

/**
 * How an aeroplane's wheels fold away (`looks::gear`): each of `folds`, a leg or a door over one, over `seconds`, while
 * the hull's middle is more than `over` metres over what is under it.
 */
export interface Gear {
  folds: Fold[]
  over: number
  seconds: number
}

/**
 * How a kind's track links look (`looks::tracks`): rubber pads on the shoes or a bare steel grouser,
 * one or two guide horns inside, and the steel's, the rubber's and the caked mud's colours as sRGB.
 */
export interface Tracks {
  pads: boolean
  guides: number
  steel: number
  rubber: number
  mud: number
}

/** How weathered a kind's vehicles are (`looks::weathering`): how worn the cleanest and the most worn are, 0 to 1. */
export interface Weathering {
  wear: readonly [number, number]
}

/** How a helicopter's rotors are drawn turning: the main rotor's speed at its governed speed, rad/s, and the tail rotor's, as a share of it. */
export interface Rotor {
  speed: number
  tail: number
}

/**
 * How a propeller or screw is drawn turning while its pilot's seat is taken: `speed` at a standstill,
 * rad/s, and `perSpeed` more for each m/s over the ground up to `fastest` m/s; `cut` windmilling with its
 * engine cut (`ARMS_CUT`), or `null` for a kind with no such switch; and how fast its drawn speed runs
 * `up` and winds `down`, rad/s².
 */
export interface Prop {
  speed: number
  perSpeed: number
  fastest: number
  cut: number | null
  up: number
  down: number
}

/**
 * Where a helicopter's searchlight shines from: a lamp fixed under the nose, its middle at `nose` in the
 * hull's frame, metres, the beam starting `ahead` metres before it and dipped `dip` below the nose (a rise
 * over a run of 1).
 */
export type Searchlight = { nose: Point; ahead: number; dip: number }

const BY_KIND = new Map((looks.kinds as unknown as KindLook[]).map((look) => [look.kind, look]))

/** How vehicle kind `kind` is drawn. Every vehicle kind has a look; the Rust test checks it. */
export function lookOf(kind: number): KindLook {
  const look = BY_KIND.get(kind)
  if (!look) throw new Error(`no look for kind ${kind}`)
  return look
}

/** The single coats kind `kind` is painted in, for a kind painted in one colour. */
export function coatsOf(kind: number): readonly Rgb[] {
  const paint = lookOf(kind).paint
  if (!paint || !('coats' in paint)) throw new Error(`kind ${kind} is not painted in coats`)
  return paint.coats
}

/** The camouflage schemes of kind `kind`, base coat first. */
export function camoOf(kind: number): readonly (readonly [Rgb, Rgb, Rgb, Rgb])[] {
  const paint = lookOf(kind).paint
  if (!paint || !('camo' in paint)) throw new Error(`kind ${kind} is not camouflaged`)
  return paint.camo
}

/**
 * How weathered vehicle `id` of kind `kind` is: its wear, 0 to 1, picked by a hash of its id from the
 * kind's range so two side by side differ, and a seed, 0 to 1, that places its chips and streaks.
 * `null` for a kind drawn clean.
 */
export function weatherOf(kind: number, id: number): { wear: number; seed: number } | null {
  const weathering = lookOf(kind).weathering
  if (!weathering) return null
  let h = Math.imul(id | 0, 0x9e3779b1)
  h ^= h >>> 15
  h = Math.imul(h, 0x85ebca6b)
  h ^= h >>> 13
  const unit = (h & 0xffff) / 0xffff
  const [least, most] = weathering.wear
  return { wear: least + (most - least) * unit, seed: ((h >>> 16) & 0xffff) / 0xffff }
}

/** Of `palette`, the one vehicle `id` wears. */
export function pick<T>(palette: readonly T[], id: number): T {
  return palette[Math.abs(id) % palette.length]!
}

/** How far back a gun on `slide` is `since` seconds after its last round, metres. */
export function slideBack(slide: Slide, since: number): number {
  const left = Math.min(Math.max(1 - since / slide.seconds, 0), 1)
  return slide.stroke * (slide.eased ? left * left : left)
}

/** The main gun's slide of kind `kind`, which has one. */
export function slideOf(kind: number): Slide {
  const slide = lookOf(kind).slide
  if (!slide) throw new Error(`kind ${kind} has no slide`)
  return slide
}

/** Whether seat `seat` of a vehicle of kind `kind` is inside a closed hull, cabin or cockpit, so the world outside is heard muffled from it. */
export function enclosedSeat(kind: number, seat: number): boolean {
  return seat >= 0 && seat < 32 && ((lookOf(kind).enclosed >>> seat) & 1) === 1
}

/** How the rotors of helicopter kind `kind` turn. */
export function rotorOf(kind: number): Rotor {
  const rotor = lookOf(kind).rotor
  if (!rotor) throw new Error(`kind ${kind} has no rotor`)
  return rotor
}

/** How the propeller or screw of kind `kind` turns. */
export function propOf(kind: number): Prop {
  const prop = lookOf(kind).prop
  if (!prop) throw new Error(`kind ${kind} has no propeller`)
  return prop
}

/** How far from the eye a tracked vehicle's wheels are drawn as its model's coarse `wheel_far`, metres (`looks::tracks::FAR_WHEELS`). */
export const FAR_WHEELS: number = looks.farWheels

/** How the rotors and propellers are drawn turning (`looks::spin`): how fast a rotor's drawn speed follows, rad/s², and the cases `rotorSpeed`, `propSpeed` and `followSpeed` are held to. */
export const SPIN = looks.spin

/**
 * The speed a helicopter's main rotor of `rotor` is drawn turning towards, rad/s: `share` of its governed
 * speed where the server tells it (`Thrust.air`), else its governed speed while `piloted` and still while
 * not (`looks::spin::rotor_speed`).
 */
export function rotorSpeed(rotor: Rotor, share: number | null, piloted: boolean): number {
  return share !== null ? share * rotor.speed : piloted ? rotor.speed : 0
}

/**
 * The speed a propeller or screw of `prop` is drawn turning towards, rad/s: still while nobody pilots it,
 * windmilling while its engine is `cut`, and else its own speed and more for `ground`, how fast the vehicle
 * goes over the ground, m/s (`looks::spin::prop_speed`).
 */
export function propSpeed(prop: Prop, piloted: boolean, cut: boolean, ground: number): number {
  if (!piloted) return 0
  if (cut && prop.cut !== null) return prop.cut
  return prop.speed + prop.perSpeed * Math.min(Math.max(ground, 0), prop.fastest)
}

/** A drawn speed `drawn`, rad/s, moved on by `dt` seconds towards `told`, running up at `up` and winding down at `down`, rad/s² (`looks::spin::follow`). */
export function followSpeed(drawn: number, told: number, up: number, down: number, dt: number): number {
  return drawn + Math.max(-down * dt, Math.min(up * dt, told - drawn))
}

/** The searchlight of helicopter kind `kind`. */
export function searchlightOf(kind: number): Searchlight {
  const searchlight = lookOf(kind).searchlight as Searchlight | null
  if (!searchlight) throw new Error(`kind ${kind} has no searchlight`)
  return searchlight
}

/** Whether vehicles of kind `kind` have lamps their driver can switch on: not the towed and fixed guns, munitions in flight or the hen. */
export function hasLamps(kind: number): boolean {
  return BY_KIND.get(kind)?.lamps ?? true
}

/** The colour of blood as it leaves the body. */
export const BLOOD: Rgb = looks.blood

/**
 * The share of what is asked for that an effect adds while `alive` particles are alive: fewer once the
 * pool is crowded. The Quest thins later (`looks::effects::CROWD`).
 */
export function crowdShare(alive: number): number {
  const [some, many] = looks.crowd
  const [less, least] = looks.crowdShares
  return alive > many! ? least! : alive > some! ? less! : 1
}

/** How many puffs a second a thruster at full blast breathes out. */
export const THRUSTER_RATE: number = looks.thrusterRate

/** How a prize lying on the ground to be picked up is drawn: how far over the ground its bottom is, metres, and how many times its worn size. */
export interface Lying {
  kind: number
  lift: number
  scale: number
}

/** A side's emblem on a vehicle (`looks::emblems`): the node of its model it is on (null the hull), its middle in the model's frame at rest, metres, the turn that lays it on its plate, and its diameter, metres. */
export interface Emblem {
  kind: number
  node: string | null
  at: Point
  turn: readonly [number, number, number, number]
  size: number
}

const EMBLEMS = looks.emblems as unknown as readonly Emblem[]

/** A stroke of a rank's insignia: its ends from the middle of the slide, x to the right and y up, its width, all of the slide's height, and its colour. */
type Stroke = readonly [x0: number, y0: number, x1: number, y1: number, width: number, color: Rgb]

/** The slide a rank's insignia are on, its width and its corners' radius of its height. */
export const SLIDE: { width: number; corner: number } = looks.slide

/** Each rank's insignia, in the order of `RANKS` (`sim/ranks.ts`): the slide's colour and the strokes on it (`looks::ranks`). */
export const INSIGNIA = looks.insignia as unknown as readonly { slide: Rgb; strokes: readonly Stroke[] }[]

/** The emblems a vehicle of `kind` wears in a battle; none for a kind no army has. */
export const emblemsOf = (kind: number) => EMBLEMS.filter((emblem) => emblem.kind === kind)

/** How a prize of kind `kind` (the backpack, a parcel) is drawn lying on the ground. */
export function lyingOf(kind: number): Lying {
  const lying = (looks.lying as Lying[]).find((prize) => prize.kind === kind)
  if (!lying) throw new Error(`kind ${kind} does not lie about`)
  return lying
}

/**
 * How a gun's shot looks at its muzzle, by the kind of gun: how big the flash and the flame, how much
 * smoke it blows out and how long that hangs, what a muzzle brake throws sideways, the burning grains,
 * the dust it lifts, and how long the barrel goes on smoking afterwards. `Effects.gunfire` draws a shot
 * from one and `Effects.barrelSmoke` the smoke after it; `docs/EFFECTS.md#gunfire` has the whole of it.
 */
export interface MuzzleProfile {
  /** How wide the flash at the muzzle is, metres. */
  flash: number
  /** Half the width of the star of petals seen straight down the bore, metres; 0 for none. */
  star: number
  /** How far the tongue of flame reaches along the bore, metres; 0 for none. */
  flame: number
  /** Puffs of smoke blown out ahead of the muzzle. */
  smoke: number
  /** How wide one of those puffs has swollen by the time it is gone, metres. */
  puff: number
  /** The smoke's colours, each puff one of them. */
  tone: readonly Rgb[]
  /** How opaque the smoke is as it leaves, 0 to 1. */
  alpha: number
  /** Seconds the blown smoke hangs. */
  hang: number
  /** Puffs thrown out of each side of a muzzle brake; 0 for a bare muzzle. */
  brake: number
  /** Burning grains of propellant thrown out ahead: fast, hot and gone in a fifth of a second. */
  sparks: number
  /** Slower grains that go on burning, arc down and bounce. */
  embers: number
  /** How wide a cloud of dust the blast lifts off ground near the muzzle, metres; 0 for none. */
  dust: number
  /** Seconds the barrel goes on smoking after its last shot; 0 for a gun that does not. */
  linger: number
  /** Wisps a second out of the muzzle when the barrel is at its hottest. */
  wisps: number
  /** How much of its full heat one shot gives the barrel: 1 for a gun that smokes its most after every shot, less for one that builds up to it. */
  heat: number
  /** The flash's light on the world around it: its colour, strength, reach in metres and seconds. */
  light: { color: Rgb; intensity: number; radius: number; life: number }
}

/** The kinds of gun's muzzle, by name. */
export type MuzzleName = keyof typeof looks.muzzles

const MUZZLES = looks.muzzles as Record<MuzzleName, MuzzleProfile>

/** How gun `name`'s shot looks at its muzzle. */
export function muzzleNamed(name: MuzzleName): MuzzleProfile {
  return MUZZLES[name]
}

/** How the gun vehicle kind `kind` counts in its `turret` goes off, for a kind that has one. */
export function turretGunOf(kind: number): MuzzleProfile {
  const gun = lookOf(kind).gun
  if (!gun) throw new Error(`kind ${kind} has no turret gun`)
  return MUZZLES[gun]
}

const SMALL_ARMS = new Map(looks.smallArms.map(({ item, muzzle }) => [item, MUZZLES[muzzle as MuzzleName]]))

/** How hand-held gun `item` goes off: as a rifle, for any gun not named. */
export function smallArmsOf(item: number): MuzzleProfile {
  return SMALL_ARMS.get(item) ?? MUZZLES.rifle
}

/** How much of each layer a kind of blast has, and the shape it throws them in (`looks::blasts::Blast`); a weight of 1 is a middling blast's. */
export interface ExplosionProfile {
  /** Fireball and flame, and the light of them. */
  fire: number
  /** How its fire swells and dies: the engine's book its fireballs play. */
  kind: 'burst' | 'ball' | 'fuel'
  /** How long its fireball lasts, from the flash to the last of its soot, seconds, for a blast 5 m in radius (`slowed`). */
  burn: number
  /** How far a jet of white-hot fire and sparks runs out of it the way it goes, metres a metre of its radius; 0 for none. */
  jet: number
  /** Sparks and embers thrown out. */
  sparks: number
  /** Smoke that rises and lingers. */
  smoke: number
  /** How high that smoke climbs, metres a metre of its radius. */
  column: number
  /** The colour of that smoke as it leaves the fire and as it thins. */
  smokeColor: readonly [Rgb, Rgb]
  /** The fingers of earth it throws up in a fan. */
  fingers: number
  /** How high they reach, metres a metre of its radius, and how wide the fan opens: 0 straight up, 1 flat along the ground. */
  fan: readonly [number, number]
  /** Clods thrown up and the skirt of dust along the ground. */
  dirt: number
  /** Solid chunks that tumble, drawn as meshes. */
  chunks: number
  /** Dark, greasy smoke and metal rather than dirt. */
  wreck: boolean
  /**
   * False for a rapid-fire gun's small rounds: their dust is thrown out in a ragged spray rather than an
   * even ring, and no shockwave races over the ground, or the same ring repeats with every round.
   */
  ring: boolean
  /** The fewest and the most times something in it goes off again after it (`COOK_OFFS`). */
  cooks: readonly [number, number]
}

/** Every kind of blast, by name. */
export const BLASTS = looks.blasts as unknown as Record<keyof typeof looks.blasts, ExplosionProfile>

/** How far one blast differs from the next of its kind: the least and the most of each, rolled once for the whole blast (`looks::blasts::VARY`). */
export const BLAST_VARY = looks.blastVary as unknown as Record<keyof typeof looks.blastVary, readonly [number, number]>

/** What goes off again in a burning wreck: when, seconds after it, how big against it, and how far from its middle, in its radii (`looks::blasts::COOK_OFFS`). */
export const COOK_OFFS = looks.cookOffs as unknown as { after: readonly [number, number]; size: readonly [number, number]; off: number }

/** Higher over the ground than this, metres, a blast is on what stands there and not on the ground (`looks::blasts::STRUCK_HIGH`). */
export const STRUCK_HIGH: number = looks.struckHigh

/** How many times longer all of a blast of `radius` metres takes than one of 5 m: a small one snaps and a big one rolls (`Blast::slowed`). */
export function slowed(radius: number): number {
  return Math.sqrt(radius / looks.blastLights.sizeRadius)
}

/**
 * Which way a blast goes, a unit vector: what it throws up and the jet of its fire. `normal` is the
 * ground's under it, or null where it struck something standing `STRUCK_HIGH` over it, and `lean` the
 * way its shell flew over the ground (x, z), as long as the share of its flight that lay along it. Off
 * the ground it goes up and on ahead of the shell; off a wall or a hull, back the way the shell came,
 * and up for one from above (`looks::blasts::facing`).
 */
export function facing(normal: readonly [number, number, number] | null, lean: readonly [number, number]): [number, number, number] {
  const [ahead, up] = looks.blastThrown as [number, number]
  const x = normal ? normal[0] + lean[0] * ahead : -lean[0]
  const y = normal ? normal[1] : 1 + up - Math.hypot(lean[0], lean[1])
  const z = normal ? normal[2] + lean[1] * ahead : -lean[1]
  const length = Math.max(Math.hypot(x, y, z), 1e-6)
  return [x / length, y / length, z / length]
}

const WEAPON_BLASTS = new Map(looks.weaponBlasts.map(({ weapon, radius, blast }) => [weapon, { radius, profile: BLASTS[blast as keyof typeof BLASTS] }]))

/** How weapon `weapon` goes off where it lands: how far its blast reaches, metres, and how it looks; nothing for one that does not burst. */
export function blastOf(weapon: number): { radius: number; profile: ExplosionProfile } | undefined {
  return WEAPON_BLASTS.get(weapon)
}

/** A light a blast throws for a moment: how high over it, its colour, strength, reach in metres and seconds. */
export interface BlastLight {
  rise: number
  color: Rgb
  intensity: number
  radius: number
  life: number
}

/**
 * The lights a blast of `radius` metres with `profile`'s layers throws: its flash, which lights the
 * ground and what stands on it, and the fire burning on after it, dimmer and redder
 * (`looks::blasts::BlastLight::of`).
 */
export function blastLights(radius: number, profile: ExplosionProfile): BlastLight[] {
  const { flash, afterglow, sizeRadius, sizeBounds, burn } = looks.blastLights
  const size = Math.min(Math.max(radius / sizeRadius, sizeBounds[0]!), sizeBounds[1]!)
  return [flash, afterglow].map((light) => ({
    rise: light.rise[0]! + light.rise[1]! * radius,
    color: light.color,
    intensity: light.strength * size * (light.byFire ? Math.min(profile.fire, 1.5) : 1),
    radius: light.reach * radius,
    life: light.byFire ? (light.life * profile.burn * slowed(radius)) / burn : light.life,
  }))
}

/** What a blast throws up off the ground, and the dust that hangs after it. */
export const GROUND = looks.ground

/**
 * What a blast throws up off a kind of ground (`looks::effects::Soil`): its colour, how many fingers and
 * clods and how high, how thick its dust goes out and hangs, and how many sparks fly off it, each
 * against bare earth's.
 */
export type Soil = typeof looks.ground.bare

const THROWN = new Map(looks.ground.thrown.map(({ surface, soil }) => [surface, soil]))

/** What a blast throws up off ground `surface` (`SURFACE_*`): its own, or bare earth. Water throws spray, `GROUND.water`. */
export function soilOf(surface: number): Soil {
  return THROWN.get(surface) ?? GROUND.bare
}

/** The colour of that. */
export function thrownOf(surface: number): Rgb {
  return soilOf(surface).color
}

/** `color` a `share` of the way to `toward`, both sRGB. */
export function blend(color: Rgb, toward: Rgb, share: number): Rgb {
  const channel = (shift: number) => Math.round(((color >> shift) & 255) * (1 - share) + ((toward >> shift) & 255) * share) << shift
  return channel(16) | channel(8) | channel(0)
}

/**
 * The glow round a light: `spread` times as wide as the light, but reaching no more than `reach` metres
 * past it; `strength` as bright as its light at its heart, and lasting `linger` times as long, so that a
 * flash dies away and does not blink.
 */
export const HALO = looks.halo

/** A splash: further from the eye than `range` metres it is not seen, it throws at most `drops` droplets, and its spray and mist are of those colours. */
export const SPLASH = looks.splash

/** An Ion's or an Anvil's blaster green: its bolt's streak as it cools, its flash, its light and its sparks. */
export const BOLT_GREEN: Rgb = looks.boltGreen

/** The colours of the two discs: a driver is orange and a putter blue, neither lost in grass or snow. */
export const DISCS = looks.discs

/** A hot streak's sheath is `width` times as wide as the streak, and `glow` as bright along its middle. */
export const SHEATH = looks.sheath

/**
 * A Titan's foot coming down: the pads of its sole and how round their corners are, the dust it drives out along the ground, how far it
 * is heard and felt, metres, how hard it shakes the view right beside it, and how big a piece of a wall a Titan goes through sounds,
 * metres (`crates/looks/src/footfall.rs`).
 */
export const FOOTFALL = looks.footfall as { pads: [number, number, number, number][]; round: number; dust: { puffs: number; from: [number, number]; out: [number, number]; up: [number, number]; life: [number, number]; size: [number, number, number]; alpha: number; drag: number }; heard: number; smashed: number; felt: number; shake: number }

/** The light a live grenade blinks with until it goes off: `size` metres across, lit for `lit` of every `every` seconds. */
export const LIVE_GRENADE = looks.liveGrenade

export type TracerName = keyof typeof looks.tracers

/** What each kind of round leaves behind it in the air: its ribbons, the smoke laid under its hot streak. */
export const TRACERS = looks.tracers as unknown as Record<TracerName, RibbonStyle[]>

const TRACER_OF = new Map(looks.tracerOf.map(({ projectile, tracer }) => [projectile, TRACERS[tracer as TracerName]]))

/** The ribbons a `PROJECTILE_*` leaves; one not listed leaves a rocket's. */
export function tracerOf(projectile: number): RibbonStyle[] {
  return TRACER_OF.get(projectile) ?? TRACERS.rocket
}

/**
 * What tyres and tracks leave on the ground and throw up (`crates/looks/src/tyres.rs`): each ground's
 * marks and dust, how long a mark lasts and how it is laid, how hard a tyre is seen to slide, how deep a
 * rut is, and the smoke, dust, gravel, clods and spray off a wheel.
 */
export const TYRES = looks.tyres

/** The mark a tyre leaves on a kind of ground and the dust it throws off it. */
export interface Marked {
  mark: Rgb
  alpha: number
  cloud: Rgb
}

const MARKED = new Map(looks.tyres.marks.map(([surface, marked]) => [surface as number, marked as Marked]))

/** The marks and dust of `surface` (`SURFACE_*`) in a `winter` world or not: snow everywhere but the ploughed roads. */
export function markedOf(surface: number, winter: boolean): Marked {
  if (winter && surface !== TYRES.ploughed) return TYRES.snow
  return MARKED.get(surface) ?? TYRES.grass
}

/** Puffs of smoke or dust off a sliding tyre: a second at full slip, the slip under which none, and each puff's opacity, size from and to, metres, and life, seconds. */
export interface Kick {
  rate: number
  from: number
  alpha: number
  size: [number, number]
  life: number
}

/** How wide a mark each of kind `kind`'s tyres or tracks leaves, metres. */
export function marksOf(kind: number): number {
  return lookOf(kind).marks
}

/**
 * How someone on foot is drawn from `player.glb` (`looks::figure`): the bodies each kind of person
 * wears and the tones and tops they come in, picked by id (`pickPerson`); what shows in their hands;
 * each stride clip's pace, m/s; how hard feet come down; how fast the clips blend; and where a body is
 * drawn coarser.
 */
export const PERSON = looks.figure

/** One of `n` choices for person `id`, a different spread for each `salt`: the Rust's `pick`, held to `PERSON.pickChecks`. */
export function pickPerson(id: number, salt: number, n: number): number {
  let h = Math.imul(id + 1, 0x9e3779b1) ^ Math.imul(salt + 1, 0x85ebca6b)
  h = Math.imul(h ^ (h >>> 15), 0x2c1b3c6d)
  h ^= h >>> 12
  return (h >>> 0) % n
}

/**
 * How far a soldier's head runs along its joint, metres (`looks::ragdolls::HEAD_LENGTH`), where a wound
 * on it is pinned. The ragdolls themselves are `client_core::figure::ragdoll`'s (SOLDIER.md#knockdown).
 */
export const RAGDOLLS = looks.ragdolls

/**
 * How trees and rocks are drawn (`looks::trees`): each kind's parts, how its near crown is made leafy
 * and lit, a spruce's tiers, the bark, where each is drawn coarser, how a tree is turned, and the rocks'
 * carvings, stones and shades and the hash of their place they are picked by (`hashAt` in `rocks.ts`,
 * held to `TREES.hashChecks`).
 */
export const TREES = looks.trees

/** How a tree at (`x`, `z`), metres, is turned about its trunk, radians: the Rust's `tree_turn`, held to `TREES.turnChecks`. */
export function treeTurn(x: number, z: number): number {
  return (Math.abs(Math.sin(x * 12.9898 + z * 78.233)) * 43758.5453) % (Math.PI * 2)
}

/**
 * How the ground's cover is painted (`looks::paint`, the Quest's `worldmesh::ground::paint`): each
 * cover's colour and layers, the stands' floors and litter, gravel, straw and beds, the shade at walls
 * and under lone trees, texels a metre, and noise to hold `layerNoise` to (`noiseChecks`).
 */
export const PAINT = looks.paint

/** What one kind of mark on a vehicle's armour is drawn as, for a round of calibre 1 on a vehicle of size 1: its reach and its dent's depth, metres, and its `SCAR_*` style. */
export interface ScarLook {
  reach: number
  depth: number
  style: number
}

/**
 * What a round leaves on a vehicle's armour (`looks::hull`): the scar bits both clients' shaders read, how
 * each kind of mark is drawn, how big a vehicle is against a tank, and a blast's soot.
 */
export const HULL = looks.hull as unknown as {
  scarBits: Record<'dent' | 'hole' | 'gouge' | 'soot' | 'hot' | 'crack' | 'blood', number>
  looks: Record<'hole' | 'scuff' | 'glance' | 'blast' | 'chip' | 'blood' | 'crack', ScarLook>
  hits: HullHit[]
  size: { per: number; bounds: [number, number] }
  soot: { within: number; strength: number; radius: number; edge: number; near: number; checks: [number, number, number, number][] }
}

/**
 * How big the soot of a blast of `radius` metres is (`HULL.looks.blast`'s calibre), when the face it soots is
 * `share` of the way in from the blast's edge (1 at the blast, 0 at its edge), on a vehicle of size 1; the
 * mark is drawn by the root of the vehicle's size besides (`looks::hull::soot`).
 */
export function sootCalibre(radius: number, share: number): number {
  return (radius / HULL.soot.radius) * (HULL.soot.edge + HULL.soot.near * share)
}

/** What a mark the server told of is seen as (`looks::hull::hit`). */
export interface HullHit {
  style: number
  /** How the round met the plate. */
  met: 'hole' | 'scuff' | 'glance'
  /** A shell through the plate, as against a bullet through a slit. */
  big: boolean
  /** A shell's or a cannon's round, as against a bullet's. */
  heavy: boolean
  /** The scar it leaves (`HULL.looks`). */
  look: 'hole' | 'scuff' | 'glance' | 'chip'
  /** How big that scar is, against an ordinary shell's (1). */
  calibre: number
  /** How hard the blow rocks the vehicle, 1 for a shell through it. */
  strength: number
  /** How hard it jolts the chase camera of someone aboard. */
  jolt: number
}

const HITS = new Map(HULL.hits.map((hit) => [hit.style, hit]))

/** What a mark of `style` (`HullMark.style`, `MARK_VITAL` or not) is seen as. */
export function hullHit(style: number): HullHit {
  const hit = HITS.get(style & 0x7f)
  if (!hit) throw new Error(`no hull mark of style ${style}`)
  return hit
}

/** How a car shows its crash damage (`looks::wear`). */
export const WEAR = looks.wear

/** The ground as it is heard (`looks::ground`): how deep water is waded, how high a floor is, metres, and the cases `groundOf` and `surfaceWetness` are held to. */
export const UNDERFOOT = looks.underfoot

/** One layer of a sound made without a recording (`looks::sounds`): a burst of noise through a filter, or a ping of a tone, sweeping from `from` to `to` Hz and dying away over `length` seconds, starting `delay` seconds in, sounded `count` times `every` seconds apart. Each range is drawn evenly between its two ends. */
export interface SoundLayer {
  burst?: BiquadFilterType
  ping?: OscillatorType
  from: readonly [number, number]
  to: number
  length: readonly [number, number]
  level: readonly [number, number]
  delay: readonly [number, number]
  count: number
  every: number
}

/** A sound made without a recording: how long a voice is held for it, seconds, and its layers. */
export interface Recipe {
  seconds: number
  layers: readonly SoundLayer[]
}

export type RecipeName = keyof typeof looks.sounds

/** The sounds made without a recording, by name, each at its loudest. */
export const RECIPES = looks.sounds as unknown as Record<RecipeName, Recipe>

/** How a vehicle kind is heard (`looks::engines`): the filter on the noise its blades or tracks chop, and its engine. */
export interface KindSound {
  kind: number
  chop: { type: BiquadFilterType; hz: number }
  engine: Engine
}

/** How a kind's engine is heard, revved by `client_core::audible`. */
export type Engine = { name: 'none' } | Motor

/**
 * An engine: how its revs follow the throttle and the wheels (`name`), and how it sounds (`synth`).
 * - `gears`: pistons through an automatic gearbox, `shifts` being where each gear starts as a fraction of `top`.
 * - `cvt`: a belt drive (snowmobile, sled): the revs leap to where it pulls and hold there as the speed builds.
 * - `electric`: a motor on one gear, its revs in step with the wheels and silent at a standstill.
 * - `marine`: a boat's engine or motor turning its propeller or waterjet: the throttle sets its revs, the
 *   speed through the water barely, so a hull rocking on the waves does not wobble its note.
 * - `rotary`: a plane's engine and propeller, the revs rising with the throttle and the airspeed.
 * - `rotor`: a helicopter's governed turbine, at nearly the same speed whatever the collective asks.
 * - `props`: a drone's four motors, working harder to climb and go.
 * - `flat`: flat out all the time (a loitering drone's two-stroke, a missile's motor).
 * - `ion`: an Ion's ion engines, idling while it hovers and rising with the throttle its pilot sets and its speed.
 */
export interface Motor {
  name: 'gears' | 'cvt' | 'electric' | 'marine' | 'rotary' | 'rotor' | 'props' | 'flat' | 'ion'
  synth: SynthSpec
  /** Revs at idle and at the redline, rpm. */
  idle: number
  redline: number
  /** Seconds the engine takes to rev from idle to the redline out of gear: a tank's heavy flywheel is slow, a two-stroke snaps. */
  spin: number
  /** Where each gear starts as a fraction of `top` (`gears` only; `[0]` for one). */
  shifts: readonly number[]
  /** Top speed, m/s. */
  top: number
  /** Loudness of the engine, 0..1. */
  level: number
  /** It runs on tracks, which clatter. */
  tracks: boolean
}

const SOUNDS = new Map((looks.engines as unknown as KindSound[]).map((sound) => [sound.kind, sound]))

/** How `kind` is heard; a kind with no row is heard as a jeep, as `kindView` draws it. */
export const soundOf = (kind: number): KindSound => SOUNDS.get(kind) ?? SOUNDS.get(KIND_JEEP)!
