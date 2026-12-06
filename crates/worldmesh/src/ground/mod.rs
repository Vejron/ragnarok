//! The rasters of a tile's ground, worked out as it streams in: what lies under each cell (the
//! surface the tyres, boots and splashes read), where the water's edge is and how high the ground
//! stands over it, the stony ground and bare rock, how wet a marsh is, which forest stands where,
//! what grows in the houses' gardens, and where grass grows. The browser's tile worker made them in
//! TypeScript (`sim/surface.ts`, `render/shore.ts`, `groundmaps.ts`, `marshnoise.ts`, `fray.ts`,
//! `forest.ts`, `gardenplan.ts`, `grassmask.ts`); these give the same bytes.

pub mod forest;
pub mod gardens;
pub mod grass;
pub mod paint;
pub mod surface;

#[cfg(test)]
mod tests;

use shared::world::{
    COVER_MARSH, COVER_MARSH_DEEP, COVER_MARSH_FAINT, COVER_PARK, COVER_ROCK, COVER_SAND, COVER_THICKET_FIGHT, COVER_THICKET_SLOW, COVER_THICKET_WALK, COVER_WOOD,
};

pub type P2 = [f64; 2];

/// A patch of ground cover, metres: its rings filled even-odd, so inner rings are holes.
#[derive(Clone, Debug, Default)]
pub struct Cover {
    pub kind: u8,
    pub rings: Vec<Vec<P2>>,
}

/// No cover in a texel: the plain grass under every tile, which frays like natural ground.
pub const NONE: u8 = 255;

/// JavaScript's `Math.imul` and `>>>` work on the same 32 bits as `u32` arithmetic: these hash with them.
pub(crate) fn bits(value: f64) -> u32 {
    // `ToInt32`: the integer part, wrapped to 32 bits.
    if !value.is_finite() {
        return 0;
    }
    (value.trunc().rem_euclid(4294967296.0)) as u32
}

/// Calls `span(row, from, to)` for each run of texels of an `n`-texel grid, `texel` metres each from
/// `(x0, z0)`, whose centres are inside `rings` (even-odd), as `scanRings` in `fray.ts`.
pub fn scan_rings(rings: &[Vec<P2>], x0: f64, z0: f64, n: usize, texel: f64, mut span: impl FnMut(usize, usize, usize)) {
    // Where each side crosses the rows whose centres it spans, filed by row.
    let mut crossings: Vec<Vec<f64>> = vec![Vec::new(); n];
    let last_row = n as f64 - 1.0;
    for ring in rings {
        let mut j = ring.len().wrapping_sub(1);
        for i in 0..ring.len() {
            let [ax, az] = ring[i];
            let [bx, bz] = ring[j];
            j = i;
            if az == bz {
                continue;
            }
            let first = ((az.min(bz) - z0) / texel - 0.5).floor().max(0.0);
            let last = ((az.max(bz) - z0) / texel - 0.5).ceil().min(last_row);
            let mut row = first;
            while row <= last {
                let z = z0 + (row + 0.5) * texel;
                if (az > z) != (bz > z) {
                    crossings[row as usize].push(ax + ((z - az) / (bz - az)) * (bx - ax));
                }
                row += 1.0;
            }
        }
    }
    for (row, found) in crossings.iter_mut().enumerate() {
        if found.is_empty() {
            continue;
        }
        found.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let mut k = 0;
        while k + 1 < found.len() {
            let from = ((found[k] - x0) / texel - 0.5).ceil().max(0.0);
            let to = ((found[k + 1] - x0) / texel - 0.5).floor().min(last_row);
            if from <= to {
                span(row, from as usize, to as usize);
            }
            k += 2;
        }
    }
}

/// The cover on top in each texel of an `n`-texel square over a tile, in the order they are painted;
/// `NONE` where there is none (`coverIds`).
pub fn cover_ids(covers: &[Cover], x0: f64, z0: f64, size: f64, n: usize) -> Vec<u8> {
    let mut ids = vec![NONE; n * n];
    let texel = size / n as f64;
    for cover in covers {
        scan_rings(&cover.rings, x0, z0, n, texel, |row, from, to| ids[row * n + from..=row * n + to].fill(cover.kind));
    }
    ids
}

/// Whether a cover is ground left to itself, whose edges fray.
pub fn frays(kind: u8) -> bool {
    matches!(kind, NONE | COVER_WOOD | COVER_PARK | COVER_SAND | COVER_ROCK | COVER_MARSH | COVER_MARSH_DEEP | COVER_MARSH_FAINT | COVER_THICKET_SLOW | COVER_THICKET_WALK | COVER_THICKET_FIGHT)
}

/// The noise texels are frayed by: for each octave, its wavelength and how far it moves a texel, metres.
const FRAY: [(f64, f64); 3] = [(4.0, 0.9), (1.5, 0.4), (0.5, 0.15)];
/// Within this of a tile's edge the fraying fades out, metres: a neighbour's cover is not to hand there.
const EDGE_FADE: f64 = 1.5;

/// The furthest a texel takes its cover from, metres.
pub(crate) fn fray_reach() -> f64 {
    FRAY.iter().fold(0.0, |sum, &(_, reach)| sum + reach)
}

fn fray_hash(ix: f64, iz: f64, seed: u32) -> f64 {
    let mut h = bits(ix).wrapping_mul(0x8da6_b343) ^ bits(iz).wrapping_mul(0xd816_3841) ^ seed.wrapping_mul(0xcb1a_b31f);
    h = (h ^ (h >> 13)).wrapping_mul(0x5bd1_e995);
    h ^= h >> 15;
    f64::from(h >> 8) / 8388608.0 - 1.0
}

/// Smooth value noise at `(x, z)`, -1 to 1, one cell a unit, a different field for each `seed`.
fn fray_value(x: f64, z: f64, seed: u32) -> f64 {
    let (cx, cz) = (x.floor(), z.floor());
    let (fx, fz) = (x - cx, z - cz);
    let (ux, uz) = (fx * fx * (3.0 - 2.0 * fx), fz * fz * (3.0 - 2.0 * fz));
    let (a, b, c, d) = (fray_hash(cx, cz, seed), fray_hash(cx + 1.0, cz, seed), fray_hash(cx, cz + 1.0, seed), fray_hash(cx + 1.0, cz + 1.0, seed));
    let top = a + (b - a) * ux;
    top + (c + (d - c) * ux - top) * uz
}

/// How far the texel at world `(x, z)` takes its cover from, metres, before the fade at a tile's edge.
pub fn fray_offset(x: f64, z: f64) -> P2 {
    let (mut dx, mut dz) = (0.0, 0.0);
    for (octave, &(wavelength, reach)) in FRAY.iter().enumerate() {
        let octave = octave as u32;
        dx += reach * fray_value(x / wavelength, z / wavelength, 2 * octave);
        dz += reach * fray_value(x / wavelength, z / wavelength, 2 * octave + 1);
    }
    [dx, dz]
}

fn smoothstep(from: f64, to: f64, x: f64) -> f64 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// `mask` grown by `reach` texels along one axis: `step` apart along it, lines `across` apart.
fn dilate(mask: &[u8], n: usize, reach: usize, step: usize, across: usize) -> Vec<u8> {
    let mut out = vec![0; n * n];
    for line in 0..n {
        let base = line * across;
        let mut seen: i64 = 0;
        for k in 0..reach.min(n) {
            seen += i64::from(mask[base + k * step]);
        }
        for k in 0..n {
            if k + reach < n {
                seen += i64::from(mask[base + (k + reach) * step]);
            }
            if k > reach {
                seen -= i64::from(mask[base + (k - reach - 1) * step]);
            }
            if seen > 0 {
                out[base + k * step] = 1;
            }
        }
    }
    out
}

/// The texels of an `n`-texel square over a tile that take another's cover, as pairs `[to, from]` of
/// texel indices (`frayMoves`). Empty when no natural cover meets another on the tile.
pub fn fray_moves(covers: &[Cover], x0: f64, z0: f64, size: f64, n: usize) -> Vec<i32> {
    if !covers.iter().any(|c| frays(c.kind)) {
        return Vec::new();
    }
    let ids = cover_ids(covers, x0, z0, size, n);
    let texel = size / n as f64;
    let reach = (fray_reach() / texel).ceil() as usize;
    let mut edge = vec![0u8; n * n];
    let mut any = false;
    for row in 0..n {
        for column in 0..n {
            let k = row * n + column;
            let id = ids[k];
            if !frays(id) {
                continue;
            }
            let right = if column + 1 < n { ids[k + 1] } else { id };
            let down = if row + 1 < n { ids[k + n] } else { id };
            if (right != id && frays(right)) || (down != id && frays(down)) {
                edge[k] = 1;
                any = true;
            }
        }
    }
    if !any {
        return Vec::new();
    }
    let near = dilate(&dilate(&edge, n, reach, 1, n), n, reach, n, 1);
    let mut moves = Vec::new();
    let last = n as f64 - 1.0;
    for row in 0..n {
        let z = z0 + (row as f64 + 0.5) * texel;
        for column in 0..n {
            let k = row * n + column;
            if near[k] == 0 || !frays(ids[k]) {
                continue;
            }
            let x = x0 + (column as f64 + 0.5) * texel;
            let fade = smoothstep(0.0, EDGE_FADE, (x - x0).min(z - z0).min(x0 + size - x).min(z0 + size - z));
            if fade <= 0.0 {
                continue;
            }
            let [dx, dz] = fray_offset(x, z);
            let c = ((x + dx * fade - x0) / texel).floor().max(0.0).min(last) as usize;
            let r = ((z + dz * fade - z0) / texel).floor().max(0.0).min(last) as usize;
            let from = r * n + c;
            let source = ids[from];
            if source != ids[k] && frays(source) {
                moves.extend([k as i32, from as i32]);
            }
        }
    }
    moves
}

/// Applies `moves` (`fray_moves`) to `data`, `stride` values a texel, each texel taking its source's values as they were.
pub fn apply_moves(data: &mut [u8], stride: usize, moves: &[i32]) {
    let taken: Vec<u8> = moves.chunks_exact(2).flat_map(|m| data[m[1] as usize * stride..(m[1] as usize + 1) * stride].to_vec()).collect();
    for (m, from) in moves.chunks_exact(2).zip(taken.chunks_exact(stride)) {
        data[m[0] as usize * stride..(m[0] as usize + 1) * stride].copy_from_slice(from);
    }
}

/// How much of `amount(kind)` (0 to 1) each texel of an `n`-texel square map over a tile has, 0 to 255,
/// or `None` on a tile with none (`coverMask`): covers painted in their order, frayed, then one texel of blur.
pub fn cover_mask(covers: &[Cover], x0: f64, z0: f64, size: f64, n: usize, amount: impl Fn(u8) -> f64) -> Option<Vec<u8>> {
    if !covers.iter().any(|c| amount(c.kind) > 0.0) {
        return None;
    }
    let texel = size / n as f64;
    let mut raw = vec![0u8; n * n];
    for cover in covers {
        let value = crate::js_round(amount(cover.kind) * 255.0) as u8;
        scan_rings(&cover.rings, x0, z0, n, texel, |row, from, to| raw[row * n + from..=row * n + to].fill(value));
    }
    apply_moves(&mut raw, 1, &fray_moves(covers, x0, z0, size, n));
    let mut out = vec![0u8; n * n];
    for j in 0..n {
        for i in 0..n {
            let (mut sum, mut count) = (0u32, 0u32);
            for jj in j.saturating_sub(1)..=(j + 1).min(n - 1) {
                for ii in i.saturating_sub(1)..=(i + 1).min(n - 1) {
                    sum += u32::from(raw[jj * n + ii]);
                    count += 1;
                }
            }
            out[j * n + i] = crate::js_round(f64::from(sum) / f64::from(count)) as u8;
        }
    }
    Some(out)
}

/// How wet a cover kind is, 0 to 1: 0 for anything but marsh (`marshWetness`).
pub fn marsh_wetness(kind: u8) -> f64 {
    match kind {
        COVER_MARSH_DEEP => 1.0,
        COVER_MARSH => 0.65,
        COVER_MARSH_FAINT => 0.35,
        _ => 0.0,
    }
}

/// How wet each texel of an `n`-texel map over a tile is, 0 to 255, or `None` on a tile with no marsh (`wetnessPixels`).
pub fn wetness_pixels(covers: &[Cover], x0: f64, z0: f64, size: f64, n: usize) -> Option<Vec<u8>> {
    cover_mask(covers, x0, z0, size, n, marsh_wetness)
}
