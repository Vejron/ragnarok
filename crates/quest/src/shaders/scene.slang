// The spike's test scene: a field of boxes on a ground of slabs, drawn for both eyes in one pass
// (multiview). Every box is made in the vertex shader from its index, so the draw needs no buffers but
// the frame's. Every eighth box slides to and fro, so that Space Warp has motion to carry on.
// `scripts/gen-slang.sh` compiles each entry point to `<entry>.generated.spv`; clip space has +y up,
// and the compiler turns it over for Vulkan.

struct Frame {
    // Each eye's projection times view, from the stage space to clip space with up at +y and reversed
    // depth: four columns an eye, the left's first (`seen`).
    float4 view_proj[8];
    // Each eye's position in the stage space, metres; w is unused.
    float4 eye[2];
    // x: the boxes along a side of the field; y: metres between them; z: the fragment loop's turns
    // (made-up work, to find the fill budget); w: seconds since the start, as this frame is shown.
    float4 grid;
    // x: seconds since the start as the last frame was shown, for the motion vectors; y: how far the
    // sliding boxes slide either way, metres; zw unused.
    float4 motion;
}

[[vk::binding(0, 0)]] ConstantBuffer<Frame> frame;

// Where `world`, metres in the stage space, falls in the clip space of the eye `view`.
float4 seen(uint view, float3 world) {
    let c = view * 4u;
    return frame.view_proj[c] * world.x + frame.view_proj[c + 1u] * world.y + frame.view_proj[c + 2u] * world.z + frame.view_proj[c + 3u];
}

// Ground slabs along a side, and how wide each is, metres: 400 m across in all.
static const uint GROUND = 50u;
static const float TILE = 8.0;

// A cheap hash of an integer to 0..1, for each box's height, colour and sliding.
float hash(uint n) {
    var x = n * 747796405u + 2891336453u;
    x = ((x >> ((x >> 28u) + 4u)) ^ x) * 277803737u;
    return float((x >> 22u) ^ x) / 4294967295.0;
}

// The unit vector along axis 0, 1 or 2.
float3 unit(uint axis) {
    return float3(float(axis == 0u), float(axis == 1u), float(axis == 2u));
}

struct Corner {
    // The corner of a unit box about its middle.
    float3 at;
    // The outward normal of the face it belongs to.
    float3 normal;
}

// One of the 36 corners of a unit box's 12 triangles, two to a face, worked out with no tables (a
// table indexed by another drew nothing on the Adreno 740): face f is on axis f / 2, on the + side
// when f is even, and its quad's corners go 0, 1, 2, 0, 2, 3 counter-clockwise seen from outside.
Corner corner(uint vertex) {
    let f = vertex / 6u;
    let k = vertex % 6u;
    let q = select(k < 3u, k, select(k == 3u, 0u, k - 2u));
    var u = float(q == 1u || q == 2u);
    var v = float(q >= 2u);
    let outward = select(f % 2u == 0u, 1.0, -1.0);
    if (outward < 0.0) {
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
    float3 centre;
    float3 size;
    float3 colour;
}

// Where instance `instance` stands at `time` seconds, how big it is and its colour: the boxes first,
// then the ground's slabs.
Placed place(uint instance, float time) {
    let side = uint(frame.grid.x);
    var p: Placed;
    if (instance >= side * side) {
        // The ground: GROUND × GROUND slabs of TILE metres, chequered, in pieces as the terrain will be.
        let tile = instance - side * side;
        let at = (float2(float(tile % GROUND), float(tile / GROUND)) - float(GROUND) * 0.5 + 0.5) * TILE;
        p.centre = float3(at.x, -0.05, at.y);
        p.size = float3(TILE, 0.1, TILE);
        p.colour = select((tile + tile / GROUND) % 2u == 0u, float3(0.2, 0.25, 0.13), float3(0.18, 0.22, 0.12));
        return p;
    }
    let middle = float(side) * 0.5;
    var at = float2(float(instance % side) - middle + 0.5, float(instance / side) - middle + 0.5) * frame.grid.y;
    let height = 0.5 + 3.5 * hash(instance);
    // No box stands within 2 m of the middle, where the player starts.
    let keep = select(length(at) < 2.0, 0.0, 1.0);
    if (instance % 8u == 0u) {
        at.x += frame.motion.y * sin(time * 1.3 + 6.2831853 * hash(instance + 3u));
    }
    p.centre = float3(at.x, height * 0.5, at.y);
    p.size = float3(0.8, height, 0.8) * keep;
    p.colour = float3(0.35 + 0.4 * hash(instance + 7u), 0.3 + 0.3 * hash(instance + 13u), 0.25 + 0.2 * hash(instance + 29u));
    return p;
}

struct Varyings {
    float4 clip : SV_Position;
    [[vk::location(0)]] float3 normal;
    [[vk::location(1)]] float3 colour;
    [[vk::location(2)]] float distance;
}

[shader("vertex")]
Varyings boxes(uint vertex : SV_VulkanVertexID, uint instance : SV_VulkanInstanceID, uint view : SV_ViewID) {
    let c = corner(vertex);
    let p = place(instance, frame.grid.w);
    let world = p.centre + c.at * p.size;
    var output: Varyings;
    output.clip = seen(view, world);
    output.normal = c.normal;
    output.colour = p.colour;
    output.distance = length(world - frame.eye[view].xyz);
    return output;
}

[shader("fragment")]
float4 shade(Varyings input) : SV_Target {
    let sun = normalize(float3(0.4, 0.8, 0.3));
    var light = 0.25 + 0.75 * max(dot(input.normal, sun), 0.0);
    // Made-up arithmetic that settles to nothing, so the fill cost can be raised step by step.
    var extra = 0.0;
    let turns = uint(frame.grid.z);
    for (var i = 0u; i < turns; i++) {
        extra += sin(input.distance * 0.001 + float(i)) * 1e-6;
    }
    light += extra;
    let fog = 1.0 - exp(-input.distance * 0.008);
    let sky = float3(0.55, 0.68, 0.85);
    return float4(lerp(input.colour * light, sky, fog), 1.0);
}

struct Moving {
    float4 clip : SV_Position;
    [[vk::location(0)]] float4 now;
    [[vk::location(1)]] float4 before;
}

// Space Warp's pass: each surface where it is now and where it was a frame ago, both seen with this
// frame's eyes. The compositor makes up for the head's own movement; the vectors carry only what moved
// in the world.
[shader("vertex")]
Moving boxes_moving(uint vertex : SV_VulkanVertexID, uint instance : SV_VulkanInstanceID, uint view : SV_ViewID) {
    let c = corner(vertex);
    let now = place(instance, frame.grid.w);
    let before = place(instance, frame.motion.x);
    var output: Moving;
    output.now = seen(view, now.centre + c.at * now.size);
    output.before = seen(view, before.centre + c.at * before.size);
    output.clip = output.now;
    return output;
}

// The motion vector: how far the surface moved across the screen since the last frame, in normalised
// device coordinates, depth included.
[shader("fragment")]
float4 motion(Moving input) : SV_Target {
    return float4(input.now.xyz / input.now.w - input.before.xyz / input.before.w, 0.0);
}
