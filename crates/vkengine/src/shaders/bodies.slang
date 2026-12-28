#pragma once

// What moves through the world: vehicles and their panes, people skinned to their joints, the
// shadows both cast, and the scars a hit leaves on a hull.

#include "frame.slang"

// The rim light of what moves through the world (`FIGURE` in the browser's `lit.ts`), and, as
// shares of the sun's light here: how far the surface must be turned from the eye before it is at
// half strength (1 is edge-on), how gradually it comes in on either side of that, and how much of
// the sky's and the sun's light it takes. Soft, so it lights a figure's edges without laying flat
// patches over a face's gentle curves.
static const float RIM = 0.8;
static const float RIM_FROM = 0.62;
static const float RIM_SOFT = 0.3;
static const half RIM_SKY = 0.69h;
static const half RIM_SUN = 0.94h;
// The highlight on paint: how tight the spot is, and how bright at full gloss.
static const float GLOSS_POWER = 48.0;
static const half GLOSS_STRENGTH = 1.41h;

// A body or a figure: lit as any surface, with its own light (`Body::glow`), soft light growing
// toward its outline, more on the side toward the sun, and one hard-edged spot where its paint
// mirrors the sun toward the eye. The rim goes by the normal, not by pixels, so it is as wide on a
// far figure as on a near one. Neither is dimmed by the shadow map: the ramp has them dark where
// they are turned from the sun.
[shader("fragment")]
float4 body_fs(Lit input) : SV_Target {
    return float4(body_shade(half3(input.paint), normalize(input.normal), input, half3(0.0h), 1.0h));
}

// A body's surface of colour `paint` facing `n`, with `heat` of its own light added and its gloss
// dimmed by `shine`.
half4 body_shade(half3 paint, float3 n, Lit input, half3 heat, half shine) {
    var glow = paint * half(input.wear.x) + heat;
    if (input.wear.y + input.wear.z > 0.0) {
        let to_eye = -normalize(input.reach);
        let facing = dot(n, frame.towards.xyz);
        let band = half(smoothstep(RIM_FROM - RIM_SOFT, RIM_FROM + RIM_SOFT, 1.0 - max(dot(n, to_eye), 0.0)));
        glow += paint * (band * half(input.wear.y)) * (half3(frame.sky_fill.rgb) * RIM_SKY + half3(frame.light.rgb) * (half(smoothstep(-0.3, 0.5, facing)) * RIM_SUN));
        let mirror = pow(max(dot(n, normalize(frame.towards.xyz + to_eye)), 0.0), GLOSS_POWER);
        glow += half3(frame.light.rgb) * (half(smoothstep(0.45, 0.6, mirror) * step(0.0, facing) * input.wear.z) * shine * GLOSS_STRENGTH);
    }
    return shade_glowing(paint, n, input, glow);
}

// A body's vertex: a mesh's, and where it is in the picture it is painted from and which layer of
// `pictures` that is, where its fourth is `PICTURED` (`models::PICTURED`).
struct BodyVertex {
    [[vk::location(0)]] float3 position;
    [[vk::location(1)]] float4 normal;
    [[vk::location(2)]] float4 colour;
    [[vk::location(3)]] uint4 extra;
}

static const uint PICTURED = 1u;

// A body that may be scarred: as `Lit`, and where the surface is in its shape's own frame, which way
// it faces there, the world's up there, how the shape is turned, and its stretch of `scars` with its
// grime (`Body::scarred`); and where it is in the layer of `pictures` it is painted from, the layer
// under nought for none.
struct Hull {
    float4 clip : SV_Position;
    [[vk::location(0)]] float3 normal;
    [[vk::location(1)]] float3 reach;
    [[vk::location(2)]] float3 shadow;
    [[vk::location(3)]] float3 paint;
    [[vk::location(4)]] float4 horizon;
    [[vk::location(5)]] float4 wear;
    [[vk::location(6)]] float3 local;
    [[vk::location(7)]] float3 local_normal;
    [[vk::location(8)]] nointerpolation float3 up;
    [[vk::location(9)]] nointerpolation float4 turn;
    [[vk::location(10)]] nointerpolation float3 scarred;
    [[vk::location(11)]] float2 uv;
    [[vk::location(12)]] nointerpolation int layer;
}

// A scarred body's bare metal (where the paint is torn off), its char and its holes, linear; dried
// blood; and how strongly a dent's slope turns its shading.
static const float3 SCAR_BARE = float3(0.46, 0.46, 0.48);
static const float3 SCAR_CHAR = float3(0.018, 0.016, 0.014);
static const float3 SCAR_HOLE_RGB = float3(0.004, 0.003, 0.003);
static const float3 SCAR_BLOOD_RGB = float3(0.22, 0.012, 0.01);
static const float SCAR_RELIEF = 2.4;

[shader("fragment")]
float4 hull_fs(Hull input) : SV_Target {
    // Read whether or not it is used: a read under a branch could not choose its level of detail.
    let picture = pictures.Sample(ground_sampler, float3(input.uv, max(input.layer, 0))).rgb;
    var paint = input.paint * select(input.layer < 0, float3(1.0), picture);
    var lit: Lit;
    lit.clip = input.clip;
    lit.normal = input.normal;
    lit.reach = input.reach;
    lit.shadow = input.shadow;
    lit.paint = paint;
    lit.horizon = input.horizon;
    lit.wear = input.wear;
    var n = normalize(input.normal);
    // Glass (a vehicle's window panes) is laid over what is behind it by as much as it is not seen
    // through, and mirrors what is round it (`glazed`); its own colour is little of what is seen.
    let glass = input.wear.w >= 0.0;
    let solid = half(1.0 - max(input.wear.w, 0.0));
    let body = glass ? GLASS_BODY : 1.0h;
    if (input.scarred.y + input.scarred.z <= 0.0) {
        let shaded = body_shade(half3(paint) * body, n, lit, half3(0.0h), 1.0h).rgb;
        return float4(glass ? glazed(shaded, solid, half3(paint), n, lit) : half4(shaded, solid));
    }
    let look = scar_look(uint(input.scarred.x), uint(input.scarred.y), input.scarred.z, input.local, normalize(input.local_normal), input.up);
    // The dent's slope, from the shape's frame into the world's, along the face.
    let g = spun(normalize(input.turn), look.slope);
    let slope = g - n * dot(g, n);
    paint = lerp(paint, SCAR_BARE, look.bare);
    paint *= 1.0 - look.soot * 0.8;
    paint = lerp(paint, SCAR_CHAR, look.char);
    paint = lerp(paint, look.temper, look.temper_amount);
    paint = lerp(paint, SCAR_BLOOD_RGB, look.blood);
    paint = lerp(paint, SCAR_HOLE_RGB, look.hole);
    paint *= look.shade * clamp(1.0 - SCAR_RELIEF * dot(slope, frame.towards.xyz), 0.35, 1.8);
    n = normalize(n - slope);
    // Soot, char and holes take the shine off the paint.
    let shine = 1.0 - max(max(look.soot, look.char), max(look.hole, look.blood));
    let shaded = body_shade(half3(paint) * body, n, lit, half3(look.heat), half(shine)).rgb;
    return float4(glass ? glazed(shaded, solid, half3(paint), n, lit) : half4(shaded, solid));
}

[shader("vertex")]
Hull body_vs(BodyVertex v, uint index : SV_VulkanInstanceID, uint view : SV_ViewID) {
    let body = bodies[index];
    let base = lit_at(spun(body.turn, v.position) + body.place.xyz, normalize(spun(body.turn, v.normal.xyz)), view);
    var output: Hull;
    output.clip = base.clip;
    output.normal = base.normal;
    output.reach = base.reach;
    output.shadow = base.shadow;
    output.horizon = base.horizon;
    output.paint = pow(v.colour.rgb, float3(2.2));
    // The normal's fourth is 1 on the model's paint.
    let painted = step(0.5, v.normal.w);
    if ((painted * step(0.0, body.finish.x) > 0.5)) {
        output.paint = body.finish.rgb;
    }
    output.wear = float4(body.place.w, RIM * step(0.0, body.finish.w), max(body.finish.w, 0.0) * painted, body.scarred.w);
    output.local = v.position;
    output.local_normal = v.normal.xyz;
    let unturn = float4(-body.turn.xyz, body.turn.w) / max(dot(body.turn, body.turn), 1e-8);
    output.up = normalize(spun(normalize(unturn), float3(0.0, 1.0, 0.0)));
    output.turn = body.turn;
    output.scarred = body.scarred.xyz;
    output.uv = float2(v.extra.xy) / 65535.0;
    output.layer = select(v.extra.w == PICTURED, int(v.extra.z), -1);
    return output;
}

// A figure's vertex: a mesh's, and the four joints it follows with how much of it each moves.
struct Skinned {
    [[vk::location(0)]] float3 position;
    [[vk::location(1)]] float4 normal;
    [[vk::location(2)]] float4 colour;
    [[vk::location(3)]] uint4 joints;
    [[vk::location(4)]] float4 weights;
    // Where it is in the picture it is painted from, and which layer of them: `SKINNED` for the
    // person's own skin, `BARE` for none.
    [[vk::location(5)]] float2 uv;
    [[vk::location(6)]] uint picture;
}

// A figure's vertex's `picture` for skin, and for no picture (`models::SKINNED`, `models::BARE`).
static const uint SKINNED = 65534u;
static const uint BARE = 65535u;

// A figure's surface: as `Lit`, and where it is in the layer of `pictures` it is painted from, the
// layer under nought for none.
struct Clothed {
    float4 clip : SV_Position;
    [[vk::location(0)]] float3 normal;
    [[vk::location(1)]] float3 reach;
    [[vk::location(2)]] float3 shadow;
    [[vk::location(3)]] float3 paint;
    [[vk::location(4)]] float4 horizon;
    [[vk::location(5)]] float4 wear;
    [[vk::location(6)]] float2 uv;
    [[vk::location(7)]] nointerpolation int layer;
    // The role its shirt is marked with, for the vest painted over it (`vested`), or the uniform's mark, whose coat is
    // dyed (`dyed`); 1 for neither.
    [[vk::location(8)]] nointerpolation float role;
}

// `v`, a point (w 1) or a direction (w 0) of a figure as it was bound, where the pose that starts at
// `first` has it.
float3 posed(uint first, uint4 follows, float4 weights, float4 v) {
    var output = float3(0.0);
    for (var k = 0; k < 4; k++) {
        let joint = joints[first + follows[k]];
        output += float3(dot(joint.x, v), dot(joint.y, v), dot(joint.z, v)) * weights[k];
    }
    return output;
}

[shader("vertex")]
Clothed figure_vs(Skinned v, uint index : SV_VulkanInstanceID, uint view : SV_ViewID) {
    let body = bodies[index];
    let first = uint(body.place.w);
    let position = posed(first, v.joints, v.weights, float4(v.position, 1.0));
    let normal = posed(first, v.joints, v.weights, float4(v.normal.xyz, 0.0));
    let lit = lit_at(spun(body.turn, position) + body.place.xyz, spun(body.turn, normal), view);
    var output: Clothed;
    output.clip = lit.clip;
    output.normal = lit.normal;
    output.reach = lit.reach;
    output.shadow = lit.shadow;
    output.horizon = lit.horizon;
    output.wear = lit.wear;
    output.paint = pow(v.colour.rgb, float3(2.2));
    // The normal's fourth is 1 on the outfit, which the figure's own colour tints where it has one:
    // the model's outfit is white but for its shading, as the browser's is. A soldier's uniform is
    // white, and what dyes its coat (`dyed`).
    if ((step(0.5, v.normal.w) * step(0.0, body.finish.x) > 0.5)) {
        output.paint *= body.finish.rgb;
    }
    output.wear.y = RIM;
    output.uv = v.uv;
    // Skin is painted from the person's own (the row's fourth of its finish).
    output.layer = select(v.picture == BARE, -1, select(v.picture == SKINNED, int(body.finish.w), int(v.picture)));
    output.role = v.colour.a;
    return output;
}

// A high-visibility vest, linear, as the browser's `standard.wgsl.ts` has it: an officer's yellow and a
// medic's green-yellow, the reflective bands' grey and the medic's white cross. The vest is its own
// flat cloth: none of the shirt's pattern shows through it.
static const float3 VEST_POLICE = float3(0.716, 0.723, 0.042);
static const float3 VEST_MEDIC = float3(0.578, 0.73, 0.045);
static const float3 VEST_BAND = float3(0.491, 0.533, 0.584);
static const float3 VEST_CROSS = float3(0.807, 0.807, 0.776);

// The colour of the vest's part `step` (fifths of the picture's alpha: 4 the vest, 3 the cross on its
// back, 2 a reflective band; people.py's `VEST`) on a shirt marked for `role` (about 0.5 an officer,
// 0.25 a medic). An officer's vest has no cross.
float3 vest_part(float role, float step) {
    if (step > 3.5) {
        return select(role > 0.375, VEST_POLICE, VEST_MEDIC);
    }
    if (step > 2.5) {
        return select(role > 0.375, VEST_POLICE, VEST_CROSS);
    }
    return VEST_BAND;
}

// What the lace, the crossed belts and the cuffs of a blue coat are, linear (`looks::figure::COAT_YELLOW`), as the
// browser's `standard.wgsl.ts` has it.
static const float3 COAT_YELLOW = float3(0.888, 0.468, 0.032);

// A soldier's uniform, painted `cloth`, with its coat dyed `dye`, as the browser's `standard.wgsl.ts` has it. The
// picture's alpha, `level`, says what is dyed: 1 the coat, 0.6 a cuff, which is but on a blue coat, and 0.2 what is
// painted as it is. On a blue coat what is painted as light as lace is yellow, on any other white.
float3 dyed(float3 cloth, float3 dye, float level) {
    let coat = 2.0 * clamp((level - 0.2) / 0.8, 0.0, 1.0);
    let blue = dye.b > max(4.0 * dye.r, dye.g);
    let lace = smoothstep(0.16, 0.3, min(cloth.r, min(cloth.g, cloth.b)));
    let painted = select(blue, cloth * lerp(float3(1.0), COAT_YELLOW, lace), cloth);
    return lerp(painted, cloth * dye, clamp(select(blue, coat - 1.0, coat), 0.0, 1.0));
}

// `cloth` with a vest painted over it on a shirt marked for `role`, where the picture's alpha is
// `level`: between two parts it blends their colours, as the alpha is blended between the picture's
// pixels, so the vest's edges are smooth.
float3 vested(float3 cloth, float role, float level) {
    if (role > 0.9) {
        return cloth;
    }
    let t = clamp(level * 5.0, 2.0, 5.0);
    let below = floor(t);
    let lower = vest_part(role, below);
    let upper = select(below + 1.0 > 4.5, cloth, vest_part(role, below + 1.0));
    return select(t > 4.999, cloth, lerp(lower, upper, t - below));
}

// A figure: its colour times its picture's, where it has one, a vest over a marked shirt, and a soldier's coat dyed.
[shader("fragment")]
float4 figure_fs(Clothed input) : SV_Target {
    // Read whether or not it is used: a read under a branch could not choose its level of detail.
    let picture = pictures.Sample(ground_sampler, float3(input.uv, max(input.layer, 0)));
    let texel = picture.rgb;
    var lit: Lit;
    lit.clip = input.clip;
    lit.normal = input.normal;
    lit.reach = input.reach;
    lit.shadow = input.shadow;
    lit.paint = input.paint * select(input.layer < 0, float3(1.0), texel);
    if (input.layer >= 0) {
        // The uniform is marked 0.75 (uniform.py's `MARK`).
        if (input.role > 0.6 && input.role < 0.9) {
            lit.paint = dyed(texel, input.paint, picture.a);
        } else {
            lit.paint = vested(lit.paint, input.role, picture.a);
        }
    }
    lit.horizon = input.horizon;
    lit.wear = input.wear;
    return float4(body_shade(half3(lit.paint), normalize(input.normal), lit, half3(0.0h), 1.0h));
}

[shader("vertex")]
float4 figure_shadow_vs(Skinned v, uint index : SV_VulkanInstanceID) : SV_Position {
    let body = bodies[index];
    let position = posed(uint(body.place.w), v.joints, v.weights, float4(v.position, 1.0));
    return in_shadow_map(spun(body.turn, position) + body.place.xyz);
}

[shader("vertex")]
float4 body_shadow_vs(Vertex v, uint index : SV_VulkanInstanceID) : SV_Position {
    let body = bodies[index];
    return in_shadow_map(spun(body.turn, v.position) + body.place.xyz);
}

// The shadow map: every caster seen from the sun, depth only.
[shader("vertex")]
float4 shadow_vs(Vertex v, uint draw : SV_VulkanInstanceID) : SV_Position {
    return in_shadow_map(v.position + draws[draw].xyz);
}

// Damage drawn on a body's own surface (the browser's `scars.wgsl.ts`, VEHICLES.md#scars-and-the-blow): each of its
// scars is a point in its shape's frame with a reach, the way the round came and a style, and what a
// pixel shows is worked out from them here, so the marks move with the part and bend its light. The
// dents are in the shading alone: the vertices are not pressed in.

// A hole's black middle and its tempered ring's outer edge, in the scar's reach.
static const float SCAR_HOLE_R = 0.3;
static const float SCAR_TEMPER_R = 0.72;
// How far soot reaches, in the scar's reach, and how much further upward.
static const float SCAR_SOOT_R = 2.1;
static const float SCAR_SOOT_RISE = 1.6;
// A gouge's length and width, in the scar's reach.
static const float SCAR_GOUGE_LONG = 3.2;
static const float SCAR_GOUGE_WIDE = 0.28;
// The raised lip round a dent: its height as a share of the depth, where it peaks and how wide it
// is, in the reach.
static const float SCAR_LIP = 0.22;
static const float SCAR_LIP_AT = 1.08;
static const float SCAR_LIP_WIDE = 0.2;
// Blood, in the scar's reach: the splat's middle, how many spikes it throws, how wide one is at its
// root, how far apart the runs down the face may start, and the longest of them.
static const float SCAR_BLOOD_CORE = 0.42;
static const float SCAR_BLOOD_RAYS = 13.0;
static const float SCAR_BLOOD_WIDE = 0.07;
static const float SCAR_BLOOD_RUN_EVERY = 0.13;
static const float SCAR_BLOOD_RUN_LONG = 2.3;
// Seconds a hot scar takes to cool from white-orange to dark.
static const float SCAR_COOL = 7.0;
static const uint STYLE_DENT = 1u;
static const uint STYLE_HOLE = 2u;
static const uint STYLE_GOUGE = 4u;
static const uint STYLE_SOOT = 8u;
static const uint STYLE_HOT = 16u;
static const uint STYLE_BLOOD = 64u;

// A point's own number from 0 to 1, steady on the surface so soot and chips never shimmer: an
// integer hash (PCG).
float scar_hash(float3 p) {
    var v = uint3(int3(p) + int3(32768));
    v = v * 1664525u + 1013904223u;
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    v ^= v >> uint3(16u);
    v.x += v.y * v.z;
    return float(v.x >> 8u) / 16777216.0;
}

float scar_noise(float3 p) {
    let i = floor(p);
    let t = frac(p);
    let u = t * t * (3.0 - 2.0 * t);
    let a = lerp(lerp(scar_hash(i), scar_hash(i + float3(1.0, 0.0, 0.0)), u.x), lerp(scar_hash(i + float3(0.0, 1.0, 0.0)), scar_hash(i + float3(1.0, 1.0, 0.0)), u.x), u.y);
    let b = lerp(lerp(scar_hash(i + float3(0.0, 0.0, 1.0)), scar_hash(i + float3(1.0, 0.0, 1.0)), u.x), lerp(scar_hash(i + float3(0.0, 1.0, 1.0)), scar_hash(i + float3(1.0, 1.0, 1.0)), u.x), u.y);
    return lerp(a, b, u.z);
}

struct ScarLook {
    // The height's gradient in the shape's frame: the normal is tipped against it.
    float3 slope;
    // How much of the light reaches into the dents (1 all of it).
    float shade;
    // Soot (darkens), char (near black), bare metal and the hole itself, each 0 to 1.
    float soot;
    float char;
    float bare;
    float hole;
    // Blood thrown onto it, 0 to 1.
    float blood;
    // The tempered ring's colour round a hole and how much of it shows.
    float3 temper;
    float temper_amount;
    // A fresh hit's glow, linear, bright enough to burn towards white.
    float3 heat;
}

// The colours steel takes as it is heated, from the coolest (straw) out from a hole to the hottest
// (blue) by it.
float3 scar_temper(float t) {
    let straw = float3(0.7, 0.55, 0.25);
    let bronze = float3(0.5, 0.26, 0.11);
    let purple = float3(0.3, 0.12, 0.36);
    let blue = float3(0.1, 0.2, 0.48);
    if (t < 0.33) {
        return lerp(blue, purple, t / 0.33);
    }
    if (t < 0.66) {
        return lerp(purple, bronze, (t - 0.33) / 0.33);
    }
    return lerp(bronze, straw, (t - 0.66) / 0.34);
}

// What `count` scars from `first` and a grime of `grime` do at `p` in the shape's frame, on a face
// with the unit normal `n` there, where `up` is the world's up there.
ScarLook scar_look(uint first, uint count, float grime, float3 p, float3 n, float3 up) {
    var look = ScarLook(float3(0.0), 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, float3(0.0), 0.0, float3(0.0));
    // Up along the face, for soot that rises; and the face's own noise at two sizes, worked out
    // only where a scar or the grime reaches.
    let rise = up - n * dot(up, n);
    var noisy = false;
    var lo = 0.5;
    var hi = 0.5;
    for (var i = first; i < first + count; i++) {
        let scar = scars[i];
        let r = scar.at.w;
        let q = p - scar.at.xyz;
        let d2 = dot(q, q);
        let reach = r * max(SCAR_SOOT_R + SCAR_SOOT_RISE, SCAR_GOUGE_LONG);
        if (r <= 0.0 || d2 >= reach * reach) {
            continue;
        }
        if (!noisy) {
            noisy = true;
            lo = scar_noise(p * 1.7);
            hi = scar_noise(p * 4.0);
        }
        let dir = scar.way.xyz;
        let style = uint(scar.look.x);
        let d = sqrt(d2);
        let s = d / r;
        // The dent: a bowl pressed in to its depth with a lip pushed up round it.
        if ((style & STYLE_DENT) != 0u && s < SCAR_LIP_AT + 3.0 * SCAR_LIP_WIDE) {
            let k = max(0.0, 1.0 - s * s);
            let bowl = scar.look.z * 4.0 * k * s;
            let x = (s - SCAR_LIP_AT) / SCAR_LIP_WIDE;
            let lip = -scar.look.z * SCAR_LIP * exp(-x * x) * 2.0 * x / SCAR_LIP_WIDE;
            look.slope += q / max(d * r, 1e-5) * (bowl + lip);
            look.shade *= 1.0 - 0.45 * k * k;
            // Paint flakes off round its rim, down to the metal.
            look.bare = max(look.bare, step(0.68, hi) * smoothstep(1.5, 0.9, s) * smoothstep(0.5, 0.85, s));
        }
        if ((style & STYLE_SOOT) != 0u) {
            // Soot reaches further up the face than down it, ragged at its edge.
            let above = max(0.0, dot(q, rise));
            let spread = length(q - rise * above * (SCAR_SOOT_RISE / (SCAR_SOOT_R + SCAR_SOOT_RISE))) / (r * SCAR_SOOT_R);
            let soot = (1.0 - smoothstep(0.2, 1.0, spread + (lo - 0.5) * 0.45)) * lerp(0.7, 1.0, hi);
            look.soot = max(look.soot, soot * 0.85);
            look.char = max(look.char, 0.75 * (1.0 - smoothstep(0.06, 0.3, spread + (hi - 0.5) * 0.12)));
        }
        if ((style & STYLE_HOLE) != 0u) {
            let edge = (lo - 0.5) * 0.06;
            let hole = 1.0 - smoothstep(SCAR_HOLE_R - 0.03, SCAR_HOLE_R + 0.01, s + edge);
            look.hole = max(look.hole, hole);
            // The tempered ring: hottest (blue) by the hole, straw at its edge.
            let t = clamp((s - SCAR_HOLE_R) / (SCAR_TEMPER_R - SCAR_HOLE_R) + (lo - 0.5) * 0.3, 0.0, 1.0);
            let ring = (1.0 - hole) * (1.0 - smoothstep(0.75, 1.0, t)) * step(SCAR_HOLE_R, s + edge);
            if (ring > look.temper_amount) {
                look.temper = scar_temper(t);
                look.temper_amount = ring * 0.9;
            }
        }
        if ((style & STYLE_GOUGE) != 0u) {
            // Along the way the round went over the face, and across it.
            let way = dir - n * dot(dir, n);
            let wl = length(way);
            if (wl > 1e-3) {
                let t = way / wl;
                let along = dot(q, t) / r;
                let across = dot(q, cross(n, t)) / r;
                // Widest just past where it struck, narrowing to its end.
                let shape = smoothstep(-0.3, 0.1, along) * (1.0 - smoothstep(SCAR_GOUGE_LONG * 0.6, SCAR_GOUGE_LONG, along));
                let wide = SCAR_GOUGE_WIDE * lerp(1.0, 0.35, clamp(along / SCAR_GOUGE_LONG, 0.0, 1.0)) * lerp(0.8, 1.2, lo);
                let groove = shape * (1.0 - smoothstep(wide * 0.6, wide, abs(across)));
                // Fine lines torn along it.
                let lines = 0.6 + 0.4 * sin(across * 90.0 + hi * 3.0);
                look.bare = max(look.bare, groove * lines);
                look.soot = max(look.soot, shape * (1.0 - smoothstep(wide, wide * 2.4, abs(across))) * 0.35);
                look.shade *= 1.0 - 0.3 * groove;
            }
        }
        if ((style & STYLE_BLOOD) != 0u) {
            // In the face's own plane, against the way the spray went over it.
            let qp = q - n * dot(q, n);
            let dp = length(qp) / r;
            let side = normalize(cross(n, select(abs(n.y) < 0.9, float3(0.0, 1.0, 0.0), float3(1.0, 0.0, 0.0))));
            let seed = scar.way.w;
            let thrown = dir - n * dot(dir, n);
            let lean = clamp(length(thrown) * 1.5, 0.0, 1.0);
            let t = select(lean > 0.15, thrown / max(length(thrown), 1e-4), side);
            let b = cross(n, t);
            let along = dot(qp, t) / r;
            let athwart = dot(qp, b) / r;
            // The middle: a ragged blob, drawn out a little the way it was thrown.
            let blob = length(float2((along - 0.2 * lean) / (1.0 + 0.7 * lean), athwart));
            var blood = 1.0 - smoothstep(SCAR_BLOOD_CORE * 0.8, SCAR_BLOOD_CORE, blob + (lo - 0.5) * 0.3 + (hi - 0.5) * 0.12);
            // Spikes out of it at their own bearings, longest the way it was thrown, each with a
            // drop at its end.
            let bearing = atan2(athwart, along);
            let turn = (bearing / 6.2831853 + 0.5) * SCAR_BLOOD_RAYS + seed * SCAR_BLOOD_RAYS;
            let cell = floor(turn);
            let pick = scar_hash(float3(cell, seed * 41.0, 5.0));
            let runs = lerp(0.55, 1.25, pick) * (1.0 + lean * max(0.0, cos(bearing)) * 1.1);
            let across = dp * abs(frac(turn) - 0.5) * 6.2831853 / SCAR_BLOOD_RAYS;
            let wide = SCAR_BLOOD_WIDE * max(0.15, 1.0 - dp / runs);
            let spike = (1.0 - smoothstep(wide * 0.5, wide, across)) * (1.0 - smoothstep(runs * 0.85, runs, dp)) * step(0.35, pick);
            let drop = (1.0 - smoothstep(0.045, 0.07, length(float2(dp - runs * 1.12, across)))) * step(0.5, pick);
            blood = max(blood, max(spike, drop));
            // Runs down the face from the splat's lower edge, where the face is not lying flat.
            let fall = length(rise);
            if (fall > 0.3) {
                let down = -rise / fall;
                let sideways = cross(n, down);
                let x = dot(qp, sideways) / r;
                let y = dot(qp, down) / r;
                let column = floor(x / SCAR_BLOOD_RUN_EVERY);
                let k = scar_hash(float3(column, seed * 67.0, 17.0));
                let middle = (column + 0.5 + (scar_hash(float3(column, seed * 31.0, 19.0)) - 0.5) * 0.5) * SCAR_BLOOD_RUN_EVERY;
                let long = lerp(0.5, SCAR_BLOOD_RUN_LONG, k * k) * fall;
                let width = 0.022 * (1.0 + 0.8 * smoothstep(long * 0.8, long, y));
                let run = (1.0 - smoothstep(width * 0.6, width, abs(x - middle))) * step(0.0, y) * (1.0 - smoothstep(long * 0.97, long, y)) * step(0.45, k) * step(abs(middle), SCAR_BLOOD_CORE * 0.8);
                blood = max(blood, run);
            }
            look.blood = max(look.blood, blood);
        }
        if ((style & STYLE_HOT) != 0u) {
            let age = scar.look.y;
            if (age >= 0.0 && age < SCAR_COOL) {
                let cool = age / SCAR_COOL;
                let glow = exp(-s * s * 9.0) * (1.0 - cool) * (1.0 - cool);
                // White-orange to deep red as it cools.
                let tint = lerp(float3(4.0, 1.4, 0.35), float3(1.2, 0.12, 0.02), sqrt(cool));
                look.heat += tint * glow * lerp(0.8, 1.2, hi);
            }
        }
    }
    // A battered vehicle's grime, all over its parts.
    if (grime <= 0.0) {
        return look;
    }
    if (!noisy) {
        lo = scar_noise(p * 1.7);
        hi = scar_noise(p * 4.0);
    }
    look.soot = max(look.soot, grime * smoothstep(0.35, 0.8, lo) * 0.6);
    look.bare = max(look.bare, grime * step(0.86, hi) * 0.6);
    return look;
}
