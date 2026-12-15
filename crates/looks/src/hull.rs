//! What a round leaves on a vehicle's armour where it strikes (VEHICLES.md#scars-and-the-blow): the scar each kind of
//! mark is drawn as, how big a mark is for its round and its vehicle, and how hard the blow rocks the
//! vehicle. The server says how the round met the plate (`HullMark::style`); [`hit`] says what that
//! is seen as. The browser's `hullmarks.ts` and `events.ts` and the Quest's `hull.rs` draw from these,
//! and hand the strength of each blow to `client_core::flinch`, which rocks the vehicle in both.

use shared::protocol::{MARK_GLANCE, MARK_HEAVY, MARK_HOLE, MARK_PIERCED, MARK_SCUFF, MARK_VITAL};

/// What a scar is drawn as, bits of its style, which both clients' shaders read: the plate pressed
/// in round the point, as deep as the scar's depth.
pub const SCAR_DENT: u32 = 1;
/// A hole through it: black, with a ring of tempered steel round it.
pub const SCAR_HOLE: u32 = 2;
/// A gouge torn along the surface the way the round went, down to bare metal: a round that glanced
/// off.
pub const SCAR_GOUGE: u32 = 4;
/// Soot and char spread round it, more upward, as smoke rises.
pub const SCAR_SOOT: u32 = 8;
/// Glowing hot at first, cooling over the shader's time.
pub const SCAR_HOT: u32 = 16;
/// Glass broken by a round: a hole crushed white at its edge, with cracks running out from it.
pub const SCAR_CRACK: u32 = 32;
/// Blood thrown onto it: a ragged splat with spikes and runs.
pub const SCAR_BLOOD: u32 = 64;

/// What one kind of mark is drawn as, for a round of calibre 1 on a vehicle of size 1: how far it
/// reaches round its point and how deep its dent is, metres, and its `SCAR_*` style.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub name: &'static str,
    pub reach: f32,
    pub depth: f32,
    pub style: u32,
}

/// A hole through the plate.
pub const HOLE: Look = Look { name: "hole", reach: 0.3, depth: 0.12, style: SCAR_DENT | SCAR_HOLE | SCAR_SOOT | SCAR_HOT };
/// A scorched dent where the plate stopped a shell.
pub const SCUFF: Look = Look { name: "scuff", reach: 0.34, depth: 0.16, style: SCAR_DENT | SCAR_SOOT | SCAR_HOT };
/// A gouge where a shell glanced off.
pub const GLANCE: Look = Look { name: "glance", reach: 0.22, depth: 0.02, style: SCAR_GOUGE | SCAR_SOOT | SCAR_HOT };
/// A blast's soot beside it.
pub const SOOT: Look = Look { name: "blast", reach: 0.9, depth: 0.0, style: SCAR_SOOT };
/// A bullet's chip in the paint, where it glanced off or the plate stopped it.
pub const CHIP: Look = Look { name: "chip", reach: 0.05, depth: 0.004, style: SCAR_GOUGE | SCAR_DENT };
/// Blood thrown onto the inside of a car from someone shot in it: its middle a hand's breadth across
/// at calibre 1, its spikes and runs well beyond. The Quest draws none yet.
pub const BLOOD: Look = Look { name: "blood", reach: 0.2, depth: 0.0, style: SCAR_BLOOD };
/// A bullet through glass: the same size whatever the round, metres in the mesh's frame. The Quest
/// draws none yet.
pub const CRACK: Look = Look { name: "crack", reach: 0.24, depth: 0.0, style: SCAR_CRACK };

/// Every look, by its name.
pub const LOOKS: [Look; 7] = [HOLE, SCUFF, GLANCE, SOOT, CHIP, BLOOD, CRACK];

/// How a round met the plate, as a mark shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Met {
    /// It went through.
    Hole,
    /// The plate stopped it.
    Scuff,
    /// It glanced off.
    Glance,
}

impl Met {
    pub fn name(self) -> &'static str {
        match self {
            Met::Hole => "hole",
            Met::Scuff => "scuff",
            Met::Glance => "glance",
        }
    }
}

/// What a mark the server told of is seen as.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub met: Met,
    /// A shell through the plate (`MARK_PIERCED`), as against a bullet through a slit.
    pub big: bool,
    /// A shell's or a cannon's round, as against a bullet's.
    pub heavy: bool,
    /// The scar it leaves.
    pub look: Look,
    /// How big that scar is, against an ordinary shell's (1).
    pub calibre: f32,
    /// How hard the blow rocks the vehicle, 1 for a shell through it.
    pub strength: f32,
    /// How hard it jolts the chase camera of someone aboard, 0 for none. The Quest shakes no view.
    pub jolt: f32,
}

/// What a mark of `style` (`HullMark::style`) is seen as. Whether its round hurt a part inside
/// (`MARK_VITAL`) changes nothing here.
pub const fn hit(style: u8) -> Hit {
    let base = style & !(MARK_VITAL | MARK_HEAVY);
    let big = base == MARK_PIERCED;
    let heavy = big || style & MARK_HEAVY != 0;
    let met = match base {
        MARK_GLANCE => Met::Glance,
        MARK_SCUFF => Met::Scuff,
        _ => Met::Hole,
    };
    let (look, calibre, strength, jolt) = match (met, heavy) {
        (Met::Hole, true) if big => (HOLE, 1.2, 1.0, 0.35),
        (Met::Hole, true) => (HOLE, 0.4, 0.15, 0.35),
        (Met::Hole, false) => (HOLE, 0.4, 0.15, 0.0),
        (Met::Scuff, true) => (SCUFF, 1.0, 0.85, 0.22),
        (Met::Glance, true) => (GLANCE, 1.0, 0.35, 0.1),
        (_, false) => (CHIP, 0.8, 0.03, 0.0),
    };
    Hit { met, big, heavy, look, calibre, strength, jolt }
}

/// Every style a mark can have, but for `MARK_VITAL`: the four ways a round meets the plate, each a
/// bullet's and a shell's.
pub const STYLES: [u8; 8] = [MARK_GLANCE, MARK_SCUFF, MARK_HOLE, MARK_PIERCED, MARK_GLANCE | MARK_HEAVY, MARK_SCUFF | MARK_HEAVY, MARK_HOLE | MARK_HEAVY, MARK_PIERCED | MARK_HEAVY];

/// How big a vehicle is against a tank, from the length of its hull's half extents: that length over
/// `SIZE_PER` metres, kept within `SIZE_BOUNDS`. Its marks scale by it, and it rocks more slowly.
pub const SIZE_PER: f32 = 4.2;
pub const SIZE_BOUNDS: [f32; 2] = [0.5, 3.0];

/// How big a vehicle of half extents `half`, metres, is against a tank.
pub fn size(half: [f32; 3]) -> f32 {
    ((half[0] * half[0] + half[1] * half[1] + half[2] * half[2]).sqrt() / SIZE_PER).clamp(SIZE_BOUNDS[0], SIZE_BOUNDS[1])
}

/// A blast that goes off by a vehicle soots the face nearest it if that face is within this share of
/// the blast's radius.
pub const SOOT_WITHIN: f32 = 0.9;
/// How hard such a blast rocks the vehicle at the nearest, against a shell through it.
pub const SOOT_STRENGTH: f32 = 0.5;

/// The radius of a blast whose soot is of calibre 1 on a face at its edge, against `SOOT_EDGE`,
/// metres.
pub const SOOT_RADIUS: f32 = 7.0;
/// The calibre of such a blast's soot on a face at its edge, and how much more on a face at the blast
/// itself.
pub const SOOT_EDGE: f32 = 0.6;
pub const SOOT_NEAR: f32 = 0.6;

/// How big the soot of a blast of `radius` metres is (`SOOT`'s calibre), when the face it soots is
/// `share` of the way in from the blast's edge (1 at the blast, 0 at its edge), on a vehicle of
/// `size`: wider for a bigger blast and a nearer face, and by the root of the vehicle's size. The
/// browser's `sootCalibre` is held to the cases `parity.rs` writes.
pub fn soot(radius: f32, share: f32, size: f32) -> f32 {
    radius / SOOT_RADIUS * (SOOT_EDGE + SOOT_NEAR * share) * size.sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shell_through_the_plate_is_a_big_hole_that_rocks_the_vehicle_hardest() {
        let shell = hit(MARK_PIERCED | MARK_VITAL);
        assert_eq!((shell.met, shell.big, shell.heavy, shell.look, shell.calibre, shell.strength), (Met::Hole, true, true, HOLE, 1.2, 1.0));
        assert!(STYLES.iter().all(|&style| hit(style).strength <= shell.strength));
    }

    #[test]
    fn a_bullet_glancing_off_or_stopped_chips_the_paint_and_jolts_nobody() {
        for style in [MARK_GLANCE, MARK_SCUFF] {
            let bullet = hit(style);
            assert_eq!((bullet.look, bullet.heavy, bullet.jolt), (CHIP, false, 0.0));
        }
        assert_eq!(hit(MARK_SCUFF | MARK_HEAVY).look, SCUFF);
        assert_eq!(hit(MARK_GLANCE | MARK_HEAVY).look, GLANCE);
        assert_eq!(hit(MARK_HOLE).look, HOLE, "a bullet through a slit still holes it");
    }

    #[test]
    fn a_tank_is_size_one_and_a_jeep_or_a_titan_is_kept_within_bounds() {
        assert!((size([1.0, 1.0, 3.8]) - 0.97).abs() < 0.01);
        assert_eq!(size([0.1, 0.1, 0.1]), SIZE_BOUNDS[0]);
        assert_eq!(size([10.0, 10.0, 40.0]), SIZE_BOUNDS[1]);
    }

    #[test]
    fn a_nearer_blast_soots_wider() {
        assert!(soot(7.0, 1.0, 1.0) > soot(7.0, 0.0, 1.0));
        assert!((soot(7.0, 0.0, 4.0) - 1.2).abs() < 1e-6);
    }
}
