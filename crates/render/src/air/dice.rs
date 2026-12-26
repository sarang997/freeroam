/// Quick random numbers for things that nobody has to agree on.
#[derive(Clone, Debug)]
pub struct Dice(u32);

impl Dice {
    pub fn new(seed: u32) -> Self {
        Self(seed | 1)
    }
    /// From 0 to 1.
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1 << 24) as f32
    }
    /// From −½ to ½.
    pub fn even(&mut self) -> f32 {
        self.next() - 0.5
    }
}
