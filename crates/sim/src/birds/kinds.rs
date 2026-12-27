//! What each kind of bird is like: how it flies, whom it trusts, and where it feels at home.
use super::haunts::{Cell, HauntKind, HAUNTS};
use world::smoothstep;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum BirdKind {
    Sparrow,
    Pigeon,
    Parakeet,
    Crow,
    Chough,
    Kite,
    Vulture,
    Egret,
}

pub const BIRD_KINDS: usize = 8;

/// The character of a kind. Metres, seconds and metres per second.
pub struct Nature {
    /// How many keep together.
    pub flock: [usize; 2],
    /// From wing tip to wing tip.
    pub span: f32,
    /// Slowest, usual and fastest flight.
    pub pace: [f32; 3],
    /// How hard it can turn, m/s².
    pub agility: f32,
    pub climb: f32,
    /// Room that it wants beside it, sitting and flying.
    pub room: f32,
    pub apart: f32,
    /// How strongly it keeps away from the others, flies as they do, and stays with them.
    pub ties: [f32; 3],
    /// How near something may come, and how many seconds ahead it leaves the way of something fast.
    pub wary: f32,
    pub lead: f32,
    /// Metres above treetops and roofs that it travels at.
    pub lift: [f32; 2],
    /// Wing beats in a second.
    pub beat: f32,
    /// Beyond this distance nobody could make it out.
    pub seen: f32,
    /// How well it feeds and rests in each kind of place, in the order of `HauntKind`.
    pub feeds: [f32; HAUNTS],
    pub rests: [f32; HAUNTS],
    /// On foot. Small birds hop instead of walking.
    pub walk: f32,
    pub hops: bool,
    /// Lets warm air carry it.
    pub soars: bool,
    /// Seconds between two calls of a flock.
    pub calls: f32,
}

//                      field verge shore wire roof tree truck
static NATURES: [Nature; BIRD_KINDS] = [
    Nature {
        flock: [12, 28], span: 0.25, pace: [4., 9., 14.], agility: 30., climb: 5., room: 0.17, apart: 0.9, ties: [1.5, 0.9, 1.], wary: 5., lead: 1.1, lift: [2., 6.], beat: 13., seen: 200.,
        feeds: [1., 1.1, 0.3, 0., 0.35, 0., 0.35], rests: [0., 0., 0., 1., 0.8, 0.8, 0.5], walk: 1.1, hops: true, soars: false, calls: 5.,
    },
    Nature {
        flock: [12, 34], span: 0.66, pace: [6., 14., 19.], agility: 21., climb: 5., room: 0.34, apart: 1.7, ties: [1.3, 1.5, 1.1], wary: 6., lead: 1.3, lift: [7., 18.], beat: 6.5, seen: 330.,
        feeds: [0.9, 0.8, 0.2, 0., 0.6, 0., 0.], rests: [0., 0., 0., 0.55, 1.2, 0.1, 0.], walk: 0.5, hops: false, soars: false, calls: 1e9,
    },
    Nature {
        flock: [7, 18], span: 0.48, pace: [7., 14., 18.], agility: 24., climb: 4., room: 0.32, apart: 1.7, ties: [1.2, 1.4, 0.8], wary: 11., lead: 1.5, lift: [4., 11.], beat: 8., seen: 280.,
        feeds: [0.6, 0., 0., 0., 0., 1., 0.], rests: [0., 0., 0., 0.6, 0., 1., 0.], walk: 0.4, hops: false, soars: false, calls: 6.,
    },
    Nature {
        flock: [3, 8], span: 0.95, pace: [4.5, 10., 15.], agility: 15., climb: 3.5, room: 0.6, apart: 3.4, ties: [1.2, 0.35, 0.45], wary: 7., lead: 1.6, lift: [5., 16.], beat: 3.8, seen: 450.,
        feeds: [0.9, 1.1, 0.8, 0., 0.5, 0., 0.7], rests: [0., 0., 0., 0.8, 0.9, 1., 0.9], walk: 0.6, hops: false, soars: false, calls: 9.,
    },
    Nature {
        flock: [9, 30], span: 0.8, pace: [5., 11., 18.], agility: 19., climb: 5., room: 0.5, apart: 2.5, ties: [1.2, 0.7, 0.75], wary: 8., lead: 1.4, lift: [10., 32.], beat: 4.2, seen: 420.,
        feeds: [1., 0.6, 0.4, 0., 0.2, 0., 0.2], rests: [0.4, 0., 0., 0.4, 0.9, 0.5, 0.3], walk: 0.7, hops: false, soars: true, calls: 9.,
    },
    Nature {
        flock: [1, 4], span: 1.5, pace: [6., 9., 20.], agility: 9., climb: 2.2, room: 2.5, apart: 9., ties: [1.4, 0.05, 0.05], wary: 22., lead: 1.8, lift: [16., 40.], beat: 2.7, seen: 900.,
        feeds: [0.1, 0., 0.3, 0., 0., 0., 0.], rests: [0., 0., 0., 0.3, 0.2, 1., 0.], walk: 0.4, hops: false, soars: true, calls: 26.,
    },
    Nature {
        flock: [1, 4], span: 2.7, pace: [9., 13., 21.], agility: 6., climb: 1.9, room: 4., apart: 20., ties: [1.4, 0.05, 0.03], wary: 40., lead: 2., lift: [30., 70.], beat: 1.5, seen: 1400.,
        feeds: [0.05, 0., 0., 0., 0., 0., 0.], rests: [0.2, 0., 0., 0., 0., 0.8, 0.], walk: 0.4, hops: false, soars: true, calls: 1e9,
    },
    Nature {
        flock: [5, 13], span: 0.92, pace: [5., 10., 14.], agility: 11., climb: 2.6, room: 1.5, apart: 2.2, ties: [1.2, 0.9, 0.6], wary: 15., lead: 1.9, lift: [9., 22.], beat: 3.1, seen: 520.,
        feeds: [0.9, 0.1, 1.3, 0., 0., 0., 0.], rests: [0.3, 0., 0.5, 0., 0., 0.9, 0.], walk: 0.5, hops: false, soars: false, calls: 1e9,
    },
];

impl BirdKind {
    pub const ALL: [Self; BIRD_KINDS] = [Self::Sparrow, Self::Pigeon, Self::Parakeet, Self::Crow, Self::Chough, Self::Kite, Self::Vulture, Self::Egret];

    pub fn nature(self) -> &'static Nature {
        &NATURES[self as usize]
    }

    /// Whether it lives in the sky and only comes down to rest.
    pub fn raptor(self) -> bool {
        matches!(self, Self::Kite | Self::Vulture)
    }

    /// Whether a kite might take one.
    pub fn prey(self) -> bool {
        matches!(self, Self::Sparrow | Self::Pigeon | Self::Parakeet)
    }

    /// How much the country around suits it, from 0 up. Heights are real metres above the sea.
    pub fn suits(self, cell: &Cell, snow: f32) -> f32 {
        let below = |least: f64, most: f64| smoothstep(most, least, cell.real.into()) as f32;
        let above = |least: f64, most: f64| smoothstep(least, most, cell.real.into()) as f32;
        let bare = if cell.real > snow { 0.25 } else { 1. };
        match self {
            Self::Sparrow => (0.2 + 0.7 * cell.fields + 1.3 * cell.settled) * below(3900., 4500.) * bare,
            Self::Pigeon => (0.08 + 1.5 * cell.settled + 0.2 * cell.fields) * below(4200., 4700.),
            Self::Parakeet => (0.2 + 0.7 * cell.forest + 0.5 * cell.fields) * below(1700., 2500.),
            Self::Crow => (0.45 + 0.7 * cell.settled) * below(3300., 4100.),
            Self::Chough => above(2500., 3300.) * 1.3,
            Self::Kite => (0.6 + 0.4 * cell.settled) * below(2900., 3700.),
            Self::Vulture => above(1700., 2700.) * 0.7,
            Self::Egret => (0.7 * cell.water + 0.5 * cell.fields) * below(1500., 2300.) * bare,
        }
    }

    /// How good a place is for it: to feed when it is hungry, and to rest when it is not.
    pub fn likes(self, place: HauntKind, food: f32, hunger: f32) -> (f32, bool) {
        let n = self.nature();
        let feed = n.feeds[place as usize] * food * hunger * 1.4;
        let rest = n.rests[place as usize] * (1.05 - hunger);
        if feed > rest { (feed, true) } else { (rest, false) }
    }
}
