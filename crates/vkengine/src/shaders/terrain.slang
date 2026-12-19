#pragma once

// The ground: its painted cover, shaded by the tone baked from its shape, and near the eye, where it
// is green, the strokes of grass, read from a texture they are worked out into once (`sward.rs`).

#include "frame.slang"

// The strokes of grass (`sward.rs`), a layer each, repeating: read with `cloud_sampler`.
[[vk::binding(26, 0)]] Texture2DArray<float4> sward;

static const half SWARD_ROOT = 0.72h;
static const half SWARD_TIP = 1.3h;
static const half SWARD_GAP = 0.74h;
static const half3 SWARD_YOUNG = half3(1.06h, 1.04h, 0.74h);
static const half SWARD_MEAN_ALONG = 0.41h;
static const half SWARD_MEAN_ALONG2 = 0.244h;

// The cells along a side of a layer of `sward`, the texels to a cell, and what a distance in cells
// is stored times (`CELLS`, `SIDE` and `SPREAD` in `sward.rs`).
static const float SWARD_CELLS = 32.0;
static const float SWARD_TEXELS = 16.0;
static const float SWARD_SPREAD = 2.0;

// One layer of strokes of grass, from `layer` of `sward`: cells `cell` metres across, turned so that
// its axes are `turn`, each holding a stroke `reach` long and `width` wide at its root, metres. `fw`
// is how far the pixel spans along x and z. What the ground's colour is multiplied by: a layer
// averages to 1, and fades to it once its cells are a few pixels across.
half3 sward_layer(float2 p, float2 fw, float cell, float2 turn, float reach, float width, float layer) {
    float span = max(fw.x, fw.y);
    float fade = 1.0 - smoothstep(cell * 0.12, cell * 0.35, span);
    if (fade <= 0.0) {
        return half3(1.0h);
    }
    float2 q = float2(turn.x * p.x - turn.y * p.y, turn.y * p.x + turn.x * p.y) / cell;
    // The level whose texels are a pixel wide, a pixel taken as wide as the mean of its two spans, so
    // ground seen at a slant keeps its strokes: the branch leaves the GPU no slope to find it by.
    float level = log2(max(sqrt(fw.x * fw.y) / cell * SWARD_TEXELS, 1.0));
    float4 texel = sward.SampleLevel(cloud_sampler, float3(q / SWARD_CELLS, layer), level);
    // How far inside the stroke the pixel is, metres, against how far it spans.
    float inside = (texel.r - 0.5) / SWARD_SPREAD * cell;
    half cover = half(saturate(inside / max(0.5 * (fw.x + fw.y), 1e-4) + 0.5));
    half up = half(texel.g);
    half3 stroke = lerp(SWARD_ROOT, SWARD_TIP, up) * (0.85h + 0.3h * half(texel.b)) * lerp(half3(1.0h), SWARD_YOUNG, up * up);
    half3 look = lerp(half3(SWARD_GAP), stroke, cover);
    half share = half(reach * width * (1.0 - 0.67 * 0.5) / (cell * cell));
    half3 mean = lerp(half3(SWARD_GAP), lerp(SWARD_ROOT, SWARD_TIP, SWARD_MEAN_ALONG) * lerp(half3(1.0h), SWARD_YOUNG, SWARD_MEAN_ALONG2), share);
    return lerp(half3(1.0h), look / mean, half(fade));
}

static const uint PLAIN_GRASS = 4u;

[shader("fragment")]
float4 terrain_fs(Lit input) : SV_Target {
    half4 texel = half4(ground.Sample(ground_sampler, float3(input.paint.xy, floor(input.paint.z + 0.5))));
    half3 colour = texel.rgb;
    float2 fw = fwidth(input.wear.xy);
    if (max(fw.x, fw.y) < 0.077 && (plain() & PLAIN_GRASS) == 0u) {
        half grassy = smoothstep(0.02h, 0.1h, colour.g - max(colour.r, colour.b));
        if (grassy > 0.0h) {
            float2 p = input.wear.xy;
            half3 strokes = sward_layer(p, fw, 0.09, float2(0.9171, 0.3986), 0.075, 0.019, 0.0)
                * sward_layer(p, fw, 0.22, float2(0.0608, 0.9982), 0.18, 0.034, 1.0);
            colour *= lerp(half3(1.0h), strokes, grassy);
        }
    }
    return float4(shade(colour * (texel.a * 2.0h), normalize(input.normal), input));
}

[shader("vertex")]
Lit terrain_vs(Vertex v, uint draw : SV_VulkanInstanceID, uint view : SV_ViewID) {
    var output = lit(v, draw, view);
    output.paint = float3(v.position.xz * frame.params.x, draws[draw].w);
    output.wear = float4(v.position.xz + draws[draw].xz + frame.origin.xz + frame.origin_rest.xz, 0.0, 0.0);
    return output;
}
