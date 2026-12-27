//! Survey once, then feed the exact same stationary vehicles to streaming
//! physics tiles and to the native fleet. No independent culling by slope.
use super::{sites_of, street_on, Land, SiteKind, TILE};
use crate::{BoxProp, ModelName, Placement, Surface, Vec3, Xz};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug)]
pub struct ParkedVehicle {
    pub placement: Placement,
    pub class: usize,
    pub bank: f32,
    pub grade: f32,
    pub axle: f32,
}

pub type ParkedTiles = BTreeMap<(i32, i32), Vec<ParkedVehicle>>;

impl ParkedVehicle {
    fn fit(land: &Land, mut p: Placement) -> Option<Self> {
        let (class, front, rear, axle) = match p.model {
            ModelName::ParkedBus => (0, 1., 1., 2.5),
            ModelName::ParkedLorry => (1, 0.95, 1., 2.1),
            ModelName::ParkedJeep => (2, 0.76, 0.76, 1.325),
            ModelName::ParkedCar => (3, 0.70, 0.70, 1.2),
            ModelName::ParkedPickup => (4, 0.73, 0.73, 1.475),
            _ => return None,
        };
        let h =
            |x, z| land.height_at(p.x + p.fz * x + p.fx * z, p.z - p.fx * x + p.fz * z, &[]) - p.y;
        let [a, b, c, d] = [
            h(front, axle),
            h(-front, axle),
            h(rear, -axle),
            h(-rear, -axle),
        ];
        let centre = (a + b + c + d) * 0.25;
        let bank = ((a - b + c - d) * 0.25 / front).atan();
        let grade = ((a + b - c - d) * 0.25 / axle).atan();
        if bank.abs() > 0.18
            || grade.abs() > 0.25
            || centre.abs() > 0.65
            || (a - b - c + d).abs() > 0.4
        {
            return None;
        }
        p.y += centre;
        Some(Self {
            placement: p,
            class,
            bank: bank as f32,
            grade: grade as f32,
            axle: axle as f32,
        })
    }
    pub(super) fn solid(&self, id: String) -> BoxProp {
        let p = self.placement;
        let [_, y, _, w, h, l] = p.model.solids()[0];
        BoxProp {
            id,
            position: Vec3::new(p.x, p.y + y, p.z),
            half: Vec3::new(w, h, l),
            pitch: -f64::from(self.grade),
            facing: Some(Xz::new(p.fx, p.fz)),
            surface: Surface::Rock,
        }
    }
}

pub fn parked_tiles(land: &Land) -> &ParkedTiles {
    land.parked.get_or_init(|| {
        const SIDE: f64 = 256.;
        let cell = |p: f64| (p / SIDE).floor() as i32;
        let mut cells = BTreeSet::new();
        for site in &sites_of(land).all {
            if !matches!(
                site.kind,
                SiteKind::Dhaba
                    | SiteKind::HighwayDhaba
                    | SiteKind::View
                    | SiteKind::Stall
                    | SiteKind::Yard
                    | SiteKind::Chorten
            ) {
                continue;
            }
            for x in cell(site.x - 24.)..=cell(site.x + 24.) {
                for z in cell(site.z - 24.)..=cell(site.z + 24.) {
                    cells.insert((x, z));
                }
            }
        }
        let mut tiles = ParkedTiles::new();
        for (x, z) in cells {
            for p in street_on(land, x as f64 * SIDE, z as f64 * SIDE, SIDE, &[]).models {
                if let Some(car) = ParkedVehicle::fit(land, p) {
                    let tile = ((p.x / TILE).floor() as i32, (p.z / TILE).floor() as i32);
                    tiles.entry(tile).or_default().push(car);
                }
            }
        }
        tiles
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{establishments_of, make_ground_tile};
    #[test]
    fn native_shoulders_only_block_for_drawn_objects() {
        let land = Land::load(include_bytes!("../../../../assets/himachal.world"))
            .unwrap()
            .enliven();
        let tile = |x: f64| (x / TILE).floor() as i32;
        let mut cells = BTreeSet::new();
        for e in establishments_of(&land) {
            for x in tile(e.x - 60.)..=tile(e.x + 60.) {
                for z in tile(e.z - 60.)..=tile(e.z + 60.) {
                    cells.insert((x, z));
                }
            }
        }
        let parking = parked_tiles(&land);
        assert!(!parking.is_empty());
        cells.extend(parking.keys().take(8));
        for (x, z) in cells {
            let t = make_ground_tile(&land, x, z, &[]).things;
            assert!(t
                .street
                .models
                .iter()
                .all(|m| m.model == ModelName::Shelter));
            assert!(t
                .boxes
                .iter()
                .all(|b| !b.id.contains(",b") && !b.id.contains(",s")));
            assert_eq!(
                t.boxes.iter().filter(|b| b.id.contains(",car")).count(),
                parking.get(&(x, z)).map_or(0, Vec::len)
            );
        }
    }
}
