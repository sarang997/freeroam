//! Everyone else on the highway of a small map.

use crate::clock::STEP_SECONDS;
use crate::ground::{group, groups};
use crate::math::{clamp, minus, multiply_quat, plus, times, yaw_quat};
use crate::physics::{to_vector, Physics};
use crate::truck::Truck;
use rapier3d::prelude::{ColliderBuilder, ColliderHandle, InteractionGroups, MassProperties, Point, RigidBodyBuilder, RigidBodyHandle};
use world::{js_round, Highway, Quat, Vec3};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VehicleKind {
    pub name: &'static str,
    /// Metres.
    pub length: f64,
    pub width: f64,
    pub height: f64,
    pub wheelbase: f64,
    /// Kilograms.
    pub mass: f64,
    /// Speed on an open road, in m/s.
    pub cruise: f64,
    /// Hardest pull away, in m/s².
    pub pull: f64,
    /// Sideways acceleration that its driver accepts in a bend, in m/s².
    pub lean: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum VehicleName {
    Bus = 0,
    Lorry = 1,
    Jeep = 2,
    Car = 3,
    Pickup = 4,
    Bike = 5,
}

impl VehicleName {
    pub const ALL: [Self; 6] = [Self::Bus, Self::Lorry, Self::Jeep, Self::Car, Self::Pickup, Self::Bike];

    #[inline]
    pub const fn kind(self) -> &'static VehicleKind {
        &VEHICLES[self as usize]
    }

    /// The name of its model.
    pub const fn name(self) -> &'static str {
        self.kind().name
    }
}

#[allow(clippy::too_many_arguments)]
const fn kind(name: &'static str, length: f64, width: f64, height: f64, wheelbase: f64, mass: f64, cruise: f64, pull: f64, lean: f64) -> VehicleKind {
    VehicleKind { name, length, width, height, wheelbase, mass, cruise, pull, lean }
}

/// Indexed by `VehicleName as usize`.
pub const VEHICLES: [VehicleKind; 6] = [
    kind("bus", 9.6, 2.45, 3.1, 5.0, 11500.0, 10.0, 0.8, 1.7),
    kind("lorry", 7.6, 2.4, 3.2, 4.2, 14000.0, 8.5, 0.6, 1.5),
    kind("jeep", 4.3, 1.78, 1.9, 2.65, 1750.0, 13.0, 1.8, 2.6),
    kind("car", 3.65, 1.6, 1.5, 2.4, 880.0, 12.5, 1.7, 2.6),
    kind("pickup", 4.75, 1.75, 1.95, 2.95, 1900.0, 11.5, 1.3, 2.2),
    kind("bike", 2.1, 0.75, 1.65, 1.38, 260.0, 12.5, 2.2, 3.0),
];

/// Who is on the road, in the order they set off. Odd places drive toward lower samples.
const FLEET: [VehicleName; 22] = {
    use VehicleName::{Bike, Bus, Car, Jeep, Lorry, Pickup};
    [Bus, Lorry, Car, Jeep, Lorry, Bike, Pickup, Car, Jeep, Bus, Bike, Pickup, Car, Lorry, Lorry, Car, Jeep, Jeep, Car, Bike, Pickup, Lorry]
};

/// Driving along the road, thrown about by a collision, or pulling itself back into lane.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Mode {
    #[default]
    Lane = 0,
    Loose = 1,
    Return = 2,
}

impl Mode {
    #[inline]
    pub fn from_f32(v: f32) -> Self {
        if v == 1.0 {
            Self::Loose
        } else if v == 2.0 {
            Self::Return
        } else {
            Self::Lane
        }
    }
}

/// Per vehicle: mode, place, speed, sideways shift, seconds held up, seconds in this mode, steering angle to the lane, then the pose and velocity of a loose one.
pub const VEHICLE_STATE_SIZE: usize = 20;
/// Layout of a [`VehicleState`].
pub mod f {
    pub const MODE: usize = 0;
    pub const S: usize = 1;
    pub const V: usize = 2;
    pub const ASIDE: usize = 3;
    pub const WAIT: usize = 4;
    pub const TIMER: usize = 5;
    pub const DRIFT: usize = 6;
    pub const POSE: usize = 7;
}
pub type VehicleState = [f32; VEHICLE_STATE_SIZE];

/// Physics bodies exist only this close to a truck.
pub const REACH: f64 = 45.0;
/// A blow that changes the speed by this much, in m/s, takes the vehicle out of its driver's hands.
const KNOCK: f64 = 0.6;
pub const RETURN_SECONDS: f64 = 2.4;
/// Extra room beyond bare width before something counts as in the way.
const ELBOW: f64 = 0.22;
const BRAKE: f64 = 2.2;
/// Gap left to something parked, which is enough to steer around it. Long vehicles need more.
const STAND_OFF: f64 = 5.4;
const HARDEST: f64 = 7.5;
const ON_ROAD: InteractionGroups = groups(group::TRAFFIC, group::TRUCK | group::BARREL | group::WRECK);
const KNOCKED: InteractionGroups = groups(group::TRAFFIC, group::ALL);

/// Anything on the road that others must allow for.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Occupant {
    pub s: f64,
    /// Metres left of the middle, seen by someone driving toward higher samples.
    pub aside: f64,
    /// Along the road toward higher samples, in m/s.
    pub speed: f64,
    pub half_length: f64,
    pub half_width: f64,
    /// Place of the vehicle in the list, or None for a guest.
    pub vehicle: Option<usize>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bystander {
    pub x: f64,
    pub z: f64,
    pub vx: f64,
    pub vz: f64,
}

#[derive(Clone, Debug)]
pub struct Vehicle {
    pub fuel: crate::fuel::Tank,
    pub index: usize,
    pub kind: &'static VehicleKind,
    pub name: VehicleName,
    /// 1 toward higher samples, -1 toward lower ones.
    pub way: i32,
    pub body: RigidBodyHandle,
    pub collider: ColliderHandle,
    pub state: VehicleState,
    pub position: Vec3,
    pub rotation: Quat,
    pub occupant: Occupant,
    /// Metres per second gained in the last tick, over a second. Negative while braking.
    pub acceleration: f64,
    /// Times it was put somewhere rather than driven there.
    pub jumps: u32,
    pub command: Vec3,
    /// False while it waits unseen for its next turn on the road.
    pub here: bool,
    /// Times it has sounded its horn, and seconds that it still flashes its headlamps.
    pub honks: u32,
    pub flash: f64,
}

impl Vehicle {
    pub fn new(index: usize, name: VehicleName, way: i32, physics: &mut Physics) -> Self {
        let kind = name.kind();
        let VehicleKind { length, width, height, mass, .. } = *kind;
        let lift = if name == VehicleName::Bike { 0.15 } else { 0.22 };
        let body = physics.create_rigid_body(RigidBodyBuilder::dynamic().linear_damping(0.1).angular_damping(0.6).enabled(false));
        let tall = height - lift;
        let inertia = |a: f64, b: f64| (mass * (a * a + b * b)) / 12.0;
        let [hx, hy, hz] = [width / 2.0 - 0.08, tall / 2.0 - 0.08, length / 2.0 - 0.08].map(|v| v as f32);
        let weight = MassProperties::new(
            Point::new(0.0, (height * 0.32 - lift - tall / 2.0) as f32, 0.0),
            mass as f32,
            to_vector(Vec3::new(inertia(height, length), inertia(width, length), inertia(width, height))),
        );
        let shape = ColliderBuilder::round_cuboid(hx, hy, hz, 0.08)
            .translation(to_vector(Vec3::new(0.0, lift + tall / 2.0, 0.0)))
            .mass_properties(weight)
            .friction(0.5)
            .restitution(0.08)
            .collision_groups(ON_ROAD);
        let collider = physics.create_collider(shape, Some(body));
        Self {
            fuel: crate::fuel::Tank::new(name,0.65),
            index,
            kind,
            name,
            way,
            body,
            collider,
            state: [0.0; VEHICLE_STATE_SIZE],
            position: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            occupant: Occupant { half_length: length / 2.0, half_width: width / 2.0, vehicle: Some(index), ..Occupant::default() },
            acceleration: 0.0,
            jumps: 0,
            command: Vec3::ZERO,
            here: true,
            honks: 0,
            flash: 0.0,
        }
    }

    #[inline]
    pub fn mode(&self) -> Mode {
        Mode::from_f32(self.state[f::MODE])
    }

    #[inline]
    pub fn s(&self) -> f64 {
        f64::from(self.state[f::S])
    }

    #[inline]
    pub fn speed(&self) -> f64 {
        f64::from(self.state[f::V])
    }

    /// Seconds that something has held it up.
    pub fn waiting(&self) -> f64 {
        f64::from(self.state[f::WAIT])
    }

    #[inline]
    fn at(&self, i: usize) -> f64 {
        f64::from(self.state[i])
    }

    #[inline]
    fn heading(&self) -> f64 {
        f64::from(self.way)
    }

    /// Position and rotation in the state, which only a loose or returning vehicle has.
    pub fn loose_pose(&self) -> (Vec3, Quat) {
        let k = f::POSE;
        (Vec3::new(self.at(k), self.at(k + 1), self.at(k + 2)), Quat::new(self.at(k + 3), self.at(k + 4), self.at(k + 5), self.at(k + 6)))
    }

    /// Starts driving, being thrown about or returning to the lane.
    pub fn enter(&mut self, physics: &mut Physics, mode: Mode) {
        self.state[f::MODE] = f32::from(mode as u8);
        self.state[f::TIMER] = 0.0;
        self.state[f::WAIT] = 0.0;
        if mode != Mode::Loose {
            self.hold(physics, false);
        }
    }

    /// Lets go of the vehicle, so that it falls and hits things like anything else, or takes hold of it again.
    pub(crate) fn hold(&self, physics: &mut Physics, loose: bool) {
        physics.body_mut(self.body).set_gravity_scale(if loose { 1.0 } else { 0.0 }, true);
        physics.collider_mut(self.collider).set_collision_groups(if loose { KNOCKED } else { ON_ROAD });
    }

    /// Whether something has hit it so hard in the last physics step that its driver lost control.
    pub fn knocked(&mut self, physics: &mut Physics) -> bool {
        let d = minus(physics.linvel(self.body), self.command);
        if (d.x * d.x + d.y * d.y + d.z * d.z).sqrt() <= KNOCK {
            return false;
        }
        self.enter(physics, Mode::Loose);
        self.hold(physics, true);
        true
    }

    /// A loose vehicle can hit another lane follower. This also lets it hit
    /// a vehicle still under the simpler road controller.
    pub(crate) fn release(&mut self, physics: &mut Physics) {
        self.enter(physics, Mode::Loose);
        physics.body_mut(self.body).set_gravity_scale(1., true);
        physics.collider_mut(self.collider).set_collision_groups(groups(group::TRAFFIC | group::WRECK, group::ALL));
    }

    /// Gives the body the velocity that takes it from where it was to where it is now, or takes it out of the physics world.
    pub fn carry(&mut self, physics: &mut Physics, before: Vec3, turned: Quat, close: bool) {
        let (position, rotation) = (self.position, self.rotation);
        let body = physics.body_mut(self.body);
        if !close {
            if body.is_enabled() {
                body.set_enabled(false);
            }
            return;
        }
        if !body.is_enabled() {
            body.set_enabled(true);
            body.set_gravity_scale(0.0, true);
        }
        let (dx, dz) = (position.x - before.x, position.z - before.z);
        let jumped = (dx * dx + dz * dz).sqrt() > 3.0;
        let rate = if jumped { 0.0 } else { 1.0 / STEP_SECONDS };
        self.command = times(minus(position, before), rate);
        let d = multiply_quat(rotation, Quat { x: -turned.x, y: -turned.y, z: -turned.z, w: turned.w });
        let spin = if d.w < 0.0 { -2.0 * rate } else { 2.0 * rate };
        physics.set_translation(self.body, if jumped { position } else { before });
        physics.set_rotation(self.body, if jumped { rotation } else { turned });
        physics.set_linvel(self.body, self.command);
        physics.set_angvel(self.body, Vec3::new(d.x * spin, d.y * spin, d.z * spin));
    }

    /// Copies the pose and velocity of a loose body into the state.
    pub fn read(&mut self, physics: &Physics) {
        let body = physics.body(self.body);
        let out = &mut self.state[f::POSE..];
        out[0..3].copy_from_slice(body.translation().as_slice());
        out[3..7].copy_from_slice(body.rotation().coords.as_slice());
        out[7..10].copy_from_slice(body.linvel().as_slice());
        out[10..13].copy_from_slice(body.angvel().as_slice());
    }

    /// The other way round.
    pub fn write(&self, physics: &mut Physics) {
        let (position, rotation) = self.loose_pose();
        let k = f::POSE;
        physics.set_enabled(self.body, true);
        physics.set_translation(self.body, position);
        physics.set_rotation(self.body, rotation);
        physics.set_linvel(self.body, Vec3::new(self.at(k + 7), self.at(k + 8), self.at(k + 9)));
        physics.set_angvel(self.body, Vec3::new(self.at(k + 10), self.at(k + 11), self.at(k + 12)));
    }

    /// Puts a captured state in place, along with what its mode asks of the body. Its pose is for the caller to work out.
    pub fn restore(&mut self, physics: &mut Physics, state: &[f32]) {
        self.state.copy_from_slice(state);
        let loose = self.mode() == Mode::Loose;
        self.hold(physics, loose);
        if loose {
            self.write(physics);
        } else {
            physics.set_enabled(self.body, false);
        }
    }
}

/// A place beside the road: the nearest sample, metres left of the middle, and the direction of the road.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Located {
    pub i: usize,
    pub aside: f64,
    pub hx: f64,
    pub hz: f64,
}

/// Side of the table of nearest samples, which has one entry per metre and suits a map of 1,024 m.
const TABLE: usize = 1025;

/// Everyone else on the highway. Vehicles keep to a lane and a safe gap, slow for bends and react to trucks. One that is
/// hit hard becomes an ordinary physics body until it can drive on. The road is a loop, closed by the tunnel.
#[derive(Clone)]
pub struct Traffic {
    pub highway: Highway,
    pub vehicles: Vec<Vehicle>,
    /// Trucks that exist elsewhere but not in this world, such as distant players.
    pub bystanders: Vec<Bystander>,
    loop_length: f64,
    /// Fastest safe speed for 1 m/s² of lean at each sample, already allowing for braking, in each direction.
    bends: Vec<f32>,
    near: Vec<i16>,
    guests: Vec<Occupant>,
    all: Vec<Occupant>,
    trucks: Vec<Vec3>,
}

impl Traffic {
    pub fn new(highway: &Highway, physics: &mut Physics) -> Self {
        let mut traffic = Self {
            highway: highway.clone(),
            vehicles: Vec::with_capacity(FLEET.len()),
            bystanders: Vec::new(),
            loop_length: highway.road.length,
            bends: measure_bends(highway),
            near: find_nearest(highway),
            guests: Vec::new(),
            all: Vec::new(),
            trucks: Vec::new(),
        };
        let spacing = traffic.loop_length / FLEET.len().div_ceil(2) as f64;
        for (i, name) in FLEET.into_iter().enumerate() {
            let way = if i % 2 == 0 { 1 } else { -1 };
            let mut v = Vehicle::new(i, name, way, physics);
            let offset = if way == 1 { 0.35 } else { 0.8 };
            v.state[f::S] = ((((i / 2) as f64 + offset + (((i * 7) % 5) as f64 - 2.0) * 0.07) * spacing) % traffic.loop_length) as f32;
            v.state[f::V] = (v.kind.cruise.min(traffic.limit(&v, v.s())) * 0.9) as f32;
            (v.position, v.rotation) = traffic.pose(&v);
            traffic.vehicles.push(v);
        }
        traffic
    }

    /// Moves every driver on by one tick and hands nearby vehicles to the physics world.
    pub fn drive(&mut self, trucks: &[Truck], physics: &mut Physics) {
        self.trucks.clear();
        self.guests.clear();
        self.all.clear();
        for truck in trucks {
            let (p, l) = (physics.position(truck.body), physics.linvel(truck.body));
            self.trucks.push(p);
            self.admit(p.x, Some(p.y), p.z, l.x, l.z);
        }
        for i in 0..self.bystanders.len() {
            let b = self.bystanders[i];
            self.admit(b.x, None, b.z, b.vx, b.vz);
        }
        for i in 0..self.vehicles.len() {
            let occupant = self.settle(i);
            self.vehicles[i].occupant = occupant;
            self.all.push(occupant);
        }
        self.all.extend_from_slice(&self.guests);
        for i in 0..self.vehicles.len() {
            let v = &mut self.vehicles[i];
            v.state[f::TIMER] = (v.at(f::TIMER) + STEP_SECONDS) as f32;
            match v.mode() {
                Mode::Lane => self.steer(i),
                Mode::Loose => self.recover(i, physics),
                Mode::Return => {
                    if v.at(f::TIMER) >= RETURN_SECONDS {
                        v.enter(physics, Mode::Lane);
                    }
                }
            }
        }
        for i in 0..self.vehicles.len() {
            self.present(i, physics);
        }
    }

    /// Reads back what the physics step did, and spots anything that was hit.
    pub fn after_step(&mut self, physics: &mut Physics) {
        for v in &mut self.vehicles {
            if !physics.is_enabled(v.body) {
                continue;
            }
            if v.mode() == Mode::Loose || v.knocked(physics) {
                v.read(physics);
                (v.position, v.rotation) = v.loose_pose();
            }
        }
    }

    pub fn capture(&self) -> Vec<f32> {
        self.vehicles.iter().flat_map(|v| v.state).collect()
    }

    /// The same without making a list. `out` must hold [`VEHICLE_STATE_SIZE`] numbers for each vehicle.
    pub fn capture_into(&self, out: &mut [f32]) {
        for (v, out) in self.vehicles.iter().zip(out.chunks_exact_mut(VEHICLE_STATE_SIZE)) {
            out.copy_from_slice(&v.state);
        }
    }

    pub fn restore(&mut self, physics: &mut Physics, state: &[f32]) {
        for (i, state) in state.chunks_exact(VEHICLE_STATE_SIZE).enumerate().take(self.vehicles.len()) {
            self.restore_one(physics, i, state);
        }
    }

    pub fn restore_one(&mut self, physics: &mut Physics, i: usize, state: &[f32]) {
        self.vehicles[i].restore(physics, state);
        let (position, rotation) = self.pose(&self.vehicles[i]);
        let v = &mut self.vehicles[i];
        (v.position, v.rotation) = (position, rotation);
    }

    /// Where a vehicle stands, from its state alone.
    pub fn pose(&self, v: &Vehicle) -> (Vec3, Quat) {
        if v.mode() == Mode::Loose {
            return v.loose_pose();
        }
        // Both axles follow the lane, so long vehicles swing through a bend as they should.
        let half = v.kind.wheelbase / 2.0;
        let aside = self.lateral(v);
        let swing = v.at(f::DRIFT) * half;
        let nose = self.place(v.s() + v.heading() * half, aside + swing);
        let tail = self.place(v.s() - v.heading() * half, aside - swing);
        let d = minus(nose, tail);
        let mut position = times(plus(nose, tail, 1.0), 0.5);
        let yaw = d.x.atan2(d.z);
        let pitch = -d.y.atan2((d.x * d.x + d.z * d.z).sqrt());
        let mut rotation = multiply_quat(yaw_quat(yaw), Quat { x: (pitch / 2.0).sin(), y: 0.0, z: 0.0, w: (pitch / 2.0).cos() });
        if v.mode() == Mode::Return {
            let t = clamp(v.at(f::TIMER) / RETURN_SECONDS, 0.0, 1.0);
            let k = 1.0 - t * t * (3.0 - 2.0 * t);
            let (from, turned) = v.loose_pose();
            position = plus(position, minus(from, position), k);
            lean(&mut rotation, turned, k);
        }
        (position, rotation)
    }

    /// Metres left of the middle for someone driving toward higher samples. Everybody keeps left.
    fn lateral(&self, v: &Vehicle) -> f64 {
        v.heading() * self.highway.lane + v.at(f::ASIDE)
    }

    fn place(&self, s: f64, aside: f64) -> Vec3 {
        let road = &self.highway.road;
        let at = self.wrap(s) / road.step;
        let i = (at.max(0.0) as usize).min(road.count - 2);
        let part = at - i as f64;
        let a = i.saturating_sub(1);
        let b = (i + 2).min(road.count - 1);
        // The direction turns smoothly between samples.
        let hx = (road.x[i + 1] - road.x[a]) * (1.0 - part) + (road.x[b] - road.x[i]) * part;
        let hz = (road.z[i + 1] - road.z[a]) * (1.0 - part) + (road.z[b] - road.z[i]) * part;
        let h = or_one((hx * hx + hz * hz).sqrt());
        Vec3 {
            x: road.x[i] + (road.x[i + 1] - road.x[i]) * part + (hz / h) * aside,
            y: road.y[i] + (road.y[i + 1] - road.y[i]) * part,
            z: road.z[i] + (road.z[i + 1] - road.z[i]) * part - (hx / h) * aside,
        }
    }

    /// Keeps a place within the loop.
    #[inline]
    pub fn wrap(&self, s: f64) -> f64 {
        if s < 0.0 {
            s + self.loop_length
        } else if s >= self.loop_length {
            s - self.loop_length
        } else {
            s
        }
    }

    /// Notes a truck that is on the road.
    fn admit(&mut self, x: f64, y: Option<f64>, z: f64, vx: f64, vz: f64) {
        let Some(found) = self.locate(x, z) else { return };
        let road = &self.highway.road;
        if y.is_some_and(|y| (y - road.y[found.i]).abs() > 3.0) {
            return;
        }
        self.guests.push(Occupant {
            s: found.i as f64 * road.step,
            aside: found.aside,
            speed: vx * found.hx + vz * found.hz,
            half_length: 2.05,
            half_width: 0.95,
            vehicle: None,
        });
    }

    /// The place on the road beside a point, or None more than 7 m away from it.
    pub fn locate(&self, x: f64, z: f64) -> Option<Located> {
        let ix = js_round(x) + 512.0;
        let iz = js_round(z) + 512.0;
        if !(0.0..=1024.0).contains(&ix) || !(0.0..=1024.0).contains(&iz) {
            return None;
        }
        let i = usize::try_from(self.near[iz as usize * TABLE + ix as usize]).ok()?;
        let road = &self.highway.road;
        let a = i.saturating_sub(1);
        let b = (i + 1).min(road.count - 1);
        let hx = road.x[b] - road.x[a];
        let hz = road.z[b] - road.z[a];
        let h = or_one((hx * hx + hz * hz).sqrt());
        Some(Located { i, hx: hx / h, hz: hz / h, aside: ((x - road.x[i]) * hz - (z - road.z[i]) * hx) / h })
    }

    fn settle(&self, i: usize) -> Occupant {
        let v = &self.vehicles[i];
        let mut o = Occupant { vehicle: Some(i), ..v.occupant };
        if v.mode() == Mode::Loose {
            let found = self.locate(v.at(f::POSE), v.at(f::POSE + 2));
            // Off the road it is in nobody's way.
            o.aside = found.map_or(1e3, |at| at.aside);
            if let Some(at) = found {
                o.s = at.i as f64 * self.highway.road.step;
            }
            o.speed = 0.0;
            return o;
        }
        o.s = v.s();
        o.aside = self.lateral(v);
        o.speed = if v.mode() == Mode::Lane { v.speed() * v.heading() } else { 0.0 };
        o
    }

    fn limit(&self, v: &Vehicle, s: f64) -> f64 {
        let road = &self.highway.road;
        let i = ((self.wrap(s) / road.step).max(0.0) as usize).min(road.count - 1);
        f64::from(self.bends[if v.way == 1 { 0 } else { road.count } + i]) * v.kind.lean.sqrt()
    }

    /// Metres of clear road ahead in the band around `aside`, and what is at the end of it.
    fn look(&self, i: usize, aside: f64, range: f64) -> (f64, Option<Occupant>) {
        let v = &self.vehicles[i];
        let (s, way) = (v.s(), v.heading());
        let mut gap = range;
        let mut other = None;
        for o in &self.all {
            if o.vehicle == Some(i) {
                continue;
            }
            let mut ahead = (o.s - s) * way;
            if ahead < -self.loop_length / 2.0 {
                ahead += self.loop_length;
            } else if ahead > self.loop_length / 2.0 {
                ahead -= self.loop_length;
            }
            if ahead <= 0.0 || (o.aside - aside).abs() > o.half_width + v.kind.width / 2.0 + ELBOW {
                continue;
            }
            let free = ahead - o.half_length - v.kind.length / 2.0;
            if free < gap {
                gap = free;
                other = Some(*o);
            }
        }
        (gap, other)
    }

    fn steer(&mut self, i: usize) {
        let v = &self.vehicles[i];
        let kind = v.kind;
        let way = v.heading();
        let mut st = v.state;
        let speed = v.speed();
        let s = v.s();
        let own = way * self.highway.lane;
        let (gap, other) = self.look(i, self.lateral(v), 90.0);
        let mut cruise = kind.cruise.min(self.limit(v, s + way * speed * 0.3));

        // Give a little room to anyone who strays toward the middle.
        let mut wanted = 0.0;
        let stopped = other.is_some_and(|o| o.speed.abs() < 0.6 && o.vehicle.is_none_or(|k| self.vehicles[k].mode() != Mode::Lane));
        let aside = v.at(f::ASIDE);
        let passing = aside.abs() > 0.7;
        let mut wait = v.waiting();
        if gap < 9.0 && speed < 1.2 && other.is_some() {
            wait += STEP_SECONDS;
        } else if gap > 14.0 || speed > 2.5 {
            wait = (wait - STEP_SECONDS * 2.0).max(0.0);
        }
        st[f::WAIT] = wait as f32;
        if passing || (stopped && f64::from(st[f::WAIT]) > 3.5) {
            wanted = self.overtake(i, own);
            if wanted != 0.0 {
                cruise = cruise.min(4.5);
            }
        }
        if wanted == 0.0 && !passing {
            for g in &self.guests {
                let ahead = (g.s - s) * way;
                if ahead > -4.0 && ahead < 26.0 && (g.aside - own).abs() < 3.2 && (g.aside - own) * way < 0.0 {
                    wanted = way * 0.42;
                }
            }
        }
        // Sideways movement comes from steering, so it needs forward speed.
        let angle = clamp((wanted - aside) * 1.1, -0.55, 0.55) * if wanted.abs() > 0.7 || passing { 1.0 } else { 0.3 };
        let drift = v.at(f::DRIFT);
        st[f::DRIFT] = (drift + clamp(angle - drift, -1.6 * STEP_SECONDS, 1.6 * STEP_SECONDS)) as f32;
        st[f::ASIDE] = (aside + f64::from(st[f::DRIFT]) * speed * STEP_SECONDS) as f32;

        // Intelligent driver model: hurry toward the cruising speed, and hold back by how fast the gap closes.
        let ratio = speed / cruise.max(0.5);
        let mut a = if speed > cruise { ((cruise - speed) * 2.5).max(-BRAKE) } else { kind.pull * (1.0 - ratio * ratio * ratio * ratio) };
        // Whatever it is steering around no longer counts, short of touching it.
        let rounding = stopped && wanted != 0.0 && gap > 0.15;
        // It creeps when the gap gets tight.
        if rounding {
            a = clamp((clamp(gap * 0.7, 0.3, 1.7) - speed) * 2.0, -BRAKE, kind.pull);
        } else if let Some(other) = other {
            let lead = clamp(other.speed * way, -4.0, 40.0);
            let room = if stopped { STAND_OFF + kind.length * 0.4 } else { 2.2 }
                + (speed * 1.25 + (speed * (speed - lead)) / (2.0 * (kind.pull * BRAKE).sqrt())).max(0.0);
            let squeeze = room / gap.max(0.3);
            a -= kind.pull * squeeze * squeeze;
        }
        a = clamp(a, -HARDEST, kind.pull);
        let blocked = other.is_some() && gap < if rounding { 0.15 } else { 0.6 };
        st[f::V] = if blocked { 0.0 } else { (speed + a * STEP_SECONDS).max(0.0) as f32 };
        let next = s + way * f64::from(st[f::V]) * STEP_SECONDS;
        let wrapped = self.wrap(next);
        st[f::S] = wrapped as f32;

        let v = &mut self.vehicles[i];
        v.state = st;
        v.acceleration += (a - v.acceleration) * 0.2;
        if next != wrapped {
            v.jumps += 1;
        }
    }

    /// Sideways shift that clears whatever is parked in the lane, or 0 to stay in it.
    fn overtake(&self, i: usize, own: f64) -> f64 {
        let v = &self.vehicles[i];
        let (kind, way, s) = (v.kind, v.heading(), v.s());
        let mut target = 0.0_f64;
        for o in &self.all {
            if o.vehicle == Some(i) || o.speed.abs() > 0.6 {
                continue;
            }
            let ahead = (o.s - s) * way;
            if ahead < -(o.half_length + kind.length / 2.0 + 1.5) || ahead > 16.0 {
                continue;
            }
            if (o.aside - own).abs() > o.half_width + kind.width / 2.0 + ELBOW {
                continue;
            }
            // Always round the outside, on the other lane.
            let clear = o.aside - way * (o.half_width + kind.width / 2.0 + 0.45) - own;
            if clear.abs() > target.abs() {
                target = clear;
            }
        }
        // No room on the tarmac to get by.
        if (own + target).abs() > self.highway.lane + 1.2 {
            return 0.0;
        }
        if target == 0.0 || v.at(f::ASIDE).abs() > 0.7 {
            return target;
        }
        // Pull out only when nobody is coming.
        for o in &self.all {
            let ahead = (o.s - s) * way;
            if o.vehicle != Some(i) && ahead > 0.0 && ahead < 60.0 && o.speed * way < -0.6 {
                return 0.0;
            }
        }
        target
    }

    fn recover(&mut self, i: usize, physics: &mut Physics) {
        let k = f::POSE;
        let v = &self.vehicles[i];
        let (vx, vy, vz) = (v.at(k + 7), v.at(k + 8), v.at(k + 9));
        let moving = (vx * vx + vy * vy + vz * vz).sqrt() > 0.4;
        let timer = if moving { v.at(f::TIMER).min(1.0) } else { v.at(f::TIMER) };
        let (x, z) = (v.at(k), v.at(k + 2));
        let closest = self.trucks.iter().map(|p| ((p.x - x) * (p.x - x) + (p.z - z) * (p.z - z)).sqrt()).fold(f64::INFINITY, f64::min);
        let upright = 1.0 - 2.0 * (v.at(k + 3) * v.at(k + 3) + v.at(k + 5) * v.at(k + 5)) > 0.86;
        let found = self.locate(x, z).filter(|_| upright && timer > 5.0 && closest > v.kind.length / 2.0 + 4.0);
        let mut start = None;
        if let Some(found) = found {
            let s = found.i as f64 * self.highway.road.step;
            if !self.occupied(i, s) {
                start = Some((s, Mode::Return));
            }
        } else if timer > 20.0 && closest > 70.0 {
            // Wrecked or off the road. It is towed away unseen, and sets off again from the tunnel.
            let s = if v.way == 1 { self.loop_length - 14.0 } else { 14.0 };
            if !self.occupied(i, s) {
                start = Some((s, Mode::Lane));
            }
        }
        let v = &mut self.vehicles[i];
        v.state[f::TIMER] = timer as f32;
        let Some((s, mode)) = start else { return };
        v.state[f::S] = s as f32;
        for j in [f::V, f::ASIDE, f::DRIFT] {
            v.state[j] = 0.0;
        }
        v.enter(physics, mode);
        if mode == Mode::Lane {
            v.jumps += 1;
        }
    }

    fn occupied(&self, i: usize, s: f64) -> bool {
        let v = &self.vehicles[i];
        let lane = v.heading() * self.highway.lane;
        self.all.iter().any(|o| o.vehicle != Some(i) && (o.aside - lane).abs() < 2.0 && (o.s - s).abs() < o.half_length + v.kind.length / 2.0 + 2.0)
    }

    /// Works out the pose at the end of this tick, and gives nearby bodies the velocity that takes them there.
    fn present(&mut self, i: usize, physics: &mut Physics) {
        let v = &self.vehicles[i];
        if v.mode() == Mode::Loose {
            if !physics.is_enabled(v.body) {
                v.write(physics);
            }
            return;
        }
        let (before, turned) = (v.position, v.rotation);
        let (position, rotation) = self.pose(v);
        let close = self.trucks.iter().any(|p| (p.x - position.x).abs() < REACH && (p.z - position.z).abs() < REACH);
        let v = &mut self.vehicles[i];
        (v.position, v.rotation) = (position, rotation);
        v.carry(physics, before, turned, close);
    }
}

#[inline]
fn or_one(v: f64) -> f64 {
    if v == 0.0 {
        1.0
    } else {
        v
    }
}

/// Turns `q` toward `to` by `t`.
pub fn lean(q: &mut Quat, to: Quat, t: f64) {
    let s = if q.x * to.x + q.y * to.y + q.z * to.z + q.w * to.w < 0.0 { -t } else { t };
    let k = 1.0 - t;
    let (x, y, z, w) = (q.x * k + to.x * s, q.y * k + to.y * s, q.z * k + to.z * s, q.w * k + to.w * s);
    let n = 1.0 / or_one((x * x + y * y + z * z + w * w).sqrt());
    *q = Quat { x: x * n, y: y * n, z: z * n, w: w * n };
}

fn measure_bends(highway: &Highway) -> Vec<f32> {
    let road = &highway.road;
    let n = road.count;
    let mut raw = vec![30.0_f32; n];
    for i in 5..n.saturating_sub(5) {
        let (ax, az) = (road.x[i] - road.x[i - 5], road.z[i] - road.z[i - 5]);
        let (bx, bz) = (road.x[i + 5] - road.x[i], road.z[i + 5] - road.z[i]);
        let turn = (ax * bz - az * bx).abs() / ((ax * ax + az * az).sqrt() * (bx * bx + bz * bz).sqrt());
        // The inside lane has the tighter line.
        raw[i] = ((5.0 * road.step) / turn.max(1e-4) - 2.2).max(3.0).sqrt().min(30.0) as f32;
    }
    let mut out = vec![0.0_f32; n * 2];
    // Brake gently before each bend, whichever way it is approached.
    let mut v = 30.0_f64;
    for i in (0..n).rev() {
        v = f64::from(raw[i]).min((v * v + 1.5 * road.step).sqrt());
        out[i] = v as f32;
    }
    v = 30.0;
    for i in 0..n {
        v = f64::from(raw[i]).min((v * v + 1.5 * road.step).sqrt());
        out[n + i] = v as f32;
    }
    out
}

/// Nearest road sample for every metre cell within 7 m of the open road, or -1.
fn find_nearest(highway: &Highway) -> Vec<i16> {
    let road = &highway.road;
    let mut near = vec![-1_i16; TABLE * TABLE];
    let away = |ix: f64, iz: f64, i: usize| (ix - road.x[i]) * (ix - road.x[i]) + (iz - road.z[i]) * (iz - road.z[i]);
    for i in highway.portals[0]..=highway.portals[1] {
        for dz in -7..=7 {
            for dx in -7..=7 {
                let ix = js_round(road.x[i]) + f64::from(dx);
                let iz = js_round(road.z[i]) + f64::from(dz);
                let d = away(ix, iz, i);
                if d >= 49.0 || !(-512.0..=512.0).contains(&ix) || !(-512.0..=512.0).contains(&iz) {
                    continue;
                }
                let cell = &mut near[(iz + 512.0) as usize * TABLE + (ix + 512.0) as usize];
                if *cell < 0 || d < away(ix, iz, *cell as usize) {
                    *cell = i as i16;
                }
            }
        }
    }
    near
}
