#!/usr/bin/env bash
# Builds the Quest app (crates/quest) for the headset, packages it as an APK, installs it on the Quest
# plugged in over USB, starts it and follows its log. docs/QUEST.md says what to install first.
#
#   scripts/quest-run.sh            build, install, run, follow the log
#   scripts/quest-run.sh --build    build and package only: target/quest/ragnarok.apk
#   scripts/quest-run.sh --bundle --server <host name> [--at 300,-520]
#                                   build target/quest/ragnarok-bundled.apk, an APK to give to
#                                   somebody else: it carries these settings, and fetches the
#                                   server's world, models and sounds at its first start, so it
#                                   needs nothing but installing (docs/QUEST.md)
#   scripts/quest-run.sh --store --server <host name> [--upload [--notes "text"]]
#                                   the same as --bundle, made for the Meta Horizon Store: not
#                                   debuggable, numbered by the commit, signed with the release key
#                                   named in .env.local, target/quest/ragnarok-store.apk; --upload
#                                   puts it in the store's ALPHA channel (docs/QUEST.md)
#   scripts/quest-run.sh --debug    the same with a debug build of the Rust
#   scripts/quest-run.sh --sweep    build, install, and measure every setting from a fixed place
#                                   (about 4 minutes) with the headset left on the desk
#   scripts/quest-run.sh --sweep-warp   the same for Space Warp off and on (about 1 minute)
#   scripts/quest-run.sh --world worlds/umea | --server host[:port] [--at x,z] [--still] [--time 0.5] [--compare kinds] [--budget 9] [--ride] [--ape] [--samples 4] [--foveation low] [--subsampled] [--own-views]
#                                   build, install, and with --world copy the world to the headset and
#                                   fly through it alone, drawn by the engine; with --server join that
#                                   server instead, whose world, models and sounds the app fetches
#                                   from it (docs/QUEST.md's "Fetching the world"); --at is where to start, metres, and --still
#                                   draws from that place whatever the head does, to measure on the desk;
#                                   --time pins the time of day, 0 to 1 from midnight (without it the server's, or noon alone);
#                                   --compare trees (or ground, buildings, draped, water, roads for the asphalt's look, grass for the strokes of grass, far for the far shadows, clouds for the clouds, bark for the trunks' bark, impostors for the trees' impostors, edges for the alpha edges of their leaves, soft for the shadow map's soft edges, cut for the nearest impostors cut to their trees pixel by pixel, cloudshade for their shadows on the ground, parts to draw every mesh whole in place of by its parts, lamps for the
#                                   light of lamps and flashes, panes for vehicles' panes drawn solid, or patterns for
#                                   those on walls and roofs, several with commas) leaves those out every other second, and the log says
#                                   which a line is ("full" or "bare"), to measure what they cost;
#                                   --budget is what a frame may cost on the GPU, ms, before the eyes
#                                   are drawn smaller (9 without it); --server is a server to
#                                   join as a soldier on foot: host:port a development server
#                                   (started with RAGNAROK_BIND=0.0.0.0 on the same network), a host
#                                   name alone the live server, which must run the same build;
#                                   --ride is for a headset on a desk: the app gets into the
#                                   vehicle it lands beside and drives it itself;
#                                   --ape is for a headset on a desk too: once it has landed
#                                   the app paddles along on its hands itself
#                                   (worn, holding the left trigger half a second does it);
#                                   --samples is the samples a pixel of the eyes is drawn with (2 or 4,
#                                   2 without it); --foveation is how much coarser the eyes' edges are drawn
#                                   (off, low, medium or high, high without it); --subsampled asks the runtime to keep the eyes' images
#                                   at the foveation's density (measured no faster, so off without it);
#                                   --own-views draws each eye with its own field of view and not the one
#                                   both share, to measure what sharing saves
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
PLATFORM_DIR="$ANDROID_HOME/platforms"
if [[ -z "$NDK_VERSION" || -z "$TOOLS_VERSION" || -z "$PLATFORM" ]]; then
    echo "Missing the NDK, build tools or a platform under $ANDROID_HOME: see docs/QUEST.md" >&2
    exit 1
fi
export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/$NDK_VERSION"
TOOLS="$ANDROID_HOME/build-tools/$TOOLS_VERSION"

PROFILE=release
SWEEP=0
BUILD_ONLY=0
BUNDLE=0
WORLD=""
AT=""
STILL=0
TIME=
COMPARE=-
BUDGET=9
SERVER=-
RIDE=0
APE=0
SAMPLES=2
FOVEATION=high
SUBSAMPLED=0
SYMMETRIC=1
STORE=0
UPLOAD=0
NOTES=
while [[ $# -gt 0 ]]; do
    case "$1" in
        --debug) PROFILE=debug ;;
        --build) BUILD_ONLY=1 ;;
        --bundle) BUNDLE=1; BUILD_ONLY=1 ;;
        --store) STORE=1; BUNDLE=1; BUILD_ONLY=1 ;;
        --upload) UPLOAD=1 ;;
        --notes) NOTES="$2"; shift ;;
        --sweep) SWEEP=1 ;;
        --sweep-warp) SWEEP=2 ;;
        --world) WORLD="$2"; shift ;;
        --at) AT="$2"; shift ;;
        --still) STILL=1 ;;
        --time) TIME="$2"; shift ;;
        --compare) COMPARE="$2"; shift ;;
        --budget) BUDGET="$2"; shift ;;
        --server) SERVER="$2"; shift ;;
        --ride) RIDE=1 ;;
        --ape) APE=1 ;;
        --samples) SAMPLES="$2"; shift ;;
        --foveation) FOVEATION="$2"; shift ;;
        --subsampled) SUBSAMPLED=1 ;;
        --own-views) SYMMETRIC=0 ;;
        *) echo "Unknown option $1" >&2; exit 1 ;;
    esac
    shift
done
OUT=target/quest
mkdir -p "$OUT"
if [[ "$BUNDLE" == 1 && "$SERVER" == - ]]; then
    echo "--bundle needs --server" >&2
    exit 1
fi
if [[ "$UPLOAD" == 1 && "$STORE" == 0 ]]; then
    echo "--upload goes with --store" >&2
    exit 1
fi
if [[ "$STORE" == 1 ]]; then
    # The store's build is numbered by the commit it is built from, so each upload is higher than
    # the last and the same commit is the one deployed to the server it joins.
    if [[ -n "$(git status --porcelain)" ]]; then
        echo "--store builds from a commit: commit or stash the changes first" >&2
        exit 1
    fi
    set -a; . ./.env.local; set +a
    for name in QUEST_KEYSTORE QUEST_KEYSTORE_PASS QUEST_KEY_ALIAS; do
        if [[ -z "${!name:-}" ]]; then
            echo "--store needs $name in .env.local: see docs/QUEST.md's \"Shipping to the store\"" >&2
            exit 1
        fi
    done
    if [[ ! -f "$PLATFORM_DIR/android-34/android.jar" ]]; then
        echo "The store wants target SDK 34: sdkmanager \"platforms;android-34\"" >&2
        exit 1
    fi
    VERSION_CODE=$(git rev-list --count HEAD)
    VERSION_NAME="0.$VERSION_CODE-$(git rev-parse --short HEAD)"
fi
if [[ -n "$WORLD" && "$SERVER" != - ]]; then
    echo "--world is for flying alone: with --server the world comes from the server" >&2
    exit 1
fi

# What was asked, as the app reads it from the file `settings` in its own directory when it starts.
# A file outlasts a restart of the headset, so the app started from the headset's library (under
# "Unknown sources") plays as it does started from here. 0 and "-" stand for unset.
settings() {
    cat <<SETTINGS
sweep=$SWEEP
world=$([[ -n "$WORLD" ]] && echo 1 || echo 0)
at=${AT:--}
still=$STILL
time=$TIME
compare=$COMPARE
budget=$BUDGET
server=$SERVER
ride=$RIDE
ape=$APE
samples=$SAMPLES
foveation=$FOVEATION
subsampled=$SUBSAMPLED
symmetric=$SYMMETRIC
SETTINGS
}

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

# The APK: the manifest, then the libraries, aligned and signed with the debug key, or for the store
# with the release key, not debuggable (the store refuses a debuggable build) and numbered.
# A build that is not the store's is an app of its own, "Ragnarok Dev" (com.ragnarok.quest.dev), so
# installing it leaves the store's build on the headset alone, with its own files beside it.
PACKAGE=com.ragnarok.quest
if [[ "$STORE" == 1 ]]; then
    "$TOOLS/aapt2" link -o "$OUT/unsigned.apk" --manifest crates/quest/android/AndroidManifest.xml \
        -I "$PLATFORM_DIR/android-34/android.jar" --version-code "$VERSION_CODE" --version-name "$VERSION_NAME" --replace-version
else
    PACKAGE=com.ragnarok.quest.dev
    sed -e "s/package=\"com.ragnarok.quest\"/package=\"$PACKAGE\"/" -e 's/android:label="Ragnarok"/android:label="Ragnarok Dev"/' \
        crates/quest/android/AndroidManifest.xml > "$OUT/AndroidManifest.xml"
    grep -q "package=\"$PACKAGE\"" "$OUT/AndroidManifest.xml" && grep -q 'android:label="Ragnarok Dev"' "$OUT/AndroidManifest.xml" \
        || { echo "The manifest's package or label is not as this script expects" >&2; exit 1; }
    "$TOOLS/aapt2" link -o "$OUT/unsigned.apk" --manifest "$OUT/AndroidManifest.xml" \
        -I "$PLATFORM_DIR/$PLATFORM/android.jar" --debug-mode
fi
(cd "$OUT" && zip -qr unsigned.apk lib)
APK="$OUT/ragnarok.apk"
if [[ "$BUNDLE" == 1 ]]; then
    # The settings, as an asset under files/, and the list the app unpacks by (an APK's assets
    # cannot be listed with their directories), headed by the time of this build so that a newer
    # bundle is unpacked over an older one. The world, models and sounds the app fetches itself.
    APK="$OUT/ragnarok-bundled.apk"
    [[ "$STORE" == 1 ]] && APK="$OUT/ragnarok-store.apk"
    rm -rf "$OUT/assets"
    mkdir -p "$OUT/assets/files"
    settings > "$OUT/assets/files/settings"
    { date -u +%Y%m%dT%H%M%S; (cd "$OUT/assets/files" && find . -type f | sed 's|^\./||' | sort); } > "$OUT/assets/bundle"
    (cd "$OUT" && zip -qr unsigned.apk assets)
    rm -rf "$OUT/assets"
fi
"$TOOLS/zipalign" -f -P 16 4 "$OUT/unsigned.apk" "$OUT/aligned.apk"
if [[ "$STORE" == 1 ]]; then
    "$TOOLS/apksigner" sign --ks "$QUEST_KEYSTORE" --ks-pass env:QUEST_KEYSTORE_PASS \
        --ks-key-alias "$QUEST_KEY_ALIAS" --out "$APK" "$OUT/aligned.apk"
    rm "$OUT/unsigned.apk" "$OUT/aligned.apk"
    echo "Built $APK, version $VERSION_NAME ($VERSION_CODE)"
    if [[ "$UPLOAD" == 1 ]]; then
        # Meta's Platform Utility, from the Developer Dashboard's downloads, on the PATH or in
        # target/quest/cache. The app's id and secret are the dashboard's API page's.
        UTIL=$(command -v ovr-platform-util || echo "$OUT/cache/ovr-platform-util")
        [[ -x "$UTIL" ]] || { echo "No ovr-platform-util: see docs/QUEST.md's \"Shipping to the store\"" >&2; exit 1; }
        "$UTIL" upload-quest-build --age-group TEENS_AND_ADULTS --app-id "$APP_ID" --app-secret "$APP_SECRET" \
            --apk "$APK" --channel alpha --notes "${NOTES:-$VERSION_NAME}"
    fi
    exit 0
fi
KEY="$HOME/.android/debug.keystore"
if [[ ! -f "$KEY" ]]; then
    mkdir -p "$(dirname "$KEY")"
    keytool -genkeypair -keystore "$KEY" -storepass android -alias androiddebugkey -keypass android \
        -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=Android Debug,O=Android,C=US"
fi
"$TOOLS/apksigner" sign --ks "$KEY" --ks-pass pass:android --out "$APK" "$OUT/aligned.apk"
rm "$OUT/unsigned.apk" "$OUT/aligned.apk"
echo "Built $APK"
[[ "$BUILD_ONLY" == 1 ]] && exit 0

adb install -r "$OUT/ragnarok.apk"
# The microphone, for voice chat, without the system asking in the headset; an app installed
# another way asks once a voice channel is chosen.
adb shell pm grant "$PACKAGE" android.permission.RECORD_AUDIO || true
DEVICE_FILES=/sdcard/Android/data/$PACKAGE/files
# The app's directory is made by the system when the app first starts. Made by the shell before
# that, the app cannot read what is put in it, and starts with no settings: so an app never started
# is started once, for at most ten seconds, and stopped.
if ! adb shell "[ -d $DEVICE_FILES ]"; then
    adb shell am start -n "$PACKAGE/android.app.NativeActivity" >/dev/null
    for _ in 1 2 3 4 5 6 7 8 9 10; do
        adb shell "[ -d $DEVICE_FILES ]" && break
        sleep 1
    done
    adb shell am force-stop "$PACKAGE"
fi
adb shell mkdir -p "$DEVICE_FILES"
settings | adb shell "cat > $DEVICE_FILES/settings"
if [[ -n "$WORLD" ]]; then
    # The world's files, into the app's own directory; only those that changed are copied.
    DEVICE_WORLD=$DEVICE_FILES/world
    # The shell makes the directories: adb's own copy may not make one under the app's data.
    adb shell mkdir -p "$DEVICE_WORLD/tiles" "$DEVICE_WORLD/maptiles"
    adb push --sync "$WORLD/world.msgpack" "$WORLD/tiles" "$DEVICE_WORLD/"
    # The map's tiles, for the map on the wrist.
    # Each level of them is a directory, which the shell makes as it does the others.
    for level in "$WORLD"/maptiles/*/; do
        adb shell mkdir -p "$DEVICE_WORLD/maptiles/$(basename "$level")"
    done
    adb push --sync "$WORLD/maptiles" "$DEVICE_WORLD/"
fi
if [[ "$SWEEP" != 0 || "$STILL" == 1 ]]; then
    # Keeps the display on with the headset off a head, so the sweep runs on the desk. A reboot, or
    # `adb shell am broadcast -a com.oculus.vrpowermanager.automation_disable`, undoes it.
    adb shell am broadcast -a com.oculus.vrpowermanager.prox_close >/dev/null
fi
# The headset must be on a head (or just taken off) at the home screen: otherwise the system cannot
# place the app in the room, and the launch times out with nothing in the log.
adb logcat -c
adb shell am start -n "$PACKAGE/android.app.NativeActivity"
if [[ -n "$WORLD" || "$SERVER" != - ]]; then
    adb logcat -s quest:V
elif [[ "$SWEEP" != 0 ]]; then
    adb logcat -s quest:V | grep --line-buffered -E "sweep|space warp|E quest"
else
    adb logcat -s quest:V OpenXR:V VrApi:I AndroidRuntime:E DEBUG:V
fi
