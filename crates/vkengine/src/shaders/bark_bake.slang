// Works the barks out into a texture once, when the engine starts (`bark.rs`): each texel of a layer
// is that bark at its place on the tile. The smaller levels are made from this one by halving.

#include "bark.slang"

// The largest level of every layer: what the trunk's colour is multiplied by.
[[vk::binding(0, 0)]] [[vk::image_format("rgba16f")]] RWTexture2DArray<float4> baked;

[shader("compute")]
[numthreads(8, 8, 1)]
void bark_bake_cs(uint3 id : SV_DispatchThreadID) {
    uint width, height, layers;
    baked.GetDimensions(width, height, layers);
    if (id.x >= width || id.y >= height) {
        return;
    }
    let m = (float2(id.xy) + 0.5) / float2(float(width), float(height)) * BARK_TILE;
    for (uint layer = 0u; layer < layers; layer++) {
        baked[uint3(id.xy, layer)] = float4(bark_look(int(layer), m), 1.0);
    }
}
