//! How things are drawn, written once for both clients ([docs/PARITY.md](../../../docs/PARITY.md)).
//!
//! The Quest (`crates/quest`, `crates/vkengine`) reads these tables as they are. The browser reads
//! them from `client/src/render/looks.generated.json` through `client/src/render/looks.ts`; the test
//! `the_browsers_copy_is_current` writes that file with `UPDATE_PARITY=1 cargo test -p looks` and fails
//! while it is stale. Gameplay numbers stay in `shared`: what is here changes only what is seen.
//!
//! Where the two clients mean to differ, for the Quest's smaller GPU, a value is a [`ByClient`] pair,
//! so the difference is written down rather than drifted into.

pub mod blasts;
pub mod effects;
pub mod emblems;
pub mod engines;
pub mod figure;
pub mod footfall;
pub mod gear;
pub mod ground;
pub mod hull;
pub mod kinds;
pub mod muzzles;
pub mod paint;
pub mod panel;
pub mod prizes;
pub mod ragdolls;
pub mod ranks;
pub mod sights;
pub mod sounds;
pub mod spin;
pub mod tracers;
pub mod tracks;
pub mod trees;
pub mod tyres;
pub mod wear;
pub mod weathering;

pub use kinds::{KindLook, Paint, Searchlight, Slide, look};

/// A value each client has its own of, on purpose: the browser's and the Quest's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ByClient<T> {
    pub browser: T,
    pub quest: T,
}

#[cfg(test)]
mod parity;
