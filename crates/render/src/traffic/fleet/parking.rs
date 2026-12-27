//! The world already places static vehicle boxes by shops and in lay-bys.
//! Draw the same placements, without adding drivers, lights or engine voices.
#[cfg(test)]
use super::super::WHEELS;
use super::super::{Car, Ride, Watch};
#[cfg(test)]
use glam::Vec3;
use glam::{DVec3, Quat};
#[cfg(test)]
use std::collections::BTreeSet;
use world::{Land, ParkedVehicle};

#[derive(Default)]
pub(crate) struct Parking {
    cars: Vec<Ride>,
    nearby: Vec<usize>,
}

fn parked(car: &ParkedVehicle) -> Ride {
    let ParkedVehicle {
        placement: p,
        class,
        grade,
        bank,
        axle,
    } = *car;
    let [_, _, _, x, y, z] = p.model.solids()[0];
    let yaw = Quat::from_rotation_y(p.fx.atan2(p.fz) as f32);
    let turn = yaw * Quat::from_rotation_x(-grade) * Quat::from_rotation_z(bank);
    let key = ((p.x * 10.).round() as i32 as u32).wrapping_mul(104729)
        ^ (p.z * 10.).round() as i32 as u32;
    let mut ride = Ride::new(key as usize, 0, class);
    let car = Car {
        here: true,
        name: class,
        at: DVec3::new(p.x, p.y, p.z),
        turn,
        size: [2. * x as f32, 2. * y as f32, 2. * z as f32],
        wheelbase: axle * 2.,
        jumps: 1,
        ..Default::default()
    };
    ride.follow(&car, 0., 0.);
    ride.braking = false;
    ride
}

impl Parking {
    pub fn new(land: &Land) -> Self {
        let cars = world::parked_tiles(land)
            .values()
            .flatten()
            .map(parked)
            .collect();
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
