//! What is heard of the vehicles and of what flies: the cases the browser's `engine.spec.ts` and
//! `vehicleaudio.spec.ts` asked of the decisions before they moved here, and the Quest's.

use shared::consts::*;
use shared::protocol::{PROJECTILE_BOMB, PROJECTILE_GRENADE, PROJECTILE_ROCKET, PROJECTILE_SHELL};

use super::flights::{MAX_FLIGHTS, MAX_SIRENS, Sound, siren_tone, told};
use super::revs::{Drive, RevState, Revs, SoundInput, gas_of, mix_of, motor_of, rolling, sound_of, squeal_gain};
use super::*;

#[test]
fn every_vehicle_kind_has_its_sound_and_an_unknown_one_is_a_jeep() {
    for def in shared::vehicles::VEHICLES {
        assert_eq!(sound_of(def.kind).kind, def.kind, "kind {} has no sound", def.kind);
    }
    let jeep = motor_of(KIND_JEEP).unwrap();
    assert_eq!(jeep.name, Drive::Gears);
    assert!(jeep.shifts.len() > 2 && jeep.redline > jeep.idle);
    assert_eq!(sound_of(250).kind, KIND_JEEP);
}

// The revs.

/// Going 10 m/s on tarmac with the throttle at 0.6.
fn running() -> SoundInput {
    SoundInput {
        speed: 10.0,
        accel: 1.0,
        climb: 0.0,
        throttle: 0.6,
        powered: true,
        hp: 100.0,
        max_hp: 100.0,
        slip: 0.0,
        ground: Ground::Tarmac,
        grounded: true,
        submerged: false,
        yaw_rate: 0.0,
        wheels: None,
        cut: false,
        jets: 0,
        rotor: None,
    }
}

/// `kind`'s revs run for `seconds` with `input`, and where they end.
fn settle_with(kind: u8, input: SoundInput, seconds: f64, revs: &mut Revs) -> RevState {
    let motor = motor_of(kind).unwrap();
    let mut state = RevState::default();
    let mut t = 0.0;
    while t < seconds {
        state = revs.step(motor, &input, 1.0 / 60.0);
        t += 1.0 / 60.0;
    }
    state
}

fn settle(kind: u8, input: SoundInput) -> RevState {
    settle_with(kind, input, 8.0, &mut Revs::default())
}

/// The mix of `kind` moving as `input` says, with its revs settled.
fn mix(kind: u8, input: SoundInput) -> revs::SoundMix {
    let motor = motor_of(kind);
    let state = motor.map_or_else(RevState::default, |_| settle(kind, input));
    mix_of(&input, motor, state)
}

#[test]
fn an_engine_idles_at_a_standstill_and_revs_up_when_the_driver_blips_it() {
    let motor = motor_of(KIND_JEEP).unwrap();
    let idle = settle(KIND_JEEP, SoundInput { speed: 0.0, throttle: 0.0, ..running() });
    assert!((idle.rpm - motor.idle).abs() < 10.0, "{}", idle.rpm);
    // Out of gear and floored, it climbs high: the clutch is still slipping.
    let revved = settle(KIND_JEEP, SoundInput { speed: 0.0, throttle: 1.0, ..running() });
    assert!(revved.rpm > motor.idle + (motor.redline - motor.idle) * 0.45);
    assert_eq!(revved.load, 1.0);
}

#[test]
fn a_car_climbs_through_its_gears_falling_back_at_each_shift_and_lifting_off_for_it() {
    let motor = motor_of(KIND_SPORTS).unwrap();
    let mut revs = Revs::default();
    let mut last = revs.step(motor, &SoundInput { speed: 0.0, throttle: 1.0, ..running() }, 1.0 / 60.0);
    let (mut shifts, mut lifted) = (0, false);
    let mut v = 0.0;
    while v <= f64::from(shared::vehicles::sports::SPORTS_MAX_SPEED) * 0.95 {
        let now = revs.step(motor, &SoundInput { speed: v, throttle: 1.0, ..running() }, 1.0 / 60.0);
        if now.gear > last.gear {
            shifts += 1;
        }
        lifted |= now.load == 0.0;
        last = now;
        v += 0.05;
    }
    assert_eq!(shifts, 4);
    assert!(lifted);
    assert!(last.rpm > motor.redline * 0.8);
}

#[test]
fn an_engine_runs_free_when_the_wheels_spin_or_leave_the_ground() {
    let gripping = settle(KIND_JEEP, SoundInput { speed: 8.0, throttle: 1.0, ..running() });
    assert!(settle(KIND_JEEP, SoundInput { speed: 8.0, throttle: 1.0, slip: 0.8, ..running() }).rpm > gripping.rpm);
    assert!(settle(KIND_JEEP, SoundInput { speed: 8.0, throttle: 1.0, grounded: false, ..running() }).rpm > gripping.rpm);
}

#[test]
fn an_engine_held_flat_out_bounces_off_the_limiter() {
    let motor = motor_of(KIND_JEEP).unwrap();
    let mut revs = Revs::default();
    let mut loads = Vec::new();
    let mut t = 0.0;
    while t < 3.0 {
        let state = revs.step(motor, &SoundInput { speed: 0.0, throttle: 1.0, grounded: false, ..running() }, 1.0 / 60.0);
        assert!(state.rpm <= motor.redline);
        if t > 2.0 {
            loads.push(state.load);
        }
        t += 1.0 / 60.0;
    }
    assert!(loads.contains(&0.0) && loads.contains(&1.0));
}

#[test]
fn a_snowmobiles_belt_holds_its_revs_while_the_speed_builds() {
    let motor = motor_of(KIND_SNOWMOBILE).unwrap();
    let range = motor.redline - motor.idle;
    let slow = settle(KIND_SNOWMOBILE, SoundInput { speed: 4.0, throttle: 1.0, ..running() });
    let fast = settle(KIND_SNOWMOBILE, SoundInput { speed: 16.0, throttle: 1.0, ..running() });
    assert!(slow.rpm > motor.idle + range * 0.5);
    assert!(fast.rpm - slow.rpm < range * 0.4);
    // Let go, and the belt lets the engine fall back to idle.
    assert!(settle(KIND_SNOWMOBILE, SoundInput { speed: 10.0, throttle: 0.0, ..running() }).rpm < motor.idle * 1.4);
}

#[test]
fn a_tank_revs_slowly_and_a_sports_car_snaps() {
    let share = |kind: u8| {
        let motor = motor_of(kind).unwrap();
        let state = settle_with(kind, SoundInput { speed: 0.0, throttle: 1.0, grounded: false, ..running() }, 0.3, &mut Revs::default());
        (state.rpm - motor.idle) / (motor.redline - motor.idle)
    };
    assert!(share(KIND_SPORTS) > share(KIND_TANK) * 2.0);
}

#[test]
fn a_boats_propeller_turns_as_the_throttle_says_however_the_waves_rock_its_speed() {
    for kind in [KIND_SUBMARINE, KIND_CB90] {
        let motor = motor_of(kind).unwrap();
        let afloat = |speed: f64, throttle: f64| SoundInput { speed, throttle, ground: Ground::Water, ..running() };
        let mut revs = Revs::default();
        settle_with(kind, afloat(4.0, 0.6), 8.0, &mut revs);
        let seen: Vec<f64> = (0..240).map(|i| revs.step(motor, &afloat(4.0 + 0.6 * (f64::from(i) / 6.0).sin(), 0.6), 1.0 / 60.0).rpm).collect();
        let spread = seen.iter().copied().fold(f64::MIN, f64::max) - seen.iter().copied().fold(f64::MAX, f64::min);
        assert!(spread / motor.redline < 0.03, "kind {kind}: {spread}");
        assert!(settle(kind, afloat(4.0, 1.0)).rpm > settle(kind, afloat(4.0, 0.3)).rpm);
    }
}

#[test]
fn an_engine_runs_down_when_nobody_drives_it() {
    let mut revs = Revs::default();
    settle_with(KIND_JEEP, SoundInput { throttle: 1.0, ..running() }, 2.0, &mut revs);
    assert!(settle_with(KIND_JEEP, SoundInput { powered: false, ..running() }, 3.0, &mut revs).rpm < 50.0);
}

#[test]
fn the_stick_against_the_roll_is_the_brake_not_the_gas() {
    assert_eq!(gas_of(-1.0, 10.0), 0.0);
    assert_eq!(gas_of(-1.0, 0.0), 1.0);
    assert_eq!(gas_of(-0.5, -6.0), 0.5);
}

// The mix.

#[test]
fn an_empty_car_is_silent_and_a_wreck_has_no_engine_but_burns() {
    assert_eq!(mix(KIND_JEEP, SoundInput { powered: false, ..running() }).engine, 0.0);
    let wreck = mix(KIND_JEEP, SoundInput { hp: 0.0, ..running() });
    assert_eq!(wreck.engine, 0.0);
    assert!(wreck.fire);
}

#[test]
fn each_kind_has_its_own_revs_and_beat() {
    let rpm = |kind: u8| mix(kind, SoundInput { speed: 8.0, ..running() }).rpm;
    assert!(rpm(KIND_SPORTS) > rpm(KIND_JEEP));
    assert!(rpm(KIND_TANK) < rpm(KIND_JEEP));
    assert!(mix(KIND_HELI, SoundInput { speed: 0.0, ..running() }).chop > 8.0);
    assert!(mix(KIND_TANK, SoundInput { speed: 8.0, ..running() }).chop > 10.0);
    assert_eq!(mix(KIND_JEEP, running()).chop, 0.0);
}

#[test]
fn the_blades_beat_harder_with_the_helicopters_collective_up() {
    let hover = mix(KIND_HELI, SoundInput { speed: 0.0, throttle: 0.0, ..running() });
    let climbing = mix(KIND_HELI, SoundInput { speed: 0.0, throttle: 1.0, ..running() });
    assert!(climbing.chop > hover.chop && climbing.load > hover.load);
}

#[test]
fn an_engine_stutters_and_hisses_as_its_health_falls() {
    let at = |hp: f64| mix(KIND_JEEP, SoundInput { hp, ..running() });
    assert_eq!(at(90.0).stutter, 0.0);
    assert!(at(30.0).stutter > 0.0);
    assert_eq!(at(30.0).hiss, 0.0);
    assert!(at(10.0).hiss > 0.0);
    assert!(at(5.0).stutter > at(30.0).stutter);
}

#[test]
fn a_bent_wheel_rattles_and_a_lost_one_grinds_but_only_while_rolling() {
    let with = |wheels: [f64; 4], speed: f64| mix(KIND_JEEP, SoundInput { wheels: Some(wheels), speed, ..running() }).rattle;
    let bent = with([0.0, 140.0, 0.0, 0.0], 10.0);
    let lost = with([0.0, 255.0, 0.0, 0.0], 10.0);
    assert!(bent > 0.0 && lost > bent);
    assert_eq!(with([0.0, 255.0, 0.0, 0.0], 0.0), 0.0);
    assert_eq!(with([0.0; 4], 10.0), 0.0);
}

#[test]
fn tyres_squeal_with_the_slip_that_marks_not_in_the_air_and_not_parked() {
    let slipping = |over: SoundInput| mix(KIND_JEEP, over).squeal;
    assert!(slipping(SoundInput { slip: 0.8, ..running() }) > 0.4);
    assert_eq!(slipping(SoundInput { slip: 0.05, ..running() }), 0.0);
    assert_eq!(slipping(SoundInput { slip: 0.8, grounded: false, ..running() }), 0.0);
    assert_eq!(slipping(SoundInput { slip: 0.8, speed: 0.0, ..running() }), 0.0);
    // A parked car's tyres still crunch, so an unpowered one keeps its ground noise.
    let coasting = mix(KIND_JEEP, SoundInput { powered: false, speed: 15.0, ground: Ground::Gravel, ..running() });
    assert!(coasting.ground > 0.0 && coasting.grit.rate > 0.0);
}

#[test]
fn a_tanks_tracks_squeal_turning_on_the_spot_and_clank_harder_on_tarmac_than_in_snow() {
    let tank = |over: SoundInput| mix(KIND_TANK, over);
    let base = running();
    assert!(tank(SoundInput { speed: 0.5, yaw_rate: 0.8, ..base }).squeal > tank(SoundInput { speed: 0.5, yaw_rate: 0.0, ..base }).squeal);
    let (tarmac, snow) = (tank(SoundInput { speed: 8.0, ground: Ground::Tarmac, ..base }), tank(SoundInput { speed: 8.0, ground: Ground::Snow, ..base }));
    assert!(tarmac.chop_level > snow.chop_level && tarmac.chop_tone > snow.chop_tone);
}

#[test]
fn a_hull_washes_through_the_water_and_a_wave_slaps_it_only_now_and_then() {
    assert!(mix(KIND_HELI, SoundInput { ground: Ground::Water, speed: 6.0, grounded: false, ..running() }).ground > 0.0);
    for kind in [KIND_SUBMARINE, KIND_SEAPLANE, KIND_CB90] {
        let afloat = mix(kind, SoundInput { ground: Ground::Water, speed: 5.0, ..running() });
        assert!(afloat.ground > 0.0 && afloat.grit.rate < 5.0 && afloat.squeal == 0.0, "kind {kind}");
    }
}

#[test]
fn under_the_surface_no_waves_are_heard_only_the_water_rushing_past() {
    let dived = mix(KIND_SUBMARINE, SoundInput { ground: Ground::Water, speed: 5.0, submerged: true, ..running() });
    assert_eq!(dived.grit.level, 0.0);
    assert!(dived.ground > 0.0 && dived.ground_hz < 300.0);
}

#[test]
fn a_plane_afloat_hears_the_water_under_it_not_the_wind_in_its_wires() {
    let afloat = mix(KIND_SEAPLANE, SoundInput { ground: Ground::Water, speed: 4.0, grounded: true, ..running() });
    assert_eq!(afloat.ground_hz, rolling(Ground::Water, 4.0, 0.0, false).roll_hz);
}

#[test]
fn every_ground_sounds_different() {
    let heard: Vec<String> = Ground::ALL.iter().map(|&ground| format!("{:?}", rolling(ground, 12.0, 0.0, false))).collect();
    let mut unique = heard.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), Ground::ALL.len());
}

#[test]
fn gravel_crunches_with_speed_louder_than_tarmac_rumbles() {
    assert!(rolling(Ground::Gravel, 20.0, 0.0, false).grit.rate > rolling(Ground::Gravel, 5.0, 0.0, false).grit.rate);
    assert!(rolling(Ground::Gravel, 20.0, 0.0, false).roll > rolling(Ground::Tarmac, 20.0, 0.0, false).roll);
    assert_eq!(rolling(Ground::Tarmac, 20.0, 0.0, false).grit.level, 0.0);
    // Spinning wheels churn more of it.
    assert!(rolling(Ground::Mud, 5.0, 0.8, false).grit.rate > rolling(Ground::Mud, 5.0, 0.0, false).grit.rate);
}

#[test]
fn tyres_squeal_loudest_on_tarmac_less_on_gravel_and_not_on_ice_or_in_water() {
    let tarmac = squeal_gain(0.8, Ground::Tarmac, 20.0);
    let gravel = squeal_gain(0.8, Ground::Gravel, 20.0);
    assert!(gravel < tarmac && gravel > 0.0);
    assert_eq!(squeal_gain(0.8, Ground::Ice, 20.0), 0.0);
    assert_eq!(squeal_gain(0.8, Ground::Water, 20.0), 0.0);
}

fn flying(over: SoundInput) -> SoundInput {
    SoundInput { grounded: false, accel: 0.0, throttle: 0.0, ..over }
}

#[test]
fn a_planes_rotary_has_no_gears_its_revs_rising_with_airspeed_and_throttle() {
    let plane = running();
    let mut last = mix(KIND_PLANE, flying(SoundInput { speed: 0.0, ..plane })).rpm;
    for v in (5..=45).step_by(5) {
        let now = mix(KIND_PLANE, flying(SoundInput { speed: f64::from(v), ..plane })).rpm;
        assert!(now > last);
        last = now;
    }
    assert!(mix(KIND_PLANE, SoundInput { throttle: 1.0, ..flying(SoundInput { speed: 30.0, ..plane }) }).rpm > mix(KIND_PLANE, flying(SoundInput { speed: 30.0, ..plane })).rpm);
    assert!(mix(KIND_PLANE, flying(SoundInput { speed: 35.0, ..plane })).chop > 20.0);
}

#[test]
fn a_planes_blip_switch_cuts_it_out_and_drops_its_revs() {
    let plane = running();
    let open = mix(KIND_PLANE, flying(SoundInput { speed: 35.0, ..plane }));
    let cut = mix(KIND_PLANE, flying(SoundInput { speed: 35.0, cut: true, ..plane }));
    assert!(cut.cut && !open.cut);
    assert_eq!(cut.load, 0.0);
    assert!(cut.rpm < open.rpm);
}

#[test]
fn a_plane_in_the_air_whistles_in_the_wind_louder_the_faster_even_without_a_pilot() {
    let plane = running();
    assert!(mix(KIND_PLANE, flying(SoundInput { speed: 40.0, ..plane })).ground > mix(KIND_PLANE, flying(SoundInput { speed: 20.0, ..plane })).ground);
    assert!(mix(KIND_PLANE, flying(SoundInput { speed: 40.0, powered: false, ..plane })).ground > 0.2);
    assert_eq!(mix(KIND_PLANE, SoundInput { speed: 0.0, grounded: true, ..plane }).ground, 0.0);
}

// What is heard.

/// A jeep running at `at`, going 10 m/s along -z.
fn jeep(id: u32, at: [f64; 3]) -> Vehicle {
    Vehicle {
        id,
        kind: KIND_JEEP,
        at,
        velocity: [0.0, 0.0, -10.0],
        speed: 10.0,
        accel: 0.0,
        climb: 0.0,
        yaw_rate: 0.0,
        throttle: 0.6,
        slip: 0.0,
        hp: 100.0,
        max_hp: 100.0,
        wheels: None,
        flags: flag::POWERED | flag::WHEELED | flag::TOUCHING,
        jets: 0,
        rotor: None,
        ground: Ground::Tarmac,
        clearance: 0.3,
    }
}

const FRAME: f64 = 1.0 / 60.0;
const EAR: [f64; 3] = [0.0; 3];
/// A listener standing still, m/s.
const STILL: [f64; 3] = [0.0; 3];

/// The ids of the voices heard, each with its flags, in order.
fn hear(audible: &mut Audible, vehicles: &[Vehicle]) -> Vec<(u32, u32)> {
    for vehicle in vehicles {
        audible.vehicle(*vehicle);
    }
    audible.hear(EAR, STILL, FRAME).voices.iter().map(|voice| (voice.id, voice.flags)).collect()
}

/// The ids of the voices running after a frame.
fn running_ids(heard: &[(u32, u32)]) -> Vec<u32> {
    let mut ids: Vec<u32> = heard.iter().filter(|(_, flags)| flags & heard::STOP == 0).map(|(id, _)| *id).collect();
    ids.sort_unstable();
    ids
}

#[test]
fn a_running_vehicle_in_earshot_is_heard_and_an_empty_or_distant_one_is_not() {
    let mut audible = Audible::new();
    let heard = hear(&mut audible, &[jeep(1, [20.0, 0.0, 0.0]), Vehicle { flags: flag::WHEELED, ..jeep(2, [30.0, 0.0, 0.0]) }, jeep(3, [500.0, 0.0, 0.0])]);
    assert_eq!(heard, [(1, heard::START)]);
    // Heard again, it goes on; gone, it stops.
    assert_eq!(hear(&mut audible, &[jeep(1, [20.0, 0.0, 0.0])]), [(1, 0)]);
    assert_eq!(hear(&mut audible, &[]), [(1, heard::STOP)]);
    assert_eq!(hear(&mut audible, &[]), []);
}

#[test]
fn the_nearest_six_are_heard_with_the_listeners_own_first() {
    let mut audible = Audible::new();
    let cars: Vec<Vehicle> = (0..10).map(|n| jeep(n + 1, [10.0 + 10.0 * f64::from(n), 0.0, 0.0])).collect();
    assert_eq!(running_ids(&hear(&mut audible, &cars)), [1, 2, 3, 4, 5, 6]);
    // The one sat in is kept even though it is listed last and furthest, heard in the seat.
    let mut sat = cars.clone();
    sat[9].flags |= flag::OWN;
    let heard = hear(&mut audible, &sat);
    assert_eq!(running_ids(&heard), [1, 2, 3, 4, 5, 10]);
    assert!(heard.contains(&(10, heard::START | heard::OWN)) && heard.contains(&(6, heard::STOP)));
    assert_eq!(audible.voices[0].tune.at, None, "its own is heard where the listener is");
}

#[test]
fn getting_in_makes_the_voice_again_heard_in_the_seat_and_getting_out_again_where_it_is() {
    let mut audible = Audible::new();
    let car = jeep(1, [5.0, 0.0, 0.0]);
    hear(&mut audible, &[car]);
    assert_eq!(hear(&mut audible, &[Vehicle { flags: car.flags | flag::OWN, ..car }]), [(1, heard::START | heard::OWN)]);
    assert_eq!(hear(&mut audible, &[Vehicle { flags: car.flags | flag::OWN, ..car }]), [(1, heard::OWN)]);
    assert_eq!(hear(&mut audible, &[car]), [(1, heard::START)]);
}

#[test]
fn a_vehicle_that_changes_kind_is_heard_with_its_new_engine() {
    let mut audible = Audible::new();
    let jet = Vehicle { kind: KIND_SKUA, ..jeep(1, [5.0, 0.0, 0.0]) };
    hear(&mut audible, &[jet]);
    assert_eq!(hear(&mut audible, &[jet]), [(1, 0)]);
    assert_eq!(hear(&mut audible, &[Vehicle { kind: KIND_SKUA_ROBOT, ..jet }]), [(1, heard::START)]);
    assert_eq!(hear(&mut audible, &[Vehicle { kind: KIND_SKUA_ROBOT, ..jet }]), [(1, 0)]);
}

#[test]
fn a_wreck_burns_and_a_scraping_empty_car_grinds_and_nothing_else_is_heard() {
    let mut audible = Audible::new();
    let wreck = Vehicle { hp: 0.0, flags: flag::WHEELED, ..jeep(1, [20.0, 0.0, 0.0]) };
    let mut crackles = 0;
    for _ in 0..120 {
        let heard = hear(&mut audible, &[wreck]);
        assert!(heard[0].1 & heard::BURNING != 0);
        crackles += usize::from(heard[0].1 & heard::CRACKLE != 0);
    }
    // 26 a second, on average.
    assert!((30..80).contains(&crackles), "{crackles} crackles in two seconds");
    let mut audible = Audible::new();
    let empty = Vehicle { flags: flag::WHEELED | flag::TOUCHING, ..jeep(2, [20.0, 0.0, 0.0]) };
    assert_eq!(hear(&mut audible, &[empty]), []);
    audible.scrape(2);
    assert_eq!(hear(&mut audible, &[empty]), [(2, heard::START)]);
    assert_eq!(audible.voices[0].tune.grind, 0.35);
    // A fifth of a second on it is still grinding, and a quarter on it is not heard.
    for _ in 0..11 {
        assert_eq!(running_ids(&hear(&mut audible, &[empty])), [2]);
    }
    hear(&mut audible, &[empty]);
    hear(&mut audible, &[empty]);
    assert_eq!(running_ids(&hear(&mut audible, &[empty])), Vec::<u32>::new());
}

#[test]
fn a_scraping_running_vehicle_grinds_over_its_wheels_rattle() {
    let mut audible = Audible::new();
    let car = Vehicle { wheels: Some([0, 255, 0, 0]), ..jeep(1, [20.0, 0.0, 0.0]) };
    hear(&mut audible, &[car]);
    let rattling = audible.voices[0].tune.grind;
    assert!(rattling > 0.0 && rattling < 0.35);
    audible.scrape(1);
    hear(&mut audible, &[car]);
    assert_eq!(audible.voices[0].tune.grind, 0.35);
}

#[test]
fn revs_are_forgotten_out_of_earshot_and_start_again_from_idle() {
    let mut audible = Audible::new();
    let flat_out = Vehicle { speed: 0.0, throttle: 1.0, flags: flag::POWERED, clearance: 5.0, ..jeep(1, [20.0, 0.0, 0.0]) };
    for _ in 0..120 {
        hear(&mut audible, &[flat_out]);
    }
    let motor = motor_of(KIND_JEEP).unwrap();
    assert!(f64::from(audible.voices[0].tune.rpm) > motor.idle * 3.0);
    hear(&mut audible, &[Vehicle { at: [400.0, 0.0, 0.0], ..flat_out }]);
    hear(&mut audible, &[flat_out]);
    assert!(f64::from(audible.voices[0].tune.rpm) < motor.idle * 1.5, "{}", audible.voices[0].tune.rpm);
}

#[test]
fn a_vehicle_coming_closer_is_heard_higher_and_one_going_away_lower() {
    let mut audible = Audible::new();
    let heli = |z: f64| Vehicle { kind: KIND_HELI, velocity: [0.0, 0.0, -40.0], rotor: Some(1.0), flags: flag::POWERED, clearance: 50.0, ..jeep(1, [0.0, 0.0, z]) };
    hear(&mut audible, &[heli(100.0)]);
    let coming = audible.voices[0].tune;
    hear(&mut audible, &[heli(-100.0)]);
    let going = audible.voices[0].tune;
    let still = {
        let mut audible = Audible::new();
        hear(&mut audible, &[Vehicle { velocity: [0.0; 3], ..heli(100.0) }]);
        audible.voices[0].tune
    };
    // Its blades beat with its rotor, the same whatever its revs, so only the shift moves them.
    assert!(coming.chop > still.chop * 1.08 && going.chop < still.chop * 0.93, "{} {} {}", coming.chop, still.chop, going.chop);
}

#[test]
fn a_followed_heads_velocity_is_taken_from_how_it_moves_and_a_jump_is_not_speed() {
    let mut follow = Follow::default();
    let mut velocity = [0.0; 3];
    for n in 0..120 {
        velocity = follow.follow([0.0, 0.0, -20.0 * f64::from(n) * FRAME], FRAME);
    }
    assert!((velocity[2] + 20.0).abs() < 0.01 && velocity[0].abs() < 1e-9, "{velocity:?}");
    // Put somewhere else at once: a respawn, not 3000 m/s.
    let velocity = follow.follow([0.0, 0.0, 1000.0], FRAME);
    assert!((velocity[2] + 20.0).abs() < 0.01, "{velocity:?}");
}

#[test]
fn an_ear_swung_round_a_still_listener_hears_a_still_police_car_unshifted_and_one_carried_closer_higher() {
    // A police car standing at the middle with its siren on, heard from 10 m off: from an ear that
    // stays put, and from one swung round it at 10 rad/s, 100 m/s, as a third-person camera is.
    let heard = |ear: &dyn Fn(u32) -> [f64; 3], velocity: [f64; 3]| {
        let mut audible = Audible::new();
        let mut last = (0.0, 0.0);
        for n in 0..60 {
            audible.vehicle(Vehicle { kind: KIND_POLICE_CAR, velocity: [0.0; 3], ..jeep(1, [0.0; 3]) });
            audible.siren(1);
            let heard = audible.hear(ear(n), velocity, FRAME);
            last = (heard.voices[0].tune.rpm, heard.held[0].told.hz);
        }
        last
    };
    let standing = heard(&|_| [10.0, 0.0, 0.0], STILL);
    let swung = heard(&|n| {
        let angle = 10.0 * f64::from(n) * FRAME;
        [10.0 * angle.cos(), 0.0, 10.0 * angle.sin()]
    }, STILL);
    assert_eq!(swung, standing);
    // The listener carried towards it at 30 m/s, by their seat, hears it higher by the shift.
    let (rpm, hz) = heard(&|_| [10.0, 0.0, 0.0], [-30.0, 0.0, 0.0]);
    let shift = SPEED_OF_SOUND / (SPEED_OF_SOUND - 30.0);
    assert!((f64::from(hz) / f64::from(standing.1) - shift).abs() < 1e-3, "{hz} {}", standing.1);
    assert!((f64::from(rpm) / f64::from(standing.0) - shift).abs() < 1e-3, "{rpm} {}", standing.0);
}

#[test]
fn an_ion_in_flight_hears_the_wind_and_one_on_its_pad_does_not() {
    let ion = |clearance: f64| Vehicle { kind: KIND_ION, speed: 40.0, velocity: [0.0; 3], flags: flag::POWERED, clearance, ..jeep(1, [20.0, 0.0, 0.0]) };
    assert!(!ion(30.0).grounded() && ion(0.3).grounded());
    let wind = |clearance: f64| {
        let mut audible = Audible::new();
        hear(&mut audible, &[ion(clearance)]);
        audible.voices[0].tune.ground
    };
    assert!(wind(30.0) > 0.2 && wind(0.3) < 0.1, "{} {}", wind(30.0), wind(0.3));
    // A car's wheels say whether it is down, however high its hull is.
    assert!(!Vehicle { flags: flag::WHEELED, clearance: 0.1, ..jeep(2, EAR) }.grounded());
    assert!(Vehicle { clearance: 9.0, ..jeep(2, EAR) }.grounded());
    assert!(Vehicle { flags: flag::WHEELED, ground: Ground::Water, ..jeep(2, EAR) }.grounded());
}

#[test]
fn a_planes_blip_switch_cuts_it_and_fires_through_it_now_and_then() {
    let mut audible = Audible::new();
    let plane = |cut: bool| Vehicle { kind: KIND_PLANE, speed: 35.0, flags: flag::POWERED | flag::WHEELED | if cut { flag::CUT } else { 0 }, ..jeep(1, [20.0, 0.0, 0.0]) };
    hear(&mut audible, &[plane(false)]);
    let flags = hear(&mut audible, &[plane(true)])[0].1;
    assert!(flags & heard::CUT != 0 && flags & heard::CUT_CHANGED != 0);
    assert_eq!(audible.voices[0].tune.stutter, CUT_LEVEL);
    // The first blip is due `BLIP_EVERY` after the cut; then every 0.2 to 0.32 s.
    let mut blips = Vec::new();
    for frame in 1..=120 {
        let flags = hear(&mut audible, &[plane(true)])[0].1;
        assert_eq!(flags & heard::CUT_CHANGED, 0);
        if flags & heard::BLIP != 0 {
            blips.push(frame);
            assert_eq!(audible.voices[0].tune.stutter, BLIP_LEVEL);
        }
    }
    assert!((12..=13).contains(&blips[0]), "{blips:?}");
    assert!(blips.windows(2).all(|pair| (12..=20).contains(&(pair[1] - pair[0]))), "{blips:?}");
    assert!(hear(&mut audible, &[plane(false)])[0].1 & heard::CUT_CHANGED != 0);
    assert_eq!(audible.voices[0].tune.stutter, 1.0);
}

#[test]
fn a_hurt_engine_drops_out_now_and_then_and_catches_again() {
    let mut audible = Audible::new();
    let hurt = Vehicle { hp: 20.0, ..jeep(1, [20.0, 0.0, 0.0]) };
    let (mut drops, mut lowest) = (0, 1.0f32);
    for _ in 0..600 {
        drops += usize::from(hear(&mut audible, &[hurt])[0].1 & heard::DROP != 0);
        lowest = lowest.min(audible.voices[0].tune.stutter);
    }
    // At a fifth of its health it drops out three times a second, on average.
    assert!((20..40).contains(&drops), "{drops}");
    assert!(lowest < 0.2);
}

#[test]
fn the_nearest_four_flights_are_held_each_let_go_when_it_ends() {
    let mut audible = Audible::new();
    let shells = |audible: &mut Audible, ids: std::ops::Range<u32>| {
        for id in ids {
            audible.projectile(id, PROJECTILE_SHELL, [0.0, 0.0, -10.0 * f64::from(id)], [0.0, 0.0, 200.0]);
        }
        audible.projectile(99, PROJECTILE_GRENADE, [0.0, 0.0, -5.0], [0.0; 3]);
        audible.hear(EAR, STILL, FRAME).held.iter().map(|held| (held.id, held.flags)).collect::<Vec<_>>()
    };
    let held = shells(&mut audible, 1..7);
    assert_eq!(held.len(), MAX_FLIGHTS);
    assert!(held.iter().all(|&(id, flags)| id <= 4 && flags == heard::START));
    let held = shells(&mut audible, 2..7);
    assert!(held.contains(&(1, heard::STOP)) && held.contains(&(5, heard::START)) && held.contains(&(2, 0)));
}

#[test]
fn a_shell_whistles_higher_and_louder_coming_than_going_and_a_bomb_drops_in_pitch_as_it_falls() {
    let at = [0.0, 0.0, -50.0];
    let coming = told(Sound::Whistle, at, 50.0, 250.0, 0.0, 0.5, 0.0);
    let going = told(Sound::Whistle, at, 50.0, -250.0, 0.0, 0.5, 0.0);
    assert!(coming.hz > going.hz && coming.level > going.level * 2.0, "{coming:?} {going:?}");
    assert_eq!(told(Sound::Whistle, at, 250.0, 0.0, 0.0, 0.5, 0.0).level, 0.0, "past its hearing");
    let high = told(Sound::Bomb, at, 50.0, 0.0, 100.0, 0.5, 0.0);
    let low = told(Sound::Bomb, at, 50.0, 0.0, 10.0, 0.5, 0.0);
    assert!(high.hz > low.hz * 2.0);
    assert_eq!(flights::of(PROJECTILE_GRENADE), None);
    assert_eq!(flights::of(PROJECTILE_ROCKET), Some(Sound::Motor));
    assert_eq!(flights::of(PROJECTILE_BOMB), Some(Sound::Bomb));
}

#[test]
fn a_rockets_motor_flickers_a_little_and_never_more() {
    let mut audible = Audible::new();
    let mut levels = Vec::new();
    for _ in 0..200 {
        audible.projectile(1, PROJECTILE_ROCKET, [0.0, 0.0, -100.0], [0.0; 3]);
        levels.push(audible.hear(EAR, STILL, FRAME).held[0].told.level);
    }
    let full = 0.45 * 0.5;
    assert!(levels.iter().all(|&level| f64::from(level) >= full * 0.85 - 1e-6 && f64::from(level) <= full + 1e-6));
    assert!(levels.iter().any(|&level| f64::from(level) < full * 0.9) && levels.iter().any(|&level| f64::from(level) > full * 0.95));
}

#[test]
fn the_nearest_three_sirens_are_heard_from_their_vehicles_and_stopped_when_off() {
    let mut audible = Audible::new();
    let cars: Vec<Vehicle> = (1..=5).map(|id| Vehicle { kind: KIND_POLICE_CAR, ..jeep(id, [20.0 * f64::from(id), 0.0, 0.0]) }).collect();
    let wail = |audible: &mut Audible, on: &[u32]| {
        for car in &cars {
            audible.vehicle(*car);
        }
        for &id in on {
            audible.siren(id);
        }
        audible.hear(EAR, STILL, FRAME).held.iter().map(|held| (held.id, held.flags, held.sound)).collect::<Vec<_>>()
    };
    let held = wail(&mut audible, &[5, 4, 3, 2, 1]);
    assert_eq!(held, [(1, heard::START, Sound::Siren), (2, heard::START, Sound::Siren), (3, heard::START, Sound::Siren)]);
    assert_eq!(held.len(), MAX_SIRENS);
    let held = wail(&mut audible, &[1, 3]);
    assert_eq!(held, [(1, 0, Sound::Siren), (3, 0, Sound::Siren), (2, heard::STOP, Sound::Siren)]);
    // A siren whose vehicle was not reported is not heard.
    for car in &cars[1..] {
        audible.vehicle(*car);
    }
    audible.siren(1);
    assert_eq!(audible.hear(EAR, STILL, FRAME).held.iter().filter(|held| held.flags & heard::STOP == 0).count(), 0);
}

#[test]
fn a_siren_is_heard_at_its_vehicles_velocity_and_goes_hi_and_lo_by_the_clock() {
    assert_eq!([siren_tone(0.1), siren_tone(0.6), siren_tone(1.2)], [435.0, 580.0, 435.0]);
    let pitch = |velocity: [f64; 3]| {
        let mut audible = Audible::new();
        audible.vehicle(Vehicle { kind: KIND_POLICE_CAR, velocity, ..jeep(1, [0.0, 0.0, -50.0]) });
        audible.siren(1);
        audible.hear(EAR, STILL, FRAME).held[0].told.hz
    };
    let (coming, standing) = (pitch([0.0, 0.0, 30.0]), pitch([0.0; 3]));
    assert_eq!(standing, 435.0);
    assert!((f64::from(coming) - 435.0 * SPEED_OF_SOUND / (SPEED_OF_SOUND - 30.0)).abs() < 1e-3, "{coming}");
}

#[test]
fn a_vehicle_forgotten_is_not_stopped_again_and_starts_afresh() {
    let mut audible = Audible::new();
    hear(&mut audible, &[jeep(1, [20.0, 0.0, 0.0])]);
    audible.forget(1);
    assert_eq!(hear(&mut audible, &[]), []);
    assert_eq!(hear(&mut audible, &[jeep(1, [20.0, 0.0, 0.0])]), [(1, heard::START)]);
}
