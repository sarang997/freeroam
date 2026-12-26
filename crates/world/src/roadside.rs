//! What stands beside the highway through the valley: buildings, signs, parapets, people and cattle.
use crate::highway::Highway;
use crate::noise::{hash2, js_round, lerp, smoothstep};
use crate::surfaces::Surface;
use crate::trail::{distance, heading_at};
use crate::types::{BoxProp, Vec3, Xz};

/// Solid parts in the model's own axes: x to its left, y up, z out of its front. Middle, then half size.
pub type Solid = [f64; 6];

const POST: &[Solid] = &[[0.0, 1.1, -0.03, 0.05, 1.5, 0.05]];
const HOARDING: &[Solid] = &[[0.0, 1.2, -0.03, 1.1, 1.5, 0.06]];
const PERSON: &[Solid] = &[[0.0, 0.8, 0.0, 0.2, 0.8, 0.2]];
const STONE: &[Solid] = &[[0.0, 0.2, 0.0, 0.21, 0.5, 0.1]];

/// Everything that can stand beside the road. The models are built by tools/roadside of the original.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ModelName {
    HouseA,
    HouseB,
    HouseC,
    Dhaba,
    Tea,
    Temple,
    Shelter,
    SignHairpinLeft,
    SignHairpinRight,
    SignSteep,
    SignRocks,
    SignCattle,
    SignHorn,
    SignChevronLeft,
    SignChevronRight,
    Slogan0,
    Slogan1,
    Slogan2,
    Slogan3,
    SignVillage,
    SignBridge,
    Mile0,
    Mile1,
    Mile2,
    Parapet,
    Rail,
    Pole,
    BridgeBay,
    Abutment,
    Gallery,
    Flags,
    Cow,
    CowLying,
    PersonA,
    PersonB,
    PersonSit,
    Hay,
    Wood,
    Drywall,
    ParkedLorry,
    ParkedBus,
    ParkedJeep,
    ParkedPickup,
    ParkedCar,
    ParkedBike,
}

impl ModelName {
    pub const ALL: [Self; 45] = [
        Self::HouseA,
        Self::HouseB,
        Self::HouseC,
        Self::Dhaba,
        Self::Tea,
        Self::Temple,
        Self::Shelter,
        Self::SignHairpinLeft,
        Self::SignHairpinRight,
        Self::SignSteep,
        Self::SignRocks,
        Self::SignCattle,
        Self::SignHorn,
        Self::SignChevronLeft,
        Self::SignChevronRight,
        Self::Slogan0,
        Self::Slogan1,
        Self::Slogan2,
        Self::Slogan3,
        Self::SignVillage,
        Self::SignBridge,
        Self::Mile0,
        Self::Mile1,
        Self::Mile2,
        Self::Parapet,
        Self::Rail,
        Self::Pole,
        Self::BridgeBay,
        Self::Abutment,
        Self::Gallery,
        Self::Flags,
        Self::Cow,
        Self::CowLying,
        Self::PersonA,
        Self::PersonB,
        Self::PersonSit,
        Self::Hay,
        Self::Wood,
        Self::Drywall,
        Self::ParkedLorry,
        Self::ParkedBus,
        Self::ParkedJeep,
        Self::ParkedPickup,
        Self::ParkedCar,
        Self::ParkedBike,
    ];

    /// The name of its mesh in the model file.
    pub const fn name(self) -> &'static str {
        match self {
            Self::HouseA => "house_a",
            Self::HouseB => "house_b",
            Self::HouseC => "house_c",
            Self::Dhaba => "dhaba",
            Self::Tea => "tea",
            Self::Temple => "temple",
            Self::Shelter => "shelter",
            Self::SignHairpinLeft => "sign_hairpinLeft",
            Self::SignHairpinRight => "sign_hairpinRight",
            Self::SignSteep => "sign_steep",
            Self::SignRocks => "sign_rocks",
            Self::SignCattle => "sign_cattle",
            Self::SignHorn => "sign_horn",
            Self::SignChevronLeft => "sign_chevronLeft",
            Self::SignChevronRight => "sign_chevronRight",
            Self::Slogan0 => "slogan0",
            Self::Slogan1 => "slogan1",
            Self::Slogan2 => "slogan2",
            Self::Slogan3 => "slogan3",
            Self::SignVillage => "sign_village",
            Self::SignBridge => "sign_bridge",
            Self::Mile0 => "mile0",
            Self::Mile1 => "mile1",
            Self::Mile2 => "mile2",
            Self::Parapet => "parapet",
            Self::Rail => "rail",
            Self::Pole => "pole",
            Self::BridgeBay => "bridge_bay",
            Self::Abutment => "abutment",
            Self::Gallery => "gallery",
            Self::Flags => "flags",
            Self::Cow => "cow",
            Self::CowLying => "cow_lying",
            Self::PersonA => "person_a",
            Self::PersonB => "person_b",
            Self::PersonSit => "person_sit",
            Self::Hay => "hay",
            Self::Wood => "wood",
            Self::Drywall => "drywall",
            Self::ParkedLorry => "parked_lorry",
            Self::ParkedBus => "parked_bus",
            Self::ParkedJeep => "parked_jeep",
            Self::ParkedPickup => "parked_pickup",
            Self::ParkedCar => "parked_car",
            Self::ParkedBike => "parked_bike",
        }
    }

    /// `MODELS[name]` of the original.
    pub const fn solids(self) -> &'static [Solid] {
        match self {
            Self::HouseA => &[[0.0, 2.6, 0.0, 3.6, 3.8, 2.8]],
            Self::HouseB => &[[0.0, 1.3, 0.3, 3.3, 2.3, 2.9]],
            Self::HouseC => &[[0.0, 2.9, 0.2, 3.4, 4.0, 3.2]],
            Self::Dhaba => &[[0.0, -0.9, 0.2, 4.7, 1.0, 3.6], [0.0, 1.5, -2.9, 4.5, 1.5, 0.12], [4.4, 1.5, -1.4, 0.12, 1.5, 1.5], [-4.4, 1.5, -1.4, 0.12, 1.5, 1.5], [-2.6, 1.5, -1.6, 0.1, 1.5, 1.3], [-3.55, 0.55, 1.6, 0.85, 0.5, 0.42], [-1.75, 0.5, 1.5, 0.5, 0.42, 0.5], [0.6, 0.45, 1.1, 0.8, 0.4, 0.85], [3.1, 0.45, 1.1, 0.8, 0.4, 0.85], [4.0, 0.45, -0.8, 0.26, 0.4, 0.65], [-4.3, 1.4, 3.2, 0.08, 1.4, 0.08], [-1.45, 1.4, 3.2, 0.08, 1.4, 0.08], [1.45, 1.4, 3.2, 0.08, 1.4, 0.08], [4.3, 1.4, 3.2, 0.08, 1.4, 0.08], [-4.55, 0.5, 3.35, 0.27, 0.45, 0.27]],
            Self::Tea => &[[0.0, 0.9, 0.0, 1.6, 1.8, 1.15], [-0.2, 0.2, 1.95, 1.0, 0.3, 0.16]],
            Self::Temple => &[[0.0, -0.6, 0.0, 3.2, 1.2, 3.2], [0.0, 1.9, 0.0, 2.5, 1.5, 2.5], [2.9, 3.0, 2.9, 0.06, 3.6, 0.06], [-2.9, 3.0, 2.9, 0.06, 3.6, 0.06]],
            Self::Shelter => &[[0.0, -0.8, 0.0, 2.2, 0.9, 1.3], [0.0, 1.3, -0.85, 2.0, 1.3, 0.35], [1.92, 1.3, -0.35, 0.1, 1.3, 0.7], [-1.92, 1.3, -0.35, 0.1, 1.3, 0.7], [1.9, 1.3, 0.95, 0.08, 1.3, 0.08], [-1.9, 1.3, 0.95, 0.08, 1.3, 0.08]],
            Self::SignHairpinLeft => POST,
            Self::SignHairpinRight => POST,
            Self::SignSteep => POST,
            Self::SignRocks => POST,
            Self::SignCattle => POST,
            Self::SignHorn => POST,
            Self::SignChevronLeft => POST,
            Self::SignChevronRight => POST,
            Self::Slogan0 => HOARDING,
            Self::Slogan1 => HOARDING,
            Self::Slogan2 => HOARDING,
            Self::Slogan3 => HOARDING,
            Self::SignVillage => HOARDING,
            Self::SignBridge => &[[0.7, 0.8, -0.05, 0.05, 1.3, 0.05], [-0.7, 0.8, -0.05, 0.05, 1.3, 0.05]],
            Self::Mile0 => STONE,
            Self::Mile1 => STONE,
            Self::Mile2 => STONE,
            Self::Parapet => &[[0.0, 0.22, 0.0, 0.65, 0.58, 0.18]],
            Self::Rail => &[[0.0, 0.36, -0.03, 2.0, 0.42, 0.09]],
            Self::Pole => &[[0.0, 3.0, 0.0, 0.12, 4.0, 0.12]],
            Self::BridgeBay => &[],
            Self::Abutment => &[[4.5, 0.4, -0.4, 0.36, 1.4, 0.36], [-4.5, 0.4, -0.4, 0.36, 1.4, 0.36]],
            Self::Gallery => &[[8.0, 1.6, 0.25, 3.0, 4.8, 0.36], [-8.0, 1.6, 0.25, 3.0, 4.8, 0.36], [4.95, 2.4, 0.4, 0.4, 3.6, 0.6], [-4.95, 2.4, 0.4, 0.4, 3.6, 0.6]],
            Self::Flags => &[],
            Self::Cow => &[[0.0, 0.7, 0.1, 0.27, 0.75, 0.85]],
            Self::CowLying => &[[0.0, 0.4, 0.1, 0.32, 0.42, 0.85]],
            Self::PersonA => PERSON,
            Self::PersonB => PERSON,
            Self::PersonSit => &[[0.0, 0.6, 0.15, 0.22, 0.65, 0.3]],
            Self::Hay => &[[0.0, 0.9, 0.0, 0.85, 1.1, 0.85]],
            Self::Wood => &[[0.0, 0.55, 0.0, 1.3, 0.75, 0.33]],
            Self::Drywall => &[[0.0, 0.1, 0.0, 1.6, 0.85, 0.26]],
            Self::ParkedLorry => &[[0.0, 1.6, 0.0, 1.2, 1.4, 3.75]],
            Self::ParkedBus => &[[0.0, 1.6, 0.0, 1.2, 1.3, 4.75]],
            Self::ParkedJeep => &[[0.0, 1.05, 0.0, 0.88, 0.85, 2.1]],
            Self::ParkedPickup => &[[0.0, 1.05, 0.0, 0.86, 0.8, 2.35]],
            Self::ParkedCar => &[[0.0, 0.8, 0.0, 0.78, 0.65, 1.78]],
            Self::ParkedBike => &[[0.0, 0.5, 0.0, 0.2, 0.5, 1.0]],
        }
    }
}

/// One model standing somewhere. (fx, fz) is the unit direction that its front faces.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub model: ModelName,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub fx: f64,
    pub fz: f64,
    /// Paint, as a hex colour.
    pub tint: u32,
}

/// Level ground for a building.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Terrace {
    pub x: f64,
    pub z: f64,
    pub y: f64,
    pub radius: f64,
}

const CREAM: u32 = 0xefe3c8;
const PINK: u32 = 0xe3a79a;
const BLUE: u32 = 0x9cc3d4;
const GREEN: u32 = 0xa9c9a0;
const YELLOW: u32 = 0xf0cf7a;
const PLAIN: u32 = 0xffffff;

struct Site {
    model: ModelName,
    /// Road sample.
    at: usize,
    /// 1 is left of someone driving toward higher samples.
    side: f64,
    /// Metres from the middle of the road.
    off: f64,
    tint: u32,
    /// Of its terrace.
    radius: f64,
    /// Height above the road.
    lift: f64,
}

const fn site(model: ModelName, at: usize, side: f64, off: f64, tint: u32, radius: f64, lift: f64) -> Site {
    Site { model, at, side, off, tint, radius, lift }
}

/// The hamlet by the camp turning, then the village around the last hairpin.
const SITES: [Site; 16] = [
    site(ModelName::Dhaba, 562, -1.0, 15.0, CREAM, 8.5, 0.0),
    site(ModelName::Tea, 588, 1.0, 8.6, PLAIN, 4.5, 0.0),
    site(ModelName::Shelter, 531, -1.0, 8.2, YELLOW, 4.5, 0.0),
    site(ModelName::HouseB, 588, -1.0, 13.5, BLUE, 6.0, 0.1),
    site(ModelName::HouseA, 611, -1.0, 15.5, PLAIN, 7.0, 0.2),
    site(ModelName::HouseC, 617, 1.0, 13.0, PINK, 6.5, 0.0),
    site(ModelName::HouseB, 640, 1.0, 13.5, GREEN, 6.0, 0.0),
    site(ModelName::HouseA, 662, 1.0, 16.0, PLAIN, 7.0, 0.0),
    site(ModelName::HouseC, 641, -1.0, 14.5, CREAM, 6.5, 0.1),
    site(ModelName::Tea, 1226, 1.0, 9.4, PLAIN, 4.5, -0.1),
    site(ModelName::HouseA, 1456, -1.0, 15.0, PLAIN, 7.0, 0.1),
    site(ModelName::HouseB, 1428, -1.0, 12.0, PINK, 6.0, 0.0),
    site(ModelName::HouseC, 1486, -1.0, 13.0, BLUE, 6.5, 0.0),
    site(ModelName::Temple, 1546, 1.0, 16.0, PLAIN, 7.0, 2.2),
    site(ModelName::HouseA, 1601, 1.0, 15.5, PLAIN, 7.0, 0.0),
    site(ModelName::Tea, 1581, 1.0, 8.6, PLAIN, 4.5, 0.0),
];

/// Gravel lay-bys where people stop and cattle rest: road sample, metres to the left, radius.
const LAYBYS: [(usize, f64, f64); 9] =
    [(652, -7.4, 4.0), (703, 7.6, 5.0), (1222, 7.6, 3.6), (1231, 7.2, 3.6), (1470, -7.4, 4.4), (1443, -7.8, 5.0), (1612, 7.4, 4.2), (1522, 7.6, 4.0), (1590, 7.4, 3.4)];

/// Around the buildings: (model, sample, metres to the left, which way it faces, paint).
#[rustfmt::skip]
const YARD: [(ModelName, usize, f64, i32, u32); 38] = {
    use ModelName::*;
    [
        (ParkedLorry, 546, -8.4, -1, 0xd9722e), (ParkedJeep, 575, -8.6, 1, 0xf2f2ee), (ParkedBike, 569, -9.6, 0, 0x7a1f1f), (ParkedCar, 603, 6.4, 1, 0x3d6e96), (ParkedPickup, 652, -6.6, -1, 0x9b3b2d),
        (PersonSit, 588, 6.7, 0, PLAIN), (PersonB, 584, 6.6, 1, PLAIN), (PersonA, 592, -8.6, 0, PLAIN), (PersonB, 565, -11.2, 0, PLAIN), (PersonA, 531, -7.4, 0, PLAIN), (PersonA, 634, 8.6, -1, PLAIN),
        (Cow, 700, 6.6, 1, PLAIN), (CowLying, 706, 6.2, 0, PLAIN), (Cow, 520, -7.2, -1, PLAIN), (CowLying, 653, 8.2, -1, PLAIN),
        (Wood, 600, -11.4, 0, PLAIN), (Wood, 627, 9.8, 0, PLAIN), (Hay, 603, -18.0, 0, PLAIN), (Hay, 651, 18.6, 0, PLAIN), (Hay, 629, -21.0, 0, PLAIN),
        (Drywall, 623, -9.4, 0, PLAIN), (Drywall, 626, -9.4, 0, PLAIN), (Drywall, 672, 9.2, 0, PLAIN), (Drywall, 675, 9.2, 0, PLAIN), (Drywall, 678, 9.2, 0, PLAIN),
        (PersonSit, 1226, 7.5, 0, PLAIN), (ParkedBike, 1231, 6.4, -1, 0x2f4f7f), (PersonB, 1221, 6.8, 1, PLAIN),
        (ParkedJeep, 1470, -6.5, -1, 0xf2f2ee), (Cow, 1441, -7.0, 1, PLAIN), (PersonA, 1446, -6.8, 0, PLAIN), (Hay, 1433, -14.8, 0, PLAIN), (Wood, 1463, -9.8, 0, PLAIN),
        (PersonA, 1541, 8.2, 0, PLAIN), (PersonSit, 1581, 6.7, 0, PLAIN), (PersonB, 1590, 7.0, 0, PLAIN), (ParkedCar, 1612, 6.2, 1, 0xc9c4b4), (CowLying, 1523, 6.8, -1, PLAIN),
    ]
};

/// Boards and milestones: (model, sample, which drivers it is for, metres from the middle of the road).
#[rustfmt::skip]
const BOARDS: [(ModelName, usize, i32, f64); 23] = {
    use ModelName::*;
    [
        (SignVillage, 458, 1, 6.6), (SignVillage, 742, -1, 6.6), (SignVillage, 1408, 1, 6.2),
        (Slogan0, 250, 1, 6.4), (Slogan1, 912, 1, 6.2), (Slogan2, 1150, -1, 6.2), (Slogan3, 1330, 1, 6.2), (Slogan2, 330, -1, 6.4), (Slogan0, 1010, -1, 6.2),
        (SignBridge, 818, 1, 5.6), (SignBridge, 906, -1, 5.6), (SignRocks, 948, 1, 5.3), (SignRocks, 1372, -1, 5.3), (SignCattle, 428, 1, 5.4), (SignCattle, 760, -1, 5.4), (SignSteep, 902, 1, 5.3), (SignSteep, 1636, -1, 5.3),
        (Mile2, 150, 1, 5.0), (Mile1, 700, -1, 5.0), (Mile0, 1000, 1, 5.0), (Mile0, 1200, -1, 5.0), (Mile2, 1500, 1, 5.0), (Mile1, 400, 1, 5.0),
    ]
};

struct Spot {
    x: f64,
    z: f64,
    hx: f64,
    hz: f64,
}

fn spot(highway: &Highway, at: usize, aside: f64) -> Spot {
    let road = &highway.road;
    let h = heading_at(road, at);
    Spot { x: road.x[at] + h.z * aside, z: road.z[at] - h.x * aside, hx: h.x, hz: h.z }
}

/// Ground to be levelled before the road is cut.
pub fn terraces(highway: &Highway) -> Vec<Terrace> {
    let level = |at: usize, aside: f64, radius: f64, lift: f64| {
        let Spot { x, z, .. } = spot(highway, at, aside);
        Terrace { x, z, radius, y: highway.road.y[at] + lift }
    };
    let laybys = LAYBYS.iter().map(|&(at, aside, radius)| level(at, aside, radius, 0.0));
    laybys.chain(SITES.iter().map(|s| level(s.at, s.side * s.off, s.radius, s.lift))).collect()
}

/// Raises or cuts the land to a terrace.
pub fn levelled(terrace: &Terrace, x: f64, z: f64, land: f64) -> f64 {
    let d = distance(x, z, terrace.x, terrace.z);
    let wide = terrace.radius + 7.0;
    if d >= wide {
        land
    } else {
        lerp(terrace.y, land, smoothstep(terrace.radius, wide, d))
    }
}

/// Whether anything but kerb stones and rails stands within `reach` of a place.
fn near(out: &[Placement], x: f64, z: f64, reach: f64) -> bool {
    out.iter().any(|p| p.model != ModelName::Parapet && p.model != ModelName::Rail && distance(p.x, p.z, x, z) < reach)
}

/// How far the heading swings over 40 m, as the sine of the angle over each half.
fn swing(highway: &Highway, i: usize) -> f64 {
    let road = &highway.road;
    let (a, b) = (heading_at(road, i.saturating_sub(12).max(1)), heading_at(road, (i + 12).min(road.count - 2)));
    b.x * a.z - b.z * a.x
}

/// Stands something beside the road. `turn` 0 faces the road, 1 faces drivers coming from lower samples and -1 those from
/// higher ones. Without a height it stands on the ground.
#[allow(clippy::too_many_arguments)]
fn beside(out: &mut Vec<Placement>, highway: &Highway, ground: &impl Fn(f64, f64) -> f64, model: ModelName, at: usize, aside: f64, turn: i32, tint: u32, y: Option<f64>) {
    let Spot { x, z, hx, hz } = spot(highway, at, aside);
    let s = if aside > 0.0 { -1.0 } else { 1.0 };
    let turn = f64::from(turn);
    let (fx, fz) = if turn == 0.0 { (hz * s, -hx * s) } else { (-hx * turn, -hz * turn) };
    out.push(Placement { model, x, y: y.unwrap_or_else(|| ground(x, z)), z, fx, fz, tint });
}

/// Stands everything along the finished road.
pub fn lay_roadside(highway: &Highway, ground: impl Fn(f64, f64) -> f64) -> Vec<Placement> {
    let Highway { road, portals, bridge, crossing, .. } = highway;
    let mut out: Vec<Placement> = Vec::new();
    let plain = |model: ModelName, x: f64, y: f64, z: f64, fx: f64, fz: f64| Placement { model, x, y, z, fx, fz, tint: PLAIN };
    for s in &SITES {
        beside(&mut out, highway, &ground, s.model, s.at, s.side * s.off, 0, s.tint, Some(road.y[s.at] + s.lift));
    }
    for &(model, at, aside, turn, tint) in &YARD {
        beside(&mut out, highway, &ground, model, at, aside, turn, tint, None);
    }

    let mut hairpins: Vec<(usize, bool)> = Vec::new();
    for i in portals[0] + 40..portals[1] - 40 {
        let turn = swing(highway, i);
        if turn.abs() < 0.92 || hairpins.last().is_some_and(|&(at, _)| i < at + 60) {
            continue;
        }
        // The middle of the bend lies a little further on.
        hairpins.push((i + 9, turn > 0.0));
    }
    for &(at, left) in &hairpins {
        for way in [1, -1] {
            let turns_left = left == (way == 1);
            let w = f64::from(way);
            let back = |metres: f64| js_round(at as f64 - w * metres) as usize;
            let mut sign = |model: ModelName, at: usize, aside: f64| beside(&mut out, highway, &ground, model, at, aside, way, PLAIN, None);
            sign(if turns_left { ModelName::SignHairpinLeft } else { ModelName::SignHairpinRight }, back(52.0), w * 5.4);
            sign(ModelName::SignHorn, back(32.0), w * 5.3);
            for k in [4.0, 8.6, 13.2] {
                let chevron = if turns_left { ModelName::SignChevronLeft } else { ModelName::SignChevronRight };
                sign(chevron, back(15.0 - k), if left { -5.9 } else { 5.9 });
            }
        }
    }
    for &(model, at, way, off) in &BOARDS {
        beside(&mut out, highway, &ground, model, at, f64::from(way) * off, way, PLAIN, None);
    }

    // Parapet stones and steel rails wherever the ground falls away beside the road.
    for side in [1, -1] {
        let s = f64::from(side);
        let mut next = 0;
        for i in portals[0] + 26..portals[1] - 26 {
            if i < next || (i + 6 > bridge[0] && i < bridge[1] + 6) || i.abs_diff(*crossing) < 22 {
                continue;
            }
            let edge = spot(highway, i, s * 4.75);
            let beyond = spot(highway, i, s * 9.0);
            if ground(beyond.x, beyond.z) > road.y[i] - 2.1 || near(&out, edge.x, edge.z, 2.2) {
                continue;
            }
            let block = (i / 34) as i32;
            // Now and then a stretch has been knocked away.
            if hash2(block, side, 71) < 0.12 {
                continue;
            }
            let steel = hash2(block, side, 72) < 0.42 && swing(highway, i).abs() < 0.2;
            let model = if steel { ModelName::Rail } else { ModelName::Parapet };
            out.push(plain(model, edge.x, ground(edge.x, edge.z), edge.z, -edge.hz * s, edge.hx * s));
            next = i + if steel { 4 } else { 2 };
        }
    }

    // Bridge: sixteen bays, the abutments and prayer flags along the rails.
    let deck = road.y[bridge[0]];
    let (from, to) = (road.z[bridge[0]] - 1.0, road.z[bridge[1]] + 1.0);
    let (x, bay) = (road.x[bridge[0]], 3.5);
    let bays = ((to - from) / bay).floor();
    let start = (from + to) / 2.0 - (bays * bay) / 2.0;
    for k in 0..bays as u32 {
        out.push(plain(ModelName::BridgeBay, x, deck, start + (f64::from(k) + 0.5) * bay, 0.0, 1.0));
    }
    out.push(plain(ModelName::Abutment, x, deck, from, 0.0, 1.0));
    out.push(plain(ModelName::Abutment, x, deck, to, 0.0, -1.0));
    for k in 0..9 {
        for side in [1.0, -1.0] {
            out.push(plain(ModelName::Flags, x + side * 4.2, deck + 1.95, from + 3.6 + f64::from(k) * 6.0, side, 0.0));
        }
    }
    let temple = *out.iter().find(|p| p.model == ModelName::Temple).expect("the village has a temple");
    for (dx, dz, fx, fz) in [(0.0, 2.9, 0.0, 1.0), (0.0, -2.9, 0.0, 1.0), (2.9, 0.0, 1.0, 0.0), (-2.9, 0.0, 1.0, 0.0)] {
        // Turned with the temple.
        let turned = |x: f64, z: f64| (temple.fz * x + temple.fx * z, temple.fz * z - temple.fx * x);
        let ((px, pz), (qx, qz)) = (turned(dx, dz), turned(fx, fz));
        out.push(plain(ModelName::Flags, temple.x + px, temple.y + 4.5, temple.z + pz, qx, qz));
    }

    // The tunnel mouths.
    for (end, &i) in portals.iter().enumerate() {
        let (outward, mouth) = if end == 0 { (1.0, i + 22) } else { (-1.0, i - 22) };
        out.push(plain(ModelName::Gallery, road.x[i] + outward * 22.0, road.y[i].min(road.y[mouth]), road.z[i], outward, 0.0));
    }

    // Power line on the uphill side, stepping over whatever is in the way.
    let mut since = 0;
    for i in portals[0] + 34..portals[1] - 24 {
        since += 1;
        if since < 36 || (i + 4 > bridge[0] && i < bridge[1] + 4) || i.abs_diff(*crossing) < 12 {
            continue;
        }
        let l = spot(highway, i, 7.6);
        let r = spot(highway, i, -7.6);
        let p = if ground(l.x, l.z) > ground(r.x, r.z) + 0.6 { l } else { r };
        let by_a_building = |s: &Site| {
            let b = spot(highway, s.at, s.side * s.off);
            distance(b.x, b.z, p.x, p.z) < if matches!(s.model, ModelName::Tea | ModelName::Shelter) { 4.0 } else { 7.0 }
        };
        if near(&out, p.x, p.z, 5.2) || SITES.iter().any(by_a_building) {
            continue;
        }
        out.push(plain(ModelName::Pole, p.x, ground(p.x, p.z), p.z, p.hx, p.hz));
        since = 0;
    }
    out
}

/// Colliders for everything beside the road.
pub fn roadside_solids(placements: &[Placement]) -> Vec<BoxProp> {
    let mut out = Vec::new();
    for (n, p) in placements.iter().enumerate() {
        for (k, &[cx, cy, cz, hx, hy, hz]) in p.model.solids().iter().enumerate() {
            out.push(BoxProp {
                id: format!("{}-{n}-{k}", p.model.name()),
                position: Vec3::new(p.x + p.fz * cx + p.fx * cz, p.y + cy, p.z - p.fx * cx + p.fz * cz),
                surface: Surface::Rock,
                half: Vec3::new(hx, hy, hz),
                pitch: 0.0,
                facing: Some(Xz::new(p.fx, p.fz)),
            });
        }
    }
    out
}
