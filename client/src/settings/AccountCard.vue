<script setup lang="ts">
// Signing in with Google, and the signed-in player's statistics (ACCOUNTS.md). Only this page loads
// Google's script or asks for statistics: the game itself just sends the session token when it joins.
import { computed, nextTick, onMounted, ref, watch } from 'vue'
import { RANKS, rankOf } from '@/sim/ranks'

/** The session token of the signed-in account, or null. */
const token = defineModel<string | null>({ required: true })

/** What `/stats` answers with: `Stats` in `crates/server/src/accounts.rs`. */
interface Stats {
  kills: Record<string, number>
  vehicles: Record<string, number>
  weapons: Record<string, number>
  trees: number
  deaths: number
  headshots: number
  roadkills: number
  best_streak: number
  battles: number
  battles_won: number
  merit: number
  best_merit: number
  points_taken: number
  assists: number
  play_seconds: number
  first_seen: number
  last_seen: number
}

/** The kinds of kill, in the order they are shown, with how they read. */
const VICTIMS: [string, string][] = [
  ['player', 'Players'],
  ['bot', 'Bots'],
  ['police', 'Police'],
  ['medic', 'Medics'],
  ['civilian', 'Civilians'],
  ['zombie', 'Zombies'],
  ['animal', 'Animals'],
]

interface GoogleId {
  initialize(options: { client_id: string; callback: (response: { credential: string }) => void }): void
  renderButton(element: HTMLElement, options: Record<string, string>): void
  disableAutoSelect(): void
}
declare global {
  interface Window {
    google?: { accounts: { id: GoogleId } }
  }
}

/** The OAuth client id, or null while it is asked for or when sign-in is off. */
const clientId = ref<string | null>(null)
const button = ref<HTMLElement | null>(null)
const stats = ref<Stats | null>(null)
const error = ref<string | null>(null)

const total = (counts: Record<string, number>) => Object.values(counts).reduce((sum, n) => sum + n, 0)
const kills = computed(() => (stats.value ? total(stats.value.kills) : 0))
const ratio = computed(() => (stats.value ? (kills.value / Math.max(1, stats.value.deaths)).toFixed(2) : ''))
const vehicles = computed(() => Object.entries(stats.value?.vehicles ?? {}).sort((a, b) => b[1] - a[1]))
/** The highest rank they have come to in a battle. */
const rank = computed(() => RANKS[rankOf(stats.value?.best_merit ?? 0)]!.name)
const weapons = computed(() => Object.entries(stats.value?.weapons ?? {}).sort((a, b) => b[1] - a[1]).slice(0, 6))
const played = computed(() => {
  const minutes = Math.floor((stats.value?.play_seconds ?? 0) / 60)
  return minutes < 60 ? `${minutes} min` : `${Math.floor(minutes / 60)} h ${minutes % 60} min`
})

function loadScript(): Promise<void> {
  if (window.google) return Promise.resolve()
  return new Promise((resolve, reject) => {
    const script = document.createElement('script')
    script.src = 'https://accounts.google.com/gsi/client'
    script.async = true
    script.onload = () => resolve()
    script.onerror = () => reject(new Error('Google sign-in could not be loaded'))
    document.head.appendChild(script)
  })
}

async function signedIn(credential: string) {
  error.value = null
  const response = await fetch('/auth/google', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ credential }) })
  if (!response.ok) {
    error.value = 'The server did not accept that sign-in.'
    return
  }
  token.value = ((await response.json()) as { token: string }).token
}

/** Draws Google's button, once the script and the place for it are there. */
async function showButton() {
  if (!clientId.value || token.value) return
  try {
    await loadScript()
    await nextTick()
    if (!button.value || !window.google) return
    window.google.accounts.id.initialize({ client_id: clientId.value, callback: (response) => void signedIn(response.credential) })
    window.google.accounts.id.renderButton(button.value, { theme: 'outline', size: 'large', shape: 'pill', text: 'signin_with' })
  } catch (failure) {
    error.value = failure instanceof Error ? failure.message : String(failure)
  }
}

async function loadStats() {
  stats.value = null
  if (!token.value) return
  const response = await fetch('/stats', { headers: { authorization: `Bearer ${token.value}` } })
  if (response.status === 401) {
    // Expired, or from a server whose secret has changed: sign in again.
    token.value = null
    return
  }
  if (response.ok) stats.value = (await response.json()) as Stats
}

function signOut() {
  window.google?.accounts.id.disableAutoSelect()
  token.value = null
}

watch(token, () => {
  void loadStats()
  void showButton()
})

onMounted(async () => {
  try {
    const response = await fetch('/auth/config')
    if (response.ok) clientId.value = ((await response.json()) as { clientId?: string | null }).clientId ?? null
  } catch {
    // No server behind the page: there is no signing in.
  }
  void showButton()
  void loadStats()
})
</script>

<template>
  <section v-if="clientId || token" class="card account">
    <div class="heading">
      <h2>Account</h2>
      <button v-if="token" type="button" class="reset" @click="signOut">Sign out</button>
    </div>
    <template v-if="!token">
      <p class="hint">Playing needs no account. Sign in to keep your statistics from match to match: your kills, deaths, the vehicles you destroy, your battles and the trees you fell. Other players only ever see the name you choose below.</p>
      <div ref="button" class="google" />
    </template>
    <template v-else-if="stats">
      <dl class="totals">
        <div><dt>Kills</dt><dd>{{ kills }}</dd></div>
        <div><dt>Deaths</dt><dd>{{ stats.deaths }}</dd></div>
        <div><dt>K/D</dt><dd>{{ ratio }}</dd></div>
        <div><dt>Headshots</dt><dd>{{ stats.headshots }}</dd></div>
        <div><dt>Trees felled</dt><dd>{{ stats.trees }}</dd></div>
        <div><dt>Best streak</dt><dd>{{ stats.best_streak }}</dd></div>
        <div><dt>Played</dt><dd>{{ played }}</dd></div>
      </dl>
      <h3>In battles</h3>
      <dl class="totals">
        <div class="wide"><dt>Highest rank · {{ stats.best_merit }} merit</dt><dd>{{ rank }}</dd></div>
        <div><dt>Battles</dt><dd>{{ stats.battles }}</dd></div>
        <div><dt>Won</dt><dd>{{ stats.battles_won }}</dd></div>
        <div><dt>All merit</dt><dd>{{ stats.merit }}</dd></div>
        <div><dt>Points taken</dt><dd>{{ stats.points_taken }}</dd></div>
        <div><dt>Assists</dt><dd>{{ stats.assists }}</dd></div>
      </dl>
      <div class="tables">
        <table>
          <caption>Kills</caption>
          <tr v-for="[key, label] in VICTIMS" :key="key"><th scope="row">{{ label }}</th><td>{{ stats.kills[key] ?? 0 }}</td></tr>
        </table>
        <table>
          <caption>Vehicles destroyed</caption>
          <tr v-for="[name, count] in vehicles" :key="name"><th scope="row">{{ name }}</th><td>{{ count }}</td></tr>
          <tr v-if="!vehicles.length"><td class="empty" colspan="2">None yet</td></tr>
        </table>
        <table>
          <caption>Favourite weapons</caption>
          <tr v-for="[name, count] in weapons" :key="name"><th scope="row">{{ name }}</th><td>{{ count }}</td></tr>
          <tr v-if="!weapons.length"><td class="empty" colspan="2">None yet</td></tr>
        </table>
      </div>
    </template>
    <p v-else class="hint">Signed in. Your statistics are on their way…</p>
    <p v-if="error" class="hint error">{{ error }}</p>
  </section>
</template>

<style scoped>
/* The settings page's look, which its scoped styles do not lend this card. */
.account { display: grid; gap: 10px; }
h2 { margin: 0 0 4px; font-size: 20px; }
h3 { margin: 6px 0 0; font-size: 16px; }
.heading { display: flex; align-items: center; justify-content: space-between; gap: 12px; min-height: 32px; }
.reset {
  font: inherit; font-size: 13px; font-weight: 800; padding: 5px 12px; border-radius: 999px; border: 2px solid var(--line);
  background: white; color: var(--ink); cursor: pointer;
}
.hint { margin: 0; color: var(--muted); font-size: 13px; line-height: 1.45; }
.error { color: #b3261e; font-weight: 700; }
.google { min-height: 44px; }
.totals { display: grid; grid-template-columns: repeat(auto-fit, minmax(110px, 1fr)); gap: 8px; margin: 0; }
.totals div { border: 2px solid var(--line); border-radius: 12px; padding: 8px 12px; }
/* The longest ranks, as Överstelöjtnant, take the room of two. */
.totals .wide { grid-column: span 2; }
.totals dt { font-size: 13px; font-weight: 800; color: var(--muted); }
.totals dd { margin: 0; font-size: 24px; font-weight: 800; font-variant-numeric: tabular-nums; }
.tables { display: grid; grid-template-columns: repeat(auto-fit, minmax(200px, 1fr)); gap: 12px; align-items: start; }
table { border-collapse: collapse; width: 100%; font-size: 14px; }
caption { text-align: left; font-weight: 800; padding-bottom: 4px; }
th { text-align: left; font-weight: 600; text-transform: capitalize; }
th, td { padding: 4px 0; border-bottom: 1px solid var(--line); }
td { text-align: right; font-variant-numeric: tabular-nums; font-weight: 800; }
td.empty { text-align: left; color: var(--muted); font-weight: 600; }
</style>
