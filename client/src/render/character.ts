import { Animator, Geometry, Group, Mesh, SkinnedMesh, loadTextures, mat4, parseGlb, type AnimationClip, type DetailLevel, type Material, type Node, type Texture, Matrix4, Quaternion, Vector3 } from '@ragnarok/engine'
import { FarCrowd, type FarFigure } from './far'
import { Canopy } from './canopy'
import { FIGURE, litMaterial } from './lit'
import { CAPSULE_HALF_HEIGHT, CAPSULE_RADIUS, GETUP_TICKS, ONE_ARM_RELOAD, PRONE_CENTRE, RUN_SPEED, SKI_BOOST_TOP, STAND_CENTRE, STEP_OUT_S, TICK_RATE, WALK_SPEED, ZOMBIE_RISE_TICKS } from '@/sim/consts'
import { ITEM_AK5, ITEM_AT_RIFLE, ITEM_BANDAGE, ITEM_BRICKS, ITEM_CARL_GUSTAF, ITEM_FLARE, ITEM_GRENADE, ITEM_REVOLVER, ITEM_SHOTGUN, ITEM_SNIPER, fillsHands, itemDef, type ItemDef } from '@/sim/items'
import { type Limb, poseLimb, splitLimbs } from './gibs'
import { colorFor } from '@/profile'
import { KIND_CIVILIAN, KIND_MEDIC, KIND_OFFICER, LIMB_ALL, LIMB_ARMS, LIMB_ARM_L, LIMB_ARM_R, LIMB_LEG_L, LIMB_LEG_R, PART_HEAD } from '@/net/codec'
import { buildBackpack } from './backpack'
import { buildParcel } from './parcel'
import { Headlamp } from './headlamp'
import { POLE_REACH, SOLE_DROP, buildPole, buildSki } from './skigear'
import { buildDisc } from './disc'
import { IMPACT_PHASE, TOP_PHASE, buildClub, swingLength, swingPhase } from './golfclub'
import { smoothstep } from '@/math'
import type { GunHandling } from '@/vehicleaudio'
import { ArmKick, Feet, Follow, Grip, Inertia, Sway, turnWorld, twoBone } from './ik'
import { assetUrl } from '@/assets'
import { RAGDOLL_POSE, RAGDOLL_SEGMENTS, carry, drive, easeUp, letGo, ragdollSegments, setWorld, worldRotation, type Carried } from './rigdoll'

/** The worn backpack's bottom: this high above the feet standing, this much lower crouched, and this far behind the body's middle. */
const PACK_Y = 0.85
const PACK_CROUCH_DROP = 0.3
const PACK_BACK = 0.2
/** Feet sit this far below the capsule centre. */
const FOOT_OFFSET = CAPSULE_HALF_HEIGHT + CAPSULE_RADIUS

export const MODEL_URL = assetUrl('models/player.glb')

/** A zombie's rags, whatever colour it had, the grey-green of its skin and the dirt its clothes and shoes are dulled with. */
const ZOMBIE_RAGS = 0x4a4636
const ZOMBIE_SKIN = 0x9db08a
const ZOMBIE_DIRT = 0xa89e8a

/**
 * What a person wears (`tools/character/people.py`, CHARACTER-LOOKS.md): a soldier's uniform and helmet,
 * with their colour round it, a civilian's own clothes, a police officer's cap and hi-vis vest or an
 * ambulance medic's vest, the vests painted over their shirts (`Material.vests`).
 */
export type Look = 'soldier' | 'civilian' | 'officer' | 'medic'
/** The model's bodies for each look: a person wears the one picked by their id, a man or a woman. */
const BODIES_OF: Record<Look, readonly string[]> = {
  soldier: ['body_soldier_man', 'body_soldier_woman'],
  officer: ['body_officer_man', 'body_officer_woman'],
  medic: ['body_medic_man', 'body_medic_woman'],
  civilian: ['body_civilian_tee', 'body_civilian_jacket', 'body_civilian_shirt', 'body_civilian_blouse', 'body_civilian_sport', 'body_civilian_jeans'],
}
/** The bodies that are women's: they wear a woman's skin. */
const WOMEN = new Set(['body_soldier_woman', 'body_officer_woman', 'body_medic_woman', 'body_civilian_blouse', 'body_civilian_sport', 'body_civilian_jeans'])
/** The skin tones, each a skin texture in the model for a man and a woman (`skin_<tone>_<sex>`). */
const TONES = ['light', 'medium', 'dark'] as const
/** The colours a civilian's top comes in, picked by id: muted, as people dress. */
const CIVILIAN_TOPS = [0x2f4a6d, 0x8c2f2f, 0xc29a3a, 0x5d6066, 0x3d5a3d, 0xb8a888, 0x2b2c30, 0x7a9cc0, 0x6b4a6e, 0xa0522d, 0xd8d4c8, 0x1f5f6b]

/** What a person of entity kind `kind` wears: a soldier's uniform unless they are a civilian, a police officer or a medic. */
export function lookOf(kind: number | undefined): Look {
  return kind === KIND_CIVILIAN ? 'civilian' : kind === KIND_OFFICER ? 'officer' : kind === KIND_MEDIC ? 'medic' : 'soldier'
}

/** One of `n` choices for person `id`, a different spread for each `salt`, so cut, colour and tone vary apart. */
function pick(id: number, salt: number, n: number): number {
  let h = Math.imul(id + 1, 0x9e3779b1) ^ Math.imul(salt + 1, 0x85ebca6b)
  h = Math.imul(h ^ (h >>> 15), 0x2c1b3c6d)
  h ^= h >>> 12
  return (h >>> 0) % n
}
/** How long a zombie's claw clip takes to play out, seconds: the wind-up the server flags, the blow and the recovery. */
const ZOMBIE_CLAW_TIME = 0.7
/** How long a zombie takes to climb out of its grave, seconds: the server's `ZOMBIE_RISE_TICKS`. */
const ZOMBIE_RISE_TIME = ZOMBIE_RISE_TICKS / TICK_RATE
/** The ground speed at which a zombie's shambling feet stop sliding, m/s: the library's shamble, measured by the build (`SPEED zombie_walk`). */
const ZOMBIE_WALK_SPEED = 1.02

type Direction = 'fwd' | 'back' | 'left' | 'right'
const DIRECTIONS: Direction[] = ['fwd', 'back', 'left', 'right']

/** How the arms hold what is in hand, or `free` with nothing in them: the arms hang and swing. */
type Stance = ItemDef['stance'] | 'free'

/** Clip name prefix per stance, and the weapon mesh each item shows. Mirrors build_character.py. */
const PREFIX: Record<Stance, string> = { rifle: '', pistol: 'pistol_', hold: 'hold_', shoulder: 'shoulder_', free: 'free_' }
/** A clip name's stance prefix, as `PREFIX` gives them. */
const STANCE_PREFIX = /^(pistol_|hold_|shoulder_|free_)/
const WEAPON_MESH: Record<number, string> = {
  [ITEM_AK5]: 'weapon_ak5',
  [ITEM_SNIPER]: 'weapon_sniper',
  [ITEM_REVOLVER]: 'weapon_revolver',
  [ITEM_SHOTGUN]: 'weapon_shotgun',
  [ITEM_GRENADE]: 'weapon_grenade',
  [ITEM_BANDAGE]: 'weapon_bandage',
  // The same: a pistol grip, so it borrows the revolver's.
  [ITEM_FLARE]: 'weapon_revolver',
  // A block in the hand, as a bandage roll is.
  [ITEM_BRICKS]: 'weapon_bandage',
  [ITEM_CARL_GUSTAF]: 'weapon_carl_gustaf',
  [ITEM_AT_RIFLE]: 'weapon_at_rifle',
}
/**
 * The mesh of the soldier's model that item `item` is drawn as in the hand, and the clip that holds
 * it still, or null for an item with nothing to show.
 */
export function weaponOf(item: number): { mesh: string; idle: string } | null {
  const mesh = WEAPON_MESH[item]
  return mesh ? { mesh, idle: PREFIX[itemDef(item)?.stance ?? 'free'] + 'idle' } : null
}

/**
 * Where the eye is behind each gun's sights when it is up at the eye, from its muzzle, metres, measured
 * on the guns in build_character.py: how far back along the bore, how far over it, and how far to the
 * gun's left (the Carl Gustaf's sight is on its left side). First person looks from here while aiming.
 */
const SIGHTS: Record<string, { back: number; up: number; left: number }> = {
  // Over the top of the red dot, a hand's breadth behind it: the sight is a solid tube.
  weapon_ak5: { back: 0.78, up: 0.125, left: 0 },
  weapon_sniper: { back: 1.02, up: 0.09, left: 0 },
  // Down the rib to the bead, high enough that the stock, dipping a little to the shoulder, stays under the eye.
  weapon_shotgun: { back: 0.85, up: 0.07, left: 0 },
  weapon_at_rifle: { back: 1.25, up: 0.09, left: 0 },
  // At arm's length.
  weapon_revolver: { back: 0.78, up: 0.03, left: 0 },
}
/**
 * How far a gun is brought up towards the eye while it is not aimed, seen from its own eyes on foot: held
 * low and ready in the bottom of the view rather than at the hip, out of it.
 */
const FIRST_PERSON_READY = 0.35
/**
 * A gun's muzzle bone is `muzzle_<name>` and its magazine `weapon_<name>_mag`, which the build makes
 * for the guns that have them, with a loose copy in the left hand for a reload (`mag_<name>`).
 */
const muzzleOf = (mesh: string) => `muzzle_${mesh.slice('weapon_'.length)}`
/** The upper body's overlay that holds the item up to the eye while aim is held, per stance (GUN-HANDLING.md). */
const AIM_CLIP: Record<Stance, string | null> = { rifle: 'aim', pistol: 'pistol_aim', hold: null, shoulder: 'shoulder_aim', free: null }
/** The upper body's overlay played through a reload, by progress, per gun. The Carl Gustaf is not reloaded. */
const RELOAD_CLIP: Record<number, string> = {
  [ITEM_AK5]: 'reload',
  [ITEM_SNIPER]: 'reload',
  [ITEM_AT_RIFLE]: 'reload',
  [ITEM_SHOTGUN]: 'reload_shell',
  [ITEM_REVOLVER]: 'pistol_reload',
}
/** Every overlay: laid over the clips of the legs, never one of the blend's own. */
const OVERLAYS = new Set(['aim', 'pistol_aim', 'shoulder_aim', 'reload', 'reload_shell', 'pistol_reload'])
/**
 * Phases of `reload` (the build's `MAG_*`): the magazine leaves the gun for the left hand, is let go
 * of, a new one is taken from the pouch, and it goes into the gun.
 */
export const MAG_OUT = 0.23
export const MAG_DROP = 0.335
export const MAG_NEW = 0.44
export const MAG_IN = 0.65
/**
 * What is heard through each reload clip, at its phases (the build's `MAG_*`, `RACK_*`, `SHELLS_IN`,
 * `PUMP_*` and `CYLINDER_*`).
 */
const RELOAD_SOUNDS: Record<string, [number, GunHandling][]> = {
  reload: [[MAG_OUT, 'mag_out'], [MAG_IN, 'mag_in'], [0.83, 'rack'], [0.86, 'release']],
  reload_shell: [[0.24, 'shell'], [0.4, 'shell'], [0.56, 'shell'], [0.72, 'shell'], [0.86, 'pump'], [0.91, 'release']],
  pistol_reload: [[0.18, 'cylinder_out'], [0.5, 'shell'], [0.6, 'shell'], [0.7, 'cylinder_in']],
}
/** How far a reload's progress as the server knows it may be from where it is drawn before it is put right. */
const RELOAD_SLIP = 0.15
/** How much of a reload's start and end its overlay fades in and out over, as the arms leave the legs' clips. */
const RELOAD_FADE = 0.06
/** How fast the gun comes up to the eye and goes back down, per second. */
const RAISE_RATE = 10
const LOWER_RATE = 7
/**
 * A shot's kick (GUN-HANDLING.md), cosmetic, as shots leave from the camera: the right hand is driven
 * `back` metres along the barrel and the muzzle tipped up `flip` radians about the hand, and the chest
 * rocks back `rock` radians, on a spring a little under critical (`KICK_HZ`, `KICK_DAMPING`): back in
 * about 30 ms, settled by about 150 ms. Held up to the eye a gun is braced, and kicks `BRACED` of that.
 */
interface Kick {
  back: number
  flip: number
  rock: number
}
const KICKS: Record<number, Kick> = {
  [ITEM_AK5]: { back: 0.02, flip: 0.04, rock: 0.025 },
  [ITEM_REVOLVER]: { back: 0.03, flip: 0.25, rock: 0.03 },
  [ITEM_SNIPER]: { back: 0.06, flip: 0.12, rock: 0.08 },
  [ITEM_SHOTGUN]: { back: 0.07, flip: 0.18, rock: 0.1 },
  [ITEM_AT_RIFLE]: { back: 0.08, flip: 0.1, rock: 0.12 },
  [ITEM_CARL_GUSTAF]: { back: 0.05, flip: 0.06, rock: 0.1 },
  [ITEM_FLARE]: { back: 0.02, flip: 0.15, rock: 0.02 },
}
const KICK_OTHER: Kick = { back: 0.02, flip: 0.05, rock: 0.03 }
const KICK_HZ = 6
const KICK_DAMPING = 0.55
const BRACED = 0.6
/** The spring's speed a shot sets it going at, per unit of kick: it then peaks at about 1. */
const KICK_START = 2 * Math.PI * KICK_HZ * 1.95
/** Up at the eye, how much of the look's pitch the spine and chest take: all of it, the neck none, so the barrel follows the look. */
const RAISED_SPINE = 0.3
const RAISED_CHEST = 0.7
/** The bone each limb hangs from, in `LIMB_*` bit order. */
const LIMB_BONES = ['upper_arm_L', 'upper_arm_R', 'thigh_L', 'thigh_R']
/**
 * The bones of the body's ends (the build's `people.STUMP_CUTS`), in `LIMB_*` bit order and then
 * the neck's: each rests shrunk to nothing, and is grown to its size once what it closes is gone. A
 * limb's stands on its upper arm or thigh where the limb is cut through: how far down the bone it
 * stands is how much of it the stump keeps.
 */
const STUMP_ENDS = ['stump_upper_arm_L', 'stump_upper_arm_R', 'stump_thigh_L', 'stump_thigh_R', 'stump_chest']
/** The bones of each limb an ape's hand pulls on (`Character.pull`), by its `LIMB_*`: the root, the middle and the end that goes to the hand. */
const PULLED: Readonly<Record<number, readonly [string, string, string]>> = {
  [LIMB_ARM_L]: ['upper_arm_L', 'forearm_L', 'hand_L'],
  [LIMB_ARM_R]: ['upper_arm_R', 'forearm_R', 'hand_R'],
  [LIMB_LEG_L]: ['thigh_L', 'shin_L', 'foot_L'],
  [LIMB_LEG_R]: ['thigh_R', 'shin_R', 'foot_R'],
}
/** How far the hand that holds the head may be from the middle of it before the head is pulled after it, metres. */
const HEAD_SLACK = 0.12
/** The most a pulled limb is stretched, times its length: past it the hand has it no longer, or it has come off. */
const STRETCH_MAX = 4
/** The longest a pulled neck is stretched to, metres: a head comes off `APE_TEAR` from where the hands took hold. */
const NECK_MAX = 0.6

/** The `LIMB_*` bit a gib (`limbOf`'s key) belongs to; 0 for the head and the torso. */
function limbBit(key: string): number {
  const side = key.endsWith('_L') ? 0 : key.endsWith('_R') ? 1 : -1
  if (side < 0) return 0
  // A limb comes off at the elbow or the knee: the upper arm and the thigh stay on as its stump.
  if (key.startsWith('forearm')) return 1 << side
  if (key.startsWith('shin')) return 1 << (2 + side)
  return 0
}

/** The bone on the right hand that each stance lays the left hand on (the build's `GRIPS`): what the left hand is held to. */
const GRIP_BONE: Record<Stance, string | null> = { rifle: 'grip', pistol: 'grip_pistol', hold: 'grip_hold', shoulder: 'grip_shoulder', free: null }
/** The bones the clips' pose is smoothed over when it jumps (`Inertia`): the body, not the fingers. */
const INERTIA_BONES = [
  'hips',
  'pelvis',
  'spine',
  'chest',
  'neck',
  'head',
  ...['L', 'R'].flatMap((side) => ['clavicle', 'upper_arm', 'forearm', 'hand', 'thigh', 'shin', 'foot'].map((bone) => `${bone}_${side}`)),
]
/**
 * Within this far of the camera, metres (`animationFocus`, a scope's zoom counting as near), a character
 * gets the runtime layer (ik.ts): feet on the ground, the left hand on the gun, the jumps smoothed out.
 * Further off nobody sees it.
 */
const LAYER_RANGE = 40
/** How long the body takes to follow the look, half the way, seconds: a moment's weight behind the aim. */
const AIM_LAG = 0.05

/**
 * Clips baked by `tools/character/build_character.py`, with the ground speed (m/s) at which their
 * feet stop sliding. Every stance has the same set under its own prefix. The speeds follow from each
 * clip's stride and length: `walk_fwd` (a jog), `run_fwd` (a sprint) and `crouch_fwd` are the
 * animation library's, and the build measures the others (`SPEED ...`) by how far a foot goes from
 * coming down to lifting. A sidestep is short, so going fast to the side the legs turn and step
 * forward instead (`legTurn`).
 */
const SPEED_OF: Record<string, number> = {
  walk_fwd: 5.18,
  walk_back: 3.55,
  walk_left: 1.93,
  walk_right: 1.93,
  run_fwd: 7.98,
  run_back: 6.06,
  run_left: 3.74,
  run_right: 3.74,
  // Ground covered by one cycle of the arms, not by the feet: a ski just slides.
  ski_stride: 4.2,
  ski_pole: 9,
  ski_climb: 1.5,
  ski_stride_hard: 3.4,
  ski_pole_hard: 7,
  armed_skate: 3,
  armed_climb: 1.5,
  // A deep sneak, played about three times over at crouching speed (2 m/s). The crouch's own steps
  // back and to the side are shuffles of 0.15 m (the build measures 0.57 and 0.51 m/s): played slower
  // than their feet, which slide, rather than thirteen steps a second.
  crouch_fwd: 0.7,
  crouch_back: 1.71,
  crouch_left: 1.49,
  crouch_right: 1.49,
  // The knees push off about 0.4 m/s worth (the build script prints it), but lying flat the slide
  // hardly shows and a crawl cycling that fast looks frantic: this keeps a steady pull at prone speed.
  crawl_fwd: 0.7,
  crawl_back: 0.7,
  crawl_left: 0.7,
  crawl_right: 0.7,
}
const LOCOMOTION = Object.keys(SPEED_OF)
/** Where in a walk or run cycle each foot comes down (`gait` in `build_character.py` lifts a foot while its cos is positive). */
const FOOTFALLS = [0.25, 0.75] as const
/** Whether a cycle going from `before` to `after` (0..1, wrapping) passed `at`. */
const crossed = (before: number, after: number, at: number) => (after >= before ? before < at && at <= after : before < at || at <= after)

/*
 * Clip names are put together from a stance's prefix, a gait and a direction. A soldier asks for some
 * thirty of them every frame, so each is made once and looked up after: no string is built in a frame.
 */

/** Each direction's stepping clips, before the stance's prefix. */
const STEPS: Record<Direction, { walk: string; run: string; crouch: string; crawl: string }> = {
  fwd: { walk: 'walk_fwd', run: 'run_fwd', crouch: 'crouch_fwd', crawl: 'crawl_fwd' },
  back: { walk: 'walk_back', run: 'run_back', crouch: 'crouch_back', crawl: 'crawl_back' },
  left: { walk: 'walk_left', run: 'run_left', crouch: 'crouch_left', crawl: 'crawl_left' },
  right: { walk: 'walk_right', run: 'run_right', crouch: 'crouch_right', crawl: 'crawl_right' },
}
/** Every stance's stepping clips: the clip's name, and the name before the prefix that `SPEED_OF` knows it by. */
const STRIDES: { name: string; base: string }[] = Object.values(PREFIX).flatMap((prefix) => LOCOMOTION.map((base) => ({ name: prefix + base, base })))
/** Each stance's name for a clip, by the name before the prefix. */
const CLIP_OF: Record<Stance, Map<string, string>> = { rifle: new Map(), pistol: new Map(), hold: new Map(), shoulder: new Map(), free: new Map() }
/** A clip's name with the stance's prefix taken off. */
const BASE_OF = new Map<string, string>()

/** `name` without its stance's prefix: the clip every stance has its own of. */
function baseOf(name: string): string {
  let base = BASE_OF.get(name)
  if (base === undefined) BASE_OF.set(name, (base = name.replace(STANCE_PREFIX, '')))
  return base
}

/** Speed the arms go from the diagonal stride to double poling, m/s. */
const SKI_POLE_FROM = 5.5
/** Slowing that begins to look like a snowplow, and that is one, m/s². */
const SKI_PLOW_FROM = 1.2
/** Rise over run from which it is a herringbone, how far each ski turns out, radians, and the speed its steps never pace slower than, m/s. */
const HERRING_RISE = 0.16
const HERRING_SPLAY = 0.52
const HERRING_PACE = 1.1
/** The speed the arms' tempo never drops under when poling hard, m/s. */
const HARD_PACE = 6
const SKI_PLOW_FULL = 2.4
const SKI_SENSE_RATE = 5
/** How far a pole's tip trails behind the hand, radians. */
const POLE_TILT = 0.32
/** How much further back they go in a tuck, and how far they splay out from the body, radians. */
const POLE_TUCK = 1.05
const POLE_SPLAY = 0.1
/** How far a pole swings back at the end of its push, radians, its tip off the snow. */
const POLE_BACK = 1.5
/** How far the headlamp's beam is dipped below where the face looks: a rise over a run of 1. */
const LAMP_DIP = 0.12
const SKI_TILT = new Quaternion()
const SKI_V = new Quaternion()
const SKI_SPLAY = new Quaternion()
/** How far through its stroke a pole is off the snow, 0 being on it, from the plant with the hand forward: held there through the push, then back and round to the next plant. */
const poleLift = (stroke: number) => {
  const q = stroke % 1
  return smoothstep(0.36, 0.56, q) * (1 - smoothstep(0.56, 1, q))
}

/** Below this ground speed the character just stands; `FULL_STEP` is where the walk is fully in. */
const STILL_SPEED = 0.3
/** Swimming: the speed under which it treads water (or hangs under it) and from which it strokes in full, m/s. */
const SWIM_STILL = 0.3
const SWIM_FULL = 1.2
/** Water covered by one stroke of `swim_fwd` (the animation library's front crawl, `STROKE swim_fwd` from the build) and `dive_fwd`, metres, and the slowest the strokes go, m/s. */
const SWIM_STROKE = 2.8
const SWIM_PACE = 0.6
/** The steepest a diver's body tips towards where it swims, radians, and how fast it gets there, per second. */
const DIVE_TILT_MAX = 1.1
const DIVE_TILT_RATE = 4
const FULL_STEP = 1.4
/** How quickly blend weights chase their targets, per second. */
const BLEND_RATE = 12
const AIR_RATE = 10
const CROUCH_RATE = 10
/** Getting down onto the belly and back up is slower than a crouch, so it reads as a movement. */
const LIE_RATE = 5
/**
 * How far back the model is drawn lying down, metres: the crawl clips lie face down from the feet at the
 * model's origin, with the hips 0.901 m ahead of them (`crawl_idle`). Moved back by this, the
 * hips are over the capsule's centre and the head at the front, where the lying hurtbox and the eye
 * (`PRONE_EYE_AHEAD`) have them.
 */
const LIE_BACK = 0.901
const SLIDE_RATE = 14
/** Torso lean for aiming: how much of the camera pitch the chest and spine take. */
const AIM_CHEST = 0.4
const AIM_SPINE = 0.2
/** And the neck, so the head looks where it aims. */
const AIM_NECK = 0.3
/** Falling faster than this with the chute shut, m/s, or for longer than `FREEFALL_AFTER` seconds, is a freefall rather than a jump. */
const FREEFALL_VY = 9
const FREEFALL_AFTER = 0.9
const FALL_RATE = 4
/**
 * Standing still, the legs stay put while the look turns, and the waist and chest take the difference
 * (`TWIST_SPINE` of it the waist, the rest the chest, so the gun points where the player looks). Past
 * `TWIST_LIMIT` radians the feet step round until the body has caught up to within `TWIST_SETTLED`.
 */
const TWIST_LIMIT = 1.0
const TWIST_SETTLED = 0.08
const TWIST_SPINE = 0.4
/**
 * Going fast to the side, the legs turn to where they go and step in the forward clips, the waist and
 * chest twisting back to the look: a sidestep covers half a metre a step, so at walking speed it would
 * take seven a second. They turn all the way, up to a quarter turn, as a blend of a sidestep and a
 * forward stride four times its length slides whatever pace it goes at. They come round from
 * `LEG_TURN_FROM` m/s to all of it at `LEG_TURN_FULL` m/s, so an aimed rifle's strafe (2.4 m/s) is
 * still a sidestep.
 */
const LEG_TURN_MAX = Math.PI / 2
const LEG_TURN_FROM = 2.6
const LEG_TURN_FULL = 3.4
/** Going this far back from the look, radians, the legs turn instead to backpedal straight along it, all the way by the second. */
const BACKPEDAL_FROM = 1.75
const BACKPEDAL_FULL = 2.2

/** How far the legs turn to the right of the look, radians, going `forward` and `right` of it (m/s). */
export function legTurn(forward: number, right: number): number {
  const speed = Math.hypot(forward, right)
  if (speed < 1e-3) return 0
  const way = Math.atan2(right, forward)
  const clamp = (angle: number) => Math.max(-LEG_TURN_MAX, Math.min(LEG_TURN_MAX, angle))
  // Facing towards it, or with their back to it.
  const ahead = clamp(way)
  const back = clamp(wrap(way - Math.PI))
  return (ahead + (back - ahead) * smoothstep(BACKPEDAL_FROM, BACKPEDAL_FULL, Math.abs(way))) * smoothstep(LEG_TURN_FROM, LEG_TURN_FULL, speed)
}
/** How far a skier's body takes the gun off the way the skis go, rad; past it the legs turn too. */
const SKI_TWIST = 1.2
const TURN_RATE = 9
/** Turning on the spot steps the feet as walking this fast would, m/s per rad/s of turn. */
const STEP_PER_TURN = 0.35
/** Idle glances: how far the head turns and nods, rad, and how long one holds and the gaps between, s. */
const GLANCE_YAW = 0.7
const GLANCE_PITCH = 0.2
const GLANCE_HOLD = [0.8, 2.2] as const
const GLANCE_GAP = [2.5, 7] as const
/** Settling the weight onto one leg and then the other, rad of hip roll, every few seconds. */
const SHIFT_ROLL = 0.05
const SHIFT_GAP = [3, 8] as const
/** Seconds stood still before glancing and shifting starts. */
const SETTLE_TIME = 1.5
/** Breathing hard after a run: how fast it comes on and goes, per second, and how deep, rad of chest. */
const EXERT_UP = 0.35
const EXERT_DOWN = 0.07
const BREATH_DEEP = 0.07
/** Leaning into a turn (rad per rad/s × m/s) and into a change of speed (rad per m/s²), at most `LEAN_MAX`. */
const TURN_LEAN = 0.025
const SPEED_LEAN = 0.02
const LEAN_MAX = 0.22
const LEAN_RATE = 6
/** A landing on the move sinks into a crouch this much per m/s of fall, at most `LAND_MAX`. */
const LAND_DIP = 0.07
const LAND_MAX = 0.85
/**
 * Standing, a landing plays `jump_land` (the animation library's: it squats under the fall and stands
 * up again) once it lands faster than `LAND_FROM` m/s, in full from `LAND_FULL`. It fades out over the
 * last `LAND_FADE` of the clip.
 */
const LAND_FROM = 3
const LAND_FULL = 7
const LAND_FADE = 0.45
/** Hit reactions: the springs' stiffness and damping, and how hard a hit kicks, rad/s (`KICK_MIN` plus this per point lost). */
const SPRING_K = 260
const SPRING_C = 16
const KICK_PER_POINT = 0.22
const KICK_MIN = 3
const KICK_MAX = 14
/**
 * Height of the head's middle above the model's origin in the `sit` clip, as the build script prints
 * it (`HEAD sit`, the head's middle). A seated player
 * is placed so their head lands on the seat's head point.
 */
export const SIT_HEAD = 1.162
/** Where in the climb out of a car (`car_out`, 0..1) the body moves from over the seat to over the door's spot: between these. */
const STEP_ACROSS = [0.1, 0.8] as const

/** Someone getting in or out of a seat by its door (DOORS.md): how far through it (`Seated.step`), which way it opens (-1 left), and where they stand once out, in the world. */
export interface DoorStep {
  step: number
  side: number
  spot: Vector3
}
/** How far behind the model's origin the head is in the `sit` clip, metres: the seat's head point is moved forward by it. */
const SIT_HEAD_BACK = 0.008
/** Height of the head's middle above the model's origin standing (`HEAD idle` from the build). */
const STAND_HEAD = 1.544
/** How far a seated body turns at the waist and chest towards where it aims, either way, radians. */
const SIT_TWIST = 1.7
/** Of that turn, the share the spine takes; the chest takes the rest. */
const SIT_SPINE = 0.4

export interface CharacterAsset {
  scene: Node
  clips: Map<string, AnimationClip>
  /** The skins people wear, by name (`skin_<tone>_<sex>`); empty where images cannot be decoded (the specs). */
  skins: Map<string, Texture>
  /** Every texture the model's materials are drawn by, to free with it. */
  textures: Texture[]
}

/**
 * Parses a GLB of the player. Materials become flat lit ones to match the rest of the scene, each still
 * drawn by its texture (the atlas, a skin). The skins are kept by name and their holder (`skins`, a mesh
 * of nothing) taken out.
 */
export async function parseCharacter(data: ArrayBuffer): Promise<CharacterAsset> {
  const gltf = parseGlb(data)
  const textures = typeof createImageBitmap === 'function' ? await loadTextures(gltf) : new Map<number, Texture>()
  const skins = new Map<string, Texture>()
  const holder = gltf.scene.getObjectByName('skins')
  holder?.traverse((node) => {
    if (node instanceof Mesh && node.material.map) skins.set(node.material.name, node.material.map)
  })
  holder?.removeFromParent()
  gltf.scene.traverse((node) => {
    if (!(node instanceof Mesh)) return
    node.material = litMaterial({ vertexColors: true, name: node.material.name, map: node.material.map, vests: true, ...FIGURE })
    node.castShadow = true
  })
  return { scene: gltf.scene, clips: new Map(gltf.clips.map((clip) => [clip.name, clip])), skins, textures: [...textures.values()] }
}

export async function loadCharacter(url = MODEL_URL): Promise<CharacterAsset> {
  const response = await fetch(url)
  if (!response.ok) throw new Error(`could not load ${url}: ${response.status}`)
  return parseCharacter(await response.arrayBuffer())
}

/**
 * Where every character in the scene lives: the shared model and its materials. A `Character` is one
 * skinned clone of it.
 */
export class Crowd {
  readonly root = new Group()
  asset: CharacterAsset | null = null
  /** Outfit materials of live characters, so `dispose` can free them. */
  readonly outfits = new Set<Material>()
  /** Each skinned mesh's limbs, cut once, for gibs. */
  readonly limbs = new Map<Geometry, Limb[]>()
  /** The terrain's height under (x, z), which the feet are stood on; null where it is not known. */
  groundAt: ((x: number, z: number) => number) | null = null
  /** The soldiers past the runtime layer's range, drawn together (far.ts); null until the model has come. */
  far: FarCrowd | null = null
  private count = 0

  async load(url = MODEL_URL) {
    this.use(await loadCharacter(url))
  }

  /**
   * Takes the model every character is a clone of. Its bodies' coarser copies (`body_<name>_lod<n>`) are
   * taken out of it, so no clone carries them, and drawn by the far crowd further off (`COARSER`).
   */
  use(asset: CharacterAsset) {
    this.asset = asset
    const coarse = new Map<string, Node>()
    asset.scene.traverse((node) => {
      if (/_lod\d$/.test(node.name) && !coarse.has(node.name)) coarse.set(node.name, node)
    })
    for (const node of coarse.values()) node.removeFromParent()
    this.far = new FarCrowd(asset.scene)
    coarsen(this.far, asset.scene, coarse)
    this.root.add(this.far.root)
  }

  /** Draws this frame's far soldiers. Call once a frame, after every character has been updated. */
  flush() {
    this.far?.flush()
  }

  /** How many characters are being drawn. */
  get size() {
    return this.count
  }

  /** @internal */
  adjust(by: number) {
    this.count += by
  }

  dispose() {
    this.far?.dispose()
    this.far = null
    for (const material of this.outfits) material.dispose()
    this.outfits.clear()
    for (const limbs of this.limbs.values()) for (const limb of limbs) limb.geometry.dispose()
    this.limbs.clear()
    this.asset?.scene.traverse((node) => {
      if (!(node instanceof Mesh)) return
      node.geometry.dispose()
      node.material.dispose()
    })
    for (const texture of this.asset?.textures ?? []) texture.dispose()
    this.root.removeFromParent()
  }
}

/**
 * Where the far crowd draws a body's coarser copies from (`_lod1`, `_lod2`, people.py's `LODS`), metres
 * from the camera, each faded in by a dither over `fade` metres. Nearer than `LAYER_RANGE` a person is
 * never in the far crowd, so the full body shows to there and a little beyond.
 */
const COARSER: readonly { from: number; fade: number }[] = [
  { from: 60, fade: 6 },
  { from: 120, fade: 10 },
]
/**
 * The far crowd's shadows are cast by the copy that is drawn: a coarser copy's shadow falls on the
 * finer body drawn over it in patches, lit where its shape lies inside the skin and dark where outside.
 */
const SHADOW_AS_DRAWN = 0

/** A triangle with no area: what a coarser copy draws of a mesh it has none of (a material decimated away). */
const NOTHING = new Geometry({ positions: new Float32Array(9), joints: new Uint8Array(12), weights: new Float32Array([1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0]), indices: new Uint32Array([0, 1, 2]) })

/**
 * Has `far` draw each of the model's body meshes by its coarser copies further off: the copy's mesh of
 * the same material (outfit, gear or skin), from the nodes `coarse` took out of the model.
 */
function coarsen(far: FarCrowd, model: Node, coarse: Map<string, Node>) {
  far.meshesOf(model).forEach((mesh, index) => {
    const body = mesh.name.startsWith('body_') ? mesh.name : mesh.parent?.name ?? ''
    const levels: DetailLevel[] = []
    COARSER.forEach(({ from, fade }, i) => {
      const copy = coarse.get(`${body}_lod${i + 1}`)
      if (!copy) return
      let geometry: Geometry = NOTHING
      copy.traverse((node) => {
        if (node instanceof SkinnedMesh && node.material.name === mesh.material.name) geometry = node.geometry
      })
      levels.push({ geometry, from, fade })
    })
    if (levels.length === COARSER.length) far.setLevels(index, levels, SHADOW_AS_DRAWN)
  })
}

/** A small seeded random source, so each soldier glances and shifts on its own time. */
function seeded(seed: number) {
  let a = (seed * 2654435761) >>> 0 || 1
  return () => {
    a = (a + 0x6d2b79f5) >>> 0
    let t = a
    t = Math.imul(t ^ (t >>> 15), t | 1)
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61)
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296
  }
}

const wrap = (angle: number) => Math.atan2(Math.sin(angle), Math.cos(angle))

/** A damped spring about zero, kicked by hits. */
class Spring {
  x = 0
  v = 0
  step(dt: number) {
    // Small steps keep a stiff spring stable at a low frame rate.
    const n = Math.max(1, Math.ceil(dt * 120))
    const h = dt / n
    for (let i = 0; i < n; i++) {
      this.v += (-SPRING_K * this.x - SPRING_C * this.v) * h
      this.x += this.v * h
    }
  }
  reset() {
    this.x = 0
    this.v = 0
  }
}

/** The springs a hit kicks: a bone and axis, or the whole body's tilt. */
const SPRINGS = ['headX', 'headY', 'chestX', 'chestY', 'chestZ', 'armL', 'armR', 'legL', 'legR', 'tiltX', 'tiltZ'] as const
type SpringName = (typeof SPRINGS)[number]

const chase = (value: number, target: number, rate: number, dt: number) => value + (target - value) * (1 - Math.exp(-rate * dt))

/** Below this a clip with nothing asking for it has faded out, and is let go of (`Character.playing`). */
const FADED = 1e-6

/** The weight each clip is on its way to, by name. A clip given one joins `playing`, the clips that count. */
class Targets extends Map<string, number> {
  constructor(private readonly playing: Set<string>) {
    super()
  }

  override set(name: string, weight: number): this {
    if (weight !== 0) this.playing.add(name)
    return super.set(name, weight)
  }
}

const AXIS_X = new Vector3(1, 0, 0)
const AXIS_Y = new Vector3(0, 1, 0)
/**
 * Where a disc lies in the right hand bone's frame, and how it is turned there (radians about the
 * bone's X, Y and Z): gripped by its rim, its middle out along the fingers (the bone's +Y), and flat
 * across the palm, as `disc_throw` in `tools/character/build_character.py` keeps the hand level.
 */
const DISC_IN_HAND: [number, number, number] = [0, 0.13, 0]
const DISC_TURNED: [number, number, number] = [Math.PI / 2, 0, 0]
const AXIS_Z = new Vector3(0, 0, 1)
/**
 * The bones a wound can be pinned to, each with the bone at its far end: the segment between them is
 * the bone's length. The head has none; its segment runs `HEAD_LENGTH` along itself.
 */
const WOUND_BONES: [string, string | null][] = [
  ['hips', 'spine'],
  ['spine', 'chest'],
  ['chest', 'neck'],
  ['neck', 'head'],
  ['head', null],
  ...(['L', 'R'] as const).flatMap((side): [string, string][] => [
    [`upper_arm_${side}`, `forearm_${side}`],
    [`forearm_${side}`, `hand_${side}`],
    [`thigh_${side}`, `shin_${side}`],
    [`shin_${side}`, `foot_${side}`],
  ]),
]
/** How far the head runs along its bone, metres: from its joint at the base of the skull to the crown. */
const HEAD_LENGTH = 0.15

/** Seconds getting up takes. */
const GETUP_TIME = GETUP_TICKS / TICK_RATE

/** How far `p` is from the segment `a`–`b`. */
function toSegment(p: Vector3, a: Vector3, b: Vector3): number {
  const ab = SCRATCH.axis.subVectors(b, a)
  const t = Math.min(1, Math.max(0, SCRATCH.forward.subVectors(p, a).dot(ab) / Math.max(ab.lengthSq(), 1e-6)))
  return a.clone().addScaledVector(ab, t).distanceTo(p)
}

const SCRATCH = {
  at: new Vector3(),
  out: new Vector3(),
  one: new Vector3(1, 1, 1),
  size: new Vector3(),
  matrix: new Matrix4(),
  q: new Quaternion(),
  parent: new Quaternion(),
  axis: new Vector3(),
  forward: new Vector3(),
  foot: new Vector3(),
  turn: new Quaternion(),
}

/** What `Character.pull` works with: the joints of a limb in the world, which way it bends, and the turns that take it to the hand. */
const PULL = { a: new Vector3(), b: new Vector3(), c: new Vector3(), bend: new Vector3(), rootTurn: new Quaternion(), midTurn: new Quaternion() }

/**
 * Where the camera is, for how often characters are posed: within `radius` metres every frame, within
 * twice it every second frame, and further every fourth. `zoom` divides the distance, so a scope's
 * narrow view counts as near. The game sets it each frame.
 */
export const animationFocus = { x: 0, y: 0, z: 0, radius: Infinity, zoom: 1, frame: 0 }

/**
 * One player: a skinned clone of the model, placed at its capsule centre and animated from where it
 * is moving relative to where it faces, so strafing and backpedalling play their own clips.
 */
/** How long a hit whitens a character, seconds. */
const HIT_FLASH = 0.14

export class Character implements FarFigure {
  /** The capsule centre, as last placed. */
  readonly position = new Vector3()
  private readonly object: Node
  private readonly animator: Animator
  private readonly actions: Animator['actions']
  private readonly weights = new Map<string, number>()
  /** The weight each clip is pulled towards this frame; kept from frame to frame, and zeroed at the start of each. */
  /**
   * The clips that count: every one with a weight, or with a target a weight is on its way to. A soldier
   * has well over a hundred clips and a handful of them here, and the blend goes through these alone.
   * A clip outside it has no weight, no target, and an action switched off.
   */
  private readonly playing = new Set<string>()
  private readonly targets = new Targets(this.playing)
  /**
   * Its own materials: `outfit` tinted per look (a soldier's patches, a civilian's top), `kit` (the `gear` material) in its
   * final colours (white, but dulled on a zombie) and `skin` tinted with a skin tone.
   */
  private readonly outfit: Material
  private readonly kit: Material
  private readonly skin: Material
  /** The model's bodies by name, one shown for the look worn. */
  private readonly bodies = new Map<string, Node>()
  /** Where each body hangs in the model. Only the one worn is left there: the rest are out of the scene, so a crowd does not place a dozen bodies a soldier that nobody sees. */
  private readonly bodyParents = new Map<Node, Node>()
  /** What it wears, and the player's colour, which a soldier shows on their patches. */
  private worn: Look = 'soldier'
  private color: number
  private readonly chest: Node | null
  private readonly spine: Node | null
  private readonly hips: Node | null
  /** The pelvis, between the hips and the spine, and its turn and the hips' together at rest. */
  private readonly pelvis: Node | null
  private readonly restTrunk = new Quaternion()
  /** How far the overlays are in, 0 to 1: the aim and a reload together. */
  private overlaid = 0
  private readonly neck: Node | null
  /** Forearms and shins, in `LIMB_*` bit order: what a lost limb takes, and what hit reactions bend. */
  private readonly lowerLimbs: (Node | null)[]
  /** `STUMP_ENDS` as found in the model, and where each rests on the bone it rides. */
  private readonly stumpEnds: (Node | null)[]
  private readonly endsAt: Vector3[]
  /** How much of its upper arm or thigh each lost limb keeps, 0 to 1, in `LIMB_*` bit order. */
  private readonly stubs: number[]
  /** `WOUND_BONES` as found in the model. */
  private readonly woundBones: [Node, Node | null][]
  /** Each gun's muzzle bone, by item id. */
  private readonly muzzleBones = new Map<number, Node>()
  /** Each weapon's mesh, by item id; only the one in hand is shown. */
  private readonly weapons = new Map<number, Node>()
  /** Each gun's magazine in it, and its loose copy in the left hand through a reload, by item id. */
  private readonly mags = new Map<number, { inGun: Node; loose: Node | null }>()
  /** Aim held, and how far the item is up at the eye, 0 to 1. */
  private aimHeld = false
  private raised = 0
  /** How far the gun is up while it is not aimed: `FIRST_PERSON_READY` seen from its own eyes, else 0. */
  private ready = 0
  /** How far through a reload, 0 to 1, or null when not reloading; and how much its overlay counts. */
  private reloading: number | null = null
  private reloadShown = 0
  /** The sounds of the gun being worked that have come due since they were last asked for. */
  private readonly handlings: GunHandling[] = []
  /** The kick's spring: where it is (1 about its peak) and how fast it goes, and the last shot's kick. */
  private kick = 0
  private kickSpeed = 0
  private kicked: Kick = KICK_OTHER
  private readonly armKick: ArmKick
  private stance: Stance = 'rifle'
  private item = ITEM_AK5
  /** Walk/run cycle position, 0..1, shared by every locomotion clip so blends stay in step. */
  private phase = 0
  private idleTime = 0
  /** How far through getting in or out by a door it is drawn, 0..1 (`DoorStep`), and 0 for anyone sitting still. */
  private stepShown = 0
  private air = 0
  private crouch = 0
  /** How far lying down, 0 standing to 1 prone. */
  private lie = 0
  private slide = 0
  private down = false
  private shown = true
  /** False until the first `update` puts it somewhere, so it does not flash at the origin. */
  private placed = false
  /** Time not yet posed, on frames skipped for distance (`animationFocus`), and which frames this one skips. */
  private unposed = 0
  private readonly stagger: number
  /** Where the model stood against `position` when last posed, to carry it along on the frames between. */
  private readonly posedOffset = new Vector3()
  private pitch = 0
  /** Seconds of hit flash left, which whitens the outfit. */
  private flashLeft = 0
  /** Blown to pieces: the body is gone, only gibs remain. */
  private gibbed = false
  private readonly head: Node | null
  private headless = false
  /**
   * The camera is in its head (its own player looks in first person). Sitting, the head is not drawn and
   * the rest is; on foot only the forearms, the hands and what they hold are (`ARMS_ONLY`), and the whole
   * body still casts its shadow.
   */
  eyesInside = false
  /** Every skinned mesh of the model, worn or not, and whether they were last told to show only the arms. */
  private readonly skinned: SkinnedMesh[] = []
  private armsOnly = false
  /** The bone each limb hangs from, in `LIMB_*` bit order: left arm, right arm, left leg, right leg. */
  private readonly limbBones: (Node | null)[]
  /** The right hand, which holds the gun: kept its size when the right arm is gone. */
  private readonly gunHand: Node | null
  /** The limbs it has lost (`LIMB_*`), and whether it has been told yet. */
  private lostLimbs = 0
  private limbsKnown = false
  /** Knocked down: the ragdoll's parts drive these bones, each at its offset from the part it rides on. */
  private ragdoll: Carried | null = null
  /** Getting up after a knockdown: the clip, how long it has played, and where each ragdoll bone was. */
  private rising: { clip: string; time: number; from: Matrix4[] } | null = null
  /** Bones by name. */
  private readonly bones = new Map<string, Node>()
  /** Dead and lying still: its ragdoll is gone and the bones keep the pose it left them in, until it respawns. */
  private still = false
  /** The killing blow's throw, for its ragdoll to take (`takeThrow`): how fast, m/s, and how much faster the head goes. */
  private thrown: { velocity: [number, number, number]; head: [number, number, number] } | null = null
  private readonly canopy: Canopy
  /** The backpack on its back (BACKPACK.md), made the first time it carries it. */
  private backpack: Group | null = null
  private carrying = false
  /** A delivery's parcel on its back (DELIVERY.md), made the first time it carries one. */
  private bag: Group | null = null
  private bagging = false
  /** The lamp on its head, made the first time it is lit. */
  private headlamp: Headlamp | null = null
  private lampOn = false
  /** The head bone's turn from the model's, unanimated: undoing it lays the lamp along the face. */
  private readonly headRest = new Quaternion()
  private readonly beam = { at: new Vector3(), direction: new Vector3() }
  /** Its skis and poles, made the first time it wears them. */
  private gear: { skis: [Group, Group]; poles: [Group, Group] } | null = null
  /** The golf club in its right hand, made when it first holds one, and which club that is. */
  private club: Group | null = null
  private clubItem = 0
  /** The disc golf disc in its right hand, likewise; it is out of the hand from the throw's release until the throw is over. */
  private disc: Group | null = null
  private discItem = 0
  /** The `golf_swing` phase the club is held at while the swing is made on the meter; seconds into a swing (-1 for none), and the phase it was struck from. */
  private clubHeld = 0
  private swingTime = -1
  private swungFrom = 0
  /** Where the `golf_swing` clip stands, 0..1, and how much the golf stance has taken the body over. */
  private golfPhase = 0
  private golf = 0
  /** Wearing skis, and coasting with the weapon up (aim held) rather than poling. */
  private onSkis = false
  private skiAiming = false
  /** How far the body has gone over to skiing with a gun up and the poles stowed, 0 to 1. */
  private skiGun = 0
  /** Poling hard (run held), and how far the clips have gone over to it, 0 to 1. */
  private skiHard = false
  private poling = 0
  private frameDt = 0
  /** How far into a herringbone it is, 0 to 1: skis splayed, the body staying up over the hill. */
  private herring = 0
  /** How far the body has gone over from the walking clips to the skiing ones, 0 to 1. */
  private ski = 0
  /** Smoothed: how fast the ground rises under it along the way it goes (rise over run), and how fast it is slowing. */
  private skiRise = 0
  private skiBraking = 0
  private skiLast: { y: number; speed: number } | null = null
  /** Swimming: 0 not, 1 at the surface, 2 under it (`STANCE_SWIM`, `STANCE_DIVE`). */
  swim: 0 | 1 | 2 = 0
  /** How far the body has gone over to the swimming clips, and of those to the diving ones, 0 to 1. */
  private wet = 0
  private under = 0
  /** Where the strokes are, 0..1, paced by the water covered; and the diver's tip towards where it swims, rad. */
  private swimPhase = 0
  private diveTilt = 0
  /** Freefalling with the chute shut, and hanging under it, 0..1; and seconds off the ground. */
  private fall = 0
  private hang = 0
  /** Hands up, on its feet: the arms of the `chute` clip, with nothing in them. */
  private handsUp = false
  /** Held in an ape's hands (APE.md): the body is held as it stands, still, whatever else it is told. */
  limp = false
  /** The bones `pull` has stretched, to be let back to their size before the next pose. */
  private readonly stretched: Node[] = []
  private airTime = 0
  /** The fastest fall since leaving the ground, m/s (negative), for the landing. */
  private fallSpeed = 0
  private wasGrounded = true
  /** A clock for the falling clips. */
  private clock = 0
  /** Where the legs face, which lags the look standing still; null until first placed. */
  private bodyYaw: number | null = null
  /** Stepping round on the spot until the body has caught up with the look. */
  private turning = false
  /** Seconds stood still, for when the idle life starts. */
  private stillFor = 0
  private readonly random: () => number
  private readonly glance = { yaw: 0, pitch: 0, toYaw: 0, toPitch: 0, left: 0, on: false }
  private readonly shift = { roll: 0, to: 0, left: 0 }
  /** How hard it is breathing, 0..1, and the breath's phase. */
  private exertion = 0
  private breath = 0
  /** Leaning into a turn (roll) and a change of speed (pitch), rad; last frame's velocity and facing. */
  private leanRoll = 0
  private leanPitch = 0
  private lastVelocity: [number, number] | null = null
  private lastYaw = 0
  private readonly springs = Object.fromEntries(SPRINGS.map((name) => [name, new Spring()])) as Record<SpringName, Spring>
  /** The `struck` count last seen, null until the first word. */
  private struckCount: number | null = null
  /** Drawn in a seat (`seat`) the last time it was placed: `position` is then its head, not its middle. */
  seated = false
  /** Drawn as a zombie: in rags, grey-green, shambling with its arms out. */
  private undead = false
  /** Seconds into a zombie's claw, or -1 when it is not clawing; and whether the server said so last. */
  private clawTime = -1
  private clawSaid = false
  /** Seconds into a zombie's climb out of the grave (`zombie_rise`), or -1 when it is not climbing. */
  private graveTime = -1
  /** How far through its shamble a zombie is, 0..1. */
  private shamble = 0
  /** Feet that have come down since `takeSteps`, each by how hard: 0 a crawl's shuffle, up to 1 a sprint. */
  private readonly steps: number[] = []
  /** Seconds into the landing clip (`jump_land`), or -1 for none; and how much of it plays, by how hard it landed. */
  private landTime = -1
  private landHard = 0
  /** The runtime layer (ik.ts), near the camera only: feet on the ground, the left hand on the gun, jumps in the pose smoothed, the head's sway. */
  private readonly feet: Feet
  private readonly grip: Grip
  private readonly inertia: Inertia
  private readonly sway = new Sway()
  /** The aim's pitch and the waist's twist, as the body follows them a moment late. */
  private readonly aimPitch = new Follow(AIM_LAG)
  private readonly aimTwist = new Follow(AIM_LAG)
  /** Each stance's grip bone, and the clips of its own that lay the left hand on it (all but the crawls). */
  private readonly gripBones = new Map<Stance, Node>()
  private readonly gripClips = new Map<Stance, string[]>()
  /** Whether it was near enough for the runtime layer when last posed. */
  private layered = false
  /**
   * Whether it is drawn with the far crowd (`Crowd.far`) rather than as its own clone in the scene,
   * which is then out of the scene. Its meshes in the model's order, its bones, its pose from when it
   * was last posed (bone × inverse bind, from the model), and which of the meshes it showed then.
   */
  private far = false
  private readonly farMeshes: SkinnedMesh[] = []
  private readonly farBones: Node[] = []
  private readonly farSkin: Float32Array
  private readonly farShown: number[] = []
  private readonly farModel = mat4.create()
  private readonly farColours: readonly [Material['color'], Material['color'], Material['color']]

  constructor(private readonly crowd: Crowd, private readonly id: number) {
    const asset = crowd.asset
    if (!asset) throw new Error('Crowd.load() must finish before characters are created')
    this.object = asset.scene.clone()
    this.color = colorFor(id)
    this.outfit = litMaterial({ vertexColors: true, color: this.color, name: 'outfit', vests: true, ...FIGURE })
    this.kit = litMaterial({ vertexColors: true, color: 0xffffff, name: 'gear', vests: true, ...FIGURE })
    this.skin = litMaterial({ vertexColors: true, color: 0xffffff, name: 'skin', vests: true, ...FIGURE })
    const own: Record<string, Material> = { outfit: this.outfit, gear: this.kit, skin: this.skin }
    this.object.traverse((node) => {
      if (node instanceof Mesh && own[node.material.name]) {
        // The atlas the outfit and gear are drawn by is the model's; the skin is put on by `dress`.
        own[node.material.name]!.map ??= node.material.map
        node.material = own[node.material.name]!
      }
      if (node.name.startsWith('body_') && !this.bodies.has(node.name) && !(node.parent?.name === node.name)) this.bodies.set(node.name, node)
    })
    for (const material of [this.outfit, this.kit, this.skin]) crowd.outfits.add(material)
    this.object.traverse((node) => {
      if (node instanceof SkinnedMesh) this.skinned.push(node)
    })
    for (const node of this.bodies.values()) if (node.parent) this.bodyParents.set(node, node.parent)
    crowd.root.add(this.object)
    crowd.adjust(1)
    // Every body, before `dress` takes those not worn out of the model.
    if (crowd.far) this.farMeshes.push(...crowd.far.meshesOf(this.object))
    this.farBones.push(...(this.farMeshes[0]?.skeleton.bones ?? []))
    this.farSkin = new Float32Array(this.farBones.length * 16)
    this.farColours = [this.outfit.color, this.kit.color, this.skin.color]

    this.canopy = new Canopy(colorFor(id))
    this.object.add(this.canopy.root)

    this.chest = this.object.getObjectByName('chest') ?? null
    this.spine = this.object.getObjectByName('spine') ?? null
    this.hips = this.object.getObjectByName('hips') ?? null
    this.pelvis = this.object.getObjectByName('pelvis') ?? null
    if (this.hips && this.pelvis) this.restTrunk.copy(this.hips.quaternion).multiply(this.pelvis.quaternion)
    this.neck = this.object.getObjectByName('neck') ?? null
    this.lowerLimbs = ['forearm_L', 'forearm_R', 'shin_L', 'shin_R'].map((name) => this.object.getObjectByName(name) ?? null)
    this.stumpEnds = STUMP_ENDS.map((name) => this.object.getObjectByName(name) ?? null)
    this.endsAt = this.stumpEnds.map((end) => (end ? new Vector3().copy(end.position) : new Vector3()))
    this.stubs = this.lowerLimbs.map((lower, i) => {
      const end = this.stumpEnds[i]
      const length = lower?.position.length() ?? 0
      return end && length > 1e-6 ? Math.min(1, end.position.length() / length) : 1
    })
    this.random = seeded(id + 1)
    this.stagger = id & 3
    this.head =this.object.getObjectByName('head') ?? null
    if (this.head) {
      this.object.updateWorldMatrix(true, true)
      this.head.getWorldQuaternion(this.headRest).premultiply(this.object.getWorldQuaternion(new Quaternion()).invert())
    }
    this.limbBones = LIMB_BONES.map((name) => this.object.getObjectByName(name) ?? null)
    this.object.traverse((node) => {
      if (node.name && !this.bones.has(node.name)) this.bones.set(node.name, node)
    })
    this.woundBones = WOUND_BONES.flatMap(([name, end]): [Node, Node | null][] => {
      const bone = this.object.getObjectByName(name)
      return bone ? [[bone, end === null ? null : (this.object.getObjectByName(end) ?? null)]] : []
    })
    this.gunHand = this.object.getObjectByName('hand_R') ?? null
    for (const [item, name] of Object.entries(WEAPON_MESH)) {
      const mesh = this.object.getObjectByName(name)
      if (mesh) this.weapons.set(Number(item), mesh)
      const muzzle = this.object.getObjectByName(muzzleOf(name))
      if (muzzle) this.muzzleBones.set(Number(item), muzzle)
      const inGun = this.object.getObjectByName(`${name}_mag`)
      if (inGun) this.mags.set(Number(item), { inGun, loose: this.object.getObjectByName(`mag_${name.slice('weapon_'.length)}`) ?? null })
    }
    this.showWeapon()
    this.dress()

    this.animator = new Animator(this.object, [...asset.clips.values()])
    this.actions = this.animator.actions
    const bone = (name: string) => this.bones.get(name)
    this.feet = new Feet(bone)
    this.grip = new Grip(bone)
    this.armKick = new ArmKick(bone)
    this.inertia = new Inertia(
      INERTIA_BONES.flatMap((name) => this.bones.get(name) ?? []),
      ['root', 'hips'].flatMap((name) => this.bones.get(name) ?? []),
    )
    for (const stance of Object.keys(GRIP_BONE) as Stance[]) {
      const grip = GRIP_BONE[stance] ? this.bones.get(GRIP_BONE[stance]!) : undefined
      if (!grip) continue
      this.gripBones.set(stance, grip)
      const prefix = PREFIX[stance]
      const own = [...this.actions.keys()].filter((name) => {
        const base = baseOf(name)
        return prefix + base === name && this.actions.has(`free_${base}`) && !base.startsWith('crawl_')
      })
      this.gripClips.set(stance, own)
    }
    for (const [name, action] of this.actions) {
      // Weights and time are driven by hand, so the animator only has to sample.
      action.timeScale = 0
      action.weight = 0
      if (OVERLAYS.has(name)) action.layer = 'over'
      else this.weights.set(name, 0)
    }
    this.weights.set(this.clip('idle'), 1)
    this.playing.add(this.clip('idle'))
    const idle = this.actions.get(this.clip('idle'))
    if (idle) idle.weight = 1
    this.object.visible = false
  }

  /** Whether it is drawn: false while it sits inside armour, or looks down its own scope. */
  get visible() {
    return this.shown
  }

  /** Drawn and in one piece: what a ragdoll can be made of. */
  get intact() {
    return this.shown && !this.gibbed
  }

  /** The blend weight of each clip, for tests and debugging. */
  get blend(): ReadonlyMap<string, number> {
    return this.weights
  }

  /**
   * Places the character at its capsule centre and animates it. `vx`/`vz` is its horizontal velocity
   * in the world, `yaw` where it faces (0 faces -Z), `pitch` where it aims (up is positive).
   */
  /** Whitens the outfit for a moment: it was just hit. */
  flash() {
    this.flashLeft = HIT_FLASH
  }

  /** The feet that have come down since this was last asked, each by how hard (0 a shuffle, 1 a sprint). */
  takeSteps(): number[] {
    return this.steps.splice(0)
  }

  /**
   * A foot comes down where the walk cycle passes one of `FOOTFALLS` between `before` and `this.phase`,
   * on foot: not on skis, swimming, in the air or down. Running, it lands harder than walking or creeping;
   * crawling it only shuffles.
   */
  private footfalls(before: number, swimming: boolean) {
    if (swimming || this.down || this.air > 0.5 || this.rising) return
    if (!crossed(before, this.phase, FOOTFALLS[0]) && !crossed(before, this.phase, FOOTFALLS[1])) return
    let walk = 0
    let run = 0
    let crouch = 0
    let crawl = 0
    for (const { name, base } of STRIDES) {
      const w = this.weights.get(name) ?? 0
      if (w <= 0) continue
      if (base.startsWith('walk_')) walk += w
      else if (base.startsWith('run_')) run += w
      else if (base.startsWith('crouch_')) crouch += w
      else if (base.startsWith('crawl_')) crawl += w
    }
    const feet = walk + run + crouch + crawl
    if (feet < 0.4) return
    this.steps.push((0.25 * crouch + 0.5 * walk + run) / feet)
  }

  /**
   * The player's colour, which can arrive after their soldier: on a soldier's patches and on the
   * canopy. Anyone else's clothes keep their own colours.
   */
  setColor(hex: number) {
    this.color = hex
    this.canopy.setColor(hex)
    this.dress()
  }

  /** What it wears (`Look`). */
  set look(look: Look) {
    if (look === this.worn) return
    this.worn = look
    this.dress()
  }

  get look(): Look {
    return this.worn
  }

  /** The body the look shows, picked by id: for tests and debugging. A zombie wears a civilian's. */
  get dressed(): string {
    const bodies = BODIES_OF[this.undead ? 'civilian' : this.worn]
    return bodies[pick(this.id, 1, bodies.length)]!
  }

  /** The skin the person wears: their tone, picked by id, for the sex of the body worn. */
  get skinName(): string {
    return `skin_${TONES[pick(this.id, 6, TONES.length)]}_${WOMEN.has(this.dressed) ? 'woman' : 'man'}`
  }

  /**
   * Shows the body of the look worn and tints it: a soldier's patches in the player's colour, a
   * civilian's top in a colour of their own, and a uniform as it is. A zombie wears a civilian's cut in
   * rags, its skin grey-green.
   */
  private dress() {
    const body = this.dressed
    for (const [name, node] of this.bodies) {
      node.visible = name === body
      if (!node.visible) node.removeFromParent()
      else if (!node.parent) this.bodyParents.get(node)?.add(node)
    }
    const top = this.undead ? ZOMBIE_RAGS : this.worn === 'soldier' ? this.color : this.worn === 'civilian' ? CIVILIAN_TOPS[pick(this.id, 4, CIVILIAN_TOPS.length)]! : 0xffffff
    this.outfit.color.setHex(top)
    this.kit.color.setHex(this.undead ? ZOMBIE_DIRT : 0xffffff)
    this.skin.color.setHex(this.undead ? ZOMBIE_SKIN : 0xffffff)
    this.skin.map = this.crowd.asset?.skins.get(this.skinName) ?? this.skin.map
    for (const material of [this.outfit, this.kit, this.skin]) material.needsUpdate()
  }

  update(
    position: readonly number[], yaw: number, vx: number, vz: number, grounded: boolean, dt: number, pitch = 0, crouching = false, sliding = false, prone = false, chute = false, vy = 0,
  ) {
    this.position.set(position[0]!, position[1]!, position[2]!)
    this.seated = false
    this.unstretch()
    // A doll in an ape's hands walks, aims, falls and lies nowhere: it is held as it stands.
    if (this.limp) {
      vx = vz = vy = pitch = 0
      crouching = sliding = prone = chute = false
      grounded = true
    }
    this.pitch = pitch
    this.fadeFlash(dt)
    if (!this.shown || this.gibbed) return this.unlayer()
    // A ragdoll poses it (`driveRagdoll`), or a body lies as its ragdoll left it; nothing here does.
    // A body lying still far off keeps the pose it was left in, and joins the far crowd with it.
    if (this.ragdoll || this.still) {
      this.canopy.update(false, dt)
      if (this.ragdoll || this.nearCamera()) this.drawNear()
      else if (!this.far) this.settle(true)
      return this.unlayer()
    }
    // Far off, the pose waits for a later frame; the body still goes where it is. A turn (`turn`)
    // adds to the bones' pose, so the whole pose is skipped, never just the clips.
    // Dead, its ragdoll is made from the pose it died in (`ragdollSegments`): it holds that pose until then.
    if (this.down && this.placed) {
      if (this.nearCamera()) this.drawNear()
      this.object.position.copy(this.position).add(this.posedOffset)
      return this.unlayer()
    }
    if (this.placed && !this.limp && this.skipsFrame()) {
      this.unposed += dt
      this.object.position.copy(this.position).add(this.posedOffset)
      return
    }
    dt += this.unposed
    this.unposed = 0

    this.clock += dt
    this.canopy.update(chute && !this.down, dt)
    // In the water nothing falls or lands: the strokes take over from the clips on foot.
    const swimming = this.swim > 0 && !this.down
    this.wet = chase(this.wet, swimming ? 1 : 0, BLEND_RATE, dt)
    this.under = chase(this.under, this.swim === 2 ? 1 : 0, BLEND_RATE, dt)
    if (swimming) {
      grounded = true
      this.fallSpeed = 0
    }

    // Off the ground long enough, or falling fast enough, with the chute shut: a freefall.
    this.airTime = grounded ? 0 : this.airTime + dt
    if (!grounded) this.fallSpeed = Math.min(this.fallSpeed, vy)
    const falling = !grounded && !chute && !this.down && !this.limp && (vy < -FREEFALL_VY || this.airTime > FREEFALL_AFTER)
    this.fall = chase(this.fall, falling ? 1 : 0, FALL_RATE, dt)
    this.hang = chase(this.hang, ((chute && !grounded) || this.handsUp) && !this.down ? 1 : 0, FALL_RATE, dt)
    // A landing sinks into a crouch as deep as the fall was hard, and comes back up.
    if (grounded && !this.wasGrounded && !this.down) {
      // Standing, the landing clip takes the fall; on the move the crouch clips dip under it.
      const onTheMove = smoothstep(STILL_SPEED, FULL_STEP, Math.hypot(vx, vz))
      this.crouch = Math.max(this.crouch, Math.min(LAND_MAX, -this.fallSpeed * LAND_DIP) * onTheMove)
      if (-this.fallSpeed > LAND_FROM && !swimming) {
        this.landTime = 0
        this.landHard = 0.5 + 0.5 * smoothstep(LAND_FROM, LAND_FULL, -this.fallSpeed)
      }
    }
    // Off the ground again, or played out, the landing is over.
    const landClip = this.actions.get(this.clip('jump_land'))
    if (this.landTime >= 0) this.landTime = !grounded || !landClip || this.landTime > landClip.clip.duration ? -1 : this.landTime + dt
    const landing = landClip && this.landTime >= 0 ? this.landHard * (1 - smoothstep((1 - LAND_FADE) * landClip.clip.duration, landClip.clip.duration, this.landTime)) : 0
    if (grounded) this.fallSpeed = 0
    this.wasGrounded = grounded

    // Where the legs face: standing still they stay put while the look turns, until it has turned too
    // far; otherwise they face where it looks, or on their feet going fast to the side, towards where
    // they go (`legTurn`). The game's yaw 0 faces -Z, and a turn to the right lowers it.
    const speedNow = Math.hypot(vx, vz)
    // Over the ball the golfer stands square to where they aim, the target on their left.
    const free = speedNow > STILL_SPEED || !grounded || prone || this.lie > 0.3 || this.down || sliding || crouching || this.golf > 0.01
    const onFeet = grounded && !prone && !crouching && !sliding && !swimming && !this.onSkis && !this.down && this.golf <= 0.01
    const ySin = Math.sin(yaw)
    const yCos = Math.cos(yaw)
    const legs = onFeet ? wrap(yaw - legTurn(-(vx * ySin + vz * yCos), vx * yCos - vz * ySin)) : yaw
    let body = this.bodyYaw ?? legs
    const gap = wrap(legs - body)
    if (this.rising || this.graveTime >= 0) this.turning = false
    else if (free || Math.abs(gap) > TWIST_LIMIT) this.turning = true
    else if (Math.abs(gap) < TWIST_SETTLED) this.turning = false
    const before = body
    if (this.turning) body = wrap(body + gap * (1 - Math.exp(-(free ? BLEND_RATE * 2 : TURN_RATE) * dt)))
    this.bodyYaw = body
    // Turning on the spot steps the feet round, sideways the way it turns.
    const turnRate = dt > 0 ? wrap(body - before) / dt : 0
    const stepping = free ? 0 : Math.abs(turnRate) * STEP_PER_TURN

    // Velocity in the body's frame: forward is -Z at yaw 0, right is +X.
    const sin = Math.sin(body)
    const cos = Math.cos(body)
    const forward = stepping > 0 ? 0 : -(vx * sin + vz * cos)
    const right = stepping > 0 ? (turnRate > 0 ? -stepping : stepping) : vx * cos - vz * sin
    const speed = Math.hypot(forward, right)

    this.air = chase(this.air, !grounded && !this.down ? 1 : 0, AIR_RATE, dt)
    this.crouch = chase(this.crouch, crouching ? 1 : 0, CROUCH_RATE, dt)
    this.lie = chase(this.lie, prone ? 1 : 0, LIE_RATE, dt)
    if (this.backpack) {
      // Between the shoulder blades, lower as it crouches; lying down, falling flat or dead it is hidden rather than posed.
      this.backpack.visible = this.carrying && !this.down && this.lie < 0.5 && this.fall < 0.5
      this.backpack.position.set(0, PACK_Y - PACK_CROUCH_DROP * this.crouch, -PACK_BACK)
    }
    if (this.bag) {
      this.bag.visible = this.bagging && !this.down && this.lie < 0.5 && this.fall < 0.5
      // Behind the backpack when it wears both.
      this.bag.position.set(0, PACK_Y - PACK_CROUCH_DROP * this.crouch, -PACK_BACK - 0.08 - (this.carrying ? 0.18 : 0))
    }
    const dry = 1 - this.wet
    const ground = (1 - this.air) * (this.handsUp ? 1 - this.hang : 1) * dry
    this.slide = chase(this.slide, sliding && crouching ? 1 : 0, SLIDE_RATE, dt)
    // Lying down is its own stance: the crouch and slide clips give way to the crawl clips.
    this.frameDt = dt
    this.ski = chase(this.ski, this.onSkis && !this.gunUp && !this.down ? 1 : 0, BLEND_RATE, dt)
    this.skiGun = chase(this.skiGun, this.onSkis && this.gunUp && !this.down ? 1 : 0, BLEND_RATE, dt)
    this.senseSlope(grounded, speedNow, dt)
    const walking = Math.max(0, 1 - this.ski - this.skiGun)
    const standing = ground * walking * (1 - this.crouch) * (1 - this.lie)
    const low = ground * walking * this.crouch * (1 - this.slide) * (1 - this.lie)
    const crawl = ground * this.lie
    const sliding_ = ground * walking * this.crouch * this.slide * (1 - this.lie)

    // How much of the standing weight is locomotion, and how much of that is a run.
    const moving = this.onSkis ? 0 : smoothstep(STILL_SPEED, FULL_STEP, speed)
    const running = smoothstep(WALK_SPEED + 0.4, RUN_SPEED - 0.6, speed)
    const targets = this.targets
    // Every clip is pulled to zero unless this stance's blend asks for it, so a stance change crossfades.
    for (const name of this.playing) targets.set(name, 0)
    const along: Record<Direction, number> = {
      fwd: Math.max(0, forward),
      back: Math.max(0, -forward),
      right: Math.max(0, right),
      left: Math.max(0, -right),
    }
    const total = along.fwd + along.back + along.right + along.left || 1
    const set = (name: string, weight: number) => targets.set(this.clip(name), weight)
    for (const dir of DIRECTIONS) {
      const share = along[dir] / total
      const step = STEPS[dir]
      set(step.walk, standing * moving * (1 - running) * share)
      set(step.run, standing * moving * running * share)
      set(step.crouch, low * moving * share)
      set(step.crawl, crawl * moving * share)
    }
    // With a club, standing still is standing over the ball; a swing is played out wherever it goes.
    this.swingOn(dt)
    const golfing = this.golfer && !crouching && !prone
    // A disc is carried as anything else is until the throw is being made: only then is the thrower side-on.
    const throwing = this.thrower
    const addressing = golfing ? (this.swingTime >= 0 ? 1 : throwing ? (this.clubHeld > 0 ? 1 : 0) : 1 - moving) : 0
    targets.set('golf_swing', throwing ? 0 : standing * addressing)
    targets.set('disc_throw', throwing ? standing * addressing : 0)
    if (this.disc) this.disc.visible = throwing && !this.handsUp && !this.onSkis && !(this.swingTime >= 0 && this.golfPhase >= IMPACT_PHASE)
    this.golf = chase(this.golf, standing * addressing, BLEND_RATE, dt)
    set('idle', standing * (1 - moving) * (1 - addressing) * (1 - landing))
    set('jump_land', standing * (1 - moving) * (1 - addressing) * landing)
    set('crouch_idle', low * (1 - moving))
    set('crawl_idle', crawl * (1 - moving))
    set('slide', sliding_)
    // In the air: a jump, a freefall, or hanging under the canopy. The falling clips are every stance's.
    const aloft = this.air * dry
    set('jump_air', aloft * walking * (1 - this.fall) * (1 - this.hang))
    const skiing = this.ski + this.skiGun
    if (skiing > 0) this.skiTargets(targets, ground * skiing * (1 - this.lie), aloft * skiing * (1 - this.fall) * (1 - this.hang), speedNow)
    targets.set('freefall', aloft * this.fall * (1 - this.hang))
    targets.set('chute', (this.handsUp ? 1 : aloft) * this.hang)
    this.swimTargets(targets, this.wet, speedNow, vy, dt)
    if (this.undead) this.zombieTargets(targets, standing, speed, dt)
    // Climbing out of the grave is all there is until it is out; the clip carries the body down into
    // the ground, which hides what is still buried.
    if (this.graveTime >= 0 && !this.down) {
      this.graveTime = Math.min(this.graveTime + dt, ZOMBIE_RISE_TIME)
      for (const name of targets.keys()) targets.set(name, 0)
      targets.set('zombie_rise', 1)
      for (const name of this.actions.keys()) this.weights.set(name, name === 'zombie_rise' ? 1 : 0)
    }
    // Getting up is all there is until it is up; then the stance's clips take over again.
    const rising = this.rising
    if (rising) {
      rising.time += dt
      if (rising.time >= GETUP_TIME) this.rising = null
      else {
        for (const name of targets.keys()) targets.set(name, 0)
        targets.set(rising.clip, 1)
        for (const name of this.actions.keys()) this.weights.set(name, name === rising.clip ? 1 : 0)
      }
    }

    // Weights chase their targets; both sets sum to one, so the blend stays a convex mix.
    const rate = BLEND_RATE
    let sum = 0
    for (const name of this.playing) {
      const next = chase(this.weights.get(name) ?? 0, targets.get(name) ?? 0, rate, dt)
      this.weights.set(name, next)
      sum += next
    }
    if (sum > 0) for (const name of this.playing) this.weights.set(name, this.weights.get(name)! / sum)

    // The cycle advances by distance covered, so feet keep up with the ground at any speed.
    let stride = 0
    let weightSum = 0
    for (const { name, base } of STRIDES) {
      const w = this.weights.get(name) ?? 0
      const action = this.actions.get(name)
      if (!action || w <= 0) continue
      stride += w * SPEED_OF[base]! * action.clip.duration
      weightSum += w
    }
    // Poling hard, the arms go flat out from the first stride, however little it has got going yet.
    const paced = Math.max(this.poling > 0 ? speed + (Math.max(speed, HARD_PACE) - speed) * this.poling : speed, HERRING_PACE * this.herring)
    if (weightSum > 0 && stride > 0) {
      const before = this.phase
      this.phase = (this.phase + (dt * paced * weightSum) / stride) % 1
      this.footfalls(before, swimming)
    }
    const idle = this.actions.get('idle')
    if (idle) this.idleTime = (this.idleTime + dt) % idle.clip.duration

    const current = this.clip('idle')
    for (const name of this.playing) {
      const w = this.weights.get(name)!
      if (w < FADED && !targets.get(name) && name !== current) {
        this.fade(name)
        continue
      }
      const action = this.actions.get(name)
      if (!action) continue
      const base = baseOf(name)
      action.enabled = w > 0.0005 || name === current
      action.weight = w
      if (base === 'idle' || base === 'crouch_idle' || base === 'crawl_idle' || base === 'slide' || base === 'ski_glide' || base === 'ski_tuck' || base === 'ski_plow' || base === 'armed_glide' || base === 'armed_tuck' || base === 'armed_plow') action.time = this.idleTime % action.clip.duration
      else if (base === 'ski_air' || base === 'armed_air') action.time = this.clock % action.clip.duration
      else if (base === 'jump_land') action.time = Math.min(Math.max(this.landTime, 0), action.clip.duration - 1e-4)
      else if (base === 'jump_air') action.time = (this.idleTime / (idle?.clip.duration ?? 1)) * action.clip.duration
      else if (base === 'freefall' || base === 'chute') action.time = this.clock % action.clip.duration
      else if (base === 'getup_back' || base === 'getup_front') action.time = Math.min(1, (this.rising?.time ?? GETUP_TIME) / GETUP_TIME) * action.clip.duration
      else if (base === 'golf_swing' || base === 'disc_throw') action.time = this.golfPhase * action.clip.duration
      else if (base === 'swim_tread' || base === 'dive_idle') action.time = this.clock % action.clip.duration
      else if (base === 'swim_fwd' || base === 'dive_fwd') action.time = this.swimPhase * action.clip.duration
      else if (base === 'zombie_idle') action.time = this.clock % action.clip.duration
      else if (base === 'zombie_walk') action.time = this.shamble * action.clip.duration
      else if (base === 'zombie_rise') action.time = (Math.max(0, this.graveTime) / ZOMBIE_RISE_TIME) * action.clip.duration
      else if (base === 'zombie_claw') action.time = (Math.max(0, this.clawTime) / ZOMBIE_CLAW_TIME) * action.clip.duration
      else action.time = this.phase * action.clip.duration
    }
    // The item up at the eye, and a reload, over whatever the legs do: not lying, swimming, falling,
    // hanging, golfing, poling on skis, getting up or as a zombie.
    const settled = this.rising || this.graveTime >= 0 || this.undead || this.handsUp ? 0 : 1
    this.overlay(dry * (1 - this.lie) * (1 - Math.max(this.fall, this.hang)) * (1 - this.golf) * (1 - this.ski) * settled, dt)

    this.animator.update(dt)
    this.squareTrunk()
    const near = this.nearCamera()
    this.smooth(near, dt)
    this.head?.scale.setScalar(this.headless ? 0.001 : 1)
    this.neck?.scale.setScalar(1)
    this.showArmsOnly(this.eyesInside)
    this.hideLimbs()
    this.stepKick(dt)
    this.aim(dt)
    // The waist and chest take what the legs have not turned, so the gun points where it looks.
    // On skis with a gun the legs go the way the skis do and the torso alone carries it to the look.
    const heading = speedNow > 0.5 ? Math.atan2(-vx, -vz) : body
    const skiTurn = this.skiGun * (1 - this.air) * wrap(yaw + Math.max(-SKI_TWIST, Math.min(SKI_TWIST, wrap(heading - yaw))) - body)
    const twist = this.aimTwist.step(wrap(yaw - body - skiTurn) * (1 - this.lie) * (1 - this.air) * (1 - this.golf) * (1 - this.under) * (this.rising || this.graveTime >= 0 ? 0 : 1), dt)
    this.turn(this.spine, twist * TWIST_SPINE, AXIS_Y)
    this.turn(this.chest, twist * (1 - TWIST_SPINE), AXIS_Y)
    this.live(dt, speedNow, standing * (1 - moving))
    this.react(dt)
    this.lean(dt, vx, vz, body, ground * (1 - this.lie))
    // A slide carries the body along its heading, rifle and all, rather than where the camera looks.
    const turn = Math.atan2(Math.sin(heading - body), Math.cos(heading - body))
    const facing = body + skiTurn + turn * Math.max(this.slide, this.ski)
    this.place(facing)
    if (near) {
      this.swayHead(facing, ground * (1 - this.lie), dt)
      // Stood on the ground under each foot: not in the air, lying, sliding, on skis, getting up or out of a grave.
      const standingUp = this.rising || this.graveTime >= 0 ? 0 : 1
      this.fitFeet(facing, ground * walking * (1 - this.lie) * (1 - this.slide) * standingUp, dt)
      this.kickArm()
      this.holdGrip()
    }
    this.easeUp()
    if (this.onSkis) this.fitSkis()
    this.posedOffset.copy(this.object.position).sub(this.position)
    this.settle(!near)
  }

  /**
   * Once posed: far from the camera, with nothing on it the far crowd cannot draw (`farDrawable`), it is
   * drawn there, with the pose as it is now; else as its own clone.
   */
  private settle(far: boolean) {
    const crowd = this.crowd.far
    if (!crowd || !far || !this.farDrawable || (!this.far && crowd.full)) return this.drawNear()
    crowd.pose(this.farBones, this.farSkin)
    this.farShown.length = 0
    this.farMeshes.forEach((mesh, i) => {
      if (this.isShown(mesh)) this.farShown.push(i)
    })
    if (this.far) return
    this.far = true
    this.object.removeFromParent()
    crowd.join(this)
  }

  /** Puts its own clone back in the scene, if it was drawn with the far crowd. */
  private drawNear() {
    if (!this.far) return
    this.far = false
    this.crowd.far?.leave(this)
    this.crowd.root.add(this.object)
  }

  /**
   * Whether the far crowd can draw it: it only draws the model's own meshes, so not with skis, a
   * backpack, a parcel, a club, a disc, a lit headlamp or an open canopy, made apart from the model.
   */
  private get farDrawable() {
    return !this.onSkis && !this.backpack?.visible && !this.bag?.visible && !this.club?.visible && !this.disc?.visible && !this.lampOn && !this.canopy.root.visible
  }

  /** Adds itself to the far crowd for this frame (`FarFigure`), where it is now, in the pose it was last given. */
  drawFar(crowd: FarCrowd) {
    const o = this.object
    if (!o.visible) return
    const p = o.position, q = o.quaternion, s = o.scale
    mat4.compose(this.farModel, p.x, p.y, p.z, q.x, q.y, q.z, q.w, s.x, s.y, s.z)
    crowd.add(this.farModel, this.farSkin, this.farShown, this.farColours)
  }

  /** Whether it is near enough the camera for the runtime layer (`LAYER_RANGE`). */
  private nearCamera() {
    const focus = animationFocus
    return Math.hypot(this.position.x - focus.x, this.position.y - focus.y, this.position.z - focus.z) / focus.zoom < LAYER_RANGE
  }

  /** Eases a jump in the clips' pose out (`Inertia`), near the camera; further off it forgets the pose. */
  private smooth(near: boolean, dt: number) {
    if (near && !this.layered) this.inertia.forget()
    this.layered = near
    if (near) this.inertia.apply(dt)
  }

  /** Clip `name` has faded out with nothing asking for it: it is no longer one of the clips that count (`playing`). */
  private fade(name: string) {
    this.playing.delete(name)
    this.weights.set(name, 0)
    this.targets.set(name, 0)
    const action = this.actions.get(name)
    if (!action) return
    action.enabled = false
    action.weight = 0
  }

  /**
   * The overlays hold the upper body from the pelvis up, posed in the build over the hips at rest. The
   * legs' clips turn the hips their own way (a crouch leans them forward 17 degrees, a walk sways them,
   * the rifle's idle stands bladed), which would carry the gun off where it aims; so as far as an
   * overlay is in, the pelvis is turned to stand over the hips' rest again, whatever the hips do.
   */
  private squareTrunk() {
    const { hips, pelvis } = this
    if (!hips || !pelvis || this.overlaid <= 0) return
    const square = SCRATCH.turn.copy(hips.quaternion).invert().multiply(this.restTrunk)
    pelvis.quaternion.slerp(square, this.overlaid)
  }

  /** Lets go of everything the runtime layer holds: something else has the bones, or it is not drawn. */
  private unlayer() {
    this.inertia.forget()
    this.feet.reset()
    this.sway.reset()
    this.layered = false
  }

  /** The head and neck nod and roll with the hips' starts, stops and bob (`Sway`), by `on`. */
  private swayHead(facing: number, on: number, dt: number) {
    const hips = this.hips
    if (!hips) return
    this.sway.step(hips.getWorldPosition(SCRATCH.at), facing, on, dt)
    this.turn(this.neck, this.sway.nod * 0.4, AXIS_X)
    this.turn(this.head, this.sway.nod * 0.6, AXIS_X)
    this.turn(this.neck, this.sway.roll * 0.4, AXIS_Z)
    this.turn(this.head, this.sway.roll * 0.6, AXIS_Z)
  }

  /** Stands the feet on the terrain under them (`Feet`), `wanted` of the way, facing `facing`. */
  private fitFeet(facing: number, wanted: number, dt: number) {
    const ground = this.crowd.groundAt
    if (!ground || this.lostLimbs & (LIMB_LEG_L | LIMB_LEG_R)) {
      this.feet.reset()
      return
    }
    // The game's yaw 0 faces -Z.
    this.feet.fit(this.object, ground, wanted, SCRATCH.forward.set(-Math.sin(facing), 0, -Math.cos(facing)), dt)
  }

  /**
   * Lays the left hand on what the right holds (`Grip`), as much as the clips holding it in both hands
   * count and, for a gun, as far as it is up.
   */
  private holdGrip() {
    const grip = this.gripBones.get(this.stance)
    if (!grip || this.lostLimbs & (LIMB_ARM_L | LIMB_ARM_R) || !this.object.visible) return
    let weight = 0
    for (const name of this.gripClips.get(this.stance)!) weight += this.weights.get(name) ?? 0
    // A gun not aimed is carried in the right hand alone (the build's `ONE_HANDED`): the left comes onto
    // it as the gun comes up, there by the time it is held ready in first person.
    const up = AIM_CLIP[this.stance] ? Math.min(1, this.raised / FIRST_PERSON_READY) : 1
    // Through a reload the left hand leaves the gun, as the overlay has it.
    this.grip.hold(grip, Math.min(1, weight) * up * (1 - this.reloadShown))
  }

  /**
   * Weighs the overlays (GUN-HANDLING.md): the stance's aim as far as the item is up at the eye, and
   * the gun's reload by its progress, faded in and out at its ends; `able` of the way, as what the
   * body is doing allows.
   */
  private overlay(able: number, dt: number) {
    this.runReload(dt)
    const aimClip = AIM_CLIP[this.stance]
    const canRaise = fillsHands(this.item) && aimClip !== null && this.actions.has(aimClip) && able > 0.5
    const upWanted = this.aimHeld && canRaise
    // Seen from its own eyes on foot, a gun is held low and ready rather than at the hip, out of the view.
    this.ready = this.armsOnly && canRaise && this.sights() ? FIRST_PERSON_READY : 0
    this.raised = chase(this.raised, upWanted ? 1 : this.ready, upWanted || this.raised < this.ready ? RAISE_RATE : LOWER_RATE, dt)
    const reloadClip = this.reloading !== null ? RELOAD_CLIP[this.item] : undefined
    const progress = this.reloading ?? 0
    const reloadAction = reloadClip ? this.actions.get(reloadClip) : undefined
    this.reloadShown = reloadAction ? able * smoothstep(0, RELOAD_FADE, progress) * (1 - smoothstep(1 - RELOAD_FADE, 1, progress)) : 0
    for (const name of OVERLAYS) {
      const action = this.actions.get(name)
      if (!action) continue
      let weight = 0
      if (action === reloadAction) {
        weight = this.reloadShown
        action.time = Math.min(progress, 1) * (action.clip.duration - 1e-4)
      } else if (name === aimClip) {
        weight = this.raised * able * (1 - this.reloadShown)
        action.time = this.clock % action.clip.duration
      }
      action.weight = weight
      action.enabled = weight > 0.0005
    }
    this.overlaid = Math.min(1, this.raised * able * (1 - this.reloadShown) + this.reloadShown)
    this.showMags()
  }

  /** The magazine in the gun or in the left hand, as far as a reload has got. */
  private showMags() {
    const mag = this.mags.get(this.item)
    if (!mag) return
    const weapon = this.weapons.get(this.item)
    const shown = !!weapon?.visible
    const t = RELOAD_CLIP[this.item] === 'reload' && this.reloadShown > 0 ? this.reloading : null
    const out = t !== null && t >= MAG_OUT && t < MAG_IN
    mag.inGun.visible = shown && !out
    if (mag.loose) mag.loose.visible = shown && t !== null && ((t >= MAG_OUT && t < MAG_DROP) || (t >= MAG_NEW && t < MAG_IN))
  }

  /** Steps the kick's spring (`KICK_HZ`, `KICK_DAMPING`) in steps short enough to stay stable. */
  private stepKick(dt: number) {
    const w = 2 * Math.PI * KICK_HZ
    let left = Math.min(dt, 0.25)
    while (left > 1e-6 && (Math.abs(this.kick) > 1e-4 || Math.abs(this.kickSpeed) > 1e-3)) {
      const h = Math.min(left, 1 / 240)
      this.kickSpeed += (-w * w * this.kick - 2 * KICK_DAMPING * w * this.kickSpeed) * h
      this.kick += this.kickSpeed * h
      left -= h
    }
    if (Math.abs(this.kick) <= 1e-4 && Math.abs(this.kickSpeed) <= 1e-3) this.kick = this.kickSpeed = 0
  }

  /** How much of the last shot's kick shows: braced at the eye, less. */
  private get kickScale() {
    return this.kick * (1 - (1 - BRACED) * this.raised)
  }

  /** The kick on the right arm: the gun driven back and its muzzle up (`ArmKick`), near the camera. */
  private kickArm() {
    const muzzle = this.muzzleBones.get(this.item)
    if (!muzzle || this.kick === 0 || this.lostLimbs & LIMB_ARM_R || !this.object.visible) return
    const k = this.kickScale
    this.armKick.apply(muzzle, this.kicked.back * k, this.kicked.flip * k)
  }

  /**
   * The swimming clips' share of `wet`: treading water or hanging under it when still, stroking when it
   * moves, at the surface or under it; and the strokes' pace and the diver's tip, from how it moves.
   */
  private swimTargets(targets: Map<string, number>, wet: number, speed: number, vy: number, dt: number) {
    const through = Math.hypot(speed, vy * this.under)
    const stroke = smoothstep(SWIM_STILL, SWIM_FULL, through)
    const surface = wet * (1 - this.under)
    const deep = wet * this.under
    const set = (name: string, weight: number) => {
      if (this.actions.has(name)) targets.set(name, weight)
    }
    set('swim_tread', surface * (1 - stroke))
    set('swim_fwd', surface * stroke)
    set('dive_idle', deep * (1 - stroke))
    set('dive_fwd', deep * stroke)
    this.swimPhase = (this.swimPhase + (dt * Math.max(through, SWIM_PACE)) / SWIM_STROKE) % 1
    // Going down the head leads, going up it follows: the body lies along the way it swims.
    const tilt = speed + Math.abs(vy) > SWIM_STILL ? Math.max(-DIVE_TILT_MAX, Math.min(DIVE_TILT_MAX, -Math.atan2(vy, Math.max(speed, 0.4)))) : 0
    this.diveTilt = chase(this.diveTilt, tilt * deep * stroke, DIVE_TILT_RATE, dt)
  }

  private skipsFrame() {
    const focus = animationFocus
    const distance = Math.hypot(this.position.x - focus.x, this.position.y - focus.y, this.position.z - focus.z) / focus.zoom
    if (distance < focus.radius) return false
    const every = distance < focus.radius * 2 ? 2 : 4
    return (focus.frame + this.stagger) % every !== 0
  }

  /** How the ground rises and how fast it is slowing, from how it moved: enough to choose a gait, and it needs nothing sent. */
  private senseSlope(grounded: boolean, speed: number, dt: number) {
    const last = this.skiLast
    if (this.onSkis && last && dt > 0) {
      const rise = grounded && speed > 0.5 ? Math.max(-1, Math.min(1, (this.position.y - last.y) / (speed * dt))) : this.skiRise * 0.9
      this.skiRise = chase(this.skiRise, rise, SKI_SENSE_RATE, dt)
      this.skiBraking = chase(this.skiBraking, (last.speed - speed) / dt, SKI_SENSE_RATE, dt)
    }
    this.skiLast = this.onSkis ? { y: this.position.y, speed } : null
  }

  /** The skiing clips' share of `ground` and `aloft`: the gait is told from the speed, the slope and the crouch. */
  private skiTargets(targets: Map<string, number>, ground: number, aloft: number, speed: number) {
    const tuck = this.crouch
    // The legs do the same either way; what the arms hold is the share of each set of clips.
    const gun = this.skiGun / (this.ski + this.skiGun)
    const both = (poles: string, armed: string, weight: number) => {
      targets.set(poles, weight * (1 - gun))
      targets.set(this.clip(armed), weight * gun)
    }
    const plow = (1 - tuck) * smoothstep(SKI_PLOW_FROM, SKI_PLOW_FULL, this.skiBraking) * smoothstep(1, 3, speed)
    const rest = ground * (1 - tuck) * (1 - plow)
    const coasting = 1 - smoothstep(-0.08, -0.03, this.skiRise) * smoothstep(0.1, 0.8, speed)
    const pushing = rest * (1 - coasting)
    const climbing = smoothstep(HERRING_RISE - 0.05, HERRING_RISE, this.skiRise) * (1 - smoothstep(3, 5, speed))
    this.herring = chase(this.herring, climbing * ground, BLEND_RATE, this.frameDt)
    const poles = (1 - climbing) * smoothstep(SKI_POLE_FROM - 1, SKI_POLE_FROM + 1, speed)
    both('ski_plow', 'armed_plow', ground * (1 - tuck) * plow)
    both('ski_glide', 'armed_glide', rest * coasting)
    both('ski_climb', 'armed_climb', pushing * climbing)
    // Past the speed where poling gives anything, a skier stops throwing themselves at it.
    this.poling = chase(this.poling, this.skiHard && speed < SKI_BOOST_TOP && climbing < 0.5 ? 1 : 0, BLEND_RATE, this.frameDt)
    const stride = pushing * (1 - climbing) * (1 - poles)
    const double = pushing * poles
    targets.set('ski_pole', double * (1 - this.poling) * (1 - gun))
    targets.set('ski_pole_hard', double * this.poling * (1 - gun))
    targets.set('ski_stride', stride * (1 - this.poling) * (1 - gun))
    targets.set('ski_stride_hard', stride * this.poling * (1 - gun))
    targets.set(this.clip('armed_skate'), pushing * (1 - climbing) * gun)
    // A tuck holds through the air.
    both('ski_tuck', 'armed_tuck', ground * tuck + aloft * tuck)
    both('ski_air', 'armed_air', aloft * (1 - tuck))
  }

  /** Lays each ski along the ground under its foot, whatever the foot is doing: only the heel lifts off. */
  private fitSkis() {
    const gear = this.gear
    if (!gear) return
    this.object.updateWorldMatrix(true, true)
    const level = SCRATCH.q.copy(this.object.quaternion)
    if (this.object.parent) this.object.getWorldQuaternion(level)
    const inverse = SCRATCH.turn
    gear.skis.forEach((ski, i) => {
      const foot = ski.parent
      if (!foot) return
      foot.getWorldQuaternion(inverse).invert()
      // The V of a herringbone, tips out and tails in, each ski lying on the hill as the body does not.
      SKI_V.setFromAxisAngle(AXIS_Y, this.herring * (i === 0 ? HERRING_SPLAY : -HERRING_SPLAY))
      SKI_TILT.setFromAxisAngle(AXIS_X, -this.herring * Math.atan(this.skiRise))
      ski.quaternion.copy(inverse).multiply(level).multiply(SKI_V).multiply(SKI_TILT)
    })
    // The snow holds a pole's tip through the push, so the hand coming down over it is what tips it back.
    // From there it swings on back and off the snow. The stride's and the climb's arms take turns.
    const weight = (name: string) => this.weights.get(name) ?? 0
    const double = weight('ski_pole') + weight('ski_pole_hard')
    const stride = weight('ski_stride') + weight('ski_stride_hard')
    const climb = weight('ski_climb')
    const up = SCRATCH.axis.set(0, 1, 0).applyQuaternion(level)
    const [skiL, skiR] = gear.skis
    const snow = Math.min(skiL.getWorldPosition(SCRATCH.at).dot(up), skiR.getWorldPosition(SCRATCH.foot).dot(up)) - SOLE_DROP
    gear.poles.forEach((pole, i) => {
      const hand = pole.parent
      if (!hand) return
      const left = i === 0
      const lift = double * poleLift(this.phase) + stride * poleLift(this.phase + (left ? 0.25 : 0.75)) + climb * poleLift(this.phase + (left ? 0.75 : 0.25))
      const height = hand.getWorldPosition(SCRATCH.at).dot(up) - snow
      const planted = Math.max(POLE_TILT + POLE_TUCK * this.crouch, Math.acos(Math.max(0, Math.min(1, height / POLE_REACH))))
      const tilt = SKI_TILT.setFromAxisAngle(AXIS_X, planted + (POLE_BACK - planted) * lift)
      hand.getWorldQuaternion(inverse).invert()
      pole.quaternion.copy(inverse).multiply(level).multiply(tilt).multiply(SKI_SPLAY.setFromAxisAngle(AXIS_Z, left ? POLE_SPLAY : -POLE_SPLAY))
    })
  }

  /** Just up from a ragdoll, eases each bone it drove out of where the ragdoll left it into the clip. */
  private easeUp() {
    if (this.rising) easeUp(this.object, this.bones, this.rising.from, this.rising.time)
  }

  /**
   * The small things that keep it from standing like a statue: breathing hard after a run, and, once it
   * has stood still a while, glancing about and shifting its weight. `idle` is how much it stands idle.
   */
  private live(dt: number, speed: number, idle: number) {
    // Out of breath after a run, and getting it back slowly.
    this.exertion = Math.min(1, Math.max(0, this.exertion + (speed > WALK_SPEED + 0.5 ? EXERT_UP : -EXERT_DOWN) * dt))
    this.breath = (this.breath + dt * Math.PI * 2 * (0.3 + 0.6 * this.exertion)) % (Math.PI * 2)
    const heave = Math.sin(this.breath) * BREATH_DEEP * this.exertion * (1 - this.air)
    this.turn(this.chest, -heave, AXIS_X)
    this.turn(this.neck, heave * 0.6, AXIS_X)

    this.stillFor = idle > 0.5 ? this.stillFor + dt : 0
    const settled = this.stillFor > SETTLE_TIME && !this.down
    const pick = ([a, b]: readonly [number, number]) => a + (b - a) * this.random()
    const glance = this.glance
    glance.left -= dt
    if (!settled) {
      glance.on = false
      glance.left = 0
      glance.toYaw = glance.toPitch = 0
    } else if (glance.left <= 0) {
      // Look somewhere for a moment, then back ahead for a while.
      glance.on = !glance.on
      glance.left = pick(glance.on ? GLANCE_HOLD : GLANCE_GAP)
      glance.toYaw = glance.on ? (this.random() * 2 - 1) * GLANCE_YAW : 0
      glance.toPitch = glance.on ? (this.random() * 2 - 1) * GLANCE_PITCH : 0
    }
    glance.yaw = chase(glance.yaw, glance.toYaw, 5, dt)
    glance.pitch = chase(glance.pitch, glance.toPitch, 5, dt)
    this.turn(this.neck, glance.yaw * 0.5, AXIS_Y)
    this.turn(this.head, glance.yaw * 0.5, AXIS_Y)
    this.turn(this.head, glance.pitch, AXIS_X)

    const shift = this.shift
    shift.left -= dt
    if (!settled) shift.to = 0
    else if (shift.left <= 0) {
      shift.left = pick(SHIFT_GAP)
      shift.to = shift.to > 0 ? -SHIFT_ROLL : SHIFT_ROLL
    }
    shift.roll = chase(shift.roll, shift.to * idle, 1.5, dt)
    // The hips roll onto one leg and the waist leans back over it, so the head stays level.
    this.turn(this.hips, shift.roll, AXIS_Z)
    this.turn(this.spine, -shift.roll * 1.4, AXIS_Z)
  }

  /** Leans the whole body into a turn and a change of speed, by `on` (on the ground, upright). */
  private lean(dt: number, vx: number, vz: number, yaw: number, on: number) {
    let roll = 0
    let pitch = 0
    if (this.lastVelocity && dt > 0) {
      const yawRate = wrap(yaw - this.lastYaw) / dt
      // Turning left (yaw growing) leans to its left, the model's +X: a negative roll about its +Z.
      roll = -yawRate * Math.hypot(vx, vz) * TURN_LEAN
      const ax = (vx - this.lastVelocity[0]) / dt
      const az = (vz - this.lastVelocity[1]) / dt
      pitch = -(ax * Math.sin(yaw) + az * Math.cos(yaw)) * SPEED_LEAN
    }
    this.lastVelocity = [vx, vz]
    this.lastYaw = yaw
    const clamp = (v: number) => Math.max(-LEAN_MAX, Math.min(LEAN_MAX, v)) * on
    this.leanRoll = chase(this.leanRoll, clamp(roll), LEAN_RATE, dt)
    this.leanPitch = chase(this.leanPitch, clamp(pitch), LEAN_RATE, dt)
  }

  /**
   * Its last hit, as `struck` replicates it: a new one makes it flinch, and is told back. The first
   * word is not news: it may have been hit before it came into view.
   */
  setStruck(struck: { count: number; part: number; amount: number; yaw: number } | undefined): boolean {
    if (!struck) {
      // A new life starts counting again.
      if (this.struckCount !== null) this.struckCount = 0
      return false
    }
    const fresh = this.struckCount !== null && struck.count !== this.struckCount
    this.struckCount = struck.count
    if (fresh) this.flinch(struck.part, struck.yaw, struck.amount)
    return fresh
  }

  /**
   * Kicks the springs for a hit on `part` (`PART_*`, a limb by its `LIMB_*` bit) that came from bearing
   * `from` in the world and took `amount`.
   */
  flinch(part: number, from: number, amount: number) {
    if (this.down || this.gibbed) return
    const kick = Math.min(KICK_MAX, KICK_MIN + amount * KICK_PER_POINT)
    // Where it came from, relative to the way the body faces: 0 ahead, + to its left.
    const rel = wrap(from - (this.bodyYaw ?? 0))
    const ahead = Math.cos(rel)
    const side = Math.sin(rel)
    const s = this.springs
    // Every hit rocks the body away from the blow a little.
    s.tiltX.v -= ahead * kick * 0.12
    s.tiltZ.v += side * kick * 0.12
    if (part === PART_HEAD) {
      s.headX.v -= ahead * kick
      s.headY.v -= side * kick * 0.8
      s.chestX.v -= ahead * kick * 0.3
    } else if (part === LIMB_ARM_L || part === LIMB_ARM_R) {
      // The struck shoulder is knocked back, twisting the chest that way.
      const left = part === LIMB_ARM_L
      ;(left ? s.armL : s.armR).v += kick
      s.chestY.v += (left ? -1 : 1) * kick * 0.4
    } else if (part === LIMB_LEG_L || part === LIMB_LEG_R) {
      // The knee buckles and the body drops onto it.
      ;(part === LIMB_LEG_L ? s.legL : s.legR).v += kick
      this.crouch = Math.max(this.crouch, Math.min(0.6, amount / 60))
      s.chestX.v += kick * 0.3
    } else {
      s.chestX.v -= ahead * kick * 0.7
      s.chestY.v -= side * kick * 0.4
      s.chestZ.v += side * kick * 0.4
    }
  }

  /** Steps the hit springs and bends the bones by them. */
  private react(dt: number) {
    for (const spring of Object.values(this.springs)) spring.step(dt)
    const s = this.springs
    this.turn(this.chest, s.chestX.x, AXIS_X)
    this.turn(this.chest, s.chestY.x, AXIS_Y)
    this.turn(this.chest, s.chestZ.x, AXIS_Z)
    this.turn(this.neck, s.headX.x * 0.4, AXIS_X)
    this.turn(this.head, s.headX.x * 0.6, AXIS_X)
    this.turn(this.head, s.headY.x, AXIS_Y)
    const [upperL, upperR, thighL, thighR] = this.limbBones
    const [, , shinL, shinR] = this.lowerLimbs
    this.turn(upperL ?? null, s.armL.x, AXIS_X)
    this.turn(upperR ?? null, s.armR.x, AXIS_X)
    // A buckled knee: the shin folds back and the thigh comes forward.
    this.turn(thighL ?? null, -s.legL.x * 0.5, AXIS_X)
    this.turn(shinL ?? null, s.legL.x, AXIS_X)
    this.turn(thighR ?? null, -s.legR.x * 0.5, AXIS_X)
    this.turn(shinR ?? null, s.legR.x, AXIS_X)
  }

  /**
   * Sits the character in a vehicle seat: its head on `head` (world), the body turned with the
   * vehicle's `rotation`, and the chest twisted towards `yaw` and leaning with `pitch`, where it aims.
   */
  seat(head: Vector3, rotation: Quaternion, yaw: number, pitch: number, dt: number, standing = false, door: DoorStep | null = null) {
    this.position.copy(head)
    const sat = this.seated
    this.seated = true
    this.pitch = pitch
    this.fadeFlash(dt)
    if (!this.shown || this.gibbed) return this.unlayer()

    // Getting in or out by a door: how far through it, eased between the snapshots that say, and
    // taken as it is when it starts (getting in starts outside, at 1).
    const stepping = door !== null && door.step > 0
    // Far off and sitting still in the seat, the pose waits for a later frame as it does on foot
    // (`skipsFrame`); the body still goes where the vehicle takes it.
    const posed = !(sat && this.placed && !stepping && this.skipsFrame())
    if (posed) {
      dt += this.unposed
      this.unposed = 0
    } else this.unposed += dt
    if (posed) this.sit(rotation, yaw, dt, standing, stepping ? door : null)
    const forward = SCRATCH.forward.set(0, 0, -1).applyQuaternion(rotation)

    // The model faces +Z; the vehicle's nose is its -Z.
    this.object.quaternion.copy(rotation).multiply(SCRATCH.turn.setFromAxisAngle(AXIS_Y, Math.PI))
    const up = SCRATCH.axis.set(0, 1, 0).applyQuaternion(rotation)
    this.object.position.copy(head).addScaledVector(up, -(standing && !stepping ? STAND_HEAD : SIT_HEAD)).addScaledVector(forward, SIT_HEAD_BACK)
    if (stepping) {
      // The clip rises from the seat itself; the body is moved out to the door's spot level with the
      // seat, mostly while it ducks under the roof in the middle of the climb.
      const out = SCRATCH.out.copy(door.spot).sub(this.object.position)
      out.addScaledVector(up, -out.dot(up))
      const t = Math.min(1, Math.max(0, (this.stepShown - STEP_ACROSS[0]) / (STEP_ACROSS[1] - STEP_ACROSS[0])))
      this.object.position.addScaledVector(out, t * t * (3 - 2 * t))
    }
    this.placed = true
    this.object.visible = this.shown && !this.gibbed
    if (posed && this.layered) this.holdGrip()
    if (posed) this.settle(!this.layered)
  }

  /**
   * The seated pose itself: the clips blended to sitting, or to the climb in or out by `door`, and the
   * body turned after the aim. `rotation` is the vehicle's.
   */
  private sit(rotation: Quaternion, yaw: number, dt: number, standing: boolean, door: DoorStep | null) {
    const stepping = door !== null
    this.stepShown = !stepping ? 0 : this.stepShown === 0 ? door.step : chase(this.stepShown, door.step, 1.5 / STEP_OUT_S, dt)
    // Every other clip gives way to sitting, or standing still for a seat stood in, in the stance of the item in hand.
    // Climbing in or out, the climb is all there is: it starts as sitting does and ends as standing does.
    const pose = stepping ? (door.side < 0 ? 'car_out' : 'car_out_r') : standing ? 'idle' : 'sit'
    const sit = this.clip(pose)
    let sum = 0
    this.playing.add(sit)
    for (const name of this.playing) {
      const next = stepping ? (name === sit ? 1 : 0) : chase(this.weights.get(name) ?? 0, name === sit ? 1 : 0, BLEND_RATE, dt)
      this.weights.set(name, next)
      sum += next
    }
    if (sum > 0) for (const name of this.playing) this.weights.set(name, this.weights.get(name)! / sum)
    const clip = this.actions.get(sit)
    if (clip && !stepping) this.idleTime = (this.idleTime + dt) % clip.clip.duration
    for (const name of this.playing) {
      const w = this.weights.get(name)!
      if (w < FADED && name !== sit) {
        this.fade(name)
        continue
      }
      const action = this.actions.get(name)
      if (!action) continue
      action.enabled = w > 0.0005 || name === sit
      action.weight = w
      if (stepping && name === sit) action.time = this.stepShown * (action.clip.duration - 1e-4)
      else if (name.endsWith(pose)) action.time = this.idleTime
    }
    this.overlay(0, dt)
    this.animator.update(dt)
    const near = this.nearCamera()
    this.smooth(near, dt)
    this.feet.reset()
    this.head?.scale.setScalar(this.headless ? 0.001 : 1)
    // From the neck down, so what was the head folds onto the top of the chest rather than up into the view.
    this.neck?.scale.setScalar(this.eyesInside ? 0.001 : 1)
    this.showArmsOnly(false)
    this.hideLimbs()
    this.stepKick(dt)
    this.aim(dt)

    // The legs stay with the seat; the waist and chest turn towards the aim, as far as a body turns.
    const forward = SCRATCH.forward.set(0, 0, -1).applyQuaternion(rotation)
    const facing = Math.atan2(-forward.x, -forward.z)
    // Climbing out, the body turns as the climb has it, not after the aim.
    const twist = stepping ? 0 : Math.max(-SIT_TWIST, Math.min(SIT_TWIST, Math.atan2(Math.sin(yaw - facing), Math.cos(yaw - facing))))
    this.turn(this.spine, twist * SIT_SPINE, AXIS_Y)
    this.turn(this.chest, twist * (1 - SIT_SPINE), AXIS_Y)
  }

  /** Fades a hit's whitening. */
  private fadeFlash(dt: number) {
    if (this.flashLeft <= 0) return
    this.flashLeft = Math.max(0, this.flashLeft - dt)
    // Faint: the wound is what shows where it was hit; this only says it was.
    const glow = (this.flashLeft / HIT_FLASH) * 0.35
    for (const material of [this.outfit, this.kit, this.skin]) {
      material.emissive.set(glow, glow, glow)
      material.needsUpdate()
    }
  }

  private place(yaw: number) {
    // Lying down, the centre is already lower; the pivot goes back up to the ground the feet stand on,
    // and back along the body, so it lies over the centre rather than ahead of it.
    const back = LIE_BACK * this.lie
    this.object.position.set(this.position.x + Math.sin(yaw) * back, this.position.y - FOOT_OFFSET + (STAND_CENTRE - PRONE_CENTRE) * this.lie, this.position.z + Math.cos(yaw) * back)
    // The model faces +Z; the game's yaw 0 faces -Z.
    // Set all three: a ragdoll leaves its pitch and roll in the Euler angles, and `rotation.y` alone
    // would keep them, leaving a respawned player tilted.
    this.object.rotation.set(0, yaw + Math.PI, 0, 'YXZ')
    // Leaning into a turn or a change of speed, and rocked by a hit, about the feet: the model's +Z is
    // ahead, so a turn about its +X tips it forward and one about its +Z to its right.
    // On skis the body goes with the slope. Rising ground tips the model's nose (+Z ahead) up: a negative turn about +X.
    const tipX = this.leanPitch + this.springs.tiltX.x * 0.5 - this.ski * (1 - this.herring) * Math.atan(this.skiRise)
    const tipZ = this.leanRoll + this.springs.tiltZ.x * 0.5
    if (tipX !== 0 || tipZ !== 0) {
      this.object.quaternion.multiply(SCRATCH.turn.setFromAxisAngle(AXIS_X, tipX)).multiply(SCRATCH.q.setFromAxisAngle(AXIS_Z, tipZ))
    }
    if (this.diveTilt !== 0) {
      // A diver tips about the middle of the body, where the diving clips hold it, not about the feet.
      const middle = SCRATCH.axis.set(0, FOOT_OFFSET, 0).applyQuaternion(this.object.quaternion)
      this.object.position.add(middle)
      this.object.quaternion.multiply(SCRATCH.turn.setFromAxisAngle(AXIS_X, this.diveTilt))
      this.object.position.sub(middle.set(0, FOOT_OFFSET, 0).applyQuaternion(this.object.quaternion))
    }
    this.placed = true
    this.object.visible = this.shown && !this.gibbed
  }

  /**
   * The killing blow throws the body at `velocity` (m/s), and its head `head` faster still: its ragdoll
   * takes the throw when it is made, or at once if it already is (`takeThrow`).
   */
  throwBody(velocity: [number, number, number], head: [number, number, number] = [0, 0, 0]) {
    this.thrown = { velocity, head }
  }

  /** The killing blow's throw, if one is waiting for its ragdoll; it is taken only once. */
  takeThrow(): { velocity: [number, number, number]; head: [number, number, number] } | null {
    const thrown = this.thrown
    this.thrown = null
    return thrown
  }

  /**
   * The limbs it has lost now, from its `limbs` (`LIMB_*`; the bleeding bits above are ignored), and
   * which of them are new since it was last told: none the first time, or once it is in pieces. The
   * round that kills can take a limb too, so a body lying dead still loses one.
   */
  setLimbs(wire: number): number {
    const lost = wire & LIMB_ALL
    const gained = this.limbsKnown && !this.gibbed ? lost & ~this.lostLimbs : 0
    this.lostLimbs = lost
    this.limbsKnown = true
    return gained
  }

  /** The limbs it has lost (`LIMB_*`). */
  get limbs() {
    return this.lostLimbs
  }

  /**
   * Pins world `point` (on the body as it stands now) to the bone it lies on: the function returned
   * gives where that spot is from then on, as the body moves, bends and falls, into `out`.
   */
  pin(point: Vector3): (out?: Vector3) => Vector3 {
    this.object.updateWorldMatrix(true, true)
    let nearest: Node | null = null
    let best = Infinity
    const a = new Vector3()
    const b = new Vector3()
    for (const [bone, end] of this.woundBones) {
      bone.getWorldPosition(a)
      if (end) end.getWorldPosition(b)
      else bone.localToWorld(b.set(0, HEAD_LENGTH, 0))
      const distance = toSegment(point, a, b)
      if (distance < best) {
        best = distance
        nearest = bone
      }
    }
    if (!nearest) {
      const offset = point.clone().sub(this.position)
      return (out = new Vector3()) => out.copy(this.position).add(offset)
    }
    const bone = nearest
    const local = bone.worldToLocal(point.clone())
    return (out = new Vector3()) => {
      this.object.updateWorldMatrix(true, true)
      return bone.localToWorld(out.copy(local))
    }
  }

  /** Whether a ragdoll is driving it. */
  get ragdolled() {
    return this.ragdoll !== null
  }

  /**
   * What a ragdoll of it as it stands now is made of (`ClientSim.spawnRagdoll`): each part's segment,
   * six numbers from one joint to the next, and its right in the world, the way elbows and knees bend.
   */
  ragdollSegments(): { segments: Float32Array; side: [number, number, number] } {
    return ragdollSegments(this.object, this.bones, HEAD_LENGTH, this.position)
  }

  /**
   * Hands it over to a ragdoll whose parts are at `pose` (`ClientSim.ragdollPose`), made from
   * `ragdollSegments` a moment ago: from now on `driveRagdoll` poses it, until `endRagdoll`.
   */
  startRagdoll(pose: ArrayLike<number>) {
    this.drawNear()
    this.ragdoll = carry(this.object, this.bones, pose)
    this.rising = null
    this.still = false
  }

  /** Whether it lies dead as its ragdoll left it (`freezeRagdoll`). */
  get frozen() {
    return this.still
  }

  /**
   * Dead and lying still: the ragdoll lets go and the bones keep the pose it left, costing nothing,
   * until it respawns.
   */
  freezeRagdoll() {
    if (!this.ragdoll) return
    this.ragdoll = null
    this.still = true
  }

  /** Poses it as its ragdoll's parts are now (`ClientSim.ragdollPose`). */
  driveRagdoll(pose: ArrayLike<number>) {
    if (!this.ragdoll || pose.length < RAGDOLL_SEGMENTS.length * RAGDOLL_POSE) return
    // The model's root goes along over the pelvis, so it is drawn where the body is.
    this.object.position.set(pose[0]!, pose[1]! - STAND_CENTRE, pose[2]!)
    this.position.set(pose[0]!, pose[1]!, pose[2]!)
    this.seated = false
    this.object.updateWorldMatrix(true, true)
    drive(this.ragdoll, pose)
  }

  /**
   * The ragdoll lets go. Alive, it gets up: off its back or its belly, whichever it lies on, facing
   * the way its body lies, easing out of the pose the ragdoll left. Otherwise (a respawn) it is simply
   * let go.
   */
  endRagdoll(rise = true) {
    const ragdoll = this.ragdoll
    if (!ragdoll) return
    this.ragdoll = null
    if (!rise || this.down) return
    const { from, faceUp } = letGo(this.object, this.bones, ragdoll)
    const head = (this.bones.get('head') ?? this.object).getWorldPosition(new Vector3())
    const hips = (this.bones.get('hips') ?? this.object).getWorldPosition(new Vector3())
    // On its back the clip starts with the head behind it; on its belly, ahead.
    const along = head.sub(hips).setY(0).multiplyScalar(faceUp ? -1 : 1)
    if (along.lengthSq() > 1e-4) this.bodyYaw = Math.atan2(-along.x, -along.z)
    const clip = faceUp ? 'getup_back' : 'getup_front'
    if (!this.actions.has(clip)) return
    this.rising = { clip, time: 0, from }
  }

  /** Gives `bone` the world transform `world`, keeping its scale, and carries it to its children. */
  private setWorld(bone: Node, world: Matrix4) {
    setWorld(bone, world)
  }

  /** `node`'s rotation in the world. */
  private worldRotation(node: Node): Quaternion {
    return worldRotation(node)
  }

  /** Where the stump of `limb` (a `LIMB_*` bit) is in the world: the elbow or the knee. */
  stump(limb: number, out = new Vector3()): Vector3 {
    const bone = this.lowerLimbs[Math.log2(limb)]
    if (!bone) return out.copy(this.position)
    this.object.updateWorldMatrix(true, true)
    return bone.getWorldPosition(out)
  }

  /**
   * Seen from its own eyes on foot, only the forearms, the hands and what they hold are drawn
   * (`SkinnedMesh.hiddenBones`): a body posed to be seen from behind folds and clips about an eye inside
   * it. The lamp on its head is not drawn either, though its beam still shines.
   */
  private showArmsOnly(on: boolean) {
    if (this.headlamp) this.headlamp.root.visible = !on
    if (on === this.armsOnly) return
    this.armsOnly = on
    for (const mesh of this.skinned) mesh.hiddenBones = on ? armsOnlyMask(mesh) : null
  }

  /**
   * Cuts each lost limb short: its upper arm or thigh is squashed along its length (a bone runs along
   * its own y) to the stub it keeps, what hung below folds to nothing into the stub's end, and the
   * end, its bone, grows there, unsquashed. A lost head goes with its neck, at the neck's root. The gun is
   * skinned to the right hand, so it goes with the right forearm, as the Quest has it.
   */
  private hideLimbs() {
    for (let i = 0; i < 4; i++) {
      const lost = (this.lostLimbs & (1 << i)) !== 0
      const stub = lost ? this.stubs[i]! : 1
      this.limbBones[i]?.scale.set(1, stub, 1)
      this.lowerLimbs[i]?.scale.setScalar(lost ? 0.001 : 1)
      const end = this.stumpEnds[i]
      if (!end) continue
      end.position.copy(this.endsAt[i]!).multiplyScalar(1 / stub)
      if (lost) end.scale.set(1, 1 / stub, 1)
      else end.scale.setScalar(0)
    }
    if (this.headless) this.neck?.scale.setScalar(0.001)
    this.stumpEnds[4]?.scale.setScalar(this.headless ? 1 : 0)
  }

  /** The head is gone (it is thrown separately, see `shatter`). */
  decapitate() {
    this.headless = true
  }

  /**
   * Blows the body apart: hides it and returns its limbs where they are now, ready to throw. With
   * `only`, just those limbs come off (a head), and the body stays.
   */
  shatter(only?: readonly string[]): { key: string; object: Group }[] {
    const pieces: { key: string; object: Group }[] = []
    this.object.updateWorldMatrix(true, true)
    this.object.traverse((node) => {
      // Only the body worn breaks up: not the guns, nor the looks and the cap it does not wear.
      if (!(node instanceof SkinnedMesh) || node.name.startsWith('weapon_') || !this.isShown(node)) return
      const mesh = node
      let limbs = this.crowd.limbs.get(mesh.geometry)
      if (!limbs) this.crowd.limbs.set(mesh.geometry, (limbs = splitLimbs(mesh)))
      for (const limb of limbs) {
        if (only && !only.includes(limb.key)) continue
        // A limb already off has been thrown.
        if (!only && this.lostLimbs & limbBit(limb.key)) continue
        const object = poseLimb(mesh, limb)
        if (object) pieces.push({ key: limb.key, object })
      }
    })
    if (!only) {
      this.gibbed = true
      this.object.visible = false
    }
    return pieces
  }

  /** Whether `node` is shown, as far up as the character's own root. */
  private isShown(node: Node): boolean {
    let at: Node | null = node
    for (; at && at !== this.object; at = at.parent) if (!at.visible) return false
    // A body not worn is out of the model altogether.
    return at === this.object
  }

  /** Leans the torso (and the rifle it carries) with the camera pitch, followed a moment late, and the last shot's kick. */
  private aim(dt: number) {
    if (this.down) return
    const pitch = this.aimPitch.step(this.pitch, dt)
    // Falling flat or hanging in the harness, there is nothing to aim.
    // A golfer's look is down at the ball, which the swing clip already has.
    // A swimmer has nothing in hand, and the strokes hold the body as it swims.
    const held = (1 - Math.max(this.fall, this.hang)) * (1 - this.golf) * (1 - this.wet)
    // Up at the eye the head rides the stock, so the chest takes the whole pitch and the neck none.
    const up = this.raised
    const look = -pitch * held
    const rock = -this.kicked.rock * this.kickScale * held
    this.turn(this.spine, look * (AIM_SPINE + (RAISED_SPINE - AIM_SPINE) * up) + rock * AIM_SPINE, AXIS_X)
    this.turn(this.chest, look * (AIM_CHEST + (RAISED_CHEST - AIM_CHEST) * up) + rock * AIM_CHEST, AXIS_X)
    this.turn(this.neck, -pitch * AIM_NECK * (1 - up) * held, AXIS_X)
  }

  /** Rotates a bone about `axis` in model space: X bends it forward and back, Y turns it. */
  private turn(bone: Node | null, angle: number, axis: Vector3) {
    if (!bone || Math.abs(angle) < 1e-4) return
    // The bone's parent frame relative to the model root, to carry the model-space axis down into it.
    const parent = SCRATCH.parent.identity()
    for (let node = bone.parent; node && node !== this.object; node = node.parent) {
      parent.premultiply(SCRATCH.q.set(node.quaternion.x, node.quaternion.y, node.quaternion.z, node.quaternion.w))
    }
    SCRATCH.axis.copy(axis).applyQuaternion(parent.invert())
    bone.quaternion.premultiply(SCRATCH.q.setFromAxisAngle(SCRATCH.axis, angle))
  }

  /**
   * An ape's hand has `part` of it (a `LIMB_*`, or `PART_HEAD`) at `to` in the world (APE.md): after
   * `update` has posed it, the arm or leg is bent so its hand or foot is at `to`, and the head is
   * drawn after a hand that has left it. With `stretch`, a limb too short to reach is stretched until
   * it does, and the neck with the head: the pull that shows before it comes off. The body itself is
   * the hand's to carry, and nothing is done for it.
   */
  pull(part: number, to: Vector3, stretch: boolean) {
    if (!this.object.visible || this.ragdoll || this.still || this.down) return
    if (part === PART_HEAD) {
      if (stretch) this.pullHead(to)
    } else this.pullLimb(part, to, stretch)
    // Far off it is drawn with the crowd, from the pose taken when it was posed: taken again.
    if (this.far) this.crowd.far?.pose(this.farBones, this.farSkin)
  }

  private pullLimb(part: number, to: Vector3, stretch: boolean) {
    const names = PULLED[part]
    if (!names || this.lostLimbs & part) return
    const [root, mid, end] = names.map((name) => this.bones.get(name))
    if (!root || !mid || !end) return
    const { a, b, c, bend, rootTurn, midTurn } = PULL
    this.object.updateWorldMatrix(true, true)
    root.getWorldPosition(a)
    mid.getWorldPosition(b)
    end.getWorldPosition(c)
    const length = a.distanceTo(b) + b.distanceTo(c)
    // A straight arm bends its elbow down, and a straight leg its knee ahead (the model's +Z).
    if (part & LIMB_ARMS) bend.set(0, -1, 0)
    else bend.set(0, 0, 1).applyQuaternion(this.object.quaternion)
    twoBone(a, b, c, to, bend, rootTurn, midTurn)
    turnWorld(mid, midTurn)
    turnWorld(root, rootTurn)
    const by = Math.min(a.distanceTo(to) / Math.max(length, 1e-6), STRETCH_MAX)
    if (stretch && by > 1) this.stretch(root, end, by)
    root.updateWorldMatrix(false, true)
  }

  private pullHead(to: Vector3) {
    const { neck, head } = this
    if (!neck || !head || this.headless) return
    const { a, b, c, rootTurn } = PULL
    this.object.updateWorldMatrix(true, true)
    neck.getWorldPosition(a)
    head.getWorldPosition(b)
    // The middle of the head is what the hand has, half its length up from where it joins the neck.
    head.localToWorld(c.set(0, HEAD_LENGTH / 2, 0))
    const gap = c.distanceTo(to)
    const before = a.distanceTo(b)
    if (gap <= HEAD_SLACK || before < 1e-6) return
    // The head goes after the hand until it is in it again; the neck turns to carry it there, and gives.
    const moved = c.subVectors(to, c).multiplyScalar(1 - HEAD_SLACK / gap).add(b)
    const after = Math.min(a.distanceTo(moved), Math.max(before, NECK_MAX))
    rootTurn.setFromUnitVectors(b.sub(a).normalize(), moved.sub(a).normalize())
    turnWorld(neck, rootTurn)
    if (after > before) this.stretch(neck, head, after / before)
    neck.updateWorldMatrix(false, true)
  }

  /**
   * Stretches bone `root` and what hangs off it `by` times along its length (a bone's +Y), and keeps
   * `end`, the bone at the far end, its own size as near as its turn from `root` lets it.
   */
  private stretch(root: Node, end: Node, by: number) {
    root.scale.y *= by
    // Which of the end's own axes lies most along the stretch: where its parent is straight on from the root, as a pulled limb is.
    const along = SCRATCH.axis.set(0, 1, 0).applyQuaternion(SCRATCH.q.copy(end.quaternion).invert())
    const [x, y, z] = [Math.abs(along.x), Math.abs(along.y), Math.abs(along.z)]
    if (y >= x && y >= z) end.scale.y /= by
    else if (x >= z) end.scale.x /= by
    else end.scale.z /= by
    this.stretched.push(root, end)
  }

  /** Lets the bones `pull` stretched back to their size, the lost ones to nothing again. */
  private unstretch() {
    if (this.stretched.length === 0) return
    for (const bone of this.stretched) bone.scale.setScalar(1)
    this.stretched.length = 0
    this.hideLimbs()
    this.head?.scale.setScalar(this.headless ? 0.001 : 1)
  }

  /** Kicks the gun back and up (`KICKS`); call when this player fires. */
  fire() {
    this.kicked = KICKS[this.item] ?? KICK_OTHER
    this.kickSpeed = KICK_START
  }

  /** Whether aim is held: a gun is brought up to the eye (`AIM_CLIP`). */
  set aiming(on: boolean) {
    this.aimHeld = on
  }

  get aiming() {
    return this.aimHeld
  }

  /** How far the item is up at the eye, 0 to 1: for tests and debugging. */
  get raisedShown() {
    return this.raised
  }

  /** How far through reloading the gun in hand, 0 to 1, or null when not reloading (`RELOAD_CLIP`). */
  set reload(progress: number | null) {
    this.reloading = progress === null ? null : Math.min(Math.max(progress, 0), 1)
  }

  /**
   * Whether the gun in hand is being reloaded, and how far, 0 to 1, where that is known (the local
   * player's own, from the server). Between what is known the reload runs on by itself over the gun's
   * `reloadTicks` (twice that with an arm gone), so it moves smoothly and a remote soldier's, known only
   * as a flag, is played from when it began; a known progress far from it puts it right.
   */
  reloadOn(active: boolean, known: number | null = null) {
    if (!active) this.reloading = null
    else if (this.reloading === null) this.reloading = known ?? 0
    else if (known !== null && Math.abs(known - this.reloading) > RELOAD_SLIP) this.reloading = known
  }

  /** Runs a reload on by `dt` seconds, over as long as the gun in hand takes. */
  private runReload(dt: number) {
    if (this.reloading === null) return
    const ticks = itemDef(this.item)?.reloadTicks ?? 0
    if (ticks <= 0) return
    const seconds = (ticks * (this.lostLimbs & (LIMB_ARM_L | LIMB_ARM_R) ? ONE_ARM_RELOAD : 1)) / TICK_RATE
    const before = this.reloading
    // Held just short of the end until the server says it is done.
    this.reloading = Math.min(this.reloading + dt / seconds, 1 - 1e-3)
    const clip = RELOAD_CLIP[this.item]
    for (const [phase, sound] of (clip && RELOAD_SOUNDS[clip]) || []) if (before < phase && this.reloading >= phase) this.handlings.push(sound)
  }

  /** The sounds of the gun being worked that have come due since this was last asked (`RELOAD_SOUNDS`). */
  takeHandling(): GunHandling[] {
    return this.handlings.splice(0)
  }

  get reload(): number | null {
    return this.reloading
  }

  /**
   * Swings the golf club in hand through, or throws the disc in hand; call when this player strikes.
   * `fromTop` for a swing first heard of as it strikes (another player's throw, whose disc is already in
   * the air): it is played from the top, with no wind-up.
   */
  swing(fromTop = false) {
    if (this.swingTime >= 0 && this.swingTime < 0.3) return
    this.swungFrom = this.clubHeld > 0 ? this.golfPhase : fromTop ? TOP_PHASE : 0
    this.swingTime = 0
    this.clubHeld = 0
  }

  /** The `golf_swing` phase to hold the club at while the swing is being made (`golfclub.backswingPhase`, `downswingPhase`); 0 at the address. */
  set clubPose(phase: number) {
    if (this.swingTime < 0) this.clubHeld = phase
  }

  /** Whether it holds a golf club or a disc as one: on its feet, not on skis. */
  private get golfer() {
    const kind = itemDef(this.item)?.kind
    return (kind === 'club' || kind === 'disc') && !this.onSkis && !this.handsUp
  }

  /** Whether what it would swing is a disc, to throw. */
  private get thrower() {
    return itemDef(this.item)?.kind === 'disc'
  }

  /** Moves the swing on: the clip's phase from the charge, or from how far the swing has got. */
  private swingOn(dt: number) {
    if (this.swingTime >= 0) {
      this.swingTime += dt
      if (this.swingTime >= swingLength(this.swungFrom)) {
        // The clip ends at the address it starts from: go back to its start rather than easing there,
        // which would play the whole swing backwards.
        this.swingTime = -1
        this.golfPhase = 0
        return
      }
    }
    this.golfPhase = this.swingTime >= 0 ? swingPhase(this.swingTime, this.swungFrom) : chase(this.golfPhase, this.clubHeld, 12, dt)
  }

  /** The clip for `base` in the stance being held. */
  private clip(base: string) {
    const known = CLIP_OF[this.stance]
    let name = known.get(base)
    if (name === undefined) known.set(base, (name = PREFIX[this.stance] + base))
    return name
  }

  /** Shows the weapon in hand and hides the rest. */
  private showWeapon() {
    // Two items may share a mesh, so hide them all before showing the one in hand.
    for (const mesh of this.weapons.values()) mesh.visible = false
    for (const mag of this.mags.values()) {
      mag.inGun.visible = false
      if (mag.loose) mag.loose.visible = false
    }
    const mesh = this.weapons.get(this.item)
    // The poles fill both hands: on skis the weapon shows only instead of them.
    if (mesh) mesh.visible = !this.handsUp && (!this.onSkis || this.gunUp)
    this.showMags()
    const golf = itemDef(this.item)?.kind === 'club'
    if (golf && this.clubItem !== this.item && this.gunHand) {
      this.club?.removeFromParent()
      // Along the hand, as the swing clip lays the hand along the club.
      this.club = buildClub(this.item)
      this.gunHand.add(this.club)
      this.clubItem = this.item
      this.swingTime = -1
      this.clubHeld = 0
    }
    if (this.club) this.club.visible = golf && !this.handsUp && !this.onSkis
    const throws = itemDef(this.item)?.kind === 'disc'
    if (throws && this.discItem !== this.item && this.gunHand) {
      this.disc?.removeFromParent()
      // Gripped by its rim: flat across the palm, its middle out past the fingers.
      this.disc = buildDisc(this.item)
      this.disc.position.set(...DISC_IN_HAND)
      this.disc.rotation.set(...DISC_TURNED)
      this.gunHand.add(this.disc)
      this.discItem = this.item
      this.swingTime = -1
      this.clubHeld = 0
    }
    if (this.disc) this.disc.visible = throws && !this.handsUp && !this.onSkis
  }

  /** Drawn as a zombie (`KIND_ZOMBIE`): rags, grey-green skin, and its own clips standing and walking. */
  set zombie(on: boolean) {
    if (on === this.undead) return
    this.undead = on
    this.dress()
    if (!on) this.clawTime = -1
  }

  get zombie() {
    return this.undead
  }

  /**
   * A zombie climbing out of its grave (`STANCE_RISE`): the climb plays out from where the server
   * starts saying so, and once it stops the zombie's own clips take over again.
   */
  set graveRise(on: boolean) {
    if (on && this.graveTime < 0) this.graveTime = 0
    else if (!on) this.graveTime = -1
  }

  get graveRise() {
    return this.graveTime >= 0
  }

  /** A zombie reaching back to claw (`FLAG_CLAWING`): each time the server starts saying so, the claw plays out once. */
  set clawing(on: boolean) {
    if (on && !this.clawSaid) this.clawTime = 0
    this.clawSaid = on
  }

  /**
   * A zombie's own share of `targets`: its standing and walking clips take over the stance's, and a
   * claw takes over the standing body while it plays. Crawling, falling and dying stay the soldier's.
   */
  private zombieTargets(targets: Map<string, number>, standing: number, speed: number, dt: number) {
    let idle = 0
    let walk = 0
    for (const [name, weight] of targets) {
      const base = name.replace(STANCE_PREFIX, '')
      if (base === 'idle') idle += weight
      else if (base.startsWith('walk_') || base.startsWith('run_')) walk += weight
      else continue
      targets.set(name, 0)
    }
    if (this.clawTime >= 0) {
      this.clawTime += dt
      if (this.clawTime >= ZOMBIE_CLAW_TIME) this.clawTime = -1
    }
    const claw = this.clawTime >= 0 && !this.down ? standing : 0
    targets.set('zombie_idle', idle * (1 - claw))
    targets.set('zombie_walk', walk * (1 - claw))
    targets.set('zombie_claw', claw)
    const walkClip = this.actions.get('zombie_walk')
    if (walkClip) {
      const before = this.shamble
      this.shamble = (this.shamble + (dt * speed) / (ZOMBIE_WALK_SPEED * walkClip.clip.duration)) % 1
      // A zombie drags its feet down heavily, twice a shamble.
      if (speed > 0.2 && (crossed(before, this.shamble, FOOTFALLS[0]) || crossed(before, this.shamble, FOOTFALLS[1]))) this.steps.push(0.7)
    }
  }

  set surrendering(on: boolean) {
    if (on === this.handsUp) return
    this.handsUp = on
    this.showWeapon()
  }

  /** The item in hand (`ITEM_*`, 0 for none): picks the weapon drawn and how the arms hold it. */
  set held(item: number) {
    if (item === this.item) return
    this.item = item
    this.stance = itemDef(item)?.stance ?? 'free'
    this.showGear()
  }

  get held() {
    return this.item
  }

  /** The sights of the gun in hand (`SIGHTS`), or undefined when it has none. */
  private sights() {
    const mesh = WEAPON_MESH[this.item]
    return mesh === undefined ? undefined : SIGHTS[mesh]
  }

  /**
   * Where the eye is behind the sights of the gun in hand, for a look along `forward` with `up` square
   * to it (unit vectors), into `out`, and how far the gun is up at the eye beyond its ready hold, 0 to 1;
   * null when nothing with sights is in hand or it is not up at all.
   */
  sightEye(forward: Vector3, up: Vector3, out = new Vector3()): { at: Vector3; share: number } | null {
    const sights = this.sights()
    const share = this.ready < 1 ? Math.max(0, (this.raised - this.ready) / (1 - this.ready)) : 0
    if (!sights || share <= 0 || !this.muzzle(out)) return null
    const left = SCRATCH.axis.crossVectors(up, forward)
    out.addScaledVector(forward, -sights.back).addScaledVector(up, sights.up).addScaledVector(left, sights.left)
    return { at: out, share }
  }

  /** Where the gun in hand ends, in the world; null while hidden or when nothing is held that shoots. */
  muzzle(out = new Vector3()): Vector3 | null {
    const bone = this.muzzleBones.get(this.item)
    if (!this.shown || !bone) return null
    this.object.updateWorldMatrix(true, true)
    return bone.getWorldPosition(out)
  }

  /** Whether it wears skis. */
  set skis(on: boolean) {
    if (on === this.onSkis) return
    this.onSkis = on
    if (on && !this.gear) {
      const ski = (name: string) => {
        const group = buildSki()
        this.bones.get(name)?.add(group)
        return group
      }
      const pole = (name: string) => {
        const group = buildPole()
        this.bones.get(name)?.add(group)
        return group
      }
      this.gear = { skis: [ski('foot_L'), ski('foot_R')], poles: [pole('hand_L'), pole('hand_R')] }
    }
    this.showGear()
  }

  get skis() {
    return this.onSkis
  }

  /** Whether it is poling hard. */
  set skiPoling(on: boolean) {
    this.skiHard = on
  }

  /** Whether what is in hand is up instead of the poles: a gun always, anything else while aiming. */
  private get gunUp() {
    return this.skiAiming || fillsHands(this.item)
  }

  /** Whether aim is held on skis. */
  set skiAim(on: boolean) {
    if (on === this.skiAiming) return
    this.skiAiming = on
    this.showGear()
  }

  private showGear() {
    if (this.gear) {
      for (const ski of this.gear.skis) ski.visible = this.onSkis
      for (const pole of this.gear.poles) pole.visible = this.onSkis && !this.gunUp
    }
    this.showWeapon()
  }

  /** Whether its headlamp is on. */
  set lamp(on: boolean) {
    if (on === this.lampOn) return
    this.lampOn = on
    if (on && !this.headlamp && this.head) {
      this.headlamp = new Headlamp()
      this.headlamp.root.quaternion.copy(this.headRest).invert()
      this.headlamp.root.position.applyQuaternion(this.headlamp.root.quaternion)
      this.head.add(this.headlamp.root)
    }
    if (this.headlamp) this.headlamp.lit = on
  }

  /** The lit headlamp's beam, wherever the head has it pointing this frame, ragdoll included; null when off or gone. */
  lampBeam(): { at: Vector3; direction: Vector3 } | null {
    const lamp = this.headlamp
    if (!lamp || !this.lampOn || this.headless || this.gibbed) return null
    this.object.updateWorldMatrix(true, true)
    lamp.root.getWorldPosition(this.beam.at)
    lamp.root.getWorldQuaternion(SCRATCH.q)
    this.beam.direction.set(0, -LAMP_DIP, 1).normalize().applyQuaternion(SCRATCH.q)
    return this.beam
  }

  /** Whether it carries the backpack on its back. */
  set pack(on: boolean) {
    this.carrying = on
    if (on && !this.backpack) {
      this.backpack = buildBackpack()
      this.object.add(this.backpack)
    }
  }

  /** Whether it carries a delivery's parcel on its back. */
  set parcel(on: boolean) {
    this.bagging = on
    if (on && !this.bag) {
      this.bag = buildParcel()
      this.object.add(this.bag)
    }
  }

  get dead() {
    return this.down
  }

  /** Lying where it fell. */
  set dead(dead: boolean) {
    if (this.down === dead) return
    this.down = dead
    if (!dead) {
      // Respawned: whole again, upright and drawn.
      this.gibbed = false
      this.headless = false
      this.lostLimbs = 0
      this.limbsKnown = false
      this.hideLimbs()
      this.ragdoll = null
      this.still = false
      this.thrown = null
      this.rising = null
      this.graveTime = -1
      for (const spring of Object.values(this.springs)) spring.reset()
      this.struckCount = null
      this.bodyYaw = null
      this.fall = this.hang = 0
      this.head?.scale.setScalar(1)
      this.object.visible = this.shown && this.placed
    }
  }

  /** Hides the character: it sits inside armour, or its own scope is in the way. */
  set hidden(hidden: boolean) {
    this.shown = !hidden
    this.object.visible = this.shown && this.placed && !this.gibbed
  }

  dispose() {
    this.crowd.far?.leave(this)
    this.canopy.dispose()
    this.object.removeFromParent()
    for (const material of [this.outfit, this.kit, this.skin]) {
      this.crowd.outfits.delete(material)
      material.dispose()
    }
    this.crowd.adjust(-1)
  }
}

/**
 * The bones still seen from inside the head on foot: the forearms, the hands, and the grips and muzzles
 * of what they hold. Cut at the elbow, a look straight down finds sleeves ending at the cuff rather than
 * shoulders hanging in the air.
 */
const ARMS_ONLY = /^(forearm|hand|palm|fingers|thumb2?)_[LR]$|^grip|^muzzle_/

/** Each skeleton's `hiddenBones` for showing only the arms (`ARMS_ONLY`), made once. */
const armsOnlyMasks = new WeakMap<readonly Node[], Uint8Array>()

/** Which of `mesh`'s bones are hidden when only the arms are drawn: all but `ARMS_ONLY`. */
function armsOnlyMask(mesh: SkinnedMesh): Uint8Array {
  const bones = mesh.skeleton.bones
  let mask = armsOnlyMasks.get(bones)
  if (!mask) armsOnlyMasks.set(bones, (mask = Uint8Array.from(bones, (bone) => (ARMS_ONLY.test(bone.name) ? 0 : 1))))
  return mask
}
