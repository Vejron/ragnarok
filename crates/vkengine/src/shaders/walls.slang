#pragma once

// Buildings: a wall's or a roof's vertex and its pattern (boards, brick, plaster, tiles, felt and the
// rest), worked out for the pixel from where it is on the wall, and the plain shells of those far off.

#include "frame.slang"
// A flat roof of asphalt is a road's asphalt.
#include "roads.slang"

// A vertex of a building (`walled` in `world.rs`).
struct WallVertex {
    [[vk::location(0)]] float3 position;
    // w: the pattern, with sixteen times its corner boards' colour over it, of 127.
    [[vk::location(1)]] float4 normal;
    // a: how high the plinth is, steps of `PLINTH_STEP` of 255.
    [[vk::location(2)]] float4 colour;
    // The building's seed; how far over the foot of its walls this is, centimetres and
    // `UNDER_FOOT` more; how far along the wall its two ends are, centimetres.
    [[vk::location(3)]] uint4 extra;
}

// A building's surface.
struct Wall {
    float4 clip : SV_Position;
    [[vk::location(0)]] float3 normal;
    [[vk::location(1)]] float3 reach;
    [[vk::location(2)]] float3 shadow;
    // Its paint, linear.
    [[vk::location(3)]] float3 paint;
    [[vk::location(4)]] float4 horizon;
    // Where it is in the world, metres: the patterns are laid out along it.
    [[vk::location(5)]] float3 world;
    // x: how far over the foot of its building's walls it is, metres; yz: how far along the wall
    // its two ends are, metres.
    [[vk::location(6)]] float3 span;
    // The pattern with its corner boards' colour, the building's seed, and its plinth's height in
    // steps of `PLINTH_STEP`.
    [[vk::location(7)]] nointerpolation uint3 own;
}

static const float UNDER_FOOT = 10.0;
static const float PLINTH_STEP = 0.02;

[shader("vertex")]
Wall wall_vs(WallVertex v, uint draw : SV_VulkanInstanceID, uint view : SV_ViewID) {
    let about = v.position + draws[draw].xyz;
    let base = lit_at(about, v.normal.xyz, view);
    var output: Wall;
    output.clip = base.clip;
    output.normal = base.normal;
    output.reach = base.reach;
    output.shadow = base.shadow;
    output.horizon = base.horizon;
    output.paint = pow(v.colour.rgb, float3(2.2));
    output.world = about + frame.origin.xyz + frame.origin_rest.xyz;
    output.span = float3(float(v.extra.y) * 0.01 - UNDER_FOOT, float2(v.extra.zw) * 0.01);
    output.own = uint3(uint(v.normal.w * 127.0 + 0.5), v.extra.x, uint(v.colour.a * 255.0 + 0.5));
    return output;
}

// The patterns of walls and roofs (`walls.wgsl.ts` in the browser's engine, which says what each
// is): upright boards, lap boards, brick, render, roof tiles, sheet metal, felt, cut stone, wooden
// shingles, and a bridge's deck of asphalt, planks or ballast.
static const uint WALL_UPRIGHT = 1u;
static const uint WALL_LAP = 2u;
static const uint WALL_BRICK = 3u;
static const uint ROOF_TILES = 5u;
static const uint ROOF_FELT = 7u;
static const uint WALL_ASHLAR = 8u;
static const uint ROOF_SHINGLES = 9u;
static const uint ROOF_ASPHALT = 10u;
static const uint ROOF_PLANKS = 11u;
static const uint ROOF_BALLAST = 12u;
static const float3 WALL_MORTAR = float3(0.5, 0.48, 0.44);
static const float3 WALL_PLINTH = float3(0.33, 0.32, 0.3);
static const float3 WALL_MOSS = float3(0.1, 0.15, 0.045);
static const float3 WALL_WEATHERED = float3(0.42, 0.4, 0.37);
static const float3 WALL_RUST = float3(0.23, 0.09, 0.035);
// How wide a corner board is on each of the two walls it covers, metres.
static const float WALL_CORNER = 0.13;
// How much darker a wall is at its foot, and how far up it that fades out, metres.
static const float WALL_FOOT_SHADE = 0.3;
static const float WALL_FOOT_REACH = 1.6;

// The colour of corner boards `trim` (`WALL_TRIMS`), 1 to 6.
float3 wall_trim(uint trim) {
    if (trim <= 1u) { return float3(0.86, 0.84, 0.78); }
    if (trim == 2u) { return float3(0.8, 0.72, 0.52); }
    if (trim == 3u) { return float3(0.5, 0.51, 0.5); }
    if (trim == 4u) { return float3(0.05, 0.15, 0.085); }
    if (trim == 5u) { return float3(0.2, 0.035, 0.03); }
    return float3(0.17, 0.25, 0.33);
}

// How much of a pixel at `x` (metres along) is covered by lines `width` wide every `period`:
// antialiased, and evening out into width / period as the lines close up under a pixel.
float wall_seam(float x, float period, float width, float pixel) {
    let d = abs(frac(x / period + 0.5) - 0.5) * period;
    let sharp = 1.0 - smoothstep(width * 0.5 - pixel * 0.5, width * 0.5 + pixel * 0.5, d);
    return lerp(sharp, width / period, smoothstep(period * 0.07, period * 0.25, pixel));
}

// A tone a little either side of 1 for each whole cell `(i, j)`, fading to 1 where cells are under a pixel.
float wall_tone(float i, float j, float spread, float size, float pixel) {
    let t = hash(int2(int(i), int(j) + 7919)) - 0.5;
    return 1.0 + t * spread * (1.0 - smoothstep(size * 0.1, size * 0.35, pixel));
}

// Four numbers from 0 to 1 of building `seed`'s own for `channel`.
float4 wall_own(int seed, int channel) {
    return frac(hash(int2(seed, channel * 7919 + 13)) * float4(1.0, 23.0, 517.0, 9001.0));
}

// The pattern of wall `kind` on `rgb`, `along` the wall and `up` it, metres, for a building whose
// own numbers are `build`.
float3 wall_pattern(float3 rgb, float along0, float up, uint kind, float pixel, float4 build) {
    let along = along0 + build.x * 7.0;
    if (kind == WALL_UPRIGHT) {
        let width = 0.16 + 0.06 * build.y;
        let board = floor(along / width);
        let gap = wall_seam(along, width, 0.014, pixel);
        var grain = 1.0;
        if (pixel < 0.02) {
            grain = lerp(1.0, 0.92 + 0.12 * value(float2(along * 30.0, up * 0.8)), 1.0 - smoothstep(0.004, 0.02, pixel));
        }
        return rgb * wall_tone(board, 0.0, 0.06 + 0.1 * build.z, width, pixel) * grain * (1.0 - 0.5 * gap);
    }
    if (kind == WALL_LAP) {
        let lap = 0.14 + 0.05 * build.y;
        let row = floor(up / lap);
        let within = frac(up / lap);
        let shade = lerp(1.0, 0.94 + 0.08 * within, 1.0 - smoothstep(0.03, 0.08, pixel));
        let edge = wall_seam(up, lap, 0.016, pixel);
        return rgb * shade * wall_tone(row, 1.0, 0.03 + 0.07 * build.z, lap, pixel) * (1.0 - 0.45 * edge);
    }
    if (kind == WALL_ASHLAR) {
        let course = floor(up / 0.32);
        let shifted = along + 0.2 * (course - 3.0 * floor(course / 3.0));
        let block = floor(shifted / 0.6);
        let joint = max(wall_seam(up, 0.32, 0.008, pixel), wall_seam(shifted, 0.6, 0.008, pixel));
        let weather = 0.95 + 0.08 * value(float2(along, up) * 2.3);
        return rgb * wall_tone(block, course, 0.05 + 0.08 * build.z, 0.32, pixel) * weather * (1.0 - 0.3 * joint);
    }
    if (kind == WALL_BRICK) {
        let course = floor(up / 0.075);
        var bond = 0.125;
        if (build.y > 0.7) {
            bond = 0.083;
        }
        let shifted = along + bond * (course - 2.0 * floor(course / 2.0));
        let brick = floor(shifted / 0.25);
        let mortar = max(wall_seam(up, 0.075, 0.011, pixel), wall_seam(shifted, 0.25, 0.011, pixel));
        let tone = wall_tone(brick, course, 0.12 + 0.18 * build.z, 0.075, pixel);
        return lerp(rgb * tone, lerp(rgb, WALL_MORTAR * (0.7 + 0.6 * build.w), 0.6), mortar * 0.8);
    }
    // Render: mottled, a little streaked downwards.
    let mottle = 0.6 * value(float2(along, up) * 1.3) + 0.4 * value(float2(along * 4.0, up * 1.5) + float2(17.0, 3.0));
    return rgb * (0.93 + 0.11 * mottle);
}

// Moss on an old roof of tiles, shingles or felt, thicker on the slopes turned from the sun.
float3 roof_moss(float3 rgb, float3 world, float3 n, float age, int own, float pixel) {
    if (age < 0.55 || pixel > 0.3) {
        return rgb;
    }
    let patches = value(world.xz * 0.8 + float2(float(own & 255), 9.0));
    let shaded = 0.45 + 0.55 * smoothstep(-0.2, 0.5, -n.z);
    let moss = (age - 0.55) * 2.2 * shaded * smoothstep(0.4, 0.8, patches) * (1.0 - smoothstep(0.12, 0.3, pixel));
    return lerp(rgb, WALL_MOSS, moss * 0.6);
}

// `rgb0` on the face at `world` with unit normal `n`, of pattern `kind` (`wallsLook` in the
// browser's engine); `pixel` the metres a pixel spans there, `own` the building's seed (0 for
// none), `over_foot` how far over the foot of its walls this is and `plinth` how far over that its
// plinth stands, metres, `trim` 0 or one more than its corner boards' colour, and `ends` then how
// far along the wall its two ends are, metres.
float3 walls_look(float3 rgb0, float3 world, float3 n, uint kind, float pixel, int own, float over_foot, float plinth, uint trim, float2 ends) {
    let level = sqrt(n.x * n.x + n.z * n.z);
    var rgb = rgb0;
    var age = 0.0;
    var build = float4(0.0, 0.5, 0.5, 0.5);
    var base = 0.5;
    if (own != 0 && kind < ROOF_ASPHALT) {
        let paint = wall_own(own, 1);
        build = wall_own(own, 2);
        age = paint.z;
        base = paint.w;
        let warm = (paint.y - 0.5) * 0.08;
        rgb *= (0.92 + 0.16 * paint.x) * float3(1.0 + warm, 1.0, 1.0 - warm);
    }
    if (kind < ROOF_TILES || kind == WALL_ASHLAR) {
        // A wall: along it horizontally, and up. Faces that are not upright stay plain.
        if (level < 0.7) {
            return rgb;
        }
        let along = dot(world.xz, float2(-n.z, n.x) / level);
        let up = world.y;
        let over = over_foot - plinth;
        let grounded = 1.0 - WALL_FOOT_SHADE * (1.0 - smoothstep(0.0, WALL_FOOT_REACH, over_foot));
        if (plinth > 0.0 && over < -pixel) {
            var poured = 1.0;
            if (pixel < 0.1) {
                poured = lerp(1.0, 0.9 + 0.2 * value(float2(along, up) * 2.1), 1.0 - smoothstep(0.03, 0.1, pixel));
            }
            return WALL_PLINTH * (0.85 + 0.3 * base) * poured * grounded;
        }
        var wall = wall_pattern(rgb, along, up, kind, pixel, build);
        if (trim > 0u) {
            let end = min(ends.x, ends.y);
            if (end < WALL_CORNER + pixel) {
                let board = wall_trim(trim) * (0.94 + 0.08 * build.z);
                let covered = 1.0 - smoothstep(WALL_CORNER - pixel * 0.5, WALL_CORNER + pixel * 0.5, end);
                wall *= 1.0 - 0.4 * (1.0 - smoothstep(0.0, 0.012 + pixel, abs(end - WALL_CORNER - 0.006))) * (1.0 - smoothstep(0.02, 0.06, pixel));
                wall = lerp(wall, board, covered * min(1.0, WALL_CORNER / max(pixel, 0.001)));
            }
        }
        if (age > 0.5 && pixel < 0.12) {
            let patches = value(float2(along * 0.45, up * 0.3) + float2(float(own & 255), 0.0));
            let thin = (age - 0.5) * smoothstep(0.45, 0.8, patches) * (1.0 - smoothstep(0.04, 0.12, pixel));
            wall = lerp(wall, WALL_WEATHERED * dot(wall, float3(0.5)) * 2.0, thin * 0.8);
        }
        if (plinth > 0.0) {
            wall *= 1.0 - (0.08 + 0.2 * age) * (1.0 - smoothstep(0.0, 0.9, over));
            wall *= 1.0 - 0.4 * (1.0 - smoothstep(0.0, 0.03 + pixel, over));
            let concrete = WALL_PLINTH * (0.85 + 0.3 * base);
            wall = lerp(concrete, wall, smoothstep(-pixel, pixel, over));
        }
        return wall * grounded;
    }
    // A bridge's roadway, as the road on the ground is drawn but with no crumbling edge: it runs
    // between kerbs. No line along the deck is known here, so its patches lie square to the world.
    if (kind == ROOF_ASPHALT) {
        return asphalt_look(rgb, world.xz, 0.0, world.x, world.z, 30.0, false, pixel).rgb;
    }
    if (kind >= ROOF_BALLAST) {
        let stone = floor(world.xz / 0.07);
        return rgb * wall_tone(stone.x, stone.y, 0.06, 0.07, pixel);
    }
    if (kind == ROOF_PLANKS) {
        let board = floor(world.x / 0.2);
        let plank = floor((world.z + 0.83 * board) / 2.4);
        let gap = wall_seam(world.x, 0.2, 0.014, pixel);
        let grain = lerp(1.0, 0.9 + 0.14 * value(float2(world.x * 30.0, world.z * 0.8)), 1.0 - smoothstep(0.004, 0.02, pixel));
        return rgb * wall_tone(board, plank, 0.18, 0.2, pixel) * grain * (1.0 - 0.55 * gap);
    }
    // A roof: across the slope, and down it as far along the surface as it goes.
    if (kind == ROOF_FELT || level < 0.08) {
        let felt = 0.6 * value(world.xz * 0.9) + 0.4 * value(world.xz * 3.1 + float2(5.0, 11.0));
        let seam = wall_seam(world.x, 1.0, 0.03, pixel);
        return roof_moss(rgb * (0.9 + 0.14 * felt) * (1.0 - 0.25 * seam), world, n, age, own, pixel);
    }
    let down2 = float2(n.x, n.z) / level;
    let across = dot(world.xz, float2(-down2.y, down2.x));
    let down = dot(world.xz, down2) / max(abs(n.y), 0.25);
    if (kind == ROOF_TILES || kind == ROOF_SHINGLES) {
        let shingles = kind == ROOF_SHINGLES;
        let course = select(shingles, 0.18, 0.33);
        let width = select(shingles, 0.12, 0.22);
        let row0 = floor(down / course);
        let shifted = across + 0.5 * width * (row0 - 2.0 * floor(row0 / 2.0));
        let tile = floor(shifted / width);
        let wobble = (hash(int2(int(tile), int(row0) + 131)) - 0.5) * select(shingles, 0.03, 0.04) * (1.0 - smoothstep(0.02, 0.08, pixel));
        let d = down + wobble;
        let row = floor(d / course);
        let within = frac(d / course);
        let lip = wall_seam(d, course, 0.05, pixel);
        let lit = wall_seam(d - course * 0.17, course, 0.02, pixel);
        let side = wall_seam(shifted, width, 0.012, pixel);
        let shade = lerp(1.0, 1.06 - 0.16 * within, 1.0 - smoothstep(0.05, 0.15, pixel));
        let spread = select(shingles, 0.2, 0.14) * (0.6 + 0.8 * build.z);
        let laid = rgb * shade * wall_tone(tile, row, spread, width, pixel) * (1.0 - 0.6 * lip) * (1.0 + 0.15 * lit) * (1.0 - 0.3 * side);
        return roof_moss(laid, world, n, age, own, pixel);
    }
    // Sheet metal: a standing seam every 50 cm, lit on one side and shadowed on the other.
    let lit = wall_seam(across - 0.012, 0.5, 0.016, pixel);
    let dark = wall_seam(across + 0.012, 0.5, 0.016, pixel);
    var sheet = rgb * (1.0 + 0.22 * lit) * (1.0 - 0.35 * dark);
    if (age > 0.6 && pixel < 0.3) {
        let streak = value(float2(across * 2.6, down * 0.22) + float2(float(own & 255), 5.0));
        sheet = lerp(sheet, WALL_RUST, (age - 0.6) * 1.8 * smoothstep(0.55, 0.9, streak) * (1.0 - smoothstep(0.12, 0.3, pixel)));
    }
    return sheet;
}

[shader("fragment")]
float4 wall_fs(Wall input) : SV_Target {
    // The metres a pixel spans on the face, upright ones too.
    let pixel = length(fwidth(input.world)) * 0.6;
    let n = normalize(input.normal);
    var paint = input.paint;
    let kind = input.own.x & 15u;
    if ((kind > 0u && (plain() & PLAIN_WALLS) == 0u)) {
        paint = walls_look(paint, input.world, n, kind, pixel, int(input.own.y), input.span.x, float(input.own.z) * PLINTH_STEP, input.own.x >> 4u, input.span.yz);
    }
    var lit: Lit;
    lit.reach = input.reach;
    lit.shadow = input.shadow;
    lit.horizon = input.horizon;
    return float4(shade(half3(paint), n, lit));
}

[shader("fragment")]
float4 building_fs(Lit input) : SV_Target {
    return float4(shade(half3(input.paint), normalize(input.normal), input));
}
