#pragma once

// Light and smoke: the tracers' streaks and the particles, each a quad made in its vertex shader.

#include "frame.slang"

// How many times wider than its core a streak's sheath is, and how bright the sheath is beside it
// (`looks::tracers::SHEATH_WIDTH` and `SHEATH_GLOW`, which `streaks.rs`'s test holds these to).
static const float SHEATH_WIDTH = 5.0;
static const float SHEATH_GLOW = 0.12;
// The share of its life over which a rounded streak swells from nothing at its head to its full
// width, and how near the eye one that fades there is gone altogether, metres (the browser's
// `ribbons.ts`, which `streaks.rs`'s test holds these to).
static const float ROUND_HEAD = 0.05;
static const float NEAR_GONE = 0.3;
// How near an eye a streak is cut short, metres of depth: nearer, it has no place on the screen.
static const float STREAK_NEAR = 0.05;
// What `Streak::shape.w` is the sum of (`streaks.rs`).
static const uint STREAK_SHEATH = 1u;
static const uint STREAK_SOFT = 2u;
static const uint STREAK_ROUND = 4u;

struct Traced {
    float4 clip : SV_Position;
    // Where this is on the eye's screen, pixels: x along the streak as it is seen, 0 at the end
    // nearer the round, and y across it from its middle line.
    [[vk::location(0)]] float2 at;
    // How much of its light gets through the haze.
    [[vk::location(1)]] float clear;
    // x: how long the streak is on this eye's screen, pixels; y and z: how deep into the view its two
    // ends are, metres; w: how many pixels a metre is one metre off.
    [[vk::location(2)]] nointerpolation float4 span;
    // How old the light at its two ends is, as shares of its life.
    [[vk::location(3)]] nointerpolation float2 ages;
    [[vk::location(4)]] nointerpolation uint index;
}

// A tracer: the line from the round to the end of its light, laid on each eye's own screen and
// given its width there, so it is the same line of light whichever way it is looked along and never
// turns about itself. The four corners hold the whole of it, the round ends past its two points
// among them, and `streak_fs` works out how wide it is at each pixel. Its corners are already
// places on the screen (a `w` of 1), so everything between them is spread evenly over the screen.
[shader("vertex")]
Traced streak_vs(uint vertex : SV_VulkanVertexID, uint index : SV_VulkanInstanceID, uint view : SV_ViewID) {
    let s = streaks[index];
    // Two triangles: the round's left and right and the tail's left, then the tail's left, the
    // round's right and the tail's right.
    let at_tail = vertex == 2u || vertex == 3u || vertex == 5u;
    let side = select(vertex == 1u || vertex == 4u || vertex == 5u, 1.0, -1.0);
    var head = seen(view, s.head.xyz);
    var tail = seen(view, s.tail.xyz);
    var ages = s.shape.xy;
    var output: Traced;
    output.index = index;
    if (head.w < STREAK_NEAR && tail.w < STREAK_NEAR) {
        // All of it is behind the eye: nothing is drawn.
        output.clip = float4(0.0, 0.0, 0.0, 1.0);
        output.at = float2(0.0, 0.0);
        output.clear = 0.0;
        output.span = float4(0.0, 1.0, 1.0, 1.0);
        output.ages = float2(1.0, 1.0);
        return output;
    }
    // An end behind the eye is brought forward along the streak to just before it.
    if (head.w < STREAK_NEAR) {
        let f = (STREAK_NEAR - head.w) / (tail.w - head.w);
        head = lerp(head, tail, f);
        ages.x = lerp(ages.x, ages.y, f);
    } else if (tail.w < STREAK_NEAR) {
        let f = (STREAK_NEAR - tail.w) / (head.w - tail.w);
        tail = lerp(tail, head, f);
        ages.y = lerp(ages.y, ages.x, f);
    }
    // How many pixels a metre is one metre off, and a step of clip space each way: the projection's
    // rows are as long as the cotangents of half the view's width and height, and a pixel is square.
    let c = view * 4u;
    let rise = clip_rise(view);
    let run = length(float3(frame.view_proj[c].x, frame.view_proj[c + 1u].x, frame.view_proj[c + 2u].x));
    let per_metre = rise * frame.eye[view].w * 0.5;
    let pixels = float2(per_metre / run, per_metre / rise);
    let from = head.xy / head.w * pixels;
    let to = tail.xy / tail.w * pixels;
    let length_seen = length(to - from);
    // One seen dead end on runs no way over the screen, and any will do: it is a round spot.
    let along = select(length_seen > 1e-3, (to - from) / max(length_seen, 1e-3), float2(1.0, 0.0));
    // Half the most it can be wide at each end, pixels: its core never under its least, and its
    // sheath round that.
    let widest = select((uint(s.shape.w) & STREAK_SHEATH) != 0u, SHEATH_WIDTH, 1.0) * 0.5;
    let half_head = max(s.head.w * lerp(1.0, s.cool.w, ages.x) * per_metre / head.w, s.tail.w) * widest;
    let half_tail = max(s.head.w * lerp(1.0, s.cool.w, ages.y) * per_metre / tail.w, s.tail.w) * widest;
    // The corners stand the wider end's half width past each point, and as far out to the sides as
    // holds the round end there and the straight sides between.
    let reach = max(half_head, half_tail);
    let spread = abs(half_head - half_tail) * reach / max(length_seen, 1e-3);
    let out_by = min(select(at_tail, half_tail, half_head) + spread, reach);
    let lie = float2(select(at_tail, length_seen + reach, -reach), side * out_by);
    let end = select(at_tail, tail, head);
    let place = from + along * lie.x + float2(-along.y, along.x) * lie.y;
    output.clip = float4(place / pixels, end.z / end.w, 1.0);
    output.at = lie;
    // Light that is added fades into the haze, to nothing.
    output.clear = exp(-length(select(at_tail, s.tail.xyz, s.head.xyz) - frame.eye[view].xyz) * frame.tint.w);
    output.span = float4(length_seen, head.w, tail.w, per_metre);
    output.ages = ages;
    return output;
}

// A pixel of a tracer, as the browser's ribbon has it: a core that narrows by its taper, cools and
// dies away as its light ages towards the tail, as wide as the round up close and never under its
// least pixels far off; a hard core has a soft sheath of the tail's colour round it, and a soft one
// is light with no edge. Its light is added to what is behind it (`Blend::Multiplied`, hiding
// nothing), and a core bright enough burns white in `tone`, as the browser's does.
[shader("fragment")]
float4 streak_fs(Traced input) : SV_Target {
    let s = streaks[input.index];
    let flags = uint(s.shape.w);
    // How far along the streak this pixel is in the world: what is even over the screen is not
    // even along a line that draws away.
    let share = clamp(input.at.x / max(input.span.x, 1e-3), 0.0, 1.0);
    let along = share * input.span.y / lerp(input.span.z, input.span.y, share);
    let age = lerp(input.ages.x, input.ages.y, along);
    let depth = lerp(input.span.y, input.span.z, along);
    let per_metre = input.span.w / depth;
    let taper = lerp(1.0, s.cool.w, age);
    var width = min(s.hot.w * taper, max(s.head.w * taper, s.tail.w / per_metre));
    if ((flags & STREAK_ROUND) != 0u) {
        // A quarter of an ellipse from its tip to its full width.
        let k = 1.0 - clamp(age / ROUND_HEAD, 0.0, 1.0);
        width *= sqrt(1.0 - k * k);
    }
    // How far this pixel is from the streak's middle line, round its two ends, in half widths.
    let past = input.at.x - clamp(input.at.x, 0.0, input.span.x);
    let off = length(float2(past, input.at.y)) / max(width * per_metre * 0.5, 1e-4);
    let soft = saturate(1.0 - off);
    let core = select((flags & STREAK_SOFT) != 0u, soft * soft, smoothstep(1.0, 0.25, off));
    let glow = saturate(1.0 - off / SHEATH_WIDTH);
    let sheath = select((flags & STREAK_SHEATH) != 0u, glow * glow * SHEATH_GLOW, 0.0);
    var fade = (1.0 - age) * (1.0 - age) * input.clear;
    if (s.shape.z > 0.0) {
        fade *= smoothstep(NEAR_GONE, s.shape.z, depth);
    }
    let light = half3(lerp(s.hot.rgb, s.cool.rgb, age) * core + s.cool.rgb * sheath);
    return float4(half4(tone(light) * half(fade), 0.0h));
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
