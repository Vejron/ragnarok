// GENERATED from crates/shared/src/replicated.rs by its tests. Do not edit: change the Rust and
// run `UPDATE_PARITY=1 cargo test -p shared`. What each unit means, and how it blends, is documented
// at `UNITS` there.

import { angle, items, lerp, rotation, rotationOf } from './blending'
import type { Components } from '@/net/components.generated'
import type { Entity } from './units'

/** Entity `w`, as the wire has it, in the game's units. A component with no units is `w`'s own. */
export function toGame(w: Components): Entity {
  return {
    place: w.place && { x: w.place.x / 100, y: w.place.y / 100, z: w.place.z / 100 },
    heading: w.heading && { yaw: w.heading.yaw / 1000 },
    look: w.look && { pitch: w.look.pitch / 1000 },
    motion: w.motion && { vy: w.motion.vy / 100, knock_x: w.motion.knock_x / 100, knock_z: w.motion.knock_z / 100 },
    orientation: w.orientation && rotationOf(w.orientation.qx, w.orientation.qy, w.orientation.qz),
    steer: w.steer && { steer: Math.max(-1, Math.min(1, w.steer.steer / 127)), throttle: Math.max(-1, Math.min(1, w.steer.throttle / 127)), slip: Math.max(-1, Math.min(1, w.steer.slip / 127)) },
    flags: w.flags,
    drive: w.drive && { vx: w.drive.vx / 100, vy: w.drive.vy / 100, vz: w.drive.vz / 100, wx: w.drive.wx / 1000, wy: w.drive.wy / 1000, wz: w.drive.wz / 1000, steer: w.drive.steer / 1000, spin: w.drive.spin / 1000 },
    vitals: w.vitals && { hp: w.vitals.hp, progress: w.vitals.progress / 255, spent: w.vitals.spent, winded: w.vitals.winded, parts: w.vitals.parts, down: w.vitals.down, strain: w.vitals.strain, breath: w.vitals.breath / 255, ghost: w.vitals.ghost, block: w.vitals.block, wanted: w.vitals.wanted },
    velocity: w.velocity && { vx: w.velocity.vx / 100, vy: w.velocity.vy / 100, vz: w.velocity.vz / 100 },
    turret: w.turret && { yaw: w.turret.yaw / 1000, pitch: w.turret.pitch / 1000, shots: w.turret.shots, range: w.turret.range / 10, heat: w.turret.heat / 255, flags: w.turret.flags },
    thrust: w.thrust && { air: w.thrust.air / 255, flags: w.thrust.flags },
    titan: w.titan && { lx: w.titan.lx / 100, ly: w.titan.ly / 100, lz: w.titan.lz / 100, rx: w.titan.rx / 100, ry: w.titan.ry / 100, rz: w.titan.rz / 100, flx: w.titan.flx / 100, fly: w.titan.fly / 100, flz: w.titan.flz / 100, frx: w.titan.frx / 100, fry: w.titan.fry / 100, frz: w.titan.frz / 100, flags: w.titan.flags, step: w.titan.step, weight: w.titan.weight / 255, head_yaw: w.titan.head_yaw / 1000, head_pitch: w.titan.head_pitch / 1000 },
    hotbar: w.hotbar,
    arms: w.arms && { shots: w.arms.shots, heat: w.arms.heat / 255, rear_heat: w.arms.rear_heat / 255, bombs: w.arms.bombs, flags: w.arms.flags },
    struck: w.struck && { count: w.struck.count, part: w.struck.part, amount: w.struck.amount, yaw: w.struck.yaw / 1000, x: w.struck.x / 100, y: w.struck.y / 100, z: w.struck.z / 100 },
    health: w.health,
    kind: w.kind,
    projectile: w.projectile,
    pickup: w.pickup,
    seated: w.seated && { vehicle: w.seated.vehicle, seat: w.seated.seat, step: w.seated.step / 255 },
    fuel: w.fuel && { level: w.fuel.level / 255 },
    damage: w.damage,
    limbs: w.limbs,
    carry: w.carry,
    pintle: w.pintle && { yaw: w.pintle.yaw / 1000, pitch: w.pintle.pitch / 1000, shots: w.pintle.shots, heat: w.pintle.heat / 255, flags: w.pintle.flags },
    fell: w.fell,
    sub: w.sub && { tubes: w.sub.tubes, scope: w.sub.scope / 1000, flags: w.sub.flags },
    lifted: w.lifted,
    held: w.held,
    doors: w.doors && { left: w.doors.left / 255, right: w.doors.right / 255, gone: w.doors.gone },
    reach: w.reach && { lx: w.reach.lx / 100, ly: w.reach.ly / 100, lz: w.reach.lz / 100, rx: w.reach.rx / 100, ry: w.reach.ry / 100, rz: w.reach.rz / 100, flags: w.reach.flags },
    gripped: w.gripped,
  }
}

/**
 * `a` and `b`, two snapshots of one entity, a fraction `t` of the way from `a` to `b`. A component only
 * one of them has is the nearer snapshot's to have or not.
 */
export function blend(a: Entity, b: Entity, t: number): Entity {
  if (a === b) return a
  const near = t < 0.5 ? a : b
  return {
    place: a.place && b.place ? (a.place === b.place || (a.place.x === b.place.x && a.place.y === b.place.y && a.place.z === b.place.z) ? b.place : { x: lerp(a.place.x, b.place.x, t), y: lerp(a.place.y, b.place.y, t), z: lerp(a.place.z, b.place.z, t) }) : near.place,
    heading: a.heading && b.heading ? (a.heading === b.heading || (a.heading.yaw === b.heading.yaw) ? b.heading : { yaw: angle(a.heading.yaw, b.heading.yaw, t) }) : near.heading,
    look: a.look && b.look ? (a.look === b.look || (a.look.pitch === b.look.pitch) ? b.look : { pitch: angle(a.look.pitch, b.look.pitch, t) }) : near.look,
    motion: a.motion && b.motion ? (a.motion === b.motion || (a.motion.vy === b.motion.vy && a.motion.knock_x === b.motion.knock_x && a.motion.knock_z === b.motion.knock_z) ? b.motion : { vy: lerp(a.motion.vy, b.motion.vy, t), knock_x: lerp(a.motion.knock_x, b.motion.knock_x, t), knock_z: lerp(a.motion.knock_z, b.motion.knock_z, t) }) : near.motion,
    orientation: a.orientation && b.orientation ? (a.orientation === b.orientation || (a.orientation.qx === b.orientation.qx && a.orientation.qy === b.orientation.qy && a.orientation.qz === b.orientation.qz && a.orientation.qw === b.orientation.qw) ? b.orientation : rotation(a.orientation, b.orientation, t)) : near.orientation,
    steer: a.steer && b.steer ? (a.steer === b.steer || (a.steer.steer === b.steer.steer && a.steer.throttle === b.steer.throttle && a.steer.slip === b.steer.slip) ? b.steer : { steer: lerp(a.steer.steer, b.steer.steer, t), throttle: lerp(a.steer.throttle, b.steer.throttle, t), slip: lerp(a.steer.slip, b.steer.slip, t) }) : near.steer,
    flags: near.flags,
    drive: a.drive && b.drive ? (a.drive === b.drive || (a.drive.vx === b.drive.vx && a.drive.vy === b.drive.vy && a.drive.vz === b.drive.vz && a.drive.wx === b.drive.wx && a.drive.wy === b.drive.wy && a.drive.wz === b.drive.wz && a.drive.steer === b.drive.steer && a.drive.spin === b.drive.spin) ? b.drive : { vx: lerp(a.drive.vx, b.drive.vx, t), vy: lerp(a.drive.vy, b.drive.vy, t), vz: lerp(a.drive.vz, b.drive.vz, t), wx: angle(a.drive.wx, b.drive.wx, t), wy: angle(a.drive.wy, b.drive.wy, t), wz: angle(a.drive.wz, b.drive.wz, t), steer: angle(a.drive.steer, b.drive.steer, t), spin: angle(a.drive.spin, b.drive.spin, t) }) : near.drive,
    vitals: near.vitals,
    velocity: a.velocity && b.velocity ? (a.velocity === b.velocity || (a.velocity.vx === b.velocity.vx && a.velocity.vy === b.velocity.vy && a.velocity.vz === b.velocity.vz) ? b.velocity : { vx: lerp(a.velocity.vx, b.velocity.vx, t), vy: lerp(a.velocity.vy, b.velocity.vy, t), vz: lerp(a.velocity.vz, b.velocity.vz, t) }) : near.velocity,
    turret: a.turret && b.turret ? (a.turret === b.turret || (a.turret.yaw === b.turret.yaw && a.turret.pitch === b.turret.pitch && a.turret.shots === b.turret.shots && a.turret.range === b.turret.range && a.turret.heat === b.turret.heat && a.turret.flags === b.turret.flags) ? b.turret : { yaw: angle(a.turret.yaw, b.turret.yaw, t), pitch: angle(a.turret.pitch, b.turret.pitch, t), shots: t < 0.5 ? a.turret.shots : b.turret.shots, range: t < 0.5 ? a.turret.range : b.turret.range, heat: t < 0.5 ? a.turret.heat : b.turret.heat, flags: t < 0.5 ? a.turret.flags : b.turret.flags }) : near.turret,
    thrust: near.thrust,
    titan: a.titan && b.titan ? (a.titan === b.titan || (a.titan.lx === b.titan.lx && a.titan.ly === b.titan.ly && a.titan.lz === b.titan.lz && a.titan.rx === b.titan.rx && a.titan.ry === b.titan.ry && a.titan.rz === b.titan.rz && a.titan.flx === b.titan.flx && a.titan.fly === b.titan.fly && a.titan.flz === b.titan.flz && a.titan.frx === b.titan.frx && a.titan.fry === b.titan.fry && a.titan.frz === b.titan.frz && a.titan.flags === b.titan.flags && a.titan.step === b.titan.step && a.titan.weight === b.titan.weight && a.titan.head_yaw === b.titan.head_yaw && a.titan.head_pitch === b.titan.head_pitch) ? b.titan : { lx: lerp(a.titan.lx, b.titan.lx, t), ly: lerp(a.titan.ly, b.titan.ly, t), lz: lerp(a.titan.lz, b.titan.lz, t), rx: lerp(a.titan.rx, b.titan.rx, t), ry: lerp(a.titan.ry, b.titan.ry, t), rz: lerp(a.titan.rz, b.titan.rz, t), flx: lerp(a.titan.flx, b.titan.flx, t), fly: lerp(a.titan.fly, b.titan.fly, t), flz: lerp(a.titan.flz, b.titan.flz, t), frx: lerp(a.titan.frx, b.titan.frx, t), fry: lerp(a.titan.fry, b.titan.fry, t), frz: lerp(a.titan.frz, b.titan.frz, t), flags: t < 0.5 ? a.titan.flags : b.titan.flags, step: t < 0.5 ? a.titan.step : b.titan.step, weight: t < 0.5 ? a.titan.weight : b.titan.weight, head_yaw: angle(a.titan.head_yaw, b.titan.head_yaw, t), head_pitch: angle(a.titan.head_pitch, b.titan.head_pitch, t) }) : near.titan,
    hotbar: a.hotbar && b.hotbar ? (a.hotbar === b.hotbar ? b.hotbar : { slots: items(a.hotbar.slots, b.hotbar.slots, (p, q) => ({ item: t < 0.5 ? p.item : q.item, count: t < 0.5 ? p.count : q.count, ammo: t < 0.5 ? p.ammo : q.ammo })) }) : near.hotbar,
    arms: near.arms,
    struck: a.struck && b.struck ? (a.struck === b.struck || (a.struck.count === b.struck.count && a.struck.part === b.struck.part && a.struck.amount === b.struck.amount && a.struck.yaw === b.struck.yaw && a.struck.x === b.struck.x && a.struck.y === b.struck.y && a.struck.z === b.struck.z) ? b.struck : { count: t < 0.5 ? a.struck.count : b.struck.count, part: t < 0.5 ? a.struck.part : b.struck.part, amount: t < 0.5 ? a.struck.amount : b.struck.amount, yaw: angle(a.struck.yaw, b.struck.yaw, t), x: lerp(a.struck.x, b.struck.x, t), y: lerp(a.struck.y, b.struck.y, t), z: lerp(a.struck.z, b.struck.z, t) }) : near.struck,
    health: near.health,
    kind: near.kind,
    projectile: near.projectile,
    pickup: near.pickup,
    seated: near.seated,
    fuel: near.fuel,
    damage: near.damage,
    limbs: near.limbs,
    carry: near.carry,
    pintle: a.pintle && b.pintle ? (a.pintle === b.pintle || (a.pintle.yaw === b.pintle.yaw && a.pintle.pitch === b.pintle.pitch && a.pintle.shots === b.pintle.shots && a.pintle.heat === b.pintle.heat && a.pintle.flags === b.pintle.flags) ? b.pintle : { yaw: angle(a.pintle.yaw, b.pintle.yaw, t), pitch: angle(a.pintle.pitch, b.pintle.pitch, t), shots: t < 0.5 ? a.pintle.shots : b.pintle.shots, heat: t < 0.5 ? a.pintle.heat : b.pintle.heat, flags: t < 0.5 ? a.pintle.flags : b.pintle.flags }) : near.pintle,
    fell: near.fell,
    sub: a.sub && b.sub ? (a.sub === b.sub || (a.sub.tubes === b.sub.tubes && a.sub.scope === b.sub.scope && a.sub.flags === b.sub.flags) ? b.sub : { tubes: t < 0.5 ? a.sub.tubes : b.sub.tubes, scope: angle(a.sub.scope, b.sub.scope, t), flags: t < 0.5 ? a.sub.flags : b.sub.flags }) : near.sub,
    lifted: near.lifted,
    held: near.held,
    doors: near.doors,
    reach: a.reach && b.reach ? (a.reach === b.reach || (a.reach.lx === b.reach.lx && a.reach.ly === b.reach.ly && a.reach.lz === b.reach.lz && a.reach.rx === b.reach.rx && a.reach.ry === b.reach.ry && a.reach.rz === b.reach.rz && a.reach.flags === b.reach.flags) ? b.reach : { lx: lerp(a.reach.lx, b.reach.lx, t), ly: lerp(a.reach.ly, b.reach.ly, t), lz: lerp(a.reach.lz, b.reach.lz, t), rx: lerp(a.reach.rx, b.reach.rx, t), ry: lerp(a.reach.ry, b.reach.ry, t), rz: lerp(a.reach.rz, b.reach.rz, t), flags: t < 0.5 ? a.reach.flags : b.reach.flags }) : near.reach,
    gripped: near.gripped,
  }
}
