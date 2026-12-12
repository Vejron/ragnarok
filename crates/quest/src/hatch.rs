//! The crew of a tank seen in their hatches, as the browser's `render/tank.ts` shows them: the driver
//! and the gunner are sealed in and are not drawn as soldiers, but a head in the player's colour shows
//! in the driver's hatch on the hull and in the gunner's on the turret while the seat is taken.

use shared::consts::{KIND_PBV, KIND_STRF, KIND_STRV, KIND_STRV122, KIND_TANK};
use vkengine::arena::Vertex;
use vkengine::engine::MeshData;

/// How big a head in a hatch is, metres from its middle.
pub const HEAD_RADIUS: f32 = 0.2;
/// The seats whose heads show: the driver's and the gunner's.
pub const DRIVER: u8 = 0;
pub const GUNNER: u8 = 1;

/// Where kind `kind`'s driver's head shows, in the model's frame, and its gunner's, in the frame of
/// its turret (from the point the turret turns about), metres: the `driverHead` and `gunnerHead` of
/// the browser's layouts (`tank.ts`, `strvs.ts`, `strf.ts`, `strv122.ts`, `pbv.ts`). `None` where no
/// head shows.
pub fn heads(kind: u8) -> (Option<[f32; 3]>, Option<[f32; 3]>) {
    match kind {
        KIND_TANK => (Some([-0.7, 0.75, -2.25]), Some([-0.5, 0.62, 0.35])),
        KIND_STRV => (Some([-0.6, 0.85, 0.45]), None),
        KIND_STRF => (Some([-0.8, 0.7, -1.9]), Some([-0.4, 0.5, 0.3])),
        KIND_STRV122 => (Some([0.5, 0.82, -2.25]), Some([-0.55, 0.6, 0.1])),
        KIND_PBV => (Some([0.0, 0.85, -1.4]), Some([0.0, 0.37, 0.12])),
        _ => (None, None),
    }
}

/// A head: a white ball reaching 1 m from its middle, to be scaled, of eighty flat faces, every one
/// marked as paint so that it is drawn in its player's colour.
pub fn head() -> MeshData {
    let g = (1.0 + 5f32.sqrt()) / 2.0;
    let corners = [[-1.0, g, 0.0], [1.0, g, 0.0], [-1.0, -g, 0.0], [1.0, -g, 0.0], [0.0, -1.0, g], [0.0, 1.0, g], [0.0, -1.0, -g], [0.0, 1.0, -g], [g, 0.0, -1.0], [g, 0.0, 1.0], [-g, 0.0, -1.0], [-g, 0.0, 1.0]].map(unit);
    let faces = [
        [0, 11, 5], [0, 5, 1], [0, 1, 7], [0, 7, 10], [0, 10, 11], [1, 5, 9], [5, 11, 4], [11, 10, 2], [10, 7, 6], [7, 1, 8],
        [3, 9, 4], [3, 4, 2], [3, 2, 6], [3, 6, 8], [3, 8, 9], [4, 9, 5], [2, 4, 11], [6, 2, 10], [8, 6, 7], [9, 8, 1],
    ];
    let mut data = MeshData { centre: [0.0; 3], radius: 1.0, ..MeshData::default() };
    for [a, b, c] in faces.map(|face: [usize; 3]| face.map(|corner| corners[corner])) {
        // Each face cut into four, its new corners pushed out onto the ball.
        let middle = |p: [f32; 3], q: [f32; 3]| unit(std::array::from_fn(|k| p[k] + q[k]));
        let (ab, bc, ca) = (middle(a, b), middle(b, c), middle(c, a));
        for face in [[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]] {
            let normal = unit(std::array::from_fn(|k| face[0][k] + face[1][k] + face[2][k]));
            let first = data.vertices.len() as u32;
            for position in face {
                data.vertices.push(Vertex { position, normal: [(normal[0] * 127.0) as i8, (normal[1] * 127.0) as i8, (normal[2] * 127.0) as i8, 127], colour: [255; 4], extra: [0; 4] });
            }
            data.indices.extend([first, first + 1, first + 2]);
        }
    }
    data
}

fn unit(v: [f32; 3]) -> [f32; 3] {
    let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    v.map(|c| c / length)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_head_is_a_closed_ball_of_eighty_faces_each_facing_out_and_marked_as_paint() {
        let head = head();
        assert_eq!(head.indices.len(), 80 * 3);
        for face in head.indices.chunks(3) {
            let [a, b, c] = [face[0], face[1], face[2]].map(|index| head.vertices[index as usize].position);
            let (u, v): ([f32; 3], [f32; 3]) = (std::array::from_fn(|k| b[k] - a[k]), std::array::from_fn(|k| c[k] - a[k]));
            let across = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
            assert!((0..3).map(|k| across[k] * a[k]).sum::<f32>() > 0.0, "wound to face out");
        }
        for vertex in &head.vertices {
            let from: f32 = vertex.position.iter().map(|c| c * c).sum::<f32>().sqrt();
            assert!((from - 1.0).abs() < 1e-5, "{from}");
            assert_eq!(vertex.normal[3], 127, "paint");
        }
    }

    #[test]
    fn only_the_tanks_with_hatches_show_heads_and_the_old_strv_has_no_gunners() {
        assert!(matches!(heads(KIND_TANK), (Some(_), Some(_))));
        assert!(matches!(heads(KIND_STRV), (Some(_), None)));
        assert_eq!(heads(shared::consts::KIND_CB90), (None, None));
    }
}
