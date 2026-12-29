// Generates the client's copies of the constants in `crates/shared/src` and of the layouts of the buffers
// `crates/sim-wasm` shares with the browser, the one place they are written down: each group of Rust files
// below becomes one `*.generated.ts`. A `pub mod name { ... }` of constants comes out as `NAME_*`. Run `npm run gen:consts` after editing the Rust; `--check` fails
// instead of writing, and the consts spec does the same, so a stale file cannot be committed.
import { readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname, relative, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const here = dirname(fileURLToPath(import.meta.url))
const CRATES = resolve(here, '../../crates')
const CLIENT = resolve(here, '../src')

export interface Group {
  /** The generated file, under `client/src`. */
  out: string
  /** The Rust files, under `crates/`. */
  sources: () => string[]
}

const files = (...names: string[]) => () => names

/** Every generated file and the Rust it is read from. Only top-level `pub const` lines are read. */
export const GROUPS: Group[] = [
  {
    out: 'sim/consts.generated.ts',
    sources: () => [
      'shared/src/consts.rs',
      'shared/src/cockpit.rs',
      ...readdirSync(resolve(CRATES, 'shared/src/vehicles')).filter((name) => name.endsWith('.rs')).sort().map((name) => `shared/src/vehicles/${name}`),
    ],
  },
  { out: 'net/protocol-consts.generated.ts', sources: files('shared/src/protocol.rs') },
  { out: 'sim/items-consts.generated.ts', sources: files('shared/src/items.rs') },
  { out: 'sim/armor-consts.generated.ts', sources: files('shared/src/armor.rs') },
  { out: 'sim/carve-consts.generated.ts', sources: files('shared/src/carve.rs') },
  { out: 'sim/construct-consts.generated.ts', sources: files('shared/src/construct.rs') },
  { out: 'sim/waves-consts.generated.ts', sources: files('shared/src/waves.rs') },
  { out: 'sim/wind-consts.generated.ts', sources: files('shared/src/wind.rs') },
  { out: 'sim/world-consts.generated.ts', sources: files('shared/src/world.rs') },
  // What the WASM writes and reads in its buffers, number by number.
  ...['lib', 'audible', 'cluster', 'flag', 'flinch', 'fold', 'mounted', 'others', 'people', 'titan'].map((name) => ({ out: `sim/layout/${name}.generated.ts`, sources: files(`sim-wasm/src/${name}.rs`) })),
]

/** A group's Rust files, as one text. */
export const rustSource = (group: Group) => group.sources().map((name) => readFileSync(resolve(CRATES, name), 'utf8')).join('\n')
export const outPath = (group: Group) => resolve(CLIENT, group.out)

const header = (group: Group) => `// GENERATED from crates/${group.sources().length > 3 ? `${group.sources()[0]} and the rest of its group` : group.sources().join(', ')} by scripts/gen-consts.ts. Do not edit:
// change the Rust and run \`npm run gen:consts\`.
`

interface Const {
  name: string
  deps: string[]
  code: string
  comment: string[]
  gap: boolean
}

const INTEGER = /^(?:u|i)(?:8|16|32|64|size)$/

/** Turns a Rust constant expression into a TypeScript one, or returns undefined if it is not plain numbers, constants and arithmetic. */
const translate = (expr: string, integer: boolean): { code: string; deps: string[] } | undefined => {
  let source = expr
    .replace(/\s+as\s+[A-Za-z0-9_]+/g, '')
    .replace(/(\d)_(?=\d)/g, '$1')
    .replace(/(\d(?:\.\d+)?(?:e-?\d+)?)(?:f32|f64|u8|u16|u32|u64|i8|i16|i32|i64|usize)\b/g, '$1')
    .replace(/\bstd::f32::consts::PI\b/g, 'Math.PI')
    .replace(/\bstd::f32::consts::TAU\b/g, '(Math.PI * 2)')
    .trim()
  const deps = [...source.matchAll(/\b[A-Z][A-Z0-9_]*\b/g)].map((m) => m[0])
  if (!/^[\w\s.+\-*/%()<>,[\]]*$/.test(source.replace(/Math\.PI/g, ''))) return undefined
  if (/[a-z]/.test(source.replace(/Math\.PI|\be-?\d|\d+e-?\d+|0x[0-9a-f]+/gi, '').replace(/\b[A-Z][A-Z0-9_]*\b/g, ''))) return undefined
  if (source.startsWith('[')) source += ' as const'
  else if (integer && source.includes('/')) source = `Math.trunc(${source})`
  return { code: source, deps }
}

const docOf = (lines: string[]): string[] => {
  if (lines.length === 0) return []
  if (lines.length === 1) return [`/** ${lines[0]} */`]
  return ['/**', ...lines.map((line) => (line ? ` * ${line}` : ' *')), ' */']
}

export const generateConsts = (group: Group, rust = rustSource(group)): string => {
  const consts: Const[] = []
  let docs: string[] = []
  let plain: string[] = []
  let gap = false
  // The `NAME_` of the `pub mod name {` being read, whose constants are indented one level, and the
  // names each module declares, which its constants refer to bare.
  let prefix = ''
  const inner = new Map<string, Set<string>>()
  for (const block of rust.matchAll(/^pub mod ([a-z_]+) \{\n([\s\S]*?)^\}/gm)) {
    inner.set(`${block[1]!.toUpperCase()}_`, new Set([...block[2]!.matchAll(/^ {4}pub const ([A-Z][A-Z0-9_]*):/gm)].map((m) => m[1]!)))
  }
  for (const raw of rust.split('\n')) {
    const line = raw.trim()
    const opened = raw.match(/^pub mod ([a-z_]+) \{$/)
    if (opened) {
      prefix = `${opened[1]!.toUpperCase()}_`
      docs = []
      plain = []
      continue
    }
    if (prefix && raw === '}') prefix = ''
    // A constant inside an `impl` or a test module belongs to it, not to the file.
    if (/^pub const /.test(line) && raw !== line && !(prefix && raw.startsWith('    pub const '))) {
      docs = []
      plain = []
      continue
    }
    if (line.startsWith('//!')) continue
    if (line.startsWith('///')) {
      docs.push(line.slice(3).replace(/^ /, ''))
      continue
    }
    if (line.startsWith('//')) {
      plain.push(line.slice(2).replace(/^ /, ''))
      continue
    }
    const match = line.match(/^pub const ([A-Z][A-Z0-9_]*):\s*(.+?)\s*=\s*(.+?);$/)
    if (match) {
      const [, bare, type, expr] = match as unknown as [string, string, string, string]
      const name = prefix + bare
      const own = inner.get(prefix)
      const translated = translate(own ? expr.replace(/\b[A-Z][A-Z0-9_]*\b/g, (dep) => (own.has(dep) ? prefix + dep : dep)) : expr, INTEGER.test(type))
      if (translated && !/^[(&]/.test(type)) {
        consts.push({
          name,
          deps: translated.deps,
          code: translated.code,
          comment: [...plain.map((text) => `// ${text}`), ...docOf(docs)],
          gap,
        })
      }
    }
    if (line === '') gap = true
    else if (match) gap = false
    docs = []
    plain = []
  }

  // Rust takes constants in any order; a `const` in TypeScript must be declared before it is read.
  const emitted = new Set<string>()
  const known = new Set(consts.map((c) => c.name))
  const pending = consts.filter((c) => c.deps.every((dep) => known.has(dep)))
  // A constant that reads one we could not translate is dropped, and so on down the chain.
  for (let changed = true; changed; ) {
    changed = false
    const names = new Set(pending.map((c) => c.name))
    for (let i = pending.length - 1; i >= 0; i--) {
      if (!pending[i]!.deps.every((dep) => names.has(dep))) {
        pending.splice(i, 1)
        changed = true
      }
    }
  }
  const out: string[] = []
  while (pending.length > 0) {
    const index = pending.findIndex((c) => c.deps.every((dep) => emitted.has(dep)))
    if (index < 0) throw new Error(`constants depend on each other: ${pending.map((c) => c.name).join(', ')}`)
    const [next] = pending.splice(index, 1)
    emitted.add(next!.name)
    if (next!.gap || next!.comment.length > 0) out.push('')
    out.push(...next!.comment, `export const ${next!.name} = ${next!.code}`)
  }
  return `${header(group)}${out.join('\n').replace(/\n{3,}/g, '\n\n')}\n`
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  let stale = false
  for (const group of GROUPS) {
    const next = generateConsts(group)
    if (process.argv.includes('--check')) {
      let current = ''
      try {
        current = readFileSync(outPath(group), 'utf8')
      } catch {}
      if (current !== next) {
        console.error(`${relative(process.cwd(), outPath(group))} is stale: run \`npm run gen:consts\``)
        stale = true
      }
    } else {
      writeFileSync(outPath(group), next)
    }
  }
  if (stale) process.exit(1)
}
