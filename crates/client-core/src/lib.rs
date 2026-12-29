//! The game client without drawing (QUEST.md): what the browser's `client/src/net` and the local
//! soldier's prediction do, in Rust, on `shared` and `sim` directly rather than through WASM.
//!
//! - `session`: the WebTransport session to the server, its datagrams and its reliable stream.
//! - `messages`: every server message, decoded by its tag into `shared::protocol`'s structs.
//! - `frames`: the reliable stream's length-prefixed framing.
//! - `replica`: snapshots rebuilt on the baselines they name.
//! - `clock`: the server's tick as it arrives, the interpolation delay, and the round trip.
//! - `cluster`: the canopies of a vehicle dropped from an aeroplane, as both clients draw them.
//! - `health`: whether the session is dead or out of step, and what to do about it.
//! - `backoff`: delays between reconnects.
//! - `link`: a client kept in a game, connecting again when its session dies or falls out of step.
//! - `audible`: what is heard of the vehicles and of what flies, decided for both clients: which
//!   engines, projectiles and sirens, and how each layer of each sounds this frame; each client makes
//!   the sound (the browser through `sim-wasm`'s `Audible`, the Quest through its mixer).
//! - `entities`: everyone else as both clients draw them: each snapshot rebuilt, every entity's recent
//!   snapshots kept and sampled at the render tick into flat numbers in the game's units, and for the
//!   browser what the game reads of each snapshot at once (its `Others`, through `sim-wasm`).
//! - `figure`: the people as both clients pose them: the gait that chooses each soldier's clips and
//!   the turns its bones are given, and the poses made of them, near and in the far crowd, which the
//!   browser runs through `sim-wasm`'s `People` and the Quest through `quest/figures.rs`.
//! - `flag`: a battle's flags: whose flies from each pole, how high, and how the cloth hangs on the wind.
//! - `flinch`: vehicles rocking from the blows that land on them, as both clients draw them.
//! - `others`: what the Quest draws of everyone else, read from `entities`' sampled numbers.
//! - `rounds`: gun rounds in flight, flown from where the server says each left, for both clients:
//!   held in `entities`, the browser's through `sim-wasm`'s `Others`.
//! - `mounted`: a vehicle's gun rounds in flight, flown from the muzzle as its gun counts them.
//! - `predict`: the local soldier, stepped ahead of the server and put right by each snapshot.
//! - `drive`: the vehicle the local player drives, predicted the same way.
//! - `titan`: a Titan's limbs as they are drawn, and its fists as a pilot's own hands ask for them.
//! - `world`: the world's manifest and tiles, read from a directory, into the predicting physics.
//! - `files`: the world's files, models and sounds fetched from the server into that directory.
//! - `client`: all of it together, as one game session a frame loop drives.
//! - `looks` and `rig`, re-exported: how things are drawn, and the people's skeletons and clips mixed
//!   into poses, which the logic here shares with both clients' drawing.
//!
//! `session`, `link`, `files` and `client` need the `native` feature (tokio, QUIC, the file fetch).
//! The rest builds for any target, the browser's WASM too (PARITY.md).

pub mod audible;
pub mod backoff;
#[cfg(feature = "native")]
pub mod client;
pub mod clock;
pub mod cluster;
pub mod drive;
pub mod entities;
pub mod feedback;
pub mod figure;
#[cfg(feature = "native")]
pub mod files;
pub mod flag;
pub mod flinch;
pub mod fold;
pub mod frames;
pub mod health;
pub mod instruments;
#[cfg(feature = "native")]
pub mod link;
pub mod messages;
pub mod mounted;
pub mod others;
pub mod predict;
pub mod replica;
pub mod rounds;
#[cfg(feature = "native")]
pub mod session;
pub mod shells;
pub mod titan;
pub mod world;

pub use {looks, rig};

#[cfg(feature = "native")]
pub use client::{Barrel, Client, Intent};
#[cfg(feature = "native")]
pub use link::{Link, Standing};
#[cfg(feature = "native")]
pub use session::{Endpoint, Server, Session};
