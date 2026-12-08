#!/usr/bin/env bash
# Builds the Quest app (crates/quest) for the headset, packages it as an APK, installs it on the Quest
# plugged in over USB, starts it and follows its log. docs/QUEST.md says what to install first.
#
#   scripts/quest-run.sh            build, install, run, follow the log
#   scripts/quest-run.sh --build    build and package only: target/quest/ragnarok.apk
#   scripts/quest-run.sh --debug    the same with a debug build of the Rust
#   scripts/quest-run.sh --sweep    build, install, and measure every setting from a fixed place
#                                   (about 4 minutes) with the headset left on the desk
#   scripts/quest-run.sh --sweep-warp   the same for Space Warp off and on (about 1 minute)
#   scripts/quest-run.sh --world worlds/umea [--at x,z] [--still] [--time 0.5] [--compare kinds] [--budget 9] [--server host:port] [--one-stick] [--ride] [--ape] [--samples 4] [--subsampled]
#                                   build, install, copy the world to the headset and fly through it,
#                                   drawn by the engine; --at is where to start, metres, and --still
#                                   draws from that place whatever the head does, to measure on the desk;
#                                   --time is the time of day, 0 to 1 from midnight (noon without it);
#                                   --compare trees (or ground, buildings, draped, water, roads for the asphalt's look, grass for the strokes of grass, or patterns for
#                                   those on walls and roofs, several with commas) leaves those out every other second, and the log says
#                                   which a line is ("full" or "bare"), to measure what they cost;
#                                   --budget is what a frame may cost on the GPU, ms, before the eyes
#                                   are drawn smaller (9 without it); --server is a server to
#                                   join as a soldier on foot: host:port a development server
#                                   (started with RAGNAROK_BIND=0.0.0.0 on the same network and the
#                                   same world), a host name alone the live server, which must run
#                                   the same build and the world pushed; without it the player flies through the world alone;
#                                   --one-stick walks with the right stick, leaves the left unread
#                                   and has the player turn with their body, for a broken left stick;
#                                   --ride is for a headset on a desk: the app gets into the
#                                   vehicle it lands beside and drives it itself;
#                                   --ape is for a headset on a desk too: the app becomes an
#                                   ape once it has landed and paddles along on its hands itself
#                                   (worn, holding the left trigger half a second does it);
#                                   --samples is the samples a pixel of the eyes is drawn with (2 or 4,
#                                   2 without it); --subsampled asks the runtime to keep the eyes' images
#                                   at the foveation's density (measured no faster, so off without it)
set -euo pipefail
cd "$(dirname "$0")/.."

: "${JAVA_HOME:=/opt/homebrew/opt/openjdk@17/libexec/openjdk.jdk/Contents/Home}"
: "${ANDROID_HOME:=/opt/homebrew/share/android-commandlinetools}"
export JAVA_HOME ANDROID_HOME
PATH="$JAVA_HOME/bin:$PATH"

# The newest NDK, build tools and platform installed.
latest() { ls "$1" 2>/dev/null | sort -V | tail -1; }
NDK_VERSION=$(latest "$ANDROID_HOME/ndk")
TOOLS_VERSION=$(latest "$ANDROID_HOME/build-tools")
PLATFORM=$(latest "$ANDROID_HOME/platforms")
if [[ -z "$NDK_VERSION" || -z "$TOOLS_VERSION" || -z "$PLATFORM" ]]; then
    echo "Missing the NDK, build tools or a platform under $ANDROID_HOME: see docs/QUEST.md" >&2
    exit 1
fi
export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/$NDK_VERSION"
TOOLS="$ANDROID_HOME/build-tools/$TOOLS_VERSION"

PROFILE=release
SWEEP=0
BUILD_ONLY=0
WORLD=""
AT=""
STILL=0
TIME=0.5
COMPARE=-
BUDGET=9
SERVER=-
ONE_STICK=0
RIDE=0
APE=0
SAMPLES=2
SUBSAMPLED=0
while [[ $# -gt 0 ]]; do
    case "$1" in
        --debug) PROFILE=debug ;;
        --build) BUILD_ONLY=1 ;;
        --sweep) SWEEP=1 ;;
        --sweep-warp) SWEEP=2 ;;
        --world) WORLD="$2"; shift ;;
        --at) AT="$2"; shift ;;
        --still) STILL=1 ;;
        --time) TIME="$2"; shift ;;
        --compare) COMPARE="$2"; shift ;;
        --budget) BUDGET="$2"; shift ;;
        --server) SERVER="$2"; shift ;;
        --one-stick) ONE_STICK=1 ;;
        --ride) RIDE=1 ;;
        --ape) APE=1 ;;
        --samples) SAMPLES="$2"; shift ;;
        --subsampled) SUBSAMPLED=1 ;;
        *) echo "Unknown option $1" >&2; exit 1 ;;
    esac
    shift
done
OUT=target/quest
mkdir -p "$OUT"

# The Rust, as libquest.so for the headset's arm64.
FLAGS=(-t arm64-v8a --platform 32 -o "$OUT/lib")
if [[ "$PROFILE" == release ]]; then
    cargo ndk "${FLAGS[@]}" build -p quest --lib --release
else
    cargo ndk "${FLAGS[@]}" build -p quest --lib
fi

# The Khronos OpenXR loader, from Maven Central, kept between builds.
LOADER_VERSION=1.1.65
LOADER="$OUT/cache/openxr_loader-$LOADER_VERSION.so"
if [[ ! -f "$LOADER" ]]; then
    mkdir -p "$OUT/cache"
    curl -fsSL -o "$OUT/cache/loader.aar" \
        "https://repo1.maven.org/maven2/org/khronos/openxr/openxr_loader_for_android/$LOADER_VERSION/openxr_loader_for_android-$LOADER_VERSION.aar"
    unzip -p "$OUT/cache/loader.aar" "prefab/modules/openxr_loader/libs/android.arm64-v8a/libopenxr_loader.so" > "$LOADER"
    rm "$OUT/cache/loader.aar"
fi
cp "$LOADER" "$OUT/lib/arm64-v8a/libopenxr_loader.so"

# The APK: the manifest, then the libraries, aligned and signed with the debug key.
"$TOOLS/aapt2" link -o "$OUT/unsigned.apk" --manifest crates/quest/android/AndroidManifest.xml \
    -I "$ANDROID_HOME/platforms/$PLATFORM/android.jar" --debug-mode
(cd "$OUT" && zip -qr unsigned.apk lib)
"$TOOLS/zipalign" -f -P 16 4 "$OUT/unsigned.apk" "$OUT/aligned.apk"
KEY="$HOME/.android/debug.keystore"
if [[ ! -f "$KEY" ]]; then
    mkdir -p "$(dirname "$KEY")"
    keytool -genkeypair -keystore "$KEY" -storepass android -alias androiddebugkey -keypass android \
        -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=Android Debug,O=Android,C=US"
fi
"$TOOLS/apksigner" sign --ks "$KEY" --ks-pass pass:android --out "$OUT/ragnarok.apk" "$OUT/aligned.apk"
rm "$OUT/unsigned.apk" "$OUT/aligned.apk"
echo "Built $OUT/ragnarok.apk"
[[ "$BUILD_ONLY" == 1 ]] && exit 0

adb install -r "$OUT/ragnarok.apk"
adb shell setprop debug.ragnarok.sweep "$SWEEP"
# A property cannot be set to nothing: 0 and "-" stand for unset.
adb shell setprop debug.ragnarok.world "$([[ -n "$WORLD" ]] && echo 1 || echo 0)"
adb shell setprop debug.ragnarok.at "${AT:--}"
adb shell setprop debug.ragnarok.still "$STILL"
adb shell setprop debug.ragnarok.time "$TIME"
adb shell setprop debug.ragnarok.compare "$COMPARE"
adb shell setprop debug.ragnarok.budget "$BUDGET"
adb shell setprop debug.ragnarok.server "$SERVER"
adb shell setprop debug.ragnarok.onestick "$ONE_STICK"
adb shell setprop debug.ragnarok.ride "$RIDE"
adb shell setprop debug.ragnarok.ape "$APE"
adb shell setprop debug.ragnarok.samples "$SAMPLES"
adb shell setprop debug.ragnarok.subsampled "$SUBSAMPLED"
if [[ -n "$WORLD" ]]; then
    # The world's files, into the app's own directory; only those that changed are copied.
    DEVICE_WORLD=/sdcard/Android/data/com.ragnarok.quest/files/world
    # The shell makes the directories: adb's own copy may not make one under the app's data.
    adb shell mkdir -p "$DEVICE_WORLD/tiles" "$DEVICE_WORLD/maptiles"
    adb push --sync "$WORLD/world.msgpack" "$WORLD/tiles" "$DEVICE_WORLD/"
    # The map's tiles, for the map on the wrist.
    # Each level of them is a directory, which the shell makes as it does the others.
    for level in "$WORLD"/maptiles/*/; do
        adb shell mkdir -p "$DEVICE_WORLD/maptiles/$(basename "$level")"
    done
    adb push --sync "$WORLD/maptiles" "$DEVICE_WORLD/"
    if [[ "$SERVER" != - ]]; then
        # The models of what moves in the game, beside the world.
        adb shell mkdir -p "$(dirname "$DEVICE_WORLD")/models"
        adb push --sync client/public/models/*.glb "$(dirname "$DEVICE_WORLD")/models/"
        # The recorded sounds, beside them.
        adb shell mkdir -p "$(dirname "$DEVICE_WORLD")/sfx"
        adb push --sync client/public/sfx/*.m4a "$(dirname "$DEVICE_WORLD")/sfx/"
    fi
fi
if [[ "$SWEEP" != 0 || "$STILL" == 1 ]]; then
    # Keeps the display on with the headset off a head, so the sweep runs on the desk. A reboot, or
    # `adb shell am broadcast -a com.oculus.vrpowermanager.automation_disable`, undoes it.
    adb shell am broadcast -a com.oculus.vrpowermanager.prox_close >/dev/null
fi
# The headset must be on a head (or just taken off) at the home screen: otherwise the system cannot
# place the app in the room, and the launch times out with nothing in the log.
adb logcat -c
adb shell am start -n com.ragnarok.quest/android.app.NativeActivity
if [[ -n "$WORLD" ]]; then
    adb logcat -s quest:V
elif [[ "$SWEEP" != 0 ]]; then
    adb logcat -s quest:V | grep --line-buffered -E "sweep|space warp|E quest"
else
    adb logcat -s quest:V OpenXR:V VrApi:I AndroidRuntime:E DEBUG:V
fi
