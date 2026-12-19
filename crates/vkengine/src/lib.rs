//! The Vulkan renderer of the native client ([docs/QUEST.md](../../../docs/QUEST.md#the-engine)), built to
//! what the spike measured a Quest 3 can afford: one pass for both eyes at 4× MSAA resolved in
//! the tile, the colour tone mapped as it is shaded, and one shadow cascade.
//!
//! - [`gpu`]: the device, and the buffers and images made on it.
//! - [`arena`]: every mesh's vertices and indices in two buffers.
//! - [`engine`]: the scene and the frame that draws it.
//! - [`clouds`]: the clouds' noise, where the wind has carried them, and the compute work that draws them.
//! - [`models`]: the game's `.glb` models read into shapes for bodies, the things that move.
//! - [`particles`]: smoke, dust, fire and sparks, worked out from each one's age on the GPU.
//! - [`effects`]: what a blast, a muzzle and a strike throw out, as particles.
//! - [`falling`]: felled trees coming down.
//! - [`lamps`]: headlights, searchlights and the flashes of muzzles and blasts, which light what is near them.
//! - [`horizon`]: the far shadows, the sun's horizon over the tops of the tiles round the eyes.
//! - [`debris`]: what a blast throws out of a building and what falls off it, and the smoke after.
//! - [`hud`]: panels of lines, words, icons and a map the player reads, hung in the world.
//! - [`map`]: the world's map tiles round the player, read for the HUD's map.
//! - [`ruts`]: the marks tyres and tracks leave on the ground, which fade away.
//! - [`streaks`]: the light a round in the air draws behind it, a tracer.
//! - [`rig`]: a skinned model's skeleton and clips, mixed into a pose: the `rig` crate, which the
//!   browser poses its people with too, re-exported.
//! - [`world`]: a world's tiles meshed by `worldmesh` on a worker thread and kept round the player.
//! - [`light`]: the sun, the sky's fill and the haze.
//!
//! It knows nothing of OpenXR: the headset app hands it a device and its swapchain's images, and on a
//! desktop it makes a device of its own and draws into an image (`examples/shot.rs`).

pub mod arena;
pub mod bark;
pub mod clouds;
pub mod debris;
pub mod effects;
pub mod engine;
pub mod falling;
pub mod gpu;
pub mod horizon;
pub mod hud;
pub mod lamps;
pub mod light;
pub mod map;
pub mod maths;
pub mod models;
pub mod particles;
pub mod parts;
pub mod passes;
pub mod resolution;
pub use rig;
pub mod ruts;
pub mod streaks;
pub mod sward;
pub mod trees;
pub mod world;

pub use ash;
