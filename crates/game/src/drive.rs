//! One truck on the roads of Himachal: the window of physics around it, stepped 60 times a second, and what the picture
//! needs from it in world coordinates.
use crate::camera::Surroundings;
use glam::{DVec3, Quat, Vec3};
use sim::{ControlInput, FixedClock, Roaming, SimWorld, Supply, Truck, TruckPose, STATIC_LENGTH, WHEEL_POSITIONS};
use std::sync::Arc;
use world::{Land, RoadNet, SpawnPad, ROAD_STEP};

const TRUCK: &str = "0";

/// Where the truck is at the end of a tick, in the world.
#[derive(Clone, Copy)]
struct Moment {
    at: DVec3,
    turn: Quat,
    pose: TruckPose,
}

pub struct Drive {
    pub sim: SimWorld,
    pub land: Arc<Land>,
    roaming: Roaming,
    clock: FixedClock,
    before: Moment,
    now: Moment,
}

fn quat(q: world::Quat) -> Quat {
    Quat::from_xyzw(q.x as f32, q.y as f32, q.z as f32, q.w as f32)
}

fn moment(sim: &SimWorld) -> Moment {
    let pose = sim::read_pose(&sim.trucks[0].capture_state(&sim.physics));
    let p = pose.position;
    Moment { at: DVec3::new(p.x + sim.origin.0, p.y, p.z + sim.origin.1), turn: quat(pose.rotation), pose }
}

impl Drive {
    /// Stands the truck on the road nearest to a place, facing along the road or back.
    pub fn new(land: Arc<Land>, place: (f64, f64), way: i32) -> Self {
        let net = RoadNet::new(&land);
        let start = net
            .nearest(place.0, place.1, 1500., None)
            .map_or(SpawnPad { x: place.0, z: place.1, yaw: 0. }, |on| net.pad(on.road, (on.s / ROAD_STEP) as usize, way));
        let (roaming, mut sim) = Roaming::new(land.clone(), start, Supply::Background);
        sim.add_truck(TRUCK, None);
        let now = moment(&sim);
        Self { sim, land, roaming, clock: FixedClock::new(sim::MAX_CATCH_UP_STEPS), before: now, now }
    }

    pub fn truck(&self) -> &Truck {
        &self.sim.trucks[0]
    }

    /// Exactly one tick.
    pub fn step(&mut self, input: ControlInput) {
        self.sim.begin_step(&[(TRUCK, input)]);
        let p = self.truck().position(&self.sim.physics);
        if let Some((dx, dz)) = self.roaming.follow(&mut self.sim, p.x, p.z) {
            let SimWorld { trucks, physics, .. } = &mut self.sim;
            trucks[0].rebase(physics, dx, dz);
        }
        self.sim.finish_step();
        self.before = self.now;
        self.now = moment(&self.sim);
    }

    /// Lets time pass. `each` is asked for the controls of every tick, and whether to put the truck back on the road.
    pub fn advance(&mut self, dt: f64, mut each: impl FnMut() -> (ControlInput, bool)) {
        for _ in 0..self.clock.owe(dt) {
            let (input, recover) = each();
            if recover {
                self.recover();
            }
            self.step(input);
        }
    }

    /// Stands the truck on the nearest road, facing the way it was going.
    pub fn recover(&mut self) {
        let land = self.land.clone();
        let net = RoadNet::new(&land);
        let nose = self.now.turn * Vec3::Z;
        let pad = net.nearest(self.now.at.x, self.now.at.z, 250., None).map(|on| {
            let line = &land.roads[on.road];
            let i = ((on.s / ROAD_STEP).round() as usize).min(line.count - 1);
            let pad = net.pad(on.road, i, if nose.x * line.hx[i] + nose.z * line.hz[i] < 0. { -1 } else { 1 });
            SpawnPad { x: pad.x - self.sim.origin.0, z: pad.z - self.sim.origin.1, yaw: pad.yaw }
        });
        let SimWorld { trucks, map, physics, .. } = &mut self.sim;
        trucks[0].recover(map, physics, pad);
        self.now = moment(&self.sim);
        self.before = self.now;
    }

    /// Between the last two ticks, where the picture is.
    pub fn shown(&self) -> (DVec3, Quat, [[f32; 3]; 4]) {
        let (a, b, t) = (&self.before, &self.now, self.clock.alpha());
        let wheels = std::array::from_fn(|i| {
            let (a, b) = (&a.pose.wheels[i], &b.pose.wheels[i]);
            let mix = |a: f64, b: f64| (a + (b - a) * t) as f32;
            [(STATIC_LENGTH as f32) - mix(a.suspension_length, b.suspension_length), mix(a.steer, b.steer), mix(a.spin, b.spin)]
        });
        (a.at.lerp(b.at, t), a.turn.slerp(b.turn, t as f32), wheels)
    }

    pub fn at(&self) -> DVec3 {
        self.now.at
    }
    pub fn turn(&self) -> Quat {
        self.now.turn
    }
    pub fn braking(&self) -> (bool, bool) {
        (self.now.pose.braking, self.now.pose.reversing)
    }
    /// Metres each second along the nose.
    pub fn speed(&self) -> f32 {
        self.truck().forward_speed(&self.sim.physics) as f32
    }
    pub fn velocity(&self) -> Vec3 {
        let v = self.truck().linvel(&self.sim.physics);
        Vec3::new(v.x as f32, v.y as f32, v.z as f32)
    }
    pub fn to_world(&self, p: world::Vec3) -> DVec3 {
        DVec3::new(p.x + self.sim.origin.0, p.y, p.z + self.sim.origin.1)
    }
}

pub fn wheel_places() -> [[f32; 2]; 4] {
    WHEEL_POSITIONS.map(|p| [p.x as f32, p.z as f32])
}

impl Surroundings for Drive {
    fn cast(&self, from: DVec3, toward: Vec3, far: f64) -> f64 {
        let o = self.sim.origin;
        self.sim.cast_static(world::Vec3::new(from.x - o.0, from.y, from.z - o.1), world::Vec3::new(toward.x.into(), toward.y.into(), toward.z.into()), far)
    }
    fn floor(&self, x: f64, z: f64) -> (f64, f64) {
        let (x, z) = (x - self.sim.origin.0, z - self.sim.origin.1);
        (self.sim.map.height_at(x, z), self.sim.map.water_level_at(x, z))
    }
}

/// Follows a road, for tests and measurements that have to be the same every time.
pub struct Pilot {
    /// Points along the way, every `ROAD_STEP` metres.
    way: Vec<(f64, f64)>,
    next: usize,
    pub pace: f32,
}

impl Pilot {
    pub fn new(land: &Land, from: (f64, f64), to: (f64, f64), pace: f32) -> Option<Self> {
        let net = RoadNet::new(land);
        let sample = |p: (f64, f64)| net.nearest(p.0, p.1, 1500., None).map(|on| world::RoadSample { road: on.road, sample: (on.s / ROAD_STEP) as usize });
        let legs = net.route(sample(from)?, sample(to)?)?;
        let mut way = vec![];
        for leg in legs {
            let line = &land.roads[leg.road];
            let forward = leg.to >= leg.from;
            let side = f64::from(line.median[leg.from] + if line.data.kind[leg.from] as u8 > 3 { 0. } else { 1.6 }) * if forward { -1. } else { 1. };
            let mut push = |i: usize| {
                let (hx, hz) = (f64::from(line.hx[i]), f64::from(line.hz[i]));
                // Traffic keeps left in India.
                way.push((line.x[i] - hz * side, line.z[i] + hx * side));
            };
            if forward {
                (leg.from..=leg.to).for_each(&mut push);
            } else {
                (leg.to..=leg.from).rev().for_each(&mut push);
            }
        }
        Some(Self { way, next: 0, pace })
    }

    /// Metres that are left, roughly.
    pub fn left(&self) -> f64 {
        (self.way.len() - self.next) as f64 * ROAD_STEP
    }
    pub fn heading(&self) -> (f64, f64) {
        let (a, b) = (self.way[0], self.way[8.min(self.way.len() - 1)]);
        (b.0 - a.0, b.1 - a.1)
    }

    pub fn steer(&mut self, drive: &Drive) -> ControlInput {
        let at = drive.at();
        let off = |p: &(f64, f64)| (p.0 - at.x).hypot(p.1 - at.z);
        while self.next + 1 < self.way.len() && off(&self.way[self.next + 1]) <= off(&self.way[self.next]) {
            self.next += 1;
        }
        let speed = drive.speed();
        let look = 5. + f64::from(speed.max(0.)) * 0.55;
        let ahead = self.way[self.next..].iter().find(|p| off(p) > look).unwrap_or(&self.way[self.way.len() - 1]);
        let to = drive.turn().inverse() * Vec3::new((ahead.0 - at.x) as f32, 0., (ahead.1 - at.z) as f32);
        // The circle through the point ahead, turned into a share of full lock.
        let mut steer = (2.6 * 2. * to.x / to.length_squared().max(1.)).atan() / 0.55;
        // At speed the tyres run wide, so what is off to the side counts more.
        let near = self.way[self.next];
        let aside = (drive.turn().inverse() * Vec3::new((near.0 - at.x) as f32, 0., (near.1 - at.z) as f32)).x;
        steer = steer * (1. + speed.max(0.).powi(2) * 0.0035) + aside * 0.06;
        // Slow down for the sharpest bend within reach of the brakes.
        let mut pace = self.pace;
        for k in (0..18).map(|k| self.next + k * 2) {
            let Some(w) = self.way.get(k..k + 5) else { break };
            let turn = ((w[4].0 - w[2].0).atan2(w[4].1 - w[2].1) - (w[2].0 - w[0].0).atan2(w[2].1 - w[0].1)).sin().abs();
            pace = pace.min((2.6 * 2. * ROAD_STEP / turn.max(1e-3)).sqrt() as f32 + (k - self.next) as f32 * 0.22);
        }
        let need = (pace - speed) * 0.5;
        ControlInput { throttle: need.clamp(0., 1.).into(), brake: if need < -0.4 { (-need * 0.5).clamp(0., 1.).into() } else { 0. }, steer: steer.clamp(-1., 1.).into(), handbrake: false, low_range: false }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub const KULLU: (f64, f64) = (-1372., -13992.);
    pub const MANALI: (f64, f64) = (-170., -19266.);

    fn land() -> Arc<Land> {
        static LAND: std::sync::OnceLock<Arc<Land>> = std::sync::OnceLock::new();
        LAND.get_or_init(|| Arc::new(Land::load(include_bytes!("../../../assets/himachal.world")).unwrap())).clone()
    }

    #[test]
    fn a_parked_truck_rests_on_its_springs() {
        let mut d = Drive::new(land(), KULLU, 1);
        let parked = ControlInput { handbrake: true, ..sim::NEUTRAL_INPUT };
        for _ in 0..180 {
            d.step(parked);
        }
        let rest = d.at();
        for _ in 0..60 {
            d.step(parked);
        }
        assert!(d.at().distance(rest) < 0.05, "it creeps {}", d.at().distance(rest));
        assert!(d.truck().wheels.iter().all(|w| w.contact && (0.2..0.5).contains(&w.suspension_length)));
        assert!((d.turn() * Vec3::Y).y > 0.97);
    }

    #[test]
    fn a_wall_stops_the_truck() {
        let mut d = Drive::new(land(), KULLU, 1);
        // Straight on at full throttle leaves the road and meets a barrier, a house or a bank before long.
        let mut fastest = 0f32;
        let mut jolt = 0f32;
        let mut last = d.velocity();
        for _ in 0..1500 {
            d.step(ControlInput { throttle: 1., steer: 0.25, ..sim::NEUTRAL_INPUT });
            fastest = fastest.max(d.speed());
            jolt = jolt.max((d.velocity() - last).length());
            last = d.velocity();
            assert!(d.at().is_finite());
        }
        assert!(fastest > 4. && jolt > 1., "fastest {fastest}, hardest jolt {jolt}");
    }

    #[test]
    fn the_road_from_kullu_to_manali_can_be_driven() {
        let land = land();
        let mut pilot = Pilot::new(&land, KULLU, MANALI, 14.).expect("a route");
        let (hx, hz) = pilot.heading();
        let mut d = Drive::new(land.clone(), KULLU, 1);
        if d.turn().mul_vec3(Vec3::Z).dot(Vec3::new(hx as f32, 0., hz as f32)) < 0. {
            d = Drive::new(land.clone(), KULLU, -1);
        }
        let (mut worst, mut still, mut stuck) = (1f32, 0, 0);
        let whole = pilot.left();
        for tick in 0..60 * 900 {
            let c = pilot.steer(&d);
            d.step(c);
            let y = d.turn().mul_vec3(Vec3::Y).y;
            worst = worst.min(y);
            still = if d.speed().abs() < 0.4 { still + 1 } else { 0 };
            if still == 240 {
                println!("stuck at {:.0} {:.0} with {:.0} m to go", d.at().x, d.at().z, pilot.left());
                stuck += 1;
                still = 0;
                d.recover();
            }
            // Wheels neither sink nor float: the shown road is the one they touch.
            if tick % 30 == 0 && d.truck().wheels.iter().all(|w| w.contact) {
                for w in &d.truck().wheels {
                    let g = d.sim.map.height_at(w.point.x, w.point.z);
                    assert!(w.point.y - g > -0.12, "a wheel is {:.2} m in the ground", g - w.point.y);
                }
            }
            if pilot.left() < 30. {
                println!("{whole:.0} m in {:.0} s, most tilted {worst:.2}, stuck {stuck}", tick as f32 / 60.);
                assert!(stuck == 0 && worst > 0.6);
                return;
            }
        }
        panic!("{:.0} of {whole:.0} m are left, stuck {stuck}, at {}", pilot.left(), d.at());
    }
}
