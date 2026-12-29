import { worldHash } from './world'

/** How long the start of the game may wait to hear which build the server hands out, ms. */
const WAIT_MS = 3000

/** The number the server knows a build by (`served_build` in its `main.rs`). */
const numberOf = (id: string) => worldHash(new TextEncoder().encode(id))

/** This page's build, as the server names the one it hands out in `welcome`: 0 in development, where nothing is checked. */
export const BUILD = __BUILD_ID__ ? numberOf(__BUILD_ID__) : 0

/**
 * The build the server hands out, when it is another than this page's `own`. A service worker hands out the
 * build it kept until it is told to switch, so the first page after a deploy is the old one, and is
 * better left before it has loaded the game than at `welcome`. Null when they are the same, and when it
 * cannot be told in time: `welcome` tells then.
 */
export async function otherBuild(own = BUILD): Promise<number | null> {
  if (own === 0) return null
  try {
    const response = await fetch(`${import.meta.env.BASE_URL}build.txt`, { cache: 'no-store', signal: AbortSignal.timeout(WAIT_MS) })
    const id = response.ok ? (await response.text()).trim() : ''
    // A server with no such file may answer with a page.
    if (!/^[0-9a-z]+$/.test(id)) return null
    const served = numberOf(id)
    return served === own ? null : served
  } catch {
    return null
  }
}
