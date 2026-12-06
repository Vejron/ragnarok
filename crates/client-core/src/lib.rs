//! The game client without drawing (QUEST.md): what the browser's `client/src/net` and the local
//! soldier's prediction do, in Rust, on `shared` and `sim` directly rather than through WASM.
//!
//! - `session`: the WebTransport session to the server, its datagrams and its reliable stream.
//! - `messages`: every server message, decoded by its tag into `shared::protocol`'s structs.
//! - `frames`: the reliable stream's length-prefixed framing.
//! - `replica`: snapshots rebuilt on the baselines they name.
//! - `clock`: the server's tick as it arrives, the interpolation delay, and the round trip.
//! - `health`: whether the session is dead or out of step, and what to do about it.
//! - `backoff`: delays between reconnects.
//! - `link`: a client kept in a game, connecting again when its session dies or falls out of step.
//! - `predict`: the local soldier, stepped ahead of the server and put right by each snapshot.
//! - `world`: the world's manifest and tiles, read from a directory, into the predicting physics.
//! - `client`: all of it together, as one game session a frame loop drives.

pub mod backoff;
pub mod client;
pub mod clock;
pub mod frames;
pub mod health;
pub mod link;
pub mod messages;
pub mod predict;
pub mod replica;
pub mod session;
pub mod world;

pub use client::{Client, Intent};
pub use link::{Link, Standing};
pub use session::{Endpoint, Server, Session};
