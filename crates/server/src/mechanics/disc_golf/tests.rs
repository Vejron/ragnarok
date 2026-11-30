use super::*;
use crate::game::{Command, Game, Outgoing};
use crate::mechanics::projectiles;
use shared::golf::{charge, line_frames};
use shared::items::{ITEM_DISC_DRIVER, ITEM_DISC_PUTTER};
use shared::protocol::{InputFrame, ItemSlot, NOTICE_SAY, Notice, PROJECTILE_DISC_PUTTER, S_NOTICE, decode, peek_tag};
use shared::world::{DiscHole, ObjId, TREE_BASKET, TREE_PINE, Tree, WORLD_VERSION, WorldFile};
use tokio::sync::{mpsc, oneshot};

/// Hole 1 is played from the tee at the origin, par 3.
const TEE: [f32; 2] = [0.0, 0.0];
/// A basket 30 m straight up -Z from the tee, and one far off any throw's line.
const NEAR: [f32; 2] = [0.0, -30.0];
const ASIDE: [f32; 2] = [60.0, -30.0];

/// A flat 400 m square with one hole on it, into a basket at `basket`, and a tall pine at each of `pines`.
fn game(basket: [f32; 2], pines: &[[f32; 2]]) -> Game {
    let cm = |[x, z]: [f32; 2]| [(x * 100.0) as i32, (z * 100.0) as i32];
    let mut trees = vec![Tree { x: cm(basket)[0], z: cm(basket)[1], base: 0, height: (BASKET_HEIGHT * 100.0) as i32, crown: 0, kind: TREE_BASKET, solid: true }];
    trees.extend(pines.iter().map(|&at| Tree { x: cm(at)[0], z: cm(at)[1], base: 0, height: 3000, crown: 300, kind: TREE_PINE, solid: true }));
    let map = WorldFile {
        version: WORLD_VERSION,
        half_extent: 20_000,
        spawns: vec![[5_000, 5_000]],
        disc_golf: vec![DiscHole { number: 1, par: 3, tees: vec![cm(TEE)], baskets: vec![cm(basket)] }],
        tree_ids: (0..trees.len() as u32).map(|index| ObjId { col: 0, row: 0, index }).collect(),
        trees,
        ..Default::default()
    };
    let mut game = Game::new(map, 0).unwrap();
    game.world.rng = crate::rng::Rng::from_seed(5);
    game
}

fn join(game: &mut Game) -> (u32, mpsc::Receiver<Outgoing>) {
    let (outbox, inbox) = mpsc::channel(4096);
    let (reply, mut response) = oneshot::channel();
    game.handle(Command::Join { outbox, reply, profile: Default::default() });
    (response.try_recv().unwrap().unwrap(), inbox)
}

/// Puts player `id` standing at `[x, z]` with `item` in their first slot.
fn thrower(game: &mut Game, id: u32, [x, z]: [f32; 2], item: u8) {
    let mut player = game.world.entities.of_mut::<Player>(id);
    player.character.position = [x, sim::STANDING_Y, z];
    player.character.vy = 0.0;
    player.hands.hotbar[0] = ItemSlot { item, count: 1, ammo: 0 };
}

/// Steps `ticks` with player `id` facing -Z and `buttons` held.
fn hold(game: &mut Game, id: u32, seq: &mut u32, buttons: u32, ticks: u32) {
    for _ in 0..ticks {
        *seq += 1;
        game.handle(Command::Input(id, 0, vec![InputFrame { seq: *seq, buttons, slot: 0, ..Default::default() }]));
        game.step();
    }
}

/// Throws on the meter: fire held `held` frames after the press, let go, and pressed again `error`
/// frames off the line, and then a few frames for the input to reach the server.
fn swing(game: &mut Game, id: u32, seq: &mut u32, held: u32, error: i32) {
    hold(game, id, seq, BUTTON_FIRE, held + 1);
    hold(game, id, seq, 0, (line_frames(charge(held)) as i32 + error) as u32);
    hold(game, id, seq, BUTTON_FIRE, 1);
    hold(game, id, seq, 0, 3);
}

/// The one disc in the world: its id, where it is and how fast it goes.
fn the_disc(game: &Game) -> (u32, [f32; 3], [f32; 3]) {
    let discs = discs(&game.world);
    assert_eq!(discs.len(), 1, "one disc");
    let id = discs[0];
    (id, game.world.entities.get::<Transform>(id).unwrap().position, game.world.entities.get::<Velocity>(id).unwrap().0)
}

/// A full drive from the tee, `error` frames off the line, left to come to rest: where it lies.
fn drive(pines: &[[f32; 2]], error: i32) -> (Game, u32, [f32; 3]) {
    let mut game = game(ASIDE, pines);
    let (id, _inbox) = join(&mut game);
    thrower(&mut game, id, TEE, ITEM_DISC_DRIVER);
    let mut seq = 0;
    swing(&mut game, id, &mut seq, GOLF_CHARGE_TICKS, error);
    hold(&mut game, id, &mut seq, 0, 14 * TICK_RATE);
    let (_, at, v) = the_disc(&game);
    assert_eq!(v, [0.0; 3], "at rest");
    (game, id, at)
}

fn notices(inbox: &mut mpsc::Receiver<Outgoing>) -> Vec<String> {
    std::iter::from_fn(|| inbox.try_recv().ok())
        .filter_map(|out| match out {
            Outgoing::Reliable(bytes) if peek_tag(&bytes) == Some(S_NOTICE) => decode::<Notice>(&bytes).filter(|notice| notice.kind == NOTICE_SAY).map(|notice| notice.text),
            _ => None,
        })
        .collect()
}

/// A putter lying at `at`, thrown `throws` times by `owner` on hole 1 so far.
fn lying(game: &mut Game, owner: u32, at: [f32; 3], throws: u8) -> u32 {
    let disc = game.world.launch(Flying::new(PROJECTILE_DISC_PUTTER, owner, at, [0.0; 3], DISC_TTL_TICKS));
    game.world.entities.insert(disc, Card { hole: Some(1), throws, last: at, spat: false, struck: false });
    disc
}

#[test]
fn a_throw_from_a_tee_flies_up_the_hole_and_starts_its_card() {
    let mut game = game(ASIDE, &[]);
    let (id, _inbox) = join(&mut game);
    thrower(&mut game, id, [1.0, 0.5], ITEM_DISC_DRIVER);
    let mut seq = 0;
    hold(&mut game, id, &mut seq, BUTTON_FIRE, GOLF_CHARGE_TICKS + 1);
    hold(&mut game, id, &mut seq, 0, line_frames(1.0) - 1);
    assert!(discs(&game.world).is_empty(), "charging and letting go do not throw it");
    // Pressed again on the line: it is thrown flat, at the power let go at.
    hold(&mut game, id, &mut seq, BUTTON_FIRE, 1);
    hold(&mut game, id, &mut seq, 0, 3);
    let (disc, at, v) = the_disc(&game);
    let speed = vec3::length(v);
    assert!((speed - DISC_DRIVER_SPEED).abs() < 2.0, "a full throw: {speed} m/s");
    assert!(v[2] < -0.9 * speed && v[0].abs() < 0.5, "up the hole: {v:?}");
    assert!(at[1] > 0.8, "out of the hand, not off the ground: {at:?}");
    let card = *game.world.entities.get::<Card>(disc).unwrap();
    assert_eq!((card.hole, card.throws), (Some(1), 1));
    assert_eq!(game.world.entities.get::<Projectile>(disc).unwrap().owner, id);
    hold(&mut game, id, &mut seq, 0, 14 * TICK_RATE);
    let (_, at, v) = the_disc(&game);
    assert_eq!(v, [0.0; 3], "at rest");
    assert!((-110.0..-75.0).contains(&at[2]), "it flew {} m", -at[2]);
    assert!(at[1] < 0.1, "lying on the ground: {at:?}");
}

#[test]
fn the_next_throw_is_made_from_where_the_disc_lies_and_counts_on_its_card() {
    let (mut game, id, lie) = drive(&[], 0);
    // Walked up to it, and the putter taken out.
    thrower(&mut game, id, [lie[0] + 0.8, lie[2] + 0.5], ITEM_DISC_PUTTER);
    let mut seq = 1000;
    swing(&mut game, id, &mut seq, GOLF_CHARGE_TICKS / 2, 0);
    let (disc, at, _) = the_disc(&game);
    let card = *game.world.entities.get::<Card>(disc).unwrap();
    assert_eq!((card.hole, card.throws), (Some(1), 2), "the second throw of hole 1");
    assert_eq!(game.world.entities.get::<Projectile>(disc).unwrap().kind, PROJECTILE_DISC_PUTTER, "the disc now thrown");
    assert!(at[2] < lie[2] && at[1] > 0.5, "out of the hand at the lie, on up the hole: {at:?} from {lie:?}");
}

#[test]
fn a_throw_away_from_the_lie_is_a_new_disc_and_the_old_one_is_taken_away() {
    let (mut game, id, lie) = drive(&[], 0);
    // Twenty metres from the disc, and nowhere near a tee.
    thrower(&mut game, id, [lie[0] + 20.0, lie[2]], ITEM_DISC_DRIVER);
    let mut seq = 1000;
    swing(&mut game, id, &mut seq, GOLF_CHARGE_TICKS / 2, 0);
    let (disc, at, _) = the_disc(&game);
    let card = *game.world.entities.get::<Card>(disc).unwrap();
    assert_eq!((card.hole, card.throws), (None, 1), "a throw of no hole");
    assert!((at[0] - lie[0]).abs() > 15.0, "the old disc is gone: {at:?}");
}

#[test]
fn a_putt_into_the_chains_is_caught_and_everyone_hears_the_score() {
    let mut game = game(NEAR, &[]);
    let (id, mut inbox) = join(&mut game);
    // Two throws so far; the disc lies 5 m short of the basket.
    let lie = [NEAR[0], DISC_CONTACT, NEAR[1] + 5.0];
    lying(&mut game, id, lie, 2);
    thrower(&mut game, id, [lie[0], lie[2] + 0.5], ITEM_DISC_PUTTER);
    let mut seq = 0;
    swing(&mut game, id, &mut seq, GOLF_CHARGE_TICKS * 7 / 10, 0);
    hold(&mut game, id, &mut seq, 0, 2 * TICK_RATE);
    let (disc, at, v) = the_disc(&game);
    assert!(game.world.entities.get::<Card>(disc).is_none(), "its round is over: {at:?}");
    assert_eq!(v, [0.0; 3]);
    assert!((at[0] - NEAR[0]).hypot(at[2] - NEAR[1]) < BASKET_RADIUS && (at[1] - BASKET_TRAY).abs() < 0.1, "lying in the tray: {at:?}");
    let said = notices(&mut inbox);
    assert!(said.iter().any(|text| text.contains("holed out on 1 in 3 throws (par 3): par")), "{said:?}");
    // It is taken out of the basket after a while.
    hold(&mut game, id, &mut seq, 0, DISC_HOLED_TTL_TICKS);
    assert!(discs(&game.world).is_empty());
}

#[test]
fn a_disc_too_fast_for_the_chains_goes_through_them_and_scores_nothing() {
    let mut game = game(NEAR, &[]);
    let (id, mut inbox) = join(&mut game);
    let disc = lying(&mut game, id, [NEAR[0], BASKET_TRAY + 0.3, NEAR[1] + 1.0], 1);
    game.world.entities.get_mut::<Velocity>(disc).unwrap().0 = [0.0, 0.0, -(DISC_CATCH_SPEED + 4.0)];
    for _ in 0..6 {
        game.step();
    }
    let card = *game.world.entities.get::<Card>(disc).expect("still on its round");
    assert!(card.spat && game.world.entities.get::<Glides>(disc).unwrap().tumbling, "through the chains, and falling");
    let (_, at, v) = the_disc(&game);
    assert!(at[2] < NEAR[1] && vec3::length(v) < DISC_CATCH_SPEED * 0.5, "out the far side, slowed: {at:?} {v:?}");
    for _ in 0..3 * TICK_RATE {
        game.step();
    }
    assert!(game.world.entities.get::<Card>(disc).is_some(), "not holed");
    assert!(notices(&mut inbox).is_empty());
}

#[test]
fn a_disc_into_a_tree_drops_short_of_it() {
    let (game, _, lie) = drive(&[[0.0, -15.0]], 0);
    let (disc, ..) = the_disc(&game);
    assert!(game.world.entities.get::<Glides>(disc).unwrap().tumbling);
    assert!((-15.0..-5.0).contains(&lie[2]), "it lies {} m short of the trunk", lie[2] + 15.0);
}

#[test]
fn let_go_early_it_bends_left_and_late_right() {
    let (_, _, pure) = drive(&[], 0);
    let (_, _, hyzer) = drive(&[], -((GOLF_PURE_FRAMES + GOLF_CURVE_FRAMES) as i32));
    let (_, _, anhyzer) = drive(&[], (GOLF_PURE_FRAMES + GOLF_CURVE_FRAMES) as i32);
    // Facing -Z, left is -X.
    assert!(hyzer[0] < pure[0] - 5.0, "a hyzer, left: {hyzer:?} against {pure:?}");
    assert!(anhyzer[0] > pure[0] + 5.0, "an anhyzer, right: {anhyzer:?} against {pure:?}");
}

#[test]
fn a_throw_comes_to_rest_where_its_path_says() {
    let mut game = game(ASIDE, &[[3.0, -40.0]]);
    let (id, _inbox) = join(&mut game);
    thrower(&mut game, id, TEE, ITEM_DISC_DRIVER);
    let mut seq = 0;
    swing(&mut game, id, &mut seq, GOLF_CHARGE_TICKS, 0);
    let (disc, position, velocity) = the_disc(&game);
    let glides = *game.world.entities.get::<Glides>(disc).unwrap();
    let flight = shared::disc_golf::Flight { position, velocity, curve: glides.curve, wobbling: glides.wobbling, tumbling: glides.tumbling };
    let physics = &game.world.physics;
    let (points, _) = shared::disc_golf::path(&glides.disc, flight, &|from, dir, max| physics.cast_ray_normal(from, dir, max), &|x, z| physics.water_level(x, z), 4);
    hold(&mut game, id, &mut seq, 0, 14 * TICK_RATE);
    let (_, at, v) = the_disc(&game);
    assert_eq!(v, [0.0; 3]);
    assert!(vec3::distance(at, *points.last().unwrap()) < 0.01, "{at:?} against {:?}", points.last());
}

#[test]
fn a_leavers_disc_goes_with_them_and_a_lying_disc_takes_no_grenades_place() {
    let (mut game, id, _) = drive(&[], 0);
    assert_eq!(projectiles::count(&game.world.entities, None), 0, "a disc is not counted with the grenades");
    game.handle(Command::Leave(id));
    game.step();
    assert!(discs(&game.world).is_empty());
}

/// A second player standing at `[x, z]`, and the health they have.
fn bystander(game: &mut Game, [x, z]: [f32; 2]) -> (u32, mpsc::Receiver<Outgoing>) {
    let (id, inbox) = join(game);
    let mut player = game.world.entities.of_mut::<Player>(id);
    player.character.position = [x, sim::STANDING_Y, z];
    player.character.vy = 0.0;
    (id, inbox)
}

fn hp(game: &Game, id: u32) -> u8 {
    game.world.entities.get::<crate::entities::Health>(id).unwrap().hp
}

/// A disc thrown by `owner` flying along -Z at `speed` m/s, a metre short of someone standing at the origin.
fn incoming(game: &mut Game, owner: u32, speed: f32) -> u32 {
    let disc = lying(game, owner, [0.0, sim::STANDING_Y + 0.2, 1.0], 1);
    game.world.entities.get_mut::<Velocity>(disc).unwrap().0 = [0.0, 0.0, -speed];
    disc
}

#[test]
fn a_disc_thrown_hard_at_someone_hurts_like_a_revolver_round_knocks_them_down_and_drops() {
    let mut game = game(ASIDE, &[]);
    let (thrower, _a) = join(&mut game);
    thrower_far(&mut game, thrower);
    let (victim, _b) = bystander(&mut game, [0.0, 0.0]);
    let before = hp(&game, victim);
    let disc = incoming(&mut game, thrower, DISC_DRIVER_SPEED);
    for _ in 0..6 {
        game.step();
    }
    let lost = before - hp(&game, victim);
    assert!((DISC_DAMAGE - 3..=DISC_DAMAGE).contains(&lost), "a full throw took {lost}, a revolver round's {DISC_DAMAGE}");
    assert!(game.world.entities.of::<Player>(victim).character.down > 0, "knocked off their feet");
    let card = *game.world.entities.get::<Card>(disc).unwrap();
    assert!(card.struck && game.world.entities.get::<Glides>(disc).unwrap().tumbling);
    // It hits once: left to fall, it takes nothing more off them.
    for _ in 0..2 * TICK_RATE {
        game.step();
    }
    assert_eq!(before - hp(&game, victim), lost);
    let (_, at, v) = the_disc(&game);
    assert!(v == [0.0; 3] && at[2] > -1.0 && at[2] < 3.0, "lying by them: {at:?}");
}

#[test]
fn a_disc_tossed_gently_at_someone_stings_and_leaves_them_standing() {
    let mut game = game(ASIDE, &[]);
    let (thrower, _a) = join(&mut game);
    thrower_far(&mut game, thrower);
    let (victim, _b) = bystander(&mut game, [0.0, 0.0]);
    let before = hp(&game, victim);
    incoming(&mut game, thrower, 6.0);
    for _ in 0..20 {
        game.step();
    }
    let lost = before - hp(&game, victim);
    assert!((6..=12).contains(&lost), "a quarter of a full throw's: {lost}");
    assert_eq!(game.world.entities.of::<Player>(victim).character.down, 0, "still on their feet");
}

#[test]
fn a_thrower_is_not_hit_by_their_own_disc() {
    let mut game = game(ASIDE, &[]);
    let (thrower, _a) = join(&mut game);
    thrower_far(&mut game, thrower);
    {
        let mut player = game.world.entities.of_mut::<Player>(thrower);
        player.character.position = [0.0, sim::STANDING_Y, 0.0];
    }
    let before = hp(&game, thrower);
    let disc = incoming(&mut game, thrower, DISC_DRIVER_SPEED);
    for _ in 0..10 {
        game.step();
    }
    assert_eq!(hp(&game, thrower), before);
    assert!(!game.world.entities.get::<Card>(disc).unwrap().struck);
}

/// Stands `id` well away from everything, on their feet.
fn thrower_far(game: &mut Game, id: u32) {
    let mut player = game.world.entities.of_mut::<Player>(id);
    player.character.position = [80.0, sim::STANDING_Y, 80.0];
    player.character.vy = 0.0;
}
