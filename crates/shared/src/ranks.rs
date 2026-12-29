//! The ranks a fighter rises through in a battle (GAME-MODES.md#ranks): the Swedish army's, from private to
//! general. What earns them is merit: so much for each enemy killed and each of the enemy's vehicles destroyed or
//! helped with, and for the places taken and held. How each one's insignia look is `looks::ranks`.

use crate::consts::{KIND_AMV, KIND_ARMY_JEEP, KIND_HIMARS, KIND_HUEY, KIND_PBV, KIND_PE2, KIND_PLANE, KIND_SOLDIER, KIND_SPITFIRE, KIND_STRF, KIND_TANK, KIND_BV206, KIND_CARGO_PLANE, KIND_RG32};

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
pub const LOSSES: [(u8, u16); 14] = [(KIND_TANK, 10), (KIND_STRF, 8), (KIND_PBV, 5), (KIND_AMV, 6), (KIND_RG32, 4), (KIND_HIMARS, 8), (KIND_PLANE, 8), (KIND_SPITFIRE, 8), (KIND_PE2, 10), (KIND_CARGO_PLANE, 15), (KIND_HUEY, 8), (KIND_BV206, 0), (KIND_ARMY_JEEP, 2), (KIND_SOLDIER, 1)];
/// The officers who lead a side of a front (GAME-MODES.md#the-front), and the merit of each to whoever kills them.
pub const OFFICERS: [(&str, u16); 3] = [("General", 25), ("Colonel", 15), ("Major", 10)];
/// Their numbers in it.
pub const GENERAL: usize = 0;
pub const COLONEL: usize = 1;
pub const MAJOR: usize = 2;
/// The merit of a soldier who is a person and not a bot.
pub const PERSON_MERIT: u16 = 3;
/// What it is worth to be in the circle when one's side takes a point, and when it takes the enemy's base.
pub const TAKEN_MERIT: u16 = 5;
pub const WON_MERIT: u16 = 10;
/// And to be in a place of one's own when an attack on it is beaten off that had got this share of the way, or had
/// this many fighters in it at once: a squad on foot, or two tanks.
pub const HELD_MERIT: u16 = 3;
pub const HELD_FROM: f32 = 0.25;
pub const HELD_AGAINST: usize = 4;
/// Whoever took this share of the full health of someone or something, no longer than so many seconds before another
/// of their side finished it, has half its worth, rounded down.
pub const HELPED_SHARE: f32 = 0.25;
pub const HELPED_SECONDS: u32 = 20;
/// And a person who alone had a vehicle in sight that another of their side destroys, this much.
pub const SPOTTED_MERIT: u16 = 2;

/// The index in `RANKS` of what `merit` has earned.
pub fn rank_of(merit: u16) -> usize {
    RANKS.iter().rposition(|rank| rank.merit <= merit).unwrap_or(0)
}

/// Which of `LOSSES` a `kind` is counted as, if any.
pub fn loss_of(kind: u8) -> Option<usize> {
    LOSSES.iter().position(|&(of, _)| of == kind)
}
