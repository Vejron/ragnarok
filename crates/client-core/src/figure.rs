//! The people as both clients pose them ([PEOPLE.md](../../../docs/PEOPLE.md)), drawing nothing:
//! the soldier's skeleton and clips are `rig`'s, mixed by the browser's rules; what is here is what is
//! done to a pose after its clips.
//!
//! - `turns`: the turns, scales and places a soldier's bones are given once its clips have posed them:
//!   the aim's and the twist's bends, the hit's springs, the breath and the glances, the trunk squared
//!   under an overlay, lost limbs and heads.
//! - `gait`: which clips play and how much, how far into each, and the turns laid over them, from what
//!   the soldier is told each frame. The browser runs it for every soldier through `sim-wasm`'s
//!   `People`, and the Quest through `quest/figures.rs`.
//! - `far`: the poses ([PEOPLE.md#the-far-crowd](../../../docs/PEOPLE.md#the-far-crowd)): a gait's clips and turns made into
//!   each bone's place for a soldier's own bones (`mix_gait`), or into the matrices each bone moves its
//!   vertices by for one drawn far off (`FarPoses::pose_gait`), kept until its next pose and placed in
//!   the world each frame.
//! - `ik`: what is laid on a soldier's pose near the camera, after its clips and before it is drawn,
//!   by both clients (the browser through `People`, the Quest through `quest/figures.rs`): the jumps in
//!   it smoothed, the head's sway, the feet stood on the ground, the gun's kick on the right arm and the
//!   left hand on what the right holds.
//! - `canopy`: the parachute over a soldier or an ape ([SOLDIER.md#falling-and-the-parachute](../../../docs/SOLDIER.md#falling-and-the-parachute)):
//!   which part of it is drawn and where as it opens, flies, is cut away or falls to the ground, and how
//!   whoever hangs from it swings.
//! - `ragdoll`: bodies knocked down or falling as they die ([SOLDIER.md#knockdown](../../../docs/SOLDIER.md#knockdown)):
//!   who gets a ragdoll and when, the figure laid on its parts and posed by them, and eased out of it
//!   as it gets up, for both clients, with the ragdolls' physics (`sim::Ragdolls`).

pub mod canopy;
pub mod far;
pub mod gait;
pub mod ik;
pub mod ragdoll;
pub mod turns;
#[cfg(test)]
mod tests;
