//! Synthetic players for the game server, and what a run of them finds (SERVER-PERFORMANCE.md#the-load-test).
//!
//! Each player is a real WebTransport session (`client_core::Session`) that rebuilds its snapshots
//! and sends a tick of input sixty times a second, as a client does, and goes by what the snapshots
//! show: it keeps no world and predicts nothing, so fifty of them cost little beside the server they
//! are there to load.

pub mod player;
pub mod report;
pub mod roles;
pub mod server;

pub use client_core::Server;
pub use player::{Player, Tally};
pub use report::Report;
pub use roles::Role;
pub use server::{LocalServer, ServerLog};

use std::time::{Duration, Instant};

/// How many players of each role a run has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mix {
    pub riflemen: usize,
    pub grenadiers: usize,
    pub rocketeers: usize,
    pub drivers: usize,
}

impl Mix {
    /// `players` shared out as a fight with traffic in it: two in five with rifles, a third
    /// driving, and the rest with grenades and rockets.
    pub fn of(players: usize) -> Self {
        let drivers = players * 8 / 25;
        let grenadiers = players * 4 / 25;
        let rocketeers = players * 3 / 25;
        Self { riflemen: players - drivers - grenadiers - rocketeers, grenadiers, rocketeers, drivers }
    }

    pub fn players(&self) -> usize {
        self.riflemen + self.grenadiers + self.rocketeers + self.drivers
    }

    /// Each player's role, the roles dealt out in turn so that any few of the players are a mix.
    pub fn roles(&self) -> Vec<Role> {
        let mut left = [(Role::Driver, self.drivers), (Role::Rifleman, self.riflemen), (Role::Rocketeer, self.rocketeers), (Role::Grenadier, self.grenadiers)];
        let mut roles = Vec::with_capacity(self.players());
        while roles.len() < self.players() {
            for (role, count) in &mut left {
                if *count > 0 {
                    *count -= 1;
                    roles.push(*role);
                }
            }
        }
        roles
    }
}

/// A run: who plays, where, and for how long.
#[derive(Clone, Debug)]
pub struct Plan {
    pub server: Server,
    pub mix: Mix,
    /// How long they play once the last has been asked in, seconds.
    pub seconds: f64,
    /// Over how long they are asked in, one after another, seconds.
    pub ramp: f64,
    /// The middle of where they start, metres x and z. With none the server puts each at one of
    /// the world's spawn points, and each keeps to where it landed.
    pub at: Option<[f32; 2]>,
    /// How far from the middle they start and stay, metres. Within the 300 m a client is told of,
    /// everyone sees everyone: the most a snapshot can be asked to carry.
    pub spread: f32,
    /// The seed of every player's chance.
    pub seed: u64,
}

/// Plays `plan` out and gives what each player saw, in the players' order. Must be called within a
/// tokio runtime of more than one thread.
pub async fn play(plan: &Plan) -> Vec<Tally> {
    let roles = plan.mix.roles();
    let count = roles.len().max(1);
    let began = Instant::now();
    let until = began + Duration::from_secs_f64(plan.ramp + plan.seconds);
    let mut chance = roles::Chance::new(plan.seed);
    let mut playing = Vec::with_capacity(roles.len());
    for (index, role) in roles.into_iter().enumerate() {
        // Each starts somewhere in the circle, evenly over its area.
        let home = plan.at.map(|[x, z]| {
            let (far, angle) = (plan.spread * chance.unit().sqrt(), chance.between(0.0, std::f32::consts::TAU));
            [x + far * angle.cos(), z + far * angle.sin()]
        });
        let player = Player::new(index + 1, role, plan.server.clone(), home, plan.spread, plan.seed ^ (index as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let starts = began + Duration::from_secs_f64(plan.ramp * index as f64 / count as f64);
        playing.push(tokio::spawn(async move {
            tokio::time::sleep_until(starts.into()).await;
            player.play(until).await
        }));
    }
    let mut tallies = Vec::with_capacity(playing.len());
    for player in playing {
        tallies.push(player.await.unwrap_or_default());
    }
    tallies
}

/// Plays `plan` out against a server already running, and reports.
pub async fn run(plan: &Plan) -> Report {
    Report::of(&play(plan).await, plan.seconds, plan.seed, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fifty_players_are_a_fight_with_traffic_in_it() {
        let mix = Mix::of(50);
        assert_eq!(mix, Mix { riflemen: 20, grenadiers: 8, rocketeers: 6, drivers: 16 });
        assert_eq!(Mix::of(1).players(), 1);
    }

    #[test]
    fn the_first_few_players_of_a_run_are_one_of_each_role() {
        let roles = Mix::of(50).roles();
        assert_eq!(roles.len(), 50);
        assert_eq!(roles[..4], [Role::Driver, Role::Rifleman, Role::Rocketeer, Role::Grenadier]);
        assert_eq!(roles.iter().filter(|role| **role == Role::Driver).count(), 16);
    }
}
