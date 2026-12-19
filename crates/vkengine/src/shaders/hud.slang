#pragma once

// What is laid over the world: the overlay of a hit taken, the dark of the dead and the count, and
// the panels' lines, letters, icons and map.

#include "frame.slang"

struct Over {
    float4 clip : SV_Position;
    // The ray through this point of the screen, along the head's right, up and forward.
    [[vk::location(0)]] float3 ray;
}

// One triangle over the whole screen, drawn last over everything.
[shader("vertex")]
Over overlay_vs(uint vertex : SV_VulkanVertexID, uint view : SV_ViewID) {
    let at = float2(float((vertex << 1u) & 2u), float(vertex & 2u)) * 2.0 - 1.0;
    var output: Over;
    output.clip = float4(at, 0.5, 1.0);
    let ray = frame.sky_z[view].xyz + at.x * frame.sky_x[view].xyz + at.y * frame.sky_y[view].xyz;
    output.ray = float3(dot(ray, frame.head[0].xyz), dot(ray, frame.head[1].xyz), dot(ray, frame.head[2].xyz));
    return output;
}

// `colour` at `alpha` laid over `under`, whose own alpha is how much of the view it hides so far.
float4 laid(float4 under, float3 colour, float alpha) {
    let a = clamp(alpha, 0.0, 1.0);
    let hidden = a + under.a * (1.0 - a);
    return float4((colour * a + under.rgb * under.a * (1.0 - a)) / max(hidden, 1e-5), hidden);
}

// How far `p` is from the stroke from `a` to `b`.
float stroke(float2 p, float2 a, float2 b) {
    let along = clamp(dot(p - a, b - a) / dot(b - a, b - a), 0.0, 1.0);
    return length(p - a - (b - a) * along);
}

// Where the hit arcs ring the middle of the view, the tangent of the angle from straight ahead, and
// half of how wide each is round the ring, radians.
static const float ARC_RING = 0.4;
static const float ARC_HALF = 0.4;
// Where the count stands under the middle of the view, and half its height, tangents.
static const float2 COUNT_AT = float2(0.0, -0.3);
static const float COUNT_HALF = 0.07;

[shader("fragment")]
float4 overlay_fs(Over input) : SV_Target {
    // Where in the view this is: the tangents of the angles right of and above where the head
    // faces, the same place in both eyes.
    let at = input.ray.xy / max(input.ray.z, 1e-3);
    let r = length(at);
    var over = float4(0.0);
    // The dark of the dead closes in from the rim and dims the middle.
    over = laid(over, float3(0.05, 0.01, 0.01), frame.overlay.z * lerp(0.5, 0.95, smoothstep(0.15, 0.85, r)));
    // A ghost's veil: pale and thin, thicker at the rim, red where it may not take shape.
    let veil = lerp(float3(0.72, 0.84, 1.0), float3(0.85, 0.16, 0.1), frame.overlay_marks.z);
    over = laid(over, veil, frame.overlay.w * (0.07 + lerp(0.35, 0.25, frame.overlay_marks.z) * smoothstep(0.3, 1.0, r)));
    // A hit taken, or the heart beating: red in from the rim.
    over = laid(over, float3(0.7, 0.02, 0.02), frame.overlay.x * 0.8 * smoothstep(0.55, 1.2, r));
    // One's own blood: blots low in the view and out at its sides.
    let low = smoothstep(0.45, 0.9, r) * smoothstep(0.25, -0.35, at.y);
    if (frame.overlay.y * low > 0.0) {
        let blots = smoothstep(0.58, 0.66, value(at * 13.0 + float2(3.1, 7.7)));
        over = laid(over, float3(0.32, 0.0, 0.0), frame.overlay.y * low * blots * 0.9);
    }
    // The arcs towards where harm came from: straight ahead is up, behind is down.
    let band = smoothstep(ARC_RING - 0.05, ARC_RING - 0.025, r) * smoothstep(ARC_RING + 0.05, ARC_RING + 0.025, r);
    if (band > 0.0 && frame.arcs[0].y + frame.arcs[0].w + frame.arcs[1].y + frame.arcs[1].w + frame.arcs[2].y + frame.arcs[2].w > 0.0) {
        let bearing = atan2(at.x, at.y);
        for (var pair = 0; pair < 3; pair++) {
            let two = frame.arcs[pair];
            for (var which = 0; which < 2; which++) {
                let arc = select(which == 1, two.zw, two.xy);
                let off = abs(atan2(sin(bearing - arc.x), cos(bearing - arc.x)));
                over = laid(over, float3(1.0, 0.12, 0.08), arc.y * band * smoothstep(ARC_HALF, ARC_HALF * 0.7, off));
            }
        }
    }
    // The mark of a shot that landed: four ticks round where the gun points, larger and red for a kill.
    let marked = at - frame.marks_at.xy;
    if ((frame.overlay_marks.x > 0.0 && length(marked) < 0.08)) {
        let size = lerp(1.0, 1.6, frame.overlay_marks.y);
        let p = abs(marked) / size;
        let along = (p.x + p.y) * 0.70710678;
        let across = abs(p.x - p.y) * 0.70710678;
        let tick = smoothstep(0.0035, 0.002, across) * smoothstep(0.012, 0.014, along) * smoothstep(0.036, 0.034, along);
        over = laid(over, lerp(float3(1.0), float3(1.0, 0.15, 0.1), frame.overlay_marks.y), frame.overlay_marks.x * tick);
    }
    // The count: a digit of seven strokes.
    if (frame.overlay_marks.w >= 0.0) {
        let p = (at - COUNT_AT) / COUNT_HALF;
        if ((abs(p.x) < 0.8 && abs(p.y) < 1.3)) {
            // Which strokes each digit lights: the top, the two on the right from the top, the
            // bottom, the two on the left from the bottom, and the middle one, a bit each.
            uint lit[10] = { 0x3fu, 0x06u, 0x5bu, 0x4fu, 0x66u, 0x6du, 0x7du, 0x07u, 0x7fu, 0x6fu };
            let strokes = lit[uint(clamp(frame.overlay_marks.w, 0.0, 9.0))];
            let w = 0.5;
            float4 ends[7] = { float4(-w, 1.0, w, 1.0), float4(w, 1.0, w, 0.0), float4(w, 0.0, w, -1.0), float4(-w, -1.0, w, -1.0), float4(-w, -1.0, -w, 0.0), float4(-w, 0.0, -w, 1.0), float4(-w, 0.0, w, 0.0) };
            var nearest = 1e9;
            for (var k = 0u; k < 7u; k++) {
                if ((strokes & (1u << k)) != 0u) {
                    nearest = min(nearest, stroke(p, ends[k].xy, ends[k].zw));
                }
            }
            over = laid(over, float3(1.0, 0.95, 0.9), smoothstep(0.13, 0.09, nearest) * 0.9);
        }
    }
    if (over.a < 0.004) {
        discard;
    }
    return over;
}

struct Penned {
    float4 clip : SV_Position;
    // Where this point is from the line's middle, along it and across it, metres.
    [[vk::location(0)]] float2 local;
    // Half its length, its breadth, its radius and its hollow band.
    [[vk::location(1)]] nointerpolation float4 shape;
    [[vk::location(2)]] nointerpolation float4 colour;
    // What it shows (`Mark`'s `shape.w`) and what that carries.
    [[vk::location(3)]] nointerpolation float4 fill;
    [[vk::location(4)]] nointerpolation float kind;
}

// A line of a panel: a box round it, two triangles, reaching a little past its edge for the edge to
// be smoothed in. A letter's or an icon's box is its cell, whose edge is already clear.
[shader("vertex")]
Penned hud_vs(uint vertex : SV_VulkanVertexID, uint index : SV_VulkanInstanceID, uint view : SV_ViewID) {
    let mark = marks[index];
    float2 corners[6] = { float2(-1.0, -1.0), float2(1.0, -1.0), float2(1.0, 1.0), float2(-1.0, -1.0), float2(1.0, 1.0), float2(-1.0, 1.0) };
    let corner = corners[vertex];
    let cell = mark.shape.w > 0.5 && mark.shape.w < 2.5;
    // Some two pixels at that distance, or more.
    let pad = select(cell, 0.0, max(length(mark.centre.xyz - frame.eye[view].xyz) * 0.003, 0.0002));
    let reach = float2(mark.centre.w + mark.along.w + pad, mark.across.w + mark.along.w + pad);
    let local = corner * reach;
    let world = mark.centre.xyz + mark.along.xyz * local.x + mark.across.xyz * local.y;
    var output: Penned;
    output.clip = seen(view, world);
    output.local = local;
    output.shape = float4(mark.centre.w, mark.across.w, mark.along.w, mark.shape.x);
    output.colour = mark.colour;
    output.fill = mark.fill;
    output.kind = mark.shape.w;
    return output;
}

// The paper the map is drawn on where it has no tile (the importer's `LAND`, #e9e5d9), linear.
static const float3 PAPER = float3(0.820, 0.789, 0.701);

// A scope's lens with nothing drawn behind it: dark glass, linear.
static const float3 LENS_DARK = float3(0.004, 0.006, 0.008);

// How much of a pixel the line covers, from how far it is from the line's edge (negative inside),
// and what it shows there. Everything is read whatever the line shows, as a pixel's neighbours' rates
// of change are only known so.
[shader("fragment")]
float4 hud_fs(Penned input) : SV_Target {
    let q = abs(input.local) - input.shape.xy;
    var edge = length(max(q, float2(0.0))) + min(max(q.x, q.y), 0.0) - input.shape.z;
    if (input.shape.w > 0.0) {
        edge = abs(edge + input.shape.w * 0.5) - input.shape.w * 0.5;
    }
    let pixel = max(length(fwidth(input.local)) * 0.7, 1e-6);
    let cover = clamp(0.5 - edge / pixel, 0.0, 1.0);

    // A letter or an icon: its cell, across the box.
    let across = clamp(input.local / max(input.shape.xy, float2(1e-6)) * 0.5 + 0.5, float2(0.0), float2(1.0));
    let at = lerp(input.fill.xy, input.fill.zw, float2(across.x, 1.0 - across.y));
    let texel = atlas.SampleGrad(ground_sampler, at, ddx(at), ddy(at));
    // A letter's edge is where its distance is a half, smoothed over a pixel's change of it.
    let letter = clamp((texel.a - 0.5) / max(fwidth(texel.a), 1e-4) + 0.5, 0.0, 1.0);
    let picture = float4(pow(texel.rgb / max(texel.a, 1e-4), float3(2.2)), texel.a);

    // The map: the world's point under this one, the tile it is in, and its layer of `map_tiles`.
    let world = input.fill.xy + input.local.x * input.fill.zw + input.local.y * float2(input.fill.w, -input.fill.z);
    let tiles = (world - frame.map.xy) / max(frame.map.z, 1.0);
    let tile = floor(tiles);
    let off = tile - frame.map_tiles.xy;
    let wrapped = int2(tile - 3.0 * floor(tile / 3.0));
    let layer = wrapped.x + 3 * wrapped.y;
    let held = all(abs(off) <= float2(1.0)) && ((uint(frame.map.w) >> uint(layer)) & 1u) == 1u;
    let ground = map_tiles.SampleGrad(ground_sampler, float3(tiles - tile, layer), ddx(tiles), ddy(tiles)).rgb;
    let map = select(held, ground, PAPER);

    // A scope's lens: its picture across the disc, the top of it up the panel, darker towards the rim
    // as a lens is; dark glass when no scope was drawn this frame.
    let disc = input.local / max(input.shape.z, 1e-6);
    let through = scope_picture.SampleLevel(ground_sampler, disc * float2(0.5, -0.5) + 0.5, 0.0).rgb;
    let rim = 1.0 - 0.92 * smoothstep(0.78, 1.0, length(disc));
    let lens = lerp(LENS_DARK, through, frame.scope.x) * rim;

    if (input.kind > 3.5) {
        return float4(lens * input.colour.rgb, input.colour.a * cover);
    }
    if (input.kind > 2.5) {
        return float4(map * input.colour.rgb, input.colour.a * cover);
    }
    if (input.kind > 1.5) {
        return float4(picture.rgb * input.colour.rgb, picture.a * input.colour.a);
    }
    if (input.kind > 0.5) {
        return float4(input.colour.rgb, input.colour.a * letter);
    }
    return float4(input.colour.rgb, input.colour.a * cover);
}
