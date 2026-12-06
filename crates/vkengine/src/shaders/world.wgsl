// The world as the headset draws it: the ground and what is draped on it, the buildings, the water and the sky, for both eyes in one pass
// (multiview), and the sun's shadow map. Everything is lit the same way (`shade`): the sun through one
// shadow cascade, the sky's light from above and the ground's from below, and haze towards the horizon.
// The colour is tone mapped here, before the samples are resolved, so no pass comes after.

struct Frame {
    // Each eye's projection times view, from metres about the frame's origin to clip space with up at
    // +y and reversed depth.
    view_proj: array<mat4x4<f32>, 2>,
    // Each eye's ray through the screen: `sky_z + x * sky_x + y * sky_y` at (x, y) of -1..1.
    sky_x: array<vec4<f32>, 2>,
    sky_y: array<vec4<f32>, 2>,
    sky_z: array<vec4<f32>, 2>,
    // Each eye's place, metres about the frame's origin.
    eye: array<vec4<f32>, 2>,
    // From metres about the frame's origin into the shadow map: x and y -1..1, depth 0 nearest the sun.
    shadow: mat4x4<f32>,
    // The unit vector towards what lights the world: the sun by day, the moon by night.
    towards: vec4<f32>,
    // Its light, the sky's from above and the ground's from below, linear.
    light: vec4<f32>,
    sky_fill: vec4<f32>,
    ground_fill: vec4<f32>,
    // What the baked sky is multiplied by; w: how fast the haze thickens, 1/metres.
    tint: vec4<f32>,
    // The night's own glow, added to the sky; w: the exposure.
    night: vec4<f32>,
    // How bright the sun's disc is; w: how far the lamps behind the windows are on, 0 to 1.
    disc: vec4<f32>,
    // The unit vector towards the sun, wherever it is; w: the x of its bearing over the ground, a unit
    // vector whose z is `params.w`.
    sun: vec4<f32>,
    // The unit vector towards the moon; w: how much of it shows.
    moon: vec4<f32>,
    // x: 1 / a tile's side, metres; y: how far along its normal a surface looks up its shadow, metres;
    // z: where along `day` this time of day is; w: the z of the sun's bearing.
    params: vec4<f32>,
    // The frame's origin in the world, metres, as floats, and what they leave out of it; w: where
    // the waves are in their loop, seconds.
    origin: vec4<f32>,
    origin_rest: vec4<f32>,
}

// A tree (`Tree` in `engine.rs`).
struct Tree {
    // Where its foot is in the world, metres; w: the cosine of its turn about its trunk.
    place: vec4<f32>,
    // Its crown's radius and its height, metres; how much lighter or darker than its kind it is, -1 to
    // 1; the sine of its turn.
    size: vec4<f32>,
}

@group(0) @binding(0) var<uniform> frame: Frame;
// Each draw's place: xyz where its mesh's own origin is, metres about the frame's origin; w the layer
// of `ground` a tile's terrain reads.
@group(0) @binding(1) var<storage, read> draws: array<vec4<f32>>;
// Each tile's ground from above: its colour, and in alpha half its baked tone.
@group(0) @binding(2) var ground: texture_2d_array<f32>;
@group(0) @binding(3) var ground_sampler: sampler;
@group(0) @binding(4) var shadow_map: texture_depth_2d;
@group(0) @binding(5) var shadow_sampler: sampler_comparison;
// The sky at each step of the day, baked from the browser's atmosphere: across, the bearing from the
// sun's to opposite it; up, the square root of the height from the horizon to straight up; deep, the
// time of day.
@group(0) @binding(6) var day: texture_3d<f32>;
@group(0) @binding(7) var day_sampler: sampler;
// Every tree in the scene, and which of them this frame draws: a draw's instances are a stretch of
// `order`, each the place of a tree in `trees`.
@group(0) @binding(8) var<storage, read> trees: array<Tree>;
@group(0) @binding(9) var<storage, read> order: array<u32>;

// The baked sky's size, texels (`SKY_COLUMNS` and `SKY_ROWS` in `light/table.generated.rs`).
const SKY_SIZE = vec2<f32>(16.0, 16.0);
const PI = 3.14159265;

// The sky's colour along the unit vector `ray`, without the sun's and the moon's discs.
fn sky(ray: vec3<f32>) -> vec3<f32> {
    let level = max(length(ray.xz), 1e-5);
    let round = acos(clamp((ray.x * frame.sun.w + ray.z * frame.params.w) / level, -1.0, 1.0)) / PI;
    let up = sqrt(max(ray.y, 0.0));
    // From 0..1 to the middles of the first and the last texel.
    let at = (vec2(round, up) * (SKY_SIZE - 1.0) + 0.5) / SKY_SIZE;
    return textureSampleLevel(day, day_sampler, vec3(at, frame.params.z), 0.0).rgb * frame.tint.rgb + frame.night.rgb;
}

struct Vertex {
    // Metres from its mesh's origin.
    @location(0) position: vec3<f32>,
    @location(1) normal: vec4<f32>,
    // sRGB, as it is stored in a byte a channel.
    @location(2) colour: vec4<f32>,
}

struct Lit {
    @builtin(position) clip: vec4<f32>,
    @location(0) normal: vec3<f32>,
    // From the eye to the surface, metres.
    @location(1) reach: vec3<f32>,
    // Where the surface is in the shadow map.
    @location(2) shadow: vec3<f32>,
    // The terrain: xy across its tile, z its layer of `ground`. A building: its colour, linear.
    @location(3) paint: vec3<f32>,
    // The sky at the horizon behind the surface, which the haze fades to.
    @location(4) horizon: vec3<f32>,
    // A ribbon: xy where it is in the world, metres; z how far from its middle to its edge; w how
    // ragged its edge is worn. Glass: x how clear it is, y how bright its lamp. Nothing otherwise.
    @location(5) wear: vec4<f32>,
}

// A surface at `world`, metres about the frame's origin, facing along `normal`.
fn lit_at(world: vec3<f32>, normal: vec3<f32>, view: u32) -> Lit {
    var out: Lit;
    out.clip = frame.view_proj[view] * vec4(world, 1.0);
    out.normal = normal;
    out.reach = world - frame.eye[view].xyz;
    out.shadow = (frame.shadow * vec4(world + normal * frame.params.y, 1.0)).xyz;
    out.horizon = sky(vec3(normalize(out.reach.xz + vec2(1e-5, 0.0)), 0.0).xzy);
    out.wear = vec4(0.0);
    return out;
}

fn lit(v: Vertex, draw: u32, view: u32) -> Lit {
    return lit_at(v.position + draws[draw].xyz, v.normal.xyz, view);
}

// `v`, a vector of a tree's unit space scaled by `scale`, turned about the trunk as `tree` is.
fn turned(v: vec3<f32>, scale: vec3<f32>, tree: Tree) -> vec3<f32> {
    let p = v * scale;
    return vec3(p.x * tree.place.w + p.z * tree.size.w, p.y, p.z * tree.place.w - p.x * tree.size.w);
}

// Where a vertex of `tree`'s shape is, metres about the frame's origin.
fn tree_at(position: vec3<f32>, tree: Tree) -> vec3<f32> {
    return turned(position, tree.size.xyx, tree) + ((tree.place.xyz - frame.origin.xyz) - frame.origin_rest.xyz);
}

// Tone mapping as the browser's soft look has it (Khronos PBR Neutral): colours as painted up to
// 0.76, and the brightest rolled off toward white.
fn tone(c: vec3<f32>) -> vec3<f32> {
    let exposed = c * frame.night.w;
    let least = min(exposed.r, min(exposed.g, exposed.b));
    let offset = select(0.04, least - 6.25 * least * least, least < 0.08);
    var colour = exposed - offset;
    let peak = max(colour.r, max(colour.g, colour.b));
    if peak < 0.76 {
        return colour;
    }
    let rolled = 1.0 - 0.0576 / (peak - 0.52);
    colour *= rolled / peak;
    return mix(colour, vec3(rolled), 1.0 - 1.0 / (0.15 * (peak - rolled) + 1.0));
}

// The browser's toon ramp (`TERRAIN_STEPS` in `groundlight.ts`): eight steps of light over how far a
// surface faces it, -1 to 1, dark and coarse in shade and fine near the light. Written as steps
// added up, not a table: some mobile drivers get a table indexed by a variable wrong.
fn ramp(facing: f32) -> f32 {
    let at = facing * 0.5 + 0.5;
    return (90.0 + 10.0 * step(0.125, at) + 15.0 * step(0.25, at) + 25.0 * step(0.375, at) + 40.0 * step(0.5, at) + 28.0 * step(0.625, at) + 27.0 * step(0.75, at) + 20.0 * step(0.875, at)) / 255.0;
}

fn shade(albedo: vec3<f32>, n: vec3<f32>, in: Lit) -> vec4<f32> {
    return shade_glowing(albedo, n, in, vec3(0.0));
}

// As `shade`, with `glow` the surface's own light added.
fn shade_glowing(albedo: vec3<f32>, n: vec3<f32>, in: Lit, glow: vec3<f32>) -> vec4<f32> {
    // Past the edge of the shadow map the light shines.
    let edge = max(abs(in.shadow.x), abs(in.shadow.y));
    let shadowed = textureSampleCompareLevel(shadow_map, shadow_sampler, vec2(in.shadow.x, -in.shadow.y) * 0.5 + 0.5, in.shadow.z);
    let lit = ramp(dot(n, frame.towards.xyz)) * mix(shadowed, 1.0, smoothstep(0.85, 1.0, edge));
    let fill = mix(frame.ground_fill.rgb, frame.sky_fill.rgb, n.y * 0.5 + 0.5);
    let surface = albedo * (frame.light.rgb * lit + fill) + glow;
    let haze = 1.0 - exp(-length(in.reach) * frame.tint.w);
    return vec4(tone(mix(surface, in.horizon, haze)), 1.0);
}

@vertex
fn terrain_vs(v: Vertex, @builtin(instance_index) draw: u32, @builtin(view_index) view: u32) -> Lit {
    var out = lit(v, draw, view);
    out.paint = vec3(v.position.xz * frame.params.x, draws[draw].w);
    return out;
}

@fragment
fn terrain_fs(in: Lit) -> @location(0) vec4<f32> {
    let texel = textureSample(ground, ground_sampler, in.paint.xy, i32(in.paint.z + 0.5));
    return shade(texel.rgb * (texel.a * 2.0), normalize(in.normal), in);
}

@vertex
fn building_vs(v: Vertex, @builtin(instance_index) draw: u32, @builtin(view_index) view: u32) -> Lit {
    var out = lit(v, draw, view);
    out.paint = pow(v.colour.rgb, vec3(2.2));
    return out;
}

@fragment
fn building_fs(in: Lit) -> @location(0) vec4<f32> {
    return shade(in.paint, normalize(in.normal), in);
}

// How much nearer a ribbon is drawn for each step of its layer's place in the order (half its
// `Ribbon::offset`), as a share of its
// distance: the ground under it is simplified with distance, and would cut through it.
const RIBBON_BIAS = 0.0004;

@vertex
fn ribbon_vs(v: Vertex, @builtin(instance_index) draw: u32, @builtin(view_index) view: u32) -> Lit {
    var out = lit(v, draw, view);
    out.paint = pow(v.colour.rgb, vec3(2.2));
    // The normal's fourth byte: the layer's place in the order in its low five bits, and above them
    // how ragged its edge is worn.
    let packed = u32(v.normal.w * 127.0 + 0.5);
    let ragged = f32(packed >> 5u);
    // Depth is reversed, the near plane over the distance: more is nearer.
    out.clip.z *= 1.0 + f32(packed & 31u) * RIBBON_BIAS;
    let world = v.position.xz + draws[draw].xz + frame.origin.xz;
    // `RAGGED` in `engine.rs`, as steps added up.
    out.wear = vec4(world, v.colour.a, 0.1 * step(0.5, ragged) + 0.4 * step(1.5, ragged) + 0.5 * step(2.5, ragged));
    return out;
}

// A number from 0 to 1 for each whole point (`marshHash` in the browser's engine).
fn hash(at: vec2<i32>) -> f32 {
    var h = (u32(at.x) * 0x8da6b343u) ^ (u32(at.y) * 0xd8163841u);
    h = (h ^ (h >> 13u)) * 0x5bd1e995u;
    h ^= h >> 15u;
    return f32(h >> 8u) / 16777216.0;
}

// Smooth noise from 0 to 1 over the plane, a lump about every unit.
fn value(p: vec2<f32>) -> f32 {
    let cell = floor(p);
    let f = p - cell;
    let s = f * f * (3.0 - 2.0 * f);
    let at = vec2<i32>(cell);
    return mix(mix(hash(at), hash(at + vec2(1, 0)), s.x), mix(hash(at + vec2(0, 1)), hash(at + vec2(1, 1)), s.x), s.y);
}

// What a worn path's bare earth fades to at its edge, a share of its own colour (`WORN_VERGE`).
const WORN_VERGE = vec3<f32>(0.62, 0.8, 0.5);

// A ribbon: paved ones as they are; a worn path's edge is ragged, eaten into by clumps of what grows
// beside it, and fades to green before it ends (`wornLook` in the browser's engine, without its
// stones and damp patches).
@fragment
fn ribbon_fs(in: Lit) -> @location(0) vec4<f32> {
    var colour = in.paint;
    let ragged = in.wear.w;
    if ragged > 0.0 {
        let clumps = 0.65 * value(in.wear.xy * 1.1 + vec2(41.0, 7.0)) + 0.35 * value(in.wear.xy * 3.7 + vec2(3.0, 59.0));
        let lie = in.wear.z + (clumps - 0.5) * ragged;
        if lie >= 1.0 - 0.3 * ragged {
            discard;
        }
        colour = mix(colour, colour * WORN_VERGE, smoothstep(0.3, 0.75, lie) * ragged);
    }
    return shade(colour, normalize(in.normal), in);
}

// The lamps behind the windows after dark, linear (`LAMP_RGB`).
const LAMP = vec3<f32>(0.95, 0.5, 0.17);

@vertex
fn glass_vs(v: Vertex, @builtin(instance_index) draw: u32, @builtin(view_index) view: u32) -> Lit {
    var out = lit(v, draw, view);
    out.paint = pow(v.colour.rgb, vec3(2.2));
    out.wear = vec4(v.colour.a, v.normal.w * 127.0 / 100.0, 0.0, 0.0);
    return out;
}

// A window's glass: a tinted sheet, lit as any surface is, seen through by as much as it is clear.
// After dark the lamp behind it glows, and a lit pane is as solid as it is bright.
@fragment
fn glass_fs(in: Lit) -> @location(0) vec4<f32> {
    let lamp = in.wear.y * frame.disc.w;
    let lit = shade_glowing(in.paint, normalize(in.normal), in, LAMP * lamp);
    return vec4(lit.rgb, max(in.wear.x, min(lamp * 0.95, 1.0)));
}

// A tree: its kind's shape stood at its place, a little lighter or darker than the next.
@vertex
fn tree_vs(v: Vertex, @builtin(instance_index) index: u32, @builtin(view_index) view: u32) -> Lit {
    let tree = trees[order[index]];
    // A normal goes by the inverse of the scale, so a squat crown's still faces out of it.
    var out = lit_at(tree_at(v.position, tree), normalize(turned(v.normal.xyz, 1.0 / tree.size.xyx, tree)), view);
    out.paint = pow(v.colour.rgb, vec3(2.2)) * (1.0 + 0.18 * tree.size.z);
    return out;
}

@vertex
fn tree_shadow_vs(v: Vertex, @builtin(instance_index) index: u32) -> @builtin(position) vec4<f32> {
    return frame.shadow * vec4(tree_at(v.position, trees[order[index]]), 1.0);
}

struct Wet {
    @builtin(position) clip: vec4<f32>,
    // From the eye to the surface, metres.
    @location(0) reach: vec3<f32>,
    // How deep the water is, metres, up to `WATER_DEPTH`.
    @location(1) depth: f32,
    // Where the surface is in the world, metres.
    @location(2) world: vec2<f32>,
}

// The slope a swell gives the surface at `p`, metres in the world: `heading` is where it runs,
// radians from +x toward +z, `length` its wavelength and `height` its height, metres; it passes
// `cycles` times in the waves' loop of 64 s (`SWELLS` in `shared::waves`).
fn swell(p: vec2<f32>, heading: f32, length: f32, height: f32, cycles: f32, phase: f32) -> vec2<f32> {
    let d = vec2(cos(heading), sin(heading));
    let k = 2.0 * PI / length;
    return -height * k * sin(k * dot(d, p) - 2.0 * PI * cycles / 64.0 * frame.origin.w + phase) * d;
}

// The depth of water a vertex's alpha counts to, metres (`WATER_DEPTH` in `engine.rs`).
const WATER_DEPTH = 2.0;
// What the water's own body scatters back of the light on it, linear.
const WATER_BODY = vec3<f32>(0.035, 0.11, 0.17);

@vertex
fn water_vs(v: Vertex, @builtin(instance_index) draw: u32, @builtin(view_index) view: u32) -> Wet {
    let world = v.position + draws[draw].xyz;
    var out: Wet;
    out.clip = frame.view_proj[view] * vec4(world, 1.0);
    out.reach = world - frame.eye[view].xyz;
    out.depth = v.colour.a * WATER_DEPTH;
    out.world = world.xz + frame.origin.xz;
    return out;
}

// Water: a mirror of the baked sky, flat as it is drawn but tilted here by the waves over it, so the
// mirror ripples and the sun glints off it. The sky is read here and not at the vertices, which on
// deep water are a whole lake apart.
@fragment
fn water_fs(in: Wet) -> @location(0) vec4<f32> {
    let distance = length(in.reach);
    let ray = in.reach / max(distance, 1e-3);
    // The swells the boats ride, the long ones as low as a lake's short reach leaves them, and three
    // ripples of chop over them that fade before they are finer than a pixel. All flatten in the shallows.
    let deep = smoothstep(0.3, 2.5, in.depth);
    let fine = 1.0 - smoothstep(25.0, 110.0, distance);
    let p = in.world;
    let slope = deep * (0.3 * (swell(p, 0.3, 70.0, 1.1, 8.0, 0.0) + swell(p, -0.2, 45.0, 0.75, 10.0, 1.7)) + swell(p, 0.7, 20.0, 0.16, 17.0, 4.1) + swell(p, -0.9, 10.0, 0.07, 24.0, 2.6) + swell(p, 1.6, 6.0, 0.035, 31.0, 0.9))
        + (0.3 + 0.7 * deep) * fine * (swell(p, 2.4, 2.3, 0.02, 53.0, 0.4) + swell(p, -1.9, 1.3, 0.011, 71.0, 3.3) + swell(p, 0.5, 0.7, 0.006, 97.0, 5.1));
    let n = normalize(vec3(-slope.x, 1.0, -slope.y));
    let facing = abs(dot(n, ray));
    let bounced = reflect(ray, n);
    let mirrored = sky(normalize(vec3(bounced.x, abs(bounced.y) + 0.02, bounced.z)));
    // How much of the sky the surface mirrors at this angle (Schlick, for water's 2 % head on).
    let mirror = 0.02 + 0.98 * pow(1.0 - facing, 5.0);
    // The sun off the waves: sparks where a wave throws it straight at the eye, in a wider sheen.
    let sunward = max(dot(reflect(-frame.sun.xyz, n), -ray), 0.0);
    let spark = smoothstep(0.35, 0.6, pow(sunward, 700.0));
    let glint = frame.light.rgb * step(0.0, frame.sun.y) * (spark * 0.8 + pow(sunward, 60.0) * 0.15);
    let body = WATER_BODY * (frame.light.rgb * ramp(frame.towards.y) + frame.sky_fill.rgb);
    // Far off the mirrored sky is the sky at the horizon, which is what the haze fades to.
    let haze = 1.0 - exp(-distance * frame.tint.w);
    let surface = mix(body, mirrored, max(mirror, haze)) + glint * (1.0 - haze);
    // Shallow water is seen through to its bed, and its edge thins out to nothing.
    let through = mix(0.45, 0.94, smoothstep(0.0, 1.5, in.depth));
    let alpha = min(mix(through, 1.0, mirror) + spark * 0.4, 1.0) * smoothstep(0.0, 0.08, in.depth);
    return vec4(tone(surface), alpha);
}

// The shadow map: every caster seen from the sun, depth only.
@vertex
fn shadow_vs(v: Vertex, @builtin(instance_index) draw: u32) -> @builtin(position) vec4<f32> {
    return frame.shadow * vec4(v.position + draws[draw].xyz, 1.0);
}

struct Sky {
    @builtin(position) clip: vec4<f32>,
    @location(0) ray: vec3<f32>,
}

// One triangle over the whole screen at the far end of depth, drawn last where nothing else was.
@vertex
fn sky_vs(@builtin(vertex_index) vertex: u32, @builtin(view_index) view: u32) -> Sky {
    let at = vec2(f32((vertex << 1u) & 2u), f32(vertex & 2u)) * 2.0 - 1.0;
    var out: Sky;
    out.clip = vec4(at, 1e-6, 1.0);
    out.ray = frame.sky_z[view].xyz + at.x * frame.sky_x[view].xyz + at.y * frame.sky_y[view].xyz;
    return out;
}

// The sun's and the moon's angular radii, radians, as the browser draws them: about twice and five
// times the real ones, so they read on screen.
const SUN_RADIUS = 0.0095;
const MOON_RADIUS = 0.022;

@fragment
fn sky_fs(in: Sky) -> @location(0) vec4<f32> {
    let ray = normalize(in.ray);
    var colour = sky(ray);
    // The sun's disc, darker at its limb, and the glare close round it.
    let to_sun = dot(ray, frame.sun.xyz);
    if to_sun > 0.0 {
        let off = length(cross(ray, frame.sun.xyz)) / SUN_RADIUS;
        let limb = 1.0 - 0.45 * (1.0 - sqrt(max(1.0 - off * off, 0.0)));
        let glare = pow(to_sun, 3000.0) * 0.8 + pow(to_sun, 220.0) * 0.06;
        colour += frame.disc.rgb * ((1.0 - smoothstep(0.85, 1.0, off)) * limb + glare / 24.0);
    }
    // The moon, a plain disc.
    if dot(ray, frame.moon.xyz) > 0.0 {
        let off = length(cross(ray, frame.moon.xyz)) / MOON_RADIUS;
        colour += vec3(0.92, 0.94, 1.0) * (frame.moon.w * (1.0 - smoothstep(0.9, 1.0, off)));
    }
    return vec4(tone(colour), 1.0);
}
