//! What a streamed-in tile is drawn as, as plain arrays (QUEST.md, "`worldmesh`"). Both clients mesh their
//! tiles with it: the browser through WASM in its tile worker (`crates/sim-wasm`), the Quest natively.
//!
//! - `terrain`: a tile's ground as a simplified mesh at a level of detail, with skirts.
//! - `relief`: the map that shades it: normals and a baked tone, carried into the neighbours.
//! - `ribbons`: what is draped on the ground: roads and car parks, rails, ski tracks.
//! - `packed`: a soup in the browser renderer's vertex layout, ready to copy to the GPU.

// The buildings follow the TypeScript they replaced loop for loop, indices and all.
#[allow(clippy::needless_range_loop)]
pub mod buildings;
pub mod ground;
pub mod lines;
pub mod packed;
pub mod relief;
pub mod ribbons;
pub mod terrain;
pub mod water;

/// V8's `Math.hypot`: the largest value scaled to 1 and the squares summed with Kahan's compensation.
/// The browser's meshing used it, and a mesh made here must match one made there to the last bit,
/// which `f64::hypot` or a plain square root does not always.
pub fn js_hypot(values: &[f64]) -> f64 {
    let mut max = 0.0f64;
    for value in values {
        let value = value.abs();
        if value.is_infinite() {
            return f64::INFINITY;
        }
        if value.is_nan() || max.is_nan() {
            max = f64::NAN;
        } else if value > max {
            max = value;
        }
    }
    if max.is_nan() {
        return f64::NAN;
    }
    if max == 0.0 {
        return 0.0;
    }
    let mut sum = 0.0;
    let mut compensation = 0.0;
    for value in values {
        let n = value.abs() / max;
        let summand = n * n - compensation;
        let preliminary = sum + summand;
        compensation = (preliminary - sum) - summand;
        sum = preliminary;
    }
    sum.sqrt() * max
}

/// `Math.hypot(a, b, c)`.
pub fn js_hypot3(a: f64, b: f64, c: f64) -> f64 {
    js_hypot(&[a, b, c])
}

/// `Math.hypot(a, b)`.
pub fn js_hypot2(a: f64, b: f64) -> f64 {
    js_hypot(&[a, b])
}

/// `Math.max(a, b)`: NaN if either is, and `+0` over `-0`, where Rust's `max` may give either.
pub fn js_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a > b || (a == b && b.is_sign_negative()) {
        a
    } else {
        b
    }
}

/// `Math.min(a, b)`: NaN if either is, and `-0` under `+0`.
pub fn js_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a < b || (a == b && a.is_sign_negative()) {
        a
    } else {
        b
    }
}

/// JavaScript's `Math.round`: halves go up, towards positive infinity, where Rust's go away from zero;
/// and anything from -0.5 up to 0 rounds to `-0`, which a normal or an offset carries on.
pub fn js_round(value: f64) -> f64 {
    let floor = value.floor();
    let rounded = if value - floor >= 0.5 { floor + 1.0 } else { floor };
    if rounded == 0.0 && value.is_sign_negative() { -0.0 } else { rounded }
}

#[cfg(test)]
mod tests {
    use super::js_round;

    #[test]
    fn rounding_is_javascripts_down_to_the_sign_of_zero() {
        for (value, rounded) in [(0.5, 1.0), (-0.5, -0.0), (2.5, 3.0), (-2.5, -2.0), (0.49999999999999994, 0.0), (-0.2, -0.0), (-0.0, -0.0), (1e300, 1e300)] {
            assert_eq!(js_round(value).to_bits(), f64::to_bits(rounded), "{value}");
        }
    }

    /// Compares `libm` and the platform's own functions with V8's on a dump of its results:
    /// `V8_MATH=<file> cargo test -p worldmesh -- --ignored v8`.
    #[test]
    #[ignore = "needs a dump of V8's results"]
    fn v8_trigonometry_is_libms() {
        let Ok(path) = std::env::var("V8_MATH") else { return };
        let rows: Vec<(String, f64, f64, f64)> = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let (mut libm_off, mut std_off) = (std::collections::BTreeMap::new(), std::collections::BTreeMap::new());
        for (f, a, b, v8) in &rows {
            let (by_libm, by_std) = match f.as_str() {
                "cos" => (libm::cos(*a), a.cos()),
                "sin" => (libm::sin(*a), a.sin()),
                "tan" => (libm::tan(*a), a.tan()),
                _ => (libm::atan2(*a, *b), a.atan2(*b)),
            };
            *libm_off.entry(f.clone()).or_insert(0) += usize::from(by_libm.to_bits() != v8.to_bits());
            *std_off.entry(f.clone()).or_insert(0) += usize::from(by_std.to_bits() != v8.to_bits());
        }
        eprintln!("of {} results, differing from V8: libm {libm_off:?}, std {std_off:?}", rows.len());
    }
}
