#!/bin/sh
# Compiles the Quest's shaders, written in Slang, to SPIR-V 1.6 (Vulkan 1.3's): every entry point
# (`[shader("...")]`) of every `*.slang` in the two crates' `shaders` folders, one module each (the
# headset's driver fails on a module holding several), `<entry>.generated.spv` beside its source.
# Each is checked with `spirv-val`, and `sources.generated.txt` records the sources they were made
# from, by which a test tells a shader changed and not compiled. Needs `slangc`
# (https://github.com/shader-slang/slang/releases, or the Vulkan SDK) on the PATH or named by
# SLANGC, and `spirv-val` (SPIRV-Tools).
set -eu
slangc=${SLANGC:-slangc}
command -v "$slangc" >/dev/null || { echo "no slangc: install it, or name it with SLANGC" >&2; exit 1; }
command -v spirv-val >/dev/null || { echo "no spirv-val: install SPIRV-Tools" >&2; exit 1; }
root=$(cd "$(dirname "$0")/.." && pwd)

for shaders in "$root/crates/vkengine/src/shaders" "$root/crates/quest/src/shaders"; do
    cd "$shaders"
    rm -f ./*.generated.spv
    for source in *.slang; do
        # An entry point is the function on the first line after its `[shader("<stage>")]` that is not
        # another attribute.
        awk '/^\[shader\("/ { split($0, q, "\""); stage = q[2]; next }
             stage && /^\[/ { next }
             stage { name = $2; sub(/\(.*/, "", name); print name, stage; stage = "" }' "$source" |
        while read -r entry stage; do
            # Clip space has +y up in the shaders, and Vulkan's has it down.
            flip=""
            [ "$stage" = vertex ] && flip="-fvk-invert-y"
            "$slangc" "$source" -target spirv -profile spirv_1_6 -entry "$entry" -stage "$stage" -fvk-use-entrypoint-name $flip -O2 -o "$entry.generated.spv"
            spirv-val --target-env vulkan1.3 "$entry.generated.spv"
        done
    done
    cksum ./*.slang | sed 's|\./||' > sources.generated.txt
    echo "$shaders: $(ls ./*.generated.spv | wc -l | tr -d ' ') shaders"
done
