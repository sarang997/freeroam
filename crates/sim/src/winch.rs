//! A cable between two trucks.

use crate::clock::STEP_SECONDS;
use crate::math::{clamp, dot, length, minus, plus, rotate, times};
use crate::physics::{to_point, to_vector, Physics};
use crate::truck::Truck;
use crate::tuning::TUNING;
use rapier3d::prelude::RigidBodyHandle;
use world::{Quat, Vec3};

/// Which bumper a cable is hooked to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Bumper {
    Front = 0,
    Rear = 1,
}

impl Bumper {
    pub const ALL: [Self; 2] = [Self::Front, Self::Rear];

    pub const fn from_u8(v: u8) -> Self {
        if v == 0 {
            Self::Front
        } else {
            Self::Rear
        }
    }
}

/// Where the cable meets a bumper, relative to the chassis origin.
pub fn bumper_anchor(end: Bumper) -> Vec3 {
    let reach = TUNING.winch.anchor_reach;
    Vec3 { x: 0.0, y: TUNING.winch.anchor_height, z: if end == Bumper::Front { reach } else { -reach } }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub position: Vec3,
    pub rotation: Quat,
}

pub fn anchor_point(at: &Placed, end: Bumper) -> Vec3 {
    plus(at.position, rotate(at.rotation, bumper_anchor(end)), 1.0)
}

pub fn place_of(truck: &Truck, physics: &Physics) -> Placed {
    place(physics, truck.body)
}

fn place(physics: &Physics, body: RigidBodyHandle) -> Placed {
    Placed { position: physics.position(body), rotation: physics.rotation(body) }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hitch {
    pub ends: [Bumper; 2],
    pub from: Vec3,
    pub to: Vec3,
    pub distance: f64,
}

/// Why two trucks could not be joined.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoHitch {
    Far,
    Blocked,
}

/// The closest pair of bumpers on two trucks.
pub fn closest_bumpers(a: &Placed, b: &Placed) -> Hitch {
    let mut best: Option<Hitch> = None;
    for i in Bumper::ALL {
        let from = anchor_point(a, i);
        for j in Bumper::ALL {
            let to = anchor_point(b, j);
            let d = minus(to, from);
            let distance = length(d.x, d.y, d.z);
            if best.is_none_or(|h| distance < h.distance) {
                best = Some(Hitch { ends: [i, j], from, to, distance });
            }
        }
    }
    best.unwrap()
}

/// A winch cable between two trucks. It pulls equally on both when taut, never pushes, and lets
/// cable out rather than exceed its rated force.
#[derive(Clone, Debug)]
pub struct Winch {
    pub puller: RigidBodyHandle,
    pub towed: RigidBodyHandle,
    pub ends: [Bumper; 2],
    /// Cable off the drum, in metres.
    pub length: f64,
    /// Newtons, as applied on the last tick.
    pub tension: f64,
    placements: [u32; 2],
}

impl Winch {
    pub fn new(puller: &Truck, towed: &Truck, ends: [Bumper; 2], length: f64) -> Self {
        Self { puller: puller.body, towed: towed.body, ends, length, tension: 0.0, placements: [puller.placements(), towed.placements()] }
    }

    pub fn holds(&self, truck: &Truck) -> bool {
        truck.body == self.puller || truck.body == self.towed
    }

    /// False once either truck has been put somewhere else. The cable must not drag it back.
    pub fn intact(&self, trucks: &[Truck]) -> bool {
        let same = |body: RigidBodyHandle, placements: u32| trucks.iter().any(|t| t.body == body && t.placements() == placements);
        same(self.puller, self.placements[0]) && same(self.towed, self.placements[1])
    }

    /// Both ends of the cable.
    pub fn line(&self, physics: &Physics) -> (Vec3, Vec3) {
        (anchor_point(&place(physics, self.puller), self.ends[0]), anchor_point(&place(physics, self.towed), self.ends[1]))
    }

    pub fn distance(&self, physics: &Physics) -> f64 {
        let (a, b) = self.line(physics);
        let d = minus(b, a);
        length(d.x, d.y, d.z)
    }

    /// Call after both trucks have set their own forces for the tick, and before the world steps.
    pub fn apply(&mut self, physics: &mut Physics) {
        let w = &TUNING.winch;
        let (a, b) = self.line(physics);
        let d = minus(b, a);
        let distance = match length(d.x, d.y, d.z) {
            0.0 => 1e-6,
            v => v,
        };
        // The motor slows as the load grows and stalls before the brake slips.
        let load = ((distance - self.length) * w.stiffness).max(0.0);
        if self.length > w.shortest {
            self.length = (self.length - w.reel_speed * clamp(1.0 - load / w.stall_force, 0.0, 1.0) * STEP_SECONDS).max(w.shortest);
        }
        // Peers send this length as 32 bits, so nobody may know it better.
        self.length = f64::from(self.length.max(distance - w.max_force / w.stiffness) as f32);

        let stretch = distance - self.length;
        self.tension = 0.0;
        if stretch <= 0.0 {
            return;
        }
        let n = times(d, 1.0 / distance);
        let parting = dot(minus(physics.velocity_at_point(self.towed, b), physics.velocity_at_point(self.puller, a)), n);
        self.tension = clamp(stretch * w.stiffness + parting * w.damping, 0.0, w.max_force);
        let pull = times(n, self.tension);
        physics.body_mut(self.puller).add_force_at_point(to_vector(pull), to_point(a), true);
        physics.body_mut(self.towed).add_force_at_point(to_vector(times(pull, -1.0)), to_point(b), true);
    }
}
