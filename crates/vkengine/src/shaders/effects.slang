#pragma once

// Light and smoke: the tracers' streaks and the particles, each a quad made in its vertex shader.

#include "frame.slang"

// How many times wider than its core a streak's sheath is, and how bright the sheath is beside it
// (`looks::tracers::SHEATH_WIDTH` and `SHEATH_GLOW`, which `streaks.rs`'s test holds these to).
static const float SHEATH_WIDTH = 5.0;
static const float SHEATH_GLOW = 0.12;
// How wide a streak's core is at its tail, as a share of its width at the round.
static const float STREAK_TAPER = 0.3;

struct Traced {
    float4 clip : SV_Position;
    // x: how far across the streak this is from its middle line, metres; y: along it, 0 at the
    // round to 1 at its tail; z: half the sheath's width here, metres.
    [[vk::location(0)]] float3 uv;
    // Its light at the round and at the tail, linear.
    [[vk::location(1)]] nointerpolation float3 hot;
    [[vk::location(2)]] nointerpolation float3 cool;
    // How much of its light gets through the haze, times what is left of it.
    [[vk::location(3)]] nointerpolation float left;
}

// A tracer: a flat strip from the round to the end of its light, two triangles, as wide as its
// sheath. The whole strip is turned one way, to face the point between the eyes from where it
// passes them nearest, so it is flat, straight and the same thing to both eyes. Far off it is kept
// a few pixels wide, so it does not flicker away.
[shader("vertex")]
Traced streak_vs(uint vertex : SV_VulkanVertexID, uint index : SV_VulkanInstanceID, uint view : SV_ViewID) {
    let s = streaks[index];
    // Two triangles: the round's left and right and the tail's left, then the tail's left, the
    // round's right and the tail's right.
    let at_tail = vertex == 2u || vertex == 3u || vertex == 5u;
    let side = select(vertex == 1u || vertex == 4u || vertex == 5u, 1.0, -1.0);
    let end = select(at_tail, s.tail.xyz, s.head.xyz);
    let eyes = (frame.eye[0].xyz + frame.eye[1].xyz) * 0.5;
    let run = s.tail.xyz - s.head.xyz;
    let nearest = s.head.xyz + run * clamp(dot(eyes - s.head.xyz, run) / max(dot(run, run), 1e-8), 0.0, 1.0);
    let facing = normalize(nearest - eyes + float3(0.0, 0.0, 1e-6));
    // Across the strip: square to the way it runs and to the way it is looked at. One seen dead end
    // on has no such way, and any will do.
    var across = cross(run, facing);
    let level = cross(facing, float3(0.0, 1.0, 0.0));
    across = select(dot(across, across) > 1e-8 * dot(run, run), across, select(dot(level, level) > 1e-6, level, float3(1.0, 0.0, 0.0)));
    across = normalize(across);
    // Each end reaches half its width past its point, the way the strip runs as it is seen, so a
    // streak seen end on is still a spot of light.
    var past = cross(across, facing);
    past *= select(dot(past, run) >= 0.0, 1.0, -1.0);
    // How many pixels a metre is at the end's distance: the projection's second row is as long as
    // the cotangent of half the view's height.
    let per_metre = clip_rise(view) / max(seen(view, end).w, 1e-3) * frame.eye[view].w * 0.5;
    // As wide as the round up close, never under its least pixels, and never over its widest, as
    // the browser's ribbon is narrowed.
    let half_width = min(s.hot.w, max(s.head.w, s.tail.w / max(per_metre, 1e-3))) * SHEATH_WIDTH * 0.5;
    let world = end + across * (side * half_width) + past * (select(at_tail, 1.0, -1.0) * half_width);

    var output: Traced;
    output.clip = seen(view, world);
    output.uv = float3(side * half_width, select(at_tail, 1.0, 0.0), half_width);
    output.hot = s.hot.rgb;
    output.cool = s.cool.rgb;
    // Light that is added fades into the haze, to nothing.
    output.left = s.cool.w * exp(-length(end - eyes) * frame.tint.w);
    return output;
}

// A pixel of a tracer: a hot core that narrows, cools and dies away towards the tail, in a soft
// sheath of the tail's colour. Its light is added to what is behind it (`Blend::Multiplied`, hiding
// nothing), and a core bright enough burns white in `tone`, as the browser's does.
[shader("fragment")]
float4 streak_fs(Traced input) : SV_Target {
    // The strip's two ends differ in width, so how far across a pixel is comes from its metres
    // and the width where it is: a share worked out at the corners would bend along the strip's
    // diagonal.
    let off = min(abs(input.uv.x) / max(input.uv.z, 1e-6), 1.0);
    let core = smoothstep(1.0, 0.25, off * SHEATH_WIDTH / lerp(1.0, STREAK_TAPER, input.uv.y));
    let sheath = (1.0 - off) * (1.0 - off) * SHEATH_GLOW;
    // The round's own end is rounded off over the first of its length.
    let fade = (1.0 - input.uv.y) * (1.0 - input.uv.y) * smoothstep(0.0, 0.04, input.uv.y);
    let light = half3(lerp(input.hot, input.cool, input.uv.y) * core + input.cool * sheath);
    return float4(half4(tone(light) * half(fade * input.left), 0.0h));
}

// How far the air's churning has carried a particle of `seed` at `age` seconds, for each m/s of its
// turbulence (`churn` in `particles.rs`).
float3 wander(float s, float t) {
    return float3(sin(s + 1.7 * t) + sin(2.3 * s + 0.9 * t), 0.6 * sin(1.3 * s + 1.3 * t), cos(1.9 * s + 1.1 * t) + sin(0.7 * s + 0.7 * t));
}

// Where particle `p` is `age` seconds after its birth, metres about the particles' anchor (`place`
// in `particles.rs`, line for line).
float3 particle_at(Particle p, float age) {
    let start = p.place.xyz;
    let v = p.motion.xyz;
    let gravity = p.size.z;
    let drag = p.size.w;
    let floor = p.rest.x;
    var at = start + v * age - float3(0.0, 0.5 * gravity * age * age, 0.0);
    if (floor > -5e29 && gravity > 0.0) {
        // A stone: it flies to where it lands, then hops, each hop lower and shorter than the last.
        var up = sqrt(v.y * v.y + 2.0 * gravity * max(start.y - floor, 0.0));
        let landed = (v.y + up) / gravity;
        if (age >= landed) {
            var run = landed;
            var left = age - landed;
            var pace = 1.0;
            var y = floor;
            var hopping = true;
            for (var hop = 0; hop < 3; hop++) {
                up *= 0.35;
                pace *= 0.6;
                let lasts = 2.0 * up / gravity;
                if (hopping && left < lasts) {
                    y = floor + up * left - 0.5 * gravity * left * left;
                    run += pace * left;
                    hopping = false;
                }
                if (hopping) {
                    run += pace * lasts;
                    left -= lasts;
                }
            }
            at = float3(start.x + v.x * run, y, start.z + v.z * run);
        }
    } else if (drag > 0.0) {
        // What the air slows ends at the speed the wind and its own weight give it.
        let ends = frame.wind.xyz * p.kind.w - float3(0.0, gravity / drag, 0.0);
        let gone = (1.0 - exp(-drag * age)) / drag;
        at = start + (v - ends) * gone + ends * age;
    }
    let s = p.rest.y * 50.0;
    return at + 0.5 * (wander(s, age) - wander(s, 0.0)) * p.turn.w;
}

struct Puff {
    float4 clip : SV_Position;
    // Across the particle, -1 to 1 from edge to edge, turned as it is.
    [[vk::location(0)]] float2 uv;
    // Its colour now, linear, and its opacity.
    [[vk::location(1)]] nointerpolation float4 colour;
    // The sun's light on it, and what lights it from all round: the sky and the ground, or its own glow.
    [[vk::location(2)]] nointerpolation float3 sunlight;
    [[vk::location(3)]] nointerpolation float3 fill;
    // The unit vector towards the light, by the particle's own right, up and towards the eye.
    [[vk::location(4)]] nointerpolation float3 towards;
    // The sky at the horizon behind it, and how much of it the haze has faded to.
    [[vk::location(5)]] nointerpolation float4 horizon;
    // x: its shape; y: 1 if it adds its light and hides nothing; z: a number of its own.
    [[vk::location(6)]] nointerpolation float4 look;
}

// A particle: an octagon that faces the eye, a fan of six triangles from its first corner, about
// where the particle is at its age. All that lights it is looked up here, once.
[shader("vertex")]
Puff particle_vs(uint vertex : SV_VulkanVertexID, uint index : SV_VulkanInstanceID, uint view : SV_ViewID) {
    let p = particles[drawn[index]];
    let age = max(frame.puffs.w - p.place.w, 0.0);
    let spent = clamp(age / p.motion.w, 0.0, 1.0);
    let centre = particle_at(p, age) + frame.puffs.xyz;
    // It grows fast at first and then slower.
    let width = lerp(p.size.x, p.size.y, 1.0 - (1.0 - spent) * (1.0 - spent));

    let reach = centre - frame.eye[view].xyz;
    let away = max(length(reach), 1e-4);
    let facing = -reach / away;
    var right = cross(float3(0.0, 1.0, 0.0), facing);
    right = select(dot(right, right) > 1e-6, normalize(right), float3(1.0, 0.0, 0.0));
    var up = cross(facing, right);
    var long = width;
    if (p.turn.z > 0.0) {
        // A spark is drawn out along the way it is going, as the eye sees it.
        let going = (particle_at(p, age + 0.01) - particle_at(p, age)) * 100.0;
        let across = going - facing * dot(going, facing);
        let speed = length(across);
        if (speed > 1e-3) {
            right = across / speed;
            up = cross(facing, right);
            long += p.turn.z * speed;
        }
    } else {
        let angle = p.turn.x + p.turn.y * age;
        let turned = right * cos(angle) + up * sin(angle);
        up = up * cos(angle) - right * sin(angle);
        right = turned;
    }

    let fan = vertex / 3u;
    let corner = select(vertex % 3u == 0u, 0u, fan + vertex % 3u);
    let round = (float(corner) + 0.5) * PI * 0.25;
    // The octagon's corners are far enough out for its sides to clear the unit circle.
    let uv = float2(cos(round), sin(round)) * 1.0824;
    let world = centre + right * (uv.x * long * 0.5) + up * (uv.y * width * 0.5);

    var output: Puff;
    output.clip = seen(view, world);
    output.uv = uv;
    // It fades over its life, or holds through the first half of it; and one the eye is inside of
    // fades away, so that walking through smoke is not a wall across the whole view.
    let fade = select(p.kind.y > 0.5, min(1.0, 2.0 * (1.0 - spent)), 1.0 - spent);
    let near = smoothstep(0.1 + 0.25 * width, 0.3 + 0.75 * width, away);
    output.colour = float4(lerp(p.born.rgb, p.dies.rgb, spent), p.born.a * fade * near);
    output.towards = float3(dot(frame.towards.xyz, right), dot(frame.towards.xyz, up), dot(frame.towards.xyz, facing));
    let glow = p.dies.a;
    if (glow > 0.0) {
        output.sunlight = float3(0.0);
        output.fill = float3(glow);
    } else {
        // Past the edge of the shadow map the light shines.
        let lit = (in_shadow_map(centre)).xyz;
        let edge = max(abs(lit.x), abs(lit.y));
        let shadowed = shadow_map.SampleCmpLevelZero(shadow_sampler, float2(lit.x, -lit.y) * 0.5 + 0.5, lit.z);
        output.sunlight = frame.light.rgb * lerp(shadowed, 1.0, smoothstep(0.85, 1.0, edge));
        output.fill = lerp(frame.ground_fill.rgb, frame.sky_fill.rgb, 0.7);
    }
    let haze = 1.0 - exp(-away * frame.tint.w);
    // Light that is added fades into the haze, to nothing; smoke fades to the sky behind it.
    let behind = horizon(reach);
    output.horizon = float4(select(p.kind.z > 0.5, float3(0.0), behind), haze);
    output.look = float4(p.kind.x, p.kind.z, p.rest.y, 0.0);
    return output;
}

// A pixel of a particle: how much of it is there by its shape, and its colour as a ball's would be
// against the light. The colour comes out multiplied by its opacity (`Blend::Multiplied`).
[shader("fragment")]
float4 particle_fs(Puff input) : SV_Target {
    let out2 = dot(input.uv, input.uv);
    let output = sqrt(out2);
    var cover = smoothstep(1.0, 0.6, output);
    if (input.look.x > 1.5) {
        let within = max(1.0 - output, 0.0);
        cover = within * within;
    } else if (input.look.x > 0.5) {
        // A billow: lumps eat into its edge, each particle's its own.
        let lump = value(input.uv * 2.2 + input.look.z * 61.0);
        cover = smoothstep(1.0, 0.3, output + (lump - 0.5) * 0.7);
    }
    let n = half3(float3(input.uv, sqrt(max(1.0 - out2, 0.0))));
    let surface = half3(input.colour.rgb) * (half3(input.sunlight) * (dot(n, half3(input.towards)) * 0.5h + 0.5h) + half3(input.fill));
    let alpha = half(input.colour.a * cover);
    return float4(half4(tone(lerp(surface, half3(input.horizon.rgb), half(input.horizon.a))) * alpha, alpha * half(1.0 - input.look.y)));
}
