/** Things placed by hand in the editor, saved in the world's `area.json` as latitude/longitude. */
export interface Spawn {
  lat: number
  lon: number
}
export interface PlacedVehicle {
  kind: number
  lat: number
  lon: number
  /** Radians, as the simulation counts them: 0 faces north (-Z), positive turns left. */
  yaw: number
}
export interface PlacedItem {
  item: number
  count: number
  lat: number
  lon: number
}
/** A bot, as BOTS.md describes it: where it lives, its team and skill, and the waypoints it walks round. */
export interface PlacedBot {
  lat: number
  lon: number
  /** 1 and up: bots on the same team leave each other alone. */
  team: number
  /** 0 (a raw recruit) to 1 (a marksman). */
  skill: number
  /** Walked in order, looping. Empty: it makes up a loop near home. Only its own spot: it stands guard. */
  route: Spawn[]
}
/** A herd of wild animals grazing about a spot. */
export interface PlacedAnimal {
  kind: number
  lat: number
  lon: number
  count: number
}
export interface Placements {
  spawns: Spawn[]
  vehicles: PlacedVehicle[]
  items: PlacedItem[]
  bots: PlacedBot[]
  animals: PlacedAnimal[]
}

/** The `KIND_*` ids of crates/shared/src/protocol.rs that are vehicles. */
export const VEHICLE_KINDS: { kind: number; name: string; icon: string }[] = [
  { kind: 1, name: 'Jeep', icon: 'J' },
  { kind: 4, name: 'Sports car', icon: 'S' },
  { kind: 10, name: 'Gullwing', icon: 'G' },
  { kind: 57, name: 'Sentinel', icon: 'R' },
  { kind: 2, name: 'Tank', icon: 'T' },
  { kind: 8, name: 'Strv', icon: 'V' },
  { kind: 28, name: 'Strf 90', icon: 'I' },
  // Every letter is taken: a star, for the heaviest tank.
  { kind: 56, name: 'Strv 122', icon: '★' },
  { kind: 3, name: 'Helicopter', icon: 'H' },
  // Every letter is taken, and a cross says it better. It wants twelve metres clear for its rotor and tail.
  { kind: 37, name: 'Air ambulance', icon: '+' },
  { kind: 58, name: 'Police helicopter', icon: 'X' },
  { kind: 6, name: 'Plane', icon: 'P' },
  // Afloat where it is placed on open water, on its wheels anywhere else.
  { kind: 27, name: 'Seaplane', icon: 'F' },
  // It stands on its panels' lower edges: give it room either side.
  { kind: 59, name: 'Ion', icon: '◎' },
  { kind: 60, name: 'Anvil', icon: '◆' },
  { kind: 7, name: 'Walker', icon: 'W' },
  { kind: 12, name: 'Hen', icon: 'E' },
  { kind: 16, name: 'Tupp', icon: 'U' },
  // Fifty metres high: it wants open ground to stand on.
  { kind: 30, name: 'Titan', icon: 'Y' },
  { kind: 9, name: 'Mortar', icon: 'M' },
  { kind: 14, name: 'Pak 38', icon: 'K' },
  { kind: 17, name: 'Snowmobile', icon: 'N' },
  // For the ski slopes: it slides down them fast and creeps back up.
  { kind: 29, name: 'Snowracer', icon: 'Z' },
  { kind: 22, name: 'Golf cart', icon: 'G' },
  { kind: 23, name: 'Technical', icon: 'Q' },
  // Every letter is taken: its slow-vehicle triangle says it.
  { kind: 38, name: 'EPA traktor', icon: '▲' },
  // The period cars: every letter is taken, so they are numbered.
  { kind: 40, name: 'Saab 900 Turbo', icon: '0' },
  { kind: 41, name: 'Saab 9000', icon: '1' },
  { kind: 42, name: 'Volvo 240', icon: '2' },
  { kind: 43, name: 'Volvo 740', icon: '3' },
  { kind: 44, name: 'Golf GTI', icon: '4' },
  { kind: 45, name: 'VW Transporter', icon: '5' },
  { kind: 46, name: 'Opel Kadett', icon: '6' },
  { kind: 47, name: 'Opel Omega', icon: '7' },
  { kind: 48, name: 'Ford Sierra', icon: '8' },
  { kind: 49, name: 'Ford Escort', icon: '9' },
  // Every letter and digit is taken: a star for the police, hollow for their van, and a heart for the ambulance, the air ambulance having the cross.
  { kind: 50, name: 'Police car', icon: '★' },
  { kind: 51, name: 'Ambulance', icon: '♥' },
  { kind: 54, name: 'Police van', icon: '☆' },
  // Parked, with nobody driving it: the buses that run a world's lines come with the lines.
  { kind: 31, name: 'Bus', icon: 'O' },
  { kind: 32, name: 'Pbv 302', icon: 'A' },
  { kind: 33, name: 'AMV mortar', icon: 'C' },
  // Her guns come with her. Only on open water, in summer.
  { kind: 18, name: 'Pirate ship', icon: 'X' },
  // Only on open water deep enough to dive in.
  { kind: 25, name: 'Submarine', icon: 'B' },
  // Only on open water.
  { kind: 34, name: 'Stridsbåt 90', icon: 'L' },
  // Only on open water: it runs the rivers, rapids and all.
  { kind: 35, name: 'Raft', icon: 'D' },
]

/** The `KIND_*` ids of crates/shared/src/consts.rs that are wild animals, and the herd each comes in by default. */
export const ANIMAL_KINDS: { kind: number; name: string; icon: string; count: number }[] = [
  { kind: 20, name: 'Deer', icon: 'D', count: 4 },
  { kind: 21, name: 'Stag', icon: 'A', count: 1 },
]
/** How far a herd grazes from its spot, metres: `DEER_HERD_RADIUS` in consts.rs. */
export const HERD_RADIUS = 14

/** The `ITEM_*` ids of crates/shared/src/items.rs. */
export const ITEM_KINDS: { item: number; name: string; count: number }[] = [
  { item: 1, name: 'Revolver', count: 1 },
  { item: 2, name: 'AK5', count: 1 },
  { item: 5, name: 'Sniper', count: 1 },
  { item: 7, name: 'Shotgun', count: 1 },
  { item: 3, name: 'Grenade', count: 2 },
  { item: 4, name: 'Bandage', count: 2 },
  { item: 6, name: 'Golden egg', count: 1 },
  { item: 8, name: 'FPV drone', count: 1 },
  { item: 9, name: 'Loitering drone', count: 1 },
  { item: 10, name: 'Flare gun', count: 2 },
  { item: 11, name: 'Bricks', count: 1 },
  { item: 12, name: 'Carl Gustaf', count: 3 },
  { item: 13, name: 'AT rifle', count: 1 },
  { item: 14, name: 'Driver', count: 1 },
  { item: 15, name: 'Putter', count: 1 },
  { item: 16, name: 'Driver disc', count: 1 },
  { item: 17, name: 'Putter disc', count: 1 },
]

/** The teams a bot can be put on, and the colour each is drawn in. */
export const BOT_TEAMS: { team: number; colour: string }[] = [
  { team: 1, colour: '#7b1fa2' },
  { team: 2, colour: '#00838f' },
  { team: 3, colour: '#ef6c00' },
  { team: 4, colour: '#558b2f' },
]
export const DEFAULT_SKILL = 0.5

export const teamColour = (team: number): string => BOT_TEAMS.find((t) => t.team === team)?.colour ?? '#555'

/** What a bot's route makes it do, in a few words. */
export function routeSummary(bot: PlacedBot): string {
  if (!bot.route.length) return 'makes up its own loop near home'
  if (isGuard(bot)) return 'stands guard at home'
  return `walks ${bot.route.length} waypoint${bot.route.length === 1 ? '' : 's'}`
}

/** Whether the route is just its own spot. */
export const isGuard = (bot: PlacedBot): boolean => bot.route.length === 1 && bot.route[0]!.lat === bot.lat && bot.route[0]!.lon === bot.lon

/**
 * The lines that show a bot's route: from home to the first waypoint (`lead`), and round the
 * waypoints back to the first (`loop`). Either is empty when there is nothing to draw.
 */
export function routeLines(bot: PlacedBot): { lead: [number, number][]; loop: [number, number][] } {
  const points = bot.route.map((p): [number, number] => [p.lat, p.lon])
  const first = points[0]
  if (!first || isGuard(bot)) return { lead: [], loop: [] }
  const atHome = first[0] === bot.lat && first[1] === bot.lon
  return { lead: atHome ? [] : [[bot.lat, bot.lon], first], loop: points.length > 1 ? [...points, first] : [] }
}

export const HEADINGS = ['N', 'NE', 'E', 'SE', 'S', 'SW', 'W', 'NW'] as const

/** A compass heading index (0 = north, clockwise, 45° each) as the simulation's yaw. */
export const yawOf = (heading: number): number => (heading === 0 ? 0 : -(heading * Math.PI) / 4)

/** The compass heading index nearest a yaw. */
export const headingOf = (yaw: number): number => (((Math.round((-yaw * 4) / Math.PI) % 8) + 8) % 8)

export const emptyPlacements = (): Placements => ({ spawns: [], vehicles: [], items: [], bots: [], animals: [] })

/** Index of the point nearest `(x, y)` within `reach`, or -1. */
export function nearest(points: { x: number; y: number }[], x: number, y: number, reach: number): number {
  let best = -1
  let bestDistance = reach
  points.forEach((p, i) => {
    const d = Math.hypot(p.x - x, p.y - y)
    if (d <= bestDistance) {
      best = i
      bestDistance = d
    }
  })
  return best
}
