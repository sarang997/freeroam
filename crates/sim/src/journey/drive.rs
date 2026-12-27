//! Everything that a drive across Himachal needs, stepped in the right order.
use std::sync::Arc;

use world::{js_round, smoothstep, tunnels_of, Built, Land, OpenTunnel, RoadNet, SpawnPad, REAL_HEIGHT, ROAD_STEP};

use super::happenings::Happenings;
use super::road_traffic::RoadTraffic;
use super::roaming::{Roaming, Supply};
use super::rockfall::Rockfall;
use super::wayfarers::Wayfarers;
use super::weather::JourneyWeather;
use crate::controls::ControlInput;
use crate::truck::Truck;
use crate::world::SimWorld;

/// Metres from a tunnel mouth at which the way inside is opened.
const MOUTH: f64 = 150.0;
/// Ticks between looks at the sky.
const GLANCE: u32 = 6;
/// Whether a truck is on the road through a tunnel, inside or shortly before it, and needs it to be open.
pub fn leads_into(land: &Land, t: &OpenTunnel, x: f64, y: f64, z: f64) -> bool {
    let line = &land.roads[t.road];
    (t.from.saturating_sub(36)..=(t.to + 36).min(line.count - 1)).step_by(2).any(|i| {
        let reach = if i < t.from || i > t.to { 14.0 } else { MOUTH / 3.0 };
        (line.x[i] - x).abs() < reach && (line.z[i] - z).abs() < reach && (line.y[i] - y).abs() < 5.0
    })
}

/// The name of the player's truck in the physics world.
const TRUCK: &str = "0";

#[derive(Clone, Copy, Debug)]
pub struct JourneyOptions {
    /// Hour of the day at which it starts.
    pub hour: f64,
    /// Any number. Each has weather of its own.
    pub seed: i32,
    pub supply: Supply,
}

impl Default for JourneyOptions {
    fn default() -> Self {
        Self { hour: 8.0, seed: 100, supply: Supply::Background }
    }
}

/// A drive across the whole of Himachal: the window of physics around the truck, the road and everyone on it, and the sky.
pub struct Journey {
    pub sim: SimWorld,
    pub roaming: Roaming,
    pub flow: RoadTraffic,
    pub weather: JourneyWeather,
    /// What can be heard of the world around the truck.
    pub happenings: Happenings,
    /// Animals and people on foot.
    pub wayfarers: Wayfarers,
    /// Rocks that come down on the hill roads.
    pub rockfall: Rockfall,
    land: Arc<Land>,
    tunnels: Vec<OpenTunnel>,
    /// Tunnels to open, as a list that is used over and over.
    near: Vec<OpenTunnel>,
}

impl Journey {
    pub fn new(land: Arc<Land>, start: SpawnPad, JourneyOptions { hour, seed, supply }: JourneyOptions) -> Self {
        let tunnels = tunnels_of(&land.roads);
        let (roaming, mut sim) = Roaming::new(land.clone(), start, supply);
        sim.add_truck(TRUCK, None);
        let weather = JourneyWeather::new(seed, hour);
        let flow = RoadTraffic::new(land.clone(), &mut sim);
        let rockfall = Rockfall::new(land.clone(), &mut sim, seed);
        let wayfarers = Wayfarers::new(land.clone(), &flow, &mut sim, seed);
        let near = Vec::with_capacity(tunnels.len());
        let mut journey = Self { sim, roaming, flow, weather, happenings: Happenings::new(), wayfarers, rockfall, land, tunnels, near };
        journey.glance(0.0);
        journey.flow.settle(&mut journey.sim, start.x, start.z);
        journey.wayfarers.settle(&journey.sim, start.x, start.z, hour);
        journey
    }

    pub fn truck(&self) -> &Truck {
        &self.sim.trucks[0]
    }

    pub fn land(&self) -> &Arc<Land> {
        &self.land
    }

    /// Advances exactly one tick. Gives how far everything has been moved, if the window followed the truck: whoever
    /// remembers positions has to add this to them.
    pub fn step(&mut self, input: ControlInput, horn: bool) -> Option<(f64, f64)> {
        let tick = self.sim.tick;
        if horn && tick % 15 == 0 {
            let (x, _, z) = self.whereabouts();
            self.flow.hear(x, z);
        }
        self.sim.begin_step(&[(TRUCK, input)]);
        self.flow.drive(&mut self.sim);
        if tick % 12 == 0 {
            self.open_tunnels();
        }
        if tick % GLANCE == 0 {
            self.glance(f64::from(GLANCE) / 60.0);
        }
        let p = self.truck().position(&self.sim.physics);
        let shift = self.roaming.follow(&mut self.sim, p.x, p.z);
        self.rebase(shift);
        self.wayfarers.step(&mut self.sim, &mut self.flow, &mut self.happenings, self.weather.hour(), horn);
        let (p, v) = (self.truck().position(&self.sim.physics), self.truck().linvel(&self.sim.physics));
        self.rockfall.step(&mut self.sim, &mut self.flow, &self.weather, &mut self.happenings, p, v);
        self.sim.finish_step();
        self.flow.after_step(&mut self.sim);
        self.rockfall.after_step(&mut self.sim, &mut self.happenings);
        shift
    }

    /// Sets off from somewhere else, given in world coordinates, and at another hour if one is given.
    pub fn travel(&mut self, pad: SpawnPad, hour: Option<f64>) {
        self.rockfall.clear(&mut self.sim, &mut self.flow);
        self.roaming.set_open(&mut self.sim, &[], true);
        let shift = self.roaming.jump(&mut self.sim, pad.x, pad.z);
        self.rebase(shift);
        let local = self.local(pad);
        let SimWorld { trucks, map, physics, .. } = &mut self.sim;
        trucks[0].reset(map, physics, local, 0);
        if let Some(hour) = hour {
            self.weather.hours = hour;
        }
        self.weather.reset();
        self.glance(0.0);
        self.flow.settle(&mut self.sim, pad.x, pad.z);
        self.wayfarers.settle(&self.sim, pad.x, pad.z, self.weather.hour());
    }

    /// Stands the truck on the nearest road, facing the way it was going, or where it last stood safely if there is none.
    pub fn recover(&mut self) {
        let (x, _, z) = self.whereabouts();
        let land = self.land.clone();
        let net = RoadNet::new(&land);
        let pad = net.nearest(x, z, 120.0, None).map(|on| {
            let line = &land.roads[on.road];
            let i = (js_round(on.s / ROAD_STEP) as usize).min(line.count - 1);
            let yaw = self.truck().safe_pose().yaw;
            let pad = net.pad(on.road, i, if yaw.sin() * f64::from(line.hx[i]) + yaw.cos() * f64::from(line.hz[i]) < 0.0 { -1 } else { 1 });
            let (lx, lz) = (pad.x - self.sim.origin.0, pad.z - self.sim.origin.1);
            let shift = self.roaming.follow(&mut self.sim, lx, lz);
            self.rebase(shift);
            self.local(pad)
        });
        let SimWorld { trucks, map, physics, .. } = &mut self.sim;
        trucks[0].recover(map, physics, pad);
    }

    /// A place in the world, as the window has it.
    fn local(&self, pad: SpawnPad) -> SpawnPad {
        SpawnPad { x: pad.x - self.sim.origin.0, z: pad.z - self.sim.origin.1, yaw: pad.yaw }
    }

    /// Where the truck is in the world.
    fn whereabouts(&self) -> (f64, f64, f64) {
        let p = self.truck().position(&self.sim.physics);
        (p.x + self.sim.origin.0, p.y, p.z + self.sim.origin.1)
    }

    /// Moves everything along with a window that has moved.
    fn rebase(&mut self, shift: Option<(f64, f64)>) {
        let Some((dx, dz)) = shift else { return };
        let SimWorld { trucks, physics, .. } = &mut self.sim;
        trucks[0].rebase(physics, dx, dz);
        self.flow.rebase(&mut self.sim, dx, dz);
        self.wayfarers.rebase(&mut self.sim, dx, dz);
        self.rockfall.rebase(&mut self.sim, dx, dz);
    }

    /// The hill over a tunnel is solid ground, unless the truck is on the road that runs through it.
    fn open_tunnels(&mut self) {
        let (x, y, z) = self.whereabouts();
        let land = &self.land;
        self.near.clear();
        self.near.extend(self.tunnels.iter().filter(|t| leads_into(land, t, x, y, z)));
        self.roaming.set_open(&mut self.sim, &self.near, false);
        let on = if self.near.is_empty() { None } else { RoadNet::new(land).nearest(x, z, 12.0, Some(y)) };
        self.weather.sheltered = on.is_some_and(|on| land.roads[on.road].built[js_round(on.s / ROAD_STEP) as usize] == Built::Tunnel);
    }

    /// Lets time and weather pass, and tells everyone on the road what to make of it.
    fn glance(&mut self, dt: f64) {
        let (x, y, z) = self.whereabouts();
        let weather = &mut self.weather;
        weather.altitude = y * REAL_HEIGHT;
        weather.advance(dt, x, y, z);
        self.flow.grip = weather.grip();
        self.sim.feel = Some(weather.road_feel());
        // Roads empty after dark, and nobody crosses the high passes at night.
        let hour = weather.hour();
        let awake = smoothstep(4.5, 8.0, hour) * smoothstep(23.5, 20.0, hour);
        self.flow.bustle = (0.3 + 0.7 * awake) * (1.0 - 0.7 * (1.0 - awake) * smoothstep(2600.0, 3300.0, weather.altitude));
    }
}
