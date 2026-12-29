use crate::{Ape, Character, Physics};
use shared::ape::to_wire;
use shared::consts::*;
use shared::protocol::InputFrame;
use shared::world::{CollisionMesh, WORLD_VERSION, WorldFile};

fn flat_world() -> WorldFile {
    WorldFile { version: WORLD_VERSION, half_extent: 10_000, ..Default::default() }
}

/// A 2 m tall box from (5, 0, -1) to (6, 2, 1), as a closed triangle mesh.
fn world_with_wall() -> WorldFile {
    let v = |x: f32, y: f32, z: f32| [(x * 100.0) as i32, (y * 100.0) as i32, (z * 100.0) as i32];
    let vertices = vec![v(5.0, 0.0, -1.0), v(6.0, 0.0, -1.0), v(6.0, 0.0, 1.0), v(5.0, 0.0, 1.0), v(5.0, 2.0, -1.0), v(6.0, 2.0, -1.0), v(6.0, 2.0, 1.0), v(5.0, 2.0, 1.0)];
    let triangles = vec![[0, 1, 5], [0, 5, 4], [1, 2, 6], [1, 6, 5], [2, 3, 7], [2, 7, 6], [3, 0, 4], [3, 4, 7], [4, 5, 6], [4, 6, 7], [0, 2, 1], [0, 3, 2]];
    WorldFile { collision: CollisionMesh { vertices, triangles }, ..flat_world() }
}

/// Hands hanging at the ape's sides, clear of the ground.
const SIDES: [[f32; 3]; 2] = [[-0.35, -0.2, 0.0], [0.35, -0.2, 0.0]];

/// An ape with its capsule's centre at `position` and its hands at its sides.
fn ape(position: [f32; 3]) -> Character {
    reaching(position, SIDES)
}

/// An ape with its capsule's centre at `position` and its hands at `reach` from it.
fn reaching(position: [f32; 3], reach: [[f32; 3]; 2]) -> Character {
    Character { position, ape: Some(Ape { reach, touching: 0 }), ..Default::default() }
}

fn step(physics: &Physics, character: &mut Character, hands: [[f32; 3]; 2]) {
    physics.move_character(character, &InputFrame { hands: Some(to_wire(hands)), ..Default::default() }, TICK_DT);
}

fn touching(character: &Character) -> u8 {
    character.ape.expect("an ape").touching
}

#[test]
fn an_ape_with_its_hands_off_everything_falls_and_sits_on_the_ground() {
    let physics = Physics::new(&flat_world()).unwrap();
    let mut character = ape([0.0, 3.0, 0.0]);
    for _ in 0..120 {
        step(&physics, &mut character, SIDES);
    }
    assert!(character.grounded);
    assert_eq!(character.vy, 0.0);
    assert_eq!(touching(&character), 0);
    assert!((character.position[1] - APE_CENTRE).abs() < 0.05, "{:?}", character.position);
}

#[test]
fn pushing_both_hands_down_on_the_ground_lifts_an_ape_and_throws_it_up_when_they_stop() {
    let physics = Physics::new(&flat_world()).unwrap();
    let hands = |y: f32| [[-0.35, y, -0.2], [0.35, y, -0.2]];
    // The ground is 0.65 m under the middle of the capsule. The hands go down 3 m/s from above it.
    let mut y = -0.3;
    let mut character = reaching([0.0, APE_CENTRE + CONTROLLER_OFFSET, 0.0], hands(y));
    for _ in 0..12 {
        y -= 3.0 * TICK_DT;
        step(&physics, &mut character, hands(y));
    }
    assert_eq!(touching(&character), REACH_LEFT | REACH_RIGHT, "both hands on the ground");
    let lifted = character.position[1] - APE_CENTRE;
    assert!(lifted > 0.15, "the body went up as the hands went down: {lifted}");
    assert!(character.vy > 2.0, "at about the hands' speed: {}", character.vy);
    // The arms stop and are drawn up: the hands leave the ground and the ape flies on up, then comes down again.
    let mut top = character.position[1];
    for _ in 0..90 {
        y = (y + 2.0 * TICK_DT).min(-0.2);
        step(&physics, &mut character, hands(y));
        top = top.max(character.position[1]);
    }
    assert!(top - APE_CENTRE > lifted + 0.2, "thrown higher than it was pushed: {}", top - APE_CENTRE);
    assert_eq!(touching(&character), 0);
    assert!(character.grounded, "and down again: {:?}", character.position);
}

/// Both hands at `tick` of a steady paddling, a stroke every 36 ticks: round a loop ahead of the
/// body, down to the ground at its front, back along the ground at up to 2.8 m/s, pressing 4 cm
/// into it at the deepest, and up and forward again through the air.
fn stroke(tick: u32) -> [[f32; 3]; 2] {
    let angle = (tick % 36) as f32 / 36.0 * std::f32::consts::TAU;
    let (y, z) = (-0.53 - 0.12 * angle.sin(), -0.25 - 0.27 * angle.cos());
    [[-0.3, y, z], [0.3, y, z]]
}

#[test]
fn pulling_its_hands_back_along_the_ground_sends_an_ape_forward_stroke_after_stroke() {
    let physics = Physics::new(&flat_world()).unwrap();
    let mut character = reaching([0.0, APE_CENTRE + CONTROLLER_OFFSET, 0.0], stroke(0));
    let mut fastest: f32 = 0.0;
    for tick in 0..360 {
        step(&physics, &mut character, stroke(tick));
        fastest = fastest.max(character.knock[0].hypot(character.knock[1]));
    }
    let [x, y, z] = character.position;
    assert!(z < -4.0, "ten strokes took it {} m forward", -z);
    assert!(x.abs() < 0.05, "straight: {x}");
    assert!(y < 1.5, "along the ground, not up into the sky: {y}");
    assert!(fastest > 2.0 && fastest <= APE_MAX_SPEED + 1e-3, "{fastest}");
}

#[test]
fn a_hand_on_top_of_a_wall_holds_an_ape_up_and_pulling_down_on_it_raises_the_ape() {
    let physics = Physics::new(&world_with_wall()).unwrap();
    // Beside the wall, in the air, the right hand out over its top, which is at y = 2.
    let hands = |y: f32| [SIDES[0], [0.75, y, 0.0]];
    let mut character = reaching([4.55, 1.6, 0.0], hands(0.7));
    for _ in 0..90 {
        step(&physics, &mut character, hands(0.7));
    }
    assert_eq!(touching(&character), REACH_RIGHT);
    assert!(!character.grounded);
    let hung = character.position[1];
    assert!((hung - (2.0 + APE_HAND_RADIUS - 0.7)).abs() < 0.03, "hanging by the hand: {hung}");
    assert!(character.vy.abs() < 0.05, "still: {}", character.vy);
    // Pulling the hand down 0.5 m in half a second raises the body as far.
    for tick in 1..=30 {
        step(&physics, &mut character, hands(0.7 - 0.5 * tick as f32 / 30.0));
    }
    assert!((character.position[1] - hung - 0.5).abs() < 0.03, "{}", character.position[1] - hung);
    assert!((character.position[0] - 4.55).abs() < 0.03, "straight up: {}", character.position[0]);
    // Lifting the hand off the wall and drawing it in drops the ape.
    for _ in 0..90 {
        step(&physics, &mut character, [SIDES[0], [0.35, 0.5, 0.0]]);
    }
    assert!(character.grounded && touching(&character) == 0, "{:?}", character.position);
}

#[test]
fn a_hand_pushed_at_a_wall_does_not_go_through_it_and_pushes_the_ape_away() {
    let physics = Physics::new(&world_with_wall()).unwrap();
    let mut character = ape([4.3, APE_CENTRE + CONTROLLER_OFFSET, 0.0]);
    // The wall's face is 0.7 m to the right. The right hand goes out towards it and on, 1 m in a second.
    for tick in 1..=60 {
        step(&physics, &mut character, [SIDES[0], [0.3 + tick as f32 / 60.0, 0.1, 0.0]]);
    }
    let [reach_x, ..] = character.ape.unwrap().reach[1];
    let hand = character.position[0] + reach_x;
    assert!(hand <= 5.0 - APE_HAND_RADIUS + 1e-3, "the hand is outside the wall: {hand}");
    assert!(character.position[0] < 3.85, "and the body went the other way: {}", character.position[0]);
}

#[test]
fn a_soldier_put_on_its_hands_keeps_its_feet_where_they_were_and_gets_them_back_when_that_ends() {
    let physics = Physics::new(&flat_world()).unwrap();
    let mut character = Character { position: [0.0, crate::STANDING_Y, 0.0], grounded: true, skis: true, ..Default::default() };
    let feet = character.position[1] - STAND_CENTRE;
    assert!(physics.become_ape(&mut character, &InputFrame::default()));
    assert!((character.position[1] - APE_CENTRE - feet).abs() < 1e-5);
    assert!(!character.skis, "an ape wears no skis");
    assert!(!physics.become_ape(&mut character, &InputFrame::default()), "it is on them already");
    for _ in 0..30 {
        step(&physics, &mut character, SIDES);
    }
    character.end_ape();
    assert!(character.ape.is_none());
    assert!((character.position[1] - STAND_CENTRE - feet).abs() < 0.03, "{:?}", character.position);
    let mut prone = Character { position: [0.0, PRONE_CENTRE, 0.0], prone: true, ..Default::default() };
    assert!(!physics.become_ape(&mut prone, &InputFrame::default()), "not lying down");
    let mut gliding = Character { position: [0.0, 50.0, 0.0], chute: true, ..Default::default() };
    assert!(!physics.become_ape(&mut gliding, &InputFrame::default()), "not under a canopy");
}

#[test]
fn a_hand_asked_to_jump_from_one_place_to_another_follows_no_faster_than_a_hand_can_go() {
    let physics = Physics::new(&flat_world()).unwrap();
    let mut character = ape([0.0, 5.0, 0.0]);
    step(&physics, &mut character, [SIDES[0], [0.35, 0.8, 0.0]]);
    let [_, right] = character.ape.unwrap().reach;
    assert!((right[1] - (SIDES[1][1] + APE_HAND_SPEED * TICK_DT)).abs() < 1e-4, "{right:?}");
}

#[test]
fn a_hand_that_grips_a_wall_holds_an_ape_to_it_and_pulling_down_climbs_until_it_lets_go() {
    let physics = Physics::new(&world_with_wall()).unwrap();
    let grip = |character: &mut Character, hands: [[f32; 3]; 2], buttons: u32| {
        physics.move_character(character, &InputFrame { hands: Some(to_wire(hands)), buttons, ..Default::default() }, TICK_DT);
    };
    // Sat beside the wall, whose face is at x = 5, the right hand out by the face, 1.25 m up it.
    let hands = |y: f32| [SIDES[0], [0.6, y, 0.0]];
    let mut character = reaching([4.3, APE_CENTRE + CONTROLLER_OFFSET, 0.0], hands(0.6));
    for _ in 0..10 {
        grip(&mut character, hands(0.6), BUTTON_GRAB_RIGHT);
    }
    assert_eq!(touching(&character), REACH_RIGHT, "it took hold of the face without being pushed into it");
    // The hand drawn down 0.8 m in a second, and a little away from the wall, lifts the body as far.
    let sat = character.position[1];
    for tick in 1..=60 {
        let down = tick as f32 / 60.0;
        grip(&mut character, [SIDES[0], [0.6 - 0.1 * down, 0.6 - 0.8 * down, 0.0]], BUTTON_GRAB_RIGHT);
    }
    assert_eq!(touching(&character), REACH_RIGHT, "still holding, though pulled away from the face");
    assert!((character.position[1] - sat - 0.8).abs() < 0.03, "climbed {}", character.position[1] - sat);
    for _ in 0..30 {
        grip(&mut character, [SIDES[0], [0.5, -0.2, 0.0]], BUTTON_GRAB_RIGHT);
    }
    assert!(!character.grounded && character.vy.abs() < 0.05, "it hangs there: {:?}", character.position);
    // Opening the hand drops it.
    for _ in 0..90 {
        grip(&mut character, [SIDES[0], [0.5, -0.2, 0.0]], 0);
    }
    assert!(character.grounded && touching(&character) == 0, "{:?}", character.position);
}

#[test]
fn a_blasted_ape_is_knocked_down_flies_limp_without_holding_and_gets_back_on_its_hands() {
    let physics = Physics::new(&flat_world()).unwrap();
    // On the ground with both hands down on it.
    let down = [[-0.35, -0.7, -0.2], [0.35, -0.7, -0.2]];
    let mut character = reaching([0.0, APE_CENTRE, 0.0], down);
    for _ in 0..10 {
        step(&physics, &mut character, down);
    }
    assert_ne!(touching(&character), 0, "its hands are on the ground before the blast");
    // A blast throws it as `combat` throws a soldier, and knocks it down.
    character.knock = [8.0, 0.0];
    character.vy = 5.0;
    character.grounded = false;
    physics.knock_down(&mut character, 40);
    let mut fastest: f32 = 0.0;
    let mut airborne = 0;
    let mut ticks = 0;
    while character.down > 0 && ticks < 600 {
        step(&physics, &mut character, down);
        assert_eq!(touching(&character), 0, "a knocked-down ape's hands hold nothing");
        fastest = fastest.max(character.knock[0].hypot(character.knock[1]));
        airborne += u32::from(!character.grounded);
        ticks += 1;
    }
    assert_eq!(character.down, 0, "the knockdown wears off");
    assert!(fastest <= 8.0 + 1e-3, "thrown no faster than the blast threw it: {fastest}");
    assert!(airborne > 10, "it flew a while: {airborne} ticks");
    assert!(character.position[0] > 3.0, "and was carried along the throw: {:?}", character.position);
    // Up again, its hands take hold of the ground as before.
    let mut held = false;
    for _ in 0..20 {
        step(&physics, &mut character, down);
        held |= touching(&character) != 0;
    }
    assert!(held, "back on its hands: {character:?}");
}

#[test]
fn an_ape_lands_hard_on_its_body_or_its_open_hands_and_a_grip_saves_it() {
    let physics = Physics::new(&flat_world()).unwrap();
    // What a drop from `height` onto hands held at `hands`, gripping or not, takes.
    let drop = |height: f32, hands: [[f32; 3]; 2], buttons: u32| {
        let mut character = reaching([0.0, height + APE_CENTRE, 0.0], hands);
        let input = InputFrame { hands: Some(to_wire(hands)), buttons, ..Default::default() };
        (0..4 * TICK_RATE).map(|_| physics.move_character_scaled(&mut character, &input, TICK_DT, 1.0, false)).sum::<f32>()
    };
    let under = [[-0.3, -1.1, -0.3], [0.3, -1.1, -0.3]];
    assert_eq!(drop(5.0, SIDES, 0), 0.0);
    assert!(drop(20.0, SIDES, 0) > 0.1, "on its body: {}", drop(20.0, SIDES, 0));
    assert!(drop(20.0, under, 0) > 0.1, "on its hands: {}", drop(20.0, under, 0));
    assert_eq!(drop(20.0, under, BUTTON_GRAB_LEFT | BUTTON_GRAB_RIGHT), 0.0, "it caught itself");
}
