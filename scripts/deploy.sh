#!/usr/bin/env bash
# Build locally, ship the image over SSH and swap the container on the VPS.
# Usage: DOMAIN=game.example.com scripts/deploy.sh user@host
# Optional: WORLD_DIR (a world directory to ship instead of client/public, e.g. client/public/dev), REMOTE_ACME_DIR,
#   REMOTE_DATA_DIR (accounts and their statistics), GOOGLE_CLIENT_ID (turns on Google sign-in, ACCOUNTS.md), PLATFORM, HEALTH_TIMEOUT, CARGO_JOBS, SSH_OPTS, ACME_STAGING=1
set -euo pipefail

HOST="${1:-${DEPLOY_HOST:-}}"
DOMAIN="${DOMAIN:-}"
REMOTE_ACME_DIR="${REMOTE_ACME_DIR:-/var/lib/ragnarok/acme}"
REMOTE_DATA_DIR="${REMOTE_DATA_DIR:-/var/lib/ragnarok/data}"
GOOGLE_CLIENT_ID="${GOOGLE_CLIENT_ID:-}"
PLATFORM="${PLATFORM:-linux/amd64}"
HEALTH_TIMEOUT="${HEALTH_TIMEOUT:-120}"
CARGO_JOBS="${CARGO_JOBS:-4}"
SSH_OPTS="${SSH_OPTS:-}"
NAME=ragnarok
IMAGE="$NAME:$(git rev-parse --short HEAD)"
STAMP="$(date +%Y%m%d%H%M%S)"
WORLD_DIR="${WORLD_DIR:-client/public}"

[[ -n "$HOST" ]] || { echo "usage: DOMAIN=... $0 user@host" >&2; exit 1; }
[[ "$DOMAIN" =~ ^[A-Za-z0-9.-]+$ ]] || { echo "set DOMAIN to a valid hostname" >&2; exit 1; }
[[ -z "$GOOGLE_CLIENT_ID" || "$GOOGLE_CLIENT_ID" =~ ^[A-Za-z0-9._-]+$ ]] || { echo "GOOGLE_CLIENT_ID does not look like an OAuth client id" >&2; exit 1; }
[[ "$HEALTH_TIMEOUT" =~ ^[0-9]+$ && "$CARGO_JOBS" =~ ^[0-9]+$ ]] || { echo "bad numeric option" >&2; exit 1; }
for tool in npm cargo wasm-bindgen docker ssh gzip; do command -v "$tool" >/dev/null || { echo "missing $tool" >&2; exit 1; }; done

# The world is generated, not committed (scripts/world.sh); the image would be built without it.
[[ -f "$WORLD_DIR/world.msgpack" && -d "$WORLD_DIR/tiles" ]] || { echo "no world in $WORLD_DIR; run scripts/world.sh first" >&2; exit 1; }
echo "==> world ($WORLD_DIR): $(ls "$WORLD_DIR/tiles" | wc -l | tr -d ' ') tiles, $(du -sh "$WORLD_DIR/tiles" | cut -f1), manifest cksum $(cksum < "$WORLD_DIR/world.msgpack" | cut -d' ' -f1)"

# shellcheck disable=SC2086
remote() { ssh $SSH_OPTS "$HOST" "$@"; }

echo "==> remote preflight"
remote bash -s -- "$REMOTE_ACME_DIR" "$REMOTE_DATA_DIR" <<'PREFLIGHT'
set -euo pipefail
docker info >/dev/null
sudo=""; [ "$(id -u)" = 0 ] || sudo="sudo"
$sudo mkdir -p "$1" "$2" && $sudo chown 10001:10001 "$1" "$2"
PREFLIGHT

echo "==> building client"
(cd client && npm ci && npm run build)
rm -rf client/dist/dev   # the dev world (scripts/world-dev.sh) is copied from public/; never ship it as a subdirectory
if [[ "$WORLD_DIR" != client/public ]]; then
  # Serve WORLD_DIR's world at the root instead: the client fetches /world.msgpack, /tiles/, /maptiles/ and /minimap.webp.
  echo "==> using world from $WORLD_DIR"
  rm -rf client/dist/tiles client/dist/maptiles client/dist/world.msgpack client/dist/minimap.webp
  cp -R "$WORLD_DIR/tiles" client/dist/tiles
  cp "$WORLD_DIR/world.msgpack" client/dist/world.msgpack
  if [[ -f "$WORLD_DIR/minimap.webp" ]]; then cp "$WORLD_DIR/minimap.webp" client/dist/minimap.webp; fi
  if [[ -d "$WORLD_DIR/maptiles" ]]; then cp -R "$WORLD_DIR/maptiles" client/dist/maptiles; fi
fi

# Brotli copies of the client, the models and the world's tiles, which the server sends in their place
# to browsers that accept brotli (all do). Made after the world is in place, so its tiles are compressed too.
echo "==> compressing"
node client/scripts/precompress.mjs client/dist

# What a JSON file holds, for the log: how many of each list or table the keys name, and with
# `--others` first, the names of its other keys too. The Python comes in on stdin so that no quotes
# nest inside "$(...)", which macOS's bash 3.2 gets wrong.
summarise() {
  python3 - "$@" 2>/dev/null <<'PY' || echo unknown
import json, sys
args = sys.argv[1:]
others = args[0] == "--others"
if others:
    args = args[1:]
d = json.load(open(args[0]))
parts = [f"{len(d.get(k, []))} {k}" for k in args[1:]]
if others:
    parts += [k for k in d if k not in args[1:]]
print(", ".join(parts))
PY
}

# The hand-placed spawns, vehicles and items live in the world's area.json, which the server reads
# next to world.msgpack. It is not served, so it goes in through its own path, never client/dist.
# `.deploy/` is copied into the image as it is: area.json, and scenario.json when there is one.
mkdir -p .deploy
if [[ -f "$WORLD_DIR/area.json" ]]; then cp "$WORLD_DIR/area.json" .deploy/area.json; else echo '{}' > .deploy/area.json; fi
# The world's scenario (scenario.json, if it has one) is read from the same folder.
rm -f .deploy/scenario.json
if [[ -f "$WORLD_DIR/scenario.json" ]]; then cp "$WORLD_DIR/scenario.json" .deploy/scenario.json; echo "==> scenario: $(summarise --others .deploy/scenario.json areas squads triggers)"; else echo "==> scenario: none"; fi
# The world's golf course (golf.json, if it has one), read from the same folder.
rm -f .deploy/golf.json
if [[ -f "$WORLD_DIR/golf.json" ]]; then cp "$WORLD_DIR/golf.json" .deploy/golf.json; echo "==> golf: $(summarise .deploy/golf.json holes)"; else echo "==> golf: none"; fi
echo "==> placements: $(summarise .deploy/area.json spawns vehicles items)"

echo "==> building image $IMAGE ($PLATFORM)"
docker buildx build --platform "$PLATFORM" --load --build-arg "CARGO_BUILD_JOBS=$CARGO_JOBS" -t "$IMAGE" -t "$NAME:latest" .

echo "==> uploading image"
docker save "$IMAGE" | gzip | remote "gunzip | docker load"

echo "==> swapping container"
remote bash -s -- "$NAME" "$IMAGE" "$DOMAIN" "$REMOTE_ACME_DIR" "$STAMP" "$HEALTH_TIMEOUT" "${ACME_STAGING:-0}" "$REMOTE_DATA_DIR" "$GOOGLE_CLIENT_ID" <<'REMOTE'
set -euo pipefail
name=$1 image=$2 domain=$3 acme=$4 stamp=$5 timeout=$6 staging=$7 data=$8 google=${9:-}
old="$name-prev-$stamp"
had_old=0

if docker inspect "$name" >/dev/null 2>&1; then
  case "$(docker inspect -f '{{.Config.Image}}' "$name")" in
    "$name":*) ;;
    *) echo "container '$name' is not a ragnarok image; refusing to replace it" >&2; exit 1 ;;
  esac
  docker rename "$name" "$old"; docker stop "$old" >/dev/null; had_old=1
fi

rollback() {
  echo "deploy failed; rolling back" >&2
  docker logs --tail 40 "$name" >&2 || true
  docker rm -f "$name" >/dev/null 2>&1 || true
  if [ "$had_old" = 1 ]; then docker rename "$old" "$name"; docker start "$name" >/dev/null; fi
  exit 1
}
trap rollback ERR

env_args=(-e "RAGNAROK_DOMAIN=$domain")
[ "$staging" != 0 ] && env_args+=(-e RAGNAROK_ACME_STAGING=1)
[ -n "$google" ] && env_args+=(-e "RAGNAROK_GOOGLE_CLIENT_ID=$google")
docker run -d --name "$name" --restart unless-stopped \
  --sysctl net.ipv4.ip_unprivileged_port_start=0 \
  -p 80:80/tcp -p 443:443/tcp -p 443:443/udp \
  -v "$acme:/acme" -v "$data:/data" "${env_args[@]}" \
  --label "ragnarok.release=$stamp" "$image" >/dev/null

# First start issues the certificate and exits; --restart brings it back with the cert loaded.
deadline=$((SECONDS + timeout))
until curl -fsS -o /dev/null --max-time 5 --resolve "$domain:443:127.0.0.1" $([ "$staging" != 0 ] && echo -k) "https://$domain/"; do
  [ "$SECONDS" -lt "$deadline" ] || false
  sleep 3
done
trap - ERR
echo "healthy: https://$domain/"

docker ps -a --format '{{.Names}}' | grep "^$name-prev-" | sort | head -n -1 | xargs -r docker rm >/dev/null || true
REMOTE
echo "==> done: https://$DOMAIN/"
