//! Fixed simulation steps out of variable frames.

pub const STEP_SECONDS: f64 = 1.0 / 60.0;
pub const MAX_CATCH_UP_STEPS: u32 = 5;

/// Absorbs floating-point residue so that ten seconds of frames yields exactly 600 ticks.
const EPSILON: f64 = 1e-9;

/// Turns variable frame intervals into fixed simulation steps.
#[derive(Clone, Debug)]
pub struct FixedClock {
    accumulator: f64,
    pub tick: u32,
    pub dropped_seconds: f64,
    pub max_steps: u32,
}

impl Default for FixedClock {
    fn default() -> Self {
        Self::new(MAX_CATCH_UP_STEPS)
    }
}

impl FixedClock {
    pub fn new(max_steps: u32) -> Self {
        Self { accumulator: 0.0, tick: 0, dropped_seconds: 0.0, max_steps }
    }

    /// Runs the steps owed for this frame and returns how many ran.
    pub fn advance(&mut self, elapsed_seconds: f64, mut step: impl FnMut(u32)) -> u32 {
        let steps = self.owe(elapsed_seconds);
        for _ in 0..steps {
            step(self.tick);
            self.tick += 1;
        }
        steps
    }

    /// The same without a callback: says how many steps to run. The caller counts `tick` up by one after each.
    pub fn owe(&mut self, elapsed_seconds: f64) -> u32 {
        self.accumulator += elapsed_seconds.max(0.0);
        let mut steps = 0;
        while self.accumulator >= STEP_SECONDS - EPSILON && steps < self.max_steps {
            self.accumulator = (self.accumulator - STEP_SECONDS).max(0.0);
            steps += 1;
        }
        let owed = ((self.accumulator + EPSILON) / STEP_SECONDS).floor();
        if owed > 0.0 {
            self.dropped_seconds += owed * STEP_SECONDS;
            self.accumulator = (self.accumulator - owed * STEP_SECONDS).max(0.0);
        }
        steps
    }

    /// Blend factor between the previous and current poses.
    pub fn alpha(&self) -> f64 {
        (self.accumulator / STEP_SECONDS).min(1.0)
    }

    /// Discards partial time, for example after a hidden window resumes.
    pub fn resync(&mut self, skipped_seconds: f64) {
        self.dropped_seconds += skipped_seconds.max(0.0) + self.accumulator;
        self.accumulator = 0.0;
    }
}
