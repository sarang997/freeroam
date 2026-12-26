//! What stands on a plot: the plan of a building, drawn from its seed by the rules of the region. Physics and every level of
//! detail of the picture are made from the same plan. Later, whatever opens its doors to the player finds its trade here.
use super::homes::{Home, HomeStyle, STOREY};
use super::land::Land;
use crate::noise::hash2;

pub type Rgb = [u8; 3];

/// What a building lives from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Trade {
    Home = 0,
    Store = 1,
    Dhaba = 2,
    Hotel = 3,
    Homestay = 4,
    Workshop = 5,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Roof {
    /// People walk, dry clothes and keep water on it.
    Flat = 0,
    Gable = 1,
    Hip = 2,
    /// One slope that falls toward the back.
    Shed = 3,
}

/// One block of a building. Across and along are measured from the middle of the plot: +X to the left of someone who looks out
/// of the front door, +Z out of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mass {
    pub x0: f64,
    pub x1: f64,
    pub z0: f64,
    pub z1: f64,
    /// Storeys below it, and its own.
    pub from: u32,
    pub floors: u32,
    pub roof: Roof,
    /// Whether the ridge runs along X.
    pub along: bool,
}

impl Mass {
    pub fn wide(&self) -> f64 {
        self.x1 - self.x0
    }
    pub fn deep(&self) -> f64 {
        self.z1 - self.z0
    }
    /// Top of its walls above the ground floor.
    pub fn top(&self) -> f64 {
        f64::from(self.from + self.floors) * STOREY
    }
    /// Metres that its roof rises above its walls.
    pub fn rise(&self, pitch: f64) -> f64 {
        match self.roof {
            Roof::Flat => 0.,
            Roof::Shed => self.deep() * pitch * 0.45,
            _ if self.along => self.deep() / 2. * pitch,
            _ => self.wide() / 2. * pitch,
        }
    }
}

/// How an upper floor reaches out into the open.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Balcony {
    None,
    Iron,
    Solid,
    /// The timber gallery of an old house.
    Wood,
}

/// A levelled yard in front, held by a wall of dry stone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Platform {
    pub x0: f64,
    pub x1: f64,
    pub deep: f64,
    /// Metres from its edge down to the ground.
    pub tall: f64,
    /// The side, 1 or -1 along X, where the steps lead down.
    pub steps: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Building {
    pub home: Home,
    pub trade: Trade,
    /// One to three. The first is the main one.
    pub masses: Vec<Mass>,
    pub balcony: Balcony,
    /// Bits of the sides that have a balcony or gallery: front, left, right, back.
    pub sides: u8,
    /// Metres that floors above the ground floor stand out over the front.
    pub jut: f64,
    /// Rise of the roof for each metre toward its ridge, and metres that its eaves reach out.
    pub pitch: f64,
    pub eaves: f64,
    pub paint: Rgb,
    /// Of bands, railings and frames.
    pub trim: Rgb,
    pub sheet: Rgb,
    pub wood: Rgb,
    /// Numbers of `paint` and `sheet` in `PAINTS` and `SHEETS`.
    pub paint_number: u32,
    pub sheet_number: u32,
    /// The ground floor is faced with stone.
    pub stone: bool,
    /// Columns for one more floor stand on the roof, as they do when a family builds as it earns.
    pub unfinished: bool,
    /// It stands alone among fields.
    pub farm: bool,
    pub terrace: Option<Platform>,
}

/// Weathered plaster, sRGB: the first are of the hills, then raw cement, lime wash, brick and stone.
pub const PAINTS: [Rgb; 16] = [
    [226, 216, 192], [232, 228, 218], [212, 192, 156], [178, 198, 204], [186, 200, 174], [212, 178, 164], [222, 196, 164], [168, 190, 178],
    [220, 212, 184], [196, 168, 150], [172, 168, 160], [158, 154, 146], [236, 230, 216], [214, 200, 176], [176, 112, 88], [186, 178, 164],
];
/// Roofs, sRGB: painted sheet, bare and rusted sheet, slates and clay.
pub const SHEETS: [Rgb; 16] = [
    [66, 106, 86], [142, 62, 50], [76, 106, 138], [154, 154, 150], [126, 90, 72], [174, 164, 156], [104, 128, 112], [160, 84, 62],
    [92, 96, 100], [112, 112, 110], [82, 86, 92], [124, 116, 106], [196, 180, 152], [186, 176, 158], [150, 146, 138], [178, 172, 162],
];
const TRIMS: [Rgb; 6] = [[150, 66, 52], [240, 236, 226], [92, 118, 104], [98, 116, 140], [128, 88, 60], [196, 190, 178]];
const WOODS: [Rgb; 6] = [[124, 90, 62], [104, 76, 54], [142, 104, 72], [116, 92, 72], [88, 66, 50], [112, 128, 104]];

const FRONT: u8 = 1;
const LEFT: u8 = 2;
const RIGHT: u8 = 4;
const BACK: u8 = 8;

impl Building {
    /// Whether it stands in a row beside a road.
    pub fn in_row(h: &Home) -> bool {
        h.seed < 1_000_000_000
    }

    pub fn new(land: &Land, h: &Home) -> Self {
        let luck = |salt: i32| hash2(h.seed, salt, 731);
        let row = Self::in_row(h);
        let style = h.style;
        let (w, d) = (h.wide / 2., h.deep / 2.);
        let farm = !row && land.settled(h.x, h.z) <= 0.;
        let trade = trade_of(h, luck(1), luck(2), h.y * super::climate::REAL_HEIGHT);

        let pick = |list: &[u32], r: f64| list[((r * list.len() as f64) as usize).min(list.len() - 1)];
        let paint_number = match style {
            HomeStyle::Brick => 14,
            HomeStyle::Timber => pick(&[15, 15, 12, 13], luck(3)),
            HomeStyle::Mud => pick(&[12, 12, 12, 13], luck(3)),
            _ => pick(&[0, 0, 1, 1, 1, 2, 3, 4, 5, 6, 6, 7, 8, 9, 10, 10, 11], luck(3)),
        };
        let sheet_number = match style {
            HomeStyle::Timber => pick(&[8, 8, 9, 9, 10, 11, 5, 3], luck(4)),
            HomeStyle::Mud => 12 + (luck(4) * 1.99) as u32,
            HomeStyle::Tin => pick(&[0, 0, 0, 1, 1, 2, 3, 3, 4, 5, 6, 7], luck(4)),
            _ => 14 + (luck(4) * 1.99) as u32,
        };

        let roof = match style {
            HomeStyle::Tin => if luck(5) < 0.42 { Roof::Hip } else if luck(5) < 0.88 || h.floors > 2 { Roof::Gable } else { Roof::Shed },
            HomeStyle::Timber => if luck(5) < 0.4 { Roof::Hip } else { Roof::Gable },
            _ => Roof::Flat,
        };
        let along = if luck(6) < 0.78 { h.wide >= h.deep * 0.8 } else { h.wide < h.deep * 0.8 };
        let whole = Mass { x0: -w, x1: w, z0: -d, z1: d, from: 0, floors: h.floors, roof, along };
        // Wings get the simplest roof that keeps rain off the wall they lean on.
        let lean = |m: Mass| Mass { roof: if roof == Roof::Flat { Roof::Flat } else { Roof::Shed }, along: true, ..m };
        let way = if luck(7) < 0.5 { 1. } else { -1. };
        let across = |a: f64, b: f64| if way > 0. { (a, b) } else { (-b, -a) };
        let shape = luck(8);
        let mut masses = vec![whole];
        match style {
            HomeStyle::Tower => {}
            _ if shape < 0.3 => {}
            // The top floor leaves room for a terrace.
            HomeStyle::Concrete | HomeStyle::Brick | HomeStyle::Mud | HomeStyle::Tin if shape < 0.62 && h.floors > 1 => {
                let (x0, x1) = across(-w, w - h.wide * (0.28 + luck(9) * 0.2));
                let z1 = if style == HomeStyle::Mud { d - h.deep * 0.3 } else { d };
                masses = vec![Mass { floors: h.floors - 1, roof: Roof::Flat, ..whole }, Mass { x0, x1, z1, from: h.floors - 1, floors: 1, along: (x1 - x0) >= (z1 + d), ..whole }];
            }
            // One side stands back from the front.
            _ if shape < 0.84 => {
                let cut = -w + h.wide * (0.5 + luck(9) * 0.18);
                let (a0, a1) = across(-w, cut);
                let (b0, b1) = across(cut, w);
                let back = d - h.deep * (0.22 + luck(10) * 0.16);
                let low = if h.floors > 1 && luck(11) < 0.6 { h.floors - 1 } else { h.floors };
                let side = Mass { x0: b0, x1: b1, z1: back, floors: low, ..whole };
                masses = vec![Mass { x0: a0, x1: a1, along: (a1 - a0) >= h.deep, ..whole }, if low < h.floors { lean(side) } else { Mass { along: true, ..side } }];
            }
            // A low part at the back holds the kitchen or the animals.
            _ => {
                let cut = -d + h.deep * (0.26 + luck(9) * 0.12);
                let (x0, x1) = across(-w, w - h.wide * luck(10) * 0.35);
                masses = vec![Mass { z0: cut, along: h.wide >= d - cut, ..whole }, lean(Mass { x0, x1, z1: cut, floors: (h.floors - 1).max(1), ..whole })];
            }
        }

        let floors = h.floors;
        let r = luck(12);
        let balcony = match style {
            HomeStyle::Timber => Balcony::Wood,
            HomeStyle::Mud | HomeStyle::Tower => Balcony::None,
            _ if floors < 2 => Balcony::None,
            HomeStyle::Brick => if r < 0.4 { Balcony::Iron } else { Balcony::None },
            _ => if r < 0.56 { Balcony::Iron } else if r < 0.8 { Balcony::Solid } else { Balcony::None },
        };
        let sides = match balcony {
            Balcony::None => 0,
            // Neighbours in a row leave no room beside the house.
            Balcony::Wood if row => FRONT,
            Balcony::Wood => match (luck(13) * 5.) as u32 {
                0 => FRONT,
                1 => FRONT | LEFT,
                2 => FRONT | RIGHT,
                3 => FRONT | LEFT | RIGHT,
                _ => FRONT | LEFT | RIGHT | BACK,
            },
            _ => FRONT | if row { 0 } else { [0, 0, LEFT, RIGHT][(luck(13) * 4.) as usize] },
        };
        let jut = if matches!(style, HomeStyle::Concrete | HomeStyle::Tin | HomeStyle::Brick) && floors > 1 && balcony == Balcony::None && luck(14) < 0.7 { 0.5 + luck(15) * 0.5 } else { 0. };
        let mut b = Self {
            home: *h,
            trade,
            masses,
            balcony,
            sides,
            jut,
            pitch: match style {
                HomeStyle::Timber => 0.5 + luck(16) * 0.24,
                _ if roof == Roof::Hip => 0.42 + luck(16) * 0.26,
                _ => 0.34 + luck(16) * 0.34,
            },
            eaves: if style == HomeStyle::Timber { 0.95 + luck(17) * 0.35 } else { 0.5 + luck(17) * 0.35 },
            paint: PAINTS[paint_number as usize],
            trim: TRIMS[(luck(18) * 5.99) as usize],
            sheet: SHEETS[sheet_number as usize],
            wood: WOODS[(luck(19) * 5.99) as usize],
            paint_number,
            sheet_number,
            stone: matches!(style, HomeStyle::Concrete | HomeStyle::Tin) && luck(20) < 0.3,
            unfinished: matches!(style, HomeStyle::Concrete | HomeStyle::Brick) && luck(21) < 0.34,
            farm,
            terrace: None,
        };
        b.terrace = b.terrace_on(land, luck(22), luck(23));
        b
    }

    /// From the axes of the plot to the world.
    pub fn world(&self, x: f64, z: f64) -> (f64, f64) {
        let h = &self.home;
        (h.x + h.hz * x + h.hx * z, h.z - h.hx * x + h.hz * z)
    }

    /// Where the front door is, on the ground floor of the main block.
    pub fn door(&self) -> (f64, f64) {
        let m = &self.masses[0];
        ((m.x0 + m.x1) / 2., m.z1)
    }

    fn terrace_on(&self, land: &Land, a: f64, b: f64) -> Option<Platform> {
        let h = &self.home;
        if Self::in_row(h) || h.style == HomeStyle::Tower {
            return None;
        }
        let drop = |x: f64, z: f64| {
            let (x, z) = self.world(x, z);
            h.y - land.smooth_at(x, z)
        };
        let (w, d) = (h.wide / 2., h.deep / 2.);
        let steps = if drop(w + 1., d) < drop(-w - 1., d) { 1. } else { -1. };
        let (x0, x1) = (-w - 0.3 - a * 0.8, w + 0.3 + b * 0.8);
        // As deep as the slope allows.
        [3.2, 2.5, 1.9].into_iter().map(|deep| deep - a * 0.4).find_map(|deep| {
            let tall = [x0, 0., x1].into_iter().map(|x| drop(x, d + deep)).fold(0., f64::max);
            let (x, z) = self.world(0., d + deep);
            (tall > 0.35 && tall < 3.6 && land.road_gap(x, z, 9.) > 5. && land.river_gap(x, z, 6.) > 2.).then_some(Platform { x0, x1, deep, tall, steps })
        })
    }
}

/// What ties a building to its neighbours: trodden ways, each from one place to another, and dry stone walls around fields.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Surroundings {
    pub ways: Vec<[(f64, f64); 2]>,
    pub walls: Vec<[(f64, f64); 2]>,
}

impl Building {
    /// Only what is drawn close by needs this, so it is not part of the plan.
    pub fn surroundings(&self, land: &Land) -> Surroundings {
        let h = &self.home;
        let mut out = Surroundings::default();
        if Self::in_row(h) || h.style == HomeStyle::Tower {
            return out;
        }
        let door = match self.terrace {
            Some(t) => self.world(if t.steps > 0. { t.x1 } else { t.x0 } + t.steps * (t.tall * 1.5 + 0.4), h.deep / 2. + t.deep - 0.75),
            None => { let (x, z) = self.door(); self.world(x, z + 1.6) }
        };
        let dry = |a: (f64, f64), b: (f64, f64)| {
            // Clear of rivers and roads, and not across a gully.
            let at = |t: f64| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            let high = |p: (f64, f64)| land.smooth_at(p.0, p.1);
            [0.2, 0.5, 0.8].into_iter().all(|t| land.river_gap(at(t).0, at(t).1, 8.) > 2. && land.road_gap(at(t).0, at(t).1, 8.) > 1.) && high(at(0.5)) > high(a).min(high(b)) - 0.8
        };
        let (i, j) = super::homes::yard_of(h.seed);
        if !self.farm {
            // Everyone comes to the yard in the middle of the cluster, and from there to the next one.
            let middle = super::homes::cluster(i, j);
            if (middle.0 - door.0).hypot(middle.1 - door.1) < 30. && dry(door, middle) {
                out.ways.push([door, middle]);
            }
            let next = match (i.rem_euclid(3), j.rem_euclid(3)) {
                (2, 1) | (2, 2) => Some(super::homes::cluster(i + 1, j)),
                (1, 2) | (0, 2) => Some(super::homes::cluster(i, j + 1)),
                _ => None,
            };
            if let Some(next) = next.filter(|n| dry(middle, *n)) {
                out.ways.push([middle, next]);
            }
        }
        // One way from each cluster, and from every farm, leads to the road.
        let from = if self.farm { door } else { super::homes::cluster(i, j) };
        let gap = land.road_gap(from.0, from.1, 42.);
        let first = self.farm || (i.rem_euclid(3), j.rem_euclid(3)) == (0, 0);
        if first && gap < 40. && gap > 2. {
            let far = |x: f64, z: f64| land.road_gap(x, z, 60.);
            let g = (far(from.0 + 1., from.1) - far(from.0 - 1., from.1), far(from.0, from.1 + 1.) - far(from.0, from.1 - 1.));
            let l = g.0.hypot(g.1);
            let to = (from.0 - g.0 / l * (gap - 1.2), from.1 - g.1 / l * (gap - 1.2));
            if l > 0.5 && dry(from, to) {
                out.ways.push([from, to]);
            }
        }
        if self.farm {
            let r = |k: i32| hash2(h.seed, 40 + k, 731);
            let (w, d) = (h.wide / 2., h.deep / 2.);
            let (x0, x1, z0, z1) = (-w - 4. - r(1) * 7., w + 4. + r(2) * 7., -d - 3. - r(3) * 5., d + 6. + r(4) * 7.);
            let corners = [(x0, z1), (x1, z1), (x1, z0), (x0, z0)];
            for k in 0..4 {
                let (a, b) = (corners[k], corners[(k + 1) % 4]);
                let count = ((b.0 - a.0).hypot(b.1 - a.1) / 2.4).ceil() as i32;
                for s in 0..count {
                    // A gate in front, and gaps where stones have fallen.
                    if k == 0 && (s - count / 2).abs() < 1 || r(10 + k as i32 * 20 + s) < 0.08 {
                        continue;
                    }
                    let at = |t: f64| self.world(a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
                    let piece = [at(f64::from(s) / f64::from(count)), at(f64::from(s + 1) / f64::from(count))];
                    if dry(piece[0], piece[1]) {
                        out.walls.push(piece);
                    }
                }
            }
        }
        out
    }
}

fn trade_of(h: &Home, r: f64, s: f64, real: f64) -> Trade {
    if h.shop {
        return if r < 0.44 { Trade::Store } else if r < 0.68 { Trade::Dhaba } else if r < 0.84 || h.floors < 3 { Trade::Workshop } else { Trade::Hotel };
    }
    let row = Building::in_row(h);
    match h.style {
        HomeStyle::Tin | HomeStyle::Concrete if h.floors > 2 && real > 1100. && r < 0.34 => Trade::Hotel,
        HomeStyle::Timber | HomeStyle::Tin | HomeStyle::Mud if real > 1100. && s < if row { 0.3 } else { 0.1 } => Trade::Homestay,
        _ => Trade::Home,
    }
}
