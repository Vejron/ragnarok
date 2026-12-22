<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, shallowRef } from 'vue'
import { Game, type HudStats } from './game'
import { hotbarRectsCss } from './hud/gauges'
import TouchControls from './TouchControls.vue'
import LoadingScreen from './LoadingScreen.vue'
import type { LoadProgress } from './loading'
import type { InputController } from './sim/input'
import { LOOK_OPTIONS, type Look } from './render/look'
import { QUALITIES, resolveQuality, type Quality } from './render/quality'
import type { SideName } from './front'
import { TEAM_BLUE, TEAM_RED } from './sim/consts'
import { applyUpdate, updateReady } from './pwa'
import { defaultControls, GYRO_SENSITIVITY_MAX, GYRO_SENSITIVITY_MIN, type Controls } from './controls'
import { GYRO_MODES, type GyroMode } from './sim/gyro'

// The HUD itself is drawn by the game (`hud/`); the page keeps what is clicked or tapped, and banners.
const container = ref<HTMLElement | null>(null)
const stats = shallowRef<HudStats | null>(null)
const error = ref<string | null>(null)
/** Where the start of the game is, for the loading screen; after the first frame, what is still arriving behind it. */
const load = shallowRef<LoadProgress | null>(null)
const input = shallowRef<InputController | null>(null)
const look = ref<Look>({ soft: true, contact: true, far: true, ink: true, hatch: false, rays: true, reflect: true, grass: true, scorch: true, adaptive: true, netStats: false })
const lookOpen = ref(false)
const quality = ref<Quality>('auto')
const controls = ref<Controls>(defaultControls())
const controlsOpen = ref(false)
/** Set when the player turned gyro aim on and the phone said no to its motion sensors. */
const motionDenied = ref(false)
let game: Game | null = null
let lastStats = 0
const viewport = ref({ width: window.innerWidth, height: window.innerHeight })
const onResize = () => (viewport.value = { width: window.innerWidth, height: window.innerHeight })

onMounted(() => {
  window.addEventListener('resize', onResize)
  game = new Game(container.value!, (next) => {
    // The page only needs a few updates a second.
    const now = performance.now()
    if (now - lastStats < 200 && next.locked === stats.value?.locked && next.hands === stats.value?.hands && next.phoneUp === stats.value?.phoneUp) return
    lastStats = now
    stats.value = next
  }, (progress) => (load.value = progress))
  input.value = game.input
  look.value = { ...game.look }
  quality.value = game.quality
  controls.value = game.controls
  game.start().catch((reason: unknown) => {
    error.value = reason instanceof Error ? reason.message : String(reason)
  })
})

function chooseQuality(next: Quality) {
  quality.value = next
  game?.setQuality(next)
}

function toggleLook(key: keyof Look) {
  look.value = { ...look.value, [key]: !look.value[key] }
  game?.setLook(look.value)
}

/** Picks a gyro mode. The click is the gesture iOS needs before it hands over the motion sensors. */
async function chooseGyro(mode: GyroMode) {
  motionDenied.value = false
  controls.value = { ...(game?.controls ?? controls.value), gyro: mode }
  game?.setControls(controls.value)
  if (mode === 'off' || !input.value) return
  if (!(await input.value.enableMotion())) {
    motionDenied.value = true
    controls.value = { ...(game?.controls ?? controls.value), gyro: 'off' }
    game?.setControls(controls.value)
  }
}

function setGyroSensitivity(event: Event) {
  controls.value = { ...(game?.controls ?? controls.value), gyroSensitivity: Number((event.target as HTMLInputElement).value) }
  game?.setControls(controls.value)
}

/** Opens or closes the touch controls' options, showing them as they are now (B may have switched first person). */
function toggleControls() {
  if (game) controls.value = game.controls
  controlsOpen.value = !controlsOpen.value
}

/** First person on or off: B does it at the keyboard, this on a touch screen. */
function toggleFirstPerson() {
  const current = game?.controls ?? controls.value
  controls.value = { ...current, firstPerson: !current.firstPerson }
  game?.setControls(controls.value)
}

const touchHelp = computed(() => {
  const look = controls.value.gyro === 'always' ? 'Drag the right side or turn the phone to look' : 'Drag the right side to look'
  const aim = controls.value.gyro === 'aiming' ? 'Hold AIM and turn the phone to aim' : 'Hold AIM to aim'
  return `Left thumb moves · ${look} · ${aim} · Tap the slots to switch items`
})

onBeforeUnmount(() => {
  window.removeEventListener('resize', onResize)
  game?.dispose()
})

const SIDES: { name: SideName; team: number; label: string }[] = [{ name: 'blue', team: TEAM_BLUE, label: 'Blue' }, { name: 'red', team: TEAM_RED, label: 'Red' }]

const settingsUrl = `${import.meta.env.BASE_URL}settings.html`
/** On a touch screen, where the drawn hotbar's slots are, to be tapped. */
const slotTaps = computed(() => (stats.value?.touch && stats.value.hands ? hotbarRectsCss(viewport.value.width, viewport.value.height, true) : []))

/** The keys, in pairs, for the pause screen. */
const KEYS: [string, string][] = [
  ['WASD', 'move'], ['Shift', 'run'], ['Space', 'jump'], ['C', 'crouch, then lie down, then stand'], ['Z', 'lie down or stand'],
  ['E', 'take, drive, ride, man a gun or work a gate'], ['1–5 / wheel', 'pick an item'], ['Click', 'fire'],
  ['Right mouse', 'aim (through the scope of the sniper, AK5 or Carl Gustaf)'], ['R', 'reload'], ['X', 'holster, or in a tank throw smoke'],
  ['G', 'parachute'], ['K', 'skis (winter)'], ['Y', 'a Skua: fold into the robot, or back into the jet'], ['L', 'headlamp'], ['V', 'voice chat microphone on/off'], ['M', 'the phone: map'], ['T', 'the phone: deliveries'], ['B', 'first person: from your eyes, the driver\'s seat or a gun\'s sight'], ['Space', 'a Titan: leap, hold to fly'],
  ['Tab', 'scores'], ['F2', 'screenshot'], ['F3', 'network stats'], ['Esc', 'release the mouse'],
]
</script>

<template>
  <div ref="container" class="viewport" />
  <TouchControls
    v-if="stats?.touch && stats.locked && input"
    :input="input"
    :seat="stats.seat"
    :can-switch="stats.canSwitchSeat"
    :ammo="stats.ammo !== null"
    :smoke="stats.smoke"
    :folds="stats.folds"
    :torpedoes="stats.seat === 'fighter' && stats.rack !== undefined"
    :boost="stats.boost !== null"
    :voice="stats.status === 'CONNECTED' && stats.voice.channel !== null && stats.voice.mic !== 'unavailable'"
  />
  <button
    v-for="(slot, k) in slotTaps"
    :key="k"
    type="button"
    class="slot-tap"
    :style="{ left: slot.x + 'px', top: slot.y + 'px', width: slot.w + 'px', height: slot.h + 'px' }"
    :aria-label="`Slot ${k + 1}`"
    @pointerdown.prevent="input?.selectSlot(k)"
  />
  <!-- The game's own warnings are drawn on the HUD, under the pills; this is for a game that would not start. -->
  <div v-if="error && stats" class="banner">{{ error }}</div>
  <!-- Until the first frame is drawn; a game that would not start says why here. -->
  <Transition name="loading">
    <LoadingScreen v-if="!stats" :progress="load" :error="error" />
  </Transition>
  <!-- Offered rather than done, so nobody is pulled out of a fight; on the pause screen it is one tap away. -->
  <button v-if="updateReady && !stats?.locked" type="button" class="chip update" @click.stop="applyUpdate">New version · Reload</button>
  <div v-if="stats && !stats.locked" class="overlay">
    <h1>RAGNAROK</h1>
    <p class="play">{{ stats.touch ? 'Tap to play' : 'Click to play' }}</p>
    <p v-if="load?.background" class="behind">{{ load.background }}…</p>
    <div v-if="stats.front" class="sides" role="radiogroup" aria-label="Your side" @click.stop>
      <span>Your side</span>
      <button v-for="side in SIDES" :key="side.name" type="button" role="radio" :aria-checked="stats.front.side === side.team" :class="[side.name, { on: stats.front.side === side.team }]" @click="game?.chooseSide(side.name)">{{ side.label }}</button>
    </div>
    <div class="actions" @click.stop>
      <a class="chip" :href="settingsUrl" title="Leaves the match: you join again when you come back">Settings · name, colour, loadout, spawns</a>
      <button type="button" class="chip" :aria-expanded="lookOpen" @click="lookOpen = !lookOpen">Graphics {{ lookOpen ? '▴' : '▾' }}</button>
      <button v-if="stats.touch" type="button" class="chip" :aria-expanded="controlsOpen" @click="toggleControls">Controls {{ controlsOpen ? '▴' : '▾' }}</button>
    </div>
    <div v-if="controlsOpen && stats.touch" class="look" @click.stop>
      <label title="See through your own eyes, from the driver's seat, or down a gun's sight, rather than from behind">
        <input type="checkbox" :checked="controls.firstPerson" @change="toggleFirstPerson" />First person
      </label>
      <div class="quality" role="radiogroup" aria-label="Gyro aim">
        <span>Gyro aim</span>
        <button
          v-for="option in GYRO_MODES"
          :key="option.key"
          type="button"
          role="radio"
          :aria-checked="controls.gyro === option.key"
          :class="{ on: controls.gyro === option.key }"
          :title="option.about"
          @click="chooseGyro(option.key)"
        >{{ option.label }}</button>
      </div>
      <label class="wide">
        Sensitivity
        <input type="range" :min="GYRO_SENSITIVITY_MIN" :max="GYRO_SENSITIVITY_MAX" step="0.05" :value="controls.gyroSensitivity" :disabled="controls.gyro === 'off'" @input="setGyroSensitivity" />
        {{ controls.gyroSensitivity.toFixed(2) }}×
      </label>
      <p v-if="motionDenied" class="denied">This browser did not allow access to motion. Check its settings, then try again.</p>
    </div>
    <div v-if="lookOpen" class="look" @click.stop>
      <div class="quality" role="radiogroup" aria-label="Quality">
        <span>Quality</span>
        <button
          v-for="option in QUALITIES"
          :key="option.key"
          type="button"
          role="radio"
          :aria-checked="quality === option.key"
          :class="{ on: quality === option.key }"
          :title="option.key === 'auto' ? `${resolveQuality('auto')} on this device` : undefined"
          @click="chooseQuality(option.key)"
        >{{ option.label }}</button>
      </div>
      <label v-for="option in LOOK_OPTIONS" :key="option.key" :title="option.about">
        <input type="checkbox" :checked="look[option.key]" @change="toggleLook(option.key)" />{{ option.label }}
      </label>
    </div>
    <p v-if="stats.touch" class="keys">{{ touchHelp }}</p>
    <dl v-else class="keys">
      <div v-for="[key, what] in KEYS" :key="key"><dt>{{ key }}</dt><dd>{{ what }}</dd></div>
    </dl>
  </div>
</template>

<style>
html, body, #app { margin: 0; height: 100%; overflow: hidden; background: #9fd3f0; touch-action: none; overscroll-behavior: none; }
body { font-family: ui-rounded, 'SF Pro Rounded', system-ui, sans-serif; }
</style>

<style scoped>
.viewport { position: fixed; inset: 0; }
.banner {
  position: fixed; top: 52px; left: 50%; transform: translateX(-50%); max-width: calc(100% - 32px);
  background: #ffe066; color: #1d2b36; padding: 8px 14px; border-radius: 10px; font-weight: 700;
}
/* The drawn hotbar's slots, to tap on a touch screen. */
.slot-tap {
  position: fixed; padding: 0; border: 0; background: transparent; touch-action: none; -webkit-tap-highlight-color: transparent;
}
.overlay {
  position: fixed; inset: 0; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 10px;
  padding: 16px; overflow-y: auto; text-align: center;
  background: rgba(20, 40, 60, 0.45); color: white; pointer-events: none;
  text-shadow: 0 2px 0 rgba(0, 0, 0, 0.3);
}
.overlay h1 { margin: 0; font-size: clamp(40px, 10vw, 88px); letter-spacing: 0.08em; transform: rotate(-3deg); }
.overlay .play { margin: 0; font-size: 22px; font-weight: 800; }
.overlay .behind { margin: -4px 0 0; font-size: 14px; font-weight: 700; opacity: 0.8; }
.actions { display: flex; flex-wrap: wrap; justify-content: center; gap: 8px; pointer-events: auto; }
.sides { display: flex; align-items: center; gap: 8px; font-size: 18px; font-weight: 800; pointer-events: auto; }
.sides button { padding: 8px 28px; border: 3px solid white; border-radius: 12px; font: inherit; color: white; opacity: 0.55; cursor: pointer; }
.sides button.on { opacity: 1; }
.sides .blue { background: #3a86ff; }
.sides .red { background: #ff5a5f; }
.chip {
  display: inline-block; padding: 8px 16px; border: 0; border-radius: 999px; font: inherit; font-size: 15px; font-weight: 700;
  background: rgba(255, 255, 255, 0.92); color: #1d2b36; text-decoration: none; text-shadow: none; cursor: pointer;
}
.chip:hover { background: white; }
.update { position: fixed; top: calc(12px + env(safe-area-inset-top)); right: 16px; z-index: 1; background: #ffe066; }
.update:hover { background: #ffeb94; }
.look {
  pointer-events: auto; display: grid; grid-template-columns: repeat(auto-fill, minmax(170px, 1fr)); gap: 8px 16px;
  width: min(560px, 100%); padding: 12px 16px; border-radius: 14px; text-align: left; text-shadow: none;
  background: rgba(255, 255, 255, 0.94); color: #1d2b36; font-size: 14px; font-weight: 700;
}
.look label { display: flex; align-items: center; gap: 8px; cursor: pointer; }
.look .wide { grid-column: 1 / -1; }
.look .wide input { flex: 1; accent-color: #1d2b36; }
.denied { grid-column: 1 / -1; margin: 0; color: #b3261e; }
.quality { grid-column: 1 / -1; display: flex; flex-wrap: wrap; align-items: center; gap: 6px; }
.quality span { margin-right: 4px; }
.quality button {
  padding: 4px 12px; border-radius: 999px; border: 2px solid #1d2b36; background: transparent; color: inherit;
  font: inherit; cursor: pointer;
}
.quality button.on { background: #1d2b36; color: white; }
.keys {
  display: grid; grid-template-columns: repeat(auto-fill, minmax(230px, 1fr)); gap: 4px 20px;
  width: min(760px, 100%); margin: 8px 0 0; font-size: 14px; font-weight: 500; text-align: left;
}
.keys div { display: flex; gap: 8px; align-items: baseline; }
.keys dt { flex: none; min-width: 92px; text-align: right; font-weight: 800; }
.keys dd { margin: 0; opacity: 0.92; }
p.keys { display: block; text-align: center; }
</style>
