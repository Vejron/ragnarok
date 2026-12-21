#pragma once

// What every shader of the headset's world shares: the frame's numbers, the buffers and textures, what
// a vertex hands on, and the light. Everything is lit the same way (`shade`): the sun through one
// shadow cascade, the sky's light from above and the ground's from below, and haze towards the horizon.
// The colour is tone mapped here, before the samples are resolved, so no pass comes after.
//
// `scripts/gen-slang.sh` compiles each entry point of the files that include this to SPIR-V 1.6,
// `<entry>.generated.spv`. Colour and light are worked out in real 16-bit floats (`half`), which the
// headset's GPU does faster; a half holds three digits and nothing past 65,504, so metres, places in
// textures, hashes, angles, lengths and depths stay 32-bit. Clip space has +y up, and the compiler
// turns it over for Vulkan (`-fvk-invert-y`).

struct Frame {
    // Each eye's projection times view, from metres about the frame's origin to clip space with up at
    // +y and reversed depth: four columns an eye, the left's first (`seen`).
    float4 view_proj[8];
    // Each eye's ray through the screen: `sky_z + x * sky_x + y * sky_y` at (x, y) of -1..1.
    float4 sky_x[2];
    float4 sky_y[2];
    float4 sky_z[2];
    // Each eye's place, metres about the frame's origin.
    float4 eye[2];
    // From metres about the frame's origin into the shadow map: x and y -1..1, depth 0 nearest the sun.
    // Its four columns (`in_shadow_map`).
    float4 shadow[4];
    // The unit vector towards what lights the world: the sun by day, the moon by night.
    float4 towards;
    // Its light, the sky's from above and the ground's from below, linear.
    float4 light;
    float4 sky_fill;
    float4 ground_fill;
    // What the baked sky is multiplied by; w: how fast the haze thickens, 1/metres.
    float4 tint;
    // The night's own glow, added to the sky; w: the exposure.
    float4 night;
    // How bright the sun's disc is; w: how far the lamps behind the windows are on, 0 to 1.
    float4 disc;
    // The unit vector towards the sun, wherever it is; w: the x of its bearing over the ground, a unit
    // vector whose z is `params.w`.
    float4 sun;
    // The unit vector towards the moon; w: how much of it shows.
    float4 moon;
    // x: 1 / a tile's side, metres; y: how far along its normal a surface looks up its shadow, metres;
    // z: where along `day` this time of day is; w: the z of the sun's bearing.
    float4 params;
    // The frame's origin in the world, metres, as floats, and what they leave out of it; w: where
    // the waves are in their loop, seconds.
    float4 origin;
    float4 origin_rest;
    // Where the particles' places are measured from, metres about the frame's origin; w: their
    // clock, seconds.
    float4 puffs;
    // The wind, m/s; w: what is left plain, to measure what it costs, as the sum of 1 for the patterns
    // on walls and roofs and the glass's mirror, 2 for the roads' asphalt and worn paths, and 4 for the
    // strokes of grass, and 8 for the trunks' bark.
    float4 wind;
    // The head's right, up and forward in the world, unit vectors: between the two eyes' own.
    float4 head[3];
    // What is laid over the view (`Overlay` in `engine.rs`), each 0 to 1: the red at the rim, one's
    // own blood, the dark of the dead, a ghost's veil.
    float4 overlay;
    // x: the mark of a shot that landed, 0 to 1; y: 1 if it killed; z: how far the ghost's veil is
    // turned red; w: the digit shown low in the view, or less than 0 for none.
    float4 overlay_marks;
    // xy: where the mark of a shot that landed is, as the tangents of the angles right of and above
    // where the head faces: where the gun that fired it points.
    float4 marks_at;
    // Six arcs towards where harm came from, two a row: the angle clockwise from straight ahead,
    // radians, and how strongly it shows.
    float4 arcs[3];
    // The map's tiles (`MapWindow` in `engine.rs`): where they are measured from in the world,
    // metres x and z, a tile's side, metres, and a bit for each layer of `map_tiles` that holds its
    // tile; and the column and row of the middle one of the nine.
    float4 map;
    float4 map_tiles;
    // The far shadows (`horizon` in `engine.rs`): where the middle of `horizon_map` is, metres x and z
    // about the frame's origin, its side, metres, nought before there is one, and the height its red
    // channel counts up from, metres about the frame's origin.
    float4 horizon;
    // The colour of the water's murk round eyes under its surface, linear, lit as the water's body is;
    // w: 1 when they are under it, when the sky is all murk and so is everything the haze fades.
    float4 murk;
    // The lamps that light this frame (`lamps.rs`), three records each: where it is, metres about
    // the frame's origin, and how far it reaches, metres; its light, linear, and the cosine of its
    // beam's outer half-angle (-2 for one that shines every way); the way its beam points and the
    // cosine of its inner half-angle.
    float4 lamps[24];
    // x: how many of `lamps` there are.
    float4 lamp_count;
    // The clouds (`clouds.rs`): how much of the sky they cover, 0 to 1, nought when none are drawn;
    // how far the wind has carried them along x and z, metres; and how much of the sun's light their
    // shadow takes.
    float4 clouds;
    // The sunlight on a white cloud, linear; w: the clouds' clock, seconds.
    float4 cloud_light;
    // Where the high cirrus stands, metres along and across the wind aloft, and which way that wind
    // blows on average, a unit vector along x and z.
    float4 cirrus;
    // x: the first row of the clouds' panorama that this frame draws.
    float4 cloud_work;
    // x: 1 when this frame drew what a scope sees into `scope_picture`, 0 when that is stale.
    float4 scope;
    // The sky along the horizon, from the sun's bearing to opposite it, linear (`horizon`).
    float4 behind[16];
    // Where the trees' levels are measured from, metres about the frame's origin, the same for both
    // eyes: an impostor shows the picture taken from nearest that way.
    float4 tree_from;
}

// A tree (`Tree` in `engine.rs`).
struct Tree {
    // Where its foot is in the world, metres; w: the cosine of its turn about its trunk.
    float4 place;
    // Its crown's radius and its height, metres; what its shape's colours are multiplied by, linear; the
    // sine of its turn.
    float4 size;
    // How it is leant over about its foot: xyz of a unit quaternion whose w is positive, nought for
    // one that stands (`Tree::leant`); w the colour its shape's colours are multiplied by, sRGB
    // 0xrrggbb as a whole number: white for a tree, a rock's stone.
    float4 lean;
}

[[vk::binding(0, 0)]] ConstantBuffer<Frame> frame;
// Each draw's place: xyz where its mesh's own origin is, metres about the frame's origin; w the layer
// of `ground` a tile's terrain reads.
[[vk::binding(1, 0)]] StructuredBuffer<float4> draws;
// Each tile's ground from above: its colour, and in alpha half its baked tone.
[[vk::binding(2, 0)]] Texture2DArray<float4> ground;
[[vk::binding(3, 0)]] SamplerState ground_sampler;
[[vk::binding(4, 0)]] Texture2D<float> shadow_map;
[[vk::binding(5, 0)]] SamplerComparisonState shadow_sampler;
// The sky at each step of the day, baked from the browser's atmosphere: across, the bearing from the
// sun's to opposite it; up, the square root of the height from the horizon to straight up; deep, the
// time of day.
[[vk::binding(6, 0)]] Texture3D<float4> day;
[[vk::binding(7, 0)]] SamplerState day_sampler;
// Every tree in the scene, and which of them this frame draws: a draw's instances are a stretch of
// `order`, each the place of a tree in `trees`.
[[vk::binding(8, 0)]] StructuredBuffer<Tree> trees;
[[vk::binding(9, 0)]] StructuredBuffer<uint> order;

// Something that moves and turns, a soldier or a vehicle: where its shape's origin is, metres about
// the frame's origin, and how it is turned, a unit quaternion. A body's `place.w` is how much of its
// colour it gives off as light of its own; a figure's part's is its pose's first joint.
struct Body {
    float4 place;
    float4 turn;
    // A body's finish (`Finish::row`): the colour its paint is drawn in, linear, its red under
    // nought to leave it as modelled; and how glossy its paint is, under nought for a body with no
    // rim light.
    float4 finish;
    // Its scars: the first of them in `scars`, how many, and how grimy it is all over, 0 to 1; and
    // for glass, how much of what is behind it is seen through it, under nought for what is not
    // glass (`Finish::clear`).
    float4 scarred;
}
// The bodies this frame draws: a draw's instances are a stretch of them.
[[vk::binding(10, 0)]] StructuredBuffer<Body> bodies;

// A joint of a figure's pose: the three rows of the matrix that takes a vertex bound to it from where
// it was bound to where the pose has it, metres about the figure's origin.
struct Joint {
    float4 x;
    float4 y;
    float4 z;
}
// The poses of the figures this frame draws, one after the other. A figure's row of `bodies` has in
// its place's w where its own starts.
[[vk::binding(11, 0)]] StructuredBuffer<Joint> joints;

// A particle (`Record` in `particles.rs`, which says what each row holds), written once when it is
// born: where it is now is worked out from its age.
struct Particle {
    float4 place;
    float4 motion;
    float4 size;
    float4 born;
    float4 dies;
    float4 turn;
    float4 kind;
    float4 rest;
}
// Every particle, and which of them this frame draws, the furthest first.
[[vk::binding(12, 0)]] StructuredBuffer<Particle> particles;
[[vk::binding(13, 0)]] StructuredBuffer<uint> drawn;

// A mark on a body (`Scar` in `engine.rs`), in its shape's frame: where it is and how far it reaches;
// the way the round went and a number of its own; its `SCAR_*` style, its age, seconds, and how deep
// its dent is.
struct Scar {
    float4 at;
    float4 way;
    float4 look;
}
[[vk::binding(14, 0)]] StructuredBuffer<Scar> scars;

// A line of a panel the player reads (`Mark` in `hud.rs`): its middle about the frame's origin and
// half its length; the unit vector along it and its radius; the unit vector across it in the panel's
// plane and its breadth; its colour, linear, and how much it hides; how wide a band of its edge
// alone is drawn, 0 for all of it, and in w what it shows: 0 its colour, 1 a letter, 2 an icon, 3 the
// map; and what that carries: a letter's or an icon's cell of the atlas (left, top, right, bottom), or
// the map's point at its middle, metres x and z, and the way one metre to its right goes in the world.
struct Mark {
    float4 centre;
    float4 along;
    float4 across;
    float4 colour;
    float4 shape;
    float4 fill;
}
[[vk::binding(15, 0)]] StructuredBuffer<Mark> marks;
// The HUD's atlas (`hud.rs`): a letter's distance from its edge in alpha, 0.5 on it; an icon's
// colour times its alpha. And the nine tiles of the world's map round the player, read with
// `ground_sampler`.
[[vk::binding(16, 0)]] Texture2D<float4> atlas;
[[vk::binding(17, 0)]] Texture2DArray<float4> map_tiles;
// The far shadows (`horizon.rs`): per texel, the height a point must stand at to see the sun, tenths
// of a metre over `frame.horizon.w` and nought where nothing hides it, and how far off what hides it
// stands, metres.
[[vk::binding(18, 0)]] [[vk::image_format("rg16ui")]] Texture2D<uint4> horizon_map;
// The cloud field, the clouds as they are this moment over one tile, repeating (`cloud_shape_cs`): red
// the signed distance to the edge of the smoothed cover, metres, positive inside, which the domes
// rise over; green the same for the cover in all its detail, the outline; blue and alpha the unit way
// into the smoothed cloud along x and z.
[[vk::binding(19, 0)]] Texture2D<float4> cloud_field;
[[vk::binding(20, 0)]] SamplerState cloud_sampler;
// The clouds all round the sky (`cloud_view_cs`), the upper half of it folded into a square
// (`panorama_uv`): their colour times how much of the sky behind they hide, and that share. Read
// with `day_sampler`.
[[vk::binding(21, 0)]] Texture2D<float4> panorama;
// A mark a tyre or a track left on the ground (`Record` in `ruts.rs`): its four corners, metres about
// the frame's origin, with its colour, linear, in the first three's w and how much it hides in the
// last's.
struct Rut {
    float4 a;
    float4 b;
    float4 c;
    float4 d;
}
[[vk::binding(22, 0)]] StructuredBuffer<Rut> ruts;
// The light behind a round in the air (`Record` in `streaks.rs`).
struct Streak {
    // Where the round is, metres about the frame's origin; w: how wide the core is there up close,
    // metres.
    float4 head;
    // Where its light ends; w: the least the core is drawn wide, pixels.
    float4 tail;
    // Its light at the round, linear, as bright as its glow; w: the most the core is drawn wide
    // however far off, metres.
    float4 hot;
    // Its light at the tail; w: how wide it is at its tail against at the round.
    float4 cool;
    // x and y: how old the light at the round's end and at the tail's is, as shares of its life;
    // z: how far from the eye it is whole, metres, or 0 for one that does not fade near it; w: the
    // sum of 1 for a sheath round it, 2 for soft light with no edge and 4 for a rounded head.
    float4 shape;
}
[[vk::binding(23, 0)]] StructuredBuffer<Streak> streaks;
// The pictures the people are painted from: their clothes' atlas cut into layers, and their skins
// (`models::Model::pictures`), read through the ground's sampler.
[[vk::binding(24, 0)]] Texture2DArray<float4> pictures;

// What the frame's scope saw (`passes::scope_pass`), tone mapped as the eyes' picture is: shown on a
// lens (`hud::Fill::Scope`), read through the ground's sampler.
[[vk::binding(25, 0)]] Texture2D<float4> scope_picture;

// What only the clouds' compute work reads and writes. The cloud map (`clouds::map`), all of it
// repeating: red is the broad cover, evened out so its values are spread evenly over 0 to 1; green
// finer detail; blue a slow noise that warps the cover and makes and melts clouds; alpha the
// cirrus's streaks, long along its first axis.
// The picture the trees' leaf cards are cut from (`trees::spray`): what a crown's colour is multiplied
// by, halved, and in alpha a distance to the nearest leaf's outline, a half on it. Read with
// `ground_sampler`, as the impostors' atlas is.
[[vk::binding(28, 0)]] Texture2D<float4> leaf_spray;
// The trees' impostors (`trees::albedo` and `depth`): each kind's pictures from 64 ways round and above
// it. Their colour with, in alpha, a distance to the tree's outline, a half on it; and their normal in
// the tree's unit space with, in alpha, how deep the surface is in the ball the pictures frame.
[[vk::binding(29, 0)]] Texture2D<float4> impostor_albedo;
[[vk::binding(30, 0)]] Texture2D<float4> impostor_depth;
// The outline of the tree in each of the impostors' pictures, as the lines between the strips it is
// cut into (`trees::outlines`): for each tile and each of its pictures `OUTLINE + 1` lines from the top
// down, each where its left and right ends are across the picture and how far up it is, from the
// picture's middle, -1 to 1; then the far outlines' `OUTLINE_FAR + 1` a picture; then `OUTLINE + 1` a
// picture again, of the outlines that reach past the tree.
[[vk::binding(31, 0)]] StructuredBuffer<float4> outlines;
[[vk::binding(0, 1)]] Texture2D<float4> cloud_map;
// The cover's density over the tile at this moment, the same smoothed along x, and smoothed both ways.
[[vk::binding(1, 1)]] [[vk::image_format("r32f")]] RWTexture2D<float> cloud_density;
[[vk::binding(2, 1)]] [[vk::image_format("r32f")]] RWTexture2D<float> cloud_across;
[[vk::binding(3, 1)]] [[vk::image_format("r32f")]] RWTexture2D<float> cloud_smooth;
// The top level of `cloud_field` and all of `panorama`, to write.
[[vk::binding(4, 1)]] [[vk::image_format("rgba16f")]] RWTexture2D<float4> cloud_shape;
[[vk::binding(5, 1)]] [[vk::image_format("rgba16f")]] RWTexture2D<float4> cloud_view;

// Where `world`, metres about the frame's origin, falls in the clip space of the eye `view`.
float4 seen(uint view, float3 world) {
    let c = view * 4u;
    return frame.view_proj[c] * world.x + frame.view_proj[c + 1u] * world.y + frame.view_proj[c + 2u] * world.z + frame.view_proj[c + 3u];
}

// How many times as tall the eye `view`'s clip space makes a metre one metre off: the length of its
// projection's second row, the cotangent of half the view's height.
float clip_rise(uint view) {
    let c = view * 4u;
    return length(float3(frame.view_proj[c].y, frame.view_proj[c + 1u].y, frame.view_proj[c + 2u].y));
}

// Where `world`, metres about the frame's origin, falls in the shadow map.
float4 in_shadow_map(float3 world) {
    return frame.shadow[0] * world.x + frame.shadow[1] * world.y + frame.shadow[2] * world.z + frame.shadow[3];
}

// How many texels across and down a texture's first level is.
uint2 texture_size<T : ITexelElement>(Texture2D<T> t) {
    uint width, height;
    t.GetDimensions(width, height);
    return uint2(width, height);
}

uint2 texture_size<T : ITexelElement>(RWTexture2D<T> t) {
    uint width, height;
    t.GetDimensions(width, height);
    return uint2(width, height);
}

// `v` turned by the quaternion `q`, and made as many times longer as the square of `q`'s length:
// a body's size is in its turn's length, and a unit quaternion only turns.
float3 spun(float4 q, float3 v) {
    return dot(q, q) * v + 2.0 * cross(q.xyz, cross(q.xyz, v) + q.w * v);
}

// The baked sky's size, texels (`SKY_COLUMNS` and `SKY_ROWS` in `light/table.generated.rs`).
static const float2 SKY_SIZE = float2(16.0, 16.0);
static const float PI = 3.14159265;

// The air's colour along the unit vector `ray`: the sky with nothing in it.
half3 air(float3 ray) {
    let level = max(length(ray.xz), 1e-5);
    let round = acos(clamp((ray.x * frame.sun.w + ray.z * frame.params.w) / level, -1.0, 1.0)) / PI;
    let up = sqrt(max(ray.y, 0.0));
    // From 0..1 to the middles of the first and the last texel.
    let at = (float2(round, up) * (SKY_SIZE - 1.0) + 0.5) / SKY_SIZE;
    return half3(day.SampleLevel(day_sampler, float3(at, frame.params.z), 0.0).rgb) * half3(frame.tint.rgb) + half3(frame.night.rgb);
}

// The sky's colour along the unit vector `ray`, without its clouds or the sun's and the moon's discs.
half3 sky(float3 ray) {
    let murk = half3(frame.murk.rgb) * (half3(frame.light.rgb) * ramp(half(frame.towards.y)) + half3(frame.sky_fill.rgb));
    return lerp(air(ray), murk, half(frame.murk.w));
}

// The sky at the horizon behind a surface `reach` from the eye, which the haze fades to: `sky` level
// with the eye, in 32-bit floats, since the vertex shaders work it out and they gain nothing from 16.
// It is read from the frame's numbers and not from `day`: a vertex shader runs twice a frame, and a
// texture read in it is dear.
float3 horizon(float3 reach) {
    let ray = normalize(reach.xz + float2(1e-5, 0.0));
    let round = acos(clamp(ray.x * frame.sun.w + ray.y * frame.params.w, -1.0, 1.0)) / PI * (SKY_SIZE.x - 1.0);
    let column = uint(min(round, SKY_SIZE.x - 2.0));
    let air = lerp(frame.behind[column].rgb, frame.behind[column + 1u].rgb, round - float(column));
    let murk = frame.murk.rgb * (frame.light.rgb * float(ramp(half(frame.towards.y))) + frame.sky_fill.rgb);
    return lerp(air, murk, frame.murk.w);
}

// Where the unit vector `ray` lies in the clouds' panorama: the upper half of the sphere folded flat
// into a square, a diamond with straight up at its middle and the horizon round its edge. Below the
// horizon is the horizon.
float2 panorama_uv(float3 ray) {
    let d = float3(ray.x, max(ray.y, 0.0), ray.z);
    let p = d.xz / max(abs(d.x) + d.y + abs(d.z), 1e-6);
    return float2(p.x + p.y, p.x - p.y) * 0.5 + 0.5;
}

// The way a point of the panorama looks, at `uv` of 0 to 1: `panorama_uv` backwards.
float3 panorama_ray(float2 uv) {
    let ab = uv * 2.0 - 1.0;
    let p = float2(ab.x + ab.y, ab.x - ab.y) * 0.5;
    return normalize(float3(p.x, max(0.0, 1.0 - abs(p.x) - abs(p.y)), p.y));
}

// The clouds along the unit vector `ray`, from the panorama: their colour times how much of the sky
// behind them they hide, and that share. Nothing under water, where the sky is all murk.
half4 clouds(float3 ray) {
    if (frame.clouds.x <= 0.0) {
        return half4(0.0h);
    }
    return half4(panorama.SampleLevel(day_sampler, panorama_uv(ray), 0.0)) * half(1.0 - frame.murk.w);
}

// The sky along `ray` with its clouds over it.
half3 clouded_sky(float3 ray) {
    let cloud = clouds(ray);
    return sky(ray) * (1.0h - cloud.a) + cloud.rgb;
}

// Metres above the world's zero at which the cloud layer lies, and the metres the cloud field spans
// before it repeats: the browser's (`sky.wgsl.ts`), as all the clouds' numbers are.
static const float CLOUD_HEIGHT = 1800.0;
static const float CLOUD_TILE = 6000.0;

// What the cloud field holds at `xz` of the world, metres, at its mip level `lod`.
float4 cloud_at(float2 xz, float lod) {
    return cloud_field.SampleLevel(cloud_sampler, (xz + frame.clouds.yz) / CLOUD_TILE, lod);
}

// How soft a cloud's edge is at the present cover, metres (`CloudForm::soft`).
float cloud_soft() {
    return lerp(25.0, 260.0, smoothstep(0.35, 0.85, frame.clouds.x));
}

// How much of the light reaches `at`, metres about the frame's origin, through the clouds, 0 to 1:
// the drifting shadows of the cloud layer, cast along the light.
half cloud_shade(float3 at) {
    float3 l = frame.towards.xyz;
    if (l.y < 0.02) {
        return 1.0h;
    }
    float3 world = at + frame.origin.xyz;
    float2 xz = world.xz + l.xz * (max(CLOUD_HEIGHT - world.y, 0.0) / l.y);
    float soft = cloud_soft();
    float edge = cloud_field.SampleLevel(cloud_sampler, (xz + frame.clouds.yz) / CLOUD_TILE, 2.0).g;
    return half(1.0 - smoothstep(-soft - 80.0, soft + 220.0, edge) * frame.clouds.w);
}

struct Vertex {
    // Metres from its mesh's origin.
    [[vk::location(0)]] float3 position;
    [[vk::location(1)]] float4 normal;
    // sRGB, as it is stored in a byte a channel.
    [[vk::location(2)]] float4 colour;
}

struct Lit {
    float4 clip : SV_Position;
    [[vk::location(0)]] float3 normal;
    // From the eye to the surface, metres.
    [[vk::location(1)]] float3 reach;
    // Where the surface is in the shadow map.
    [[vk::location(2)]] float3 shadow;
    // The terrain: xy across its tile, z its layer of `ground`. A building: its colour, linear.
    [[vk::location(3)]] float3 paint;
    // The sky at the horizon behind the surface, which the haze fades to, and in w how far it has
    // faded to it, 0 to 1. The haze is worked out at the corners: in air it thickens too slowly to
    // bend across a triangle, and a pixel is spared the square root and the exponent (`haze`).
    [[vk::location(4)]] float4 horizon;
    // The ground: xy where it is in the world, metres. Glass: x how clear it is, y how bright
    // its lamp. A body: x how much of its colour it gives
    // off as light, y how strong its rim light is, z how glossy. A tree: x how far round its trunk,
    // 0 to 1, y how far up it, metres, z which bark (0 for none; its fraction the tree's own
    // number), w its girth, metres. A mark on the ground: x how much it hides. Nothing otherwise.
    [[vk::location(5)]] float4 wear;
}

// `horizon` behind a surface `reach` from the eye, and in w how far the haze has faded it there.
float4 hazed(float3 reach) {
    return float4(horizon(reach), 1.0 - exp(-length(reach) * frame.tint.w));
}

// How far the haze has faded a surface `reach` from the eye to `faded.rgb`, 0 to 1: what its corners
// worked out, but for eyes under the water, where the murk closes in within a triangle's width and
// each pixel works it out.
half haze(float3 reach, float4 faded) {
    if (frame.murk.w > 0.0) {
        return half(1.0 - exp(-length(reach) * frame.tint.w));
    }
    return half(faded.a);
}

// A surface at `world`, metres about the frame's origin, facing along `normal`.
Lit lit_at(float3 world, float3 normal, uint view) {
    var output: Lit;
    output.clip = seen(view, world);
    output.normal = normal;
    output.reach = world - frame.eye[view].xyz;
    output.shadow = (in_shadow_map(world + normal * frame.params.y)).xyz;
    output.horizon = hazed(output.reach);
    output.wear = float4(0.0);
    return output;
}

Lit lit(Vertex v, uint draw, uint view) {
    return lit_at(v.position + draws[draw].xyz, v.normal.xyz, view);
}

// `v`, a vector of a tree's unit space scaled by `scale`, turned about the trunk as `tree` is.
float3 turned(float3 v, float3 scale, Tree tree) {
    let p = v * scale;
    let stood = float3(p.x * tree.place.w + p.z * tree.size.w, p.y, p.z * tree.place.w - p.x * tree.size.w);
    // Only a felled tree leans, so nearly every tree skips the turn.
    let along = dot(tree.lean.xyz, tree.lean.xyz);
    if (along == 0.0) {
        return stood;
    }
    return spun(float4(tree.lean.xyz, sqrt(max(0.0, 1.0 - along))), stood);
}

// Where a vertex of `tree`'s shape is, metres about the frame's origin.
float3 tree_at(float3 position, Tree tree) {
    return turned(position, tree.size.xyx, tree) + ((tree.place.xyz - frame.origin.xyz) - frame.origin_rest.xyz);
}

// Tone mapping as the browser's soft look has it (Khronos PBR Neutral): colours as painted up to
// 0.76, and the brightest rolled off toward white.
half3 tone(half3 c) {
    half3 exposed = c * half(frame.night.w);
    half least = min(exposed.r, min(exposed.g, exposed.b));
    half offset = least < 0.08h ? least - 6.25h * least * least : 0.04h;
    half3 colour = exposed - offset;
    half peak = max(colour.r, max(colour.g, colour.b));
    if (peak < 0.76h) {
        return colour;
    }
    half rolled = 1.0h - 0.0576h / (peak - 0.52h);
    colour *= rolled / peak;
    return lerp(colour, half3(rolled), 1.0h - 1.0h / (0.15h * (peak - rolled) + 1.0h));
}

// The share of the sun's light on the ground by how far a surface faces it, -1 to 1: the browser's
// `groundShare` (`TERRAIN_LEVELS` in `groundlight.ts`), straight lines through eight levels, low and flat
// in shade and steepest across the middle. Written as ramps added up, not a table: some mobile drivers
// get a table indexed by a variable wrong.
half ramp(half facing) {
    half x = (facing * 0.5h + 0.5h) * 8.0h;
    return (90.0h + 10.0h * saturate(x - 0.5h) + 15.0h * saturate(x - 1.5h) + 25.0h * saturate(x - 2.5h)
        + 40.0h * saturate(x - 3.5h) + 28.0h * saturate(x - 4.5h) + 27.0h * saturate(x - 5.5h)
        + 20.0h * saturate(x - 6.5h)) / 255.0h;
}

half4 shade(half3 albedo, float3 n, Lit input) {
    return shade_glowing(albedo, n, input, half3(0.0h));
}

// How far towards the shadow map's edge, as a share of the way from its middle, its shadow starts to
// give way: to light where there are no far shadows, and otherwise to them, across a wide band (the
// outer two fifths of it), so a tree's sharp shadow melts into the far shadows' soft one rather than swapping for it.
static const float NEAR_FADE_FROM = 0.85;
static const float NEAR_FADE_INTO_FAR = 0.6;
// How far towards the far shadows' edge they start to fade to light.
static const float FAR_FADE_FROM = 0.85;
// How much a far shadow's edge softens per metre between what casts it and what it falls on, and the
// least it is soft, metres of height: as the browser's (`sunshadow.wgsl.ts`).
static const float FAR_SPREAD = 0.015;
static const float FAR_SOFT = 0.4;

// One texel of the far shadows' light at the height `y` (metres about the frame's origin): 1 over the
// sun's line there, 0 well under it.
float far_light(int2 texel, float y) {
    let h = horizon_map.Load(int3(texel, 0)).xy;
    if (h.x == 0u) {
        return 1.0;
    }
    let soft = FAR_SOFT + float(h.y) * FAR_SPREAD;
    return smoothstep(-soft, 0.0, y - (frame.horizon.w + float(h.x) * 0.1));
}

// The far shadow on a surface at `at`, metres about the frame's origin, facing along `n`: blended
// between the four texels round it, and fading to light toward the map's edge.
half far_shadow(float3 at, float3 n) {
    float side = frame.horizon.z;
    uint width, height;
    horizon_map.GetDimensions(width, height);
    int2 size = int2(int(width), int(height));
    float3 p = at + n * (side / float(size.x)) * 1.5;
    float2 uv = (p.xz - frame.horizon.xy) / side + 0.5;
    float edge = max(abs(uv.x * 2.0 - 1.0), abs(uv.y * 2.0 - 1.0));
    if (edge >= 1.0) {
        return 1.0h;
    }
    float2 texels = uv * float2(size) - 0.5;
    float2 f = frac(texels);
    int2 base = int2(floor(texels));
    int2 last = size - 1;
    float a = far_light(clamp(base, int2(0), last), p.y);
    float b = far_light(clamp(base + int2(1, 0), int2(0), last), p.y);
    float c = far_light(clamp(base + int2(0, 1), int2(0), last), p.y);
    float d = far_light(clamp(base + int2(1, 1), int2(0), last), p.y);
    return half(lerp(lerp(lerp(a, b, f.x), lerp(c, d, f.x), f.y), 1.0, smoothstep(FAR_FADE_FROM, 1.0, edge)));
}

// The sun's light on a surface facing along `n`, 0 in shadow and 1 in the light: what the things on
// the ground leave of it, and of that what the clouds do.
half sunlit(float3 n, Lit input) {
    half lit = unshadowed(n, input);
    if (lit <= 0.0h || frame.clouds.w <= 0.0) {
        return lit;
    }
    return lit * cloud_shade(input.reach + frame.eye[0].xyz);
}

// What the shadow map leaves of the sun's light at `at`, its place in the map from -1 to 1 and its
// depth: the nine texels round it in four reads, each of which compares and blends four, weighted as a
// tent with no holes (Castaño's filter, the browser's `shadowFilter3`). One read alone leaves an edge a
// texel wide, which shows the map's squares up close.
half near_shadow(float3 at) {
    let uv = float2(at.x, -at.y) * 0.5 + 0.5;
    if ((plain() & SHARP_SHADOWS) != 0u) {
        return half(shadow_map.SampleCmpLevelZero(shadow_sampler, uv, at.z));
    }
    float2 size;
    shadow_map.GetDimensions(size.x, size.y);
    let inv = 1.0 / size;
    let texel = uv * size;
    let centre = floor(texel + 0.5);
    let st = texel + 0.5 - centre;
    let base = (centre - 0.5) * inv;
    let w0 = 3.0 - 2.0 * st;
    let w1 = 1.0 + 2.0 * st;
    let o0 = ((2.0 - st) / w0 - 1.0) * inv;
    let o1 = (st / w1 + 1.0) * inv;
    var sum = w0.x * w0.y * shadow_map.SampleCmpLevelZero(shadow_sampler, base + float2(o0.x, o0.y), at.z);
    sum += w1.x * w0.y * shadow_map.SampleCmpLevelZero(shadow_sampler, base + float2(o1.x, o0.y), at.z);
    sum += w0.x * w1.y * shadow_map.SampleCmpLevelZero(shadow_sampler, base + float2(o0.x, o1.y), at.z);
    sum += w1.x * w1.y * shadow_map.SampleCmpLevelZero(shadow_sampler, base + float2(o1.x, o1.y), at.z);
    return half(sum / 16.0);
}

// What the things on the ground leave of the sun's light on a surface facing along `n`: the shadow
// map near the eyes, crossfaded into the far shadows past it.
half unshadowed(float3 n, Lit input) {
    float edge = max(abs(input.shadow.x), abs(input.shadow.y));
    half near = 1.0h;
    if (edge < 1.0) {
        near = near_shadow(input.shadow);
    }
    if (frame.horizon.z == 0.0) {
        return lerp(near, 1.0h, half(smoothstep(NEAR_FADE_FROM, 1.0, edge)));
    }
    float past = smoothstep(NEAR_FADE_INTO_FAR, 1.0, edge);
    if (past == 0.0) {
        return near;
    }
    return lerp(near, far_shadow(input.reach + frame.eye[0].xyz, n), half(past));
}

// The light of the frame's lamps on a surface at `world`, metres about the frame's origin, facing
// along `n`: each falls off as the square of the share of its reach left, and is wrapped round, so it
// still reads on the far side (`pointLight` in the browser's `lights.wgsl.ts`).
half3 lamplight(float3 world, float3 n) {
    half3 sum = half3(0.0h);
    uint count = uint(frame.lamp_count.x);
    for (uint i = 0u; i < count; i++) {
        float4 at = frame.lamps[i * 3u];
        float3 to = at.xyz - world;
        float d = length(to);
        if (d < at.w) {
            float4 colour = frame.lamps[i * 3u + 1u];
            float4 spot = frame.lamps[i * 3u + 2u];
            float3 l = to / max(d, 1e-3);
            half fall = half(1.0 - d / at.w);
            half facing = half(max(dot(n, l) * 0.6 + 0.4, 0.0));
            half cone = half(smoothstep(colour.w, spot.w, dot(-l, spot.xyz)));
            sum += half3(colour.rgb) * (fall * fall * facing * cone);
        }
    }
    return sum;
}

// As `shade`, with `glow` the surface's own light added.
half4 shade_glowing(half3 albedo, float3 n, Lit input, half3 glow) {
    half3 facing = half3(n);
    half lit = ramp(dot(facing, half3(frame.towards.xyz))) * sunlit(n, input);
    half3 fill = lerp(half3(frame.ground_fill.rgb), half3(frame.sky_fill.rgb), facing.y * 0.5h + 0.5h);
    // The surface is found from the left eye's place in both eyes, 6 cm out in the right one's,
    // which is nothing to a lamp's reach.
    half3 lamps = lamplight(input.reach + frame.eye[0].xyz, n);
    half3 surface = albedo * (half3(frame.light.rgb) * lit + fill + lamps) + glow;
    return half4(tone(lerp(surface, half3(input.horizon.rgb), haze(input.reach, input.horizon))), 1.0h);
}

// Glass: the share of what is round it that it mirrors seen square on and seen along it; how much of
// the light on it the glass itself sends back, as its colour lit (little: it tints what is seen
// through it rather than covering it); how much its colour tints what it mirrors; how much of the
// light on them the ground and the far woods it mirrors send back, and how high those woods stand
// over the horizon on average, as the rise of a ray over its run; and its glint of the sun, how tight
// and how bright as a share of the sun's light here. The browser's (`GLASS_*` in
// `engine/src/materials/standard.wgsl.ts`), the glint π times its, as this light is the browser's
// over π.
static const half GLASS_FACE = 0.12h;
static const half GLASS_EDGE = 0.9h;
static const half GLASS_BODY = 0.3h;
static const half GLASS_TINT = 0.7h;
static const half GLASS_GROUND = 0.18h;
static const float GLASS_WOODS = 0.05;
static const half GLASS_WOODS_ALBEDO = 0.08h;
static const float GLINT_POWER = 900.0;
static const half GLINT_STRENGTH = 9.42h;

// What glass mirrors along the unit vector `ray`, linear (the browser's `glassMirror`): the sky and
// its clouds, over a far line of woods along the horizon, ragged as it goes round, and under it the
// ground, dark close by and paler toward the horizon in the haze. Woods and ground are lit as the
// world is, by the sun and the sky.
half3 glass_mirror(float3 ray) {
    let light = half3(frame.light.rgb) * half(max(frame.towards.y, 0.0)) + half3(frame.sky_fill.rgb);
    let haze = sky(normalize(float3(ray.x, 0.0, ray.z) + float3(1e-5, 0.0, 0.0)));
    let ground = lerp(light * GLASS_GROUND, haze, half(0.35 * smoothstep(-0.35, 0.0, ray.y)));
    let round = atan2(ray.z, ray.x);
    let woods = max(GLASS_WOODS + 0.03 * sin(round * 7.0) + 0.018 * sin(round * 19.0 + 1.3) + 0.01 * sin(round * 43.0 + 2.1), 0.004);
    if (ray.y < woods - 0.01) {
        return ground;
    }
    let far = lerp(ground, lerp(light * GLASS_WOODS_ALBEDO, haze, 0.5h), half(smoothstep(-0.004, 0.004, ray.y)));
    return lerp(far, clouded_sky(ray), half(smoothstep(woods - 0.004, woods + 0.004, ray.y)));
}

// Glass of colour `paint`, linear, facing `n` one way or the other, drawn as `seen` (toned) over what
// is behind it by `solid`: what it mirrors is laid over that, a tinted pane mirroring in its own
// colour, and the sun's glint over both, whole however clear the pane. A colour drawn toned can be no
// brighter than white, so the glint is as solid as it is bright. Toned, and how solid it is drawn.
half4 glazed(half3 seen, half solid, half3 paint, float3 n, Lit input) {
    let to_eye = -normalize(input.reach);
    let facing = dot(n, to_eye);
    let towards_eye = facing < 0.0 ? -n : n;
    let share = GLASS_FACE + (GLASS_EDGE - GLASS_FACE) * pow(1.0h - half(abs(facing)), 3.0h);
    let tint = lerp(half3(1.0h), paint / max(max(paint.r, max(paint.g, paint.b)), 1e-3h), GLASS_TINT);
    let spot = pow(max(dot(towards_eye, normalize(frame.towards.xyz + to_eye)), 0.0), GLINT_POWER);
    let glint = half(smoothstep(0.3, 0.7, spot)) * sunlit(towards_eye, input) * GLINT_STRENGTH;
    let mirrored = glass_mirror(reflect(-to_eye, towards_eye)) * tint + half3(frame.light.rgb) * glint;
    let toned = tone(lerp(mirrored, half3(input.horizon.rgb), haze(input.reach, input.horizon)));
    let covers = max(share, min(glint, 1.0h));
    let over = solid + covers - solid * covers;
    return half4((seen * solid * (1.0h - covers) + toned * covers) / max(over, 0.05h), over);
}

// What `frame.wind.w` leaves plain, as bits: the patterns on walls and roofs and the glass's mirror,
// the roads' looks, and the shadow map read once a pixel. The strokes of grass (4) and the trunks'
// bark (8) are `terrain.slang`'s and `tree.slang`'s to leave.
static const uint PLAIN_WALLS = 1u;
static const uint PLAIN_ROADS = 2u;
static const uint SHARP_SHADOWS = 16u;

uint plain() {
    return uint(frame.wind.w + 0.5);
}

// A number from 0 to 1 for each whole point (`marshHash` in the browser's engine).
float hash(int2 at) {
    var h = (uint(at.x) * 0x8da6b343u) ^ (uint(at.y) * 0xd8163841u);
    h = (h ^ (h >> 13u)) * 0x5bd1e995u;
    h ^= h >> 15u;
    return float(h >> 8u) / 16777216.0;
}

// Smooth noise from 0 to 1 over the plane, a lump about every unit.
half value(float2 p) {
    let cell = floor(p);
    let f = half2(p - cell);
    let s = f * f * (3.0h - 2.0h * f);
    let at = int2(cell);
    return lerp(lerp(half(hash(at)), half(hash(at + int2(1, 0))), s.x), lerp(half(hash(at + int2(0, 1))), half(hash(at + int2(1, 1))), s.x), s.y);
}
