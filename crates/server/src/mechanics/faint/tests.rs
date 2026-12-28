use super::*;
use crate::game::{Command, Died, Game};
use bevy_ecs::message::MessageCursor;
use shared::world::{WORLD_VERSION, WorldFile};
use tokio::sync::{mpsc, oneshot};

/// A person of blue's on a flat 400 m square, and a bot of red's 20 m from them.
fn pair() -> (Game, u32, u32) {
    let map = WorldFile { version: WORLD_VERSION, half_extent: 20_000, spawns: vec![[0, 0]], ..Default::default() };
    let mut game = Game::new(map, 0).unwrap();
    let (outbox, inbox) = mpsc::channel(1 << 16);
    std::mem::forget(inbox);
    let (reply, mut response) = oneshot::channel();
    game.handle(Command::Join { outbox, reply, profile: Default::default() });
    let person = response.try_recv().unwrap().unwrap();
    {
        let mut player = game.world.entities.of_mut::<Player>(person);
        player.team = TEAM_BLUE;
        player.character.position = [0.0, sim::STANDING_Y, 0.0];
    }
    let bot = game.add_bot([20.0, 0.0], TEAM_RED, vec![[20.0, 0.0]]).unwrap();
    game.step();
    (game, person, bot)
}

/// Shoots `bot` down to `hp` over and over until it passes out, which it does sooner or later.
fn passes_out(game: &mut Game, person: u32, bot: u32, bleeds: bool) {
    for _ in 0..200 {
        game.world.entities.of_mut::<Health>(bot).hp = 22;
        damage_entity(&mut game.world, bot, Harm::new(12, Some(person), WEAPON_K98).through(PART_TORSO));
        match game.world.entities.get::<Unconscious>(bot).copied() {
            Some(out) if out.bleeds == bleeds => return,
            Some(_) => wake(&mut game.world, bot),
            None => {}
        }
    }
    panic!("never knocked out");
}

/// Runs until `done`, `seconds` at the most, and whether it came to that.
fn until(game: &mut Game, seconds: u32, done: impl Fn(&Game) -> bool) -> bool {
    (0..seconds * TICK_RATE).any(|_| {
        game.step();
        done(game)
    })
}

#[test]
fn the_worse_a_bot_is_hurt_the_likelier_it_passes_out_and_never_while_it_has_much_left() {
    assert_eq!(chance(BELOW, PART_HEAD), 0.0);
    assert!(chance(10, PART_TORSO) > chance(30, PART_TORSO));
    assert!(chance(10, PART_LUNGS) > chance(10, PART_TORSO) && chance(1, PART_BRAIN) < 1.0);
}

#[test]
fn a_bot_that_passes_out_lies_still_is_left_alone_and_bleeds_to_death_to_its_shooters_credit() {
    let (mut game, person, bot) = pair();
    passes_out(&mut game, person, bot, true);
    assert!(until(&mut game, 3, |game| game.world.entities.of::<Player>(bot).character.grounded));
    let lay = game.world.entities.of::<Player>(bot).character.position;
    let shown = game.replicated().into_iter().find(|(id, _)| *id == bot).unwrap().1;
    assert_eq!(shown.flags.map(|flags| flags.stance), Some(STANCE_DOWN));
    assert!(crate::mechanics::bots::left_alone(&game.world, bot, game.world.entities.of::<Player>(bot)));
    for _ in 0..15 * TICK_RATE {
        game.step();
        assert!(game.world.entities.of::<Player>(bot).character.lying());
    }
    assert!(game.world.entities.alive(bot), "it takes a while");
    assert!(until(&mut game, 30, |game| !game.world.entities.alive(bot)));
    let died = MessageCursor::default().read(game.world.events::<Died>()).find(|died| died.victim == bot).copied().unwrap();
    assert_eq!((died.killer, died.weapon, died.style), (Some(person), WEAPON_K98, DEATH_BLED));
    assert_eq!(game.world.entities.of::<Player>(person).score.kills, 1);
    let at = game.world.entities.of::<Player>(bot).character.position;
    assert!((at[0] - lay[0]).hypot(at[2] - lay[2]) < 0.5, "{lay:?} {at:?}");
}

#[test]
fn the_body_of_one_who_bled_to_death_is_not_thrown() {
    let (mut game, person, bot) = pair();
    passes_out(&mut game, person, bot, true);
    let out = *game.world.entities.of::<Unconscious>(bot);
    bleed_out(&mut game.world, bot, out);
    let kills = crate::game::feedback::kills(&game.world);
    assert_eq!(kills.iter().find(|kill| kill.victim == bot).map(|kill| (kill.style, kill.power)), Some((DEATH_BLED, 0)));
}

#[test]
fn some_come_round_and_get_up_shaken() {
    let (mut game, person, bot) = pair();
    passes_out(&mut game, person, bot, false);
    assert!(until(&mut game, 21, |game| !unconscious(&game.world, bot)), "awake");
    assert!(game.world.entities.of::<Bot>(bot).nerve <= WOKEN_NERVE);
    assert!(until(&mut game, 3, |game| game.world.entities.of::<Player>(bot).character.down == 0), "and on its feet");
    assert!(game.world.entities.alive(bot));
}

#[test]
fn an_unconscious_bot_can_be_finished_off_and_a_person_never_passes_out() {
    let (mut game, person, bot) = pair();
    passes_out(&mut game, person, bot, true);
    assert!(damage_entity(&mut game.world, bot, Harm::new(12, Some(person), WEAPON_K98).through(PART_TORSO)));
    game.step();
    assert!(!unconscious(&game.world, bot));
    for _ in 0..100 {
        game.world.entities.of_mut::<Health>(person).hp = 13;
        damage_entity(&mut game.world, person, Harm::new(12, None, WEAPON_K98).through(PART_TORSO));
    }
    assert!(!unconscious(&game.world, person));
}
