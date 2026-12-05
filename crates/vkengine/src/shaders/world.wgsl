// The world as the headset draws it: the ground, the buildings and the sky, for both eyes in one pass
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
    // How bright the sun's disc is.
    disc: vec4<f32>,
    // The unit vector towards the sun, wherever it is; w: the x of its bearing over the ground, a unit
    // vector whose z is `params.w`.
    sun: vec4<f32>,
    // The unit vector towards the moon; w: how much of it shows.
    moon: vec4<f32>,
    // x: 1 / a tile's side, metres; y: how far along its normal a surface looks up its shadow, metres;
    // z: where along `day` this time of day is; w: the z of the sun's bearing.
    params: vec4<f32>,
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
}

fn lit(v: Vertex, draw: u32, view: u32) -> Lit {
    let world = v.position + draws[draw].xyz;
    var out: Lit;
    out.clip = frame.view_proj[view] * vec4(world, 1.0);
    out.normal = v.normal.xyz;
    out.reach = world - frame.eye[view].xyz;
    out.shadow = (frame.shadow * vec4(world + v.normal.xyz * frame.params.y, 1.0)).xyz;
    out.horizon = sky(vec3(normalize(out.reach.xz + vec2(1e-5, 0.0)), 0.0).xzy);
    return out;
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
    // Past the edge of the shadow map the light shines.
    let edge = max(abs(in.shadow.x), abs(in.shadow.y));
    let shadowed = textureSampleCompareLevel(shadow_map, shadow_sampler, vec2(in.shadow.x, -in.shadow.y) * 0.5 + 0.5, in.shadow.z);
    let lit = ramp(dot(n, frame.towards.xyz)) * mix(shadowed, 1.0, smoothstep(0.85, 1.0, edge));
    let fill = mix(frame.ground_fill.rgb, frame.sky_fill.rgb, n.y * 0.5 + 0.5);
    let surface = albedo * (frame.light.rgb * lit + fill);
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
