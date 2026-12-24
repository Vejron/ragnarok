#pragma once

// The barks of the trees' trunks, for the trees' shader (`tree.slang`) and for the work that bakes them
// into a texture once (`bark_bake.slang`): a pine's on every brown trunk (`looks::trees::PINE_BARK`), a
// birch's on a white one (`BIRCH_BARK`), as the browser's `pineBark` and `birchBark` (`trees.ts`), each
// a noise or two laid in metres.
static const float3 PINE_PLATE = float3(1.45, 1.38, 1.34);
static const float3 PINE_FURROW = float3(0.3, 0.27, 0.26);
static const float2 PINE_FURROWS = float2(0.022, 0.3);
static const float2 PINE_PATCHES = float2(0.045, 0.07);
static const float3 BIRCH_DARK = float3(0.05, 0.042, 0.04);
static const float2 BIRCH_LINES = float2(0.18, 0.05);
static const float2 BIRCH_CUT = float2(0.77, 0.84);
static const float2 BIRCH_FISSURES = float2(0.04, 0.2);
static const float2 BIRCH_FOOT = float2(0.2, 1.2);

// The tile every bark is laid in, metres round and up the trunk: a trunk wears it a whole number of
// times round, so its marks are a little wider or narrower than here by its girth, and one tree's
// differs from the next's by where on the tile it starts. So the tile can be worked out once into a
// texture (`bark_bake_cs`), which is what a trunk shows.
static const float2 BARK_TILE = float2(0.48, 2.4);

// A number 0 to 1 for a cell of a bark's noise.
float bark_hash(float2 cell) {
    var p = frac(cell.xyx * 0.1031);
    p += dot(p, p.yzx + 33.33);
    return frac((p.x + p.y) * p.z);
}

// Smooth noise, 0 to 1, at `m` metres round and up the tile, its cells `size` metres or as near that as
// goes a whole number of times into the tile, so that it closes on itself. `seed` picks one noise from
// another.
float bark_noise(float2 m, float2 size, float seed) {
    let count = max(round(BARK_TILE / size), float2(1.0));
    let at = m / BARK_TILE * count;
    let a = floor(at);
    let f = smoothstep(float2(0.0), float2(1.0), at - a);
    let low = a - count * floor(a / count) + seed;
    let high = a + 1.0 - count * floor((a + 1.0) / count) + seed;
    return lerp(
        lerp(bark_hash(low), bark_hash(float2(high.x, low.y)), f.x),
        lerp(bark_hash(float2(low.x, high.y)), bark_hash(high), f.x), f.y);
}

// Pine bark at `m` on the tile: what the trunk's colour is multiplied by.
float3 pine_bark(float2 m) {
    let furrow = 1.0 - smoothstep(0.2, 0.65, bark_noise(m, PINE_FURROWS, 0.0));
    let patches = 0.6 + 0.8 * bark_noise(m, PINE_PATCHES, 17.0);
    return lerp(PINE_PLATE * patches, PINE_FURROW, furrow);
}

// A birch's bark at `m` on the tile, `up` metres up the tree: as `pine_bark`.
float3 birch_bark(float2 m, float up) {
    let marks = smoothstep(BIRCH_CUT.x, BIRCH_CUT.y, bark_noise(m, BIRCH_LINES, 0.0));
    let paper = lerp(float3(1.0), BIRCH_DARK, 0.85 * marks);
    let fissure = bark_noise(m, BIRCH_FISSURES, 17.0);
    // The foot reaches up in tongues along its fissures.
    let foot = 1.0 - smoothstep(-0.05, 0.05, up - lerp(BIRCH_FOOT.x, BIRCH_FOOT.y, fissure));
    return lerp(paper, BIRCH_DARK * (1.0 + 4.0 * smoothstep(0.03, 0.2, abs(fissure - 0.5))), foot);
}

// The layers of the texture the barks are worked out into (`bark.rs`): a pine's, a birch's from its
// foot up one tile, and a birch's above that, where its foot has ended.
static const int BARK_PINE = 0;
static const int BARK_BIRCH_FOOT = 1;
static const int BARK_BIRCH = 2;

// What `layer` holds at `m`, metres round and up its tile.
float3 bark_look(int layer, float2 m) {
    if (layer == BARK_PINE) {
        return pine_bark(m);
    }
    return birch_bark(m, layer == BARK_BIRCH_FOOT ? m.y : m.y + BARK_TILE.y);
}
