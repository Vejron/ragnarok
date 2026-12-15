//! The scopes on the guns people hold: where each one's lens is on its model, how much it magnifies
//! and what its crosshair is. Both clients draw a picture of the world in the lens
//! ([QUEST.md#scopes](../../../docs/QUEST.md#scopes), [PEOPLE.md](../../../docs/PEOPLE.md)): the
//! Quest's from the gun in the hand (`quest/scope.rs`), the browser's from the eye of someone aiming
//! (`client/src/render/scopelens.ts`).

use shared::consts::{BULLET_GRAVITY_SCALE, BULLET_SPEED, GRAVITY};
use shared::items::{ITEM_AK5, ITEM_CARL_GUSTAF, ITEM_SNIPER};

/// A gun's scope: where its lens is and what it shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sight {
    /// Where the back of the sight is from the muzzle (`muzzle_<gun>`), as `build_character.py`
    /// models the gun: metres back along the barrel, over its line, and to the gun's left of it.
    /// `tools/character/guns.py` prints these for the guns it fits.
    pub back: f32,
    pub up: f32,
    pub left: f32,
    /// The lens's radius, metres: the inside of the sight's tube.
    pub radius: f32,
    /// How many times larger than the bare eye sees it the lens shows a thing.
    pub zoom: f32,
    /// How far off the crosshair's middle and the round meet, metres, where the picture is taken
    /// along the barrel (the Quest's).
    pub zero: f32,
    /// Whether what it fires drops as a bullet does; a rocket flies straight.
    pub drops: bool,
    /// The ranges the crosshair has a mark under its middle for, metres: where a round has dropped to
    /// by then.
    pub marks: &'static [f32],
    /// Whether the crosshair is a lit dot alone, as a red dot's is.
    pub dot: bool,
}

/// The sniper rifle's scope: four times, zeroed at 100 m.
pub const SNIPER: Sight = Sight { back: 0.895, up: 0.07, left: 0.0, radius: 0.025, zoom: 4.0, zero: 100.0, drops: true, marks: &[200.0, 300.0, 400.0], dot: false };
/// The AK5's scope: twice, zeroed at 50 m.
pub const AK5: Sight = Sight { back: 0.706, up: 0.081, left: 0.0, radius: 0.024, zoom: 2.0, zero: 50.0, drops: true, marks: &[], dot: false };
/// The Carl Gustaf's sight, on the left of its tube: twice, with a dot, laid on where the rocket is
/// 100 m out.
pub const CARL_GUSTAF: Sight = Sight { back: 0.37, up: 0.05, left: 0.115, radius: 0.028, zoom: 2.0, zero: 100.0, drops: false, marks: &[], dot: true };

/// Each item (`ITEM_*`) that has a scope, and the scope.
pub const SIGHTS: [(u8, Sight); 3] = [(ITEM_SNIPER, SNIPER), (ITEM_AK5, AK5), (ITEM_CARL_GUSTAF, CARL_GUSTAF)];

/// The scope of item `item` (`ITEM_*`), if it has one.
pub fn sight_of(item: u8) -> Option<&'static Sight> {
    SIGHTS.iter().find(|(held, _)| *held == item).map(|(_, sight)| sight)
}

/// How far a bullet has dropped `far` metres from the muzzle, metres.
pub fn drop(far: f32) -> f32 {
    let flight = far / BULLET_SPEED;
    0.5 * GRAVITY * BULLET_GRAVITY_SCALE * flight * flight
}

impl Sight {
    /// How far what the gun fires has dropped `far` metres from the muzzle, metres.
    pub fn fallen(&self, far: f32) -> f32 {
        if self.drops { drop(far) } else { 0.0 }
    }

    /// How far under the barrel's line the crosshair's is tipped, radians, where the picture is taken
    /// from over the muzzle.
    pub fn tip(&self) -> f32 {
        ((self.fallen(self.zero) + self.up) / self.zero).atan()
    }

    /// How far under the crosshair's middle a round is `far` metres out, radians, in a picture taken
    /// from over the muzzle: nothing at the range it is zeroed to.
    pub fn under(&self, far: f32) -> f32 {
        ((self.fallen(far) + self.up) / far).atan() - self.tip()
    }

    /// How far under the line it left along a round is `far` metres out, radians: where a mark goes
    /// in a picture taken along that line (the browser's, whose scoped shot leaves the eye).
    pub fn sunk(&self, far: f32) -> f32 {
        (self.fallen(far) / far).atan()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::items::{ITEM_SHOTGUN, def};

    #[test]
    fn the_sniper_has_a_scope_of_four_times_and_the_ak_one_of_two() {
        assert_eq!(sight_of(ITEM_SNIPER).map(|sight| sight.zoom), Some(4.0));
        assert_eq!(sight_of(ITEM_AK5).map(|sight| sight.zoom), Some(2.0));
        assert!(sight_of(ITEM_SHOTGUN).is_none());
    }

    #[test]
    fn every_item_that_can_be_scoped_has_a_sight_and_no_other_has() {
        for item in 0..=u8::MAX {
            let Some(def) = def(item) else { continue };
            assert_eq!(def.scope, sight_of(item).is_some(), "{}", def.name);
        }
    }

    #[test]
    fn a_round_is_on_the_crosshair_at_the_zero_and_sinks_under_it_further_out() {
        let sight = SNIPER;
        assert!(sight.under(sight.zero).abs() < 1e-6);
        assert!(sight.under(50.0) < 0.0 && sight.under(200.0) > 0.0 && sight.under(400.0) > sight.under(300.0));
        // Along the line it left by it only sinks, and a rocket not at all.
        assert!(sight.sunk(100.0) > 0.0 && sight.sunk(400.0) > sight.sunk(200.0));
        assert_eq!(CARL_GUSTAF.sunk(300.0), 0.0);
    }
}
