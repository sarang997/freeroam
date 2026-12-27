//! Everything that people have put along the roads.
use std::f64::consts::{FRAC_PI_2, PI};

use super::climate::REAL_HEIGHT;
use super::homes::{gap_near, Home};
use super::land::{with_pieces, Cover, Land};
use super::pack::{Built, RoadKind};
use super::roads::{line_of, sample_of};
use super::pack::ROAD_STEP;
use super::establishments::establishment_at;
use super::sites::{beside_road, sites_of, Site, SiteKind};
use super::things::in_the_way;
use crate::noise::hash2;
use crate::roadside::{ModelName, Placement};
use crate::surfaces::Surface;
use crate::types::{BoxProp, Vec3, Xz};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PostKind {
    Pole,
    Lamp,
    Metro,
}

/// The post that wires run to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NextPost {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub hx: f64,
    pub hz: f64,
    pub tall: f64,
}

/// Something slender that stands beside the road.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Post {
    pub kind: PostKind,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    /// Direction of the road beside it.
    pub hx: f64,
    pub hz: f64,
    pub tall: f64,
    /// Steel poles stand in the hills and concrete ones on the plains. Lamps hang on the poles of towns.
    pub steel: bool,
    pub lit: bool,
    /// Which way the road lies: 1 to the left of (hx, hz) and -1 to the right.
    pub to_road: i32,
    /// The next pole that its wires run to.
    pub next: Option<NextPost>,
    pub seed: i32,
    pub road: usize,
    pub sample: usize,
}

/// Everything that people have put along the roads of a square of the world.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Street {
    pub posts: Vec<Post>,
    pub models: Vec<Placement>,
    pub sites: Vec<Site>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metro {
    pub from: usize,
    pub to: usize,
    pub height: f64,
    pub wide: f64,
}

/// Samples of the trunk road that the metro runs above, and how high.
pub const METRO: Metro = Metro { from: 70, to: 1010, height: 10.2, wide: 8.8 };

/// Samples between two poles, two lamps, and two piers of the metro.
/// The original rounds a turn like this, and which way people face depends on it.
#[allow(clippy::approx_constant)]
const ROUGHLY_A_TURN: f64 = 6.28;

const POLES: usize = 9;
const LAMPS: usize = 9;
const PIERS: usize = 7;

impl Post {
    fn as_next(&self) -> NextPost {
        NextPost { x: self.x, y: self.y, z: self.z, hx: self.hx, hz: self.hz, tall: self.tall }
    }
}

/// The electricity pole at a sample of a road, if there is one. Its wires are not strung yet.
fn pole_at(land: &Land, road: usize, i: usize) -> Option<Post> {
    let r = &land.roads[road];
    if i < 6 || i + 7 > r.count || r.kind[i] > RoadKind::Rough || !r.open(i as i64 - 1, i as i64 + 1) {
        return None;
    }
    let real = r.y[i] * REAL_HEIGHT;
    let town = land.settled(r.x[i], r.z[i]);
    if real > 3150.0 && town < -0.6 {
        return None;
    }
    let (n, line) = (i as i32, road as i32);
    // Lines come and go away from the villages.
    if town < -1.0 && hash2(n / 270, line, 871) < 0.34 {
        return None;
    }
    let side = if hash2(n / 180, line, 872) < 0.5 { 1 } else { -1 };
    let way = f64::from(side);
    let lay = (f64::from(r.lay[i]) * way).max(0.0);
    let Xz { x, z } = beside_road(r, i, way * (f64::from(r.level[i]) + lay + if r.kind[i].divided() { 1.6 } else { -0.5 }));
    if in_the_way(land, x, z, road, i, 2.0) {
        return None;
    }
    let steel = real > 520.0;
    // In a row of houses poles stand in a gap between two plots, clear of doors and balconies.
    let (x, z) = if land.organic && town > -1.0 {
        let along = gap_near(i) / ROAD_STEP;
        let k = along as usize;
        if k < 1 || k + 2 > r.count || !r.open(k as i64 - 1, k as i64 + 1) {
            return None;
        }
        let shift = (along - k as f64) * ROAD_STEP;
        let foot = beside_road(r, k, way * (f64::from(r.level[k]) + lay + if r.kind[k].divided() { 1.6 } else { -0.5 }));
        let (x, z) = (foot.x + f64::from(r.hx[k]) * shift, foot.z + f64::from(r.hz[k]) * shift);
        if in_the_way(land, x, z, road, k, 2.0) {
            return None;
        }
        (x, z)
    } else {
        (x, z)
    };
    Some(Post {
        kind: PostKind::Pole,
        x,
        y: r.y[i],
        z,
        hx: f64::from(r.hx[i]),
        hz: f64::from(r.hz[i]),
        tall: if steel { 7.4 } else { 8.4 },
        steel,
        lit: town > 0.35,
        to_road: -side,
        next: None,
        seed: (hash2(n, line, 873) * 65536.0) as i32,
        road,
        sample: i,
    })
}

const PLAIN: u32 = 0xff_ffff;
const WALLS: [u32; 6] = [0xef_e3c8, 0xe3_a79a, 0x9c_c3d4, 0xa9_c9a0, 0xf0_cf7a, 0xff_ffff];
const PAINTS: [u32; 8] = [0xf2_f2ee, 0xd8_d8d4, 0x9a_2f28, 0x2c_4a78, 0x3c_3f44, 0xb8_b49a, 0x51_684b, 0xc7_a23a];
const PARKED: [ModelName; 5] = [ModelName::ParkedCar, ModelName::ParkedJeep, ModelName::ParkedBike, ModelName::ParkedBike, ModelName::ParkedPickup];

fn pick<T: Copy>(list: &[T], luck: f64) -> T {
    list[((luck * list.len() as f64) as usize).min(list.len() - 1)]
}

/// Models whose foot stands in a square of the world.
struct Shelf {
    x0: f64,
    z0: f64,
    side: f64,
    models: Vec<Placement>,
}

impl Shelf {
    fn inside(&self, x: f64, z: f64) -> bool {
        x >= self.x0 && x < self.x0 + self.side && z >= self.z0 && z < self.z0 + self.side
    }

    fn put(&mut self, model: ModelName, at: Vec3, facing: Xz, tint: u32) {
        if self.inside(at.x, at.z) {
            self.models.push(Placement { model, x: at.x, y: at.y, z: at.z, fx: facing.x, fz: facing.z, tint });
        }
    }
}

/// Finds everything along the roads whose foot stands in a square of the world. `homes` are the buildings in and around it.
pub fn street_on(land: &Land, x0: f64, z0: f64, side: f64, homes: &[Home]) -> Street {
    let book = sites_of(land);
    let mut posts = Vec::new();
    let mut shelf = Shelf { x0, z0, side, models: Vec::new() };
    let reach = 30.0;
    with_pieces(|pieces| {
        land.road_index.within(x0 - reach, z0 - reach, x0 + side + reach, z0 + side + reach, pieces);
        for &piece in &*pieces {
            let (l, i) = (line_of(piece), sample_of(piece));
            let r = &land.roads[l];
            let half = side / 2.0;
            if (r.x[i] - x0 - half).abs() < half + reach && (r.z[i] - z0 - half).abs() < half + reach {
                line_post(land, l, i, &shelf, &mut posts);
                roadside_at(land, l, i, &mut shelf);
            }
        }
    });

    // Shopkeepers and their customers.
    for h in homes.iter().filter(|h| h.shop) {
        let luck = hash2(h.seed, 3, 891);
        if luck > 0.62 {
            continue;
        }
        let u = (hash2(h.seed, 4, 891) - 0.5) * h.wide * 0.7;
        let front = h.deep / 2.0 + 0.75;
        let at = Vec3::new(h.x + h.hx * front + h.hz * u, h.y - 0.12, h.z + h.hz * front - h.hx * u);
        let turn = (hash2(h.seed, 5, 891) - 0.5) * 2.4 + if luck < 0.2 { PI } else { 0.0 };
        let who = if luck < 0.31 { ModelName::PersonA } else { ModelName::PersonB };
        shelf.put(who, at, turned(h.hx, h.hz, turn), pick(&PAINTS, hash2(h.seed, 6, 891)));
    }

    // What stands at the stopping places. Models may lie outside the square that their site is in.
    for site in book.within(x0 - reach, z0 - reach, x0 + side + reach, z0 + side + reach) {
        // Where people really come and go, nothing is a mere model.
        if establishment_at(land, site).is_none() {
            Furnisher { land, site, shelf: &mut shelf }.furnish();
        }
    }
    Street { posts, models: shelf.models, sites: book.within(x0, z0, x0 + side, z0 + side).copied().collect() }
}

/// A direction turned to the left.
fn turned(hx: f64, hz: f64, turn: f64) -> Xz {
    let (s, c) = turn.sin_cos();
    Xz::new(hx * c + hz * s, hz * c - hx * s)
}

/// Poles, piers and lamps at one sample of a road.
fn line_post(land: &Land, l: usize, i: usize, shelf: &Shelf, posts: &mut Vec<Post>) {
    let r = &land.roads[l];
    let book = sites_of(land);
    if i % POLES == 4 {
        let free = |p: &Post| !book.taken(p.x, p.z, -1.5);
        if let Some(pole) = pole_at(land, l, i).filter(|p| shelf.inside(p.x, p.z) && free(p)) {
            posts.push(Post { next: pole_at(land, l, i + POLES).filter(free).map(|p| p.as_next()), ..pole });
        }
    }
    if !shelf.inside(r.x[i], r.z[i]) {
        return;
    }
    let post = |kind: PostKind, i: usize, up: f64, tall: f64| Post {
        kind,
        x: r.x[i],
        y: r.y[i] + up,
        z: r.z[i],
        hx: f64::from(r.hx[i]),
        hz: f64::from(r.hz[i]),
        tall,
        steel: kind == PostKind::Lamp,
        lit: kind == PostKind::Lamp,
        to_road: 1,
        next: None,
        seed: i as i32,
        road: l,
        sample: i,
    };
    if l == 0 && (METRO.from..=METRO.to).contains(&i) && i % PIERS == 0 {
        let k = i + PIERS;
        let next = (k <= METRO.to).then(|| post(PostKind::Metro, k, 0.0, METRO.height).as_next());
        posts.push(Post { next, ..post(PostKind::Metro, i, 0.0, METRO.height) });
    }
    let under_metro = l == 0 && i + 4 >= METRO.from && i <= METRO.to + 4;
    if r.built[i] == Built::Open
        && i >= 12
        && i + 13 <= r.count
        && r.kind[i].divided()
        && i % LAMPS == 0
        && !under_metro
        && (land.settled(r.x[i], r.z[i]) > 0.18 || land.cover_at(r.x[i], r.z[i]) == Cover::Built)
    {
        posts.push(post(PostKind::Lamp, i, 0.2, 9.0));
    }
}

/// Bend markers, cattle, people and parked cars at one sample of a road.
fn roadside_at(land: &Land, l: usize, i: usize, shelf: &mut Shelf) {
    let r = &land.roads[l];
    if r.built[i] != Built::Open || i < 12 || i + 13 > r.count {
        return;
    }
    let kind = r.kind[i];
    let (hx, hz) = (f64::from(r.hx[i]), f64::from(r.hz[i]));
    let (paved, bend, drift) = (f64::from(r.paved[i]), f64::from(r.bend[i]), f64::from(r.drift[i]));
    let y = r.y[i];

    // Boards with words and pictures of bends are in signs.rs.
    if !kind.divided() && kind <= RoadKind::Rough && i % 3 == 0 && bend.abs() > 0.042 && drift < 0.8 {
        let left = bend > 0.0;
        let way = if i % 2 == 1 { 1.0 } else { -1.0 };
        // The outside of a left bend is on the right.
        let inward = if left { 1.0 } else { -1.0 };
        let Xz { x, z } = beside_road(r, i, -inward * (paved + 0.72));
        let facing = Xz::new(-hx * way * 0.72 + hz * inward * 0.69, -hz * way * 0.72 - hx * inward * 0.69);
        if !in_the_way(land, x, z, l, i, 1.5) {
            let model = if left == (way == 1.0) { ModelName::SignChevronLeft } else { ModelName::SignChevronRight };
            shelf.put(model, Vec3::new(x, y, z), facing, PLAIN);
        }
    }
    if kind == RoadKind::Track || drift > 0.4 {
        return;
    }

    let town = land.settled(r.x[i], r.z[i]);
    let real = y * REAL_HEIGHT;
    let (n, line) = (i as i32, l as i32);
    let luck = |salt: i32| hash2(n, line, salt);
    for side in [1, -1] {
        let s = f64::from(side);
        let c = hash2(n, line * 2 + i32::from(side == 1), 881);
        let fall = f64::from(r.fall(side)[i]).abs();
        let mut stand = |model: ModelName, aside: f64, room: f64, up: f64, facing: Xz, tint: u32| {
            let Xz { x, z } = beside_road(r, i, s * aside);
            if !in_the_way(land, x, z, l, i, room) {
                shelf.put(model, Vec3::new(x, y + up, z), facing, tint);
            }
        };
        let about = |turn: f64| Xz::new(turn.sin(), turn.cos());
        if town > -1.0 && real < 3300.0 && c < 0.011 {
            // Cattle rest at the edge of the road. Those that walk on it are not part of the scenery.
            let stray = luck(882);
            let cow = if stray < 0.45 { ModelName::CowLying } else { ModelName::Cow };
            stand(cow, (f64::from(r.level[i]) - 0.7).min(paved + 1.55), 1.6, -0.02, about(stray * 40.0), PLAIN);
        } else if town > 0.1 && c > 0.955 {
            let who = if c > 0.978 { ModelName::PersonA } else { ModelName::PersonB };
            stand(who, paved + 1.05 + luck(883) * 0.8, 1.0, 0.0, about(luck(884) * 40.0), pick(&PAINTS, luck(885)));
        } else if town > 0.12 && kind == RoadKind::Highway && !(3..=5).contains(&(i % POLES)) && c > 0.4 && c < 0.47 && fall < 3.0 {
            let Xz { x, z } = beside_road(r, i, s * (paved + 1.1));
            shelf.put(pick(&PARKED, luck(886)), Vec3::new(x, y, z), Xz::new(hx * s, hz * s), pick(&PAINTS, luck(887)));
        }
    }
}

/// Puts models around a site. `u` runs to its left and `v` out of its front.
struct Furnisher<'a> {
    land: &'a Land,
    site: &'a Site,
    shelf: &'a mut Shelf,
}

impl Furnisher<'_> {
    fn luck(&self, n: i32) -> f64 {
        hash2(self.site.seed, n, 895)
    }

    fn at(&mut self, model: ModelName, u: f64, v: f64, turn: f64, tint: u32, up: f64) {
        let Site { kind, x, y, z, hx, hz, .. } = *self.site;
        let (px, pz) = (x + hz * u + hx * v, z - hx * u + hz * v);
        // The big ones on the plains have no levelled ground.
        let ground = if kind == SiteKind::HighwayDhaba { self.land.smooth_at(px, pz) } else { y };
        self.shelf.put(model, Vec3::new(px, ground + up, pz), turned(hx, hz, turn), tint);
    }

    fn parked(&mut self, n: i32, u: f64, v: f64, big: bool) {
        let turn = if self.luck(n) < 0.5 { FRAC_PI_2 } else { -FRAC_PI_2 } + (self.luck(n + 1) - 0.5) * 0.25;
        let luck = self.luck(n + 2);
        let model = if big {
            pick(&[ModelName::ParkedLorry, ModelName::ParkedLorry, ModelName::ParkedBus], luck)
        } else {
            pick(&[ModelName::ParkedCar, ModelName::ParkedJeep, ModelName::ParkedPickup, ModelName::ParkedBike], luck)
        };
        let paint = pick(&PAINTS, self.luck(n + 3));
        self.at(model, u, v, turn, paint, 0.0);
    }

    fn crowd(&mut self, n: i32, u: f64, v: f64) {
        let who = if self.luck(n) < 0.5 { ModelName::PersonA } else { ModelName::PersonB };
        let (turn, paint) = (self.luck(n + 1) * ROUGHLY_A_TURN, pick(&PAINTS, self.luck(n + 2)));
        self.at(who, u, v, turn, paint, 0.0);
    }

    fn walls(&self, n: i32) -> u32 {
        pick(&WALLS, self.luck(n))
    }

    fn furnish(&mut self) {
        match self.site.kind {
            SiteKind::HighwayDhaba => {
                self.at(ModelName::Dhaba, -4.0, -4.5, 0.0, self.walls(1), 0.12);
                if self.luck(2) < 0.75 {
                    self.at(ModelName::Dhaba, 6.6, -5.0, 0.0, self.walls(3), 0.12);
                }
                for k in 0..4 {
                    if self.luck(10 + k) < 0.72 {
                        self.parked(20 + k * 5, -13.5 + f64::from(k) * 9.2, 8.4, k < 2 || self.luck(14 + k) < 0.4);
                    }
                }
                for k in 0..4 {
                    self.crowd(50 + k * 4, -8.0 + self.luck(70 + k) * 17.0, 1.4 + self.luck(80 + k) * 3.0);
                }
            }
            SiteKind::Dhaba => {
                self.at(ModelName::Dhaba, 0.0, -2.3, 0.0, self.walls(1), 0.1);
                if self.luck(2) < 0.7 {
                    self.parked(20, -10.5, 1.5, self.luck(3) < 0.35);
                }
                if self.luck(4) < 0.6 {
                    self.parked(30, 10.5, 2.0, false);
                }
                self.crowd(40, 3.0, 3.6);
                self.crowd(44, -2.0, 4.4);
            }
            SiteKind::Stall => {
                self.at(ModelName::Tea, self.luck(1) * 4.0 - 2.0, -1.0, 0.0, PLAIN, 0.0);
                if self.luck(2) < 0.65 {
                    self.parked(20, if self.luck(3) < 0.5 { 7.4 } else { -7.4 }, 0.3, false);
                }
                self.crowd(30, 2.6, 1.3);
                if self.luck(5) < 0.55 {
                    self.at(ModelName::PersonSit, -2.4, 1.2, 0.4, pick(&PAINTS, self.luck(6)), 0.0);
                }
                if self.luck(7) < 0.35 {
                    self.at(ModelName::Wood, 5.4, -1.6, 0.0, PLAIN, 0.0);
                }
            }
            SiteKind::Shrine => {
                self.at(ModelName::Temple, 0.0, -1.2, 0.0, PLAIN, 0.35);
                self.crowd(30, 1.8, 3.3);
            }
            SiteKind::Shelter => {
                self.at(ModelName::Shelter, 0.0, -0.4, 0.0, self.walls(1), 0.05);
                if self.luck(2) < 0.7 {
                    self.at(ModelName::PersonSit, 0.5, -0.45, 0.0, pick(&PAINTS, self.luck(3)), 0.08);
                }
                if self.luck(4) < 0.6 {
                    self.crowd(30, -2.6, 1.0);
                }
            }
            SiteKind::View => {
                if self.luck(1) < 0.7 {
                    self.parked(20, self.luck(2) * 8.0 - 4.0, 0.4, false);
                }
                if self.luck(3) < 0.35 {
                    self.parked(30, 9.0, 0.3, false);
                }
                if self.luck(4) < 0.6 {
                    self.crowd(40, -5.0, 0.6);
                }
            }
            SiteKind::Yard => {
                for k in 0..3 {
                    let heap = if self.luck(10 + k) < 0.55 { ModelName::Wood } else { ModelName::Hay };
                    self.at(heap, -5.0 + f64::from(k) * 4.4, -1.3 + self.luck(20 + k), self.luck(30 + k) * 0.5, PLAIN, 0.0);
                }
                if self.luck(4) < 0.45 {
                    self.parked(40, 8.2, 0.6, true);
                }
            }
            SiteKind::Chorten => {
                for u in [-6.0, 6.0] {
                    self.at(ModelName::Flags, u, -0.4, 0.0, PLAIN, 3.1);
                }
                if self.luck(5) < 0.4 {
                    self.parked(20, -10.0, 1.4, false);
                }
            }
            SiteKind::Pagoda => {
                self.crowd(30, 3.0, 9.0);
                self.crowd(34, -2.0, 8.4);
            }
            _ => {}
        }
    }
}

/// Boxes that stand in for posts, sites and models in physics. They are added to `out`.
pub fn street_solids(street: &Street, name: &str, out: &mut Vec<BoxProp>) {
    let mut add = |id: String, position: Vec3, facing: Xz, half: Vec3| {
        out.push(BoxProp { id: format!("{name},{id}"), surface: Surface::Rock, half, pitch: 0.0, facing: Some(facing), position });
    };
    for (n, p) in street.posts.iter().enumerate() {
        let wide = if p.kind == PostKind::Metro { 1.0 } else { 0.13 };
        add(format!("p{n}"), Vec3::new(p.x, p.y + 2.0, p.z), Xz::new(p.hx, p.hz), Vec3::new(wide, 3.0, wide));
    }
    for (n, m) in street.models.iter().enumerate() {
        for (k, &[cx, cy, cz, sx, sy, sz]) in m.model.solids().iter().enumerate() {
            add(format!("m{n}.{k}"), Vec3::new(m.x + m.fz * cx + m.fx * cz, m.y + cy, m.z - m.fx * cx + m.fz * cz), Xz::new(m.fx, m.fz), Vec3::new(sx, sy, sz));
        }
    }
    for (n, s) in street.sites.iter().enumerate() {
        for (k, &[cx, cy, cz, sx, sy, sz]) in site_solids(s.kind).iter().enumerate() {
            add(format!("s{n}.{k}"), Vec3::new(s.x + s.hz * cx + s.hx * cz, s.y + cy, s.z - s.hx * cx + s.hz * cz), Xz::new(s.hx, s.hz), Vec3::new(sx, sy, sz));
        }
    }
}

/// Solid parts of the sites that are drawn here rather than made of models: middle, then half size.
const fn site_solids(kind: SiteKind) -> &'static [[f64; 6]] {
    match kind {
        SiteKind::Gate => &[[-9.4, 9.0, 0.0, 4.4, 10.0, 5.2], [9.4, 9.0, 0.0, 4.4, 10.0, 5.2]],
        SiteKind::Tank => &[[0.0, 5.0, 0.0, 2.6, 6.0, 2.6]],
        SiteKind::Mast => &[[0.0, 4.0, 0.0, 1.0, 5.0, 1.0]],
        SiteKind::Kiln => &[[0.0, 4.0, 0.0, 2.0, 6.0, 2.0], [0.0, 0.6, 0.0, 7.5, 1.8, 17.0]],
        SiteKind::Fuel => &[
            [-5.4, 1.4, 0.4, 0.4, 2.4, 0.4],
            [5.4, 1.4, 0.4, 0.4, 2.4, 0.4],
            [-3.0, 0.6, 0.4, 0.5, 1.2, 1.4],
            [3.0, 0.6, 0.4, 0.5, 1.2, 1.4],
            [0.0, 1.4, -8.5, 5.0, 2.4, 2.2],
        ],
        SiteKind::Gurdwara => &[[0.0, 3.0, 0.0, 11.0, 5.0, 11.0]],
        SiteKind::Monastery => &[[0.0, 3.0, -1.0, 11.0, 8.0, 7.0]],
        SiteKind::Pagoda => &[[0.0, 2.0, 0.0, 5.0, 4.0, 5.0]],
        SiteKind::Chorten => &[[0.0, 1.0, -1.4, 1.5, 2.0, 1.5]],
        SiteKind::Toll => &[[0.0, 1.5, 0.0, 1.1, 2.5, 3.0], [16.6, 1.5, 0.0, 0.7, 2.5, 2.4], [-16.6, 1.5, 0.0, 0.7, 2.5, 2.4]],
        _ => &[],
    }
}
