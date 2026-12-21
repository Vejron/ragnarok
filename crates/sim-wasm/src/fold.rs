//! A folding machine as the browser draws it (`client_core::fold`): one `FoldFrames` for each Skua
//! drawn, made from its model's file, which runs its fold and its walk and writes each frame's parts
//! to one flat list of numbers in this module's memory. `client/src/render/skua.ts` places its
//! model's nodes from that.

use client_core::fold::{Folder, Placed, Rig, Seen};
use wasm_bindgen::prelude::*;

/// Where each thing a frame says starts in `FoldFrames`' numbers, as `render/skua.ts` reads them.
/// How far into its other form it is drawn, 0 (as the model is built) to 1.
pub const AMOUNT: usize = 0;
/// Whether a fold began this frame, 1 or 0.
pub const BEGAN: usize = 1;
/// Whether each foot (left, right) came down this frame, 1 or 0.
pub const FEET_DOWN: usize = 2;
/// How far above where its hull is it is drawn, metres: it sinks into each stride.
pub const LIFT: usize = 4;
/// Every folding node, in `names`' order, each where it is and how it is turned in the hull's frame,
/// x, y, z and x, y, z, w.
pub const PARTS: usize = 5;
/// How many numbers each part takes.
pub const PART: usize = 7;

/// One folding machine as it is drawn from frame to frame.
#[wasm_bindgen]
pub struct FoldFrames {
    rig: Rig,
    folder: Folder,
    placed: Vec<Placed>,
    /// The last frame's numbers, never reallocated, so `outPtr` holds.
    out: Vec<f32>,
}

#[wasm_bindgen]
impl FoldFrames {
    /// The folding parts of the model whose file is `glb`.
    ///
    /// # Errors
    ///
    /// Fails if the bytes are not a `.glb` file none of whose nodes folds.
    #[wasm_bindgen(constructor)]
    pub fn new(glb: &[u8]) -> Result<FoldFrames, JsError> {
        FoldFrames::read(glb).ok_or_else(|| JsError::new("a model none of whose nodes folds"))
    }

    /// The names of the model's folding nodes, in the order a frame writes them.
    pub fn names(&self) -> Vec<String> {
        self.rig.nodes.iter().map(|node| node.name.clone()).collect()
    }

    /// A frame `seconds` after the one before, of a machine of kind `kind` whose hull is at `x`, `y`,
    /// `z` and turned by `qx`..`qw`, the ground `drop` metres under it (infinite over none), its guns
    /// turned `yaw` and `pitch` from the hull and `shots` rounds fired from them (`Folder::frame`). What
    /// it says is at `outPtr`.
    #[allow(clippy::too_many_arguments)]
    pub fn frame(&mut self, kind: u8, x: f64, y: f64, z: f64, qx: f32, qy: f32, qz: f32, qw: f32, drop: f32, yaw: f32, pitch: f32, shots: u32, flags: u8, seconds: f32) {
        let seen = Seen { kind, position: [x, y, z], rotation: [qx, qy, qz, qw], drop, aim: [yaw, pitch], shots, flags };
        let told = self.folder.frame(&self.rig, &seen, seconds, &mut self.placed);
        self.out[AMOUNT] = told.amount;
        self.out[BEGAN] = f32::from(u8::from(told.began));
        for side in 0..2 {
            self.out[FEET_DOWN + side] = f32::from(u8::from(told.feet[side]));
        }
        self.out[LIFT] = told.lift;
        for (index, placed) in self.placed.iter().enumerate() {
            let at = PARTS + index * PART;
            self.out[at..at + 3].copy_from_slice(&placed.at);
            self.out[at + 3..at + 7].copy_from_slice(&placed.turn);
        }
    }

    /// Where the last frame's numbers start in this module's memory, a byte offset. It does not move.
    #[wasm_bindgen(js_name = outPtr)]
    pub fn out_ptr(&self) -> usize {
        self.out.as_ptr() as usize
    }
}

impl FoldFrames {
    fn read(glb: &[u8]) -> Option<FoldFrames> {
        let rig = Rig::read(glb).ok()?;
        let out = vec![0.0; PARTS + rig.nodes.len() * PART];
        Some(FoldFrames { rig, folder: Folder::default(), placed: Vec::new(), out })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::consts::{KIND_SKUA, KIND_SKUA_ROBOT, SKUA_HIP};

    #[test]
    fn a_frame_writes_what_it_says_and_every_part_where_the_browser_reads_them() {
        let glb = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../client/public/models/skua.glb")).unwrap();
        let mut frames = FoldFrames::read(&glb).unwrap();
        let names = frames.names();
        assert_eq!(frames.out.len(), PARTS + names.len() * PART);
        frames.frame(KIND_SKUA, 0.0, 6.0, 0.0, 0.0, 0.0, 0.0, 1.0, 6.8, 0.0, 0.0, 0, 0, 0.016);
        assert_eq!(frames.out[AMOUNT..PARTS], [0.0; 5]);
        // Folded, it is drawn part of the way there, and the fold is said to have begun.
        frames.frame(KIND_SKUA_ROBOT, 0.0, 6.0, 0.0, 0.0, 0.0, 0.0, 1.0, 6.8, 0.0, 0.0, 0, 0, 0.5);
        assert!(frames.out[AMOUNT] > 0.1 && frames.out[AMOUNT] < 0.5 && frames.out[BEGAN] == 1.0, "{:?}", &frames.out[..PARTS]);
        // Seen first as the robot, its right thigh hangs from its hip.
        let mut robot = FoldFrames::read(&glb).unwrap();
        robot.frame(KIND_SKUA_ROBOT, 0.0, 6.0, 0.0, 0.0, 0.0, 0.0, 1.0, 6.8, 0.0, 0.0, 0, 0, 0.016);
        let at = PARTS + names.iter().position(|name| name == "thigh_R").unwrap() * PART;
        assert_eq!(robot.out[at..at + 3], SKUA_HIP);
        assert_eq!(robot.out_ptr(), robot.out.as_ptr() as usize);
        assert!(FoldFrames::read(&[1, 2, 3]).is_none());
    }
}
