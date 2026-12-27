//! Everything that flies: rockets, shells, bombs, grenades, eggs, flares and rifle rounds, as ECS
//! entities made of what they do rather than which they are.
//!
//! - How it moves: `Gravity`, a rocket `Motor`, a flare's `Sinks`.
//! - What meeting something does, one of: `Strikes` (bursts on what it meets, a shell through the
//!   armor it meets first), `Bounces` (a grenade or an egg), `Sticks` (a flare), `Rolls` (a golf
//!   ball), `Glides` (a disc golf disc) or `Round` (a gun's bullet, which hurts what it meets).
//! - What bursting does: `Burst`, absent for what only goes out.
//! - When it moves: at the end of `Combat`'s tick, the tick it is thrown or fired by hand, or with
//!   `GunStage` at the start of `Gunnery`'s, before the vehicle guns fire.
//!
//! `Projectile::kind` (`PROJECTILE_*`) is what the client draws; nothing here branches on it. A new
//! kind is a new prefab in `prefab`.

use shared::vec3;
use super::armor::{self, Outcome};
use super::combat::{Blast, Direct, Flight, Round as Damage, Struck, blast_at, land, strike};
use crate::entities::{Component, Transform, With};
use crate::game::{Player, Strike, World};
use shared::armor::Pen;
use shared::consts::*;
use shared::items::{Disc, disc, disc_of_projectile, FLARE_DRAG, FLARE_RADIUS, FLARE_SINK, Falloff, GRENADE_BLAST_RADIUS, GRENADE_BOUNCE, GRENADE_DAMAGE, GRENADE_FUSE_TICKS, GRENADE_KNOCK, GRENADE_RADIUS, MAX_GRENADES, def};
use shared::protocol::{PROJECTILE_AMV_BOMB, PROJECTILE_GOLF_BALL, PROJECTILE_BOMB, PROJECTILE_BULLET, PROJECTILE_CANNON, PROJECTILE_CANNON_AP, PROJECTILE_DISC_DRIVER, PROJECTILE_DISC_PUTTER, PROJECTILE_EGG, PROJECTILE_FLARE, PROJECTILE_GRENADE, PROJECTILE_HE, PROJECTILE_MORTAR, PROJECTILE_ROCKET, PROJECTILE_ROTARY, PROJECTILE_SHELL, PROJECTILE_SMOKE, PROJECTILE_TORPEDO, ShotEvent, WEAPON_AP, WEAPON_AUTOCANNON, WEAPON_BOMB, WEAPON_BULLET, WEAPON_EGG, WEAPON_GRENADE, WEAPON_MORTAR, WEAPON_RIFLE, WEAPON_ROCKET, WEAPON_ROTARY, WEAPON_SHELL, WEAPON_SPLASH, WEAPON_TORPEDO};
use shared::quant::to_cm;
use std::collections::BTreeMap;

/// What every projectile has: its kind as the client draws it, who fired it (credited with what it
/// does), the vehicle it left (which it flies through; 0 for none) and the ticks it has left.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Projectile {
    pub kind: u8,
    pub owner: u32,
    pub source: u32,
    pub ttl: u32,
}

/// m/s.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Velocity(pub [f32; 3]);

/// Falls, at this share of `GRAVITY`.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Gravity(pub f32);

/// A rocket motor: pushes along the heading by `accel` m/s² up to `top` m/s.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Motor {
    pub accel: f32,
    pub top: f32,
}

/// Coming down, it is held back: horizontal speed fades at `drag` per second and the fall is at most
/// `max_sink` m/s. A flare under its little chute.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Sinks {
    pub drag: f32,
    pub max_sink: f32,
}

/// Bursts on the first thing it meets, or where it is when its time runs out. `bodies`: soldiers and
/// creatures in its path stop it too. `armor`: a vehicle it meets first judges it (`armor::armor_of`), and may turn
/// it away. `lost_below`: under `KILL_Y` it is simply gone.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Strikes {
    pub bodies: bool,
    pub armor: bool,
    pub lost_below: bool,
}

/// A rocket with a shaped charge (a Carl Gustaf's): it strikes through a vehicle's armour with its
/// launcher's `Pen` (`Strikes::armor`), where a plain rocket bursts on whatever it meets.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Shaped(pub Pen);

/// Bounces off what it meets, keeping `keep` of its speed, as a ball of `radius` metres; bursts when
/// its time runs out or it falls out of the world, or at once if it lands faster than `smash` m/s.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Bounces {
    pub radius: f32,
    pub keep: f32,
    pub smash: Option<f32>,
}

/// A golf ball of `radius` metres: bounces off what it meets, rolls along the ground as the course's
/// surface there lets it (`shared::golf::Course::roll_at`), and rests where it stops until a club
/// strikes it again. It goes when its time runs out, into open water or out of the world.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Rolls {
    pub radius: f32,
}

/// A golf ball's sidespin: in the air it is pulled to the right of where it flies, by this much (1/s)
/// of its speed; to the left if negative.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Spin(pub f32);

/// A disc golf disc: it flies as `shared::disc_golf::step` says its `disc` does, bent by how it was let
/// go (`curve`, a hyzer below zero and an anhyzer above), and lies where it comes to rest until it is
/// thrown again (`DiscGolf`). It goes when its time runs out, into open water or out of the world.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Glides {
    pub disc: Disc,
    pub curve: f32,
    /// Mishit: it wobbles and falls short.
    pub wobbling: bool,
    /// It has met a trunk, a wall or a basket's chains at speed: it only falls now.
    pub tumbling: bool,
}

/// Of a golf ball's spin, what it keeps each tick it is on the ground.
const SPIN_KEPT: f32 = 0.3;

/// Stops where it meets something, as a ball of `radius` metres, and stays there until it goes out.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Sticks {
    pub radius: f32,
}

/// A gun's round: which gun (`ITEM_*`, for its damage and falloff), how many ticks back its shooter saw
/// the world (so it meets soldiers where they were in the picture it was aimed in), and how far it has
/// flown, which its damage falls off with.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Round {
    pub item: u8,
    pub back: u32,
    pub flown: f32,
}

/// A mounted machine gun's round (`Fire::Bullet`), besides its `Round`: it hurts by the gun's own
/// numbers rather than an item's, with no falloff, and where it strikes is announced as the vehicle's.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct MountRound(pub Damage);

/// What bursting does: a blast of `radius` metres for `damage` and `knock`, shown and credited as
/// `weapon`. `upward` throws things up rather than along the way it was going (a grenade's).
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Burst {
    pub weapon: u8,
    pub radius: f32,
    pub damage: f32,
    pub knock: f32,
    pub upward: bool,
    /// The crater it digs where it bursts on the ground: radius and depth, metres; zero for none.
    pub crater: [f32; 2],
    /// The knock it gives a vehicle it strikes, where it strikes it, m/s (`Physics::strike_car`); zero
    /// for none.
    pub hit_knock: f32,
    /// How far round where it strikes a wall a solid shot punches it out, metres, whatever its blast
    /// bites; zero for none.
    pub hole: f32,
    /// A solid shot with only a little charge: its crater is thrown earth, with nothing burnt.
    pub solid: bool,
}

/// Moves at the start of `Gunnery`'s tick rather than at the end of `Combat`'s.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct GunStage;

/// Which projectiles a pass moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// Those with `GunStage`, at the start of `Gunnery`'s tick.
    Guns,
    /// The rest, at the end of `Combat`'s tick.
    Hands,
}

pub fn register(ecs: &mut bevy_ecs::world::World) {
    ecs.register_component::<Projectile>();
    ecs.register_component::<Velocity>();
    ecs.register_component::<Gravity>();
    ecs.register_component::<Motor>();
    ecs.register_component::<Sinks>();
    ecs.register_component::<Strikes>();
    ecs.register_component::<Bounces>();
    ecs.register_component::<Sticks>();
    ecs.register_component::<Rolls>();
    ecs.register_component::<Spin>();
    ecs.register_component::<Glides>();
    ecs.register_component::<Round>();
    ecs.register_component::<MountRound>();
    ecs.register_component::<Burst>();
    ecs.register_component::<GunStage>();
}

/// A projectile as it is launched, and as it is seen in flight (`World::in_flight`). `back` and `flown`
/// are a round's (`PROJECTILE_BULLET`), zero for anything else; so is `item` once it flies, though a
/// launcher's rocket is launched with its item, whose damage its blast takes (`burst_for`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flying {
    pub kind: u8,
    pub owner: u32,
    pub source: u32,
    pub position: [f32; 3],
    pub velocity: [f32; 3],
    pub ttl: u32,
    pub item: u8,
    pub back: u32,
    pub flown: f32,
    /// A mounted gun's round: what it does, in place of its item's ([`MountRound`]).
    pub hits: Option<Damage>,
}

impl Flying {
    /// A projectile of `kind` that `owner` set off from `position`, going for `ttl` ticks, from no
    /// vehicle, of no item and with nothing rewound or flown yet.
    pub fn new(kind: u8, owner: u32, position: [f32; 3], velocity: [f32; 3], ttl: u32) -> Self {
        Flying { kind, owner, source: 0, position, velocity, ttl, item: 0, back: 0, flown: 0.0, hits: None }
    }

    /// The same, fired from aboard vehicle `source`.
    pub fn aboard(self, source: u32) -> Self {
        Flying { source, ..self }
    }

    /// The same, of `item`.
    pub fn of(self, item: u8) -> Self {
        Flying { item, ..self }
    }

    /// The same, aimed at the world as it was `back` ticks ago.
    pub fn rewound(self, back: u32) -> Self {
        Flying { back, ..self }
    }

    /// The same, a mounted gun's round that does what `round` says.
    pub fn hitting(self, round: Damage) -> Self {
        Flying { hits: Some(round), ..self }
    }
}

const fn blast(weapon: u8, radius: f32, damage: f32, knock: f32) -> Burst {
    Burst { weapon, radius, damage, knock, upward: false, crater: [0.0, 0.0], hit_knock: 0.0, hole: 0.0, solid: false }
}

/// What a projectile of `kind` does when it bursts; `None` for one that only goes out.
pub fn burst_of(kind: u8) -> Option<Burst> {
    Some(match kind {
        PROJECTILE_ROCKET => Burst { crater: [CRATER_ROCKET_RADIUS, CRATER_ROCKET_DEPTH], hit_knock: ROCKET_HIT_KNOCK, ..blast(WEAPON_ROCKET, ROCKET_BLAST_RADIUS, ROCKET_DAMAGE, ROCKET_KNOCK) },
        PROJECTILE_SHELL => Burst { crater: [CRATER_AP_RADIUS, CRATER_AP_DEPTH], hit_knock: AP_HIT_KNOCK, solid: true, ..blast(WEAPON_AP, AP_BLAST_RADIUS, AP_BLAST_DAMAGE, AP_BLAST_KNOCK) },
        PROJECTILE_HE => Burst { crater: [CRATER_SHELL_RADIUS, CRATER_SHELL_DEPTH], hit_knock: SHELL_HIT_KNOCK, ..blast(WEAPON_SHELL, EXPLOSION_RADIUS, EXPLOSION_DAMAGE, EXPLOSION_KNOCK) },
        PROJECTILE_CANNON => Burst { crater: [CRATER_CANNON_RADIUS, CRATER_CANNON_DEPTH], hit_knock: CANNON_HIT_KNOCK, ..blast(WEAPON_AUTOCANNON, CANNON_RADIUS, CANNON_DAMAGE, CANNON_KNOCK) },
        // The armour-piercing autocannon round's small charge: about half a tank shell's.
        PROJECTILE_CANNON_AP => Burst { crater: [CRATER_AP_RADIUS / 2.0, CRATER_AP_DEPTH], hit_knock: CANNON_AP_HIT_KNOCK, hole: CANNON_AP_WALL_HOLE, solid: true, ..blast(WEAPON_AUTOCANNON, AP_BLAST_RADIUS / 2.0, AP_BLAST_DAMAGE / 2.0, AP_BLAST_KNOCK / 2.0) },
        PROJECTILE_BOMB => Burst { crater: [CRATER_BOMB_RADIUS, CRATER_BOMB_DEPTH], hit_knock: BOMB_HIT_KNOCK, ..blast(WEAPON_BOMB, BOMB_RADIUS, BOMB_DAMAGE, BOMB_KNOCK) },
        PROJECTILE_ROTARY => Burst { crater: TITAN_ROUND_CRATER, hit_knock: TITAN_ROUND_HIT_KNOCK, ..blast(WEAPON_ROTARY, TITAN_ROUND_RADIUS, TITAN_ROUND_DAMAGE, TITAN_ROUND_KNOCK) },
        PROJECTILE_MORTAR => Burst { crater: [CRATER_MORTAR_RADIUS, CRATER_MORTAR_DEPTH], hit_knock: MORTAR_HIT_KNOCK, ..blast(WEAPON_MORTAR, MORTAR_RADIUS, MORTAR_DAMAGE, MORTAR_KNOCK) },
        PROJECTILE_AMV_BOMB => Burst { crater: AMV_BOMB_CRATER, hit_knock: MORTAR_HIT_KNOCK, ..blast(WEAPON_MORTAR, AMV_BOMB_RADIUS, AMV_BOMB_DAMAGE, AMV_BOMB_KNOCK) },
        PROJECTILE_GRENADE => Burst { upward: true, crater: [CRATER_GRENADE_RADIUS, CRATER_GRENADE_DEPTH], ..blast(WEAPON_GRENADE, GRENADE_BLAST_RADIUS, GRENADE_DAMAGE, GRENADE_KNOCK) },
        PROJECTILE_EGG => Burst { upward: true, crater: [CRATER_EGG_RADIUS, CRATER_EGG_DEPTH], ..blast(WEAPON_EGG, HEN_EGG_BLAST_RADIUS, HEN_EGG_DAMAGE, HEN_EGG_KNOCK) },
        PROJECTILE_TORPEDO => Burst { crater: [CRATER_TORPEDO_RADIUS, CRATER_TORPEDO_DEPTH], hit_knock: TORPEDO_HIT_KNOCK, ..blast(WEAPON_TORPEDO, TORPEDO_BLAST_RADIUS, TORPEDO_DAMAGE, TORPEDO_KNOCK) },
        _ => return None,
    })
}

/// What a projectile of `kind` fired from `item` (or 0) does when it bursts: `burst_of`'s, with the
/// item's own damage when it has one (a Carl Gustaf's rocket hits harder than a helicopter's).
pub fn burst_for(kind: u8, item: u8) -> Option<Burst> {
    let burst = burst_of(kind)?;
    Some(match def(item) {
        Some(d) if d.damage > 0 => Burst { damage: f32::from(d.damage), ..burst },
        _ => burst,
    })
}

/// How much armour a projectile of `kind` goes through when it strikes (`Strikes::armor`): a gun's
/// armour-piercing shell, with a small charge that bursts behind the plate it gets through, and high
/// explosive, which goes through little but bursts big.
pub fn pen_of(kind: u8) -> Pen {
    match kind {
        PROJECTILE_SHELL => Pen::ap(90.0, 90.0, 1.0, 75.0),
        PROJECTILE_HE => Pen::he(15.0, 75.0),
        PROJECTILE_CANNON => Pen::he(20.0, 20.0),
        // A 40 mm armour-piercing round: through an IFV's or a tank's side, not a tank's front.
        PROJECTILE_CANNON_AP => Pen::ap(45.0, 35.0, 1.0, 40.0),
        PROJECTILE_BOMB => Pen::he(60.0, 250.0),
        PROJECTILE_MORTAR => Pen::he(15.0, 81.0),
        // A 120 mm bomb, but with a smaller charge than its size would say.
        PROJECTILE_AMV_BOMB => Pen::he(15.0, 120.0),
        // As big as a mortar bomb, and fired flat at its mark: a little more of it gets through.
        PROJECTILE_ROTARY => Pen::he(25.0, 81.0),
        // A shaped charge that goes through any tank's front (`Shaped`).
        PROJECTILE_TORPEDO => Pen::he(TORPEDO_PEN_MM, TORPEDO_CALIBRE),
        _ => Pen::NONE,
    }
}

/// Whether a projectile of `kind` that gets through a plate throws a fan of fragments off its inside. A
/// torpedo's jet is narrow: it burns through what is in its path and no more, so a Titan's engine, behind
/// its chest, outlasts a few of them.
fn spalls(kind: u8) -> bool {
    kind != PROJECTILE_TORPEDO
}

/// A vehicle gun's shell, bomb or mortar round: falls, and bursts on what it meets, through its armor.
const SHELL: Strikes = Strikes { bodies: true, armor: true, lost_below: true };

/// How a projectile of `kind` flies and what meeting something does, beyond where it is and how fast
/// it goes. Its `Burst` is `burst_of`'s.
fn prefab(kind: u8, round: Round, entity: &mut bevy_ecs::world::EntityWorldMut) {
    let burst = burst_for(kind, round.item);
    match kind {
        PROJECTILE_ROCKET => {
            let shaped = def(round.item).map(|item| item.pen).filter(|pen| pen.near > 0.0);
            entity.insert((Motor { accel: ROCKET_ACCEL, top: ROCKET_MAX_SPEED }, Strikes { bodies: true, armor: shaped.is_some(), lost_below: false }));
            if let Some(pen) = shaped {
                entity.insert(Shaped(pen));
            }
        }
        // A torpedo flies on its own drive as a rocket does, and goes off as a shaped charge on the plate it meets.
        PROJECTILE_TORPEDO => {
            entity.insert((Motor { accel: TORPEDO_ACCEL, top: TORPEDO_MAX_SPEED }, Strikes { bodies: true, armor: true, lost_below: false }, Shaped(pen_of(kind))));
        }
        PROJECTILE_SHELL | PROJECTILE_HE | PROJECTILE_CANNON | PROJECTILE_CANNON_AP | PROJECTILE_BOMB | PROJECTILE_MORTAR | PROJECTILE_AMV_BOMB | PROJECTILE_ROTARY => {
            entity.insert((Gravity(1.0), SHELL, GunStage));
        }
        PROJECTILE_GRENADE => {
            entity.insert((Gravity(1.0), GRENADE_BOUNCES));
        }
        PROJECTILE_EGG => {
            entity.insert((Gravity(1.0), Bounces { radius: HEN_EGG_RADIUS, keep: HEN_EGG_BOUNCE, smash: Some(HEN_EGG_SMASH_SPEED) }));
        }
        PROJECTILE_GOLF_BALL => {
            entity.insert((Gravity(GOLF_GRAVITY_SCALE), Rolls { radius: GOLF_BALL_RADIUS }));
        }
        PROJECTILE_DISC_DRIVER | PROJECTILE_DISC_PUTTER => {
            if let Some(disc) = disc(disc_of_projectile(kind)) {
                entity.insert(Glides { disc, curve: 0.0, wobbling: false, tumbling: false });
            }
        }
        PROJECTILE_FLARE => {
            entity.insert((Gravity(1.0), Sinks { drag: FLARE_DRAG, max_sink: FLARE_SINK }, Sticks { radius: FLARE_RADIUS }));
        }
        PROJECTILE_SMOKE => {
            entity.insert((Gravity(1.0), Sticks { radius: SMOKE_CANISTER_RADIUS }));
        }
        PROJECTILE_BULLET => {
            entity.insert((Gravity(BULLET_GRAVITY_SCALE), round));
        }
        _ => tracing::warn!(kind, "a projectile of no known kind does nothing"),
    }
    if let Some(burst) = burst {
        entity.insert(burst);
    }
}

/// Sets off what a projectile of `kind` from `owner`'s `item` (or 0) does when it bursts, at `point`
/// heading along `dir`, without it ever flying: one fired into a wall it starts against.
pub fn burst_at(world: &mut World, kind: u8, item: u8, owner: u32, point: [f32; 3], dir: [f32; 3]) {
    if let Some(burst) = burst_for(kind, item) {
        set_off(world, burst, owner, point, dir, None);
    }
}

impl World {
    /// Launches `flying` under a new id, which it returns.
    pub fn launch(&mut self, flying: Flying) -> u32 {
        let id = self.alloc_id();
        self.launch_as(id, flying);
        id
    }

    /// Launches `flying` under id `id` (from `alloc_id`).
    pub fn launch_as(&mut self, id: u32, flying: Flying) {
        let Flying { kind, owner, source, position, velocity, ttl, item, back, flown, hits } = flying;
        let entity = self.entities.spawn(id, (Projectile { kind, owner, source, ttl }, Transform { position, yaw: 0.0 }, Velocity(velocity)));
        let mut entity = self.entities.ecs.entity_mut(entity);
        prefab(kind, Round { item, back, flown }, &mut entity);
        if let Some(hits) = hits {
            entity.insert(MountRound(hits));
        }
    }

    /// Every projectile in flight, by id, as it is now.
    pub fn in_flight(&self) -> BTreeMap<u32, Flying> {
        self.entities.ids::<With<Projectile>>().into_iter().filter_map(|id| Some((id, self.flying(id)?))).collect()
    }

    /// Projectile `id` as it is now.
    pub fn flying(&self, id: u32) -> Option<Flying> {
        let entities = &self.entities;
        let Projectile { kind, owner, source, ttl } = *entities.get::<Projectile>(id)?;
        let position = entities.get::<Transform>(id)?.position;
        let velocity = entities.get::<Velocity>(id)?.0;
        let Round { item, back, flown } = entities.get::<Round>(id).copied().unwrap_or(Round { item: 0, back: 0, flown: 0.0 });
        let hits = entities.get::<MountRound>(id).map(|round| round.0);
        Some(Flying { kind, owner, source, position, velocity, ttl, item, back, flown, hits })
    }

}

/// How many projectiles are in flight; `kind` counts only those of one kind, and `None` all but the
/// golf balls, the discs (one to a player), the bullets and the smoke canisters, which are bounded on their own (by the guns' rates of fire and ranges, and the dischargers' salvos). On the entities alone, so it can be asked while a
/// player is borrowed.
pub fn count(entities: &crate::entities::Entities, kind: Option<u8>) -> usize {
    entities.scan::<&Projectile, (), _>(|flying| flying.filter(|p| kind.map_or(!matches!(p.kind, PROJECTILE_GOLF_BALL | PROJECTILE_BULLET | PROJECTILE_DISC_DRIVER | PROJECTILE_DISC_PUTTER | PROJECTILE_SMOKE), |kind| p.kind == kind)).count()).unwrap_or(0)
}

/// How many more grenades there may be in the air, whatever else is.
pub fn grenades_left(entities: &crate::entities::Entities) -> usize {
    MAX_GRENADES.saturating_sub(count(entities, Some(PROJECTILE_GRENADE)))
}

/// Moves every projectile of `stage` one tick, in id order, and carries out what each meets.
pub fn step(world: &mut World, dt: f32, stage: Stage) {
    let ids = match stage {
        Stage::Guns => world.entities.ids::<(With<Projectile>, With<GunStage>)>(),
        Stage::Hands => world.entities.ids::<(With<Projectile>, bevy_ecs::query::Without<GunStage>)>(),
    };
    for id in ids {
        let entities = &world.entities;
        if entities.get::<Round>(id).is_some() {
            step_round(world, id, dt);
        } else if let Some(rolls) = entities.get::<Rolls>(id).copied() {
            step_rolling(world, id, dt, rolls);
        } else if let Some(glides) = entities.get::<Glides>(id).copied() {
            step_gliding(world, id, dt, glides);
        } else if let Some(bounces) = entities.get::<Bounces>(id).copied() {
            step_bouncing(world, id, dt, bounces);
        } else if let Some(sticks) = entities.get::<Sticks>(id).copied() {
            step_sticking(world, id, dt, sticks);
        } else if let Some(strikes) = entities.get::<Strikes>(id).copied() {
            step_striking(world, id, dt, strikes);
        }
    }
}

/// What a step works on: the parts of a projectile that change in flight.
struct State {
    owner: u32,
    source: u32,
    ttl: u32,
    position: [f32; 3],
    velocity: [f32; 3],
}

fn read(world: &World, id: u32) -> Option<State> {
    let p = *world.entities.get::<Projectile>(id)?;
    Some(State { owner: p.owner, source: p.source, ttl: p.ttl, position: world.entities.get::<Transform>(id)?.position, velocity: world.entities.get::<Velocity>(id)?.0 })
}

fn write(world: &mut World, id: u32, state: &State) {
    if let Some(mut p) = world.entities.get_mut::<Projectile>(id) {
        p.ttl = state.ttl;
    }
    if let Some(mut t) = world.entities.get_mut::<Transform>(id) {
        t.position = state.position;
    }
    if let Some(mut v) = world.entities.get_mut::<Velocity>(id) {
        v.0 = state.velocity;
    }
}

/// One tick of what moves projectile `id`, before anything is met: its fall, its drag, its motor.
fn fly(world: &World, id: u32, state: &mut State, dt: f32) {
    if let Some(Gravity(scale)) = world.entities.get::<Gravity>(id) {
        state.velocity[1] -= GRAVITY * scale * dt;
    }
    if let Some(sinks) = world.entities.get::<Sinks>(id)
        && state.velocity[1] < 0.0
    {
        let keep = (-sinks.drag * dt).exp();
        state.velocity[0] *= keep;
        state.velocity[2] *= keep;
        state.velocity[1] = state.velocity[1].max(-sinks.max_sink);
    }
    if let Some(motor) = world.entities.get::<Motor>(id) {
        let speed = length(state.velocity);
        let dir = state.velocity.map(|v| v / speed);
        let speed = (speed + motor.accel * dt).min(motor.top.max(speed));
        state.velocity = dir.map(|v| v * speed);
    }
}

fn length(v: [f32; 3]) -> f32 {
    vec3::length(v)
}

/// Takes projectile `id` out of the world and, if it has a `Burst`, sets it off at `point`, heading
/// along `dir`, with `direct` the vehicle it struck square on, if any.
fn burst(world: &mut World, id: u32, owner: u32, point: [f32; 3], dir: [f32; 3], direct: Option<Direct>) {
    let burst = world.entities.get::<Burst>(id).copied();
    world.entities.despawn(id);
    if let Some(burst) = burst {
        set_off(world, burst, owner, point, dir, direct);
    }
}

/// `burst`'s blast, shown and credited.
fn set_off(world: &mut World, burst: Burst, owner: u32, point: [f32; 3], dir: [f32; 3], direct: Option<Direct>) {
    let [x, y, z] = point.map(to_cm);
    // A dead or departed owner still gets the blast, just not the credit.
    let attacker = world.entities.has::<Player>(owner).then_some(owner);
    let dir = if burst.upward { [0.0, 1.0, 0.0] } else { dir };
    let (yaw, dip) = Strike::heading(dir);
    world.shots.push(ShotEvent { shooter: owner, weapon: burst.weapon, x, y, z, yaw, dip });
    blast_at(world, Blast { point, radius: burst.radius, damage: burst.damage, knock: burst.knock, dir, attacker, weapon: burst.weapon }, direct);
    if burst.hole > 0.0 && direct.is_none() {
        punch(world, point, dir, burst.hole);
    }
    // After the blast, so a building it bit has stood on the old ground when it fell.
    world.dig_crater(point, burst.crater[0], burst.crater[1], Strike { dir, direct: direct.is_some(), solid: burst.solid, print: false });
}

/// A solid shot going along `dir` punches the walls and placed cubes it struck at `point` out `radius`
/// metres round: round the middle of the first cell in, so that a round square on a wall takes it.
fn punch(world: &mut World, point: [f32; 3], dir: [f32; 3], radius: f32) {
    let into = vec3::along(point, dir, shared::carve::CELL as f32 / 200.0);
    for object in world.physics.objects_near(into, radius) {
        // A bridge is not holed by a solid shot: its charge wears it as any small blast does.
        if let sim::Obj::Building(id) = object
            && !world.is_bridge(id)
        {
            world.carve(id, into, radius);
        }
    }
    world.blast_cubes(into, radius);
}

/// A rocket or a shell: flies on, and bursts on the first wall, vehicle or (with `bodies`) soldier it
/// meets. With `armor`, a vehicle met first may turn it away instead.
fn step_striking(world: &mut World, id: u32, dt: f32, strikes: Strikes) {
    let Some(mut s) = read(world, id) else { return };
    fly(world, id, &mut s, dt);
    let speed = length(s.velocity);
    let dir = s.velocity.map(|v| v / speed);
    let mut step = speed * dt;
    let mut hit = world.physics.cast_round(s.position, dir, step, s.source);
    let mut wall = hit.map(|(t, _)| t);
    // Soldiers and creatures are not physics bodies, so test the path against each one.
    let hurtbox = |world: &World, reach: f32| if strikes.bodies { super::life::first_hurtbox_hit(world, s.position, dir, reach, Some(s.owner), 0, None) } else { None };
    let mut body = hurtbox(world, wall.unwrap_or(step));
    s.ttl = s.ttl.saturating_sub(1);
    // Into open water before it meets anything: it splashes in and goes on a little way under. A
    // vehicle or a body it meets down there it strikes as it would in the air; the bed, a wall or nothing
    // and it ends where it went in, and what bursts bursts on the surface, digging nothing.
    if let Some((t, stop)) = super::combat::water_stop(world, s.position, dir, step, SHELL_WATER_DEPTH, SHELL_WATER_PATH)
        && t < step
        && body.map(|(_, at)| at).or(wall).is_none_or(|at| t < at)
    {
        let entry: [f32; 3] = vec3::along(s.position, dir, t);
        let [x, y, z] = entry.map(to_cm);
        world.shots.push(ShotEvent { shooter: s.owner, weapon: WEAPON_SPLASH, x, y, z, yaw: SHOT_NO_YAW, dip: SHOT_NO_DIP });
        let under = world.physics.cast_round(s.position, dir, stop, s.source).filter(|&(at, vid)| at > t && vid.is_some());
        let met = hurtbox(world, under.map_or(stop, |(at, _)| at)).filter(|&(_, at)| at > t);
        if under.is_none() && met.is_none() {
            let burst = world.entities.get::<Burst>(id).copied();
            world.entities.despawn(id);
            if let Some(burst) = burst {
                set_off(world, Burst { crater: [0.0, 0.0], ..burst }, s.owner, entry, dir, None);
            }
            return;
        }
        (step, hit, wall, body) = (stop, under, under.map(|(at, _)| at), met);
    }
    if let Some(t) = body.map(|(_, t)| t).or(wall) {
        let point: [f32; 3] = vec3::along(s.position, dir, t);
        // A solid shot through a person is the end of them, whatever its little charge does.
        if let Some((victim, _)) = body
            && pen_of(world.entities.get::<Projectile>(id).map_or(0, |p| p.kind)).kind == shared::armor::PenKind::Ap
        {
            let attacker = world.entities.has::<Player>(s.owner).then_some(s.owner);
            let weapon = world.entities.get::<Burst>(id).map_or(WEAPON_SHELL, |burst| burst.weapon);
            super::life::damage_entity(world, victim, super::life::Harm::new(PLAYER_MAX_HP, attacker, weapon).from(point));
        }
        // What it knocks a vehicle it strikes by, where it strikes it.
        let hit_knock = world.entities.get::<Burst>(id).map_or(0.0, |burst| burst.hit_knock);
        // A rocket goes off on whatever vehicle it meets, with no armour to turn it.
        if let (false, None, Some((_, Some(vid)))) = (strikes.armor, body, hit) {
            world.physics.strike_car(vid, dir, point, hit_knock);
        }
        // A vehicle was hit first: its armor decides whether it bursts on it or glances off.
        let mut direct = None;
        if let (true, None, Some((_, Some(vid)))) = (strikes.armor, body, hit) {
            let shaped = world.entities.get::<Shaped>(id).map(|shaped| shaped.0);
            let pen = shaped.unwrap_or_else(|| pen_of(world.entities.get::<Projectile>(id).map_or(0, |p| p.kind)));
            let attacker = world.entities.has::<Player>(s.owner).then_some(s.owner);
            let judged = armor::armor_of(world, vid, s.position, dir, step, pen.near);
            // A shaped charge goes off on the plate it meets, however shallow the angle: one that would
            // glance off is stopped by it.
            let judged = judged.map(|outcome| match outcome {
                Outcome::Ricochet { at, .. } if shaped.is_some() => Outcome::Blocked { turret: false, plate: "glancing", mm: 0.0, at },
                outcome => outcome,
            });
            match judged {
                Some(outcome @ Outcome::Ricochet { normal, at }) => {
                    // It comes off the plate where it met it, which on a tracked hull's swept-up end is
                    // the face of its armour box rather than the hull it drives on.
                    let pose = world.physics.car_pose(vid);
                    let normal = pose.map_or(normal, |pose| pose.world_dir(normal));
                    let point = pose.map_or(point, |pose| pose.world_point(at));
                    armor::report(world, vid, &outcome, point, dir, pen.calibre, armor::Inside::default(), attacker);
                    // A glance gives it a little of the knock.
                    world.physics.strike_car(vid, dir, point, hit_knock * RICOCHET_KNOCK_SHARE);
                    let out = armor::reflect(dir, normal);
                    s.velocity = out.map(|v| v * speed * armor::RICOCHET_KEEP);
                    // Just clear of the plate, so the next step does not hit it again.
                    s.position = vec3::along(point, normal, 0.1);
                    write(world, id, &s);
                    return;
                }
                Some(outcome) => {
                    let burst = world.entities.get::<Burst>(id).copied();
                    let (damage, weapon) = burst.map_or((0.0, WEAPON_SHELL), |burst| (burst.damage, burst.weapon));
                    // What it struck: the hull, the turret or a part outside the hull, which takes the hit itself.
                    let on = if outcome.turret() && armor::turret_on(world, vid) {
                        Struck::Turret
                    } else {
                        outcome.at().and_then(|at| armor::frail_at(world, vid, at)).map_or(Struck::Hull, Struck::Part)
                    };
                    let except = match on {
                        Struck::Part(slot) => Some(slot),
                        _ => None,
                    };
                    // It bursts on the plate or behind it: a track there is hurt either way...
                    let mut done = outcome.at().map_or_else(armor::Inside::default, |at| armor::on_outside(world, vid, at, pen.calibre, damage, attacker, except));
                    // ...and one that went through goes on into what is inside.
                    if let (Outcome::Pierced { residual, slit, at, .. }, Some(pose)) = (outcome, world.physics.car_pose(vid)) {
                        // A shaped charge's jet does less inside than a shell that comes in whole.
                        let (residual, crew) = if shaped.is_some() { (residual * armor::SHAPED_INSIDE, armor::SHAPED_CREW) } else { (residual, PLAYER_MAX_HP) };
                        let spall = spalls(world.entities.get::<Projectile>(id).map_or(0, |p| p.kind));
                        let entry = armor::Entry { at, dir: pose.local_dir(dir), residual, calibre: pen.calibre, kind: pen.kind, slit, spall, crew, weapon, attacker };
                        done.add(armor::inside(world, vid, entry));
                    }
                    armor::report(world, vid, &outcome, point, dir, pen.calibre, done, attacker);
                    // Stopped or through, the round's whole knock goes into the vehicle where it met it.
                    world.physics.strike_car(vid, dir, point, hit_knock);
                    let scale = if shaped.is_some() { armor::shaped_share(&outcome, pen.near) } else { outcome.share(pen.kind) };
                    direct = Some(Direct { vehicle: vid, scale, on });
                }
                None => {}
            }
        }
        burst(world, id, s.owner, point, dir, direct);
        return;
    }
    s.position = vec3::along(s.position, dir, step);
    if strikes.lost_below && s.position[1] < KILL_Y {
        world.entities.despawn(id);
    } else if s.ttl == 0 {
        burst(world, id, s.owner, s.position, dir, None);
    } else {
        write(world, id, &s);
    }
}

/// A grenade or an egg: falls and bounces, and bursts when its fuse runs out (or an egg on landing hard).
fn step_bouncing(world: &mut World, id: u32, dt: f32, bounces: Bounces) {
    let Some(mut s) = read(world, id) else { return };
    s.ttl = s.ttl.saturating_sub(1);
    fly(world, id, &mut s, dt);
    let smashed = bounce(world, &mut s.position, &mut s.velocity, dt, bounces);
    if smashed || s.ttl == 0 || s.position[1] < KILL_Y {
        burst(world, id, s.owner, s.position, [0.0, 1.0, 0.0], None);
    } else {
        write(world, id, &s);
    }
}

/// Moves something that `bounces` from `position` for `dt` seconds, off whatever it meets, and says whether it smashed on that.
fn bounce(world: &World, position: &mut [f32; 3], velocity: &mut [f32; 3], dt: f32, bounces: Bounces) -> bool {
    let mut remaining = dt;
    // It can meet a surface more than once in a tick in a corner; three is plenty.
    for _ in 0..3 {
        let speed = length(*velocity);
        if speed < 1e-3 {
            break;
        }
        let dir = velocity.map(|v| v / speed);
        let step = speed * remaining;
        match world.physics.cast_ray_normal(*position, dir, step + bounces.radius) {
            Some((t, normal)) => {
                let travel = (t - bounces.radius).clamp(0.0, step);
                *position = vec3::along(*position, dir, travel);
                // Reflect, keeping some of the speed, and rolling to rest on a floor.
                let along: f32 = vec3::dot(*velocity, normal);
                if bounces.smash.is_some_and(|smash| -along > smash) {
                    return true;
                }
                *velocity = std::array::from_fn(|i| (velocity[i] - 2.0 * along * normal[i]) * bounces.keep);
                if velocity.iter().map(|v| v * v).sum::<f32>() < 0.5 {
                    *velocity = [0.0; 3];
                }
                remaining *= 1.0 - travel / step.max(1e-6);
            }
            None => {
                *position = vec3::along(*position, dir, step);
                break;
            }
        }
    }
    false
}

/// How a grenade bounces.
const GRENADE_BOUNCES: Bounces = Bounces { radius: GRENADE_RADIUS, keep: GRENADE_BOUNCE, smash: None };

/// Where a grenade that leaves a hand at `position` with `velocity` bursts, stepped as it will be when it is thrown. It takes one of `rays` for
/// every time it looks what is in the way: `None` when they run out.
pub fn bursts_at(world: &World, mut position: [f32; 3], mut velocity: [f32; 3], rays: &mut usize) -> Option<[f32; 3]> {
    /// Ticks in the air looked at in one go: over so few its way is as good as straight.
    const STRIDE: u32 = 4;
    let (dt, mut left) = (TICK_DT, GRENADE_FUSE_TICKS);
    while left > 0 {
        *rays = rays.checked_sub(1)?;
        let stride = STRIDE.min(left);
        // Where it is after that many ticks if it meets nothing: gravity takes hold of it before it moves, every tick.
        let n = stride as f32;
        let mut next: [f32; 3] = vec3::along(position, velocity, n * dt);
        next[1] -= GRAVITY * dt * dt * n * (n + 1.0) / 2.0;
        let way = vec3::sub(next, position);
        let long = length(way);
        if long > 1e-3 && world.physics.cast_ray(position, way.map(|v| v / long), long + GRENADE_RADIUS, 0).is_none() {
            (position, left) = (next, left - stride);
            velocity[1] -= GRAVITY * dt * n;
            continue;
        }
        for _ in 0..stride {
            *rays = rays.checked_sub(1)?;
            left -= 1;
            velocity[1] -= GRAVITY * dt;
            bounce(world, &mut position, &mut velocity, dt, GRENADE_BOUNCES);
            // Come to rest, it lies there.
            if velocity == [0.0; 3] {
                return Some(position);
            }
        }
    }
    Some(position)
}

/// Slower into a surface than this (m/s), a golf ball stays on it and rolls rather than bouncing.
const GOLF_SETTLE: f32 = 1.2;
/// How far below a golf ball's bottom (metres) the ground still holds it, rolling over a bump.
const GOLF_CONTACT: f32 = 0.03;

/// Takes the part of `velocity` going into a surface of `normal` out of it: off it in a bounce
/// that keeps `GOLF_BOUNCE` of that part and `GOLF_SKID` of the rest, or, gently, by leaving it on
/// the surface to roll. Says whether it bounced.
fn meet(velocity: &mut [f32; 3], normal: [f32; 3]) -> bool {
    let into = vec3::dot(*velocity, normal);
    if into >= 0.0 {
        return false;
    }
    if -into > GOLF_SETTLE {
        let along: [f32; 3] = std::array::from_fn(|i| velocity[i] - into * normal[i]);
        *velocity = std::array::from_fn(|i| along[i] * GOLF_SKID - into * GOLF_BOUNCE * normal[i]);
        true
    } else {
        *velocity = std::array::from_fn(|i| velocity[i] - into * normal[i]);
        false
    }
}

/// A golf ball: flies, bounces and rolls, slowed by what it rolls on, and lies still once it stops on
/// ground that does not tip it on.
fn step_rolling(world: &mut World, id: u32, dt: f32, rolls: Rolls) {
    let Some(mut s) = read(world, id) else { return };
    s.ttl = s.ttl.saturating_sub(1);
    let below = world.physics.cast_ray_normal(s.position, [0.0, -1.0, 0.0], rolls.radius + GOLF_CONTACT).filter(|(_, normal)| normal[1] > 0.3);
    if s.ttl == 0 || s.position[1] < KILL_Y {
        world.entities.despawn(id);
        return;
    }
    // At rest on the ground it stays put: no work at all.
    if s.velocity == [0.0; 3] && below.is_some() {
        write(world, id, &s);
        return;
    }
    let gravity = GRAVITY * world.entities.get::<Gravity>(id).map_or(1.0, |g| g.0);
    s.velocity[1] -= gravity * dt;
    if let Some((t, normal)) = below
        && !meet(&mut s.velocity, normal)
    {
        // Rolling: sit on the surface and lose speed to it.
        s.position[1] += rolls.radius - t;
        let roll = world.map.golf.as_ref().map_or(GOLF_ROLL_ROUGH, |course| course.roll_at([s.position[0], s.position[2]]));
        let speed = length(s.velocity);
        let slowed = (speed - roll * gravity * normal[1] * dt).max(0.0);
        // Once nearly still where the slope cannot overcome the friction, it stops.
        let tipped = (1.0 - normal[1] * normal[1]).max(0.0).sqrt() > roll * normal[1];
        if slowed < GOLF_REST_SPEED && !tipped {
            s.velocity = [0.0; 3];
        } else if speed > 0.0 {
            s.velocity = s.velocity.map(|v| v * slowed / speed);
        }
    }
    // Cut, it bends to its right (a slice) or left (a hook) as it flies, and gives up most of the spin
    // to the ground each time it meets it.
    if let Some(spin) = world.entities.get::<Spin>(id).map(|spin| spin.0) {
        if below.is_some() {
            let left = spin * SPIN_KEPT;
            if left.abs() < 1e-3 {
                world.entities.remove::<Spin>(id);
            } else {
                world.entities.insert(id, Spin(left));
            }
        } else {
            let [vx, _, vz] = s.velocity;
            s.velocity[0] -= spin * vz * dt;
            s.velocity[2] += spin * vx * dt;
        }
    }
    let mut remaining = dt;
    // It can meet a surface more than once in a tick in a corner; three is plenty.
    for _ in 0..3 {
        let speed = length(s.velocity);
        if speed < 1e-4 {
            break;
        }
        let dir = s.velocity.map(|v| v / speed);
        let step = speed * remaining;
        match world.physics.cast_ray_normal(s.position, dir, step + rolls.radius) {
            Some((t, normal)) => {
                let travel = (t - rolls.radius).clamp(0.0, step);
                s.position = vec3::along(s.position, dir, travel);
                meet(&mut s.velocity, normal);
                remaining *= 1.0 - travel / step.max(1e-6);
            }
            None => {
                s.position = vec3::along(s.position, dir, step);
                break;
            }
        }
    }
    // Into open water: gone, with a splash.
    if let Some(level) = world.physics.water_level(s.position[0], s.position[2])
        && s.position[1] < level
    {
        let [x, _, z] = s.position.map(to_cm);
        world.shots.push(ShotEvent { shooter: s.owner, weapon: WEAPON_SPLASH, x, y: to_cm(level), z, yaw: SHOT_NO_YAW, dip: SHOT_NO_DIP });
        world.entities.despawn(id);
        return;
    }
    write(world, id, &s);
}

/// A disc golf disc: glides, lands and skids to where it lies, and is lost in open water.
fn step_gliding(world: &mut World, id: u32, dt: f32, glides: Glides) {
    let Some(mut s) = read(world, id) else { return };
    s.ttl = s.ttl.saturating_sub(1);
    if s.ttl == 0 || s.position[1] < KILL_Y {
        world.entities.despawn(id);
        return;
    }
    // Lying where it landed, it stays put: no work at all.
    if s.velocity == [0.0; 3] {
        write(world, id, &s);
        return;
    }
    let mut flight = shared::disc_golf::Flight { position: s.position, velocity: s.velocity, curve: glides.curve, wobbling: glides.wobbling, tumbling: glides.tumbling };
    let physics = &world.physics;
    shared::disc_golf::step(&glides.disc, &mut flight, dt, &|from, dir, max| physics.cast_ray_normal(from, dir, max));
    (s.position, s.velocity) = (flight.position, flight.velocity);
    if flight.tumbling != glides.tumbling {
        world.entities.insert(id, Glides { tumbling: flight.tumbling, ..glides });
    }
    // Into open water: gone, with a splash.
    if let Some(level) = world.physics.water_level(s.position[0], s.position[2])
        && s.position[1] < level
    {
        let [x, _, z] = s.position.map(to_cm);
        world.shots.push(ShotEvent { shooter: s.owner, weapon: WEAPON_SPLASH, x, y: to_cm(level), z, yaw: SHOT_NO_YAW, dip: SHOT_NO_DIP });
        world.entities.despawn(id);
        return;
    }
    write(world, id, &s);
}

/// A flare or a smoke canister: rises, then (a flare) sinks under its chute, and burns or smokes where
/// it comes to rest until it goes out. It passes through the vehicle it was thrown from.
fn step_sticking(world: &mut World, id: u32, dt: f32, sticks: Sticks) {
    let Some(mut s) = read(world, id) else { return };
    s.ttl = s.ttl.saturating_sub(1);
    // Once it has come to rest it stays there.
    if s.velocity != [0.0; 3] {
        fly(world, id, &mut s, dt);
        let speed = length(s.velocity);
        let dir = s.velocity.map(|v| v / speed);
        let step = speed * dt;
        match world.physics.cast_ray(s.position, dir, step + sticks.radius, s.source) {
            Some(t) => {
                s.position = vec3::along(s.position, dir, (t - sticks.radius).clamp(0.0, step));
                s.velocity = [0.0; 3];
            }
            None => s.position = vec3::along(s.position, dir, step),
        }
    }
    if s.ttl == 0 || s.position[1] < KILL_Y {
        burst(world, id, s.owner, s.position, [0.0, 1.0, 0.0], None);
    } else {
        write(world, id, &s);
    }
}

/// A gun's round: flies and drops, and hurts the first soldier, creature, vehicle, building or tree it
/// meets, by its gun's damage less what the distance it has flown takes off.
fn step_round(world: &mut World, id: u32, dt: f32) {
    let (Some(mut s), Some(round)) = (read(world, id), world.entities.get::<Round>(id).copied()) else { return };
    let item = def(round.item).copied();
    fly(world, id, &mut s, dt);
    let speed = length(s.velocity);
    let dir = s.velocity.map(|v| v / speed);
    // Into the water this tick, it goes on as far as the water lets it, and ends there this tick.
    let step = speed * dt;
    let step = super::combat::water_stop(world, s.position, dir, step, ROUND_WATER_DEPTH, ROUND_WATER_PATH).map_or(step, |(_, stop)| step.max(stop + 0.01));
    // A passenger's round leaves through their own vehicle (`source`) rather than stopping in it.
    let wall = world.physics.cast_round(s.position, dir, step, s.source);
    let mounted = world.entities.get::<MountRound>(id).map(|round| round.0);
    let damage = match mounted {
        Some(round) => Damage { range: step, ..round },
        None => {
            let (base, falloff, weapon, pen) = item.map_or((0, Falloff::NONE, WEAPON_RIFLE, Pen::NONE), |d| (d.damage, d.falloff, d.weapon, d.pen));
            // What it does to a vehicle is a chip of what it does to a soldier, a plane no different.
            let chip = (base / 4).max(1);
            Damage { damage: base, vehicle: chip, plane: chip, weapon, range: step, falloff, pen }
        }
    };
    let attacker = world.entities.has::<Player>(s.owner).then_some(s.owner);
    let flight = Flight { origin: s.position, dir, shooter: Some(s.owner), attacker, back: round.back, flown: round.flown };
    let met = strike(world, &flight, wall, step);
    s.ttl = s.ttl.saturating_sub(1);
    super::combat::break_glass(world, s.owner, s.position, dir, if met.any() { met.end } else { step });
    if met.any() {
        world.entities.despawn(id);
        land(world, &flight, &met, &damage);
        let point: [f32; 3] = vec3::along(s.position, dir, met.end);
        let [x, y, z] = point.map(to_cm);
        // A hand gun's ends the bullet its client is flying; a mounted gun's is a spark off the vehicle's gun.
        let event = match mounted {
            Some(round) => ShotEvent { shooter: s.source, weapon: round.weapon, x, y, z, yaw: SHOT_NO_YAW, dip: SHOT_NO_DIP },
            None => ShotEvent { shooter: id, weapon: WEAPON_BULLET, x, y, z, yaw: SHOT_NO_YAW, dip: SHOT_NO_DIP },
        };
        world.shots.push(event);
        return;
    }
    s.position = vec3::along(s.position, dir, step);
    if s.ttl == 0 || s.position[1] < KILL_Y {
        world.entities.despawn(id);
    } else {
        write(world, id, &s);
        if let Some(mut r) = world.entities.get_mut::<Round>(id) {
            r.flown += step;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Game;
    use shared::world::{WORLD_VERSION, WorldFile};

    fn game() -> Game {
        let map = WorldFile { version: WORLD_VERSION, half_extent: 20_000, spawns: vec![[0, 0]], ..Default::default() };
        
        Game::new(map, 0).unwrap()
    }

    fn launch(game: &mut Game, kind: u8, position: [f32; 3], velocity: [f32; 3]) -> u32 {
        game.world.launch(Flying::new(kind, 0, position, velocity, 600))
    }

    #[test]
    fn a_shell_that_comes_in_low_marks_its_crater_with_its_heading_and_a_grenade_with_none() {
        let ground = shared::terrain::Ground { origin: -10_000, cell: 500, side: 41, heights: vec![300; 41 * 41] };
        let map = WorldFile { version: WORLD_VERSION, half_extent: 10_000, spawns: vec![[0, 0]], tile_size: 20_000, ground, ..Default::default() };
        let mut game = Game::new(map, 0).unwrap();
        // A high-explosive shell flying east (+X), dropping one metre in every two it goes.
        burst_at(&mut game.world, PROJECTILE_HE, 0, 0, [0.0, 3.0, 0.0], [2.0, -1.0, 0.0]);
        // A solid shot flying north (-Z), nearly flat.
        burst_at(&mut game.world, PROJECTILE_SHELL, 0, 0, [40.0, 3.0, 0.0], [0.0, -0.1, -1.0]);
        // A grenade, whatever way it was rolling.
        burst_at(&mut game.world, PROJECTILE_GRENADE, 0, 0, [-40.0, 3.0, 0.0], [1.0, 0.0, 0.0]);
        let craters: Vec<shared::protocol::CraterEntry> = game.world.craters.iter().map(|&(_, crater)| crater).collect();
        let [shell, shot, grenade] = craters[..] else { panic!("three craters, not {}", craters.len()) };
        // `look`'s convention: yaw 0 faces -Z, and +X is a quarter turn to the right of it.
        assert_eq!(shell.yaw, shared::quant::to_mrad(-std::f32::consts::FRAC_PI_2));
        // 2/√5 of its way lay along the ground, so the dip is the rest of 1: 0.106 of 255.
        assert_eq!(shell.dip, 27);
        assert_eq!((shell.contact, shell.solid), (255, false));
        assert_eq!(shot.yaw, 0);
        assert!(shot.dip < 5, "skimming the ground: {}", shot.dip);
        assert!(shot.solid);
        assert_eq!((grenade.yaw, grenade.dip, grenade.solid), (0, 255, false));
        // Each burst is shown with the same heading, for the earth it throws ahead of it.
        let shown: Vec<(i16, u8)> = game.world.shots.iter().filter(|shot| [WEAPON_SHELL, WEAPON_AP, WEAPON_GRENADE].contains(&shot.weapon)).map(|shot| (shot.yaw, shot.dip)).collect();
        assert_eq!(shown, vec![(shell.yaw, shell.dip), (shot.yaw, shot.dip), (SHOT_NO_YAW, SHOT_NO_DIP)]);
    }

    #[test]
    fn every_kind_does_exactly_one_thing_on_meeting_something_and_moves_at_its_stage() {
        let mut game = game();
        let kinds = [PROJECTILE_ROCKET, PROJECTILE_GRENADE, PROJECTILE_SHELL, PROJECTILE_CANNON, PROJECTILE_BULLET, PROJECTILE_BOMB, PROJECTILE_MORTAR, PROJECTILE_AMV_BOMB, PROJECTILE_ROTARY, PROJECTILE_EGG, PROJECTILE_FLARE];
        for kind in kinds {
            let id = launch(&mut game, kind, [0.0, 50.0, 0.0], [0.0, 0.0, -10.0]);
            let e = &game.world.entities;
            let contacts = [e.get::<Strikes>(id).is_some(), e.get::<Bounces>(id).is_some(), e.get::<Sticks>(id).is_some(), e.get::<Round>(id).is_some()];
            assert_eq!(contacts.iter().filter(|&&c| c).count(), 1, "kind {kind}: {contacts:?}");
            let guns = matches!(kind, PROJECTILE_SHELL | PROJECTILE_CANNON | PROJECTILE_BOMB | PROJECTILE_MORTAR | PROJECTILE_AMV_BOMB | PROJECTILE_ROTARY);
            assert_eq!(e.get::<GunStage>(id).is_some(), guns, "kind {kind}");
            assert_eq!(e.get::<Burst>(id).copied(), burst_of(kind), "kind {kind}");
        }
        // Bullets are left out of the count: grenades and rockets are capped by it, not rounds.
        assert_eq!(count(&game.world.entities, None), kinds.len() - 1);
        assert_eq!(count(&game.world.entities, Some(PROJECTILE_BULLET)), 1);
        assert_eq!(count(&game.world.entities, Some(PROJECTILE_FLARE)), 1);
    }

    #[test]
    fn a_projectile_is_what_it_is_made_of() {
        // A thing no item fires: a bouncing ball with a rocket motor that bursts like a grenade. It
        // needs no code of its own, only the parts.
        let mut game = game();
        let id = game.world.alloc_id();
        game.world.entities.spawn(
            id,
            (
                Projectile { kind: PROJECTILE_GRENADE, owner: 0, source: 0, ttl: 90 },
                Transform { position: [0.0, 1.0, 0.0], yaw: 0.0 },
                Velocity([0.0, 0.0, -5.0]),
                Gravity(1.0),
                Motor { accel: 20.0, top: 30.0 },
                Bounces { radius: 0.1, keep: 0.5, smash: None },
                burst_of(PROJECTILE_GRENADE).unwrap(),
            ),
        );
        for _ in 0..30 {
            step(&mut game.world, TICK_DT, Stage::Hands);
        }
        let flying = game.world.flying(id).expect("still going");
        assert!(flying.velocity[2] < -5.0 - 1.0, "its motor speeds it up: {:?}", flying.velocity);
        assert!(flying.position[1] > 0.0 && flying.position[1] < 3.0, "it bounces along the ground: {:?}", flying.position);
        for _ in 0..60 {
            step(&mut game.world, TICK_DT, Stage::Hands);
        }
        assert!(game.world.flying(id).is_none(), "its time ran out and it burst");
        assert!(game.world.shots.iter().any(|shot| shot.weapon == shared::protocol::WEAPON_GRENADE));
    }

    #[test]
    fn a_shell_waits_for_the_guns_and_a_grenade_for_the_hands() {
        let mut game = game();
        let shell = launch(&mut game, PROJECTILE_SHELL, [0.0, 50.0, 0.0], [0.0, 0.0, -100.0]);
        let grenade = launch(&mut game, PROJECTILE_GRENADE, [10.0, 50.0, 0.0], [0.0, 0.0, -10.0]);
        step(&mut game.world, TICK_DT, Stage::Hands);
        assert_eq!(game.world.flying(shell).unwrap().position, [0.0, 50.0, 0.0]);
        assert_ne!(game.world.flying(grenade).unwrap().position, [10.0, 50.0, 0.0]);
        step(&mut game.world, TICK_DT, Stage::Guns);
        assert_ne!(game.world.flying(shell).unwrap().position, [0.0, 50.0, 0.0]);
    }
}
