//! Types and constants shared by the Ragnarok server and tools.
//!
//! The browser client's copies are generated from here: the messages and components
//! (`client/src/net/*.generated.ts`, by this crate's tests), the constants (`consts.generated.ts`, by
//! `npm run gen:consts`) and the tables (`tables.generated.json`). The flag and kind constants in
//! `client/src/net/codec.ts` are checked against these by `consts-parity.spec.ts`.

pub mod airfield;
pub mod anatomy;
pub mod ape;
pub mod armor;
pub mod carve;
pub mod cockpit;
pub mod consts;
pub mod construct;
pub mod day;
pub mod dealer;
pub mod disc_golf;
pub mod facade;
pub mod files;
pub mod ghost;
pub mod golf;
pub mod interior;
pub mod items;
pub mod lifts;
pub mod lambert93;
pub mod mounts;
pub mod movement;
pub mod protocol;
pub mod quant;
pub mod quat;
pub mod ranks;
pub mod replicated;
pub mod terrain;
pub mod vehicles;
pub mod vec3;
pub mod waves;
pub mod wind;
pub mod windows;
pub mod ski;
pub mod station;
pub mod swim;
pub mod world;
