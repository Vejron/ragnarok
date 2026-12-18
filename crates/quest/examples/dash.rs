//! A cockpit's dash or a car's speedometer as both clients lay it out (`client_core::instruments`),
//! written out as lines for `vkengine`'s `shot` example to draw on the Mac, where there is no game:
//!
//! ```sh
//! cargo run -p quest --example dash -- banked /tmp/dash.lines
//! cargo run --release -p vkengine --example shot -- --at 300,-528 --panel /tmp/dash.lines --out dash.png
//! ```
//!
//! The first argument is what it reads: `level` (cruising north at 180 km/h, 120 m up), `banked`
//! (turning right through east at 30° of bank, climbing at 4 m/s), `diving` (nose 20° down, rolled
//! left, falling fast) or `car` (a car's speedometer at 90 km/h). The second is the file to write
//! (`hud::write_lines`).

use anyhow::{Result, bail};
use client_core::instruments::{self, Readings};
use vkengine::hud::{Sheet, write_lines};

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [state, out] = args.as_slice() else { bail!("usage: dash <level|banked|diving|car> <out.lines>") };
    let mut sheet = Sheet::default();
    let readings = |speed: f32, height: f32, climb: f32, heading: f32, pitch: f32, roll: f32, power: f32| Readings {
        speed: speed / 3.6,
        height,
        climb,
        heading: heading.to_radians(),
        pitch: pitch.to_radians(),
        roll: roll.to_radians(),
        power,
    };
    match state.as_str() {
        "level" => instruments::dash(&mut sheet, readings(180.0, 120.0, 0.0, 0.0, 0.0, 0.0, 0.6)),
        "banked" => instruments::dash(&mut sheet, readings(212.0, 84.0, 4.0, 95.0, 6.0, 30.0, 0.8)),
        "diving" => instruments::dash(&mut sheet, readings(278.0, 310.0, -9.0, 233.0, -20.0, -45.0, 0.2)),
        "car" => instruments::speedo(&mut sheet, 25.0),
        _ => bail!("no such reading: {state}"),
    }
    std::fs::write(out, write_lines(&sheet.lines))?;
    Ok(())
}
