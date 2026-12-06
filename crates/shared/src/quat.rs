//! The arithmetic of unit quaternions `[x, y, z, w]`, which is how a turn is carried about.

/// No turn at all.
pub const NO_TURN: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

/// The turn by `angle` radians about +y.
#[inline]
pub fn about_y(angle: f32) -> [f32; 4] {
    [0.0, (angle * 0.5).sin(), 0.0, (angle * 0.5).cos()]
}

/// `a` times `b`: `b`'s turn first, then `a`'s.
#[inline]
pub fn times(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}

/// The turn that undoes `q`.
#[inline]
pub fn undone([x, y, z, w]: [f32; 4]) -> [f32; 4] {
    [-x, -y, -z, w]
}

/// The vector `v` turned by `q`.
#[inline]
pub fn rotate(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    let [x, y, z, w] = q;
    let u = [x, y, z];
    let cross = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let t = cross(u, v).map(|c| 2.0 * c);
    let s = cross(u, t);
    [v[0] + w * t[0] + s[0], v[1] + w * t[1] + s[1], v[2] + w * t[2] + s[2]]
}

/// The turn that takes +x, +y and +z to the unit vectors `x`, `y` and `z`, which must be at right
/// angles to one another and right-handed.
pub fn from_axes(x: [f32; 3], y: [f32; 3], z: [f32; 3]) -> [f32; 4] {
    let trace = x[0] + y[1] + z[2];
    let q = if trace > 0.0 {
        let s = (trace + 1.0).sqrt() * 2.0;
        [(y[2] - z[1]) / s, (z[0] - x[2]) / s, (x[1] - y[0]) / s, 0.25 * s]
    } else if x[0] > y[1] && x[0] > z[2] {
        let s = (1.0 + x[0] - y[1] - z[2]).sqrt() * 2.0;
        [0.25 * s, (y[0] + x[1]) / s, (z[0] + x[2]) / s, (y[2] - z[1]) / s]
    } else if y[1] > z[2] {
        let s = (1.0 + y[1] - x[0] - z[2]).sqrt() * 2.0;
        [(y[0] + x[1]) / s, 0.25 * s, (z[1] + y[2]) / s, (z[0] - x[2]) / s]
    } else {
        let s = (1.0 + z[2] - x[0] - y[1]).sqrt() * 2.0;
        [(z[0] + x[2]) / s, (z[1] + y[2]) / s, 0.25 * s, (x[1] - y[0]) / s]
    };
    let length = q.iter().map(|c| c * c).sum::<f32>().sqrt().max(1e-6);
    q.map(|c| c / length)
}

/// From turn `a` to turn `b` by `share`, the short way round: a straight blend made a unit again,
/// which is near enough a turn at an even rate for the small steps it is used for.
pub fn blended(a: [f32; 4], b: [f32; 4], share: f32) -> [f32; 4] {
    let same = a.iter().zip(&b).map(|(a, b)| a * b).sum::<f32>() >= 0.0;
    let mixed: [f32; 4] = std::array::from_fn(|k| a[k] + (if same { b[k] } else { -b[k] } - a[k]) * share);
    let length = mixed.iter().map(|c| c * c).sum::<f32>().sqrt().max(1e-6);
    mixed.map(|c| c / length)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::FRAC_PI_2;

    fn near(a: &[f32], b: &[f32]) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-5)
    }

    #[test]
    fn a_quarter_turn_to_the_left_about_y_takes_ahead_to_the_left_and_is_undone() {
        let left = about_y(FRAC_PI_2);
        assert!(near(&rotate(left, [0.0, 0.0, -1.0]), &[-1.0, 0.0, 0.0]));
        assert!(near(&times(undone(left), left), &NO_TURN));
    }

    #[test]
    fn two_turns_multiplied_turn_a_vector_as_one_after_the_other() {
        let (a, b) = (about_y(0.7), [0.5f32.sin(), 0.0, 0.0, 0.5f32.cos()]);
        let v = [0.3, -1.0, 2.0];
        assert!(near(&rotate(times(a, b), v), &rotate(a, rotate(b, v))));
    }

    #[test]
    fn a_blend_goes_the_short_way_round_and_ends_on_the_same_turn() {
        let (a, b) = (about_y(0.2), about_y(0.6));
        assert!(near(&blended(a, b, 0.5), &about_y(0.4)));
        // The same turn written with the other sign is no further away.
        assert!(near(&blended(a, b.map(|c| -c), 0.5), &about_y(0.4)));
        assert!(near(&blended(a, b, 1.0), &b));
    }

    #[test]
    fn a_turn_made_from_three_axes_takes_each_axis_to_its_own() {
        // Every branch: little turned, and turned most of the way round about each axis.
        for q in [about_y(0.4), [0.98f32, 0.1, 0.1, 0.1], [0.1, 0.98, 0.1, 0.1], [0.1, 0.1, 0.98, 0.1]] {
            let length = q.iter().map(|c| c * c).sum::<f32>().sqrt();
            let q = q.map(|c| c / length);
            let made = from_axes(rotate(q, [1.0, 0.0, 0.0]), rotate(q, [0.0, 1.0, 0.0]), rotate(q, [0.0, 0.0, 1.0]));
            for v in [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.3, -0.5, 2.0]] {
                assert!(near(&rotate(made, v), &rotate(q, v)), "{made:?} for {q:?}");
            }
        }
    }
}
