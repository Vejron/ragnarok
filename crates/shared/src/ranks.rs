//! The ranks a fighter rises through in a battle (GAME-MODES.md#ranks): the Swedish army's, from private to
//! general. What earns them is merit, which is so much for each enemy killed and each of the enemy's vehicles
//! destroyed. How each one's insignia look is `looks::ranks`.

use crate::consts::{KIND_AMV, KIND_HIMARS, KIND_HUEY, KIND_PBV, KIND_PLANE, KIND_SOLDIER, KIND_SPITFIRE, KIND_STRF, KIND_TANK, KIND_BV206, KIND_RG32};

/// A rank, and the merit it takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rank {
    pub name: &'static str,
    pub merit: u16,
}

const fn rank(name: &'static str, merit: u16) -> Rank {
    Rank { name, merit }
}

/// From the lowest, which everyone starts as, to the highest.
pub const RANKS: [Rank; 21] = [
    rank("Menig", 0),
    rank("Vicekorpral", 2),
    rank("Korpral", 5),
    rank("Furir", 9),
    rank("Överfurir", 14),
    rank("Sergeant", 20),
    rank("Översergeant", 27),
    rank("Fanjunkare", 35),
    rank("Överfanjunkare", 44),
    rank("Förvaltare", 54),
    rank("Regementsförvaltare", 65),
    rank("Fänrik", 78),
    rank("Löjtnant", 92),
    rank("Kapten", 108),
    rank("Major", 125),
    rank("Överstelöjtnant", 144),
    rank("Överste", 165),
    rank("Brigadgeneral", 190),
    rank("Generalmajor", 220),
    rank("Generallöjtnant", 255),
    rank("General", 300),
];

/// What a battle's losses are counted by, and the merit of each: soldiers on foot or in a crew, and every kind of
/// vehicle an army has. An ambulance is worth nothing to whoever destroys it. The clients list them in this order.
pub const LOSSES: [(u8, u16); 11] = [(KIND_TANK, 10), (KIND_STRF, 8), (KIND_PBV, 5), (KIND_AMV, 6), (KIND_RG32, 4), (KIND_HIMARS, 8), (KIND_PLANE, 8), (KIND_SPITFIRE, 8), (KIND_HUEY, 8), (KIND_BV206, 0), (KIND_SOLDIER, 1)];
/// The merit of a soldier who is a person and not a bot.
pub const PERSON_MERIT: u16 = 3;

/// The index in `RANKS` of what `merit` has earned.
pub fn rank_of(merit: u16) -> usize {
    RANKS.iter().rposition(|rank| rank.merit <= merit).unwrap_or(0)
}

/// Which of `LOSSES` a `kind` is counted as, if any.
pub fn loss_of(kind: u8) -> Option<usize> {
    LOSSES.iter().position(|&(of, _)| of == kind)
}
