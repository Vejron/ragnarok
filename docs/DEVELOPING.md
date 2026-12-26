# Developing

How to look at a bug in the game, and the steps some changes need that no test names for you. [AGENTS.md](../AGENTS.md) has the edit loop and the checks; [PERFORMANCE.md](PERFORMANCE.md) has how to measure the renderer and the main thread.

## Looking at a bug in the game

### Screenshots

The user's screenshots are in `shots/`. F2 in the game saves `shots/<world>-<x>_<z>-<time>.png` at the repo root (git-ignored), so when the user says they saved a screenshot, it is the newest file there. `node client/scripts/shot-info.mjs <png>` prints what it carries: the world, the time of day (`phase`), the camera, the player's position, and what the crosshair hit, with the building's tile and index.

### Players dropping, rejoining or reloading

"Out of step with the server" and "Connection lost" are read off the live server's log first. Each session ends in a `session ended`, `player left` and, for a rejoin, a `client rejoining why=…` line, and NETWORKING.md's [Debugging](NETWORKING.md#debugging-with-a-bad-network) says what their fields mean. The log is lost with the container at each deploy, so read it before deploying again:

```sh
set -a; . ./.env.local; set +a
ssh "$SSH_USER@$SSH_HOST" 'docker logs ragnarok 2>&1' | sed 's/\x1b\[[0-9;]*m//g' | grep -E 'client rejoining|player left|session ended' | tail -40
```

Then reproduce it locally on a bad network (`RAGNAROK_SIM_LATENCY_MS`, `_JITTER_MS`, `_LOSS`).

### A server that lags for everyone

The server says so itself: `tick load … over=n` in its log, every ten seconds of play, is what its ticks took, with a warning when any ran past the 16.7 ms a tick has. `target/release/loadtest --spawn worlds/<world>` fills a local server with fifty synthetic players to reproduce it ([SERVER-PERFORMANCE.md](SERVER-PERFORMANCE.md)); build it and the server with `--release`.

### Putting a shot-up world back

`scripts/reset-world.sh` (the server on this machine) or `scripts/reset-world.sh "$SSH_USER@$SSH_HOST"` (the live one) restores the world without restarting the server. Everyone is dropped and joins again; a page left open keeps the old damage until it is reloaded.

### Reproducing it in headless Chrome

Reproduce a bug before guessing at its cause:

```sh
cd client && VITE_WORLD_BASE=/worlds/<world>/ npx vite --port 5287 --strictPort   # in the background
"/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" --headless=new --enable-unsafe-webgpu \
  --use-angle=metal --remote-debugging-port=9333 --user-data-dir=<scratch dir> --window-size=1600,900 http://localhost:5287/
node scripts/cdp.mjs eval "<js>"     # runs in the page; prints at most 3000 characters
node scripts/cdp.mjs shot <out.png>  # a screenshot to read back
```

Port 5199 belongs to another of the user's projects. The game stays in SOLO, with no server behind it: the server only lets in pages from port 5173. The dev build exposes `window.__game`:

- Move the player with `__game.predictor.place(x, y, z)`. Aim the camera with `__game.input.yaw` and `.pitch`; a yaw of -π/2 looks along +x.
- Set the shot's time of day with `__game.scene.setTimeOfDay(phase)`. `?time=` does nothing in SOLO.
- Act on the world as the server would: `__game.view.chipped(x, y, z, damage)` dents a building, and `__game.view.carved([...])` takes cells out of it (`CarvedBuilding` in `net/messages.generated.ts`).
- Hide the "Click to play" panel before a screenshot, or it covers the middle of the view.
- To narrow a fault down, find a mesh by walking `__game.scene.scene` and switch it off, or its `receiveShadow`, and screenshot again.

To play it with a server, beside one that is already running, start a second on its own port with its own data (`RAGNAROK_PORT=8798 RAGNAROK_DATA=<scratch dir>`; `RAGNAROK_PARK=<kind>:<x>,<z>` parks a vehicle and `RAGNAROK_DROP_FROM=3` lands you at once). Have Vite's proxy fetch the certificate hash from port 8799, with a config of your own that merges `client/vite.config.ts`. Then start Chrome with `--host-resolver-rules="MAP localhost:5173 [::1]:5287, MAP 127.0.0.1:8698 127.0.0.1:8798"` and open `http://localhost:5173/`, which is then your Vite and your server. Headless Chrome takes no pointer lock: define `document.pointerLockElement` as `__game.input.element`, dispatch `pointerlockchange`, and set `__game.input`'s `yaw`, `pitch`, `aiming` and `firing`.

Stop Chrome, Vite and any server you started when you are done.

## Adding a field to the predicted soldier

Both clients predict the soldier with `client_core::predict::Predictor`; the browser runs it in the WASM (`crates/sim-wasm/src/predict.rs`) and reads `sim::Character` back as a `Soldier` of named fields. A new field of `Character` means all of these:

1. `Soldier` and its two `From`s in `crates/sim-wasm/src/predict.rs` (its round-trip test lists every field).
2. `CharacterState`, `stateOf` and `fillSoldier` in `client/src/sim/motor.ts`.
3. The starting state and `reconcile` in `client/src/game.ts`, and their twins in `crates/client-core/src/client.rs`. Reconcile must be able to rebuild the field from what the server replicates (a stance, a flag), or a correction cannot restore it.
4. The `CharacterState` literals in the specs, which `npm run type-check` names.

The predictor sets the sim's tick before each step it takes, so anything in the sim that reads the tick (waves do) sees the server's.
