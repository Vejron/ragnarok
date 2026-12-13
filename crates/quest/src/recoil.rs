//! A vehicle's gun runs back on its slide when it fires and is pushed home again, by its kind's
//! `looks::Slide`, which the browser's models read too.

use std::collections::HashMap;

/// How long ago each vehicle's main gun last fired, seconds, for those still running back.
#[derive(Default)]
pub struct Slides {
    since: HashMap<u32, f32>,
}

/// The longest any gun takes to come home, seconds: one that fired longer ago is forgotten.
const LONGEST_SLIDE: f32 = 1.0;

impl Slides {
    /// A frame `seconds` long has passed.
    pub fn step(&mut self, seconds: f32) {
        self.since.retain(|_, since| {
            *since += seconds;
            *since < LONGEST_SLIDE
        });
    }

    /// Vehicle `id`'s main gun fired this frame.
    pub fn fired(&mut self, id: u32) {
        self.since.insert(id, 0.0);
    }

    /// How far back vehicle `id`'s gun, of kind `kind`, is now, metres, and whether that is along
    /// its barrel (`Slide::along`).
    pub fn back(&self, id: u32, kind: u8) -> Option<(f32, bool)> {
        let slide = looks::look(kind)?.slide?;
        let back = slide.back(*self.since.get(&id)?);
        (back > 0.0).then_some((back, slide.along))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::consts::KIND_TANK;

    #[test]
    fn a_tanks_barrel_is_at_its_full_stroke_as_it_fires_comes_home_fast_at_first_and_rests_after() {
        let slide = looks::look(KIND_TANK).and_then(|look| look.slide).expect("a tank's gun runs back");
        assert_eq!(slide.back(0.0), 0.5);
        // Half its time on it has a quarter of the way left: it is eased.
        assert!((slide.back(0.175) - 0.125).abs() < 1e-6, "{}", slide.back(0.175));
        assert_eq!(slide.back(0.35), 0.0);
        assert_eq!(slide.back(5.0), 0.0);
    }

    #[test]
    fn a_gun_that_fired_is_back_until_it_is_home_and_one_that_never_fired_is_not() {
        let mut slides = Slides::default();
        assert_eq!(slides.back(7, KIND_TANK), None);
        slides.fired(7);
        assert_eq!(slides.back(7, KIND_TANK), Some((0.5, false)));
        slides.step(0.175);
        assert!(slides.back(7, KIND_TANK).is_some_and(|(back, _)| (back - 0.125).abs() < 1e-6));
        // Fired again on its way home, it is at its full stroke again.
        slides.fired(7);
        assert_eq!(slides.back(7, KIND_TANK).map(|(back, _)| back), Some(0.5));
        slides.step(0.4);
        assert_eq!(slides.back(7, KIND_TANK), None, "home");
        slides.step(1.0);
        assert!(slides.since.is_empty(), "forgotten");
    }
}
