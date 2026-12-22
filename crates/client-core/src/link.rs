//! A client kept in a game: it connects, and when its session dies or falls out of step with the
//! server it says so, waits (`backoff`) and connects again, as the browser's `game.ts` does
//! (NETWORKING.md, "Healing"). A frame loop drives it with `pump` and `tick` and never waits: the
//! connecting happens on the tokio runtime.

use crate::backoff::Backoff;
use crate::client::{Client, Intent, Status};
use crate::health::Trouble;
use crate::session::{Server, Session};
use crate::world::World;
use anyhow::Result;
use shared::consts::{BYE_LEAVING, BYE_REJOINING, WHY_NONE, WHY_SILENT};
use tokio::runtime::Handle;
use tokio::sync::oneshot;

/// Where the link stands, for the player to be told.
#[derive(Clone, Debug, PartialEq)]
pub enum Standing {
    /// Never yet in the game: connecting, or waiting for `welcome`.
    Connecting,
    Playing,
    /// It was in the game and is on its way back, and what went wrong.
    Reconnecting(String),
    /// Connecting again cannot help (other rules, another world, or rejoining that did not put it
    /// right), and why.
    Stopped(String),
}

/// What the link is doing about its session.
enum Attempt {
    /// Waiting to connect, until this time, seconds.
    Waiting(f64),
    /// Connecting, on the runtime.
    Dialling(oneshot::Receiver<Result<Session>>),
    /// A session is open.
    Up,
    Stopped,
}

pub struct Link {
    pub client: Client,
    server: Server,
    /// The player's profile, as the URL's query (`name=…&color=…`).
    query: String,
    runtime: Handle,
    backoff: Backoff,
    attempt: Attempt,
    standing: Standing,
    /// Sessions welcomed so far.
    pub sessions: u32,
    /// Why the last session, or the last attempt at one, came to nothing, if any has: what a player
    /// still connecting is told, since `Standing::Connecting` carries no reason.
    pub failure: Option<String>,
}

impl Link {
    /// A link that connects at its first `pump`. `runtime` carries the sessions.
    pub fn new(world: World, server: Server, query: &str, runtime: Handle, now: f64) -> Self {
        Self {
            client: Client::new(world, now),
            server,
            query: query.to_owned(),
            runtime,
            backoff: Backoff::default(),
            attempt: Attempt::Waiting(now),
            standing: Standing::Connecting,
            sessions: 0,
            failure: None,
        }
    }

    pub fn standing(&self) -> &Standing {
        &self.standing
    }

    /// One tick of the player's intent (`Client::tick`).
    pub fn tick(&mut self, intent: Intent, now: f64) {
        self.client.tick(intent, now);
    }

    /// Takes in what has arrived and looks after the session. Returns where the link stands.
    pub fn pump(&mut self, now: f64) -> &Standing {
        match &mut self.attempt {
            Attempt::Waiting(until) => {
                if now >= *until {
                    let (sender, receiver) = oneshot::channel();
                    let (server, query) = (self.server.clone(), self.query.clone());
                    self.runtime.spawn(async move {
                        let session = match server.endpoint().await {
                            Ok(endpoint) => Session::connect(&endpoint, &query).await,
                            Err(error) => Err(error),
                        };
                        let _ = sender.send(session);
                    });
                    self.attempt = Attempt::Dialling(receiver);
                }
            }
            Attempt::Dialling(receiver) => match receiver.try_recv() {
                Ok(Ok(session)) => {
                    self.client.joined(session, now);
                    self.attempt = Attempt::Up;
                }
                Ok(Err(error)) => self.again(now, format!("could not connect: {error:#}")),
                Err(oneshot::error::TryRecvError::Empty) => {}
                Err(oneshot::error::TryRecvError::Closed) => self.again(now, "the connection attempt was dropped".into()),
            },
            Attempt::Up => match self.client.pump(now).clone() {
                Status::Joining => {}
                Status::Playing => {
                    if self.standing != Standing::Playing {
                        self.standing = Standing::Playing;
                        self.backoff.reset();
                        self.sessions += 1;
                    }
                }
                Status::Lost(reason) => self.again(now, format!("connection lost: {reason}")),
                Status::Trouble(Trouble::Silent(reason)) => {
                    self.leave(BYE_REJOINING, WHY_SILENT);
                    self.again(now, format!("connection lost: {reason}"));
                }
                Status::Trouble(Trouble::Resync(reason, why)) => {
                    self.leave(BYE_REJOINING, why);
                    self.again(now, format!("out of step with the server: {reason}"));
                }
                Status::Trouble(Trouble::GiveUp(reason, _)) => self.stop(format!("the connection keeps falling out of step with the server: {reason}")),
                // The client reseeds its prediction itself and plays on (`Client::pump`).
                Status::Trouble(Trouble::Reseed(..)) => {}
                Status::Outdated(reason) => self.stop(reason),
            },
            Attempt::Stopped => {}
        }
        &self.standing
    }

    /// Joins again as the player `query` describes now (another name, colour or loadout): the server
    /// takes a profile only as a player joins. The session there is, or the attempt at one, is left
    /// as a player who leaves, the world is forgotten as for any new session, and a new one is
    /// dialled at once. A link that had stopped starts again.
    pub fn rejoin(&mut self, query: &str, now: f64) {
        self.query = query.to_owned();
        self.leave(BYE_LEAVING, WHY_NONE);
        self.backoff.reset();
        self.standing = Standing::Connecting;
        self.failure = None;
        self.attempt = Attempt::Waiting(now);
    }

    /// Joins with `query` from the next session on, leaving the one there is alone: the side a battle put
    /// the player on, which they keep when its world is put back.
    pub fn join_next(&mut self, query: String) {
        self.query = query;
    }

    /// The player's profile the link joins with, as the URL's query.
    pub fn query(&self) -> &str {
        &self.query
    }

    /// Leaves the game for good, saying so to the server.
    pub fn quit(&mut self) {
        self.stop("left".into());
    }

    /// Says `bye` on the session and closes it, on the runtime, which gives the byes a moment to go out.
    fn leave(&mut self, reason: u8, why: u8) {
        if let Some(session) = self.client.disconnected() {
            self.runtime.spawn(session.leave(reason, why));
        }
    }

    /// The session is gone or was never had: connects again after the backoff's next wait.
    fn again(&mut self, now: f64, reason: String) {
        tracing::warn!(%reason, "the session is gone: connecting again");
        if let Some(mut session) = self.client.disconnected() {
            session.close();
        }
        if self.standing != Standing::Connecting {
            self.standing = Standing::Reconnecting(reason.clone());
        }
        self.failure = Some(reason);
        self.attempt = Attempt::Waiting(now + self.backoff.next_delay().as_secs_f64());
    }

    fn stop(&mut self, reason: String) {
        tracing::warn!(%reason, "the link has stopped");
        self.leave(BYE_LEAVING, WHY_NONE);
        self.standing = Standing::Stopped(reason);
        self.attempt = Attempt::Stopped;
    }
}
