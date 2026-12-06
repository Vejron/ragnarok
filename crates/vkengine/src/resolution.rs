//! Dynamic resolution: which of a few sizes of eye image a frame is drawn at, chosen from what the GPU
//! spent on the frames before. The sizes are a ladder of rungs, the largest last. A frame that costs
//! too much steps down a rung; when a larger rung would fit with room to spare, it steps up.

/// How long a rung is held after a change before the next, frames: the GPU's times come back two
/// frames late, and its clock takes a moment to follow the load.
const HOLD: u32 = 45;
/// How much of the newest frame's time goes into the running mean.
const WEIGHT: f32 = 0.1;
/// A larger rung is taken when the frame is expected to cost under this share of the budget on it.
const HEADROOM: f32 = 0.82;

/// The rung the eyes are drawn at.
#[derive(Clone, Debug)]
pub struct Resolution {
    /// Each rung's pixels as a share of the largest's, rising to 1.
    pixels: Vec<f32>,
    /// What a frame's passes may cost on the GPU, milliseconds.
    budget: f32,
    rung: usize,
    /// The running mean of what a frame costs at this rung, milliseconds, once one has been timed.
    mean: Option<f32>,
    /// Frames until the rung may change again.
    hold: u32,
}

impl Resolution {
    /// Starts at the largest of rungs with `pixels` each, any unit, rising.
    pub fn new(pixels: &[f32], budget: f32) -> Self {
        let most = pixels.last().copied().unwrap_or(1.0);
        Self { pixels: pixels.iter().map(|p| p / most).collect(), budget, rung: pixels.len().saturating_sub(1), mean: None, hold: HOLD }
    }

    /// The rung to draw the next frame at.
    pub fn rung(&self) -> usize {
        self.rung
    }

    /// Takes what the GPU spent on a frame drawn at the current rung, milliseconds, and gives the rung
    /// for the next.
    pub fn timed(&mut self, ms: f32) -> usize {
        let mean = self.mean.map_or(ms, |mean| mean + (ms - mean) * WEIGHT);
        self.mean = Some(mean);
        self.hold = self.hold.saturating_sub(1);
        if self.hold > 0 {
            return self.rung;
        }
        // A frame's cost is taken to go by its pixels: it goes by a little less, so a step down saves
        // less than this says and a step up costs less, which errs towards the sharper picture only
        // by the headroom.
        let at = |rung: usize| mean * self.pixels[rung] / self.pixels[self.rung];
        let next = if mean > self.budget && self.rung > 0 {
            self.rung - 1
        } else if self.rung + 1 < self.pixels.len() && at(self.rung + 1) < self.budget * HEADROOM {
            self.rung + 1
        } else {
            return self.rung;
        };
        self.mean = Some(at(next));
        self.rung = next;
        self.hold = HOLD;
        next
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs `frames` frames of a scene costing `full` ms at the largest rung and in proportion to the
    /// pixels below it, and gives every rung drawn at.
    fn run(resolution: &mut Resolution, pixels: &[f32], full: f32, frames: usize) -> Vec<usize> {
        (0..frames).map(|_| resolution.timed(full * pixels[resolution.rung()] / pixels[pixels.len() - 1])).collect()
    }

    const PIXELS: [f32; 3] = [0.56, 0.77, 1.0];

    #[test]
    fn a_frame_within_the_budget_stays_at_the_largest_size() {
        let mut resolution = Resolution::new(&PIXELS, 9.0);
        assert!(run(&mut resolution, &PIXELS, 7.0, 600).iter().all(|&rung| rung == 2));
    }

    #[test]
    fn a_frame_over_the_budget_steps_down_until_it_fits_and_stays_there() {
        let mut resolution = Resolution::new(&PIXELS, 9.0);
        // 14 ms at full size is 10.8 ms a rung down and 7.8 ms two down.
        let rungs = run(&mut resolution, &PIXELS, 14.0, 600);
        assert_eq!(rungs[599], 0);
        let changes = rungs.windows(2).filter(|pair| pair[0] != pair[1]).count();
        assert_eq!(changes, 2, "it goes down twice and does not come back up");
    }

    #[test]
    fn it_steps_back_up_when_the_scene_gets_cheap_and_never_changes_twice_within_the_hold() {
        let mut resolution = Resolution::new(&PIXELS, 9.0);
        let mut rungs = run(&mut resolution, &PIXELS, 14.0, 300);
        rungs.extend(run(&mut resolution, &PIXELS, 6.0, 600));
        assert_eq!(rungs[299], 0);
        assert_eq!(rungs[899], 2);
        let changes: Vec<usize> = rungs.windows(2).enumerate().filter(|(_, pair)| pair[0] != pair[1]).map(|(at, _)| at).collect();
        assert!(changes.windows(2).all(|pair| pair[1] - pair[0] >= HOLD as usize), "{changes:?}");
    }

    #[test]
    fn a_scene_at_the_edge_of_the_budget_does_not_flip_between_two_sizes() {
        let mut resolution = Resolution::new(&PIXELS, 9.0);
        // 9.5 ms at full size: over the budget there, and 7.3 ms a rung down, which is not enough
        // room to go back up.
        let rungs = run(&mut resolution, &PIXELS, 9.5, 2000);
        assert_eq!(rungs.windows(2).filter(|pair| pair[0] != pair[1]).count(), 1);
        assert_eq!(rungs[1999], 1);
    }
}
