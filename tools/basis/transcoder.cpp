// Unpacks the baked surfaces' KTX2 files (tools/vehicles/surface.py) in the browser: ETC1S with two
// channels in, and BC5 blocks or plain two-channel texels out. It is Basis Universal's transcoder with
// everything else switched off (build.sh), and only what client/src/render/basis.ts calls exported.

#include <cstdint>
#include <vector>

#include "basisu_transcoder.h"

using namespace basist;

namespace {
ktx2_transcoder transcoder;
std::vector<uint8_t> file;
std::vector<uint8_t> out;

ktx2_image_level_info info(uint32_t level) {
  ktx2_image_level_info of = {};
  transcoder.get_image_level_info(of, level, 0, 0);
  return of;
}
}  // namespace

#define EXPORT(name) extern "C" __attribute__((export_name(#name)))

// Room for a file of `bytes`, to be written there before `open`.
EXPORT(room) uint8_t* room(uint32_t bytes) {
  file.resize(bytes);
  return file.data();
}

// Reads the file in `room`: how many levels of detail it has, or 0 if it is not one of ours.
EXPORT(open) uint32_t open() {
  basisu_transcoder_init();
  transcoder.clear();
  if (!transcoder.init(file.data(), uint32_t(file.size())) || !transcoder.is_etc1s() || !transcoder.get_has_alpha()) return 0;
  return transcoder.start_transcoding() ? transcoder.get_levels() : 0;
}

EXPORT(width) uint32_t width() { return transcoder.get_width(); }
EXPORT(height) uint32_t height() { return transcoder.get_height(); }

// Unpacks a level, as BC5 blocks if `blocks` and else as two bytes a texel. `unpacked` says where it is.
// Returns its size in bytes, or 0 if it could not be read.
EXPORT(unpack) uint32_t unpack(uint32_t level, uint32_t blocks) {
  const ktx2_image_level_info of = info(level);
  if (blocks) {
    out.resize(size_t(of.m_total_blocks) * 16);
    return transcoder.transcode_image_level(level, 0, 0, out.data(), of.m_total_blocks, transcoder_texture_format::cTFBC5_RG) ? uint32_t(out.size()) : 0;
  }
  const uint32_t texels = of.m_orig_width * of.m_orig_height;
  out.resize(size_t(texels) * 4);
  if (!transcoder.transcode_image_level(level, 0, 0, out.data(), texels, transcoder_texture_format::cTFRGBA32)) return 0;
  // The first channel is in all of the colour and the second in the alpha.
  for (uint32_t i = 0; i < texels; i++) {
    out[i * 2] = out[i * 4];
    out[i * 2 + 1] = out[i * 4 + 3];
  }
  return texels * 2;
}

EXPORT(unpacked) const uint8_t* unpacked() { return out.data(); }
