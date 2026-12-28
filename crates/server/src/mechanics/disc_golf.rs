//! Disc golf, on a world with baskets (`WorldFile::disc_golf`, GAME-MODES.md#disc-golf). A player with a disc
//! (`ITEM_DISC_DRIVER`, `ITEM_DISC_PUTTER`) throws it on golf's swing meter (`shared::golf::Meter`,
//! stepped by `Combat`'s item use): fire held for the power, let go, and pressed again on the line,
//! early for a hyzer and late for an anhyzer. The disc flies as a projectile (`projectiles::Glides`)
//! and lies where it lands. A throw made standing at one's own disc is the next of its round, counted
//! on its card; any other throw is a new disc, which starts a hole when it is made from a tee. A disc
//! into a basket's chains drops into the tray: everyone is told who holed out, and in how many throws.
//!
//! A disc that hits someone on the way hurts them by how hard it was going, a revolver round's worth at
//! most, and a hard one knocks them down (SOLDIER.md#knockdown). It drops where it hit them.

use super::Mechanic;
use super::projectiles::{Flying, Glides, Projectile, Velocity};
use crate::entities::{Component, Health, Transform, With};
use crate::game::{Player, Strike as Heading, World};
use shared::consts::*;
use shared::disc_golf::{caught_at, chains_meet, release};
use shared::golf::Strike;
use shared::items::{disc, disc_projectile};
use shared::protocol::{ShotEvent, WEAPON_BASKET, WEAPON_DISC};
use shared::quant::{from_mrad, to_cm};
use shared::vec3;

/// The baskets of the world, found once: each with its hole's number and par, and the ground it stands on.
#[derive(Default)]
pub struct DiscGolf {
    baskets: Option<Vec<Basket>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Basket {
    hole: u8,
    par: u8,
    foot: [f32; 3],
}

/// A thrown disc's card: the hole it was teed off on (`None` for a throw from no tee), the throws it
/// has taken since, where it was a tick ago (what it passed through on the way is what counts), and
/// whether it has gone through a basket's chains too fast to be caught, which it then cannot be
/// before it is thrown again, and whether it has hit someone, which it does once a throw. A disc in a
/// basket has no card.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Card {
    pub hole: Option<u8>,
    pub throws: u8,
    pub last: [f32; 3],
    pub spat: bool,
    pub struck: bool,
}

/// Most a thrower's feet may be above or below their disc to throw from where it lies, metres.
const REACH_Y: f32 = 1.5;
/// How far an overswung throw goes off line by chance, radians at most either way.
const SPRAY: f32 = 0.05;
/// A disc lying this near a tray's floor (metres, up or down) and over the tray has landed in it.
const IN_TRAY: f32 = 0.12;

pub fn register(ecs: &mut bevy_ecs::world::World) {
    ecs.register_component::<Card>();
}

/// Every disc, in the air, on the ground or in a basket.
fn discs(world: &World) -> Vec<u32> {
    world.entities.ids::<With<Glides>>()
}

/// Every basket of the world's holes, standing on the ground.
fn baskets(world: &World) -> Vec<Basket> {
    world
        .map
        .disc_golf
        .iter()
        .flat_map(|hole| hole.baskets.iter().map(move |at| (hole.number, hole.par, at)))
        .map(|(hole, par, &[x, z])| {
            let (x, z) = (x as f32 / 100.0, z as f32 / 100.0);
            Basket { hole, par, foot: [x, world.map.ground.height_at(x, z), z] }
        })
        .collect()
}

/// The hole whose tee `[x, z]` is on, if any: the nearest tee within `DISC_TEE_REACH`.
fn tee_at(world: &World, [x, z]: [f32; 2]) -> Option<u8> {
    world
        .map
        .disc_golf
        .iter()
        .flat_map(|hole| hole.tees.iter().map(move |tee| (hole.number, (tee[0] as f32 / 100.0 - x).hypot(tee[1] as f32 / 100.0 - z))))
        .filter(|(_, distance)| *distance < DISC_TEE_REACH)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(number, _)| number)
}

/// Player `id` throws the disc `item` as the meter says (`strike`), high with `high`. Standing at
/// their own disc where it lies, it is that disc's next throw; otherwise a new disc, and their old
/// one is taken away.
pub fn throw(world: &mut World, id: u32, item: u8, strike: Strike, high: bool) {
    let Some(disc) = disc(item) else { return };
    let Some(player) = world.entities.get::<Player>(id) else { return };
    let (at, eye, yaw, pitch) = (player.character.position, player.eye(), from_mrad(player.input.yaw), from_mrad(player.input.pitch()));
    let feet = at[1] - STAND_CENTRE;
    let mine: Vec<u32> = discs(world).into_iter().filter(|&disc| world.entities.get::<Projectile>(disc).is_some_and(|p| p.owner == id)).collect();
    // The lie: their own disc, still, and at their feet.
    let lie = mine.iter().find_map(|&disc| {
        let card = world.entities.get::<Card>(disc).copied()?;
        let position = world.entities.get::<Transform>(disc)?.position;
        let still = world.entities.get::<Velocity>(disc).is_some_and(|v| v.0 == [0.0; 3]);
        (still && (position[0] - at[0]).hypot(position[2] - at[2]) < DISC_REACH && (position[1] - feet).abs() < REACH_Y).then_some(card)
    });
    for disc in mine {
        world.entities.despawn(disc);
    }
    let (hole, throws) = match lie {
        Some(card) => (card.hole, card.throws.saturating_add(1)),
        None => (tee_at(world, [at[0], at[2]]), 1),
    };
    let spray = if strike.power > 1.0 { (world.rng.next_f64() as f32 * 2.0 - 1.0) * SPRAY } else { 0.0 };
    let physics = &world.physics;
    let flight = release(&disc, eye, yaw, pitch, strike, high, spray, &|from, dir, max| physics.cast_ray_normal(from, dir, max));
    let thrown = world.launch(Flying::new(disc_projectile(item), id, flight.position, flight.velocity, DISC_TTL_TICKS).of(item));
    world.entities.insert(thrown, Glides { disc, curve: flight.curve, wobbling: flight.wobbling, tumbling: false });
    world.entities.insert(thrown, Card { hole, throws, last: flight.position, spat: false, struck: false });
    let [x, y, z] = flight.position.map(to_cm);
    let (yaw, dip) = Heading::heading(flight.velocity);
    world.shots.push(ShotEvent { shooter: id, weapon: WEAPON_DISC, x, y, z, yaw, dip });
}

/// Disc `id`, flying along `velocity`, is in `basket`: it lies in the tray, its round is over and
/// everyone is told.
fn hole_out(world: &mut World, id: u32, basket: Basket, card: Card, velocity: [f32; 3]) {
    let owner = world.entities.get::<Projectile>(id).map_or(0, |p| p.owner);
    if let Some(mut transform) = world.entities.get_mut::<Transform>(id) {
        transform.position = caught_at(basket.foot, velocity);
    }
    if let Some(mut v) = world.entities.get_mut::<Velocity>(id) {
        v.0 = [0.0; 3];
    }
    if let Some(mut projectile) = world.entities.get_mut::<Projectile>(id) {
        projectile.ttl = DISC_HOLED_TTL_TICKS;
    }
    world.entities.remove::<Card>(id);
    rattle(world, owner, basket, velocity);
    let Some(name) = world.entities.get::<Player>(owner).map(|player| player.name.clone()) else { return };
    let text = if card.hole == Some(basket.hole) {
        let throws = if card.throws == 1 { "1 throw".to_string() } else { format!("{} throws", card.throws) };
        let call = if card.throws == 1 { "an ace!" } else { super::golf::called(card.throws, basket.par) };
        if call.is_empty() {
            format!("{name} holed out on {} in {throws} (par {})", basket.hole, basket.par)
        } else {
            format!("{name} holed out on {} in {throws} (par {}): {call}", basket.hole, basket.par)
        }
    } else {
        format!("{name} found the basket of hole {}", basket.hole)
    };
    tracing::info!(%text, "disc golf");
    world.fresh.said.push(text);
}

/// Tells every client a disc flying along `velocity` met `basket`'s chains, for them to swing and ring.
fn rattle(world: &mut World, owner: u32, basket: Basket, velocity: [f32; 3]) {
    let [x, y, z] = [basket.foot[0], basket.foot[1] + (BASKET_TRAY + BASKET_CHAINS_TOP) / 2.0, basket.foot[2]].map(to_cm);
    let dir = if velocity == [0.0; 3] { [0.0, -1.0, 0.0] } else { velocity };
    let (yaw, dip) = Heading::heading(dir);
    world.shots.push(ShotEvent { shooter: owner, weapon: WEAPON_BASKET, x, y, z, yaw, dip });
}

/// How fast up someone knocked down by a disc is thrown, m/s: off their feet, no more.
const KNOCK_HOP: f32 = 2.5;

/// The first body disc `id` met on its way from where it was a tick ago to `position`, going at
/// `velocity`: they are hurt by how hard it hit, knocked down if that was hard enough, and the disc
/// drops where it met them. Nobody is hit twice by one throw, and nobody by their own disc.
fn hit(world: &mut World, id: u32, card: Card, position: [f32; 3], velocity: [f32; 3]) -> bool {
    let step = vec3::sub(position, card.last);
    let (length, speed) = (vec3::length(step), vec3::length(velocity));
    if card.struck || length < 1e-4 || speed < 1.0 {
        return false;
    }
    let dir = step.map(|v| v / length);
    let owner = world.entities.get::<Projectile>(id).map_or(0, |p| p.owner);
    let Some((victim, t)) = super::life::first_hurtbox_hit(world, card.last, dir, length, Some(owner), 0, None) else { return false };
    let point = vec3::along(card.last, dir, t);
    let amount = (f32::from(DISC_DAMAGE) * (speed / DISC_DRIVER_SPEED).min(1.0)).round() as u8;
    let attacker = world.entities.has::<Player>(owner).then_some(owner);
    let health = |world: &World| world.entities.get::<Health>(victim).map_or(0, |health| health.hp);
    let before = health(world);
    super::life::damage_entity(world, victim, super::life::Harm::new(amount, attacker, WEAPON_DISC).from(card.last));
    let hurt = health(world) < before;
    let down = super::lies_for(world, victim, KNOCKDOWN_POWER);
    // Whoever it could not hurt (the thrower's own side) it does not knock over either.
    if hurt
        && speed >= DISC_KNOCKDOWN_SPEED
        && world.entities.alive(victim)
        && let Some(mut player) = world.entities.get_mut::<Player>(victim)
        && player.embodied()
    {
        let flat = dir[0].hypot(dir[2]).max(1e-6);
        let character = &mut player.character;
        character.knock = [dir[0] / flat * DISC_KNOCK_PUSH, dir[2] / flat * DISC_KNOCK_PUSH];
        character.vy = KNOCK_HOP;
        character.grounded = false;
        character.ride = 0;
        world.physics.knock_down(character, down);
        player.interrupt();
    }
    // Off them it falls: back the way it came, with most of its speed gone.
    if let Some(mut transform) = world.entities.get_mut::<Transform>(id) {
        transform.position = point;
    }
    if let Some(mut v) = world.entities.get_mut::<Velocity>(id) {
        v.0 = velocity.map(|v| -v * DISC_KICK * 0.5);
    }
    if let Some(glides) = world.entities.get::<Glides>(id).copied() {
        world.entities.insert(id, Glides { tumbling: true, ..glides });
    }
    world.entities.insert(id, Card { last: point, struck: true, ..card });
    true
}

/// Sees what every disc on a round did this tick: into a basket's chains, it is caught, or goes
/// through them if it is too fast; come to rest in a tray, it is in all the same.
fn catch(world: &mut World, baskets: &[Basket]) {
    for id in discs(world) {
        let Some(card) = world.entities.get::<Card>(id).copied() else { continue };
        let Some(position) = world.entities.get::<Transform>(id).map(|t| t.position) else { continue };
        let velocity = world.entities.get::<Velocity>(id).map_or([0.0; 3], |v| v.0);
        let still = velocity == [0.0; 3];
        if !still && hit(world, id, card, position, velocity) {
            continue;
        }
        let met = baskets.iter().copied().find(|basket| {
            if still {
                (position[0] - basket.foot[0]).hypot(position[2] - basket.foot[2]) < BASKET_RADIUS && (position[1] - basket.foot[1] - BASKET_TRAY).abs() < IN_TRAY
            } else {
                !card.spat && chains_meet(basket.foot, card.last, position)
            }
        });
        match met {
            Some(basket) if still || vec3::length(velocity) <= DISC_CATCH_SPEED => hole_out(world, id, basket, card, velocity),
            Some(basket) => {
                // Too fast for the chains: through them, with most of its speed gone, and falling.
                if let Some(mut v) = world.entities.get_mut::<Velocity>(id) {
                    v.0 = velocity.map(|v| v * DISC_CHAIN_KEEP);
                }
                if let Some(glides) = world.entities.get::<Glides>(id).copied() {
                    world.entities.insert(id, Glides { tumbling: true, ..glides });
                }
                world.entities.insert(id, Card { last: position, spat: true, ..card });
                let owner = world.entities.get::<Projectile>(id).map_or(0, |p| p.owner);
                rattle(world, owner, basket, velocity);
            }
            None if card.last != position => {
                world.entities.insert(id, Card { last: position, ..card });
            }
            None => {}
        }
    }
}

impl Mechanic for DiscGolf {
    fn on_start(&mut self, world: &mut World) {
        self.baskets = Some(baskets(world));
    }

    fn on_leave(&mut self, world: &mut World, id: u32) {
        // Their disc goes with them.
        for disc in discs(world) {
            if world.entities.get::<Projectile>(disc).is_some_and(|p| p.owner == id) {
                world.entities.despawn(disc);
            }
        }
    }

    fn on_tick(&mut self, world: &mut World, _dt: f32) {
        let baskets = self.baskets.get_or_insert_with(|| baskets(world));
        catch(world, baskets);
    }
}

#[cfg(test)]
mod tests;
