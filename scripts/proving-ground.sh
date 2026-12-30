#!/usr/bin/env bash
# The proving ground: a small made-up world to try vehicles and new things on (docs/WORLD.md, "The proving
# ground"). Generates worlds/proving/ if it is not there, then runs the server on it; no downloads.
#   scripts/proving-ground.sh            play it (stop any other server first: it takes the same ports)
#   scripts/proving-ground.sh --remake   generate it anew first, after a change to crates/osm-import/src/proving.rs
# Then, in another terminal:
#   cd client && VITE_WORLD_BASE=/worlds/proving/ npm run dev
# RAGNAROK_PARK=<kind>:<x>,<z> parks another vehicle (metres; x to the east, z to the south).
set -euo pipefail
cd "$(dirname "$0")/.."

world=worlds/proving/world.msgpack
if [[ "${1:-}" == "--remake" || ! -f "$world" ]]; then
  cargo run --release -p osm-import -- --proving --out "$world"
fi
RAGNAROK_WORLD="$world" exec cargo run --release -p server
