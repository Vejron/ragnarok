//! What a battle does for the people in it (GAME-MODES.md#people-in-it): the bots are many and shoot well, so
//! whoever is not one takes less harm from them, and is noticed, aimed at and fired at with more patience.
//! Only bots' fire is softened, and only for people and the vehicles they are in: bots fight each other, and
//! people each other, as anywhere. The transport plane that brings an air drop is spared as if a person were in it, and so are
//! the vehicles it drops until they stand, on either side: they come in low and slowly over the front, and people are to be the ones who
//! shoot them down.

use crate::game::{Bot, Player, Seats, Vehicle, World};
use crate::mechanics::{Task, airdrop, human};
use shared::vehicles::vehicle_def;

/// How much of a bot's harm to a person's vehicle, its turret and its parts is done, to anyone shut in there with them, and to
/// a person in the open. With 0.4 for those shut in, one shell can kill them. A round's is less: its harm grows again by what it
/// goes through (`shared::anatomy`), and bots aim for the chest.
const VEHICLE: f32 = 0.7;
const SHUT_IN: f32 = 0.38;
const IN_THE_OPEN: f32 = 0.67;
const SHOT: f32 = 0.25;
/// Their ammunition goes off only once the hull has no more than this share of its health left.
const COOKS_OFF_BELOW: f32 = 0.5;
/// Their burning fuel goes out by itself after this long, seconds.
pub const BURNS_FOR: f32 = 6.0;

/// It takes a gunner this long to notice a person's vehicle this near, seconds and metres, and that far off...
const NOTICED_IN: [f32; 2] = [1.0, 4.0];
const NOTICED_FROM: [f32; 2] = [60.0, 250.0];
/// ...this many times longer further than this off where its gun points, radians, and this many times quicker if they have just fired.
const OUT_OF_VIEW: f32 = 1.5;
const VIEW: f32 = 1.05;
const GIVEN_AWAY: f32 = 3.0;
/// No more gunners and soldiers with a Carl Gustaf than this fire at one person's vehicle.
pub const GUNS_ON_ONE: usize = 2;
/// The first shells, bursts and rockets go this wide of its middle, metres: past its side, however it stands.
pub const WIDE: [f32; 2] = [7.0, 4.5];

/// Whether `id` is a person in a battle.
pub fn person(world: &World, id: u32) -> bool {
    world.battle.is_some() && human(world, id)
}

/// Whether vehicle `vid` has a person in it, in a battle, or is out with an air drop or still in the air as part of one.
pub fn favoured(world: &World, vid: u32) -> bool {
    let drops = |rider: u32| world.entities.get::<Bot>(rider).and_then(|bot| bot.mission).is_some_and(|mission| matches!(mission.task, Task::Drops(_)));
    world.battle.is_some() && (airdrop::in_the_air(world, vid) || world.entities.get::<Seats>(vid).is_some_and(|seats| seats.riders().any(|rider| human(world, rider) || drops(rider))))
}

fn by_bot(world: &World, attacker: Option<u32>) -> bool {
    world.battle.is_some() && attacker.is_some_and(|id| world.entities.has::<Bot>(id))
}

/// How much of what `attacker` does to vehicle `vid` is done.
pub fn share_of_vehicle(world: &World, vid: u32, attacker: Option<u32>) -> f32 {
    if by_bot(world, attacker) && favoured(world, vid) { VEHICLE } else { 1.0 }
}

/// How much of what `attacker` does to `id`, a soldier, is done, by a `round` that finds them or anything else.
pub fn share_of_soldier(world: &World, id: u32, attacker: Option<u32>, round: bool) -> f32 {
    if !by_bot(world, attacker) {
        return 1.0;
    }
    let ridden = world.entities.get::<Player>(id).and_then(|player| player.seat).filter(|seat| !seat.remote).map(|seat| seat.vehicle);
    match ridden.filter(|&vid| world.entities.get::<Vehicle>(vid).is_some_and(|vehicle| vehicle_def(vehicle.kind).crew.shut())) {
        Some(vid) if favoured(world, vid) => SHUT_IN,
        _ if person(world, id) => if round { SHOT } else { IN_THE_OPEN },
        _ => 1.0,
    }
}

/// `amount` less what is not done of it; what does any harm does some.
pub fn softened(amount: u8, share: f32) -> u8 {
    if share >= 1.0 || amount == 0 { amount } else { ((f32::from(amount) * share).round() as u8).max(1) }
}

/// Whether the ammunition of vehicle `vid` is safe from `attacker` yet.
pub fn ammunition_holds(world: &World, vid: u32, attacker: Option<u32>) -> bool {
    share_of_vehicle(world, vid, attacker) < 1.0 && world.entities.get::<crate::entities::Health>(vid).is_some_and(|health| f32::from(health.hp) > f32::from(health.max) * COOKS_OFF_BELOW)
}

/// How much of noticing a person's vehicle is done in a second, `distance` metres off and `aside` radians off where the gun points,
/// one that has `fired` just now or not.
pub fn notices(distance: f32, aside: f32, fired: bool) -> f32 {
    let far = ((distance - NOTICED_FROM[0]) / (NOTICED_FROM[1] - NOTICED_FROM[0])).clamp(0.0, 1.0);
    let takes = (NOTICED_IN[0] + (NOTICED_IN[1] - NOTICED_IN[0]) * far) * if aside.abs() > VIEW { OUT_OF_VIEW } else { 1.0 };
    (if fired { GIVEN_AWAY } else { 1.0 }) / takes
}
