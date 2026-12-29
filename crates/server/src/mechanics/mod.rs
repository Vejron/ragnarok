//! Game mechanics are small modules that hook into the game loop. Adding a feature (vehicles,
//! pickups, game modes) means adding a `Mechanic`, not editing the loop.

pub(crate) mod aid;
pub(crate) mod airdrop;
mod apron;
mod armor;
mod backpack;
mod bots;
mod breath;
mod building;
mod carry;
mod carwash;
mod civilians;
mod buses;
mod combat;
mod dealers;
mod deliveries;
mod drones;
mod emergency;
pub(crate) mod faint;
mod gates;
mod ghosts;
mod disc_golf;
mod golf;
mod gunnery;
mod life;
mod folding;
mod lifts;
mod mend;
mod movement;
mod npcs;
mod pickups;
mod projectiles;
mod scores;
mod spawn;
mod stats;
mod steering;
mod structure;
mod submarines;
mod tearing;
mod titans;
mod traffic;
pub(crate) mod vehicles;
mod wildlife;
mod wounds;
mod zombies;

pub use breath::Breath;
pub use carwash::Carwash;
pub use dealers::Dealers;
pub use civilians::{CIVILIAN_SLANT, Civilian, Civilians, is_noncombatant};
pub use buses::{Bus, BusCall, BusDriver, Buses};
pub use bots::{Bots, Course, DRIVER, Flight, GUNNER, Mission, Operator, Run, Screen, Sortie, Stage, Task, Toss, disarmed, glide, gunner_of, gunner_seat, lobs, nearest_waypoint, road_route, skids_over};
pub use combat::{Combat, armoured, bearing, position_of};
#[cfg(test)]
pub use combat::{cook_off, damage_object, damage_vehicle};
#[cfg(test)]
pub(crate) use combat::CARVE_REACH;
pub(crate) use backpack::{carries, lying as backpack_lying};
pub use armor::ArmorHit;
pub use backpack::{Backpack, BackpackState};
pub(crate) use deliveries::{carries_parcel, lying as parcels_lying};
pub use deliveries::{Deliveries, DeliveryState};
pub use drones::Drones;
pub use gates::Gates;
pub use ghosts::{Ghost, Ghosts, shown as ghost_shown};
pub use disc_golf::DiscGolf;
pub use golf::Golf;
pub use gunnery::Gunnery;
pub use life::{Life, record_trails};
pub use lifts::Lifts;
pub use aid::Aid;
pub use apron::Apron;
pub use mend::Mend;
pub use wounds::{Struck, torn};
pub use movement::Movement;
pub use tearing::Tearing;
pub use npcs::{Npcs, calling};
pub use pickups::Pickups;
pub(crate) use pickups::lying as pickups_lying;
pub use scores::Scores;
pub use stats::{Account, Statistics, credit};
pub use spawn::{Spawn, usable as spawn_usable};
pub use structure::Structure;
pub use submarines::{Sub, Submarines};
pub use titans::{Head as TitanHead, Titans, held_in as held_in_fist};
pub use emergency::{Emergency, EmergencyCall, MEDIC_KIND, Medic, OFFICER_KIND, Officer, TEAM_SERVICES, officer_loadout, wanted_byte};
pub use traffic::{Driver, Fleet, Traffic, TrafficCall, seat_crew};
pub(crate) use traffic::{Graph, road_graph, road_way};
pub use armor::disabled;
pub use steering::Felt;
pub use steering::manoeuvre::{Move, Search as Turning};
pub use vehicles::{Vehicles, add_tank, alight, park, take_home, remove_vehicle, seat, step_byte};
pub use wildlife::{Wildlife, fell, grazing};
pub use zombies::{Zombie, Zombies, clawing, is_zombie, rising, start_rising};
pub(crate) use bots::{darkness, in_the_open};
pub(crate) use life::{Harm, damage_entity, open_ground};

use crate::game::World;

/// Whether player `id` is a person: not a bot, a zombie or a civilian (a bus driver, an officer and
/// a medic among them).
pub(crate) fn human(world: &World, id: u32) -> bool {
    !world.entities.has::<crate::game::Bot>(id) && !is_noncombatant(world, id) && !is_zombie(world, id)
}

/// How many ticks player `id` lies there once landed, thrown at `power` m/s (`Physics::knock_down`), or
/// none if that leaves them on their feet: a bot or a civilian longer the harder it was, while a person
/// gets up as soon as they have come to rest (SOLDIER.md#knockdown).
pub(crate) fn lies_for(world: &World, id: u32, power: f32) -> u8 {
    let ticks = shared::movement::knockdown_ticks(power);
    if human(world, id) { ticks.min(shared::consts::KNOCKDOWN_SETTLE_TICKS) } else { ticks }
}

pub trait Mechanic: Send {
    /// Its name, for timings and logs.
    fn name(&self) -> &'static str {
        let path = std::any::type_name::<Self>();
        path.rsplit("::").next().unwrap_or(path)
    }
    /// The room was just created, before any player joined.
    fn on_start(&mut self, _world: &mut World) {}
    /// A player entity was just created (at the origin, with no input yet).
    fn on_join(&mut self, _world: &mut World, _id: u32) {}
    /// A player entity is about to be removed.
    fn on_leave(&mut self, _world: &mut World, _id: u32) {}
    /// One fixed simulation tick. Each player's input for this tick is already in `Player::input`.
    fn on_tick(&mut self, _world: &mut World, _dt: f32) {}
    /// The reactions it needs run the moment something is hurt or dies (see `crate::events::Hooks`).
    fn hooks(&self, _hooks: &mut crate::events::Hooks) {}
    /// After every mechanic's tick and the scenario's: what this tick's events say happened
    /// (`World::happened`), for a mechanic that answers it, before the players are told.
    fn react(&mut self, _world: &mut World) {}
    /// Itself, for a test that looks inside it (`Game::mechanic`).
    #[cfg(test)]
    fn inside(&self) -> Option<&dyn std::any::Any> {
        None
    }
    /// Itself, for a test that reaches into it (`Game::with_mechanic`).
    #[cfg(test)]
    fn inside_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        None
    }
}

/// Registers the components mechanics own with the room's ECS world (see `entities`).
pub fn register_components(ecs: &mut bevy_ecs::world::World) {
    ecs.register_component::<npcs::Wander>();
    ecs.register_component::<wildlife::Wild>();
    ecs.register_component::<wildlife::Fell>();
    ecs.register_component::<pickups::Pickup>();
    ecs.register_component::<crate::game::Vehicle>();
    ecs.register_component::<crate::game::Mounts>();
    ecs.register_component::<crate::game::Drone>();
    ecs.register_component::<crate::game::Wreck>();
    ecs.register_component::<crate::game::Doomed>();
    ecs.register_component::<crate::game::Burning>();
    ecs.register_component::<crate::game::Seats>();
    ecs.register_component::<crate::game::Autopilot>();
    ecs.register_component::<traffic::TrafficCar>();
    ecs.register_component::<traffic::Abandoned>();
    ecs.register_component::<dealers::Bought>();
    ecs.register_component::<airdrop::Load>();
    ecs.register_component::<airdrop::Canopy>();
    ecs.register_component::<crate::battle::Enlisted>();
    ecs.register_component::<crate::battle::Spotted>();
    ecs.register_component::<traffic::Driver>();
    ecs.register_component::<vehicles::Stepping>();
    ecs.register_component::<crate::game::Player>();
    ecs.register_component::<crate::game::Bot>();
    ecs.register_component::<zombies::Zombie>();
    ecs.register_component::<civilians::Civilian>();
    ecs.register_component::<emergency::Medic>();
    ecs.register_component::<emergency::Officer>();
    ecs.register_component::<emergency::Wanted>();
    ecs.register_component::<ghosts::Ghost>();
    ecs.register_component::<wounds::Torn>();
    ecs.register_component::<faint::Unconscious>();
    ecs.register_component::<wounds::Struck>();
    ecs.register_component::<backpack::Carry>();
    ecs.register_component::<backpack::Lying>();
    ecs.register_component::<deliveries::Parcel>();
    ecs.register_component::<deliveries::LyingParcel>();
    projectiles::register(ecs);
    golf::register(ecs);
    disc_golf::register(ecs);
}

/// The mechanics a room runs, in tick order. `Titans` goes before `Lifts` and `Vehicles`, so that whoever
/// a fist holds boards nothing.
///
/// More on the order: `Bots` and `Zombies` go first: they write their input, which
/// everything after reads as it reads anyone's, and `Emergency` and `Buses` likewise for their people. `Emergency` goes before `Civilians`,
/// which keeps down those it has said an ambulance is coming for. `Airdrop` goes before `Vehicles`, which carries along what it has in the hold. `Traffic` goes before
/// `Vehicles`, which steps the cars it places and drives (and `Folding` just before it, so a machine that folds is driven in its new form the same tick), and `Carwash` after it heals what that drove out of a wash. `Life` brings the dead back before `Npcs` and `Wildlife` move them.
/// `Ghosts` goes before `Movement`, so that a ghost that starts taking shape is not flown that tick.
pub fn default_mechanics() -> Vec<Box<dyn Mechanic>> {
    vec![Box::<Bots>::default(), Box::<Zombies>::default(), Box::<Emergency>::default(), Box::<Civilians>::default(), Box::<Buses>::default(), Box::new(Spawn), Box::<Titans>::default(), Box::<Lifts>::default(), Box::new(Pickups), Box::new(Submarines), Box::new(Drones), Box::new(Gates::seated()), Box::<Traffic>::default(), Box::new(folding::Folding), Box::new(airdrop::Airdrop), Box::new(Vehicles), Box::<Carwash>::default(), Box::<Dealers>::default(), Box::<Gates>::default(), Box::new(Gunnery), Box::new(Ghosts), Box::new(Movement), Box::<Tearing>::default(), Box::new(Breath), Box::<Mend>::default(), Box::new(Apron), Box::<Aid>::default(), Box::new(faint::Faint), Box::new(Backpack), Box::new(Deliveries), Box::new(Life), Box::new(Npcs), Box::<Wildlife>::default(), Box::new(Combat), Box::new(Golf), Box::<DiscGolf>::default(), Box::new(Structure), Box::new(Scores), Box::new(Statistics)]
}

/// What a tap on player `id`'s phone asks: to buy a vehicle at the dealer they stand by
/// (`PHONE_ORDER`, GAME-MODES.md#vehicle-dealers), or something of the delivery board.
pub(crate) fn phone(world: &mut crate::game::World, id: u32, phone: shared::protocol::Phone) {
    if phone.action == shared::consts::PHONE_ORDER {
        if let Ok(kind) = u8::try_from(phone.job) {
            dealers::order(world, id, kind);
        }
    } else {
        deliveries::act(world, id, phone);
    }
}

/// What tests outside the mechanics reach in for: setting up a busy room without playing it.
#[cfg(test)]
pub(crate) mod for_tests {
    pub use super::life::{Harm, damage_entity};
    pub use super::combat::spares;
    pub use super::vehicles::board;
    pub use super::drones::launch as launch_drone;
    pub use super::projectiles::{Flying, grenades_left};

    /// A house 8 m tall over each `[min x, min z, max x, max z]`, metres, on ground at 0.
    pub fn houses(over: &[[i32; 4]]) -> shared::world::CollisionMesh {
        let mut mesh = shared::world::CollisionMesh::default();
        for &[x0, z0, x1, z1] in over {
            let first = mesh.vertices.len() as u32;
            for y in [0, 8] {
                mesh.vertices.extend([[x0, y, z0], [x1, y, z0], [x1, y, z1], [x0, y, z1]].map(|corner| corner.map(|v| v * 100)));
            }
            let sides = [[0, 1, 5], [0, 5, 4], [1, 2, 6], [1, 6, 5], [2, 3, 7], [2, 7, 6], [3, 0, 4], [3, 4, 7], [4, 5, 6], [4, 6, 7]];
            mesh.triangles.extend(sides.map(|corners| corners.map(|corner| corner + first)));
        }
        mesh
    }

    /// Takes `amount` off the part in `slot` of vehicle `vid`, by `attacker` if anyone, as a hit on it does.
    pub fn hit_part(world: &mut crate::game::World, vid: u32, slot: usize, amount: f32, attacker: Option<u32>) {
        super::armor::hit_part(world, vid, slot, amount, attacker, false);
        super::combat::part_struck(world, vid, amount as u8, attacker, [0.0; 3]);
    }

    /// Kills soldier `id`, by nobody's hand.
    pub fn kill(world: &mut crate::game::World, id: u32) {
        use super::life::{Harm, damage_entity};
        use shared::consts::PLAYER_MAX_HP;
        use shared::protocol::{PART_BRAIN, WEAPON_RIFLE};
        assert!(damage_entity(world, id, Harm::new(PLAYER_MAX_HP, None, WEAPON_RIFLE).through(PART_BRAIN)));
    }

    pub fn add_vehicle(world: &mut crate::game::World, kind: u8, position: [f32; 3], yaw: f32) -> u32 {
        super::vehicles::add_vehicle(world, kind, position, yaw)
    }

    /// What the map editor would place for a test world with one road along X: `kinds` parked on its
    /// `spawns`, facing along the road, in the order given. The first two spawns are the far ends of the
    /// road, where planes stand with the whole road to take off along; every other kind takes the spawns
    /// from the seventh on (players start on the first six), then the third to the sixth.
    pub fn parked(spawns: &[[i32; 2]], kinds: &[u8]) -> Vec<shared::world::PlacedVehicle> {
        let mut ends = spawns[..2].iter().zip([-std::f32::consts::FRAC_PI_2, std::f32::consts::FRAC_PI_2]);
        let mut middle = spawns[6..].iter().chain(spawns[2..6].iter().rev());
        kinds
            .iter()
            .map(|&kind| {
                if kind == shared::protocol::KIND_PLANE {
                    let (&at, yaw) = ends.next().expect("two planes at most");
                    shared::world::PlacedVehicle { kind, at, yaw }
                } else {
                    let &at = middle.next().expect("a spawn for every vehicle");
                    shared::world::PlacedVehicle { kind, at, yaw: -std::f32::consts::FRAC_PI_2 }
                }
            })
            .collect()
    }
}
