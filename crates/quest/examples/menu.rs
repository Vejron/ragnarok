//! The menu as the headset lays it out (`quest::menu`), written out as lines for `vkengine`'s `shot`
//! example to draw on the Mac:
//!
//! ```sh
//! cargo run -p quest --example menu -- first /tmp/menu.lines
//! cargo run --release -p vkengine --example shot -- --at 300,-528 --panel /tmp/menu.lines --out menu.png
//! ```
//!
//! The first argument is how it stands: `first` (the first start, nothing chosen), `changed` (in
//! the game, with another colour chosen since joining), `name` (the keyboard, a name being typed),
//! `voice` (the voice channel's keyboard, a code being typed) or `stopped` (the link to the game
//! stopped). `shot` hangs a panel 0.4 m from the eyes, where the
//! headset hangs this one 1.4 m off, so the lines are shrunk to look as big.

use anyhow::{Result, bail};
use quest::menu::{Choices, Menu, Turning};
use vkengine::hud::write_lines;

/// How much nearer `shot` hangs a panel than the headset hangs this one.
const NEARER: f32 = 0.4 / 1.4;

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [state, out] = args.as_slice() else { bail!("usage: menu <first|changed|name|voice|stopped> <out.lines>") };
    let mut menu = Menu::new(Choices::default(), true);
    // Eyes at the origin looking along -z: the panel hangs ahead of them.
    let (middle, _) = menu.hang([0.0, 1.6, 0.0], [0.0, 0.0, -1.0]);
    // The pointer held from 1 m in front of the panel's middle at a point on it, metres from its middle.
    let at = |point: [f32; 2]| {
        let from = [middle[0], middle[1], middle[2] + 1.0];
        let along = [point[0], point[1], -1.0];
        let length = (along[0] * along[0] + along[1] * along[1] + 1.0f32).sqrt();
        (from, along.map(|c| c / length))
    };
    match state.as_str() {
        "first" => {}
        "changed" => {
            menu.choices = Choices { name: "Björn".into(), color: Some(4), turning: Turning::Smooth, ..Choices::default() };
            menu.joined();
            menu.choices.color = Some(9);
        }
        "name" => {
            menu.choices.name = "Björn Y".into();
            menu.lines();
            // The name's button, pressed.
            menu.point(Some(at([0.06, 0.25])), true);
        }
        "voice" => {
            menu.lines();
            // The voice channel's button, pressed, then 7 and A on its keyboard.
            menu.point(Some(at([0.06, -0.14])), true);
            for key in [[0.108, 0.16], [-0.288, 0.004]] {
                menu.lines();
                menu.point(Some(at(key)), false);
                menu.point(Some(at(key)), true);
            }
        }
        "stopped" => {
            menu.choices.name = "Björn".into();
            menu.joined();
            menu.stopped("the connection keeps falling out of step with the server: corrections of 3.2 m");
        }
        other => bail!("no such state {other}"),
    }
    menu.lines();
    // The pointer on the panel's left, over the turning's first button.
    menu.point(Some(at([-0.12, -0.045])), false);
    let lines: Vec<_> = menu
        .lines()
        .iter()
        .map(|line| vkengine::hud::Line { from: line.from.map(|c| c * NEARER), to: line.to.map(|c| c * NEARER), radius: line.radius * NEARER, breadth: line.breadth * NEARER, ..*line })
        .collect();
    std::fs::write(out, write_lines(&lines))?;
    Ok(())
}
