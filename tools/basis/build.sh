#!/bin/sh
# Builds client/src/render/basis.generated.wasm, which unpacks the vehicles' baked surfaces in the
# browser (transcoder.cpp). Only needed to change it or to take a newer Basis Universal.
# Needs Emscripten (`brew install emscripten`) and git.
set -eu
cd "$(dirname "$0")/../.."

# The last release small enough: newer ones cannot be built without the formats that are not read here.
# What `basisu` writes today is the same KTX2, which client/src/__tests__/basis.spec.ts checks.
TAG=1.16.4
SOURCE=target/basis_universal
OUT=client/src/render/basis.generated.wasm

if [ ! -d "$SOURCE" ]; then
  git -c advice.detachedHead=false clone --quiet --depth 1 --filter=blob:none --sparse --branch "$TAG" \
    https://github.com/BinomialLLC/basis_universal.git "$SOURCE"
  git -C "$SOURCE" sparse-checkout set transcoder
fi

# What is read is ETC1S and what is written BC5 (its two halves are DXT5A) or plain texels.
em++ -std=c++17 -Oz -flto -DNDEBUG -fno-exceptions -fno-rtti -fno-strict-aliasing -w \
  -DBASISD_SUPPORT_KTX2=1 -DBASISD_SUPPORT_KTX2_ZSTD=0 -DBASISD_SUPPORT_DXT5A=1 \
  -DBASISD_SUPPORT_DXT1=0 -DBASISD_SUPPORT_BC7=0 -DBASISD_SUPPORT_BC7_MODE5=0 -DBASISD_SUPPORT_PVRTC1=0 \
  -DBASISD_SUPPORT_ETC2_EAC_A8=0 -DBASISD_SUPPORT_ETC2_EAC_RG11=0 -DBASISD_SUPPORT_ASTC=0 \
  -DBASISD_SUPPORT_ATC=0 -DBASISD_SUPPORT_FXT1=0 -DBASISD_SUPPORT_PVRTC2=0 \
  -DBASISD_SUPPORT_UASTC=0 \
  -I "$SOURCE/transcoder" tools/basis/transcoder.cpp "$SOURCE/transcoder/basisu_transcoder.cpp" \
  -sSTANDALONE_WASM --no-entry -sALLOW_MEMORY_GROWTH=1 -sMALLOC=emmalloc -sFILESYSTEM=0 \
  -o "$OUT"
chmod 644 "$OUT"
ls -l "$OUT"
