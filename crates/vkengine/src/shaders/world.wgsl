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
    // Where the particles' places are measured from, metres about the frame's origin; w: their
    // clock, seconds.
    puffs: vec4<f32>,
    // The wind, m/s; w: what is left plain, to measure what it costs, as the sum of 1 for the patterns
    // on walls and roofs and the glass's mirror, 2 for the roads' asphalt and worn paths, and 4 for the
    // strokes of grass.
    wind: vec4<f32>,
    // The head's right, up and forward in the world, unit vectors: between the two eyes' own.
    head: array<vec4<f32>, 3>,
    // What is laid over the view (`Overlay` in `engine.rs`), each 0 to 1: the red at the rim, one's
    // own blood, the dark of the dead, a ghost's veil.
    overlay: vec4<f32>,
    // x: the mark of a shot that landed, 0 to 1; y: 1 if it killed; z: how far the ghost's veil is
    // turned red; w: the digit shown low in the view, or less than 0 for none.
    overlay_marks: vec4<f32>,
    // xy: where the mark of a shot that landed is, as the tangents of the angles right of and above
    // where the head faces: where the gun that fired it points.
    marks_at: vec4<f32>,
    // Six arcs towards where harm came from, two a row: the angle clockwise from straight ahead,
    // radians, and how strongly it shows.
    arcs: array<vec4<f32>, 3>,
    // The map's tiles (`MapWindow` in `engine.rs`): where they are measured from in the world,
    // metres x and z, a tile's side, metres, and a bit for each layer of `map_tiles` that holds its
    // tile; and the column and row of the middle one of the nine.
    map: vec4<f32>,
    map_tiles: vec4<f32>,
    // The far shadows (`horizon` in `engine.rs`): where the middle of `horizon_map` is, metres x and z
    // about the frame's origin, its side, metres, nought before there is one, and the height its red
    // channel counts up from, metres about the frame's origin.
    horizon: vec4<f32>,
    // The colour of the water's murk round eyes under its surface, linear, lit as the water's body is;
    // w: 1 when they are under it, when the sky is all murk and so is everything the haze fades.
    murk: vec4<f32>,
    // The lamps that light this frame (`lamps.rs`), three records each: where it is, metres about
    // the frame's origin, and how far it reaches, metres; its light, linear, and the cosine of its
    // beam's outer half-angle (-2 for one that shines every way); the way its beam points and the
    // cosine of its inner half-angle.
    lamps: array<vec4<f32>, 24>,
    // x: how many of `lamps` there are.
    lamp_count: vec4<f32>,
    // The clouds (`clouds.rs`): how much of the sky they cover, 0 to 1, nought when none are drawn;
    // how far the wind has carried them along x and z, metres; and how much of the sun's light their
    // shadow takes.
    clouds: vec4<f32>,
    // The sunlight on a white cloud, linear; w: the clouds' clock, seconds.
    cloud_light: vec4<f32>,
    // Where the high cirrus stands, metres along and across the wind aloft, and which way that wind
    // blows on average, a unit vector along x and z.
    cirrus: vec4<f32>,
    // x: the first row of the clouds' panorama that this frame draws.
    cloud_work: vec4<f32>,
    // x: 1 when this frame drew what a scope sees into `scope_picture`, 0 when that is stale.
    scope: vec4<f32>,
}

// A tree (`Tree` in `engine.rs`).
struct Tree {
    // Where its foot is in the world, metres; w: the cosine of its turn about its trunk.
    place: vec4<f32>,
    // Its crown's radius and its height, metres; what its shape's colours are multiplied by, linear; the
    // sine of its turn.
    size: vec4<f32>,
    // How it is leant over about its foot: xyz of a unit quaternion whose w is positive, nought for
    // one that stands (`Tree::leant`); w the colour its shape's colours are multiplied by, sRGB
    // 0xrrggbb as a whole number: white for a tree, a rock's stone.
    lean: vec4<f32>,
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

// Something that moves and turns, a soldier or a vehicle: where its shape's origin is, metres about
// the frame's origin, and how it is turned, a unit quaternion. A body's `place.w` is how much of its
// colour it gives off as light of its own; a figure's part's is its pose's first joint.
struct Body {
    place: vec4<f32>,
    turn: vec4<f32>,
    // A body's finish (`Finish::row`): the colour its paint is drawn in, linear, its red under
    // nought to leave it as modelled; and how glossy its paint is, under nought for a body with no
    // rim light.
    finish: vec4<f32>,
    // Its scars: the first of them in `scars`, how many, and how grimy it is all over, 0 to 1; and
    // how much of what is behind it is seen through it (`Finish::clear`).
    scarred: vec4<f32>,
}
// The bodies this frame draws: a draw's instances are a stretch of them.
@group(0) @binding(10) var<storage, read> bodies: array<Body>;

// A joint of a figure's pose: the three rows of the matrix that takes a vertex bound to it from where
// it was bound to where the pose has it, metres about the figure's origin.
struct Joint {
    x: vec4<f32>,
    y: vec4<f32>,
    z: vec4<f32>,
}
// The poses of the figures this frame draws, one after the other. A figure's row of `bodies` has in
// its place's w where its own starts.
@group(0) @binding(11) var<storage, read> joints: array<Joint>;

// A particle (`Record` in `particles.rs`, which says what each row holds), written once when it is
// born: where it is now is worked out from its age.
struct Particle {
    place: vec4<f32>,
    motion: vec4<f32>,
    size: vec4<f32>,
    born: vec4<f32>,
    dies: vec4<f32>,
    turn: vec4<f32>,
    kind: vec4<f32>,
    rest: vec4<f32>,
}
// Every particle, and which of them this frame draws, the furthest first.
@group(0) @binding(12) var<storage, read> particles: array<Particle>;
@group(0) @binding(13) var<storage, read> drawn: array<u32>;

// A mark on a body (`Scar` in `engine.rs`), in its shape's frame: where it is and how far it reaches;
// the way the round went and a number of its own; its `SCAR_*` style, its age, seconds, and how deep
// its dent is.
struct Scar {
    at: vec4<f32>,
    way: vec4<f32>,
    look: vec4<f32>,
}
@group(0) @binding(14) var<storage, read> scars: array<Scar>;

// A line of a panel the player reads (`Mark` in `hud.rs`): its middle about the frame's origin and
// half its length; the unit vector along it and its radius; the unit vector across it in the panel's
// plane and its breadth; its colour, linear, and how much it hides; how wide a band of its edge
// alone is drawn, 0 for all of it, and in w what it shows: 0 its colour, 1 a letter, 2 an icon, 3 the
// map; and what that carries: a letter's or an icon's cell of the atlas (left, top, right, bottom), or
// the map's point at its middle, metres x and z, and the way one metre to its right goes in the world.
struct Mark {
    centre: vec4<f32>,
    along: vec4<f32>,
    across: vec4<f32>,
    colour: vec4<f32>,
    shape: vec4<f32>,
    fill: vec4<f32>,
}
@group(0) @binding(15) var<storage, read> marks: array<Mark>;
// The HUD's atlas (`hud.rs`): a letter's distance from its edge in alpha, 0.5 on it; an icon's
// colour times its alpha. And the nine tiles of the world's map round the player, read with
// `ground_sampler`.
@group(0) @binding(16) var atlas: texture_2d<f32>;
@group(0) @binding(17) var map_tiles: texture_2d_array<f32>;
// The far shadows (`horizon.rs`): per texel, the height a point must stand at to see the sun, tenths
// of a metre over `frame.horizon.w` and nought where nothing hides it, and how far off what hides it
// stands, metres.
@group(0) @binding(18) var horizon_map: texture_2d<u32>;
// The cloud field, the clouds as they are this moment over one tile, repeating (`cloud_shape_cs`): red
// the signed distance to the edge of the smoothed cover, metres, positive inside, which the domes
// rise over; green the same for the cover in all its detail, the outline; blue and alpha the unit way
// into the smoothed cloud along x and z.
@group(0) @binding(19) var cloud_field: texture_2d<f32>;
@group(0) @binding(20) var cloud_sampler: sampler;
// The clouds all round the sky (`cloud_view_cs`), the upper half of it folded into a square
// (`panorama_uv`): their colour times how much of the sky behind they hide, and that share. Read
// with `day_sampler`.
@group(0) @binding(21) var panorama: texture_2d<f32>;
// A mark a tyre or a track left on the ground (`Record` in `ruts.rs`): its four corners, metres about
// the frame's origin, with its colour, linear, in the first three's w and how much it hides in the
// last's.
struct Rut {
    a: vec4<f32>,
    b: vec4<f32>,
    c: vec4<f32>,
    d: vec4<f32>,
}
@group(0) @binding(22) var<storage, read> ruts: array<Rut>;
// The light behind a round in the air (`Record` in `streaks.rs`).
struct Streak {
    // Where the round is, metres about the frame's origin; w: how wide the core is there up close,
    // metres.
    head: vec4<f32>,
    // Where its light ends; w: the least the core is drawn wide, pixels.
    tail: vec4<f32>,
    // Its light at the round, linear, as bright as its glow; w: the most the core is drawn wide
    // however far off, metres.
    hot: vec4<f32>,
    // Its light at the tail; w: how much of its light is left, 0 to 1.
    cool: vec4<f32>,
}
@group(0) @binding(23) var<storage, read> streaks: array<Streak>;
// The pictures the people are painted from: their clothes' atlas cut into layers, and their skins
// (`models::Model::pictures`), read through the ground's sampler.
@group(0) @binding(24) var pictures: texture_2d_array<f32>;

// What the frame's scope saw (`passes::scope_pass`), tone mapped as the eyes' picture is: shown on a
// lens (`hud::Fill::Scope`), read through the ground's sampler.
@group(0) @binding(25) var scope_picture: texture_2d<f32>;

// What only the clouds' compute work reads and writes. The cloud map (`clouds::map`), all of it
// repeating: red is the broad cover, evened out so its values are spread evenly over 0 to 1; green
// finer detail; blue a slow noise that warps the cover and makes and melts clouds; alpha the
// cirrus's streaks, long along its first axis.
@group(1) @binding(0) var cloud_map: texture_2d<f32>;
// The cover's density over the tile at this moment, the same smoothed along x, and smoothed both ways.
@group(1) @binding(1) var cloud_density: texture_storage_2d<r32float, read_write>;
@group(1) @binding(2) var cloud_across: texture_storage_2d<r32float, read_write>;
@group(1) @binding(3) var cloud_smooth: texture_storage_2d<r32float, read_write>;
// The top level of `cloud_field` and all of `panorama`, to write.
@group(1) @binding(4) var cloud_shape: texture_storage_2d<rgba16float, write>;
@group(1) @binding(5) var cloud_view: texture_storage_2d<rgba16float, write>;

// The baked sky's size, texels (`SKY_COLUMNS` and `SKY_ROWS` in `light/table.generated.rs`).
const SKY_SIZE = vec2<f32>(16.0, 16.0);
const PI = 3.14159265;

// The air's colour along the unit vector `ray`: the sky with nothing in it.
fn air(ray: vec3<f32>) -> vec3<f32> {
    let level = max(length(ray.xz), 1e-5);
    let round = acos(clamp((ray.x * frame.sun.w + ray.z * frame.params.w) / level, -1.0, 1.0)) / PI;
    let up = sqrt(max(ray.y, 0.0));
    // From 0..1 to the middles of the first and the last texel.
    let at = (vec2(round, up) * (SKY_SIZE - 1.0) + 0.5) / SKY_SIZE;
    return textureSampleLevel(day, day_sampler, vec3(at, frame.params.z), 0.0).rgb * frame.tint.rgb + frame.night.rgb;
}

// The sky's colour along the unit vector `ray`, without its clouds or the sun's and the moon's discs.
fn sky(ray: vec3<f32>) -> vec3<f32> {
    let murk = frame.murk.rgb * (frame.light.rgb * ramp(frame.towards.y) + frame.sky_fill.rgb);
    return mix(air(ray), murk, frame.murk.w);
}

// Where the unit vector `ray` lies in the clouds' panorama: the upper half of the sphere folded flat
// into a square, a diamond with straight up at its middle and the horizon round its edge. Below the
// horizon is the horizon.
fn panorama_uv(ray: vec3<f32>) -> vec2<f32> {
    let d = vec3(ray.x, max(ray.y, 0.0), ray.z);
    let p = d.xz / max(abs(d.x) + d.y + abs(d.z), 1e-6);
    return vec2(p.x + p.y, p.x - p.y) * 0.5 + 0.5;
}

// The way a point of the panorama looks, at `uv` of 0 to 1: `panorama_uv` backwards.
fn panorama_ray(uv: vec2<f32>) -> vec3<f32> {
    let ab = uv * 2.0 - 1.0;
    let p = vec2(ab.x + ab.y, ab.x - ab.y) * 0.5;
    return normalize(vec3(p.x, max(0.0, 1.0 - abs(p.x) - abs(p.y)), p.y));
}

// The clouds along the unit vector `ray`, from the panorama: their colour times how much of the sky
// behind them they hide, and that share. Nothing under water, where the sky is all murk.
fn clouds(ray: vec3<f32>) -> vec4<f32> {
    if frame.clouds.x <= 0.0 {
        return vec4(0.0);
    }
    return textureSampleLevel(panorama, day_sampler, panorama_uv(ray), 0.0) * (1.0 - frame.murk.w);
}

// The sky along `ray` with its clouds over it.
fn clouded_sky(ray: vec3<f32>) -> vec3<f32> {
    let cloud = clouds(ray);
    return sky(ray) * (1.0 - cloud.a) + cloud.rgb;
}

// Metres above the world's zero at which the cloud layer lies, and the metres the cloud field spans
// before it repeats: the browser's (`sky.wgsl.ts`), as all the clouds' numbers are.
const CLOUD_HEIGHT = 1800.0;
const CLOUD_TILE = 6000.0;

// What the cloud field holds at `xz` of the world, metres, at its mip level `lod`.
fn cloud_at(xz: vec2<f32>, lod: f32) -> vec4<f32> {
    return textureSampleLevel(cloud_field, cloud_sampler, (xz + frame.clouds.yz) / CLOUD_TILE, lod);
}

// How soft a cloud's edge is at the present cover, metres (`CloudForm::soft`).
fn cloud_soft() -> f32 {
    return mix(25.0, 260.0, smoothstep(0.35, 0.85, frame.clouds.x));
}

// How much of the light reaches `at`, metres about the frame's origin, through the clouds, 0 to 1:
// the drifting shadows of the cloud layer, cast along the light.
fn cloud_shade(at: vec3<f32>) -> f32 {
    let l = frame.towards.xyz;
    if l.y < 0.02 {
        return 1.0;
    }
    let world = at + frame.origin.xyz;
    let xz = world.xz + l.xz * (max(CLOUD_HEIGHT - world.y, 0.0) / l.y);
    // A little blurred, as a shadow's edge is soft that far below its cloud; thin edges shade less
    // than the thick middles.
    let soft = cloud_soft();
    return 1.0 - smoothstep(-soft - 80.0, soft + 220.0, cloud_at(xz, 2.0).g) * frame.clouds.w;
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
    // The ground: xy where it is in the world, metres. Glass: x how clear it is, y how bright
    // its lamp. A body: x how much of its colour it gives
    // off as light, y how strong its rim light is, z how glossy. A tree: x how far round its trunk,
    // 0 to 1, y how far up it, metres, z which bark (0 for none; its fraction the tree's own
    // number), w its girth, metres. A mark on the ground: x how much it hides. Nothing otherwise.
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
    let stood = vec3(p.x * tree.place.w + p.z * tree.size.w, p.y, p.z * tree.place.w - p.x * tree.size.w);
    // Only a felled tree leans, so nearly every tree skips the turn.
    let along = dot(tree.lean.xyz, tree.lean.xyz);
    if along == 0.0 {
        return stood;
    }
    return spun(vec4(tree.lean.xyz, sqrt(max(0.0, 1.0 - along))), stood);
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

// The share of the sun's light on the ground by how far a surface faces it, -1 to 1: the browser's
// `groundShare` (`TERRAIN_LEVELS` in `groundlight.ts`), straight lines through eight levels, low and flat
// in shade and steepest across the middle. Written as ramps added up, not a table: some mobile drivers
// get a table indexed by a variable wrong.
fn ramp(facing: f32) -> f32 {
    let x = (facing * 0.5 + 0.5) * 8.0;
    return (90.0 + 10.0 * clamp(x - 0.5, 0.0, 1.0) + 15.0 * clamp(x - 1.5, 0.0, 1.0) + 25.0 * clamp(x - 2.5, 0.0, 1.0)
        + 40.0 * clamp(x - 3.5, 0.0, 1.0) + 28.0 * clamp(x - 4.5, 0.0, 1.0) + 27.0 * clamp(x - 5.5, 0.0, 1.0)
        + 20.0 * clamp(x - 6.5, 0.0, 1.0)) / 255.0;
}

fn shade(albedo: vec3<f32>, n: vec3<f32>, in: Lit) -> vec4<f32> {
    return shade_glowing(albedo, n, in, vec3(0.0));
}

// How far towards the shadow map's edge, as a share of the way from its middle, its shadow starts to
// give way: to light where there are no far shadows, and otherwise to them, across a wide band (30 to
// 50 m from its middle), so a tree's sharp shadow melts into the far shadows' soft one rather than swapping for it.
const NEAR_FADE_FROM: f32 = 0.85;
const NEAR_FADE_INTO_FAR: f32 = 0.6;
// How far towards the far shadows' edge they start to fade to light.
const FAR_FADE_FROM: f32 = 0.85;
// How much a far shadow's edge softens per metre between what casts it and what it falls on, and the
// least it is soft, metres of height: as the browser's (`sunshadow.wgsl.ts`).
const FAR_SPREAD: f32 = 0.015;
const FAR_SOFT: f32 = 0.4;

// One texel of the far shadows' light at the height `y` (metres about the frame's origin): 1 over the
// sun's line there, 0 well under it.
fn far_light(texel: vec2<i32>, y: f32) -> f32 {
    let h = textureLoad(horizon_map, texel, 0).xy;
    if h.x == 0u {
        return 1.0;
    }
    let soft = FAR_SOFT + f32(h.y) * FAR_SPREAD;
    return smoothstep(-soft, 0.0, y - (frame.horizon.w + f32(h.x) * 0.1));
}

// The far shadow on a surface at `at`, metres about the frame's origin, facing along `n`: blended
// between the four texels round it, and fading to light toward the map's edge.
fn far_shadow(at: vec3<f32>, n: vec3<f32>) -> f32 {
    let side = frame.horizon.z;
    let size = vec2<i32>(textureDimensions(horizon_map));
    // Pushed off the surface by a texel and a half, as the near map's lookup is, so a wall away from
    // the sun reads the ground beside it, which its own building shades.
    let p = at + n * (side / f32(size.x)) * 1.5;
    let uv = (p.xz - frame.horizon.xy) / side + 0.5;
    let edge = max(abs(uv.x * 2.0 - 1.0), abs(uv.y * 2.0 - 1.0));
    if edge >= 1.0 {
        return 1.0;
    }
    let texels = uv * vec2<f32>(size) - 0.5;
    let f = fract(texels);
    let base = vec2<i32>(floor(texels));
    let last = size - 1;
    let a = far_light(clamp(base, vec2(0), last), p.y);
    let b = far_light(clamp(base + vec2(1, 0), vec2(0), last), p.y);
    let c = far_light(clamp(base + vec2(0, 1), vec2(0), last), p.y);
    let d = far_light(clamp(base + vec2(1, 1), vec2(0), last), p.y);
    return mix(mix(mix(a, b, f.x), mix(c, d, f.x), f.y), 1.0, smoothstep(FAR_FADE_FROM, 1.0, edge));
}

// The sun's light on a surface facing along `n`, 0 in shadow and 1 in the light: what the things on
// the ground leave of it, and of that what the clouds do.
fn sunlit(n: vec3<f32>, in: Lit) -> f32 {
    let lit = unshadowed(n, in);
    if lit <= 0.0 || frame.clouds.w <= 0.0 {
        return lit;
    }
    return lit * cloud_shade(in.reach + frame.eye[0].xyz);
}

// What the things on the ground leave of the sun's light on a surface facing along `n`: the shadow
// map near the eyes, crossfaded into the far shadows past it.
fn unshadowed(n: vec3<f32>, in: Lit) -> f32 {
    let edge = max(abs(in.shadow.x), abs(in.shadow.y));
    var near = 1.0;
    if edge < 1.0 {
        near = textureSampleCompareLevel(shadow_map, shadow_sampler, vec2(in.shadow.x, -in.shadow.y) * 0.5 + 0.5, in.shadow.z);
    }
    if frame.horizon.z == 0.0 {
        return mix(near, 1.0, smoothstep(NEAR_FADE_FROM, 1.0, edge));
    }
    let past = smoothstep(NEAR_FADE_INTO_FAR, 1.0, edge);
    if past == 0.0 {
        return near;
    }
    // Both eyes read the far shadows from the left's place: 3 cm is nothing to texels 2 m wide.
    return mix(near, far_shadow(in.reach + frame.eye[0].xyz, n), past);
}

// The light of the frame's lamps on a surface at `world`, metres about the frame's origin, facing
// along `n`: each falls off as the square of the share of its reach left, and is wrapped round, so it
// still reads on the far side (`pointLight` in the browser's `lights.wgsl.ts`).
fn lamplight(world: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    var sum = vec3(0.0);
    let count = u32(frame.lamp_count.x);
    for (var i = 0u; i < count; i++) {
        let at = frame.lamps[i * 3u];
        let to = at.xyz - world;
        let d = length(to);
        if d < at.w {
            let colour = frame.lamps[i * 3u + 1u];
            let spot = frame.lamps[i * 3u + 2u];
            let l = to / max(d, 1e-3);
            let fall = 1.0 - d / at.w;
            let facing = max(dot(n, l) * 0.6 + 0.4, 0.0);
            // A lamp that shines every way has cosines (-2 and -1) that let every direction through.
            let cone = smoothstep(colour.w, spot.w, dot(-l, spot.xyz));
            sum += colour.rgb * (fall * fall * facing * cone);
        }
    }
    return sum;
}

// As `shade`, with `glow` the surface's own light added.
fn shade_glowing(albedo: vec3<f32>, n: vec3<f32>, in: Lit, glow: vec3<f32>) -> vec4<f32> {
    let lit = ramp(dot(n, frame.towards.xyz)) * sunlit(n, in);
    let fill = mix(frame.ground_fill.rgb, frame.sky_fill.rgb, n.y * 0.5 + 0.5);
    // The surface is found from the left eye's place in both eyes, 6 cm out in the right one's,
    // which is nothing to a lamp's reach.
    let lamps = lamplight(in.reach + frame.eye[0].xyz, n);
    let surface = albedo * (frame.light.rgb * lit + fill + lamps) + glow;
    let haze = 1.0 - exp(-length(in.reach) * frame.tint.w);
    return vec4(tone(mix(surface, in.horizon, haze)), 1.0);
}

@vertex
fn terrain_vs(v: Vertex, @builtin(instance_index) draw: u32, @builtin(view_index) view: u32) -> Lit {
    var out = lit(v, draw, view);
    out.paint = vec3(v.position.xz * frame.params.x, draws[draw].w);
    out.wear = vec4(v.position.xz + draws[draw].xz + frame.origin.xz + frame.origin_rest.xz, 0.0, 0.0);
    return out;
}

// The sward (`sward.wgsl.ts` in the browser's engine): grassy ground drawn as a mat of small
// blades. A stroke's shade at its root and its tip, and the gaps' between strokes, as shares of the
// ground's colour; what a tip is multiplied by besides, young growth being yellower; and where
// along a stroke its area lies on average, and the square of that.
const SWARD_ROOT: f32 = 0.72;
const SWARD_TIP: f32 = 1.3;
const SWARD_GAP: f32 = 0.74;
const SWARD_YOUNG = vec3<f32>(1.06, 1.04, 0.74);
const SWARD_MEAN_ALONG: f32 = 0.41;
const SWARD_MEAN_ALONG2: f32 = 0.244;

fn sward_hash(c: vec2<f32>, seed: f32) -> vec4<f32> {
    var q = fract(vec4(c.xy, c.yx + seed) * vec4(0.1031, 0.1030, 0.0973, 0.1099));
    q += dot(q, q.wzxy + 33.33);
    return fract((q.xxyz + q.yzzw) * q.zywx);
}

// One layer: cells `cell` metres across, turned so that its axes are `turn` (a cosine and a sine),
// each holding a stroke `reach` long and `width` wide at its root, metres. `fw` is how far the
// pixel spans along x and z. What the ground's colour is multiplied by: a layer averages to 1, and
// fades to it once its cells are a few pixels across, so no band shows where it goes.
fn sward_layer(p: vec2<f32>, fw: vec2<f32>, cell: f32, turn: vec2<f32>, reach: f32, width: f32, seed: f32) -> vec3<f32> {
    let fade = 1.0 - smoothstep(cell * 0.12, cell * 0.35, max(fw.x, fw.y));
    if fade <= 0.0 {
        return vec3(1.0);
    }
    let q = vec2(turn.x * p.x - turn.y * p.y, turn.y * p.x + turn.x * p.y) / cell;
    let id = floor(q);
    let f = q - id - 0.5;
    let h = sward_hash(id, seed);
    let along = reach / cell;
    let angle = h.z * 6.2832;
    let dir = vec2(cos(angle), sin(angle));
    // Its middle a little off the cell's, and the whole stroke inside the cell.
    let mid = (h.xy - 0.5) * max(0.0, 0.9 - along) * 0.7;
    let root = mid - dir * along * 0.5;
    let s = clamp(dot(f - root, dir) / along, 0.0, 1.0);
    let off = f - (root + dir * s * along);
    let d = length(off) * cell;
    // The pixel's span across the stroke, metres: the cell's frame turned back to the world's.
    let n = off / max(length(off), 1e-5);
    let nw = vec2(turn.x * n.x + turn.y * n.y, -turn.y * n.x + turn.x * n.y);
    let aa = max(dot(abs(nw), fw), 1e-4);
    let edge = width * 0.5 * (1.0 - 0.67 * s);
    let cover = clamp((edge - d) / aa + 0.5, 0.0, 1.0);
    let stroke = mix(SWARD_ROOT, SWARD_TIP, s) * (0.85 + 0.3 * h.w) * mix(vec3(1.0), SWARD_YOUNG, s * s);
    let look = mix(vec3(SWARD_GAP), stroke, cover);
    let share = reach * width * (1.0 - 0.67 * 0.5) / (cell * cell);
    let mean = mix(vec3(SWARD_GAP), mix(SWARD_ROOT, SWARD_TIP, SWARD_MEAN_ALONG) * mix(vec3(1.0), SWARD_YOUNG, SWARD_MEAN_ALONG2), share);
    return mix(vec3(1.0), look / mean, fade);
}

// What `frame.wind.w` leaves plain, as bits: the patterns on walls and roofs and the glass's mirror,
// the roads' looks, and the strokes of grass.
const PLAIN_WALLS = 1u;
const PLAIN_ROADS = 2u;
const PLAIN_GRASS = 4u;

fn plain() -> u32 {
    return u32(frame.wind.w + 0.5);
}

// The ground: its painted cover, shaded by the tone baked from its shape, and near the eye, where
// it is green, the sward's strokes (two of the browser's four layers, a fine one and a coarse one turned to it).
@fragment
fn terrain_fs(in: Lit) -> @location(0) vec4<f32> {
    let texel = textureSample(ground, ground_sampler, in.paint.xy, i32(in.paint.z + 0.5));
    var colour = texel.rgb;
    let fw = fwidth(in.wear.xy);
    if max(fw.x, fw.y) < 0.077 && (plain() & PLAIN_GRASS) == 0u {
        // How grassy the ground is, by how much greener than red or blue its paint is.
        let grassy = smoothstep(0.02, 0.1, colour.g - max(colour.r, colour.b));
        if grassy > 0.0 {
            let p = in.wear.xy;
            let strokes = sward_layer(p, fw, 0.09, vec2(0.9171, 0.3986), 0.075, 0.019, 3.0)
                * sward_layer(p, fw, 0.22, vec2(0.0608, 0.9982), 0.18, 0.034, 13.0);
            colour *= mix(vec3(1.0), strokes, grassy);
        }
    }
    return shade(colour * (texel.a * 2.0), normalize(in.normal), in);
}

// A vertex of a building (`walled` in `world.rs`).
struct WallVertex {
    @location(0) position: vec3<f32>,
    // w: the pattern, with sixteen times its corner boards' colour over it, of 127.
    @location(1) normal: vec4<f32>,
    // a: how high the plinth is, steps of `PLINTH_STEP` of 255.
    @location(2) colour: vec4<f32>,
    // The building's seed; how far over the foot of its walls this is, centimetres and
    // `UNDER_FOOT` more; how far along the wall its two ends are, centimetres.
    @location(3) extra: vec4<u32>,
}

// A building's surface.
struct Wall {
    @builtin(position) clip: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) reach: vec3<f32>,
    @location(2) shadow: vec3<f32>,
    // Its paint, linear.
    @location(3) paint: vec3<f32>,
    @location(4) horizon: vec3<f32>,
    // Where it is in the world, metres: the patterns are laid out along it.
    @location(5) world: vec3<f32>,
    // x: how far over the foot of its building's walls it is, metres; yz: how far along the wall
    // its two ends are, metres.
    @location(6) span: vec3<f32>,
    // The pattern with its corner boards' colour, the building's seed, and its plinth's height in
    // steps of `PLINTH_STEP`.
    @location(7) @interpolate(flat) own: vec3<u32>,
}

const UNDER_FOOT = 10.0;
const PLINTH_STEP = 0.02;

@vertex
fn wall_vs(v: WallVertex, @builtin(instance_index) draw: u32, @builtin(view_index) view: u32) -> Wall {
    let about = v.position + draws[draw].xyz;
    let base = lit_at(about, v.normal.xyz, view);
    var out: Wall;
    out.clip = base.clip;
    out.normal = base.normal;
    out.reach = base.reach;
    out.shadow = base.shadow;
    out.horizon = base.horizon;
    out.paint = pow(v.colour.rgb, vec3(2.2));
    out.world = about + frame.origin.xyz + frame.origin_rest.xyz;
    out.span = vec3(f32(v.extra.y) * 0.01 - UNDER_FOOT, vec2<f32>(v.extra.zw) * 0.01);
    out.own = vec3(u32(v.normal.w * 127.0 + 0.5), v.extra.x, u32(v.colour.a * 255.0 + 0.5));
    return out;
}

// The patterns of walls and roofs (`walls.wgsl.ts` in the browser's engine, which says what each
// is): upright boards, lap boards, brick, render, roof tiles, sheet metal, felt, cut stone, wooden
// shingles, and a bridge's deck of asphalt, planks or ballast.
const WALL_UPRIGHT = 1u;
const WALL_LAP = 2u;
const WALL_BRICK = 3u;
const ROOF_TILES = 5u;
const ROOF_FELT = 7u;
const WALL_ASHLAR = 8u;
const ROOF_SHINGLES = 9u;
const ROOF_ASPHALT = 10u;
const ROOF_PLANKS = 11u;
const ROOF_BALLAST = 12u;
const WALL_MORTAR = vec3<f32>(0.5, 0.48, 0.44);
const WALL_PLINTH = vec3<f32>(0.33, 0.32, 0.3);
const WALL_MOSS = vec3<f32>(0.1, 0.15, 0.045);
const WALL_WEATHERED = vec3<f32>(0.42, 0.4, 0.37);
const WALL_RUST = vec3<f32>(0.23, 0.09, 0.035);
// How wide a corner board is on each of the two walls it covers, metres.
const WALL_CORNER = 0.13;
// How much darker a wall is at its foot, and how far up it that fades out, metres.
const WALL_FOOT_SHADE = 0.3;
const WALL_FOOT_REACH = 1.6;

// The colour of corner boards `trim` (`WALL_TRIMS`), 1 to 6.
fn wall_trim(trim: u32) -> vec3<f32> {
    if trim <= 1u { return vec3(0.86, 0.84, 0.78); }
    if trim == 2u { return vec3(0.8, 0.72, 0.52); }
    if trim == 3u { return vec3(0.5, 0.51, 0.5); }
    if trim == 4u { return vec3(0.05, 0.15, 0.085); }
    if trim == 5u { return vec3(0.2, 0.035, 0.03); }
    return vec3(0.17, 0.25, 0.33);
}

// How much of a pixel at `x` (metres along) is covered by lines `width` wide every `period`:
// antialiased, and evening out into width / period as the lines close up under a pixel.
fn wall_seam(x: f32, period: f32, width: f32, pixel: f32) -> f32 {
    let d = abs(fract(x / period + 0.5) - 0.5) * period;
    let sharp = 1.0 - smoothstep(width * 0.5 - pixel * 0.5, width * 0.5 + pixel * 0.5, d);
    return mix(sharp, width / period, smoothstep(period * 0.07, period * 0.25, pixel));
}

// A tone a little either side of 1 for each whole cell `(i, j)`, fading to 1 where cells are under a pixel.
fn wall_tone(i: f32, j: f32, spread: f32, size: f32, pixel: f32) -> f32 {
    let t = hash(vec2(i32(i), i32(j) + 7919)) - 0.5;
    return 1.0 + t * spread * (1.0 - smoothstep(size * 0.1, size * 0.35, pixel));
}

// Four numbers from 0 to 1 of building `seed`'s own for `channel`.
fn wall_own(seed: i32, channel: i32) -> vec4<f32> {
    return fract(hash(vec2(seed, channel * 7919 + 13)) * vec4(1.0, 23.0, 517.0, 9001.0));
}

// The pattern of wall `kind` on `rgb`, `along` the wall and `up` it, metres, for a building whose
// own numbers are `build`.
fn wall_pattern(rgb: vec3<f32>, along0: f32, up: f32, kind: u32, pixel: f32, build: vec4<f32>) -> vec3<f32> {
    let along = along0 + build.x * 7.0;
    if kind == WALL_UPRIGHT {
        let width = 0.16 + 0.06 * build.y;
        let board = floor(along / width);
        let gap = wall_seam(along, width, 0.014, pixel);
        var grain = 1.0;
        if pixel < 0.02 {
            grain = mix(1.0, 0.92 + 0.12 * value(vec2(along * 30.0, up * 0.8)), 1.0 - smoothstep(0.004, 0.02, pixel));
        }
        return rgb * wall_tone(board, 0.0, 0.06 + 0.1 * build.z, width, pixel) * grain * (1.0 - 0.5 * gap);
    }
    if kind == WALL_LAP {
        let lap = 0.14 + 0.05 * build.y;
        let row = floor(up / lap);
        let within = fract(up / lap);
        let shade = mix(1.0, 0.94 + 0.08 * within, 1.0 - smoothstep(0.03, 0.08, pixel));
        let edge = wall_seam(up, lap, 0.016, pixel);
        return rgb * shade * wall_tone(row, 1.0, 0.03 + 0.07 * build.z, lap, pixel) * (1.0 - 0.45 * edge);
    }
    if kind == WALL_ASHLAR {
        let course = floor(up / 0.32);
        let shifted = along + 0.2 * (course - 3.0 * floor(course / 3.0));
        let block = floor(shifted / 0.6);
        let joint = max(wall_seam(up, 0.32, 0.008, pixel), wall_seam(shifted, 0.6, 0.008, pixel));
        let weather = 0.95 + 0.08 * value(vec2(along, up) * 2.3);
        return rgb * wall_tone(block, course, 0.05 + 0.08 * build.z, 0.32, pixel) * weather * (1.0 - 0.3 * joint);
    }
    if kind == WALL_BRICK {
        let course = floor(up / 0.075);
        var bond = 0.125;
        if build.y > 0.7 {
            bond = 0.083;
        }
        let shifted = along + bond * (course - 2.0 * floor(course / 2.0));
        let brick = floor(shifted / 0.25);
        let mortar = max(wall_seam(up, 0.075, 0.011, pixel), wall_seam(shifted, 0.25, 0.011, pixel));
        let tone = wall_tone(brick, course, 0.12 + 0.18 * build.z, 0.075, pixel);
        return mix(rgb * tone, mix(rgb, WALL_MORTAR * (0.7 + 0.6 * build.w), 0.6), mortar * 0.8);
    }
    // Render: mottled, a little streaked downwards.
    let mottle = 0.6 * value(vec2(along, up) * 1.3) + 0.4 * value(vec2(along * 4.0, up * 1.5) + vec2(17.0, 3.0));
    return rgb * (0.93 + 0.11 * mottle);
}

// Moss on an old roof of tiles, shingles or felt, thicker on the slopes turned from the sun.
fn roof_moss(rgb: vec3<f32>, world: vec3<f32>, n: vec3<f32>, age: f32, own: i32, pixel: f32) -> vec3<f32> {
    if age < 0.55 || pixel > 0.3 {
        return rgb;
    }
    let patches = value(world.xz * 0.8 + vec2(f32(own & 255), 9.0));
    let shaded = 0.45 + 0.55 * smoothstep(-0.2, 0.5, -n.z);
    let moss = (age - 0.55) * 2.2 * shaded * smoothstep(0.4, 0.8, patches) * (1.0 - smoothstep(0.12, 0.3, pixel));
    return mix(rgb, WALL_MOSS, moss * 0.6);
}

// `rgb0` on the face at `world` with unit normal `n`, of pattern `kind` (`wallsLook` in the
// browser's engine); `pixel` the metres a pixel spans there, `own` the building's seed (0 for
// none), `over_foot` how far over the foot of its walls this is and `plinth` how far over that its
// plinth stands, metres, `trim` 0 or one more than its corner boards' colour, and `ends` then how
// far along the wall its two ends are, metres.
fn walls_look(rgb0: vec3<f32>, world: vec3<f32>, n: vec3<f32>, kind: u32, pixel: f32, own: i32, over_foot: f32, plinth: f32, trim: u32, ends: vec2<f32>) -> vec3<f32> {
    let level = sqrt(n.x * n.x + n.z * n.z);
    var rgb = rgb0;
    var age = 0.0;
    var build = vec4(0.0, 0.5, 0.5, 0.5);
    var base = 0.5;
    if own != 0 && kind < ROOF_ASPHALT {
        let paint = wall_own(own, 1);
        build = wall_own(own, 2);
        age = paint.z;
        base = paint.w;
        let warm = (paint.y - 0.5) * 0.08;
        rgb *= (0.92 + 0.16 * paint.x) * vec3(1.0 + warm, 1.0, 1.0 - warm);
    }
    if kind < ROOF_TILES || kind == WALL_ASHLAR {
        // A wall: along it horizontally, and up. Faces that are not upright stay plain.
        if level < 0.7 {
            return rgb;
        }
        let along = dot(world.xz, vec2(-n.z, n.x) / level);
        let up = world.y;
        let over = over_foot - plinth;
        let grounded = 1.0 - WALL_FOOT_SHADE * (1.0 - smoothstep(0.0, WALL_FOOT_REACH, over_foot));
        if plinth > 0.0 && over < -pixel {
            var poured = 1.0;
            if pixel < 0.1 {
                poured = mix(1.0, 0.9 + 0.2 * value(vec2(along, up) * 2.1), 1.0 - smoothstep(0.03, 0.1, pixel));
            }
            return WALL_PLINTH * (0.85 + 0.3 * base) * poured * grounded;
        }
        var wall = wall_pattern(rgb, along, up, kind, pixel, build);
        if trim > 0u {
            let end = min(ends.x, ends.y);
            if end < WALL_CORNER + pixel {
                let board = wall_trim(trim) * (0.94 + 0.08 * build.z);
                let covered = 1.0 - smoothstep(WALL_CORNER - pixel * 0.5, WALL_CORNER + pixel * 0.5, end);
                wall *= 1.0 - 0.4 * (1.0 - smoothstep(0.0, 0.012 + pixel, abs(end - WALL_CORNER - 0.006))) * (1.0 - smoothstep(0.02, 0.06, pixel));
                wall = mix(wall, board, covered * min(1.0, WALL_CORNER / max(pixel, 0.001)));
            }
        }
        if age > 0.5 && pixel < 0.12 {
            let patches = value(vec2(along * 0.45, up * 0.3) + vec2(f32(own & 255), 0.0));
            let thin = (age - 0.5) * smoothstep(0.45, 0.8, patches) * (1.0 - smoothstep(0.04, 0.12, pixel));
            wall = mix(wall, WALL_WEATHERED * dot(wall, vec3(0.5)) * 2.0, thin * 0.8);
        }
        if plinth > 0.0 {
            wall *= 1.0 - (0.08 + 0.2 * age) * (1.0 - smoothstep(0.0, 0.9, over));
            wall *= 1.0 - 0.4 * (1.0 - smoothstep(0.0, 0.03 + pixel, over));
            let concrete = WALL_PLINTH * (0.85 + 0.3 * base);
            wall = mix(concrete, wall, smoothstep(-pixel, pixel, over));
        }
        return wall * grounded;
    }
    // A bridge's roadway, as the road on the ground is drawn but with no crumbling edge: it runs
    // between kerbs. No line along the deck is known here, so its patches lie square to the world.
    if kind == ROOF_ASPHALT {
        return asphalt_look(rgb, world.xz, 0.0, world.x, world.z, 30.0, false, pixel).rgb;
    }
    if kind >= ROOF_BALLAST {
        let stone = floor(world.xz / 0.07);
        return rgb * wall_tone(stone.x, stone.y, 0.06, 0.07, pixel);
    }
    if kind == ROOF_PLANKS {
        let board = floor(world.x / 0.2);
        let plank = floor((world.z + 0.83 * board) / 2.4);
        let gap = wall_seam(world.x, 0.2, 0.014, pixel);
        let grain = mix(1.0, 0.9 + 0.14 * value(vec2(world.x * 30.0, world.z * 0.8)), 1.0 - smoothstep(0.004, 0.02, pixel));
        return rgb * wall_tone(board, plank, 0.18, 0.2, pixel) * grain * (1.0 - 0.55 * gap);
    }
    // A roof: across the slope, and down it as far along the surface as it goes.
    if kind == ROOF_FELT || level < 0.08 {
        let felt = 0.6 * value(world.xz * 0.9) + 0.4 * value(world.xz * 3.1 + vec2(5.0, 11.0));
        let seam = wall_seam(world.x, 1.0, 0.03, pixel);
        return roof_moss(rgb * (0.9 + 0.14 * felt) * (1.0 - 0.25 * seam), world, n, age, own, pixel);
    }
    let down2 = vec2(n.x, n.z) / level;
    let across = dot(world.xz, vec2(-down2.y, down2.x));
    let down = dot(world.xz, down2) / max(abs(n.y), 0.25);
    if kind == ROOF_TILES || kind == ROOF_SHINGLES {
        let shingles = kind == ROOF_SHINGLES;
        let course = select(0.33, 0.18, shingles);
        let width = select(0.22, 0.12, shingles);
        let row0 = floor(down / course);
        let shifted = across + 0.5 * width * (row0 - 2.0 * floor(row0 / 2.0));
        let tile = floor(shifted / width);
        let wobble = (hash(vec2(i32(tile), i32(row0) + 131)) - 0.5) * select(0.04, 0.03, shingles) * (1.0 - smoothstep(0.02, 0.08, pixel));
        let d = down + wobble;
        let row = floor(d / course);
        let within = fract(d / course);
        let lip = wall_seam(d, course, 0.05, pixel);
        let lit = wall_seam(d - course * 0.17, course, 0.02, pixel);
        let side = wall_seam(shifted, width, 0.012, pixel);
        let shade = mix(1.0, 1.06 - 0.16 * within, 1.0 - smoothstep(0.05, 0.15, pixel));
        let spread = select(0.14, 0.2, shingles) * (0.6 + 0.8 * build.z);
        let laid = rgb * shade * wall_tone(tile, row, spread, width, pixel) * (1.0 - 0.6 * lip) * (1.0 + 0.15 * lit) * (1.0 - 0.3 * side);
        return roof_moss(laid, world, n, age, own, pixel);
    }
    // Sheet metal: a standing seam every 50 cm, lit on one side and shadowed on the other.
    let lit = wall_seam(across - 0.012, 0.5, 0.016, pixel);
    let dark = wall_seam(across + 0.012, 0.5, 0.016, pixel);
    var sheet = rgb * (1.0 + 0.22 * lit) * (1.0 - 0.35 * dark);
    if age > 0.6 && pixel < 0.3 {
        let streak = value(vec2(across * 2.6, down * 0.22) + vec2(f32(own & 255), 5.0));
        sheet = mix(sheet, WALL_RUST, (age - 0.6) * 1.8 * smoothstep(0.55, 0.9, streak) * (1.0 - smoothstep(0.12, 0.3, pixel)));
    }
    return sheet;
}

@fragment
fn wall_fs(in: Wall) -> @location(0) vec4<f32> {
    // The metres a pixel spans on the face, upright ones too.
    let pixel = length(fwidth(in.world)) * 0.6;
    let n = normalize(in.normal);
    var paint = in.paint;
    let kind = in.own.x & 15u;
    if kind > 0u && (plain() & PLAIN_WALLS) == 0u {
        paint = walls_look(paint, in.world, n, kind, pixel, i32(in.own.y), in.span.x, f32(in.own.z) * PLINTH_STEP, in.own.x >> 4u, in.span.yz);
    }
    var lit: Lit;
    lit.reach = in.reach;
    lit.shadow = in.shadow;
    lit.horizon = in.horizon;
    return shade(paint, n, lit);
}

@fragment
fn building_fs(in: Lit) -> @location(0) vec4<f32> {
    return shade(in.paint, normalize(in.normal), in);
}

// The rim light of what moves through the world (`FIGURE` in the browser's `lit.ts`), and, as
// shares of the sun's light here: how far the surface must be turned from the eye before it is at
// half strength (1 is edge-on), how gradually it comes in on either side of that, and how much of
// the sky's and the sun's light it takes. Soft, so it lights a figure's edges without laying flat
// patches over a face's gentle curves.
const RIM = 0.8;
const RIM_FROM = 0.62;
const RIM_SOFT = 0.3;
const RIM_SKY = 0.69;
const RIM_SUN = 0.94;
// The highlight on paint: how tight the spot is, and how bright at full gloss.
const GLOSS_POWER = 48.0;
const GLOSS_STRENGTH = 1.41;

// A body or a figure: lit as any surface, with its own light (`Body::glow`), soft light growing
// toward its outline, more on the side toward the sun, and one hard-edged spot where its paint
// mirrors the sun toward the eye. The rim goes by the normal, not by pixels, so it is as wide on a
// far figure as on a near one. Neither is dimmed by the shadow map: the ramp has them dark where
// they are turned from the sun.
@fragment
fn body_fs(in: Lit) -> @location(0) vec4<f32> {
    return body_shade(in.paint, normalize(in.normal), in, vec3(0.0), 1.0);
}

// A body's surface of colour `paint` facing `n`, with `heat` of its own light added and its gloss
// dimmed by `shine`.
fn body_shade(paint: vec3<f32>, n: vec3<f32>, in: Lit, heat: vec3<f32>, shine: f32) -> vec4<f32> {
    var glow = paint * in.wear.x + heat;
    if in.wear.y + in.wear.z > 0.0 {
        let to_eye = -normalize(in.reach);
        let facing = dot(n, frame.towards.xyz);
        let band = smoothstep(RIM_FROM - RIM_SOFT, RIM_FROM + RIM_SOFT, 1.0 - max(dot(n, to_eye), 0.0));
        glow += paint * band * in.wear.y * (frame.sky_fill.rgb * RIM_SKY + frame.light.rgb * smoothstep(-0.3, 0.5, facing) * RIM_SUN);
        let mirror = pow(max(dot(n, normalize(frame.towards.xyz + to_eye)), 0.0), GLOSS_POWER);
        glow += frame.light.rgb * smoothstep(0.45, 0.6, mirror) * in.wear.z * shine * GLOSS_STRENGTH * step(0.0, facing);
    }
    return shade_glowing(paint, n, in, glow);
}

// A body's vertex: a mesh's, and where it is in the picture it is painted from and which layer of
// `pictures` that is, where its fourth is `PICTURED` (`models::PICTURED`).
struct BodyVertex {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec4<f32>,
    @location(2) colour: vec4<f32>,
    @location(3) extra: vec4<u32>,
}

const PICTURED: u32 = 1u;

// A body that may be scarred: as `Lit`, and where the surface is in its shape's own frame, which way
// it faces there, the world's up there, how the shape is turned, and its stretch of `scars` with its
// grime (`Body::scarred`); and where it is in the layer of `pictures` it is painted from, the layer
// under nought for none.
struct Hull {
    @builtin(position) clip: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) reach: vec3<f32>,
    @location(2) shadow: vec3<f32>,
    @location(3) paint: vec3<f32>,
    @location(4) horizon: vec3<f32>,
    @location(5) wear: vec4<f32>,
    @location(6) local: vec3<f32>,
    @location(7) local_normal: vec3<f32>,
    @location(8) @interpolate(flat) up: vec3<f32>,
    @location(9) @interpolate(flat) turn: vec4<f32>,
    @location(10) @interpolate(flat) scarred: vec3<f32>,
    @location(11) uv: vec2<f32>,
    @location(12) @interpolate(flat) layer: i32,
}

// A scarred body's bare metal (where the paint is torn off), its char and its holes, linear; dried
// blood; and how strongly a dent's slope turns its shading.
const SCAR_BARE = vec3(0.46, 0.46, 0.48);
const SCAR_CHAR = vec3(0.018, 0.016, 0.014);
const SCAR_HOLE_RGB = vec3(0.004, 0.003, 0.003);
const SCAR_BLOOD_RGB = vec3(0.22, 0.012, 0.01);
const SCAR_RELIEF = 2.4;

@fragment
fn hull_fs(in: Hull) -> @location(0) vec4<f32> {
    // Read whether or not it is used: a read under a branch could not choose its level of detail.
    let picture = textureSample(pictures, ground_sampler, in.uv, max(in.layer, 0)).rgb;
    var paint = in.paint * select(picture, vec3(1.0), in.layer < 0);
    var lit: Lit;
    lit.clip = in.clip;
    lit.normal = in.normal;
    lit.reach = in.reach;
    lit.shadow = in.shadow;
    lit.paint = paint;
    lit.horizon = in.horizon;
    lit.wear = in.wear;
    var n = normalize(in.normal);
    // A pane is laid over what is behind it by as much as it is not seen through.
    let solid = 1.0 - in.wear.w;
    if in.scarred.y + in.scarred.z <= 0.0 {
        return vec4(body_shade(paint, n, lit, vec3(0.0), 1.0).rgb, solid);
    }
    let look = scar_look(u32(in.scarred.x), u32(in.scarred.y), in.scarred.z, in.local, normalize(in.local_normal), in.up);
    // The dent's slope, from the shape's frame into the world's, along the face.
    let g = spun(normalize(in.turn), look.slope);
    let slope = g - n * dot(g, n);
    paint = mix(paint, SCAR_BARE, look.bare);
    paint *= 1.0 - look.soot * 0.8;
    paint = mix(paint, SCAR_CHAR, look.char);
    paint = mix(paint, look.temper, look.temper_amount);
    paint = mix(paint, SCAR_BLOOD_RGB, look.blood);
    paint = mix(paint, SCAR_HOLE_RGB, look.hole);
    paint *= look.shade * clamp(1.0 - SCAR_RELIEF * dot(slope, frame.towards.xyz), 0.35, 1.8);
    n = normalize(n - slope);
    // Soot, char and holes take the shine off the paint.
    let shine = 1.0 - max(max(look.soot, look.char), max(look.hole, look.blood));
    return vec4(body_shade(paint, n, lit, look.heat, shine).rgb, solid);
}

// How much nearer a ribbon is drawn for each step of its layer's place in the order (half its
// `Ribbon::offset`), as a share of its
// distance: the ground under it is simplified with distance, and would cut through it.
const RIBBON_BIAS = 0.0004;

// A vertex of a road, a path or a track draped on the ground (`draped_of` in `world.rs`).
struct RoadVertex {
    @location(0) position: vec3<f32>,
    // w: the layer's place in the order in its low five bits, and above them how ragged its edge
    // is worn.
    @location(1) normal: vec4<f32>,
    // a: how far from the middle of the paved or worn surface to its edge this is.
    @location(2) colour: vec4<f32>,
    // Asphalt: how far along its road this is, steps of `ROAD_ALONG`; how far right of the road's
    // middle, centimetres and `ROAD_ASIDE` more; the road's half width, centimetres; and
    // `ROAD_ASPHALT`, with `ROAD_PAINTED` where it has lines.
    @location(3) extra: vec4<u32>,
}

// A draped ribbon's surface.
struct Road {
    @builtin(position) clip: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) reach: vec3<f32>,
    @location(2) shadow: vec3<f32>,
    // Its colour, linear.
    @location(3) paint: vec3<f32>,
    @location(4) horizon: vec3<f32>,
    // Where it is in the world, metres.
    @location(5) world: vec2<f32>,
    // x: how far from the middle to the edge, 0 to 1; y: how ragged its edge is worn; z: how far
    // along its road, metres; w: how far right of the road's middle, metres.
    @location(6) lie: vec4<f32>,
    // x: the road's half width, metres; y: 1 on asphalt; z: 1 on a road with lines.
    @location(7) road: vec3<f32>,
}

const ROAD_ALONG = 0.1;
const ROAD_ASIDE = 300.0;
const ROAD_ASPHALT = 1u;
const ROAD_PAINTED = 2u;

@vertex
fn ribbon_vs(v: RoadVertex, @builtin(instance_index) draw: u32, @builtin(view_index) view: u32) -> Road {
    let about = v.position + draws[draw].xyz;
    let base = lit_at(about, v.normal.xyz, view);
    var out: Road;
    out.clip = base.clip;
    out.normal = base.normal;
    out.reach = base.reach;
    out.shadow = base.shadow;
    out.horizon = base.horizon;
    out.paint = pow(v.colour.rgb, vec3(2.2));
    let packed = u32(v.normal.w * 127.0 + 0.5);
    let ragged = f32(packed >> 5u);
    // Depth is reversed, the near plane over the distance: more is nearer.
    out.clip.z *= 1.0 + f32(packed & 31u) * RIBBON_BIAS;
    out.world = about.xz + frame.origin.xz + frame.origin_rest.xz;
    // `RAGGED` in `engine.rs`, as steps added up.
    out.lie = vec4(v.colour.a, 0.1 * step(0.5, ragged) + 0.4 * step(1.5, ragged) + 0.5 * step(2.5, ragged), f32(v.extra.x) * ROAD_ALONG, f32(v.extra.y) * 0.01 - ROAD_ASIDE);
    out.road = vec3(f32(v.extra.z) * 0.01, f32(v.extra.w & ROAD_ASPHALT), f32((v.extra.w & ROAD_PAINTED) >> 1u));
    return out;
}

// A mark on the ground is drawn this much nearer, as a share of its distance: over every ribbon's
// own step (`RIBBON_BIAS`, at most 30 of them).
const RUT_BIAS = 0.0124;

// A mark on the ground: its quad, two triangles, with its colour in `paint` and how much it hides
// in `wear.x`.
@vertex
fn rut_vs(@builtin(vertex_index) vertex: u32, @builtin(instance_index) index: u32, @builtin(view_index) view: u32) -> Lit {
    let rut = ruts[index];
    // Two triangles: a, b, c and c, b, d. Picked with selects, not from an array: some drivers get an
    // array indexed by a variable wrong.
    let first = select(select(rut.c, rut.b, vertex == 1u || vertex == 4u), rut.a, vertex == 0u);
    let corner = select(first, rut.d, vertex == 5u);
    var out = lit_at(corner.xyz, vec3(0.0, 1.0, 0.0), view);
    // Depth is reversed, the near plane over the distance: more is nearer.
    out.clip.z *= 1.0 + RUT_BIAS;
    out.paint = vec3(rut.a.w, rut.b.w, rut.c.w);
    out.wear = vec4(rut.d.w, 0.0, 0.0, 0.0);
    return out;
}

// Lit as the flat ground under it is, so a mark darkens with the road at night, lies in the shadows
// that fall on it and shows in headlights.
@fragment
fn rut_fs(in: Lit) -> @location(0) vec4<f32> {
    return vec4(shade(in.paint, vec3(0.0, 1.0, 0.0), in).rgb, in.wear.x);
}

// How many times wider than its core a streak's sheath is, and how bright the sheath is beside it
// (`looks::tracers::SHEATH_WIDTH` and `SHEATH_GLOW`, which `streaks.rs`'s test holds these to).
const SHEATH_WIDTH = 5.0;
const SHEATH_GLOW = 0.12;
// How wide a streak's core is at its tail, as a share of its width at the round.
const STREAK_TAPER = 0.3;

struct Traced {
    @builtin(position) clip: vec4<f32>,
    // x: how far across the streak this is from its middle line, metres; y: along it, 0 at the
    // round to 1 at its tail; z: half the sheath's width here, metres.
    @location(0) uv: vec3<f32>,
    // Its light at the round and at the tail, linear.
    @location(1) @interpolate(flat) hot: vec3<f32>,
    @location(2) @interpolate(flat) cool: vec3<f32>,
    // How much of its light gets through the haze, times what is left of it.
    @location(3) @interpolate(flat) left: f32,
}

// A tracer: a flat strip from the round to the end of its light, two triangles, as wide as its
// sheath. The whole strip is turned one way, to face the point between the eyes from where it
// passes them nearest, so it is flat, straight and the same thing to both eyes. Far off it is kept
// a few pixels wide, so it does not flicker away.
@vertex
fn streak_vs(@builtin(vertex_index) vertex: u32, @builtin(instance_index) index: u32, @builtin(view_index) view: u32) -> Traced {
    let s = streaks[index];
    // Two triangles: the round's left and right and the tail's left, then the tail's left, the
    // round's right and the tail's right.
    let at_tail = vertex == 2u || vertex == 3u || vertex == 5u;
    let side = select(-1.0, 1.0, vertex == 1u || vertex == 4u || vertex == 5u);
    let end = select(s.head.xyz, s.tail.xyz, at_tail);
    let eyes = (frame.eye[0].xyz + frame.eye[1].xyz) * 0.5;
    let run = s.tail.xyz - s.head.xyz;
    let nearest = s.head.xyz + run * clamp(dot(eyes - s.head.xyz, run) / max(dot(run, run), 1e-8), 0.0, 1.0);
    let facing = normalize(nearest - eyes + vec3(0.0, 0.0, 1e-6));
    // Across the strip: square to the way it runs and to the way it is looked at. One seen dead end
    // on has no such way, and any will do.
    var across = cross(run, facing);
    let level = cross(facing, vec3(0.0, 1.0, 0.0));
    across = select(select(vec3(1.0, 0.0, 0.0), level, dot(level, level) > 1e-6), across, dot(across, across) > 1e-8 * dot(run, run));
    across = normalize(across);
    // Each end reaches half its width past its point, the way the strip runs as it is seen, so a
    // streak seen end on is still a spot of light.
    var past = cross(across, facing);
    past *= select(-1.0, 1.0, dot(past, run) >= 0.0);
    // How many pixels a metre is at the end's distance: the projection's second row is as long as
    // the cotangent of half the view's height.
    let m = frame.view_proj[view];
    let per_metre = length(vec3(m[0][1], m[1][1], m[2][1])) / max((m * vec4(end, 1.0)).w, 1e-3) * frame.eye[view].w * 0.5;
    // As wide as the round up close, never under its least pixels, and never over its widest, as
    // the browser's ribbon is narrowed.
    let half = min(s.hot.w, max(s.head.w, s.tail.w / max(per_metre, 1e-3))) * SHEATH_WIDTH * 0.5;
    let world = end + across * (side * half) + past * (select(-1.0, 1.0, at_tail) * half);

    var out: Traced;
    out.clip = m * vec4(world, 1.0);
    out.uv = vec3(side * half, select(0.0, 1.0, at_tail), half);
    out.hot = s.hot.rgb;
    out.cool = s.cool.rgb;
    // Light that is added fades into the haze, to nothing.
    out.left = s.cool.w * exp(-length(end - eyes) * frame.tint.w);
    return out;
}

// A pixel of a tracer: a hot core that narrows, cools and dies away towards the tail, in a soft
// sheath of the tail's colour. Its light is added to what is behind it (`Blend::Multiplied`, hiding
// nothing), and a core bright enough burns white in `tone`, as the browser's does.
@fragment
fn streak_fs(in: Traced) -> @location(0) vec4<f32> {
    // The strip's two ends differ in width, so how far across a pixel is comes from its metres
    // and the width where it is: a share worked out at the corners would bend along the strip's
    // diagonal.
    let off = min(abs(in.uv.x) / max(in.uv.z, 1e-6), 1.0);
    let core = smoothstep(1.0, 0.25, off * SHEATH_WIDTH / mix(1.0, STREAK_TAPER, in.uv.y));
    let sheath = (1.0 - off) * (1.0 - off) * SHEATH_GLOW;
    // The round's own end is rounded off over the first of its length.
    let fade = (1.0 - in.uv.y) * (1.0 - in.uv.y) * smoothstep(0.0, 0.04, in.uv.y);
    let light = mix(in.hot, in.cool, in.uv.y) * core + in.cool * sheath;
    return vec4(tone(light) * (fade * in.left), 0.0);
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

// What a worn path's bare earth fades to at its edge, a share of its own colour (`WORN_VERGE`),
// and a stone or root showing through the dirt.
const WORN_VERGE = vec3<f32>(0.62, 0.8, 0.5);
const WORN_STONE = 0.55;

// A worn path (`wornLook` in the browser's engine, without the ground's own colour at its edge):
// its edge ragged, eaten into by clumps of what grows beside it and fading to green before it ends,
// damp in its low patches and pale on the high ones, with the odd stone. w is 0 where the ground
// has grown over it.
fn worn_look(rgb: vec3<f32>, world: vec2<f32>, across: f32, ragged: f32, pixel: f32) -> vec4<f32> {
    let near = 1.0 - smoothstep(0.05, 0.3, pixel);
    let clumps = 0.65 * value(world * 1.1 + vec2(41.0, 7.0)) + 0.35 * mix(0.5, value(world * 3.7 + vec2(3.0, 59.0)), near);
    let lie = across + (clumps - 0.5) * ragged;
    let keep = step(lie, 1.0 - 0.3 * ragged);
    let damp = value(world * 0.4 + vec2(13.0, 77.0));
    var c = rgb * mix(0.78, 1.1, smoothstep(0.25, 0.75, damp));
    let fade = smoothstep(0.3, 0.75, lie) * ragged;
    c = mix(c, rgb * WORN_VERGE, fade);
    // A stone or root in about one cell in eight of a third-metre grid, gone where it is under a pixel.
    if near > 0.0 {
        let p = world * 3.0;
        let cell = floor(p);
        let at = vec2<i32>(cell);
        if hash(at) >= 0.88 {
            let spot = vec2(hash(at + vec2(101, 57)), hash(at + vec2(7, 211))) * 0.6 + 0.2;
            let stone = (1.0 - smoothstep(0.1, 0.1 + pixel * 3.0, length(p - cell - spot))) * near * (1.0 - fade);
            c = mix(c, c * WORN_STONE, stone);
        }
    }
    return vec4(c, keep);
}

// Asphalt (`asphalt.wgsl.ts` in the browser's engine): a mended patch's fresher tar and the sealed
// seam round it, a crack and the tar a sealed one is filled with, and the tar along a joint down
// the middle, as shares of the colour.
const ASPHALT_PATCH = 0.78;
const ASPHALT_SEAM = 0.5;
const ASPHALT_CRACK = 0.55;
const ASPHALT_TAR = 0.42;
const ASPHALT_JOINT = 0.72;
// How long a stretch of road may hold one mended patch, metres, and the share of stretches that do.
const ASPHALT_PATCH_STRETCH = 11.0;
const ASPHALT_PATCH_SHARE = 0.35;
// How wide a crack is, metres, and a sealed crack's tar.
const ASPHALT_CRACK_WIDTH = 0.012;
const ASPHALT_TAR_WIDTH = 0.05;

// A line of `width` metres centred `d` metres away, its edges softened over `aa` metres.
fn asphalt_stripe(d: f32, width: f32, aa: f32) -> f32 {
    return 1.0 - smoothstep(width * 0.5 - aa, width * 0.5 + aa, abs(d));
}

// `value` at `p` with its slope, from the same four corners: (value, d/dx, d/dz).
fn value_slope(p: vec2<f32>) -> vec3<f32> {
    let cell = floor(p);
    let f = p - cell;
    let u = f * f * (3.0 - 2.0 * f);
    let du = 6.0 * f * (1.0 - f);
    let at = vec2<i32>(cell);
    let a = hash(at);
    let b = hash(at + vec2(1, 0));
    let c = hash(at + vec2(0, 1));
    let d = hash(at + vec2(1, 1));
    let k = a - b - c + d;
    return vec3(a + (b - a) * u.x + (c - a) * u.y + k * u.x * u.y, du.x * (b - a + k * u.y), du.y * (c - a + k * u.x));
}

// How far `p` is from the line a crack follows, metres: where a broad wander with a finer one on it
// crosses a half, its value there over how steeply it changes.
fn asphalt_crack(p: vec2<f32>, scale: f32, offset: vec2<f32>) -> f32 {
    let broad = value_slope(p * scale + offset);
    let fine = value_slope(p * scale * 4.3 + offset.yx);
    let v = 0.7 * broad.x + 0.3 * fine.x;
    let slope = (0.7 * broad.yz + 0.3 * 4.3 * fine.yz) * scale;
    return abs(v - 0.5) / max(length(slope), 0.05);
}

// A paved road (`asphaltLook`, without its paint, which is triangles here, and the dust off the
// ground): the tarmac's broad mottling, mended patches laid along the road, cracks and a sealed
// joint, grit close up, and an edge that is dusty and crumbles. `inside` runs 0 in the middle to 1
// at the edge; `along` and `lateral` place the point on the road's own line, metres; `half` is its
// half width; `joined` is whether it has a joint down its middle. w is 0 where the edge has
// crumbled away.
fn asphalt_look(rgb: vec3<f32>, world: vec2<f32>, inside: f32, along: f32, lateral: f32, half: f32, joined: bool, pixel: f32) -> vec4<f32> {
    let grit = 1.0 - smoothstep(0.006, 0.03, pixel);
    let close = 1.0 - smoothstep(0.03, 0.12, pixel);
    let aa = max(pixel * 0.75, 0.004);
    let broad = 0.6 * value(world * 0.11 + vec2(17.0, 5.0)) + 0.4 * value(world * 0.37 + vec2(3.0, 91.0));
    var c = rgb * mix(0.86, 1.12, broad);

    // A mended patch: a rectangle along the road, in some stretches of it.
    let stretch = floor(along / ASPHALT_PATCH_STRETCH);
    let ix = i32(stretch);
    var mended = 0.0;
    if hash(vec2(ix + 313, 71)) >= 1.0 - ASPHALT_PATCH_SHARE {
        let shape = hash(vec2(ix + 5, 17));
        let span = mix(1.2, 6.0, hash(vec2(ix + 29, 3)));
        let start = stretch * ASPHALT_PATCH_STRETCH + (ASPHALT_PATCH_STRETCH - span) * hash(vec2(ix + 11, 43));
        // Across: a wheel track, a lane, or a small square anywhere.
        let side = select(-1.0, 1.0, hash(vec2(ix + 61, 13)) > 0.5);
        var across = vec2(side * half * 0.5, 0.45);
        var long = vec2(start + span * 0.5, span * 0.5);
        if shape > 0.7 {
            across = vec2(side * half * 0.45, half * 0.45);
        } else if shape < 0.25 {
            let size = mix(0.4, 0.9, hash(vec2(ix + 7, 91)));
            across = vec2((hash(vec2(ix + 47, 23)) * 2.0 - 1.0) * (half - 1.0), size);
            long = vec2(start + size, size);
        }
        let d = abs(vec2(along - long.x, lateral - across.x)) - vec2(long.y, across.y);
        // Distance outside the patch, metres (negative inside), its corners a little rounded.
        let box = length(max(d + 0.08, vec2(0.0))) + min(max(d.x, d.y) + 0.08, 0.0) - 0.08;
        mended = 1.0 - smoothstep(-aa, aa, box);
        c = mix(c, c * ASPHALT_PATCH, mended);
        c = mix(c, c * ASPHALT_SEAM, asphalt_stripe(box, 0.04, aa) * close * 0.6);
    }

    // The finer details are worked out only where they can show: most of a road's pixels are far
    // off, and the noise is what a pixel costs.
    if grit > 0.0 {
        let pale = smoothstep(0.7, 0.78, value(world * 29.0 + vec2(7.0, 31.0)));
        let dark = smoothstep(0.68, 0.76, value(world * 53.0 + vec2(61.0, 2.0)));
        c *= 1.0 + grit * (0.18 * pale - 0.14 * dark);
    }
    // Cracks in about a fifth of the road, some sealed with a strip of tar, which shows farther off.
    let seen = 1.0 - smoothstep(0.03, 0.25, pixel);
    if seen > 0.0 && mended < 1.0 {
        let cracked = smoothstep(0.62, 0.7, value(world * 0.07 + vec2(41.0, 113.0)));
        if cracked > 0.0 {
            let sealed = step(0.55, value(world * 0.05 + vec2(7.0, 3.0)));
            let fade = mix(close, seen, sealed);
            if fade > 0.0 {
                let at = asphalt_crack(world, 0.45, vec2(101.0, 37.0));
                let width = mix(ASPHALT_CRACK_WIDTH, ASPHALT_TAR_WIDTH, sealed);
                let crack = asphalt_stripe(at, max(width, pixel * 0.6), aa) * cracked * (1.0 - mended) * fade;
                c = mix(c, c * mix(ASPHALT_CRACK, ASPHALT_TAR, sealed), crack);
            }
        }
    }
    // The joint down the middle of a painted road, sealed with tar along some stretches of it.
    let joint_seen = 1.0 - smoothstep(0.03, 0.2, pixel);
    if joined && joint_seen > 0.0 && abs(lateral) < 0.2 {
        let joint = lateral + 0.06 * (value(vec2(along * 0.35, 5.0)) - 0.5);
        let jointed = smoothstep(0.62, 0.7, value(vec2(along * 0.015, 61.0)));
        c = mix(c, c * ASPHALT_JOINT, asphalt_stripe(joint, ASPHALT_TAR_WIDTH, aa) * jointed * (1.0 - mended) * joint_seen);
    }
    // The edge: dusty and crumbling over its last half metre, and broken unevenly into the shoulder.
    let inward = (1.0 - inside) * half;
    var keep = 1.0;
    if inward < 0.5 {
        let crumble = value(world * 2.6 + vec2(23.0, 53.0)) - 0.5;
        keep = step(crumble * 0.25, inward);
        c = mix(c, c * vec3(1.12, 1.08, 1.0), (1.0 - smoothstep(0.0, 0.5, inward)) * 0.6);
    }
    return vec4(c, keep);
}

// A ribbon: asphalt and worn paths as the browser paints them, the others (rails' beds, ski
// tracks, the lines on a road) in their own colour.
@fragment
fn ribbon_fs(in: Road) -> @location(0) vec4<f32> {
    // What is worn or crumbled away of the edge is given back as no alpha, never discarded: a draw that
    // discards is depth-tested late on the headset's GPU, so the road behind a house would be shaded.
    var colour = in.paint;
    var keep = 1.0;
    if (plain() & PLAIN_ROADS) == 0u {
        let pixel = length(fwidth(in.world)) * 0.7;
        var look = vec4(colour, 1.0);
        if in.road.y > 0.5 {
            look = asphalt_look(colour, in.world, in.lie.x, in.lie.z, in.lie.w, in.road.x, in.road.z > 0.5, pixel);
        } else if in.lie.y > 0.0 {
            look = worn_look(colour, in.world, in.lie.x, in.lie.y, pixel);
        }
        colour = look.rgb;
        keep = look.w;
    }
    var lit: Lit;
    lit.reach = in.reach;
    lit.shadow = in.shadow;
    lit.horizon = in.horizon;
    return vec4(shade(colour, normalize(in.normal), lit).rgb, keep);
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

// A window's glass: a tinted sheet, lit as any surface is, seen through by as much as it is clear,
// and mirroring the sky, most where it is seen along the wall. After dark the lamp behind it glows,
// and a lit pane is as solid as it is bright.
@fragment
fn glass_fs(in: Lit) -> @location(0) vec4<f32> {
    let lamp = in.wear.y * frame.disc.w;
    let n = normalize(in.normal);
    var lit = shade_glowing(in.paint, n, in, LAMP * lamp);
    var solid = max(in.wear.x, min(lamp * 0.95, 1.0));
    if (plain() & PLAIN_WALLS) == 0u {
        let seen = normalize(in.reach);
        // The pane is seen from either side, and mirrors what is on the eye's.
        let facing = abs(dot(n, seen));
        let ray = seen - 2.0 * dot(n, seen) * n;
        let mirror = 0.08 + 0.6 * pow(1.0 - facing, 4.0);
        let haze = 1.0 - exp(-length(in.reach) * frame.tint.w);
        let above = clouded_sky(vec3(ray.x, abs(ray.y), ray.z));
        lit = vec4(mix(lit.rgb, tone(mix(above, in.horizon, haze)), mirror), 1.0);
        solid = max(solid, mirror);
    }
    return vec4(lit.rgb, solid);
}

// A vertex of what is strung between posts and poles (`lines_of` in `world.rs`).
struct StrungVertex {
    @location(0) position: vec3<f32>,
    // A wire: the way it runs, and in w which side of it this is and how far it swings in the wind,
    // 63rds. Netting: its normal.
    @location(1) normal: vec4<f32>,
    // a: a wire's radius, as a share of `WIRE_RADIUS`.
    @location(2) colour: vec4<f32>,
    // Netting: how far along the fence and how high over its foot, centimetres, the height with
    // `NET_UNDER` added; w: 1 on netting, 0 on a wire.
    @location(3) extra: vec4<u32>,
}

struct Strung {
    @builtin(position) clip: vec4<f32>,
    @location(0) reach: vec3<f32>,
    @location(1) shadow: vec3<f32>,
    @location(2) paint: vec3<f32>,
    @location(3) horizon: vec3<f32>,
    // A wire: the way it runs. Netting: xy how far along the fence and how high, metres.
    @location(4) lie: vec3<f32>,
    // x: 1 on netting; y: how much of the width it is drawn at a wire fills.
    @location(5) kind: vec2<f32>,
}

// A wire's radius is its colour's alpha times this, metres; how far the wind swings the middle of a
// span, metres; and half the width a wire is never drawn under, pixels (`lines.ts`).
const WIRE_RADIUS = 0.02;
const WIRE_SWAY = 0.12;
const WIRE_HALF_PIXELS = 0.7;
const NET_UNDER = 1.0;

@vertex
fn strung_vs(v: StrungVertex, @builtin(instance_index) draw: u32, @builtin(view_index) view: u32) -> Strung {
    var world = v.position + draws[draw].xyz;
    var out: Strung;
    out.paint = pow(v.colour.rgb, vec3(2.2));
    if v.extra.w == 1u {
        out.lie = vec3(vec2<f32>(v.extra.xy) * 0.01 - vec2(0.0, NET_UNDER), 0.0);
        out.kind = vec2(1.0, 1.0);
    } else {
        // A wire is a ribbon turned to face the eye, pushed out to a pixel's width where it would be
        // thinner, and swung by the wind between its poles.
        let packed = v.normal.w * 127.0 / 63.0;
        let along = normalize(v.normal.xyz);
        let aside = normalize(vec3(-along.z, 0.0, along.x) + vec3(1e-6, 0.0, 0.0));
        let t = frame.puffs.w;
        let place = world.xz + frame.origin.xz;
        let gust = sin(t * 0.8 + dot(place, vec2(0.031, 0.047))) * 0.7 + sin(t * 1.9 + place.x * 0.11) * 0.3;
        world += aside * (abs(packed) - 1.0) * WIRE_SWAY * gust;
        let to_eye = frame.eye[view].xyz - world;
        let across = normalize(cross(along, to_eye) + vec3(0.0, 1e-6, 0.0));
        let radius = v.colour.a * WIRE_RADIUS;
        // The metres a pixel spans at the wire: the picture is as many pixels high as `eye.w`, and
        // the projection's second row says how much of its height a metre at one metre is.
        let scale = length(vec3(frame.view_proj[view][0][1], frame.view_proj[view][1][1], frame.view_proj[view][2][1]));
        let pixel = 2.0 * length(to_eye) / max(scale * frame.eye[view].w, 1.0);
        let half = max(radius, WIRE_HALF_PIXELS * pixel);
        world += across * sign(packed) * half;
        out.lie = along;
        out.kind = vec2(0.0, clamp(radius / half, 0.0, 1.0));
    }
    out.clip = frame.view_proj[view] * vec4(world, 1.0);
    out.reach = world - frame.eye[view].xyz;
    out.shadow = (frame.shadow * vec4(world, 1.0)).xyz;
    out.horizon = sky(vec3(normalize(out.reach.xz + vec2(1e-5, 0.0)), 0.0).xzy);
    return out;
}

// How much of a pixel the lines of a grid cover: `coord` counts the lines, each `width` of the
// gap between two. Past where they blur together it is their share of the ground.
fn net_lines(coord: f32, width: f32) -> f32 {
    let w = max(fwidth(coord), 1e-4);
    let f = abs(fract(coord + 0.5) - 0.5);
    let sharp = clamp((width * 0.5 - f) / w + 0.5, 0.0, 1.0);
    return mix(sharp, width, smoothstep(0.35, 1.0, w));
}

// A wire, round, lit whichever way it faces unless the sun shines along it, and as see-through as
// it is thinner than it is drawn; or a game fence's netting, graduated as one is: the rows close
// together at the foot, where small animals would get through, and wider toward the top, with
// uprights every 15 cm, and far off a faint grey veil.
@fragment
fn strung_fs(in: Strung) -> @location(0) vec4<f32> {
    let edge = max(abs(in.shadow.x), abs(in.shadow.y));
    let shadowed = textureSampleCompareLevel(shadow_map, shadow_sampler, vec2(in.shadow.x, -in.shadow.y) * 0.5 + 0.5, in.shadow.z);
    let sunlit = mix(shadowed, 1.0, smoothstep(0.85, 1.0, edge));
    let far = length(in.reach);
    var lit = vec3(0.0);
    var cover = 0.0;
    if in.kind.x > 0.5 {
        let h = max(in.lie.y, 0.0);
        let spacing = 0.08 * (0.4 + h);
        let rows = net_lines(log(1.0 + h / 0.4) / 0.08, 0.004 / spacing);
        let uprights = net_lines(in.lie.x / 0.15, 0.004 / 0.15);
        cover = max(max(rows, uprights), 0.1 * smoothstep(4.0, 40.0, far));
        lit = frame.light.rgb * 0.6 * sunlit + mix(frame.ground_fill.rgb, frame.sky_fill.rgb, 0.6);
    } else {
        let sun = 1.0 - abs(dot(normalize(in.lie), frame.towards.xyz));
        cover = pow(in.kind.y, 0.75);
        lit = frame.light.rgb * (0.3 + 0.55 * sun) * sunlit + mix(frame.ground_fill.rgb, frame.sky_fill.rgb, 0.7);
    }
    let haze = 1.0 - exp(-far * frame.tint.w);
    return vec4(tone(mix(in.paint * lit, in.horizon, haze)), cover);
}

// A tree: its kind's shape stood at its place; a rock in its own stone and shade.
// A corner of a tree's or a rock's shape: a mesh's, with the radius at its foot of the trunk it is on,
// ten thousandths of its crown's radius (`bark_tube`).
struct TreeVertex {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec4<f32>,
    @location(2) colour: vec4<f32>,
    @location(3) extra: vec4<u32>,
}

@vertex
fn tree_vs(v: TreeVertex, @builtin(instance_index) index: u32, @builtin(view_index) view: u32) -> Lit {
    let tree = trees[order[index]];
    // A normal goes by the inverse of the scale, so a squat crown's still faces out of it.
    var out = lit_at(tree_at(v.position, tree), normalize(turned(v.normal.xyz, 1.0 / tree.size.xyx, tree)), view);
    let stone = u32(tree.lean.w);
    let tint = vec3(f32((stone >> 16u) & 255u), f32((stone >> 8u) & 255u), f32(stone & 255u)) / 255.0;
    out.paint = pow(v.colour.rgb * tint, vec3(2.2)) * tree.size.z;
    // A trunk's bark: how far round it the corner is, how far up the tree, metres, which bark, and the
    // trunk's girth, metres. Its bark carries a number of the tree's own, under a half, as its fraction,
    // which its pattern is turned by, as the browser's is by its foot.
    let which = round(v.normal.w * 127.0);
    let seed = fract(dot(tree.place.xz, vec2(0.6180339, 0.4142136)));
    let girth = f32(v.extra.x) * 1e-4 * tree.size.x * 6.2831853;
    out.wear = vec4(v.colour.a, v.position.y * tree.size.y, which + select(0.0, 0.45 * seed, which > 0.5), girth);
    return out;
}

// The barks, after Acurati's Procedural Materials (Bark Lit and BirchBark Lit, MIT licence, © 2026
// Acurati): a pine's on every brown trunk (`looks::trees::PINE_BARK`), a birch's on a white one
// (`BIRCH_BARK`), as the browser's `pineBark` and `birchBark` (`trees.ts`). Each is laid round a trunk in metres, its girth one tile of it round and its repeat
// one tile up, every size of its cells rounded to a whole number to a tile so it closes on itself round
// the trunk. Their noise is value noise on those cells, hashed on floats.
const PINE_OUTER: vec3<f32> = vec3(0.858, 0.94, 1.075);
const PINE_INNER: vec3<f32> = vec3(1.7, 1.126, 0.67);
const PINE_FURROW: vec3<f32> = vec3(0.158, 0.142, 0.144);
// A plate's width round the trunk in metres, how many times that it is long up it, how deep its
// furrows are and how much has flaked; how far a plate's lower edge lifts.
const PINE_LOOK: vec4<f32> = vec4(0.06, 2.6, 0.8, 0.7);
const PINE_CURL: f32 = 0.1;
const PINE_REPEAT: f32 = 2.4;
const PINE_FADE: vec2<f32> = vec2(0.02, 0.06);
const BIRCH_UNDER: vec3<f32> = vec3(0.747, 0.458, 0.271);
const BIRCH_DARK: vec3<f32> = vec3(0.0307, 0.0247, 0.0235);
// How many lenticels, how much has peeled, how many scars.
const BIRCH_LOOK: vec3<f32> = vec3(0.7, 0.35, 0.5);
const BIRCH_FOOT: vec2<f32> = vec2(0.3, 1.0);
const BIRCH_REPEAT: f32 = 2.4;
const BIRCH_FADE: vec2<f32> = vec2(0.02, 0.06);

// The tile the bark is laid in, metres round and up the trunk, and the tree's own number, which turns
// its hashes so no two trees wear one pattern.
var<private> bark_tile: vec2<f32>;
var<private> bark_seed: f32;

// A cell at most one count outside 0 to `count`, wrapped into it.
fn bark_wrap(cell: vec2<i32>, count: vec2<i32>) -> vec2<i32> {
    return select(select(cell, cell - count, cell >= count), cell + count, cell < vec2<i32>(0));
}

// A number for a cell and a salt, whose fraction is the hash: the cell, salt and seed make one number
// which two squarings spread over 0 to about 2400. Even for lattices up to about 640 cells across.
fn bark_chain(cell: vec2<i32>, salt: f32) -> f32 {
    let phase = fract(salt * 0.3183099 + bark_seed);
    var n = fract(dot(vec2<f32>(cell), vec2<f32>(0.7548777, 0.5698403)) + phase);
    n *= n + 33.33;
    return 2.0 * n * n;
}

// Two and three values 0 to 1 for a cell, unrelated to one another.
fn bark_hash2(cell: vec2<i32>, salt: f32) -> vec2<f32> {
    return fract(bark_chain(cell, salt) * vec2<f32>(1.0, 0.6180339));
}

fn bark_hash3(cell: vec2<i32>, salt: f32) -> vec3<f32> {
    return fract(bark_chain(cell, salt) * vec3<f32>(1.0, 0.6180339, 0.4142136));
}

// The cells about `uv` (0 to 1 over the tile) of a lattice of `count`, wrapped, and where in them it is, eased.
struct BarkLattice {
    i0: vec2<i32>,
    i1: vec2<i32>,
    f: vec2<f32>,
}

fn bark_lattice(uv: vec2<f32>, count: vec2<i32>) -> BarkLattice {
    let x = uv * vec2<f32>(count);
    let whole = floor(x);
    let f = x - whole;
    var l: BarkLattice;
    l.f = f * f * (3.0 - 2.0 * f);
    l.i0 = bark_wrap(vec2<i32>(whole), count);
    l.i1 = select(l.i0 + vec2<i32>(1), vec2<i32>(0), l.i0 + vec2<i32>(1) >= count);
    return l;
}

// Value noise, -1 to 1, repeating over the tile with `count` cells.
fn bark_noise(uv: vec2<f32>, count: vec2<i32>, salt: f32) -> f32 {
    let l = bark_lattice(uv, count);
    let a = fract(bark_chain(l.i0, salt));
    let b = fract(bark_chain(vec2<i32>(l.i1.x, l.i0.y), salt));
    let c = fract(bark_chain(vec2<i32>(l.i0.x, l.i1.y), salt));
    let d = fract(bark_chain(l.i1, salt));
    return mix(mix(a, b, l.f.x), mix(c, d, l.f.x), l.f.y) * 2.0 - 1.0;
}

// Two noises on the same cells, each -1 to 1, for little more than one.
fn bark_noise2(uv: vec2<f32>, count: vec2<i32>, salt: f32) -> vec2<f32> {
    let l = bark_lattice(uv, count);
    let a = bark_hash2(l.i0, salt);
    let b = bark_hash2(vec2<i32>(l.i1.x, l.i0.y), salt);
    let c = bark_hash2(vec2<i32>(l.i0.x, l.i1.y), salt);
    let d = bark_hash2(l.i1, salt);
    return mix(mix(a, b, l.f.x), mix(c, d, l.f.x), l.f.y) * 2.0 - 1.0;
}

// How many cells of `x` by `y` metres the tile holds, a whole number each way.
fn bark_cells(x: f32, y: f32) -> vec2<i32> {
    return max(vec2<i32>(round(bark_tile / vec2<f32>(x, y))), vec2<i32>(1));
}

// 1 where a pixel `reach` metres across can show a thing `size` metres wide, 0 where it cannot.
fn bark_shows(size: f32, reach: f32) -> f32 {
    return 1.0 - smoothstep(0.35 * size, 0.8 * size, reach);
}

// A line `half_width` either side of its middle, `off` from it and `soft` at its edges: its profile
// there, 0 to 1, and how much of it a pixel sees. A line thinner than a pixel is spread over about one
// and keeps its area, not its contrast.
fn bark_line(off: f32, half_width: f32, soft: f32, reach: f32) -> vec2<f32> {
    let blur = 0.8 * reach;
    let seen = sqrt(half_width * half_width + blur * blur);
    let width = max(soft, blur);
    return vec2<f32>(1.0 - smoothstep(seen - width, seen + width, off), half_width / seen);
}

// The cell of a scatter of points, one in each cell of a lattice of `count`, that `uv` lies in:
// metres to its nearest border, where its point and the point across that border are (in uv), and its
// own value 0 to 1. `jitter` 0 is a grid, 1 scatters each point over its whole cell.
struct BarkCell {
    edge: f32,
    centre: vec2<f32>,
    across: vec2<f32>,
    value: f32,
}

fn bark_voronoi(uv: vec2<f32>, count: vec2<i32>, jitter: f32, salt: f32) -> BarkCell {
    let x = uv * vec2<f32>(count);
    let home = vec2<i32>(floor(x));
    let f = x - vec2<f32>(home);
    let cell = bark_tile / vec2<f32>(count);
    // Each point's place from the pixel in cells, its value and its squared distance.
    var points: array<vec2<f32>, 9>;
    var values: array<f32, 9>;
    var distances: array<f32, 9>;
    var best = 1e9;
    var nearest = 0;
    for (var k = 0; k < 9; k++) {
        let offset = vec2<i32>(k % 3 - 1, k / 3 - 1);
        let h = bark_hash3(bark_wrap(home + offset, count), salt);
        let r = vec2<f32>(offset) + 0.5 + (h.xy - 0.5) * jitter - f;
        points[k] = r;
        values[k] = h.z;
        distances[k] = dot(r, r);
        if distances[k] < best {
            best = distances[k];
            nearest = k;
        }
    }
    // The border to another point lies where the pixel is as far from both: (|r|² − |nearest|²) / 2 cells
    // along the line between them, whose length in metres is its length in cells over the cell's size.
    let mine = points[nearest];
    var edge2 = 1e9;
    var other = mine;
    for (var k = 0; k < 9; k++) {
        let away = (points[k] - mine) / cell;
        let gap = distances[k] - best;
        let border2 = gap * gap / (4.0 * max(dot(away, away), 1e-12));
        if k != nearest && border2 < edge2 {
            edge2 = border2;
            other = points[k];
        }
    }
    var o: BarkCell;
    o.edge = sqrt(edge2);
    o.centre = uv + mine / vec2<f32>(count);
    o.across = uv + other / vec2<f32>(count);
    o.value = values[nearest];
    return o;
}

// Short lines round the trunk that thin to their ends, at most one in each cell of `cell` metres and
// inside it: 1 on one. `p` is in metres.
fn birch_dash(p: vec2<f32>, cell: vec2<f32>, lengths: vec2<f32>, widths: vec2<f32>, amount: f32, salt: f32, reach: f32) -> f32 {
    let count = bark_cells(cell.x, cell.y);
    let size = bark_tile / vec2<f32>(count);
    let at = p / size;
    let id = bark_wrap(vec2<i32>(floor(at)), count);
    let h = bark_hash3(id, salt);
    let k = bark_hash2(id, salt + 1.0);
    let half_length = 0.5 * mix(lengths.x, lengths.y, k.x * k.x);
    let centre = vec2<f32>(mix(half_length, size.x - half_length, h.x), (0.3 + 0.4 * h.y) * size.y);
    let d = fract(at) * size - centre;
    let t = saturate(abs(d.x) / half_length);
    let width = mix(widths.x, widths.y, k.y) * (1.0 - t * t);
    let stroke = bark_line(abs(d.y), width, 0.0008, reach);
    return stroke.x * stroke.y * step(t, 0.999) * step(h.z, amount);
}

// Where a branch was: a rough knot with wings that droop and thin from it, at most one in each cell.
fn birch_scar(p: vec2<f32>, torn: vec2<f32>, amount: f32, reach: f32) -> f32 {
    let count = bark_cells(0.4, 0.4);
    let size = bark_tile / vec2<f32>(count);
    let at = p / size;
    let id = bark_wrap(vec2<i32>(floor(at)), count);
    let h = bark_hash3(id, 71.0);
    let k = bark_hash3(id, 72.0);
    if h.z > amount {
        return 0.0;
    }
    let half_length = 0.022 + 0.1 * k.x * k.x;
    let d = (fract(at) - 0.36 - 0.28 * h.xy) * size + torn * half_length * 0.3;
    let t = saturate(abs(d.x) / half_length);
    let droop = d.y + half_length * 0.5 * pow(max(t, 1e-4), 1.4);
    let thick = half_length * (0.2 + 0.14 * k.y) * (1.0 - t) * (1.0 - t) + 0.003 * (1.0 - t);
    // The edges run high to low, so each is the low to high step taken from 1.
    let wings = (1.0 - smoothstep(0.7 * thick - reach, 1.3 * thick + reach, abs(droop))) * step(t, 0.999);
    let r = length(d / (half_length * vec2<f32>(0.24, 0.2 + 0.1 * k.z)));
    let soft = reach / (half_length * 0.25);
    return max(wings, 1.0 - smoothstep(0.85 - soft, 1.2 + soft, r));
}

// Bark at a pixel: its colour, linear, and its normal bent by the bark's relief.
struct Bark {
    colour: vec3<f32>,
    normal: vec3<f32>,
}

// A birch's bark over `paper` (the trunk's own colour, linear) at `around` (0 to 1 round its tube) and
// `up` (metres up the tree from its foot), on a trunk `girth` metres round, for the tree numbered
// `seed` (0 to 1), at `world` facing along `normal`. White paper with lenticels across it at two sizes,
// strips peeled off to the bark under it with their edges curling and the black scars of old branches,
// everything as soft as a pixel is wide; and at the foot black bark, split by fissures running up, that
// reaches up the trunk in tongues to between `BIRCH_FOOT` metres. Where a pixel is too wide for the
// paper's marks (`BIRCH_FADE`, metres) it is the paper's mean colour, and the foot still black.
// Its relief is a height in metres, which bends the normal (`bark_normal`).
@diagnostic(off, derivative_uniformity)
fn birch_bark(paper: vec3<f32>, around: f32, up: f32, girth: f32, seed: f32, normal: vec3<f32>, world: vec3<f32>) -> Bark {
    bark_tile = vec2<f32>(max(girth, 0.05), BIRCH_REPEAT);
    bark_seed = seed;
    let m = vec2<f32>(around * bark_tile.x, up);
    let dmx = dpdx(m);
    let dmy = dpdy(m);
    // Metres across a pixel.
    let reach = max(length(dmx), length(dmy));
    let far = smoothstep(BIRCH_FADE.x, BIRCH_FADE.y, reach);
    let uv = fract(m / bark_tile);
    let p = uv * bark_tile;
    let dark = paper * BIRCH_DARK;

    // The black foot, up to a line that wanders round the trunk and runs up in tongues along the fissures.
    var foot = 0.0;
    var fissure = 0.0;
    if up < BIRCH_FOOT.y + 0.4 {
        let top = mix(BIRCH_FOOT.x, BIRCH_FOOT.y, 0.5 + 0.5 * bark_noise(uv, bark_cells(0.25, BIRCH_REPEAT), 21.0))
            + 0.3 * bark_noise(uv, bark_cells(0.05, 0.4), 22.0);
        foot = 1.0 - smoothstep(top - 0.02 - reach, top + 0.02 + reach, up);
        let ridge = bark_noise(uv, bark_cells(0.03, 0.2), 23.0);
        fissure = 1.0 - smoothstep(0.0, 0.25 + 40.0 * reach, abs(ridge));
    }
    // The foot's grey plates between the black of its fissures, and its mean colour.
    let foot_colour = dark * mix(7.0, 1.2, fissure);
    let mean = mix(mix(paper, dark, 0.13), dark * 5.0, foot);
    var out: Bark;
    out.colour = mean;
    out.normal = normal;
    if far >= 1.0 {
        return out;
    }

    let fine = bark_noise2(uv, bark_cells(0.012, 0.012), 55.0) * bark_shows(0.012, reach);
    let lenticel = max(
        birch_dash(p, vec2<f32>(0.055, 0.02), vec2<f32>(0.006, 0.024), vec2<f32>(0.0006, 0.0015), 0.7 * BIRCH_LOOK.x, 100.0, reach),
        birch_dash(p + vec2<f32>(0.031, 0.0), vec2<f32>(0.17, 0.08), vec2<f32>(0.04, 0.14), vec2<f32>(0.0017, 0.0042), 0.75 * BIRCH_LOOK.x, 200.0, reach));

    // Peeled strips, long round the trunk, their torn edges curling out.
    let sag = 0.022 * bark_noise(uv, bark_cells(0.18, 0.07), 31.0);
    let sagging = uv + vec2<f32>(0.0, sag / bark_tile.y);
    let band = 0.6 * bark_noise(sagging, bark_cells(0.4, 0.024), 33.0) + 0.3 * bark_noise(sagging, bark_cells(0.2, 0.012), 34.0)
        + 0.22 * bark_noise(sagging, bark_cells(0.05, 0.012), 37.0) + 0.06 * fine.x;
    let edge = mix(0.62, 0.16, BIRCH_LOOK.y);
    let peel = smoothstep(edge - reach, edge + 0.03 + reach, band);
    let curl = smoothstep(edge - 0.08, edge, band) * (1.0 - peel);

    let scar = birch_scar(p, bark_noise2(uv, bark_cells(0.035, 0.035), 61.0), 0.8 * BIRCH_LOOK.z, reach);
    let dash = lenticel * (1.0 - scar);
    let peeled = peel * (1.0 - scar);

    let swell = bark_noise(uv, bark_cells(0.18, 0.05), 11.0);
    var height = 0.0007 * swell + 0.0005 * dash - 0.0008 * smoothstep(edge - 0.03, edge + 0.06 + reach, band) * (1.0 - scar) + 0.0011 * curl;
    height = mix(height, 0.0022 + 0.0015 * fine.y, scar);
    height = mix(height, 0.004 - 0.006 * fissure + 0.001 * fine.y, foot);

    // The paper lighter and darker, and pinker, in stretches, with faint streaks round the trunk.
    let tone = bark_noise2(uv, bark_cells(0.35, 0.2), 81.0);
    var colour = mix(paper * (1.0 + 0.12 * tone.x), paper * vec3<f32>(0.98, 0.86, 0.76), saturate(1.2 * tone.y - 0.2));
    colour *= 1.0 + 0.14 * bark_noise(uv, bark_cells(0.12, 0.004), 85.0) * bark_shows(0.004, reach);
    let beneath = paper * BIRCH_UNDER;
    colour = mix(colour, beneath, peeled);
    colour = mix(colour, mix(dark, beneath, 0.18), dash * 0.94);
    colour = mix(colour, dark * (0.75 + 1.6 * saturate(fine.x + 0.25)), scar);
    colour = mix(colour, foot_colour * (1.0 + 0.5 * fine.x), foot);
    out.colour = mix(colour, mean, far);

    // Relief that a pixel cannot show flattens, as a normal map's does in its mipmaps.
    out.normal = bark_normal(height, dmx, dmy, normal, world, (1.0 - far) / (1.0 + 150.0 * max(reach - 0.002, 0.0)));
    return out;
}

// Pine bark over `trunk` (the trunk's own colour, linear, which is the bark's mean) at `around`,
// `up`, `girth`, `seed`, `normal` and `world` as `birch_bark`'s: plates cut from a warped sheet,
// longer up the trunk than round it and parted by dark furrows, flaked off in thin layers that step down
// to the redder bark under them, their lower edges lifting. Where a pixel is too wide for any of it
// (`PINE_FADE`, metres) it is the trunk's own colour.
@diagnostic(off, derivative_uniformity)
fn pine_bark(trunk: vec3<f32>, around: f32, up: f32, girth: f32, seed: f32, normal: vec3<f32>, world: vec3<f32>) -> Bark {
    bark_tile = vec2<f32>(max(girth, 0.05), PINE_REPEAT);
    bark_seed = seed;
    let m = vec2<f32>(around * bark_tile.x, up);
    let dmx = dpdx(m);
    let dmy = dpdy(m);
    // Metres across a pixel.
    let reach = max(length(dmx), length(dmy));
    let far = smoothstep(PINE_FADE.x, PINE_FADE.y, reach);
    var out: Bark;
    out.colour = trunk;
    out.normal = normal;
    if far >= 1.0 {
        return out;
    }
    let uv = fract(m / bark_tile);
    let width = PINE_LOOK.x;
    let stretch = PINE_LOOK.y;
    let grit = bark_noise2(uv, bark_cells(0.012, 0.012), 25.0) * bark_shows(0.012, reach);

    // The plates, cut from a warped sheet.
    let w = uv + 0.6 * bark_noise2(uv, bark_cells(width, width * 1.5), 11.0) * width * vec2<f32>(0.8, 0.5) / bark_tile;
    let plate = bark_voronoi(w, bark_cells(width, width * stretch), 0.9, 21.0);
    // Which way the nearest border runs, in the sheet squeezed along the trunk: the breaks across a plate
    // are thinner and shallower than the furrows up it.
    let towards = (plate.across - plate.centre) * bark_tile / vec2<f32>(1.0, stretch);
    let upright = abs(towards.x) * inverseSqrt(max(dot(towards, towards), 1e-12));
    let gap = width * (0.035 + 0.07 * fract(plate.value * 7.31)) * mix(0.5, 1.0, upright) * mix(0.3, 1.1, PINE_LOOK.z);
    let d = plate.edge + 0.065 * grit.x * width;
    let crack = bark_line(d, gap, 0.7 * gap + 0.00075, reach);
    // Nothing of a plate's own height is left at its border, where the next one's begins.
    let rise = smoothstep(0.0, gap * 2.5 + 0.004 + reach, d) * smoothstep(0.0, 0.003 + reach, plate.edge);
    let shade = fract(plate.value * 13.7);
    // The layers flaked off it, in steps.
    let layers = 6.3 * bark_noise(w, bark_cells(width * 0.7, width * 1.4), 31.0) + plate.value * 3.0;
    let terrace = floor(layers) + smoothstep(0.7 - min(reach * 150.0, 0.6), 1.0, fract(layers));
    // A plate's lower edge lifts away from the trunk.
    let lower = saturate(-(w.y - plate.centre.y) * bark_tile.y / stretch / (0.5 * width)) * rise;
    let height = -0.007 + (0.003 + 0.007 * PINE_LOOK.z) * rise * mix(0.75, 1.0, mix(upright, 1.0, rise))
        + 0.00065 * PINE_LOOK.w * terrace * rise * bark_shows(0.008, reach) + 0.0035 * PINE_CURL * lower + 0.0009 * grit.x;
    let furrow = crack.x * crack.y * mix(0.6, 1.0, upright) * mix(0.55, 1.0, saturate(PINE_LOOK.z * 1.3));

    // Which layers show the bark under the outer one.
    let inner = step(0.66, fract(floor(layers) * 0.381 + shade * 0.6)) * PINE_LOOK.w;
    var colour = mix(trunk * PINE_OUTER, trunk * PINE_INNER, inner * 0.85) * (0.78 + 0.44 * shade);
    colour *= 1.0 + 0.4 * bark_noise(uv, bark_cells(0.03, 0.03), 47.0) + 0.3 * grit.y;
    colour = mix(colour, trunk * PINE_FURROW, furrow);
    // Deep in a furrow the sky's light is shut out.
    colour *= 1.0 - 0.45 * furrow;
    out.colour = mix(colour, trunk, far);
    out.normal = bark_normal(height, dmx, dmy, normal, world, (1.0 - far) / (1.0 + 80.0 * max(reach - 0.003, 0.0)));
    return out;
}

// `normal` bent by the slope of the bark's `height` (metres) round and up the trunk, worked out from how
// the height and the bark's place on the trunk (`dmx`, `dmy`, metres) change to the next pixel across
// and down, the slope scaled by `flatten`. `world` is the pixel's place. A quad of pixels is one triangle
// of one trunk, so the slope is taken by all four though this is called where the GPU cannot prove it:
// hence the diagnostic.
@diagnostic(off, derivative_uniformity)
fn bark_normal(height: f32, dmx: vec2<f32>, dmy: vec2<f32>, normal: vec3<f32>, world: vec3<f32>, flatten: f32) -> vec3<f32> {
    let change = vec2<f32>(dpdx(height), dpdy(height));
    let det = dmx.x * dmy.y - dmx.y * dmy.x;
    if abs(det) < 1e-12 {
        return normal;
    }
    let slope = clamp(vec2<f32>(change.x * dmy.y - change.y * dmx.y, change.y * dmx.x - change.x * dmy.x) / det, vec2<f32>(-2.0), vec2<f32>(2.0)) * flatten;
    // Which ways round and up the trunk are in the world, from how the surface and the bark's place on it
    // change across the screen, flattened onto the surface.
    let dpx = dpdx(world);
    let dpy = dpdy(world);
    let around_way = (dpx * dmy.y - dpy * dmx.y) / det;
    let up_way = (dpy * dmx.x - dpx * dmy.x) / det;
    let round_on = around_way - normal * dot(around_way, normal);
    let along_on = up_way - normal * dot(up_way, normal);
    let tangents = vec2<f32>(dot(round_on, round_on), dot(along_on, along_on));
    if min(tangents.x, tangents.y) < 1e-12 {
        return normal;
    }
    return normalize(normal - slope.x * round_on * inverseSqrt(tangents.x) - slope.y * along_on * inverseSqrt(tangents.y));
}

// A tree: its trunk in its bark, and its light the sun's by how it faces it, with no shadow of the ground's things or the clouds
// on it, as the browser's trees take none. A crown's own far side is dark by the ramp already.
@fragment
fn tree_fs(in: Lit) -> @location(0) vec4<f32> {
    var paint = in.paint;
    var n = normalize(in.normal);
    // A trunk's bark, before the light: its relief bends the normal.
    if in.wear.z > 0.5 {
        let seed = fract(in.wear.z);
        var bark: Bark;
        if in.wear.z > 1.5 {
            bark = birch_bark(paint, in.wear.x, in.wear.y, in.wear.w, seed, n, in.reach);
        } else {
            bark = pine_bark(paint, in.wear.x, in.wear.y, in.wear.w, seed, n, in.reach);
        }
        paint = bark.colour;
        n = bark.normal;
    }
    let fill = mix(frame.ground_fill.rgb, frame.sky_fill.rgb, n.y * 0.5 + 0.5);
    let lamps = lamplight(in.reach + frame.eye[0].xyz, n);
    let surface = paint * (frame.light.rgb * ramp(dot(n, frame.towards.xyz)) + fill + lamps);
    let haze = 1.0 - exp(-length(in.reach) * frame.tint.w);
    return vec4(tone(mix(surface, in.horizon, haze)), 1.0);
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
    let mirrored = clouded_sky(normalize(vec3(bounced.x, abs(bounced.y) + 0.02, bounced.z)));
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

// `v` turned by the quaternion `q`, and made as many times longer as the square of `q`'s length:
// a body's size is in its turn's length, and a unit quaternion only turns.
fn spun(q: vec4<f32>, v: vec3<f32>) -> vec3<f32> {
    return dot(q, q) * v + 2.0 * cross(q.xyz, cross(q.xyz, v) + q.w * v);
}

@vertex
fn body_vs(v: BodyVertex, @builtin(instance_index) index: u32, @builtin(view_index) view: u32) -> Hull {
    let body = bodies[index];
    let base = lit_at(spun(body.turn, v.position) + body.place.xyz, normalize(spun(body.turn, v.normal.xyz)), view);
    var out: Hull;
    out.clip = base.clip;
    out.normal = base.normal;
    out.reach = base.reach;
    out.shadow = base.shadow;
    out.horizon = base.horizon;
    out.paint = pow(v.colour.rgb, vec3(2.2));
    // The normal's fourth is 1 on the model's paint.
    let painted = step(0.5, v.normal.w);
    if painted * step(0.0, body.finish.x) > 0.5 {
        out.paint = body.finish.rgb;
    }
    out.wear = vec4(body.place.w, RIM * step(0.0, body.finish.w), max(body.finish.w, 0.0) * painted, body.scarred.w);
    out.local = v.position;
    out.local_normal = v.normal.xyz;
    let unturn = vec4(-body.turn.xyz, body.turn.w) / max(dot(body.turn, body.turn), 1e-8);
    out.up = normalize(spun(normalize(unturn), vec3(0.0, 1.0, 0.0)));
    out.turn = body.turn;
    out.scarred = body.scarred.xyz;
    out.uv = vec2<f32>(v.extra.xy) / 65535.0;
    out.layer = select(-1, i32(v.extra.z), v.extra.w == PICTURED);
    return out;
}

// A figure's vertex: a mesh's, and the four joints it follows with how much of it each moves.
struct Skinned {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec4<f32>,
    @location(2) colour: vec4<f32>,
    @location(3) joints: vec4<u32>,
    @location(4) weights: vec4<f32>,
    // Where it is in the picture it is painted from, and which layer of them: `SKINNED` for the
    // person's own skin, `BARE` for none.
    @location(5) uv: vec2<f32>,
    @location(6) picture: u32,
}

// A figure's vertex's `picture` for skin, and for no picture (`models::SKINNED`, `models::BARE`).
const SKINNED: u32 = 65534u;
const BARE: u32 = 65535u;

// A figure's surface: as `Lit`, and where it is in the layer of `pictures` it is painted from, the
// layer under nought for none.
struct Clothed {
    @builtin(position) clip: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) reach: vec3<f32>,
    @location(2) shadow: vec3<f32>,
    @location(3) paint: vec3<f32>,
    @location(4) horizon: vec3<f32>,
    @location(5) wear: vec4<f32>,
    @location(6) uv: vec2<f32>,
    @location(7) @interpolate(flat) layer: i32,
    // The role its shirt is marked with, for the vest painted over it (`vest_colour`); 1 for none.
    @location(8) @interpolate(flat) role: f32,
}

// `v`, a point (w 1) or a direction (w 0) of a figure as it was bound, where the pose that starts at
// `first` has it.
fn posed(first: u32, follows: vec4<u32>, weights: vec4<f32>, v: vec4<f32>) -> vec3<f32> {
    var out = vec3(0.0);
    for (var k = 0; k < 4; k++) {
        let joint = joints[first + follows[k]];
        out += vec3(dot(joint.x, v), dot(joint.y, v), dot(joint.z, v)) * weights[k];
    }
    return out;
}

@vertex
fn figure_vs(v: Skinned, @builtin(instance_index) index: u32, @builtin(view_index) view: u32) -> Clothed {
    let body = bodies[index];
    let first = u32(body.place.w);
    let position = posed(first, v.joints, v.weights, vec4(v.position, 1.0));
    let normal = posed(first, v.joints, v.weights, vec4(v.normal.xyz, 0.0));
    let lit = lit_at(spun(body.turn, position) + body.place.xyz, spun(body.turn, normal), view);
    var out: Clothed;
    out.clip = lit.clip;
    out.normal = lit.normal;
    out.reach = lit.reach;
    out.shadow = lit.shadow;
    out.horizon = lit.horizon;
    out.wear = lit.wear;
    out.paint = pow(v.colour.rgb, vec3(2.2));
    // The normal's fourth is 1 on the outfit, which the figure's own colour tints where it has one:
    // the model's outfit is white but for its shading, as the browser's is.
    if step(0.5, v.normal.w) * step(0.0, body.finish.x) > 0.5 {
        out.paint *= body.finish.rgb;
    }
    out.wear.y = RIM;
    out.uv = v.uv;
    // Skin is painted from the person's own (the row's fourth of its finish).
    out.layer = select(select(i32(v.picture), i32(body.finish.w), v.picture == SKINNED), -1, v.picture == BARE);
    out.role = v.colour.a;
    return out;
}

// A high-visibility vest, linear, as the browser's `standard.wgsl.ts` has it: an officer's yellow and a
// medic's green-yellow, the reflective bands' grey and the medic's white cross. The vest is its own
// flat cloth: none of the shirt's pattern shows through it.
const VEST_POLICE = vec3(0.716, 0.723, 0.042);
const VEST_MEDIC = vec3(0.578, 0.73, 0.045);
const VEST_BAND = vec3(0.491, 0.533, 0.584);
const VEST_CROSS = vec3(0.807, 0.807, 0.776);

// The colour of the vest's part `step` (fifths of the picture's alpha: 4 the vest, 3 the cross on its
// back, 2 a reflective band; people.py's `VEST`) on a shirt marked for `role` (about 0.5 an officer,
// 0.25 a medic). An officer's vest has no cross.
fn vest_part(role: f32, step: f32) -> vec3<f32> {
    if step > 3.5 {
        return select(VEST_MEDIC, VEST_POLICE, role > 0.375);
    }
    if step > 2.5 {
        return select(VEST_CROSS, VEST_POLICE, role > 0.375);
    }
    return VEST_BAND;
}

// `cloth` with a vest painted over it on a shirt marked for `role`, where the picture's alpha is
// `level`: between two parts it blends their colours, as the alpha is blended between the picture's
// pixels, so the vest's edges are smooth.
fn vested(cloth: vec3<f32>, role: f32, level: f32) -> vec3<f32> {
    if role > 0.9 {
        return cloth;
    }
    let t = clamp(level * 5.0, 2.0, 5.0);
    let below = floor(t);
    let lower = vest_part(role, below);
    let upper = select(vest_part(role, below + 1.0), cloth, below + 1.0 > 4.5);
    return select(mix(lower, upper, t - below), cloth, t > 4.999);
}

// A figure: its colour times its picture's, where it has one, and a vest over a marked shirt.
@fragment
fn figure_fs(in: Clothed) -> @location(0) vec4<f32> {
    // Read whether or not it is used: a read under a branch could not choose its level of detail.
    let picture = textureSample(pictures, ground_sampler, in.uv, max(in.layer, 0));
    let texel = picture.rgb;
    var lit: Lit;
    lit.clip = in.clip;
    lit.normal = in.normal;
    lit.reach = in.reach;
    lit.shadow = in.shadow;
    lit.paint = in.paint * select(texel, vec3(1.0), in.layer < 0);
    if in.layer >= 0 {
        lit.paint = vested(lit.paint, in.role, picture.a);
    }
    lit.horizon = in.horizon;
    lit.wear = in.wear;
    return body_shade(lit.paint, normalize(in.normal), lit, vec3(0.0), 1.0);
}

@vertex
fn figure_shadow_vs(v: Skinned, @builtin(instance_index) index: u32) -> @builtin(position) vec4<f32> {
    let body = bodies[index];
    let position = posed(u32(body.place.w), v.joints, v.weights, vec4(v.position, 1.0));
    return frame.shadow * vec4(spun(body.turn, position) + body.place.xyz, 1.0);
}

@vertex
fn body_shadow_vs(v: Vertex, @builtin(instance_index) index: u32) -> @builtin(position) vec4<f32> {
    let body = bodies[index];
    return frame.shadow * vec4(spun(body.turn, v.position) + body.place.xyz, 1.0);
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
    let cloud = clouds(ray);
    var colour = sky(ray) * (1.0 - cloud.a) + cloud.rgb;
    // What shows of the sun and the moon: nothing under water, nor behind a cloud.
    let clear = (1.0 - frame.murk.w) * (1.0 - cloud.a);
    // The sun's disc, darker at its limb, and the glare close round it.
    let to_sun = dot(ray, frame.sun.xyz);
    if to_sun > 0.0 {
        let off = length(cross(ray, frame.sun.xyz)) / SUN_RADIUS;
        let limb = 1.0 - 0.45 * (1.0 - sqrt(max(1.0 - off * off, 0.0)));
        let glare = pow(to_sun, 3000.0) * 0.8 + pow(to_sun, 220.0) * 0.06;
        colour += frame.disc.rgb * ((1.0 - smoothstep(0.85, 1.0, off)) * limb + glare / 24.0) * clear;
    }
    // The moon, a plain disc.
    if dot(ray, frame.moon.xyz) > 0.0 {
        let off = length(cross(ray, frame.moon.xyz)) / MOON_RADIUS;
        colour += vec3(0.92, 0.94, 1.0) * (frame.moon.w * (1.0 - smoothstep(0.9, 1.0, off)) * clear);
    }
    return vec4(tone(colour), 1.0);
}

// How far the air's churning has carried a particle of `seed` at `age` seconds, for each m/s of its
// turbulence (`churn` in `particles.rs`).
fn wander(s: f32, t: f32) -> vec3<f32> {
    return vec3(sin(s + 1.7 * t) + sin(2.3 * s + 0.9 * t), 0.6 * sin(1.3 * s + 1.3 * t), cos(1.9 * s + 1.1 * t) + sin(0.7 * s + 0.7 * t));
}

// Where particle `p` is `age` seconds after its birth, metres about the particles' anchor (`place`
// in `particles.rs`, line for line).
fn particle_at(p: Particle, age: f32) -> vec3<f32> {
    let start = p.place.xyz;
    let v = p.motion.xyz;
    let gravity = p.size.z;
    let drag = p.size.w;
    let floor = p.rest.x;
    var at = start + v * age - vec3(0.0, 0.5 * gravity * age * age, 0.0);
    if floor > -5e29 && gravity > 0.0 {
        // A stone: it flies to where it lands, then hops, each hop lower and shorter than the last.
        var up = sqrt(v.y * v.y + 2.0 * gravity * max(start.y - floor, 0.0));
        let landed = (v.y + up) / gravity;
        if age >= landed {
            var run = landed;
            var left = age - landed;
            var pace = 1.0;
            var y = floor;
            var hopping = true;
            for (var hop = 0; hop < 3; hop++) {
                up *= 0.35;
                pace *= 0.6;
                let lasts = 2.0 * up / gravity;
                if hopping && left < lasts {
                    y = floor + up * left - 0.5 * gravity * left * left;
                    run += pace * left;
                    hopping = false;
                }
                if hopping {
                    run += pace * lasts;
                    left -= lasts;
                }
            }
            at = vec3(start.x + v.x * run, y, start.z + v.z * run);
        }
    } else if drag > 0.0 {
        // What the air slows ends at the speed the wind and its own weight give it.
        let ends = frame.wind.xyz * p.kind.w - vec3(0.0, gravity / drag, 0.0);
        let gone = (1.0 - exp(-drag * age)) / drag;
        at = start + (v - ends) * gone + ends * age;
    }
    let s = p.rest.y * 50.0;
    return at + 0.5 * (wander(s, age) - wander(s, 0.0)) * p.turn.w;
}

struct Puff {
    @builtin(position) clip: vec4<f32>,
    // Across the particle, -1 to 1 from edge to edge, turned as it is.
    @location(0) uv: vec2<f32>,
    // Its colour now, linear, and its opacity.
    @location(1) @interpolate(flat) colour: vec4<f32>,
    // The sun's light on it, and what lights it from all round: the sky and the ground, or its own glow.
    @location(2) @interpolate(flat) sunlight: vec3<f32>,
    @location(3) @interpolate(flat) fill: vec3<f32>,
    // The unit vector towards the light, by the particle's own right, up and towards the eye.
    @location(4) @interpolate(flat) towards: vec3<f32>,
    // The sky at the horizon behind it, and how much of it the haze has faded to.
    @location(5) @interpolate(flat) horizon: vec4<f32>,
    // x: its shape; y: 1 if it adds its light and hides nothing; z: a number of its own.
    @location(6) @interpolate(flat) look: vec4<f32>,
}

// A particle: an octagon that faces the eye, a fan of six triangles from its first corner, about
// where the particle is at its age. All that lights it is looked up here, once.
@vertex
fn particle_vs(@builtin(vertex_index) vertex: u32, @builtin(instance_index) index: u32, @builtin(view_index) view: u32) -> Puff {
    let p = particles[drawn[index]];
    let age = max(frame.puffs.w - p.place.w, 0.0);
    let spent = clamp(age / p.motion.w, 0.0, 1.0);
    let centre = particle_at(p, age) + frame.puffs.xyz;
    // It grows fast at first and then slower.
    let width = mix(p.size.x, p.size.y, 1.0 - (1.0 - spent) * (1.0 - spent));

    let reach = centre - frame.eye[view].xyz;
    let away = max(length(reach), 1e-4);
    let facing = -reach / away;
    var right = cross(vec3(0.0, 1.0, 0.0), facing);
    right = select(vec3(1.0, 0.0, 0.0), normalize(right), dot(right, right) > 1e-6);
    var up = cross(facing, right);
    var long = width;
    if p.turn.z > 0.0 {
        // A spark is drawn out along the way it is going, as the eye sees it.
        let going = (particle_at(p, age + 0.01) - particle_at(p, age)) * 100.0;
        let across = going - facing * dot(going, facing);
        let speed = length(across);
        if speed > 1e-3 {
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
    let corner = select(fan + vertex % 3u, 0u, vertex % 3u == 0u);
    let round = (f32(corner) + 0.5) * PI * 0.25;
    // The octagon's corners are far enough out for its sides to clear the unit circle.
    let uv = vec2(cos(round), sin(round)) * 1.0824;
    let world = centre + right * (uv.x * long * 0.5) + up * (uv.y * width * 0.5);

    var out: Puff;
    out.clip = frame.view_proj[view] * vec4(world, 1.0);
    out.uv = uv;
    // It fades over its life, or holds through the first half of it; and one the eye is inside of
    // fades away, so that walking through smoke is not a wall across the whole view.
    let fade = select(1.0 - spent, min(1.0, 2.0 * (1.0 - spent)), p.kind.y > 0.5);
    let near = smoothstep(0.1 + 0.25 * width, 0.3 + 0.75 * width, away);
    out.colour = vec4(mix(p.born.rgb, p.dies.rgb, spent), p.born.a * fade * near);
    out.towards = vec3(dot(frame.towards.xyz, right), dot(frame.towards.xyz, up), dot(frame.towards.xyz, facing));
    let glow = p.dies.a;
    if glow > 0.0 {
        out.sunlight = vec3(0.0);
        out.fill = vec3(glow);
    } else {
        // Past the edge of the shadow map the light shines.
        let lit = (frame.shadow * vec4(centre, 1.0)).xyz;
        let edge = max(abs(lit.x), abs(lit.y));
        let shadowed = textureSampleCompareLevel(shadow_map, shadow_sampler, vec2(lit.x, -lit.y) * 0.5 + 0.5, lit.z);
        out.sunlight = frame.light.rgb * mix(shadowed, 1.0, smoothstep(0.85, 1.0, edge));
        out.fill = mix(frame.ground_fill.rgb, frame.sky_fill.rgb, 0.7);
    }
    let haze = 1.0 - exp(-away * frame.tint.w);
    // Light that is added fades into the haze, to nothing; smoke fades to the sky behind it.
    let behind = sky(vec3(normalize(reach.xz + vec2(1e-5, 0.0)), 0.0).xzy);
    out.horizon = vec4(select(behind, vec3(0.0), p.kind.z > 0.5), haze);
    out.look = vec4(p.kind.x, p.kind.z, p.rest.y, 0.0);
    return out;
}

// A pixel of a particle: how much of it is there by its shape, and its colour as a ball's would be
// against the light. The colour comes out multiplied by its opacity (`Blend::Multiplied`).
@fragment
fn particle_fs(in: Puff) -> @location(0) vec4<f32> {
    let out2 = dot(in.uv, in.uv);
    let out = sqrt(out2);
    var cover = smoothstep(1.0, 0.6, out);
    if in.look.x > 1.5 {
        let within = max(1.0 - out, 0.0);
        cover = within * within;
    } else if in.look.x > 0.5 {
        // A billow: lumps eat into its edge, each particle's its own.
        let lump = value(in.uv * 2.2 + in.look.z * 61.0);
        cover = smoothstep(1.0, 0.3, out + (lump - 0.5) * 0.7);
    }
    let n = vec3(in.uv, sqrt(max(1.0 - out2, 0.0)));
    let surface = in.colour.rgb * (in.sunlight * (dot(n, in.towards) * 0.5 + 0.5) + in.fill);
    let alpha = in.colour.a * cover;
    return vec4(tone(mix(surface, in.horizon.rgb, in.horizon.a)) * alpha, alpha * (1.0 - in.look.y));
}

struct Over {
    @builtin(position) clip: vec4<f32>,
    // The ray through this point of the screen, along the head's right, up and forward.
    @location(0) ray: vec3<f32>,
}

// One triangle over the whole screen, drawn last over everything.
@vertex
fn overlay_vs(@builtin(vertex_index) vertex: u32, @builtin(view_index) view: u32) -> Over {
    let at = vec2(f32((vertex << 1u) & 2u), f32(vertex & 2u)) * 2.0 - 1.0;
    var out: Over;
    out.clip = vec4(at, 0.5, 1.0);
    let ray = frame.sky_z[view].xyz + at.x * frame.sky_x[view].xyz + at.y * frame.sky_y[view].xyz;
    out.ray = vec3(dot(ray, frame.head[0].xyz), dot(ray, frame.head[1].xyz), dot(ray, frame.head[2].xyz));
    return out;
}

// `colour` at `alpha` laid over `under`, whose own alpha is how much of the view it hides so far.
fn laid(under: vec4<f32>, colour: vec3<f32>, alpha: f32) -> vec4<f32> {
    let a = clamp(alpha, 0.0, 1.0);
    let hidden = a + under.a * (1.0 - a);
    return vec4((colour * a + under.rgb * under.a * (1.0 - a)) / max(hidden, 1e-5), hidden);
}

// How far `p` is from the stroke from `a` to `b`.
fn stroke(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let along = clamp(dot(p - a, b - a) / dot(b - a, b - a), 0.0, 1.0);
    return length(p - a - (b - a) * along);
}

// Where the hit arcs ring the middle of the view, the tangent of the angle from straight ahead, and
// half of how wide each is round the ring, radians.
const ARC_RING = 0.4;
const ARC_HALF = 0.4;
// Where the count stands under the middle of the view, and half its height, tangents.
const COUNT_AT = vec2<f32>(0.0, -0.3);
const COUNT_HALF = 0.07;

@fragment
fn overlay_fs(in: Over) -> @location(0) vec4<f32> {
    // Where in the view this is: the tangents of the angles right of and above where the head
    // faces, the same place in both eyes.
    let at = in.ray.xy / max(in.ray.z, 1e-3);
    let r = length(at);
    var over = vec4(0.0);
    // The dark of the dead closes in from the rim and dims the middle.
    over = laid(over, vec3(0.05, 0.01, 0.01), frame.overlay.z * mix(0.5, 0.95, smoothstep(0.15, 0.85, r)));
    // A ghost's veil: pale and thin, thicker at the rim, red where it may not take shape.
    let veil = mix(vec3(0.72, 0.84, 1.0), vec3(0.85, 0.16, 0.1), frame.overlay_marks.z);
    over = laid(over, veil, frame.overlay.w * (0.07 + mix(0.35, 0.25, frame.overlay_marks.z) * smoothstep(0.3, 1.0, r)));
    // A hit taken, or the heart beating: red in from the rim.
    over = laid(over, vec3(0.7, 0.02, 0.02), frame.overlay.x * 0.8 * smoothstep(0.55, 1.2, r));
    // One's own blood: blots low in the view and out at its sides.
    let low = smoothstep(0.45, 0.9, r) * smoothstep(0.25, -0.35, at.y);
    if frame.overlay.y * low > 0.0 {
        let blots = smoothstep(0.58, 0.66, value(at * 13.0 + vec2(3.1, 7.7)));
        over = laid(over, vec3(0.32, 0.0, 0.0), frame.overlay.y * low * blots * 0.9);
    }
    // The arcs towards where harm came from: straight ahead is up, behind is down.
    let band = smoothstep(ARC_RING - 0.05, ARC_RING - 0.025, r) * smoothstep(ARC_RING + 0.05, ARC_RING + 0.025, r);
    if band > 0.0 && frame.arcs[0].y + frame.arcs[0].w + frame.arcs[1].y + frame.arcs[1].w + frame.arcs[2].y + frame.arcs[2].w > 0.0 {
        let bearing = atan2(at.x, at.y);
        for (var pair = 0; pair < 3; pair++) {
            let two = frame.arcs[pair];
            for (var which = 0; which < 2; which++) {
                let arc = select(two.xy, two.zw, which == 1);
                let off = abs(atan2(sin(bearing - arc.x), cos(bearing - arc.x)));
                over = laid(over, vec3(1.0, 0.12, 0.08), arc.y * band * smoothstep(ARC_HALF, ARC_HALF * 0.7, off));
            }
        }
    }
    // The mark of a shot that landed: four ticks round where the gun points, larger and red for a kill.
    let marked = at - frame.marks_at.xy;
    if frame.overlay_marks.x > 0.0 && length(marked) < 0.08 {
        let size = mix(1.0, 1.6, frame.overlay_marks.y);
        let p = abs(marked) / size;
        let along = (p.x + p.y) * 0.70710678;
        let across = abs(p.x - p.y) * 0.70710678;
        let tick = smoothstep(0.0035, 0.002, across) * smoothstep(0.012, 0.014, along) * smoothstep(0.036, 0.034, along);
        over = laid(over, mix(vec3(1.0), vec3(1.0, 0.15, 0.1), frame.overlay_marks.y), frame.overlay_marks.x * tick);
    }
    // The count: a digit of seven strokes.
    if frame.overlay_marks.w >= 0.0 {
        let p = (at - COUNT_AT) / COUNT_HALF;
        if abs(p.x) < 0.8 && abs(p.y) < 1.3 {
            // Which strokes each digit lights: the top, the two on the right from the top, the
            // bottom, the two on the left from the bottom, and the middle one, a bit each.
            var lit = array<u32, 10>(0x3fu, 0x06u, 0x5bu, 0x4fu, 0x66u, 0x6du, 0x7du, 0x07u, 0x7fu, 0x6fu);
            let strokes = lit[u32(clamp(frame.overlay_marks.w, 0.0, 9.0))];
            let w = 0.5;
            var ends = array<vec4<f32>, 7>(vec4(-w, 1.0, w, 1.0), vec4(w, 1.0, w, 0.0), vec4(w, 0.0, w, -1.0), vec4(-w, -1.0, w, -1.0), vec4(-w, -1.0, -w, 0.0), vec4(-w, 0.0, -w, 1.0), vec4(-w, 0.0, w, 0.0));
            var nearest = 1e9;
            for (var k = 0u; k < 7u; k++) {
                if (strokes & (1u << k)) != 0u {
                    nearest = min(nearest, stroke(p, ends[k].xy, ends[k].zw));
                }
            }
            over = laid(over, vec3(1.0, 0.95, 0.9), smoothstep(0.13, 0.09, nearest) * 0.9);
        }
    }
    if over.a < 0.004 {
        discard;
    }
    return over;
}

struct Penned {
    @builtin(position) clip: vec4<f32>,
    // Where this point is from the line's middle, along it and across it, metres.
    @location(0) local: vec2<f32>,
    // Half its length, its breadth, its radius and its hollow band.
    @location(1) @interpolate(flat) shape: vec4<f32>,
    @location(2) @interpolate(flat) colour: vec4<f32>,
    // What it shows (`Mark`'s `shape.w`) and what that carries.
    @location(3) @interpolate(flat) fill: vec4<f32>,
    @location(4) @interpolate(flat) kind: f32,
}

// A line of a panel: a box round it, two triangles, reaching a little past its edge for the edge to
// be smoothed in. A letter's or an icon's box is its cell, whose edge is already clear.
@vertex
fn hud_vs(@builtin(vertex_index) vertex: u32, @builtin(instance_index) index: u32, @builtin(view_index) view: u32) -> Penned {
    let mark = marks[index];
    let corner = array<vec2<f32>, 6>(vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(1.0, 1.0), vec2(-1.0, -1.0), vec2(1.0, 1.0), vec2(-1.0, 1.0))[vertex];
    let cell = mark.shape.w > 0.5 && mark.shape.w < 2.5;
    // Some two pixels at that distance, or more.
    let pad = select(max(length(mark.centre.xyz - frame.eye[view].xyz) * 0.003, 0.0002), 0.0, cell);
    let reach = vec2(mark.centre.w + mark.along.w + pad, mark.across.w + mark.along.w + pad);
    let local = corner * reach;
    let world = mark.centre.xyz + mark.along.xyz * local.x + mark.across.xyz * local.y;
    var out: Penned;
    out.clip = frame.view_proj[view] * vec4(world, 1.0);
    out.local = local;
    out.shape = vec4(mark.centre.w, mark.across.w, mark.along.w, mark.shape.x);
    out.colour = mark.colour;
    out.fill = mark.fill;
    out.kind = mark.shape.w;
    return out;
}

// The paper the map is drawn on where it has no tile (the importer's `LAND`, #e9e5d9), linear.
const PAPER = vec3<f32>(0.820, 0.789, 0.701);

// A scope's lens with nothing drawn behind it: dark glass, linear.
const LENS_DARK = vec3<f32>(0.004, 0.006, 0.008);

// How much of a pixel the line covers, from how far it is from the line's edge (negative inside),
// and what it shows there. Everything is read whatever the line shows, as a pixel's neighbours' rates
// of change are only known so.
@fragment
fn hud_fs(in: Penned) -> @location(0) vec4<f32> {
    let q = abs(in.local) - in.shape.xy;
    var edge = length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0) - in.shape.z;
    if in.shape.w > 0.0 {
        edge = abs(edge + in.shape.w * 0.5) - in.shape.w * 0.5;
    }
    let pixel = max(length(fwidth(in.local)) * 0.7, 1e-6);
    let cover = clamp(0.5 - edge / pixel, 0.0, 1.0);

    // A letter or an icon: its cell, across the box.
    let across = clamp(in.local / max(in.shape.xy, vec2(1e-6)) * 0.5 + 0.5, vec2(0.0), vec2(1.0));
    let at = mix(in.fill.xy, in.fill.zw, vec2(across.x, 1.0 - across.y));
    let texel = textureSampleGrad(atlas, ground_sampler, at, dpdx(at), dpdy(at));
    // A letter's edge is where its distance is a half, smoothed over a pixel's change of it.
    let letter = clamp((texel.a - 0.5) / max(fwidth(texel.a), 1e-4) + 0.5, 0.0, 1.0);
    let picture = vec4(pow(texel.rgb / max(texel.a, 1e-4), vec3(2.2)), texel.a);

    // The map: the world's point under this one, the tile it is in, and its layer of `map_tiles`.
    let world = in.fill.xy + in.local.x * in.fill.zw + in.local.y * vec2(in.fill.w, -in.fill.z);
    let tiles = (world - frame.map.xy) / max(frame.map.z, 1.0);
    let tile = floor(tiles);
    let off = tile - frame.map_tiles.xy;
    let wrapped = vec2<i32>(tile - 3.0 * floor(tile / 3.0));
    let layer = wrapped.x + 3 * wrapped.y;
    let held = all(abs(off) <= vec2(1.0)) && ((u32(frame.map.w) >> u32(layer)) & 1u) == 1u;
    let ground = textureSampleGrad(map_tiles, ground_sampler, tiles - tile, layer, dpdx(tiles), dpdy(tiles)).rgb;
    let map = select(PAPER, ground, held);

    // A scope's lens: its picture across the disc, the top of it up the panel, darker towards the rim
    // as a lens is; dark glass when no scope was drawn this frame.
    let disc = in.local / max(in.shape.z, 1e-6);
    let through = textureSampleLevel(scope_picture, ground_sampler, disc * vec2(0.5, -0.5) + 0.5, 0.0).rgb;
    let rim = 1.0 - 0.92 * smoothstep(0.78, 1.0, length(disc));
    let lens = mix(LENS_DARK, through, frame.scope.x) * rim;

    if in.kind > 3.5 {
        return vec4(lens * in.colour.rgb, in.colour.a * cover);
    }
    if in.kind > 2.5 {
        return vec4(map * in.colour.rgb, in.colour.a * cover);
    }
    if in.kind > 1.5 {
        return vec4(picture.rgb * in.colour.rgb, picture.a * in.colour.a);
    }
    if in.kind > 0.5 {
        return vec4(in.colour.rgb, in.colour.a * letter);
    }
    return vec4(in.colour.rgb, in.colour.a * cover);
}

// Damage drawn on a body's own surface (the browser's `scars.wgsl.ts`, VEHICLES.md#scars-and-the-blow): each of its
// scars is a point in its shape's frame with a reach, the way the round came and a style, and what a
// pixel shows is worked out from them here, so the marks move with the part and bend its light. The
// dents are in the shading alone: the vertices are not pressed in.

// A hole's black middle and its tempered ring's outer edge, in the scar's reach.
const SCAR_HOLE_R = 0.3;
const SCAR_TEMPER_R = 0.72;
// How far soot reaches, in the scar's reach, and how much further upward.
const SCAR_SOOT_R = 2.1;
const SCAR_SOOT_RISE = 1.6;
// A gouge's length and width, in the scar's reach.
const SCAR_GOUGE_LONG = 3.2;
const SCAR_GOUGE_WIDE = 0.28;
// The raised lip round a dent: its height as a share of the depth, where it peaks and how wide it
// is, in the reach.
const SCAR_LIP = 0.22;
const SCAR_LIP_AT = 1.08;
const SCAR_LIP_WIDE = 0.2;
// Blood, in the scar's reach: the splat's middle, how many spikes it throws, how wide one is at its
// root, how far apart the runs down the face may start, and the longest of them.
const SCAR_BLOOD_CORE = 0.42;
const SCAR_BLOOD_RAYS = 13.0;
const SCAR_BLOOD_WIDE = 0.07;
const SCAR_BLOOD_RUN_EVERY = 0.13;
const SCAR_BLOOD_RUN_LONG = 2.3;
// Seconds a hot scar takes to cool from white-orange to dark.
const SCAR_COOL = 7.0;
const STYLE_DENT = 1u;
const STYLE_HOLE = 2u;
const STYLE_GOUGE = 4u;
const STYLE_SOOT = 8u;
const STYLE_HOT = 16u;
const STYLE_BLOOD = 64u;

// A point's own number from 0 to 1, steady on the surface so soot and chips never shimmer: an
// integer hash (PCG).
fn scar_hash(p: vec3<f32>) -> f32 {
    var v = vec3<u32>(vec3<i32>(p) + vec3(32768));
    v = v * 1664525u + 1013904223u;
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    v ^= v >> vec3(16u);
    v.x += v.y * v.z;
    return f32(v.x >> 8u) / 16777216.0;
}

fn scar_noise(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let t = fract(p);
    let u = t * t * (3.0 - 2.0 * t);
    let a = mix(mix(scar_hash(i), scar_hash(i + vec3(1.0, 0.0, 0.0)), u.x), mix(scar_hash(i + vec3(0.0, 1.0, 0.0)), scar_hash(i + vec3(1.0, 1.0, 0.0)), u.x), u.y);
    let b = mix(mix(scar_hash(i + vec3(0.0, 0.0, 1.0)), scar_hash(i + vec3(1.0, 0.0, 1.0)), u.x), mix(scar_hash(i + vec3(0.0, 1.0, 1.0)), scar_hash(i + vec3(1.0, 1.0, 1.0)), u.x), u.y);
    return mix(a, b, u.z);
}

struct ScarLook {
    // The height's gradient in the shape's frame: the normal is tipped against it.
    slope: vec3<f32>,
    // How much of the light reaches into the dents (1 all of it).
    shade: f32,
    // Soot (darkens), char (near black), bare metal and the hole itself, each 0 to 1.
    soot: f32,
    char: f32,
    bare: f32,
    hole: f32,
    // Blood thrown onto it, 0 to 1.
    blood: f32,
    // The tempered ring's colour round a hole and how much of it shows.
    temper: vec3<f32>,
    temper_amount: f32,
    // A fresh hit's glow, linear, bright enough to burn towards white.
    heat: vec3<f32>,
}

// The colours steel takes as it is heated, from the coolest (straw) out from a hole to the hottest
// (blue) by it.
fn scar_temper(t: f32) -> vec3<f32> {
    let straw = vec3(0.7, 0.55, 0.25);
    let bronze = vec3(0.5, 0.26, 0.11);
    let purple = vec3(0.3, 0.12, 0.36);
    let blue = vec3(0.1, 0.2, 0.48);
    if t < 0.33 {
        return mix(blue, purple, t / 0.33);
    }
    if t < 0.66 {
        return mix(purple, bronze, (t - 0.33) / 0.33);
    }
    return mix(bronze, straw, (t - 0.66) / 0.34);
}

// What `count` scars from `first` and a grime of `grime` do at `p` in the shape's frame, on a face
// with the unit normal `n` there, where `up` is the world's up there.
fn scar_look(first: u32, count: u32, grime: f32, p: vec3<f32>, n: vec3<f32>, up: vec3<f32>) -> ScarLook {
    var look = ScarLook(vec3(0.0), 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, vec3(0.0), 0.0, vec3(0.0));
    // Up along the face, for soot that rises; and the face's own noise at two sizes, worked out
    // only where a scar or the grime reaches.
    let rise = up - n * dot(up, n);
    var noisy = false;
    var lo = 0.5;
    var hi = 0.5;
    for (var i = first; i < first + count; i++) {
        let scar = scars[i];
        let r = scar.at.w;
        let q = p - scar.at.xyz;
        let d2 = dot(q, q);
        let reach = r * max(SCAR_SOOT_R + SCAR_SOOT_RISE, SCAR_GOUGE_LONG);
        if r <= 0.0 || d2 >= reach * reach {
            continue;
        }
        if !noisy {
            noisy = true;
            lo = scar_noise(p * 1.7);
            hi = scar_noise(p * 4.0);
        }
        let dir = scar.way.xyz;
        let style = u32(scar.look.x);
        let d = sqrt(d2);
        let s = d / r;
        // The dent: a bowl pressed in to its depth with a lip pushed up round it.
        if (style & STYLE_DENT) != 0u && s < SCAR_LIP_AT + 3.0 * SCAR_LIP_WIDE {
            let k = max(0.0, 1.0 - s * s);
            let bowl = scar.look.z * 4.0 * k * s;
            let x = (s - SCAR_LIP_AT) / SCAR_LIP_WIDE;
            let lip = -scar.look.z * SCAR_LIP * exp(-x * x) * 2.0 * x / SCAR_LIP_WIDE;
            look.slope += q / max(d * r, 1e-5) * (bowl + lip);
            look.shade *= 1.0 - 0.45 * k * k;
            // Paint flakes off round its rim, down to the metal.
            look.bare = max(look.bare, step(0.68, hi) * smoothstep(1.5, 0.9, s) * smoothstep(0.5, 0.85, s));
        }
        if (style & STYLE_SOOT) != 0u {
            // Soot reaches further up the face than down it, ragged at its edge.
            let above = max(0.0, dot(q, rise));
            let spread = length(q - rise * above * (SCAR_SOOT_RISE / (SCAR_SOOT_R + SCAR_SOOT_RISE))) / (r * SCAR_SOOT_R);
            let soot = (1.0 - smoothstep(0.2, 1.0, spread + (lo - 0.5) * 0.45)) * mix(0.7, 1.0, hi);
            look.soot = max(look.soot, soot * 0.85);
            look.char = max(look.char, 0.75 * (1.0 - smoothstep(0.06, 0.3, spread + (hi - 0.5) * 0.12)));
        }
        if (style & STYLE_HOLE) != 0u {
            let edge = (lo - 0.5) * 0.06;
            let hole = 1.0 - smoothstep(SCAR_HOLE_R - 0.03, SCAR_HOLE_R + 0.01, s + edge);
            look.hole = max(look.hole, hole);
            // The tempered ring: hottest (blue) by the hole, straw at its edge.
            let t = clamp((s - SCAR_HOLE_R) / (SCAR_TEMPER_R - SCAR_HOLE_R) + (lo - 0.5) * 0.3, 0.0, 1.0);
            let ring = (1.0 - hole) * (1.0 - smoothstep(0.75, 1.0, t)) * step(SCAR_HOLE_R, s + edge);
            if ring > look.temper_amount {
                look.temper = scar_temper(t);
                look.temper_amount = ring * 0.9;
            }
        }
        if (style & STYLE_GOUGE) != 0u {
            // Along the way the round went over the face, and across it.
            let way = dir - n * dot(dir, n);
            let wl = length(way);
            if wl > 1e-3 {
                let t = way / wl;
                let along = dot(q, t) / r;
                let across = dot(q, cross(n, t)) / r;
                // Widest just past where it struck, narrowing to its end.
                let shape = smoothstep(-0.3, 0.1, along) * (1.0 - smoothstep(SCAR_GOUGE_LONG * 0.6, SCAR_GOUGE_LONG, along));
                let wide = SCAR_GOUGE_WIDE * mix(1.0, 0.35, clamp(along / SCAR_GOUGE_LONG, 0.0, 1.0)) * mix(0.8, 1.2, lo);
                let groove = shape * (1.0 - smoothstep(wide * 0.6, wide, abs(across)));
                // Fine lines torn along it.
                let lines = 0.6 + 0.4 * sin(across * 90.0 + hi * 3.0);
                look.bare = max(look.bare, groove * lines);
                look.soot = max(look.soot, shape * (1.0 - smoothstep(wide, wide * 2.4, abs(across))) * 0.35);
                look.shade *= 1.0 - 0.3 * groove;
            }
        }
        if (style & STYLE_BLOOD) != 0u {
            // In the face's own plane, against the way the spray went over it.
            let qp = q - n * dot(q, n);
            let dp = length(qp) / r;
            let side = normalize(cross(n, select(vec3(1.0, 0.0, 0.0), vec3(0.0, 1.0, 0.0), abs(n.y) < 0.9)));
            let seed = scar.way.w;
            let thrown = dir - n * dot(dir, n);
            let lean = clamp(length(thrown) * 1.5, 0.0, 1.0);
            let t = select(side, thrown / max(length(thrown), 1e-4), lean > 0.15);
            let b = cross(n, t);
            let along = dot(qp, t) / r;
            let athwart = dot(qp, b) / r;
            // The middle: a ragged blob, drawn out a little the way it was thrown.
            let blob = length(vec2((along - 0.2 * lean) / (1.0 + 0.7 * lean), athwart));
            var blood = 1.0 - smoothstep(SCAR_BLOOD_CORE * 0.8, SCAR_BLOOD_CORE, blob + (lo - 0.5) * 0.3 + (hi - 0.5) * 0.12);
            // Spikes out of it at their own bearings, longest the way it was thrown, each with a
            // drop at its end.
            let bearing = atan2(athwart, along);
            let turn = (bearing / 6.2831853 + 0.5) * SCAR_BLOOD_RAYS + seed * SCAR_BLOOD_RAYS;
            let cell = floor(turn);
            let pick = scar_hash(vec3(cell, seed * 41.0, 5.0));
            let runs = mix(0.55, 1.25, pick) * (1.0 + lean * max(0.0, cos(bearing)) * 1.1);
            let across = dp * abs(fract(turn) - 0.5) * 6.2831853 / SCAR_BLOOD_RAYS;
            let wide = SCAR_BLOOD_WIDE * max(0.15, 1.0 - dp / runs);
            let spike = (1.0 - smoothstep(wide * 0.5, wide, across)) * (1.0 - smoothstep(runs * 0.85, runs, dp)) * step(0.35, pick);
            let drop = (1.0 - smoothstep(0.045, 0.07, length(vec2(dp - runs * 1.12, across)))) * step(0.5, pick);
            blood = max(blood, max(spike, drop));
            // Runs down the face from the splat's lower edge, where the face is not lying flat.
            let fall = length(rise);
            if fall > 0.3 {
                let down = -rise / fall;
                let sideways = cross(n, down);
                let x = dot(qp, sideways) / r;
                let y = dot(qp, down) / r;
                let column = floor(x / SCAR_BLOOD_RUN_EVERY);
                let k = scar_hash(vec3(column, seed * 67.0, 17.0));
                let middle = (column + 0.5 + (scar_hash(vec3(column, seed * 31.0, 19.0)) - 0.5) * 0.5) * SCAR_BLOOD_RUN_EVERY;
                let long = mix(0.5, SCAR_BLOOD_RUN_LONG, k * k) * fall;
                let width = 0.022 * (1.0 + 0.8 * smoothstep(long * 0.8, long, y));
                let run = (1.0 - smoothstep(width * 0.6, width, abs(x - middle))) * step(0.0, y) * (1.0 - smoothstep(long * 0.97, long, y)) * step(0.45, k) * step(abs(middle), SCAR_BLOOD_CORE * 0.8);
                blood = max(blood, run);
            }
            look.blood = max(look.blood, blood);
        }
        if (style & STYLE_HOT) != 0u {
            let age = scar.look.y;
            if age >= 0.0 && age < SCAR_COOL {
                let cool = age / SCAR_COOL;
                let glow = exp(-s * s * 9.0) * (1.0 - cool) * (1.0 - cool);
                // White-orange to deep red as it cools.
                let tint = mix(vec3(4.0, 1.4, 0.35), vec3(1.2, 0.12, 0.02), sqrt(cool));
                look.heat += tint * glow * mix(0.8, 1.2, hi);
            }
        }
    }
    // A battered vehicle's grime, all over its parts.
    if grime <= 0.0 {
        return look;
    }
    if !noisy {
        lo = scar_noise(p * 1.7);
        hi = scar_noise(p * 4.0);
    }
    look.soot = max(look.soot, grime * smoothstep(0.35, 0.8, lo) * 0.6);
    look.bare = max(look.bare, grime * step(0.86, hi) * 0.6);
    return look;
}

// The clouds' own work, before the frame's passes (`Engine::record`): the cloud field worked out from
// the cloud map in four steps, one a frame, and the clouds traced into the panorama a strip a frame.
// It is the browser's (`passes/sky.ts` and `materials/sky.wgsl.ts`), where every pixel of sky traces
// its own ray.

// Texels a side of the cloud map's top level.
const CLOUD_MAP_SIZE = 256.0;
// Metres above the world's zero at which the thin, streaked cirrus lies, and the metres its streaks
// span before they repeat.
const CIRRUS_HEIGHT = 8000.0;
const CIRRUS_TILE = 12000.0;
// The most steps a ray takes through the cloud layer, each as far as the field says the nearest cloud is.
const CLOUD_STEPS = 10u;
// Twice the cloud layer's height over the radius of the world it curves round: a world much smaller
// than the Earth, so the clouds bow down to the horizon some 40 km out.
const CLOUD_CURVE = 0.0045;
// The clouds' brightness past which their glare is held back, and how far above it they may still rise.
const CLOUD_KNEE = 1.0;
const CLOUD_ROOM = 0.45;
const LUMA = vec3<f32>(0.2126, 0.7152, 0.0722);
// The least a cloud is thick, metres: a wisp outside the smoothed cover still has a body.
const CLOUD_WISP = 40.0;
// Seconds over which the clouds' shapes come round to where they began (`clouds::CYCLE`).
const CLOUD_CYCLE = 3600.0;
// How far the slow noise warps the broad cover, a share of the tile; how far it lifts or sinks the
// cover, on its 0 to 1 scale, so clouds form and melt; and how far the fine detail does, which frays
// their edges.
const CLOUD_WARP = 0.035;
const CLOUD_LIFE = 0.3;
const CLOUD_FINE = 0.14;
// The share of the sky the field's clouds cover is the cover raised to this: the domes' sides, seen
// toward the horizon, fill in more of the sky than the cover alone.
const CLOUD_SHARE = 1.4;
// The taps either side of a texel that the density is smoothed over, and the texels between them:
// a square some 280 m across.
const SMOOTH_TAPS = 3;
const SMOOTH_STRIDE = 4;
// The texels either side a slope of the field is taken over, and the farthest distance kept, metres.
const SLOPE_SPAN = 6;
const CLOUD_FAR = 900.0;

// An offset going round a circle of `radius` (a share of the tile) `turns` whole times a cycle, from `phase`.
fn swirl(turns: f32, phase: f32, radius: f32) -> vec2<f32> {
    let a = 2.0 * PI * turns * frame.cloud_light.w / CLOUD_CYCLE + phase;
    return vec2(cos(a), sin(a)) * radius;
}

fn cloud_slow(uv: vec2<f32>) -> f32 {
    return textureSampleLevel(cloud_map, cloud_sampler, uv, 0.0).b;
}

// The cover's density over one tile at this moment: the broad cover warped by the slow noise, its
// warp turning with the clock, and lifted or sunk where two copies of the slow noise turning against
// each other agree, so clouds form, swell and melt away; the fine detail frays it.
@compute @workgroup_size(8, 8)
fn cloud_density_cs(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = textureDimensions(cloud_density);
    if id.x >= size.x || id.y >= size.y {
        return;
    }
    let uv = (vec2<f32>(id.xy) + 0.5) / vec2<f32>(size);
    let warp = vec2(cloud_slow(uv + swirl(2.0, 0.0, 0.21)), cloud_slow(uv + swirl(3.0, 1.7, 0.17) + vec2(0.5, 0.25))) - 0.5;
    let broad = textureSampleLevel(cloud_map, cloud_sampler, uv + warp * CLOUD_WARP, 0.0).r;
    let grow = cloud_slow(uv * 2.0 + swirl(3.0, 0.4, 0.3)) + cloud_slow(uv * 2.0 - swirl(2.0, 2.1, 0.3) + vec2(0.31, 0.17)) - 1.0;
    // The fine detail, warped three times as hard as it is three times as fine.
    let fine = textureSampleLevel(cloud_map, cloud_sampler, uv * 3.0 + vec2(0.37, 0.71) + warp * CLOUD_WARP * 3.0, 0.0).g;
    textureStore(cloud_density, vec2<i32>(id.xy), vec4(broad + grow * CLOUD_LIFE + (fine - 0.5) * CLOUD_FINE, 0.0, 0.0, 1.0));
}

// `p` wrapped onto a grid `size` texels a side.
fn wrapped(p: vec2<i32>, size: vec2<i32>) -> vec2<i32> {
    return (p % size + size) % size;
}

// The density smoothed along x, and then that along z: together a square of taps, from which the
// clouds' domes rise. The fine detail frays a cloud's outline, but a dome over it would stand in
// spikes like a range of mountains.
@compute @workgroup_size(8, 8)
fn cloud_across_cs(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = vec2<i32>(textureDimensions(cloud_across));
    if i32(id.x) >= size.x || i32(id.y) >= size.y {
        return;
    }
    var sum = 0.0;
    for (var i = -SMOOTH_TAPS; i <= SMOOTH_TAPS; i++) {
        sum += textureLoad(cloud_density, wrapped(vec2<i32>(id.xy) + vec2(i * SMOOTH_STRIDE, 0), size)).r;
    }
    textureStore(cloud_across, vec2<i32>(id.xy), vec4(sum / f32(2 * SMOOTH_TAPS + 1), 0.0, 0.0, 1.0));
}

@compute @workgroup_size(8, 8)
fn cloud_smooth_cs(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = vec2<i32>(textureDimensions(cloud_smooth));
    if i32(id.x) >= size.x || i32(id.y) >= size.y {
        return;
    }
    var sum = 0.0;
    for (var i = -SMOOTH_TAPS; i <= SMOOTH_TAPS; i++) {
        sum += textureLoad(cloud_across, wrapped(vec2<i32>(id.xy) + vec2(0, i * SMOOTH_STRIDE), size)).r;
    }
    textureStore(cloud_smooth, vec2<i32>(id.xy), vec4(sum / f32(2 * SMOOTH_TAPS + 1), 0.0, 0.0, 1.0));
}

// How far inside a cloud's edge a point is where the density is `n` and climbs by `slope` a metre,
// metres: the density's height over the edge at the present cover, divided by its slope. For noise
// evened out as the cover is, that reads true near an edge.
fn cloud_inside(n: f32, slope: vec2<f32>) -> f32 {
    return clamp((n - (1.0 - pow(frame.clouds.x, CLOUD_SHARE))) / max(length(slope), 1e-6), -CLOUD_FAR, CLOUD_FAR);
}

// The cloud field's top level, from the density and the density smoothed.
@compute @workgroup_size(8, 8)
fn cloud_shape_cs(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = vec2<i32>(textureDimensions(cloud_density));
    let p = vec2<i32>(id.xy);
    if p.x >= size.x || p.y >= size.y {
        return;
    }
    let dx = vec2(SLOPE_SPAN, 0);
    let dz = vec2(0, SLOPE_SPAN);
    // Across twice the span, in metres.
    let run = 2.0 * f32(SLOPE_SPAN) * CLOUD_TILE / f32(size.x);
    let smooth_slope = vec2(
        textureLoad(cloud_smooth, wrapped(p + dx, size)).r - textureLoad(cloud_smooth, wrapped(p - dx, size)).r,
        textureLoad(cloud_smooth, wrapped(p + dz, size)).r - textureLoad(cloud_smooth, wrapped(p - dz, size)).r,
    ) / run;
    let slope = vec2(
        textureLoad(cloud_density, wrapped(p + dx, size)).r - textureLoad(cloud_density, wrapped(p - dx, size)).r,
        textureLoad(cloud_density, wrapped(p + dz, size)).r - textureLoad(cloud_density, wrapped(p - dz, size)).r,
    ) / run;
    let steep = length(smooth_slope);
    var into = vec2(0.0);
    if steep > 1e-7 {
        into = smooth_slope / steep;
    }
    textureStore(cloud_shape, p, vec4(cloud_inside(textureLoad(cloud_smooth, p).r, smooth_slope), cloud_inside(textureLoad(cloud_density, p).r, slope), into));
}

// `c` with its brightest channel above `knee` eased toward at most `knee + room`, keeping its hue.
fn soft_cap(c: vec3<f32>, knee: f32, room: f32) -> vec3<f32> {
    let l = max(c.r, max(c.g, c.b));
    if l <= knee {
        return c;
    }
    return c * (knee + room * (1.0 - exp(-(l - knee) / room))) / l;
}

// How grey the cloud cover makes the whole sky, 0 to 1.
fn overcast() -> f32 {
    return smoothstep(0.5, 0.92, frame.clouds.x) * 0.95;
}

// The shape the clouds take at the present cover: towering fair-weather cumulus with crisp edges
// under a light cover, broad stratocumulus as it fills, a flat soft overcast past it.
struct CloudForm {
    // How high the thickest cloud rises above the layer's flat base, metres.
    height: f32,
    // How far in from its edge a cloud reaches that height, metres: its dome's breadth.
    reach: f32,
    // How soft its edge is, metres.
    soft: f32,
}

fn cloud_form() -> CloudForm {
    let t = smoothstep(0.35, 0.85, frame.clouds.x);
    return CloudForm(mix(600.0, 150.0, t), mix(750.0, 1500.0, t), cloud_soft());
}

// How high the cloud stands above the base, metres, `s` metres in from its edge: a dome a quarter of
// an ellipse across, standing up steeply from its edge and rounding over on top, as a cumulus does.
fn cloud_top(s: f32, form: CloudForm) -> f32 {
    let x = 1.0 - clamp(s / form.reach, 0.0, 1.0);
    return form.height * sqrt(1.0 - x * x);
}

// How far in from its edge the dome stands `y` metres above the base (`cloud_top` backwards), metres.
fn cloud_inset(y: f32, form: CloudForm) -> f32 {
    let k = min(y / form.height, 1.0);
    return form.reach * (1.0 - sqrt(1.0 - k * k));
}

// How far across a point `y` metres above the base is from the surface of the cloud the field's `c`
// describes, metres, negative outside: under the dome over the smoothed cover, and near the base
// inside the detailed outline, which higher up gives way to the dome.
fn cloud_gap(c: vec4<f32>, y: f32, form: CloudForm) -> f32 {
    let dome = max(c.r - cloud_inset(y, form), (CLOUD_WISP - y) * 3.0);
    return min(c.g + y * 2.0, dome);
}

// How much faster than the ray runs across the layer the gap to the surface can close as it climbs
// at `rate` metres a metre from `y` metres up: the dome draws in toward its top.
fn cloud_closing(y: f32, rate: f32, form: CloudForm) -> f32 {
    let k = min(y / form.height, 0.97);
    let inward = form.reach / form.height * k / sqrt(1.0 - k * k);
    return 1.0 + rate * max(inward, 3.0);
}

// Where the clouds are seen from in the world, metres: the left eye's place.
fn cloud_eye() -> vec3<f32> {
    return frame.eye[0].xyz + frame.origin.xyz;
}

// How far along `dir` the eye meets the cloud layer, metres, bowed over a small world.
fn cloud_distance(dir: vec3<f32>) -> f32 {
    let h = max(CLOUD_HEIGHT - cloud_eye().y, 50.0);
    let mu = max(dir.y, 0.0);
    return 2.0 * h / (mu + sqrt(mu * mu + CLOUD_CURVE));
}

// Where along the cloud map `dir` meets the layer, in texels of its top level.
fn cloud_texel(dir: vec3<f32>) -> vec2<f32> {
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
fn cloud_layer(dir: vec3<f32>, lod: f32, behind: vec3<f32>) -> vec4<f32> {
    if dir.y <= 0.0 {
        return vec4(0.0);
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
    var across = vec2(0.0);
    if level > 1e-5 {
        across = dir.xz / level;
    }
    let rate = climb / max(level, 1e-5);

    var run = 0.0;
    var best = -1e9;
    var hit_run = 0.0;
    var hit = vec4(0.0, -1e3, 0.0, 0.0);
    for (var i = 0u; i < CLOUD_STEPS; i++) {
        let y = run * rate;
        if y > form.height {
            break;
        }
        let c = cloud_at(base + across * run, field_lod);
        let g = cloud_gap(c, y, form);
        if g > best {
            best = g;
            hit_run = run;
            hit = c;
        }
        if g > 0.0 {
            break;
        }
        // On by the distance to the surface, a little short of it, as the surface draws in while the ray climbs.
        run += max(-g * 0.8 / cloud_closing(y, rate, form), 15.0);
    }
    let alpha = smoothstep(-2.0 * soft, 0.0, best);
    if alpha <= 0.002 {
        return vec4(0.0);
    }
    let hit_y = hit_run * rate;

    let s = max(hit.r, 0.0);
    let top = max(cloud_top(s, form), CLOUD_WISP);
    // Seen from under it, the flat base; from afar, the dome over it, rounding off toward the edge.
    let under = 1.0 - smoothstep(0.0, form.height * 0.12, hit_y);
    let into = hit.ba;
    let x = 1.0 - clamp(s / form.reach, 0.0, 1.0);
    let slope = clamp(form.height / form.reach * x / sqrt(max(1.0 - x * x, 1e-4)), 0.0, 6.0);
    let dome = normalize(vec3(-into.x * slope, 1.0, -into.y * slope));
    let normal = normalize(mix(dome, vec3(0.0, -1.0, 0.0), under));

    let sun = frame.sun.xyz;
    var sun_flat = vec2(0.0);
    if dot(sun.xz, sun.xz) > 1e-6 {
        sun_flat = normalize(sun.xz);
    }
    let sun_climb = sun.y / max(length(sun.xz), 0.05);
    let at = base + across * hit_run;
    // Light from above comes down through the cloud over the point; light from the side is cut off
    // by the clouds standing between it and the sun.
    let through = max(top - hit_y, 0.0) / max(sun.y, 0.15);
    var blocked = 0.0;
    for (var j = 1u; j <= 2u; j++) {
        let d = f32(j) * f32(j) * 140.0;
        let c = cloud_at(at + sun_flat * d, field_lod);
        blocked += clamp((cloud_top(c.r, form) - hit_y - d * sun_climb) / form.height, 0.0, 1.0);
    }
    // How low the sun is: the glow of a sunset.
    let low = 1.0 - smoothstep(0.04, 0.4, sun.y);
    // A low sun shines in under the layer and lights the bases, the thin edges most, which glow.
    let glow = low * under * mix(0.3, 0.95, exp(-max(hit.g, 0.0) / 250.0));
    let reach = max(exp(-through / 700.0) * exp(-blocked * 1.2), glow);
    // Light scattered on and on through the cloud keeps a thick one from going black.
    let deep = exp(-through / 2500.0);
    // Under an overcast the light is spread flat through the whole layer.
    let facing = mix(mix(0.35 + 0.65 * max(dot(normal, sun), 0.0), 0.7, under), 0.65, overcast());
    let nu = max(dot(dir, sun), 0.0);
    // Light scattered forward through a thin edge: the silver lining toward the sun.
    let edge = exp(-max(hit.g, 0.0) / 45.0);
    let lining = 1.0 + edge * (1.8 * pow(nu, 12.0) + 0.6 * pow(nu, 3.0));
    // A thin edge seen with the sun behind the eye scatters little back at it: the dark rim round a lit cloud.
    let powder = 1.0 - 0.35 * edge * (1.0 - nu) * (1.0 - under);
    let lit = (reach * facing + 0.4 * deep) * lining * powder;
    // A little less saturated than the light itself: a red sun makes pink and orange clouds, not pure red ones.
    let light = mix(vec3(dot(frame.cloud_light.rgb, LUMA)), frame.cloud_light.rgb, 0.82);
    let sunlight = light * lit * (1.0 + 0.5 * low);
    // The browser's light is this one times pi.
    let moonlight = frame.light.rgb * PI * frame.moon.w * 0.35 * (reach * facing + 0.2);
    // The sky lights the tops more than the bases, which see the darker ground.
    let ambient = (air(vec3(0.0, 1.0, 0.0)) * 1.1 + frame.night.rgb * 1.5) * mix(0.62, 1.08, normal.y * 0.5 + 0.5);
    var c = sunlight + moonlight + ambient;
    // Overcast is a flat grey, darker where it is thick.
    let thick = clamp(top / form.height, 0.0, 1.0);
    c = mix(c, vec3(dot(c, LUMA)), overcast() * 0.9) * (1.0 - overcast() * (0.25 + 0.2 * thick));
    // Bright edges round the sun are held back, so they glow without flooding the picture.
    c = soft_cap(c, CLOUD_KNEE, CLOUD_ROOM);
    // Far ones sink into the haze along the horizon.
    let far = smoothstep(4000.0, 60000.0, t);
    c = mix(c, behind, far * 0.8);
    return vec4(c, alpha * mix(1.0, 0.55, far) * smoothstep(0.0, 0.04, dir.y));
}

// The thin cirrus high above the cloud layer along `dir`: colour and cover. Streaks drawn out along
// the wind aloft, in patches, most in fair weather and gone under an overcast.
fn cirrus_layer(dir: vec3<f32>, lod: f32, behind: vec3<f32>) -> vec4<f32> {
    let amount = 1.0 - smoothstep(0.5, 0.85, frame.clouds.x);
    if dir.y <= 0.0 || amount <= 0.0 {
        return vec4(0.0);
    }
    let eye = cloud_eye();
    let h = max(CIRRUS_HEIGHT - eye.y, 500.0);
    let mu = dir.y;
    let t = 2.0 * h / (mu + sqrt(mu * mu + CLOUD_CURVE * h / CLOUD_HEIGHT));
    let p = eye.xz + dir.xz * t;
    let wind = frame.cirrus.zw;
    let q = vec2(dot(p, wind), dot(p, vec2(-wind.y, wind.x))) + frame.cirrus.xy;
    // The cloud map's level here from the cumulus's: further off, and on a tile twice the size.
    let level = clamp(lod + log2(t / max(cloud_distance(dir), 1.0)) - 1.0, 0.0, 7.0);
    let streak = textureSampleLevel(cloud_map, cloud_sampler, q / CIRRUS_TILE, level).a;
    let patches = textureSampleLevel(cloud_map, cloud_sampler, q / CIRRUS_TILE * 0.5 + vec2(0.13, 0.61), level + 1.0).b;
    let a = smoothstep(0.52, 0.85, streak) * smoothstep(0.35, 0.7, patches) * amount * 0.55;
    if a <= 0.002 {
        return vec4(0.0);
    }
    let nu = max(dot(dir, frame.sun.xyz), 0.0);
    let light = mix(vec3(dot(frame.cloud_light.rgb, LUMA)), frame.cloud_light.rgb, 0.9);
    let ambient = air(vec3(0.0, 1.0, 0.0)) * 1.2 + frame.night.rgb * 1.5;
    // Ice crystals: bright, and brighter still near the sun.
    var c = light * (0.8 + 1.2 * pow(nu, 6.0)) + ambient + frame.light.rgb * PI * frame.moon.w * 0.3;
    c = soft_cap(c, CLOUD_KNEE, CLOUD_ROOM);
    let far = smoothstep(8000.0, 90000.0, t);
    c = mix(c, behind, far * 0.85);
    return vec4(c, a * (1.0 - far * 0.7) * smoothstep(0.0, 0.06, dir.y));
}

// A strip of the panorama: the cirrus and over it the cloud layer, along each texel's way.
@compute @workgroup_size(8, 8)
fn cloud_view_cs(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = textureDimensions(cloud_view);
    let at = vec2(id.x, id.y + u32(frame.cloud_work.x));
    if at.x >= size.x || at.y >= size.y {
        return;
    }
    let texel_size = 1.0 / vec2<f32>(size);
    let uv = (vec2<f32>(at) + 0.5) * texel_size;
    let dir = panorama_ray(uv);
    // The cloud map's mip level, from how many of its texels this texel spans up there.
    let texel = cloud_texel(dir);
    let span = max(length(cloud_texel(panorama_ray(uv + vec2(texel_size.x, 0.0))) - texel), length(cloud_texel(panorama_ray(uv + vec2(0.0, texel_size.y))) - texel));
    let lod = clamp(log2(max(span, 1e-4)), 0.0, 7.0);
    let behind = air(dir);
    let cirrus = cirrus_layer(dir, lod, behind);
    let cloud = cloud_layer(dir, lod, behind);
    textureStore(cloud_view, vec2<i32>(at), vec4(cirrus.rgb * cirrus.a * (1.0 - cloud.a) + cloud.rgb * cloud.a, 1.0 - (1.0 - cirrus.a) * (1.0 - cloud.a)));
}
