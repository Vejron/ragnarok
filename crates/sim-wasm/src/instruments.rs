//! The instruments' panels for the browser (`client_core::instruments`): the marks its panel pass
//! (`engine/src/passes/panels.ts`) draws, as the Quest's `hud_*` draw them, and the atlas they are
//! written from.

use client_core::instruments::{self, Readings};
use client_core::looks::panel::{self, Mark, Panel, Sheet};
use wasm_bindgen::prelude::*;

/// How many floats a mark is (`looks::panel::Mark`): six vec4s.
pub const MARK_FLOATS: usize = 24;

/// `sheet`'s lines hung at `placed` on a hull at `position` turned by `turn`, as marks about the
/// world's origin, `MARK_FLOATS` floats each.
fn marks(sheet: &Sheet, placed: instruments::Placed, position: [f32; 3], turn: [f32; 4]) -> Vec<f32> {
    let (position, orientation) = placed.on(position.map(f64::from), turn);
    let mut out: Vec<Mark> = Vec::new();
    panel::marks([0.0; 3], &[Panel { position, orientation, fade: 1.0, lines: &sheet.lines }], &mut out);
    out.iter().flat_map(|mark| [mark.centre, mark.along, mark.across, mark.colour, mark.shape, mark.fill].into_iter().flatten()).collect()
}

/// The marks of the dash of a `kind`'s cockpit, its hull at `x`, `y`, `z` turned by `qx`..`qw`, going
/// at `speed`, m/s, rising at `climb`, m/s, `height` metres over what is under it, with the lever it
/// flies with at `power` (0 ..= 1); empty for a kind without a cockpit.
#[allow(clippy::too_many_arguments)]
#[wasm_bindgen(js_name = dashMarks)]
pub fn dash_marks(kind: u8, x: f32, y: f32, z: f32, qx: f32, qy: f32, qz: f32, qw: f32, speed: f32, climb: f32, height: f32, power: f32) -> Vec<f32> {
    let Some(cockpit) = shared::cockpit::cockpit(kind) else { return Vec::new() };
    let turn = [qx, qy, qz, qw];
    let mut sheet = Sheet::default();
    instruments::dash(&mut sheet, Readings::of(turn, speed, climb, height, power));
    marks(&sheet, instruments::dash_placed(&cockpit), [x, y, z], turn)
}

/// The marks of a car's speedometer, its needle's pivot at `px`, `py`, `pz` in the car's frame, the
/// car at `x`, `y`, `z` turned by `qx`..`qw` and going at `speed`, m/s.
#[allow(clippy::too_many_arguments)]
#[wasm_bindgen(js_name = speedoMarks)]
pub fn speedo_marks(px: f32, py: f32, pz: f32, x: f32, y: f32, z: f32, qx: f32, qy: f32, qz: f32, qw: f32, speed: f32) -> Vec<f32> {
    let mut sheet = Sheet::default();
    instruments::speedo(&mut sheet, speed);
    marks(&sheet, instruments::speedo_placed([px, py, pz]), [x, y, z], [qx, qy, qz, qw])
}

/// The atlas the panels' letters are written from, a PNG (`looks::panel::ATLAS_PICTURE`).
#[wasm_bindgen(js_name = panelAtlas)]
pub fn panel_atlas() -> Vec<u8> {
    panel::ATLAS_PICTURE.to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_helicopters_dash_gives_whole_marks_and_a_jeep_none() {
        let marks = dash_marks(shared::consts::KIND_HELI, 10.0, 50.0, -20.0, 0.0, 0.0, 0.0, 1.0, 30.0, 1.0, 40.0, 0.5);
        assert!(!marks.is_empty() && marks.len().is_multiple_of(MARK_FLOATS));
        assert!(dash_marks(shared::consts::KIND_JEEP, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0).is_empty());
    }
}
