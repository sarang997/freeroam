//! One truck on the roads of Himachal: the window of physics around it, stepped 60 times a second, and what the picture
//! needs from it in world coordinates.
use crate::cabin::Cabin;
use crate::camera::Surroundings;
use crate::life::Wayside;
use glam::{DVec3, Quat, Vec3};
use render::traffic::{Car, WHEELS};
use sim::{leads_into, ControlInput, FixedClock, Gaze, JourneyWeather, Mode, RoadRobot, RoadTraffic, Roaming, SimWorld, Supply, Truck, TruckPose, STATIC_LENGTH, WHEEL_POSITIONS};
use std::sync::Arc;
use world::{smoothstep, tunnels_of, Land, OpenTunnel, RoadNet, SpawnPad, REAL_HEIGHT, ROAD_STEP};

const TRUCK: &str = "0";

/// Where the truck is at the end of a tick, in the world.
#[derive(Clone, Copy)]
struct Moment {
    at: DVec3,
    turn: Quat,
    pose: TruckPose,
}

/// Where one of the other vehicles is at the end of a tick.
#[derive(Clone, Copy, Debug, Default)]
struct Spot {
    at: DVec3,
    turn: Quat,
    jumps: u32,
}

pub struct Drive {
    pub sim: SimWorld,
    pub damage: sim::Damage,
    /// Everyone else on the road, once it has been opened to them.
    pub flow: Option<RoadTraffic>,
    /// Those on foot and the hills above the road, once somebody has let them in.
    pub wayside: Option<Wayside>,
    /// Hour of the day, for those who keep to it.
    pub hour: f32,
    /// What the sky does to the roads here.
    pub weather: JourneyWeather,
    /// Whether the player sounds the horn.
    pub horn: bool,
    /// The key, the lamps and the indicators.
    pub cabin: Cabin,
    /// The brake holds a truck that stands with its engine off.
    pub parked: bool,
    /// Goes up when all of the traffic has been put somewhere at once.
    pub cuts: u32,
    gathered: (f64, f64),
    spots: [Vec<Spot>; 2],
    pub land: Arc<Land>,
    roaming: Roaming,
    tunnels: Vec<OpenTunnel>,
    /// Those that are open, as a list that is used over and over.
    near: Vec<OpenTunnel>,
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
        Self { sim, damage: Default::default(), flow: None, wayside: None, weather: JourneyWeather::new(100, 12.), hour: 12., horn: false, cabin: Cabin::default(), parked: false, cuts: 0, gathered: (0., 0.), spots: Default::default(), tunnels: tunnels_of(&land.roads), near: vec![], land, roaming, clock: FixedClock::new(sim::MAX_CATCH_UP_STEPS), before: now, now }
    }

    /// Lets other vehicles onto the roads.
    pub fn open_road(&mut self, hour: f32) {
        self.reopen_road(hour, None)
    }
    pub fn reopen_road(&mut self, hour: f32, old: Option<sim::fuel::Network>) {
        let mut flow = RoadTraffic::new(self.land.clone(), &mut self.sim);
        if let Some(mut n) = old {
            n.sale = None;
            n.nearby = None;
            flow.fuel = n;
        }
        flow.varied_drivers = true;
        flow.wheel_physics = true;
        flow.bus_service = (5.5..21.).contains(&hour);
        flow.set_traffic_hour(hour.into());
        flow.bustle = bustle(hour.into(), self.now.at.y);
        self.flow = Some(flow);
        self.gather();
    }

    /// Lets animals and people onto the roads that have been opened, and rocks come down on them. The same seed meets the
    /// same ones.
    pub fn enliven(&mut self, seed: i32, hour: f32) {
        let Some(flow) = &mut self.flow else { return };
        self.hour = hour;
        self.wayside = Some(Wayside::new(self.land.clone(), flow, &mut self.sim, seed, hour.into(), self.now.at, &self.weather));
    }

    /// Has rocks come down ahead of the truck. False if no hill there is steep enough.
    pub fn slide(&mut self) -> bool {
        match (&mut self.wayside, &mut self.flow) {
            (Some(side), Some(flow)) => side.slide(&mut self.sim, flow),
            _ => false,
        }
    }

    /// Fills the roads around the place that is looked at.
    fn gather(&mut self) {
        let Some(flow) = &mut self.flow else { return };
        let (x, z) = flow.focus.unwrap_or((self.now.at.x, self.now.at.z));
        flow.settle(&mut self.sim, x, z);
        if let Some(side) = &mut self.wayside {
            side.hospitality.settle(&mut self.sim, flow, self.hour.into(), self.weather.now.rain, self.weather.now.snow);
        }
        self.gathered = (x, z);
        self.cuts += 1;
        self.note_spots();
        self.spots[0] = self.spots[1].clone();
    }

    /// Tells drivers what the hour and the weather are like, and where somebody looks from. `focus` is where the free
    /// camera is. `slippery` runs from 0 to 1.
    pub fn attend(&mut self, hour: f32, slippery: f32, focus: Option<(f64, f64)>, gaze: Gaze) {
        let altitude = self.land.height_at(gaze.eye.x, gaze.eye.z, &[]);
        self.hour = hour;
        let Some(flow) = &mut self.flow else { return };
        flow.set_traffic_hour(hour.into());
        flow.bustle = bustle(hour.into(), altitude);
        flow.grip = 1. - 0.45 * f64::from(slippery);
        flow.bus_service = (5.5..21.).contains(&hour);
        flow.focus = focus;
        flow.gaze = Some(gaze);
        let (x, z) = focus.unwrap_or((self.now.at.x, self.now.at.z));
        if (x - self.gathered.0).hypot(z - self.gathered.1) > 400. {
            self.gather();
        }
        self.gathered = (x, z);
    }

    fn note_spots(&mut self) {
        self.spots.swap(0, 1);
        let (Some(flow), (ox, oz)) = (&self.flow, self.sim.origin) else { return };
        self.spots[1].clear();
        self.spots[1].extend(flow.vehicles.iter().map(|v| Spot { at: DVec3::new(v.position.x + ox, v.position.y, v.position.z + oz), turn: quat(v.rotation), jumps: v.jumps }));
    }

    /// Everyone else on the road as the picture needs them, between the last two ticks. `eye` is where it is taken from.
    pub fn others(&self, eye: DVec3, out: &mut Vec<Car>) {
        out.clear();
        let Some(flow) = &self.flow else { return };
        let t = self.clock.alpha();
        for (i, v) in flow.vehicles.iter().enumerate() {
            let (a, b) = (&self.spots[0][i], &self.spots[1][i]);
            let (at, turn) = if a.jumps == b.jumps { (a.at.lerp(b.at, t), a.turn.slerp(b.turn, t as f32)) } else { (b.at, b.turn) };
            let loose = v.mode() == Mode::Loose;
            let mut car = Car {
                here: v.here,
                tanker:v.tanker,
                name: v.name as usize,
                boarding: v.halt.filter(|h| h.arrived && h.visit.is_none() && v.name as usize == 0 && !loose)
                    .map(|h| (v.road, (h.s / world::ROAD_STEP).round() as usize, v.dir)),
                at,
                turn,
                speed: if v.shunt == 0. { v.speed() } else { v.shunt } as f32,
                acceleration: v.acceleration as f32,
                jumps: v.jumps,
                struck: loose,
                silent: v.silent(),
                flash: v.flash as f32,
                signal: v.signal(),
                size: [v.kind.width, v.kind.height, v.kind.length].map(|v| v as f32),
                wheelbase: v.kind.wheelbase as f32,
                ground: if v.ride.active { v.ride.travel } else { [0.; 6] },
                physical_steer: v.ride.active.then_some(v.ride.steer),
                dents: v.ride.damage.0,
            };
            // Each wheel follows the ground that the player's own wheels feel, while it is near enough to be seen.
            let (x, z) = (at.x - self.sim.origin.0, at.z - self.sim.origin.1);
            // The graded pump bays are planar and the parked pose already follows their slope.
            if v.here && !loose && !v.ride.active && !(car.silent && v.service.is_some()) && at.distance_squared(eye) < 140. * 140. && x.abs().max(z.abs()) < 180. {
                for (up, place) in car.ground.iter_mut().zip(WHEELS[car.name].places) {
                    let p = turn * Vec3::new(place[0], 0., place[1]);
                    let off = self.sim.map.height_at(x + f64::from(p.x), z + f64::from(p.z)) - at.y - f64::from(p.y);
                    // On a bridge the ground is far below.
                    *up = if off.abs() < 0.3 { (off as f32).clamp(-0.12, 0.12) } else { 0. };
                }
            }
            out.push(car);
        }
    }

    pub fn truck(&self) -> &Truck {
        &self.sim.trucks[0]
    }

    /// Exactly one tick.
    pub fn step(&mut self, mut input: ControlInput) {
        if self.truck().fuel.litres<=0. {self.cabin.engine=crate::cabin::Engine::Off;}
        let running = self.cabin.running();
        if running {
            let speed=self.speed() as f64;
            let truck=&mut self.sim.trucks[0];
            let load=truck.throttle()*(0.55+truck.rpm()/4800.);
            truck.fuel.burn(speed,load,sim::STEP_SECONDS);
        }
        self.parked = !running && (self.parked || self.speed().abs() < 0.5);
        input.handbrake |= self.parked;
        self.sim.trucks[0].running = running;
        self.sim.begin_step(&[(TRUCK, input)]);
        if let Some(flow) = &mut self.flow {
            if self.cabin.engine != crate::cabin::Engine::Off { flow.fuel.sale = None; }
            if self.horn && self.sim.tick % 15 == 0 {
                flow.hear(self.now.at.x, self.now.at.z);
            }
            flow.drive(&mut self.sim);
        }
        if self.sim.tick % 12 == 0 {
            // The hill over a tunnel is solid ground, unless the truck is on the road that runs through it.
            let at = self.now.at;
            self.near.clear();
            self.near.extend(self.tunnels.iter().filter(|t| leads_into(&self.land, t, at.x, at.y, at.z)));
            self.roaming.set_open(&mut self.sim, &self.near, false);
        }
        let p = self.truck().position(&self.sim.physics);
        if let Some((dx, dz)) = self.roaming.follow(&mut self.sim, p.x, p.z) {
            let SimWorld { trucks, physics, .. } = &mut self.sim;
            trucks[0].rebase(physics, dx, dz);
            if let Some(flow) = &mut self.flow {
                flow.rebase(&mut self.sim, dx, dz);
            }
            if let Some(side) = &mut self.wayside {
                side.rebase(&mut self.sim, dx, dz);
            }
        }
        if let (Some(side), Some(flow)) = (&mut self.wayside, &mut self.flow) {
            side.step(&mut self.sim, flow, &self.weather, self.hour.into(), self.horn);
        }
        self.sim.finish_step();
        self.damage.observe(&self.sim.physics, self.sim.trucks[0].body);
        if let Some(flow) = &mut self.flow {
            flow.after_step(&mut self.sim);
            if let Some(side) = &mut self.wayside {
                side.after_step(&mut self.sim);
            }
        }
        self.note_spots();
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
        if let (Some(flow), Some(p)) = (&mut self.flow, pad) {
            let (ox, oz) = self.sim.origin;
            flow.make_way(&mut self.sim, p.x + ox, p.z + oz, 9.);
        }
        let SimWorld { trucks, map, physics, .. } = &mut self.sim;
        trucks[0].recover(map, physics, pad);
        if trucks[0].fuel.litres<=0. {trucks[0].fuel.litres=5.;}
        self.damage = Default::default();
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

    /// How far the picture is between the last two ticks, 0 to 1.
    pub fn between(&self) -> f64 {
        self.clock.alpha()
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
    /// Whether low range would help: hard on the pedal in high range, off the tarmac, nose up and hardly moving.
    pub fn labours(&self) -> bool {
        let truck = self.truck();
        let q = truck.rotation(&self.sim.physics);
        let nose = 2. * (q.y * q.z - q.w * q.x);
        !truck.is_low_range() && nose > 0.17 && truck.throttle() > 0.5 && self.speed().abs() < 3. && truck.wheels.iter().all(|w| w.surface != world::Surface::Tarmac)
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

/// How busy an hour is, from 0 to 1. Roads empty after dark, and nobody crosses the high passes at night.
fn bustle(hour: f64, y: f64) -> f64 {
    let awake = smoothstep(4.5, 8., hour) * smoothstep(23.5, 20., hour);
    (0.3 + 0.7 * awake) * (1. - 0.7 * (1. - awake) * smoothstep(2600., 3300., y * REAL_HEIGHT))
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
    /// Takes over where there is traffic to mind.
    robot: RoadRobot,
    minds: bool,
}

impl Pilot {
    pub fn new(land: &Arc<Land>, from: (f64, f64), to: (f64, f64), pace: f32) -> Option<Self> {
        let net = RoadNet::new(land);
        let sample = |p: (f64, f64)| net.nearest(p.0, p.1, 1500., None).map(|on| world::RoadSample { road: on.road, sample: (on.s / ROAD_STEP) as usize });
        let legs = net.route(sample(from)?, sample(to)?)?;
        let robot = RoadRobot::with(land.clone(), legs.clone(), pace.into(), 3.4);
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
        Some(Self { way, next: 0, pace, robot, minds: false })
    }

    /// Metres that are left, roughly.
    pub fn left(&self) -> f64 {
        if self.minds { self.robot.left() } else { (self.way.len() - self.next) as f64 * ROAD_STEP }
    }
    pub fn heading(&self) -> (f64, f64) {
        let (a, b) = (self.way[0], self.way[8.min(self.way.len() - 1)]);
        (b.0 - a.0, b.1 - a.1)
    }

    pub fn steer(&mut self, drive: &Drive) -> ControlInput {
        if let Some(flow) = &drive.flow {
            self.minds = true;
            return self.robot.drive(&drive.sim, Some(flow));
        }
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
        LAND.get_or_init(|| Arc::new(Land::load(include_bytes!("../../../assets/himachal.world")).unwrap().enliven())).clone()
    }

    #[test]
    fn fuel_run_balances_the_queue_delivery_player_sale_and_recovery() {
        let land = Arc::new(Land::load(include_bytes!("../../../assets/himachal.world")).unwrap().enliven().with_stations());
        let (id, &a) = land.stations.iter().enumerate().filter(|(_, a)| a.lanes == 3).min_by_key(|(_, a)| (a.x - KULLU.0).hypot(a.z - KULLU.1) as u32).unwrap();
        let p = a.at(-45., -2.);
        let mut d = Drive::new(land, (p.x, p.z), a.way);
        d.open_road(10.);
        let flow = d.flow.as_mut().unwrap();
        assert!(flow.vehicles.iter().filter(|v| v.service.is_some_and(|s| s.id == id && s.lane == 0)).count() >= 2);
        let initial = flow.fuel.stock[id].bins.iter().map(|r| r.litres).sum::<f64>();
        d.cabin.engine = crate::cabin::Engine::Off;
        for _ in 0..60 * 160 {
            d.step(sim::NEUTRAL_INPUT);
        }
        let f = d.flow.as_ref().unwrap();
        let stock = &f.fuel.stock[id];
        assert!(stock.sold > 30.);
        assert_eq!(f.fuel.delivered, 1);
        assert!((stock.delivered - 3500.).abs() < 1e-6);
        let remain = stock.bins.iter().map(|r| r.litres).sum::<f64>();
        assert!((initial + stock.delivered - stock.sold - remain).abs() < 1e-6);

        // Test the real player, including the moving physics origin and the parking brake.
        let p = a.at(0., a.lane(1));
        let SimWorld { trucks, map, physics, origin, .. } = &mut d.sim;
        trucks[0].place_at(map, physics, SpawnPad { x: p.x - origin.0, z: p.z - origin.1, yaw: a.hx.atan2(a.hz) });
        for _ in 0..120 {
            d.step(sim::NEUTRAL_INPUT);
        }
        let before = d.truck().fuel.litres;
        let net = &mut d.flow.as_mut().unwrap().fuel;
        assert_eq!(net.nearby, Some((id, 1)));
        net.request(10.);
        for _ in 0..720 {
            d.step(sim::NEUTRAL_INPUT);
        }
        assert!(d.flow.as_ref().unwrap().fuel.sale.unwrap().done);
        assert!((d.truck().fuel.litres - before - 10.).abs() < 1e-6);
        d.cabin.work(crate::input::Action::Engine);
        d.step(sim::NEUTRAL_INPUT);
        assert!(d.flow.as_ref().unwrap().fuel.sale.is_none());
        d.sim.trucks[0].fuel.litres = 0.;
        d.cabin.engine = crate::cabin::Engine::Running;
        d.step(sim::NEUTRAL_INPUT);
        assert!(d.cabin.engine == crate::cabin::Engine::Off);
        d.recover();
        assert_eq!(d.truck().fuel.litres, 5.);
        d.recover();
        assert_eq!(d.truck().fuel.litres, 5.);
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

    #[test]
    fn walkers_and_fallen_rocks_do_not_close_the_road() {
        let land = land();
        let mut pilot = Pilot::new(&land, KULLU, MANALI, 9.).expect("a route");
        let (hx, hz) = pilot.heading();
        let mut d = Drive::new(land.clone(), KULLU, 1);
        if d.turn().mul_vec3(Vec3::Z).dot(Vec3::new(hx as f32, 0., hz as f32)) < 0. {
            d = Drive::new(land.clone(), KULLU, -1);
        }
        d.open_road(10.);
        d.enliven(100, 10.);
        let on = RoadNet::new(&land).nearest(d.at().x, d.at().z, 14., None).unwrap();
        let line = &land.roads[on.road];
        let i = (on.s / ROAD_STEP) as usize;
        let way = if f64::from(line.hx[i]) * hx + f64::from(line.hz[i]) * hz < 0. { -1 } else { 1 };
        let flock = d.wayside.as_mut().unwrap().wayfarers.place(&d.sim, sim::GroupName::Flock, on.road, on.s + f64::from(way) * 60., way, None);
        assert!(flock.is_some());
        let whole = pilot.left();
        let (mut heard, mut slides, mut longest, mut still) = ([0; 15], 0, 0, 0);
        for tick in 0..60 * 200 {
            let c = pilot.steer(&d);
            // Whoever is held up sounds the horn.
            d.horn = still > 60 && still % 90 < 30;
            if tick % 1800 == 1200 {
                slides += i32::from(d.slide());
            }
            d.step(c);
            still = if d.speed().abs() < 0.6 { still + 1 } else { 0 };
            longest = longest.max(still);
            for h in d.wayside.as_mut().unwrap().heard.drain(..) {
                heard[h.kind as usize] += 1;
            }
            assert!(d.at().is_finite());
        }
        println!("{:.0} m driven, {slides} rockfalls, longest halt {:.1} s, heard {heard:?}", whole - pilot.left(), longest as f32 / 60.);
        assert!(heard[sim::HappeningKind::Sheep as usize] + heard[sim::HappeningKind::Goat as usize] > 0, "a flock is not silent");
        assert!(whole - pilot.left() > 700. && longest < 60 * 40);
    }

    fn towards(at: DVec3, forward: Vec3) -> Gaze {
        let v = |p: DVec3| world::Vec3 { x: p.x, y: p.y, z: p.z };
        Gaze { eye: v(at), forward: v(forward.as_dvec3().normalize()), edge: 0.6 }
    }

    /// Seconds of work of this thread, which other programs do not disturb.
    fn worked() -> f64 {
        unsafe extern "C" {
            fn clock_gettime_nsec_np(id: u32) -> u64;
        }
        // SAFETY: 16 is CLOCK_THREAD_CPUTIME_ID, and the call only returns a number.
        unsafe { clock_gettime_nsec_np(16) as f64 / 1e9 }
    }

    /// Watches who comes and goes, and returns how many did and how near the nearest was that could be seen.
    fn watch(d: &Drive, before: &mut Vec<Car>, now: &mut Vec<Car>, gaze: &Gaze) -> (usize, f64) {
        let eye = DVec3::new(gaze.eye.x, gaze.eye.y, gaze.eye.z);
        d.others(eye, now);
        let (mut changes, mut nearest) = (0, f64::MAX);
        for (a, b) in before.iter().zip(now.iter()).filter(|(a, b)| a.here != b.here || a.jumps != b.jumps) {
            changes += 1;
            for c in [a, b].into_iter().filter(|c| c.here && !gaze.misses(&d.land, c.at.x, c.at.y, c.at.z)) {
                nearest = nearest.min(c.at.distance(eye));
            }
        }
        std::mem::swap(before, now);
        (changes, nearest)
    }

    #[test]
    fn traffic_shares_the_road_with_the_truck() {
        let land = land();
        let mut pilot = Pilot::new(&land, KULLU, MANALI, 14.).expect("a route");
        let (hx, hz) = pilot.heading();
        let mut d = Drive::new(land.clone(), KULLU, 1);
        if d.turn().mul_vec3(Vec3::Z).dot(Vec3::new(hx as f32, 0., hz as f32)) < 0. {
            d = Drive::new(land.clone(), KULLU, -1);
        }
        d.open_road(11.);
        let (mut before, mut now) = (vec![], vec![]);
        let (mut changes, mut nearest, mut hits, mut far, mut around) = (0, f64::MAX, 0, 0., 0);
        let mut costs = vec![];
        let ticks = 60 * 150;
        for _ in 0..ticks {
            let c = pilot.steer(&d);
            let forward = d.turn() * Vec3::Z;
            let gaze = towards(d.at() - forward.as_dvec3() * 6.4 + DVec3::Y * 2.3, forward);
            let begun = worked();
            d.attend(11., 0., None, gaze);
            d.step(c);
            costs.push((worked() - begun) * 1000.);
            let (n, near) = watch(&d, &mut before, &mut now, &gaze);
            (changes, nearest) = (changes + n, nearest.min(near));
            around += before.iter().filter(|c| c.here).count();
            hits += before.iter().filter(|c| c.here && c.struck).count();
            far += f64::from(d.speed()) / 60.;
        }
        costs.sort_by(f64::total_cmp);
        let at = |part: f64| costs[(costs.len() as f64 * part) as usize];
        println!("{far:.0} m among {} vehicles; {changes} came or went, nearest in view {nearest:.0} m; {hits} ticks with a struck one; step p50 {:.2} p99 {:.2} worst {:.2} ms", around / ticks, at(0.5), at(0.99), at(0.9999));
        assert!(far > 500. && around / ticks > 15 && changes > 10);
        assert!(nearest > 500., "somebody came or went {nearest:.0} m away");
        assert_eq!(hits, 0);
    }

    #[test]
    fn ramming_hurts_both() {
        let land = land();
        let mut pilot = Pilot::new(&land, KULLU, MANALI, 19.).expect("a route");
        let (hx, hz) = pilot.heading();
        let mut d = Drive::new(land.clone(), KULLU, 1);
        if d.turn().mul_vec3(Vec3::Z).dot(Vec3::new(hx as f32, 0., hz as f32)) < 0. {
            d = Drive::new(land.clone(), KULLU, -1);
        }
        // A repeatable impact into a stationary jeep. Relying on a random
        // overtake made this a glancing blow whenever acceleration changed.
        let at = d.at();
        let on = RoadNet::new(&land).nearest(at.x, at.z, 10., Some(at.y)).unwrap();
        let i = (on.s / ROAD_STEP).round() as usize;
        let line = &land.roads[on.road];
        let dir = if hx * f64::from(line.hx[i]) + hz * f64::from(line.hz[i]) > 0. { 1 } else { -1 };
        let mut flow = RoadTraffic::new(land.clone(), &mut d.sim);
        flow.bustle = 0.;
        flow.wheel_physics = true;
        let jeep = flow.vehicles.iter_mut().find(|v| v.name == sim::VehicleName::Jeep).unwrap();
        jeep.road = on.road;
        jeep.dir = dir;
        jeep.along = on.s + 42. * f64::from(dir);
        jeep.out = on.aside * f64::from(dir);
        jeep.here = true;
        jeep.broken = true;
        jeep.enter(&mut d.sim.physics, Mode::Lane);
        d.flow = Some(flow);
        let (mut jolt, mut struck, mut pushed) = (0f32, None, 0f64);
        for tick in 0..60 * 90 {
            // Someone who looks at nothing but the road.
            let c = pilot.robot.drive(&d.sim, None);
            let last = d.velocity();
            d.step(c);
            assert!(d.at().is_finite());
            let Some(flow) = &d.flow else { unreachable!() };
            let hit = flow.vehicles.iter().position(|v| v.here && v.mode() == Mode::Loose);
            if struck.is_none() {
                jolt = jolt.max((d.velocity() - last).length());
                struck = hit.map(|i| (i, tick, d.spots[0][i].at));
            }
            if let Some((i, since, at)) = struck {
                jolt = jolt.max((d.velocity() - last).length());
                pushed = pushed.max(d.spots[1][i].at.distance(at));
                if tick > since + 120 {
                    break;
                }
            }
        }
        println!("ramming: {struck:?}, jolt {jolt:.2} m/s in a tick, pushed {pushed:.2} m");
        assert!(struck.is_some() && jolt > 0.5 && pushed > 0.3);
        let jeep = &d.flow.as_ref().unwrap().vehicles[struck.unwrap().0];
        println!("jeep {:?}, truck {:?}", jeep.ride.damage, d.damage);
        assert!(jeep.ride.damage.0.iter().any(|p| p[3].abs() > 0.01));
        assert!(d.damage.0.iter().any(|p| p[3].abs() > 0.01));
        d.recover();
        assert_eq!(d.damage.0, [[0.;4];2]);
    }

    #[test]
    fn a_local_bus_calls_boards_and_leaves_on_the_correct_side() {
        let land = land();
        let mut d = Drive::new(land.clone(), KULLU, 1);
        d.open_road(11.);
        let stop = world::sites_of(&land).all.iter().filter(|s| s.kind == world::SiteKind::Shelter)
            .min_by_key(|s| (s.x - KULLU.0).hypot(s.z - KULLU.1) as i64).unwrap();
        let key = (stop.road.unwrap(), stop.sample, stop.side);
        let eye = DVec3::new(stop.x, stop.y + 5., stop.z);
        let mut cars = vec![];
        let mut call = None;
        for tick in 0..60 * 50 {
            d.attend(11., 0., Some((eye.x, eye.z)), towards(eye, Vec3::NEG_Z));
            d.step(ControlInput { handbrake: true, ..sim::NEUTRAL_INPUT });
            d.others(eye, &mut cars);
            if let Some((i, bus)) = cars.iter().enumerate().find(|(_, c)| c.here && c.boarding == Some(key)) {
                assert!(bus.speed < 0.65 && bus.at.distance(eye) < 12.);
                call.get_or_insert((i, bus.jumps, tick));
            } else if let Some((i, jumps, start)) = call {
                let bus = &cars[i];
                assert_eq!(bus.jumps, jumps);
                if bus.speed > 1. && bus.here {
                    assert!(tick-start >= 6*60);
                    return;
                }
            }
        }
        panic!("the local service failed to arrive and leave: {call:?}");
    }

    #[test]
    fn traffic_follows_the_free_camera() {
        let land = land();
        let mut d = Drive::new(land.clone(), KULLU, 1);
        d.open_road(11.);
        let (mut before, mut now) = (vec![], vec![]);
        let (mut changes, mut nearest, mut least) = (0, f64::MAX, usize::MAX);
        let mut costs = vec![];
        let way = DVec3::new(MANALI.0 - KULLU.0, 0., MANALI.1 - KULLU.1).normalize();
        for tick in 0..60 * 60 {
            let mut eye = DVec3::new(KULLU.0, 0., KULLU.1) + way * (f64::from(tick) * 45. / 60.);
            eye.y = land.height_at(eye.x, eye.z, &[]) + 90.;
            let gaze = towards(eye, (way.as_vec3() - Vec3::Y * 0.25).normalize());
            let begun = worked();
            d.attend(11., 0., Some((eye.x, eye.z)), gaze);
            d.step(ControlInput { handbrake: true, ..sim::NEUTRAL_INPUT });
            costs.push((worked() - begun) * 1000.);
            let (n, near) = watch(&d, &mut before, &mut now, &gaze);
            (changes, nearest) = (changes + n, nearest.min(near));
            if tick > 300 {
                least = least.min(before.iter().filter(|c| c.here).count());
            }
        }
        costs.sort_by(f64::total_cmp);
        let at = |part: f64| costs[(costs.len() as f64 * part) as usize];
        println!("flying: {changes} came or went, nearest in view {nearest:.0} m, at least {least} around; step p50 {:.2} p99 {:.2} worst {:.2} ms", at(0.5), at(0.99), at(0.9999));
        assert!(least > 8 && changes > 20);
        assert!(nearest > 500., "somebody came or went {nearest:.0} m away");
    }
}
