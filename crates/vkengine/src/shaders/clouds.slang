#pragma once

#include "frame.slang"

// The clouds' own work, before the frame's passes (`Engine::record`): the cloud field worked out from
// the cloud map in four steps, one a frame, and the clouds traced into the panorama a strip a frame.
// It is the browser's (`passes/sky.ts` and `materials/sky.wgsl.ts`), where every pixel of sky traces
// its own ray.

// Texels a side of the cloud map's top level.
static const float CLOUD_MAP_SIZE = 256.0;
// Metres above the world's zero at which the thin, streaked cirrus lies, and the metres its streaks
// span before they repeat.
static const float CIRRUS_HEIGHT = 8000.0;
static const float CIRRUS_TILE = 12000.0;
// The most steps a ray takes through the cloud layer, each as far as the field says the nearest cloud is.
static const uint CLOUD_STEPS = 10u;
// Twice the cloud layer's height over the radius of the world it curves round: a world much smaller
// than the Earth, so the clouds bow down to the horizon some 40 km out.
static const float CLOUD_CURVE = 0.0045;
// The clouds' brightness past which their glare is held back, and how far above it they may still rise.
static const float CLOUD_KNEE = 1.0;
static const float CLOUD_ROOM = 0.45;
static const float3 LUMA = float3(0.2126, 0.7152, 0.0722);
// The least a cloud is thick, metres: a wisp outside the smoothed cover still has a body.
static const float CLOUD_WISP = 40.0;
// Seconds over which the clouds' shapes come round to where they began (`clouds::CYCLE`).
static const float CLOUD_CYCLE = 3600.0;
// How far the slow noise warps the broad cover, a share of the tile; how far it lifts or sinks the
// cover, on its 0 to 1 scale, so clouds form and melt; and how far the fine detail does, which frays
// their edges.
static const float CLOUD_WARP = 0.035;
static const float CLOUD_LIFE = 0.3;
static const float CLOUD_FINE = 0.14;
// The share of the sky the field's clouds cover is the cover raised to this: the domes' sides, seen
// toward the horizon, fill in more of the sky than the cover alone.
static const float CLOUD_SHARE = 1.4;
// The taps either side of a texel that the density is smoothed over, and the texels between them:
// a square some 280 m across.
static const int SMOOTH_TAPS = 3;
static const int SMOOTH_STRIDE = 4;
// The texels either side a slope of the field is taken over, and the farthest distance kept, metres.
static const int SLOPE_SPAN = 6;
static const float CLOUD_FAR = 900.0;

// An offset going round a circle of `radius` (a share of the tile) `turns` whole times a cycle, from `phase`.
float2 swirl(float turns, float phase, float radius) {
    let a = 2.0 * PI * turns * frame.cloud_light.w / CLOUD_CYCLE + phase;
    return float2(cos(a), sin(a)) * radius;
}

float cloud_slow(float2 uv) {
    return cloud_map.SampleLevel(cloud_sampler, uv, 0.0).b;
}

// The cover's density over one tile at this moment: the broad cover warped by the slow noise, its
// warp turning with the clock, and lifted or sunk where two copies of the slow noise turning against
// each other agree, so clouds form, swell and melt away; the fine detail frays it.
[shader("compute")]
[numthreads(8, 8, 1)]
void cloud_density_cs(uint3 id : SV_DispatchThreadID) {
    let size = texture_size(cloud_density);
    if (id.x >= size.x || id.y >= size.y) {
        return;
    }
    let uv = (float2(id.xy) + 0.5) / float2(size);
    let warp = float2(cloud_slow(uv + swirl(2.0, 0.0, 0.21)), cloud_slow(uv + swirl(3.0, 1.7, 0.17) + float2(0.5, 0.25))) - 0.5;
    let broad = cloud_map.SampleLevel(cloud_sampler, uv + warp * CLOUD_WARP, 0.0).r;
    let grow = cloud_slow(uv * 2.0 + swirl(3.0, 0.4, 0.3)) + cloud_slow(uv * 2.0 - swirl(2.0, 2.1, 0.3) + float2(0.31, 0.17)) - 1.0;
    // The fine detail, warped three times as hard as it is three times as fine.
    let fine = cloud_map.SampleLevel(cloud_sampler, uv * 3.0 + float2(0.37, 0.71) + warp * CLOUD_WARP * 3.0, 0.0).g;
    cloud_density[int2(id.xy)] = broad + grow * CLOUD_LIFE + (fine - 0.5) * CLOUD_FINE;
}

// `p` wrapped onto a grid `size` texels a side.
int2 wrapped(int2 p, int2 size) {
    return (p % size + size) % size;
}

// The density smoothed along x, and then that along z: together a square of taps, from which the
// clouds' domes rise. The fine detail frays a cloud's outline, but a dome over it would stand in
// spikes like a range of mountains.
[shader("compute")]
[numthreads(8, 8, 1)]
void cloud_across_cs(uint3 id : SV_DispatchThreadID) {
    let size = int2(texture_size(cloud_across));
    if ((int(id.x) >= size.x || int(id.y) >= size.y)) {
        return;
    }
    var sum = 0.0;
    for (var i = -SMOOTH_TAPS; i <= SMOOTH_TAPS; i++) {
        sum += cloud_density[wrapped(int2(id.xy) + int2(i * SMOOTH_STRIDE, 0), size)].r;
    }
    cloud_across[int2(id.xy)] = sum / float(2 * SMOOTH_TAPS + 1);
}

[shader("compute")]
[numthreads(8, 8, 1)]
void cloud_smooth_cs(uint3 id : SV_DispatchThreadID) {
    let size = int2(texture_size(cloud_smooth));
    if ((int(id.x) >= size.x || int(id.y) >= size.y)) {
        return;
    }
    var sum = 0.0;
    for (var i = -SMOOTH_TAPS; i <= SMOOTH_TAPS; i++) {
        sum += cloud_across[wrapped(int2(id.xy) + int2(0, i * SMOOTH_STRIDE), size)].r;
    }
    cloud_smooth[int2(id.xy)] = sum / float(2 * SMOOTH_TAPS + 1);
}

// How far inside a cloud's edge a point is where the density is `n` and climbs by `slope` a metre,
// metres: the density's height over the edge at the present cover, divided by its slope. For noise
// evened out as the cover is, that reads true near an edge.
float cloud_inside(float n, float2 slope) {
    return clamp((n - (1.0 - pow(frame.clouds.x, CLOUD_SHARE))) / max(length(slope), 1e-6), -CLOUD_FAR, CLOUD_FAR);
}

// The cloud field's top level, from the density and the density smoothed.
[shader("compute")]
[numthreads(8, 8, 1)]
void cloud_shape_cs(uint3 id : SV_DispatchThreadID) {
    let size = int2(texture_size(cloud_density));
    let p = int2(id.xy);
    if (p.x >= size.x || p.y >= size.y) {
        return;
    }
    let dx = int2(SLOPE_SPAN, 0);
    let dz = int2(0, SLOPE_SPAN);
    // Across twice the span, in metres.
    let run = 2.0 * float(SLOPE_SPAN) * CLOUD_TILE / float(size.x);
    let smooth_slope = float2(
        cloud_smooth[wrapped(p + dx, size)].r - cloud_smooth[wrapped(p - dx, size)].r,
        cloud_smooth[wrapped(p + dz, size)].r - cloud_smooth[wrapped(p - dz, size)].r,
    ) / run;
    let slope = float2(
        cloud_density[wrapped(p + dx, size)].r - cloud_density[wrapped(p - dx, size)].r,
        cloud_density[wrapped(p + dz, size)].r - cloud_density[wrapped(p - dz, size)].r,
    ) / run;
    let steep = length(smooth_slope);
    var into = float2(0.0);
    if (steep > 1e-7) {
        into = smooth_slope / steep;
    }
    cloud_shape[p] = float4(cloud_inside(cloud_smooth[p].r, smooth_slope), cloud_inside(cloud_density[p].r, slope), into);
}

// `c` with its brightest channel above `knee` eased toward at most `knee + room`, keeping its hue.
float3 soft_cap(float3 c, float knee, float room) {
    let l = max(c.r, max(c.g, c.b));
    if (l <= knee) {
        return c;
    }
    return c * (knee + room * (1.0 - exp(-(l - knee) / room))) / l;
}

// How grey the cloud cover makes the whole sky, 0 to 1.
float overcast() {
    return smoothstep(0.5, 0.92, frame.clouds.x) * 0.95;
}

// The shape the clouds take at the present cover: towering fair-weather cumulus with crisp edges
// under a light cover, broad stratocumulus as it fills, a flat soft overcast past it.
struct CloudForm {
    // How high the thickest cloud rises above the layer's flat base, metres.
    float height;
    // How far in from its edge a cloud reaches that height, metres: its dome's breadth.
    float reach;
    // How soft its edge is, metres.
    float soft;
}

CloudForm cloud_form() {
    let t = smoothstep(0.35, 0.85, frame.clouds.x);
    return CloudForm(lerp(600.0, 150.0, t), lerp(750.0, 1500.0, t), cloud_soft());
}

// How high the cloud stands above the base, metres, `s` metres in from its edge: a dome a quarter of
// an ellipse across, standing up steeply from its edge and rounding over on top, as a cumulus does.
float cloud_top(float s, CloudForm form) {
    let x = 1.0 - clamp(s / form.reach, 0.0, 1.0);
    return form.height * sqrt(1.0 - x * x);
}

// How far in from its edge the dome stands `y` metres above the base (`cloud_top` backwards), metres.
float cloud_inset(float y, CloudForm form) {
    let k = min(y / form.height, 1.0);
    return form.reach * (1.0 - sqrt(1.0 - k * k));
}

// How far across a point `y` metres above the base is from the surface of the cloud the field's `c`
// describes, metres, negative outside: under the dome over the smoothed cover, and near the base
// inside the detailed outline, which higher up gives way to the dome.
float cloud_gap(float4 c, float y, CloudForm form) {
    let dome = max(c.r - cloud_inset(y, form), (CLOUD_WISP - y) * 3.0);
    return min(c.g + y * 2.0, dome);
}

// How much faster than the ray runs across the layer the gap to the surface can close as it climbs
// at `rate` metres a metre from `y` metres up: the dome draws in toward its top.
float cloud_closing(float y, float rate, CloudForm form) {
    let k = min(y / form.height, 0.97);
    let inward = form.reach / form.height * k / sqrt(1.0 - k * k);
    return 1.0 + rate * max(inward, 3.0);
}

// Where the clouds are seen from in the world, metres: the left eye's place.
float3 cloud_eye() {
    return frame.eye[0].xyz + frame.origin.xyz;
}

// How far along `dir` the eye meets the cloud layer, metres, bowed over a small world.
float cloud_distance(float3 dir) {
    let h = max(CLOUD_HEIGHT - cloud_eye().y, 50.0);
    let mu = max(dir.y, 0.0);
    return 2.0 * h / (mu + sqrt(mu * mu + CLOUD_CURVE));
}

// Where along the cloud map `dir` meets the layer, in texels of its top level.
float2 cloud_texel(float3 dir) {
    let xz = cloud_eye().xz + dir.xz * cloud_distance(dir);
    return (xz + frame.clouds.yz) / CLOUD_TILE * CLOUD_MAP_SIZE;
}

// The cloud layer along `dir`, lit by the sun and the moon over the sky's glow: colour and cover.
// `behind` is the sky it is drawn over, which the furthest clouds fade into; `lod` the cloud map's
// mip level where the ray meets the layer.
//
// The field says how far in from its edge each point of the layer is, and a cloud rises from its
// flat base in a dome over the smoothed distance, inside its detailed outline. From any point, then,
// the field gives how far across the nearest cloud's surface lies (`cloud_gap`), and the ray is
// traced through the layer by it: each step as far as that, so overhead it meets the base at once
// and toward the horizon it finds the sides and tops of clouds further on.
float4 cloud_layer(float3 dir, float lod, float3 behind) {
    if (dir.y <= 0.0) {
        return float4(0.0);
    }
    let form = cloud_form();
    let eye = cloud_eye();
    let t = cloud_distance(dir);
    let base = eye.xz + dir.xz * t;
    // A field texel is half a map texel.
    let field_lod = lod + 1.0;
    // How wide a texel of the panorama is up there, metres: an edge is softened over at least that.
    let pixel = exp2(lod) * CLOUD_TILE / CLOUD_MAP_SIZE;
    let soft = max(form.soft, pixel * 0.7);
    // How many metres the ray climbs through the layer for each it runs across it. The layer bows
    // away over a small world, so far off the ray climbs through it faster than its own slope says.
    let h = max(CLOUD_HEIGHT - eye.y, 50.0);
    let climb = max(dir.y + CLOUD_CURVE * t / (2.0 * h), 0.02);
    let level = length(dir.xz);
    var across = float2(0.0);
    if (level > 1e-5) {
        across = dir.xz / level;
    }
    let rate = climb / max(level, 1e-5);

    var run = 0.0;
    var best = -1e9;
    var hit_run = 0.0;
    var hit = float4(0.0, -1e3, 0.0, 0.0);
    for (var i = 0u; i < CLOUD_STEPS; i++) {
        let y = run * rate;
        if (y > form.height) {
            break;
        }
        let c = cloud_at(base + across * run, field_lod);
        let g = cloud_gap(c, y, form);
        if (g > best) {
            best = g;
            hit_run = run;
            hit = c;
        }
        if (g > 0.0) {
            break;
        }
        // On by the distance to the surface, a little short of it, as the surface draws in while the ray climbs.
        run += max(-g * 0.8 / cloud_closing(y, rate, form), 15.0);
    }
    let alpha = smoothstep(-2.0 * soft, 0.0, best);
    if (alpha <= 0.002) {
        return float4(0.0);
    }
    let hit_y = hit_run * rate;

    let s = max(hit.r, 0.0);
    let top = max(cloud_top(s, form), CLOUD_WISP);
    // Seen from under it, the flat base; from afar, the dome over it, rounding off toward the edge.
    let under = 1.0 - smoothstep(0.0, form.height * 0.12, hit_y);
    let into = hit.ba;
    let x = 1.0 - clamp(s / form.reach, 0.0, 1.0);
    let slope = clamp(form.height / form.reach * x / sqrt(max(1.0 - x * x, 1e-4)), 0.0, 6.0);
    let dome = normalize(float3(-into.x * slope, 1.0, -into.y * slope));
    let normal = normalize(lerp(dome, float3(0.0, -1.0, 0.0), under));

    let sun = frame.sun.xyz;
    var sun_flat = float2(0.0);
    if ((dot(sun.xz, sun.xz) > 1e-6)) {
        sun_flat = normalize(sun.xz);
    }
    let sun_climb = sun.y / max(length(sun.xz), 0.05);
    let at = base + across * hit_run;
    // Light from above comes down through the cloud over the point; light from the side is cut off
    // by the clouds standing between it and the sun.
    let through = max(top - hit_y, 0.0) / max(sun.y, 0.15);
    var blocked = 0.0;
    for (var j = 1u; j <= 2u; j++) {
        let d = float(j) * float(j) * 140.0;
        let c = cloud_at(at + sun_flat * d, field_lod);
        blocked += clamp((cloud_top(c.r, form) - hit_y - d * sun_climb) / form.height, 0.0, 1.0);
    }
    // How low the sun is: the glow of a sunset.
    let low = 1.0 - smoothstep(0.04, 0.4, sun.y);
    // A low sun shines in under the layer and lights the bases, the thin edges most, which glow.
    let glow = low * under * lerp(0.3, 0.95, exp(-max(hit.g, 0.0) / 250.0));
    let reach = max(exp(-through / 700.0) * exp(-blocked * 1.2), glow);
    // Light scattered on and on through the cloud keeps a thick one from going black.
    let deep = exp(-through / 2500.0);
    // Under an overcast the light is spread flat through the whole layer.
    let facing = lerp(lerp(0.35 + 0.65 * max(dot(normal, sun), 0.0), 0.7, under), 0.65, overcast());
    let nu = max(dot(dir, sun), 0.0);
    // Light scattered forward through a thin edge: the silver lining toward the sun.
    let edge = exp(-max(hit.g, 0.0) / 45.0);
    let lining = 1.0 + edge * (1.8 * pow(nu, 12.0) + 0.6 * pow(nu, 3.0));
    // A thin edge seen with the sun behind the eye scatters little back at it: the dark rim round a lit cloud.
    let powder = 1.0 - 0.35 * edge * (1.0 - nu) * (1.0 - under);
    let lit = (reach * facing + 0.4 * deep) * lining * powder;
    // A little less saturated than the light itself: a red sun makes pink and orange clouds, not pure red ones.
    let light = lerp(float3(dot(frame.cloud_light.rgb, LUMA)), frame.cloud_light.rgb, 0.82);
    let sunlight = light * lit * (1.0 + 0.5 * low);
    // The browser's light is this one times pi.
    let moonlight = frame.light.rgb * PI * frame.moon.w * 0.35 * (reach * facing + 0.2);
    // The sky lights the tops more than the bases, which see the darker ground.
    let ambient = (air(float3(0.0, 1.0, 0.0)) * 1.1 + frame.night.rgb * 1.5) * lerp(0.62, 1.08, normal.y * 0.5 + 0.5);
    var c = sunlight + moonlight + ambient;
    // Overcast is a flat grey, darker where it is thick.
    let thick = clamp(top / form.height, 0.0, 1.0);
    c = lerp(c, float3(dot(c, LUMA)), overcast() * 0.9) * (1.0 - overcast() * (0.25 + 0.2 * thick));
    // Bright edges round the sun are held back, so they glow without flooding the picture.
    c = soft_cap(c, CLOUD_KNEE, CLOUD_ROOM);
    // Far ones sink into the haze along the horizon.
    let far = smoothstep(4000.0, 60000.0, t);
    c = lerp(c, behind, far * 0.8);
    return float4(c, alpha * lerp(1.0, 0.55, far) * smoothstep(0.0, 0.04, dir.y));
}

// The thin cirrus high above the cloud layer along `dir`: colour and cover. Streaks drawn out along
// the wind aloft, in patches, most in fair weather and gone under an overcast.
float4 cirrus_layer(float3 dir, float lod, float3 behind) {
    let amount = 1.0 - smoothstep(0.5, 0.85, frame.clouds.x);
    if (dir.y <= 0.0 || amount <= 0.0) {
        return float4(0.0);
    }
    let eye = cloud_eye();
    let h = max(CIRRUS_HEIGHT - eye.y, 500.0);
    let mu = dir.y;
    let t = 2.0 * h / (mu + sqrt(mu * mu + CLOUD_CURVE * h / CLOUD_HEIGHT));
    let p = eye.xz + dir.xz * t;
    let wind = frame.cirrus.zw;
    let q = float2(dot(p, wind), dot(p, float2(-wind.y, wind.x))) + frame.cirrus.xy;
    // The cloud map's level here from the cumulus's: further off, and on a tile twice the size.
    let level = clamp(lod + log2(t / max(cloud_distance(dir), 1.0)) - 1.0, 0.0, 7.0);
    let streak = cloud_map.SampleLevel(cloud_sampler, q / CIRRUS_TILE, level).a;
    let patches = cloud_map.SampleLevel(cloud_sampler, q / CIRRUS_TILE * 0.5 + float2(0.13, 0.61), level + 1.0).b;
    let a = smoothstep(0.52, 0.85, streak) * smoothstep(0.35, 0.7, patches) * amount * 0.55;
    if (a <= 0.002) {
        return float4(0.0);
    }
    let nu = max(dot(dir, frame.sun.xyz), 0.0);
    let light = lerp(float3(dot(frame.cloud_light.rgb, LUMA)), frame.cloud_light.rgb, 0.9);
    let ambient = air(float3(0.0, 1.0, 0.0)) * 1.2 + frame.night.rgb * 1.5;
    // Ice crystals: bright, and brighter still near the sun.
    var c = light * (0.8 + 1.2 * pow(nu, 6.0)) + ambient + frame.light.rgb * PI * frame.moon.w * 0.3;
    c = soft_cap(c, CLOUD_KNEE, CLOUD_ROOM);
    let far = smoothstep(8000.0, 90000.0, t);
    c = lerp(c, behind, far * 0.85);
    return float4(c, a * (1.0 - far * 0.7) * smoothstep(0.0, 0.06, dir.y));
}

// A strip of the panorama: the cirrus and over it the cloud layer, along each texel's way.
[shader("compute")]
[numthreads(8, 8, 1)]
void cloud_view_cs(uint3 id : SV_DispatchThreadID) {
    let size = texture_size(cloud_view);
    let at = float2(id.x, id.y + uint(frame.cloud_work.x));
    if (at.x >= size.x || at.y >= size.y) {
        return;
    }
    let texel_size = 1.0 / float2(size);
    let uv = (float2(at) + 0.5) * texel_size;
    let dir = panorama_ray(uv);
    // The cloud map's mip level, from how many of its texels this texel spans up there.
    let texel = cloud_texel(dir);
    let span = max(length(cloud_texel(panorama_ray(uv + float2(texel_size.x, 0.0))) - texel), length(cloud_texel(panorama_ray(uv + float2(0.0, texel_size.y))) - texel));
    let lod = clamp(log2(max(span, 1e-4)), 0.0, 7.0);
    let behind = air(dir);
    let cirrus = cirrus_layer(dir, lod, behind);
    let cloud = cloud_layer(dir, lod, behind);
    cloud_view[int2(at)] = float4(cirrus.rgb * cirrus.a * (1.0 - cloud.a) + cloud.rgb * cloud.a, 1.0 - (1.0 - cirrus.a) * (1.0 - cloud.a));
}
