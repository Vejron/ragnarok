use super::Mechanic;
use super::life::{Harm, damage_entity};
use crate::entities::{Health, With};
use crate::game::{Bot, Player, Rest, World};
use shared::consts::{BACKPACK_SPEED, BUTTON_LAMP, BUTTON_SKIS, KNOCK_MAX_SPEED, KNOCKDOWN_POWER, PLAYER_MAX_HP, SKI_CLIP_SPEED};
use shared::items::{aim_speed_scale, fills_hands, hotbar_index, ITEM_NONE};
use shared::protocol::WEAPON_FALL;
use shared::world::THEME_WINTER;

/// Walks every standing soldier by its input through the character controller, and keeps track of
/// the car it stands on, if any.
///
/// Riders are carried by `Vehicles` (before this runs), so here they only walk about on the roof.
/// Leaving a car by jumping or stepping off keeps its speed as knockback, so a soldier does not
/// drop away from a moving car as if it had stopped.
///
/// Whoever hits the ground too fast is hurt by it (`fallen`).
pub struct Movement;

/// Soldier `id` hit the ground hard enough to take `share` of a soldier's health, 0 to 1, and is knocked down by it
/// already (`Physics::step_character`). A person is always left with a last bit of health, and anyone else lies there
/// longer the harder it was, or dies of it (SOLDIER.md#falling-and-the-parachute).
fn fallen(world: &mut World, id: u32, share: f32) {
    let person = super::human(world, id);
    let Some(hp) = world.entities.get::<Health>(id).map(|health| health.hp) else { return };
    let amount = (share * f32::from(PLAYER_MAX_HP)).round() as u8;
    let amount = if person { amount.min(hp.saturating_sub(1)) } else { amount };
    let down = super::lies_for(world, id, KNOCKDOWN_POWER + share * (KNOCK_MAX_SPEED - KNOCKDOWN_POWER));
    if let Some(mut player) = world.entities.get_mut::<Player>(id) {
        world.physics.knock_down(&mut player.character, down);
        player.interrupt();
    }
    tracing::debug!(id, share, amount, "hit the ground");
    damage_entity(world, id, Harm::new(amount, None, WEAPON_FALL));
}

impl Mechanic for Movement {
    fn on_tick(&mut self, world: &mut World, dt: f32) {
        let winter = world.map.theme == THEME_WINTER;
        let mut landed = Vec::new();
        for id in world.entities.ids::<With<Player>>() {
            let alive = world.entities.alive(id);
            let carrying = super::backpack::carries(world, id);
            // One at rest at their post stands as they stood (`bots::rest`).
            let rests = world.entities.get::<Bot>(id).is_some_and(|bot| bot.rest == Rest::Resting);
            let mut player = world.entities.of_mut::<Player>(id);
            let player = &mut *player;
            // A driver's lamp button is the vehicle's (`Vehicles`), not their own headlamp's.
            let lamp = player.input.buttons() & BUTTON_LAMP != 0;
            let driving = player.seat.is_some_and(|seat| seat.index == 0);
            player.lamp ^= lamp && !player.lamp_held && !driving;
            player.lamp_held = lamp;
            let skis = player.input.buttons() & BUTTON_SKIS != 0;
            let switch_skis = skis && !player.ski_held;
            player.ski_held = skis;
            // A dead ape's hands move it no more (APE.md).
            if !alive {
                player.character.end_ape();
            }
            // A lift's rider is carried by `Lifts`, and one in a Titan's fist by `Titans`, which ran before this; one in an ape's hands hangs from them (`Tearing`).
            if player.seat.is_some() || player.lift.is_some() || player.held.is_some() || player.gripped.is_some() || rests || !(alive || player.character.ghost) {
                continue;
            }
            let character = &mut player.character;
            if switch_skis && winter && !character.ghost && character.knock[0].hypot(character.knock[1]) < SKI_CLIP_SPEED {
                character.skis = !character.skis;
                character.knock = [0.0, 0.0];
            }
            // An ape is on its hands wherever it can be: not under a canopy, swimming or as a ghost.
            if player.ape && alive {
                world.physics.become_ape(character, &player.input);
            }
            let velocity = world.physics.car_pose(character.ride).map(|pose| pose.velocity);
            let item = hotbar_index(player.input.slot()).map_or(ITEM_NONE, |slot| player.hands.hotbar[slot].item);
            let scale = aim_speed_scale(item, player.input.buttons()) * if carrying { BACKPACK_SPEED } else { 1.0 };
            let hurt = world.physics.step_character(character, &player.input, dt, scale, fills_hands(item), velocity);
            character.ride = if character.grounded { world.physics.car_under(character.position).map_or(0, |hit| hit.car) } else { 0 };
            if hurt > 0.0 && alive {
                landed.push((id, hurt));
            }
        }
        for (id, share) in landed {
            fallen(world, id, share);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::entities::Health;
    use crate::game::{Command, Died, Game, Player, TEAM_BOTS};
    use shared::consts::*;
    use shared::items::{ITEM_AK5, SLOT_NONE};
    use shared::protocol::{InputFrame, WEAPON_FALL};
    use shared::world::{THEME_WINTER, WORLD_VERSION, WorldFile};
    use tokio::sync::{mpsc, oneshot};

    fn game(theme: u8) -> (Game, u32, mpsc::Receiver<crate::game::Outgoing>) {
        let map = WorldFile { version: WORLD_VERSION, half_extent: 20_000, spawns: vec![[0, 0]], ..Default::default() };
        let mut game = Game::new(map, 0).unwrap();
        game.world.map.theme = theme;
        let (outbox, inbox) = mpsc::channel(4096);
        let (reply, mut response) = oneshot::channel();
        game.handle(Command::Join { outbox, reply, profile: Default::default() });
        (game, response.try_recv().unwrap().unwrap(), inbox)
    }

    fn press(game: &mut Game, id: u32, seq: &mut u32, buttons: u32, slot: u8, ticks: u32) {
        for _ in 0..ticks {
            *seq += 1;
            game.handle(Command::Input(id, 0, vec![InputFrame { seq: *seq, strafe: 0, forward: 0, yaw: 0, buttons, pitch: 0, view: 0, slot, collective: 0, hands: None }]));
            game.step();
        }
    }

    fn on_skis(game: &Game, id: u32) -> bool {
        game.world.entities.of::<Player>(id).character.skis
    }

    #[test]
    fn the_ski_button_switches_them_once_a_press() {
        let (mut game, id, _inbox) = game(THEME_WINTER);
        let mut seq = 0;
        press(&mut game, id, &mut seq, BUTTON_SKIS, 0, 10);
        assert!(on_skis(&game, id), "held for ten ticks, it switched once");
        press(&mut game, id, &mut seq, 0, 0, 2);
        press(&mut game, id, &mut seq, BUTTON_SKIS, 0, 2);
        assert!(!on_skis(&game, id), "and off again");
    }

    #[test]
    fn skis_stay_on_at_speed() {
        let (mut game, id, _inbox) = game(THEME_WINTER);
        let mut seq = 0;
        press(&mut game, id, &mut seq, BUTTON_SKIS, 0, 2);
        press(&mut game, id, &mut seq, 0, 0, 1);
        game.world.entities.of_mut::<Player>(id).character.knock = [SKI_CLIP_SPEED + 3.0, 0.0];
        press(&mut game, id, &mut seq, BUTTON_SKIS, 0, 1);
        assert!(on_skis(&game, id));
    }

    #[test]
    fn skis_are_for_winter_worlds() {
        let (mut game, id, _inbox) = game(0);
        let mut seq = 0;
        press(&mut game, id, &mut seq, BUTTON_SKIS, 0, 2);
        assert!(!on_skis(&game, id), "no snow");
    }

    #[test]
    fn empty_hands_hold_nothing_and_fire_nothing() {
        let (mut game, id, _inbox) = game(0);
        let mut seq = 0;
        assert_eq!(game.world.entities.of::<Player>(id).held().item, ITEM_AK5);
        let ammo = game.world.entities.of::<Player>(id).hands.hotbar[0].ammo;
        press(&mut game, id, &mut seq, BUTTON_FIRE, SLOT_NONE, 5);
        assert_eq!(game.world.entities.of::<Player>(id).held().count, 0);
        assert_eq!(game.world.entities.of::<Player>(id).hands.hotbar[0].ammo, ammo);
        press(&mut game, id, &mut seq, 0, 0, 5);
        assert_eq!(game.world.entities.of::<Player>(id).held().item, ITEM_AK5, "the same gun comes back");
    }

    /// Lets soldier `id` fall from `height` metres, its canopy shut, until a moment after it has landed: its health, and
    /// whether the ground knocked it down and what killed it, if it did.
    fn drop_from(game: &mut Game, id: u32, height: f32) -> (u8, bool, Option<u8>) {
        game.world.entities.of_mut::<Health>(id).hp = PLAYER_MAX_HP;
        game.world.entities.of_mut::<Player>(id).character = sim::Character { position: [0.0, height + sim::STANDING_Y, 0.0], ..Default::default() };
        let mut deaths = bevy_ecs::message::MessageCursor::<Died>::default();
        let (mut downed, mut killed) = (false, None);
        for _ in 0..4 * TICK_RATE {
            game.step();
            downed |= game.world.entities.of::<Player>(id).character.lying();
            killed = killed.or(deaths.read(game.world.events::<Died>()).find(|died| died.victim == id).map(|died| died.weapon));
        }
        (game.world.entities.of::<Health>(id).hp, downed, killed)
    }

    #[test]
    fn a_long_fall_leaves_a_person_a_last_bit_of_health_and_kills_a_bot() {
        let (mut game, id, _inbox) = game(0);
        assert_eq!(drop_from(&mut game, id, 5.0), (PLAYER_MAX_HP, false, None));
        let (hp, downed, killed) = drop_from(&mut game, id, 10.5);
        assert!(downed && killed.is_none() && (60..90).contains(&hp), "halfway up it took about half: {hp} left");
        assert_eq!(drop_from(&mut game, id, 40.0), (1, true, None));

        let bot = game.add_bot([30.0, 0.0], TEAM_BOTS, vec![]).unwrap();
        // Too low to open a canopy in time, and high enough to die of.
        let (hp, _, killed) = drop_from(&mut game, bot, 15.5);
        assert_eq!((hp, killed), (0, Some(WEAPON_FALL)));
    }

    #[test]
    fn under_a_canopy_the_hands_are_on_the_lines_and_the_gun_is_out_again_on_the_ground() {
        let (mut game, id, _inbox) = game(0);
        let mut seq = 0;
        let ammo = |game: &Game| game.world.entities.of::<Player>(id).hands.hotbar[0].ammo;
        let full = ammo(&game);
        press(&mut game, id, &mut seq, BUTTON_FIRE, 0, 30);
        assert!(game.world.entities.of::<Player>(id).character.chute, "still coming down");
        assert_eq!((ammo(&game), shown(&game, id).flags.unwrap().held), (full, 0));
        game.world.entities.of_mut::<Player>(id).character.position[1] = sim::STANDING_Y;
        press(&mut game, id, &mut seq, BUTTON_FIRE, 0, 30);
        assert!(ammo(&game) < full, "rounds left the gun");
        assert_eq!(shown(&game, id).flags.unwrap().held, ITEM_AK5);
    }

    /// One tick of an ape's input: `buttons`, and its hands at `hands` from the middle of its capsule.
    fn reach(game: &mut Game, id: u32, seq: &mut u32, buttons: u32, hands: [[f32; 3]; 2]) {
        *seq += 1;
        game.handle(Command::Input(id, 0, vec![InputFrame { seq: *seq, buttons, hands: Some(shared::ape::to_wire(hands)), ..Default::default() }]));
        game.step();
    }

    /// Both hands at `tick` of a steady paddling, a stroke every 36 ticks: down to the ground ahead,
    /// back along it, and up and forward again through the air.
    fn stroke(tick: u32) -> [[f32; 3]; 2] {
        let angle = (tick % 36) as f32 / 36.0 * std::f32::consts::TAU;
        let (y, z) = (-0.53 - 0.12 * angle.sin(), -0.25 - 0.27 * angle.cos());
        [[-0.3, y, z], [0.3, y, z]]
    }

    /// A game with one player who joined as an ape, put standing on the ground, a rifle in its slot.
    fn landed() -> (Game, u32, u32) {
        let (mut game, id, _inbox) = game(0);
        game.world.entities.of_mut::<Player>(id).ape = true;
        game.world.entities.of_mut::<Player>(id).character = sim::Character { position: [0.0, sim::STANDING_Y, 0.0], grounded: true, ..Default::default() };
        let mut seq = 0;
        reach(&mut game, id, &mut seq, 0, stroke(0));
        reach(&mut game, id, &mut seq, 0, stroke(0));
        reach(&mut game, id, &mut seq, 0, stroke(0));
        (game, id, seq)
    }

    fn shown(game: &Game, id: u32) -> shared::replicated::Replicated {
        game.replicated().into_iter().find(|(shown, _)| *shown == id).unwrap().1
    }

    #[test]
    fn an_ape_drops_in_under_its_canopy_seen_as_an_ape_and_is_on_its_hands_once_it_stands_on_the_ground() {
        let (mut game, id, _inbox) = game(0);
        game.world.entities.of_mut::<Player>(id).ape = true;
        let mut seq = 0;
        reach(&mut game, id, &mut seq, 0, stroke(0));
        {
            let player = game.world.entities.of::<Player>(id);
            assert!(player.character.chute && player.character.ape.is_none(), "under the canopy it is not on its hands");
        }
        let falling = shown(&game, id);
        assert_eq!(falling.kind.map(|kind| kind.kind), Some(KIND_APE), "but it is seen as an ape");
        assert!(falling.reach.is_none());

        let feet = 0.0;
        game.world.entities.of_mut::<Player>(id).character = sim::Character { position: [0.0, sim::STANDING_Y, 0.0], grounded: true, ..Default::default() };
        reach(&mut game, id, &mut seq, 0, stroke(0));
        reach(&mut game, id, &mut seq, 0, stroke(0));
        {
            let player = game.world.entities.of::<Player>(id);
            assert!(player.character.ape.is_some(), "landed, it is on its hands with no button pressed");
            assert!((player.character.position[1] - APE_CENTRE - feet).abs() < 0.1, "on the same spot: {:?}", player.character.position);
            assert_eq!(player.held().item, ITEM_AK5, "with its gun");
        }
        let stood = shown(&game, id);
        assert_eq!(stood.kind.map(|kind| kind.kind), Some(KIND_APE));
        let hands = stood.reach.expect("its hands");
        assert!(hands.lx < 0 && hands.rx > 0 && hands.lz < 0, "{hands:?}");
        assert_eq!(stood.flags.unwrap().held, ITEM_AK5);
    }

    #[test]
    fn a_blast_knocks_an_ape_down_seen_as_down_and_it_is_back_on_its_hands_once_up() {
        let (mut game, id, mut seq) = landed();
        let at = game.world.entities.of::<Player>(id).character.position;
        let blast = crate::mechanics::combat::Blast { point: [at[0] - 0.5, at[1], at[2]], radius: 6.0, damage: 0.0, knock: KNOCK_MAX_SPEED, dir: [1.0, 0.0, 0.0], attacker: None, weapon: shared::protocol::WEAPON_GRENADE };
        crate::mechanics::combat::blast(&mut game.world, blast);
        assert!(game.world.entities.of::<Player>(id).character.down > 0, "knocked down");
        reach(&mut game, id, &mut seq, 0, stroke(0));
        let thrown = shown(&game, id);
        assert_eq!(thrown.flags.map(|flags| flags.stance), Some(STANCE_DOWN), "and seen to be, so its ragdoll throws it");
        assert_eq!(thrown.kind.map(|kind| kind.kind), Some(KIND_APE));
        assert_eq!(thrown.reach.map(|reach| reach.flags), Some(0), "its hands hold nothing");
        let mut ticks = 0;
        while game.world.entities.of::<Player>(id).character.down > 0 {
            reach(&mut game, id, &mut seq, 0, stroke(ticks));
            ticks += 1;
            assert!(ticks < 600, "never got up");
        }
        let up = game.world.entities.of::<Player>(id).character;
        assert!(up.ape.is_some(), "still an ape");
        assert!(up.position[0] - at[0] > 2.0, "thrown away from the blast: {:?} to {:?}", at, up.position);
        assert_ne!(shown(&game, id).flags.map(|flags| flags.stance), Some(STANCE_DOWN));
    }

    #[test]
    fn a_soldier_whose_input_tells_of_hands_stays_a_soldier() {
        let (mut game, id, _inbox) = game(0);
        game.world.entities.of_mut::<Player>(id).character = sim::Character { position: [0.0, sim::STANDING_Y, 0.0], grounded: true, ..Default::default() };
        let mut seq = 0;
        for tick in 0..10 {
            reach(&mut game, id, &mut seq, 0, stroke(tick));
        }
        assert!(game.world.entities.of::<Player>(id).character.ape.is_none());
        assert_eq!(shown(&game, id).kind.map(|kind| kind.kind), Some(KIND_SOLDIER));
    }

    #[test]
    fn an_ape_fires_the_gun_in_its_slot() {
        let (mut game, id, mut seq) = landed();
        let ammo = game.world.entities.of::<Player>(id).hands.hotbar[0].ammo;
        for _ in 0..10 {
            reach(&mut game, id, &mut seq, BUTTON_FIRE, stroke(0));
        }
        assert!(game.world.entities.of::<Player>(id).hands.hotbar[0].ammo < ammo, "rounds left the gun");
    }

    #[test]
    fn an_ape_paddles_along_the_ground_on_its_hands_and_the_stick_does_nothing() {
        let (mut game, id, mut seq) = landed();
        let start = game.world.entities.of::<Player>(id).character.position;
        // The stick pushed forward moves no ape.
        for _ in 0..60 {
            seq += 1;
            game.handle(Command::Input(id, 0, vec![InputFrame { seq, forward: 127, hands: Some(shared::ape::to_wire(stroke(0))), ..Default::default() }]));
            game.step();
        }
        let still = game.world.entities.of::<Player>(id).character.position;
        assert!((still[0] - start[0]).hypot(still[2] - start[2]) < 0.05, "{start:?} {still:?}");
        for tick in 0..360 {
            reach(&mut game, id, &mut seq, 0, stroke(tick));
        }
        let end = game.world.entities.of::<Player>(id).character.position;
        assert!(still[2] - end[2] > 4.0, "ten strokes took it {} m ahead", still[2] - end[2]);
    }

    #[test]
    fn an_ape_in_a_seat_is_seen_as_an_ape_off_its_hands_and_is_on_them_again_when_it_gets_out() {
        let (mut game, id, mut seq) = landed();
        let car = super::super::vehicles::park(&mut game.world, KIND_JEEP, [4.0, 0.0], 0.0).expect("a jeep");
        assert!(super::super::vehicles::seat(&mut game.world, id, car, 0));
        reach(&mut game, id, &mut seq, 0, stroke(0));
        assert!(game.world.entities.of::<Player>(id).character.ape.is_none(), "nobody sits on their hands");
        let sat = shown(&game, id);
        assert_eq!(sat.kind.map(|kind| kind.kind), Some(KIND_APE));
        assert!(sat.reach.is_none());
        // Out again: the button, and the ticks the jitter buffer and the door take.
        reach(&mut game, id, &mut seq, BUTTON_USE, stroke(0));
        for _ in 0..240 {
            reach(&mut game, id, &mut seq, 0, stroke(0));
        }
        let player = game.world.entities.of::<Player>(id);
        assert!(player.seat.is_none(), "it got out");
        assert!(player.character.ape.is_some(), "and is on its hands");
    }
}
