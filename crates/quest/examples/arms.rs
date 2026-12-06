//! The player's own arms as the headset poses them (`quest::hands`), written out as joint matrices
//! for `vkengine`'s `shot` example to draw on the Mac, where there are no controllers:
//!
//! ```sh
//! cargo run -p quest --example arms -- client/public/models/player.glb 2 /tmp/arms.joints
//! cargo run --release -p vkengine --example shot -- --up 1.6 --pitch -25 \
//!   --model client/public/models/player.glb#body_soldier_m+weapon_ak5@=/tmp/arms.joints
//! ```
//!
//! The arguments are the soldier's file, the item in hand (`ITEM_*`, 2 the AK5, 0 nothing) and the
//! file to write: 12 little-endian floats a joint. The hands are held as someone holds them out in
//! front of their chest, 1.25 m over the floor and 0.35 m ahead of the eyes, pointing ahead.

use anyhow::{Context, Result};
use quest::hands::{Hands, Held};
use vkengine::models::Model;

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [model, item, out] = args.as_slice() else { anyhow::bail!("usage: arms <player.glb> <item> <out.joints>") };
    let bytes = std::fs::read(model).with_context(|| format!("no model at {model}"))?;
    let rig = Model::read(&bytes)?.rig()?;
    let hands = Hands::new(&rig).context("the rig has no arms")?;
    let level = [0.0, 0.0, 0.0, 1.0];
    let mut joints = Vec::new();
    let gun = hands.place(&rig, item.parse()?, Some(Held { palm: [-0.18, 1.25, -0.35], aim: level }), Some(Held { palm: [0.18, 1.25, -0.35], aim: level }), &mut joints);
    if let Some(gun) = gun {
        println!("the muzzle is at {:?}, pointing {:?}", gun.muzzle, gun.along);
    }
    let bytes: Vec<u8> = joints.iter().flatten().flat_map(|value| value.to_le_bytes()).collect();
    std::fs::write(out, bytes).with_context(|| format!("writing {out}"))?;
    Ok(())
}
