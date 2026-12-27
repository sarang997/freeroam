//! The world already places static vehicle boxes by shops and in lay-bys.
//! Draw the same placements, without adding drivers, lights or engine voices.
use super::super::{Car, Ride, Watch, WHEELS};
use glam::{DVec3, Quat, Vec3};
use std::collections::BTreeSet;
use world::{Land, ModelName, Placement, SiteKind};

#[derive(Default)]
pub(crate) struct Parking {
    cars: Vec<Ride>,
    nearby: Vec<usize>,
}

fn parked(land: &Land, p: Placement) -> Option<Ride> {
    let class = match p.model {
        ModelName::ParkedBus => 0,
        ModelName::ParkedLorry => 1,
        ModelName::ParkedJeep => 2,
        ModelName::ParkedCar => 3,
        ModelName::ParkedPickup => 4,
        // Our motorcycle mesh includes its rider.
        _ => return None,
    };
    let [_, _, _, x, y, z] = p.model.solids()[0];
    let yaw = Quat::from_rotation_y(p.fx.atan2(p.fz) as f32);
    let w = &WHEELS[class];
    // Fit the car to the grade rather than leaving the axles in the air.
    let heights: [f32; 4] = std::array::from_fn(|i| {
        let [x, z] = w.places[i];
        let delta = yaw * Vec3::new(x, 0., z);
        (land.height_at(p.x + delta.x as f64, p.z + delta.z as f64, &[]) - p.y) as f32
    });
    let [a, b, c, d] = heights;
    let centre = (a + b + c + d) * 0.25;
    let bank = ((a - b + c - d) * 0.25 / w.places[0][0]).atan();
    let grade = ((a + b - c - d) * 0.25 / w.places[0][1]).atan();
    if bank.abs() > 0.18
        || grade.abs() > 0.25
        || centre.abs() > 0.65
        || (a - b - c + d).abs() > 0.40
    {
        return None;
    }
    let turn = yaw * Quat::from_rotation_x(-grade) * Quat::from_rotation_z(bank);
    let key = ((p.x * 10.).round() as i32 as u32).wrapping_mul(104729)
        ^ (p.z * 10.).round() as i32 as u32;
    let mut ride = Ride::new(key as usize, 0, class);
    let car = Car {
        here: true,
        name: class,
        at: DVec3::new(p.x, p.y + centre as f64, p.z),
        turn,
        size: [2. * x as f32, 2. * y as f32, 2. * z as f32],
        wheelbase: w.places[0][1] * 2.,
        jumps: 1,
        ..Default::default()
    };
    ride.follow(&car, 0., 0.);
    ride.braking = false;
    Some(ride)
}

impl Parking {
    pub fn new(land: &Land) -> Self {
        // Gather each occupied cell once at load. No tile queries on the drive.
        let mut cells = BTreeSet::new();
        const SIDE: f64 = 256.;
        let cell = |p: f64| (p / SIDE).floor() as i32;
        for site in &world::sites_of(land).all {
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
        let mut cars = vec![];
        for (x, z) in cells {
            let street = world::street_on(land, x as f64 * SIDE, z as f64 * SIDE, SIDE, &[]);
            cars.extend(street.models.into_iter().filter_map(|p| parked(land, p)));
        }
        Self {
            cars,
            nearby: vec![],
        }
    }

    pub fn follow(&mut self, watch: &Watch, cut: bool) {
        self.nearby.clear();
        for (i, r) in self.cars.iter_mut().enumerate() {
            let d = r.car.at.distance_squared(watch.eye);
            if d > 265. * 265. {
                continue;
            }
            let far = d.sqrt() as f32;
            r.there = ((265. - far) / 42.).clamp(0., 1.);
            let clear = !watch.own.is_some_and(|own| r.hides(watch.eye, own));
            r.clear = if cut {
                f32::from(clear)
            } else {
                (r.clear + if clear { watch.dt * 5. } else { -watch.dt * 7. }).clamp(0., 1.)
            };
            r.simple = ((far - 40.) / 12.).clamp(0., 1.);
            self.nearby.push(i);
        }
    }
    pub fn visible(&self) -> impl Iterator<Item = &Ride> {
        self.nearby.iter().map(|i| &self.cars[*i])
    }
}

#[test]
fn parking_spaces_are_unique_and_grounded() {
    let land = Land::load(include_bytes!("../../../../../assets/himachal.world"))
        .unwrap()
        .enliven();
    let parking = Parking::new(&land);
    eprintln!("{} parked vehicles", parking.cars.len());
    assert!(!parking.cars.is_empty());
    let mut places = BTreeSet::new();
    for ride in parking.cars {
        let car = ride.car;
        assert!(places.insert((car.at.x.to_bits(), car.at.z.to_bits())));
        assert!(car.turn.is_normalized());
        assert!(!ride.braking);
        for &[x, z] in WHEELS[car.name].places.iter().take(4) {
            let at = car.at + (car.turn * Vec3::new(x, 0., z)).as_dvec3();
            assert!(
                (at.y - land.height_at(at.x, at.z, &[])).abs() < 0.17,
                "{at:?}"
            );
        }
    }
}
