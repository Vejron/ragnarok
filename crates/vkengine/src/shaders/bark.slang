#pragma once

// The barks of the trees' trunks, for the trees' shader (`tree.slang`) and for the work that bakes them
// into a texture once (`bark_bake.slang`): everything here is worked out from a place on the bark's
// tile and how wide a pixel is there, with no slope across the screen, so both can run it.

// The barks, after Acurati's Procedural Materials (Bark Lit and BirchBark Lit, MIT licence, © 2026
// Acurati): a pine's on every brown trunk (`looks::trees::PINE_BARK`), a birch's on a white one
// (`BIRCH_BARK`), as the browser's `pineBark` and `birchBark` (`trees.ts`). Each is laid in `BARK_TILE`, every size of its cells rounded to a whole number to the tile so it closes on itself round
// the trunk. Their noise is value noise on those cells, hashed on floats.
static const float3 PINE_OUTER = float3(0.858, 0.94, 1.075);
static const float3 PINE_INNER = float3(1.7, 1.126, 0.67);
static const float3 PINE_FURROW = float3(0.158, 0.142, 0.144);
// A plate's width round the trunk in metres, how many times that it is long up it, how deep its
// furrows are and how much has flaked; how far a plate's lower edge lifts.
static const float4 PINE_LOOK = float4(0.06, 2.6, 0.8, 0.7);
static const float PINE_CURL = 0.1;
static const float2 PINE_FADE = float2(0.02, 0.06);
static const float3 BIRCH_UNDER = float3(0.747, 0.458, 0.271);
static const float3 BIRCH_DARK = float3(0.0307, 0.0247, 0.0235);
// How many lenticels, how much has peeled, how many scars.
static const float3 BIRCH_LOOK = float3(0.7, 0.35, 0.5);
static const float2 BIRCH_FOOT = float2(0.3, 1.0);
static const float2 BIRCH_FADE = float2(0.02, 0.06);

// The tile every bark is laid in, metres round and up the trunk: a trunk wears it a whole number of
// times round (`bark_wraps`), so its marks are a little wider or narrower than here by its girth, and
// one tree's differs from the next's by where on the tile it starts (`bark_shift`). So the tile can be
// worked out once into a texture (`bark_bake_cs`), which is what a trunk shows but from close by.
static const float2 BARK_TILE = float2(0.48, 2.4);

// A cell at most one count outside 0 to `count`, wrapped into it.
int2 bark_wrap(int2 cell, int2 count) {
    return select(cell < int2(0), cell + count, select(cell >= count, cell - count, cell));
}

// A number for a cell and a salt, whose fraction is the hash: the cell, salt and seed make one number
// which two squarings spread over 0 to about 2400. Even for lattices up to about 640 cells across.
float bark_chain(int2 cell, float salt) {
    let phase = frac(salt * 0.3183099);
    var n = frac(dot(float2(cell), float2(0.7548777, 0.5698403)) + phase);
    n *= n + 33.33;
    return 2.0 * n * n;
}

// Two and three values 0 to 1 for a cell, unrelated to one another.
float2 bark_hash2(int2 cell, float salt) {
    return frac(bark_chain(cell, salt) * float2(1.0, 0.6180339));
}

float3 bark_hash3(int2 cell, float salt) {
    return frac(bark_chain(cell, salt) * float3(1.0, 0.6180339, 0.4142136));
}

// The cells about `uv` (0 to 1 over the tile) of a lattice of `count`, wrapped, and where in them it is, eased.
struct BarkLattice {
    int2 i0;
    int2 i1;
    float2 f;
}

BarkLattice bark_lattice(float2 uv, int2 count) {
    let x = uv * float2(count);
    let whole = floor(x);
    let f = x - whole;
    BarkLattice l;
    l.f = f * f * (3.0 - 2.0 * f);
    l.i0 = bark_wrap(int2(whole), count);
    l.i1 = select(l.i0 + int2(1) >= count, int2(0), l.i0 + int2(1));
    return l;
}

// Value noise, -1 to 1, repeating over the tile with `count` cells.
float bark_noise(float2 uv, int2 count, float salt) {
    let l = bark_lattice(uv, count);
    let a = frac(bark_chain(l.i0, salt));
    let b = frac(bark_chain(int2(l.i1.x, l.i0.y), salt));
    let c = frac(bark_chain(int2(l.i0.x, l.i1.y), salt));
    let d = frac(bark_chain(l.i1, salt));
    return lerp(lerp(a, b, l.f.x), lerp(c, d, l.f.x), l.f.y) * 2.0 - 1.0;
}

// Two noises on the same cells, each -1 to 1, for little more than one.
float2 bark_noise2(float2 uv, int2 count, float salt) {
    let l = bark_lattice(uv, count);
    let a = bark_hash2(l.i0, salt);
    let b = bark_hash2(int2(l.i1.x, l.i0.y), salt);
    let c = bark_hash2(int2(l.i0.x, l.i1.y), salt);
    let d = bark_hash2(l.i1, salt);
    return lerp(lerp(a, b, l.f.x), lerp(c, d, l.f.x), l.f.y) * 2.0 - 1.0;
}

// How many cells of `x` by `y` metres the tile holds, a whole number each way.
int2 bark_cells(float x, float y) {
    return max(int2(round(BARK_TILE / float2(x, y))), int2(1));
}

// 1 where a pixel `reach` metres across can show a thing `size` metres wide, 0 where it cannot.
float bark_shows(float size, float reach) {
    return 1.0 - smoothstep(0.35 * size, 0.8 * size, reach);
}

// A line `half_width` either side of its middle, `off` from it and `soft` at its edges: its profile
// there, 0 to 1, and how much of it a pixel sees. A line thinner than a pixel is spread over about one
// and keeps its area, not its contrast.
float2 bark_line(float off, float half_width, float soft, float reach) {
    let blur = 0.8 * reach;
    let seen = sqrt(half_width * half_width + blur * blur);
    let width = max(soft, blur);
    return float2(1.0 - smoothstep(seen - width, seen + width, off), half_width / seen);
}

// The cell of a scatter of points, one in each cell of a lattice of `count`, that `uv` lies in:
// metres to its nearest border, where its point and the point across that border are (in uv), and its
// own value 0 to 1. `jitter` 0 is a grid, 1 scatters each point over its whole cell.
struct BarkCell {
    float edge;
    float2 centre;
    float2 across;
    float value;
}

BarkCell bark_voronoi(float2 uv, int2 count, float jitter, float salt) {
    let x = uv * float2(count);
    let home = int2(floor(x));
    let f = x - float2(home);
    let cell = BARK_TILE / float2(count);
    // Each point's place from the pixel in cells, its value and its squared distance.
    float2 points[9];
    float values[9];
    float distances[9];
    var best = 1e9;
    var nearest = 0;
    for (int k = 0; k < 9; k++) {
        let offset = int2(k % 3 - 1, k / 3 - 1);
        let h = bark_hash3(bark_wrap(home + offset, count), salt);
        let r = float2(offset) + 0.5 + (h.xy - 0.5) * jitter - f;
        points[k] = r;
        values[k] = h.z;
        distances[k] = dot(r, r);
        if (distances[k] < best) {
            best = distances[k];
            nearest = k;
        }
    }
    // The border to another point lies where the pixel is as far from both: (|r|² − |nearest|²) / 2 cells
    // along the line between them, whose length in metres is its length in cells over the cell's size.
    let mine = points[nearest];
    var edge2 = 1e9;
    var other = mine;
    for (int k = 0; k < 9; k++) {
        let away = (points[k] - mine) / cell;
        let gap = distances[k] - best;
        let border2 = gap * gap / (4.0 * max(dot(away, away), 1e-12));
        if (k != nearest && border2 < edge2) {
            edge2 = border2;
            other = points[k];
        }
    }
    BarkCell o;
    o.edge = sqrt(edge2);
    o.centre = uv + mine / float2(count);
    o.across = uv + other / float2(count);
    o.value = values[nearest];
    return o;
}

// Short lines round the trunk that thin to their ends, at most one in each cell of `cell` metres and
// inside it: 1 on one. `p` is in metres.
float birch_dash(float2 p, float2 cell, float2 lengths, float2 widths, float amount, float salt, float reach) {
    let count = bark_cells(cell.x, cell.y);
    let size = BARK_TILE / float2(count);
    let at = p / size;
    let id = bark_wrap(int2(floor(at)), count);
    let h = bark_hash3(id, salt);
    let k = bark_hash2(id, salt + 1.0);
    let half_length = 0.5 * lerp(lengths.x, lengths.y, k.x * k.x);
    let centre = float2(lerp(half_length, size.x - half_length, h.x), (0.3 + 0.4 * h.y) * size.y);
    let d = frac(at) * size - centre;
    let t = saturate(abs(d.x) / half_length);
    let width = lerp(widths.x, widths.y, k.y) * (1.0 - t * t);
    let stroke = bark_line(abs(d.y), width, 0.0008, reach);
    return stroke.x * stroke.y * step(t, 0.999) * step(h.z, amount);
}

// Where a branch was: a rough knot with wings that droop and thin from it, at most one in each cell.
float birch_scar(float2 p, float2 torn, float amount, float reach) {
    let count = bark_cells(0.4, 0.4);
    let size = BARK_TILE / float2(count);
    let at = p / size;
    let id = bark_wrap(int2(floor(at)), count);
    let h = bark_hash3(id, 71.0);
    let k = bark_hash3(id, 72.0);
    if (h.z > amount) {
        return 0.0;
    }
    let half_length = 0.022 + 0.1 * k.x * k.x;
    let d = (frac(at) - 0.36 - 0.28 * h.xy) * size + torn * half_length * 0.3;
    let t = saturate(abs(d.x) / half_length);
    let droop = d.y + half_length * 0.5 * pow(max(t, 1e-4), 1.4);
    let thick = half_length * (0.2 + 0.14 * k.y) * (1.0 - t) * (1.0 - t) + 0.003 * (1.0 - t);
    // The edges run high to low, so each is the low to high step taken from 1.
    let wings = (1.0 - smoothstep(0.7 * thick - reach, 1.3 * thick + reach, abs(droop))) * step(t, 0.999);
    let r = length(d / (half_length * float2(0.24, 0.2 + 0.1 * k.z)));
    let soft = reach / (half_length * 0.25);
    return max(wings, 1.0 - smoothstep(0.85 - soft, 1.2 + soft, r));
}

// What a bark is at a point of its tile: what the trunk's own colour is multiplied by, and its
// relief, a height in metres, which bends the normal (`bark_normal`).
struct BarkLook {
    float3 colour;
    float height;
}

// A birch's bark at `m`, metres round and up the tile, `up` metres up the tree from its foot, seen by
// a pixel `reach` metres across. White paper with lenticels across it at two sizes, strips peeled off
// to the bark under it with their edges curling and the black scars of old branches, everything as
// soft as a pixel is wide; and at the foot black bark, split by fissures running up, that reaches up
// the trunk in tongues to between `BIRCH_FOOT` metres.
BarkLook birch_look(float2 m, float up, float reach) {
    let uv = frac(m / BARK_TILE);
    let p = uv * BARK_TILE;
    let dark = BIRCH_DARK;

    // The black foot, up to a line that wanders round the trunk and runs up in tongues along the fissures.
    var foot = 0.0;
    var fissure = 0.0;
    if (up < BIRCH_FOOT.y + 0.4) {
        let top = lerp(BIRCH_FOOT.x, BIRCH_FOOT.y, 0.5 + 0.5 * bark_noise(uv, bark_cells(0.25, BARK_TILE.y), 21.0))
            + 0.3 * bark_noise(uv, bark_cells(0.05, 0.4), 22.0);
        foot = 1.0 - smoothstep(top - 0.02 - reach, top + 0.02 + reach, up);
        let ridge = bark_noise(uv, bark_cells(0.03, 0.2), 23.0);
        fissure = 1.0 - smoothstep(0.0, 0.25 + 40.0 * reach, abs(ridge));
    }
    // The foot's grey plates between the black of its fissures.
    let foot_colour = dark * lerp(7.0, 1.2, fissure);

    let fine = bark_noise2(uv, bark_cells(0.012, 0.012), 55.0) * bark_shows(0.012, reach);
    let lenticel = max(
        birch_dash(p, float2(0.055, 0.02), float2(0.006, 0.024), float2(0.0006, 0.0015), 0.7 * BIRCH_LOOK.x, 100.0, reach),
        birch_dash(p + float2(0.031, 0.0), float2(0.17, 0.08), float2(0.04, 0.14), float2(0.0017, 0.0042), 0.75 * BIRCH_LOOK.x, 200.0, reach));

    // Peeled strips, long round the trunk, their torn edges curling out.
    let sag = 0.022 * bark_noise(uv, bark_cells(0.18, 0.07), 31.0);
    let sagging = uv + float2(0.0, sag / BARK_TILE.y);
    let band = 0.6 * bark_noise(sagging, bark_cells(0.4, 0.024), 33.0) + 0.3 * bark_noise(sagging, bark_cells(0.2, 0.012), 34.0)
        + 0.22 * bark_noise(sagging, bark_cells(0.05, 0.012), 37.0) + 0.06 * fine.x;
    let edge = lerp(0.62, 0.16, BIRCH_LOOK.y);
    let peel = smoothstep(edge - reach, edge + 0.03 + reach, band);
    let curl = smoothstep(edge - 0.08, edge, band) * (1.0 - peel);

    let scar = birch_scar(p, bark_noise2(uv, bark_cells(0.035, 0.035), 61.0), 0.8 * BIRCH_LOOK.z, reach);
    let dash = lenticel * (1.0 - scar);
    let peeled = peel * (1.0 - scar);

    let swell = bark_noise(uv, bark_cells(0.18, 0.05), 11.0);
    var height = 0.0007 * swell + 0.0005 * dash - 0.0008 * smoothstep(edge - 0.03, edge + 0.06 + reach, band) * (1.0 - scar) + 0.0011 * curl;
    height = lerp(height, 0.0022 + 0.0015 * fine.y, scar);
    height = lerp(height, 0.004 - 0.006 * fissure + 0.001 * fine.y, foot);

    // The paper lighter and darker, and pinker, in stretches, with faint streaks round the trunk.
    let tone = bark_noise2(uv, bark_cells(0.35, 0.2), 81.0);
    var colour = lerp(float3(1.0 + 0.12 * tone.x), float3(0.98, 0.86, 0.76), saturate(1.2 * tone.y - 0.2));
    colour *= 1.0 + 0.14 * bark_noise(uv, bark_cells(0.12, 0.004), 85.0) * bark_shows(0.004, reach);
    colour = lerp(colour, BIRCH_UNDER, peeled);
    colour = lerp(colour, lerp(dark, BIRCH_UNDER, 0.18), dash * 0.94);
    colour = lerp(colour, dark * (0.75 + 1.6 * saturate(fine.x + 0.25)), scar);
    colour = lerp(colour, foot_colour * (1.0 + 0.5 * fine.x), foot);
    BarkLook look;
    look.colour = colour;
    look.height = height;
    return look;
}

// Pine bark at `m`, metres round and up the tile, seen by a pixel `reach` metres across: plates cut
// from a warped sheet, longer up the trunk than round it and parted by dark furrows, flaked off in
// thin layers that step down to the redder bark under them, their lower edges lifting. The trunk's
// own colour is the bark's mean.
BarkLook pine_look(float2 m, float reach) {
    let uv = frac(m / BARK_TILE);
    let width = PINE_LOOK.x;
    let stretch = PINE_LOOK.y;
    let grit = bark_noise2(uv, bark_cells(0.012, 0.012), 25.0) * bark_shows(0.012, reach);

    // The plates, cut from a warped sheet.
    let w = uv + 0.6 * bark_noise2(uv, bark_cells(width, width * 1.5), 11.0) * width * float2(0.8, 0.5) / BARK_TILE;
    let plate = bark_voronoi(w, bark_cells(width, width * stretch), 0.9, 21.0);
    // Which way the nearest border runs, in the sheet squeezed along the trunk: the breaks across a plate
    // are thinner and shallower than the furrows up it.
    let towards = (plate.across - plate.centre) * BARK_TILE / float2(1.0, stretch);
    let upright = abs(towards.x) * rsqrt(max(dot(towards, towards), 1e-12));
    let gap = width * (0.035 + 0.07 * frac(plate.value * 7.31)) * lerp(0.5, 1.0, upright) * lerp(0.3, 1.1, PINE_LOOK.z);
    let d = plate.edge + 0.065 * grit.x * width;
    let crack = bark_line(d, gap, 0.7 * gap + 0.00075, reach);
    // Nothing of a plate's own height is left at its border, where the next one's begins.
    let rise = smoothstep(0.0, gap * 2.5 + 0.004 + reach, d) * smoothstep(0.0, 0.003 + reach, plate.edge);
    let shade = frac(plate.value * 13.7);
    // The layers flaked off it, in steps.
    let layers = 6.3 * bark_noise(w, bark_cells(width * 0.7, width * 1.4), 31.0) + plate.value * 3.0;
    let terrace = floor(layers) + smoothstep(0.7 - min(reach * 150.0, 0.6), 1.0, frac(layers));
    // A plate's lower edge lifts away from the trunk.
    let lower = saturate(-(w.y - plate.centre.y) * BARK_TILE.y / stretch / (0.5 * width)) * rise;
    let height = -0.007 + (0.003 + 0.007 * PINE_LOOK.z) * rise * lerp(0.75, 1.0, lerp(upright, 1.0, rise))
        + 0.00065 * PINE_LOOK.w * terrace * rise * bark_shows(0.008, reach) + 0.0035 * PINE_CURL * lower + 0.0009 * grit.x;
    let furrow = crack.x * crack.y * lerp(0.6, 1.0, upright) * lerp(0.55, 1.0, saturate(PINE_LOOK.z * 1.3));

    // Which layers show the bark under the outer one.
    let inner = step(0.66, frac(floor(layers) * 0.381 + shade * 0.6)) * PINE_LOOK.w;
    var colour = lerp(PINE_OUTER, PINE_INNER, inner * 0.85) * (0.78 + 0.44 * shade);
    colour *= 1.0 + 0.4 * bark_noise(uv, bark_cells(0.03, 0.03), 47.0) + 0.3 * grit.y;
    colour = lerp(colour, PINE_FURROW, furrow);
    // Deep in a furrow the sky's light is shut out.
    colour *= 1.0 - 0.45 * furrow;
    BarkLook look;
    look.colour = colour;
    look.height = height;
    return look;
}

// The layers of the texture the barks are worked out into (`bark.rs`): a pine's, a birch's from its
// foot up one tile, and a birch's above that, where its foot has ended.
static const int BARK_PINE = 0;
static const int BARK_BIRCH_FOOT = 1;
static const int BARK_BIRCH = 2;

// What `layer` holds at `m`, metres round and up its tile, for a pixel `reach` across.
BarkLook bark_look(int layer, float2 m, float reach) {
    if (layer == BARK_PINE) {
        return pine_look(m, reach);
    }
    return birch_look(m, layer == BARK_BIRCH_FOOT ? m.y : m.y + BARK_TILE.y, reach);
}
