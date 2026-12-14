#!/usr/bin/env bash
# Puts a running server's world back as it was when the server started: buildings whole, craters
# gone, vehicles where they were parked, scores at nought (docs/SERVER-PERFORMANCE.md#the-load-test). The server builds its
# world again from its files, without restarting; whoever is playing is dropped and joins again by
# themselves. A page left open keeps showing the damage it knew of until it is reloaded.
#
#   scripts/reset-world.sh              # the development server on this machine (RAGNAROK_PORT, else 8698)
#   scripts/reset-world.sh user@host    # the live one, in its container
set -euo pipefail

if [ $# -eq 0 ]; then
  port="${RAGNAROK_PORT:-8698}"
  # Only the game server listening on that port is signalled: SIGUSR1 ends a program that does not
  # expect it, so nothing is picked by its name alone.
  pid="$(lsof -nP -t -iUDP:"$port" | head -1 || true)"
  [ -n "$pid" ] || { echo "no server is listening on port $port here" >&2; exit 1; }
  name="$(ps -o comm= -p "$pid")"
  [ "$(basename "$name")" = server ] || { echo "port $port belongs to $name, not to a game server" >&2; exit 1; }
  kill -USR1 "$pid"
  echo "asked the server on port $port (pid $pid) to reset its world"
else
  ssh "$1" 'docker kill -s USR1 ragnarok >/dev/null'
  echo "asked the server on $1 to reset its world"
  ssh "$1" 'sleep 5; docker logs --tail 200 ragnarok 2>&1' | sed 's/\x1b\[[0-9;]*m//g' | grep -E 'world reset|could not be built' | tail -1 || echo "no word of it in the log yet"
fi
