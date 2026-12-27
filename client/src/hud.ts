import type { CalloutView } from './callouts'
import type { ArcView, MarkerView } from './feedback'
import type { ItemSlot } from './sim/items'
import type { ConnectionStatus } from './net/transport'
import type { NoticeView } from './notices'
import type { Blip } from './blips'
import type { BackpackView } from './backpack'
import type { DeliveryView } from './deliveries'
import type { FrontView, Toll } from './front'
import type { FeedEntry, Side } from './scoreboard'
import type { VoiceStatus } from './voice'

/** Everything the HUD draws (`hud/`), assembled by the game once a frame. */
/** The golf swing meter (`sim/golf.ts`): where it stands, if a swing is being made, and the last strike's name while it is shown. */
export interface GolfMeterView {
  reading: { power: number; marker: number; returning: boolean } | null
  call: string | null
}

export interface HudStats {
  status: ConnectionStatus
  rtt: number | null
  players: number
  /** Channel voice: the channel, the microphone, whether it is on, and the voices connected. */
  voice: VoiceStatus
  interpDelayMs: number
  /** Map tiles loaded around the player. */
  tiles: number
  correction: number
  pending: number
  /** What the connection's health monitor makes of the session (`ConnectionHealth.state`): "ok", or what is wrong. */
  link: string
  /** Show the network numbers (ping, players in view, the tally, the sync line); else just the connection. */
  netStats: boolean
  locked: boolean
  /** The player is on a touch screen. */
  touch: boolean
  warning: string | null
  /** A hint for the key that does something right now, or null. */
  prompt: string | null
  /** Set while in a vehicle: the seat's role. A plane's pilot is an aviator; a helicopter's, a pilot. */
  seat: 'driver' | 'tankDriver' | 'stunt' | 'sled' | 'pilot' | 'airPilot' | 'aviator' | 'fighter' | 'walker' | 'titan' | 'hen' | 'tupp' | 'strv' | 'mortar' | 'drone' | 'loiter' | 'captain' | 'periscope' | 'missile' | 'passenger' | 'rider' | 'gunner' | 'roofgunner' | 'coxswain' | 'launcher' | null
  /** A Sentinel's driver: what is left in the air tank, 0..1; a hen's: its wings' stamina; null elsewhere. */
  air: number | null
  /** The driver of a car, a tank, a boat or a snowmobile: the boost left that run spends, 0..1; null elsewhere. */
  boost: number | null
  /**
   * Anyone in a vehicle that burns fuel: what is left in its tank, 0..1, and whether a fuel station
   * is filling it (VEHICLES.md#fuel); null elsewhere.
   */
  fuel: { left: number; filling: boolean } | null
  /** The world's fuel stations, metres, for the map. */
  fuelStations: readonly (readonly [number, number])[]
  /** The world's vehicle dealers, metres, for the map (GAME-MODES.md#vehicle-dealers). */
  dealers?: readonly (readonly [number, number])[]
  /**
   * A helicopter's pilot: where the collective lever is and how fast the rotor turns, each 0..1 of full, the
   * vertical speed, m/s (+ up), and whether the rotor is low (`THRUST_LOW_ROTOR`); null elsewhere.
   */
  rotor: { lever: number; speed: number; climb: number; low: boolean } | null
  /** On foot: stamina left, 0..1, and whether they are winded (running is walking, jumps are low); null elsewhere. */
  stamina: { left: number; winded: boolean } | null
  /** Air left, 0..1, while it is not full (holding the breath under the water, or getting it back); null when full. */
  breath: number | null
  /** Driving, flying or steering something that moves, or on skis: its speed, km/h, for the speedometer; null elsewhere. */
  speed: number | null
  /** Seated in a vehicle: its name, as the HUD labels its health, and that health; null on foot. */
  vehicle: { name: string; hp: number; maxHp: number } | null
  /** A plane's pilot: where the guns point and where the mouse aims, as fractions of the screen; null elsewhere. */
  nose: [number, number] | null
  aim: [number, number] | null
  /** A field mortar's gunner laying it from above: where the mark is, as fractions of the screen; null elsewhere. */
  mark: [number, number] | null
  /**
   * Flying a drone: its battery, 0..1, and the link's strength, 1 at the pilot's side to 0 at the edge of its range;
   * for a loitering drone also which camera is watched (null for an FPV drone's one); null when not flying one.
   */
  drone: { battery: number; signal: number; camera: 'forward' | 'down' | null } | null
  /** Strength 0..1 of the static that follows a drone's feed cutting out. */
  feedLost: number
  /**
   * The local player's body while any of it is hurt, else null: the limbs lost and those still bleeding
   * (`LIMB_*` bits), and what each part has left of its health, 0..1: the head, the torso, and the limbs
   * in `LIMB_*` order.
   */
  limbs: { lost: number; bleeding: number; head: number; torso: number; parts: number[] } | null
  /** Seated with a free seat to move to: R switches to it. */
  canSwitchSeat: boolean
  /** For a gunner: how loaded the gun is, 0 (just fired) to 1 (ready). */
  reload: number
  /** A mortar's gunner: the range dial, metres; 0 elsewhere. */
  range: number
  /** What armour made of the player's latest rounds, or of those that struck their vehicle, newest first. */
  callouts: CalloutView[]
  /** A gun with two kinds of round: which is loaded (Q loads the other); null elsewhere. */
  ammo: 'AP' | 'HE' | null
  /** The seat pilots a machine with two forms, which Y folds into its other one. */
  folds: boolean
  /** The seat throws the vehicle's smoke (X): a tank's gunner, or its driver alone in it. */
  smoke: boolean
  /** In a plane: the heat of the guns in hand, 0..1 (they jam at 1), and whether they have; null elsewhere. */
  heat: number | null
  jammed: boolean
  /** A plane's pilot: bombs left on the rack, or null elsewhere. */
  bombs: number | null
  /** How many the rack holds; four when left out. */
  rack?: number
  /** A hen's driver: eggs left in the clutch, or null elsewhere. */
  eggs: number | null
  /** A plane's pilot: flying too slowly for the wings. */
  stall: boolean
  /** A plane's pilot looking down the bomb sight: bombs left on the rack, and the height over the ground, metres; null otherwise. */
  bombsight: { bombs: number; height: number } | null
  hp: number
  maxHp: number
  /** Dead and waiting to respawn. */
  dead: boolean
  /** Seconds until respawn while dead. */
  respawnIn: number
  /** Seconds until the vehicle you sit in goes up, once its health is gone (`DOOM_TICKS`); null otherwise. */
  doomedIn: number | null
  /**
   * A ghost (SOLDIER.md#ghosts): whole seconds it has left as one, why it may not take shape here (`GHOST_BLOCK_*`)
   * and whether it is taking shape now; null while not one.
   */
  ghost: { left: number; block: number; forming: boolean } | null
  /** Wanted by the police (TRAFFIC.md#emergency-services): the stars, 1 to 5, and whether no police see them now; null when not. */
  wanted: { stars: number; unseen: boolean } | null
  /** Looking down a gun sight: the reticle is drawn in the scene, and the on-screen aim marks are hidden. */
  sight: boolean
  /** Looking down a scope: the crosshair is the scope's own. */
  scoped: boolean
  /** Looking down a scope from a seat, where the whole view is the scope's: its round mask is drawn over the screen. */
  scopeMask: boolean
  /** At a submarine's periscope: its round view and crosshair fill the screen. */
  periscope: boolean
  /** In a submarine: how deep its middle is under the surface, metres; null elsewhere. */
  depth: number | null
  /** At a submarine's periscope or a HIMARS's launcher: its tubes loaded, and whether it is shallow enough or stands still enough to fire; null elsewhere. */
  tubes: { loaded: number; clear: boolean } | null
  /** Aiming a gun over the shoulder: half zoom, tighter spread. */
  aiming: boolean
  /** A gun in hand, on foot or in a passenger seat: show the crosshair. */
  armed: boolean
  /** How far the crosshair's arms stand from its middle: the reach of the gun's real spread, px. */
  crossGap: number
  /** Where on the screen, as fractions of its width and height, something stops a round short of the crosshair, or null. */
  blocked: [number, number] | null
  /** Connected, alive and with their own items to hand (standing, or a car's passenger): the health bar and the hotbar are shown. */
  hands: boolean
  /** The five hotbar slots. */
  hotbar: ItemSlot[]
  /** The slot in hand. */
  selected: number
  /** How far a reload or a bandage has got, 0..1, or 0 when neither is going on. */
  progress: number
  /** The golf swing meter, with a club in hand; null otherwise. */
  golf: GolfMeterView | null
  kills: number
  deaths: number
  /** Recent kills, oldest first. */
  feed: FeedEntry[]
  /** What the world's scenario has said: the objective, recent messages, and a win or a loss. */
  notices: NoticeView
  /** Every player's tally by side, best first; empty unless the scoreboard key is held. */
  board: Side[]
  /** The marker for a hit just landed, or null. */
  hitMarker: MarkerView | null
  /** Strength 0..1 of the red flash for harm just taken. */
  hurt: number
  /** Where recent harm came from, as screen angles. */
  hurtArcs: ArcView[]
  /** The player's place on the map, metres (x east, z south), and where they look, radians. */
  x: number
  z: number
  yaw: number
  /** Half the side of the playable square, metres; 0 before the world has loaded. */
  halfExtent: number
  /** What else the map marks: allies in view, and recent gunfire. */
  blips: Blip[]
  /** In a world with the backpack: the circle it is somewhere inside, and who has it; else null. */
  backpack: BackpackView | null
  /** In a world with deliveries: the board, the player's jobs, and where the job in hand sends them; else null. */
  delivery: DeliveryView | null
  /** In a battle: how it stands; else null (GAME-MODES.md#the-battle). */
  front?: FrontView | null
  /** What the battle has cost each side, and the player's merit; else null. */
  toll?: Toll | null
  /** Friends in view in a battle: where to mark them, as fractions of the screen, and how strongly, 0..1. */
  friends?: readonly { x: number; y: number; alpha: number }[]
  /** The same for the enemy's vehicles that the player's side has in sight. */
  foes?: readonly { x: number; y: number; alpha: number }[]
  /** Live grenades near the player: where each is in view, as fractions of the screen, and else the screen angle it lies at, clockwise from ahead; and how strongly to mark it. */
  grenades?: readonly { at: { x: number; y: number } | null; angle: number; alpha: number }[]
  /** The delivery phone is up, with the mouse free to tap it. */
  phoneUp: boolean
}
