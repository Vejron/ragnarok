//! The browser's handle on `client-core`: the parts of the client that draw nothing, written once in
//! Rust for both the browser and the Quest (PARITY.md). Each is a thin wrapper in the browser's own
//! units (milliseconds, plain numbers); the TS that it replaced is gone.

use std::time::Duration;
use wasm_bindgen::prelude::*;

/// Delays between reconnect attempts (`client_core::backoff`): doubling from the first up to a cap,
/// each spread by up to a quarter either way so that clients dropped together do not come back together.
#[wasm_bindgen]
pub struct Backoff(client_core::backoff::Backoff);

#[wasm_bindgen]
impl Backoff {
    /// From `base_ms` doubling up to `max_ms`, milliseconds. `seed` spreads this client's delays from
    /// everyone else's: any number, a random one in play.
    #[wasm_bindgen(constructor)]
    pub fn new(base_ms: f64, max_ms: f64, seed: f64) -> Self {
        let ms = |ms: f64| Duration::from_secs_f64(ms.max(0.0) / 1000.0);
        Self(client_core::backoff::Backoff::new(ms(base_ms), ms(max_ms), seed.to_bits()))
    }

    /// The wait before the next attempt, whole milliseconds.
    #[wasm_bindgen(js_name = next)]
    pub fn next_delay(&mut self) -> f64 {
        self.0.next_delay().as_millis() as f64
    }

    /// Starts over from the first delay, after a connection has worked.
    pub fn reset(&mut self) {
        self.0.reset();
    }
}

/// The server's tick as it arrives, and how far behind it to draw everyone else
/// (`client_core::clock::ServerClock`), on the page's clock in milliseconds (`performance.now()`).
#[wasm_bindgen]
#[derive(Default)]
pub struct ServerClock(client_core::clock::ServerClock);

#[wasm_bindgen]
impl ServerClock {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self::default()
    }

    /// A snapshot of `server_tick` arrived at `local_ms`.
    pub fn observe(&mut self, server_tick: u32, local_ms: f64) {
        self.0.observe(server_tick, local_ms / 1000.0);
    }

    /// Whether a snapshot has set the clock since it was made or `reset`.
    #[wasm_bindgen(getter)]
    pub fn synced(&self) -> bool {
        self.0.synced()
    }

    /// The estimated newest server tick at `local_ms`.
    #[wasm_bindgen(js_name = tickAt)]
    pub fn tick_at(&self, local_ms: f64) -> f64 {
        self.0.tick_at(local_ms / 1000.0)
    }

    /// How far behind `tickAt` to draw everyone else, ticks.
    #[wasm_bindgen(getter, js_name = interpDelay)]
    pub fn interp_delay(&self) -> f64 {
        self.0.interp_delay()
    }

    /// The smoothed spread of the snapshots' arrivals, ticks.
    #[wasm_bindgen(getter)]
    pub fn jitter(&self) -> f64 {
        self.0.jitter
    }

    pub fn reset(&mut self) {
        self.0.reset();
    }
}

/// The round trip from pings and their pongs, smoothed for display (`client_core::clock::RttEstimator`),
/// in milliseconds on the page's clock.
#[wasm_bindgen]
#[derive(Default)]
pub struct RttEstimator(client_core::clock::RttEstimator);

#[wasm_bindgen]
impl RttEstimator {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self::default()
    }

    /// The nonce of a ping sent at `local_ms`.
    #[wasm_bindgen(js_name = next)]
    pub fn next_nonce(&mut self, local_ms: f64) -> u32 {
        self.0.next(local_ms / 1000.0)
    }

    /// The pong of ping `nonce` arrived at `local_ms`. A nonce not sent, or answered already, is ignored.
    pub fn pong(&mut self, nonce: u32, local_ms: f64) {
        self.0.pong(nonce, local_ms / 1000.0);
    }

    /// The smoothed round trip, milliseconds; none before the first pong.
    #[wasm_bindgen(getter)]
    pub fn rtt(&self) -> Option<f64> {
        self.0.rtt.map(|seconds| seconds * 1000.0)
    }
}

/// Whether the session is dead or out of step with the server (`client_core::health`), on the page's
/// clock in milliseconds. `client/src/net/health.ts` hands its answers on as plain objects.
#[wasm_bindgen]
#[derive(Default)]
pub struct ConnectionHealth(client_core::health::ConnectionHealth);

/// Something wrong with the session (`client_core::health::Trouble`): its `kind` (`silent`,
/// `reseed`, `resync` or `give-up`), what is wrong in words, and why, `WHY_*`.
#[wasm_bindgen(getter_with_clone)]
pub struct HealthTrouble {
    pub kind: String,
    pub reason: String,
    pub why: u8,
}

/// What the window's corrections came to: how many, how many were big and how many snaps, and the
/// largest, metres.
#[wasm_bindgen]
pub struct HealthSummary {
    pub corrections: u32,
    pub big: u32,
    pub snaps: u32,
    pub largest: f32,
}

#[wasm_bindgen]
impl ConnectionHealth {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self::default()
    }

    /// The session opened at `ms`.
    pub fn connected(&mut self, ms: f64) {
        self.0.connected(ms / 1000.0);
    }

    /// The session closed.
    pub fn disconnected(&mut self) {
        self.0.disconnected();
    }

    pub fn welcomed(&mut self, ms: f64) {
        self.0.welcomed(ms / 1000.0);
    }

    /// Any message from the server, at `ms`.
    pub fn heard(&mut self, ms: f64) {
        self.0.heard(ms / 1000.0);
    }

    /// Input frame `seq` went out at `ms`.
    pub fn sent(&mut self, seq: u32, ms: f64) {
        self.0.sent(seq, ms / 1000.0);
    }

    /// A snapshot arrived at `ms`; `rebuilt` when its baseline was held, acknowledging inputs up to `ack`.
    pub fn snapshot(&mut self, ms: f64, rebuilt: bool, ack: u32) {
        self.0.snapshot(ms / 1000.0, rebuilt, ack);
    }

    /// The predicted soldier, or the vehicle they drive, was put right by `metres` at `ms` while
    /// going at `speed`, m/s.
    pub fn corrected(&mut self, metres: f32, ms: f64, speed: f32) {
        self.0.corrected(metres, ms / 1000.0, speed);
    }

    /// What, if anything, should be done about the session at `ms`.
    pub fn check(&mut self, ms: f64) -> Option<HealthTrouble> {
        use client_core::health::Trouble;
        let trouble = self.0.check(ms / 1000.0)?;
        let kind = match trouble {
            Trouble::Silent(_) => "silent",
            Trouble::Reseed(..) => "reseed",
            Trouble::Resync(..) => "resync",
            Trouble::GiveUp(..) => "give-up",
        };
        Some(HealthTrouble { kind: kind.into(), reason: trouble.reason().into(), why: trouble.why() })
    }

    /// What the window's corrections came to at `ms`.
    pub fn summary(&self, ms: f64) -> HealthSummary {
        let summary = self.0.summary(ms / 1000.0);
        let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        HealthSummary { corrections: count(summary.corrections), big: count(summary.big), snaps: count(summary.snaps), largest: summary.largest }
    }

    /// What the last check made of it, for the HUD: `offline`, `joining`, `ok`, or what is wrong.
    #[wasm_bindgen(getter)]
    pub fn state(&self) -> String {
        self.0.state.into()
    }
}

/// The size past which a correction of something moving at `speed`, m/s, is big, and past which it
/// is a snap, metres: `[big, snap]`.
#[wasm_bindgen(js_name = correctionLimits)]
pub fn correction_limits(speed: f32) -> Vec<f32> {
    let (big, snap) = client_core::health::correction_limits(speed);
    vec![big, snap]
}

/// What the player sees of the hits they deal and take (`client_core::feedback::Feedback`): a
/// marker at the crosshair, a flash at the edges of the view, arcs towards where harm came from. On
/// the page's clock in milliseconds; `client/src/feedback.ts` unpacks `view`.
#[wasm_bindgen]
#[derive(Default)]
pub struct HitFeedback(client_core::feedback::Feedback);

#[wasm_bindgen]
impl HitFeedback {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self::default()
    }

    /// A hit of `role` and `kind` (`HIT_*`) for `amount` of health at `ms`, from `bearing`, the yaw
    /// towards where it came from, radians, or NaN when it came from nowhere in particular.
    pub fn receive(&mut self, role: u8, kind: u8, amount: u8, bearing: f32, ms: f64) {
        self.0.take(role, kind, amount, (!bearing.is_nan()).then_some(bearing), ms / 1000.0);
    }

    /// Forgets the hits, as on respawning or disconnecting.
    pub fn clear(&mut self) {
        self.0.clear();
    }

    /// What to draw at `ms`, the camera looking along `yaw` (0 faces -Z, + turns left), radians:
    /// the marker's progress (-1 for none), whether it is a kill's (1 or 0), its amount, the flash,
    /// then each arc's angle and alpha.
    pub fn view(&mut self, ms: f64, yaw: f32) -> Vec<f32> {
        let view = self.0.view(ms / 1000.0, yaw);
        let marker = view.marker.map_or([-1.0, 0.0, 0.0], |marker| [marker.progress, f32::from(u8::from(marker.kill)), marker.amount as f32]);
        let mut out = Vec::with_capacity(4 + view.arcs.len() * 2);
        out.extend(marker);
        out.push(view.vignette);
        out.extend(view.arcs.iter().flat_map(|arc| [arc.angle, arc.alpha]));
        out
    }
}

/// How long a hit marker, a kill's marker, the flash and an arc are shown, milliseconds.
#[wasm_bindgen(js_name = hitTimes)]
pub fn hit_times() -> Vec<f64> {
    use client_core::feedback::{ARC, KILL_MARKER, MARKER, VIGNETTE};
    [MARKER, KILL_MARKER, VIGNETTE, ARC].map(|seconds| seconds * 1000.0).to_vec()
}
