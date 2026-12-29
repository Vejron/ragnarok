//! The parachutes (SOLDIER.md#falling-and-the-parachute): `parachute.glb`, the part of it that shows and where being
//! `client_core::figure::canopy`'s, as in the browser's `render/canopy.ts`. A soldier's canopy is kept with their gait
//! (`figures.rs`); an ape's and the player's own are kept here, and those a vehicle dropped from an aeroplane comes down under
//! (`client_core::cluster`, VEHICLES.md#dropped-by-parachute), of `cargo_chute.glb`, as in the browser's `render/cargochutes.ts`.

use anyhow::{Context, Result};
use client_core::cluster::{Clusters, SLING};
use client_core::figure::canopy::{Canopy, HEAP, STAGES, Shown, Under};
use std::collections::HashMap;
use std::path::Path;
use vkengine::engine::{Body, Engine, Finish, ShapeId};
use vkengine::models::Model;

/// The lines are a pixel or less beyond this from the eye, and not drawn, metres, as the browser's `LINES_RANGE`.
const LINES_RANGE: f64 = 120.0;
/// And of the canopies over a vehicle, which are thicker, as the browser's `render/cargochutes.ts` has it.
const CARGO_LINES_RANGE: f64 = 220.0;

/// Where the risers of the player's own canopy go past the head, metres under the eyes: the toggles are then a little over them.
pub const UNDER_EYES: f64 = 0.2;

/// The stages of `parachute.glb` or `cargo_chute.glb`, each cloth and its lines, the heap on the ground, and the straps a vehicle hangs by, in the engine.
pub struct Shapes {
    stages: [[ShapeId; 2]; STAGES],
    heap: ShapeId,
    sling: Option<ShapeId>,
}

impl Shapes {
    pub fn load(engine: &mut Engine, dir: &Path, file: &str) -> Result<Self> {
        let path = dir.join(file);
        let bytes = std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
        let model = Model::read(&bytes)?;
        let mut shape = |name: &str| -> Result<ShapeId> { engine.add_shape(&model.shape(|node| node == name).with_context(|| format!("{name} of {file}"))?) };
        let stages = (0..STAGES).map(|stage| Ok([shape(&format!("stage_{stage}"))?, shape(&format!("lines_{stage}"))?])).collect::<Result<Vec<_>>>()?;
        let (heap, sling) = (shape("heap")?, model.origin("sling").map(|_| shape("sling")).transpose()?);
        Ok(Self { stages: stages.try_into().expect("as many as asked for"), heap, sling })
    }

    /// `canopy` as it is now, in its owner's `colour` (sRGB), seen from `eye`; `ground` is the terrain's height under
    /// (x, z), metres, which one that has been landed under falls to.
    pub fn draw(&self, canopy: &mut Canopy, colour: u32, eye: [f64; 3], ground: impl Fn(f64, f64) -> Option<f64>, bodies: &mut Vec<Body>) {
        if let Some(height) = canopy.falls_to().and_then(|[x, z]| ground(x, z)) {
            canopy.lies_on(height);
        }
        if let Some(shown) = canopy.shown() {
            self.put(&shown, Some(colour), eye, LINES_RANGE, bodies);
        }
    }

    /// The canopies of every vehicle that hangs from its own, or has just come down under them, `seconds` on, seen from `eye`.
    pub fn draw_cargo(&self, cargo: &mut Clusters, seconds: f32, eye: [f64; 3], ground: impl Fn(f64, f64) -> Option<f64>, bodies: &mut Vec<Body>) {
        for (_, shown) in cargo.frame(f64::from(seconds), ground) {
            self.put(&shown, None, eye, CARGO_LINES_RANGE, bodies);
        }
    }

    /// One part of a canopy where it is `shown`, its cloth in `colour` (sRGB) or its own, its lines only within `reach` metres of `eye`.
    fn put(&self, shown: &Shown, colour: Option<u32>, eye: [f64; 3], reach: f64, bodies: &mut Vec<Body>) {
        let away = (0..3).map(|k| (shown.at[k] - eye[k]).powi(2)).sum::<f64>().sqrt();
        let finish = Finish::painted(colour, 0.0);
        let mut put = |shape: ShapeId| bodies.push(Body { shape, position: shown.at, orientation: shown.turn.map(|q| q as f32), scale: shown.scale as f32, glow: 0.0, finish });
        match shown.part {
            HEAP => put(self.heap),
            SLING => self.sling.into_iter().for_each(put),
            stage => {
                let [cloth, lines] = self.stages[stage];
                put(cloth);
                if away < reach {
                    put(lines);
                }
            }
        }
    }
}

/// The canopies that no soldier's gait keeps: the apes', by their players' ids, the player's own, and those of vehicles.
#[derive(Default)]
pub struct Chutes {
    apes: HashMap<u32, (Canopy, bool)>,
    pub own: Canopy,
    pub cargo: Clusters,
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
