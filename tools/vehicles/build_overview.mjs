// Builds the vehicle overview page, client/public/vehicles/index.html (served at /vehicles/ and linked
// from the settings page), from docs/vehicles/vehicles.json (written by
// `VEHICLE_SHEET=1 cargo test -p server -- writes_the_vehicle_sheet`) and the pictures in
// client/public/vehicles/img/ (rendered by tools/vehicles/render_overview.py). See docs/VEHICLES.md#the-vehicle-overview.
//
//   node tools/vehicles/build_overview.mjs

import { readFileSync, writeFileSync, existsSync } from 'node:fs'
import { execSync } from 'node:child_process'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = join(dirname(fileURLToPath(import.meta.url)), '..', '..')
const sheet = JSON.parse(readFileSync(join(root, 'docs/vehicles/vehicles.json'), 'utf8'))

const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c])
const num = (x, digits = 0) => (x == null ? '—' : Number(x).toLocaleString('en-GB', { maximumFractionDigits: digits, minimumFractionDigits: 0 }))
const kmh = (ms) => (ms > 0 ? `${num(ms * 3.6)} km/h` : '—')
const mass = (kg) => (kg >= 1000 ? `${num(kg / 1000, kg >= 100000 ? 0 : 1)} t` : `${num(kg)} kg`)
const metres = (m) => `${num(m, 1)} m`
const secs = (s) => `${num(s, s < 1 ? 2 : 1)} s`
const slug = (s) => s.toLowerCase().replace(/[^a-z0-9]+/g, '-')

const PILOTED = new Set(['Rotor', 'Wing', 'Delta wing', 'Quadcopter', 'Missile'])

function seatName(v, seat) {
  if (seat === 0) return PILOTED.has(v.lift) ? 'Pilot' : v.lift === 'Legs' ? 'Pilot' : v.seats === 1 && v.mounts.length ? 'Crew' : 'Driver'
  if (v.mountSeat === seat) return `Roof gunner (seat ${seat})`
  return v.mounts.some((m) => m.seat === seat) ? `Gunner (seat ${seat})` : `Seat ${seat}`
}

function penText(p) {
  if (!p || (p.near === 0 && p.far === 0)) return '—'
  const kind = p.kind === 'Ball' ? 'ball' : p.kind === 'Ap' ? 'AP' : p.kind === 'He' ? 'HE' : p.kind.toLowerCase()
  const range = p.near === p.far ? `${num(p.near)} mm` : `${num(p.near)}→${num(p.far)} mm @ ${num(p.farM)} m`
  return `${range} <span class="dim">${kind}, ${num(p.calibre, 1)} mm</span>`
}

function aimText(a) {
  const pitch = a.pitch ? `elev ${num(a.pitch[0])}° to ${num(a.pitch[1])}°` : ''
  switch (a.type) {
    case 'fixed': return 'Fixed forward'
    case 'converge': return `Fixed forward, crossing at ${a.at} m`
    case 'turret': return `Turret, 360° at ${num(a.slew)}°/s; ${pitch}`
    case 'launcher': return `360° at ${num(a.slew)}°/s, only standing still; ${pitch}`
    case 'bore': return `Hull-laid; ${pitch}`
    case 'mount': return `${a.yawLimit == null ? '360°' : `±${num(a.yawLimit)}°${a.centre ? ` about ${num(a.centre)}°` : ''}`}; ${pitch}`
    case 'pintle': return `±${num(a.yawLimit)}° of turret; ${pitch}`
    case 'lob': return `Indirect, ${num(a.minRange)}–${num(a.maxRange)} m`
    default: return a.type
  }
}

function damageText(f) {
  if (f.type === 'bullet' || f.type === 'beam') {
    return `${f.damage} <span class="dim">soldier</span> · ${f.vehicleDamage} <span class="dim">vehicle</span> · ${f.planeDamage} <span class="dim">aircraft</span>`
  }
  if (f.rounds) {
    return f.rounds
      .filter((r) => r.blastDamage != null)
      .map((r) => `${esc(r.name)}: ${num(r.blastDamage)} <span class="dim">within ${num(r.blastRadius, 1)} m</span>`)
      .join('<br>') || '—'
  }
  return '—'
}

function rangeText(f) {
  if (f.range) return `${num(f.range)} m`
  if (f.rounds?.[0]?.range) return `${num(f.rounds[0].range)} m`
  if (f.type === 'rocket') return `${secs(f.rangeS)} of flight <span class="dim">(leaves at ${num(f.speed)} m/s, then accelerates)</span>`
  if (f.speed && f.rangeS) return `~${num(f.speed * f.rangeS)} m <span class="dim">(${num(f.speed)} m/s)</span>`
  return '—'
}

function ammoText(m) {
  if (!m.ammo) return '∞'
  const how = { regrow: 'regrows', reload: 'reloads' }[m.ammo.refill]
  return `${m.ammo.full} <span class="dim">${how} ${secs(m.ammo.refillS)}</span>`
}

function weapons(v) {
  if (v.drone) {
    const d = v.drone
    return `<div class="weapon"><h4>Warhead <span class="dim">it is the weapon</span></h4>${dl([
      ['Damage', `${num(d.damage)} <span class="dim">within ${num(d.blastRadius, 1)} m</span>`],
      ['Control range', `${num(d.range)} m`],
      ['Flight time', secs(d.flightS)],
    ])}</div>`
  }
  if (!v.mounts.length) {
    return v.crewGuns ? '<p class="note">No mounted weapons. Passengers can fire their own guns.</p>' : '<p class="note">Unarmed.</p>'
  }
  const rows = v.mounts.map((m) => {
    const f = m.fire
    const extra = []
    if (f.type === 'beam') extra.push(`charge ${secs(f.charge)}, burns ${secs(f.burn)}, recovers ${secs(f.recover)}`)
    if (f.type === 'salvo') extra.push(`${f.count} per salvo`)
    if (f.rounds?.length > 1) extra.push(`ammo: ${f.rounds.map((r) => esc(r.name)).join(' / ')}`)
    if (m.jamRounds) extra.push(`jams after ${num(m.jamRounds)} rounds`)
    if (m.needs.length) extra.push(`needs ${m.needs.join(', ')}`)
    if (m.sight) extra.push('gun sight')
    const pen = f.pen ? penText(f.pen) : f.rounds ? f.rounds.map((r) => (r.pen ? penText(r.pen) : '—')).join('<br>') : '—'
    const rows = [
      ['Rate', m.rpm ? `${num(m.rpm)} rpm` : '—'],
      ['Damage', damageText(f)],
      ['Penetration', pen],
      ['Range', rangeText(f)],
      ['Ammo', ammoText(m)],
      ['Aim', aimText(m.aim)],
    ]
    if (extra.length) rows.push(['Notes', extra.join(' · ')])
    return `<div class="weapon"><h4>${esc(f.name)} <span class="dim">${esc(seatName(v, m.seat))}</span></h4>${dl(rows.filter(([, val]) => val !== '—'))}</div>`
  })
  return rows.join('')
}

function armour(v) {
  const plates = v.armor.plates.map((p) => {
    const what = p.glass ? 'glass' : p.slit ? 'slit' : `${num(p.mm)} mm`
    const slope = p.slope ? `, ${num(p.slope)}° slope` : ''
    const weak = p.weak > 1 ? `, weak spot: ${num(p.weak)}× harm` : ''
    return `<tr><th scope="row">${esc(p.name)}</th><td>${esc(p.on)}</td><td>${p.face ?? 'all'}</td><td class="num">${what}</td><td class="dim">ricochet &gt; ${num(p.ricochet)}°${slope}${weak}</td></tr>`
  })
  const modules = v.armor.modules.length
    ? `<h4>Internal modules</h4><ul class="chips">${v.armor.modules.map((m) => `<li>${esc(m.part)}${m.turret ? ' <span class="dim">(turret)</span>' : ''} <b>${m.hp ? `${m.hp} hp` : ''}</b></li>`).join('')}</ul>`
    : ''
  const canvas = v.armor.canvas ? '<p class="note">Canvas and wood: machine-gun rounds tear through it.</p>' : ''
  return `${canvas}<div class="scroll"><table><thead><tr><th>Plate</th><th>On</th><th>Face</th><th>Thickness</th><th></th></tr></thead><tbody>${plates.join('')}</tbody></table></div>${modules}`
}

function mobility(v) {
  const rows = [
    ['Moves by', esc(v.lift)],
    ['Top speed', `${kmh(v.topSpeed)} <span class="dim">${num(v.topSpeed, 1)} m/s</span>`],
  ]
  if (v.boostSpeed && v.boostSpeed !== 1) rows.push(['Boost', `×${num(v.boostSpeed, 2)} speed`])
  if (v.airframe) rows.push(['Flight', `stalls under ${kmh(v.airframe.stall)}, cruises ${kmh(v.airframe.cruise)}${v.airframe.floats ? ', lands on water' : ''}`])
  if (v.rotor) rows.push(['Rotor', `${metres(v.rotor.radius)} radius, ceiling ${num(v.rotor.ceiling)} m`])
  if (v.gait) rows.push(['Legs', `turns ${num(v.gait.turnRateDeg)}°/s${v.gait.jets ? ', jump jets' : ''}`])
  if (v.swim) rows.push(['Afloat', kmh(v.swim)])
  if (v.lift === 'Wheels' && v.engineForce) rows.push(['Engine', `${num(v.engineForce / 1000, 1)} kN, ${v.drive.toLowerCase()}-wheel drive`])
  if (v.turnRateDeg) rows.push(['Pivot turn', `${num(v.turnRateDeg)}°/s`])
  if (v.fuel) rows.push(['Fuel', `${num(v.fuel)} s of running`])
  rows.push(['Size', `${metres(v.length)} × ${metres(v.width)} × ${metres(v.height)} <span class="dim">L × W × hull H</span>`])
  rows.push(['Mass', `${mass(v.mass)}`])
  return dl(rows)
}

function crew(v) {
  const rows = [
    ['Seats', v.seats],
    ['Crew', esc(v.crew)],
    ['Hull', `${v.hp} hp`],
  ]
  if (v.turretHp) rows.push(['Turret', `${v.turretHp} hp <span class="dim">before it is blown off</span>`])
  if (v.doors.length) rows.push(['Doors', v.doors.map((d) => `seat ${d.seat}: ${d.hp} hp`).join(', ')])
  if (v.carWheels) rows.push(['Wheels', 'can be bent and shot off'])
  if (v.crewGuns) rows.push(['Passengers', 'fire their own guns'])
  return dl(rows)
}

const dl = (rows) => `<dl>${rows.map(([k, val]) => `<dt>${k}</dt><dd>${val}</dd>`).join('')}</dl>`

function picture(v) {
  if (v.model && existsSync(join(root, `client/public/vehicles/img/${v.slug}.webp`))) {
    return `<img src="img/${v.slug}.webp" alt="${esc(v.name)}" loading="lazy" width="720" height="405">`
  }
  // No model: its hull's side outline to scale, as the game draws it in code.
  const scale = Math.min(520 / v.length, 200 / Math.max(v.height, 0.3))
  const w = v.length * scale
  const h = Math.max(v.height * scale, 6)
  return `<svg viewBox="0 0 720 405" role="img" aria-label="${esc(v.name)} outline"><rect x="${(720 - w) / 2}" y="${(405 - h) / 2}" width="${w}" height="${h}" rx="6" class="hull"/><text x="360" y="${(405 + h) / 2 + 36}" text-anchor="middle">${metres(v.length)} long · drawn in code</text></svg>`
}

function thickest(v) {
  const mm = v.armor.plates.filter((p) => !p.slit && !p.glass).map((p) => p.mm)
  return mm.length ? Math.max(...mm) : 0
}

function card(v) {
  const armed = v.drone ? 'Warhead' : v.mounts.length ? v.mounts.map((m) => m.fire.name).filter((n, i, a) => a.indexOf(n) === i).join(', ') : 'No mounted weapons'
  return `<article class="card" id="${v.slug}" data-name="${esc(`${v.name} ${v.slug} ${v.archetype} ${armed}`.toLowerCase())}">
  <div class="pic">${picture(v)}</div>
  <div class="body">
    <header><h3>${esc(v.name)}</h3><span class="tag">${esc(v.lift)}</span></header>
    <p class="arms">${esc(armed)}</p>
    <ul class="keys">
      <li><b>${v.hp}</b><span>HP</span></li>
      <li><b>${v.topSpeed > 0 ? num(v.topSpeed * 3.6) : '—'}</b><span>km/h</span></li>
      <li><b>${mass(v.mass)}</b><span>mass</span></li>
      <li><b>${v.seats}</b><span>seats</span></li>
      <li><b>${num(thickest(v))}</b><span>mm max</span></li>
    </ul>
    <details open><summary>Weapons</summary>${weapons(v)}</details>
    <details><summary>Armour</summary>${armour(v)}</details>
    <details><summary>Mobility &amp; size</summary>${mobility(v)}</details>
    <details><summary>Health &amp; crew</summary>${crew(v)}</details>
  </div>
</article>`
}

let commit = ''
try {
  commit = execSync('git rev-parse --short HEAD', { cwd: root }).toString().trim()
} catch {}

const sections = sheet.archetypes.map((a) => {
  const vs = sheet.vehicles.filter((v) => v.archetype === a)
  return `<section id="${slug(a)}"><h2>${esc(a)} <span class="count">${vs.length}</span></h2><div class="grid">${vs.map(card).join('\n')}</div></section>`
})

const html = `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Ragnarok Vehicles</title>
<style>
:root {
  --bg: #f4f2ec; --panel: #fffdf8; --ink: #1d1f1c; --dim: #6b6d66; --line: #dedad0; --accent: #5b6440; --accent-ink: #fff;
  --pic: linear-gradient(160deg, #e9e6dc, #d9d5c8); --hull: #b9b4a5;
}
@media (prefers-color-scheme: dark) {
  :root:not([data-theme="light"]) {
    --bg: #161714; --panel: #1f201c; --ink: #e9e7e0; --dim: #9a9b92; --line: #33352f; --accent: #a3ad7e; --accent-ink: #161714;
    --pic: linear-gradient(160deg, #2a2c26, #1d1e1a); --hull: #4a4c43;
  }
}
:root[data-theme="dark"] {
  --bg: #161714; --panel: #1f201c; --ink: #e9e7e0; --dim: #9a9b92; --line: #33352f; --accent: #a3ad7e; --accent-ink: #161714;
  --pic: linear-gradient(160deg, #2a2c26, #1d1e1a); --hull: #4a4c43;
}
* { box-sizing: border-box; }
body { margin: 0; background: var(--bg); color: var(--ink); font: 15px/1.45 system-ui, -apple-system, "Segoe UI", sans-serif; }
.top { position: sticky; top: 0; z-index: 2; background: color-mix(in srgb, var(--bg) 92%, transparent); backdrop-filter: blur(8px); border-bottom: 1px solid var(--line); }
.top .inner { max-width: 1400px; margin: 0 auto; padding: 12px 16px; display: flex; flex-wrap: wrap; gap: 10px 16px; align-items: center; }
h1 { margin: 0; font-size: 20px; letter-spacing: .02em; }
.back { color: var(--dim); font-size: 13px; text-decoration: none; }
.back:hover { color: var(--ink); }
nav { display: flex; flex-wrap: wrap; gap: 6px; flex: 1; }
nav a { color: var(--ink); text-decoration: none; padding: 3px 10px; border: 1px solid var(--line); border-radius: 999px; font-size: 13px; background: var(--panel); }
nav a:hover { border-color: var(--accent); }
input[type=search] { padding: 6px 10px; border-radius: 8px; border: 1px solid var(--line); background: var(--panel); color: var(--ink); font: inherit; width: 220px; max-width: 100%; }
main { max-width: 1400px; margin: 0 auto; padding: 8px 16px 48px; }
section { scroll-margin-top: 110px; }
h2 { font-size: 22px; margin: 32px 0 12px; display: flex; align-items: baseline; gap: 8px; }
.count { font-size: 13px; color: var(--dim); font-weight: 500; }
.grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(100%, 420px), 1fr)); gap: 16px; }
.card { background: var(--panel); border: 1px solid var(--line); border-radius: 12px; overflow: hidden; display: flex; flex-direction: column; scroll-margin-top: 110px; }
.pic { background: var(--pic); aspect-ratio: 16 / 9; }
.pic img, .pic svg { width: 100%; height: 100%; display: block; object-fit: contain; }
.pic .hull { fill: var(--hull); }
.pic text { fill: var(--dim); font-size: 20px; }
.body { padding: 14px 16px 10px; }
.body header { display: flex; align-items: center; gap: 10px; justify-content: space-between; }
h3 { margin: 0; font-size: 19px; }
.tag { font-size: 12px; padding: 2px 8px; border-radius: 999px; background: var(--accent); color: var(--accent-ink); white-space: nowrap; }
.arms { margin: 2px 0 10px; color: var(--dim); font-size: 13px; }
.keys { list-style: none; margin: 0 0 8px; padding: 0; display: grid; grid-template-columns: repeat(5, minmax(0, 1fr)); gap: 6px; }
.keys li { border: 1px solid var(--line); border-radius: 8px; padding: 6px 4px; text-align: center; }
.keys b { display: block; font-size: 16px; font-variant-numeric: tabular-nums; }
.keys span { font-size: 11px; color: var(--dim); text-transform: uppercase; letter-spacing: .05em; }
details { border-top: 1px solid var(--line); }
summary { cursor: pointer; padding: 8px 0; font-weight: 600; font-size: 14px; }
details[open] summary { padding-bottom: 4px; }
details > :last-child { margin-bottom: 12px; }
.scroll { overflow-x: auto; }
table { border-collapse: collapse; width: 100%; font-size: 13px; }
th, td { text-align: left; vertical-align: top; padding: 5px 8px 5px 0; border-bottom: 1px solid var(--line); }
thead th { font-size: 11px; text-transform: uppercase; letter-spacing: .05em; color: var(--dim); font-weight: 600; }
tbody th { font-weight: 600; min-width: 110px; }
td.num { font-variant-numeric: tabular-nums; white-space: nowrap; }
.dim { color: var(--dim); font-weight: 400; font-size: 12px; }
h4 { margin: 10px 0 6px; font-size: 12px; text-transform: uppercase; letter-spacing: .05em; color: var(--dim); }
.chips { list-style: none; padding: 0; margin: 0; display: flex; flex-wrap: wrap; gap: 6px; font-size: 12px; }
.chips li { border: 1px solid var(--line); border-radius: 6px; padding: 2px 8px; }
dl { display: grid; grid-template-columns: max-content minmax(0, 1fr); gap: 4px 14px; margin: 4px 0 12px; font-size: 13px; }
dt { color: var(--dim); }
dd { margin: 0; overflow-wrap: anywhere; }
.weapon h4 { text-transform: none; letter-spacing: 0; font-size: 14px; color: var(--ink); margin: 8px 0 2px; }
.weapon + .weapon { border-top: 1px dashed var(--line); }
.note { font-size: 13px; color: var(--dim); margin: 4px 0 12px; }
footer { overflow-wrap: anywhere; max-width: 1400px; margin: 0 auto; padding: 0 16px 32px; color: var(--dim); font-size: 12px; }
.hidden { display: none; }
@media (max-width: 720px) {
  nav { flex-basis: 100%; flex-wrap: nowrap; overflow-x: auto; }
  nav a { white-space: nowrap; }
  input[type=search] { width: 100%; }
}
@media (max-width: 520px) {
  .keys b { font-size: 14px; }
  .keys span { font-size: 10px; }
}
</style>
</head>
<body>
<div class="top"><div class="inner">
  <h1>Ragnarok vehicles</h1>
  <a class="back" href="../settings.html">Settings</a>
  <nav>${sheet.archetypes.map((a) => `<a href="#${slug(a)}">${esc(a)}</a>`).join('')}</nav>
  <input type="search" id="filter" placeholder="Filter by name or weapon…" aria-label="Filter vehicles">
</div></div>
<main>
${sections.join('\n')}
</main>
<footer>${sheet.vehicles.length} vehicles. Generated from <code>crates/shared</code> by <code>tools/vehicles/build_overview.mjs</code>${commit ? ` at ${commit}` : ''}. Damage is in hit points.</footer>
<script>
const filter = document.getElementById('filter')
function apply() {
  const q = filter.value.trim().toLowerCase()
  for (const card of document.querySelectorAll('.card')) card.classList.toggle('hidden', q !== '' && !card.dataset.name.includes(q))
  for (const section of document.querySelectorAll('section')) section.classList.toggle('hidden', !section.querySelector('.card:not(.hidden)'))
}
filter.addEventListener('input', apply)
// ?q=tank opens the page filtered.
filter.value = new URLSearchParams(location.search).get('q') ?? ''
apply()
</script>
</body>
</html>
`

writeFileSync(join(root, 'client/public/vehicles/index.html'), html)
console.log(`wrote client/public/vehicles/index.html: ${sheet.vehicles.length} vehicles`)
