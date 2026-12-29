import { ref } from 'vue'
import { registerSW } from 'virtual:pwa-register'

/** How often an open page asks whether a new build is out. */
const CHECK_EVERY_MS = 10 * 60 * 1000

/** A new build is downloaded and waits for `applyUpdate`. */
export const updateReady = ref(false)

let registration: ServiceWorkerRegistration | undefined

/** Registers the service worker, and checks for a new build now and then and whenever the page comes back. */
export function registerPwa() {
  if (!import.meta.env.PROD || !('serviceWorker' in navigator)) return
  registerSW({
    onNeedRefresh: () => (updateReady.value = true),
    onRegisteredSW(_url, found) {
      registration = found
      setInterval(() => void check(), CHECK_EVERY_MS)
      // An installed app on a phone is resumed rather than reloaded.
      document.addEventListener('visibilitychange', () => document.visibilityState === 'visible' && void check())
    },
  })
}

async function check() {
  if (navigator.onLine) await registration?.update().catch(() => {})
}

/** Switches to the waiting build and reloads. */
export function applyUpdate() {
  const waiting = registration?.waiting
  if (!waiting) return
  navigator.serviceWorker.addEventListener('controllerchange', () => location.reload(), { once: true })
  waiting.postMessage({ type: 'SKIP_WAITING' })
}

/**
 * For a page that does not match the server (another protocol, build or world): forgets the world the
 * service worker kept, fetches the new build if there is one, and reloads into it. `reason` names what
 * the server runs; a tab reloads once for each reason, so a server ahead of every build there is leaves
 * the page standing with its warning rather than reloading round and round, however many reasons take
 * turns. False when it will not reload: it already did for this reason.
 */
export async function updateNow(reason: string): Promise<boolean> {
  const key = 'ragnarok:reloaded-for'
  try {
    const before = sessionStorage.getItem(key)?.split('\n') ?? []
    if (before.includes(reason)) return false
    sessionStorage.setItem(key, [...before, reason].join('\n'))
  } catch {
    return false
  }
  // The manifest is asked for afresh anyway (`loadManifest`); this also drops a minimap kept from before.
  await globalThis.caches?.delete('world').catch(() => false)
  // `registerPwa` registers it once the page has loaded; one from an earlier visit is there from the start.
  registration ??= await globalThis.navigator?.serviceWorker?.getRegistration().catch(() => undefined)
  await check()
  // One being installed is newer than one that waits already, and takes its place.
  if (registration?.installing) await installed(registration.installing)
  if (registration?.waiting) applyUpdate()
  else location.reload()
  return true
}

/** Resolves once `worker` has been installed, or has failed to be. */
function installed(worker: ServiceWorker): Promise<void> {
  return new Promise((resolve) => {
    worker.addEventListener('statechange', () => {
      if (worker.state === 'installed' || worker.state === 'redundant') resolve()
    })
  })
}
