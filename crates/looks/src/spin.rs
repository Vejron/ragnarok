//! How fast a helicopter's rotors, a plane's propeller and a boat's screw are drawn turning. Each
//! helicopter kind's rotor speed is its row's (`KindLook::rotor`), and each kind with a propeller or a
//! screw has its own rule in its row (`KindLook::prop`). The browser's `render/rotor.ts`, `plane.ts`,
//! `submarine.ts`, `raft.ts` and `loiter.ts` and the Quest's `spin.rs` draw from these, through
//! [`rotor_speed`], [`prop_speed`] and [`follow`], which the browser's `looks.ts` writes again and
//! `looks.spec.ts` holds to the cases `parity.rs` writes.

use std::f32::consts::TAU;

/// How a helicopter's rotors are drawn turning: the main rotor's speed at its governed speed, rad/s,
/// and the tail rotor's as a share of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rotor {
    pub speed: f32,
    pub tail: f32,
}

/// How a kind's propeller or screw is drawn turning while its pilot's seat is taken; it stands while
/// nobody sits there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Prop {
    /// How fast it turns at a standstill, rad/s.
    pub speed: f32,
    /// How much faster it turns for each m/s the vehicle goes over the ground, rad/s per m/s, up to
    /// `fastest` m/s.
    pub per_speed: f32,
    pub fastest: f32,
    /// How fast it windmills with its engine cut (`ARMS_CUT`, a plane's blip switch in), rad/s, or
    /// `None` for a kind with no such switch.
    pub cut: Option<f32>,
    /// How fast its drawn speed runs up to the speed it is told and winds down to it, rad/s².
    pub up: f32,
    pub down: f32,
}

/// A rate of following so fast that the drawn speed is the one told within any frame, rad/s².
pub const AT_ONCE: f32 = 1.0e6;

/// How fast a rotor's drawn speed follows the speed it is told, rad/s², running up and winding down.
pub const ROTOR_ACCEL: f32 = 14.0;

/// A plane's propeller: turning while someone flies it, windmilling while they have its engine cut. A
/// real rotary turns twenty times a second; drawn at that it strobes (the browser's `plane.ts`).
pub const PLANE_PROP: Prop = Prop { speed: 45.0, per_speed: 0.0, fastest: 0.0, cut: Some(14.0), up: 30.0, down: 30.0 };
/// Either of the transport plane's, whose eight broad blades strobe at less than the Camel's two: running up and winding
/// down slowly, as a turbine does. Its engines have no switch that cuts them.
pub const TURBOPROP: Prop = Prop { speed: 26.0, per_speed: 0.0, fastest: 0.0, cut: None, up: 7.0, down: 5.0 };
/// A submarine's screw: turning slowly and steadily while a captain is at the helm, standing at once
/// when they leave it (the browser's `submarine.ts`).
pub const SUBMARINE_SCREW: Prop = Prop { speed: 9.0, per_speed: 0.0, fastest: 0.0, cut: None, up: AT_ONCE, down: AT_ONCE };
/// A raft's outboard: six turns a second at a standstill while someone has the tiller, and three more
/// for each m/s up to 20 m/s (the browser's `raft.ts`).
pub const RAFT_PROP: Prop = Prop { speed: 6.0 * TAU, per_speed: 3.0 * TAU, fastest: 20.0, cut: None, up: AT_ONCE, down: AT_ONCE };
/// A loitering drone's pusher prop: at full speed while it is flown, and winding down over two
/// seconds once the link is lost (the browser's `loiter.ts`).
pub const LOITER_PROP: Prop = Prop { speed: 60.0, per_speed: 0.0, fastest: 0.0, cut: None, up: AT_ONCE, down: 30.0 };

/// The speed a helicopter's main rotor of `rotor` is drawn turning towards, rad/s: `air` of its
/// governed speed where the server tells it (`Thrust.air`), else its governed speed while its pilot's
/// seat is taken (`piloted`) and still while not.
pub fn rotor_speed(rotor: Rotor, air: Option<f32>, piloted: bool) -> f32 {
    match air {
        Some(air) => air * rotor.speed,
        None if piloted => rotor.speed,
        None => 0.0,
    }
}

/// The speed a propeller or screw of `prop` is drawn turning towards, rad/s: still while nobody
/// pilots it, windmilling while its engine is `cut`, and else its own speed and more for `ground`, how
/// fast the vehicle goes over the ground, m/s.
pub fn prop_speed(prop: Prop, piloted: bool, cut: bool, ground: f32) -> f32 {
    match (piloted, prop.cut.filter(|_| cut)) {
        (false, _) => 0.0,
        (true, Some(windmill)) => windmill,
        (true, None) => prop.speed + prop.per_speed * ground.clamp(0.0, prop.fastest),
    }
}

/// A drawn speed `drawn`, rad/s, moved on by `seconds` towards `told`, running up at `up` and winding
/// down at `down`, rad/s².
pub fn follow(drawn: f32, told: f32, up: f32, down: f32, seconds: f32) -> f32 {
    drawn + (told - drawn).clamp(-down * seconds, up * seconds)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rotor_runs_at_the_share_it_is_told_or_full_while_piloted() {
        let rotor = Rotor { speed: 22.0, tail: 1.4 };
        assert_eq!(rotor_speed(rotor, Some(0.5), false), 11.0);
        assert_eq!(rotor_speed(rotor, None, true), 22.0);
        assert_eq!(rotor_speed(rotor, None, false), 0.0);
    }

    #[test]
    fn a_propeller_stands_unflown_and_slows_with_its_engine_cut() {
        assert_eq!(prop_speed(PLANE_PROP, false, false, 30.0), 0.0);
        assert_eq!(prop_speed(PLANE_PROP, true, true, 30.0), 14.0);
        assert_eq!(prop_speed(PLANE_PROP, true, false, 30.0), 45.0);
    }

    #[test]
    fn a_submarines_screw_turns_steadily_and_a_rafts_outboard_faster_the_faster_it_goes() {
        assert_eq!(prop_speed(SUBMARINE_SCREW, true, false, 0.0), 9.0);
        assert_eq!(prop_speed(SUBMARINE_SCREW, true, true, 5.0), 9.0, "a screw has no cut switch");
        assert!((prop_speed(RAFT_PROP, true, false, 0.0) - 6.0 * TAU).abs() < 1e-4, "six turns a second at a standstill");
        assert!((prop_speed(RAFT_PROP, true, false, 4.0) - 18.0 * TAU).abs() < 1e-3);
        assert_eq!(prop_speed(RAFT_PROP, true, false, 50.0), prop_speed(RAFT_PROP, true, false, 20.0), "no faster beyond 20 m/s");
        assert_eq!(prop_speed(RAFT_PROP, false, false, 4.0), 0.0);
    }

    #[test]
    fn a_drawn_speed_follows_at_its_rates_and_at_once_within_a_frame() {
        assert_eq!(follow(0.0, 45.0, 30.0, 30.0, 0.5), 15.0);
        assert_eq!(follow(45.0, 0.0, 30.0, 30.0, 0.5), 30.0);
        assert_eq!(follow(0.0, 60.0, AT_ONCE, 30.0, 1.0 / 90.0), 60.0, "a loiter's prop is at speed at once");
        // Its link lost, it winds down over two seconds.
        let mut drawn = 60.0;
        for _ in 0..90 {
            drawn = follow(drawn, 0.0, LOITER_PROP.up, LOITER_PROP.down, 1.0 / 90.0);
        }
        assert!((drawn - 30.0).abs() < 1e-3, "{drawn}");
        assert_eq!(follow(9.0, 0.0, AT_ONCE, AT_ONCE, 1.0 / 90.0), 0.0, "a submarine's screw stands at once");
    }
}
