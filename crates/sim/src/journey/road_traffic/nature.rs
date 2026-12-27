//! What sort of person sits at the wheel. One nature for each journey, never changed on the way.
//!
//! Taxis and buses that drive the same road every day are quick and sure of it. Visitors from the plains creep round the
//! bends with a queue behind them. A few drive as though they were alone on the road.
use world::RoadKind;

use crate::math::clamp;
use crate::traffic::VehicleName;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Nature {
    pub name: &'static str,
    /// Share of the usual speed, and of the usual side force in a bend.
    pub hurry: f64,
    pub lean: f64,
    /// Share of the usual distance to whoever is in front.
    pub close: f64,
    /// 0 for someone with all the time in the world, and 1 for someone who has none.
    pub eager: f64,
    /// How much slower than it likes, in m/s, somebody may be before it wants past, and for how many seconds it bears that.
    pub itch: f64,
    pub bear: f64,
    /// Seconds that must be left when it is back in its lane and someone comes the other way.
    pub spare: f64,
    /// Share of the road which it needs that it wants to see, and share of what may come round the bend that it reckons with.
    pub sight: f64,
    pub doubt: f64,
    /// Counts on others to make room, and goes through the middle.
    pub squeezes: bool,
    /// How many it goes past at once.
    pub chain: usize,
    /// Chance of a horn before a blind bend, and of making room for somebody who wants past.
    pub horn: f64,
    pub yields: f64,
    /// Uses its indicators to overtake.
    pub signals: bool,
}

/// Everyone in the original drives like this, and what is new leaves them alone.
pub const PLAIN: Nature = Nature { name: "plain", hurry: 1.0, lean: 1.0, close: 1.0, eager: 0.0, itch: 1.8, bear: 0.0, spare: 0.0, sight: 1.0, doubt: 0.0, squeezes: false, chain: 1, horn: 0.42, yields: 0.0, signals: true };
/// On holiday, and new to the hills.
pub const CAREFUL: Nature = Nature { name: "careful", hurry: 0.8, lean: 0.72, close: 1.4, eager: 0.0, itch: 3.2, bear: 6.0, spare: 3.5, sight: 1.0, doubt: 0.9, squeezes: false, chain: 1, horn: 0.2, yields: 0.6, signals: true };
pub const STEADY: Nature = Nature { name: "steady", hurry: 1.0, lean: 1.0, close: 1.0, eager: 0.2, itch: 1.7, bear: 2.5, spare: 2.0, sight: 1.0, doubt: 0.5, squeezes: false, chain: 1, horn: 0.42, yields: 0.75, signals: true };
/// Knows every bend.
pub const LOCAL: Nature = Nature { name: "local", hurry: 1.3, lean: 1.22, close: 0.75, eager: 0.6, itch: 1.0, bear: 1.0, spare: 1.2, sight: 0.8, doubt: 0.3, squeezes: true, chain: 2, horn: 0.6, yields: 0.7, signals: true };
/// Late since birth.
pub const WILD: Nature = Nature { name: "wild", hurry: 1.95, lean: 1.5, close: 0.5, eager: 1.0, itch: 0.6, bear: 0.2, spare: 0.5, sight: 0.55, doubt: 0.0, squeezes: true, chain: 4, horn: 0.5, yields: 0.15, signals: false };

impl Nature {
    /// Who drives a vehicle, for a chance of 0 to 1.
    pub fn choose(name: VehicleName, draw: f64) -> &'static Self {
        // Shares of the careful, the local and the wild. The others are steady.
        let [careful, local, wild] = match name {
            VehicleName::Bus => [0.05, 0.45, 0.08],
            VehicleName::Lorry => [0.10, 0.14, 0.02],
            VehicleName::Jeep => [0.12, 0.42, 0.18],
            VehicleName::Car => [0.28, 0.24, 0.16],
            VehicleName::Pickup => [0.08, 0.38, 0.12],
            VehicleName::Bike => [0.14, 0.28, 0.26],
        };
        if draw < wild {
            &WILD
        } else if draw < wild + local {
            &LOCAL
        } else if draw < wild + local + careful {
            &CAREFUL
        } else {
            &STEADY
        }
    }

    /// How much of its haste is left on a road. Loose stones and rain sober everybody up.
    pub fn nerve(&self, road: RoadKind, grip: f64) -> f64 {
        clamp((grip - 0.6) / 0.4, 0.0, 1.0) * [1.0, 1.0, 1.0, 0.8, 0.35, 0.2][road as usize]
    }

    /// Haste and side force in a bend, as shares of the usual ones, on a road like this.
    pub fn pace(&self, road: RoadKind, grip: f64) -> (f64, f64) {
        let nerve = self.nerve(road, grip);
        let part = |share: f64| if share > 1.0 { 1.0 + (share - 1.0) * nerve } else { share };
        (part(self.hurry), part(self.lean))
    }
}

#[test]
fn few_are_wild_and_rain_sobers_them() {
    let count = |name, who: &Nature| (0..1000).filter(|&i| Nature::choose(name, f64::from(i) / 1000.) == who).count();
    assert_eq!(count(VehicleName::Car, &WILD), 160);
    assert!(count(VehicleName::Lorry, &WILD) < 30);
    for name in VehicleName::ALL {
        assert!(count(name, &WILD) + count(name, &LOCAL) < 620 && count(name, &PLAIN) == 0);
    }
    let (dry, wet) = (WILD.pace(RoadKind::Highway, 1.), WILD.pace(RoadKind::Highway, 0.6));
    assert!(dry.0 > 1.9 && wet == (1., 1.));
    assert!(WILD.pace(RoadKind::Rough, 1.).0 < 1.4);
    assert_eq!(CAREFUL.pace(RoadKind::Highway, 0.6).0, CAREFUL.hurry);
}
