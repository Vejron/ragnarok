//! The few matrices and tests the engine needs, column-major as WGSL reads a `mat4x4<f32>`.

/// A 4×4 matrix, column after column.
pub type Mat4 = [f32; 16];

/// How near the eye a surface is still drawn, metres. Depth is reversed with no far plane, so the
/// precision sits far off, where the terrain needs it.
pub const NEAR: f32 = 0.05;

/// The projection for one eye's field of view, given as the tangents of its four half-angles (left and
/// down negative), into clip space with up at +y, and depth 1 at `NEAR` falling to 0 at infinity.
///
/// Vulkan's own convention puts +y down the screen, but the Quest's compositor shows a Vulkan eye image
/// the other way up: drawn with y flipped, the world came out upside-down and moved with the head.
pub fn projection(left: f32, right: f32, up: f32, down: f32) -> Mat4 {
    let (w, h) = (right - left, up - down);
    let mut m = [0.0; 16];
    m[0] = 2.0 / w;
    m[8] = (right + left) / w;
    m[5] = 2.0 / h;
    m[9] = (up + down) / h;
    m[14] = NEAR;
    m[11] = -1.0;
    m
}

/// The view matrix for an eye at `position` turned by the unit quaternion `q` (x, y, z, w): the inverse
/// of its pose, from the stage space into the eye's, where it looks down -z.
pub fn view(q: [f32; 4], position: [f32; 3]) -> Mat4 {
    let [x, y, z, w] = q;
    // The eye's rotation, row by row.
    let r = [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w)],
        [2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w)],
        [2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y)],
    ];
    let mut m = [0.0; 16];
    // The inverse rotation is the transpose: column c of the view holds row c of r's transpose.
    for row in 0..3 {
        for col in 0..3 {
            m[col * 4 + row] = r[col][row];
        }
        m[12 + row] = -(r[0][row] * position[0] + r[1][row] * position[1] + r[2][row] * position[2]);
    }
    m[15] = 1.0;
    m
}

/// `a` times `b`: `b` applied first.
pub fn mul(a: &Mat4, b: &Mat4) -> Mat4 {
    let mut m = [0.0; 16];
    for col in 0..4 {
        for row in 0..4 {
            m[col * 4 + row] = (0..4).map(|k| a[k * 4 + row] * b[col * 4 + k]).sum();
        }
    }
    m
}

/// The vector `v` turned by the unit quaternion `q` (x, y, z, w).
pub fn rotate(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    let [x, y, z, w] = q;
    let u = [x, y, z];
    let cross = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let t = cross(u, v).map(|c| 2.0 * c);
    let s = cross(u, t);
    [v[0] + w * t[0] + s[0], v[1] + w * t[1] + s[1], v[2] + w * t[2] + s[2]]
}

/// The four sides of the view a projection times view `m` sees and its near plane, each `(nx, ny, nz, d)`
/// with a unit normal pointing in: a point is inside where `n · p + d` is not negative.
pub fn planes(m: &Mat4) -> [[f32; 4]; 5] {
    let row = |i: usize| [m[i], m[4 + i], m[8 + i], m[12 + i]];
    let (x, y, z, w) = (row(0), row(1), row(2), row(3));
    let add = |a: [f32; 4], b: [f32; 4], sign: f32| [a[0] + sign * b[0], a[1] + sign * b[1], a[2] + sign * b[2], a[3] + sign * b[3]];
    [add(w, x, 1.0), add(w, x, -1.0), add(w, y, 1.0), add(w, y, -1.0), add(w, z, -1.0)].map(|p| {
        let length = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt().max(1e-12);
        p.map(|c| c / length)
    })
}

/// Whether any of the ball round `centre` with `radius` is inside all of `planes`.
pub fn ball_inside(planes: &[[f32; 4]; 5], centre: [f32; 3], radius: f32) -> bool {
    planes.iter().all(|p| p[0] * centre[0] + p[1] * centre[1] + p[2] * centre[2] + p[3] >= -radius)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(m: &Mat4, p: [f32; 3]) -> [f32; 4] {
        let mut out = [0.0; 4];
        for (row, o) in out.iter_mut().enumerate() {
            *o = m[row] * p[0] + m[4 + row] * p[1] + m[8 + row] * p[2] + m[12 + row];
        }
        out
    }

    #[test]
    fn the_edges_of_the_field_of_view_land_on_the_edges_of_the_screen_with_up_at_plus_y() {
        let (l, r, u, d) = (-1.0, 0.8, 0.9, -1.1);
        let p = projection(l, r, u, d);
        for (point, at) in [([l, 0.0, -1.0], (0, -1.0)), ([r, 0.0, -1.0], (0, 1.0)), ([0.0, u, -1.0], (1, 1.0)), ([0.0, d, -1.0], (1, -1.0))] {
            let c = apply(&p, point);
            assert!((c[at.0] / c[3] - at.1).abs() < 1e-5, "{point:?} {c:?}");
        }
    }

    #[test]
    fn depth_is_one_at_the_near_plane_and_falls_towards_nothing_far_off() {
        let p = projection(-1.0, 1.0, 1.0, -1.0);
        let near = apply(&p, [0.0, 0.0, -NEAR]);
        assert!((near[2] / near[3] - 1.0).abs() < 1e-6);
        let far = apply(&p, [0.0, 0.0, -10_000.0]);
        assert!(far[2] / far[3] > 0.0 && far[2] / far[3] < 1e-5);
    }

    #[test]
    fn an_eye_turned_to_face_plus_x_sees_a_point_on_plus_x_straight_ahead() {
        // A quarter turn about y, to the right: the eye's -z points along +x.
        let half = -std::f32::consts::FRAC_PI_4;
        let v = view([0.0, half.sin(), 0.0, half.cos()], [1.0, 1.6, 0.0]);
        let seen = apply(&v, [5.0, 1.6, 0.0]);
        assert!(seen[0].abs() < 1e-5 && seen[1].abs() < 1e-5 && (seen[2] + 4.0).abs() < 1e-5, "{seen:?}");
    }

    #[test]
    fn a_ball_is_seen_ahead_of_the_eye_and_not_behind_or_far_to_the_side() {
        let m = mul(&projection(-1.0, 1.0, 1.0, -1.0), &view([0.0, 0.0, 0.0, 1.0], [0.0, 0.0, 0.0]));
        let p = planes(&m);
        assert!(ball_inside(&p, [0.0, 0.0, -10.0], 1.0));
        assert!(!ball_inside(&p, [0.0, 0.0, 10.0], 1.0));
        assert!(!ball_inside(&p, [30.0, 0.0, -10.0], 1.0));
        assert!(ball_inside(&p, [12.0, 0.0, -10.0], 3.0), "a ball reaching in over the edge");
    }

    #[test]
    fn a_quaternion_turns_a_vector_as_its_view_matrix_would_turn_it_back() {
        let half = -std::f32::consts::FRAC_PI_4;
        let turned = rotate([0.0, half.sin(), 0.0, half.cos()], [0.0, 0.0, -1.0]);
        assert!((turned[0] - 1.0).abs() < 1e-5 && turned[2].abs() < 1e-5, "{turned:?}");
    }
}
