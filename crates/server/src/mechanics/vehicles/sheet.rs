//! The vehicle overview's numbers (`docs/VEHICLES.md#the-vehicle-overview`): every kind in `VEHICLES`, with its
//! archetype, health, crew, mobility, size, mass, armour and weapons, written to
//! `docs/vehicles/vehicles.json` when the test runs under `VEHICLE_SHEET=1`. The page is built from that
//! file by `tools/vehicles/build_overview.mjs`.

use crate::mechanics::projectiles::{burst_of, pen_of};
use serde_json::{Value, json};
use shared::armor::{On, Part, Pen, Plate};
use shared::consts::*;
use shared::mounts::{Aim, Ammo, Fire, MountDef, Need, Refill};
use shared::protocol::*;
use shared::vehicles::{Exposure, Lift, Role, VEHICLES, VehicleDef, drone_def, vehicle_def};

/// Each kind's file name, its archetype on the page and the model it is drawn with (`None` for a kind
/// drawn in code), in the order the page lists them within an archetype.
const KINDS: &[(u8, &str, &str, Option<&str>)] = &[
    (KIND_SAAB_900, "saab_900", "Civilian cars", Some("saab_900")),
    (KIND_SAAB_9000, "saab_9000", "Civilian cars", Some("saab_9000")),
    (KIND_VOLVO_240, "volvo_240", "Civilian cars", Some("volvo_240")),
    (KIND_VOLVO_740, "volvo_740", "Civilian cars", Some("volvo_740")),
    (KIND_GTI, "gti", "Civilian cars", Some("gti")),
    (KIND_KADETT, "kadett", "Civilian cars", Some("kadett")),
    (KIND_SPORTS, "sports", "Civilian cars", Some("sports")),
    (KIND_OMEGA, "omega", "Civilian cars", Some("omega")),
    (KIND_SIERRA, "sierra", "Civilian cars", Some("sierra")),
    (KIND_ESCORT, "escort", "Civilian cars", Some("escort")),
    (KIND_ROADSTER, "roadster", "Civilian cars", Some("roadster")),
    (KIND_SCANNER, "scanner", "Civilian cars", Some("scanner")),
    (KIND_EPA, "epa", "Civilian cars", Some("epa")),
    (KIND_TRANSPORTER, "transporter", "Service & utility", Some("transporter")),
    (KIND_BUS, "bus", "Service & utility", Some("bus")),
    (KIND_POLICE_CAR, "police_car", "Service & utility", Some("police_car")),
    (KIND_POLICE_VAN, "police_van", "Service & utility", Some("police_van")),
    (KIND_AMBULANCE, "ambulance", "Service & utility", Some("ambulance")),
    (KIND_GOLF_CART, "golf_cart", "Service & utility", Some("golf_cart")),
    (KIND_SNOWMOBILE, "snowmobile", "Snow", Some("snowmobile")),
    (KIND_SNOWRACER, "snowracer", "Snow", Some("snowracer")),
    (KIND_JEEP, "jeep", "Light armed", Some("jeep")),
    (KIND_ARMY_JEEP, "army_jeep", "Light armed", Some("army_jeep")),
    (KIND_RG32, "rg32", "Light armed", Some("rg32")),
    (KIND_TANK, "tank", "Armour", Some("tank")),
    (KIND_STRV122, "strv122", "Armour", Some("strv122")),
    (KIND_STRV, "strv", "Armour", Some("strvs")),
    (KIND_STRF, "strf", "Armour", Some("strf")),
    (KIND_PBV, "pbv", "Armour", Some("pbv")),
    (KIND_AMV, "amv", "Armour", Some("amv")),
    (KIND_BV206, "bv206", "Armour", Some("bv206")),
    (KIND_HIMARS, "himars", "Armour", Some("himars")),
    (KIND_MORTAR, "mortar", "Guns", None),
    (KIND_PAK, "pak", "Guns", None),
    (KIND_HELI, "heli", "Aircraft", Some("heli")),
    (KIND_AIR_AMBULANCE, "air_ambulance", "Aircraft", Some("air_ambulance")),
    (KIND_HUEY, "huey", "Aircraft", Some("huey")),
    (KIND_PLANE, "plane", "Aircraft", Some("plane")),
    (KIND_SPITFIRE, "spitfire", "Aircraft", Some("spitfire")),
    (KIND_PE2, "pe2", "Aircraft", Some("pe2")),
    (KIND_CARGO_PLANE, "cargo_plane", "Aircraft", Some("cargo_plane")),
    (KIND_SEAPLANE, "seaplane", "Aircraft", Some("seaplane")),
    (KIND_ION, "ion", "Aircraft", Some("ion")),
    (KIND_ANVIL, "anvil", "Aircraft", Some("anvil")),
    (KIND_SKUA, "skua", "Aircraft", Some("skua")),
    (KIND_CB90, "cb90", "Boats", Some("cb90")),
    (KIND_RAFT, "raft", "Boats", None),
    (KIND_SUBMARINE, "submarine", "Boats", None),
    (KIND_WALKER, "walker", "Walkers", Some("walker")),
    (KIND_HEN, "hen", "Walkers", Some("hen")),
    (KIND_TUPP, "tupp", "Walkers", Some("tupp")),
    (KIND_TITAN, "titan", "Walkers", Some("titan")),
    (KIND_SKUA_ROBOT, "skua_robot", "Walkers", Some("skua")),
    (KIND_DRONE, "drone", "Drones & missiles", None),
    (KIND_LOITER, "loiter", "Drones & missiles", None),
    (KIND_MISSILE, "missile", "Drones & missiles", None),
    (KIND_GMLRS, "gmlrs", "Drones & missiles", None),
];

/// The order the archetypes are listed in.
const ARCHETYPES: &[&str] = &["Civilian cars", "Service & utility", "Snow", "Light armed", "Armour", "Guns", "Aircraft", "Boats", "Walkers", "Drones & missiles"];

fn seconds(ticks: u32) -> f32 {
    ticks as f32 / TICK_RATE as f32
}

fn degrees(radians: f32) -> f32 {
    radians.to_degrees()
}

fn projectile_name(kind: u8) -> &'static str {
    match kind {
        PROJECTILE_ROCKET => "Rocket",
        PROJECTILE_SHELL => "AP shell",
        PROJECTILE_HE => "HE shell",
        PROJECTILE_CANNON => "Autocannon HE",
        PROJECTILE_CANNON_AP => "Autocannon AP",
        PROJECTILE_BOMB => "Bomb",
        PROJECTILE_MORTAR => "Mortar bomb",
        PROJECTILE_AMV_BOMB => "120 mm mortar bomb",
        PROJECTILE_EGG => "Egg",
        PROJECTILE_ROTARY => "Rotary cannon round",
        PROJECTILE_SMOKE => "Smoke canister",
        PROJECTILE_TORPEDO => "Torpedo",
        _ => "Projectile",
    }
}

fn weapon_name(weapon: u8) -> &'static str {
    match weapon {
        WEAPON_MG => "Machine gun",
        WEAPON_AUTOCANNON => "Autocannon",
        WEAPON_LASER => "Laser",
        WEAPON_BLASTER => "Blaster",
        WEAPON_ROTARY => "Rotary cannon",
        WEAPON_SHELL => "Gun",
        WEAPON_ROCKET => "Rockets",
        _ => "Gun",
    }
}

fn pen(pen: Pen) -> Value {
    json!({ "near": pen.near, "far": pen.far, "farM": pen.far_m, "kind": format!("{:?}", pen.kind), "calibre": pen.calibre })
}

/// What a projectile of `kind` does when it bursts, and what it goes through.
fn round(kind: u8) -> Value {
    let burst = burst_of(kind);
    json!({
        "name": projectile_name(kind),
        "blastDamage": burst.map(|b| b.damage),
        "blastRadius": burst.map(|b| b.radius),
        "pen": pen(pen_of(kind)),
    })
}

fn fire(fire: Fire) -> Value {
    match fire {
        Fire::Shell { kind, alt, speed, ttl, .. } => json!({
            "type": "shell", "name": if kind == PROJECTILE_MORTAR || kind == PROJECTILE_AMV_BOMB { "Mortar" } else if kind == PROJECTILE_CANNON || kind == PROJECTILE_CANNON_AP { "Autocannon" } else if kind == PROJECTILE_ROTARY { "Rotary cannon" } else { "Main gun" },
            "speed": speed, "rangeS": seconds(ttl),
            "rounds": if alt == kind { vec![round(kind)] } else { vec![round(kind), round(alt)] },
        }),
        Fire::Rocket { kind, speed, ttl } => json!({ "type": "rocket", "name": if kind == PROJECTILE_TORPEDO { "Torpedoes" } else { "Rockets" }, "speed": speed, "rangeS": seconds(ttl), "rounds": [round(kind)] }),
        Fire::Bullet { damage, vehicle, plane, weapon, range, pen: p, .. } => json!({
            "type": "bullet", "name": weapon_name(weapon), "speed": BULLET_SPEED, "range": range,
            "damage": damage, "vehicleDamage": vehicle, "planeDamage": plane, "pen": pen(p),
        }),
        Fire::Beam { charge, burn, recover, radius, damage, vehicle, plane, range, pen: p, .. } => json!({
            "type": "beam", "name": "Laser", "range": range, "charge": seconds(charge), "burn": seconds(burn), "recover": seconds(recover),
            "radius": radius, "damage": damage, "vehicleDamage": vehicle, "planeDamage": plane, "pen": pen(p),
        }),
        Fire::Drop { kind, .. } => json!({ "type": "drop", "name": match kind { PROJECTILE_EGG => "Eggs", PROJECTILE_AMV_BOMB => "Mortar", _ => "Bombs" }, "rounds": [round(kind)] }),
        Fire::Salvo { kind, count, speed, .. } => json!({ "type": "salvo", "name": "Smoke dischargers", "count": count, "speed": speed, "rounds": [{ "name": projectile_name(kind) }] }),
        Fire::Guided { kind, speed, .. } => {
            let missile = drone_def(kind);
            json!({
                "type": "guided", "name": vehicle_def(kind).name, "speed": speed,
                "rounds": [{ "name": vehicle_def(kind).name, "blastDamage": missile.damage, "blastRadius": missile.blast_radius, "range": missile.range, "flightS": seconds(missile.energy_ticks) }],
            })
        }
    }
}

fn aim(aim: Aim) -> Value {
    let pitch = |(low, high): (f32, f32)| json!([degrees(low), degrees(high)]);
    match aim {
        Aim::Fixed => json!({ "type": "fixed" }),
        Aim::Converge { at } => json!({ "type": "converge", "at": at }),
        Aim::Turret { slew, pitch: p, pitch_slew } => json!({ "type": "turret", "slew": degrees(slew), "pitch": pitch(p), "pitchSlew": degrees(pitch_slew) }),
        Aim::Bore { pitch: p, slew } => json!({ "type": "bore", "pitch": pitch(p), "pitchSlew": degrees(slew) }),
        Aim::Mount { centre, yaw_limit, pitch: p, slew } => json!({ "type": "mount", "centre": degrees(centre), "yawLimit": yaw_limit.map(degrees), "pitch": pitch(p), "slew": degrees(slew) }),
        Aim::Lob { slew, dial, .. } => json!({ "type": "lob", "slew": degrees(slew), "minRange": dial.min, "maxRange": dial.max }),
        Aim::Pintle { yaw_limit, pitch: p, slew } => json!({ "type": "pintle", "yawLimit": degrees(yaw_limit), "pitch": pitch(p), "slew": degrees(slew) }),
        Aim::Launcher { slew, pitch: p, pitch_slew, .. } => json!({ "type": "launcher", "slew": degrees(slew), "pitch": pitch(p), "pitchSlew": degrees(pitch_slew) }),
    }
}

fn ammo(ammo: Option<Ammo>) -> Value {
    ammo.map_or(Value::Null, |Ammo { full, refill }| {
        let (how, ticks) = match refill {
            Refill::Regrow(t) => ("regrow", t),
            Refill::Reload(t) => ("reload", t),
        };
        json!({ "full": full, "refill": how, "refillS": seconds(ticks) })
    })
}

fn need(need: &Need) -> String {
    match need {
        Need::Upright => "upright".into(),
        Need::Turret => "turret on".into(),
        Need::Untowed => "not towed".into(),
        Need::Breech => "breech intact".into(),
        Need::Height(h) => format!("{h} m up"),
        Need::Clear(a) => format!("{:.0}° off the nose", degrees(*a)),
        Need::Released(_) => "not punching".into(),
    }
}

fn mount(mount: &MountDef) -> Value {
    json!({
        "seat": mount.seat,
        "fire": fire(mount.fire),
        "aim": aim(mount.aim),
        "cooldownS": seconds(mount.cooldown),
        "rpm": if mount.cooldown > 0 { 60.0 / seconds(mount.cooldown) } else { 0.0 },
        "spreadDeg": degrees(mount.spread),
        // Rounds until the barrels jam from cold, and so seconds of the trigger held.
        "jamRounds": if mount.heat > 0.0 { Some((255.0 / mount.heat).ceil()) } else { None },
        "ammo": ammo(mount.ammo),
        "needs": mount.needs.iter().map(need).collect::<Vec<_>>(),
        "sight": mount.sight,
        "standIn": mount.stand_in,
    })
}

fn plate(def: &VehicleDef, plate: &Plate) -> Value {
    let on = match plate.on {
        On::Hull => "hull".to_string(),
        On::Any => "any".to_string(),
        On::Solid(i) => match def.spec.solids.get(i as usize).map(|s| s.role) {
            Some(Role::Turret) => "turret".to_string(),
            _ => format!("solid {i}"),
        },
    };
    json!({
        "name": plate.name, "on": on, "face": plate.face.map(|f| format!("{f:?}")), "mm": plate.mm,
        "slope": plate.slope, "ricochet": plate.ricochet, "slit": plate.slit, "glass": plate.glass, "weak": plate.weak,
    })
}

fn part(part: Part) -> String {
    match part {
        Part::Crew(seat) => format!("Crew (seat {seat})"),
        Part::TrackLeft => "Left track".into(),
        Part::TrackRight => "Right track".into(),
        Part::WingLeft => "Left wing".into(),
        Part::WingRight => "Right wing".into(),
        Part::LegLeft => "Left leg".into(),
        Part::LegRight => "Right leg".into(),
        Part::TailRotor => "Tail rotor".into(),
        other => format!("{other:?}"),
    }
}

/// How it moves, in a word: a tracked hull (one with tracks to shoot off) and a towed gun are on wheels
/// as far as the physics goes.
fn lift(def: &VehicleDef) -> &'static str {
    match def.spec.lift {
        Lift::Wheels if def.body.towed => "Towed",
        Lift::Wheels if def.armor.modules.iter().any(|m| m.part == Part::TrackLeft) => "Tracks",
        Lift::Wheels if def.spec.runners.is_some() => "Runners",
        Lift::Wheels => "Wheels",
        Lift::Rotor => "Rotor",
        Lift::Wing => "Wing",
        Lift::Walker => "Legs",
        Lift::Drone => "Quadcopter",
        Lift::Loiter(_) => "Delta wing",
        Lift::Dive => "Submarine",
        Lift::Boat(_) => "Hull (boat)",
        Lift::Missile(_) => "Missile",
        Lift::Fighter(_) => "Ion engines",
    }
}

/// The fastest it goes on its own power, m/s, as its kind of movement is tuned.
fn top_speed(def: &VehicleDef) -> f32 {
    let spec = &def.spec;
    if let Some(airframe) = spec.airframe {
        return (airframe.thrust / airframe.drag).sqrt();
    }
    if let Some(gait) = spec.gait {
        return gait.max_speed;
    }
    if let Lift::Fighter(fighter) = spec.lift {
        return fighter.top_speed;
    }
    if let Lift::Loiter(flight) | Lift::Missile(flight) = spec.lift {
        return flight.speed;
    }
    match def.kind {
        // A helicopter's top speed comes out of its rotor and drag rather than one number: these are
        // what `heli.rs`, `air_ambulance.rs` and `huey.rs` say they make flat out.
        KIND_HELI => 50.0,
        KIND_AIR_AMBULANCE => 62.0,
        KIND_HUEY => 55.0,
        KIND_DRONE => shared::vehicles::drone::DRONE_SPEED,
        _ => spec.max_speed,
    }
}

fn vehicle(def: &VehicleDef, slug: &str, archetype: &str, model: Option<&str>) -> Value {
    let spec = &def.spec;
    let [hx, hy, _] = spec.half_extents;
    let [front, back] = spec.span();
    let turret = spec.solids.iter().any(|s| s.role == Role::Turret);
    let crew = match def.crew {
        Exposure::Sealed => "Sealed in armour",
        Exposure::Open => "In the open",
        Exposure::Glazed => "Behind glass",
        Exposure::Armoured => "Behind armoured glass",
    };
    json!({
        "kind": def.kind,
        "slug": slug,
        "name": def.name,
        "archetype": archetype,
        "model": model,
        "hp": def.hp,
        "turretHp": if turret { Some(TANK_TURRET_HP) } else { None },
        "doors": def.doors.iter().map(|d| json!({ "seat": d.seat, "hp": d.hp })).collect::<Vec<_>>(),
        "seats": def.seats,
        "crew": crew,
        "crewGuns": def.crew_guns,
        "mountSeat": def.mount_seat.map(|m| m.seat),
        "carWheels": def.car_wheels,
        "lift": lift(def),
        "topSpeed": top_speed(def),
        "maxSpeed": spec.max_speed,
        "boostSpeed": spec.boost.map(|b| b.speed),
        "turnRateDeg": degrees(spec.turn_rate),
        "engineForce": spec.engine_force,
        "drive": format!("{:?}", spec.drive),
        "airframe": spec.airframe.map(|a| json!({ "stall": a.stall_speed, "cruise": a.cruise_speed, "top": (a.thrust / a.drag).sqrt(), "floats": a.floats.is_some() })),
        "rotor": spec.rotor.map(|r| json!({ "radius": r.radius, "ceiling": r.ceiling })),
        "gait": spec.gait.map(|g| json!({ "maxSpeed": g.max_speed, "turnRateDeg": degrees(g.turn_rate), "jets": g.jets.is_some() })),
        "swim": spec.swim.map(|s| s.speed),
        "length": back - front,
        "width": 2.0 * hx,
        "height": 2.0 * hy,
        "mass": sim::hull_mass(def.kind),
        "density": spec.density,
        "armor": {
            "canvas": def.armor.canvas,
            "plates": def.armor.plates.iter().map(|p| plate(def, p)).collect::<Vec<_>>(),
            "modules": def.armor.modules.iter().map(|m| json!({ "part": part(m.part), "hp": m.hp, "turret": m.turret })).collect::<Vec<_>>(),
        },
        "mounts": def.mounts.iter().map(mount).collect::<Vec<_>>(),
        "drone": def.drone.map(|d| json!({ "flightS": seconds(d.energy_ticks), "range": d.range, "blastRadius": d.blast_radius, "damage": d.damage })),
    })
}

fn sheet() -> Value {
    let vehicles: Vec<Value> = KINDS.iter().map(|&(kind, slug, archetype, model)| vehicle(vehicle_def(kind), slug, archetype, model)).collect();
    json!({ "tickRate": TICK_RATE, "archetypes": ARCHETYPES, "vehicles": vehicles })
}

#[test]
fn every_vehicle_kind_is_on_the_overview_once_under_a_listed_archetype() {
    for def in VEHICLES {
        let rows: Vec<_> = KINDS.iter().filter(|row| row.0 == def.kind).collect();
        assert_eq!(rows.len(), 1, "{} is on the overview {} times", def.name, rows.len());
        assert!(ARCHETYPES.contains(&rows[0].2), "{}'s archetype {} is not listed", def.name, rows[0].2);
    }
    assert_eq!(KINDS.len(), VEHICLES.len());
}

#[test]
fn every_overview_model_is_a_file_the_client_has() {
    let models = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../client/public/models");
    for (_, slug, _, model) in KINDS {
        if let Some(model) = model {
            assert!(models.join(format!("{model}.glb")).exists(), "{slug}'s model {model}.glb is missing");
        }
    }
}

#[test]
fn writes_the_vehicle_sheet() {
    let sheet = sheet();
    let tank = sheet["vehicles"].as_array().unwrap().iter().find(|v| v["slug"] == "tank").unwrap();
    assert_eq!(tank["hp"], 250);
    if std::env::var("VEHICLE_SHEET").is_ok() {
        let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/vehicles/vehicles.json");
        std::fs::create_dir_all(out.parent().unwrap()).unwrap();
        std::fs::write(out, serde_json::to_string_pretty(&sheet).unwrap()).unwrap();
    }
}
