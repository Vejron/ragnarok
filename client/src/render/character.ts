import { Geometry, Group, Mesh, SkinnedMesh, loadTextures, mat4, parseGlb, type AnimationClip, type DetailLevel, type Material, type Node, type Texture, type XYZ, Matrix4, Quaternion, Vector3 } from '@ragnarok/engine'
import { FAR_CAPACITY, FarCrowd, type FarFigure } from './far'
import { DOLL_LYING, DOLL_MADE, DOLL_MOVING, HANDLINGS, LOCAL, NEWS_ARMS_ONLY, NEWS_BONES, NEWS_DOLL_AT, NEWS_DOLL_PELVIS, NEWS_DOLL_TURN, NEWS_HELD, NEWS_CROUCH, NEWS_DT, NEWS_HANDLING, NEWS_HANDLINGS, NEWS_HERRING, NEWS_LOWERED, NEWS_OFFSET, NEWS_OPS, NEWS_ORIENTATION, NEWS_PACK_Y, NEWS_PARCEL_Z, NEWS_PHASE, NEWS_POLES, NEWS_RAISED, NEWS_READY, NEWS_RELOAD, NEWS_SHOWN, NEWS_SKI_RISE, NEWS_STEP, NEWS_STEPS, OP, OP_PLACE, OP_SCALE, People } from './people'
import { Tell, type People as WasmPeople } from '@/sim/wasm/sim'
import { Canopy } from './canopy'
import { FIGURE, litMaterial } from './lit'
import { loadSurface, plainSurface } from './baked'
import { surfaced } from './models'
import { ITEM_AK5, itemDef, type ItemDef } from '@/sim/items'
import { type Limb, poseLimb, splitLimbs } from './gibs'
import { colorFor } from '@/profile'
import { KIND_CIVILIAN, KIND_COMMANDER, KIND_MEDIC, KIND_OFFICER, LIMB_ALL, LIMB_ARMS, LIMB_ARM_L, LIMB_ARM_R, LIMB_LEG_L, LIMB_LEG_R, PART_HEAD } from '@/net/codec'
import { buildBackpack } from './backpack'
import { buildParcel } from './parcel'
import { Headlamp } from './headlamp'
import { POLE_REACH, SOLE_DROP, buildPole, buildSki } from './skigear'
import { buildDisc } from './disc'
import { buildClub } from './golfclub'
import { smoothstep } from '@/math'
import type { GunHandling } from '@/vehicleaudio'
import { turnWorld, twoBone } from './ik'
import { assetUrl } from '@/assets'
import { PERSON, RAGDOLLS, pickPerson } from './looks'

const PACK_BACK = 0.2

export const MODEL_URL = assetUrl('models/player.glb')

/** A zombie's rags, whatever colour it had, the grey-green of its skin and the dirt its clothes and shoes are dulled with (`looks::figure`). */
const { rags: ZOMBIE_RAGS, skin: ZOMBIE_SKIN, dirt: ZOMBIE_DIRT } = PERSON.zombie

/** What the soldiers' uniform is baked into (`tools/character/uniform.py`): plain until it has loaded. */
export const UNIFORM_SURFACE = plainSurface()

/**
 * What a person wears (`tools/character/people.py`, PEOPLE.md): a soldier's uniform and helmet, its coat
 * in their colour, an army officer's the same with a peaked cap, a civilian's own clothes, a police
 * officer's cap and hi-vis vest or an ambulance medic's vest, the vests painted over their shirts
 * (`Material.vests`).
 */
export type Look = 'soldier' | 'commander' | 'civilian' | 'officer' | 'medic'
/** The model's bodies for each look: a person wears the one picked by their id. */
const BODIES_OF: Record<Look, readonly string[]> = PERSON.people
/** The bodies that are women's: they wear a woman's skin. */
const WOMEN = new Set(PERSON.women)
/** The skin tones, each a skin texture in the model for a man and a woman (`skin_<tone>_<sex>`). */
const TONES = PERSON.tones
/** The colours a civilian's top comes in, picked by id: muted, as people dress. */
const CIVILIAN_TOPS = PERSON.civilianTops
/** The cloth a soldier's coat is dyed for a player's colour that is not worn as it is: the two sides' of a battle. */
const COATS = new Map(PERSON.coats as [number, number][])
/** The spreads a person's body, a civilian's top and their tone are picked by, so they vary apart. */
const SALT = PERSON.salts

/** What a person of entity kind `kind` wears: a soldier's uniform unless they are a civilian, an army officer, a police officer or a medic. */
export function lookOf(kind: number | undefined): Look {
  return kind === KIND_CIVILIAN ? 'civilian' : kind === KIND_COMMANDER ? 'commander' : kind === KIND_OFFICER ? 'officer' : kind === KIND_MEDIC ? 'medic' : 'soldier'
}

/** How the arms hold what is in hand, or `free` with nothing in them: the arms hang and swing. */
type Stance = ItemDef['stance'] | 'free'

/** Clip name prefix per stance, and the weapon mesh each item shows. Mirrors build_character.py. */
const PREFIX: Record<Stance, string> = { rifle: '', pistol: 'pistol_', hold: 'hold_', shoulder: 'shoulder_', free: 'free_' }
const WEAPON_MESH: Record<number, string> = Object.fromEntries(PERSON.weapons as [number, string][])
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
  // Over the top of the scope, a hand's breadth behind it: from here the view goes in behind its lens (`ScopeLens`).
  weapon_ak5: { back: 0.78, up: 0.125, left: 0 },
  weapon_sniper: { back: 1.02, up: 0.115, left: 0 },
  // Over the plain sights, the rear one's notch and the post at the muzzle, far enough back that the bolt is whole in the view.
  weapon_k98: { back: 1.1, up: 0.045, left: 0 },
  // Down the rib to the bead, high enough that the stock, dipping a little to the shoulder, stays under the eye.
  weapon_shotgun: { back: 0.85, up: 0.07, left: 0 },
  weapon_at_rifle: { back: 1.25, up: 0.09, left: 0 },
  // At arm's length.
  weapon_revolver: { back: 0.78, up: 0.03, left: 0 },
}
/**
 * A gun's muzzle bone is `muzzle_<name>` and its magazine `weapon_<name>_mag`, which the build makes
 * for the guns that have them, with a loose copy in the left hand for a reload (`mag_<name>`).
 */
const muzzleOf = (mesh: string) => `muzzle_${mesh.slice('weapon_'.length)}`
/** The phase of `reload` at which the new magazine goes into the gun (the build's `MAG_IN`, as `client_core::figure::gait` has it). */
export const MAG_IN = 0.65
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

/**
 * Within this far of the camera, metres (`animationFocus`, a scope's zoom counting as near), a character
 * gets the runtime layer (`client_core::figure::ik`, laid in the WASM): feet on the ground, the left hand
 * on the gun, the jumps smoothed out. Further off nobody sees it.
 */
const LAYER_RANGE = 40

/** How far a herringbone splays each ski out from straight ahead, radians. */
const HERRING_SPLAY = 0.52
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

/**
 * Height of the head's middle above the model's origin in the `sit` clip, as the build script prints
 * it (`HEAD sit`, the head's middle). A seated player
 * is placed so their head lands on the seat's head point.
 */
export const SIT_HEAD = PERSON.sitHead

/** Someone getting in or out of a seat by its door (VEHICLES.md#doors): how far through it (`Seated.step`), which way it opens (-1 left), and where they stand once out, in the world. */
export interface DoorStep {
  step: number
  side: number
  spot: Vector3
}

export interface CharacterAsset {
  scene: Node
  clips: Map<string, AnimationClip>
  /** The skins people wear, by name (`skin_<tone>_<sex>`); empty where images cannot be decoded (the specs). */
  skins: Map<string, Texture>
  /** Every texture the model's materials are drawn by, to free with it. */
  textures: Texture[]
  /**
   * The file itself, which the far crowd's poses in the WASM read the skeleton and clips from
   * (`Crowd.posed`), and let go of once they have.
   */
  bytes: Uint8Array | null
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
    const { name, map } = node.material
    node.material = litMaterial({ vertexColors: true, name, map, vests: true, ...FIGURE, ...surfaced(name === 'uniform' ? UNIFORM_SURFACE : null) })
    node.castShadow = true
  })
  return { scene: gltf.scene, clips: new Map(gltf.clips.map((clip) => [clip.name, clip])), skins, textures: [...textures.values()], bytes: new Uint8Array(data) }
}

export async function loadCharacter(url = MODEL_URL): Promise<CharacterAsset> {
  const response = await fetch(url)
  if (!response.ok) throw new Error(`could not load ${url}: ${response.status}`)
  const asset = await parseCharacter(await response.arrayBuffer())
  void loadSurface('player', UNIFORM_SURFACE)
  return asset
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
  private ground: ((x: number, z: number) => number) | null = null
  /** The soldiers past the runtime layer's range, drawn together (far.ts); null until the model has come. */
  far: FarCrowd | null = null
  private count = 0
  private peopleInWasm: People | null = null

  /** The terrain's height under (x, z), which the feet are stood on, NaN where its tile is not loaded; null where nothing is known of it. */
  get groundAt(): ((x: number, z: number) => number) | null {
    return this.ground
  }

  set groundAt(ground: ((x: number, z: number) => number) | null) {
    this.ground = ground
    this.peopleInWasm?.setGround(ground)
  }

  /**
   * The people in the WASM (people.ts, `Crowd.posed`): every character's gait and pose. A character
   * can only be made once they are here.
   */
  get people(): People | null {
    return this.peopleInWasm
  }

  /**
   * Reads the people's rig into the WASM from the model (`people`): `make` is the module's `People` and
   * `memory` its memory. Call once the model has come (`load`, or `asset` set), before any character is
   * made; the far crowd draws them from then on. The model's bones must be the rig's joints in the same
   * order.
   */
  posed(make: new (glb: Uint8Array, capacity: number) => WasmPeople, memory: WebAssembly.Memory) {
    const asset = this.asset
    if (!asset?.bytes) throw new Error('Crowd.posed() wants the model, as it came, once')
    this.peopleInWasm?.dispose()
    const people = People.create(make, memory, asset.bytes, FAR_CAPACITY)
    asset.bytes = null
    let bones: readonly Node[] = []
    asset.scene.traverse((node) => {
      if (bones.length === 0 && node instanceof SkinnedMesh) bones = node.skeleton.bones
    })
    if (bones.length !== people.joints || bones.some((bone, b) => people.joint(bone.name) !== b)) {
      people.dispose()
      throw new Error('the model’s bones are not the rig’s joints')
    }
    this.peopleInWasm = people
    people.setGround(this.ground)
    if (this.far) this.far.poses = people
  }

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
    this.far.poses = this.peopleInWasm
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
    this.peopleInWasm?.dispose()
    this.peopleInWasm = null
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
const COARSER: readonly { from: number; fade: number }[] = PERSON.levels
/**
 * The far crowd's shadows are cast by the copy that is drawn: a coarser copy's shadow falls on the
 * finer body drawn over it in patches, lit where its shape lies inside the skin and dark where outside.
 */
const SHADOW_AS_DRAWN = 0

/** A triangle with no area: what a coarser copy draws of a mesh it has none of (a material decimated away). */
const NOTHING = new Geometry({ positions: new Float32Array(9), joints: new Uint8Array(12), weights: new Float32Array([1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0]), indices: new Uint32Array([0, 1, 2]) })

/**
 * Has `far` draw each of the model's body meshes by its coarser copies further off: the copy's mesh of
 * the same material (outfit, uniform, gear or skin), from the nodes `coarse` took out of the model.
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
const HEAD_LENGTH = RAGDOLLS.headLength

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
  /**
   * Its own materials: `outfit` tinted per look (a civilian's top), `uniform` a soldier's and an army officer's, its coat
   * dyed the player's colour, `kit` (the `gear` material) in its final colours (white, but dulled on a zombie) and `skin`
   * tinted with a skin tone.
   */
  private readonly outfit: Material
  private readonly uniform: Material
  private readonly kit: Material
  private readonly skin: Material
  private readonly materials: readonly Material[]
  /** The model's bodies by name, one shown for the look worn. */
  private readonly bodies = new Map<string, Node>()
  /** Where each body hangs in the model. Only the one worn is left there: the rest are out of the scene, so a crowd does not place a dozen bodies a soldier that nobody sees. */
  private readonly bodyParents = new Map<Node, Node>()
  /** What it wears, and the player's colour, which a soldier's coat is dyed for. */
  private worn: Look = 'soldier'
  private color: number
  private readonly neck: Node | null
  /** Forearms and shins, in `LIMB_*` bit order: where a lost limb's stump is. */
  private readonly lowerLimbs: (Node | null)[]
  /** `WOUND_BONES` as found in the model. */
  private readonly woundBones: [Node, Node | null][]
  /** Each gun's muzzle bone, by item id. */
  private readonly muzzleBones = new Map<number, Node>()
  /** Each weapon's mesh, by item id; only the one in hand is shown. */
  private readonly weapons = new Map<number, Node>()
  /** Each gun's magazine in it, and its loose copy in the left hand through a reload, by item id. */
  private readonly mags = new Map<number, { inGun: Node; loose: Node | null }>()
  /** Aim held, as it was last told, and how far the item is up at the eye, 0 to 1, as the news has it. */
  private aimHeld = false
  private raised = 0
  /** How far the gun is up while it is not aimed: `FIRST_PERSON_READY` seen from its own eyes, else 0. */
  private ready = 0
  /** How far through a reload, 0 to 1, or null when not reloading. */
  private reloading: number | null = null
  /** The sounds of the gun being worked that have come due since they were last asked for. */
  private readonly handlings: GunHandling[] = []
  private stance: Stance = 'rifle'
  private item = ITEM_AK5
  /** Walk/run cycle position, 0..1, and how far crouched, 0 to 1, as the news has them: the poles go by them. */
  private phase = 0
  private crouch = 0
  private down = false
  private shown = true
  /** False until the first `update` puts it somewhere, so it does not flash at the origin. */
  private placed = false
  /** Which frames this one skips far off (`skipsFrame`). */
  private readonly stagger: number
  /** Where the model stood against `position` when last posed, to carry it along on the frames between. */
  private readonly posedOffset = new Vector3()
  /** Seconds of hit flash left, which whitens the outfit. */
  private flashLeft = 0
  /** Blown to pieces: the body is gone, only gibs remain. */
  private gibbed = false
  private readonly head: Node | null
  private headless = false
  /** The camera is in its head (`eyesInside`). */
  private eyesIn = false
  /** Every skinned mesh of the model, worn or not, and whether they were last told to show only the arms. */
  private readonly skinned: SkinnedMesh[] = []
  private armsOnly = false
  /** The right hand, which holds the gun, the club and the disc. */
  private readonly gunHand: Node | null
  /** The limbs it has lost (`LIMB_*`), and whether it has been told yet. */
  private lostLimbs = 0
  private limbsKnown = false
  /** Bones by name. */
  private readonly bones = new Map<string, Node>()
  private readonly canopy: Canopy
  /** The backpack on its back (GAME-MODES.md#the-backpack), made the first time it carries it. */
  private backpack: Node | null = null
  private carrying = false
  /** A delivery's parcel on its back (GAME-MODES.md#deliveries), made the first time it carries one. */
  private bag: Node | null = null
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
  /** Wearing skis, coasting with the weapon up (aim held) rather than poling, and poling hard (run held). */
  private onSkis = false
  private skiAiming = false
  private skiHard = false
  /** How far into a herringbone it is, 0 to 1, and how fast the ground rises under it (rise over run), as the news has them. */
  private herring = 0
  private skiRise = 0
  /** Swimming, as `swim` says. */
  private swimIn: 0 | 1 | 2 = 0
  /** Hands up, on its feet: the arms of the `chute` clip, with nothing in them. */
  private handsUp = false
  /** Held in an ape's hands (`limp`). */
  private limpHeld = false
  /** The bones `pull` has stretched, to be let back to their size before the next pose. */
  private readonly stretched: Node[] = []
  /** The `struck` count last seen, null until the first word. */
  private struckCount: number | null = null
  /** Drawn in a seat (`seat`) the last time it was placed: `position` is then its head, not its middle. */
  seated = false
  /** Drawn as a zombie: in rags, grey-green, shambling with its arms out. */
  private undead = false
  /** Whether the server last said a zombie claws, and that it climbs out of its grave. */
  private clawSaid = false
  private graveOn = false
  /** Feet that have come down since `takeSteps`, each by how hard: 0 a crawl's shuffle, up to 1 a sprint. */
  private readonly steps: number[] = []
  /** Whether it was near enough for the runtime layer (laid in the WASM) when last posed. */
  private layered = false
  /**
   * Whether it is drawn with the far crowd (`Crowd.far`) rather than as its own clone in the scene,
   * which is then out of the scene. Its meshes in the model's order, its bones, its pose from when it
   * was last posed on its own bones (bone × inverse bind, from the model), and which of the meshes it
   * showed then.
   */
  private far = false
  private readonly farMeshes: SkinnedMesh[] = []
  private readonly farBones: Node[] = []
  private readonly farSkin: Float32Array
  private readonly farShown: number[] = []
  private readonly farModel = mat4.create()
  private readonly farColours: readonly [Material['color'], Material['color'], Material['color']]
  /**
   * Its gait in the WASM (`Crowd.people`, `client_core::figure::gait`), and its key there: it tells it
   * what it does and what is seen of it, and reads back what came of that (`news`). Far off it is posed
   * there into the far crowd's skin rather than on its own bones: `posedFar` when it was this frame, and
   * `stale` while its bones are behind that pose, until something that reads them puts the pose on them
   * (`materialize`).
   */
  private readonly people: People
  private readonly key: number
  private posedFar = false
  private stale = false
  private locals: Float32Array | null = null
  /** What of the news it keeps for its own bones: how much the double poling, striding and climbing clips count. */
  private readonly poleWeights: [number, number, number] = [0, 0, 0]
  /** The item whose meshes were last shown, every other one's hidden. */
  private shownItem = -1
  /** The scales and places of its last pose on its own bones (`OP` numbers each), laid on again once `pull` lets go of them. */
  private readonly shape: number[] = []

  constructor(private readonly crowd: Crowd, private readonly id: number) {
    const asset = crowd.asset
    if (!asset) throw new Error('Crowd.load() must finish before characters are created')
    const people = crowd.people
    if (!people) throw new Error('Crowd.posed() must be called before characters are created')
    this.object = asset.scene.clone()
    this.color = colorFor(id)
    this.outfit = litMaterial({ vertexColors: true, color: this.color, name: 'outfit', vests: true, ...FIGURE })
    this.uniform = litMaterial({ vertexColors: true, color: this.color, name: 'uniform', vests: true, ...FIGURE, ...surfaced(UNIFORM_SURFACE) })
    this.kit = litMaterial({ vertexColors: true, color: 0xffffff, name: 'gear', vests: true, ...FIGURE })
    this.skin = litMaterial({ vertexColors: true, color: 0xffffff, name: 'skin', vests: true, ...FIGURE })
    this.materials = [this.outfit, this.uniform, this.kit, this.skin]
    const own = Object.fromEntries(this.materials.map((material) => [material.name, material]))
    this.object.traverse((node) => {
      if (node instanceof Mesh && own[node.material.name]) {
        // The pictures the clothes and gear are drawn by are the model's; the skin is put on by `dress`.
        own[node.material.name]!.map ??= node.material.map
        node.material = own[node.material.name]!
      }
      if (node.name.startsWith('body_') && !this.bodies.has(node.name) && !(node.parent?.name === node.name)) this.bodies.set(node.name, node)
    })
    for (const material of this.materials) crowd.outfits.add(material)
    this.object.traverse((node) => {
      if (node instanceof SkinnedMesh) this.skinned.push(node)
    })
    for (const node of this.bodies.values()) if (node.parent) this.bodyParents.set(node, node.parent)
    crowd.root.add(this.object)
    crowd.adjust(1)
    // Every body, before `dress` takes those not worn out of the model.
    if (crowd.far) this.farMeshes.push(...crowd.far.meshesOf(this.object))
    // The skeleton's joints, in the order the WASM's rig has them (`Crowd.posed` checks it).
    this.farBones.push(...(this.skinned[0]?.skeleton.bones ?? []))
    this.farSkin = new Float32Array(this.farBones.length * 16)
    this.farColours = [this.outfit.color, this.kit.color, this.skin.color]

    this.canopy = new Canopy(colorFor(id))
    this.object.add(this.canopy.root)

    this.neck = this.object.getObjectByName('neck') ?? null
    this.lowerLimbs = ['forearm_L', 'forearm_R', 'shin_L', 'shin_R'].map((name) => this.object.getObjectByName(name) ?? null)
    this.stagger = id & 3
    this.head = this.object.getObjectByName('head') ?? null
    if (this.head) {
      this.object.updateWorldMatrix(true, true)
      this.head.getWorldQuaternion(this.headRest).premultiply(this.object.getWorldQuaternion(new Quaternion()).invert())
    }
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
    // Its gait in the WASM, by its key there, begun as it is first seen: what it shows as it starts.
    this.people = people
    this.key = people.key()
    people.add(this.key, id)
    this.makeHeld()
    this.showNews(people.news())
    this.dress()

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
    return this.people.weights(this.key)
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
   * The player's colour, which can arrive after their soldier: of a soldier's and an army officer's coat,
   * and on the canopy. Anyone else's clothes keep their own colours.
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
    return bodies[pickPerson(this.id, SALT.body, bodies.length)]!
  }

  /** The skin the person wears: their tone, picked by id, for the sex of the body worn. */
  get skinName(): string {
    return `skin_${TONES[pickPerson(this.id, SALT.tone, TONES.length)]}_${WOMEN.has(this.dressed) ? 'woman' : 'man'}`
  }

  /**
   * Shows the body of the look worn and tints it: a soldier's and an army officer's coat dyed for the
   * player's colour (`COATS`), a civilian's top in a colour of their own, and any other uniform as it is.
   * A zombie wears a civilian's cut in rags, its skin grey-green.
   */
  private dress() {
    const body = this.dressed
    for (const [name, node] of this.bodies) {
      node.visible = name === body
      if (!node.visible) node.removeFromParent()
      else if (!node.parent) this.bodyParents.get(node)?.add(node)
    }
    const top = this.undead ? ZOMBIE_RAGS : this.worn === 'soldier' || this.worn === 'commander' ? (COATS.get(this.color) ?? this.color) : this.worn === 'civilian' ? CIVILIAN_TOPS[pickPerson(this.id, SALT.top, CIVILIAN_TOPS.length)]! : 0xffffff
    this.outfit.color.setHex(top)
    this.uniform.color.setHex(top)
    this.kit.color.setHex(this.undead ? ZOMBIE_DIRT : 0xffffff)
    this.skin.color.setHex(this.undead ? ZOMBIE_SKIN : 0xffffff)
    this.skin.map = this.crowd.asset?.skins.get(this.skinName) ?? this.skin.map
    for (const material of this.materials) material.needsUpdate()
  }

  /**
   * Places the character at its capsule centre and moves it on by `dt` seconds: `vx`/`vz` is its
   * horizontal velocity in the world, `yaw` where it faces (0 faces -Z), `pitch` where it aims (up is
   * positive). Its gait in the WASM is told what is seen of it and poses it, for its own bones or into
   * the far crowd's skin, and what needs the scene is done here with what comes back (`news`): the
   * canopy, what is shown and where the model stands, near the camera lowered by its feet.
   */
  update(
    position: readonly number[], yaw: number, vx: number, vz: number, grounded: boolean, dt: number, pitch = 0, crouching = false, sliding = false, prone = false, chute = false, vy = 0,
  ) {
    const gait = this.people
    this.position.set(position[0]!, position[1]!, position[2]!)
    this.seated = false
    this.unstretch()
    this.fadeFlash(dt)
    const near = this.nearCamera()
    // Getting up, the WASM poses it for its own bones whatever this says (`NEWS_BONES`).
    const bones = !(this.far && !near && this.farDrawable)
    const p = this.position
    const posed = gait.update(this.key, p.x, p.y, p.z, yaw, vx, vz, vy, grounded, pitch, crouching, sliding, prone, chute, this.skipsFrame(), dt, bones, near)
    const news = gait.news()
    this.hear(news)
    this.sync(news)
    if (!this.shown || this.gibbed) return this.unlayer()
    // A ragdoll poses it (`driveRagdoll`), or a body lies as its ragdoll left it; nothing here does.
    const held = news[NEWS_HELD]!
    if (held !== 0) {
      this.canopy.update(false, dt)
      if (held === DOLL_MOVING || near) this.drawNear()
      else if (!this.far) this.settle(true)
      return this.unlayer()
    }
    // Dead, its ragdoll is made from the pose it died in: it holds that pose until then, or until it is laid.
    if (this.down && this.placed && !posed) {
      if (near) this.drawNear()
      this.object.position.copy(this.position).add(this.posedOffset)
      return this.unlayer()
    }
    // Far off, the pose waits for a later frame; the body still goes where it is.
    if (!posed) {
      this.object.position.copy(this.position).add(this.posedOffset)
      return
    }
    dt = news[NEWS_DT]!
    this.canopy.update(chute && !this.down && !this.limp, dt)
    this.showNews(news)
    this.layOn(gait, news, near, news[NEWS_BONES] === 1)
    this.showArmsOnly(news[NEWS_ARMS_ONLY] === 1)
    this.placeAt(news)
    // The runtime layer was laid in the WASM: only the feet's lowering of the hips is left to put on the model.
    if (near) this.object.position.y += news[NEWS_LOWERED]!
    if (this.onSkis) this.fitSkis()
    this.posedOffset.copy(this.object.position).sub(this.position)
    this.settle(!near)
  }

  /**
   * Sits the character in a vehicle seat: its head on `head` (world), the body turned with the
   * vehicle's `rotation`, and the chest twisted towards `yaw` and leaning with `pitch`, where it aims. As `update`, by its gait in the WASM.
   */
  seat(head: Vector3, rotation: Quaternion, yaw: number, pitch: number, dt: number, standing = false, door: DoorStep | null = null) {
    const gait = this.people
    this.position.copy(head)
    this.seated = true
    this.fadeFlash(dt)
    const near = this.nearCamera()
    const bones = !(this.far && !near && this.farDrawable)
    const posed = gait.seat(this.key, head.x, head.y, head.z, rotation, yaw, pitch, standing, this.skipsFrame(), door, dt, bones, near)
    const news = gait.news()
    this.hear(news)
    this.sync(news)
    if (!this.shown || this.gibbed) return this.unlayer()
    if (posed) {
      this.showNews(news)
      this.layOn(gait, news, near, news[NEWS_BONES] === 1)
      this.showArmsOnly(false)
    }
    this.placeAt(news)
    if (posed) this.settle(!this.layered)
  }

  /**
   * Puts the pose the WASM just made for its own bones on them (`bones`): the clips mixed, the trunk
   * squared, the turns laid on and, near the camera, the runtime layer (`client_core::figure::ik`), so
   * it is the pose to draw. It keeps the scales and places among the ops, which `pull` lets go of. Else
   * it was posed into the far crowd's skin, and its bones are behind it until something reads them.
   */
  private layOn(gait: People, news: Float64Array, near: boolean, bones: boolean) {
    if (!bones) {
      this.posedFar = true
      this.stale = true
      this.layered = false
      return
    }
    const l = gait.boneLocals()
    const joints = this.farBones
    for (let b = 0; b < joints.length; b++) {
      const bone = joints[b]!
      const o = b * LOCAL
      bone.position.set(l[o]!, l[o + 1]!, l[o + 2]!)
      bone.quaternion.set(l[o + 3]!, l[o + 4]!, l[o + 5]!, l[o + 6]!)
      bone.scale.set(l[o + 7]!, l[o + 8]!, l[o + 9]!)
    }
    this.stale = false
    this.layered = near
    const ops = gait.boneOps()
    const count = news[NEWS_OPS]!
    const shape = this.shape
    shape.length = 0
    for (let i = 0; i < count; i++) {
      const o = i * OP
      const code = ops[o]!
      if (code === OP_SCALE || code === OP_PLACE) shape.push(code, ops[o + 1]!, ops[o + 2]!, ops[o + 3]!, ops[o + 4]!)
    }
  }

  /** Lays the scales and places of its last pose on its own bones again (`shape`). */
  private reshape() {
    const shape = this.shape
    for (let o = 0; o < shape.length; o += OP) {
      const bone = this.farBones[shape[o + 1]!]
      if (!bone) continue
      if (shape[o] === OP_SCALE) bone.scale.set(shape[o + 2]!, shape[o + 3]!, shape[o + 4]!)
      else bone.position.set(shape[o + 2]!, shape[o + 3]!, shape[o + 4]!)
    }
  }

  /** Where the model stands and how it is turned, from where it is (`position`), as the news has it. */
  private placeAt(news: Float64Array) {
    const o = this.object
    const p = this.position
    o.position.set(p.x + news[NEWS_OFFSET]!, p.y + news[NEWS_OFFSET + 1]!, p.z + news[NEWS_OFFSET + 2]!)
    o.quaternion.set(news[NEWS_ORIENTATION]!, news[NEWS_ORIENTATION + 1]!, news[NEWS_ORIENTATION + 2]!, news[NEWS_ORIENTATION + 3]!)
    this.placed = true
    o.visible = this.shown && !this.gibbed
  }

  /** The feet that came down and the gun's sounds, as the news has them, kept until they are taken. */
  private hear(news: Float64Array) {
    const steps = news[NEWS_STEPS]!
    for (let i = 0; i < steps; i++) this.steps.push(news[NEWS_STEP + i]!)
    const heard = news[NEWS_HANDLINGS]!
    for (let i = 0; i < heard; i++) this.handlings.push(HANDLINGS[news[NEWS_HANDLING + i]!]!)
  }

  /** What of the news is kept for later: what the gun, the skis and getting up read between frames. */
  private sync(news: Float64Array) {
    this.raised = news[NEWS_RAISED]!
    this.ready = news[NEWS_READY]!
    const reload = news[NEWS_RELOAD]!
    this.reloading = reload < 0 ? null : reload
    this.herring = news[NEWS_HERRING]!
    this.skiRise = news[NEWS_SKI_RISE]!
    this.crouch = news[NEWS_CROUCH]!
    this.phase = news[NEWS_PHASE]!
    this.poleWeights[0] = news[NEWS_POLES]!
    this.poleWeights[1] = news[NEWS_POLES + 1]!
    this.poleWeights[2] = news[NEWS_POLES + 2]!
  }

  /** What is shown, as the news has it: the item in hand and its magazines, a club, a disc, the skis and poles, a pack and a parcel. */
  private showNews(news: Float64Array) {
    if (this.shownItem !== this.item) {
      // Two items may share a mesh: all are hidden before the one in hand is shown.
      for (const mesh of this.weapons.values()) mesh.visible = false
      for (const mag of this.mags.values()) {
        mag.inGun.visible = false
        if (mag.loose) mag.loose.visible = false
      }
      this.shownItem = this.item
    }
    const shown = (i: number) => news[NEWS_SHOWN + i] === 1
    const mesh = this.weapons.get(this.item)
    if (mesh) mesh.visible = shown(0)
    const mag = this.mags.get(this.item)
    if (mag) {
      mag.inGun.visible = shown(1)
      if (mag.loose) mag.loose.visible = shown(2)
    }
    if (this.club) this.club.visible = shown(3)
    if (this.disc) this.disc.visible = shown(4)
    if (this.gear) {
      for (const ski of this.gear.skis) ski.visible = shown(5)
      for (const pole of this.gear.poles) pole.visible = shown(6)
    }
    if (this.backpack) {
      this.backpack.visible = shown(7)
      this.backpack.position.set(0, news[NEWS_PACK_Y]!, -PACK_BACK)
    }
    if (this.bag) {
      this.bag.visible = shown(8)
      this.bag.position.set(0, news[NEWS_PACK_Y]!, news[NEWS_PARCEL_Z]!)
    }
  }

  /** Tells its gait in the WASM `what`, and keeps what of the news it keeps. What it gives back. */
  private tell(what: Tell, a = 0, b = 0, c = 0, d = 0): number {
    const gait = this.people
    const given = gait.tell(this.key, what, a, b, c, d)
    this.sync(gait.news())
    return given
  }

  /**
   * Once posed: far from the camera, with nothing on it the far crowd cannot draw (`farDrawable`), it is
   * drawn there, with the pose as it is now; else as its own clone.
   */
  private settle(far: boolean) {
    const posedFar = this.posedFar
    this.posedFar = false
    const crowd = this.crowd.far
    if (!crowd || !far || !this.farDrawable || (!this.far && crowd.full)) return this.drawNear()
    // Posed into its skin in the WASM, it is drawn so; else its bones are posed, and the WASM is given their skin.
    if (!posedFar) {
      this.materialize()
      crowd.pose(this.farBones, this.farSkin)
      this.people.setSkinning(this.key, this.farSkin)
    }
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
    this.materialize()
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
    crowd.addPosed(this.key, this.farModel, this.farShown, this.farColours)
  }

  /**
   * Puts the pose last posed for it in the WASM's far crowd on its own bones, for whatever reads them now: where
   * the gun's muzzle is, a wound, a stump, a ragdoll made from it, an ape's pull, or its clone drawn
   * near again. Nothing if its bones are already its pose.
   */
  private materialize() {
    if (!this.stale) return
    this.stale = false
    const poses = this.people
    const l = (this.locals ??= poses.localsBuffer())
    if (!poses.locals(this.key, l)) return
    this.farBones.forEach((bone, b) => {
      const o = b * 10
      bone.position.set(l[o]!, l[o + 1]!, l[o + 2]!)
      bone.quaternion.set(l[o + 3]!, l[o + 4]!, l[o + 5]!, l[o + 6]!)
      bone.scale.set(l[o + 7]!, l[o + 8]!, l[o + 9]!)
    })
  }

  /** Whether it is near enough the camera for the runtime layer (`LAYER_RANGE`). */
  private nearCamera() {
    const focus = animationFocus
    return Math.hypot(this.position.x - focus.x, this.position.y - focus.y, this.position.z - focus.z) / focus.zoom < LAYER_RANGE
  }

  /** Lets go of everything the runtime layer holds in the WASM: something else has the bones, or it is not drawn. */
  private unlayer() {
    this.people.unlayer(this.key)
    this.layered = false
  }

  /** Whether its pose waits for a later frame, far from the camera (`animationFocus`): every second or fourth frame is posed, staggered by its id. */
  private skipsFrame() {
    const focus = animationFocus
    const distance = Math.hypot(this.position.x - focus.x, this.position.y - focus.y, this.position.z - focus.z) / focus.zoom
    if (distance < focus.radius) return false
    const every = distance < focus.radius * 2 ? 2 : 4
    return (focus.frame + this.stagger) % every !== 0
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
    const [double, stride, climb] = this.poleWeights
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

  /**
   * Its last hit, as `struck` replicates it: a new one makes it flinch, and is told back. The first
   * word is not news: it may have been hit before it came into view.
   */
  setStruck(struck: { count: number; part: number; amount: number; yaw: number } | undefined): boolean {
    // Told only of a change: the same word again is never news.
    if (struck ? struck.count === this.struckCount : this.struckCount === null || this.struckCount === 0) return false
    const fresh = this.tell(Tell.Struck, struck?.count ?? NaN, struck?.part ?? 0, struck?.amount ?? 0, struck?.yaw ?? 0) === 1
    this.struckCount = struck ? struck.count : 0
    return fresh
  }

  /**
   * Rocks it for a hit on `part` (`PART_*`, a limb by its `LIMB_*` bit) that came from bearing
   * `from` in the world and took `amount`.
   */
  flinch(part: number, from: number, amount: number) {
    this.tell(Tell.Flinch, part, from, amount)
  }

  /** Fades a hit's whitening. */
  private fadeFlash(dt: number) {
    if (this.flashLeft <= 0) return
    this.flashLeft = Math.max(0, this.flashLeft - dt)
    // Faint: the wound is what shows where it was hit; this only says it was.
    const glow = (this.flashLeft / HIT_FLASH) * 0.35
    for (const material of this.materials) {
      material.emissive.set(glow, glow, glow)
      material.needsUpdate()
    }
  }

  /**
   * Killed in `style` (`DEATH_*`), the blow going towards `yaw` (0 faces -Z) at `power` m/s: its ragdoll
   * is thrown by it as `looks::ragdolls` says, when it is made or at once if it already is.
   */
  killed(style: number, yaw: number, power: number) {
    this.people.kill(this.key, style, yaw, power)
  }

  /**
   * Seen this frame as far as ragdolls go (`People.fallen`): knocked `down` or `dead`, where the server
   * has it, how it moves as that starts (`Motion`'s knock and vy, m/s) and the limbs it has lost.
   */
  fallen(down: boolean, dead: boolean, at: readonly number[], velocity: readonly number[], lost: number) {
    this.people.fallen(this.key, down, dead, at[0]!, at[1]!, at[2]!, velocity[0]!, velocity[1]!, velocity[2]!, lost)
  }

  /**
   * The limbs it has lost now, from its `limbs` (`LIMB_*`; the bleeding bits above are ignored), and
   * which of them are new since it was last told: none the first time, or once it is in pieces. The
   * round that kills can take a limb too, so a body lying dead still loses one.
   */
  setLimbs(wire: number): number {
    const lost = wire & LIMB_ALL
    if (this.limbsKnown && lost === this.lostLimbs) return 0
    this.lostLimbs = lost
    this.limbsKnown = true
    return this.tell(Tell.Limbs, wire)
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
    this.materialize()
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
      this.materialize()
      this.object.updateWorldMatrix(true, true)
      return bone.localToWorld(out.copy(local))
    }
  }

  /** Whether a ragdoll is driving it. */
  get ragdolled() {
    return this.people.held(this.key) === DOLL_MOVING
  }

  /** Whether it lies dead as its ragdoll left it, still: the bones keep that pose, costing nothing, until it respawns. */
  get frozen() {
    return this.people.held(this.key) === DOLL_LYING
  }

  /**
   * Poses it as its ragdoll has it now, after `People.ragdolls`: its bones, where its model stands and
   * where it is (the pelvis). Nothing while no ragdoll moves it.
   */
  driveRagdoll() {
    const people = this.people
    const state = people.doll(this.key)
    if (state !== DOLL_MADE && state !== DOLL_MOVING) return
    if (state === DOLL_MADE) this.drawNear()
    const l = people.boneLocals()
    const joints = this.farBones
    for (let b = 0; b < joints.length; b++) {
      const bone = joints[b]!
      const o = b * LOCAL
      bone.position.set(l[o]!, l[o + 1]!, l[o + 2]!)
      bone.quaternion.set(l[o + 3]!, l[o + 4]!, l[o + 5]!, l[o + 6]!)
      bone.scale.set(l[o + 7]!, l[o + 8]!, l[o + 9]!)
    }
    this.stale = false
    const news = people.news()
    this.object.position.set(news[NEWS_DOLL_AT]!, news[NEWS_DOLL_AT + 1]!, news[NEWS_DOLL_AT + 2]!)
    this.object.quaternion.set(news[NEWS_DOLL_TURN]!, news[NEWS_DOLL_TURN + 1]!, news[NEWS_DOLL_TURN + 2]!, news[NEWS_DOLL_TURN + 3]!)
    this.position.set(news[NEWS_DOLL_PELVIS]!, news[NEWS_DOLL_PELVIS + 1]!, news[NEWS_DOLL_PELVIS + 2]!)
    this.seated = false
  }

  /** Where the stump of `limb` (a `LIMB_*` bit) is in the world: the elbow or the knee. */
  stump(limb: number, out = new Vector3()): Vector3 {
    const bone = this.lowerLimbs[Math.log2(limb)]
    if (!bone) return out.copy(this.position)
    this.materialize()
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

  /** The head is gone (it is thrown separately, see `shatter`). */
  decapitate() {
    this.headless = true
    this.tell(Tell.Decapitate)
  }

  /**
   * Blows the body apart: hides it and returns its limbs where they are now, ready to throw. With
   * `only`, just those limbs come off (a head), and the body stays.
   */
  shatter(only?: readonly string[]): { key: string; object: Group }[] {
    const pieces: { key: string; object: Group }[] = []
    this.materialize()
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
      this.tell(Tell.Shatter)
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

  /**
   * An ape's hand has `part` of it (a `LIMB_*`, or `PART_HEAD`) at `to` in the world (APE.md): after
   * `update` has posed it, the arm or leg is bent so its hand or foot is at `to`, and the head is
   * drawn after a hand that has left it. With `stretch`, a limb too short to reach is stretched until
   * it does, and the neck with the head: the pull that shows before it comes off. The body itself is
   * the hand's to carry, and nothing is done for it.
   */
  pull(part: number, to: Vector3, stretch: boolean) {
    if (!this.object.visible || this.down || this.ragdolled || this.frozen) return
    this.materialize()
    if (part === PART_HEAD) {
      if (stretch) this.pullHead(to)
    } else this.pullLimb(part, to, stretch)
    // Far off it is drawn with the crowd, from the pose taken when it was posed: taken again.
    if (this.far && this.crowd.far) {
      this.crowd.far.pose(this.farBones, this.farSkin)
      this.people.setSkinning(this.key, this.farSkin)
    }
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
    // Far off its bones are put right when they are next read; near, as they were last posed.
    if (this.far) this.stale = true
    this.reshape()
  }

  /** Kicks the gun back and up (`KICKS`); call when this player fires. */
  fire() {
    this.tell(Tell.Fire)
  }

  /** Whether aim is held: a gun is brought up to the eye (`AIM_CLIP`). */
  set aiming(on: boolean) {
    if (on !== this.aimHeld) this.tell(Tell.Aiming, on ? 1 : 0)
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
    this.tell(Tell.Reload, progress ?? NaN)
  }

  /**
   * Whether the gun in hand is being reloaded, and how far, 0 to 1, where that is known (the local
   * player's own, from the server). Between what is known the reload runs on by itself over the gun's
   * `reloadTicks` (twice that with an arm gone), so it moves smoothly and a remote soldier's, known only
   * as a flag, is played from when it began; a known progress far from it puts it right.
   */
  reloadOn(active: boolean, known: number | null = null) {
    // Nothing to tell it while it goes on as it is.
    if (active ? this.reloading !== null && known === null : this.reloading === null) return
    this.tell(Tell.ReloadOn, active ? 1 : 0, known ?? NaN)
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
    this.tell(Tell.Swing, fromTop ? 1 : 0)
  }

  /** The `golf_swing` phase to hold the club at while the swing is being made (`golfclub.backswingPhase`, `downswingPhase`); 0 at the address. */
  set clubPose(phase: number) {
    this.tell(Tell.ClubPose, phase)
  }

  /** Makes the golf club or the disc in hand, the first time it holds that one. Whether it made one. */
  private makeHeld(): boolean {
    const kind = itemDef(this.item)?.kind
    if (kind === 'club' && this.clubItem !== this.item && this.gunHand) {
      this.club?.removeFromParent()
      // Along the hand, as the swing clip lays the hand along the club.
      this.club = buildClub(this.item)
      this.gunHand.add(this.club)
      this.clubItem = this.item
      return true
    }
    if (kind === 'disc' && this.discItem !== this.item && this.gunHand) {
      this.disc?.removeFromParent()
      // Gripped by its rim: flat across the palm, its middle out past the fingers.
      this.disc = buildDisc(this.item)
      this.disc.position.set(...DISC_IN_HAND)
      this.disc.rotation.set(...DISC_TURNED)
      this.gunHand.add(this.disc)
      this.discItem = this.item
      return true
    }
    return false
  }

  /** Drawn as a zombie (`KIND_ZOMBIE`): rags, grey-green skin, and its own clips standing and walking. */
  set zombie(on: boolean) {
    if (on === this.undead) return
    this.undead = on
    this.dress()
    this.tell(Tell.Zombie, on ? 1 : 0)
  }

  get zombie() {
    return this.undead
  }

  /**
   * A zombie climbing out of its grave (`STANCE_RISE`): the climb plays out from where the server
   * starts saying so, and once it stops the zombie's own clips take over again.
   */
  set graveRise(on: boolean) {
    if (on !== this.graveOn) this.tell(Tell.GraveRise, on ? 1 : 0)
    this.graveOn = on
  }

  get graveRise() {
    return this.graveOn
  }

  /** A zombie reaching back to claw (`FLAG_CLAWING`): each time the server starts saying so, the claw plays out once. */
  set clawing(on: boolean) {
    if (on !== this.clawSaid) this.tell(Tell.Clawing, on ? 1 : 0)
    this.clawSaid = on
  }

  set surrendering(on: boolean) {
    if (on === this.handsUp) return
    this.handsUp = on
    this.tell(Tell.Surrendering, on ? 1 : 0)
    this.showNews(this.people.news())
  }

  /** The item in hand (`ITEM_*`, 0 for none): picks the weapon drawn and how the arms hold it. */
  set held(item: number) {
    if (item === this.item) return
    this.item = item
    this.stance = itemDef(item)?.stance ?? 'free'
    this.makeHeld()
    this.tell(Tell.Held, item)
    this.showNews(this.people.news())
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

  /**
   * The muzzle's bone of the gun in hand, posed for this frame: it lies as the gun does, its x the gun's
   * left, its y back along the barrel and its z up (`build_character.py`), so a scope's lens hangs on it
   * (`ScopeLens`). Null while hidden or when nothing is held that shoots.
   */
  muzzleBone(): Node | null {
    const bone = this.muzzleBones.get(this.item)
    if (!this.shown || !bone) return null
    this.materialize()
    this.object.updateWorldMatrix(true, true)
    return bone
  }

  /**
   * Turns the whole figure about `pivot` (world) so the gun in hand points `share` of the way from where
   * the pose has it to along `look`, a unit vector: for the one looking through its scope, whose view
   * is fixed to the look while the body follows it a little behind. The gun then lies still under the
   * eye however the view turns. The pose puts the figure back the next frame.
   */
  layGunAlong(look: XYZ, pivot: XYZ, share: number) {
    const bone = this.muzzleBone()
    if (!bone) return
    // The muzzle's bone has the barrel along its -y.
    const m = bone.matrixWorld
    const barrel = SCRATCH.axis.set(-m[4]!, -m[5]!, -m[6]!).normalize()
    const towards = SCRATCH.forward.copy(barrel).lerp(look, share).normalize()
    const turn = SCRATCH.q.setFromUnitVectors(barrel, towards)
    const o = this.object
    o.quaternion.premultiply(turn)
    o.position.sub(pivot).applyQuaternion(turn).add(pivot)
    o.updateWorldMatrix(true, true)
  }

  /** Leaves all of it out of a scope's picture (`Mesh.inScope`): for the one looking through the scope. */
  leaveOutOfScope() {
    this.object.traverse((node) => {
      if (node instanceof Mesh) node.inScope = false
    })
  }

  /** Where the gun in hand ends, in the world; null while hidden or when nothing is held that shoots. */
  muzzle(out = new Vector3()): Vector3 | null {
    const bone = this.muzzleBones.get(this.item)
    if (!this.shown || !bone) return null
    this.materialize()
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
    this.tell(Tell.Skis, on ? 1 : 0)
    this.showNews(this.people.news())
  }

  get skis() {
    return this.onSkis
  }

  /** Whether it is poling hard. */
  set skiPoling(on: boolean) {
    if (on !== this.skiHard) this.tell(Tell.SkiPoling, on ? 1 : 0)
    this.skiHard = on
  }

  /** Whether aim is held on skis. */
  set skiAim(on: boolean) {
    if (on === this.skiAiming) return
    this.skiAiming = on
    this.tell(Tell.SkiAim, on ? 1 : 0)
    this.showNews(this.people.news())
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
    this.materialize()
    this.object.updateWorldMatrix(true, true)
    lamp.root.getWorldPosition(this.beam.at)
    lamp.root.getWorldQuaternion(SCRATCH.q)
    this.beam.direction.set(0, -LAMP_DIP, 1).normalize().applyQuaternion(SCRATCH.q)
    return this.beam
  }

  /** Whether it carries the backpack on its back. */
  set pack(on: boolean) {
    if (on !== this.carrying) this.tell(Tell.Pack, on ? 1 : 0)
    this.carrying = on
    if (on && !this.backpack) {
      this.backpack = buildBackpack()
      this.object.add(this.backpack)
    }
  }

  /** Whether it carries a delivery's parcel on its back. */
  set parcel(on: boolean) {
    if (on !== this.bagging) this.tell(Tell.Parcel, on ? 1 : 0)
    this.bagging = on
    if (on && !this.bag) {
      this.bag = buildParcel()
      this.object.add(this.bag)
    }
  }

  get dead() {
    return this.down
  }

  /** Swimming: 0 not, 1 at the surface, 2 under it (`STANCE_SWIM`, `STANCE_DIVE`). */
  set swim(swim: 0 | 1 | 2) {
    if (swim !== this.swimIn) this.tell(Tell.Swim, swim)
    this.swimIn = swim
  }

  get swim(): 0 | 1 | 2 {
    return this.swimIn
  }

  /** Held in an ape's hands (APE.md): the body is held as it stands, still, whatever else it is told. */
  set limp(on: boolean) {
    if (on !== this.limpHeld) this.tell(Tell.Limp, on ? 1 : 0)
    this.limpHeld = on
  }

  get limp() {
    return this.limpHeld
  }

  /**
   * The camera is in its head (its own player looks in first person). Sitting, the head is not drawn and
   * the rest is; on foot only the forearms, the hands and what they hold are (`ARMS_ONLY`), and the whole
   * body still casts its shadow.
   */
  set eyesInside(on: boolean) {
    if (on !== this.eyesIn) this.tell(Tell.EyesInside, on ? 1 : 0)
    this.eyesIn = on
  }

  get eyesInside() {
    return this.eyesIn
  }

  /** Lying where it fell. */
  set dead(dead: boolean) {
    if (this.down === dead) return
    this.down = dead
    this.tell(Tell.Dead, dead ? 1 : 0)
    if (!dead) {
      // Respawned: whole again, upright and drawn.
      this.gibbed = false
      this.headless = false
      this.lostLimbs = 0
      this.limbsKnown = false
      this.graveOn = false
      this.struckCount = null
      this.object.visible = this.shown && this.placed
    }
  }

  /** Hides the character: it sits inside armour, or its own scope is in the way. */
  set hidden(hidden: boolean) {
    if (hidden === this.shown) this.tell(Tell.Hidden, hidden ? 1 : 0)
    this.shown = !hidden
    this.object.visible = this.shown && this.placed && !this.gibbed
  }

  dispose() {
    this.crowd.far?.leave(this)
    this.people.release(this.key)
    this.canopy.dispose()
    this.object.removeFromParent()
    for (const material of this.materials) {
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
const ARMS_ONLY = /^(forearm|hand|palm|fingers|tips|thumb2?)_[LR]$|^(gun|grip)$|^muzzle_/

/** Each skeleton's `hiddenBones` for showing only the arms (`ARMS_ONLY`), made once. */
const armsOnlyMasks = new WeakMap<readonly Node[], Uint8Array>()

/** Which of `mesh`'s bones are hidden when only the arms are drawn: all but `ARMS_ONLY`. */
function armsOnlyMask(mesh: SkinnedMesh): Uint8Array {
  const bones = mesh.skeleton.bones
  let mask = armsOnlyMasks.get(bones)
  if (!mask) armsOnlyMasks.set(bones, (mask = Uint8Array.from(bones, (bone) => (ARMS_ONLY.test(bone.name) ? 0 : 1))))
  return mask
}
