// The spike's test scene: a field of boxes on a ground of slabs, drawn for both eyes in one pass
// (multiview). Every box is made in the vertex shader from its index, so the draw needs no buffers but
// the frame's. Every eighth box slides to and fro, so that Space Warp has motion to carry on.

struct Frame {
    // Each eye's projection times view, from the stage space to clip space with up at +y and reversed depth.
    view_proj: array<mat4x4<f32>, 2>,
    // Each eye's position in the stage space, metres; w is unused.
    eye: array<vec4<f32>, 2>,
    // x: the boxes along a side of the field; y: metres between them; z: the fragment loop's turns
    // (made-up work, to find the fill budget); w: seconds since the start, as this frame is shown.
    grid: vec4<f32>,
    // x: seconds since the start as the last frame was shown, for the motion vectors; y: how far the
    // sliding boxes slide either way, metres; zw unused.
    motion: vec4<f32>,
}

@group(0) @binding(0) var<uniform> frame: Frame;

// Ground slabs along a side, and how wide each is, metres: 400 m across in all.
const GROUND: u32 = 50u;
const TILE: f32 = 8.0;

// A cheap hash of an integer to 0..1, for each box's height, colour and sliding.
fn hash(n: u32) -> f32 {
    var x = n * 747796405u + 2891336453u;
    x = ((x >> ((x >> 28u) + 4u)) ^ x) * 277803737u;
    return f32((x >> 22u) ^ x) / 4294967295.0;
}

// The unit vector along axis 0, 1 or 2.
fn unit(axis: u32) -> vec3<f32> {
    return vec3(f32(axis == 0u), f32(axis == 1u), f32(axis == 2u));
}

struct Corner {
    // The corner of a unit box about its middle.
    at: vec3<f32>,
    // The outward normal of the face it belongs to.
    normal: vec3<f32>,
}

// One of the 36 corners of a unit box's 12 triangles, two to a face, worked out with no tables (a
// table indexed by another drew nothing on the Adreno 740): face f is on axis f / 2, on the + side
// when f is even, and its quad's corners go 0, 1, 2, 0, 2, 3 counter-clockwise seen from outside.
fn corner(vertex: u32) -> Corner {
    let f = vertex / 6u;
    let k = vertex % 6u;
    let q = select(select(k - 2u, 0u, k == 3u), k, k < 3u);
    var u = f32(q == 1u || q == 2u);
    var v = f32(q >= 2u);
    let outward = select(-1.0, 1.0, f % 2u == 0u);
    if outward < 0.0 {
        let w = u;
        u = v;
        v = w;
    }
    let axis = f / 2u;
    var c: Corner;
    c.normal = outward * unit(axis);
    c.at = c.normal * 0.5 + (u - 0.5) * unit((axis + 1u) % 3u) + (v - 0.5) * unit((axis + 2u) % 3u);
    return c;
}

struct Placed {
    centre: vec3<f32>,
    size: vec3<f32>,
    colour: vec3<f32>,
}

// Where instance `instance` stands at `time` seconds, how big it is and its colour: the boxes first,
// then the ground's slabs.
fn place(instance: u32, time: f32) -> Placed {
    let side = u32(frame.grid.x);
    var p: Placed;
    if instance >= side * side {
        // The ground: GROUND × GROUND slabs of TILE metres, chequered, in pieces as the terrain will be.
        let tile = instance - side * side;
        let at = (vec2(f32(tile % GROUND), f32(tile / GROUND)) - f32(GROUND) * 0.5 + 0.5) * TILE;
        p.centre = vec3(at.x, -0.05, at.y);
        p.size = vec3(TILE, 0.1, TILE);
        p.colour = select(vec3(0.18, 0.22, 0.12), vec3(0.2, 0.25, 0.13), (tile + tile / GROUND) % 2u == 0u);
        return p;
    }
    let half = f32(side) * 0.5;
    var at = vec2(f32(instance % side) - half + 0.5, f32(instance / side) - half + 0.5) * frame.grid.y;
    let height = 0.5 + 3.5 * hash(instance);
    // No box stands within 2 m of the middle, where the player starts.
    let keep = select(1.0, 0.0, length(at) < 2.0);
    if instance % 8u == 0u {
        at.x += frame.motion.y * sin(time * 1.3 + 6.2831853 * hash(instance + 3u));
    }
    p.centre = vec3(at.x, height * 0.5, at.y);
    p.size = vec3(0.8, height, 0.8) * keep;
    p.colour = vec3(0.35 + 0.4 * hash(instance + 7u), 0.3 + 0.3 * hash(instance + 13u), 0.25 + 0.2 * hash(instance + 29u));
    return p;
}

struct Varyings {
    @builtin(position) clip: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) colour: vec3<f32>,
    @location(2) distance: f32,
}

@vertex
fn boxes(@builtin(vertex_index) vertex: u32, @builtin(instance_index) instance: u32, @builtin(view_index) view: u32) -> Varyings {
    let c = corner(vertex);
    let p = place(instance, frame.grid.w);
    let world = p.centre + c.at * p.size;
    var out: Varyings;
    out.clip = frame.view_proj[view] * vec4(world, 1.0);
    out.normal = c.normal;
    out.colour = p.colour;
    out.distance = length(world - frame.eye[view].xyz);
    return out;
}

@fragment
fn shade(in: Varyings) -> @location(0) vec4<f32> {
    let sun = normalize(vec3(0.4, 0.8, 0.3));
    var light = 0.25 + 0.75 * max(dot(in.normal, sun), 0.0);
    // Made-up arithmetic that settles to nothing, so the fill cost can be raised step by step.
    var extra = 0.0;
    let turns = u32(frame.grid.z);
    for (var i = 0u; i < turns; i++) {
        extra += sin(in.distance * 0.001 + f32(i)) * 1e-6;
    }
    light += extra;
    let fog = 1.0 - exp(-in.distance * 0.008);
    let sky = vec3(0.55, 0.68, 0.85);
    return vec4(mix(in.colour * light, sky, fog), 1.0);
}

struct Moving {
    @builtin(position) clip: vec4<f32>,
    @location(0) now: vec4<f32>,
    @location(1) before: vec4<f32>,
}

// Space Warp's pass: each surface where it is now and where it was a frame ago, both seen with this
// frame's eyes. The compositor makes up for the head's own movement; the vectors carry only what moved
// in the world.
@vertex
fn boxes_moving(@builtin(vertex_index) vertex: u32, @builtin(instance_index) instance: u32, @builtin(view_index) view: u32) -> Moving {
    let c = corner(vertex);
    let now = place(instance, frame.grid.w);
    let before = place(instance, frame.motion.x);
    var out: Moving;
    out.now = frame.view_proj[view] * vec4(now.centre + c.at * now.size, 1.0);
    out.before = frame.view_proj[view] * vec4(before.centre + c.at * before.size, 1.0);
    out.clip = out.now;
    return out;
}

// The motion vector: how far the surface moved across the screen since the last frame, in normalised
// device coordinates, depth included.
@fragment
fn motion(in: Moving) -> @location(0) vec4<f32> {
    return vec4(in.now.xyz / in.now.w - in.before.xyz / in.before.w, 0.0);
}
