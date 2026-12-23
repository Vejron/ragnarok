import { Geometry, Mesh, type Material, type Node } from '@ragnarok/engine'
import { assetUrl } from '@/assets'
import { TEAM_BLUE, TEAM_RED } from '@/sim/consts'
import { STRIPS } from '@/sim/layout/flag.generated'
import { painted } from './lines'
import { MATTE, litMaterial } from './lit'
import { notSurface } from './hullmarks'
import { parsePaintedModel } from './models'

/** What a side of a battle is known by: its flag, whole and in the strips it ripples in, and its emblem, a disc a metre across. */
export interface Colours {
  flag: Geometry
  strips: readonly Geometry[]
  emblem: Geometry
}

/** What a battle is drawn with: the poles the flags fly from, each side's colours, and the materials painted by their picture. */
export interface BattleModel {
  pole: Geometry
  sides: ReadonlyMap<number, Colours>
  cloth: Material
  emblem: Material
}

let model: BattleModel | null = null

/** The parts of a battle's model, once it has loaded. */
export const battleModel = () => model

/** Every mesh under the node of `root` named `name`. */
function meshes(root: Node, name: string): Mesh[] {
  const found: Mesh[] = []
  root.getObjectByName(name)?.traverse((node) => {
    if (node instanceof Mesh) found.push(node)
  })
  if (!found.length) throw new Error(`battle.glb has no ${name}`)
  return found
}

/** Parses `battle.glb` (built by `tools/vehicles/build_battle.py`), its picture shared by every flag and emblem. */
export async function parseBattleModel(data: ArrayBuffer): Promise<BattleModel> {
  const root = await parsePaintedModel(data)
  const one = (name: string) => meshes(root, name)[0]!.geometry
  const map = meshes(root, 'emblem_blue')[0]!.material.map
  if (map) map.anisotropy = 4
  const colours = (side: string): Colours => ({ flag: one(`flag_${side}`), strips: Array.from({ length: STRIPS }, (_, n) => one(`flag_${side}_${n}`)), emblem: one(`emblem_${side}`) })
  // A disc lies a few millimetres over its plate, which far off is less than the depth can tell apart.
  const emblem = litMaterial({ name: 'emblem', map, ...MATTE, depthBias: 2, depthBiasSlope: 1 })
  notSurface(emblem)
  return (model = {
    pole: Geometry.merge(meshes(root, 'pole').map(({ geometry, material }) => painted(geometry, material.color.getHex()))),
    sides: new Map([[TEAM_BLUE, colours('blue')], [TEAM_RED, colours('red')]]),
    cloth: litMaterial({ name: 'flag', map }),
    emblem,
  })
}

export async function loadBattleModel(url = assetUrl('models/battle.glb')) {
  const response = await fetch(url)
  if (!response.ok) throw new Error(`could not load ${url}: ${response.status}`)
  await parseBattleModel(await response.arrayBuffer())
}
