// Works the barks out into a texture once, when the engine starts (`bark.rs`): each texel of a layer
// is that bark at its place on the tile as a pixel half a texel wide would see it, the texture softening it besides. The smaller levels
// are made from this one by halving.

#include "bark.slang"

// The largest level of every layer: what the trunk's colour is multiplied by, and in alpha the
// relief, metres.
[[vk::binding(0, 0)]] [[vk::image_format("rgba16f")]] RWTexture2DArray<float4> baked;

[shader("compute")]
[numthreads(8, 8, 1)]
void bark_bake_cs(uint3 id : SV_DispatchThreadID) {
    uint width, height, layers;
    baked.GetDimensions(width, height, layers);
    if (id.x >= width || id.y >= height) {
        return;
    }
    let size = float2(float(width), float(height));
    let m = (float2(id.xy) + 0.5) / size * BARK_TILE;
    let texel = BARK_TILE / size;
    for (uint layer = 0u; layer < layers; layer++) {
        let look = bark_look(int(layer), m, 0.5 * max(texel.x, texel.y));
        baked[uint3(id.xy, layer)] = float4(look.colour, look.height);
    }
}
