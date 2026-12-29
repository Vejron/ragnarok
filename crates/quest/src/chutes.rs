//! The parachutes (SOLDIER.md#falling-and-the-parachute): `parachute.glb`, the part of it that shows and where being
//! `client_core::figure::canopy`'s, as in the browser's `render/canopy.ts`. A soldier's canopy is kept with their gait
//! (`figures.rs`); an ape's and the player's own are kept here.

use anyhow::{Context, Result};
use client_core::figure::canopy::{Canopy, HEAP, STAGES, Under};
use std::collections::HashMap;
use std::path::Path;
use vkengine::engine::{Body, Engine, Finish, ShapeId};
use vkengine::models::Model;

/// The lines are a pixel or less beyond this from the eye, and not drawn, metres, as the browser's `LINES_RANGE`.
const LINES_RANGE: f64 = 120.0;

/// Where the risers of the player's own canopy go past the head, metres under the eyes: the toggles are then a little over them.
pub const UNDER_EYES: f64 = 0.2;

/// The stages of `parachute.glb`, each cloth and its lines, and the heap on the ground, in the engine.
pub struct Shapes {
    stages: [[ShapeId; 2]; STAGES],
    heap: ShapeId,
}

impl Shapes {
    pub fn load(engine: &mut Engine, dir: &Path) -> Result<Self> {
        let path = dir.join("parachute.glb");
        let bytes = std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
        let model = Model::read(&bytes)?;
        let mut shape = |name: &str| -> Result<ShapeId> { engine.add_shape(&model.shape(|node| node == name).with_context(|| format!("{name} of parachute.glb"))?) };
        let stages = (0..STAGES).map(|stage| Ok([shape(&format!("stage_{stage}"))?, shape(&format!("lines_{stage}"))?])).collect::<Result<Vec<_>>>()?;
        Ok(Self { stages: stages.try_into().expect("as many as asked for"), heap: shape("heap")? })
    }

    /// `canopy` as it is now, in its owner's `colour` (sRGB), seen from `eye`; `ground` is the terrain's height under
    /// (x, z), metres, which one that has been landed under falls to.
    pub fn draw(&self, canopy: &mut Canopy, colour: u32, eye: [f64; 3], ground: impl Fn(f64, f64) -> Option<f64>, bodies: &mut Vec<Body>) {
        if let Some(height) = canopy.falls_to().and_then(|[x, z]| ground(x, z)) {
            canopy.lies_on(height);
        }
        let Some(shown) = canopy.shown() else { return };
        let away = (0..3).map(|k| (shown.at[k] - eye[k]).powi(2)).sum::<f64>().sqrt();
        let finish = Finish::painted(Some(colour), 0.0);
        let mut put = |shape: ShapeId| bodies.push(Body { shape, position: shown.at, orientation: shown.turn.map(|q| q as f32), scale: shown.scale as f32, glow: 0.0, finish });
        if shown.part == HEAP {
            put(self.heap);
            return;
        }
        let [cloth, lines] = self.stages[shown.part];
        put(cloth);
        if away < LINES_RANGE {
            put(lines);
        }
    }
}

/// The canopies that no soldier's gait keeps: the apes', by their players' ids, and the player's own.
#[derive(Default)]
pub struct Chutes {
    apes: HashMap<u32, (Canopy, bool)>,
    pub own: Canopy,
}

impl Chutes {
    /// Starts a frame: the canopies of apes not seen in the one before are forgotten.
    pub fn begin(&mut self) {
        self.apes.retain(|_, (_, seen)| std::mem::take(seen));
    }

    /// Ape `id`'s canopy, moved on by `seconds` to what is seen of them.
    pub fn ape(&mut self, id: u32, under: &Under, seconds: f32) -> &mut Canopy {
        let (canopy, seen) = self.apes.entry(id).or_default();
        *seen = true;
        canopy.update(under, f64::from(seconds));
        canopy
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_parachutes_file_has_every_stage_its_lines_and_the_heap_and_the_toggles_are_where_the_hands_are() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../client/public/models/parachute.glb");
        let bytes = std::fs::read(path).unwrap();
        let model = Model::read(&bytes).unwrap();
        let nodes = (0..STAGES).flat_map(|stage| [format!("stage_{stage}"), format!("lines_{stage}")]).chain(["heap".to_owned()]);
        for name in nodes {
            assert!(!model.shape(|node| node == name).unwrap().vertices.is_empty(), "{name}");
        }
        let grip = shared::consts::CHUTE_GRIP;
        for stage in 0..STAGES {
            let lines = model.shape(|node| node == format!("lines_{stage}")).unwrap();
            for side in [-1.0, 1.0] {
                let toggle = [side * grip[0], grip[1], -grip[2]];
                let nearest = lines.vertices.iter().map(|v| (0..3).map(|k| (v.position[k] - toggle[k]).powi(2)).sum::<f32>().sqrt()).fold(f32::MAX, f32::min);
                assert!(nearest < 0.07, "stage {stage}: {nearest} m from the hand");
            }
        }
    }
}
