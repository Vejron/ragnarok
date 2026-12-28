//! An ape tearing a soldier apart with its hands (APE.md). A hand that closes (`BUTTON_GRAB_LEFT`,
//! `BUTTON_GRAB_RIGHT`) on or within `APE_GRAB` of a soldier on foot takes hold of the part of them it
//! is at: the head, a limb or the body. It takes both hands on the same soldier to tear: pulled
//! `APE_TEAR` farther apart than they were when the second took hold, the limb or the head in one of
//! them comes off, which kills them, and that hand is empty again. Another ape is only hurt. Two hands on the
//! body tear nothing.
//!
//! A soldier in a hand is gripped (`Player::gripped`): they walk nowhere and hang from the hand,
//! carried where it goes as they were to it when it took hold, a doll. Of two hands on them it is the
//! one on the body they hang from, or else the first; the other pulls what it holds away from them.
//! Let go of, they fly off as fast as the hand was carrying them, up to `APE_THROW`.

use super::Mechanic;
use super::life::{Body, Harm, body, damage_entity};
use crate::entities::{Hurtbox, With};
use crate::game::{Grip, Player, World};
use shared::consts::*;
use shared::protocol::{PART_HEAD, PART_TORSO, WEAPON_TEAR};
use std::collections::HashMap;

/// What pulling at a limb or the head of another ape takes off its health: nothing comes off it (APE.md).
const APE_WRENCHED: u8 = 60;

/// What one hand of an ape has hold of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Hold {
    /// The soldier.
    victim: u32,
    /// `PART_HEAD`, `PART_TORSO` or a `LIMB_*`.
    part: u8,
}

/// An ape's two hands, the left first, as they were last tick.
#[derive(Clone, Copy, Debug, Default)]
struct Hands {
    /// Whether each was closed.
    closed: [bool; 2],
    holds: [Option<Hold>; 2],
    /// How far apart they were when the second of them took hold of the soldier both are on, metres.
    apart: Option<f32>,
    /// For a hand a soldier hangs from: where the middle of the soldier is from it, metres.
    hung: [Option<[f32; 3]>; 2],
}

/// What every ape's hands hold, by the ape's id.
#[derive(Default)]
pub struct Tearing {
    hands: HashMap<u32, Hands>,
}

fn length(v: [f32; 3]) -> f32 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

/// How far `point` is from the surface of `body`, metres: below zero inside it.
fn off(body: &Body, point: [f32; 3]) -> f32 {
    length(body.off_axis(point)) - body.radius
}

/// The part of soldier `victim` at `point` on their `body`.
fn part_at(world: &World, victim: u32, body: &Body, point: [f32; 3]) -> u8 {
    if body.is_head(point) {
        return PART_HEAD;
    }
    super::wounds::facing(world, victim).and_then(|(yaw, _)| body.limb_at(yaw, point)).unwrap_or(PART_TORSO)
}

/// The soldier on foot nearest a hand of `ape` at `point`, within `APE_GRAB` of it, and the part of
/// them it is at.
fn grasp(world: &World, ape: u32, point: [f32; 3]) -> Option<Hold> {
    let near = world.entities.ids::<With<Hurtbox>>().into_iter().filter(|&id| id != ape && super::wounds::bodied(world, id)).filter_map(|id| {
        let body = body(world, id, 0).filter(|body| body.vehicle.is_none())?;
        let gap = off(&body, point);
        (gap <= APE_GRAB).then_some((id, body, gap))
    });
    let (victim, body, _) = near.min_by(|a, b| a.2.total_cmp(&b.2))?;
    Some(Hold { victim, part: part_at(world, victim, &body, point) })
}

impl Mechanic for Tearing {
    fn on_tick(&mut self, world: &mut World, dt: f32) {
        let mut seen = Vec::new();
        // Whoever is in a hand this tick, and in whose.
        let mut gripped: Vec<(u32, Grip)> = Vec::new();
        for id in world.entities.ids::<With<Player>>() {
            // Only an ape on its hands has hands to tear with.
            let alive = world.entities.alive(id);
            let (at, closed) = {
                let player = world.entities.of::<Player>(id);
                let Some(ape) = player.character.ape.filter(|_| alive && player.seat.is_none()) else { continue };
                let centre = player.character.position;
                let at: [[f32; 3]; 2] = std::array::from_fn(|hand| std::array::from_fn(|i| centre[i] + ape.reach[hand][i]));
                (at, [BUTTON_GRAB_LEFT, BUTTON_GRAB_RIGHT].map(|button| player.input.buttons() & button != 0))
            };
            seen.push(id);
            let mut hands = self.hands.get(&id).copied().unwrap_or_default();
            for hand in 0..2 {
                // An open hand holds nothing, and neither does one whose soldier died or got away.
                hands.holds[hand] = hands.holds[hand].filter(|hold| closed[hand] && body(world, hold.victim, 0).is_some_and(|body| body.vehicle.is_none() && off(&body, at[hand]) <= APE_TEAR_SLIP));
                // A hand takes hold as it closes, not by being dragged closed over someone.
                if closed[hand] && !hands.closed[hand] {
                    // Nobody is taken out of another ape's hands.
                    hands.holds[hand] = grasp(world, id, at[hand]).filter(|hold| world.entities.of::<Player>(hold.victim).gripped.is_none_or(|grip| grip.ape == id));
                }
            }
            hands.closed = closed;
            let both = match hands.holds {
                [Some(left), Some(right)] if left.victim == right.victim => Some([left, right]),
                _ => None,
            };
            match both {
                None => hands.apart = None,
                Some(holds) => {
                    let spread = length(std::array::from_fn(|i| at[1][i] - at[0][i]));
                    let apart = *hands.apart.get_or_insert(spread);
                    if spread - apart >= APE_TEAR {
                        self.tear(world, id, &mut hands, holds, at);
                    }
                }
            }
            carry(world, id, &mut hands, at, dt, &mut gripped);
            self.hands.insert(id, hands);
        }
        self.hands.retain(|id, _| seen.contains(id));
        // Those no hand holds any more are let go of, and fly on as they were carried.
        for id in world.entities.ids_where::<Player>(|_, player| player.gripped.is_some()) {
            world.entities.of_mut::<Player>(id).gripped = None;
        }
        for (id, grip) in gripped {
            world.entities.of_mut::<Player>(id).gripped = Some(grip);
        }
    }
}

/// Hangs each soldier the hands of `ape` hold, at `at`, from the hand that carries them, and notes them
/// in `gripped`.
fn carry(world: &mut World, ape: u32, hands: &mut Hands, at: [[f32; 3]; 2], dt: f32, gripped: &mut Vec<(u32, Grip)>) {
    for hand in 0..2 {
        if hands.holds[hand].is_none() {
            hands.hung[hand] = None;
        }
    }
    for hand in 0..2 {
        let Some(hold) = hands.holds[hand] else { continue };
        let other = 1 - hand;
        let shared = hands.holds[other].filter(|theirs| theirs.victim == hold.victim);
        // Handled with the left hand's turn when both are on the one soldier.
        if hand == 1 && shared.is_some() {
            continue;
        }
        // The hand they hang from: the one they already hang from, unless only the other is on the body.
        let mut anchor = match shared {
            Some(_) if hands.hung[other].is_some() => other,
            _ => hand,
        };
        if let Some(theirs) = shared {
            let (mine, other_part) = if anchor == hand { (hold.part, theirs.part) } else { (theirs.part, hold.part) };
            if hands.hung[hand].is_none() && hands.hung[other].is_none() {
                anchor = if hold.part != PART_TORSO && theirs.part == PART_TORSO { other } else { hand };
            } else if mine != PART_TORSO && other_part == PART_TORSO {
                hands.hung[anchor] = None;
                anchor = 1 - anchor;
            }
            hands.hung[1 - anchor] = None;
        }
        let mut player = world.entities.of_mut::<Player>(hold.victim);
        let player = &mut *player;
        let was = player.character.position;
        let hung = *hands.hung[anchor].get_or_insert_with(|| std::array::from_fn(|i| was[i] - at[anchor][i]));
        let mut to: [f32; 3] = std::array::from_fn(|i| at[anchor][i] + hung[i]);
        // Nobody is pushed into the ground, or they would fall through it when let go of: their
        // feet are on it at the lowest.
        if let Some(ground) = world.physics.ground_under(to) {
            to[1] = to[1].max(ground + sim::STANDING_Y);
        }
        let speed: [f32; 3] = std::array::from_fn(|i| (to[i] - was[i]) / dt);
        let fast = length(speed).max(APE_THROW) / APE_THROW;
        let velocity = speed.map(|v| v / fast);
        let character = &mut player.character;
        character.position = to;
        character.knock = [velocity[0], velocity[2]];
        character.vy = velocity[1];
        character.grounded = false;
        character.ride = 0;
        character.chute = false;
        character.swimming = false;
        let mut parts = [None; 2];
        parts[hand] = Some(hold.part);
        if let Some(theirs) = shared {
            parts[other] = Some(theirs.part);
        }
        gripped.push((hold.victim, Grip { ape, parts, anchor: anchor as u8 }));
    }
}

impl Tearing {
    /// The hands of `ape` at `at`, both on one soldier, have been pulled apart: the limb or the head
    /// in one of them comes off, the one pulled farther from the soldier when both hold one, and
    /// that hand is empty. Nothing comes of two hands on the body.
    fn tear(&mut self, world: &mut World, ape: u32, hands: &mut Hands, holds: [Hold; 2], at: [[f32; 3]; 2]) {
        let victim = holds[0].victim;
        let Some(body) = body(world, victim, 0) else { return };
        let Some(hand) = (0..2).filter(|&hand| holds[hand].part != PART_TORSO).max_by(|&a, &b| off(&body, at[a]).total_cmp(&off(&body, at[b]))) else { return };
        let part = holds[hand].part;
        let offset: [f32; 3] = std::array::from_fn(|i| at[hand][i] - body.anchor[i]);
        let amount = if super::wounds::is_ape(world, victim) { APE_WRENCHED } else { u8::MAX };
        damage_entity(world, victim, Harm::new(amount, Some(ape), WEAPON_TEAR).through(part).at(at[hand], Some(offset)));
        tracing::debug!(ape, victim, part, "torn off");
        hands.holds[hand] = None;
        hands.apart = None;
    }
}

#[cfg(test)]
mod tests {
    use crate::game::{Command, Game, Player};
    use crate::entities::Health;
    use crate::mechanics::torn;
    use shared::consts::*;
    use shared::protocol::{GRIP_NONE, InputFrame, LIMB_ARM_L, PART_TORSO};
    use shared::world::{WORLD_VERSION, WorldFile};
    use tokio::sync::{mpsc, oneshot};

    const BOTH: u32 = BUTTON_GRAB_LEFT | BUTTON_GRAB_RIGHT;

    fn join(game: &mut Game) -> u32 {
        let (outbox, inbox) = mpsc::channel(4096);
        std::mem::forget(inbox);
        let (reply, mut response) = oneshot::channel();
        game.handle(Command::Join { outbox, reply, profile: Default::default() });
        response.try_recv().unwrap().unwrap()
    }

    /// One tick of the ape's input: `buttons`, and its hands at `hands` from the middle of its capsule.
    fn reach(game: &mut Game, id: u32, seq: &mut u32, buttons: u32, hands: [[f32; 3]; 2]) {
        *seq += 1;
        game.handle(Command::Input(id, 0, vec![InputFrame { seq: *seq, buttons, hands: Some(shared::ape::to_wire(hands)), ..Default::default() }]));
        game.step();
    }

    /// An ape on its hands at the origin and a soldier standing 0.7 m ahead of it with their back to
    /// it, and where the middle of the soldier's body is from the middle of the ape's.
    fn pair() -> (Game, u32, u32, u32, [f32; 3]) {
        let map = WorldFile { version: WORLD_VERSION, half_extent: 20_000, spawns: vec![[0, 0]], ..Default::default() };
        let mut game = Game::new(map, 0).unwrap();
        let ape = join(&mut game);
        let soldier = join(&mut game);
        game.world.entities.of_mut::<Player>(ape).ape = true;
        game.world.entities.of_mut::<Player>(ape).character = sim::Character { position: [0.0, sim::STANDING_Y, 0.0], grounded: true, ..Default::default() };
        game.world.entities.of_mut::<Player>(soldier).character = sim::Character { position: [0.0, sim::STANDING_Y, -0.7], grounded: true, ..Default::default() };
        let mut seq = 0;
        for _ in 0..5 {
            reach(&mut game, ape, &mut seq, 0, [[-0.3, 0.0, -0.2], [0.3, 0.0, -0.2]]);
        }
        let from = game.world.entities.of::<Player>(ape).character.position;
        let to = game.world.entities.of::<Player>(soldier).character.position;
        assert!(game.world.entities.of::<Player>(ape).character.ape.is_some());
        (game, ape, soldier, seq, std::array::from_fn(|i| to[i] - from[i]))
    }

    /// Moves the ape's hands to `hands` over enough ticks for them to get there, `buttons` held.
    fn hold(game: &mut Game, ape: u32, seq: &mut u32, buttons: u32, hands: [[f32; 3]; 2]) {
        for _ in 0..12 {
            reach(game, ape, seq, buttons, hands);
        }
    }

    #[test]
    fn an_ape_with_both_hands_on_a_soldier_tears_off_the_arm_it_pulls_away_and_that_kills_them() {
        let (mut game, ape, soldier, mut seq, [x, y, z]) = pair();
        // The left hand on the soldier's left arm, the right on their chest.
        let on = [[x - 0.3, y + 0.25, z], [x + 0.1, y + 0.2, z]];
        hold(&mut game, ape, &mut seq, 0, on);
        hold(&mut game, ape, &mut seq, BOTH, on);
        assert_eq!(torn(&game.world, soldier), 0, "held, nothing comes off");
        hold(&mut game, ape, &mut seq, BOTH, [[x - 0.85, y + 0.25, z], on[1]]);
        assert_eq!(torn(&game.world, soldier), LIMB_ARM_L);
        assert!(!game.world.entities.alive(soldier));
    }

    #[test]
    fn another_ape_pulled_at_is_hurt_and_keeps_its_arm() {
        let (mut game, ape, other, mut seq, [x, y, z]) = pair();
        game.world.entities.of_mut::<Player>(other).ape = true;
        let on = [[x - 0.3, y + 0.1, z], [x + 0.1, y + 0.1, z]];
        hold(&mut game, ape, &mut seq, 0, on);
        hold(&mut game, ape, &mut seq, BOTH, on);
        hold(&mut game, ape, &mut seq, BOTH, [[x - 0.85, y + 0.1, z], on[1]]);
        assert_eq!((game.world.entities.of::<Health>(other).hp, torn(&game.world, other)), (PLAYER_MAX_HP - super::APE_WRENCHED, 0));
    }

    #[test]
    fn a_soldier_in_a_hand_hangs_from_it_is_seen_gripped_and_flies_off_when_let_go() {
        let (mut game, ape, soldier, mut seq, [x, y, z]) = pair();
        let on = [[-0.3, 0.0, -0.2], [x + 0.1, y + 0.2, z]];
        hold(&mut game, ape, &mut seq, 0, on);
        hold(&mut game, ape, &mut seq, BUTTON_GRAB_RIGHT, on);
        let before = game.world.entities.of::<Player>(soldier).character.position;
        // The hand lifts and swings to the right, and the soldier walks against it in vain.
        for _ in 0..20 {
            game.handle(Command::Input(soldier, 0, vec![InputFrame { seq, forward: 127, ..Default::default() }]));
            reach(&mut game, ape, &mut seq, BUTTON_GRAB_RIGHT, [on[0], [x + 0.6, y + 0.5, z]]);
        }
        let held = game.world.entities.of::<Player>(soldier).character.position;
        assert!((held[0] - before[0] - 0.5).abs() < 0.05 && (held[1] - before[1] - 0.3).abs() < 0.05 && (held[2] - before[2]).abs() < 0.05, "{before:?} {held:?}");
        let shown = game.replicated().into_iter().find(|(id, _)| *id == soldier).unwrap().1;
        assert_eq!(shown.gripped, Some(shared::replicated::Gripped { ape, left: GRIP_NONE, right: PART_TORSO, anchor: 1 }));
        // Flung to the right and let go of on the way.
        for step in 1..=4 {
            reach(&mut game, ape, &mut seq, BUTTON_GRAB_RIGHT, [on[0], [x + 0.6 + 0.15 * step as f32, y + 0.5, z]]);
        }
        // The open hand is acted on a couple of ticks after it is sent.
        for _ in 0..3 {
            reach(&mut game, ape, &mut seq, 0, [on[0], [x + 1.2, y + 0.5, z]]);
        }
        let let_go = game.world.entities.of::<Player>(soldier).character.position;
        assert!(game.world.entities.of::<Player>(soldier).gripped.is_none());
        for _ in 0..10 {
            reach(&mut game, ape, &mut seq, 0, [on[0], [x + 1.2, y + 0.5, z]]);
        }
        let after = game.world.entities.of::<Player>(soldier).character.position;
        assert!(after[0] - let_go[0] > 0.3, "thrown on to the right: {let_go:?} {after:?}");
    }

    #[test]
    fn a_soldier_pushed_down_in_a_hand_stays_on_the_ground_and_stands_on_it_when_let_go() {
        let (mut game, ape, soldier, mut seq, [x, y, z]) = pair();
        let on = [[-0.3, 0.0, -0.2], [x + 0.1, y + 0.2, z]];
        hold(&mut game, ape, &mut seq, 0, on);
        hold(&mut game, ape, &mut seq, BUTTON_GRAB_RIGHT, on);
        let stood = game.world.entities.of::<Player>(soldier).character.position[1];
        hold(&mut game, ape, &mut seq, BUTTON_GRAB_RIGHT, [on[0], [x + 0.1, y - 0.4, z]]);
        hold(&mut game, ape, &mut seq, 0, [on[0], [x + 0.1, y - 0.4, z]]);
        for _ in 0..60 {
            reach(&mut game, ape, &mut seq, 0, on);
        }
        let after = game.world.entities.of::<Player>(soldier).character.position[1];
        assert!((after - stood).abs() < 0.05, "stood at {stood}, now at {after}");
    }

    #[test]
    fn one_hand_alone_tears_nothing_however_far_it_pulls() {
        let (mut game, ape, soldier, mut seq, [x, y, z]) = pair();
        let on = [[x - 0.3, y + 0.25, z], [0.3, 0.0, -0.2]];
        hold(&mut game, ape, &mut seq, 0, on);
        hold(&mut game, ape, &mut seq, BUTTON_GRAB_LEFT, on);
        hold(&mut game, ape, &mut seq, BUTTON_GRAB_LEFT, [[x - 0.8, y + 0.25, z], on[1]]);
        assert!(game.world.entities.alive(soldier));
    }

    #[test]
    fn two_hands_on_the_body_tear_nothing() {
        let (mut game, ape, soldier, mut seq, [x, y, z]) = pair();
        let on = [[x - 0.1, y + 0.2, z], [x + 0.1, y + 0.2, z]];
        hold(&mut game, ape, &mut seq, 0, on);
        hold(&mut game, ape, &mut seq, BOTH, on);
        hold(&mut game, ape, &mut seq, BOTH, [[x - 0.1, y - 0.2, z + 0.3], on[1]]);
        assert!(game.world.entities.alive(soldier));
    }

    #[test]
    fn an_ape_pulling_a_soldiers_head_from_their_body_kills_them() {
        let (mut game, ape, soldier, mut seq, [x, y, z]) = pair();
        // The left hand on the head, the right on the chest.
        let on = [[x, y + 0.7, z], [x + 0.1, y + 0.2, z]];
        hold(&mut game, ape, &mut seq, 0, on);
        hold(&mut game, ape, &mut seq, BOTH, on);
        assert!(game.world.entities.alive(soldier));
        hold(&mut game, ape, &mut seq, BOTH, [[x, y + 1.1, z + 0.2], on[1]]);
        assert!(!game.world.entities.alive(soldier));
    }

    #[test]
    fn hands_already_closed_take_hold_of_nobody_they_are_moved_onto() {
        let (mut game, ape, soldier, mut seq, [x, y, z]) = pair();
        let on = [[x - 0.3, y + 0.25, z], [x + 0.1, y + 0.2, z]];
        hold(&mut game, ape, &mut seq, BOTH, [[-0.3, 0.3, -0.2], [0.3, 0.3, -0.2]]);
        hold(&mut game, ape, &mut seq, BOTH, on);
        hold(&mut game, ape, &mut seq, BOTH, [[x - 0.7, y + 0.25, z], on[1]]);
        assert!(game.world.entities.alive(soldier));
    }
}
