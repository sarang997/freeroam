//! What can be heard once, as it happens.

/// Things on and beside the road that can be heard once, as they happen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HappeningKind {
    Thunder,
    Rockfall,
    Rock,
    Splash,
    Sheep,
    Goat,
    Cow,
    Yak,
    Mule,
    Dog,
    Monkey,
    Bell,
    Hooves,
    Shout,
    Whistle,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Happening {
    pub kind: HappeningKind,
    /// Where it happens, in the coordinates that physics uses at that moment.
    pub x: f64,
    pub y: f64,
    pub z: f64,
    /// From 0, hardly there, to 1.
    pub strength: f64,
}

/// More than this in one frame would only be noise.
const MOST: usize = 24;

/// What has happened since somebody last asked. The simulation adds to it, and the client plays it.
#[derive(Clone, Debug)]
pub struct Happenings {
    list: Vec<Happening>,
}

impl Default for Happenings {
    fn default() -> Self {
        Self::new()
    }
}

impl Happenings {
    pub fn new() -> Self {
        Self { list: Vec::with_capacity(MOST) }
    }

    pub fn add(&mut self, kind: HappeningKind, x: f64, y: f64, z: f64, strength: f64) {
        if self.list.len() < MOST {
            self.list.push(Happening { kind, x, y, z, strength });
        }
    }

    /// Hands over everything that has happened since the last call, and forgets it.
    pub fn take(&mut self) -> std::vec::Drain<'_, Happening> {
        self.list.drain(..)
    }
}
