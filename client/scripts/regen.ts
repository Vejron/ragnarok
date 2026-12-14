// Rewrites every generated file that is made from the source alone, in the order they read each other:
// the constants, the Rust's tables and wire (`UPDATE_PARITY`), the WASM, the Quest's copies of the
// browser's sky, engines and ground, and the wrist's atlas. Run `npm run regen` after any change the
// edit loop in AGENTS.md lists, then look at `git status` for what moved. The vehicle sheet and the
// models are left out: they need Blender or a long server test, and are run by hand.
import { execSync } from 'node:child_process'
import { dirname, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const client = resolve(dirname(fileURLToPath(import.meta.url)), '..')
const root = resolve(client, '..')

const steps: [string, string, string, Record<string, string>?][] = [
  ['constants', client, 'node scripts/gen-consts.ts'],
  ['tables, wire and looks', root, 'cargo test -q -p shared -p looks', { UPDATE_PARITY: '1' }],
  ['wasm', client, 'node scripts/build-wasm.ts'],
  [
    "the Quest's sky, engines and ground",
    client,
    'npx vitest run src/__tests__/quest-sky.spec.ts src/__tests__/quest-engines.spec.ts src/__tests__/quest-ground.spec.ts',
    { UPDATE_QUEST_SKY: '1', UPDATE_QUEST_ENGINES: '1', UPDATE_QUEST_GROUND: '1' },
  ],
  ["the wrist's atlas", root, 'cargo run -q -p vkengine --example atlas'],
]

for (const [what, cwd, command, env] of steps) {
  console.log(`\n== ${what}: ${command}`)
  execSync(command, { cwd, stdio: 'inherit', env: { ...process.env, ...env } })
}
console.log('\nregenerated; `git status` shows what changed')
