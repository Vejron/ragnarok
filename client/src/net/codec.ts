import { decode, encode } from '@msgpack/msgpack'
import { PROTOCOL_VERSION, WHY_NONE } from '@/sim/consts'
import { decodeMessage, S_SNAPSHOT, writeBye, writeClientHands, writeClientInput, writePhone, writePing, writeRtc, type ClientHands, type InputFrame, type ServerMessage as Decoded } from './messages.generated'

/**
 * Wire format: MessagePack arrays with a leading tag, fixed-point integers, no field names. The
 * messages and their decoders are generated from `crates/shared/src/protocol.rs`
 * (`messages.generated.ts`); this is their framing. NETWORKING.md documents every message.
 *
 * A snapshot is not decoded here: it is handed on as the bytes that came, which the WASM decodes,
 * rebuilds and keeps (`OthersView.receive`, `client_core::entities`).
 */

export type {
  BulletSpawn, Built, CarvedBuilding, ClientHands, CraterEntry, DamagedBuilding, DestroyedObject, DugTile, GateState, HealedTile, RegrownObject, HullMark, InputFrame, JobOffer, JobState, ProfileEntry, Score, ShotEvent,
} from './messages.generated'

/** A snapshot datagram, as the bytes that came, for the WASM to decode. */
export interface SnapshotDatagram {
  type: 'snapshot'
  bytes: Uint8Array
}

/** A message from the server: decoded, or a snapshot left as its bytes. */
export type ServerMessage = Decoded | SnapshotDatagram

/** `Notice` kinds: what a world's scenario is telling everyone. */
export const NOTICE_SAY = 0
export const NOTICE_OBJECTIVE = 1
export const NOTICE_WON = 2
export const NOTICE_LOST = 3

/** `Destroyed` entry kinds: what part of the static world fell. */
export const OBJ_TREE = 0
export const OBJ_BUILDING = 1
/** A piece of a fence or wall (`linePieceIndex` in `world.ts`). */
export const OBJ_LINE = 2

/** Entity kinds, generated from `consts.rs`. A vehicle kind's definition is `vehicleDef`. */
export {
  KIND_AIR_AMBULANCE, KIND_AMBULANCE, KIND_AMV, KIND_BACKPACK, KIND_BUS, KIND_CB90, KIND_CIVILIAN, KIND_DEER, KIND_DRONE, KIND_EPA, KIND_ESCORT, KIND_GOLF_CART, KIND_GTI, KIND_HELI, KIND_HEN, KIND_ION, KIND_ANVIL, KIND_APE, KIND_JEEP, KIND_KADETT, KIND_LOITER, KIND_MEDIC, KIND_MISSILE, KIND_MORTAR, KIND_OFFICER, KIND_OMEGA, KIND_PAK, KIND_PARCEL, KIND_PBV, KIND_PLANE, KIND_POLICE_CAR, KIND_POLICE_HELI, KIND_POLICE_VAN, KIND_RAFT, KIND_ROADSTER, KIND_ROOSTER, KIND_SCANNER, KIND_SAAB_900, KIND_SAAB_9000, KIND_SEAPLANE, KIND_SHIP, KIND_SHIP_GUN, KIND_SIERRA, KIND_SNOWMOBILE, KIND_SNOWRACER, KIND_SPORTS, KIND_SOLDIER, KIND_STAG, KIND_STRF, KIND_STRV, KIND_STRV122, KIND_SUBMARINE, KIND_TANK, KIND_TECHNICAL, KIND_TITAN, KIND_TRANSPORTER, KIND_TUPP, KIND_VOLVO_240, KIND_VOLVO_740, KIND_WALKER, KIND_ZOMBIE,
} from '@/sim/consts'
export { isDrone } from '@/sim/vehicles'

export const FLAG_GROUNDED = 1 << 0
export const FLAG_DEAD = 1 << 1
export const FLAG_CROUCHING = 1 << 2
/** A soldier holds aim with a gun in hand: drawn brought up to the eye. */
export const FLAG_AIMING = 1 << 3
/** A soldier is reloading the gun in hand: played from when the bit comes on (PEOPLE.md#gun-handling). */
export const FLAG_RELOADING = 1 << 4
/** A rooster is mid-crow. */
export const FLAG_CROWING = 1 << 7
/** A deer has its head down grazing: the rooster's crowing bit, as no creature does both. */
export const FLAG_GRAZING = FLAG_CROWING
/** A zombie is reaching back to claw: the rooster's crowing bit, as no soldier sets it. */
export const FLAG_CLAWING = FLAG_CROWING
/** A vehicle's lamps are on: the grounded bit, as a vehicle sends nothing else in its flags. */
export const FLAG_LAMP = FLAG_GROUNDED
/** A vehicle's siren and the beacons of its light bar are on: the dead bit, as a vehicle is wrecked by its health and only a vehicle sends this. */
export const FLAG_SIREN = FLAG_DEAD
/** A vehicle has gone up and is a burnt-out wreck: the crouching bit, as a vehicle never crouches. */
export const FLAG_WRECKED = FLAG_CROUCHING

/** The AK5. */
export const WEAPON_RIFLE = 0
export const WEAPON_SHELL = 1
export const WEAPON_ROCKET = 2
export const WEAPON_WRECK = 3
export const WEAPON_REVOLVER = 4
export const WEAPON_GRENADE = 5
/** The helicopter's nose autocannon: a shell's burst, smaller. */
export const WEAPON_AUTOCANNON = 6
export const WEAPON_SNIPER = 7
/** Shot events only: vehicle `shooter` crashed into something there. */
export const WEAPON_CRASH = 8
/** Shot events only: vehicle `shooter` is scraping along something there, throwing sparks. */
export const WEAPON_SCRAPE = 9
/** A plane's machine guns. Shot events only for a round that hit something; every round's tracer is drawn from the gun's counter. */
export const WEAPON_MG = 10
export const WEAPON_BOMB = 11
/** A vehicle running a soldier down; only ever a kill's weapon. */
export const WEAPON_ROADKILL = 12
/** Ten pellets in one pull; the shot event is where the middle of the spread ended. */
export const WEAPON_SHOTGUN = 13
/** Each further pellet of a multi-ray pull: only where it landed is drawn. */
export const WEAPON_PELLET = 14
/** A flying bullet ended here: the shot event's `shooter` is the bullet's id (`BulletSpawn.id`). */
export const WEAPON_BULLET = 15
/** A shot glanced off vehicle `shooter` at the event's point: a spark and a ping. */
export const WEAPON_RICOCHET = 16
/** The turret of tank `shooter` was shot off at the event's point. */
export const WEAPON_TURRET = 17
/** A mortar bomb going off. */
export const WEAPON_MORTAR = 18
/** An FPV drone's charge going off. */
export const WEAPON_DRONE = 19
/** A hen's egg going off. */
export const WEAPON_EGG = 20
/** A tupp's laser eyes: a shot event for every burn, hit or miss, from vehicle `shooter`, to where it ended. */
export const WEAPON_LASER = 28
/** A loitering drone's warhead going off. */
export const WEAPON_LOITER = 21
/** A flare gun fired from `shooter`'s hand. */
export const WEAPON_FLARE = 22
export const WEAPON_RUBBLE = 23
export const WEAPON_LAUNCHER = 24
/** Ran out of air under the water: a kill with no killer. */
export const WEAPON_DROWN = 25
/** An armour-piercing shell's small burst; `WEAPON_SHELL` is high explosive's. */
export const WEAPON_AP = 27
/** A ship's gun's round shot bursting where it lands. */
export const WEAPON_BALL = 29
/** A round ended in open water at the event's point, the surface there: a splash. */
export const WEAPON_SPLASH = 30
/** `shooter` swung a golf club, its head at the event's point; at a ball, it is struck. */
export const WEAPON_GOLF = 31
/** A golf ball dropped into the cup at the event's point; `shooter` struck it last. */
export const WEAPON_CUP = 32
/** Shot events only: a round went through a window's glass at `x, y, z`, for every client to break that pane. */
export const WEAPON_GLASS = 33
/** A zombie's claws, or its teeth once it has no arms. */
export const WEAPON_CLAW = 34
/** A submarine's guided missile going off. */
export const WEAPON_MISSILE = 35
/** A Titan's fist or foot: punched, thrown or stepped on. */
export const WEAPON_TITAN = 36
/** A Titan's rotary cannon's heavy round bursting. */
export const WEAPON_ROTARY = 37
/** Shot events only: `shooter` threw a disc golf disc, which left their hand at the event's point. */
export const WEAPON_DISC = 38
/** Shot events only: a disc met a basket's chains, the middle of them at the event's point: caught, or through them. */
export const WEAPON_BASKET = 39
/** An Ion's blaster bolt, announced from the fighter where it strikes something. */
export const WEAPON_BLASTER = 40
/** An Anvil's torpedo bursting. */
export const WEAPON_TORPEDO = 41
/** An ape's two hands pulling a limb or the head off a soldier. */
export const WEAPON_TEAR = 42

/** `Limbs`'s lost limbs, the low four bits; the same bits above `LIMB_BLEED_SHIFT` still bleed. Mirrors `LIMB_*`. */
export const LIMB_ARM_L = 1 << 0
export const LIMB_ARM_R = 1 << 1
export const LIMB_LEG_L = 1 << 2
export const LIMB_LEG_R = 1 << 3
export const LIMB_ARMS = LIMB_ARM_L | LIMB_ARM_R
export const LIMB_LEGS = LIMB_LEG_L | LIMB_LEG_R
export const LIMB_ALL = LIMB_ARMS | LIMB_LEGS
export const LIMB_BLEED_SHIFT = 4
/** `Struck::part`: the torso, the head, or a limb by its `LIMB_*` bit. Mirrors `PART_*`. */
export const PART_TORSO = 0
export const PART_HEAD = 1 << 4
/** `Gripped::left` and `right`: a hand of the ape that holds nothing of the soldier. Mirrors `GRIP_NONE`. */
export const GRIP_NONE = 0xff

/** `HullMark`'s style: what a round left on a vehicle's armour. Mirrors `MARK_*`. */
export const MARK_GLANCE = 0
export const MARK_SCUFF = 1
export const MARK_HOLE = 2
export const MARK_PIERCED = 3
/** Set on a hole's style when its round hurt a part inside: the hole smoke and fire come out of. Mirrors `MARK_VITAL`. */
export const MARK_VITAL = 1 << 7
/** Set on a glance's or a scuff's style when its round was a shell's, not a bullet's: a dent worth keeping. Mirrors `MARK_HEAVY`. */
export const MARK_HEAVY = 1 << 6

/** `Armor`'s result: what a vehicle's armour made of a round. Mirrors `ARMOR_*`. */
export const ARMOR_RICOCHET = 0
export const ARMOR_BLOCKED = 1
export const ARMOR_PIERCED = 2
export const ARMOR_SLIT = 3

/** How a soldier died, as in a `Kill`. Mirrors `DEATH_*`. */
export const DEATH_BODY = 0
export const DEATH_HEAD = 1
export const DEATH_BLAST = 2
export const DEATH_ROADKILL = 3
export const DEATH_OVERKILL = 4

/** Indices into `VehicleState.damage`: the body's sides, then the wheels FL, FR, RL, RR. Mirrors `DAMAGE_*`. */
export const DAMAGE_FRONT = 0
export const DAMAGE_REAR = 1
export const DAMAGE_LEFT = 2
export const DAMAGE_RIGHT = 3
export const DAMAGE_WHEELS = 4
/** A tank's slot 4 (its wheels are never hurt): `TURRET_GONE` once the turret has been shot off. */
export const DAMAGE_TURRET = 4
export const TURRET_GONE = 255
/** Slots 8 and 9: a vehicle's parts' states, two bits each (`sim/armor.ts`). Mirrors `DAMAGE_PARTS`. */
export const DAMAGE_PARTS = 8
/** Slot 10: `BURNING` while its fuel is on fire. */
export const DAMAGE_FIRE = 10
export const BURNING = 1
/** A wheel damaged this much has come off. */
export const WHEEL_GONE = 255

export const PROJECTILE_ROCKET = 0
export const PROJECTILE_GRENADE = 1
export const PROJECTILE_SHELL = 2
/** An autocannon round: flies like a shell, bursts smaller. */
export const PROJECTILE_CANNON = 3
export const PROJECTILE_BULLET = 4
/** A bomb dropped from a plane. */
export const PROJECTILE_BOMB = 5
/** A mortar bomb in flight. */
export const PROJECTILE_MORTAR = 6
/** A hen's egg, bouncing until its fuse runs out or smashing where it lands hard. */
export const PROJECTILE_EGG = 7
/** A flare: it climbs, then hangs under its parachute, burning brightly as it drifts down. */
export const PROJECTILE_FLARE = 8
/** A tank gun's high-explosive shell: flies and is drawn as `PROJECTILE_SHELL` (armour-piercing), bursts bigger. */
export const PROJECTILE_HE = 9
/** A ship's gun's round shot: slower than a shell, so it arcs, and bursting small where it lands. */
export const PROJECTILE_BALL = 10
/** A golf ball: flies, bounces and rolls, and rests where it stops until a club strikes it. */
export const PROJECTILE_GOLF_BALL = 11
/** An autocannon's armour-piercing round: flies and is drawn as `PROJECTILE_CANNON`, bursts smaller. */
export const PROJECTILE_CANNON_AP = 12
/** A Titan's rotary cannon's heavy round: as big as a mortar bomb, fired flat, bursting smaller. */
export const PROJECTILE_ROTARY = 13
/** A mortar carrier's bomb, lobbed as a field mortar's is. */
export const PROJECTILE_AMV_BOMB = 14
/** A disc golf driver, in the air or lying where it landed. */
export const PROJECTILE_DISC_DRIVER = 15
/** A disc golf putter. */
export const PROJECTILE_DISC_PUTTER = 16
/** A smoke canister from a tank's dischargers: thrown, then smoking where it lies (`SmokeScreens`). */
export const PROJECTILE_SMOKE = 17
/** An Anvil's torpedo: a glowing charge that speeds up under its own drive and goes through any armour. */
export const PROJECTILE_TORPEDO = 18

/** `Turret`'s flags: a field mortar is hitched to a car, so it is drawn folded up for travel. Mirrors `TURRET_STOWED`. */
export const TURRET_STOWED = 1 << 0
/** `Turret`'s flags: the gun has its second kind of round loaded, a tank gun's high explosive. Mirrors `TURRET_ALT`. */
export const TURRET_ALT = 1 << 1
/** `Turret`'s flags: a beam is charging, and it is burning. Mirrors `TURRET_CHARGING` and `TURRET_BEAM`. */
export const TURRET_CHARGING = 1 << 2
export const TURRET_BEAM = 1 << 3
/** `Turret`'s flags: a machine gun on a mount has overheated and jammed. Mirrors `TURRET_JAMMED`. */
export const TURRET_JAMMED = 1 << 4
/** `Turret`'s flags: a gun loaded all at once has fired its last round and is being loaded. Mirrors `TURRET_EMPTY`. */
export const TURRET_EMPTY = 1 << 5

/** `Arms.flags`: the blip switch is cutting the engine, and either set of guns is jammed. Mirrors `ARMS_*`. */
export const ARMS_CUT = 1 << 0
export const ARMS_JAMMED = 1 << 1
export const ARMS_REAR_JAMMED = 1 << 2

/**
 * `ClientHands.flags` and `Titan.flags`: a hand is closed, and a hand is being moved by its pilot
 * (otherwise it hangs). `Titan.flags` also says which hands hold something. Mirrors `HANDS_*`.
 */
export const HANDS_GRIP_LEFT = 1 << 0
export const HANDS_GRIP_RIGHT = 1 << 1
export const HANDS_REACH_LEFT = 1 << 2
export const HANDS_REACH_RIGHT = 1 << 3
export const HANDS_FULL_LEFT = 1 << 4
export const HANDS_FULL_RIGHT = 1 << 5

/** `Pintle.flags`: the gun is jammed. Mirrors `PINTLE_JAMMED`. */
export const PINTLE_JAMMED = 1 << 0
/** `Sub.flags`: the submarine's periscope is raised. Mirrors `SUB_MAST_UP`. */
export const SUB_MAST_UP = 1 << 0

/** `Thrust.flags`: the rear (boost) nozzles and the lift (hop and hover) nozzles are firing. Mirrors `THRUST_*`. */
export const THRUST_BOOST = 1 << 0
export const THRUST_LIFT = 1 << 1
/** A drone's: its pilot still flies it. A drone sends its battery as `air`. */
export const THRUST_LINKED = 1 << 2
/** A hen's: its wings are spread and still, gliding. A hen sends its stamina as `air`, and `THRUST_LIFT` while it leaps or flaps. */
export const THRUST_GLIDE = 1 << 3
/** A hen's: neither foot is on the ground. */
export const THRUST_AIR = 1 << 4
/** A helicopter's: its rotor is turning slower than `HELI_LOW_ROTOR` with a pilot aboard. It sends its rotor's speed as `air`. */
export const THRUST_LOW_ROTOR = 1 << 5

const CM = 100
const MRAD = 1000

export const toCm = (metres: number) => (Number.isFinite(metres) ? Math.round(metres * CM) : 0)
export const wrapAngle = (radians: number) => radians - Math.PI * 2 * Math.floor((radians + Math.PI) / (Math.PI * 2))
export const toMrad = (radians: number) => (Number.isFinite(radians) ? Math.round(wrapAngle(radians) * MRAD) : 0)
export const fromMrad = (mrad: number) => mrad / MRAD
export const toAxis = (value: number) => (Number.isFinite(value) ? Math.round(Math.max(-1, Math.min(1, value)) * 127) : 0)
export const fromAxis = (value: number) => Math.max(-1, Math.min(1, value / 127))

/** `baseline` is the tick of the newest snapshot rebuilt so far, or 0: the server diffs against it. */
export function encodeInput(frames: readonly InputFrame[], baseline = 0): Uint8Array {
  return encode(writeClientInput({ version: PROTOCOL_VERSION, baseline, frames: frames as InputFrame[] }))
}

/** `Rtc` kinds. */
export const RTC_OFFER = 0
export const RTC_ANSWER = 1
export const RTC_ICE = 2
/** Server → client only: `peer` is on your voice channel. */
export const RTC_JOIN = 3

/** Voice signaling for player `peer`. Goes down the signaling stream, not as a datagram. */
export function encodeRtc(peer: number, kind: number, json: string): Uint8Array {
  return encode(writeRtc({ peer, kind, json }))
}

/** A tap on the delivery phone (`PHONE_*`, GAME-MODES.md#deliveries). Goes down the signaling stream, not as a datagram. */
export function encodePhone(action: number, job: number): Uint8Array {
  return encode(writePhone({ action, job }))
}

/** Where a Titan's pilot wants its fists, centimetres in its hull frame. */
export function encodeHands(hands: ClientHands): Uint8Array {
  return encode(writeClientHands(hands))
}

export function encodePing(nonce: number): Uint8Array {
  return encode(writePing({ nonce }))
}

/** The page is closing its session, for `reason` (`BYE_*`). */
export function encodeBye(reason: number, why: number = WHY_NONE): Uint8Array {
  return encode(writeBye({ reason, why }))
}

/**
 * The tag of a message, a MessagePack array whose first item is it, read without decoding the rest; null
 * for anything else. As `shared::protocol::peek_tag`.
 */
export function tagOf(bytes: Uint8Array): number | null {
  const head = bytes[0]
  const tag = head !== undefined && head >= 0x91 && head <= 0x9f ? bytes[1] : head === 0xdc ? bytes[3] : undefined
  return tag !== undefined && tag <= 0x7f ? tag : null
}

/**
 * Decodes any server message, or returns null for anything malformed or unknown. A snapshot comes back
 * as its bytes, unread: whether it is well formed is for the WASM to say.
 */
export function decodeServer(bytes: Uint8Array): ServerMessage | null {
  if (tagOf(bytes) === S_SNAPSHOT) return { type: 'snapshot', bytes }
  let raw: unknown
  try {
    raw = decode(bytes)
  } catch {
    return null
  }
  return (Array.isArray(raw) && decodeMessage(raw)) || null
}
