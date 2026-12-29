//! The planner supplies a moving target. Inside the collision window only
//! forces at the tyres drive the Rapier chassis, including on the tick it is hit.
use super::{RoadUser, SimWorld, STEP_SECONDS};
use crate::ground::{group, groups};
use crate::physics::{to_point, to_vector};
use glam::{Quat, Vec3};
use world::{Quat as Rotation, Vec3 as Place};

const DT: f32 = STEP_SECONDS as f32;
const DOWN: Place = Place::new(0., -1., 0.);
const G: f32 = 9.81;

fn point(p: Place) -> Vec3 {
    Vec3::new(p.x as f32, p.y as f32, p.z as f32)
}
fn place(p: Vec3) -> Place {
    Place::new(p.x.into(), p.y.into(), p.z.into())
}
fn turn(q: Rotation) -> Quat {
    Quat::from_xyzw(q.x as f32, q.y as f32, q.z as f32, q.w as f32)
}

#[derive(Default)]
pub struct Chassis {
    pub active: bool,
    pub travel: [f32; 6],
    pub steer: f32,
    pub damage: crate::Damage,
    generation: u32,
    target: Vec3,
    facing: Quat,
}

impl Chassis {
    pub(super) fn begin(&mut self, generation: u32) {
        if generation != self.generation {
            *self = Self {
                generation,
                ..Default::default()
            };
        }
    }
    pub(super) fn shift(&mut self, dx: f64, dz: f64) {
        self.target += Vec3::new(dx as f32, 0., dz as f32);
    }
}

struct Guide {
    position: Vec3,
    up: Vec3,
    speed: Vec3,
    yaw: f32,
    spin: f32,
}

pub(super) fn drive(
    v: &mut RoadUser,
    sim: &mut SimWorld,
    before: Place,
    turned: Rotation,
    grip: f64,
) {
    let target = point(v.position);
    let facing = turn(v.rotation);
    let body = v.body;
    let fresh = !v.ride.active
        || !sim.physics.is_enabled(body)
        || target.distance_squared(v.ride.target) > 4.;
    if fresh {
        // Inherit the speed at the boundary exactly once. A newly placed
        // vehicle has no previous velocity, so start along its lane.
        v.carry(&mut sim.physics, before, turned, true);
        if target.distance_squared(point(before)) > 9. {
            sim.physics
                .set_linvel(body, place(facing * Vec3::Z * v.speed() as f32));
        }
        sim.physics.body_mut(body).set_gravity_scale(1., true);
        sim.physics
            .collider_mut(v.collider)
            .set_collision_groups(groups(
                group::TRAFFIC | group::DRIVEN,
                group::TRUCK | group::BARREL | group::WRECK | group::DRIVEN,
            ));
        v.ride.target = target;
        v.ride.facing = facing;
        v.ride.active = true;
    }
    let orientation = turn(sim.physics.rotation(body));
    let yaw = |q: Quat| {
        let f = q * Vec3::Z;
        f.x.atan2(f.z)
    };
    let guide = Guide {
        position: v.ride.target,
        up: v.ride.facing * Vec3::Y,
        speed: if fresh {
            point(sim.physics.linvel(body))
        } else {
            (target - v.ride.target) / DT
        },
        yaw: yaw(orientation.conjugate() * v.ride.facing),
        spin: (yaw(v.ride.facing.conjugate() * facing) / DT).clamp(-1.4, 1.4),
    };
    v.ride.target = target;
    v.ride.facing = facing;
    tyres(v, sim, Some(guide), grip as f32);
}

pub(super) fn coast(v: &mut RoadUser, sim: &mut SimWorld, grip: f64) {
    v.ride.active = true;
    if !sim.physics.body(v.body).is_sleeping() {
        tyres(v, sim, None, grip as f32);
    }
}

/// Four sprung corners, with twin rear wheels sharing their hub on lorries.
/// Work in acceleration units until applying the impulses at the contact patch.
fn tyres(v: &mut RoadUser, sim: &mut SimWorld, guide: Option<Guide>, grip: f32) {
    let body = v.body;
    let p = point(sim.physics.position(body));
    let q = turn(sim.physics.rotation(body));
    let up = q * Vec3::Y;
    let left = q * Vec3::X;
    let ahead = q * Vec3::Z;
    let velocity = point(sim.physics.linvel(body));
    let angular = point(sim.physics.angvel(body));
    let half = v.kind.wheelbase as f32 * 0.5;
    let heavy = v.kind.mass > 5000.;
    let track = [1., 0.95, 0.76, 0.7, 0.73][v.name as usize];
    let mass = v.kind.mass as f32;
    let omega = if heavy { 9. } else { 12. };
    let mut thrust = 0.;
    let mut lateral = 0.;
    let mut couple = 0.;
    if let Some(g) = &guide {
        // Follow the centre and heading separately so the rear axle cuts
        // inside the front on turns. Compensate for Rapier's linear drag.
        let error = g.position - p;
        let catch = error * 32. + (g.speed - velocity) * 10. + velocity * 0.1;
        let speed = velocity.dot(ahead);
        thrust = catch.dot(ahead).clamp(-9., 5.);
        // A steering rack with a finite lock and slew rate. Its actual
        // curvature sets the requested cornering acceleration and yaw torque.
        let steer =
            (2. * half * g.spin / speed.abs().max(1.2)).atan() * speed.signum() + g.yaw * 0.65;
        v.ride.steer += (steer.clamp(-0.61, 0.61) - v.ride.steer).clamp(-2.1 * DT, 2.1 * DT);
        let spin = speed * v.ride.steer.tan() / (2. * half);
        lateral = catch.dot(left) + spin * speed;
        let inertia = (v.kind.width.powi(2) + v.kind.length.powi(2)) as f32 / 12.;
        couple = (g.yaw * 32. + (spin - angular.dot(up)) * 10.) * inertia / half;
    }
    let mut impulses = [(Vec3::ZERO, Vec3::ZERO); 4];
    for (i, pair) in impulses.iter_mut().enumerate() {
        let front = i < 2;
        let side = if i % 2 == 0 { 1. } else { -1. };
        let x = if !front && v.name == super::VehicleName::Lorry {
            1.
        } else {
            track
        };
        let axle = if front { 1. } else { -1. };
        let foot = p + left * (side * x) + ahead * (half * axle);
        let origin = place(foot + Vec3::Y * 0.40);
        let props = sim
            .ground
            .near(&sim.physics, origin.x, origin.y, origin.z, body);
        let hit = sim
            .ground
            .cast(&sim.map, &sim.physics, origin, DOWN, 0.85, props, body);
        let mut height = 0.4 - hit.distance as f32;
        let mut normal = Vec3::new(hit.nx as f32, hit.ny as f32, hit.nz as f32);
        if let Some(g) = &guide {
            // On elevated roads and inside tunnels the terrain can be on
            // another level. Use the deck plane if the probe missed it.
            let deck = (g.position - foot).dot(g.up) / g.up.y.max(0.5);
            if (height - deck).abs() > 0.31 || normal.y < 0.65 {
                height = deck;
                normal = g.up;
            }
        }
        v.ride.travel[i] = (height / up.y.max(0.6)).clamp(-0.16, 0.14);
        if up.y < 0.45 || height < -0.16 || height > 0.38 {
            continue;
        }
        let contact = foot + Vec3::Y * height;
        let speed = point(sim.physics.velocity_at_point(body, place(contact)));
        let load = (G * normal.y + omega * omega * height - 1.32 * omega * speed.dot(normal))
            .clamp(0., 4. * G);
        if load == 0. {
            continue;
        }
        let z = (ahead - normal * ahead.dot(normal)).normalize_or_zero();
        let x = normal.cross(z);
        let (drive, corner) = if guide.is_some() {
            (thrust + G * z.y, lateral + axle * couple + G * x.y)
        } else {
            // The driver brakes after impact. Let air, gravity and the
            // collision solver take over completely on unsupported corners.
            (-speed.dot(z) * 5. + G * z.y, -speed.dot(x) * 10. + G * x.y)
        };
        // Shared friction circle. A wheel in the air cannot steer or brake.
        let tangent = z * drive + x * corner;
        let bounded = tangent.clamp_length_max(load * grip * 0.96);
        *pair = (contact, (normal * load + bounded) * (mass * DT * 0.25));
    }
    v.ride.travel[4] = v.ride.travel[2];
    v.ride.travel[5] = v.ride.travel[3];
    let b = sim.physics.body_mut(body);
    for (at, impulse) in impulses {
        if impulse != Vec3::ZERO {
            b.apply_impulse_at_point(to_vector(place(impulse)), to_point(place(at)), true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Mode, VehicleName};
    use world::GameMap;

    fn field() -> SimWorld {
        SimWorld::new(GameMap {
            size: 64.,
            cells: 64,
            cell_size: 1.,
            heights: vec![0.; 65 * 65],
            ..GameMap::default()
        })
    }

    fn car(sim: &mut SimWorld, z: f64) -> RoadUser {
        let mut car = RoadUser::new(0, VehicleName::Car, &mut sim.physics);
        car.enter(&mut sim.physics, Mode::Lane);
        car.position = Place::new(0., 0., z);
        let p = car.position;
        drive(&mut car, sim, p, Rotation::IDENTITY, 1.);
        car
    }

    #[test]
    fn a_raised_left_wheel_lifts_that_corner_and_the_body_settles() {
        let mut sim = field();
        let mut v = car(&mut sim, 0.);
        sim.physics.step();
        for j in [33, 34] {
            sim.map.heights[j * 65 + 33] = 0.12;
        }
        for _ in 0..18 {
            drive(&mut v, &mut sim, Place::ZERO, Rotation::IDENTITY, 1.);
            sim.physics.step();
        }
        let up = turn(sim.physics.rotation(v.body)) * Vec3::Y;
        assert!(up.x < -0.008 && up.z < -0.005, "{up:?}");
        sim.map.heights.fill(0.);
        for _ in 0..120 {
            drive(&mut v, &mut sim, Place::ZERO, Rotation::IDENTITY, 1.);
            sim.physics.step();
        }
        assert!(sim.physics.position(v.body).y.abs() < 0.01);
        assert!((turn(sim.physics.rotation(v.body)) * Vec3::Y).y > 0.9999);
    }

    #[test]
    fn a_slide_takes_longer_to_stop_on_wet_tarmac() {
        let stop = |grip| {
            let mut sim = field();
            let mut v = car(&mut sim, 0.);
            sim.physics.step();
            v.release(&mut sim.physics);
            sim.physics.set_linvel(v.body, Place::new(0., 0., 10.));
            for _ in 0..180 {
                coast(&mut v, &mut sim, grip);
                sim.physics.step();
            }
            assert!(sim.physics.linvel(v.body).z.abs() < 0.2);
            sim.physics.position(v.body).z
        };
        let (dry, wet) = (stop(1.), stop(0.55));
        assert!(dry > 4. && wet > dry * 1.3, "{dry} {wet}");
    }

    #[test]
    fn a_loose_car_transfers_momentum_and_damage_to_the_next_driver() {
        let mut sim = field();
        let mut rear = car(&mut sim, -5.);
        let mut front = car(&mut sim, 0.);
        sim.physics.step();
        rear.release(&mut sim.physics);
        sim.physics.set_linvel(rear.body, Place::new(0., 0., 12.));
        for _ in 0..20 {
            coast(&mut rear, &mut sim, 1.);
            drive(&mut front, &mut sim, Place::ZERO, Rotation::IDENTITY, 1.);
            sim.physics.step();
            if front.ride.damage.observe(&sim.physics, front.vehicle.body) > 0.6 {
                break;
            }
        }
        assert!(sim.physics.linvel(front.body).z > 1.);
        let dent = front.ride.damage.0[0];
        assert!(dent[2] < -1.5 && dent[3] > 0.05, "{dent:?}");
        front.ride.begin(1);
        assert_eq!(front.ride.damage.0, [[0.; 4]; 2]);
        assert!(!front.ride.active);
    }
}
