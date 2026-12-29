//! The world as the wire sends it: every replicated entity as the components it has
//! (`shared::replicated`), read from the ECS. Who is listed: standing players (and those
//! flying a drone, who kneel where they stood), living creatures, vehicles with a body, projectiles
//! but gun rounds (clients fly those from their `BulletSpawn`), and items lying on the ground.
//! A seated player is a soldier with `seated` and no `place`, sent wherever their vehicle is
//! (`Replica::snapshot`); one whose crew shows also says where they look and what they hold. A drone's
//! pilot stands where they were as well, with their seat. A soldier riding a ski lift is a standing
//! one, crouched, with `lifted` naming their chair.
//!
//! Every player also carries their own `vitals` and `hotbar`, and a driven vehicle its `drive`: the
//! `[owner]` components, which `Replica::snapshot` sends to the owner alone (`Game::owned`).

use super::*;
use crate::entities::{Health, NetKind, Transform, With};
use crate::mechanics::Struck;
use shared::mounts::{Aim, Refill, Show};
use shared::replicated::{self as wire, Replicated, Scene};
use shared::vehicles::{crew_shows, vehicle_def};

/// The last hit entity `id` took this life, as `struck` replicates it: a soldier's, a driver's at
/// the wheel or a wild animal's.
fn struck_of(world: &World, id: u32) -> Option<wire::Struck> {
    world.entities.get::<Struck>(id).map(|s| wire::Struck { count: s.count, part: s.part, amount: s.amount, yaw: s.yaw, x: s.at[0], y: s.at[1], z: s.at[2] })
}

impl Game {
    /// Everything replicated, ordered by id.
    pub fn replicated(&self) -> Scene {
        let mut scene: Scene = Vec::new();
        scene.extend(self.world.entities.all::<Player>().map(|(id, player)| {
            let shown = if player.embodied() { soldier(player, self.world.entities.alive(id), self.world.physics.submerged(&player.character)) } else { self.rider(player) };
            let seated = player.seat.map(|seat| wire::Seated { vehicle: seat.vehicle, seat: seat.index as u8, step: crate::mechanics::step_byte(&self.world, id) });
            let torn = crate::mechanics::torn(&self.world, id);
            let limbs = (torn != 0).then_some(wire::Limbs { lost: torn });
            let struck = struck_of(&self.world, id);
            let c = &player.character;
            let poling = c.skis && c.grounded && c.down == 0 && !c.winded && !shared::items::fills_hands(player.held().item) && player.input.forward > 0 && player.input.buttons() & (BUTTON_RUN | BUTTON_CROUCH | BUTTON_ALT) == BUTTON_RUN;
            let what = if poling { CARRY_POLING } else { 0 } | if crate::mechanics::carries(&self.world, id) { CARRY_BACKPACK } else { 0 } | if crate::mechanics::carries_parcel(&self.world, id) { CARRY_PARCEL } else { 0 } | if player.character.skis { CARRY_SKIS } else { 0 } | if player.lamp { CARRY_LAMP } else { 0 };
            let carry = (what != 0).then_some(wire::Carry { what });
            let lifted = player.lift.map(|ride| wire::Lifted { lift: ride.lift, chair: ride.chair, seat: ride.seat });
            let held = player.held.map(|fist| wire::Held { vehicle: fist.titan, hand: fist.hand });
            let part = |part: Option<u8>| part.unwrap_or(GRIP_NONE);
            let gripped = player.gripped.map(|grip| wire::Gripped { ape: grip.ape, left: part(grip.parts[0]), right: part(grip.parts[1]), anchor: grip.anchor });
            let mut shown = Replicated { seated, limbs, struck, carry, lifted, held, gripped, ..shown };
            // A civilian out of a car of the traffic is drawn as a driver at the wheel is (TRAFFIC.md).
            if self.world.entities.has::<crate::mechanics::Civilian>(id) {
                shown.kind = Some(wire::Kind { kind: KIND_CIVILIAN });
            }
            if self.world.entities.has::<crate::mechanics::Medic>(id) {
                shown.kind = Some(wire::Kind { kind: crate::mechanics::MEDIC_KIND });
            }
            if self.world.entities.has::<crate::mechanics::Officer>(id) {
                shown.kind = Some(wire::Kind { kind: crate::mechanics::OFFICER_KIND });
            }
            // An army's officer wears a cap, so the other side can tell whom to shoot (GAME-MODES.md#the-front).
            if self.world.entities.has::<crate::battle::Commander>(id) {
                shown.kind = Some(wire::Kind { kind: KIND_COMMANDER });
            }
            if crate::mechanics::is_zombie(&self.world, id) && player.embodied() {
                shown.kind = Some(wire::Kind { kind: KIND_ZOMBIE });
                if let Some(flags) = &mut shown.flags
                    && crate::mechanics::clawing(&self.world, id)
                {
                    flags.flags |= FLAG_CLAWING;
                }
                if let Some(flags) = &mut shown.flags
                    && crate::mechanics::rising(&self.world, id)
                {
                    flags.stance = STANCE_RISE;
                }
            }
            let ghost = crate::mechanics::ghost_shown(&self.world, id);
            if let (Some((stance, _, _)), Some(flags)) = (ghost, &mut shown.flags) {
                flags.stance = stance;
            }
            let (_, ghost, block) = ghost.unwrap_or_default();
            let hp = self.world.entities.get::<Health>(id).map_or(0, |health| health.hp);
            (id, Replicated { vitals: Some(wire::Vitals { hp, progress: progress(player), spent: player.character.spent, winded: player.character.winded.into(), down: player.character.down, strain: player.character.ski_strain, breath: breath_byte(player.breath), ghost, block, wanted: crate::mechanics::wanted_byte(&self.world, id) }), hotbar: Some(wire::Hotbar { slots: player.hands.hotbar }), ..shown })
        }));
        scene.extend(self.creatures());
        scene.extend(self.drivers());
        scene.extend(self.world.entities.all::<Vehicle>().filter_map(|(id, vehicle)| Some((id, self.vehicle(id, vehicle)?))));
        scene.extend(self.world.in_flight().into_iter().filter(|(_, flying)| flying.kind != PROJECTILE_BULLET).map(|(id, flying)| {
            let [x, y, z] = flying.position.map(to_cm);
            let [vx, vy, vz] = flying.velocity.map(to_cm_i16);
            (id, Replicated { projectile: Some(wire::Projectile { kind: flying.kind }), place: Some(wire::Place { x, y, z }), velocity: Some(wire::Velocity { vx, vy, vz }), ..Default::default() })
        }));
        scene.extend(self.world.pickup_ids().into_iter().filter_map(|id| {
            let pickup = self.world.pickup(id).filter(|pickup| pickup.respawn_in == 0)?;
            let [x, y, z] = self.world.pickup_position(id)?.map(to_cm);
            Some((id, Replicated { pickup: Some(wire::Pickup { item: pickup.item }), place: Some(wire::Place { x, y, z }), ..Default::default() }))
        }));
        scene.extend(crate::mechanics::backpack_lying(&self.world).into_iter().map(|(id, position)| {
            let [x, y, z] = position.map(to_cm);
            (id, Replicated { kind: Some(wire::Kind { kind: KIND_BACKPACK }), place: Some(wire::Place { x, y, z }), ..Default::default() })
        }));
        scene.extend(crate::mechanics::parcels_lying(&self.world).into_iter().map(|(id, position)| {
            let [x, y, z] = position.map(to_cm);
            (id, Replicated { kind: Some(wire::Kind { kind: KIND_PARCEL }), place: Some(wire::Place { x, y, z }), ..Default::default() })
        }));
        scene.sort_unstable_by_key(|(id, _)| *id);
        scene
    }

    /// A player sitting in a vehicle, but for their seat: where they look and what they hold when their
    /// crew shows, and only that they are a soldier when it does not.
    fn rider(&self, player: &Player) -> Replicated {
        let kind = Some(wire::Kind { kind: if player.ape { KIND_APE } else { KIND_SOLDIER } });
        let shows = player.seat.is_some_and(|seat| self.world.entities.get::<Vehicle>(seat.vehicle).is_some_and(|vehicle| crew_shows(vehicle.kind, seat.index)));
        if !shows {
            return Replicated { kind, ..Default::default() };
        }
        let flags = FLAG_CROUCHING;
        Replicated {
            kind,
            heading: Some(wire::Heading { yaw: player.input.yaw }),
            look: Some(wire::Look { pitch: player.input.pitch() }),
            flags: Some(wire::Flags { flags, stance: STANCE_STANDING, held: player.held().item }),
            ..Default::default()
        }
    }

    /// The ECS creatures (roosters, deer): standing where they are, calling or grazing or not, with
    /// the last hit they took. A dead rooster is gone; a dead deer lies where it fell until it is back.
    fn creatures(&self) -> Vec<(u32, Replicated)> {
        let entities = &self.world.entities;
        entities
            .ids::<(With<NetKind>, With<Transform>, With<Health>)>()
            .into_iter()
            .filter(|&id| !entities.has::<crate::mechanics::Driver>(id))
            .filter(|&id| !entities.dead(id) || crate::mechanics::fell(&self.world, id).is_some())
            .filter_map(|id| {
                let (NetKind(kind), transform) = (*entities.get::<NetKind>(id)?, entities.get::<Transform>(id)?);
                let [x, y, z] = transform.position.map(to_cm);
                let calling = if crate::mechanics::calling(&self.world, id) {
                    FLAG_CROWING
                } else if crate::mechanics::grazing(&self.world, id) {
                    FLAG_GRAZING
                } else {
                    0
                };
                Some((
                    id,
                    Replicated {
                        kind: Some(wire::Kind { kind }),
                        place: Some(wire::Place { x, y, z }),
                        heading: Some(wire::Heading { yaw: to_mrad(transform.yaw) }),
                        flags: Some(wire::Flags { flags: FLAG_GROUNDED | calling | if entities.dead(id) { FLAG_DEAD } else { 0 }, stance: STANCE_STANDING, held: 0 }),
                        struck: struck_of(&self.world, id),
                        fell: crate::mechanics::fell(&self.world, id).map(|style| wire::Fell { style }),
                        ..Default::default()
                    },
                ))
            })
            .collect()
    }

    /// The drivers of the traffic at the wheel (TRAFFIC.md): each a rider of their car, looking the
    /// way it points. Out of it they are civilians, replicated as players are.
    fn drivers(&self) -> Vec<(u32, Replicated)> {
        let entities = &self.world.entities;
        entities
            .all::<crate::mechanics::Driver>()
            .filter_map(|(id, driver)| {
                let pose = self.world.physics.car_pose(driver.vehicle)?;
                Some((
                    id,
                    Replicated {
                        kind: Some(wire::Kind { kind: driver.kind }),
                        seated: Some(wire::Seated { vehicle: driver.vehicle, seat: driver.seat as u8, step: crate::mechanics::step_byte(&self.world, id) }),
                        heading: Some(wire::Heading { yaw: to_mrad(pose.yaw()) }),
                        look: Some(wire::Look { pitch: 0 }),
                        flags: Some(wire::Flags { flags: FLAG_CROUCHING | if entities.dead(id) { FLAG_DEAD } else { 0 }, stance: STANCE_STANDING, held: 0 }),
                        struck: struck_of(&self.world, id),
                        ..Default::default()
                    },
                ))
            })
            .collect()
    }

    /// Vehicle `id` as it is drawn: its pose and what it carries. `None` while it has no body.
    fn vehicle(&self, id: u32, vehicle: &Vehicle) -> Option<Replicated> {
        let entities = &self.world.entities;
        let pose = self.world.physics.car_pose(id)?;
        let [x, y, z] = pose.position.map(to_cm);
        let [qx, qy, qz] = pack_quat(pose.rotation);
        let def = vehicle_def(vehicle.kind);
        let driver = entities.get::<Seats>(id).and_then(|seats| seats.rider(0));
        let mounts = entities.get::<Mounts>(id);
        let shown = |show| mounts.and_then(|mounts| mounts.shown(show)).copied();
        // A hitched mortar is drawn folded up for travel.
        let stowed = if self.world.physics.towed_by(id).is_some() { TURRET_STOWED } else { 0 };
        // A gun loaded all at once that has fired its last round shows it is being loaded.
        let loads = def.mounts.iter().any(|mount| mount.show == Show::Turret && mount.ammo.is_some_and(|ammo| matches!(ammo.refill, Refill::Reload(_))));
        let turret = shown(Show::Turret).map(|gun| {
            let beam = if gun.charge > 0 { TURRET_CHARGING } else if gun.beam > 0 { TURRET_BEAM } else { 0 };
            let empty = if loads && gun.ammo == 0 { TURRET_EMPTY } else { 0 };
            let flags = stowed | beam | empty | if gun.alt { TURRET_ALT } else { 0 } | if gun.jammed { TURRET_JAMMED } else { 0 };
            wire::Turret { yaw: to_mrad(gun.yaw), pitch: to_mrad(gun.pitch), shots: gun.shots, range: (gun.range * 10.0).round().clamp(0.0, u16::MAX as f32) as u16, heat: heat_byte(gun.heat), flags }
        });
        let pintle = shown(Show::Pintle).map(|gun| wire::Pintle { yaw: to_mrad(gun.yaw), pitch: to_mrad(gun.pitch), shots: gun.shots, heat: heat_byte(gun.heat), flags: if gun.jammed { PINTLE_JAMMED } else { 0 } });
        let arms = def.arms().then(|| {
            let (guns, rack, rear) = (shown(Show::Guns).unwrap_or_default(), shown(Show::Rack).unwrap_or_default(), shown(Show::Turret).unwrap_or_default());
            let mut flags = 0;
            if vehicle.controls.powered && vehicle.controls.lift < -0.5 {
                flags |= ARMS_CUT;
            }
            if guns.jammed {
                flags |= ARMS_JAMMED;
            }
            if rear.jammed {
                flags |= ARMS_REAR_JAMMED;
            }
            // A rack counts its rounds as the guns' when there are no guns: a hen's eggs.
            let shots = if shown(Show::Guns).is_some() { guns.shots } else { rack.shots };
            // What is left in a launcher's pack, which is its turret, is told as bombs on a rack.
            let pack = def.mounts.iter().any(|mount| matches!(mount.aim, Aim::Launcher { .. }));
            wire::Arms { shots, heat: heat_byte(guns.heat), rear_heat: heat_byte(rear.heat), bombs: if pack { rear.ammo } else { rack.ammo }, flags }
        });
        let thrust = match entities.get::<Drone>(id) {
            Some(drone) => Some(wire::Thrust { air: battery_byte(drone), flags: if drone.linked { THRUST_LINKED } else { 0 } }),
            None => self.world.physics.car_thrust(id).map(|(tank, flags)| wire::Thrust { air: air_byte(tank), flags }),
        };
        let sub = entities.get::<crate::mechanics::Sub>(id).map(|sub| wire::Sub { tubes: sub.loaded(), scope: to_mrad(sub.scope), flags: if sub.mast { SUB_MAST_UP } else { 0 } });
        let titan = self.world.physics.limbs(id).map(|limbs| {
            let [[lx, ly, lz], [rx, ry, rz]] = limbs.fists.map(|fist| fist.map(to_cm_i16));
            let [[flx, fly, flz], [frx, fry, frz]] = limbs.planted.map(|foot| shared::vec3::sub(foot, pose.position).map(to_cm_i16));
            let mut flags = 0;
            for (hand, (grip, full)) in [(HANDS_GRIP_LEFT, HANDS_FULL_LEFT), (HANDS_GRIP_RIGHT, HANDS_FULL_RIGHT)].into_iter().enumerate() {
                if limbs.closed[hand] {
                    flags |= grip;
                }
                if self.world.physics.held_car(id, hand).is_some() || crate::mechanics::held_in_fist(&self.world, id, hand).is_some() {
                    flags |= full;
                }
            }
            let head = entities.get::<crate::mechanics::TitanHead>(id).copied().unwrap_or_default();
            wire::Titan {
                lx,
                ly,
                lz,
                rx,
                ry,
                rz,
                flx,
                fly,
                flz,
                frx,
                fry,
                frz,
                flags,
                step: limbs.step.to_byte(),
                weight: (limbs.weight.clamp(0.0, 1.0) * 255.0).round() as u8,
                head_yaw: to_mrad(head.yaw),
                head_pitch: to_mrad(head.pitch),
            }
        });
        Some(Replicated {
            kind: Some(wire::Kind { kind: vehicle.kind }),
            sub,
            titan,
            place: Some(wire::Place { x, y, z }),
            orientation: Some(wire::Orientation { qx, qy, qz }),
            bend: pose.bend.map(|bend| {
                let [qx, qy, qz] = pack_quat(bend.turn);
                wire::Bend { qx, qy, qz }
            }),
            steer: Some(wire::Steer {
                steer: to_axis(pose.steer),
                throttle: driver.and_then(|_| self.world.physics.car_throttle(id)).map_or(0, to_axis),
                slip: driver.and_then(|_| self.world.physics.car_slip(id)).map_or(0, to_axis),
            }),
            turret,
            pintle,
            thrust,
            arms,
            // Only while its lamps or its siren are on, or once it has gone up: most vehicles send no flags at all.
            flags: {
                let flags = if vehicle.lamp { FLAG_LAMP } else { 0 } | if vehicle.siren { FLAG_SIREN } else { 0 } | if entities.has::<Wreck>(id) { FLAG_WRECKED } else { 0 };
                (flags != 0).then_some(wire::Flags { flags, stance: STANCE_STANDING, held: 0 })
            },
            health: Some(wire::Health { hp: entities.get::<Health>(id).map_or(0, |health| health.hp) }),
            damage: (vehicle.damage != [0; shared::protocol::DAMAGE_SLOTS]).then_some(wire::Damage { parts: vehicle.damage }),
            canopy: entities.get::<crate::mechanics::airdrop::Canopy>(id).filter(|canopy| canopy.hangs()).map(|canopy| wire::Canopy { fill: (canopy.fill * 255.0).round() as u8 }),
            // The ramp of a transport plane goes for its back door.
            doors: entities.get::<crate::mechanics::airdrop::Load>(id).map(|load| wire::Doors { left: 0, right: 0, back: (load.ramp * 255.0).round() as u8, gone: 0 }).or_else(|| (vehicle.doors.open | vehicle.doors.gone != 0).then(|| {
                let swing = |n: usize| shared::vehicles::vehicle_def(vehicle.kind).doors.get(n).map_or(0, |door| vehicle.doors.share(n, door.swing));
                wire::Doors { left: swing(0), right: swing(1), back: swing(2), gone: vehicle.doors.gone }
            })),
            side: entities.get::<crate::battle::Enlisted>(id).map(|enlisted| wire::Side { team: enlisted.0 }),
            drive: driver.filter(|&driver| entities.has::<Player>(driver)).and_then(|_| self.drive(id)),
            swing: driver.filter(|&driver| entities.has::<Player>(driver)).and_then(|_| self.world.physics.car_swing(id)).map(|swing| {
                let [wx, wy, wz] = swing.map(to_milli_i16);
                wire::Swing { wx, wy, wz }
            }),
            ..Default::default()
        })
    }

    /// The exact motion of vehicle `id`, for its driver's own prediction.
    fn drive(&self, id: u32) -> Option<wire::Drive> {
        let motion = self.world.physics.car_motion(id)?;
        let [vx, vy, vz] = motion.linvel.map(to_cm_i16);
        let [wx, wy, wz] = motion.angvel.map(to_milli_i16);
        Some(wire::Drive { vx, vy, vz, wx, wy, wz, steer: to_milli_i16(motion.steer), spin: to_milli_i16(motion.spin) })
    }

    /// The entities player `id` owns: themself, and the vehicle they drive.
    pub(crate) fn owned(&self, id: u32) -> [Option<u32>; 2] {
        let driving = self.world.entities.get::<Player>(id).and_then(|player| player.seat).filter(|seat| seat.index == 0).map(|seat| seat.vehicle);
        [Some(id), driving]
    }
}

/// A standing player (or one flying a drone, kneeling over the controls), or a swimming one, with
/// their eyes `under` the water or not. A swimmer's gun is put away, as is that of one under a canopy.
fn soldier(player: &Player, alive: bool, under: bool) -> Replicated {
    let c = &player.character;
    let mut flags = 0;
    if c.grounded {
        flags |= FLAG_GROUNDED;
    }
    if !alive {
        flags |= FLAG_DEAD;
    }
    if (player.input.buttons() & BUTTON_CROUCH != 0 && !c.swimming) || player.seat.is_some() || player.lift.is_some() {
        flags |= FLAG_CROUCHING;
    }
    // A swimmer's hands are empty, and so are they but for the lines under a canopy: what they hold is put away.
    let held = if c.swimming || c.chute { 0 } else { player.held().item };
    if alive && player.input.buttons() & BUTTON_ALT != 0 && shared::items::fills_hands(held) {
        flags |= FLAG_AIMING;
    }
    if alive && player.hands.reload_left > 0 && held != 0 {
        flags |= FLAG_RELOADING;
    }
    let stance = if c.swimming && under {
        STANCE_DIVE
    } else if c.swimming {
        STANCE_SWIM
    } else if c.lying() { STANCE_DOWN } else if player.surrendered { STANCE_SURRENDER } else if c.chute { STANCE_CHUTE } else if c.prone { STANCE_PRONE } else { STANCE_STANDING };
    let [x, y, z] = c.position.map(to_cm);
    let reach = c.ape.map(|ape| {
        let [[lx, ly, lz], [rx, ry, rz]] = ape.reach.map(|hand| hand.map(to_cm_i16));
        wire::Reach { lx, ly, lz, rx, ry, rz, flags: ape.touching }
    });
    Replicated {
        // An ape is seen as one wherever it is. Only on its hands does it have a `reach`, and its
        // `place` is then the middle of the ape's shorter capsule.
        kind: Some(wire::Kind { kind: if player.ape { KIND_APE } else { KIND_SOLDIER } }),
        reach,
        place: Some(wire::Place { x, y, z }),
        heading: Some(wire::Heading { yaw: to_mrad(c.yaw) }),
        // Where they look up or down, so others see the gun pointed there.
        look: Some(wire::Look { pitch: player.input.pitch() }),
        motion: Some(wire::Motion { vy: to_cm_i16(c.vy), knock_x: to_cm_i16(c.knock[0]), knock_z: to_cm_i16(c.knock[1]) }),
        flags: Some(wire::Flags { flags, stance, held }),
        ..Default::default()
    }
}

/// The air a player has left, 0..=255 of `BREATH_FULL`.
fn breath_byte(breath: u16) -> u8 {
    (u32::from(breath.min(BREATH_FULL)) * 255 / u32::from(BREATH_FULL)) as u8
}

/// How far the player's reload or bandage has got, 0..=255, or 0 when none is going on.
fn progress(player: &Player) -> u8 {
    use shared::items::{BANDAGE_TICKS, def};
    let (left, total) = if player.hands.channel_left > 0 {
        (player.hands.channel_left, BANDAGE_TICKS)
    } else if player.hands.reload_left > 0 {
        (player.hands.reload_left, def(player.held().item).map_or(1, |d| d.reload_ticks.max(1)))
    } else {
        return 0;
    };
    let done = 1.0 - left as f32 / total as f32;
    ((done * 255.0).round() as u8).max(1)
}

#[cfg(test)]
mod tests;
