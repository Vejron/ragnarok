# Map editor

A browser tool for choosing which part of the map the game is played on, and for placing spawn
points, vehicles, items, animals and squads of bots on it by hand. It is a Vue page
(`client/src/editor/`, opened as `/editor.html`) on top of a small Salvo API (`crates/editor`). The
editor never touches the game itself: it edits files under `worlds/<name>/` that the importer and the
server read.

```sh
cargo run -p editor          # API on 127.0.0.1:8700 (reads LM_USER/LM_PASS from .env.local)
cd client && npm run dev     # open http://localhost:5173/editor.html
```

The Vite dev server proxies `/api` to the editor API.

## Painting a world

The map is OpenStreetMap under a grid of 256 m tiles. Paint the tiles that should be part of the
world; the importer builds the smallest centred square that holds them, and only the painted tiles get
ground ([WORLD.md](WORLD.md#painting-a-world-in-the-map-editor)).

| Tool | Effect |
|---|---|
| Pan | Move and zoom the map. Hold Shift to paint while panning. |
| Paint | Click or drag to add tiles. The brush select sets the size. |
| Erase | Remove tiles. Shift or the right button erases with any tool. |

The World panel also sets what the importer is told, each applied the next time the world is
generated: the region (Sweden or France, whose grid and data the world is built from), the ground's
resolution (`cell`), winter and its groomed paths and open water, public transport (buses), and the
rivers' colour.

## Placing spawns, vehicles, items and animals

| Tool | Select | Placed |
|---|---|---|
| Spawn | none | A player spawn point. |
| Vehicle | vehicle kind and a facing (8 compass directions) | A vehicle at that spot, facing that way. |
| Item | item kind | A pickup at that spot. |
| Animal | animal kind (deer, stag) and herd size | A herd grazing about that spot, drawn with the 14 m circle it grazes in. |

- Click a painted tile to place a marker. Placing outside the painted tiles is refused.
- Shift or right-click removes the nearest marker of the current tool's kind. Markers cannot be
  dragged: remove and place again.
- Vehicles, items and animals are **only ever where they are placed**: the server puts none
  anywhere on its own. Only spawns have a fallback: placed spawns replace the generated spawn points.
- Vehicles that do not fit at their spot when the server starts are skipped, with a warning in the
  log.

## Squads of bots and tanks

Bots ([BOTS.md](BOTS.md)) are placed in **Scenario** mode (the sidebar's switch), as members of a
squad, with the Bot, Tank, Route and Pick tools. Each is drawn as a square in its squad's team colour
(a bot with its team number, a tank with a T and a dashed outline), and its route as a line in the same
colour.

| Tool | Click | Shift or right-click |
|---|---|---|
| Area | Place an area (a circle, 50 m to start with; set its radius in the panel). | |
| Bot | Add a bot to the picked squad on a painted tile. On a bot: pick it. | Remove the nearest bot or tank. |
| Tank | Add a tank to the picked squad, with its own crew of two bots besides the squad's. | Remove the nearest bot or tank. |
| Route | Add a waypoint to the picked bot's or tank's route. On the bot itself, its own spot goes in the route. | Remove the nearest bot or tank. |
| Pick | Pick a bot or tank, and its squad. | Remove the nearest bot or tank. |

A squad has one team, skill and loadout for all its bots; set them in the panel. Nothing is in the game
until a trigger spawns the squad (a trigger with **the scenario starts** does it at once). The scenario,
`scenario.json` beside `area.json`, holds the areas, squads and triggers; problems are listed before
saving, and deleting the world deletes the scenario too. A `battle` or a `front` in it is kept as it
stands, and so are the `airfields` in `area.json`: they are written by hand.
[GAME-MODES.md](GAME-MODES.md) has how to write one, and [BOTS.md](BOTS.md) the reference.

## Managing worlds

- **Save** writes `worlds/<name>/area.json` (the button shows `*` when there are unsaved changes).
  **New** starts an empty world, **Clear** empties the current one, **×** deletes a world.
- **Download** fills the importer's cache for the 2 km (8 × 8 tile) blocks the painted tiles lie in.
  The map shows which blocks are already cached.
- **Generate world** runs the release `osm-import --area` on the world and writes `world.msgpack` and
  its tiles next to `area.json`. A job panel shows the stage and download progress.
- **use** makes a generated world the active one (`worlds/active.json`). Restart the server and reload
  the game to play it.

## The world's file

`worlds/<name>/area.json` holds everything the editor authors. Positions are latitude and longitude, so
they survive the world being re-centred when tiles are added or removed:

```json
{
  "tiles":    [{ "gx": 0, "gy": 0 }],
  "cell":     1,
  "spawns":   [{ "lat": 63.8258, "lon": 20.2630 }],
  "vehicles": [{ "kind": 1, "lat": 63.8259, "lon": 20.2631, "yaw": 0.0 }],
  "items":    [{ "item": 2, "count": 1, "lat": 63.8257, "lon": 20.2629 }],
  "animals":  [{ "kind": 20, "lat": 63.8261, "lon": 20.2625, "count": 4 }]
}
```

- **`cell`** is the ground's resolution, metres between height samples: 1, 2 or 4 (new worlds take 1).
  Each makes a tile `2^k + 1` samples a side, which the client simplifies best; 1 m shows every ditch
  and bank. Without it the importer uses 4 m.
- **`region`**, **`theme`** (`"winter"`), **`groomed_paths`**, **`open_water`**, **`river_tint`**,
  **`tint_all_water`** and **`buses`** are the World panel's settings, each left out when off.
  `"buses": true` gives the world bus lines along its major roads, with stops and buses the server runs
  ([TRAFFIC.md](TRAFFIC.md)).
- **`ocad`**, **`ocad_shift`** and **`minimap_image`** are the importer's, which the page never sees and
  keeps as written ([WORLD.md](WORLD.md#orienteering-maps)).
- An animal herd's `count` is optional (4). A vehicle's `yaw` is in radians as the simulation counts it
  (0 faces north, positive turns left); the editor stores compass headings in 45° steps.

`area.json` and `scenario.json` are committed; the generated files are git-ignored. Placements are not
part of `world.msgpack`: the server reads `area.json` next to the manifest at start, so changing them
needs a save and a server restart, but **no "Generate world"**.

## API

All under `/api` on port 8700.

| Route | |
|---|---|
| `GET grid`, `GET cache`, `GET job` | Grid description, which blocks are cached, current job state. |
| `GET worlds` | List worlds, with whether each is generated and active. |
| `GET/PUT/DELETE worlds/{name}` | Read, save (tiles and placements) or delete a world. |
| `GET/PUT/DELETE worlds/{name}/scenario` | Read, save or delete its scenario. |
| `POST worlds/{name}/fetch` | Start downloading the world's blocks. |
| `POST worlds/{name}/generate` | Start generating the world. |
| `POST worlds/{name}/activate` | Make it the active world. |

## Code map

| | |
|---|---|
| `client/src/editor/Editor.vue`, `EditorMap.vue` | The page and its map: tools, markers, bot routes. |
| `client/src/editor/WorldPanel.vue`, `ScenarioPanel.vue`, `ToolPanel.vue`, `CachePanel.vue` | The side panels. |
| `client/src/editor/state.ts` | The page's state: the world, its placements, saving and activating. |
| `client/src/editor/placements.ts` | Placement types, vehicle and item kinds, bot teams and their colours, heading and yaw, nearest-marker lookup. |
| `client/src/editor/scenario.ts` | The scenario being edited and its checks. |
| `client/src/editor/api.ts` | Typed client for the API. |
| `crates/editor/src/main.rs` | The API, the job runner and the world files. |
| `crates/server/src/placements.rs` | Reads `area.json` at server start. |
| `crates/server/src/mechanics/vehicles.rs`, `pickups.rs`, `wildlife.rs` | Spawn the placed vehicles, items and herds. |
| `crates/server/src/scenario.rs` | Reads `scenario.json` and spawns its squads' bots; `mechanics/bots.rs` runs them. |
