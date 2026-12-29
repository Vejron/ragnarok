// GENERATED from crates/shared/src/protocol.rs by its tests. Do not edit: change the Rust and
// run `UPDATE_PARITY=1 cargo test -p shared`. What each message means is documented there.

import * as w from './wire'

export const C_INPUT = 0
export const C_PING = 1
export const C_RTC = 2
export const C_HANDS = 3
export const C_BYE = 4
export const C_PHONE = 5
export const C_AIM = 6
export const S_WELCOME = 0
export const S_SNAPSHOT = 1
export const S_PONG = 2
export const S_LEAVE = 3
export const S_KILL = 4
export const S_SCORES = 5
export const S_DESTROYED = 6
export const S_DAMAGED = 7
export const S_HIT = 8
export const S_RTC = 9
export const S_CARVED = 10
export const S_PROFILES = 11
export const S_NOTICE = 12
export const S_BUILT = 13
export const S_CRATERED = 14
export const S_DUG = 15
export const S_ARMOR = 16
export const S_MARKS = 17
export const S_BACKPACK = 18
export const S_GATES = 19
export const S_JOBS = 20
export const S_DELIVERED = 21
export const S_HEALED = 22
export const S_REGROWN = 23
export const S_WASHED = 24
export const S_ORDERED = 25
export const S_SOLD = 26
export const S_FRONT = 27
export const S_PROMOTED = 28
export const S_TOLL = 29
export const S_EARNED = 30

export interface BulletSpawn {
  id: number
  shooter: number
  item: number
  x: number
  y: number
  z: number
  vx: number
  vy: number
  vz: number
  tick: number
  reach: number
}

export interface InputFrame {
  seq: number
  strafe: number
  forward: number
  yaw: number
  buttons: number
  pitch: number
  view: number
  slot: number
  collective: number
  hands: [number, number, number, number, number, number] | null
}

export interface ClientInput {
  version: number
  baseline: number
  frames: InputFrame[]
}

export interface Ping {
  nonce: number
}

export interface Bye {
  reason: number
  why: number
}

export interface ClientHands {
  lx: number
  ly: number
  lz: number
  rx: number
  ry: number
  rz: number
  flags: number
}

export interface ClientAim {
  x: number
  y: number
  z: number
  yaw: number
  pitch: number
  speed: number
}

export interface Phone {
  action: number
  job: number
}

export interface Welcome {
  type: 'welcome'
  version: number
  id: number
  tickRate: number
  snapshotEvery: number
  worldHash: number
  build: number
  rules: number
  dayStart: number
  daySeconds: number
}

export interface HullMark {
  vehicle: number
  style: number
  x: number
  y: number
  z: number
  dx: number
  dy: number
  dz: number
}

export interface ShotEvent {
  shooter: number
  weapon: number
  x: number
  y: number
  z: number
  yaw: number
  dip: number
}

export interface Pong {
  type: 'pong'
  nonce: number
}

export interface Leave {
  type: 'leave'
  id: number
}

export interface Kill {
  type: 'kill'
  killer: number
  victim: number
  weapon: number
  killerKills: number
  victimDeaths: number
  style: number
  yaw: number
  power: number
}

export interface Score {
  id: number
  kills: number
  deaths: number
  held: number
  cash: number
  rank: number
}

export interface Scores {
  type: 'scores'
  scores: Score[]
}

export interface ProfileEntry {
  id: number
  name: string
  color: number
  team: number
  bot: boolean
}

export interface Profiles {
  type: 'profiles'
  players: ProfileEntry[]
}

export interface Notice {
  type: 'notice'
  kind: number
  text: string
}

export interface DestroyedObject {
  kind: number
  col: number
  row: number
  index: number
  yaw: number
  force: number
  stage: number
}

export interface Destroyed {
  type: 'destroyed'
  objects: DestroyedObject[]
}

export interface DamagedBuilding {
  col: number
  row: number
  index: number
  stage: number
  mark: [number, number, number] | null
}

export interface Damaged {
  type: 'damaged'
  buildings: DamagedBuilding[]
}

export interface CarvedBuilding {
  col: number
  row: number
  index: number
  point: [number, number, number]
  blasted: number[]
  fell: number[]
}

export interface Carved {
  type: 'carved'
  live: boolean
  buildings: CarvedBuilding[]
}

export interface BuiltCube {
  x: number
  y: number
  z: number
  color: number
  material: number
}

export interface CubePos {
  x: number
  y: number
  z: number
}

export interface Built {
  type: 'built'
  live: boolean
  placed: BuiltCube[]
  removed: CubePos[]
  fell: CubePos[]
}

export interface GateState {
  col: number
  row: number
  index: number
  door: number
  open: boolean
}

export interface Gates {
  type: 'gates'
  live: boolean
  gates: GateState[]
}

export interface CraterEntry {
  x: number
  z: number
  radius: number
  depth: number
  yaw: number
  dip: number
  contact: number
  solid: boolean
  print: boolean
  age: number
}

export interface Cratered {
  type: 'cratered'
  live: boolean
  craters: CraterEntry[]
}

export interface DugTile {
  col: number
  row: number
  runs: number[]
}

export interface Dug {
  type: 'dug'
  tiles: DugTile[]
}

export interface RegrownObject {
  kind: number
  col: number
  row: number
  index: number
  stage: number
}

export interface Regrown {
  type: 'regrown'
  objects: RegrownObject[]
}

export interface HealedTile {
  col: number
  row: number
}

export interface Healed {
  type: 'healed'
  tiles: HealedTile[]
}

export interface Marks {
  type: 'marks'
  tick: number
  marks: HullMark[]
}

export interface Backpack {
  type: 'backpack'
  x: number
  z: number
  radius: number
  carrier: number
  held: number
}

export interface JobOffer {
  id: number
  shopX: number
  shopZ: number
  houseX: number
  houseZ: number
  pay: number
  par: number
}

export interface JobState {
  id: number
  stage: number
  x: number
  z: number
  pay: number
  left: number
}

export interface Jobs {
  type: 'jobs'
  offers: JobOffer[]
  mine: JobState[]
}

export interface FrontPlace {
  name: string
  x: number
  z: number
  poleX: number
  poleZ: number
  radius: number
  owner: number
  taker: number
  progress: number
  contested: boolean
  home: number
  alarm: number
}

export interface FrontOrder {
  kind: number
  place: number
  x: number
  z: number
  left: number
}

export interface FrontVehicle {
  id: number
  kind: number
  x: number
  z: number
}

export interface Front {
  type: 'front'
  blue: string
  red: string
  places: FrontPlace[]
  left: number
  blueKills: number
  redKills: number
  outcome: number
  vehicles: FrontVehicle[]
  seen: FrontVehicle[]
  orders: FrontOrder[]
  next: string
  drop: number
  dropX: number
  dropZ: number
  dropLeft: number
}

export interface Promoted {
  type: 'promoted'
  id: number
  rank: number
}

export interface Earned {
  type: 'earned'
  merit: number
  what: string
}

export interface Loss {
  kind: number
  blue: number
  red: number
  yours: number
}

export interface Toll {
  type: 'toll'
  losses: Loss[]
  merit: number
}

export interface Washed {
  type: 'washed'
  vehicles: number[]
}

export interface Ordered {
  type: 'ordered'
  by: number
  kind: number
  vehicle: number
  cash: number
  dealer: number
}

export interface Sold {
  type: 'sold'
  by: number
  kind: number
  vehicle: number
  pay: number
  cash: number
  dealer: number
}

export interface Delivered {
  type: 'delivered'
  by: number
  courier: number
  job: number
  pay: number
  cash: number
}

export interface Armor {
  type: 'armor'
  role: number
  vehicle: number
  result: number
  hurt: number
  gone: number
  killed: number
  x: number
  y: number
  z: number
}

export interface Hit {
  type: 'hit'
  role: number
  kind: number
  amount: number
  weapon: number
  bearing: number | null
  x: number
  y: number
  z: number
  target: number
  part: number
}

export interface Rtc {
  type: 'rtc'
  peer: number
  kind: number
  json: string
}

export type ServerMessage = Welcome | Pong | Leave | Kill | Scores | Profiles | Notice | Destroyed | Damaged | Carved | Built | Gates | Cratered | Dug | Regrown | Healed | Marks | Backpack | Jobs | Front | Promoted | Earned | Toll | Washed | Ordered | Sold | Delivered | Armor | Hit | Rtc

function decodeHullMark(r: unknown): HullMark | undefined {
  if (!Array.isArray(r) || r.length !== 8) return undefined
  const vehicle = w.int(r[0])
  const style = w.int(r[1])
  const x = w.int(r[2])
  const y = w.int(r[3])
  const z = w.int(r[4])
  const dx = w.int(r[5])
  const dy = w.int(r[6])
  const dz = w.int(r[7])
  if (vehicle === undefined || style === undefined || x === undefined || y === undefined || z === undefined || dx === undefined || dy === undefined || dz === undefined) return undefined
  return { vehicle, style, x: x / 100, y: y / 100, z: z / 100, dx, dy, dz }
}

function decodeScore(r: unknown): Score | undefined {
  if (!Array.isArray(r) || r.length !== 6) return undefined
  const id = w.int(r[0])
  const kills = w.int(r[1])
  const deaths = w.int(r[2])
  const held = w.int(r[3])
  const cash = w.int(r[4])
  const rank = w.int(r[5])
  if (id === undefined || kills === undefined || deaths === undefined || held === undefined || cash === undefined || rank === undefined) return undefined
  return { id, kills, deaths, held, cash, rank }
}

function decodeProfileEntry(r: unknown): ProfileEntry | undefined {
  if (!Array.isArray(r) || r.length !== 5) return undefined
  const id = w.int(r[0])
  const name = w.text(r[1])
  const color = w.int(r[2])
  const team = w.int(r[3])
  const bot = w.bool(r[4])
  if (id === undefined || name === undefined || color === undefined || team === undefined || bot === undefined) return undefined
  return { id, name, color, team, bot }
}

function decodeDestroyedObject(r: unknown): DestroyedObject | undefined {
  if (!Array.isArray(r) || r.length !== 7) return undefined
  const kind = w.int(r[0])
  const col = w.int(r[1])
  const row = w.int(r[2])
  const index = w.int(r[3])
  const yaw = w.int(r[4])
  const force = w.int(r[5])
  const stage = w.int(r[6])
  if (kind === undefined || col === undefined || row === undefined || index === undefined || yaw === undefined || force === undefined || stage === undefined) return undefined
  return { kind, col, row, index, yaw: yaw / 1000, force: force / 255, stage }
}

function decodeDamagedBuilding(r: unknown): DamagedBuilding | undefined {
  if (!Array.isArray(r) || r.length !== 5) return undefined
  const col = w.int(r[0])
  const row = w.int(r[1])
  const index = w.int(r[2])
  const stage = w.int(r[3])
  const mark = w.optional(r[4], (v) => w.ints(v, 3) as [number, number, number] | undefined)
  if (col === undefined || row === undefined || index === undefined || stage === undefined || mark === undefined) return undefined
  return { col, row, index, stage, mark: mark === null ? null : mark.map((v) => v / 100) as [number, number, number] }
}

function decodeCarvedBuilding(r: unknown): CarvedBuilding | undefined {
  if (!Array.isArray(r) || r.length !== 6) return undefined
  const col = w.int(r[0])
  const row = w.int(r[1])
  const index = w.int(r[2])
  const point = w.ints(r[3], 3) as [number, number, number] | undefined
  const blasted = w.ints(r[4])
  const fell = w.ints(r[5])
  if (col === undefined || row === undefined || index === undefined || point === undefined || blasted === undefined || fell === undefined) return undefined
  return { col, row, index, point: point.map((v) => v / 100) as [number, number, number], blasted, fell }
}

function decodeBuiltCube(r: unknown): BuiltCube | undefined {
  if (!Array.isArray(r) || r.length !== 5) return undefined
  const x = w.int(r[0])
  const y = w.int(r[1])
  const z = w.int(r[2])
  const color = w.int(r[3])
  const material = w.int(r[4])
  if (x === undefined || y === undefined || z === undefined || color === undefined || material === undefined) return undefined
  return { x, y, z, color, material }
}

function decodeCubePos(r: unknown): CubePos | undefined {
  if (!Array.isArray(r) || r.length !== 3) return undefined
  const x = w.int(r[0])
  const y = w.int(r[1])
  const z = w.int(r[2])
  if (x === undefined || y === undefined || z === undefined) return undefined
  return { x, y, z }
}

function decodeGateState(r: unknown): GateState | undefined {
  if (!Array.isArray(r) || r.length !== 5) return undefined
  const col = w.int(r[0])
  const row = w.int(r[1])
  const index = w.int(r[2])
  const door = w.int(r[3])
  const open = w.bool(r[4])
  if (col === undefined || row === undefined || index === undefined || door === undefined || open === undefined) return undefined
  return { col, row, index, door, open }
}

function decodeCraterEntry(r: unknown): CraterEntry | undefined {
  if (!Array.isArray(r) || r.length !== 10) return undefined
  const x = w.int(r[0])
  const z = w.int(r[1])
  const radius = w.int(r[2])
  const depth = w.int(r[3])
  const yaw = w.int(r[4])
  const dip = w.int(r[5])
  const contact = w.int(r[6])
  const solid = w.bool(r[7])
  const print = w.bool(r[8])
  const age = w.int(r[9])
  if (x === undefined || z === undefined || radius === undefined || depth === undefined || yaw === undefined || dip === undefined || contact === undefined || solid === undefined || print === undefined || age === undefined) return undefined
  return { x, z, radius, depth, yaw: yaw / 1000, dip: dip / 255, contact: contact / 255, solid, print, age }
}

function decodeDugTile(r: unknown): DugTile | undefined {
  if (!Array.isArray(r) || r.length !== 3) return undefined
  const col = w.int(r[0])
  const row = w.int(r[1])
  const runs = w.ints(r[2])
  if (col === undefined || row === undefined || runs === undefined) return undefined
  return { col, row, runs }
}

function decodeRegrownObject(r: unknown): RegrownObject | undefined {
  if (!Array.isArray(r) || r.length !== 5) return undefined
  const kind = w.int(r[0])
  const col = w.int(r[1])
  const row = w.int(r[2])
  const index = w.int(r[3])
  const stage = w.int(r[4])
  if (kind === undefined || col === undefined || row === undefined || index === undefined || stage === undefined) return undefined
  return { kind, col, row, index, stage }
}

function decodeHealedTile(r: unknown): HealedTile | undefined {
  if (!Array.isArray(r) || r.length !== 2) return undefined
  const col = w.int(r[0])
  const row = w.int(r[1])
  if (col === undefined || row === undefined) return undefined
  return { col, row }
}

function decodeJobOffer(r: unknown): JobOffer | undefined {
  if (!Array.isArray(r) || r.length !== 7) return undefined
  const id = w.int(r[0])
  const shopX = w.int(r[1])
  const shopZ = w.int(r[2])
  const houseX = w.int(r[3])
  const houseZ = w.int(r[4])
  const pay = w.int(r[5])
  const par = w.int(r[6])
  if (id === undefined || shopX === undefined || shopZ === undefined || houseX === undefined || houseZ === undefined || pay === undefined || par === undefined) return undefined
  return { id, shopX: shopX / 100, shopZ: shopZ / 100, houseX: houseX / 100, houseZ: houseZ / 100, pay, par }
}

function decodeJobState(r: unknown): JobState | undefined {
  if (!Array.isArray(r) || r.length !== 6) return undefined
  const id = w.int(r[0])
  const stage = w.int(r[1])
  const x = w.int(r[2])
  const z = w.int(r[3])
  const pay = w.int(r[4])
  const left = w.int(r[5])
  if (id === undefined || stage === undefined || x === undefined || z === undefined || pay === undefined || left === undefined) return undefined
  return { id, stage, x: x / 100, z: z / 100, pay, left }
}

function decodeFrontPlace(r: unknown): FrontPlace | undefined {
  if (!Array.isArray(r) || r.length !== 12) return undefined
  const name = w.text(r[0])
  const x = w.int(r[1])
  const z = w.int(r[2])
  const poleX = w.int(r[3])
  const poleZ = w.int(r[4])
  const radius = w.int(r[5])
  const owner = w.int(r[6])
  const taker = w.int(r[7])
  const progress = w.int(r[8])
  const contested = w.bool(r[9])
  const home = w.int(r[10])
  const alarm = w.int(r[11])
  if (name === undefined || x === undefined || z === undefined || poleX === undefined || poleZ === undefined || radius === undefined || owner === undefined || taker === undefined || progress === undefined || contested === undefined || home === undefined || alarm === undefined) return undefined
  return { name, x: x / 100, z: z / 100, poleX: poleX / 100, poleZ: poleZ / 100, radius: radius / 100, owner, taker, progress: progress / 255, contested, home, alarm }
}

function decodeFrontOrder(r: unknown): FrontOrder | undefined {
  if (!Array.isArray(r) || r.length !== 5) return undefined
  const kind = w.int(r[0])
  const place = w.int(r[1])
  const x = w.int(r[2])
  const z = w.int(r[3])
  const left = w.int(r[4])
  if (kind === undefined || place === undefined || x === undefined || z === undefined || left === undefined) return undefined
  return { kind, place, x: x / 100, z: z / 100, left }
}

function decodeFrontVehicle(r: unknown): FrontVehicle | undefined {
  if (!Array.isArray(r) || r.length !== 4) return undefined
  const id = w.int(r[0])
  const kind = w.int(r[1])
  const x = w.int(r[2])
  const z = w.int(r[3])
  if (id === undefined || kind === undefined || x === undefined || z === undefined) return undefined
  return { id, kind, x: x / 100, z: z / 100 }
}

function decodeLoss(r: unknown): Loss | undefined {
  if (!Array.isArray(r) || r.length !== 4) return undefined
  const kind = w.int(r[0])
  const blue = w.int(r[1])
  const red = w.int(r[2])
  const yours = w.int(r[3])
  if (kind === undefined || blue === undefined || red === undefined || yours === undefined) return undefined
  return { kind, blue, red, yours }
}

function decodeWelcome(r: readonly unknown[]): Welcome | undefined {
  if (r.length !== 10) return undefined
  const version = w.int(r[1])
  const id = w.int(r[2])
  const tickRate = w.int(r[3])
  const snapshotEvery = w.int(r[4])
  const worldHash = w.int(r[5])
  const build = w.int(r[6])
  const rules = w.int(r[7])
  const dayStart = w.int(r[8])
  const daySeconds = w.int(r[9])
  if (version === undefined || id === undefined || tickRate === undefined || snapshotEvery === undefined || worldHash === undefined || build === undefined || rules === undefined || dayStart === undefined || daySeconds === undefined) return undefined
  return { type: 'welcome', version, id, tickRate, snapshotEvery, worldHash, build, rules, dayStart, daySeconds }
}

function decodePong(r: readonly unknown[]): Pong | undefined {
  if (r.length !== 2) return undefined
  const nonce = w.int(r[1])
  if (nonce === undefined) return undefined
  return { type: 'pong', nonce }
}

function decodeLeave(r: readonly unknown[]): Leave | undefined {
  if (r.length !== 2) return undefined
  const id = w.int(r[1])
  if (id === undefined) return undefined
  return { type: 'leave', id }
}

function decodeKill(r: readonly unknown[]): Kill | undefined {
  if (r.length !== 9) return undefined
  const killer = w.int(r[1])
  const victim = w.int(r[2])
  const weapon = w.int(r[3])
  const killerKills = w.int(r[4])
  const victimDeaths = w.int(r[5])
  const style = w.int(r[6])
  const yaw = w.int(r[7])
  const power = w.int(r[8])
  if (killer === undefined || victim === undefined || weapon === undefined || killerKills === undefined || victimDeaths === undefined || style === undefined || yaw === undefined || power === undefined) return undefined
  return { type: 'kill', killer, victim, weapon, killerKills, victimDeaths, style, yaw: yaw / 1000, power: power / 5 }
}

function decodeScores(r: readonly unknown[]): Scores | undefined {
  if (r.length !== 2) return undefined
  const scores = w.list(r[1], decodeScore)
  if (scores === undefined) return undefined
  return { type: 'scores', scores }
}

function decodeProfiles(r: readonly unknown[]): Profiles | undefined {
  if (r.length !== 2) return undefined
  const players = w.list(r[1], decodeProfileEntry)
  if (players === undefined) return undefined
  return { type: 'profiles', players }
}

function decodeNotice(r: readonly unknown[]): Notice | undefined {
  if (r.length !== 3) return undefined
  const kind = w.int(r[1])
  const text = w.text(r[2])
  if (kind === undefined || text === undefined) return undefined
  return { type: 'notice', kind, text }
}

function decodeDestroyed(r: readonly unknown[]): Destroyed | undefined {
  if (r.length !== 2) return undefined
  const objects = w.list(r[1], decodeDestroyedObject)
  if (objects === undefined) return undefined
  return { type: 'destroyed', objects }
}

function decodeDamaged(r: readonly unknown[]): Damaged | undefined {
  if (r.length !== 2) return undefined
  const buildings = w.list(r[1], decodeDamagedBuilding)
  if (buildings === undefined) return undefined
  return { type: 'damaged', buildings }
}

function decodeCarved(r: readonly unknown[]): Carved | undefined {
  if (r.length !== 3) return undefined
  const live = w.bool(r[1])
  const buildings = w.list(r[2], decodeCarvedBuilding)
  if (live === undefined || buildings === undefined) return undefined
  return { type: 'carved', live, buildings }
}

function decodeBuilt(r: readonly unknown[]): Built | undefined {
  if (r.length !== 5) return undefined
  const live = w.bool(r[1])
  const placed = w.list(r[2], decodeBuiltCube)
  const removed = w.list(r[3], decodeCubePos)
  const fell = w.list(r[4], decodeCubePos)
  if (live === undefined || placed === undefined || removed === undefined || fell === undefined) return undefined
  return { type: 'built', live, placed, removed, fell }
}

function decodeGates(r: readonly unknown[]): Gates | undefined {
  if (r.length !== 3) return undefined
  const live = w.bool(r[1])
  const gates = w.list(r[2], decodeGateState)
  if (live === undefined || gates === undefined) return undefined
  return { type: 'gates', live, gates }
}

function decodeCratered(r: readonly unknown[]): Cratered | undefined {
  if (r.length !== 3) return undefined
  const live = w.bool(r[1])
  const craters = w.list(r[2], decodeCraterEntry)
  if (live === undefined || craters === undefined) return undefined
  return { type: 'cratered', live, craters }
}

function decodeDug(r: readonly unknown[]): Dug | undefined {
  if (r.length !== 2) return undefined
  const tiles = w.list(r[1], decodeDugTile)
  if (tiles === undefined) return undefined
  return { type: 'dug', tiles }
}

function decodeRegrown(r: readonly unknown[]): Regrown | undefined {
  if (r.length !== 2) return undefined
  const objects = w.list(r[1], decodeRegrownObject)
  if (objects === undefined) return undefined
  return { type: 'regrown', objects }
}

function decodeHealed(r: readonly unknown[]): Healed | undefined {
  if (r.length !== 2) return undefined
  const tiles = w.list(r[1], decodeHealedTile)
  if (tiles === undefined) return undefined
  return { type: 'healed', tiles }
}

function decodeMarks(r: readonly unknown[]): Marks | undefined {
  if (r.length !== 3) return undefined
  const tick = w.int(r[1])
  const marks = w.list(r[2], decodeHullMark)
  if (tick === undefined || marks === undefined) return undefined
  return { type: 'marks', tick, marks }
}

function decodeBackpack(r: readonly unknown[]): Backpack | undefined {
  if (r.length !== 6) return undefined
  const x = w.int(r[1])
  const z = w.int(r[2])
  const radius = w.int(r[3])
  const carrier = w.int(r[4])
  const held = w.int(r[5])
  if (x === undefined || z === undefined || radius === undefined || carrier === undefined || held === undefined) return undefined
  return { type: 'backpack', x: x / 100, z: z / 100, radius: radius / 100, carrier, held }
}

function decodeJobs(r: readonly unknown[]): Jobs | undefined {
  if (r.length !== 3) return undefined
  const offers = w.list(r[1], decodeJobOffer)
  const mine = w.list(r[2], decodeJobState)
  if (offers === undefined || mine === undefined) return undefined
  return { type: 'jobs', offers, mine }
}

function decodeFront(r: readonly unknown[]): Front | undefined {
  if (r.length !== 16) return undefined
  const blue = w.text(r[1])
  const red = w.text(r[2])
  const places = w.list(r[3], decodeFrontPlace)
  const left = w.int(r[4])
  const blueKills = w.int(r[5])
  const redKills = w.int(r[6])
  const outcome = w.int(r[7])
  const vehicles = w.list(r[8], decodeFrontVehicle)
  const seen = w.list(r[9], decodeFrontVehicle)
  const orders = w.list(r[10], decodeFrontOrder)
  const next = w.text(r[11])
  const drop = w.int(r[12])
  const dropX = w.int(r[13])
  const dropZ = w.int(r[14])
  const dropLeft = w.int(r[15])
  if (blue === undefined || red === undefined || places === undefined || left === undefined || blueKills === undefined || redKills === undefined || outcome === undefined || vehicles === undefined || seen === undefined || orders === undefined || next === undefined || drop === undefined || dropX === undefined || dropZ === undefined || dropLeft === undefined) return undefined
  return { type: 'front', blue, red, places, left, blueKills, redKills, outcome, vehicles, seen, orders, next, drop, dropX: dropX / 100, dropZ: dropZ / 100, dropLeft }
}

function decodePromoted(r: readonly unknown[]): Promoted | undefined {
  if (r.length !== 3) return undefined
  const id = w.int(r[1])
  const rank = w.int(r[2])
  if (id === undefined || rank === undefined) return undefined
  return { type: 'promoted', id, rank }
}

function decodeEarned(r: readonly unknown[]): Earned | undefined {
  if (r.length !== 3) return undefined
  const merit = w.int(r[1])
  const what = w.text(r[2])
  if (merit === undefined || what === undefined) return undefined
  return { type: 'earned', merit, what }
}

function decodeToll(r: readonly unknown[]): Toll | undefined {
  if (r.length !== 3) return undefined
  const losses = w.list(r[1], decodeLoss)
  const merit = w.int(r[2])
  if (losses === undefined || merit === undefined) return undefined
  return { type: 'toll', losses, merit }
}

function decodeWashed(r: readonly unknown[]): Washed | undefined {
  if (r.length !== 2) return undefined
  const vehicles = w.ints(r[1])
  if (vehicles === undefined) return undefined
  return { type: 'washed', vehicles }
}

function decodeOrdered(r: readonly unknown[]): Ordered | undefined {
  if (r.length !== 6) return undefined
  const by = w.int(r[1])
  const kind = w.int(r[2])
  const vehicle = w.int(r[3])
  const cash = w.int(r[4])
  const dealer = w.int(r[5])
  if (by === undefined || kind === undefined || vehicle === undefined || cash === undefined || dealer === undefined) return undefined
  return { type: 'ordered', by, kind, vehicle, cash, dealer }
}

function decodeSold(r: readonly unknown[]): Sold | undefined {
  if (r.length !== 7) return undefined
  const by = w.int(r[1])
  const kind = w.int(r[2])
  const vehicle = w.int(r[3])
  const pay = w.int(r[4])
  const cash = w.int(r[5])
  const dealer = w.int(r[6])
  if (by === undefined || kind === undefined || vehicle === undefined || pay === undefined || cash === undefined || dealer === undefined) return undefined
  return { type: 'sold', by, kind, vehicle, pay, cash, dealer }
}

function decodeDelivered(r: readonly unknown[]): Delivered | undefined {
  if (r.length !== 6) return undefined
  const by = w.int(r[1])
  const courier = w.int(r[2])
  const job = w.int(r[3])
  const pay = w.int(r[4])
  const cash = w.int(r[5])
  if (by === undefined || courier === undefined || job === undefined || pay === undefined || cash === undefined) return undefined
  return { type: 'delivered', by, courier, job, pay, cash }
}

function decodeArmor(r: readonly unknown[]): Armor | undefined {
  if (r.length !== 10) return undefined
  const role = w.int(r[1])
  const vehicle = w.int(r[2])
  const result = w.int(r[3])
  const hurt = w.int(r[4])
  const gone = w.int(r[5])
  const killed = w.int(r[6])
  const x = w.int(r[7])
  const y = w.int(r[8])
  const z = w.int(r[9])
  if (role === undefined || vehicle === undefined || result === undefined || hurt === undefined || gone === undefined || killed === undefined || x === undefined || y === undefined || z === undefined) return undefined
  return { type: 'armor', role, vehicle, result, hurt, gone, killed, x: x / 100, y: y / 100, z: z / 100 }
}

function decodeHit(r: readonly unknown[]): Hit | undefined {
  if (r.length !== 11) return undefined
  const role = w.int(r[1])
  const kind = w.int(r[2])
  const amount = w.int(r[3])
  const weapon = w.int(r[4])
  const bearing = w.optional(r[5], (v) => w.int(v))
  const x = w.int(r[6])
  const y = w.int(r[7])
  const z = w.int(r[8])
  const target = w.int(r[9])
  const part = w.int(r[10])
  if (role === undefined || kind === undefined || amount === undefined || weapon === undefined || bearing === undefined || x === undefined || y === undefined || z === undefined || target === undefined || part === undefined) return undefined
  return { type: 'hit', role, kind, amount, weapon, bearing: bearing === null ? null : bearing / 1000, x: x / 100, y: y / 100, z: z / 100, target, part }
}

function decodeRtc(r: readonly unknown[]): Rtc | undefined {
  if (r.length !== 4) return undefined
  const peer = w.int(r[1])
  const kind = w.int(r[2])
  const json = w.text(r[3])
  if (peer === undefined || kind === undefined || json === undefined) return undefined
  return { type: 'rtc', peer, kind, json }
}

/** A server message, from its MessagePack array: undefined if it is malformed or not one. */
export function decodeMessage(r: readonly unknown[]): ServerMessage | undefined {
  switch (r[0]) {
    case S_WELCOME:
      return decodeWelcome(r)
    case S_PONG:
      return decodePong(r)
    case S_LEAVE:
      return decodeLeave(r)
    case S_KILL:
      return decodeKill(r)
    case S_SCORES:
      return decodeScores(r)
    case S_PROFILES:
      return decodeProfiles(r)
    case S_NOTICE:
      return decodeNotice(r)
    case S_DESTROYED:
      return decodeDestroyed(r)
    case S_DAMAGED:
      return decodeDamaged(r)
    case S_CARVED:
      return decodeCarved(r)
    case S_BUILT:
      return decodeBuilt(r)
    case S_GATES:
      return decodeGates(r)
    case S_CRATERED:
      return decodeCratered(r)
    case S_DUG:
      return decodeDug(r)
    case S_REGROWN:
      return decodeRegrown(r)
    case S_HEALED:
      return decodeHealed(r)
    case S_MARKS:
      return decodeMarks(r)
    case S_BACKPACK:
      return decodeBackpack(r)
    case S_JOBS:
      return decodeJobs(r)
    case S_FRONT:
      return decodeFront(r)
    case S_PROMOTED:
      return decodePromoted(r)
    case S_EARNED:
      return decodeEarned(r)
    case S_TOLL:
      return decodeToll(r)
    case S_WASHED:
      return decodeWashed(r)
    case S_ORDERED:
      return decodeOrdered(r)
    case S_SOLD:
      return decodeSold(r)
    case S_DELIVERED:
      return decodeDelivered(r)
    case S_ARMOR:
      return decodeArmor(r)
    case S_HIT:
      return decodeHit(r)
    case S_RTC:
      return decodeRtc(r)
    default:
      return undefined
  }
}

export const writeInputFrame = (m: InputFrame): unknown[] => [m.seq, m.strafe, m.forward, m.yaw, m.buttons, m.pitch, m.view, m.slot, m.collective, m.hands]

export const writeClientInput = (m: ClientInput): unknown[] => [C_INPUT, m.version, m.baseline, m.frames.map(writeInputFrame)]

export const writePing = (m: Ping): unknown[] => [C_PING, m.nonce]

export const writeBye = (m: Bye): unknown[] => [C_BYE, m.reason, m.why]

export const writeClientHands = (m: ClientHands): unknown[] => [C_HANDS, m.lx, m.ly, m.lz, m.rx, m.ry, m.rz, m.flags]

export const writeClientAim = (m: ClientAim): unknown[] => [C_AIM, m.x, m.y, m.z, m.yaw, m.pitch, m.speed]

export const writePhone = (m: Phone): unknown[] => [C_PHONE, m.action, m.job]

export const writeRtc = (m: Omit<Rtc, 'type'>): unknown[] => [C_RTC, m.peer, m.kind, m.json]
