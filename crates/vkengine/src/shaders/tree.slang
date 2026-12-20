#pragma once

// The trees and the rocks among them: a trunk in its bark, and its light the sun's by how it faces it, with
// no shadow of the ground's things or the clouds on it, as the browser's trees take none. A crown's
// own far side is dark by the ramp already. A trunk's bark is read from the texture it was worked out
// into once (`bark.rs`): worked out for a pixel it cost many times that, on the trunks that fill most
// of the view.

#include "frame.slang"
#include "bark.slang"

// The barks (`bark.rs`), a layer each, repeating: what the trunk's colour is multiplied by, and in
// alpha the relief, metres. Read with `cloud_sampler`.
[[vk::binding(27, 0)]] Texture2DArray<float4> barks;

static const uint PLAIN_BARK = 8u;

// `normal` bent by the slope of the bark's `height` (metres) round and up the trunk, worked out from how
// the height and the bark's place on the trunk (`dmx`, `dmy`, metres) change to the next pixel across
// and down, the slope scaled by `flatten`. `world` is the pixel's place. A quad of pixels is one triangle
// of one trunk, so the slope is taken by all four.
float3 bark_normal(float height, float2 dmx, float2 dmy, float3 normal, float3 world, float flatten) {
    let change = float2(ddx(height), ddy(height));
    let det = dmx.x * dmy.y - dmx.y * dmy.x;
    if (abs(det) < 1e-12) {
        return normal;
    }
    let slope = clamp(float2(change.x * dmy.y - change.y * dmx.y, change.y * dmx.x - change.x * dmy.x) / det, float2(-2.0), float2(2.0)) * flatten;
    // Which ways round and up the trunk are in the world, from how the surface and the bark's place on it
    // change across the screen, flattened onto the surface.
    let dpx = ddx(world);
    let dpy = ddy(world);
    let around_way = (dpx * dmy.y - dpy * dmx.y) / det;
    let up_way = (dpy * dmx.x - dpx * dmy.x) / det;
    let round_on = around_way - normal * dot(around_way, normal);
    let along_on = up_way - normal * dot(up_way, normal);
    let tangents = float2(dot(round_on, round_on), dot(along_on, along_on));
    if (min(tangents.x, tangents.y) < 1e-12) {
        return normal;
    }
    return normalize(normal - slope.x * round_on * rsqrt(tangents.x) - slope.y * along_on * rsqrt(tangents.y));
}

// The impostors' atlas (`trees::FRAMES` and the rest, as `impostors.ts` has them): a kind's pictures
// each way, the texels a side of one, the kinds' tiles each way, the atlas's side, and how much wider
// than the tree's cylinder a picture is.
static const float FRAMES = 8.0;
static const float FRAME_PX = 128.0;
static const float TILES = 3.0;
static const float ATLAS_PX = 3072.0;
static const float MARGIN = 1.066667;
// The texels over which an impostor's picture's coverage runs from none to whole either side of the
// tree's outline, and the leaves' picture's either side of a leaf's (`facts.generated.json`).
static const float SPREAD = 6.0;
static const float SPRAY_SPREAD = 4.0;
static const float2 SPRAY_PX = float2(1024.0, 256.0);
// A leaf card far off: the most texels its outline is cut over and how much of the alpha each smaller
// copy of the picture draws the outline out by; and how much longer than wide a pixel is on a card
// where the card starts to go and is gone. They are the browser's `FAR_CUT` and `EDGE_ON`.
static const float2 FAR_CUT = float2(1.5, 0.03);
static const float2 EDGE_ON = float2(4.0, 8.0);
// The strips the tree in an impostor's picture is cut into, near and far off (`trees::OUTLINE`).
static const uint OUTLINE = 24u;
static const uint OUTLINE_FAR = 6u;
// How much of the sun behind a crown comes through its leaves, and how much more there is between a
// leaf's light and shade than a trunk's.
static const half THROUGH = 0.45h;
static const half LEAF_CONTRAST = 1.8h;
// The spray a spruce's cards show, as `trees::SPRAYS` counts them. Its needles are too thin to cut round,
// so the solid inside of a bough holds the gaps between them, and near the eye a gap is drawn as the dark
// inside the bough: what its colour is multiplied by, and how far off, metres, the dark starts to go and
// is gone, since a far pixel holds needles and gaps together in the crown's own colour.
static const uint SPRUCE_SPRAY = 4u;
static const half GAP_SHADE = 0.3h;
static const float2 GAP_FADE = float2(8.0, 20.0);

// The share of the sun's light on a tree by how far it faces it, 0 to 1 (the browser's `sunShare`).
half sun_share(half wrap) {
    return lerp(0.376h, 1.0h, saturate((wrap - 0.125h) / 0.75h));
}

// What a tree's surface of colour `paint`, linear, is multiplied by in the light, facing `n` and
// `reach` from the eye: the browser's foliage. Leaves, told by their green, take the light with more
// between lit and shade, cool in the shade and warm in the sun, and glow at a crown's edges toward a
// sun behind it. `lamps` is the lamps' light on it (`lamplight`).
half3 foliage_light(half3 paint, float3 n, float3 reach, half3 lamps) {
    half3 facing = half3(n);
    half wrap = saturate(dot(facing, half3(frame.towards.xyz)) * 0.5h + 0.5h);
    half sun = sun_share(wrap);
    half3 fill = lerp(half3(frame.ground_fill.rgb), half3(frame.sky_fill.rgb), facing.y * 0.5h + 0.5h);
    half leaf = smoothstep(0.0h, 0.03h, paint.g - max(paint.r, paint.b));
    half3 tint = lerp(half3(0.86h, 0.96h, 1.1h), half3(1.05h, 1.02h, 0.88h), smoothstep(0.35h, 0.75h, wrap));
    half3 away = half3(normalize(reach));
    half behind = max(dot(away, half3(frame.towards.xyz)), 0.0h);
    half edge = 1.0h - max(-dot(facing, away), 0.0h);
    half through = behind * behind * behind * (0.35h + 0.65h * edge) * THROUGH;
    half shaded = lerp(sun, pow(sun, LEAF_CONTRAST), leaf);
    return lerp(half3(1.0h), tint, leaf) * (half3(frame.light.rgb) * (shaded + through * leaf) + fill + lamps);
}

// A tree's surface of colour `paint` in the light, the lamps' worked out there.
half3 foliage(half3 paint, float3 n, float3 reach) {
    return paint * foliage_light(paint, n, reach, lamplight(reach + frame.eye[0].xyz, n));
}

// A tree's corner as its solid: a mesh's lit corner, and where on the leaves' picture it is.
struct Wood {
    float4 clip : SV_Position;
    [[vk::location(0)]] float3 normal;
    // From the eye to the surface, metres.
    [[vk::location(1)]] float3 reach;
    // Where on the leaves' picture a leaf card's corner is.
    [[vk::location(2)]] float2 card;
    // Its colour, linear.
    [[vk::location(3)]] float3 paint;
    // The sky at the horizon behind it, which the haze fades to, and in w how far it has faded to it.
    [[vk::location(4)]] float4 horizon;
    // What the corner is of: 1 or 2 a trunk in bark, 3 a leaf card, in z. A trunk: x how far round it,
    // 0 to 1, y how far up the tree, metres, z's fraction the tree's own number, w its girth, metres.
    [[vk::location(5)]] float4 wear;
    // What a leaf card's colour is multiplied by in the light (`foliage_light`), worked out at its
    // corners: a crown's light changes slowly across a card, and its pixels are many layers deep. In w,
    // how much of `GAP_SHADE` the gaps between the card's needles take, 0 to 1: none but on a spruce's
    // bough near the eye.
    [[vk::location(6)]] float4 lit;
}

// Nothing of a tree is thrown away pixel by pixel: the headset's GPU shades every layer of whatever
// discards, and a crown is thirty layers of leaves. What is inside a card's leaves is cut out in
// triangles and drawn solid (`trees::leafed`), and so is the whole tree of an impostor's picture
// (`trees::outlines`). A card's edges are drawn after, the whole card, by a shader that gives as alpha
// how much of the pixel the leaves' outline covers; the pipeline counts that out in the pixel's samples.

// How much of a pixel is inside an outline, 0 to 1: `inside` is the picture's distance to it, a half on
// it and whole `spread` texels in, and `texels` how many of them the pixel spans each way.
float covered(float inside, float spread, float2 texels) {
    return saturate((inside - 0.5) * (2.0 * spread) / max(0.5 * (texels.x + texels.y), 1e-3) + 0.5);
}

// The edges of a tree's leaves: its cards whole, each pixel as far as it is inside a leaf's outline.
[shader("fragment")]
float4 tree_edge_fs(Wood input) : SV_Target {
    let leaves = leaf_spray.Sample(ground_sampler, input.card);
    half3 paint = half3(input.paint) * half3(leaves.rgb) * 2.0h;
    half haze = haze(input.reach, input.horizon);
    // A card far off, as the browser's `FAR_CUT` and `EDGE_ON` have it. The smaller pictures lose what is
    // thinner than their texels, so the outline is drawn out a little with each. A pixel wider than the
    // distance reaches still cuts at the outline, instead of leaving half its samples all over the card,
    // which two samples a pixel show as a speckle over a pine's needles. A card seen along its edge is
    // left out: its leaves would be streaks.
    let across = ddx(input.card) * SPRAY_PX;
    let down = ddy(input.card) * SPRAY_PX;
    let texels = abs(across) + abs(down);
    let level = clamp(log2(max(max(texels.x, texels.y), 1e-4)), 0.0, 6.0);
    let edge_on = max(dot(across, across), dot(down, down)) / max(abs(across.x * down.y - across.y * down.x), 1e-6);
    let wide = float2(min(0.5 * (texels.x + texels.y), FAR_CUT.x));
    let within = covered(leaves.a + FAR_CUT.y * level, SPRAY_SPREAD, wide) - smoothstep(EDGE_ON.x, EDGE_ON.y, edge_on);
    return float4(float3(tone(lerp(paint * half3(input.lit.rgb), half3(input.horizon.rgb), haze))), saturate(within));
}

// A tree's solid.
[shader("fragment")]
float4 tree_fs(Wood input) : SV_Target {
    half3 paint = half3(input.paint);
    float3 n = normalize(input.normal);
    if (input.wear.z > 2.5) {
        // A leaf card: the crown's colour there, times the leaf's own.
        let leaves = leaf_spray.Sample(ground_sampler, input.card);
        paint *= half3(leaves.rgb) * 2.0h;
        // How much of the pixel is needle, by the picture's distance to a needle's outline over how fast
        // it changes across the pixel; the rest is a gap, dark.
        half needle = half(saturate((leaves.a - 0.5) / max(fwidth(leaves.a), 1e-4) + 0.5));
        paint *= 1.0h - half(input.lit.w) * (1.0h - GAP_SHADE) * (1.0h - needle);
        half haze = haze(input.reach, input.horizon);
        return float4(float3(tone(lerp(paint * half3(input.lit.rgb), half3(input.horizon.rgb), haze))), 1.0);
    }
    // A trunk's bark, before the light: its relief bends the normal. `wear` is how far round the
    // trunk, how far up the tree, which bark with the tree's own number as its fraction, and the girth.
    if (input.wear.z > 0.5 && input.wear.z < 2.5 && (uint(frame.wind.w + 0.5) & PLAIN_BARK) == 0u) {
        let birch = input.wear.z > 1.5;
        let seed = frac(input.wear.z);
        let girth = max(input.wear.w, 0.05);
        // The tile a whole number of times round the trunk, and what that widens its marks by.
        let wraps = max(round(girth / BARK_TILE.x), 1.0);
        let widened = girth / (wraps * BARK_TILE.x);
        // Where on the tile the pixel is, metres: a tree's bark starts where its own number puts
        // it, a birch's only round the trunk, since its foot is at the ground.
        let shift = float2(seed * 7.3, birch ? 0.0 : seed * 5.9) * BARK_TILE;
        let m = float2(input.wear.x * wraps * BARK_TILE.x, input.wear.y) + shift;
        let dmx = ddx(m);
        let dmy = ddy(m);
        // Metres across a pixel.
        let reach = max(length(dmx), length(dmy));
        let fade = birch ? BIRCH_FADE : PINE_FADE;
        let far = smoothstep(fade.x, fade.y, reach);
        let layer = birch ? (input.wear.y < BARK_TILE.y ? BARK_BIRCH_FOOT : BARK_BIRCH) : BARK_PINE;
        let read = barks.SampleGrad(cloud_sampler, float3(m / BARK_TILE, float(layer)), dmx / BARK_TILE, dmy / BARK_TILE);
        paint *= half3(read.rgb);
        if (far < 1.0) {
            // Relief that a pixel cannot show flattens, as a normal map's does in its mipmaps.
            let flatten = (1.0 - far) / (1.0 + (birch ? 150.0 : 80.0) * max(reach - (birch ? 0.002 : 0.003), 0.0));
            n = bark_normal(read.a, dmx * float2(widened, 1.0), dmy * float2(widened, 1.0), n, input.reach, flatten);
        }
    }
    half3 surface = foliage(paint, n, input.reach);
    half haze = haze(input.reach, input.horizon);
    return float4(float3(tone(lerp(surface, half3(input.horizon.rgb), haze))), 1.0);
}

// A tree: its kind's shape stood at its place; a rock in its own stone and shade.
// A corner of a tree's or a rock's shape: a mesh's, with the radius at its foot of the trunk it is on,
// ten thousandths of its crown's radius (`bark_tube`).
struct TreeVertex {
    [[vk::location(0)]] float3 position;
    [[vk::location(1)]] float4 normal;
    [[vk::location(2)]] float4 colour;
    [[vk::location(3)]] uint4 extra;
}

// A rock: its carving stood at its place, in its own stone and shade (`tree.lean.w` and `size.z`).
[shader("vertex")]
Lit rock_vs(TreeVertex v, uint index : SV_VulkanInstanceID, uint view : SV_ViewID) {
    let tree = trees[order[index]];
    // A normal goes by the inverse of the scale, so a squat rock's still faces out of it.
    var output = lit_at(tree_at(v.position, tree), normalize(turned(v.normal.xyz, 1.0 / tree.size.xyx, tree)), view);
    let stone = uint(tree.lean.w);
    let tint = float3(float((stone >> 16u) & 255u), float((stone >> 8u) & 255u), float(stone & 255u)) / 255.0;
    output.paint = pow(v.colour.rgb * tint, float3(2.2)) * tree.size.z;
    return output;
}

[shader("vertex")]
Wood tree_vs(TreeVertex v, uint index : SV_VulkanInstanceID, uint view : SV_ViewID) {
    let tree = trees[order[index]];
    Wood output;
    let world = tree_at(v.position, tree);
    output.clip = seen(view, world);
    // A normal goes by the inverse of the scale, so a squat crown's still faces out of it.
    output.normal = normalize(turned(v.normal.xyz, 1.0 / tree.size.xyx, tree));
    output.reach = world - frame.eye[view].xyz;
    output.horizon = hazed(output.reach);
    output.paint = pow(v.colour.rgb, float3(2.2)) * tree.size.z;
    // What the corner is of (`trees::solid`). A trunk's bark: how far round it the corner is, how far up
    // the tree, metres, which bark, and the trunk's girth, metres. Its bark carries a number of the
    // tree's own, under a half, as its fraction, which its pattern is turned by, as the browser's is by
    // its foot. A leaf card's is past both barks.
    let which = round(v.normal.w * 127.0);
    let seed = frac(dot(tree.place.xz, float2(0.6180339, 0.4142136)));
    let girth = float(v.extra.x) * 1e-4 * tree.size.x * 6.2831853;
    output.wear = float4(v.colour.a, v.position.y * tree.size.y, which + select(which > 0.5 && which < 2.5, 0.45 * seed, 0.0), girth);
    output.card = float2(v.extra.yz) / 65535.0;
    output.lit = float4(0.0);
    if (which > 2.5) {
        let gaps = v.extra.w == SPRUCE_SPRAY ? 1.0 - smoothstep(GAP_FADE.x, GAP_FADE.y, length(output.reach)) : 0.0;
        output.lit = float4(float3(foliage_light(half3(output.paint), output.normal, output.reach, lamplight(world, output.normal))), gaps);
    }
    return output;
}

// Where on the grid of a kind's pictures (0 to its last, each way) a direction in the tree's unit
// space falls (`encodeView` in `impostors.ts`): the rings of views crowd the horizon.
float2 view_cell(float3 toward) {
    let level = abs(toward.x) + abs(toward.z);
    let rise = max(toward.y, 0.0);
    let p = toward.xz * ((1.0 - sqrt(rise / max(level + rise, 1e-9))) / max(level, 1e-9));
    return (float2(p.x + p.y, p.x - p.y) * 0.5 + 0.5) * (FRAMES - 1.0);
}

// The direction picture `cell` of a kind's grid was taken from (`decodeView`).
float3 frame_view(float2 cell) {
    let ab = cell / (FRAMES - 1.0) * 2.0 - 1.0;
    let p = float2(ab.x + ab.y, ab.x - ab.y) * 0.5;
    // How far in from the grid's edge, squared, is the direction's share of height.
    let inward = max(0.0, 1.0 - abs(p.x) - abs(p.y));
    let rise = inward * inward;
    let level = p * ((1.0 - rise) / max(1.0 - inward, 1e-6));
    return normalize(float3(level.x, rise, level.y));
}

// A vector of the world put into a tree's unit space, and one of its unit space put into the world:
// `e` is the x and z of where the tree's turn and crown take its unit x, then its height and its crown.
float3 world_to_tree(float3 w, float4 e) {
    return float3(e.x * w.x + e.y * w.z, e.z * w.y, e.x * w.z - e.y * w.x) / float3(e.w * e.w, e.z * e.z, e.w * e.w);
}

float3 tree_to_world(float3 u, float4 e) {
    return float3(e.x * u.x - e.y * u.z, e.z * u.y, e.y * u.x + e.x * u.z);
}

// A corner of a tree's impostor: the picture of the tree taken from nearest the way to where the levels
// are measured from, the same picture for both eyes, stood through the tree's middle as it was taken
// and cut to the tree's outline in it, in triangles.
struct Flat {
    float4 clip : SV_Position;
    // From the eye to the corner, metres.
    [[vk::location(0)]] float3 reach;
    // The sky at the horizon behind it, which the haze fades to, and in w how far it has faded to it.
    [[vk::location(1)]] float4 horizon;
    // Where the corner is on the picture, 0 to 1 across and down it.
    [[vk::location(2)]] float2 on;
    // Where the picture starts in the atlas, in pictures; z: what the tree's colours are multiplied by, linear.
    [[vk::location(3)]] nointerpolation float3 at;
    // The tree's unit space in the world (`tree_to_world`).
    [[vk::location(4)]] nointerpolation float4 space;
    // The lamps' light at the corner, facing the eye: a tree this far off takes it as one flat thing.
    [[vk::location(5)]] float3 lamps;
}

[shader("vertex")]
Flat impostor_vs(TreeVertex v, uint index : SV_VulkanInstanceID, uint view : SV_ViewID) {
    let tree = trees[order[index]];
    let crown = tree.size.x;
    let height = tree.size.y;
    let c0 = turned(float3(1.0, 0.0, 0.0), tree.size.xyx, tree);
    let space = float4(c0.x, c0.z, height, crown);
    let middle = tree_at(v.position, tree);
    let across = float(v.extra.y) * 1e-4;
    let half_height = float(v.extra.z) * 1e-4;
    // The picture taken from nearest the way to the eyes, and the way it was taken from.
    let cell = clamp(round(view_cell(world_to_tree(normalize(frame.tree_from.xyz - middle), space))), float2(0.0), float2(FRAMES - 1.0));
    let taken = frame_view(cell);
    var right = float3(1.0, 0.0, 0.0);
    let level = float2(taken.z, -taken.x);
    if (dot(level, level) > 1e-12) {
        let r = normalize(level);
        right = float3(r.x, 0.0, r.y);
    }
    let up = cross(taken, right);
    // The corner of the tree's outline in that picture, and the picture's reach each way in unit space.
    let tile = uint(round(v.colour.a * 255.0));
    let picture = tile * uint(FRAMES * FRAMES) + uint(cell.y) * uint(FRAMES) + uint(cell.x);
    // The corner is at the left or the right end of one of the lines between the outline's strips. Its
    // top two bits say which outline: the close one, the one that reaches past the tree (1), which
    // comes after all the others, or the rough one (2), which comes between them.
    let pictures = uint(TILES * TILES * FRAMES * FRAMES);
    let which = v.extra.w & 16383u;
    let outline = v.extra.w >> 14u;
    let first = outline == 2u ? pictures * (OUTLINE + 1u) + picture * (OUTLINE_FAR + 1u) : (outline == 1u ? pictures * (OUTLINE + OUTLINE_FAR + 2u) : 0u) + picture * (OUTLINE + 1u);
    let line = outlines[first + which / 2u];
    let corner = float2((which & 1u) == 0u ? line.x : line.y, line.z);
    let span = float2(across, across * taken.y + half_height * length(taken.xz)) * MARGIN;
    let world = middle + tree_to_world(right * (corner.x * span.x) + up * (corner.y * span.y), space);
    Flat output;
    output.clip = seen(view, world);
    output.reach = world - frame.eye[view].xyz;
    output.horizon = hazed(output.reach);
    output.on = float2(corner.x, -corner.y) * 0.5 + 0.5;
    output.at = float3(float2(float(tile % uint(TILES)), float(tile / uint(TILES))) * FRAMES + cell, tree.size.z);
    output.space = space;
    output.lamps = float3(lamplight(world, normalize(-output.reach)));
    return output;
}

// A pixel of a tree's impostor: its picture's colour and normal, lit as the solid is, and in alpha
// the picture's distance to the tree's outline, a half on it. A texel off the tree holds the colour
// and normal of the nearest on it.
float4 impostor_lit(Flat input) {
    let uv = (input.at.xy + clamp(input.on, float2(0.5 / FRAME_PX), float2(1.0 - 0.5 / FRAME_PX))) * (FRAME_PX / ATLAS_PX);
    let read = impostor_albedo.Sample(ground_sampler, uv);
    let colour = read.rgb;
    let unit = impostor_depth.Sample(ground_sampler, uv).rgb * 2.0 - 1.0;
    let e = input.space;
    let n = tree_to_world(unit / float3(e.w * e.w, e.z * e.z, e.w * e.w), e);
    // A normal that comes to nothing faces the eye rather than nowhere.
    let normal = dot(n, n) > 1e-12 ? normalize(n) : normalize(-input.reach);
    half3 paint = half3(colour * input.at.z);
    half3 surface = paint * foliage_light(paint, normal, input.reach, half3(input.lamps));
    half haze = haze(input.reach, input.horizon);
    return float4(float3(tone(lerp(surface, half3(input.horizon.rgb), haze))), read.a);
}

// A tree's impostor further off: solid to the outline it is cut to in triangles (`trees::outlines`).
[shader("fragment")]
float4 impostor_fs(Flat input) : SV_Target {
    return float4(impostor_lit(input).rgb, 1.0);
}

// A tree's impostor near enough for its outline to show: each pixel covered as far as it is inside
// the tree's own outline in the picture, as a leaf's edge is, so the outline is the tree's and not its
// strips', and the sky shows between its limbs. The GPU shades every one of these whatever is before
// it, so only the nearest impostors are drawn so (`TREE_CUT` in `engine.rs`).
[shader("fragment")]
float4 impostor_cut_fs(Flat input) : SV_Target {
    let lit = impostor_lit(input);
    return float4(lit.rgb, covered(lit.a, SPREAD, fwidth(input.on) * FRAME_PX));
}

[shader("vertex")]
float4 tree_shadow_vs(Vertex v, uint index : SV_VulkanInstanceID) : SV_Position {
    return in_shadow_map(tree_at(v.position, trees[order[index]]));
}
