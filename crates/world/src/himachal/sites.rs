//! Places beside the roads that are worth a look.
use super::cells::Cells;
use super::climate::{dryness_at, REAL_HEIGHT};
use super::land::{Cover, Land};
use super::pack::{Built, PlaceData, PlaceKind, RoadKind, ROAD_STEP};
use super::roads::{LayUse, RoadLine};
use crate::noise::{hash2, js_round, NEARLY_A_TURN};
use crate::types::Xz;

/// Places beside the roads that are worth a look, each different from the houses around it. The first seven are the uses of
/// lay-bys.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SiteKind {
    Dhaba,
    Stall,
    Shrine,
    Shelter,
    View,
    Yard,
    Chorten,
    HighwayDhaba,
    Fuel,
    Toll,
    Kiln,
    Tank,
    Mast,
    Gate,
    Gurdwara,
    Monastery,
    Pagoda,
}

impl From<LayUse> for SiteKind {
    fn from(use_: LayUse) -> Self {
        match use_ {
            LayUse::Dhaba => Self::Dhaba,
            LayUse::Stall => Self::Stall,
            LayUse::Shrine => Self::Shrine,
            LayUse::Shelter => Self::Shelter,
            LayUse::View => Self::View,
            LayUse::Yard => Self::Yard,
            LayUse::Chorten => Self::Chorten,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Site {
    pub kind: SiteKind,
    /// Its middle, on the ground.
    pub x: f64,
    pub y: f64,
    pub z: f64,
    /// Unit direction that its front faces.
    pub hx: f64,
    pub hz: f64,
    /// Metres around it that houses and trees keep clear of.
    pub radius: f64,
    /// Metres that its walls reach down a slope.
    pub foot: f64,
    pub seed: i32,
    /// The road that it belongs to, if any, and the sample beside it.
    pub road: Option<usize>,
    pub sample: usize,
    /// 1 on the left of that road and -1 on its right.
    pub side: i32,
}

const CELL: f64 = 128.0;
/// Metres around the largest site.
const WIDEST: f64 = 34.0;

/// Every site of the world, found by where it is.
#[derive(Clone, Debug)]
pub struct SiteBook {
    pub all: Vec<Site>,
    cells: Cells,
}

impl SiteBook {
    fn new(land: &Land) -> Self {
        Self::from_sites(find_sites(land))
    }
    pub(super) fn from_sites(all: Vec<Site>) -> Self {
        Self { cells: Cells::new(CELL, all.iter().map(|s| (s.x, s.z))), all }
    }

    /// Sites whose middle lies in a rectangle.
    pub fn within(&self, x0: f64, z0: f64, x1: f64, z1: f64) -> impl Iterator<Item = &Site> + '_ {
        self.cells.touched(x0, z0, x1, z1).map(|n| &self.all[n]).filter(move |s| s.x >= x0 && s.x < x1 && s.z >= z0 && s.z < z1)
    }

    /// Whether a place is taken by a site.
    pub fn taken(&self, x: f64, z: f64, room: f64) -> bool {
        let reach = WIDEST + room;
        self.cells.touched(x - reach, z - reach, x + reach, z + reach).any(|n| self.all[n].near(x, z, room))
    }
}

impl Site {
    /// Whether a place lies less than `room` metres outside its circle.
    #[inline]
    fn near(&self, x: f64, z: f64, room: f64) -> bool {
        (self.x - x) * (self.x - x) + (self.z - z) * (self.z - z) < (self.radius + room) * (self.radius + room)
    }
}

/// The sites of a land. They are found when somebody first asks, and kept.
pub fn sites_of(land: &Land) -> &SiteBook {
    land.sites.get_or_init(|| SiteBook::new(land))
}

/// A place beside a road, `aside` metres to its left.
#[inline]
pub fn beside_road(r: &RoadLine, i: usize, aside: f64) -> Xz {
    Xz::new(r.x[i] + f64::from(r.hz[i]) * aside, r.z[i] - f64::from(r.hx[i]) * aside)
}

/// The original rounds an eighth of a turn like this, and the foot of every building depends on it.
#[allow(clippy::approx_constant)]
const NEARLY_AN_EIGHTH: f64 = 0.7854;

/// How far the ground under a building falls away from its middle.
fn foot_of(land: &Land, x: f64, z: f64, y: f64, reach: f64) -> f64 {
    let low = (0..8).fold(y, |low, k| {
        let turn = f64::from(k) * NEARLY_AN_EIGHTH;
        low.min(land.smooth_at(x + turn.sin() * reach, z + turn.cos() * reach))
    });
    (y - low + 0.6).min(14.0)
}

/// The sites found so far.
struct Finder<'a> {
    land: &'a Land,
    out: Vec<Site>,
}

impl Finder<'_> {
    fn free(&self, x: f64, z: f64, radius: f64) -> bool {
        self.out.iter().all(|s| (s.x - x) * (s.x - x) + (s.z - z) * (s.z - z) > (s.radius + radius) * (s.radius + radius))
    }

    /// Adds a site on natural ground, away from the roads.
    fn add(&mut self, kind: SiteKind, at: Xz, facing: Xz, radius: f64) -> &mut Site {
        let Xz { x, z } = at;
        let y = self.land.smooth_at(x, z);
        let site = Site {
            kind,
            x,
            y,
            z,
            hx: facing.x,
            hz: facing.z,
            radius,
            foot: foot_of(self.land, x, z, y, radius * 0.8),
            seed: (hash2(js_round(x) as i32, js_round(z) as i32, 821) * 1e6) as i32,
            road: None,
            sample: 0,
            side: 1,
        };
        self.out.push(site);
        let last = self.out.len() - 1;
        &mut self.out[last]
    }

    /// One place in every `slot` samples of a wide road, where there is room for it.
    #[allow(clippy::too_many_arguments)]
    fn beside(&mut self, road: usize, kind: SiteKind, slot: usize, wanted: f64, set_back: f64, radius: f64, salt: i32) {
        let land = self.land;
        let r = &land.roads[road];
        let wide_at = |i: usize| wide_at(r, i);
        for s in 0..r.count.div_ceil(slot) {
            let seed = (road * 64 + s) as i32;
            for k in 0..6 {
                let i = s * slot + (hash2(seed, k, salt) * slot as f64) as usize;
                if i < 60 || i + 60 > r.count || !wide_at(i) || !wide_at(i - 14) || !wide_at(i + 14) || f64::from(r.bend[i]).abs() > 0.002 {
                    continue;
                }
                let side = if hash2(seed, k + 40, salt) < 0.5 { 1 } else { -1 };
                let turn = f64::from(side);
                let at = beside_road(r, i, turn * (f64::from(r.level[i]) + set_back));
                let Xz { x, z } = at;
                if land.settled(x, z) > wanted || (land.smooth_at(x, z) - r.y[i]).abs() > 1.4 {
                    continue;
                }
                if land.river_gap(x, z, radius) < radius || land.lake_at(x, z) > -1e6 || !self.free(x, z, radius) || crossed(land, x, z, road, i, radius) {
                    continue;
                }
                let site = self.add(kind, at, Xz::new(-f64::from(r.hz[i]) * turn, f64::from(r.hx[i]) * turn), radius);
                (site.road, site.sample, site.side) = (Some(road), i, side);
                break;
            }
        }
    }

    /// Towers over the towns, and the few buildings that everybody knows.
    fn landmarks(&mut self) {
        let trunk = &self.land.roads[0];
        let front = Xz::new(-f64::from(trunk.hz[42]), f64::from(trunk.hx[42]));
        self.add(SiteKind::Gate, beside_road(trunk, 42, 74.0), front, 34.0);
        for (n, p) in self.land.data.places.iter().enumerate() {
            let named = |names: &[&str]| names.iter().any(|name| p.name.contains(name));
            if p.name == "Kiratpur Sahib" {
                self.raise(n, p, SiteKind::Gurdwara, 861, [36.0, 90.0], 26.0, 0.25, 26.0);
            }
            if p.name == "Manali" {
                self.raise(n, p, SiteKind::Pagoda, 862, [60.0, 190.0], 15.0, 0.45, 14.0);
            }
            if dryness_at(p.x, p.z) > 0.3 && named(&["Key", "Dhankar", "Tabo", "Kaza", "Kibber", "Kunzum"]) {
                self.raise(n, p, SiteKind::Monastery, 863, [if named(&["Key", "Dhankar"]) { 30.0 } else { 60.0 }, 170.0], 18.0, 0.7, 24.0);
            }
            if matches!(p.kind, PlaceKind::Sight | PlaceKind::Pass) {
                continue;
            }
            let village = p.kind == PlaceKind::Village;
            if self.land.smooth_at(p.x, p.z) * REAL_HEIGHT < 1000.0 {
                self.raise(n, p, SiteKind::Tank, 864, [30.0, if village { 90.0 } else { 170.0 }], 10.0, 0.2, 7.0);
            }
            self.raise(n, p, SiteKind::Mast, 866, [40.0, if village { 110.0 } else { 220.0 }], 9.0, 0.6, 4.0);
        }
    }

    /// Puts a building near the middle of a place, on fairly level ground away from roads and water, if there is any.
    #[allow(clippy::too_many_arguments)]
    fn raise(&mut self, n: usize, p: &PlaceData, kind: SiteKind, salt: i32, [near, far]: [f64; 2], room: f64, steep: f64, radius: f64) {
        let land = self.land;
        let mut best = None;
        let mut least = f64::INFINITY;
        for k in 0..14 {
            let turn = hash2(n as i32, k, salt) * NEARLY_A_TURN;
            let d = near + (far - near) * hash2(n as i32, k, salt + 1);
            let (x, z) = (p.x + turn.sin() * d, p.z + turn.cos() * d);
            let slope = (land.smooth_at(x + 7.0, z) - land.smooth_at(x - 7.0, z)).hypot(land.smooth_at(x, z + 7.0) - land.smooth_at(x, z - 7.0)) / 14.0;
            if slope > steep || !self.free(x, z, 12.0) || land.road_gap(x, z, room + 2.0) < room || land.river_gap(x, z, 14.0) < 12.0 || land.lake_at(x, z) > -1e6 {
                continue;
            }
            let cost = d + slope * 160.0;
            if cost < least {
                least = cost;
                best = Some(Xz::new(x, z));
            }
        }
        let Some(at) = best else { return };
        // It faces the road.
        let road = &land.roads[p.road];
        let (dx, dz) = (road.x[p.sample] - at.x, road.z[p.sample] - at.z);
        let d = super::roads::or_one(dx.hypot(dz));
        self.add(kind, at, Xz::new(dx / d, dz / d), radius);
    }
}

fn wide_at(r: &RoadLine, i: usize) -> bool {
    r.kind[i] <= RoadKind::FourLane && r.built[i] == Built::Open
}

fn find_sites(land: &Land) -> Vec<Site> {
    let mut f = Finder { land, out: Vec::new() };
    f.landmarks();

    // The highways of the plains have toll plazas, filling stations and big restaurants for lorry drivers.
    for (road, r) in land.roads.iter().enumerate() {
        for lay in &r.lays {
            let (mid, side) = (lay.mid, f64::from(lay.side));
            let at = beside_road(r, mid, side * (f64::from(r.level[mid]) + lay.wide * if lay.use_ == LayUse::View { 0.4 } else { 0.52 }));
            if crossed(land, at.x, at.z, road, mid, 12.0) {
                continue;
            }
            let front = Xz::new(-f64::from(r.hz[mid]) * side, f64::from(r.hx[mid]) * side);
            let site = f.add(lay.use_.into(), at, front, (lay.to - lay.from) as f64 * ROAD_STEP * 0.42);
            (site.y, site.foot, site.seed, site.road, site.sample, site.side) = (r.y[mid], 1.5, lay.seed, Some(road), mid, lay.side);
        }
        if road == 0 {
            for km in [38.0, 118.0, 262.0] {
                let Some(mut i) = r.km.iter().position(|&v| v >= km) else { continue };
                while i > 0
                    && i + 200 < r.count
                    && (!wide_at(r, i) || f64::from(r.bend[i]).abs() > 0.001 || land.settled(r.x[i], r.z[i]) > 0.1 || crossed(land, r.x[i], r.z[i], road, i, 30.0))
                {
                    i += 5;
                }
                let site = f.add(SiteKind::Toll, Xz::new(r.x[i], r.z[i]), Xz::new(f64::from(r.hx[i]), f64::from(r.hz[i])), 30.0);
                (site.y, site.foot, site.road, site.sample) = (r.y[i], 1.0, Some(road), i);
            }
        }
        f.beside(road, SiteKind::Fuel, 900, 0.5, 13.0, 16.0, 841);
        f.beside(road, SiteKind::HighwayDhaba, 330, 0.35, 15.0, 21.0, 842);
    }

    // Brick kilns smoke among the fields of Punjab and Haryana.
    let b = land.bounds;
    let cell = 1300.0;
    for j in 0..((b.z1 - b.z0) / cell).ceil() as i32 {
        for i in 0..((b.x1 - b.x0) / cell).ceil() as i32 {
            if hash2(i, j, 851) > 0.7 {
                continue;
            }
            let (x, z) = (b.x0 + (f64::from(i) + hash2(i, j, 852)) * cell, b.z0 + (f64::from(j) + hash2(i, j, 853)) * cell);
            if land.smooth_at(x, z) * REAL_HEIGHT > 380.0 || land.cover_at(x, z) != Cover::Crops || land.settled(x, z) > -0.2 {
                continue;
            }
            let gap = land.road_gap(x, z, 760.0);
            if !(55.0..760.0).contains(&gap) || !f.free(x, z, 30.0) {
                continue;
            }
            let turn = hash2(i, j, 854) * NEARLY_A_TURN;
            f.add(SiteKind::Kiln, Xz::new(x, z), Xz::new(turn.sin(), turn.cos()), 30.0);
        }
    }
    f.out
}

/// Whether another road runs through a place beside a road.
pub(super) fn crossed(land: &Land, x: f64, z: f64, road: usize, sample: usize, room: f64) -> bool {
    land.roads.iter().enumerate().any(|(l, r)| {
        if l != road {
            return [r.start, r.end].into_iter().flatten().any(|j| j.road == road && j.sample.abs_diff(sample) < 40);
        }
        // The road itself may come back in a hairpin.
        (sample.saturating_sub(90)..r.count.min(sample + 90)).step_by(2).any(|i| {
            let reach = f64::from(r.level[i]) + room;
            i.abs_diff(sample) > 26 && (r.x[i] - x) * (r.x[i] - x) + (r.z[i] - z) * (r.z[i] - z) < reach * reach
        })
    })
}
