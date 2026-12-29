//! Whatever stands on a tile of the world.
use super::building::Building;
use super::establishments::establishments_of;
use super::homes::{homes_on, plot_at, row_home, Home, STOREY};
use super::land::{with_pieces, Land, OpenTunnel, Survey};
use super::pack::{Built, RoadKind, ROAD_STEP};
use super::plants::plants_on;
use super::roads::{line_of, or_one, sample_of, Beside};
use super::signs::{sign_book, sign_solids};
use super::street::{street_on, street_solids, Street};
use crate::noise::hash2;
use crate::surfaces::Surface;
use crate::types::{BoxProp, Vec3, Xz};

/// Metres along one side of a tile. Ground and everything standing on it is made tile by tile.
pub const TILE: f64 = 64.0;

/// Things that are built rather than grown. Each is drawn as one shape, and most can be driven into.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ItemKind {
    Deck,
    DeckRail,
    Pier,
    Lining,
    Portal,
    Barrier,
    Parapet,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Item {
    pub kind: ItemKind,
    /// Middle of its foot, in world coordinates.
    pub x: f64,
    pub y: f64,
    pub z: f64,
    /// Unit direction that its +Z points along.
    pub hx: f64,
    pub hz: f64,
    /// Rise per metre along that direction.
    pub climb: f64,
    /// Full size across, upward and along.
    pub wide: f64,
    pub tall: f64,
    pub long: f64,
    /// 0 to 1, different for each.
    pub tint: f64,
    /// The piece of road that it belongs to: which road, and the sample that the piece starts from.
    pub road: usize,
    pub sample: usize,
}

/// Whatever stands on one tile, in world coordinates.
#[derive(Clone, Debug, Default)]
pub struct TileThings {
    /// Trees, bushes and boulders, `PLANT_STRIDE` numbers each.
    pub plants: Vec<f32>,
    pub homes: Vec<Home>,
    pub items: Vec<Item>,
    pub street: Street,
    /// Fixed boxes that stand in for the items and buildings in physics.
    pub boxes: Vec<BoxProp>,
}

pub const DECK_DEPTH: f64 = 0.75;
/// Metres that the ends of a bridge reach onto the banks.
pub const LANDING: f64 = 1.6;
/// Room inside a tunnel, from the road to the roof.
pub const TUNNEL_HEIGHT: f64 = 6.2;

/// A solid box of an item: its middle as across, up and along from the foot, then half its size.
type Solid = ([f64; 3], [f64; 3], Surface);

fn solids_of(item: &Item) -> ([Solid; 3], usize) {
    let (w, h, l) = (item.wide / 2.0, item.tall / 2.0, item.long / 2.0);
    let one = |up: f64, surface: Surface| ([([0.0, up, 0.0], [w, h, l], surface); 3], 1);
    match item.kind {
        ItemKind::Deck => one(-h, Surface::Tarmac),
        ItemKind::Lining => {
            let wall = |side: f64| ([side * (w + 0.25), h, 0.0], [0.25, h, l], Surface::Rock);
            ([wall(1.0), wall(-1.0), ([0.0, item.tall + 0.25, 0.0], [w, 0.25, l], Surface::Rock)], 3)
        }
        ItemKind::Portal => (one(0.0, Surface::Rock).0, 0),
        _ => one(h, Surface::Rock),
    }
}

fn add_boxes(item: &Item, name: &str, out: &mut Vec<BoxProp>) {
    let slant = (1.0 + item.climb * item.climb).sqrt();
    let (solids, count) = solids_of(item);
    out.extend(solids[..count].iter().enumerate().map(|(i, &([across, up, along], [x, y, z], surface))| BoxProp {
        id: format!("{name}.{i}"),
        surface,
        half: Vec3::new(x, y, z),
        pitch: -item.climb.atan(),
        facing: Some(Xz::new(item.hx, item.hz)),
        position: Vec3::new(item.x + item.hz * across + (item.hx * along) / slant, item.y + up + along * item.climb, item.z - item.hx * across + (item.hz * along) / slant),
    }));
}

/// Whether a place lies on a road other than the piece it belongs to, or right beside it.
pub fn in_the_way(land: &Land, x: f64, z: f64, line: usize, sample: usize, room: f64) -> bool {
    with_pieces(|pieces| {
        land.road_index.within(x - 24.0, z - 24.0, x + 24.0, z + 24.0, pieces);
        pieces.iter().any(|&piece| {
            let (l, i) = (line_of(piece), sample_of(piece));
            if l == line && i.abs_diff(sample) < 12 {
                return false;
            }
            let r = &land.roads[l];
            let reach = f64::from(r.paved[i]) + room;
            Beside::of(&r.x, &r.z, i, x, z).squared() < reach * reach && (r.y[i] - land.roads[line].y[sample]).abs() < 4.0
        })
    })
}

/// Bridges, tunnels and whatever keeps traffic from falling off the hill, along the pieces of road on one tile.
pub fn roadworks(land: &Land, tx: i32, tz: i32, out: &mut Vec<Item>) {
    let (x0, z0) = (f64::from(tx) * TILE, f64::from(tz) * TILE);
    with_pieces(|pieces| {
        land.road_index.within(x0 + 0.01, z0 + 0.01, x0 + TILE - 0.01, z0 + TILE - 0.01, pieces);
        for &piece in &*pieces {
            work_on(land, line_of(piece), sample_of(piece), out);
        }
    });
}

/// The items along one piece of road.
fn work_on(land: &Land, l: usize, i: usize, out: &mut Vec<Item>) {
    let r = &land.roads[l];
    let (ax, az, bx, bz) = (r.x[i], r.z[i], r.x[i + 1], r.z[i + 1]);
    let (dx, dz) = (bx - ax, bz - az);
    let run = or_one((dx * dx + dz * dz).sqrt());
    let (hx, hz) = (dx / run, dz / run);
    let climb = (r.y[i + 1] - r.y[i]) / run;
    let (mx, my, mz) = ((ax + bx) / 2.0, (r.y[i] + r.y[i + 1]) / 2.0, (az + bz) / 2.0);
    let kind = r.kind[i];
    let paved = (f64::from(r.paved[i]) + f64::from(r.paved[i + 1])) / 2.0;
    let tint = hash2(i as i32, l as i32, 501);
    let item = |kind: ItemKind, aside: f64, up: f64, wide: f64, tall: f64, long: f64| Item {
        kind,
        x: mx + hz * aside,
        y: my + up,
        z: mz - hx * aside,
        hx,
        hz,
        climb,
        wide,
        tall,
        long,
        tint,
        road: l,
        sample: i,
    };
    // Bends open gaps between straight pieces on the outside, so each reaches a little into the next.
    let lap = f64::from(r.bend[i]).abs() * paved * ROAD_STEP + 0.06;
    let both = |what: Built| r.built[i] == what && r.built[i + 1] == what;
    if both(Built::Bridge) {
        // The ends rest on the banks, so that no gap opens where the ground falls away.
        let landing = |k: Option<usize>| if k.and_then(|k| r.built.get(k)) == Some(&Built::Bridge) { 0.0 } else { LANDING };
        let (back, on) = (landing(i.checked_sub(1)), landing(Some(i + 2)));
        let shift = (on - back) / 2.0;
        let deck = item(ItemKind::Deck, 0.0, 0.0, paved * 2.0 + 1.3, DECK_DEPTH, run + lap + back + on);
        out.push(Item { x: mx + hx * shift, y: my + climb * shift, z: mz + hz * shift, ..deck });
        for side in [1.0, -1.0] {
            if !in_the_way(land, mx + hz * side * (paved + 0.5), mz - hx * side * (paved + 0.5), l, i, 2.4) {
                out.push(item(ItemKind::DeckRail, side * (paved + 0.5), 0.0, 0.22, 1.05, run + lap * 0.5));
            }
        }
        if i % 5 == 0 {
            let below = land.smooth_at(mx, mz);
            if my - below > 5.0 {
                out.push(item(ItemKind::Pier, 0.0, below - my - 2.0, (paved * 1.1).min(9.0), my - below + 2.0 - DECK_DEPTH, 1.5));
            }
        }
        return;
    }
    if r.built[i] == Built::Tunnel || r.built[i + 1] == Built::Tunnel {
        out.push(item(ItemKind::Lining, 0.0, 0.0, (paved + 0.75) * 2.0, TUNNEL_HEIGHT, run + lap));
        if r.built[i] != r.built[i + 1] {
            // Portals look outward.
            let way = if r.built[i] == Built::Tunnel { 1.0 } else { -1.0 };
            let portal = item(ItemKind::Portal, 0.0, 0.0, (paved + 0.75) * 2.0, TUNNEL_HEIGHT, 1.0);
            out.push(Item { x: mx + hx * way * 2.0, y: my + climb * way * 2.0, z: mz + hz * way * 2.0, hx: hx * way, hz: hz * way, climb: 0.0, ..portal });
        }
        return;
    }
    if kind >= RoadKind::Rough || !both(Built::Open) {
        return;
    }
    let number = i as i32;
    for side in [1, -1] {
        let way = f64::from(side);
        let fall = r.fall(side)[i];
        let lay = (((f64::from(r.lay[i]) + f64::from(r.lay[i + 1])) / 2.0) * way).max(0.0);
        // Walls of snow do the same job, and lay-bys are kept open except at the edge of a drop.
        if f64::from(fall) < 2.6 || f64::from(r.drift[i]) > 0.6 || (lay > 0.0 && fall < 4.0) {
            continue;
        }
        if land.stations.iter().any(|s| s.road==l && s.way==side && (s.s-i as f64*ROAD_STEP).abs()<39.) || establishments_of(land).iter().any(|e| e.opens_onto(l, i, side)) {
            continue;
        }
        let hill = kind == RoadKind::Hill;
        let aside = way * (paved + lay + if hill { 1.15 } else { 0.95 });
        // Nothing may stand across the mouth of another road.
        if in_the_way(land, mx + hz * aside, mz - hx * aside, l, i, 2.4) {
            continue;
        }
        // Houses at the edge of the road need no barrier in front of their doors.
        if row_home(land, l, plot_at(i), side).is_some() || row_home(land, l, plot_at(i + 1), side).is_some() {
            continue;
        }
        let row = l as i32 * 2 + side;
        // Hill roads have parapets on the worst stretches, with gaps to push rubble through.
        if hill {
            if hash2(number / 9, row, 502) >= 0.22 || fall >= 9.0 {
                out.push(item(ItemKind::Parapet, aside, -0.15, 0.42, 0.78, run * 0.74));
            }
        } else if hash2(number / 16, row, 503) >= 0.12 || fall >= 6.0 {
            out.push(item(ItemKind::Barrier, aside, 0.0, 0.3, 0.8, run + 0.05));
        }
    }
}

/// The walls of a building, down to the ground that they stand on.
fn walls_of(h: &Home, id: String) -> BoxProp {
    let top = f64::from(h.floors) * STOREY + 0.6;
    BoxProp {
        id,
        surface: Surface::Rock,
        pitch: 0.0,
        half: Vec3::new(h.wide / 2.0, (top + h.foot) / 2.0, h.deep / 2.0),
        facing: Some(Xz::new(h.hx, h.hz)),
        position: Vec3::new(h.x, h.y + (top - h.foot) / 2.0, h.z),
    }
}

/// The same for a building with a plan of its own: one box for each block that stands on the ground, and one for its terrace.
fn blocks_of(b: &Building, id: &str, out: &mut Vec<BoxProp>) {
    let h = &b.home;
    let mut put = |x: [f64; 2], z: [f64; 2], y: [f64; 2]| {
        let (px, pz) = b.world((x[0] + x[1]) / 2.0, (z[0] + z[1]) / 2.0);
        out.push(BoxProp {
            id: format!("{id}.{}", out.len()),
            surface: Surface::Rock,
            pitch: 0.0,
            half: Vec3::new((x[1] - x[0]) / 2.0, (y[1] - y[0]) / 2.0, (z[1] - z[0]) / 2.0),
            facing: Some(Xz::new(h.hx, h.hz)),
            position: Vec3::new(px, h.y + (y[0] + y[1]) / 2.0, pz),
        });
    };
    for m in b.masses.iter().filter(|m| m.from == 0) {
        put([m.x0, m.x1], [m.z0, m.z1], [-h.foot, m.top() + 0.6]);
    }
    if let Some(t) = b.terrace {
        let front = h.deep / 2.0;
        put([t.x0, t.x1], [front, front + t.deep], [-t.tall - 0.4, -0.06]);
    }
}

/// Metres that a building may reach from its middle.
const REACH: f64 = 16.0;

/// Everything on the tile whose corner is at (tx, tz) tiles. `ground` is its survey at one metre.
pub fn things_on(land: &Land, tx: i32, tz: i32, ground: &Survey, open: &[OpenTunnel]) -> TileThings {
    let (x0, z0) = (f64::from(tx) * TILE, f64::from(tz) * TILE);
    let mut items = Vec::new();
    roadworks(land, tx, tz, &mut items);
    // Trees keep clear of the houses next door too.
    let mut around = Vec::new();
    homes_on(land, x0 - REACH, z0 - REACH, TILE + REACH * 2.0, &mut around);
    let homes: Vec<Home> = around.iter().filter(|h| h.x >= x0 && h.x < x0 + TILE && h.z >= z0 && h.z < z0 + TILE).copied().collect();
    let mut plants = Vec::new();
    plants_on(land, ground, x0, z0, TILE, &around, &mut plants);
    let name = format!("{tx},{tz}");
    let mut boxes = Vec::new();
    for (n, item) in items.iter().filter(|i| i.kind != ItemKind::Lining || !open.is_empty()).enumerate() {
        add_boxes(item, &format!("{name},{n}"), &mut boxes);
    }
    for (n, h) in homes.iter().enumerate() {
        if land.organic {
            blocks_of(&Building::new(land, h), &format!("{name},h{n}"), &mut boxes);
        } else {
            boxes.push(walls_of(h, format!("{name},h{n}")));
        }
    }
    // Customers may stand across the edge from their shop.
    let mut street = street_on(land, x0, z0, TILE, &around);
    if land.organic {
        // The native town draws poles and shelters, but not the legacy
        // people, cattle, signs and site shells. Live agents own their bodies.
        street.models.retain(|m| m.model == crate::ModelName::Shelter);
        street.sites.clear();
        if let Some(cars) = super::parked_tiles(land).get(&(tx, tz)) {
            boxes.extend(cars.iter().enumerate().map(|(i, car)| car.solid(format!("{name},car{i}"))));
        }
    }
    street_solids(&street, &name, &mut boxes);
    for (id,a) in land.stations.iter().enumerate() {
        if a.x>=x0 && a.x<x0+TILE && a.z>=z0 && a.z<z0+TILE {a.solids(id,&mut boxes);}
    }
    for e in establishments_of(land).iter().filter(|e| e.x >= x0 && e.x < x0 + TILE && e.z >= z0 && e.z < z0 + TILE) {
        e.solids(&name, &mut boxes);
    }
    if !land.organic {
        sign_solids(&sign_book(land).within(x0, z0, x0 + TILE, z0 + TILE), &name, &mut boxes);
    }
    TileThings { plants, homes, items, street, boxes }
}
