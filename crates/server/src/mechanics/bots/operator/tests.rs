use super::*;
use crate::game::{Command, Game};
use crate::mechanics::{park, seat};
use shared::world::{WORLD_VERSION, WorldFile};

/// Where the operator stands, and 200 m from there whoever it may fly at.
const STAND: [f32; 2] = [0.0, 100.0];
const MARK: [f32; 2] = [0.0, -100.0];

/// A battle on flat ground 600 m across with a drone operator of blue's, and a friend with empty hands `off` metres from the mark, who sees it.
struct Field {
    game: Game,
    operator: u32,
    friend: u32,
    /// Those who stay where they are put.
    pinned: Vec<(u32, [f32; 2])>,
}

fn field(off: f32) -> Field {
    let map = WorldFile { version: WORLD_VERSION, half_extent: 30_000, spawns: vec![[-25_000, -25_000]], ..Default::default() };
    let mut game = Game::new(map, 0).unwrap();
    let place = |name: &str, x: f32| crate::battle::Place { name: name.into(), at: [x, 250.0], radius: 20.0 };
    game.world.battle = Some(crate::battle::Battle::new([place("a", -200.0), place("b", 200.0)], vec![place("c", 0.0)], 60.0));
    let operator = game.add_bot(STAND, TEAM_BLUE, vec![STAND]).unwrap();
    game.world.entities.of_mut::<Player>(operator).hands.hotbar = crate::game::starting_hotbar();
    {
        let mut bot = game.world.entities.of_mut::<Bot>(operator);
        (bot.march, bot.aim.skill, bot.operator) = (true, 0.45, Some(Operator { stand: Some(STAND), ..Default::default() }));
    }
    let mut field = Field { game, operator, friend: 0, pinned: Vec::new() };
    field.friend = field.unarmed(TEAM_BLUE, [MARK[0] + off, MARK[1]]);
    field.game.world.entities.of_mut::<Bot>(field.friend).yaw = heading([off, 0.0, 0.0], [0.0; 3]);
    field
}

impl Field {
    fn unarmed(&mut self, team: u8, at: [f32; 2]) -> u32 {
        let id = self.game.add_bot(at, team, vec![at]).unwrap();
        self.game.world.entities.of_mut::<Player>(id).hands.hotbar = Default::default();
        self.pinned.push((id, at));
        id
    }

    /// Runs `seconds`, or until `done`; at what tick each drone went up.
    fn run(&mut self, seconds: u32, done: impl Fn(&World) -> bool) -> Vec<u32> {
        let mut sent = Vec::new();
        let mut flies = false;
        for _ in 0..seconds * TICK_RATE {
            for &(id, [x, z]) in &self.pinned {
                self.game.world.entities.of_mut::<Player>(id).character.position = [x, sim::STANDING_Y, z];
            }
            self.game.step();
            let player = self.game.world.entities.of::<Player>(self.operator);
            assert!(distance_2d(player.character.position, [STAND[0], 0.0, STAND[1]]) < AT_STAND, "it stays where it is");
            let now = player.seat.is_some();
            if now && !flies {
                sent.push(self.game.world.tick);
            }
            flies = now;
            if done(&self.game.world) {
                break;
            }
        }
        sent
    }
}

#[test]
fn an_operator_far_behind_hits_someone_on_foot_whom_only_a_friend_sees() {
    let mut field = field(30.0);
    let enemy = field.unarmed(TEAM_RED, MARK);
    // A close hit takes more than half of a soldier's health, and they are not to have it back first.
    let hurt = |world: &World| world.entities.get::<crate::entities::Health>(enemy).is_some_and(|health| health.hp < health.max / 2);
    let sent = field.run(150, hurt);
    assert!(hurt(&field.game.world), "{} drones and none came near them", sent.len());
}

#[test]
fn an_operator_leaves_a_tank_alone_and_whoever_a_friend_stands_beside() {
    let mut by_a_tank = field(30.0);
    let tank = park(&mut by_a_tank.game.world, KIND_TANK, MARK, 0.0).unwrap();
    let driver = by_a_tank.game.add_bot(MARK, TEAM_RED, vec![MARK]).unwrap();
    assert!(seat(&mut by_a_tank.game.world, driver, tank, DRIVER));
    let mut by_a_friend = field(6.0);
    by_a_friend.unarmed(TEAM_RED, MARK);
    for mut field in [by_a_tank, by_a_friend] {
        assert!(field.run(20, |_| false).is_empty());
        assert!(field.game.world.entities.of::<Bot>(field.friend).sight.sees, "it was told of them");
    }
}

#[test]
fn a_person_lives_through_a_drone_and_has_a_minute_until_the_next() {
    let mut field = field(30.0);
    let (outbox, inbox) = tokio::sync::mpsc::channel(1 << 16);
    std::mem::forget(inbox);
    let (reply, mut response) = tokio::sync::oneshot::channel();
    field.game.handle(Command::Join { outbox, reply, profile: crate::profile::Profile::from_query([("side", "red")]) });
    let person = response.try_recv().unwrap().unwrap();
    field.game.world.entities.of_mut::<Player>(person).team = TEAM_RED;
    field.pinned.push((person, MARK));
    let sent = field.run(75, |_| false);
    assert!(field.game.world.entities.alive(person) && !field.game.world.entities.has::<crate::mechanics::Ghost>(person), "it took their life");
    assert!(sent.len() >= 2 && sent[1] - sent[0] >= LEFT_ALONE * TICK_RATE, "{sent:?}");
}
