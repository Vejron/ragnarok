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
    // The unit vector towards the sun.
    sun: vec4<f32>,
    // The sun's light, the sky's from above and the ground's from below, linear.
    sun_colour: vec4<f32>,
    sky_colour: vec4<f32>,
    ground_colour: vec4<f32>,
    // The sky at the horizon, which the haze fades to; w: how fast the haze thickens, 1/metres.
    horizon: vec4<f32>,
    // The sky overhead; w: the exposure.
    zenith: vec4<f32>,
    // x: 1 / a tile's side, metres; y: how far along its normal a surface looks up its shadow, metres.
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
}

fn lit(v: Vertex, draw: u32, view: u32) -> Lit {
    let world = v.position + draws[draw].xyz;
    var out: Lit;
    out.clip = frame.view_proj[view] * vec4(world, 1.0);
    out.normal = v.normal.xyz;
    out.reach = world - frame.eye[view].xyz;
    out.shadow = (frame.shadow * vec4(world + v.normal.xyz * frame.params.y, 1.0)).xyz;
    return out;
}

// Filmic tone mapping (Narkowicz's fit of ACES).
fn tone(c: vec3<f32>) -> vec3<f32> {
    let x = c * frame.zenith.w;
    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), vec3(0.0), vec3(1.0));
}

fn shade(albedo: vec3<f32>, n: vec3<f32>, in: Lit) -> vec4<f32> {
    let facing = max(dot(n, frame.sun.xyz), 0.0);
    // Past the edge of the shadow map the sun shines.
    let edge = max(abs(in.shadow.x), abs(in.shadow.y));
    let shadowed = textureSampleCompareLevel(shadow_map, shadow_sampler, vec2(in.shadow.x, -in.shadow.y) * 0.5 + 0.5, in.shadow.z);
    let sun = facing * mix(shadowed, 1.0, smoothstep(0.85, 1.0, edge));
    let fill = mix(frame.ground_colour.rgb, frame.sky_colour.rgb, n.y * 0.5 + 0.5);
    let surface = albedo * (frame.sun_colour.rgb * sun + fill);
    let haze = 1.0 - exp(-length(in.reach) * frame.horizon.w);
    return vec4(tone(mix(surface, frame.horizon.rgb, haze)), 1.0);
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

@fragment
fn sky_fs(in: Sky) -> @location(0) vec4<f32> {
    let ray = normalize(in.ray);
    let low = 1.0 - max(ray.y, 0.0);
    var colour = mix(frame.zenith.rgb, frame.horizon.rgb, low * low * low * low);
    let towards = max(dot(ray, frame.sun.xyz), 0.0);
    let glow = towards * towards;
    let glow8 = glow * glow * glow * glow;
    colour += frame.sun_colour.rgb * (0.03 * glow8 + 8.0 * smoothstep(0.99985, 0.99995, towards));
    return vec4(tone(colour), 1.0);
}
