#pragma once

// The sky and what mirrors it: the sky's own triangle with the sun and the moon, the water, and the
// glass of windows.

#include "frame.slang"

// The lamps behind the windows after dark, linear (`LAMP_RGB`).
static const half3 LAMP = half3(0.95h, 0.5h, 0.17h);

[shader("vertex")]
Lit glass_vs(Vertex v, uint draw : SV_VulkanInstanceID, uint view : SV_ViewID) {
    var output = lit(v, draw, view);
    output.paint = pow(v.colour.rgb, float3(2.2));
    output.wear = float4(v.colour.a, v.normal.w * 127.0 / 100.0, 0.0, 0.0);
    return output;
}

// A window's glass: a tinted sheet, lit as any surface is, seen through by as much as it is clear,
// and mirroring the sky, most where it is seen along the wall. After dark the lamp behind it glows,
// and a lit pane is as solid as it is bright.
[shader("fragment")]
float4 glass_fs(Lit input) : SV_Target {
    let lamp = half(input.wear.y * frame.disc.w);
    let n = normalize(input.normal);
    var lit = shade_glowing(half3(input.paint), n, input, LAMP * lamp);
    var solid = max(half(input.wear.x), min(lamp * 0.95h, 1.0h));
    if ((plain() & PLAIN_WALLS) == 0u) {
        let seen = normalize(input.reach);
        // The pane is seen from either side, and mirrors what is on the eye's.
        let facing = abs(dot(n, seen));
        let ray = seen - 2.0 * dot(n, seen) * n;
        let mirror = half(0.08 + 0.6 * pow(1.0 - facing, 4.0));
        let above = clouded_sky(float3(ray.x, abs(ray.y), ray.z));
        lit = half4(lerp(lit.rgb, tone(lerp(above, half3(input.horizon.rgb), haze(input.reach, input.horizon))), mirror), 1.0h);
        solid = max(solid, mirror);
    }
    return float4(half4(lit.rgb, solid));
}

struct Wet {
    float4 clip : SV_Position;
    // From the eye to the surface, metres.
    [[vk::location(0)]] float3 reach;
    // How deep the water is, metres, up to `WATER_DEPTH`.
    [[vk::location(1)]] float depth;
    // Where the surface is in the world, metres.
    [[vk::location(2)]] float2 world;
}

// The slope a swell gives the surface at `p`, metres in the world: `heading` is where it runs,
// radians from +x toward +z, `length` its wavelength and `height` its height, metres; it passes
// `cycles` times in the waves' loop of 64 s (`SWELLS` in `shared::waves`).
float2 swell(float2 p, float heading, float length, float height, float cycles, float phase) {
    let d = float2(cos(heading), sin(heading));
    let k = 2.0 * PI / length;
    return -height * k * sin(k * dot(d, p) - 2.0 * PI * cycles / 64.0 * frame.origin.w + phase) * d;
}

// The depth of water a vertex's alpha counts to, metres (`WATER_DEPTH` in `engine.rs`).
static const float WATER_DEPTH = 2.0;
// What the water's own body scatters back of the light on it, linear.
static const half3 WATER_BODY = half3(0.035h, 0.11h, 0.17h);

[shader("vertex")]
Wet water_vs(Vertex v, uint draw : SV_VulkanInstanceID, uint view : SV_ViewID) {
    let world = v.position + draws[draw].xyz;
    var output: Wet;
    output.clip = seen(view, world);
    output.reach = world - frame.eye[view].xyz;
    output.depth = v.colour.a * WATER_DEPTH;
    output.world = world.xz + frame.origin.xz;
    return output;
}

// Water: a mirror of the baked sky, flat as it is drawn but tilted here by the waves over it, so the
// mirror ripples and the sun glints off it. The sky is read here and not at the vertices, which on
// deep water are a whole lake apart.
[shader("fragment")]
float4 water_fs(Wet input) : SV_Target {
    let distance = length(input.reach);
    let ray = input.reach / max(distance, 1e-3);
    // The swells the boats ride, the long ones as low as a lake's short reach leaves them, and three
    // ripples of chop over them that fade before they are finer than a pixel. All flatten in the shallows.
    let deep = smoothstep(0.3, 2.5, input.depth);
    let fine = 1.0 - smoothstep(25.0, 110.0, distance);
    let p = input.world;
    let slope = deep * (0.3 * (swell(p, 0.3, 70.0, 1.1, 8.0, 0.0) + swell(p, -0.2, 45.0, 0.75, 10.0, 1.7)) + swell(p, 0.7, 20.0, 0.16, 17.0, 4.1) + swell(p, -0.9, 10.0, 0.07, 24.0, 2.6) + swell(p, 1.6, 6.0, 0.035, 31.0, 0.9))
        + (0.3 + 0.7 * deep) * fine * (swell(p, 2.4, 2.3, 0.02, 53.0, 0.4) + swell(p, -1.9, 1.3, 0.011, 71.0, 3.3) + swell(p, 0.5, 0.7, 0.006, 97.0, 5.1));
    let n = normalize(float3(-slope.x, 1.0, -slope.y));
    let facing = abs(dot(n, ray));
    let bounced = reflect(ray, n);
    let mirrored = clouded_sky(normalize(float3(bounced.x, abs(bounced.y) + 0.02, bounced.z)));
    // How much of the sky the surface mirrors at this angle (Schlick, for water's 2 % head on).
    let mirror = half(0.02 + 0.98 * pow(1.0 - facing, 5.0));
    // The sun off the waves: sparks where a wave throws it straight at the eye, in a wider sheen.
    let sunward = max(dot(reflect(-frame.sun.xyz, n), -ray), 0.0);
    let spark = half(smoothstep(0.35, 0.6, pow(sunward, 700.0)));
    let glint = half3(frame.light.rgb) * (half(step(0.0, frame.sun.y)) * (spark * 0.8h + half(pow(sunward, 60.0)) * 0.15h));
    let body = WATER_BODY * (half3(frame.light.rgb) * ramp(half(frame.towards.y)) + half3(frame.sky_fill.rgb));
    // Far off the mirrored sky is the sky at the horizon, which is what the haze fades to.
    let haze = half(1.0 - exp(-distance * frame.tint.w));
    let surface = lerp(body, mirrored, max(mirror, haze)) + glint * (1.0h - haze);
    // Shallow water is seen through to its bed, and its edge thins out to nothing.
    let through = half(lerp(0.45, 0.94, smoothstep(0.0, 1.5, input.depth)));
    let alpha = min(lerp(through, 1.0h, mirror) + spark * 0.4h, 1.0h) * half(smoothstep(0.0, 0.08, input.depth));
    return float4(half4(tone(surface), alpha));
}

struct Sky {
    float4 clip : SV_Position;
    [[vk::location(0)]] float3 ray;
}

// One triangle over the whole screen at the far end of depth, drawn last where nothing else was.
[shader("vertex")]
Sky sky_vs(uint vertex : SV_VulkanVertexID, uint view : SV_ViewID) {
    let at = float2(float((vertex << 1u) & 2u), float(vertex & 2u)) * 2.0 - 1.0;
    var output: Sky;
    output.clip = float4(at, 1e-6, 1.0);
    output.ray = frame.sky_z[view].xyz + at.x * frame.sky_x[view].xyz + at.y * frame.sky_y[view].xyz;
    return output;
}

// The sun's and the moon's angular radii, radians, as the browser draws them: about twice and five
// times the real ones, so they read on screen.
static const float SUN_RADIUS = 0.0095;
static const float MOON_RADIUS = 0.022;

[shader("fragment")]
float4 sky_fs(Sky input) : SV_Target {
    let ray = normalize(input.ray);
    let cloud = clouds(ray);
    var colour = sky(ray) * (1.0h - cloud.a) + cloud.rgb;
    // What shows of the sun and the moon: nothing under water, nor behind a cloud.
    let clear = half(1.0 - frame.murk.w) * (1.0h - cloud.a);
    // The sun's disc, darker at its limb, and the glare close round it.
    let to_sun = dot(ray, frame.sun.xyz);
    if (to_sun > 0.0) {
        let off = length(cross(ray, frame.sun.xyz)) / SUN_RADIUS;
        let limb = 1.0 - 0.45 * (1.0 - sqrt(max(1.0 - off * off, 0.0)));
        let glare = pow(to_sun, 3000.0) * 0.8 + pow(to_sun, 220.0) * 0.06;
        colour += half3(frame.disc.rgb) * (half((1.0 - smoothstep(0.85, 1.0, off)) * limb + glare / 24.0) * clear);
    }
    // The moon, a plain disc.
    if (dot(ray, frame.moon.xyz) > 0.0) {
        let off = length(cross(ray, frame.moon.xyz)) / MOON_RADIUS;
        colour += half3(0.92h, 0.94h, 1.0h) * (half(frame.moon.w * (1.0 - smoothstep(0.9, 1.0, off))) * clear);
    }
    return float4(half4(tone(colour), 1.0h));
}
