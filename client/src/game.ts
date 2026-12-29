import { Quaternion, Vector3 } from '@ragnarok/engine'
import {
  ALARM_BOMBERS, FLAG_GROUNDED, NOTICE_ALARM, NOTICE_ORDER, NOTICE_SAY, encodeInput, encodePing, toAxis, toMrad, type ClientHands, type InputFrame, type ServerMessage } from './net/codec'
import type { DriveState, Entity } from './entities/units'
import init, { Audible, Backoff, Flinch, Mounted, Others, People as WasmPeople, RttEstimator, ServerClock, TitanGuard } from './sim/wasm/sim'
import { ConnectionHealth } from './net/health'
import { Transport } from './net/transport'
import {
  BUTTON_CROUCH, BUTTON_FIRE, BUTTON_RELOAD, BUTTON_RUN, BYE_LEAVING, BYE_REJOINING, CROUCH_EYE_DROP, PRONE_EYE_AHEAD, PRONE_EYE_HEIGHT, SLIDE_MIN_SPEED, EYE_HEIGHT, INPUT_REDUNDANCY, PLAYER_MAX_HP, PROTOCOL_VERSION,
  SHELL_COOLDOWN_TICKS, STANDING_Y, STANCE_CHUTE, STANCE_DIVE, STANCE_PRONE, STANCE_SWIM, STANCE_GHOST,
  DOOM_TICKS, HIMARS_STILL, TICK_DT, TICK_MS, TICK_RATE, TITAN_FIST_RADIUS, TITAN_REACH, LIFT_RIDER_CENTRE, STAMINA_FULL, CARRY_SKIS, SUB_LAUNCH_DEPTH, DEALER_REACH, INTEREST_RADIUS, INTEREST_HYSTERESIS, TEAM_BLUE, TEAM_RED } from './sim/consts'
import { easeSway, sway, swayAmplitude } from './sway'
import { mayPlace } from './sim/bricks'
import { isMissile } from './sim/kinds'
import { crewGun, vehicleDef } from './sim/vehicles'
import { blockedAt, lookDir, spreadPixels } from './aimline'
import { Meter, called } from './sim/golf'
import { calledThrow } from './sim/disc'
import { ITEM_DISC_DRIVER, ITEM_DISC_PUTTER, ITEM_DRIVER, ITEM_NONE, fillsHands, pelletSpread, itemDef, type ItemDef, type ItemSlot } from './sim/items'
import { backswingPhase, downswingPhase } from './render/golfclub'
import { InputController, type PhoneApp } from './sim/input'
import type { Character } from './render/character'
import { loadSim, lying, SimMotor, type CharacterState, type Neighbour, type VehiclePose } from './sim/motor'
import { Terrain } from './sim/terrain'
import { VehicleDriver, type DrivenPose, type Feet, type Fists, type Swing } from './sim/driver'
import { carried } from './sim/rear'
import { Predictor } from './sim/predict'
import type { Vec3 } from './sim/motor'
import { danger } from './sim/grenade'
import { Effects } from './render/effects'
import { setTreeWind } from './render/trees'
import { smallArmsOf } from './render/gunfire'
import { CLIMB_SHARE, GunClimb, ScopeRecoil } from './render/recoil'
import { GhostClouds } from './render/ghost'
import { Ghosts } from './entities/presenters/ghosts'
import { SkuaModel } from './render/skua'
import { TitanModel } from './render/titan'
import { dayPhase, keepDays, nightAt } from './render/daynight'
import { DamageNumbers } from './render/damagenumbers'
import { Particles } from './render/particles'
import { iced, setIced, setWinter, winter } from './render/season'
import { Skidmarks } from './render/skidmarks'
import { SkiTracks } from './render/skitracks'
import { Snowfall } from './render/snowfall'
import { Rainfall } from './render/rainfall'
import { SnowRoost } from './render/snowroost'
import { JetSpray } from './render/jetspray'
import { MarshMist, mistAt } from './render/marshmist'
import { SmokeScreens } from './render/smokescreen'
import { Bloodstains } from './render/bloodstains'
import { Scorchmarks } from './render/scorchmarks'
import { type FxWorld } from './render/tyres'
import { splash } from './render/splash'
import { Debris } from './render/debris'
import { Gore } from './render/gore'
import { spatterCar } from './render/carblood'
import { BasketChains } from './sim/chains'
import { Surfaces, SURFACE_GRASS } from './sim/surface'
import { Waters } from './sim/waters'
import { Pickups } from './render/pickups'
import { TrajectoryView } from './render/trajectory'
import { MortarArc } from './render/mortar-arc'
import { ProjectileTrails } from './render/trails'
import { Rockets } from './render/rockets'
import { BOLT, Rounds } from './render/rounds'
import { Rocking } from './render/rocking'
import { HullMarks } from './render/hullmarks'
import { Callouts } from './callouts'
import { saveLook, type Look } from './render/look'
import { loadControls, saveControls, type Controls } from './controls'
import { loadQuality, PRESETS, resolveQuality, saveQuality, type Quality } from './render/quality'
import { AdaptiveScale } from './render/adaptive'
import { Turf, TURF_FULL, TURF_LITE } from './render/turf'
import { Grass, GRASS_FULL, GRASS_LITE, STUBBLE, STUBBLE_DENSITY, WHEAT, WHEAT_DENSITY } from './render/grass'
import { CropLid } from './render/croplid'
import { FLOOR_FULL, FLOOR_LITE, ForestFloor } from './render/forestfloor'
import { GARDENS_FULL, GARDENS_LITE, Gardens } from './render/gardens'
import { Stones } from './render/stones'
import { AIM_DISTANCE_SCALE, CAMERA_NEAR, CANOPY_DISTANCE, CANOPY_RISE, DEFAULT_FOV, ON_FOOT_DISTANCE, ON_FOOT_HEIGHT, ON_FOOT_SHOULDER, SCOPE_SHAKE, Scene } from './render/scene'
import { ScopeLens, eyeRelief, sightOf } from './render/scopelens'
import { BallCam } from './render/ballcam'
import { discColor } from './render/disc'
import { ChaseCam } from './render/chase'
import { PerfReadout } from './render/perf'
import { clock, lap } from './spans'
import { LoadTracker, type LoadProgress } from './loading'
import { bakeTreesAhead } from './render/treebake'
import { Screenshots, type TiledBuilding } from './screenshot'
import { LookWorker } from './render/lookworker'
import { PROJECTILE_DISC_PUTTER, encodeHands, encodePhone, encodeRtc, KIND_AMV, KIND_CB90, KIND_PBV, KIND_STRF, KIND_STRV, KIND_STRV122, KIND_SUBMARINE, KIND_TANK, THRUST_LOW_ROTOR, TURRET_ALT, TURRET_EMPTY } from './net/codec'
import { TankMusic } from './music'
import { VoiceChat } from './voice'
import { PlaneModel } from './render/plane'
import { KindModels } from './kinds/models'
import { animationFocus, Crowd } from './render/character'
import { Events } from './events'
import { Arcs } from './arcs'
import { cockpit, mountGun, pilotSights, roofGun, titanSight } from './gauges'
import { DEALER_PROMPT, prompt } from './prompt'
import { Surroundings } from './surroundings'
import { Cameras } from './cameras'
import { crewedSeatView, rideView, seatView, type SeatView } from './seats'
import { CollectiveLever } from './sim/collective'
import { loadRoosterModel } from './render/rooster'
import { loadAnimalModels } from './render/animal'
import { VehicleSounds } from './vehicleaudio'
import { Ambience, FOREST_FULL, FOREST_REACH, WATER_REACH, type Surround } from './ambience'
import { setMuffle } from './audio'
import { smoothstep } from './math'
import { ZombieVoices } from './zombievoices'
import { HIT_DEALT, HIT_KILL, HIT_TAKEN, HitFeedback } from './feedback'
import { freezeWater, setWaterRiver, setWaterTime } from './render/water'
import { WaterWaves } from './render/waterwaves'
import { WaterRefine } from './render/waterrefine'
import { waveTime } from './sim/waves'
import { sceneWind, wind } from './sim/wind'
import { buildGround, snowOnBuildings } from './render/world'
import { OthersView, type Sampled } from './entities/others'
import { Presenters, type Frame } from './entities/presenter'
import { Apes } from './entities/apes'
import { Avatars } from './entities/avatars'
import { Troop } from './render/ape'
import { Projectiles } from './entities/presenters/projectiles'
import { Pickups as LyingItems } from './entities/presenters/pickups'
import { Backpacks } from './entities/presenters/backpacks'
import { BACKPACK_MODEL, LyingBackpacks } from './render/backpack'
import { loadGunModels } from './render/items'
import { PARCEL_MODEL, lyingParcels } from './render/parcel'
import { CANOPY_MODEL } from './render/canopy'
import { CARGO_CHUTE_MODEL, CargoChutes } from './render/cargochutes'
import { Parcels } from './entities/presenters/parcels'
import { Soldiers } from './entities/presenters/people'
import { Riders, doorStep, seatFrame } from './entities/presenters/riders'
import type { DoorStep } from './render/character'
import { LiftRiders } from './entities/presenters/liftriders'
import { TeePads } from './render/baskets'
import { BusStops } from './render/busstops'
import { battleModel, loadBattleModel } from './render/battle'
import { BattleFlags } from './render/flags'
import { ChainsView } from './render/chains'
import { FuelStations } from './render/fuelstations'
import { Dealers } from './render/dealers'
import { Airfields } from './render/airfields'
import { LiftView } from './render/lifts'
import { Seating } from './entities/presenters/seating'
import { poseOf, Vehicles, type Placed, type VehicleWorld } from './entities/presenters/vehicles'
import { PlaneGuns, RoofGuns, Turrets } from './entities/presenters/guns'
import { Wear } from './entities/presenters/wear'
import { Canopies } from './entities/presenters/canopies'
import { Emblems } from './entities/presenters/emblems'
import { Smoke } from './entities/presenters/smoke'
import { Slits } from './entities/presenters/slits'
import { Jets } from './entities/presenters/jets'
import { Headlights } from './entities/presenters/headlights'
import { Beacons } from './entities/presenters/beacons'
import { Scanners } from './entities/presenters/scanner'
import { Roosters } from './entities/presenters/roosters'
import { Animals } from './entities/presenters/animals'
import { PRIME_RADIUS, TileStreamer } from './stream'
import { frozen, loadManifest, NO_WATER, THEME_WINTER, WORLD_BASE, type TileData, type TileRef, type WorldData } from './world'
import { updateNow } from './pwa'
import { BUILD, otherBuild } from './build'
import { HudLayer } from '@ragnarok/engine'
import { Panels } from './render/panels'
import { InGameHud } from './hud/index'
import { MapTiles } from './hud/maptiles'
import { PhoneScreen } from './phone/screen'
import { PhonePointer } from './phone/pointer'
import { WorldView } from './worldview'
import type { GolfMeterView, HudStats } from './hud'
import { Notices } from './notices'
import { Scoreboard, sides } from './scoreboard'
import { Blips, DISC_CLAIM_RADIUS, emergencyBlips, type Blip } from './blips'
import { BackpackTracker } from './backpack'
import { DeliveryTracker, money } from './deliveries'
import { sideColor, sideName, sideOf, type Front, type SideName, type Toll } from './front'
import { Bodies } from './bodies'
import { Bricklayer } from './bricklayer'
import { LocalPlayer } from './localplayer'
import { enclosedSeat } from './render/looks'
import { allies, colorFor, colorIndexFor, cssColor, forgetAllPlayers, forgetPlayer, isBot, isZombie, loadProfile, nameFor, profileQuery, setPlayer, teamFor } from './profile'

// The overlay and its tests import these from here.
export type { HudStats } from './hud'
export type { FeedEntry, ScoreRow, Side } from './scoreboard'
export type { Blip } from './blips'

/** How the minimap tells sides apart. */
/** How far off a friend's vehicle is marked in a battle, metres (a soldier, half that), and how far over its middle and a soldier's feet the marks are. */
const FRIENDS_SEEN = 300
/** And an enemy's vehicle this far: as far as one is sent (`INTEREST_RADIUS` and its margin). */
const FOES_SEEN = INTEREST_RADIUS + INTEREST_HYSTERESIS
const VEHICLE_MARK = 3.4
const SOLDIER_MARK = 2.3

const MAP_SIDES = {
  battleColorOf: (id: number) => (sideOf(teamFor(id)) ? cssColor(sideColor(teamFor(id))) : null),
  colorOf: (id: number) => cssColor(colorFor(id)),
  isBot,
  allies,
}

/** Players sitting in vehicles who are not already counted in `seen` (drawn sitting), nor `local`. */
const riders = (cars: ReadonlyMap<number, Placed>, seen: ReadonlySet<number>, local: number | null) => {
  let count = 0
  for (const car of cars.values()) for (const rider of car.seats) if (rider !== 0 && rider !== local && !seen.has(rider)) count++
  return count
}

/** Fixed ticks run per animation frame at most, so a backgrounded tab does not spiral. */
const MAX_TICKS_PER_FRAME = 8
/** Scratch for `behindSights`: the look, its up, and the eye behind the sights. */
/** No recoil thrown into the view. */
const NO_RECOIL = { yaw: 0, pitch: 0 }
const SIGHT_FORWARD = new Vector3()
const SIGHT_UP = new Vector3()
const SIGHT_EYE = new Vector3()
/** How far out the view from a gun's sights meets the server's ray from the eye when that ray meets nothing, metres. */
const SIGHT_CONVERGE = 300
const PING_INTERVAL_MS = 1000
/** Mouse-look is this much slower down a scope, to match the narrower view. */
const SCOPE_LOOK_SCALE = 0.3
/** On foot it is that slow down a scope of four times, and as much quicker as a scope magnifies less. */
const SCOPE_LOOK_ZOOM = 4
/** How fast the view moves in behind a scope's lens and back out over the shoulder, a second. */
const SCOPE_IN_RATE = 9
/** The share of the way in behind a scope at which the body gives way to its forearms and the gun. */
const SCOPE_ARMS_FROM = 0.75
/** How near the camera draws with a scope at the eye, metres: the eyepiece is a hand's breadth off. */
const SCOPE_NEAR = 0.02
const SCOPE_LENS_AT = new Vector3()
/** Down a scope, a shot leaves this far ahead of the eye and this far below it, metres: the soldier holding the gun is not drawn. */
const SCOPED_MUZZLE_REACH = 1
const SCOPED_MUZZLE_DROP = 0.08
/** How hard a scoped shot jolts the view (`ChaseCam.kick`), on top of its recoil. */
const SCOPE_JOLT = 0.2
/** The crosshair's arms stand at least this far from its middle, px, however true the gun. */
const MIN_CROSS_GAP = 3
/** Behind a thrown disc and above it, metres: the camera follows it closer than a golf ball, among the trees. */
const DISC_CAM_BEHIND = 4.5
const DISC_CAM_ABOVE = 1.6
/** How long a golf strike's name stays over the meter, ms. */
const GOLF_CALL_MS = 1800
/** Looking down a tank's sight is as slow as a rifle scope. */
const SIGHT_LOOK_SCALE = 0.35
/** How hard the wind slants the rain near the ground, m/s: along the shared wind (`sim/wind.ts`). */
const RAIN_WIND = 1.6
/** The cold white of a headlamp, its strength in full dark and the share of that by day, its reach in metres, and its half-angle and soft edge. */
const LAMP_COLOR = 0xeef4ff
const LAMP_INTENSITY = 4
const LAMP_BY_DAY = 0.1
const LAMP_REACH = 45
const LAMP_ANGLE = 0.36
const LAMP_PENUMBRA = 0.5
/** The local skier's camera widens past this speed, by this many degrees per m/s. */
const SKI_FOV_FROM = 9
const SKI_FOV_PER_SPEED = 0.7
/** Seconds between the pole plants heard while pushing. */
const POLE_EVERY = 0.62
const POLE_EVERY_HARD = 0.36
/** Key for the local skier's tracks: entity ids start above it. */
const LOCAL_TRACK = 0

/** And a little slower aiming a gun over the shoulder. */
const AIM_LOOK_SCALE = 0.6
/** How long the static shows after a drone's feed cuts out, ms. */
const FEED_LOST_MS = 700
/** A ceiling this near over the head, metres, means the soldier is indoors and the camera keeps to the room. */
const CEILING_ABOVE = 12
/** Seconds between looks round for what the ambience needs that costs something to find: trees, water, a roof. */
const SURROUND_PROBE = 0.25
/** The rings, metres out, and how many points round each, that water is looked for in. */
const WATER_RINGS = [6, 14, 26, 38, 50] as const
const WATER_POINTS = 8
/** A stream running this fast or faster, m/s, is heard running rather than lapping. */
const RUNNING = 0.8
/** Indoors the camera keeps this far off the wall behind it, comes no nearer the shoulder than `ROOM_ARM_MIN`, and is let back out at `ROOM_ARM_EASE` m/s. */
const ROOM_CAMERA_GAP = 0.25
const ROOM_ARM_MIN = 0.35
const ROOM_ARM_EASE = 4
/** How quickly the camera goes back to take in a canopy that opens, and in again, 1/s. */
const CANOPY_CAMERA_EASE = 2.5
/** Whether a soldier's hands are taken, swimming or on the lines of a canopy: they hold and use nothing. */
const handsFull = (state: CharacterState) => state.swimming || state.chute

/** Seats that steer something along, which get a speedometer. */
const MOVERS: ReadonlySet<SeatView['role']> = new Set(['driver', 'tankDriver', 'stunt', 'sled', 'pilot', 'airPilot', 'aviator', 'fighter', 'walker', 'titan', 'hen', 'tupp', 'strv', 'drone', 'loiter', 'captain', 'missile', 'coxswain'] as const)

/** What the local player is up to this frame: worked out once, read by the stages of the frame. */
interface Moment {
  now: number
  dt: number
  seat: { vehicle: number; kind: number; index: number; step: number } | null
  view: SeatView | null
  ride: Placed | undefined
  /** Where the local soldier is drawn. */
  position: Vec3
  local: CharacterState
  /** Across the ground, m/s. */
  velocity: [number, number]
  seated: boolean
  /** Flying a drone: the view is its camera. */
  flying: boolean
  /** Their hands are free: on foot, or a car's passenger. */
  hands: boolean
  /** In the game and alive. */
  able: boolean
  /** Able, with their hands free. */
  handy: boolean
  /** Shown in their seat, at `seatAt` and `seatTurn`. */
  sitting: boolean
  scoped: boolean
  aiming: boolean
  sighted: boolean
  item: ReturnType<typeof itemDef>
  /** The look shown and sent, the sway in it. */
  lookYaw: number
  lookPitch: number
  /** How far a chase camera stands behind what they ride. */
  distance: number
  /** How far the phone is up in front of the eyes, 0..1: the view goes first person with it. */
  reading: number
  /** Alive and looking in first person (B): the camera is at the eyes, or a gun's sight. */
  firstPerson: boolean
}

/**
 * The client game loop. Fixed 60 Hz ticks sample input, predict the local player and send inputs;
 * every animation frame renders the predicted local player and interpolated remote players.
 */
export class Game {
  private readonly scene: Scene
  readonly input: InputController
  private readonly transport: Transport
  /** Channel voice chat, peer to peer; the server only introduces the channel and relays its signaling. */
  private readonly voice = new VoiceChat((peer, kind, json) => this.transport.sendReliable(encodeRtc(peer, kind, json)))
  /** The server's tick as it arrives (`client_core::clock`), made once the WASM is up. */
  private clock!: ServerClock
  /** The round trip from pings, made once the WASM is up. */
  private rtt!: RttEstimator
  /** Every soldier is drawn by this one set of instanced meshes. */
  private readonly crowd = new Crowd()
  /** Every player's soldier, whoever draws it. */
  private readonly avatars = new Avatars(this.crowd)
  /** The apes (APE.md), who play from a headset: their model comes after the first frame. */
  private readonly troop = new Troop()
  private readonly apes = new Apes(this.troop)
  /** Splashes, wading, grass and contact shadows, for everyone alike. */
  private readonly surroundings: Surroundings
  /** Shots, blasts and bullets, played when the picture reaches them. */
  private readonly events: Events
  /**
   * Every replicated entity in the game's units, sampled at the render tick for the presenters: each
   * snapshot rebuilt from its delta in the WASM, which also says which one to diff the next against.
   * Made once the WASM is up.
   */
  private others!: OthersView
  /** What is drawn in flight and on the ground, before the lights are updated: a flare holds one. */
  private readonly flying = new Presenters<Frame>()
  /** Everyone else on foot, and the creatures, where the contact shadows are gathered. */
  private readonly people = new Presenters<Frame>()
  private readonly soldiers: Soldiers
  private readonly shots: Projectiles
  private readonly riders: Riders
  private readonly liftRiders: LiftRiders
  /** The vehicles and what they carry, first in the frame: the camera follows them. */
  private readonly machines = new Presenters<Frame>()
  private readonly vehicles: Vehicles
  private readonly wear: Wear
  /** The vehicle the local player drives, as predicted this frame. */
  private driven: DrivenPose | null = null
  /** The vehicle the player drives as sampled and as drawn this frame, for shots leaving its barrel (`OthersView.carryShell`); null while not driving. */
  private shellHull: Float64Array | null = null
  private readonly hullScratch = new Float64Array(14)
  private tiles: TileStreamer | null = null
  /** The streamed tiles, what is solid in them, and what the server has brought down. */
  private readonly view: WorldView
  private world: WorldData | null = null
  private terrain: Terrain | null = null
  private surfaces: Surfaces | null = null
  private grass: Grass | null = null
  private turf: Turf | null = null
  /** The wheat of the fields (`TileData.crops`), and the lid that stands for it past where its stalks are drawn. */
  private crops: Grass | null = null
  private cropLid: CropLid | null = null
  private stones: Stones | null = null
  private forestFloor: ForestFloor | null = null
  private gardens: Gardens | null = null
  private waters: Waters | null = null
  /** The waves' clock this frame, seconds into their loop (`waveTime`). */
  private waveClock = 0
  /** The water's waves from what moves through it. */
  private readonly waves = new WaterWaves((x, z) => (this.waters && !this.waters.calm ? this.waters.flowAt(x, z) : [0, 0]), (x, z, reach, depth, speed) => this.waters?.rocksNear(x, z, reach, depth, speed) ?? [])
  /** The water near the camera cut finer, for the waves to lift. */
  private readonly waterRefine = new WaterRefine((...nodes) => this.scene.scene.add(...nodes))
  /** True from the welcome until the joiner's catch-up `destroyed` arrives: that one is state, not news. */
  private awaitingCatchUp = false
  private readonly damageNumbers = new DamageNumbers()
  /**
   * Tyre smoke, dust, gravel and spray; sparks and flames glow on their own pool. Drawn in a fixed
   * order: in the order the GPU happens to count them, which changes every frame, a gun's bank of
   * overlapping puffs flickered.
   */
  private readonly smoke = new Particles(4096, false, true, true)
  private readonly glow = new Particles(2048, true)
  /** The glow round flashes and fire: big and soft, so at half the screen's size. */
  private readonly halo = new Particles(1024, true, true)
  /**
   * The fireballs of blasts and the smoke they leave: a few big pictures each, from the engine's book
   * of frames. Drawn in a fixed order, or their detail would flicker where two overlap.
   */
  private readonly blast = new Particles(512, false, true, true)
  /** The water waterjet boats throw. */
  private readonly jetSpray = new JetSpray(this.glow, this.waves)
  /** Blood has a pool of its own, so a firefight's spray never leaves smoke and dust without room. */
  private readonly blood = new Particles(1536)
  /** The tanks' smoke screens, in a pool of their own so a screen never starves the explosions' smoke. */
  private readonly screens = new SmokeScreens()
  private readonly effects = new Effects({ smoke: this.smoke, glow: this.glow, blood: this.blood, halo: this.halo, blast: this.blast })
  private readonly skids = new Skidmarks()
  /** The snow in the air, in a winter world. */
  private snowfall: Snowfall | null = null
  /** Rain round the camera, as hard as the weather says; none on a winter world, which has its snow. */
  private rainfall: Rainfall | null = null
  /** The wind slanting the rain this frame, m/s along x and z (`RAIN_WIND`). */
  private readonly rainWind: [number, number] = [RAIN_WIND, 0]
  /** The snow tracks throw up, in a winter world. */
  private snowRoost: SnowRoost | null = null
  /** Mist over the marshes; none in winter, when they are frozen. */
  private marshMist: MarshMist | null = null
  /** Grooves and spray left by skiers, in a winter world. */
  skiTracks: SkiTracks | null = null
  /** Forward is held, as of the last tick. */
  private pushing = false
  /** And run with it. */
  private polingHard = false
  /** Seconds to the next pole plant heard. */
  private poleIn = 0
  /** Engines, tyres, crashes and guns. */
  private readonly sounds = new VehicleSounds()
  /** The wind, weather, wildlife and water the player hears about them. */
  private readonly ambience = new Ambience()
  private readonly surround: Surround = { at: [0, 0, 0], phase: 0.5, seconds: null, cover: 0.4, rain: 0, winter: false, forest: 0, water: 0, flowing: 0, height: 0, indoors: false }
  private surroundProbe = 0
  /** The zombies' groans and growls. */
  private readonly zombieVoices = new ZombieVoices(this.sounds)
  private readonly music = new TankMusic()
  /** Bumpers, doors and wheels that came off. */
  private readonly debris = new Debris(160)
  private readonly stains = new Bloodstains()
  /** Burns on the ground where a laser has been. */
  private readonly scorches = new Scorchmarks((x, z) => this.scene.groundAt(x, z))
  private readonly gore = new Gore(this.debris, this.blood, this.effects, this.stains, (x, z) => this.scene.groundAt(x, z))
  /** Seconds since the last frame, for what is drawn per vehicle. */
  private frameDt = 0
  private readonly rocketModels = new Rockets()
  /** Ribbons behind rockets, shells and bullets in flight. */
  private readonly trails = new ProjectileTrails()
  /** Vehicles' guns' rounds in flight, drawn as bullets and bolts (`client_core::mounted`). */
  private readonly rounds = new Rounds(this.rocketModels, this.trails, (at, kind) => (kind === BOLT ? this.effects.blasterStrike(at) : this.effects.pelletStrike(at)))
  /** Dents, scorches, holes and gouges where rounds struck armoured vehicles, drawn as the scene's scars. */
  private readonly hullMarks: HullMarks
  /** Vehicles rocking from the rounds that strike them, as drawn. */
  private readonly flinch = new Rocking()
  /** What the armour made of the player's rounds, and of the rounds that struck their vehicle. */
  private readonly callouts = new Callouts()
  /** The backpack's circle and carrier (GAME-MODES.md#the-backpack). */
  private readonly backpack = new BackpackTracker()
  /** The delivery board and the player's own jobs (GAME-MODES.md#deliveries). */
  private readonly deliveries = new DeliveryTracker()
  /** How the battle stands, in a world with one (GAME-MODES.md#the-battle). */
  private front: Front | null = null
  private toll: Toll | null = null
  /** The side the player is on in it, asked for again whenever they join, so that they keep it from one battle to the next. */
  private side: SideName | null = null
  private readonly chase = new ChaseCam()
  /** Follows a driven golf ball away. */
  private readonly ballCam = new BallCam()
  private readonly pickupModels = new Pickups()
  /** Items on the ground, as drawn. */
  private readonly lying = new LyingItems(this.pickupModels)
  /** The backpack lying on the ground, as drawn (GAME-MODES.md#the-backpack). */
  private readonly backpackModels = new LyingBackpacks()
  /** Delivery parcels lying on the ground, as drawn (GAME-MODES.md#deliveries). */
  private readonly parcelModels = lyingParcels()
  /** The arc a grenade in hand would take, drawn while one is held. */
  private readonly trajectory = new TrajectoryView()
  private readonly mortarArc = new MortarArc()
  private readonly arcs = new Arcs(this.trajectory, this.mortarArc)
  private firedBefore = false
  /** The golf swing meter, stepped by the same frames as the server's, and what the last strike was called and when. */
  private golf = new Meter()
  /** The item the meter was last stepped for. */
  private golfItem = 0
  /** What the ball camera follows: the golf ball last struck, or the disc last thrown. */
  private followed: 'ball' | 'disc' = 'ball'
  private golfCall: { text: string; at: number } | null = null
  /** Whether the last sampled input held crouch, for the local avatar. */
  private crouching = false
  /** Looking down a scope this frame. */
  private scoped = false
  /** On foot, how far the view is in behind the lens of the scope on the gun in hand, 0 to 1 (`aimScope`). */
  private scopeBlend = 0
  /** How far the view was in behind the lens last frame, eased, 0 to 1: no further than the gun is up at the eye. */
  private scopeIn = 0
  /** The lens of that scope and the camera its picture is taken with, once there is a renderer. */
  private scopeLens: ScopeLens | null = null
  /** The magnification of the scope looked through this frame, 1 with none: far people are posed as if that much nearer. */
  private scopeZoom = 1
  /** The scope's view thrown up by the last shot down it, settling back. */
  private readonly scopeRecoil = new ScopeRecoil()
  /** Whether first person was on when the controls were last saved, so B's switch is remembered for next time. */
  private savedFirstPerson = false
  /** The last shots' climb, on its way into the aim. */
  private readonly climb = new GunClimb()
  /** Aiming a gun over the shoulder this frame, and how far the camera has eased in (0..1). */
  private aiming = false
  private aimBlend = 0
  /** How far behind the shoulder the on-foot camera is let out to (`roomArm`), metres. */
  private roomArmNow = ON_FOOT_DISTANCE
  /** How far the camera has eased back to take in the canopy the player hangs from, 0 to 1. */
  private canopyBlend = 0
  /** A tired player's gun wandering this frame, `[yaw, pitch]` radians: added to the look shown and sent. */
  private sway: [number, number] = [0, 0]
  private swaySize = 0
  private lastShotAt = -Infinity
  /** Scratch for a seat's head point and its vehicle's turn. */
  private readonly seatAt = new Vector3()
  private readonly seatTurn = new Quaternion()
  /** Where the local player stands once out of the door they are getting in or out by. */
  private readonly doorAt: DoorStep = { step: 0, side: 0, spot: new Vector3() }
  private lastFireAt = -Infinity
  /** Kills and deaths of everyone, kept up to date by the server's kill events. */
  private readonly board = new Scoreboard()
  /** Allies and recent gunfire, for the minimap. */
  private readonly blips = new Blips()
  private readonly notices = new Notices()
  /** Hits dealt and taken, for the crosshair marker, the screen flash and the direction arcs. */
  /** What is shown of hits dealt and taken (`client_core::feedback`), made once the WASM is up. */
  private hits!: HitFeedback
  /** The HUD, drawn by the renderer over each frame. */
  private readonly hudLayer = new HudLayer()
  /** The panels printed on the cockpit's dials and the car's speedometer, drawn by the renderer over each frame. */
  private readonly panels = new Panels()
  private readonly hud = new InGameHud(this.hudLayer)
  /** The world's map tiles, which the minimap and the phone's map draw from (GAME-MODES.md#the-phone). */
  private readonly mapTiles = new MapTiles()
  /** What the held phone shows, and what a tap on it does (GAME-MODES.md#the-phone). */
  private readonly phoneScreen = new PhoneScreen({
    phone: (action, job) => this.phone(action, job),
    open: (app) => {
      if (this.input.phone) this.input.phone = app
    },
  })
  private phonePointer: PhonePointer | null = null
  /** The app the phone showed last, so a lowered phone keeps showing it as it goes down. */
  private phoneApp: PhoneApp = 'map'
  /** What the server tells the local player of themself. */
  private readonly player = new LocalPlayer()
  /** Limbs coming off and soldiers thrown down, as drawn. */
  private readonly bodies: Bodies
  /** The local player's bricks, at once. */
  private readonly bricks: Bricklayer
  /** The vehicle seat the server says the local player sits in; null when on foot. */
  /** Where the local player sits, and how far through getting in or out by its door they are (`Seated.step`). */
  private seat: { vehicle: number; kind: number; index: number; step: number } | null = null
  /** A helicopter pilot's collective lever, and the seat (`vehicle:index`) it was last taken up in. */
  private readonly lever = new CollectiveLever()
  private leverSeat: string | null = null
  /** The ski lift's chair the server says the local player rides (BUILDINGS.md#ski-lifts); null when not on one. */
  private lifted: { lift: number; chair: number; seat: number } | null = null
  /** The Titan's fist the local player is held in, and where the server last had them. */
  private heldBy: { vehicle: number; hand: number; at: Vec3 } | null = null
  /** The ape's hands the local player is in (APE.md), what each has of them, and where the server last had them. */
  private gripped: { grip: NonNullable<Entity['gripped']>; at: Vec3 } | null = null
  /** A Titan's fists, as its pilot's look and buttons move them (`client_core::titan::Guard`), made in the WASM once there is a Titan to pilot. */
  private titanGuard: TitanGuard | null = null
  /** The world's ski lifts, drawn, once the world is known. */
  private liftView: LiftView | null = null
  /** The signs at the world's bus stops, once the world is known. */
  private busStops: BusStops | null = null
  /** The flags on a battle's places, while there is one. */
  private battleFlags: BattleFlags | null = null
  private fuelStations: FuelStations | null = null
  /** The world's vehicle dealers' carports (GAME-MODES.md#vehicle-dealers). */
  private dealers: Dealers | null = null
  /** Where the camera goes while seated, by the seat's rig. */
  private readonly cameras: Cameras
  private predictor: Predictor | null = null
  private motor: SimMotor | null = null
  /** The chains of the disc golf baskets near the player, swinging (GAME-MODES.md#disc-golf), and their tees. */
  private chains: BasketChains | null = null
  private chainsView: ChainsView | null = null
  private teePads: TeePads | null = null
  private airfields: Airfields | null = null
  /** Where the local soldier is drawn this frame. */
  private localAt: readonly number[] | null = null
  /** Predicts the vehicle the local player drives. */
  private driver: VehicleDriver | null = null
  /** The newest snapshot of the driven vehicle, waiting for the next frame to be reconciled with. */
  private driverSnapshot: { ack: number; tick: number; vehicle: VehiclePose; drive: DriveState; feet: Feet | null; fists: Fists | null; swing: Swing | null; others: Neighbour[] } | null = null
  /** Vehicle poses of the newest snapshot, which the predicted soldier's frame is fixed to while riding. */
  private readonly refPoses = new Map<number, VehiclePose>()
  private localId: number | null = null
  private worldHash = 0
  private seq = 0
  private recent: InputFrame[] = []
  private accumulator = 0
  private lastFrame = 0
  private qualitySetting: Quality = loadQuality()
  /** The render scale for how fast frames come, while `Look.adaptive` is on. */
  private readonly adaptive = new AdaptiveScale()
  private frameHandle = 0
  /** Frame-cost overlay, F3 or `?perf`. */
  private readonly perf: PerfReadout
  /** F2: a screenshot that says where it was taken (`screenshot.ts`). */
  private readonly screenshots: Screenshots
  /** The tiles attached now, for a screenshot to name the building it looks at. */
  private readonly attached = new Map<string, { ref: TileRef; tile: TileData }>()
  private reconnectTimer = 0
  /** The waits between reconnects (`client_core::backoff`), made once the WASM is up. */
  private backoff!: Backoff
  private pingTimer = 0
  private disposed = false
  /** Set when reconnecting cannot help (another protocol, build or world); only a reload can. */
  private halted = false
  private warning: string | null = null
  /** The vehicle you sit in whose health is gone, and when it was first seen so (ms), for the countdown to it going up. */
  private doomed: { vehicle: number; since: number } | null = null
  /** Watches the session for being dead or out of step with the server, and says when to rejoin. */
  /** Whether the session is dead or out of step (`client_core::health`), made once the WASM is up. */
  private health!: ConnectionHealth
  /** What the HUD says while a lost session is being rejoined; null while joined, or never joined. */
  private rejoining: string | null = null
  /** Follows the start up to the first frame, for the loading screen and the load bench. */
  private readonly loading: LoadTracker
  /** The models of everything but the soldier, loading or loaded: what `connect` waits for. */
  private models: Promise<unknown> = Promise.resolve()
  /** Those, and then every vehicle's. */
  private arriving: Promise<unknown> = Promise.resolve()
  /** The vehicles' models, as they come. */
  private readonly kindModels = new KindModels()
  /** Whether a frame has been drawn yet. */
  private drawn = false
  /** Whether everything the first join waited for has come. */
  private joinable = false

  constructor(container: HTMLElement, private readonly onStats: (stats: HudStats) => void, onLoad: (progress: LoadProgress) => void = () => {}) {
    this.loading = new LoadTracker(onLoad)
    this.scene = new Scene(container)
    this.scene.onRendererReplaced = () => void this.redrawWorld()
    this.hullMarks = new HullMarks(this.scene.scene.scars)
    this.bodies = new Bodies(this.avatars, this.gore, this.chase, this.apes, (vehicle, at, from, amount, head) => {
      const model = this.vehicles.model(vehicle)
      if (model) spatterCar(this.hullMarks, vehicle, model.root, at, from, amount, head)
    })
    this.perf = new PerfReadout(() => this.scene.renderer, () => `quality ${resolveQuality(this.qualitySetting)}${this.qualitySetting === 'auto' ? ' (auto)' : ''}   msaa ${this.scene.quality.msaa}x   scale ${this.scene.renderScale.toFixed(2)}`)
    this.screenshots = new Screenshots({
      canvas: this.scene.canvas,
      camera: this.scene.camera,
      world: () => ({ base: WORLD_BASE, hash: this.worldHash }),
      phase: () => this.scene.phase,
      player: () => (this.predictor ? [...this.predictor.state.position] as [number, number, number] : null),
      castRay: (origin, dir, max) => this.motor?.castRay(origin, dir, max) ?? null,
      buildings: () => this.attachedBuildings(),
      say: (text) => this.notices.receive(NOTICE_SAY, text, performance.now()),
    })
    this.adaptive.floor = this.scene.quality.minScale
    this.input = new InputController(this.scene.canvas)
    this.phonePointer = new PhonePointer(this.scene.canvas, this.input, () => this.scene.heldPhone.corners, this.phoneScreen)
    this.mapTiles.onTile = () => (this.phoneScreen.dirty = true)
    this.applyControls(loadControls())
    this.cameras = new Cameras(this.scene, this.input, (origin, direction, max) => this.motor?.castRay(origin, direction, max) ?? null)
    this.view = new WorldView(this.scene.scene, this.debris)
    this.bricks = new Bricklayer(this.view, () => this.motor, (position) => this.eyeAt(position))
    this.view.scorch = this.scene.look.scorch
    this.scorches.root.visible = this.scene.look.scorch
    this.view.onTreeNoise = ({ phase, at, size }) => {
      const where: [number, number, number] = [at.x, at.y, at.z]
      if (phase === 'hit') this.sounds.treeHit(where, size)
      else if (phase === 'crack') this.sounds.treeCrack(where, size)
      else {
        this.sounds.treeThud(where, size)
        if (this.scene.camera.position.distanceTo(new Vector3(at.x, at.y, at.z)) < 12) this.chase.kick(0.15)
      }
    }
    this.scene.scene.add(this.crowd.root)
    this.scene.scene.add(this.troop.root)
    // The apes' ragdolls are the people's, as the soldiers' are.
    this.troop.people = () => this.crowd.people
    this.scene.scene.add(this.effects.root, this.effects.flashes, this.view.damage.root, this.view.cubes.root, this.damageNumbers.root)
    this.scene.scene.add(this.rocketModels.root, this.trails.root)
    this.scene.scene.add(this.pickupModels.root, this.backpackModels.root, this.parcelModels.root)
    this.scene.scene.add(this.trajectory.root, this.mortarArc.root)
    this.scene.scene.add(this.waves.root, ...this.jetSpray.roots, this.smoke.root, this.screens.root, this.glow.root, this.halo.root, this.blast.root, this.blood.root, this.stains.root, this.scorches.root, this.skids.root)
    this.smoke.groundAt = (x, z) => this.scene.groundAt(x, z)
    this.glow.groundAt = (x, z) => this.scene.groundAt(x, z)
    this.scene.scene.add(this.debris.root)
    this.debris.groundAt = (x, z) => this.scene.groundAt(x, z)
    this.debris.landed = (x, y, z, size, speed) => (size >= 1.2 ? this.sounds.thud([x, y, z], speed * 1.5) : this.sounds.debris([x, y, z], size))
    this.view.damage.groundAt = (x, z) => (this.terrain ? this.terrain.heightAt(x, z) : null)
    this.view.damage.waterAt = (x, z) => {
      const level = this.waters?.surfaceAt(x, z, this.waveClock) ?? NO_WATER
      return level === NO_WATER ? null : level
    }
    this.view.damage.splashed = (x, y, z, size, speed) => splash(this.fxWorld, { x, y, z }, size, speed)
    this.view.damage.landed = (x, y, z, size) => this.sounds.debris([x, y, z], size)
    this.view.glazing.heard = (at, panes) => this.sounds.glass([at[0], at[1], at[2]], panes)
    this.view.damage.looks = LookWorker.create()
    this.scene.scene.add(this.view.waterRoot)
    this.transport = new Transport(
      (message) => this.handle(message),
      (status) => {
        if (status === 'CONNECTED') this.health.connected(performance.now())
        if (status === 'OFFLINE') this.onDisconnect()
      },
    )
    const world: VehicleWorld = {
      root: this.scene.scene, models: this.kindModels, sounds: this.sounds, effects: this.effects, rounds: this.rounds, debris: this.debris, lights: this.scene.scene.lights, fx: () => this.fxWorld,
      others: () => this.others.wasm,
      wheelHeights: (kind, position, rotation, hubs, out) => this.motor?.wheelHeights(kind, position, rotation, hubs, out),
      // As far down as the Quest looks under a Skua.
      dropBelow: (x, y, z) => this.motor?.dropBelow([x, y, z], 60) ?? y - this.fxWorld.groundAt(x, z),
      driven: () => (this.driven && this.driver?.driving ? { id: this.driver.driving, pose: this.driven, jets: this.driver.thrust?.flags ?? 0, throttle: this.driver.throttle, lift: this.driver.lift } : null),
      seated: () => this.seat?.vehicle ?? null,
      piloting: () => (this.input.firstPerson && this.player.alive && this.seat?.index === 0 ? this.seat.vehicle : null),
      instruments: this.panels,
      listen: () => this.listen(),
      ownShot: () => (this.lastShotAt = performance.now()),
      flinch: this.flinch,
      shake: (at, reach, strength) => {
        const distance = this.scene.camera.position.distanceTo(new Vector3(at[0], at[1], at[2]))
        if (distance < reach) this.chase.kick(strength * (1 - distance / reach))
      },
    }
    this.surroundings = new Surroundings(this.scene, () => this.fxWorld)
    this.vehicles = this.machines.add(new Vehicles(world, this.machines.add(new Seating())))
    this.wear = this.machines.add(new Wear(world, this.vehicles))
    this.machines.add(new Emblems(world, this.vehicles))
    this.machines.add(new Canopies(world, this.vehicles, new CargoChutes(this.scene.scene, { at: (x, z) => this.terrain?.sample(x, z) ?? Number.NaN })))
    this.events = new Events({
      scene: this.scene, effects: this.effects, scorches: this.scorches, sounds: this.sounds, debris: this.debris, damageNumbers: this.damageNumbers, rockets: this.rocketModels, trails: this.trails, rounds: this.rounds,
      hullMarks: this.hullMarks,
      flinch: this.flinch,
      blips: this.blips, avatars: this.avatars, vehicles: this.vehicles, wear: this.wear, view: this.view, chase: this.chase, surroundings: this.surroundings,
      fx: () => this.fxWorld, others: () => this.others, localId: () => this.localId, driving: () => this.driver?.driving ?? null,
      struckGolfBall: (id) => {
        this.blips.golfBall = id
        this.followed = 'ball'
        if (this.held().item === ITEM_DRIVER) this.ballCam.start(this.input.yaw)
      },
      threwDisc: (at) => {
        // Their disc is the one seen near the hand: there already, or drawn a frame or two after.
        this.blips.threwDisc(at.x, at.y, at.z, performance.now())
        const flying = this.rocketModels.nearestDisc(at, DISC_CLAIM_RADIUS)
        if (flying !== null) this.blips.sawDisc(flying, at.x, at.y, at.z, performance.now())
        this.followed = 'disc'
        if (this.held().item === ITEM_DISC_DRIVER) this.ballCam.start(this.input.yaw, DISC_CAM_BEHIND, DISC_CAM_ABOVE)
      },
      basketStruck: (at, velocity) => this.chains?.kick(at, velocity),
    })
    this.machines.add(new Smoke(world, this.vehicles, (id) => this.hullMarks.vents(id)))
    this.machines.add(new Slits(this.vehicles))
    this.machines.add(new Jets(world, this.vehicles))
    this.machines.add(new Headlights(world, this.vehicles))
    this.machines.add(new Beacons(world, this.vehicles))
    this.machines.add(new Scanners(world, this.vehicles))
    this.machines.add(new Turrets(world, this.vehicles))
    this.machines.add(new PlaneGuns(world, this.vehicles))
    this.machines.add(new RoofGuns(world, this.vehicles))
    this.shots = this.flying.add(new Projectiles({
      models: this.rocketModels, trails: this.trails, glow: this.glow, screens: this.screens, lights: this.scene.scene.lights, fx: () => this.fxWorld, blips: this.blips, sounds: this.sounds,
      carry: (id, x, y, z) => this.others.carryShell(id, x, y, z, this.shellHull), gone: (id) => this.others.shellGone(id),
    }))
    this.flying.add(this.lying)
    this.flying.add(new Backpacks(this.backpackModels))
    this.flying.add(new Parcels(this.parcelModels))
    const blobFoot = (x: number, y: number, z: number) => this.surroundings.blobFoot(x, y, z)
    this.soldiers = this.people.add(new Soldiers({ avatars: this.avatars, apes: this.apes, blobFoot, rewave: (x, z, tick) => this.rewave(x, z, tick), current: (x, z) => this.waters?.flowAt(x, z) ?? [0, 0], wade: (id, x, y, z, speed, dt) => this.surroundings.wade(id, x, y, z, speed, dt), skiRun: (id, x, z, vx, vz, grounded, dt) => this.skiTracks?.run(id, x, z, vx, vz, grounded, dt), headlamp: (avatar) => this.shine(avatar), footfall: (x, y, z, weight) => this.sounds.step([x, y - STANDING_Y, z], this.surroundings.stepGround(x, y, z), weight), handling: (x, y, z, sound) => this.sounds.handling([x, y, z], sound), zombie: (id, x, y, z, clawing, dt) => this.zombieVoices.hear(id, x, y, z, clawing, dt) }))
    this.riders = this.people.add(new Riders(this.avatars, this.vehicles, this.apes))
    this.liftRiders = this.people.add(new LiftRiders(this.avatars, () => this.liftView, () => this.liftTick()))
    this.people.add(new Roosters({ root: this.scene.scene, listener: () => this.predictor?.state.position ?? [0, 0, 0], blobFoot }))
    this.people.add(new Animals({ root: this.scene.scene, blobFoot, gore: this.gore }))
    this.people.add(new Ghosts({
      draw: new GhostClouds(this.smoke, this.glow),
      own: () => {
        const state = this.predictor?.state
        return state ? { at: state.position, velocity: [state.knock[0], state.vy, state.knock[1]], yaw: state.yaw } : null
      },
      ownBlock: () => this.player.ghostBlock,
    }))
    // Dev-only handle for poking at the game from the console or a test driver.
    if (import.meta.env.DEV) (window as unknown as { __game?: Game }).__game = this
  }

  async start() {
    const load = this.loading
    // Everything that waits on nothing but the network or the GPU starts at once (PERFORMANCE.md#cold-start-load-benchmjs); each
    // is awaited where it is first needed.
    const gpu = load.run('renderer', () => this.scene.init())
    const manifest = load.run('world', () => loadManifest())
    const other = otherBuild()
    const sim = load.run('physics', () => loadSim())
    // An ape holds the soldier's weapons.
    const soldier = load.run('soldier', () => this.crowd.load().then(() => { this.troop.soldier = this.crowd.asset }))
    // A failure of one is reported where it is awaited, not as a rejection nobody handled meanwhile.
    for (const pending of [manifest, sim, soldier]) pending.catch(() => {})
    // The GPU first: with no WebGPU there is nothing to draw, and the error says so.
    await gpu
    const { world, hash } = await manifest
    // A page of the build before a deploy goes now, not once it has loaded the game and been told by `welcome`.
    const served = await other
    if (served !== null) {
      load.instead('Updating to the new version')
      if (await updateNow(`build ${served}`)) return
      load.instead(null)
    }
    // Only now is the world's place known (in dev, the one the editor activated).
    this.hud.tiles = this.mapTiles
    void this.mapTiles.init(WORLD_BASE)
    this.worldHash = hash
    this.world = world
    if (world.theme === THEME_WINTER) this.startWinter(frozen(world))
    else {
      this.marshMist = new MarshMist()
      this.rainfall = new Rainfall()
      this.scene.scene.add(this.marshMist.root, this.rainfall.root)
    }
    this.view.world = world
    // The tile worker fetches its script and starts its own copy of the physics while the rest arrives,
    // and the trees' pictures are made off this thread: only the leaves' is waited for, before the first tile.
    this.view.warm()
    const trees = bakeTreesAhead()
    void load.time('trees', () => trees.done)
    // On a hilly world the plane sits just under the terrain, so it only shows where a tile is late; the
    // view lowers it under sea beds as their tiles come in.
    const backdrop = buildGround(world.halfExtent, world.groundCell > 0 ? -0.05 : 0)
    this.scene.scene.add(backdrop)
    if (world.groundCell > 0) this.view.backdrop = backdrop
    this.terrain = this.view.terrain = new Terrain(world.halfExtent, world.tileSize)
    this.surfaces = this.view.surfaces = new Surfaces(world.halfExtent, world.tileSize)
    this.waters = this.view.waters = this.surroundings.waters = new Waters(world.halfExtent, world.tileSize)
    // Frozen lakes have no waves.
    this.waters.calm = frozen(world)
    if (world.riverTint !== undefined) setWaterRiver(world.riverTint, !!world.tintAll)
    this.scene.groundAt = (x, z) => this.terrain?.heightAt(x, z) ?? 0
    const terrain = this.terrain
    // Feet stand on the terrain where its tile is loaded; NaN elsewhere lets the layer fade out.
    this.crowd.groundAt = (x, z) => terrain.sample(x, z) ?? Number.NaN
    this.grass = this.view.grass = this.surroundings.grass = new Grass(world.halfExtent, world.tileSize, (x, z) => terrain.sample(x, z))
    this.scene.scene.add(this.grass.root)
    const meadow = this.grass
    this.turf = this.surroundings.turf = new Turf({ shadeAt: (x, z) => meadow.growsAt(x, z), heightAt: (x, z) => terrain.sample(x, z) })
    const turf = this.turf
    meadow.onChange = (x0, z0, x1, z1) => turf.invalidate(x0, z0, x1, z1)
    this.scene.scene.add(this.turf.root)
    this.crops = this.view.crops = this.surroundings.crops = new Grass(world.halfExtent, world.tileSize, (x, z) => terrain.sample(x, z), WHEAT)
    this.cropLid = this.view.cropLid = new CropLid(world.halfExtent, world.tileSize)
    this.scene.scene.add(this.crops.root, this.cropLid.root)
    this.stones = this.view.stones = new Stones(world.halfExtent, world.tileSize, (x, z) => terrain.sample(x, z))
    this.scene.scene.add(this.stones.root)
    const grass = this.grass
    this.forestFloor = this.view.forestFloor = new ForestFloor(world.halfExtent, world.tileSize, (x, z) => terrain.sample(x, z), (x, z) => grass.growsAt(x, z))
    this.scene.scene.add(this.forestFloor.root)
    this.gardens = this.view.gardens = new Gardens(world.halfExtent, world.tileSize, (x, z) => terrain.sample(x, z))
    this.scene.scene.add(this.gardens.root)
    this.applyGrass(this.scene.look)
    if (!world.bytes) throw new Error('the manifest came without its bytes')
    // The buildings arrive as tiles, around wherever the player is.
    this.tiles = new TileStreamer(world, {
      prepare: (ref, tile) => this.view.prepareTile(ref, tile),
      attach: (ref, tile) => {
        const detach = this.view.attachTile(ref, tile)
        const key = `${ref.col},${ref.row}`
        this.attached.set(key, { ref, tile })
        return () => {
          this.attached.delete(key)
          detach()
        }
      },
      discard: (ref) => this.view.discardTile(ref),
    })
    this.tiles.setReach(this.scene.quality.loadRadius, this.scene.quality.unloadRadius)
    // Until the server places us, walk around solo from the first spawn point.
    const [x, z] = world.spawns[0] ?? [0, 0]
    this.view.focus(x, z)
    const tiles = this.tiles
    // The tiles are fetched and prepared from now on, and attached once the physics is here to take
    // them and the leaves' picture to build their trees with.
    let attach = () => {}
    const attachable = new Promise<void>((resolve) => (attach = resolve))
    const primed = load.run('terrain', async () => {
      tiles.seek(x, z)
      await attachable
      await tiles.prime(x, z, PRIME_RADIUS, (done, of) => load.count('terrain', done, of))
    })
    primed.catch(() => {})
    // What the server sends is only seen once it does, so the first frame does not wait for its models,
    // and on a slow line they do not take its share: they are asked for once what the first frame needs
    // has arrived. The vehicles' come after these, and nothing waits for them (`KindModels`).
    this.models = Promise.allSettled([sim, soldier, primed]).then(() => load.time('models', () => Promise.all([loadRoosterModel(), loadAnimalModels(), BACKPACK_MODEL.load(), PARCEL_MODEL.load(), CANOPY_MODEL.load(), CARGO_CHUTE_MODEL.load(), loadBattleModel(), loadGunModels(), this.troop.load()])))
    this.arriving = this.models.then(() => load.time('vehicles', () => this.kindModels.rest()))
    for (const pending of [this.models, this.arriving]) pending.catch(() => {})
    await sim
    this.backoff = new Backoff(1000, 30_000, Math.random())
    this.clock = new ServerClock()
    this.rtt = new RttEstimator()
    this.health = new ConnectionHealth()
    this.hits = new HitFeedback()
    const { memory } = await init()
    void this.panels.load().catch((error: unknown) => console.warn('the panels\' atlas did not load', error))
    this.others = new OthersView(new Others(), memory)
    // The people's gaits and poses in the WASM (PEOPLE.md, PEOPLE.md#the-far-crowd), read from the model the
    // soldier came as, a few tens of milliseconds: every soldier moves by them, the local one from the
    // first frame on, so they are read while the tiles are still being prepared rather than after.
    const people = soldier.then(() => load.time('poses', () => this.crowd.posed(WasmPeople, memory)))
    people.catch(() => {})
    const motor = await SimMotor.create(world.bytes)
    // The lifts' pylons and stations come from the sim's own shapes, so the WASM must be up first.
    this.liftView = new LiftView(world.lifts)
    this.scene.scene.add(this.liftView.root)
    this.busStops = new BusStops(world.busLines)
    this.scene.scene.add(this.busStops.root)
    this.fuelStations = new FuelStations(world.fuelStations ?? [])
    this.scene.scene.add(this.fuelStations.root)
    this.dealers = new Dealers(world.dealers ?? [])
    this.scene.scene.add(this.dealers.root)
    this.motor = this.view.motor = motor
    // A vehicle's gun's rounds have their arcs cast against the same physics.
    this.rounds.attach(new Mounted(), motor.sim, memory)
    this.flinch.attach(new Flinch(), memory)
    this.sounds.attach(new Audible(), memory)
    // The ragdolls' copies of the scenery are the old world's.
    this.crowd.people?.clearRagdolls()
    this.airfields = new Airfields(world.airfields ?? [])
    this.scene.scene.add(this.airfields.root)
    this.teePads = new TeePads(world.discGolf ?? [])
    this.scene.scene.add(this.teePads.root)
    // Before the first tile is attached, so its baskets are known.
    this.chains = this.view.baskets = new BasketChains(motor)
    this.chainsView = new ChainsView(this.chains)
    this.scene.scene.add(this.chainsView.mesh)
    this.driver = new VehicleDriver(motor)
    // A wall the driven vehicle breaks through is seen to break as it hits, not a round trip later.
    this.driver.onBreach = (holes) => this.view.rammed(holes)
    this.driver.onForget = () => this.view.forgetRams()
    await trees.leaves
    attach()
    await primed
    // Nothing is drawn yet: every building of the first tiles is made solid now, not a few a frame.
    await load.run('buildings', () => this.view.buildNear({ x, z }, true))
    // The local soldier is drawn from the first frame on.
    await people
    this.predictor = new Predictor(motor, { position: [x, this.terrain.heightAt(x, z) + STANDING_Y, z], yaw: 0, vy: 0, grounded: true, knock: [0, 0], ride: 0, prone: false, chute: false, spent: 0, winded: false, down: 0, skis: false, skiStrain: 0, swimming: false, ghost: false })
    this.avatars.local()
    if (this.disposed) return
    this.lastFrame = performance.now()
    this.adaptive.pause(this.lastFrame)
    this.frameHandle = this.nextFrame()
    // A timer rather than the frame loop, so a background tab (no animation frames) still pings
    // and the server does not drop it as idle.
    this.pingTimer = window.setInterval(() => {
      if (this.localId !== null) this.transport.send(encodePing(this.rtt.next(performance.now())))
      this.checkHealth()
    }, PING_INTERVAL_MS)
    window.addEventListener('pagehide', this.onPageHide)
    void this.connect()
  }

  /** The tab is closing or reloading: the player leaves the game now, not at the idle timeout. */
  private readonly onPageHide = () => this.transport.bye(BYE_LEAVING)

  private async connect() {
    if (this.disposed) return
    // The guns, animals and parachutes the server sends are drawn from the first frame they are in, so
    // their models are here first. A vehicle is drawn once its own is.
    this.loading.behind('Loading the vehicles', this.arriving)
    try {
      await this.models
    } catch (error) {
      this.warning = `The models could not be loaded (${error instanceof Error ? error.message : String(error)}). Reload the page.`
      return
    }
    if (this.disposed) return
    if (!this.joinable) {
      this.joinable = true
      this.loading.reached('joinable')
    }
    try {
      const profile = loadProfile()
      this.voice.channel = profile.voice
      await this.transport.connect(profileQuery(profile, this.worldHash, this.side))
    } catch (error) {
      console.warn('connect failed', error)
      this.transport.close()
    }
  }

  /**
   * Rejoins a session that has gone dead or out of step with the server, as reloading the page did:
   * a fresh welcome, catch-up, replica, clock and inputs (NETWORKING.md, "Healing").
   */
  private checkHealth() {
    if (this.disposed || this.halted) return
    const now = performance.now()
    const trouble = this.health.check(now)
    if (!trouble) return
    // What it was doing, so that a report of it says whether it was flying fast or standing still.
    const driving = this.driver?.driving ? { kind: this.seat?.kind, speed: Math.round(this.driver.speed) } : null
    console.warn(`connection: ${trouble.kind} (${trouble.reason})`, JSON.stringify({ driving, rtt: this.rtt.rtt === undefined ? null : Math.round(this.rtt.rtt), ...this.health.summary(now) }))
    if (trouble.kind === 'reseed') {
      // The prediction starts afresh from the next snapshot, with nothing kept of what it had made.
      this.driver?.leave()
      return
    }
    if (trouble.kind === 'give-up') {
      void updateNow('resync').then((reloading) => {
        if (!reloading) this.warning = 'The connection keeps falling out of step with the server. Reload the page.'
      })
      return
    }
    this.rejoining = trouble.kind === 'resync' ? 'Out of step with the server: rejoining…' : 'Connection lost: reconnecting…'
    void this.transport.leave(BYE_REJOINING, trouble.why)
  }

  /**
   * The server runs another protocol, build or world than this page (`reason` names it, `what` says
   * it): playing on would predict against other rules or other ground and be corrected all the time,
   * so the page stops and reloads into what the server runs.
   */
  private outdated(reason: string, what: string) {
    this.halted = true
    this.warning = `${what}: updating…`
    void this.transport.leave(BYE_LEAVING)
    void updateNow(reason).then((reloading) => {
      if (!reloading) this.warning = `${what}. Hard-reload the page (Ctrl+Shift+R, or Cmd+Shift+R on a Mac).`
    })
  }

  private onDisconnect() {
    this.health.disconnected()
    if (this.localId !== null) this.rejoining ??= 'Connection lost: reconnecting…'
    this.localId = null
    this.awaitingCatchUp = false
    this.seat = null
    this.lifted = null
    this.heldBy = null
    this.gripped = null
    this.player.reset()
    this.bodies.clear()
    this.board.clear()
    this.notices.clear()
    this.backpack.clear()
    this.deliveries.clear()
    this.front = null
    this.toll = null
    this.battleFlags?.dispose()
    this.battleFlags = null
    forgetAllPlayers()
    this.hits.clear()
    this.driverSnapshot = null
    this.driver?.leave()
    this.flying.clear()
    this.rounds.clear()
    this.hullMarks.clear()
    this.flinch.forget()
    this.callouts.clear()
    this.people.clear()
    this.machines.clear()
    this.others.clear()
    this.events.clear()
    this.blips.clear()
    this.refPoses.clear()
    this.motor?.setVehicles([])
    this.clock.reset()
    this.avatars.forgetOthers()
    this.apes.forget()
    // The next session's catch-up is everything there is to know, and that server may have started
    // over: what this one said must not be left on the ground.
    if (!this.view.pristine) {
      this.tiles?.reload()
      this.view.reset()
    }
    if (!this.disposed && !this.halted) {
      clearTimeout(this.reconnectTimer)
      this.reconnectTimer = window.setTimeout(() => void this.connect(), this.backoff.next())
    }
  }

  private handle(message: ServerMessage) {
    const now = performance.now()
    this.health.heard(now)
    switch (message.type) {
      case 'welcome':
        if (message.version !== PROTOCOL_VERSION) return this.outdated(`protocol ${message.version}`, `The server speaks protocol ${message.version}, this page ${PROTOCOL_VERSION}`)
        if (message.build !== 0 && BUILD !== 0 && message.build !== BUILD) return this.outdated(`build ${message.build}`, 'The server runs a newer build than this page')
        if (message.worldHash !== this.worldHash) return this.outdated(`world ${message.worldHash}`, 'The server runs another world than this page loaded')
        this.health.welcomed(now)
        this.rejoining = null
        this.backoff.reset()
        this.localId = this.avatars.localId = message.id
        keepDays(message.dayStart, message.daySeconds)
        // The server introduces this session's voice channel afresh, right after the welcome.
        this.voice.reset()
        this.awaitingCatchUp = true
        this.others.forgetBaselines()
        // Recreate the local soldier in this player's colour.
        this.avatars.forgetLocal()
        // Inputs made before joining were never sent; they must not be replayed on server state.
        this.predictor?.clearPending()
        this.driver?.clearPending()
        this.recent = []
        this.player.reset()
        break
      case 'snapshot':
        this.onSnapshot(message.bytes, now)
        break
      case 'pong':
        this.rtt.pong(message.nonce, now)
        break
      case 'rtc':
        void this.voice.receive(message.peer, message.kind, message.json)
        break
      case 'leave':
        this.voice.forget(message.id)
        this.others.remove(message.id)
        this.board.forget(message.id)
        forgetPlayer(message.id)
        break
      case 'destroyed': {
        const animate = !this.awaitingCatchUp
        this.awaitingCatchUp = false
        this.view.destroyed(message.objects, animate)
        break
      }
      case 'damaged':
        this.view.damaged(message.buildings)
        break
      case 'carved':
        this.view.carved(message.buildings, message.live)
        break
      case 'cratered':
        this.view.cratered(message.craters, message.live)
        break
      case 'dug':
        this.view.dug(message.tiles)
        break
      case 'healed':
        this.view.healed(message.tiles)
        break
      case 'regrown':
        this.view.regrown(message.objects)
        break
      case 'built':
        this.view.built(message)
        break
      case 'gates':
        this.view.gates(message.gates, message.live)
        break
      case 'scores':
        this.board.replace(message.scores)
        break
      case 'profiles':
        for (const { id, name, color, team, bot } of message.players) {
          setPlayer(id, name, color, team, bot)
          if (id === this.localId) this.side = sideOf(team) ?? this.side
          // Snapshots come by datagram and can overtake this, so a soldier may already be drawn.
          this.avatars.of(id)?.setColor(colorFor(id))
        }
        break
      case 'hit': {
        this.hits.receive(message, now)
        if (message.role === HIT_DEALT) {
          this.callouts.struck(message.part, now)
          this.sounds.hit(message.kind === HIT_KILL)
          this.events.hit(message)
        }
        else if (message.role === HIT_TAKEN) {
          this.sounds.hurt(message.amount)
          this.chase.kick(Math.min(0.5, message.amount / 80))
        }
        break
      }
      case 'front':
        this.front = message
        this.raiseFlags(message)
        break
      case 'toll':
        this.toll = message
        break
      case 'promoted':
        this.board.promoted(message.id, message.rank)
        break
      case 'earned':
        this.notices.earned(message.merit, message.what, now)
        break
      case 'armor':
        this.callouts.receive(message, now, this.vehicles.placed.get(message.vehicle)?.kind)
        break
      case 'marks':
        this.events.receiveMarks(message.tick, message.marks)
        break
      case 'notice':
        this.notices.receive(message.kind, message.text, now)
        if (message.kind === NOTICE_ORDER || message.kind === NOTICE_ALARM) this.sounds.radio(message.kind === NOTICE_ALARM)
        break
      case 'backpack': {
        if (message.carrier !== 0) this.board.held(message.carrier, message.held)
        const news = this.backpack.receive(message, this.localId, nameFor)
        if (news) this.notices.receive(NOTICE_SAY, news, now)
        break
      }
      case 'jobs': {
        const news = this.deliveries.receive(message.offers, message.mine)
        if (news) this.notices.receive(NOTICE_SAY, news, now)
        break
      }
      case 'washed':
        // Out of a fuel station's wash, healed: its dents, holes, scorch and blood come off with it.
        for (const id of message.vehicles) {
          this.hullMarks.clear(id)
          if (id === this.seat?.vehicle) this.notices.receive(NOTICE_SAY, 'Washed and mended: the police have lost you', now)
        }
        break
      case 'ordered': {
        // Bought at a dealer (GAME-MODES.md#vehicle-dealers): the buyer's cash goes down, and the carport's door rolls up.
        this.board.cash(message.by, message.cash)
        this.dealers?.ordered(message.dealer)
        if (message.by === this.localId) this.notices.receive(NOTICE_SAY, `Your ${vehicleDef(message.kind).name} is ready in the carport`, now)
        break
      }
      case 'sold': {
        // Driven in through a dealer's door and sold (GAME-MODES.md#vehicle-dealers): the seller's cash goes up.
        this.board.cash(message.by, message.cash)
        this.dealers?.ordered(message.dealer)
        if (message.by === this.localId) this.notices.receive(NOTICE_SAY, `Sold the ${vehicleDef(message.kind).name} for ${money(message.pay)}`, now)
        break
      }
      case 'delivered': {
        this.board.cash(message.by, message.cash)
        const news = this.deliveries.delivered(message, this.localId, nameFor)
        if (news) this.notices.receive(NOTICE_SAY, news, now)
        break
      }
      case 'kill': {
        const body = this.avatars.of(message.victim)
        if (body?.visible) this.gore.die(body, message.style, message.yaw, message.power)
        this.board.kill(message, now, !isZombie(message.victim) && !this.soldiers.civilians.has(message.victim))
        break
      }
    }
  }

  private onSnapshot(bytes: Uint8Array, now: number) {
    if (this.localId === null) return
    // Snapshots list what changed since a baseline. One that names a baseline we do not hold
    // is dropped; the server has no acknowledgement for it and soon sends a whole one.
    const message = this.others.receive(bytes, this.localId)
    if (!message) return
    this.health.snapshot(now, message.rebuilt, message.ack)
    // Its rounds are flown even when the rest of it is dropped, so they are marked on the map then too.
    this.events.receive(message.tick, message.shots, message.bullets)
    if (!message.rebuilt) return
    this.clock.observe(message.tick, now)
    // What only we are told comes as our own entity's components, sent to us wherever we are.
    const own = message.own
    if (own) this.player.receive(own, now)
    // Vehicles are solid to the predicted soldier, at the pose of the newest snapshot.
    this.refPoses.clear()
    let drive: DriveState | undefined
    let limbs: Entity['titan']
    let swung: Entity['swing']
    // The vehicles with someone in the driver's seat, and what each vehicle's `steer` says.
    const driven = new Set<number>()
    const steers = new Map<number, NonNullable<Entity['steer']>>()
    const moving: (VehiclePose & { vx: number; vz: number })[] = []
    for (const { id, entity: vehicle, velocity, driven: drove } of message.vehicles) {
      if (drove) driven.add(id)
      const pose = poseOf(id, vehicle)
      this.refPoses.set(id, pose)
      moving.push({ ...pose, vx: velocity[0], vz: velocity[1] })
      if (vehicle.steer) steers.set(id, vehicle.steer)
      if (id === own?.seated?.vehicle) {
        drive = vehicle.drive
        limbs = vehicle.titan
        swung = vehicle.swing
      }
    }
    this.motor?.setVehicles(moving)
    // Where the local player sits, if they do: their own `seated`, once their vehicle is in view.
    const mount = (own?.seated && this.refPoses.get(own.seated.vehicle)) || null
    const wasSeated = this.seat !== null
    this.seat = mount ? { vehicle: mount.id, kind: mount.kind, index: own?.seated?.seat ?? -1, step: own?.seated?.step ?? 0 } : null
    // A door closing, for getting in or out (not for hopping seats).
    if (wasSeated !== (this.seat !== null) && this.player.alive) this.sounds.door()
    if (mount && this.seat?.index === 0 && !vehicleDef(mount.kind).towed && drive) {
      // Replaying the unacknowledged inputs steps the whole physics world once each, so it waits
      // for the next frame: a backlog of snapshots (a busy main thread) is then one replay, not
      // one per snapshot, which would only make the thread busier.
      this.driver?.acknowledge(message.ack)
      // A Titan stands on its feet, so the replay starts from where the server has those too, and its
      // predicted fists are measured against the server's.
      const feet: Feet | null = limbs
        ? { at: [[mount.x + limbs.flx, mount.y + limbs.fly, mount.z + limbs.flz], [mount.x + limbs.frx, mount.y + limbs.fry, mount.z + limbs.frz]], step: limbs.step, weight: limbs.weight }
        : null
      const fists: Fists | null = limbs ? [[limbs.lx, limbs.ly, limbs.lz], [limbs.rx, limbs.ry, limbs.rz]] : null
      // The vehicles around it are rewound and replayed with it, so that one it rams gives way: the
      // driver picks those near it.
      const others = moving.map((pose) => ({ ...pose, steer: steers.get(pose.id)?.steer ?? 0, throttle: steers.get(pose.id)?.throttle ?? 0, driven: driven.has(pose.id) }))
      const swing: Swing | null = swung ? [swung.wx, swung.wy, swung.wz] : null
      this.driverSnapshot = { ack: message.ack, tick: message.tick, vehicle: mount, drive, feet, fists, swing, others }
    } else {
      this.driverSnapshot = null
      this.driver?.leave()
      this.driver?.acknowledge(message.ack)
    }
    this.lifted = (own?.lifted && !this.seat) ? { ...own.lifted } : null
    this.heldBy = own?.held && own.place && !this.seat ? { vehicle: own.held.vehicle, hand: own.held.hand, at: [own.place.x, own.place.y, own.place.z] } : null
    this.gripped = own?.gripped && own.place && !this.seat ? { grip: { ...own.gripped }, at: [own.place.x, own.place.y, own.place.z] } : null
    if (this.seat || this.lifted || this.heldBy || this.gripped) {
      // The soldier is parked inside the car, carried on a lift's chair, or in a fist or an ape's
      // hands. Inputs still go out; the server just applies them to the car, or to their aim. Let go
      // of, they are put where the server has them, as fast as the hand flung them (`reconcile`).
      this.predictor?.acknowledge(message.ack)
    } else if (own) {
      this.reconcile(own, message.ack, message.ride, message.tick)
    }
  }

  /** Puts the predicted soldier where their own entity says they are, on foot, as of input `ack`. */
  private reconcile(own: Entity, ack: number, ride: number, tick: number) {
    if (!own.place || !own.flags || !this.predictor) return
    const { x, y, z } = own.place
    const { flags, stance } = own.flags
    const prone = stance === STANCE_PRONE
    // The inputs replayed walk at the speed the newest hotbar and backpack give.
    this.predictor.loadout(this.player.hotbar, this.player.carrying)
    this.predictor.reconcile(ack, {
      position: [x, y, z], yaw: own.heading?.yaw ?? 0, vy: own.motion?.vy ?? 0, grounded: (flags & FLAG_GROUNDED) !== 0,
      knock: [own.motion?.knock_x ?? 0, own.motion?.knock_z ?? 0], ride, prone, chute: stance === STANCE_CHUTE,
      spent: own.vitals?.spent ?? 0, winded: own.vitals?.winded === 1, down: own.vitals?.down ?? 0,
      skis: ((own.carry?.what ?? 0) & CARRY_SKIS) !== 0, skiStrain: own.vitals?.strain ?? 0, swimming: stance === STANCE_SWIM || stance === STANCE_DIVE,
      ghost: stance === STANCE_GHOST,
    }, tick)
    const { state, previous } = this.predictor
    const walked = Math.hypot(state.position[0] - previous.position[0], state.position[1] - previous.position[1], state.position[2] - previous.position[2]) / TICK_DT
    this.health.corrected(this.predictor.lastCorrection, performance.now(), walked)
  }

  private tick() {
    // Dead or seated, nobody is crouched or lying down: respawning or stepping out starts on their feet.
    this.input.seated = this.seat !== null
    this.input.bombsight = this.seat !== null && this.seat.index >= 0 && seatView(this.seat.kind, this.seat.index).arc === 'bombs'
    if (this.seat || !this.player.alive) this.input.standUp()
    const sample = this.input.sample()
    this.crouching = (sample.buttons & BUTTON_CROUCH) !== 0
    this.pushing = sample.forward > 0
    this.polingHard = this.pushing && (sample.buttons & BUTTON_RUN) !== 0
    const frame: InputFrame = {
      seq: ++this.seq,
      strafe: toAxis(sample.strafe),
      forward: toAxis(sample.forward),
      yaw: toMrad(sample.yaw + this.sway[0]),
      buttons: sample.buttons,
      pitch: toMrad(sample.pitch + this.sway[1]),
      view: this.viewTick(),
      slot: sample.slot,
      collective: this.workLever(sample.buttons),
      // An ape's hands (APE.md): only a player in a headset is one.
      hands: null,
    }
    // In a car the soldier does not walk, and nor does a dead one; the frame is kept for replay
    // in case it steps out or respawns.
    // A swimmer floats on the waves, which run on the server's tick: the one it is about now.
    const now = Math.floor(this.clock.tickAt(performance.now()))
    const tick = Number.isFinite(now) && now > 0 ? now : null
    // How fast it walks, and whether skis have their poles, is the hotbar's and the backpack's to say.
    this.predictor!.loadout(this.player.hotbar, this.player.carrying)
    // A ghost is dead, but flies.
    if (this.seat || this.lifted || this.heldBy || this.gripped || !(this.player.alive || this.player.ghost)) this.predictor!.record(frame, tick)
    else this.predictor!.apply(frame, tick)
    if (this.localId !== null) {
      this.fireFeedback(frame)
      const onFoot = !this.seat && this.player.alive && itemDef(this.held().item)?.kind === 'build'
      this.bricks.feedback(frame, onFoot, this.predictor!.state.position, colorIndexFor(this.localId), this.rtt.rtt ?? null)
    }
    // A Titan's fists go where its pilot asks at once, by this tick's input as on the server.
    const hands = this.localId !== null ? this.moveFists(sample.buttons) : null
    this.driver?.hands(hands)
    // A driver's own vehicle is predicted too; otherwise the frame is only remembered for a replay.
    this.driver?.apply(frame)
    if (this.localId === null) return
    this.recent.push(frame)
    if (this.recent.length > INPUT_REDUNDANCY) this.recent.shift()
    this.transport.send(encodeInput(this.recent, this.others.baseline))
    this.health.sent(frame.seq, performance.now())
    if (hands) this.transport.send(encodeHands(hands))
  }

  /** What a helicopter's pilot reads off its rotor gauge: the lever, the rotor's speed and the climb (`HudStats.rotor`). */
  private rotorGauge(vehicle: number): HudStats['rotor'] {
    const thrust = this.driver?.driving === vehicle ? this.driver.thrust : null
    return {
      lever: this.lever.value,
      speed: thrust?.air ?? this.vehicles.placed.get(vehicle)?.air ?? 0,
      climb: this.vehicles.fx(vehicle)?.velocity.y ?? 0,
      low: ((thrust?.flags ?? 0) & THRUST_LOW_ROTOR) !== 0,
    }
  }

  /**
   * A helicopter pilot's collective lever for this tick, as the input carries it: taken up where it
   * should start on the tick they take the seat, then moved by jump and run. 0 in any other seat.
   */
  private workLever(buttons: number): number {
    const seat = this.seat
    const levered = seat !== null && seat.index >= 0 && seatView(seat.kind, seat.index).lever === true
    const key = levered ? `${seat.vehicle}:${seat.index}` : null
    if (key !== this.leverSeat) {
      this.leverSeat = key
      const ride = seat ? this.vehicles.placed.get(seat.vehicle) : undefined
      const height = ride ? ride.y - (this.terrain?.heightAt(ride.x, ride.z) ?? ride.y) : 0
      const rotor = seat ? vehicleDef(seat.kind).rotor : null
      if (rotor) this.lever.take(rotor, ride?.air ?? 0, height)
    }
    return levered ? this.lever.step(buttons) : 0
  }

  /**
   * Where a Titan's pilot moves its fists this tick, as their `hands` message carries it, or null when
   * the player pilots none: they go to what the middle of the screen is on, which is where the look
   * from the camera meets the ground, or a point out along it when it meets none in reach.
   */
  private moveFists(buttons: number): ClientHands | null {
    const seat = this.seat
    const ride = seat?.index === 0 && vehicleDef(seat.kind).fists ? this.vehicles.placed.get(seat.vehicle) : undefined
    if (!ride || !this.player.alive) {
      this.titanGuard?.reset()
      return null
    }
    const camera = this.scene.camera
    const look = camera.getWorldDirection(new Vector3())
    const eye = camera.position
    // The camera is a long way behind: the ground is looked for from where the arms could first reach.
    const from = Math.max(0, Math.hypot(ride.x - eye.x, ride.y - eye.y, ride.z - eye.z) - 2 * TITAN_REACH)
    const to = from + 4 * TITAN_REACH
    const aim = new Vector3(eye.x + look.x * to, eye.y + look.y * to, eye.z + look.z * to)
    for (let along = from; along <= to; along += 1) {
      const [x, y, z] = [eye.x + look.x * along, eye.y + look.y * along, eye.z + look.z * along]
      if (this.terrain && y <= this.terrain.heightAt(x, z)) {
        aim.set(x, this.terrain.heightAt(x, z) + TITAN_FIST_RADIUS, z)
        break
      }
    }
    const hands = (this.titanGuard ??= new TitanGuard()).step(buttons, aim.x, aim.y, aim.z, ride.x, ride.y, ride.z, ...ride.rotation)
    return { lx: hands[0]!, ly: hands[1]!, lz: hands[2]!, rx: hands[3]!, ry: hands[4]!, rz: hands[5]!, flags: hands[6]! }
  }

  /** The server tick the picture on screen shows, as the wire carries it: modulo 65536. */
  private viewTick() {
    const tick = Math.floor(this.clock.tickAt(performance.now()) - this.clock.interpDelay)
    return Number.isFinite(tick) && tick > 0 ? tick & 0xffff : 0
  }

  /** Asks for the next frame. */
  private nextFrame(): number {
    return requestAnimationFrame((time) => this.frame(time))
  }

  private cancelFrame() {
    cancelAnimationFrame(this.frameHandle)
  }

  /** Set while the tiles are made again for a new renderer (`redrawWorld`). */
  private redrawing = false

  /**
   * Makes the tiles round the player again, for a new renderer (the graphics device was lost, or the
   * quality's multisampling changed): a tile's big meshes and its painted ground were only on the
   * old one's GPU. They go through the streamer as when they first arrived, so for the moment that
   * takes there is no ground under anything, and the game holds still.
   */
  private async redrawWorld() {
    if (!this.tiles || !this.predictor || this.redrawing || this.disposed) return
    this.redrawing = true
    try {
      const [x, , z] = this.predictor.state.position
      this.tiles.reload()
      await this.tiles.prime(x, z)
      // The game is holding still meanwhile: every building is made solid now, not a few a frame.
      this.view.buildNear({ x, z }, true)
    } finally {
      this.redrawing = false
      this.lastFrame = performance.now()
    }
  }

  private frame(now: number) {
    if (this.disposed) return
    this.frameHandle = this.nextFrame()
    if (this.redrawing) return
    this.perf.begin(now)
    const dt = Math.min(0.25, (now - this.lastFrame) / 1000)
    this.frameDt = dt
    this.fitResolution(now, now - this.lastFrame)
    this.lastFrame = now

    if (this.driverSnapshot) {
      const { ack, tick, vehicle, drive, feet, fists, swing, others } = this.driverSnapshot
      this.driverSnapshot = null
      if (this.driver) {
        // The walls cut since the last frame are cut in the physics first: the replay starts from
        // where the server's vehicle is, which may be in the hole it has just made.
        this.view.reshapeNear(this.cameraAt.set(this.scene.camera.position.x, this.scene.camera.position.y, this.scene.camera.position.z))
        this.driver.reconcile(ack, vehicle, drive, tick, feet, others, fists, swing)
        this.health.corrected(this.driver.lastCorrection, now, this.driver.speed)
      }
    }
    // The waves run on the server's clock, as the sim the vehicles ride them in does.
    if (this.clock.synced) {
      this.waveClock = waveTime(this.clock.tickAt(now))
      sceneWind.blowing = wind(this.clock.tickAt(now))
      this.smoke.blowing(sceneWind.blowing)
      this.glow.blowing(sceneWind.blowing)
      this.blast.blowing(sceneWind.blowing)
      this.jetSpray.blowing(sceneWind.blowing)
      this.trails.blowing(sceneWind.blowing)
      setTreeWind(sceneWind.blowing)
      this.grass?.blowing(sceneWind.blowing)
      this.turf?.blowing(sceneWind.blowing)
      this.forestFloor?.blowing(sceneWind.blowing)
      this.gardens?.blowing(sceneWind.blowing)
      this.crops?.blowing(sceneWind.blowing)
      this.cropLid?.blowing(sceneWind.blowing)
      setWaterTime(this.waveClock)
    }
    const eye = this.scene.camera.position
    let t = clock()
    this.waves.update(dt, eye)
    this.waterRefine.update(eye, this.surroundings.mirrored?.y ?? null)
    t = lap('frame.water', t)
    this.view.update(dt, this.effects, this.cameraAt.set(eye.x, eye.y, eye.z), this.fxWorld)
    t = lap('frame.view', t)
    const ticks = this.runTicks(dt)
    t = lap('frame.ticks', t)
    const renderTick = this.clock.tickAt(now) - this.clock.interpDelay
    this.followClock(renderTick)
    this.liftView?.update(this.liftTick(now), eye, this.scene.scene.fog?.far ?? Infinity)
    this.busStops?.update(eye, this.scene.scene.fog?.far ?? Infinity, (x, z) => this.terrain?.sample(x, z) ?? null)
    this.battleFlags?.update(eye, this.scene.scene.fog?.far ?? Infinity, renderTick, dt, (x, z) => this.terrain?.sample(x, z) ?? null)
    this.teePads?.update(eye, this.scene.scene.fog?.far ?? Infinity, (x, z) => this.terrain?.sample(x, z) ?? null)
    this.fuelStations?.update(eye, this.scene.scene.fog?.far ?? Infinity, nightAt(this.scene.phase), dt, this.vehicles.placed.values(), this.halo)
    this.dealers?.update(eye, this.scene.scene.fog?.far ?? Infinity, nightAt(this.scene.phase), dt, this.vehicles.placed.values(), this.halo)
    this.airfields?.update(eye, this.scene.scene.fog?.far ?? Infinity, nightAt(this.scene.phase), dt, this.halo)

    const seat = this.seat
    const view = seat ? crewedSeatView(seat.kind, seat.index, this.vehicles.placed.get(seat.vehicle)?.seats ?? []) : null
    this.music.want(seat !== null && this.player.alive && (seat.kind === KIND_TANK || seat.kind === KIND_STRV || seat.kind === KIND_STRV122 || seat.kind === KIND_STRF || seat.kind === KIND_PBV || seat.kind === KIND_AMV || seat.kind === KIND_CB90))
    this.driven = this.driver?.pose(this.accumulator / TICK_MS, dt) ?? null
    // Everything replicated, sampled once at the render tick; each group of presenters draws its part.
    const sampled = this.others.sampleAll(renderTick)
    this.shellHull = this.hullFor(sampled)
    const entityFrame: Frame = { tick: renderTick, dt, now, localId: this.localId }
    this.machines.run(sampled, entityFrame)

    // B switched first person: it is the view the next game starts in, too.
    if (this.input.firstPerson !== this.savedFirstPerson) this.setControls(this.controls)
    const moment = this.momentOf(now, dt, renderTick, seat, view)
    this.poseLocal(moment)
    this.aimCamera(moment)
    t = lap('frame.entities', t)
    // Streaming follows what the camera is on: the car when seated, else the soldier.
    const { ride, position } = moment
    this.tiles?.update(ride ? ride.x : position[0], ride ? ride.z : position[2])
    t = lap('frame.tiles', t)
    this.events.play(renderTick)
    this.flying.run(sampled, entityFrame)
    // The airfields that bombers are on their way to: their sirens wail.
    this.front?.places.forEach(({ alarm, poleX, poleZ }, n) => {
      if (alarm & ALARM_BOMBERS) this.sounds.airRaid(n, poleX, this.terrain?.sample(poleX, poleZ) ?? 0, poleZ)
    })
    // Every vehicle, projectile and siren has been reported: what is heard of them is heard.
    this.sounds.hear(dt)
    // After the discs are placed, so the chains meet a disc where it is drawn.
    this.chains?.update(this.scene.camera.position, this.rocketModels.discsDrawn(), dt)
    this.chainsView?.update()
    this.events.drawBullets(renderTick)
    this.events.smokeBarrels(dt)
    this.events.cookOff(dt)
    this.drawAims(moment)
    this.updateEffects(dt)
    this.hearSurroundings(dt, renderTick, seat !== null && enclosedSeat(seat.kind, seat.index), moment.seated, position)
    t = lap('frame.effects', t)

    const cars = this.vehicles.placed
    const standing = !moment.seated && this.player.alive
    this.scene.contact.begin()
    if (standing) this.surroundings.blobFoot(position[0], position[1], position[2])
    this.surroundings.blobVehicles(cars)
    this.focusAnimation()
    this.people.run(sampled, entityFrame)
    // The local soldier in an ape's hands, now that the ape is where it is this frame.
    if (this.gripped && !moment.seated && this.player.alive) this.soldiers.hang(this.avatars.local(), this.gripped.grip)
    this.bodies.wounds(sampled, this.localId)
    const people = this.crowd.people
    if (people) {
      const at = this.scene.camera.position
      const me = { id: this.localId, state: this.predictor?.state, at: this.localAt, seated: moment.seated, dead: !this.player.alive }
      this.bodies.knockdowns(people, this.motor?.sim ?? null, sampled, me, [at.x, at.y, at.z], dt)
    }
    t = lap('frame.people', t)
    this.surroundings.bendGrass(standing ? position : null, this.soldiers.nearby, cars)
    t = lap('frame.grass', t)
    this.stones?.update(this.scene.camera.position.x, this.scene.camera.position.z)
    this.forestFloor?.update(this.scene.camera.position.x, this.scene.camera.position.z)
    this.gardens?.update(this.scene.camera.position.x, this.scene.camera.position.z)
    t = lap('frame.layers', t)
    this.avatars.sweep((key) => this.surroundings.dry(key))
    this.apes.sweep()
    this.crowd.flush()
    this.zombieVoices.sweep()
    this.voice.setTalking(this.localId !== null && this.voice.channel !== null && this.input.talkOn)
    this.voice.update(this.localId)
    this.scene.contact.end()
    this.surroundings.mirrorWater(dt)
    const stats = this.report(moment)
    this.holdPhone(stats, moment)
    this.drawHud(stats, now)
    lap('frame.hud', t)
    this.perf.beforeRender()
    this.scene.render()
    this.screenshots.afterRender()
    this.perf.end(ticks)
    this.onStats(stats)
    if (!this.drawn) {
      this.drawn = true
      this.loading.reached('first-frame')
      // The frame is on the screen once the GPU has done what it was sent, pipelines and all.
      void this.scene.renderer?.device.queue.onSubmittedWorkDone().then(() => this.loading.reached('shown'))
    }
  }

  /** Raises or lowers the phone and redraws its screen when something changed, or every so often. */
  private holdPhone(stats: HudStats, { now, dt, velocity, lookYaw, lookPitch }: Moment) {
    const marks = { x: stats.x, z: stats.z, yaw: stats.yaw, blips: stats.blips, circle: stats.backpack, target: stats.delivery?.target, stations: stats.fuelStations, dealers: stats.dealers, front: stats.front, pulse: (now % 1600) / 1600 }
    // E by a dealer's carport, with nothing else to hand, brings the phone up on its app.
    if (this.input.takeUse() && stats.prompt === DEALER_PROMPT && this.input.phone !== 'dealer') this.input.togglePhone('dealer')
    if (this.localId !== null) this.scene.heldPhone.dress(colorFor(this.localId))
    if (this.input.takeStatsToggle()) this.setLook({ ...this.scene.look, netStats: !this.scene.look.netStats })
    const app = this.input.phone
    const switched = app !== null && app !== this.phoneApp
    if (app) this.phoneApp = app
    const urgent = switched || this.phoneScreen.dirty || this.phoneScreen.dragging
    const clock = new Date().toTimeString().slice(0, 5)
    this.scene.heldPhone.update(app !== null, dt, now, Math.hypot(velocity[0], velocity[1]), lookYaw, lookPitch, urgent, (g) =>
      this.phoneScreen.draw(g, { app: this.phoneApp, tiles: this.mapTiles, marks, delivery: stats.delivery, dealer: this.dealerView(stats.x, stats.z), clock }))
  }

  /** Lays the HUD for `stats` onto the renderer's HUD layer, for the frame about to be drawn. */
  private drawHud(stats: HudStats, now: number) {
    const renderer = this.scene.renderer
    if (!renderer) return
    // A new renderer (after a lost device) gets the same layer.
    renderer.hud = this.hudLayer
    renderer.panels = this.panels.layer
    const scale = renderer.pixelRatio
    this.hud.draw(stats, now, renderer.width / scale, renderer.height / scale, scale)
  }

  /** Runs the fixed ticks `dt` has brought due, and says how many. */
  private runTicks(dt: number) {
    this.accumulator += dt * 1000
    let ticks = 0
    while (this.accumulator >= TICK_MS && ticks < MAX_TICKS_PER_FRAME) {
      this.tick()
      this.accumulator -= TICK_MS
      ticks++
    }
    if (ticks === MAX_TICKS_PER_FRAME) this.accumulator = 0
    return ticks
  }

  /**
   * The server tick the ski lifts' chairs are drawn at: now, as the server has it, not the render tick
   * behind it, so the local rider's chair is where the server aims their shots from. Riders are put on
   * the chairs by the same clock, so nobody sits beside one.
   */
  private liftTick(now = performance.now()): number {
    return this.clock.synced ? this.clock.tickAt(now) : 0
  }

  /** The time of day runs on the server's clock, so every player sees the same sky. */
  /**
   * The vehicle the player drives as `sampled` has it, with everyone else at the picture's moment, and
   * as their own prediction draws it now: what a shot leaving its barrel is carried between. Null while
   * not driving or while it is not drawn.
   */
  private hullFor(sampled: ReadonlyMap<number, Sampled>): Float64Array | null {
    const id = this.driver?.driving
    const drawn = this.driven
    const entity = id ? sampled.get(id)?.entity : undefined
    if (!drawn || !entity?.place || !entity.orientation) return null
    const { x, y, z } = entity.place
    const { qx, qy, qz, qw } = entity.orientation
    const hull = this.hullScratch
    hull.set([x, y, z, qx, qy, qz, qw])
    hull.set(drawn.position, 7)
    hull.set(drawn.rotation, 10)
    return hull
  }

  private followClock(renderTick: number) {
    if (!this.clock.synced) return
    this.scene.setClock(renderTick / TICK_RATE)
    this.scene.setTimeOfDay(dayPhase(renderTick, TICK_RATE))
    this.smoke.light.copy(this.scene.groundLight)
    this.blast.light.copy(this.scene.groundLight)
    this.effects.light.copy(this.scene.groundLight)
    this.screens.light.copy(this.scene.groundLight)
    this.blood.light.copy(this.scene.groundLight)
    this.snowRoost?.light.copy(this.scene.groundLight)
    this.jetSpray.setLight(this.scene.groundLight)
  }

  /** Where the local player stands on the fist that holds them: on it as it is drawn, or where the server last had them. */
  private inFist(held: NonNullable<Game['heldBy']>): Vec3 {
    const model = this.vehicles.model(held.vehicle)
    if (!(model instanceof TitanModel)) return held.at
    const fist = model.fistWorld(held.hand)
    return [fist.x, fist.y + TITAN_FIST_RADIUS + STANDING_Y, fist.z]
  }

  /**
   * Where the local player hangs in the ape's hands: where the server has them at the render tick, as
   * the ape and its hands are drawn (this frame's `sampled`), or where it last had them.
   */
  private inHands(held: NonNullable<Game['gripped']>, sampled: ReadonlyMap<number, Sampled>): Vec3 {
    const place = this.localId !== null ? sampled.get(this.localId)?.entity.place : undefined
    return place ? [place.x, place.y, place.z] : [held.at[0], held.at[1], held.at[2]]
  }

  /** Works out what the local player is up to this frame, for the stages of the frame that follow. */
  private momentOf(now: number, dt: number, renderTick: number, seat: Game['seat'], view: SeatView | null): Moment {
    const predictor = this.predictor!
    const local = predictor.state
    // On a lift's chair the soldier is where the chair is now, as the server has them.
    const lifted = this.lifted
    const chairSeat = lifted && seat === null ? this.liftView?.seatOf(lifted.lift, lifted.chair, lifted.seat, this.liftTick(now)) : null
    const alpha = this.accumulator / TICK_MS
    const position: Vec3 = chairSeat ? [chairSeat[0], chairSeat[1] + LIFT_RIDER_CENTRE, chairSeat[2]] : this.heldBy && seat === null ? this.inFist(this.heldBy) : this.gripped && seat === null ? this.inHands(this.gripped, this.others.sampled) : this.ridden(predictor.renderPosition(alpha, dt), local.ride, this.others.sampled)
    // A swimmer was floated on the waves of the tick they were stepped at, a tick or two from the
    // water's drawn now: carried by how much the water has risen since, they bob with it as drawn.
    const stepped = predictor.renderTick(alpha)
    if (local.swimming && seat === null && !chairSeat && !this.heldBy && !this.gripped && stepped !== null) position[1] += this.rewave(position[0], position[2], stepped)
    this.localAt = position
    const velocity: [number, number] = [(local.position[0] - predictor.previous.position[0]) / (TICK_MS / 1000), (local.position[2] - predictor.previous.position[2]) / (TICK_MS / 1000)]
    const seated = seat !== null
    // Flying a drone: the body kneels where it launched it, and the view is the drone's camera.
    const flying = view?.rig.name === 'fpv'
    // A car's passenger fires their own guns from their seat, as one on foot does.
    // A swimmer's gun is put away, and so is one hanging from a canopy, whose hands are on its lines.
    const hands = (!seated && !handsFull(local)) || (seat !== null && crewGun(seat.kind, seat.index))
    const able = this.localId !== null && this.player.alive
    const handy = able && hands
    // Where the local player sits, when they show in their seat: their head, and the vehicle's turn.
    const mount = seated && !flying ? this.vehicles.model(seat.vehicle) : undefined
    const sitting = (mount !== undefined && seatFrame(mount, seat!.kind, seat!.index, this.seatAt, this.seatTurn, this.vehicles.placed.get(seat!.vehicle)?.turret?.yaw))
      || (chairSeat !== null && chairSeat !== undefined && this.liftView!.rider(lifted!.lift, lifted!.chair, lifted!.seat, this.liftTick(now), this.seatAt, this.seatTurn))
    const item = itemDef(this.held().item)
    // The phone is used on foot or from a passenger's seat, alive (or alone, offline); anywhere else it is put away.
    const living = able || (this.localId === null && this.transport.status !== 'CONNECTED')
    if (this.input.phone && !(living && (!seated || view?.role === 'passenger' || view?.role === 'rider'))) this.input.dropPhone()
    // Aim held with a scoped gun in hand, alive and free to use it: look down the scope. With any other gun: the camera comes in over the shoulder.
    const scoped = handy && this.input.aimHeld && item?.scope === true
    const aiming = !scoped && handy && this.input.aimHeld && item?.kind === 'gun'
    this.scoped = scoped
    this.aiming = aiming
    this.aimBlend += ((aiming ? 1 : 0) - this.aimBlend) * Math.min(1, dt * 14)
    // On foot a scope is looked through on the gun itself: the view moves in behind its lens.
    const towards = scoped && !seated ? 1 : 0
    this.scopeBlend = Math.max(0, Math.min(1, this.scopeBlend + Math.sign(towards - this.scopeBlend) * dt * SCOPE_IN_RATE))
    // Out of breath, a gun in hand on foot wanders. The look sent with each input carries it, so shots go where it is shown.
    const steadying = !seated && able && (item?.kind === 'gun' || item?.kind === 'launcher')
    // Seated it stops at once: a vehicle's aim must not pick up a fading wobble.
    this.swaySize = seated ? 0 : easeSway(this.swaySize, steadying ? swayAmplitude(local.spent, local.winded) : 0, dt)
    this.sway = sway(now / 1000, this.swaySize)
    const ride = seat ? this.vehicles.placed.get(seat.vehicle) : undefined
    return {
      now, dt, seat, view, ride, position, local, velocity, seated, flying, hands, able, handy, sitting, scoped, aiming, item,
      lookYaw: this.input.yaw + this.sway[0],
      lookPitch: this.input.pitch + this.sway[1],
      distance: ride ? rideView(ride.kind).distance : 0,
      reading: this.scene.heldPhone.raised,
      firstPerson: this.input.firstPerson && this.player.alive,
      // Aim held at a gun with a sight (a tank's, a Strv S's, a Pak's): look down it, which shows where the barrel really points.
      sighted: this.player.alive && this.input.aimHeld && ride !== undefined && view?.sight === true,
    }
  }

  /** Draws the local soldier. */
  private poseLocal({ dt, seated, flying, sitting, scoped, reading, position, local, velocity, lookYaw, lookPitch, view, firstPerson }: Moment) {
    // A swimmer strokes, and stirs the water, as fast as they go through it: the current carrying them is not theirs.
    const [cx, cz] = local.swimming && !seated ? (this.waters?.flowAt(position[0], position[2]) ?? [0, 0]) : [0, 0]
    const vx = velocity[0] - cx
    const vz = velocity[1] - cz
    this.avatars.begin()
    this.apes.begin()
    const me = this.avatars.local()
    // Reading the map the view is at the eyes, inside the head.
    // A missile is flown from a seat, a submarine's or a HIMARS's: the body stays sealed in the hull, not kneeling anywhere.
    // A ghost, or one taking shape, is a cloud (`Ghosts`), not a body.
    // Down a scope from a seat the whole view is the scope's, and the body is not drawn.
    me.hidden = (seated && !flying && !sitting) || (flying && view !== null && isMissile(this.seat?.kind)) || (scoped && seated) || reading > 0.4 || this.player.ghost || this.player.forming
    me.dead = !this.player.alive
    // In first person the camera is in the head: the rest of the body, and what it holds, stay in view.
    // Behind a scope it is as well: the forearms and the gun are left round the lens.
    me.eyesInside = firstPerson || this.scopeIn > SCOPE_ARMS_FROM
    me.held = (handsFull(local) && !seated) || view?.astern ? ITEM_NONE : this.player.slot(this.input.heldSlot).item
    me.swim = !local.swimming || seated || !this.player.alive ? 0 : this.submerged(local) ? 2 : 1
    me.pack = this.player.carrying
    me.parcel = this.player.parcel
    me.skis = local.skis && !local.swimming
    me.skiAim = local.skis && this.input.aimHeld
    // A gun brought up to the eye while aim is held, and the reload as far as the server has it got.
    // In first person the camera is that eye, and looks down the gun's sights (`behindSights`).
    me.aiming = this.input.aimHeld && this.player.alive && !seated
    me.reloadOn(this.player.alive && this.player.progress > 0 && fillsHands(me.held), this.player.progress)
    me.skiPoling = this.polingHard && !fillsHands(me.held) && !this.crouching && !this.input.aimHeld && !local.winded && local.grounded
    me.lamp = this.player.lamp && this.player.alive
    // In an ape's hands the body hangs limp; what the hands hold is drawn to them once the ape is (`frame`).
    me.limp = this.gripped !== null && !seated && this.player.alive
    this.skiSounds(local, position, dt)
    // Face where the camera looks, immediately, rather than the last ticked yaw.
    // Getting in or out by a door, the climb is drawn as it is for anyone else.
    const mount = this.seat ? this.vehicles.model(this.seat.vehicle) : undefined
    const door = this.seat && mount ? doorStep(mount, this.seat.kind, this.seat.index, this.seat.step, this.doorAt) : null
    if (sitting) me.seat(this.seatAt, this.seatTurn, this.input.yaw, this.input.pitch, dt, view?.stand === true, door)
    else me.update(position, flying ? local.yaw : lookYaw, vx, vz, local.grounded, dt, flying ? 0 : lookPitch, this.crouching || flying,
      this.crouching && local.grounded && Math.hypot(local.knock[0], local.knock[1]) > SLIDE_MIN_SPEED, local.prone || lying(local), local.chute, local.vy)
    this.shine(me)
    // The local player's own steps are heard in their head.
    for (const weight of me.takeSteps()) if (!sitting && this.player.alive) this.sounds.step(null, this.surroundings.stepGround(position[0]!, position[1]!, position[2]!), weight)
    for (const sound of me.takeHandling()) this.sounds.handling(null, sound)
    if (!seated && this.player.alive) this.surroundings.wade(0, position[0], position[1], position[2], Math.hypot(vx, vz), dt)
    else this.surroundings.dry(0)
    if (local.skis && !seated && this.player.alive) this.skiTracks?.run(LOCAL_TRACK, position[0], position[2], vx, vz, local.grounded, dt)
    else this.skiTracks?.lift(LOCAL_TRACK)
  }

  /** The light of a soldier's headlamp, this frame: it does little by day and comes into its own at dusk. */
  private shine(avatar: Character) {
    const beam = avatar.lampBeam()
    if (!beam) return
    const { at, direction } = beam
    const intensity = LAMP_INTENSITY * (LAMP_BY_DAY + (1 - LAMP_BY_DAY) * this.scene.night)
    this.scene.scene.lights.hold(at.x, at.y, at.z, { color: LAMP_COLOR, intensity, direction, radius: LAMP_REACH, angle: LAMP_ANGLE, penumbra: LAMP_PENUMBRA })
  }

  /** The hiss under the local skier, and a pole going in every so often while they push. */
  private skiSounds(local: CharacterState, position: readonly number[], dt: number) {
    const speed = local.skis && local.grounded ? Math.hypot(local.knock[0], local.knock[1]) : 0
    this.sounds.glide(speed)
    this.poleIn -= dt
    const pushing = local.skis && local.grounded && this.pushing && !this.crouching
    if (pushing && this.poleIn <= 0) {
      this.sounds.polePlant([position[0]!, position[1]!, position[2]!])
      this.poleIn = this.polingHard && !local.winded ? POLE_EVERY_HARD : POLE_EVERY
    }
  }

  /**
   * Where the on-foot camera sits when it wants to be `distance` behind the shoulder: how far behind,
   * and how far to the right the shoulder it looks over is. Under a roof (a ceiling within
   * `CEILING_ABOVE` of the head) it keeps to the room the soldier is in: the shoulder no farther out
   * than the wall beside him, the camera no farther back than the wall or floor behind, and both
   * under the roof, since through a window or the door there is no wall to find. It comes in at
   * once and eases back out. Out of doors it is `distance` and `ON_FOOT_SHOULDER`.
   */
  private roomArm(position: readonly number[], yaw: number, pitch: number, distance: number, dt: number): { arm: number; shoulder: number } {
    const head: Vec3 = [position[0]!, position[1]! + ON_FOOT_HEIGHT, position[2]!]
    const motor = this.motor
    let clear = distance
    let shoulder = ON_FOOT_SHOULDER
    if (motor?.castRay(head, [0, 1, 0], CEILING_ABOVE)) {
      const roofed = (p: Vec3) => motor.castRay(p, [0, 1, 0], CEILING_ABOVE) !== null
      const right: Vec3 = [Math.cos(yaw), 0, -Math.sin(yaw)]
      const beside = motor.castRay(head, right, ON_FOOT_SHOULDER + ROOM_CAMERA_GAP)
      if (beside) shoulder = Math.max(0, beside.t - ROOM_CAMERA_GAP)
      else if (!roofed([head[0] + right[0] * shoulder, head[1], head[2] + right[2] * shoulder])) shoulder = 0
      const pivot: Vec3 = [head[0] + right[0] * shoulder, head[1], head[2] + right[2] * shoulder]
      const look = lookDir(yaw, pitch)
      const hit = motor.castRay(pivot, [-look[0], -look[1], -look[2]], distance + ROOM_CAMERA_GAP)
      if (hit) clear = Math.max(ROOM_ARM_MIN, hit.t - ROOM_CAMERA_GAP)
      for (let tries = 0; tries < 5 && clear > ROOM_ARM_MIN; tries++) {
        if (roofed([pivot[0] - look[0] * clear, pivot[1] - look[1] * clear, pivot[2] - look[2] * clear])) break
        clear = Math.max(ROOM_ARM_MIN, clear * 0.6)
      }
    }
    this.roomArmNow = clear < this.roomArmNow ? clear : Math.min(clear, this.roomArmNow + ROOM_ARM_EASE * dt)
    return { arm: Math.min(distance, this.roomArmNow), shoulder }
  }

  /** Puts the camera where this frame wants it. */
  private aimCamera({ now, dt, seat, view, ride, position, distance, sighted, scoped, aiming, lookYaw, lookPitch, sitting, reading, firstPerson }: Moment) {
    // The climb of the last shots reaches the aim: it shows from the next frame, and the next input sent carries it.
    const climbed = this.climb.step(dt)
    if (this.player.alive) this.input.climb(climbed.yaw, climbed.pitch)
    else this.climb.reset()
    const lensed = scoped && !seat ? sightOf(this.held().item) : undefined
    this.input.lookScale = sighted ? SIGHT_LOOK_SCALE : lensed ? Math.min(AIM_LOOK_SCALE, (SCOPE_LOOK_SCALE * SCOPE_LOOK_ZOOM) / lensed.zoom) : scoped ? SCOPE_LOOK_SCALE : aiming ? AIM_LOOK_SCALE : 1
    const chase = ride && view?.chase ? this.chase.update([ride.x, ride.y, ride.z], ride.yaw, dt, distance) : null
    if (!chase) this.chase.reset()
    // A kick shakes the on-foot view too; a car's chase camera shakes with its own.
    const shake = chase ? undefined : this.chase.tremble(dt)
    const skiing = !seat && this.predictor?.state.skis ? Math.hypot(this.predictor.state.knock[0], this.predictor.state.knock[1]) : 0
    // On foot the scope magnifies in its lens alone: the view round it narrows as for any aimed gun.
    // The phone, a scope's lens and a ball's flight are laid out for the wider views, as first person is.
    const onFoot = !seat && !firstPerson && !lensed && reading === 0 && !this.ballCam.active
    this.scene.zoomTo(this.cameras.zoom(view, this.input.aimHeld, sighted, scoped && !lensed, aiming || lensed !== undefined, onFoot), dt, chase?.fovBoost ?? Math.max(0, skiing - SKI_FOV_FROM) * SKI_FOV_PER_SPEED)
    if (seat && ride && view) {
      this.aimScope(null, 0, 0, NO_RECOIL)
      this.cameras.seated({
        now, dt, vehicle: seat.vehicle, seat: view, ride, model: this.vehicles.model(seat.vehicle), motion: this.vehicles.fx(seat.vehicle),
        distance, sighted, scoped, aimBlend: this.aimBlend, chase, aimHeld: this.input.aimHeld, head: sitting ? this.seatAt : null, firstPerson,
        behind: seat.index >= (vehicleDef(seat.kind).rear?.firstSeat ?? Infinity) ? ride.rear : null,
      }, seat.index)
      // A passenger reading the map: the view moves to their eyes.
      if (reading > 0 && sitting) this.toEyes([this.seatAt.x, this.seatAt.y, this.seatAt.z], reading)
      return
    }
    this.cameras.leave(now)
    const recoil = scoped || firstPerson ? this.scopeRecoil.step(dt) : NO_RECOIL
    if (firstPerson) {
      // In first person the eye is the camera, and the shot leaves it along the look.
      const view = this.behindSights(this.eyeAt(position), lookYaw, lookPitch)
      this.scene.scopeFrom(view.eye, view.yaw + recoil.yaw, view.pitch + recoil.pitch, shake)
      if (!scoped) this.followBall(lookYaw, lookPitch, dt)
    } else {
      if (!scoped) this.scopeRecoil.reset()
      // Only the distance changes: the pivot is what the server's crosshair ray is built from.
      // Indoors both come in to keep the view in the room; the crosshair is then a little off the server's ray.
      // Under a canopy it eases back to take in the wing, and in again once down.
      this.canopyBlend += ((this.predictor?.state.chute === true && this.player.alive ? 1 : 0) - this.canopyBlend) * Math.min(1, dt * CANOPY_CAMERA_EASE)
      const behind = ON_FOOT_DISTANCE * (1 - (1 - AIM_DISTANCE_SCALE) * this.aimBlend) + (CANOPY_DISTANCE - ON_FOOT_DISTANCE) * this.canopyBlend
      const { arm, shoulder } = this.roomArm(position, lookYaw, lookPitch, behind, dt)
      this.scene.overShoulder(position, lookYaw, lookPitch, arm, shoulder * (1 - this.canopyBlend), ON_FOOT_HEIGHT + CANOPY_RISE * this.canopyBlend, shake)
      if (reading > 0) this.toEyes(this.eyeAt(position), reading)
      else if (this.scopeBlend === 0) this.followBall(lookYaw, lookPitch, dt)
    }
    this.aimScope(this.eyeAt(position), lookYaw, lookPitch, recoil, shake)
  }

  /**
   * On foot, moves the view `scopeBlend` of the way in behind the lens of the scope on the gun in
   * hand, as far as the gun is up at the eye, and has the lens show the world along the look from
   * `eye`: the line the server fires a scoped shot on, so the crosshair's middle is where the round
   * leaves for. The view looks along the same line, the lens in its middle. With `eye` null, or no
   * scope in hand, there is no lens and no picture.
   */
  private aimScope(eye: Vec3 | null, yaw: number, pitch: number, recoil: { yaw: number; pitch: number }, shake?: readonly number[]) {
    const renderer = this.scene.renderer
    if (!renderer) return
    const lens = (this.scopeLens ??= new ScopeLens(renderer.scopePicture))
    const me = this.avatars.local()
    const sight = eye ? sightOf(me.held) : undefined
    lens.mount(sight ? me.muzzleBone() : null, sight)
    const camera = this.scene.camera
    const share = Math.min(this.scopeBlend, me.raisedShown)
    const t = share * share * (3 - 2 * share)
    const through = eye !== null && sight !== undefined && t > 0 && lens.centre(SCOPE_LENS_AT)
    this.scopeIn = through ? t : 0
    lens.through(through ? t : 0)
    renderer.scopeView = through ? lens : null
    this.scopeZoom = through && t > 0.5 ? sight.zoom : 1
    camera.near = through ? CAMERA_NEAR + (SCOPE_NEAR - CAMERA_NEAR) * Math.min(1, t * 4) : CAMERA_NEAR
    if (!through) return
    me.leaveOutOfScope()
    // A shake swings the views rather than moving the eye, as down any scope (`Scene.scopeFrom`).
    const [lookYaw, lookPitch] = [yaw + recoil.yaw, pitch + recoil.pitch]
    const look = lookDir(lookYaw, lookPitch)
    const relief = eyeRelief(sight)
    // The body turns after the look a little behind it: the gun is laid along the look, about its lens, so it is still under the eye.
    me.layGunAlong({ x: look[0], y: look[1], z: look[2] }, SCOPE_LENS_AT, t)
    lens.centre(SCOPE_LENS_AT)
    const at = camera.position
    const behind: Vec3 = [
      at.x + (SCOPE_LENS_AT.x - look[0] * relief - at.x) * t,
      at.y + (SCOPE_LENS_AT.y - look[1] * relief - at.y) * t,
      at.z + (SCOPE_LENS_AT.z - look[2] * relief - at.z) * t,
    ]
    this.scene.scopeFrom(behind, yaw + recoil.yaw * t, pitch + recoil.pitch * t, shake)
    lens.look(eye, lookYaw, lookPitch, shake?.map((s) => s * SCOPE_SHAKE))
  }

  /**
   * In first person, the eye moves from the head to behind the sights of the gun in hand as it comes up
   * to the eye (`Character.sightEye`), so aiming looks down the sights. The server shoots from the head's
   * eye along the look, so the view from the sights turns onto what that ray meets (or a point
   * `SIGHT_CONVERGE` metres out), and the middle of the screen stays where the round goes.
   */
  private behindSights(eye: Vec3, yaw: number, pitch: number): { eye: Vec3; yaw: number; pitch: number } {
    const forward = SIGHT_FORWARD.set(-Math.sin(yaw) * Math.cos(pitch), Math.sin(pitch), -Math.cos(yaw) * Math.cos(pitch))
    const up = SIGHT_UP.set(Math.sin(yaw) * Math.sin(pitch), Math.cos(pitch), Math.cos(yaw) * Math.sin(pitch))
    const sights = this.avatars.local().sightEye(forward, up, SIGHT_EYE)
    // Until the soldier has been posed (the first frames online), the sights have no place: the eye is the view.
    if (!sights || !Number.isFinite(sights.at.x + sights.at.y + sights.at.z)) return { eye, yaw, pitch }
    const t = sights.share * sights.share * (3 - 2 * sights.share)
    const at: Vec3 = [eye[0] + (sights.at.x - eye[0]) * t, eye[1] + (sights.at.y - eye[1]) * t, eye[2] + (sights.at.z - eye[2]) * t]
    const reach = this.motor?.castRay(eye, [forward.x, forward.y, forward.z], SIGHT_CONVERGE)?.t ?? SIGHT_CONVERGE
    const dx = eye[0] + forward.x * reach - at[0]
    const dy = eye[1] + forward.y * reach - at[1]
    const dz = eye[2] + forward.z * reach - at[2]
    return { eye: at, yaw: Math.atan2(-dx, -dz), pitch: Math.atan2(dy, Math.hypot(dx, dz)) }
  }

  /** Hands the on-foot view over to the ball camera while it follows a drive, easing between the two. */
  private followBall(yaw: number, pitch: number, dt: number) {
    const id = this.followed === 'disc' ? this.blips.disc : this.blips.golfBall
    // A disc just thrown may not be drawn yet: the camera waits for it rather than giving up.
    const waiting = this.followed === 'disc' && this.blips.awaitingDisc(performance.now())
    const here = this.localAt
    const ball = id === null ? (waiting && here ? { x: here[0]!, y: here[1]!, z: here[2]! } : null) : this.rocketModels.position(id)
    const eye = this.scene.camera.position
    const look = [-Math.sin(yaw) * Math.cos(pitch), Math.sin(pitch), -Math.cos(yaw) * Math.cos(pitch)]
    const view = this.ballCam.update(ball, [eye.x, eye.y, eye.z], [eye.x + look[0]! * 10, eye.y + look[1]! * 10, eye.z + look[2]! * 10], dt, (x, z) => this.scene.groundAt(x, z))
    if (view) this.scene.lookFromTo(view.eye, view.at)
  }

  /** Moves the camera `share` (eased) of the way from where it is to `eye`, looking the same way: into first person. */
  private toEyes(eye: readonly number[], share: number) {
    const t = share * share * (3 - 2 * share)
    const camera = this.scene.camera.position
    camera.set(camera.x + (eye[0]! - camera.x) * t, camera.y + (eye[1]! - camera.y) * t, camera.z + (eye[2]! - camera.z) * t)
  }

  /** The arcs of what is in hand or in the rack, and the ghost of the cube bricks in hand would place or dig. */
  private drawAims({ seat, view, ride, position, seated, able, item, firstPerson }: Moment) {
    this.arcs.update({
      eye: this.scene.camera.position,
      // Open water is as good as the ground to a bomb rack: a seaplane afloat is down.
      motor: this.motor, arc: view?.arc ?? null, bombsight: this.cameras.bombsighting, groundAt: (x, z) => Math.max(this.scene.groundAt(x, z), this.waters?.surfaceAt(x, z, this.waveClock) ?? NO_WATER),
      vehicle: seat && ride ? { model: this.vehicles.model(seat.vehicle), motion: this.vehicles.fx(seat.vehicle), bombs: ride.arms?.bombs ?? 0 } : null,
      grenade: !seated && able && item?.kind === 'grenade' ? { eye: this.eyeAt(position), yaw: this.input.yaw, pitch: this.input.pitch } : null,
      // A disc in hand shows where a full, pure throw would go, but not while the view is away following one.
      disc: !seated && able && item?.kind === 'disc' && !this.ballCam.active ? { item: this.held().item, eye: this.eyeAt(position), yaw: this.input.yaw, pitch: this.input.pitch, high: this.input.aimHeld } : null,
    })
    const brick = !seated && able && item?.kind === 'build' ? this.bricks.aim(position, this.input.yaw, this.input.pitch, firstPerson) : null
    const digging = this.input.aimHeld
    const place = brick && !digging ? brick.place : null
    const world = place ? this.bricks.world(position) : null
    this.view.cubes.aim(place, brick && digging && this.view.construct.has(brick.dig) ? brick.dig : null, place !== null && world !== null && mayPlace(world, place))
  }

  private updateEffects(dt: number) {
    this.effects.update(dt)
    this.rounds.update(dt)
    this.hullMarks.update(dt, this.vehicles.placed)
    this.trails.update(dt)
    this.rocketModels.view(this.scene.camera.position, this.scene.camera.fov, window.innerHeight)
    this.scene.scene.lights.update(dt)
    this.damageNumbers.update(dt, this.scene.camera)
    const eye = this.scene.camera.position
    this.snowfall?.update(eye, dt)
    if (this.rainfall) {
      this.rainfall.light.copy(this.scene.groundLight)
      this.rainWind[0] = sceneWind.blowing[0] * RAIN_WIND
      this.rainWind[1] = sceneWind.blowing[1] * RAIN_WIND
      this.rainfall.update(eye, this.scene.rain, this.rainWind, dt)
    }
    this.snowRoost?.update(eye, dt)
    this.marshMist?.update(eye, dt, mistAt(this.scene.phase), this.scene.groundLight, (x, z) => this.surfaces?.at(x, z) ?? SURFACE_GRASS, this.scene.groundAt)
    this.skiTracks?.update(dt)
    this.smoke.follow(eye.x, eye.z)
    this.glow.follow(eye.x, eye.z)
    this.smoke.update(dt)
    this.screens.update(eye, dt)
    this.jetSpray.update(dt)
    this.glow.update(dt)
    this.blast.update(dt)
    this.halo.update(dt)
    this.blood.update(dt)
    this.skids.update(dt)
    this.stains.update(dt)
    this.scorches.update(dt)
    this.debris.update(dt)
    this.gore.update(dt)
  }

  /** Where on the screen something stops a round of `gun` short of the crosshair, or null. */
  private blockedMark(gun: ItemDef, position: Vec3, yaw: number, pitch: number): [number, number] | null {
    const castRay = (origin: Vec3, direction: Vec3, max: number) => this.motor?.castRay(origin, direction, max) ?? null
    const hit = blockedAt(castRay, position, this.eyeAt(position), yaw, pitch, gun.range)
    if (!hit) return null
    const point = new Vector3(hit[0], hit[1], hit[2])
    return this.scene.camera.project(point) ? [(point.x + 1) / 2, (1 - point.y) / 2] : null
  }

  /** Where a mortar's gunner laying it from above has their mark on the screen, as fractions of it, or null. */
  private layMark(): [number, number] | null {
    const mark = this.cameras.layMark
    if (!mark) return null
    const point = mark.clone()
    return this.scene.camera.project(point) ? [(point.x + 1) / 2, (1 - point.y) / 2] : null
  }

  /** Seconds until `vehicle`, which you sit in, goes up once its health is gone, counted from when it was first seen at none; null while it has some. */
  private doomedIn(now: number, vehicle: number | undefined, ride: Placed | undefined): number | null {
    if (vehicle === undefined || !ride || ride.hp > 0) {
      this.doomed = null
      return null
    }
    if (this.doomed?.vehicle !== vehicle) this.doomed = { vehicle, since: now }
    return Math.max(0, (DOOM_TICKS * TICK_MS - (now - this.doomed.since)) / 1000)
  }

  /** How deep a submarine's middle is under the surface where it is drawn, metres. */
  private depthOf(ride: { x: number; y: number; z: number }): number {
    const level = this.waters?.surfaceAt(ride.x, ride.z, this.waveClock) ?? NO_WATER
    return level === NO_WATER ? 0 : Math.max(0, level - ride.y)
  }

  /** How things stand, for the HUD and the page. */
  private report({ now, seat, view, ride, position, local, seated, hands, able, handy, sighted, scoped, lookYaw, lookPitch, firstPerson }: Moment): HudStats {
    const { player, predictor } = this
    const cars = this.vehicles.placed
    const aviator = view?.rig.name === 'aviator'
    const plane = aviator && seat ? this.vehicles.model(seat.vehicle) : undefined
    const titan = view?.role === 'titan' && seat ? this.vehicles.model(seat.vehicle) : undefined
    const bombsight = this.cameras.bombsighting && ride ? { bombs: ride.arms?.bombs ?? 0, height: ride.y - this.scene.groundAt(ride.x, ride.z) } : null
    // Through the bomb sight the guns and the mouse fly nothing: their marks would point at nothing in view.
    const sights = (plane instanceof PlaneModel || plane instanceof SkuaModel) && !bombsight
      ? pilotSights(this.scene.camera, plane, this.input.yaw, this.input.pitch)
      : titan instanceof TitanModel ? { nose: titanSight(this.scene.camera, titan, (origin, direction, max) => this.motor?.castRay(origin, direction, max)?.t ?? null), aim: null } : { nose: null, aim: null }
    const hitView = this.hits.view(now, this.input.yaw)
    const gauges = view?.gauges
    const link = view?.rig.name === 'fpv' ? view.rig : null
    const held = itemDef(this.held().item)
    const gun = held?.kind === 'gun' ? held : undefined
    // Seated, the ray cannot leave out the vehicle round the soldier.
    const reading = this.scene.heldPhone.raised > 0.3
    // Down a scope or in first person the shot leaves the eye along the crosshair's own line: nothing comes between.
    const blocked = handy && gun && !seated && !scoped && !firstPerson && !reading ? this.blockedMark(gun, position, lookYaw, lookPitch) : null
    const fx = seat ? this.vehicles.fx(seat.vehicle) : undefined
    const def = ride ? vehicleDef(ride.kind) : null
    return {
      status: this.transport.status,
      rtt: this.rtt.rtt ?? null,
      voice: this.voice.status,
      players: this.localId === null ? 1 : this.avatars.drawn.size + riders(cars, this.avatars.drawn, this.localId),
      interpDelayMs: (this.clock.interpDelay * TICK_MS),
      tiles: this.tiles?.loaded ?? 0,
      correction: this.driver?.driving ? this.driver.lastCorrection : predictor!.lastCorrection,
      pending: predictor!.pendingCount,
      locked: this.input.locked,
      touch: this.input.coarse,
      warning: this.warning ?? this.rejoining,
      link: this.health.state,
      // A ghost's keys are on its title.
      prompt: this.localId === null || player.ghost || player.forming ? null : prompt({
        position, ground: this.terrain?.heightAt(position[0]!, position[2]!) ?? 0, alive: player.alive, grounded: local.grounded, chute: local.chute, seat,
        lift: this.lifted ? 'off' : player.alive && !seated && this.liftView?.boardable(position, (x, z) => this.terrain?.heightAt(x, z) ?? 0, STANDING_Y, this.liftTick(now)) ? 'ride' : null,
        dealer: !seated && this.nearestDealer(position[0]!, position[2]!) <= DEALER_REACH,
      }, this.lying.lying, cars),
      seat: view?.role ?? null,
      canSwitchSeat: seat !== null && (cars.get(seat.vehicle)?.seats.includes(0) ?? false),
      range: gauges?.includes('range') ? (ride?.turret?.range ?? 0) : 0,
      callouts: this.callouts.view(now),
      ammo: gauges?.includes('ammo') ? ((ride?.turret?.flags ?? 0) & TURRET_ALT ? 'HE' : 'AP') : null,
      folds: (def?.folds ?? false) && seat?.index === 0,
      // The dischargers are the turret's: its gunner throws them, or its driver alone in it (`stand_in`).
      smoke: (def?.smoke ?? false) && (view?.role === 'gunner' || view?.role === 'tankDriver' || view?.role === 'strv'),
      // A gun loaded all at once that has fired its last round takes its whole reload, counted from that round.
      reload: this.reloaded(now, ride ? ((ride.turret?.flags ?? 0) & TURRET_EMPTY ? (rideView(ride.kind).refill ?? null) : rideView(ride.kind).reload) : SHELL_COOLDOWN_TICKS),
      ...(gauges?.includes('pintle') ? roofGun(ride?.pintle ?? null) : gauges?.includes('heat') ? mountGun(ride?.turret ?? null) : cockpit(gauges?.includes('cockpit') ? (ride?.arms ?? null) : null, aviator, seat ? this.vehicles.fx(seat.vehicle) : undefined, ride ? rideView(ride.kind).stall : undefined)),
      // A Titan's missile tubes, as pips over its gun's heat, and a HIMARS's.
      ...(gauges?.includes('tubes') ? { bombs: ride?.arms?.bombs ?? null } : {}),
      ...(ride && rideView(ride.kind).rack !== undefined ? { rack: rideView(ride.kind).rack } : {}),
      air: gauges?.includes('air') ? (this.driver?.thrust?.air ?? null) : null,
      boost: gauges?.includes('boost') ? (this.driver?.thrust?.air ?? null) : null,
      fuelStations: this.fuelStations?.points ?? [],
      dealers: this.dealers?.points ?? [],
      stamina: !seated && able ? { left: 1 - local.spent / STAMINA_FULL, winded: local.winded } : null,
      breath: !seated && player.alive && player.breath < 1 ? player.breath : null,
      rotor: gauges?.includes('rotor') && seat ? this.rotorGauge(seat.vehicle) : null,
      speed: seated
        ? (fx && view && MOVERS.has(view.role) ? Math.hypot(fx.velocity.x, fx.velocity.y, fx.velocity.z) * 3.6 : null)
        : local.skis && able ? Math.hypot(local.knock[0], local.knock[1]) * 3.6 : null,
      vehicle: ride && def ? { name: def.name.toUpperCase(), hp: ride.hp, maxHp: def.hp } : null,
      nose: sights.nose,
      aim: sights.aim,
      mark: this.layMark(),
      bombsight,
      eggs: gauges?.includes('eggs') ? (ride?.arms?.bombs ?? null) : null,
      drone: link && ride
        ? {
          battery: this.refPoses.get(seat!.vehicle)?.air ?? 1,
          signal: Math.max(0, 1 - Math.hypot(ride.x - position[0]!, ride.z - position[2]!) / link.link),
          camera: link.belly ? this.cameras.loiterCam : null,
        }
        : null,
      feedLost: Math.max(0, 1 - (now - this.cameras.feedLostAt) / FEED_LOST_MS),
      hp: player.hp,
      maxHp: PLAYER_MAX_HP,
      dead: !player.alive,
      respawnIn: player.respawnIn(now),
      doomedIn: this.doomedIn(now, seat?.vehicle, ride),
      ghost: player.ghost || player.forming ? { left: player.ghostLeft, block: player.ghostBlock, forming: player.forming } : null,
      wanted: player.wanted > 0 ? { stars: player.wanted, unseen: player.unseen } : null,
      sight: sighted,
      scoped: this.scoped,
      scopeMask: this.scoped && seated,
      periscope: view?.rig.name === 'periscope' && player.alive,
      depth: ride?.kind === KIND_SUBMARINE ? this.depthOf(ride) : null,
      tubes: view?.rig.name === 'periscope' && ride?.sub
        ? { loaded: [0, 1, 2, 3].filter((tube) => (ride.sub!.tubes & (1 << tube)) !== 0).length, clear: this.depthOf(ride) <= SUB_LAUNCH_DEPTH }
        : gauges?.includes('tubes') && ride?.arms ? { loaded: ride.arms.bombs, clear: view?.role !== 'launcher' || !fx || fx.velocity.length() < HIMARS_STILL } : null,
      aiming: this.aiming,
      armed: handy && gun !== undefined && !reading,
      crossGap: gun ? Math.max(MIN_CROSS_GAP, spreadPixels(pelletSpread(gun, this.input.aimHeld), this.scene.camera.fov, window.innerHeight)) : MIN_CROSS_GAP,
      blocked,
      hands: this.localId !== null && hands && player.alive,
      hotbar: player.hotbar,
      selected: this.input.heldSlot,
      progress: player.progress,
      golf: this.golfView(now),
      kills: this.board.kills(this.localId),
      deaths: this.board.deaths(this.localId),
      feed: this.board.recent(now, this.localId),
      notices: this.notices.view(now),
      board: this.input.isHeld('Tab') ? sides(this.board.rows(this.localId, this.soldiers.inView).filter((row) => !isZombie(row.id) && !this.soldiers.civilians.has(row.id)), teamFor) : [],
      hitMarker: hitView.marker,
      hurt: hitView.vignette,
      hurtArcs: hitView.arcs,
      // Seated, the on-foot body stays where it got in; the map follows the vehicle.
      x: ride?.x ?? position[0],
      z: ride?.z ?? position[2],
      yaw: this.input.yaw,
      halfExtent: this.world?.halfExtent ?? 0,
      blips: [...this.blips.view(now, this.localId, ride?.x ?? position[0]!, ride?.z ?? position[2]!, this.alliesInView(), MAP_SIDES), ...emergencyBlips(this.vehicles.placed.values()), ...this.golfBlip(), ...this.discBlip()],
      backpack: this.backpack.view(this.localId),
      delivery: this.deliveries.view(this.board.cashOf(this.localId)),
      front: this.front && { ...this.front, side: teamFor(this.localId ?? 0) },
      toll: this.toll,
      friends: this.front ? this.friendsMarked() : [],
      foes: this.front ? this.foesMarked() : [],
      grenades: player.alive && !seated ? this.grenadesMarked(position) : [],
      phoneUp: this.input.phone !== null,
      netStats: this.scene.look.netStats,
    }
  }

  /** How far the nearest dealer's carport mouth is from `(x, z)`, metres: Infinity in a world with none. */
  private nearestDealer(x: number, z: number): number {
    let best = Infinity
    for (const [dx, dz] of this.dealers?.points ?? []) best = Math.min(best, Math.hypot(dx - x, dz - z))
    return best
  }

  /** What the phone's dealer app shows to the local player at `(x, z)`. */
  private dealerView(x: number, z: number) {
    const distance = this.nearestDealer(x, z)
    const seated = this.seat !== null
    return { cash: this.board.cashOf(this.localId), distance: Number.isFinite(distance) ? distance : null, near: !seated && distance <= DEALER_REACH }
  }

  /** A tap on the phone (`PHONE_*`, GAME-MODES.md#the-phone): sent reliably, as it must not be lost. */
  phone(action: number, job: number) {
    this.transport.sendReliable(encodePhone(action, job))
  }

  /** How far the gun the local player last fired has reloaded, 0..1, for one taking `ticks` (null: never reloads). */
  private reloaded(now: number, ticks: number | null): number {
    return ticks === null ? 1 : Math.min(1, (now - this.lastShotAt) / (ticks * TICK_MS))
  }

  /** Where the local player's allies in view stand. */
  private alliesInView(): { id: number; x: number; z: number }[] {
    if (this.localId === null || teamFor(this.localId) === 0) return []
    const found: { id: number; x: number; z: number }[] = []
    for (const id of this.soldiers.inView) {
      const avatar = this.avatars.of(id)
      if (avatar?.visible && allies(this.localId, id)) found.push({ id, x: avatar.position.x, z: avatar.position.z })
    }
    return found
  }

  /** Shows on its poles how the battle stands, once their model has loaded. */
  private raiseFlags(front: Front) {
    const model = battleModel()
    if (!this.battleFlags && model) {
      this.battleFlags = new BattleFlags(model)
      this.scene.scene.add(this.battleFlags.root)
    }
    this.battleFlags?.told(front)
  }

  /** Joins the battle on `side`: at once, as a player who comes anew. */
  chooseSide(side: SideName) {
    if (this.side === side) return
    this.side = side
    this.rejoining = `Joining ${sideName(side === 'blue' ? TEAM_BLUE : TEAM_RED, this.front)}…`
    void this.transport.leave(BYE_REJOINING)
  }

  /** Where a mark over `(x, y, z)` goes, as fractions of the screen, fainter further off, to `faintest` at `reach` metres; null out of view or further. */
  private markAt(x: number, y: number, z: number, reach: number, faintest: number): { x: number; y: number; alpha: number } | null {
    const eye = this.scene.camera.position
    const far = Math.hypot(x - eye.x, y - eye.y, z - eye.z)
    if (far > reach) return null
    const point = new Vector3(x, y, z)
    return this.scene.camera.project(point) ? { x: (point.x + 1) / 2, y: (1 - point.y) / 2, alpha: 1 - (1 - faintest) * (far / reach) } : null
  }

  /** The live grenades that endanger the player on foot at `position`, marked where they are or, out of view, towards them. */
  private grenadesMarked(position: Vec3): NonNullable<HudStats['grenades']> {
    return [...this.shots.grenades.values()].flatMap(({ at, velocity }) => {
      const near = danger(at, velocity, position)
      const angle = this.input.yaw - Math.atan2(position[0] - at[0], position[2] - at[2])
      return near > 0 ? [{ at: this.markAt(...at, Infinity, 1), angle, alpha: 0.35 + 0.65 * near }] : []
    })
  }

  /** Where the enemy's vehicles that the player's side has in sight are marked, over their roofs. */
  private foesMarked(): { x: number; y: number; alpha: number }[] {
    return (this.front?.seen ?? []).flatMap(({ id }) => {
      const car = this.vehicles.placed.get(id)
      return (car && this.markAt(car.x, car.y + VEHICLE_MARK, car.z, FOES_SEEN, 0.7)) ?? []
    })
  }

  /** Where the friends in view are marked over their heads, as fractions of the screen: fainter further off, to `FRIENDS_SEEN`. */
  private friendsMarked(): { x: number; y: number; alpha: number }[] {
    const marks: { x: number; y: number; alpha: number }[] = []
    const mark = (x: number, y: number, z: number, reach: number) => {
      const at = this.markAt(x, y, z, reach, 0.3)
      if (at) marks.push(at)
    }
    const own = this.seat?.vehicle
    for (const { id } of this.front?.vehicles ?? []) {
      const car = this.vehicles.placed.get(id)
      if (car && id !== own) mark(car.x, car.y + VEHICLE_MARK, car.z, FRIENDS_SEEN)
    }
    // Those aboard are marked by their vehicle.
    const aboard = new Set([...this.vehicles.placed.values()].flatMap((car) => car.seats))
    for (const id of this.soldiers.inView) {
      const avatar = this.avatars.of(id)
      if (avatar?.visible && !aboard.has(id) && allies(this.localId ?? 0, id)) mark(avatar.position.x, avatar.position.y + SOLDIER_MARK, avatar.position.z, FRIENDS_SEEN / 2)
    }
    return marks
  }

  /** The slot in hand. */
  private held(): ItemSlot {
    return this.player.slot(this.input.heldSlot)
  }

  /** The local player's own muzzle flash, at once, instead of after the server's reply. */
  /** The golf ball the player last struck, where it is drawn, until it is holed or lost. */
  private golfBlip(): Blip[] {
    const id = this.blips.golfBall
    const at = id === null ? null : this.rocketModels.position(id)
    if (!at) {
      this.blips.golfBall = null
      return []
    }
    return [{ x: at.x, z: at.z, color: '#ffffff', kind: 'ball', strength: 1 }]
  }

  /** The disc the player last threw, where it is drawn, until it is thrown again, taken out of a basket or lost. */
  private discBlip(): Blip[] {
    const id = this.blips.disc
    const at = id === null ? null : this.rocketModels.position(id)
    if (!at) {
      this.blips.disc = null
      return []
    }
    const putter = this.rocketModels.kindOf(id!) === PROJECTILE_DISC_PUTTER
    return [{ x: at.x, z: at.z, color: `#${discColor(putter ? ITEM_DISC_PUTTER : ITEM_DISC_DRIVER).toString(16).padStart(6, '0')}`, kind: 'disc', strength: 1 }]
  }

  /** The swing meter for the HUD, while a club or a disc is in hand. */
  private golfView(now: number): GolfMeterView | null {
    const kind = itemDef(this.held().item)?.kind
    if (kind !== 'club' && kind !== 'disc') return null
    const call = this.golfCall && now - this.golfCall.at < GOLF_CALL_MS ? this.golfCall.text : null
    return { reading: this.golf.reading(), call }
  }

  private fireFeedback(frame: InputFrame) {
    const now = performance.now()
    const pressed = (frame.buttons & BUTTON_FIRE) !== 0
    const fresh = pressed && !this.firedBefore
    this.firedBefore = pressed
    const slot = this.held()
    const item = itemDef(slot.item)
    // A golf club swings on the meter, stepped here just as the server steps it: drawn back as the
    // power fills, starting down as the marker runs back, and struck the frame the server strikes.
    // Moving on, or starting another swing, brings the view back from a ball being followed.
    if (frame.forward !== 0 || frame.strafe !== 0 || fresh) this.ballCam.stop()
    // A disc is thrown on the same meter. Changing what is in hand lets go of a swing half made.
    const busy = !this.seat && this.predictor !== null && handsFull(this.predictor.state)
    const swings = !busy && (item?.kind === 'club' || item?.kind === 'disc')
    if (slot.item !== this.golfItem) this.golf.reset()
    this.golfItem = slot.item
    if (!swings || !this.player.alive || this.seat) this.golf.reset()
    else {
      const me = this.avatars.local()
      const strike = this.golf.step(pressed)
      const reading = this.golf.reading()
      if (strike) {
        me.swing()
        this.golfCall = { text: item.kind === 'disc' ? calledThrow(strike) : called(strike), at: now }
      } else if (reading) me.clubPose = reading.returning ? downswingPhase(1 - reading.marker / Math.max(reading.power, 1e-3)) : backswingPhase(reading.power)
      else me.clubPose = 0
    }
    if (!this.player.alive || (this.seat && !crewGun(this.seat.kind, this.seat.index))) return
    if (busy) return
    // A local mirror of the server's rules for a shot, so the flash does not wait for its reply.
    if (!item || item.kind !== 'gun' || !pressed || (!item.auto && !fresh)) return
    if (slot.ammo === 0 && fresh && this.player.progress === 0) this.sounds.handling(null, 'dry')
    if (slot.ammo === 0 || this.player.progress > 0 || (frame.buttons & BUTTON_RELOAD) !== 0) return
    if (now - this.lastFireAt < item.cooldownTicks * TICK_MS) return
    this.lastFireAt = now
    const [x, y, z] = this.predictor!.state.position
    const yaw = frame.yaw / 1000
    const pitch = frame.pitch / 1000
    const flat = Math.cos(pitch)
    const direction = new Vector3(-Math.sin(yaw) * flat, Math.sin(pitch), -Math.cos(yaw) * flat)
    const me = this.avatars.local()
    me.fire()
    // Down a scope the soldier is not drawn: the shot leaves just below the eye.
    const [ex, ey, ez] = this.eyeAt([x, y, z])
    const barrel = me.muzzle() ?? new Vector3(ex, ey - (this.scoped ? SCOPED_MUZZLE_DROP : 0), ez).addScaledVector(direction, this.scoped ? SCOPED_MUZZLE_REACH : 0.6)
    this.events.soldierFired(this.localId ?? -1, barrel, direction, smallArmsOf(slot.item), this.scoped)
    // The gun climbs: up and to the left. Down a scope most of it throws the view and settles back.
    const rise = item.recoilRise
    const left = item.recoilLeft + (Math.random() * 2 - 1) * item.recoilJitter
    if (this.scoped && rise > 0) {
      this.scopeRecoil.kick(rise * (1 - CLIMB_SHARE), left * (1 - CLIMB_SHARE))
      this.climb.add(left * CLIMB_SHARE, rise * CLIMB_SHARE)
      this.chase.kick(SCOPE_JOLT)
    } else this.climb.add(left, rise)
  }

  /**
   * Where the local player's eye is for a body whose centre is at `position`, as the server's
   * `Player::eye` has it: over the centre, or lying down over the head at the front.
   */
  private eyeAt(position: ArrayLike<number>): Vec3 {
    const ahead = this.predictor?.state.prone ? PRONE_EYE_AHEAD : 0
    return [position[0]! - Math.sin(this.input.yaw) * ahead, position[1]! + this.eyeHeight(), position[2]! - Math.cos(this.input.yaw) * ahead]
  }

  /** Height of the local player's eye above the capsule centre, for the stance they are in. */
  private eyeHeight(): number {
    if (this.predictor?.state.prone) return PRONE_EYE_HEIGHT
    // A swimmer's crouch takes them down, not their head.
    if (this.predictor?.state.swimming) return EYE_HEIGHT
    return EYE_HEIGHT - (this.crouching ? CROUCH_EYE_DROP : 0)
  }

  /**
   * How far the water at `(x, z)` has risen, metres, from server tick `tick` (fractional) to the drawn
   * water's now: what carries a swimmer floated at `tick` onto the waves as they are drawn.
   */
  private rewave(x: number, z: number, tick: number): number {
    if (!this.waters || !this.clock.synced) return 0
    const now = this.waters.surfaceAt(x, z, this.waveClock)
    return now === NO_WATER ? 0 : now - this.waters.surfaceAt(x, z, waveTime(tick))
  }

  /**
   * Tells the ambience what is about the listener, looking round for the costly parts (trees, water, a
   * roof) every `SURROUND_PROBE` seconds, and muffles the world for a listener in a closed seat or under water.
   */
  private hearSurroundings(dt: number, renderTick: number, enclosed: boolean, seated: boolean, position: readonly number[]) {
    const eye = this.scene.camera.position
    const s = this.surround
    s.at = [eye.x, eye.y, eye.z]
    s.phase = this.scene.phase
    s.seconds = this.clock.synced ? renderTick / TICK_RATE : null
    s.cover = this.scene.cover
    s.rain = this.scene.rain
    s.winter = winter
    this.surroundProbe -= dt
    if (this.surroundProbe <= 0) {
      this.surroundProbe = SURROUND_PROBE
      s.forest = Math.min(1, this.view.treesNear(eye.x, eye.z, FOREST_REACH) / FOREST_FULL)
      const water = this.nearestWater(eye.x, eye.z)
      const running = water ? smoothstep(RUNNING * 0.4, RUNNING, water.flow) : 0
      // Still water that has frozen over is silent.
      s.water = water && !(iced && running < 0.5) ? 1 - smoothstep(4, WATER_REACH, water.distance) : 0
      s.flowing = running
      const ground = this.terrain?.sample(eye.x, eye.z) ?? null
      s.height = ground === null ? 0 : eye.y - ground
      const head: Vec3 = [position[0]!, position[1]! + ON_FOOT_HEIGHT, position[2]!]
      s.indoors = !seated && this.player.alive && (this.motor?.castRay(head, [0, 1, 0], CEILING_ABOVE) ?? null) !== null
    }
    this.ambience.update(s, dt)
    const level = this.waters?.surfaceAt(eye.x, eye.z, this.waveClock) ?? NO_WATER
    const underwater = level !== NO_WATER && eye.y < level
    setMuffle(underwater ? 'water' : enclosed && this.player.alive ? 'cabin' : 'none')
  }

  /** The nearest water to `(x, z)` within `WATER_REACH`, metres off, and how fast it runs there, m/s; null with none. */
  private nearestWater(x: number, z: number): { distance: number; flow: number } | null {
    const waters = this.waters
    if (!waters) return null
    const at = (px: number, pz: number, distance: number) => (waters.levelAt(px, pz) === NO_WATER ? null : { distance, flow: Math.hypot(...waters.flowAt(px, pz)) })
    const here = at(x, z, 0)
    if (here) return here
    for (const ring of WATER_RINGS) {
      for (let k = 0; k < WATER_POINTS; k++) {
        const angle = (k / WATER_POINTS) * Math.PI * 2 + ring
        const found = at(x + Math.cos(angle) * ring, z + Math.sin(angle) * ring, ring)
        if (found) return found
      }
    }
    return null
  }

  /** Whether the local soldier's eyes are under the water, waves and all, as the server's `Physics::submerged` has it. */
  private submerged(local: CharacterState): boolean {
    const level = this.waters?.surfaceAt(local.position[0], local.position[2], this.waveClock) ?? NO_WATER
    return level !== NO_WATER && local.position[1] + (local.prone ? PRONE_EYE_HEIGHT : EYE_HEIGHT) < level
  }

  /**
   * While standing on a car, the soldier is predicted as if the car stood still where the newest
   * snapshot left it. This carries that position along to wherever the car is drawn now, so the
   * soldier stays glued to the roof and still moves on it.
   */
  private ridden(position: Vec3, ride: number, sampled: ReadonlyMap<number, Sampled>): Vec3 {
    const ref = this.refPoses.get(ride)
    const now = ride === 0 ? null : sampled.get(ride)?.entity
    if (!ref || !now?.place || !now.orientation) return position
    const drawn = poseOf(ride, now)
    const stood = (pose: VehiclePose) => ({ kind: pose.kind, x: pose.x, y: pose.y, z: pose.z, rotation: [pose.qx, pose.qy, pose.qz, pose.qw] as const, bend: pose.bend ?? null })
    return carried(stood(ref), stood(drawn), position)
  }

  /** The soft-lighting options in force. */
  get look() {
    return this.scene.look
  }

  /** The quality setting, as chosen: `auto` stays `auto`. */
  get quality(): Quality {
    return this.qualitySetting
  }

  /** Switches the quality preset and remembers it for next time. */
  setQuality(quality: Quality) {
    this.qualitySetting = quality
    saveQuality(quality)
    const preset = PRESETS[resolveQuality(quality)]
    this.scene.setQuality(preset)
    this.scene.setRenderScale(1)
    this.adaptive.reset(performance.now(), preset.minScale)
    this.tiles?.setReach(preset.loadRadius, preset.unloadRadius)
    this.applyGrass(this.scene.look)
  }

  /** Tells the characters where the camera is (last frame's place), for how often the far ones are posed. */
  private focusAnimation() {
    const camera = this.scene.camera
    const focus = animationFocus
    focus.x = camera.position.x
    focus.y = camera.position.y
    focus.z = camera.position.z
    focus.radius = this.scene.quality.animateRadius
    // Through a scope's lens they are seen larger still than the view round it has them.
    focus.zoom = Math.max(this.scopeZoom, Math.tan((DEFAULT_FOV * Math.PI) / 360) / Math.tan((camera.fov * Math.PI) / 360))
    focus.frame++
  }

  /** Lowers the render scale while frames are slow, and raises it again once they are not. */
  private fitResolution(now: number, interval: number) {
    if (!this.scene.look.adaptive) {
      if (this.adaptive.scale !== 1) this.adaptive.reset(now)
      this.scene.setRenderScale(1)
      return
    }
    if (document.visibilityState !== 'visible') return this.adaptive.pause(now)
    let gpu: number | undefined
    for (const ms of Object.values(this.scene.renderer?.stats.gpuMs ?? {})) gpu = (gpu ?? 0) + ms
    if (this.adaptive.frame(now, interval, gpu)) this.scene.setRenderScale(this.adaptive.scale)
  }

  /** Switches the soft-lighting options and remembers them for next time. */
  /**
   * Before the first tile: colours, ice (unless the world's water was left open) and the snow in the
   * air, for the whole of a winter world.
   */
  private startWinter(ice: boolean) {
    setWinter(true)
    snowOnBuildings()
    setIced(ice)
    if (ice) freezeWater()
    this.scene.setLook(this.scene.look)
    this.snowfall = new Snowfall()
    this.skiTracks = new SkiTracks((x, z) => this.scene.groundAt(x, z), this.smoke)
    this.snowRoost = new SnowRoost(this.glow, (x, z) => this.scene.groundAt(x, z))
    // In case the vehicles' effects were set up before the world was known.
    if (this.fxWorldMade) this.fxWorldMade.roost = this.snowRoost
    this.scene.scene.add(this.snowfall.root, this.skiTracks.marks.root, this.snowRoost.root)
  }

  setLook(look: Look) {
    this.scene.setLook(look)
    this.view.scorch = look.scorch
    this.scorches.root.visible = look.scorch
    this.applyGrass(look)
    saveLook(look)
  }

  /** The controls' options in force: first person, gyro aim and its sensitivity. */
  get controls(): Controls {
    return { firstPerson: this.input.firstPerson, gyro: this.input.gyroMode, gyroSensitivity: this.input.gyroSensitivity }
  }

  /** Switches the touch controls' options and remembers them for next time. */
  setControls(controls: Controls) {
    this.applyControls(controls)
    saveControls(controls)
  }

  private applyControls(controls: Controls) {
    this.input.firstPerson = controls.firstPerson
    this.savedFirstPerson = controls.firstPerson
    this.input.gyroMode = controls.gyro
    this.input.gyroSensitivity = controls.gyroSensitivity
  }

  private applyGrass(look: Look) {
    this.grass?.setDensity(this.scene.quality.grass === 'full' ? GRASS_FULL : GRASS_LITE)
    this.grass?.setEnabled(look.grass && !winter)
    this.turf?.setDensity(this.scene.quality.grass === 'full' ? TURF_FULL : TURF_LITE, this.scene.quality.treeDetail)
    this.turf?.setEnabled(look.grass && !winter)
    this.forestFloor?.setDensity(this.scene.quality.grass === 'full' ? FLOOR_FULL : FLOOR_LITE)
    this.forestFloor?.setPlants(look.grass && !winter)
    this.gardens?.setReach(this.scene.quality.grass === 'full' ? GARDENS_FULL : GARDENS_LITE)
    this.gardens?.setEnabled(!winter)
    // The fields are not a matter of taste or of quality: wheat hides people, so everyone has the same.
    // A winter world's are stubble through the snow, which hides no one.
    this.crops?.setGrowth(winter ? STUBBLE : WHEAT)
    this.crops?.setDensity(winter ? STUBBLE_DENSITY : WHEAT_DENSITY)
    this.cropLid?.setEnabled(!winter)
  }

  /**
   * Puts the ears where the camera is, last frame's pose, and moving with the vehicle the player is in:
   * on foot they are still, since the camera swings round the player and its motion is not theirs.
   */
  private listen() {
    const camera = this.scene.camera
    const at = camera.position
    const look = camera.getWorldDirection(this.listenForward)
    const moving = this.seat ? this.vehicles.fx(this.seat.vehicle)?.velocity : undefined
    this.sounds.setListener([at.x, at.y, at.z], [look.x, look.y, look.z], moving ? [moving.x, moving.y, moving.z] : [0, 0, 0])
  }

  private readonly listenForward = new Vector3()
  private readonly cameraAt = new Vector3()

  private fxWorldMade: FxWorld | null = null

  /** What vehicles' tyre effects draw into. */
  private get fxWorld(): FxWorld {
    this.fxWorldMade ??= {
      smoke: this.smoke,
      glow: this.glow,
      halo: this.halo,
      blast: this.blast,
      skids: this.skids,
      groundAt: (x, z) => this.scene.groundAt(x, z),
      surfaceAt: (x, z) => this.surfaces?.at(x, z) ?? SURFACE_GRASS,
      waterAt: (x, z) => this.waters?.surfaceAt(x, z, this.waveClock) ?? NO_WATER,
      currentAt: (x, z) => this.waters?.flowAt(x, z) ?? [0, 0],
      waves: this.waves,
      camera: this.scene.camera.position,
      roost: this.snowRoost,
      jetSpray: this.jetSpray,
      heard: { splash: (at, size, speed) => this.sounds.splash(at, size, speed) },
    }
    return this.fxWorldMade
  }

  /** Every building of the tiles attached now. */
  private *attachedBuildings(): Iterable<TiledBuilding> {
    for (const { ref, tile } of this.attached.values()) {
      for (let index = 0; index < tile.buildings.length; index++) yield { ref, index, building: tile.buildings[index]! }
    }
  }

  dispose() {
    this.disposed = true
    this.perf.dispose()
    this.screenshots.dispose()
    this.hud.dispose()
    this.cancelFrame()
    clearTimeout(this.reconnectTimer)
    clearInterval(this.pingTimer)
    window.removeEventListener('pagehide', this.onPageHide)
    this.transport.bye(BYE_LEAVING)
    this.transport.close()
    this.voice.dispose()
    this.input.dispose()
    this.phonePointer?.dispose()
    this.mapTiles.clear()
    this.driver?.dispose()
    this.motor?.dispose()
    this.tiles?.dispose()
    this.crowd.dispose()
    this.troop.dispose()
    this.effects.dispose()
    this.smoke.dispose()
    this.screens.dispose()
    this.jetSpray.dispose()
    this.waterRefine.dispose()
    this.snowfall?.dispose()
    this.rainfall?.dispose()
    this.snowRoost?.dispose()
    this.marshMist?.dispose()
    this.skiTracks?.dispose()
    this.glow.dispose()
    this.blast.dispose()
    this.halo.dispose()
    this.blood.dispose()
    this.skids.dispose()
    this.stains.dispose()
    this.scorches.dispose()
    this.sounds.dispose()
    this.ambience.dispose()
    this.music.dispose()
    this.debris.dispose()
    this.view.dispose()
    this.rocketModels.dispose()
    this.pickupModels.dispose()
    this.people.clear()
    this.trails.dispose()
    this.damageNumbers.dispose()
    this.grass?.dispose()
    this.turf?.dispose()
    this.crops?.dispose()
    this.cropLid?.dispose()
    this.stones?.dispose()
    this.forestFloor?.dispose()
    this.gardens?.dispose()
    this.trajectory.dispose()
    this.mortarArc.dispose()
    this.scene.dispose()
  }
}
