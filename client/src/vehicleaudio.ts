import { audioBus, audioContext } from './audio'
import { SampleBank } from './sfx'
import type { Footing } from '@/sim/groundsound'
import type { Audible } from '@/sim/wasm/sim'
import type { EngineOptions } from '@/sound/engine.worklet'
import { workletReady } from '@/sound/worklet'
import { FOOTFALL, RECIPES, soundOf, type KindSound, type Recipe, type RecipeName } from '@/render/looks'
import { VOICE, HELD } from '@/sim/layout/audible.generated'
export { VOICE, HELD } from '@/sim/layout/audible.generated'

/**
 * Vehicle sound: each engine made firing by firing on the audio thread (`sound/enginesynth.ts`), the
 * crunch of the ground under it (`sound/gritsynth.ts`), noise run through filters for tyres, tracks,
 * blades, scrapes and fire, and one-shots for crashes, landings, footsteps, explosions and gunfire
 * (recorded where `sfx.ts` has a sample). Which vehicles, projectiles and sirens are heard, how fast
 * each engine turns and how loud and how high each layer is are `client_core::audible`'s, run in the
 * WASM (`Audible`), as the Quest runs it: the presenters report what they draw, and `hear` turns what it
 * says into nodes and writes.
 */

export type Vec3 = readonly [number, number, number]
/**
 * The sounds of working a gun (PEOPLE.md#gun-handling): a magazine out and in, a charging handle or bolt
 * pulled back and let go, a shell into a tube, a pump worked, a revolver's cylinder out and shut, and
 * the click of a trigger on an empty gun.
 */
export type GunHandling = 'mag_out' | 'mag_in' | 'rack' | 'release' | 'shell' | 'pump' | 'cylinder_out' | 'cylinder_in' | 'dry'

/** Sounds further than this are not heard, metres, but for the loud ones (`audible::HEARING`). */
const HEARING = 160
/** One-shots still sounding at once, at most. */
const MAX_SHOTS = 14
/** Footsteps further off than this are not heard, metres, and they never take the last few slots. */
const STEP_HEARING = 40
const STEP_SPARE = 5
/** A splash this big or bigger is a heavy one (any vehicle going in, a section of bridge), and one under `SPLASH_SMALL` gives way like a step. */
const SPLASH_BIG = 0.8
const SPLASH_SMALL = 0.35
/** A collision's sound by how hard it was (`crashSize`): a bump, a crunch, and a smash with glass in it. */
const CRASHES = ['crash_bump', 'crash_crunch', 'crash_smash'] as const
/** Rounds striking something further than this are not heard, metres. */
const IMPACT_HEARING = 60
/** A piece landing this big or bigger, metres, crashes; big landings within `COLLAPSE_CELL` metres and `COLLAPSE_EVERY` ms of each other are one. */
const DEBRIS_BIG = 2
const COLLAPSE_CELL = 12
const COLLAPSE_EVERY = 600
/** The held sounds that are sirens (`client_core::audible::flights::Sound`): a vehicle's hi-lo, and an airfield's wail. */
const HELD_SIREN = 3
const HELD_AIR_RAID = 4
/** The tone each starts on, Hz: the hi-lo's low one, and the lowest of the wail. */
const SIREN_LOW = 435
const WAIL_LOW = 190
/** How each is made: its wave, the tone it starts on, Hz, and where the wave's edge is taken off, Hz. */
const SIRENS = { [HELD_SIREN]: { wave: 'square', hz: SIREN_LOW, edge: 1800 }, [HELD_AIR_RAID]: { wave: 'sawtooth', hz: WAIL_LOW, edge: 1300 } } as const
const SPEED_OF_SOUND = 343
/**
 * How far the loud one-shots carry, metres: rifles and machine guns, a small blast, and a cannon or a
 * vehicle blowing up. Beyond `HEARING` they arrive late, dull and mostly echo, which tells a player
 * where a fight is from a kilometre off.
 */
const GUN_REACH = 800
/** How far a gun being worked is heard, metres: a click, close by. */
const HANDLING_REACH = 35
const BLAST_REACH = 1100
const BOOM_REACH = 1600
/** Slots a shot from beyond `HEARING` leaves free for nearer sounds. */
const FAR_SPARE = 6
/**
 * The echo off the land: how long it rings, seconds, and how loud it is against the shot close by and
 * far off, as a ratio of their energies' square roots (the impulse holds unit energy in each ear).
 */
const ECHO_LENGTH = 2.2
const ECHO_NEAR = 0.3
const ECHO_FAR = 0.9
/**
 * The reflections that come back from open ground: seconds after the shot, how strong against the first,
 * and how dull, the low-pass Hz. Tree lines and houses near, a hillside and the far woods later.
 */
const ECHO_SLAPS: readonly { at: number; level: number; hz: number }[] = [
  { at: 0.13, level: 1, hz: 2200 },
  { at: 0.31, level: 0.6, hz: 1500 },
  { at: 0.58, level: 0.45, hz: 950 },
  { at: 1.02, level: 0.3, hz: 600 },
]
/** How loud the low roll after the slaps is, against the first slap. */
const ECHO_ROLL = 0.22
/** Seconds a voice takes to fade out before its nodes stop. */
const FADE = 0.25
/** What is left of a plane's engine with the blip switch in (`audible::CUT_LEVEL`). */
const CUT_LEVEL = 0.05

/** The most records of each one `hear` writes (`MOST_VOICES` and `MOST_HELD` there). */
const MOST_VOICES = 12
const MOST_HELD = 18
const NO_RECORDS = new Float64Array(0)
/** What a record's flags say (`client_core::audible::heard`). */
export const HEARD = { START: 1, STOP: 2, OWN: 4, CUT: 8, CUT_CHANGED: 16, BLIP: 32, DROP: 64, BURNING: 128, CRACKLE: 256 } as const
/** What is known of a vehicle reported (`client_core::audible::flag`). */
export const HEARD_AS = { OWN: 1, POWERED: 2, WHEELED: 4, TOUCHING: 8, SUBMERGED: 16, CUT: 32 } as const
/** How a held record's sound is heard, by its number. */
const HELD_SOUNDS = ['motor', 'whistle', 'bomb'] as const

/** Whether a drop through the air of `fall` m/s is worth a thud, and how loud, 0..1. */
export function landingThud(fall: number): number {
  return fall < 3 ? 0 : Math.min(1, Math.max(0, (fall - 3) / 12)) * 0.8 + 0.2
}

/** 0 bump, 1 crunch, 2 smash: how a crash at `speed` m/s sounds. */
export function crashSize(speed: number): 0 | 1 | 2 {
  return speed < 8 ? 0 : speed < 16 ? 1 : 2
}

const noises = new WeakMap<BaseAudioContext, AudioBuffer>()

/** Two seconds of white noise, made once per context and looped by everything that needs hiss. */
function noiseBuffer(ctx: BaseAudioContext): AudioBuffer {
  let buffer = noises.get(ctx)
  if (!buffer) {
    buffer = ctx.createBuffer(1, ctx.sampleRate * 2, ctx.sampleRate)
    const data = buffer.getChannelData(0)
    for (let i = 0; i < data.length; i++) data[i] = Math.random() * 2 - 1
    noises.set(ctx, buffer)
  }
  return buffer
}

function place(node: PannerNode, at: Vec3) {
  if (node.positionX) {
    node.positionX.value = at[0]
    node.positionY.value = at[1]
    node.positionZ.value = at[2]
  } else {
    node.setPosition(at[0], at[1], at[2])
  }
}

/**
 * How far a continuous sound's target must move before it is written again, as a share of the target
 * last written. Each write is a Web Audio call on the main thread; half a percent is under what is heard
 * of a level or a pitch, and the eased param closes on what was written anyway.
 */
const RETARGET = 0.005

/**
 * An `AudioParam` eased towards a target (`setTargetAtTime`), written only once the target has moved
 * more than `RETARGET` from the one last written, so a target that drifts slowly is still written each
 * time it has gone that far from it. A target of nought after anything else is always written.
 */
export class Eased {
  private last = NaN

  constructor(readonly param: AudioParam) {}

  /** Eases towards `value` from `t`, the context's seconds, with time constant `tau` seconds. */
  to(value: number, t: number, tau: number) {
    if (Math.abs(value - this.last) <= RETARGET * Math.abs(this.last)) return
    this.param.setTargetAtTime(value, t, tau)
    this.last = value
  }

  /** The param was set some other way (a crackle, a blip): the next target is written whatever it is. */
  forget() {
    this.last = NaN
  }
}

/** A panner's place, written only where it changed: a vehicle standing still costs no Web Audio calls. */
class Placed {
  private x = NaN
  private y = NaN
  private z = NaN

  constructor(readonly node: PannerNode) {}

  /** Puts it at `at`, metres. */
  at(at: Vec3) {
    this.xyz(at[0], at[1], at[2])
  }

  /** Puts it at `(x, y, z)`, metres. */
  xyz(x: number, y: number, z: number) {
    if (x === this.x && y === this.y && z === this.z) return
    const node = this.node
    if (node.positionX) {
      if (x !== this.x) node.positionX.value = x
      if (y !== this.y) node.positionY.value = y
      if (z !== this.z) node.positionZ.value = z
    } else {
      node.setPosition(x, y, z)
    }
    this.x = x
    this.y = y
    this.z = z
  }
}

/** The highs air leaves of a sound from `distance` metres off: the cut-off of its low-pass, Hz. */
export function airCut(distance: number): number {
  return Math.max(350, 18000 / (1 + distance / 50))
}

/** How much of a loud shot from `distance` metres off is heard as its echo, against 1 for the shot itself up close. */
export function echoLevel(distance: number): number {
  const share = ECHO_NEAR + (ECHO_FAR - ECHO_NEAR) * (distance / (distance + 250))
  return share * Math.pow(12 / Math.max(12, distance), 0.6)
}

/** The pole of a one-pole low-pass at `hz`, and the gain that keeps white noise through it as loud. */
function onePole(hz: number, rate: number): { pole: number; gain: number } {
  const pole = Math.exp((-2 * Math.PI * hz) / rate)
  return { pole, gain: Math.sqrt((1 + pole) / (1 - pole)) }
}

/**
 * The echo's impulse, as open ground gives it back: silence while the sound travels out, then a few
 * separate dull slaps off tree lines, houses and hills, each later one duller, and under them a low
 * roll that swells and dies. Each ear hears the slaps at slightly different times. Nothing comes back
 * in the first tenth of a second and there is no dense ring, which is what made it sound like a room.
 * Scaled to unit energy in each ear, so the send's gain is how loud the echo is against the shot.
 */
export function echoImpulse(ctx: BaseAudioContext): AudioBuffer {
  const rate = ctx.sampleRate
  const length = Math.floor(rate * ECHO_LENGTH)
  const buffer = ctx.createBuffer(2, length, rate)
  for (let channel = 0; channel < 2; channel++) {
    const data = buffer.getChannelData(channel)
    for (const slap of ECHO_SLAPS) {
      const start = Math.floor((slap.at + (Math.random() - 0.5) * 0.04 * (1 + slap.at)) * rate)
      const { pole, gain } = onePole(slap.hz, rate)
      // Foliage and uneven ground smear a reflection: a quick rise and a fall of some tens of ms.
      const fall = 0.018 + 0.03 * slap.at
      let smooth = 0
      for (let i = 0; i < Math.floor(fall * 5 * rate) && start + i < length; i++) {
        const t = i / rate
        smooth = smooth * pole + (Math.random() * 2 - 1) * (1 - pole)
        const envelope = Math.min(1, t / 0.002) * Math.exp(-t / fall)
        data[start + i] = data[start + i]! + slap.level * gain * smooth * envelope
      }
    }
    // The roll: sound arriving from everywhere farther off, darker as it goes on, in uneven swells.
    const begin = 0.1
    const swell = Math.random() * Math.PI * 2
    let smooth = 0
    for (let i = Math.floor(begin * rate); i < length; i++) {
      const t = i / rate - begin
      const { pole, gain } = onePole(520 / (1 + 1.8 * t), rate)
      smooth = smooth * pole + (Math.random() * 2 - 1) * (1 - pole)
      const envelope = (1 - Math.exp(-t / 0.15)) * Math.exp(-t * 2.4) * (0.65 + 0.35 * Math.sin(t * 9.5 + swell) * Math.sin(t * 3.7))
      const fadeOut = Math.min(1, (ECHO_LENGTH - begin - t) / 0.2)
      data[i] = data[i]! + ECHO_ROLL * gain * smooth * envelope * fadeOut
    }
    let energy = 0
    for (let i = 0; i < length; i++) energy += data[i]! * data[i]!
    const scale = energy > 0 ? 1 / Math.sqrt(energy) : 0
    for (let i = 0; i < length; i++) data[i] = data[i]! * scale
  }
  return buffer
}

/** A loud sound's panner: it falls away more slowly than `makePanner`'s, so a shot is still heard a kilometre off. */
function makeLoudPanner(ctx: BaseAudioContext): PannerNode {
  const panner = ctx.createPanner()
  panner.panningModel = 'equalpower'
  panner.distanceModel = 'inverse'
  panner.refDistance = 12
  panner.rolloffFactor = 1
  panner.maxDistance = 10000
  return panner
}

function makePanner(ctx: BaseAudioContext): PannerNode {
  const panner = ctx.createPanner()
  panner.panningModel = 'equalpower'
  panner.distanceModel = 'inverse'
  panner.refDistance = 8
  panner.rolloffFactor = 1.6
  panner.maxDistance = 250
  return panner
}

/** One vehicle's continuous sound: engine, tyres, ground, damage and fire, all through one panner. */
class Voice {
  readonly panner: PannerNode
  private readonly placed: Placed
  private readonly sources: AudioScheduledSourceNode[] = []
  private readonly fade: GainNode
  /** The engine (`EngineSynth`) and the crunch under it (`GritSynth`), once the worklet has loaded. */
  private engineNode: AudioWorkletNode | null = null
  private gritNode: AudioWorkletNode | null = null
  /** The engine's revs and load, eased, once its worklet is made. */
  private revs: { rpm: Eased; load: Eased } | null = null
  /** The crunch's params (`GritSynth`), eased, once its worklet is made. */
  private grit: { rate: Eased; level: Eased; hz: Eased; ring: Eased; length: Eased } | null = null
  /** The engine's level: the gain its worklet plays into, and that gain eased. */
  private readonly engineLevel: GainNode
  private readonly engine: Eased
  private readonly stutter: GainNode
  private readonly beat: Eased
  private readonly beatLevel: Eased
  private readonly chopFilter: Eased
  private readonly squeal: { filter: Eased; gain: Eased }
  private readonly ground: { filter: Eased; gain: Eased }
  private readonly hiss: Eased
  private readonly grind: Eased
  private readonly fire: GainNode
  /** The fire's level as it dies down, written once a crackle has set it some other way. */
  private readonly fireOut: Eased
  private stopped = false

  constructor(
    private readonly ctx: BaseAudioContext,
    private readonly sound: KindSound,
    master: AudioNode,
    /** Seeds its engine's unevenness, so two of a kind side by side do not sound the same. */
    private readonly seed: number,
    /** It is the listener's own, heard in their seat. */
    readonly own = false,
  ) {
    this.fade = ctx.createGain()
    this.fade.connect(master)
    this.panner = makePanner(ctx)
    this.placed = new Placed(this.panner)
    this.panner.connect(this.fade)

    // Engine: the worklet's engine → level → dropout gain → panner.
    this.stutter = ctx.createGain()
    this.stutter.connect(this.panner)
    this.engineLevel = ctx.createGain()
    this.engineLevel.gain.value = 0
    this.engineLevel.connect(this.stutter)
    this.engine = new Eased(this.engineLevel.gain)

    // Noise: one looping source split into the layers that use it.
    const noise = ctx.createBufferSource()
    noise.buffer = noiseBuffer(ctx)
    noise.loop = true
    this.sources.push(noise)
    const filtered = (type: BiquadFilterType, hz: number, q: number, to: AudioNode) => {
      const filter = ctx.createBiquadFilter()
      filter.type = type
      filter.frequency.value = hz
      filter.Q.value = q
      const gain = ctx.createGain()
      gain.gain.value = 0
      noise.connect(filter)
      filter.connect(gain).connect(to)
      return { filter: new Eased(filter.frequency), gain: new Eased(gain.gain), node: gain }
    }
    this.squeal = filtered('bandpass', 1200, 9, this.panner)
    this.ground = filtered('lowpass', 600, 0.7, this.panner)
    this.hiss = filtered('highpass', 3200, 0.7, this.panner).gain
    this.fire = filtered('highpass', 1800, 0.7, this.panner).node
    this.fireOut = new Eased(this.fire.gain)
    // Blades and tracks: noise chopped by a low-frequency oscillator.
    const chopped = ctx.createGain()
    chopped.gain.value = 0
    const chopFilter = ctx.createBiquadFilter()
    chopFilter.type = sound.chop.type
    chopFilter.frequency.value = sound.chop.hz
    this.chopFilter = new Eased(chopFilter.frequency)
    noise.connect(chopFilter).connect(chopped).connect(this.panner)
    const beat = ctx.createOscillator()
    beat.frequency.value = 10
    this.beat = new Eased(beat.frequency)
    const beatLevel = ctx.createGain()
    beatLevel.gain.value = 0
    this.beatLevel = new Eased(beatLevel.gain)
    beat.connect(beatLevel).connect(chopped.gain)
    this.sources.push(beat)
    // The grind of a scrape or a bad wheel: a rough low tone with some noise on it.
    const grind = ctx.createOscillator()
    grind.type = 'sawtooth'
    grind.frequency.value = 62
    const grindLevel = ctx.createGain()
    grindLevel.gain.value = 0
    this.grind = new Eased(grindLevel.gain)
    const grindTone = ctx.createBiquadFilter()
    grindTone.type = 'bandpass'
    grindTone.frequency.value = 900
    grindTone.Q.value = 2
    grind.connect(grindTone).connect(grindLevel).connect(this.panner)
    this.sources.push(grind)
    noise.connect(grindTone)

    const start = ctx.currentTime
    for (const source of this.sources) source.start(start)
  }

  /** Makes the engine and grit nodes once their worklet has loaded. */
  private worklets() {
    if (this.gritNode || !workletReady(this.ctx)) return
    const { engine } = this.sound
    if (engine.name !== 'none') {
      const options: EngineOptions = { spec: engine.synth, redline: engine.redline, seed: this.seed }
      this.engineNode = new AudioWorkletNode(this.ctx, 'engine', { numberOfInputs: 0, numberOfOutputs: 1, outputChannelCount: [1], processorOptions: options })
      this.engineNode.connect(this.engineLevel)
      const param = (name: string) => new Eased(this.engineNode!.parameters.get(name)!)
      this.revs = { rpm: param('rpm'), load: param('load') }
    }
    this.gritNode = new AudioWorkletNode(this.ctx, 'grit', { numberOfInputs: 0, numberOfOutputs: 1, outputChannelCount: [1], processorOptions: { seed: this.seed + 1 } })
    this.gritNode.connect(this.panner)
    const param = (name: string) => new Eased(this.gritNode!.parameters.get(name)!)
    this.grit = { rate: param('rate'), level: param('level'), hz: param('hz'), ring: param('ring'), length: param('length') }
  }

  /**
   * Sounds as the voice record at `o` in `r` says (`client_core::audible`'s `Voice`): eases each layer
   * towards it, and plays the blip switch's cut and blips, a hurt engine's dropouts and a fire's
   * crackles it drew as envelopes of their own.
   */
  apply(r: Float64Array, o: number) {
    if (this.stopped) return
    this.worklets()
    this.placed.xyz(r[o + 3]!, r[o + 4]!, r[o + 5]!)
    const t = this.ctx.currentTime
    const flags = r[o + 2]!
    if (this.revs) {
      this.revs.rpm.to(r[o + 6]!, t, 0.03)
      this.revs.load.to(r[o + 7]!, t, 0.04)
    }
    if (this.grit) {
      this.grit.rate.to(r[o + 17]!, t, 0.08)
      this.grit.level.to(r[o + 18]!, t, 0.08)
      this.grit.hz.to(r[o + 19]!, t, 0.08)
      this.grit.ring.to(r[o + 20]!, t, 0.08)
      this.grit.length.to(r[o + 21]!, t, 0.08)
    }
    this.engine.to(r[o + 8]!, t, 0.08)
    this.beat.to(r[o + 10]!, t, 0.1)
    this.beatLevel.to(r[o + 11]! * 0.5, t, 0.1)
    this.chopFilter.to(this.sound.chop.hz * r[o + 12]!, t, 0.2)
    this.squeal.gain.to(r[o + 13]! * 0.35, t, 0.04)
    this.squeal.filter.to(r[o + 14]!, t, 0.05)
    // Across the edge of one ground and the next, the roll crossfades rather than jumps.
    this.ground.gain.to(r[o + 15]! * 0.25, t, 0.1)
    this.ground.filter.to(r[o + 16]!, t, 0.1)
    this.hiss.to(r[o + 22]!, t, 0.2)
    this.grind.to(r[o + 23]!, t, 0.03)
    if (flags & HEARD.CUT_CHANGED) {
      // The blip switch: the engine cuts out at once and catches again as quickly.
      const cut = (flags & HEARD.CUT) !== 0
      this.stutter.gain.cancelScheduledValues(t)
      this.stutter.gain.setTargetAtTime(cut ? CUT_LEVEL : 1, t, cut ? 0.01 : 0.03)
    } else if (flags & HEARD.BLIP) {
      // Held in, it still fires a cylinder or two now and then: the rotary's "brrp".
      this.stutter.gain.cancelScheduledValues(t)
      this.stutter.gain.setValueAtTime(0.75, t)
      this.stutter.gain.setTargetAtTime(CUT_LEVEL, t + 0.05, 0.012)
    } else if (flags & HEARD.DROP) {
      this.stutter.gain.cancelScheduledValues(t)
      this.stutter.gain.setValueAtTime(0.1, t)
      this.stutter.gain.linearRampToValueAtTime(1, t + 0.15)
    }
    if (flags & HEARD.BURNING) {
      // A rumble with crackles on it.
      if (flags & HEARD.CRACKLE) {
        this.fire.gain.cancelScheduledValues(t)
        this.fire.gain.setValueAtTime(r[o + 25]!, t)
        this.fire.gain.setTargetAtTime(0.03, t, 0.025)
        this.fireOut.forget()
      }
    } else {
      this.fireOut.to(0, t, 0.1)
    }
  }

  /** Fades out and stops every node. */
  stop() {
    if (this.stopped) return
    this.stopped = true
    const t = this.ctx.currentTime
    this.fade.gain.setTargetAtTime(0, t, FADE / 5)
    for (const source of this.sources) source.stop(t + FADE)
    // The worklets end themselves once told to, after the fade.
    const end = [this.engineNode, this.gritNode]
    setTimeout(() => end.forEach((node) => node?.port.postMessage('stop')), FADE * 1000)
  }
}

/** One projectile's sound in flight: noise through a band-pass, louder and higher as it closes on the listener. */
class FlightVoice {
  private readonly source: AudioBufferSourceNode
  private readonly filter: Eased
  private readonly gain: GainNode
  private readonly level: Eased
  private readonly placed: Placed
  private stopped = false

  constructor(
    ctx: BaseAudioContext,
    master: AudioNode,
    sound: (typeof HELD_SOUNDS)[number],
  ) {
    this.source = ctx.createBufferSource()
    this.source.buffer = noiseBuffer(ctx)
    this.source.loop = true
    const filter = ctx.createBiquadFilter()
    filter.type = 'bandpass'
    filter.Q.value = sound === 'motor' ? 0.8 : 6
    this.filter = new Eased(filter.frequency)
    this.gain = ctx.createGain()
    this.gain.gain.value = 0
    this.level = new Eased(this.gain.gain)
    const panner = makePanner(ctx)
    this.placed = new Placed(panner)
    this.source.connect(filter).connect(this.gain).connect(panner).connect(master)
    this.source.start(ctx.currentTime, Math.random())
  }

  /** Sounds at `(x, y, z)`, metres, at `hz` and `level`, as its held record says. */
  apply(t: number, x: number, y: number, z: number, hz: number, level: number) {
    if (this.stopped) return
    this.placed.xyz(x, y, z)
    this.filter.to(hz, t, 0.03)
    this.level.to(level, t, 0.05)
  }

  stop(t: number) {
    if (this.stopped) return
    this.stopped = true
    this.gain.gain.setTargetAtTime(0, t, 0.04)
    this.source.stop(t + 0.3)
  }
}

/**
 * One siren: a vehicle's, a two-tone European hi-lo, a square wave with its edge taken off, or an airfield's wail, a
 * saw; through a panner where it is, so it is heard from there and a vehicle's rises and falls as it passes.
 */
class SirenVoice {
  private readonly source: OscillatorNode
  private readonly tone: Eased
  private readonly gain: GainNode
  private readonly level: Eased
  private readonly placed: Placed
  private stopped = false

  constructor(ctx: BaseAudioContext, master: AudioNode, sound: keyof typeof SIRENS) {
    const { wave, hz, edge } = SIRENS[sound]
    this.source = ctx.createOscillator()
    this.source.type = wave
    this.source.frequency.value = hz
    this.tone = new Eased(this.source.frequency)
    const filter = ctx.createBiquadFilter()
    filter.type = 'lowpass'
    filter.frequency.value = edge
    this.gain = ctx.createGain()
    this.gain.gain.value = 0
    this.level = new Eased(this.gain.gain)
    const panner = makePanner(ctx)
    this.placed = new Placed(panner)
    this.source.connect(filter).connect(this.gain).connect(panner).connect(master)
    this.source.start(ctx.currentTime)
  }

  /** Sounds at `(x, y, z)`, metres, at `hz` and `level`, as its held record says. */
  apply(t: number, x: number, y: number, z: number, hz: number, level: number) {
    if (this.stopped) return
    this.placed.xyz(x, y, z)
    this.tone.to(hz, t, 0.01)
    this.level.to(level, t, 0.05)
  }

  stop(t: number) {
    if (this.stopped) return
    this.stopped = true
    this.gain.gain.setTargetAtTime(0, t, 0.04)
    this.source.stop(t + 0.3)
  }
}

/**
 * All the vehicle sounds of a game: a voice per vehicle that is near and running (the nearest few),
 * plus one-shots. Every call is harmless without a Web Audio context.
 */
export class VehicleSounds {
  private ctx: BaseAudioContext | null = null
  /** The world's sounds, dulled with the bus in a cabin or under water, and the listener's own (`dry`), never dulled. */
  private master: GainNode | null = null
  private dry: GainNode | null = null
  /** The echo off the land that loud one-shots send to. */
  private echo: ConvolverNode | null = null
  /** The hiss of skis on snow, once somebody here has skied. */
  private skiHiss: { filter: BiquadFilterNode; gain: GainNode } | null = null
  private bank: SampleBank | null = null
  /** Each vehicle's voice, each projectile's in flight and each siren, as `hear` was told to make them. */
  private readonly voices = new Map<number, Voice>()
  private readonly flights = new Map<number, FlightVoice>()
  private readonly sirens = new Map<number, SirenVoice>()
  /** What decides what is heard: the WASM's `Audible`, with the module's memory its records are read from, once attached. */
  private wasm: { audible: Audible; memory: WebAssembly.Memory; voices: Float64Array; held: Float64Array } | null = null
  /** How many records the last `hear` wrote, for tests to read them by (`records`). */
  private heard = { voices: 0, held: 0 }
  /** Until when a big landing near each spot (`COLLAPSE_CELL`) is merged into the last one, ms. */
  private readonly collapses = new Map<string, number>()
  private readonly shots: number[] = []
  private listener: Vec3 = [0, 0, 0]
  /** How the listener moves, m/s, for the Doppler shift: their seat's vehicle's velocity, or none on foot. */
  private listenerVelocity: Vec3 = [0, 0, 0]
  /** The listener last written to, and where it was put and which way it was turned, so a still camera writes nothing. */
  private ears: AudioListener | null = null
  private readonly heardAt: [number, number, number] = [NaN, NaN, NaN]
  private readonly heardFacing: [number, number, number] = [NaN, NaN, NaN]

  /** `context` replaces the shared one, for tests. */
  constructor(private readonly provided?: BaseAudioContext) {}

  /** Number of projectiles currently heard in flight. */
  get flightCount() {
    return this.flights.size
  }

  /** Number of sirens currently heard. */
  get sirenCount() {
    return this.sirens.size
  }

  /** Number of vehicles currently sounding. */
  get voiceCount() {
    return this.voices.size
  }

  private ready(): BaseAudioContext | null {
    if (this.ctx) return this.ctx
    const ctx = this.provided ?? audioContext()
    if (!ctx) return null
    const bus = audioBus(ctx)
    this.master = ctx.createGain()
    this.master.gain.value = 0.7
    this.master.connect(bus.world)
    this.dry = ctx.createGain()
    this.dry.gain.value = 0.7
    this.dry.connect(bus.dry)
    this.echo = ctx.createConvolver()
    this.echo.normalize = false
    this.echo.buffer = echoImpulse(ctx)
    this.echo.connect(this.master)
    this.ctx = ctx
    this.bank = new SampleBank(ctx)
    this.bank.load()
    this.setListener(this.listener, [0, 0, -1], this.listenerVelocity)
    return ctx
  }

  /**
   * Where the camera is, which way it looks and how the listener moves, m/s, for the Doppler shift: what
   * carries them (their seat's vehicle), never how the camera swings round them, or every sound would
   * rise and fall as the view turns.
   */
  setListener(position: Vec3, forward: Vec3, velocity: Vec3 = [0, 0, 0]) {
    // An AudioParam throws on a value that is not finite, which would stop the frame: a camera that lost
    // its place for a frame keeps the ears where they were.
    for (let i = 0; i < 3; i++) if (!Number.isFinite(position[i]!) || !Number.isFinite(forward[i]!)) return
    this.listener = position
    this.listenerVelocity = velocity.every(Number.isFinite) ? velocity : [0, 0, 0]
    // The listener is shared with voice chat, so it must move even before any vehicle has sounded.
    const l = (this.ctx ?? this.provided ?? audioContext())?.listener
    if (!l) return
    const at = this.heardAt
    const facing = this.heardFacing
    if (l !== this.ears) {
      // A listener not written to yet: everything is written, the up vector once and for all.
      this.ears = l
      at.fill(NaN)
      facing.fill(NaN)
      if (l.upX) {
        l.upX.value = 0
        l.upY.value = 1
        l.upZ.value = 0
      }
    }
    if (l.positionX) {
      // Only what changed is written: each is a Web Audio call.
      if (position[0] !== at[0]) l.positionX.value = position[0]
      if (position[1] !== at[1]) l.positionY.value = position[1]
      if (position[2] !== at[2]) l.positionZ.value = position[2]
      if (forward[0] !== facing[0]) l.forwardX.value = forward[0]
      if (forward[1] !== facing[1]) l.forwardY.value = forward[1]
      if (forward[2] !== facing[2]) l.forwardZ.value = forward[2]
    } else {
      if (position[0] !== at[0] || position[1] !== at[1] || position[2] !== at[2]) l.setPosition(position[0], position[1], position[2])
      if (forward[0] !== facing[0] || forward[1] !== facing[1] || forward[2] !== facing[2]) l.setOrientation(forward[0], forward[1], forward[2], 0, 1, 0)
    }
    at[0] = position[0]
    at[1] = position[1]
    at[2] = position[2]
    facing[0] = forward[0]
    facing[1] = forward[1]
    facing[2] = forward[2]
  }

  /** Metres from the listener. */
  private distanceTo(at: Vec3) {
    return Math.hypot(at[0] - this.listener[0], at[1] - this.listener[1], at[2] - this.listener[2])
  }

  /** Hears with `audible`, its records read from the module's `memory`. Until then nothing is heard of the vehicles or of what flies. */
  attach(audible: Audible, memory: WebAssembly.Memory) {
    this.wasm?.audible.free()
    this.wasm = { audible, memory, voices: new Float64Array(memory.buffer, audible.outPtr(), VOICE * MOST_VOICES), held: new Float64Array(memory.buffer, audible.heldPtr(), HELD * MOST_HELD) }
  }

  /** What decides what is heard: null until it is attached. */
  private hearing(): Audible | null {
    return this.wasm?.audible ?? null
  }

  /**
   * Reports vehicle `id` of `kind` for this frame, as its tracker measured it (`VehicleFx`): drawn at
   * `(x, y, z)`, going `(vx, vy, vz)` m/s smoothed, `speed` along its nose, `accel`, `climb`, `yawRate`;
   * its driver's `throttle`, its tyres' `slip`, `hp` of `maxHp`, its wheels' wear packed a byte each
   * (front left lowest, 0 all whole), what is known of it (`HEARD_AS`), its nozzles (`jets`), a
   * helicopter's `rotor` (NaN for none), what it rolls on (`GROUND_INDEX`) and its hull's `clearance`
   * over the ground, metres.
   */
  vehicle(id: number, kind: number, x: number, y: number, z: number, vx: number, vy: number, vz: number, speed: number, accel: number, climb: number, yawRate: number, throttle: number, slip: number, hp: number, maxHp: number, wheels: number, flags: number, jets: number, rotor: number, ground: number, clearance: number) {
    this.hearing()?.vehicle(id, kind, x, y, z, vx, vy, vz, speed, accel, climb, yawRate, throttle, slip, hp, maxHp, wheels, flags, jets, rotor, ground, clearance)
  }

  /** Projectile `id` of `kind` (`PROJECTILE_*`) is at `(x, y, z)` going `(vx, vy, vz)` m/s this frame. */
  projectile(id: number, kind: number, x: number, y: number, z: number, vx: number, vy: number, vz: number) {
    this.hearing()?.projectile(id, kind, x, y, z, vx, vy, vz)
  }

  /** Bombers are on their way to place `n` of the battle this frame, whose siren is up on the flagpole that stands at `(x, y, z)`, metres. */
  airRaid(n: number, x: number, y: number, z: number) {
    this.hearing()?.airRaid(n, x, y, z)
  }

  /** Vehicle `id`, reported this frame, has its siren on. */
  siren(id: number) {
    this.hearing()?.siren(id)
  }

  /** Vehicle `id` is scraping something: a grind plays for the next fraction of a second. */
  scrape(id: number) {
    this.hearing()?.scrape(id)
  }

  /** The records the last `hear` wrote, and how many of each. */
  records(): { voices: Float64Array; held: Float64Array; voiceCount: number; heldCount: number } {
    const { voices: voiceCount, held: heldCount } = this.heard
    const wasm = this.wasm
    if (!wasm) return { voices: NO_RECORDS, held: NO_RECORDS, voiceCount: 0, heldCount: 0 }
    // Made again once the module's memory has grown, which leaves the old views empty.
    if (wasm.voices.buffer !== wasm.memory.buffer) {
      wasm.voices = new Float64Array(wasm.memory.buffer, wasm.audible.outPtr(), VOICE * MOST_VOICES)
      wasm.held = new Float64Array(wasm.memory.buffer, wasm.audible.heldPtr(), HELD * MOST_HELD)
    }
    return { voices: wasm.voices, held: wasm.held, voiceCount, heldCount }
  }

  /**
   * Hears what was reported since the last `hear`, `dt` seconds on: starts, tunes and stops each
   * vehicle's voice, each projectile's in flight and each siren as `client_core::audible` says.
   */
  hear(dt: number) {
    const hearing = this.hearing()
    if (!hearing) return
    const l = this.listener
    const v = this.listenerVelocity
    const voiceCount = hearing.hear(l[0], l[1], l[2], v[0], v[1], v[2], dt)
    const heldCount = hearing.held()
    this.heard.voices = voiceCount
    this.heard.held = heldCount
    if (voiceCount === 0 && heldCount === 0) return
    const ctx = this.ready()
    const master = this.master
    const dry = this.dry
    if (!ctx || !master || !dry) return
    const { voices: r, held: h } = this.records()
    for (let i = 0; i < voiceCount; i++) {
      const o = i * VOICE
      const id = r[o]!
      const flags = r[o + 2]!
      let voice = this.voices.get(id)
      if (flags & HEARD.STOP) {
        voice?.stop()
        this.voices.delete(id)
        continue
      }
      // The listener's own vehicle is heard in their seat, past the cabin's muffle; one they get into or out of is made again.
      if (voice && flags & HEARD.START) {
        voice.stop()
        voice = undefined
      }
      if (!voice) {
        const own = (flags & HEARD.OWN) !== 0
        voice = new Voice(ctx, soundOf(r[o + 1]!), own ? dry : master, id, own)
        this.voices.set(id, voice)
      }
      voice.apply(r, o)
    }
    const t = ctx.currentTime
    for (let i = 0; i < heldCount; i++) {
      const o = i * HELD
      const id = h[o]!
      const sound = h[o + 1]!
      const flags = h[o + 2]!
      const siren = sound === HELD_SIREN || sound === HELD_AIR_RAID
      const voices: Map<number, FlightVoice | SirenVoice> = siren ? this.sirens : this.flights
      let voice = voices.get(id)
      if (flags & HEARD.STOP) {
        voice?.stop(t)
        voices.delete(id)
        continue
      }
      if (!voice) {
        voice = siren ? new SirenVoice(ctx, master, sound) : new FlightVoice(ctx, master, HELD_SOUNDS[sound]!)
        voices.set(id, voice)
      }
      voice.apply(t, h[o + 3]!, h[o + 4]!, h[o + 5]!, h[o + 6]!, h[o + 7]!)
    }
  }

  /** Vehicle `id` is gone. */
  drop(id: number) {
    this.voices.get(id)?.stop()
    this.voices.delete(id)
    this.hearing()?.forget(id)
  }

  // One-shots.

  /**
   * Plays a one-shot at `at` (null: in the listener's head), if a slot is free; `spare` slots are kept
   * back from it, for the sounds that matter more. It arrives late at the speed of sound, and dulled:
   * air takes the highs first. A loud one (`reach` past `HEARING`) falls away more slowly, carries to
   * `reach` metres and is heard partly as its echo off the land, more so the farther it is.
   */
  private emit(at: Vec3 | null, life: number, build: (ctx: BaseAudioContext, out: AudioNode, t: number) => void, spare = 0, reach = HEARING) {
    const ctx = this.ready()
    if (!ctx || !this.master || !this.dry) return
    const now = ctx.currentTime
    for (let i = this.shots.length - 1; i >= 0; i--) if (this.shots[i]! < now) this.shots.splice(i, 1)
    if (!at) {
      if (this.shots.length >= MAX_SHOTS - spare) return
      this.shots.push(now + life)
      build(ctx, this.dry, now + 0.01)
      return
    }
    const distance = this.distanceTo(at)
    if (distance > reach) return
    if (this.shots.length >= MAX_SHOTS - Math.max(spare, distance > HEARING ? FAR_SPARE : 0)) return
    const loud = reach > HEARING
    const panner = loud ? makeLoudPanner(ctx) : makePanner(ctx)
    place(panner, at)
    panner.connect(this.master)
    const air = ctx.createBiquadFilter()
    air.type = 'lowpass'
    air.frequency.value = airCut(distance)
    air.connect(panner)
    if (loud && this.echo) {
      const send = ctx.createGain()
      send.gain.value = echoLevel(distance)
      air.connect(send).connect(this.echo)
    }
    const late = distance / SPEED_OF_SOUND
    this.shots.push(now + late + life)
    build(ctx, air, now + 0.01 + late)
  }

  /** A burst of filtered noise that sweeps from `from` to `to` Hz and dies away over `length` s. */
  private static burst(ctx: BaseAudioContext, out: AudioNode, t: number, type: BiquadFilterType, from: number, to: number, length: number, level: number, delay = 0) {
    const source = ctx.createBufferSource()
    source.buffer = noiseBuffer(ctx)
    const filter = ctx.createBiquadFilter()
    filter.type = type
    filter.frequency.setValueAtTime(from, t + delay)
    filter.frequency.exponentialRampToValueAtTime(Math.max(20, to), t + delay + length)
    const gain = ctx.createGain()
    gain.gain.setValueAtTime(0.0001, t + delay)
    gain.gain.linearRampToValueAtTime(level, t + delay + 0.004)
    gain.gain.exponentialRampToValueAtTime(0.0001, t + delay + length)
    source.connect(filter).connect(gain).connect(out)
    source.start(t + delay, Math.random())
    source.stop(t + delay + length + 0.05)
  }

  /** A tone that glides from `from` to `to` Hz and dies away over `length` s. */
  private static ping(ctx: BaseAudioContext, out: AudioNode, t: number, type: OscillatorType, from: number, to: number, length: number, level: number, delay = 0) {
    const osc = ctx.createOscillator()
    osc.type = type
    osc.frequency.setValueAtTime(from, t + delay)
    osc.frequency.exponentialRampToValueAtTime(Math.max(20, to), t + delay + length)
    const gain = ctx.createGain()
    gain.gain.setValueAtTime(0.0001, t + delay)
    gain.gain.linearRampToValueAtTime(level, t + delay + 0.004)
    gain.gain.exponentialRampToValueAtTime(0.0001, t + delay + length)
    osc.connect(gain).connect(out)
    osc.start(t + delay)
    osc.stop(t + delay + length + 0.05)
  }

  /** A number drawn evenly between the two ends of `range`, or its one number where both are the same. */
  private static draw([least, most]: readonly [number, number]) {
    return most > least ? least + Math.random() * (most - least) : least
  }

  /** The layers of `recipe` (`looks::sounds`) into `out` from `t`, each at `level` of its loudest, what it draws at chance drawn afresh. */
  private static recipe(ctx: BaseAudioContext, out: AudioNode, t: number, recipe: Recipe, level = 1) {
    for (const layer of recipe.layers) {
      for (let n = 0; n < layer.count; n++) {
        const from = VehicleSounds.draw(layer.from)
        const length = VehicleSounds.draw(layer.length)
        const gain = VehicleSounds.draw(layer.level) * level
        const delay = VehicleSounds.draw(layer.delay) + n * layer.every
        if (layer.burst) VehicleSounds.burst(ctx, out, t, layer.burst, from, layer.to, length, gain, delay)
        else VehicleSounds.ping(ctx, out, t, layer.ping!, from, layer.to, length, gain, delay)
      }
    }
  }

  /** Plays the sound made without a recording called `name` at `at` (null: in the listener's head), at `level` of its loudest, as `emit` places it. */
  private sound(name: RecipeName, at: Vec3 | null, level = 1, spare = 0, reach = HEARING) {
    const recipe = RECIPES[name]
    this.emit(at, recipe.seconds, (ctx, out, t) => VehicleSounds.recipe(ctx, out, t, recipe, level), spare, reach)
  }

  /**
   * Plays a recording of `name` at `at` (null: in the listener's head), if one has loaded, as `emit` places
   * it. Returns false when there is none, so the caller can play its synthesised sound instead.
   */
  private play(name: string, at: Vec3 | null, level = 1, rate = 1, spare = 0, reach = HEARING): boolean {
    const buffer = this.ready() && this.bank ? this.bank.pick(name) : null
    if (!buffer) return false
    // Slots are for sounds that matter in the mix; a long tail is not one.
    this.emit(at, Math.min(buffer.duration, 0.8), (ctx, out, t) => VehicleSounds.sample(ctx, out, t, buffer, level, rate), spare, reach)
    return true
  }

  private static sample(ctx: BaseAudioContext, out: AudioNode, t: number, buffer: AudioBuffer, level: number, rate: number, delay = 0) {
    const source = ctx.createBufferSource()
    source.buffer = buffer
    source.playbackRate.value = rate * (0.95 + Math.random() * 0.1)
    const gain = ctx.createGain()
    gain.gain.value = level
    source.connect(gain).connect(out)
    source.start(t + delay)
  }

  /**
   * Something launched from `at`: a rocket's motor lighting with a rush (`rocket`), a bomb let go from
   * its rack with a clunk (`bomb`), or a grenade's pin and the swish of the throw (`grenade`).
   */
  launch(at: Vec3, what: 'rocket' | 'bomb' | 'grenade') {
    this.sound(`launch_${what}`, at)
  }

  /**
   * Something going into the water at `at`: a round's plop, a body's splash, a vehicle's or a falling
   * section's heavy one. `size` is the splash's (`render/splash.ts`), metres, and `speed` how hard it went in, m/s.
   */
  splash(at: Vec3, size: number, speed: number) {
    if (this.distanceTo(at) > HEARING) return
    const big = size >= SPLASH_BIG
    const level = big ? 1 : Math.min(1, 0.55 + size * 0.5 + speed * 0.03)
    // Bigger is deeper.
    const rate = big ? Math.max(0.6, 1.05 - size * 0.08) : Math.max(0.8, 1.25 - size * 0.4)
    const spare = size < SPLASH_SMALL ? STEP_SPARE : 0
    if (this.play(big ? 'splash_big' : 'splash_small', at, level, rate, spare)) return
    this.emit(
      at,
      big ? 1.2 : 0.5,
      (ctx, out, t) => {
        VehicleSounds.ping(ctx, out, t, 'sine', big ? 120 : 380, big ? 45 : 160, big ? 0.3 : 0.08, level * 0.6)
        VehicleSounds.burst(ctx, out, t, 'bandpass', big ? 900 : 1600, big ? 300 : 700, big ? 0.9 : 0.25, level * 0.7, 0.01)
        if (big) VehicleSounds.burst(ctx, out, t, 'highpass', 3000, 2000, 1.1, level * 0.25, 0.15)
      },
      spare,
    )
  }

  /** A round passing close by the listener at `at`: the snap of something going faster than sound. */
  crack(at: Vec3) {
    this.sound('crack', at, 1, STEP_SPARE)
  }

  /** A round striking `what` at `at`: a thud of earth, a knock of wood, a crack off stone or brick. */
  impact(at: Vec3, what: 'dirt' | 'wood' | 'stone') {
    if (this.distanceTo(at) > IMPACT_HEARING) return
    if (this.play(`hit_${what}`, at, 0.5, 1, STEP_SPARE)) return
    this.emit(
      at,
      0.2,
      (ctx, out, t) => {
        if (what === 'dirt') VehicleSounds.burst(ctx, out, t, 'lowpass', 900, 200, 0.08, 0.35)
        else if (what === 'wood') VehicleSounds.ping(ctx, out, t, 'triangle', 420, 260, 0.06, 0.25)
        else {
          VehicleSounds.burst(ctx, out, t, 'bandpass', 2800, 1600, 0.05, 0.35)
          VehicleSounds.ping(ctx, out, t, 'triangle', 1900, 1400, 0.04, 0.08)
        }
      },
      STEP_SPARE,
    )
  }

  /** Window glass breaking at `at`, `panes` of it at once. */
  glass(at: Vec3, panes = 1) {
    const level = Math.min(1, 0.45 + 0.12 * panes)
    if (this.play('glass', at, level)) return
    this.emit(at, 0.8, (ctx, out, t) => {
      VehicleSounds.burst(ctx, out, t, 'highpass', 5000, 3500, 0.35, level * 0.5)
      for (let i = 0; i < 4 + Math.min(panes, 6); i++) VehicleSounds.ping(ctx, out, t, 'sine', 2600 + Math.random() * 4500, 2200, 0.08, 0.07 * level, Math.random() * 0.35)
    })
  }

  /**
   * A piece of a building, a bridge or a vehicle landing at `at`, `size` metres across: a clatter of
   * stone for a small one, a crash and a rumble for a section of wall. A building coming down is a few
   * crashes in one rumble, not one for each piece: big landings close together in time and place merge.
   */
  debris(at: Vec3, size: number, now = performance.now()) {
    if (this.distanceTo(at) > HEARING) return
    const big = size >= DEBRIS_BIG
    if (big) {
      const key = `${Math.round(at[0] / COLLAPSE_CELL)},${Math.round(at[2] / COLLAPSE_CELL)}`
      if ((this.collapses.get(key) ?? 0) > now) return
      this.collapses.set(key, now + COLLAPSE_EVERY)
      if (this.collapses.size > 64) for (const [k, until] of this.collapses) if (until < now) this.collapses.delete(k)
    }
    const level = Math.min(1, 0.3 + size * 0.12)
    if (this.play(big ? 'collapse' : 'debris', at, level, big ? 0.9 : 1, big ? 0 : STEP_SPARE)) {
      if (big) this.thud(at, 10 + size * 2)
      return
    }
    this.emit(
      at,
      big ? 1.4 : 0.4,
      (ctx, out, t) => {
        VehicleSounds.burst(ctx, out, t, 'lowpass', big ? 1400 : 2200, big ? 90 : 300, big ? 1.2 : 0.25, level)
        VehicleSounds.ping(ctx, out, t, 'sine', big ? 70 : 140, big ? 30 : 60, big ? 0.6 : 0.12, level * 0.7)
        for (let i = 0; i < (big ? 6 : 2); i++) VehicleSounds.burst(ctx, out, t, 'bandpass', 1800 + Math.random() * 1500, 900, 0.04, level * 0.3, Math.random() * (big ? 0.8 : 0.15))
      },
      big ? 0 : STEP_SPARE,
    )
  }

  /** A rifle (`kind` 'rifle'), revolver, sniper rifle or shotgun fired from `at`. The shotgun has no sample yet, so it is always synthesised. */
  gunshot(at: Vec3, kind: 'rifle' | 'revolver' | 'sniper' | 'shotgun') {
    if (kind !== 'shotgun' && this.play(kind, at, kind === 'sniper' ? 1 : 0.85, 1, 0, GUN_REACH)) return
    this.emit(
      at,
      0.6,
      (ctx, out, t) => {
        if (kind === 'shotgun') return VehicleSounds.recipe(ctx, out, t, RECIPES.shotgun)
        VehicleSounds.burst(ctx, out, t, 'lowpass', kind === 'sniper' ? 4500 : 3200, 300, kind === 'sniper' ? 0.3 : 0.14, 0.7)
        VehicleSounds.ping(ctx, out, t, 'sine', kind === 'revolver' ? 200 : 140, 50, 0.08, 0.5)
      },
      0,
      GUN_REACH,
    )
  }

  /**
   * A gun being worked at `at` (null: the listener's own, in their head): the dry clicks and clacks of
   * metal on metal and polymer, quiet and short (`GunHandling`).
   */
  handling(at: Vec3 | null, kind: GunHandling) {
    if (this.play(`gun_${kind}`, at, 0.7, 1, 2, HANDLING_REACH)) return
    this.sound(`gun_${kind}`, at, 1, 2, HANDLING_REACH)
  }

  /** A blast at `at`: 'big' for a wreck or bomb, 'small' for a grenade, rocket or round. */
  blast(at: Vec3, size: 'small' | 'big') {
    if (size === 'big') return this.explosion(at)
    if (this.play('blast', at, 0.9, 1, 0, BLAST_REACH)) return
    this.emit(
      at,
      1,
      (ctx, out, t) => {
        VehicleSounds.burst(ctx, out, t, 'lowpass', 1800, 100, 0.7, 0.8)
        VehicleSounds.ping(ctx, out, t, 'sine', 90, 35, 0.4, 0.8)
      },
      0,
      BLAST_REACH,
    )
  }

  /** A collision at `at` that took `speed` m/s out of the vehicle: a bump, a crunch or a smash with glass. */
  crash(at: Vec3, speed: number) {
    this.sound(CRASHES[crashSize(speed)]!, at)
  }

  /** A vehicle striking a tree: a dull wooden whump, a shiver of leaves, louder for a harder blow. */
  treeHit(at: Vec3, size: number) {
    this.sound('tree_hit', at, Math.min(1, 0.3 + size / 25))
  }

  /** A tree of `size` metres splitting at its foot. */
  treeCrack(at: Vec3, size: number) {
    this.sound('tree_crack', at, Math.min(1, 0.4 + size / 25))
  }

  /** A felled tree of `size` metres hitting the ground: a heavy thump and a rustle of leaves. */
  treeThud(at: Vec3, size: number) {
    this.sound('tree_thud', at, Math.min(1, 0.4 + size / 25))
  }

  /** A hard landing after a drop of `fall` m/s. */
  thud(at: Vec3, fall: number) {
    const level = landingThud(fall)
    if (level > 0) this.sound('thud', at, level)
  }

  /** A Titan's foot coming down. */
  titanStep(at: Vec3) {
    this.sound('titan_step', at, 1, 0, FOOTFALL.heard)
  }

  /** A vehicle blowing up. */
  explosion(at: Vec3) {
    if (this.play('boom', at, 1, 1, 0, BOOM_REACH)) return
    this.emit(
      at,
      2,
      (ctx, out, t) => {
        VehicleSounds.burst(ctx, out, t, 'lowpass', 2200, 80, 1.6, 1)
        VehicleSounds.ping(ctx, out, t, 'sine', 80, 28, 0.9, 1)
        VehicleSounds.burst(ctx, out, t, 'bandpass', 900, 200, 0.5, 0.4, 0.08)
      },
      0,
      BOOM_REACH,
    )
  }

  /** A tank's or helicopter's gun, and the casing clanking after it. */
  cannon(at: Vec3, heavy: boolean) {
    const reach = heavy ? BOOM_REACH : BLAST_REACH
    if (this.play('cannon', at, heavy ? 1 : 0.7, heavy ? 1 : 1.35, 0, reach)) return
    this.emit(
      at,
      1.2,
      (ctx, out, t) => {
        VehicleSounds.burst(ctx, out, t, 'lowpass', heavy ? 1400 : 3000, 150, heavy ? 0.4 : 0.12, heavy ? 0.9 : 0.5)
        VehicleSounds.ping(ctx, out, t, 'sine', heavy ? 95 : 160, 38, heavy ? 0.35 : 0.1, heavy ? 0.9 : 0.4)
        if (heavy) {
          VehicleSounds.ping(ctx, out, t, 'square', 1700, 1500, 0.05, 0.06, 0.35)
          VehicleSounds.ping(ctx, out, t, 'square', 2300, 2000, 0.04, 0.05, 0.4)
        }
      },
      0,
      reach,
    )
  }

  /** A shell glancing off armour: a ringing metallic ping with a short scrape of sparks under it. */
  ricochet(at: Vec3) {
    this.sound('ricochet', at)
  }

  /** A round punching through armour: a hard clang with a dull thump behind it, deeper for a shell. */
  pierce(at: Vec3, big: boolean) {
    this.sound(big ? 'pierce_big' : 'pierce', at)
  }

  /** A turret ripped off its ring: a deep metallic bang and a long groan as it comes away. */
  turretOff(at: Vec3) {
    this.sound('turret_off', at)
  }

  /** A ski pole going into the snow: a dry little crunch. */
  polePlant(at: Vec3) {
    this.emit(at, 0.2, (ctx, out, t) => {
      VehicleSounds.burst(ctx, out, t, 'bandpass', 2600, 900, 0.09, 0.16)
      VehicleSounds.burst(ctx, out, t, 'lowpass', 500, 180, 0.07, 0.12)
    })
  }

  /** Skis running over snow at `speed` m/s, heard as the skier hears them; 0 stops it. */
  glide(speed: number) {
    const ctx = this.ready()
    if (!ctx || !this.master) return
    if (!this.skiHiss && speed > 0) {
      const noise = ctx.createBufferSource()
      noise.buffer = noiseBuffer(ctx)
      noise.loop = true
      const filter = ctx.createBiquadFilter()
      filter.type = 'bandpass'
      filter.Q.value = 0.7
      const gain = ctx.createGain()
      gain.gain.value = 0
      noise.connect(filter).connect(gain).connect(this.dry ?? this.master)
      noise.start()
      this.skiHiss = { filter, gain }
    }
    if (!this.skiHiss) return
    const pace = Math.min(speed / 20, 1)
    this.skiHiss.filter.frequency.setTargetAtTime(700 + 2600 * pace, ctx.currentTime, 0.08)
    this.skiHiss.gain.gain.setTargetAtTime(0.22 * Math.sqrt(pace), ctx.currentTime, 0.08)
  }

  /**
   * A soldier's foot coming down at `at` (null: the listener's own) on `footing`, `weight` 0 a crawl's
   * shuffle to 1 a sprint: the heel's thump and what it lands on (a scuff on tarmac, gravel's crunch,
   * snow's squeak, a squelch, a splash, a hollow floor), never twice the same, and the kit rattling on a
   * sprint. Steps are heard only close by, and give way to everything else.
   */
  step(at: Vec3 | null, footing: Footing, weight: number) {
    if (at && this.distanceTo(at) > STEP_HEARING) return
    const level = 0.12 + 0.3 * weight
    const step = RECIPES[`step_${footing}`]
    this.emit(
      at,
      step.seconds,
      (ctx, out, t) => {
        VehicleSounds.recipe(ctx, out, t, step, level)
        // At a sprint the kit on them rattles.
        if (weight > 0.8) VehicleSounds.recipe(ctx, out, t, RECIPES.step_kit, level)
      },
      STEP_SPARE,
    )
  }

  /** A walker's foot coming down: a heavy thump under a dull metal clank. `weight` is 0..1. */
  footstep(at: Vec3, weight: number) {
    const level = 0.5 + 0.5 * weight
    this.emit(at, 0.8, (ctx, out, t) => {
      VehicleSounds.ping(ctx, out, t, 'sine', 85, 30, 0.45, 1.0 * level)
      VehicleSounds.burst(ctx, out, t, 'lowpass', 400, 60, 0.3, 0.9 * level)
      VehicleSounds.ping(ctx, out, t, 'triangle', 190, 90, 0.12, 0.35 * level, 0.01)
      VehicleSounds.burst(ctx, out, t, 'bandpass', 1500, 600, 0.06, 0.22 * level, 0.01)
    })
  }

  /** A hen leaping: a giant, robotic "BA-WK!", a short rising squawk and a falling one over a square-wave growl. */
  bawk(at: Vec3) {
    this.emit(at, 0.9, (ctx, out, t) => {
      VehicleSounds.ping(ctx, out, t, 'sawtooth', 330, 500, 0.12, 0.45)
      VehicleSounds.ping(ctx, out, t, 'sawtooth', 560, 250, 0.3, 0.55, 0.13)
      VehicleSounds.ping(ctx, out, t, 'square', 165, 120, 0.42, 0.22)
      VehicleSounds.burst(ctx, out, t, 'bandpass', 1400, 600, 0.08, 0.15, 0.13)
    })
  }

  /**
   * A zombie's groan from `at`: a low, rasping moan that wavers as it swells and dies away, at `pitch`
   * times the usual note, so a horde does not groan in unison.
   */
  groan(at: Vec3, pitch = 1) {
    const length = 1.1 + Math.random() * 0.8
    this.emit(at, length, (ctx, out, t) => {
      const voice = ctx.createOscillator()
      voice.type = 'sawtooth'
      const note = 95 * pitch
      voice.frequency.setValueAtTime(note * 1.15, t)
      voice.frequency.exponentialRampToValueAtTime(note, t + length * 0.4)
      voice.frequency.exponentialRampToValueAtTime(note * 0.8, t + length)
      // The waver: a slow wobble of the note.
      const wobble = ctx.createOscillator()
      wobble.frequency.value = 5 + Math.random() * 3
      const depth = ctx.createGain()
      depth.gain.value = note * 0.06
      wobble.connect(depth).connect(voice.frequency)
      // The mouth: a formant round an "uh".
      const mouth = ctx.createBiquadFilter()
      mouth.type = 'bandpass'
      mouth.frequency.value = 520
      mouth.Q.value = 2.5
      const gain = ctx.createGain()
      gain.gain.setValueAtTime(0.0001, t)
      gain.gain.linearRampToValueAtTime(0.9, t + length * 0.3)
      gain.gain.exponentialRampToValueAtTime(0.0001, t + length)
      voice.connect(mouth).connect(gain).connect(out)
      voice.start(t)
      wobble.start(t)
      voice.stop(t + length + 0.05)
      wobble.stop(t + length + 0.05)
      // The rasp of breath through it.
      VehicleSounds.burst(ctx, out, t, 'bandpass', 900, 500, length * 0.9, 0.12, 0.05)
    })
  }

  /** A zombie's claws swung at someone from `at`: a swish, and a growl as it lunges. */
  claw(at: Vec3) {
    this.emit(at, 0.6, (ctx, out, t) => {
      VehicleSounds.ping(ctx, out, t, 'sawtooth', 160, 90, 0.35, 0.35)
      VehicleSounds.burst(ctx, out, t, 'bandpass', 1500, 500, 0.18, 0.4, 0.3)
    })
  }

  /** One beat of a hen's wings: a whoosh of air and a low flap. */
  wingBeat(at: Vec3) {
    this.emit(at, 0.4, (ctx, out, t) => {
      VehicleSounds.burst(ctx, out, t, 'bandpass', 650, 350, 0.18, 0.45)
      VehicleSounds.ping(ctx, out, t, 'sine', 95, 55, 0.14, 0.35)
    })
  }

  /** A golf club swung: a whoosh of air, and a crisp click where it met a ball (`struck`). */
  golfSwing(at: Vec3, struck: boolean) {
    this.emit(at, 0.5, (ctx, out, t) => {
      VehicleSounds.burst(ctx, out, t, 'bandpass', 900, 700, 0.16, 0.25)
      if (!struck) return
      VehicleSounds.ping(ctx, out, t, 'triangle', 2400, 1400, 0.05, 0.5, 0.12)
      VehicleSounds.burst(ctx, out, t, 'highpass', 3500, 2500, 0.04, 0.35, 0.12)
    })
  }

  /** A golf ball dropping into the cup: a hollow knock and a little rattle. */
  golfCup(at: Vec3) {
    this.emit(at, 0.6, (ctx, out, t) => {
      VehicleSounds.ping(ctx, out, t, 'sine', 700, 380, 0.12, 0.5)
      for (let i = 0; i < 3; i++) VehicleSounds.ping(ctx, out, t, 'triangle', 1100 + i * 180, 700, 0.04, 0.25 / (i + 1), 0.08 + i * 0.07)
    })
  }

  /** A disc golf disc thrown: a short rising whip of air off its rim. */
  discThrow(at: Vec3) {
    this.emit(at, 0.4, (ctx, out, t) => {
      VehicleSounds.burst(ctx, out, t, 'bandpass', 700, 1900, 0.14, 0.22)
      VehicleSounds.burst(ctx, out, t, 'highpass', 2600, 3400, 0.06, 0.1, 0.05)
    })
  }

  /**
   * A disc into a basket's chains: a spray of bright rings as the links knock together, dying away, over
   * the dull clank of the disc on the pole. The rings are always the same ones, so every throw sounds alike.
   */
  basketChains(at: Vec3) {
    this.emit(at, 0.9, (ctx, out, t) => {
      VehicleSounds.ping(ctx, out, t, 'triangle', 520, 300, 0.1, 0.35)
      for (let i = 0; i < 10; i++) {
        const pitch = 2100 + ((i * 739) % 2900)
        VehicleSounds.ping(ctx, out, t, i % 2 ? 'triangle' : 'square', pitch, pitch * 0.92, 0.07, 0.16 / (1 + i * 0.35), 0.01 + i * 0.045 + ((i * 37) % 11) * 0.003)
      }
      VehicleSounds.burst(ctx, out, t, 'highpass', 4200, 3000, 0.3, 0.12, 0.02)
    })
  }

  /** An egg leaving a hen: a hollow plop and a clunk of the hatch. */
  plop(at: Vec3) {
    this.emit(at, 0.4, (ctx, out, t) => {
      VehicleSounds.ping(ctx, out, t, 'sine', 460, 150, 0.14, 0.55)
      VehicleSounds.burst(ctx, out, t, 'lowpass', 900, 200, 0.05, 0.25)
      VehicleSounds.ping(ctx, out, t, 'triangle', 220, 140, 0.08, 0.2, 0.06)
    })
  }

  /**
   * A blaster bolt leaving one of an Ion's wing points: a bright zap that falls steeply in pitch, a second voice an
   * octave down chasing it, with a crack at the front and a low thrum under it.
   */
  blaster(at: Vec3) {
    this.sound('blaster', at, 1, 0, GUN_REACH)
  }

  /** A sound that can be cut off: `stop` fades it out in a moment. */
  private voice(at: Vec3 | null, life: number, build: (ctx: BaseAudioContext, out: AudioNode, t: number) => void) {
    let stop = () => {}
    this.emit(at, life, (ctx, out, t) => {
      const level = ctx.createGain()
      level.gain.value = 0.55
      level.connect(out)
      build(ctx, level, t)
      stop = () => level.gain.setTargetAtTime(0, ctx.currentTime, 0.04)
    })
    return () => stop()
  }

  /** An oscillator held for `length` s, gliding from `from` to `to` Hz and swelling from `start` to `end`. */
  private static drone(ctx: BaseAudioContext, out: AudioNode, t: number, type: OscillatorType, from: number, to: number, length: number, start: number, end: number, detune = 0) {
    const osc = ctx.createOscillator()
    osc.type = type
    osc.detune.value = detune
    osc.frequency.setValueAtTime(from, t)
    osc.frequency.exponentialRampToValueAtTime(to, t + length)
    const gain = ctx.createGain()
    gain.gain.setValueAtTime(Math.max(0.0001, start), t)
    gain.gain.exponentialRampToValueAtTime(Math.max(0.0001, end), t + length)
    gain.gain.linearRampToValueAtTime(0.0001, t + length + 0.08)
    osc.connect(gain).connect(out)
    osc.start(t)
    osc.stop(t + length + 0.1)
    return gain
  }

  /** Noise through a band that sweeps from `from` to `to` Hz over `length` s, held at `level`. */
  private static roar(ctx: BaseAudioContext, out: AudioNode, t: number, from: number, to: number, q: number, length: number, level: number) {
    const source = ctx.createBufferSource()
    source.buffer = noiseBuffer(ctx)
    source.loop = true
    const filter = ctx.createBiquadFilter()
    filter.type = 'bandpass'
    filter.Q.value = q
    filter.frequency.setValueAtTime(from, t)
    filter.frequency.exponentialRampToValueAtTime(to, t + length)
    const gain = ctx.createGain()
    gain.gain.setValueAtTime(0.0001, t)
    gain.gain.linearRampToValueAtTime(level, t + 0.03)
    gain.gain.setValueAtTime(level, t + length - 0.05)
    gain.gain.linearRampToValueAtTime(0.0001, t + length + 0.15)
    source.connect(filter).connect(gain).connect(out)
    source.start(t, Math.random())
    source.stop(t + length + 0.2)
  }

  /** A saturating stage that everything fearsome goes through, into `out`. */
  private static grit(ctx: BaseAudioContext, out: AudioNode, drive: number) {
    const curve = new Float32Array(1024)
    for (let i = 0; i < curve.length; i++) curve[i] = Math.tanh(((i / (curve.length - 1)) * 2 - 1) * drive)
    const shaper = ctx.createWaveShaper()
    shaper.curve = curve
    shaper.oversample = '2x'
    shaper.connect(out)
    return shaper
  }

  /** Something throbbing `gain` at `hz`, faster and faster up to `to` over `length` s. */
  private static flutter(ctx: BaseAudioContext, gain: AudioParam, t: number, hz: number, to: number, depth: number, length: number) {
    const lfo = ctx.createOscillator()
    lfo.type = 'sawtooth'
    lfo.frequency.setValueAtTime(hz, t)
    lfo.frequency.exponentialRampToValueAtTime(to, t + length)
    const amount = ctx.createGain()
    amount.gain.value = depth
    lfo.connect(amount).connect(gain)
    lfo.start(t)
    lfo.stop(t + length + 0.1)
  }

  /** Eyes charging over `seconds`: a growl climbing into a shriek, pulsing faster and faster. Returns how to cut it off. */
  laserCharge(at: Vec3, seconds: number) {
    return this.voice(at, seconds + 0.2, (ctx, out, t) => {
      const pulse = ctx.createGain()
      pulse.gain.value = 0.7
      VehicleSounds.flutter(ctx, pulse.gain, t, 4, 42, 0.35, seconds)
      const filter = ctx.createBiquadFilter()
      filter.type = 'lowpass'
      filter.Q.value = 9
      filter.frequency.setValueAtTime(180, t)
      filter.frequency.exponentialRampToValueAtTime(5200, t + seconds)
      pulse.connect(filter).connect(VehicleSounds.grit(ctx, out, 2.5))
      for (const detune of [-14, 0, 13]) VehicleSounds.drone(ctx, pulse, t, 'sawtooth', 55, 740, seconds, 0.1, 0.34, detune)
      VehicleSounds.drone(ctx, out, t, 'sine', 40, 110, seconds, 0.2, 0.5)
      VehicleSounds.drone(ctx, out, t, 'sine', 900, 6200, seconds, 0.003, 0.09)
      VehicleSounds.roar(ctx, out, t, 500, 7000, 5, seconds, 0.12)
    })
  }

  /** Charged eyes dying away unfired: the whine falling off. */
  laserFizzle(at: Vec3) {
    this.emit(at, 0.5, (ctx, out, t) => {
      VehicleSounds.ping(ctx, out, t, 'sawtooth', 500, 45, 0.4, 0.22)
      VehicleSounds.burst(ctx, out, t, 'highpass', 3000, 900, 0.3, 0.1)
    })
  }

  /**
   * The beam, for `seconds`: a crack and a drop like a shell's, then a wall of distorted sawtooth
   * fluttering at the edge of a pitch, a tearing roar, and over it all a robot rooster's scream.
   */
  laserBeam(at: Vec3, seconds: number) {
    return this.voice(at, seconds + 0.5, (ctx, out, t) => {
      VehicleSounds.burst(ctx, out, t, 'lowpass', 7000, 90, 0.7, 1)
      VehicleSounds.ping(ctx, out, t, 'sine', 170, 26, 0.9, 1)
      const wall = ctx.createGain()
      wall.gain.value = 0.6
      VehicleSounds.flutter(ctx, wall.gain, t, 38, 31, 0.4, seconds)
      wall.connect(VehicleSounds.grit(ctx, out, 4))
      for (const [hz, detune] of [[46, -9], [46, 8], [69, 5], [92, -6], [139, 7]] as const) VehicleSounds.drone(ctx, wall, t, 'sawtooth', hz, hz * 0.84, seconds, 0.3, 0.26, detune)
      VehicleSounds.drone(ctx, out, t, 'square', 34, 28, seconds, 0.3, 0.26)
      VehicleSounds.roar(ctx, out, t, 1300, 650, 0.8, seconds, 0.7)
      VehicleSounds.roar(ctx, out, t, 5200, 3000, 3, seconds, 0.22)
      const scream = VehicleSounds.grit(ctx, out, 3)
      for (const [hz, level] of [[640, 0.2], [963, 0.13]] as const) {
        VehicleSounds.drone(ctx, scream, t, 'sawtooth', hz, hz * 1.5, seconds * 0.4, level * 0.5, level)
        const fall = t + seconds * 0.4
        VehicleSounds.drone(ctx, scream, fall, 'sawtooth', hz * 1.5, hz * 0.7, seconds * 0.6, level, level * 0.4)
      }
    })
  }

  /** The beam biting into something. */
  laserSizzle(at: Vec3) {
    this.emit(at, 0.2, (ctx, out, t) => {
      VehicleSounds.burst(ctx, out, t, 'highpass', 5000, 2500, 0.16, 0.35)
      VehicleSounds.burst(ctx, out, t, 'bandpass', 900, 300, 0.12, 0.3)
    })
  }

  laser(at: Vec3) {
    this.sound('laser', at)
  }

  /**
   * `rounds` from a machine gun at `at`, a twelfth of a second apart: a crack and a thump each. A
   * plane's ring gun (`rear`) is a lighter, higher one than the pair on its cowling. One slot covers them.
   */
  machineGun(at: Vec3, rounds: number, rear = false) {
    if (rounds <= 0) return
    const spacing = 1 / 12
    const recorded = this.ready() && this.bank ? this.bank.pick('mg') : null
    this.emit(
      at,
      0.2 + rounds * spacing,
      (ctx, out, t) => {
        for (let k = 0; k < rounds; k++) {
          const delay = k * spacing
          if (recorded) {
            const buffer = this.bank?.pick('mg') ?? recorded
            VehicleSounds.sample(ctx, out, t, buffer, rear ? 0.55 : 0.75, rear ? 1.25 : 1, delay)
            continue
          }
          VehicleSounds.burst(ctx, out, t, 'bandpass', rear ? 3400 : 2600, 700, 0.06, rear ? 0.45 : 0.55, delay)
          VehicleSounds.ping(ctx, out, t, 'sine', rear ? 220 : 170, 60, 0.05, rear ? 0.35 : 0.5, delay)
        }
      },
      0,
      GUN_REACH,
    )
  }

  /** A door closing, heard in the listener's own head. */
  door() {
    this.sound('door', null)
  }

  /** A hit you landed, heard in your own head: a bright tick, and a low thump under it if it finished them. */
  hit(kill: boolean) {
    this.sound(kill ? 'kill' : 'hit', null)
  }

  /** Something called out to your side of a battle over the radio, heard in your own head: an order, or the enemy (`alarm`). */
  radio(alarm: boolean) {
    this.sound(alarm ? 'alarm' : 'order', null)
  }

  /** `amount` hp of harm taken, heard in your own head: a dull thump, harder the more it hurt. */
  hurt(amount: number) {
    this.sound('hurt', null, Math.min(1, 0.35 + amount / 50))
  }

  dispose() {
    for (const voice of this.voices.values()) voice.stop()
    this.voices.clear()
    if (this.ctx) for (const voice of this.flights.values()) voice.stop(this.ctx.currentTime)
    this.flights.clear()
    if (this.ctx) for (const voice of this.sirens.values()) voice.stop(this.ctx.currentTime)
    this.sirens.clear()
    this.hearing()?.clear()
  }
}
