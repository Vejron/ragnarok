// Prints an `--extra` snippet for gpu-bench.mjs: `n` deer and stags, half each, standing in a band 15 to
// 150 m ahead of the camera within its view, half of them grazing. `static` poses them once, so only
// drawing them is timed; `noshadow` also stops them casting shadows; `nolod` draws every one with all
// its triangles, however far; `live` poses them and sends their bones again every frame, as the game
// does (docs/PEOPLE.md#herds).
//
//   node client/scripts/gpu-bench.mjs --world umea --views forest \
//     --extra "h2000=$(node client/scripts/herd-extra.mjs 2000)" --extra "live=$(node client/scripts/herd-extra.mjs 2000 live)"
const [n, mode] = [Number(process.argv[2]), process.argv[3] || 'static']
process.stdout.write(`(async () => {
  const m = await import('/src/render/animal.ts')
  const s = g.scene, c = s.camera, p = c.position
  c.updateWorldMatrix(true, false)
  const w = c.matrixWorld
  // The camera looks down its own -Z.
  const heading = Math.atan2(-w[8], -w[10])
  let seed = 12345
  const next = () => ((seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0) / 4294967296)
  const animals = []
  for (let i = 0; i < ${n}; i++) {
    const model = new m.AnimalModel(i % 2 ? 21 : 20)
    const d = 15 + Math.sqrt(next()) * 135, a = heading + (next() - 0.5) * 0.9
    const x = p.x + Math.sin(a) * d, z = p.z + Math.cos(a) * d
    const at = [x, s.groundAt(x, z), z], yaw = next() * 6.28, grazing = next() < 0.5
    model.update(at, yaw, grazing, 1 / 60)
    animals.push({ model, at, yaw, grazing })
  }
  const herds = [...m.animalHerds().values()]
  for (const herd of herds) { herd.coarsen(); s.scene.add(herd.root); herd.flush() }
  const levels = []
  if ('${mode}' === 'nolod') for (const herd of herds) herd.root.traverse((node) => { if (node.levels?.length) { levels.push([node, node.levels, node.shadowLevel]); node.levels = []; node.shadowLevel = 0 } })
  const casters = []
  if ('${mode}' === 'noshadow') for (const herd of herds) herd.root.traverse((node) => { if (node.castShadow) { node.castShadow = false; casters.push(node) } })
  const render = s.render
  if ('${mode}' === 'live') s.render = function (...args) {
    for (const a of animals) a.model.update(a.at, a.yaw, a.grazing, 1 / 60)
    for (const herd of herds) herd.flush()
    return render.apply(this, args)
  }
  return () => {
    s.render = render
    for (const node of casters) node.castShadow = true
    for (const [node, was, shadow] of levels) { node.levels = was; node.shadowLevel = shadow }
    for (const a of animals) a.model.dispose()
    for (const herd of herds) { herd.flush(); herd.root.removeFromParent() }
  }
})()`)
