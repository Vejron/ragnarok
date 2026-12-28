//! What is painted on the world's military airfields and stands about on them (GAME-MODES.md#the-front),
//! as the browser's `render/airfields.ts` draws it from the same table (`shared::airfield::fittings`):
//! the strips' bars, strokes and edge lines, the line aircraft taxi by, the marks on the stands, the windsock, and
//! the lamps along the strips, which are lit as it gets dark. The asphalt they lie on and the
//! buildings are in the tiles.

use anyhow::Result;
use shared::airfield::{Field, Fitting, fittings};
use shared::world::Airfield;
use vkengine::arena::Vertex;
use vkengine::effects;
use vkengine::engine::{Body, Engine, Finish, MeshData, ShapeId};
use vkengine::particles::Pool;

/// Airfields further than this from the eye are not drawn, metres.
const REACH: f64 = 2500.0;
/// How much of its colour a lamp gives off as light, unlit by day and at full night.
const DIM: f32 = 0.35;
const LIT: f32 = 3.0;
/// How far off a lamp still has a glow round it, metres, how bright that is at full night, and how far
/// across the lamp is taken to be, metres.
const HALO_RANGE: f64 = 160.0;
const GLOW: f32 = 4.0;
const GLOW_SIZE: f32 = 0.8;

/// The world's airfields, and the shapes every one of them has.
pub struct Airfields {
    fields: Vec<Field>,
    paint: ShapeId,
    lamps: ShapeId,
    /// Each lamp of an airfield.
    lit: Vec<Fitting>,
}

/// `boxes` as one shape, in the frame of a model: +X right of the strips, and -Z along them.
fn shape<'a>(boxes: impl Iterator<Item = &'a Fitting>) -> MeshData {
    let mut data = MeshData::default();
    for fitting in boxes {
        let [u, y, v] = fitting.at;
        let (at, half) = ([v, y, -u], [fitting.half[2], fitting.half[1], fitting.half[0]]);
        let [_, r, g, b] = fitting.colour().to_be_bytes();
        // Each of its faces: the way it looks, and the two ways it spreads, turned so that it is seen from outside.
        for (axis, out) in (0..3).flat_map(|axis| [(axis, 1.0), (axis, -1.0)]) {
            // What lies on the ground is never seen from below.
            if (axis, out) == (1, -1.0) {
                continue;
            }
            let (across, up) = ((axis + 1) % 3, (axis + 2) % 3);
            let mut normal = [0; 4];
            normal[axis] = (127.0 * out) as i8;
            let first = data.vertices.len() as u32;
            for (s, t) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let mut position = at;
                position[axis] += out * half[axis];
                position[across] += s * out * half[across];
                position[up] += t * half[up];
                data.vertices.push(Vertex { position, normal, colour: [r, g, b, 255], extra: [0; 4] });
            }
            data.indices.extend([0, 1, 2, 0, 2, 3].map(|corner| first + corner));
        }
    }
    data.radius = data.vertices.iter().map(|v| v.position.iter().map(|c| c * c).sum::<f32>().sqrt()).fold(0.0, f32::max);
    data
}

impl Airfields {
    /// Those of a world, or `None` if it has none.
    pub fn load(engine: &mut Engine, airfields: &[Airfield]) -> Result<Option<Self>> {
        if airfields.is_empty() {
            return Ok(None);
        }
        let all = fittings();
        let [lamps, paint] = [true, false].map(|shines| shape(all.iter().filter(|fitting| fitting.shines() == shines)));
        Ok(Some(Self { fields: airfields.iter().map(Field::of).collect(), paint: engine.add_shape(&paint)?, lamps: engine.add_shape(&lamps)?, lit: all.into_iter().filter(Fitting::shines).collect() }))
    }

    /// Draws them as seen from `eye`, `seconds` on since the last frame, their lamps lit by `night`, 0 by day to 1.
    pub fn draw(&self, eye: [f64; 3], night: f32, seconds: f32, bodies: &mut Vec<Body>, glows: &mut Pool) {
        for field in &self.fields {
            let [x, z] = field.middle.map(f64::from);
            if (x - eye[0]).hypot(z - eye[2]) > REACH {
                continue;
            }
            let (sin, cos) = (field.yaw / 2.0).sin_cos();
            let body = |shape: ShapeId, glow: f32| Body { shape, position: [x, f64::from(field.base), z], orientation: [0.0, sin, 0.0, cos], scale: 1.0, glow, finish: Finish::PLAIN };
            bodies.extend([body(self.paint, 0.0), body(self.lamps, DIM + (LIT - DIM) * night)]);
            if night < 0.05 {
                continue;
            }
            for lamp in &self.lit {
                let [u, y, v] = lamp.at;
                let [x, z] = field.world([u, v]).map(f64::from);
                if (x - eye[0]).hypot(z - eye[2]) < HALO_RANGE {
                    effects::halo(glows, [x, f64::from(field.base + y + 0.15), z], GLOW_SIZE, seconds.max(1.0 / 240.0) * 2.0, lamp.colour(), GLOW * night);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_airfields_paint_lies_on_its_strips_and_faces_up() {
        let all = fittings();
        let paint = shape(all.iter().filter(|fitting| !fitting.shines()));
        let field = Field { middle: [0.0; 2], yaw: 0.0, base: 0.0 };
        for corners in paint.indices.chunks(3) {
            let [a, b, c] = std::array::from_fn(|k| paint.vertices[corners[k] as usize]);
            let (u, v): ([f32; 3], [f32; 3]) = (std::array::from_fn(|k| b.position[k] - a.position[k]), std::array::from_fn(|k| c.position[k] - a.position[k]));
            let wound = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
            assert!((0..3).map(|k| wound[k] * f32::from(a.normal[k])).sum::<f32>() > 0.0, "a face is seen from inside: {:?}", a.position);
        }
        // Facing north, the strips are to the west of the middle, and run north and south.
        let [along, across] = [2, 0].map(|k| paint.vertices.iter().map(|v| v.position[k]).fold([f32::MAX, f32::MIN], |[least, most], at| [least.min(at), most.max(at)]));
        assert!(along[0] < -185.0 && along[1] > 185.0 && across[0] < -80.0 && across[1] < 60.0, "{along:?}, {across:?}");
        assert!(paint.vertices.iter().all(|v| field.covers([v.position[0], v.position[2]], 0.0)));
    }
}
