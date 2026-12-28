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

/** Entity kinds, generated from `consts.rs`. A vehicle kind's definition is `vehicleDef`. */
export {
  KIND_AIR_AMBULANCE, KIND_AMBULANCE, KIND_AMV, KIND_ARMY_JEEP, KIND_BACKPACK, KIND_BUS, KIND_BV206, KIND_CB90, KIND_CIVILIAN, KIND_COMMANDER, KIND_DEER, KIND_DRONE, KIND_EPA, KIND_ESCORT, KIND_GMLRS, KIND_GOLF_CART, KIND_GTI, KIND_HELI, KIND_HEN, KIND_HIMARS, KIND_ION, KIND_ANVIL, KIND_SKUA, KIND_SKUA_ROBOT, KIND_APE, KIND_JEEP, KIND_KADETT, KIND_LOITER, KIND_MEDIC, KIND_MISSILE, KIND_MORTAR, KIND_OFFICER, KIND_OMEGA, KIND_PAK, KIND_PARCEL, KIND_PBV, KIND_PE2, KIND_PLANE, KIND_POLICE_CAR, KIND_HUEY, KIND_POLICE_VAN, KIND_RAFT, KIND_ROADSTER, KIND_ROOSTER, KIND_SCANNER, KIND_SAAB_900, KIND_SAAB_9000, KIND_SEAPLANE, KIND_SIERRA, KIND_SNOWMOBILE, KIND_SNOWRACER, KIND_SPITFIRE, KIND_SPORTS, KIND_SOLDIER, KIND_STAG, KIND_STRF, KIND_STRV, KIND_STRV122, KIND_SUBMARINE, KIND_TANK, KIND_RG32, KIND_TITAN, KIND_TRANSPORTER, KIND_TUPP, KIND_VOLVO_240, KIND_VOLVO_740, KIND_WALKER, KIND_ZOMBIE,
} from '@/sim/consts'
import { LIMB_ARM_L, LIMB_ARM_R, LIMB_LEG_L, LIMB_LEG_R } from './protocol-consts.generated'
export * from './protocol-consts.generated'
export { isDrone } from '@/sim/vehicles'

export const LIMB_ARMS = LIMB_ARM_L | LIMB_ARM_R
export const LIMB_LEGS = LIMB_LEG_L | LIMB_LEG_R
export const LIMB_ALL = LIMB_ARMS | LIMB_LEGS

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
