use super::Mechanic;
use crate::entities::With;
use crate::game::{Player, World};
use shared::consts::{BACKPACK_SPEED, BUTTON_APE, BUTTON_LAMP, BUTTON_SKIS, SKI_CLIP_SPEED};
use shared::items::{aim_speed_scale, fills_hands, hotbar_index, ITEM_NONE};
use shared::protocol::LIMB_LEGS;
use shared::world::THEME_WINTER;

/// Walks every standing soldier by its input through the character controller, and keeps track of
/// the car it stands on, if any.
///
/// Riders are carried by `Vehicles` (before this runs), so here they only walk about on the roof.
/// Leaving a car by jumping or stepping off keeps its speed as knockback, so a soldier does not
/// drop away from a moving car as if it had stopped.
pub struct Movement;

impl Mechanic for Movement {
    fn on_tick(&mut self, world: &mut World, dt: f32) {
        let winter = world.map.theme == THEME_WINTER;
        for id in world.entities.ids::<With<Player>>() {
            let alive = world.entities.alive(id);
            let lost = super::limbs::lost(world, id);
            let carrying = super::backpack::carries(world, id);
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
            let ape = player.input.buttons() & BUTTON_APE != 0;
            let switch_ape = ape && !player.ape_held;
            player.ape_held = ape;
            // An ape that dies, or loses a limb, is a soldier again (APE.md).
            if !alive || lost != 0 {
                player.character.end_ape();
            }
            // A lift's rider is carried by `Lifts`, and one in a Titan's fist by `Titans`, which ran before this.
            if player.seat.is_some() || player.lift.is_some() || player.held.is_some() || !(alive || player.character.ghost) {
                continue;
            }
            let character = &mut player.character;
            character.lost = lost;
            character.skis &= lost & LIMB_LEGS == 0;
            if switch_skis && winter && !character.ghost && lost & LIMB_LEGS == 0 && character.knock[0].hypot(character.knock[1]) < SKI_CLIP_SPEED {
                character.skis = !character.skis;
                character.knock = [0.0, 0.0];
            }
            if switch_ape && alive && lost == 0 && !world.physics.become_ape(character, &player.input) {
                world.physics.become_soldier(character);
            }
            let velocity = world.physics.car_pose(character.ride).map(|pose| pose.velocity);
            let item = if character.ape.is_some() { ITEM_NONE } else { hotbar_index(player.input.slot()).map_or(ITEM_NONE, |slot| player.hands.hotbar[slot].item) };
            let scale = aim_speed_scale(item, player.input.buttons()) * if carrying { BACKPACK_SPEED } else { 1.0 };
            world.physics.step_character(character, &player.input, dt, scale, fills_hands(item), velocity);
            character.ride = if character.grounded { world.physics.car_under(character.position).map_or(0, |hit| hit.car) } else { 0 };
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::game::{Command, Game, Player};
    use shared::consts::*;
    use shared::items::{ITEM_AK5, ITEM_NONE, SLOT_NONE, STANDARD_LOADOUT};
    use shared::protocol::{InputFrame, LIMB_LEGS};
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
    fn skis_are_for_winter_worlds_and_people_with_legs() {
        let (mut game, id, _inbox) = game(0);
        let mut seq = 0;
        press(&mut game, id, &mut seq, BUTTON_SKIS, 0, 2);
        assert!(!on_skis(&game, id), "no snow");

        let (mut game, id, _inbox) = self::game(THEME_WINTER);
        game.world.entities.insert(id, super::super::limbs::Wounds { lost: LIMB_LEGS, ..Default::default() });
        press(&mut game, id, &mut seq, BUTTON_SKIS, 0, 2);
        assert!(!on_skis(&game, id), "no legs");
    }

    #[test]
    fn a_winter_soldier_keeps_the_whole_loadout() {
        let (game, id, _inbox) = game(THEME_WINTER);
        assert_eq!(game.world.entities.of::<Player>(id).hands.hotbar.map(|slot| slot.item), STANDARD_LOADOUT);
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

    /// A game with one player standing on the ground, a rifle in hand.
    fn landed() -> (Game, u32, u32) {
        let (mut game, id, _inbox) = game(0);
        game.world.entities.of_mut::<Player>(id).character = sim::Character { position: [0.0, sim::STANDING_Y, 0.0], grounded: true, ..Default::default() };
        let mut seq = 0;
        press(&mut game, id, &mut seq, 0, 0, 3);
        assert!(game.world.entities.of::<Player>(id).character.grounded, "landed");
        (game, id, seq)
    }

    #[test]
    fn the_ape_button_makes_a_soldier_an_ape_with_empty_hands_that_everyone_is_told_of_and_a_soldier_again() {
        let (mut game, id, mut seq) = landed();
        assert_ne!(game.world.entities.of::<Player>(id).held().item, ITEM_NONE);
        let feet = game.world.entities.of::<Player>(id).character.position[1] - STAND_CENTRE;
        for tick in 0..10 {
            reach(&mut game, id, &mut seq, BUTTON_APE, stroke(tick));
        }
        {
            let player = game.world.entities.of::<Player>(id);
            assert!(player.character.ape.is_some(), "held for ten ticks, it switched once");
            assert!((player.character.position[1] - APE_CENTRE - feet).abs() < 0.1, "on the same spot: {:?}", player.character.position);
            assert_eq!(player.held().item, ITEM_NONE, "an ape holds nothing");
        }
        let shown = game.replicated().into_iter().find(|(shown, _)| *shown == id).unwrap().1;
        assert_eq!(shown.kind.map(|kind| kind.kind), Some(KIND_APE));
        let hands = shown.reach.expect("its hands");
        assert!(hands.lx < 0 && hands.rx > 0 && hands.lz < 0, "{hands:?}");
        assert_eq!(shown.flags.unwrap().held, ITEM_NONE);

        reach(&mut game, id, &mut seq, 0, stroke(10));
        reach(&mut game, id, &mut seq, 0, stroke(11));
        for tick in 12..16 {
            reach(&mut game, id, &mut seq, BUTTON_APE, stroke(tick));
        }
        {
            let player = game.world.entities.of::<Player>(id);
            assert!(player.character.ape.is_none(), "and a soldier again");
            assert_ne!(player.held().item, ITEM_NONE);
        }
        let shown = game.replicated().into_iter().find(|(shown, _)| *shown == id).unwrap().1;
        assert_eq!(shown.kind.map(|kind| kind.kind), Some(KIND_SOLDIER));
        assert!(shown.reach.is_none());
    }

    #[test]
    fn an_ape_paddles_along_the_ground_on_its_hands_and_the_stick_does_nothing() {
        let (mut game, id, mut seq) = landed();
        reach(&mut game, id, &mut seq, BUTTON_APE, stroke(0));
        reach(&mut game, id, &mut seq, 0, stroke(0));
        reach(&mut game, id, &mut seq, 0, stroke(0));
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
    fn an_ape_that_loses_a_limb_is_a_soldier_again() {
        let (mut game, id, mut seq) = landed();
        for tick in 0..4 {
            reach(&mut game, id, &mut seq, BUTTON_APE, stroke(tick));
        }
        assert!(game.world.entities.of::<Player>(id).character.ape.is_some());
        game.world.entities.insert(id, super::super::limbs::Wounds { lost: LIMB_LEGS, ..Default::default() });
        reach(&mut game, id, &mut seq, 0, stroke(4));
        reach(&mut game, id, &mut seq, 0, stroke(5));
        assert!(game.world.entities.of::<Player>(id).character.ape.is_none());
        for tick in 6..12 {
            reach(&mut game, id, &mut seq, BUTTON_APE, stroke(tick));
        }
        assert!(game.world.entities.of::<Player>(id).character.ape.is_none(), "and cannot become one");
    }
}
