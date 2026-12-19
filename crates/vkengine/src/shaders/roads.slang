#pragma once

// What is draped on the ground or strung over it: roads and paths with their asphalt and worn earth,
// the tyres' marks, and fences, nets and wires.

#include "frame.slang"

// How much nearer a ribbon is drawn for each step of its layer's place in the order (half its
// `Ribbon::offset`), as a share of its
// distance: the ground under it is simplified with distance, and would cut through it.
static const float RIBBON_BIAS = 0.0004;

// A vertex of a road, a path or a track draped on the ground (`draped_of` in `world.rs`).
struct RoadVertex {
    [[vk::location(0)]] float3 position;
    // w: the layer's place in the order in its low five bits, and above them how ragged its edge
    // is worn.
    [[vk::location(1)]] float4 normal;
    // a: how far from the middle of the paved or worn surface to its edge this is.
    [[vk::location(2)]] float4 colour;
    // Asphalt: how far along its road this is, steps of `ROAD_ALONG`; how far right of the road's
    // middle, centimetres and `ROAD_ASIDE` more; the road's half width, centimetres; and
    // `ROAD_ASPHALT`, with `ROAD_PAINTED` where it has lines.
    [[vk::location(3)]] uint4 extra;
}

// A draped ribbon's surface.
struct Road {
    float4 clip : SV_Position;
    [[vk::location(0)]] float3 normal;
    [[vk::location(1)]] float3 reach;
    [[vk::location(2)]] float3 shadow;
    // Its colour, linear.
    [[vk::location(3)]] float3 paint;
    [[vk::location(4)]] float4 horizon;
    // Where it is in the world, metres.
    [[vk::location(5)]] float2 world;
    // x: how far from the middle to the edge, 0 to 1; y: how ragged its edge is worn; z: how far
    // along its road, metres; w: how far right of the road's middle, metres.
    [[vk::location(6)]] float4 lie;
    // x: the road's half width, metres; y: 1 on asphalt; z: 1 on a road with lines.
    [[vk::location(7)]] float3 road;
}

static const float ROAD_ALONG = 0.1;
static const float ROAD_ASIDE = 300.0;
static const uint ROAD_ASPHALT = 1u;
static const uint ROAD_PAINTED = 2u;

[shader("vertex")]
Road ribbon_vs(RoadVertex v, uint draw : SV_VulkanInstanceID, uint view : SV_ViewID) {
    let about = v.position + draws[draw].xyz;
    let base = lit_at(about, v.normal.xyz, view);
    var output: Road;
    output.clip = base.clip;
    output.normal = base.normal;
    output.reach = base.reach;
    output.shadow = base.shadow;
    output.horizon = base.horizon;
    output.paint = pow(v.colour.rgb, float3(2.2));
    let packed = uint(v.normal.w * 127.0 + 0.5);
    let ragged = float(packed >> 5u);
    // Depth is reversed, the near plane over the distance: more is nearer.
    output.clip.z *= 1.0 + float(packed & 31u) * RIBBON_BIAS;
    output.world = about.xz + frame.origin.xz + frame.origin_rest.xz;
    // `RAGGED` in `engine.rs`, as steps added up.
    output.lie = float4(v.colour.a, 0.1 * step(0.5, ragged) + 0.4 * step(1.5, ragged) + 0.5 * step(2.5, ragged), float(v.extra.x) * ROAD_ALONG, float(v.extra.y) * 0.01 - ROAD_ASIDE);
    output.road = float3(float(v.extra.z) * 0.01, float(v.extra.w & ROAD_ASPHALT), float((v.extra.w & ROAD_PAINTED) >> 1u));
    return output;
}

// A mark on the ground is drawn this much nearer, as a share of its distance: over every ribbon's
// own step (`RIBBON_BIAS`, at most 30 of them).
static const float RUT_BIAS = 0.0124;

// A mark on the ground: its quad, two triangles, with its colour in `paint` and how much it hides
// in `wear.x`.
[shader("vertex")]
Lit rut_vs(uint vertex : SV_VulkanVertexID, uint index : SV_VulkanInstanceID, uint view : SV_ViewID) {
    let rut = ruts[index];
    // Two triangles: a, b, c and c, b, d. Picked with selects, not from an array: some drivers get an
    // array indexed by a variable wrong.
    let first = select(vertex == 0u, rut.a, select(vertex == 1u || vertex == 4u, rut.b, rut.c));
    let corner = select(vertex == 5u, rut.d, first);
    var output = lit_at(corner.xyz, float3(0.0, 1.0, 0.0), view);
    // Depth is reversed, the near plane over the distance: more is nearer.
    output.clip.z *= 1.0 + RUT_BIAS;
    output.paint = float3(rut.a.w, rut.b.w, rut.c.w);
    output.wear = float4(rut.d.w, 0.0, 0.0, 0.0);
    return output;
}

// Lit as the flat ground under it is, so a mark darkens with the road at night, lies in the shadows
// that fall on it and shows in headlights.
[shader("fragment")]
float4 rut_fs(Lit input) : SV_Target {
    return float4(half4(shade(half3(input.paint), float3(0.0, 1.0, 0.0), input).rgb, half(input.wear.x)));
}

// What a worn path's bare earth fades to at its edge, a share of its own colour (`WORN_VERGE`),
// and a stone or root showing through the dirt.
static const half3 WORN_VERGE = half3(0.62h, 0.8h, 0.5h);
static const half WORN_STONE = 0.55h;

// A worn path (`wornLook` in the browser's engine, without the ground's own colour at its edge):
// its edge ragged, eaten into by clumps of what grows beside it and fading to green before it ends,
// damp in its low patches and pale on the high ones, with the odd stone. w is 0 where the ground
// has grown over it.
half4 worn_look(half3 rgb, float2 world, float across, float ragged, float pixel) {
    let near = half(1.0 - smoothstep(0.05, 0.3, pixel));
    let clumps = 0.65h * value(world * 1.1 + float2(41.0, 7.0)) + 0.35h * lerp(0.5h, value(world * 3.7 + float2(3.0, 59.0)), near);
    let rag = half(ragged);
    let lie = half(across) + (clumps - 0.5h) * rag;
    let keep = step(lie, 1.0h - 0.3h * rag);
    let damp = value(world * 0.4 + float2(13.0, 77.0));
    var c = rgb * lerp(0.78h, 1.1h, smoothstep(0.25h, 0.75h, damp));
    let fade = smoothstep(0.3h, 0.75h, lie) * rag;
    c = lerp(c, rgb * WORN_VERGE, fade);
    // A stone or root in about one cell in eight of a third-metre grid, gone where it is under a pixel.
    if (near > 0.0h) {
        let p = world * 3.0;
        let cell = floor(p);
        let at = int2(cell);
        if (hash(at) >= 0.88) {
            let spot = float2(hash(at + int2(101, 57)), hash(at + int2(7, 211))) * 0.6 + 0.2;
            let stone = half(1.0 - smoothstep(0.1, 0.1 + pixel * 3.0, length(p - cell - spot))) * near * (1.0h - fade);
            c = lerp(c, c * WORN_STONE, stone);
        }
    }
    return half4(c, keep);
}

// Asphalt (`asphalt.wgsl.ts` in the browser's engine): a mended patch's fresher tar and the sealed
// seam round it, a crack and the tar a sealed one is filled with, and the tar along a joint down
// the middle, as shares of the colour.
static const float ASPHALT_PATCH = 0.78;
static const float ASPHALT_SEAM = 0.5;
static const float ASPHALT_CRACK = 0.55;
static const float ASPHALT_TAR = 0.42;
static const float ASPHALT_JOINT = 0.72;
// How long a stretch of road may hold one mended patch, metres, and the share of stretches that do.
static const float ASPHALT_PATCH_STRETCH = 11.0;
static const float ASPHALT_PATCH_SHARE = 0.35;
// How wide a crack is, metres, and a sealed crack's tar.
static const float ASPHALT_CRACK_WIDTH = 0.012;
static const float ASPHALT_TAR_WIDTH = 0.05;

// A line of `width` metres centred `d` metres away, its edges softened over `aa` metres.
float asphalt_stripe(float d, float width, float aa) {
    return 1.0 - smoothstep(width * 0.5 - aa, width * 0.5 + aa, abs(d));
}

// `value` at `p` with its slope, from the same four corners: (value, d/dx, d/dz).
float3 value_slope(float2 p) {
    let cell = floor(p);
    let f = p - cell;
    let u = f * f * (3.0 - 2.0 * f);
    let du = 6.0 * f * (1.0 - f);
    let at = int2(cell);
    let a = hash(at);
    let b = hash(at + int2(1, 0));
    let c = hash(at + int2(0, 1));
    let d = hash(at + int2(1, 1));
    let k = a - b - c + d;
    return float3(a + (b - a) * u.x + (c - a) * u.y + k * u.x * u.y, du.x * (b - a + k * u.y), du.y * (c - a + k * u.x));
}

// How far `p` is from the line a crack follows, metres: where a broad wander with a finer one on it
// crosses a half, its value there over how steeply it changes.
float asphalt_crack(float2 p, float scale, float2 offset) {
    let broad = value_slope(p * scale + offset);
    let fine = value_slope(p * scale * 4.3 + offset.yx);
    let v = 0.7 * broad.x + 0.3 * fine.x;
    let slope = (0.7 * broad.yz + 0.3 * 4.3 * fine.yz) * scale;
    return abs(v - 0.5) / max(length(slope), 0.05);
}

// A paved road (`asphaltLook`, without its paint, which is triangles here, and the dust off the
// ground): the tarmac's broad mottling, mended patches laid along the road, cracks and a sealed
// joint, grit close up, and an edge that is dusty and crumbles. `inside` runs 0 in the middle to 1
// at the edge; `along` and `lateral` place the point on the road's own line, metres; `half` is its
// half width; `joined` is whether it has a joint down its middle. w is 0 where the edge has
// crumbled away.
float4 asphalt_look(float3 rgb, float2 world, float inside, float along, float lateral, float half_width, bool joined, float pixel) {
    let grit = 1.0 - smoothstep(0.006, 0.03, pixel);
    let close = 1.0 - smoothstep(0.03, 0.12, pixel);
    let aa = max(pixel * 0.75, 0.004);
    let broad = 0.6 * value(world * 0.11 + float2(17.0, 5.0)) + 0.4 * value(world * 0.37 + float2(3.0, 91.0));
    var c = rgb * lerp(0.86, 1.12, broad);

    // A mended patch: a rectangle along the road, in some stretches of it.
    let stretch = floor(along / ASPHALT_PATCH_STRETCH);
    let ix = int(stretch);
    var mended = 0.0;
    if ((hash(int2(ix + 313, 71)) >= 1.0 - ASPHALT_PATCH_SHARE)) {
        let shape = hash(int2(ix + 5, 17));
        let span = lerp(1.2, 6.0, hash(int2(ix + 29, 3)));
        let start = stretch * ASPHALT_PATCH_STRETCH + (ASPHALT_PATCH_STRETCH - span) * hash(int2(ix + 11, 43));
        // Across: a wheel track, a lane, or a small square anywhere.
        let side = select(hash(int2(ix + 61, 13)) > 0.5, 1.0, -1.0);
        var across = float2(side * half_width * 0.5, 0.45);
        var long = float2(start + span * 0.5, span * 0.5);
        if (shape > 0.7) {
            across = float2(side * half_width * 0.45, half_width * 0.45);
        } else if (shape < 0.25) {
            let size = lerp(0.4, 0.9, hash(int2(ix + 7, 91)));
            across = float2((hash(int2(ix + 47, 23)) * 2.0 - 1.0) * (half_width - 1.0), size);
            long = float2(start + size, size);
        }
        let d = abs(float2(along - long.x, lateral - across.x)) - float2(long.y, across.y);
        // Distance outside the patch, metres (negative inside), its corners a little rounded.
        let box = length(max(d + 0.08, float2(0.0))) + min(max(d.x, d.y) + 0.08, 0.0) - 0.08;
        mended = 1.0 - smoothstep(-aa, aa, box);
        c = lerp(c, c * ASPHALT_PATCH, mended);
        c = lerp(c, c * ASPHALT_SEAM, asphalt_stripe(box, 0.04, aa) * close * 0.6);
    }

    // The finer details are worked out only where they can show: most of a road's pixels are far
    // off, and the noise is what a pixel costs.
    if (grit > 0.0) {
        let pale = smoothstep(0.7, 0.78, value(world * 29.0 + float2(7.0, 31.0)));
        let dark = smoothstep(0.68, 0.76, value(world * 53.0 + float2(61.0, 2.0)));
        c *= 1.0 + grit * (0.18 * pale - 0.14 * dark);
    }
    // Cracks in about a fifth of the road, some sealed with a strip of tar, which shows farther off.
    let seen = 1.0 - smoothstep(0.03, 0.25, pixel);
    if (seen > 0.0 && mended < 1.0) {
        let cracked = smoothstep(0.62, 0.7, value(world * 0.07 + float2(41.0, 113.0)));
        if (cracked > 0.0) {
            let sealed = step(0.55, value(world * 0.05 + float2(7.0, 3.0)));
            let fade = lerp(close, seen, sealed);
            if (fade > 0.0) {
                let at = asphalt_crack(world, 0.45, float2(101.0, 37.0));
                let width = lerp(ASPHALT_CRACK_WIDTH, ASPHALT_TAR_WIDTH, sealed);
                let crack = asphalt_stripe(at, max(width, pixel * 0.6), aa) * cracked * (1.0 - mended) * fade;
                c = lerp(c, c * lerp(ASPHALT_CRACK, ASPHALT_TAR, sealed), crack);
            }
        }
    }
    // The joint down the middle of a painted road, sealed with tar along some stretches of it.
    let joint_seen = 1.0 - smoothstep(0.03, 0.2, pixel);
    if ((joined && joint_seen > 0.0 && abs(lateral) < 0.2)) {
        let joint = lateral + 0.06 * (value(float2(along * 0.35, 5.0)) - 0.5);
        let jointed = smoothstep(0.62, 0.7, value(float2(along * 0.015, 61.0)));
        c = lerp(c, c * ASPHALT_JOINT, asphalt_stripe(joint, ASPHALT_TAR_WIDTH, aa) * jointed * (1.0 - mended) * joint_seen);
    }
    // The edge: dusty and crumbling over its last half metre, and broken unevenly into the shoulder.
    let inward = (1.0 - inside) * half_width;
    var keep = 1.0;
    if (inward < 0.5) {
        let crumble = value(world * 2.6 + float2(23.0, 53.0)) - 0.5;
        keep = step(crumble * 0.25, inward);
        c = lerp(c, c * float3(1.12, 1.08, 1.0), (1.0 - smoothstep(0.0, 0.5, inward)) * 0.6);
    }
    return float4(c, keep);
}

// A ribbon: asphalt and worn paths as the browser paints them, the others (rails' beds, ski
// tracks, the lines on a road) in their own colour.
[shader("fragment")]
float4 ribbon_fs(Road input) : SV_Target {
    // What is worn or crumbled away of the edge is given back as no alpha, never discarded: a draw that
    // discards is depth-tested late on the headset's GPU, so the road behind a house would be shaded.
    var colour = half3(input.paint);
    var keep = 1.0h;
    if ((plain() & PLAIN_ROADS) == 0u) {
        let pixel = length(fwidth(input.world)) * 0.7;
        var look = half4(colour, 1.0h);
        if (input.road.y > 0.5) {
            look = half4(asphalt_look(input.paint, input.world, input.lie.x, input.lie.z, input.lie.w, input.road.x, input.road.z > 0.5, pixel));
        } else if (input.lie.y > 0.0) {
            look = worn_look(colour, input.world, input.lie.x, input.lie.y, pixel);
        }
        colour = look.rgb;
        keep = look.w;
    }
    var lit: Lit;
    lit.reach = input.reach;
    lit.shadow = input.shadow;
    lit.horizon = input.horizon;
    return float4(half4(shade(colour, normalize(input.normal), lit).rgb, keep));
}

// A vertex of what is strung between posts and poles (`lines_of` in `world.rs`).
struct StrungVertex {
    [[vk::location(0)]] float3 position;
    // A wire: the way it runs, and in w which side of it this is and how far it swings in the wind,
    // 63rds. Netting: its normal.
    [[vk::location(1)]] float4 normal;
    // a: a wire's radius, as a share of `WIRE_RADIUS`.
    [[vk::location(2)]] float4 colour;
    // Netting: how far along the fence and how high over its foot, centimetres, the height with
    // `NET_UNDER` added; w: 1 on netting, 0 on a wire.
    [[vk::location(3)]] uint4 extra;
}

struct Strung {
    float4 clip : SV_Position;
    [[vk::location(0)]] float3 reach;
    [[vk::location(1)]] float3 shadow;
    [[vk::location(2)]] float3 paint;
    [[vk::location(3)]] float3 horizon;
    // A wire: the way it runs. Netting: xy how far along the fence and how high, metres.
    [[vk::location(4)]] float3 lie;
    // x: 1 on netting; y: how much of the width it is drawn at a wire fills.
    [[vk::location(5)]] float2 kind;
}

// A wire's radius is its colour's alpha times this, metres; how far the wind swings the middle of a
// span, metres; and half the width a wire is never drawn under, pixels (`lines.ts`).
static const float WIRE_RADIUS = 0.02;
static const float WIRE_SWAY = 0.12;
static const float WIRE_HALF_PIXELS = 0.7;
static const float NET_UNDER = 1.0;

[shader("vertex")]
Strung strung_vs(StrungVertex v, uint draw : SV_VulkanInstanceID, uint view : SV_ViewID) {
    var world = v.position + draws[draw].xyz;
    var output: Strung;
    output.paint = pow(v.colour.rgb, float3(2.2));
    if (v.extra.w == 1u) {
        output.lie = float3(float2(v.extra.xy) * 0.01 - float2(0.0, NET_UNDER), 0.0);
        output.kind = float2(1.0, 1.0);
    } else {
        // A wire is a ribbon turned to face the eye, pushed out to a pixel's width where it would be
        // thinner, and swung by the wind between its poles.
        let packed = v.normal.w * 127.0 / 63.0;
        let along = normalize(v.normal.xyz);
        let aside = normalize(float3(-along.z, 0.0, along.x) + float3(1e-6, 0.0, 0.0));
        let t = frame.puffs.w;
        let place = world.xz + frame.origin.xz;
        let gust = sin(t * 0.8 + dot(place, float2(0.031, 0.047))) * 0.7 + sin(t * 1.9 + place.x * 0.11) * 0.3;
        world += aside * (abs(packed) - 1.0) * WIRE_SWAY * gust;
        let to_eye = frame.eye[view].xyz - world;
        let across = normalize(cross(along, to_eye) + float3(0.0, 1e-6, 0.0));
        let radius = v.colour.a * WIRE_RADIUS;
        // The metres a pixel spans at the wire: the picture is as many pixels high as `eye.w`, and
        // the projection's second row says how much of its height a metre at one metre is.
        let scale = clip_rise(view);
        let pixel = 2.0 * length(to_eye) / max(scale * frame.eye[view].w, 1.0);
        let half_width = max(radius, WIRE_HALF_PIXELS * pixel);
        world += across * sign(packed) * half_width;
        output.lie = along;
        output.kind = float2(0.0, clamp(radius / half_width, 0.0, 1.0));
    }
    output.clip = seen(view, world);
    output.reach = world - frame.eye[view].xyz;
    output.shadow = (in_shadow_map(world)).xyz;
    output.horizon = horizon(output.reach);
    return output;
}

// How much of a pixel the lines of a grid cover: `coord` counts the lines, each `width` of the
// gap between two. Past where they blur together it is their share of the ground.
float net_lines(float coord, float width) {
    let w = max(fwidth(coord), 1e-4);
    let f = abs(frac(coord + 0.5) - 0.5);
    let sharp = clamp((width * 0.5 - f) / w + 0.5, 0.0, 1.0);
    return lerp(sharp, width, smoothstep(0.35, 1.0, w));
}

// A wire, round, lit whichever way it faces unless the sun shines along it, and as see-through as
// it is thinner than it is drawn; or a game fence's netting, graduated as one is: the rows close
// together at the foot, where small animals would get through, and wider toward the top, with
// uprights every 15 cm, and far off a faint grey veil.
[shader("fragment")]
float4 strung_fs(Strung input) : SV_Target {
    let edge = max(abs(input.shadow.x), abs(input.shadow.y));
    let shadowed = shadow_map.SampleCmpLevelZero(shadow_sampler, float2(input.shadow.x, -input.shadow.y) * 0.5 + 0.5, input.shadow.z);
    let sunlit = lerp(shadowed, 1.0, smoothstep(0.85, 1.0, edge));
    let far = length(input.reach);
    var lit = float3(0.0);
    var cover = 0.0;
    if (input.kind.x > 0.5) {
        let h = max(input.lie.y, 0.0);
        let spacing = 0.08 * (0.4 + h);
        let rows = net_lines(log(1.0 + h / 0.4) / 0.08, 0.004 / spacing);
        let uprights = net_lines(input.lie.x / 0.15, 0.004 / 0.15);
        cover = max(max(rows, uprights), 0.1 * smoothstep(4.0, 40.0, far));
        lit = frame.light.rgb * 0.6 * sunlit + lerp(frame.ground_fill.rgb, frame.sky_fill.rgb, 0.6);
    } else {
        let sun = 1.0 - abs(dot(normalize(input.lie), frame.towards.xyz));
        cover = pow(input.kind.y, 0.75);
        lit = frame.light.rgb * (0.3 + 0.55 * sun) * sunlit + lerp(frame.ground_fill.rgb, frame.sky_fill.rgb, 0.7);
    }
    let haze = 1.0 - exp(-far * frame.tint.w);
    return float4(half4(tone(half3(lerp(input.paint * lit, input.horizon, haze))), half(cover)));
}
