//! Everything that is on show, whether in a window or for a measurement: the land, the truck and the light.
use crate::camera::ChaseCamera;
use crate::drive::{wheel_places, Drive, Pilot};
use crate::fly::{Fly, Wish};
use crate::input::Input;
use crate::life::{self, Around, Flocks, Hearths, Showers};
use crate::light::{Eye, Lighting, Nightly};
use crate::opening::{Aside, Opening, View};
use crate::sound::Scene;
use glam::{DVec2, DVec3, Quat, Vec3};
use sim::{ControlInput, Gaze};
use render::air::{AirLayer, Puff, SprayWheel, WheelSpray};
use render::birds::BirdLayer;
use render::ground::{FarMap, GroundLayer, Study};
use render::land::LandLayer;
use render::life::LifeLayer;
use render::people::PeopleLayer;
use render::bores::BoreLayer;
use render::town::TownLayer;
use render::traffic::{Car, DistantLayer, TrafficLayer, Watch};
use render::truck::{Pose, TruckLayer};
use render::{caster_at, sun_at, Air, Camera, FrameState, Gpu, Headlamps, Layer, Night, Renderer, Settings, Shade};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use world::{Land, PlaceKind, RoadNet, REAL_HEIGHT, ROAD_STEP};

/// Metres between samples of both shade maps, and how far the player may be from their middle.
const SHADE_STEPS: [f64; 2] = [12., 64.];
const SHADE_SLACK: [f64; 2] = [900., 6000.];
/// Pictures of plants and houses are painted once and kept in these.
const PLANTS: &str = "plants.bin";
const TOWN: &str = "town.bin";

/// The places on the number keys, in Atlas's order.
pub const SPOTS: [&str; 8] = ["Manali", "Rohtang La", "Kullu", "Malana", "Kaza", "Jalori Pass", "Chandratal", "Delhi"];

/// The trucks to choose from: the first of this engine, then the four of the original.
pub const TRUCKS: [(&str, [u8; 3]); 5] = [("Rowan", [168, 53, 40]), ("Deodar", [35, 89, 91]), ("Rust", [156, 63, 39]), ("Mustard", [192, 138, 44]), ("Limestone", [185, 179, 162])];

/// The colour as light rather than as a screen has it.
fn paint_of(truck: usize) -> Vec3 {
    Vec3::from(TRUCKS[truck.min(TRUCKS.len() - 1)].1.map(|v| (f32::from(v) / 255.).powf(2.2)))
}

/// What the panels can change about the weather.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sky {
    pub clouds: f32,
    pub haze: f32,
    /// Fog on the floor of the valley.
    pub mist: f32,
    /// Real metres above which snow lies.
    pub snow: f32,
    pub wind: f32,
    /// Water left on roads, walls and roofs by rain.
    pub wet: f32,
    /// How hard it rains, or snows above the snow line.
    pub rain: f32,
}

impl Sky {
    /// Atlas's four kinds of weather.
    pub const CLEAR: Self = Self { clouds: 0.15, haze: 0.35, mist: 0., snow: 4150., wind: 0.2, wet: 0., rain: 0. };
    pub const VALLEY: Self = Self { clouds: 0.38, haze: 0.82, mist: 0.19, snow: 3900., wind: 0.3, wet: 0., rain: 0. };
    pub const MIST: Self = Self { clouds: 0.51, haze: 0.94, mist: 0.72, snow: 3900., wind: 0.45, wet: 0., rain: 0. };
    pub const WINTER: Self = Self { clouds: 0.39, haze: 0.92, mist: 0.31, snow: 1860., wind: 0.6, wet: 0., rain: 0. };
    /// A shower in the hills.
    pub const RAIN: Self = Self { clouds: 0.86, haze: 0.8, mist: 0.36, snow: 3900., wind: 0.45, wet: 0., rain: 0.7 };
}

/// A view that can be returned to.
#[derive(Clone)]
pub struct Bookmark {
    fly: Fly,
    hour: f32,
    sky: Sky,
}

/// Keeps the shade of mountains and the light of villages up to date, away from the thread that draws.
struct Shader {
    map: Arc<FarMap>,
    land: Arc<Land>,
    /// Middle of what is on the card, or being made, and where its light came from.
    at: [Option<(DVec2, Vec3)>; 2],
    /// The light of windows around each middle.
    windows: [Option<(DVec2, Arc<Vec<u8>>)>; 2],
    shown: Shade,
    busy: bool,
    outbox: Sender<Shaded>,
    inbox: Receiver<Shaded>,
}

/// Map, middle, what goes onto the card, and the light of windows in it.
type Shaded = (usize, DVec2, Vec<u8>, Arc<Vec<u8>>);

impl Shader {
    fn new(map: Arc<FarMap>, land: Arc<Land>) -> Self {
        let (outbox, inbox) = channel();
        Self { map, land, at: [None; 2], windows: [None, None], shown: Shade::default(), busy: false, outbox, inbox }
    }

    fn make(map: &FarMap, land: &Land, windows: Option<Arc<Vec<u8>>>, layer: usize, middle: DVec2, sun: Vec3) -> Shaded {
        let step = SHADE_STEPS[layer];
        let windows = windows.unwrap_or_else(|| Arc::new(FarMap::windows(land, middle, step)));
        let mut data = map.shade(middle, step, [sun, sun]);
        data.chunks_exact_mut(4).zip(windows.iter()).for_each(|(texel, light)| texel[3] = *light);
        (layer, middle, data, windows)
    }

    fn show(&mut self, renderer: &Renderer, (layer, middle, data, windows): Shaded) {
        renderer.write_shade(layer as u32, &data);
        self.shown.middle[layer] = middle;
        self.windows[layer] = Some((middle, windows));
    }

    /// `sun` is the direction toward the sun, or by night the moon.
    fn update(&mut self, renderer: &Renderer, eye: DVec3, sun: Vec3, wait: bool) -> Shade {
        while let Ok(made) = self.inbox.try_recv() {
            self.show(renderer, made);
            self.busy = false;
        }
        let eye = DVec2::new(eye.x, eye.z);
        for (layer, slack) in SHADE_SLACK.into_iter().enumerate() {
            // The sun moves by so much in two and a half minutes.
            let good = self.at[layer].is_some_and(|(m, s)| (m - eye).abs().max_element() < slack && s.distance(sun) < 0.0105);
            if good || (self.busy && !wait) {
                continue;
            }
            let stays = self.at[layer].filter(|(m, _)| (*m - eye).abs().max_element() < slack);
            let middle = stays.map_or((eye / 64.).round() * 64., |s| s.0);
            self.at[layer] = Some((middle, sun));
            let windows = self.windows[layer].as_ref().filter(|w| w.0 == middle).map(|w| w.1.clone());
            if wait {
                let made = Self::make(&self.map, &self.land, windows, layer, middle, sun);
                self.show(renderer, made);
            } else {
                self.busy = true;
                let (map, land, outbox) = (self.map.clone(), self.land.clone(), self.outbox.clone());
                std::thread::spawn(move || {
                    let _ = outbox.send(Self::make(&map, &land, windows, layer, middle, sun));
                });
            }
        }
        self.shown.step = SHADE_STEPS;
        self.shown
    }
}

pub struct Stage {
    pub renderer: Renderer,
    pub drive: Drive,
    pub camera: ChaseCamera,
    /// The free camera, while it is in use.
    pub fly: Option<Fly>,
    /// The view of the mountains that the game begins with, and the way down from there.
    pub opening: Option<Opening>,
    /// The view that has drawn back from the truck because the game is paused. Nothing moves until it is back.
    aside: Option<Aside>,
    /// The truck stands with its handbrake on until somebody presses a pedal for the first time.
    unattended: bool,
    pub hour: f32,
    pub sky: Sky,
    pub lighting: Lighting,
    pub nightly: Nightly,
    pupil: Eye,
    /// Where the last picture was taken from, and when.
    seen_from: (DVec3, f32),
    /// Height of the fog, which follows the floor of the valley.
    deck: f32,
    pub study: Study,
    /// Whether trees, houses and roadworks are drawn.
    pub things_shown: bool,
    pub traffic_shown: bool,
    /// Whether animals, people and falling rocks are drawn. They are there either way.
    pub life_shown: bool,
    /// People at the dhabas, with their lamps and their smoke.
    pub guests_shown: bool,
    /// Whether hills are open where a road runs through them.
    pub tunnels_shown: bool,
    pub flocks: Flocks,
    /// Weather that comes and goes by itself.
    pub showers: Showers,
    /// Number of the truck that the player drives.
    pub chosen: usize,
    /// Goes up whenever the truck has been put somewhere.
    pub moved: u32,
    ground: GroundLayer,
    things: LandLayer,
    town: TownLayer,
    bores: BoreLayer,
    /// How far the truck is in the dark of a tunnel, for its lamps.
    under: f32,
    truck: TruckLayer,
    traffic: TrafficLayer,
    distant: DistantLayer,
    life: LifeLayer,
    people: PeopleLayer,
    hearths: Hearths,
    /// The last roadside place that was visited, in order.
    called: usize,
    fuel_stop: Option<usize>,
    birds: BirdLayer,
    /// Hard knocks of each rock that have raised dust.
    knocks: [u32; sim::ROCKS],
    /// Thunder on its way: when it arrives, from where, and how far that is. And the one that has just arrived.
    thunder: Vec<(f64, DVec3, f32)>,
    rolling: Option<(DVec3, f32)>,
    cars: Vec<Car>,
    dust: AirLayer,
    spray: WheelSpray,
    shader: Shader,
    time: f64,
    /// Time of the last picture.
    drawn: f64,
    dirt: f32,
    /// What the hands did last, and whether they want to go somewhere.
    hands: ControlInput,
    pedal: bool,
}

/// Where a place is that has a name.
pub fn place_of(land: &Land, name: &str) -> Option<(f64, f64)> {
    land.data.places.iter().find(|p| p.name.eq_ignore_ascii_case(name)).map(|p| (p.x, p.z))
}

impl Stage {
    pub fn new(gpu: Gpu, format: wgpu::TextureFormat, settings: Settings, from: &str, to: &str, hour: f32) -> anyhow::Result<Self> {
        let renderer = Renderer::new(gpu, format, settings)?;
        let land = Arc::new(Land::load(include_bytes!("../../../assets/himachal.world"))?.enliven().with_stations());
        let place = |name: &str| place_of(&land, name).ok_or_else(|| anyhow::anyhow!("there is no place called {name}"));
        let (from, to) = (place(from)?, place(to)?);
        let ground = GroundLayer::new(&renderer.core, land.clone());
        let things = LandLayer::new(&renderer.core, land.clone(), &ground.scans, &crate::kept_in(PLANTS));
        let town = TownLayer::new(&renderer.core, land.clone(), &crate::kept_in(TOWN));
        let bores = BoreLayer::new(&renderer.core, &land);
        let truck = TruckLayer::new(&renderer.core)?;
        let traffic = TrafficLayer::new(&renderer.core, &land)?;
        let dust = AirLayer::new(&renderer.core);
        let mut drive = Drive::new(land.clone(), from, 1);
        // The nose points to where the road leads.
        if let Some(p) = Pilot::new(&land, from, to, 1.) {
            let (x, z) = p.heading();
            if (drive.turn() * Vec3::Z).dot(Vec3::new(x as f32, 0., z as f32)) < 0. {
                drive = Drive::new(land.clone(), from, -1);
            }
        }
        let distant = DistantLayer::new(&renderer.core, land.clone());
        let life = LifeLayer::new(&renderer.core, &life::rock_shapes())?;
        let birds = BirdLayer::new(&renderer.core);
        let people = PeopleLayer::new(&renderer.core);
        let flocks = Flocks::new(land.clone());
        let shader = Shader::new(ground.map.clone(), land.clone());
        let mut stage = Self { renderer, drive, camera: ChaseCamera::default(), fly: None, opening: None, aside: None, unattended: false, hour, sky: Sky::VALLEY, lighting: Lighting::default(), nightly: Nightly::default(), pupil: Eye::default(), seen_from: (DVec3::ZERO, hour), deck: 0., study: Study::Land, things_shown: true, traffic_shown: true, life_shown: true, guests_shown: true, tunnels_shown: true, flocks, showers: Showers::default(), chosen: 0, moved: 0, ground, things, town, bores, under: 0., truck, traffic, distant, life, people, hearths: Hearths::default(), called: 0, fuel_stop: None, birds, knocks: [0; sim::ROCKS], thunder: vec![], rolling: None, cars: vec![], dust, spray: WheelSpray::default(), shader, time: 0., drawn: 0., dirt: 0.25, hands: ControlInput { throttle: 0., brake: 0., steer: 0., handbrake: false, low_range: false }, pedal: false };
        stage.drive.open_road(hour);
        stage.drive.enliven(100, hour);
        stage.settle();
        Ok(stage)
    }

    /// The night sky as it shows from a place: towns nearby outshine it, and thin air clears it.
    fn night(&self, eye: DVec3) -> Night {
        let height = ((eye.y * REAL_HEIGHT - 300.) / 3900.).clamp(0., 1.);
        let glow: f64 = self
            .drive
            .land
            .data
            .places
            .iter()
            .map(|p| {
                let (light, reach) = match p.kind {
                    PlaceKind::City => (1.4, 5500.),
                    PlaceKind::Town => (0.62, 1900.),
                    PlaceKind::Village => (0.1, 800.),
                    PlaceKind::Sight | PlaceKind::Pass => return 0.,
                };
                light / (1. + DVec2::new(p.x - eye.x, p.z - eye.z).length_squared() / (reach * reach))
            })
            .sum();
        // The towns high up are small.
        let n = self.nightly;
        Night { stars: n.stars, milky_way: n.milky_way, moon: n.moon, phase: n.phase, glow: (glow * (1. - 0.75 * height)).min(1.) as f32, height: height as f32 }
    }

    /// Has everything around the truck ready at once.
    pub fn settle(&mut self) {
        let (at, turn, _) = self.drive.shown();
        self.camera.snap(at, turn, &self.drive);
        self.ground.settle(&self.renderer.core, self.camera.eye);
        self.things.settle(&self.renderer.core, self.camera.eye);
        self.town.settle(&self.renderer.core, self.camera.eye);
        let sun = caster_at(self.hour, &self.night(at));
        self.shader.update(&self.renderer, at, sun, true);
        self.drive.weather.reset();
        self.mind_birds(self.camera.eye, None, 0., true);
    }

    /// Patches of ground in the picture and outside of it.
    pub fn patches(&self) -> (usize, usize) {
        self.ground.drawn()
    }

    /// Near plants, blocks and far trees that are kept.
    pub fn standing(&self) -> (u32, u32, u32) {
        self.things.resident()
    }

    /// Vehicles on the road, and those in the picture.
    pub fn vehicles(&self) -> (usize, usize) {
        (self.cars.iter().filter(|c| c.here).count(), self.traffic.seen)
    }

    pub fn cars(&self) -> &[Car] {
        &self.cars
    }

    /// Metres to a vehicle that the camera has in clear view.
    pub fn visible(&self, at: DVec3) -> Option<f64> {
        let gaze = self.drive.flow.as_ref()?.gaze?;
        (!gaze.misses(&self.drive.land, at.x, at.y, at.z)).then(|| at.distance(DVec3::new(gaze.eye.x, gaze.eye.y, gaze.eye.z)))
    }

    pub fn missing(&self) -> usize {
        self.ground.resident().1
    }

    /// Lets time pass under the player's hands.
    pub fn advance(&mut self, dt: f64, input: &mut Input) {
        let mut recovered = false;
        self.hush();
        self.drive.horn = input.horn();
        self.unattended &= self.opening.is_some() || !input.sets_off();
        let left = self.unattended;
        let speed = self.drive.speed();
        self.drive.advance(dt, || {
            let recover = input.tick_recovery();
            recovered |= recover;
            self.hands = input.drive_tick(speed, recover);
            self.hands.handbrake |= left;
            (self.hands, recover)
        });
        self.pedal = input.pedal();
        self.follow(dt, recovered);
    }

    /// One tick under the hands of the test driver.
    pub fn follow_road(&mut self, pilot: &mut Pilot) {
        self.hush();
        let c = pilot.steer(&self.drive);
        self.drive.advance(1. / 60., || (c, false));
        (self.hands, self.pedal) = (c, false);
        self.follow(1. / 60., false);
    }

    /// Lets any part of a tick pass under given hands, for films that run slower than life.
    pub fn roll(&mut self, dt: f64, hands: ControlInput) {
        self.hush();
        self.drive.advance(dt, || (hands, false));
        (self.hands, self.pedal) = (hands, false);
        self.follow(dt, false);
    }

    /// Forgets what has been heard already.
    fn hush(&mut self) {
        if let Some(side) = &mut self.drive.wayside {
            side.heard.clear();
            side.hospitality.stirs.0.clear();
        }
    }

    fn follow(&mut self, dt: f64, jumped: bool) {
        self.time += dt;
        if let Some(opening) = &mut self.opening {
            // However long somebody looks at the mountains, it stays dry until well into the drive.
            self.showers.wave_off();
            if !opening.advance(dt) {
                self.opening = None;
            }
        }
        let (at, turn, wheels) = self.drive.shown();
        if jumped {
            self.moved += 1;
            self.camera.snap(at, turn, &self.drive);
        } else {
            self.camera.update(at, turn, self.drive.speed(), dt as f32, &self.drive);
        }
        let nose = turn * Vec3::Z;
        let started = self.drive.cabin.running();
        self.drive.cabin.update(dt as f32, by_lamplight(self.hour) || self.drive.weather.sheltered, nose.x.atan2(nose.z), self.hands.steer as f32, self.pedal);
        if self.drive.cabin.running() && !started {
            self.cough(at, turn);
        }
        self.camera.resting = self.drive.parked;
        let truck = self.drive.truck();
        let spun = std::array::from_fn::<_, 4, _>(|i| {
            let w = &truck.wheels[i];
            SprayWheel { contact: w.contact, surface: w.surface, slide: w.slide_speed as f32, at: self.drive.to_world(w.point) }
        });
        if jumped { self.ground.tracks.reset(); }
        self.ground.tracks.follow(&spun, dt as f32);
        let raised = self.dust.spray(&mut self.spray, &spun, self.drive.velocity(), dt as f32);
        self.dirt = (self.dirt + raised * 0.004 * dt as f32).min(0.8);
        let (braking, reversing) = self.drive.braking();
        let cabin = &self.drive.cabin;
        // Only the pedal lights the stop lamps, and only a running engine is in reverse.
        let braking = braking && (self.hands.brake > 0. || !(self.hands.handbrake || self.drive.parked));
        let turn = turn * Quat::from_rotation_z(cabin.rock());
        let s = cabin.shining();
        self.truck.pose = Some(Pose { at, turn, wheels, dents: self.drive.damage.0, places: wheel_places(), braking, reversing: reversing && cabin.running(), low: s.low, high: s.high, amber: s.amber, dust: self.dirt, paint: paint_of(self.chosen) });
    }

    /// What an old diesel blows out of its exhaust as it starts.
    fn cough(&mut self, at: DVec3, turn: Quat) {
        let place = |v: Vec3| at + (turn * v).as_dvec3();
        for k in 0..7 {
            let k = k as f32;
            self.dust.emit(Puff {
                at: place(Vec3::new(0.62, -0.18, -2.05 - k * 0.05)),
                velocity: turn * Vec3::new(0.15 * (k * 2.4).sin(), 0.25 + 0.05 * k, -1.7 + 0.2 * k),
                life: 1.1 + 0.12 * k,
                size: 0.42 + 0.05 * k,
                gravity: 0.,
                opacity: 0.15,
                colour: Vec3::splat(0.1),
            });
        }
    }

    /// Changes the truck, wherever it stands.
    pub fn choose(&mut self, truck: usize) {
        self.chosen = truck;
        if let Some(pose) = &mut self.truck.pose {
            pose.paint = paint_of(truck);
        }
    }

    /// Stands the truck on the road that is nearest to a place, with everything around it ready, and the player at its
    /// wheel. False if there is no road for a long way around.
    pub fn set_off(&mut self, x: f64, z: f64) -> bool {
        self.set_off_facing(x, z, 1)
    }

    /// The same, looking along the road for 1 and back for -1.
    pub fn set_off_facing(&mut self, x: f64, z: f64, way: i32) -> bool {
        let land = self.drive.land.clone();
        let net = RoadNet::new(&land);
        let Some(on) = [600., 3000., 15_000.].into_iter().find_map(|reach| net.nearest(x, z, reach, None)) else { return false };
        let pad = net.pad(on.road, (on.s / ROAD_STEP) as usize, way);
        let (cuts, weather) = (self.drive.cuts, self.drive.weather.clone());
        let stock=self.drive.flow.take().map(|f|f.fuel);
        let fuel=self.drive.truck().fuel;
        self.drive = Drive::new(land.clone(), (pad.x, pad.z), way);
        self.drive.sim.trucks[0].fuel=fuel;
        self.drive.cuts = cuts + 1;
        self.drive.weather = weather;
        self.fly = None;
        (self.unattended, self.aside) = (false, None);
        self.dirt = 0.25;
        self.spray = WheelSpray::default();
        self.ground.tracks.reset();
        self.moved += 1;
        self.follow(0., true);
        self.drive.reopen_road(self.hour,stock);
        self.drive.enliven(100 + self.moved as i32, self.hour);
        self.settle();
        true
    }

    /// Visit each station once per cycle, starting near Kullu.
    pub fn next_station(&mut self) {
        let land = self.drive.land.clone();
        let mut stops: Vec<_> = land.stations.iter().collect();
        if let Some(kullu) = land.data.places.iter().find(|p| p.name.eq_ignore_ascii_case("Kullu")) {
            stops.sort_by_key(|a| (a.x - kullu.x).hypot(a.z - kullu.z) as u32);
        }
        let k = self.fuel_stop.map_or(0, |k| k + 1) % stops.len().max(1);
        let Some(&a) = stops.get(k) else { return };
        self.fuel_stop = Some(k);
        let r = &land.roads[a.road];
        let i = (a.s / ROAD_STEP) as usize;
        let i = i.saturating_add_signed(-13 * a.way as isize);
        self.set_off_facing(r.x[i], r.z[i], a.way);
    }

    /// Stands the truck a little before a roadside place, on the side that it can turn in from.
    pub fn call_at(&mut self, e: &world::Establishment) -> bool {
        let line = &self.drive.land.roads[e.road];
        let i = e.sample.saturating_add_signed(-18 * e.side as isize).min(line.count - 1);
        let (x, z) = (line.x[i], line.z[i]);
        self.set_off_facing(x, z, e.side)
    }

    /// Goes to the next of the roadside places, which are few enough to go round. False on a land that has none.
    pub fn next_dhaba(&mut self) -> bool {
        let land = self.drive.land.clone();
        let places = world::establishments_of(&land);
        let Some(e) = places.get(self.called % places.len().max(1)) else { return false };
        self.called += 1;
        self.call_at(e)
    }

    /// Goes to a roadside place by its number from 1, or by part of its name or kind.
    pub fn dhaba(&mut self, which: &str) -> bool {
        let land = self.drive.land.clone();
        let which = which.to_lowercase();
        let named = |e: &world::Establishment| e.name.to_lowercase().contains(&which) || format!("{:?}", e.kind).to_lowercase().contains(&which);
        let places = world::establishments_of(&land);
        let k = which.parse::<usize>().ok().map(|n| n.wrapping_sub(1)).filter(|k| *k < places.len()).or_else(|| places.iter().position(named));
        k.is_some_and(|k| {
            self.called = k + 1;
            self.call_at(&places[k])
        })
    }

    /// Whether all four wheels are on the ground and the truck is upright.
    pub fn truck_stands(&self) -> bool {
        self.drive.truck().wheels.iter().all(|w| w.contact) && (self.drive.turn() * Vec3::Y).y > 0.9
    }

    /// Everything that the ears need to know. `handbrake` is what the hands do.
    pub fn scene(&self, handbrake: bool, dt: f32) -> Scene<'_> {
        let View { eye, forward, .. } = self.view();
        Scene { drive: &self.drive, cars: if self.traffic_shown { &self.cars } else { &[] }, eye, forward, flying: self.fly.is_some() || self.opening.is_some(), hour: self.hour, wind: (self.drive.weather.now.wind as f32).max(self.sky.wind), snow: self.sky.snow, rain: self.drive.weather.now.rain as f32, wet: self.wet(), handbrake, happenings: self.drive.wayside.as_ref().map_or(&[], |w| &w.heard), thunder: self.rolling, birds: self.flocks.shown.then_some(&self.flocks.birds), moved: self.moved, dt }
    }

    /// What the truck's own camera sees.
    fn behind(&self) -> View {
        View { eye: self.camera.eye, forward: self.camera.forward, fov: self.camera.fov }
    }

    /// Where the picture is taken from.
    pub fn view(&self) -> View {
        let at = self.drive.shown().0;
        match (&self.opening, &self.fly, &self.aside) {
            (Some(o), _, _) => o.view(at, self.behind()),
            (None, Some(f), _) => View { eye: f.eye, forward: f.forward(), fov: f.fov },
            (None, None, Some(a)) => a.view(at, self.behind()),
            (None, None, None) => self.behind(),
        }
    }

    /// Draws the view back from the truck while the game is paused, and in again afterwards.
    pub fn stand_aside(&mut self, paused: bool, dt: f64) {
        // Under a hill there is nowhere to go, and the free camera stays where the player has put it.
        let could = self.fly.is_none() && self.opening.is_none();
        if paused && could && self.aside.is_none() && !self.drive.weather.sheltered {
            self.aside = Some(Aside::new(self.drive.shown().0, self.behind(), |x, z| self.ground_at(x, z)));
        }
        if !could || self.aside.as_mut().is_some_and(|a| !a.advance(paused, dt)) {
            self.aside = None;
        }
    }

    /// How far the view has drawn back, from 0 to 1. None once it is with the truck.
    pub fn aside(&self) -> Option<f64> {
        self.aside.as_ref().map(Aside::gone)
    }

    /// Goes up to look at the mountains, and stays there until somebody starts.
    pub fn open(&mut self) {
        let opening = Opening::new(self.drive.shown().0, |x, z| self.ground_at(x, z));
        (self.opening, self.unattended) = (Some(opening), true);
        let eye = self.view().eye;
        self.ground.settle(&self.renderer.core, eye);
    }

    /// The player starts, which takes the view down to the truck. Once more, it is already there.
    pub fn start(&mut self) {
        let Some(mut opening) = self.opening.take() else { return };
        if !opening.waits() {
            return;
        }
        opening.start(self.drive.shown().0, self.behind(), |x, z| self.ground_at(x, z));
        self.opening = Some(opening);
    }

    /// Changes between the truck's camera and the free one, which starts at the same place.
    pub fn toggle_fly(&mut self) -> bool {
        self.fly = match self.fly {
            Some(_) => {
                let (at, turn, _) = self.drive.shown();
                self.camera.snap(at, turn, &self.drive);
                None
            }
            None => Some(Fly::new(self.camera.eye, self.camera.forward)),
        };
        self.fly.is_some()
    }

    /// The free camera, which starts where the truck's camera is.
    pub fn flying(&mut self) -> &mut Fly {
        let (eye, forward) = (self.camera.eye, self.camera.forward);
        self.fly.get_or_insert_with(|| Fly::new(eye, forward))
    }

    fn look_from(&mut self, eye: DVec3, yaw: f32, pitch: f32, fov: f32) {
        let fly = self.flying();
        let speed = fly.speed;
        *fly = Fly::new(eye, Vec3::NEG_Z);
        (fly.yaw, fly.pitch, fly.fov, fly.speed) = (yaw, pitch, fov, speed);
    }

    /// Points the free camera at something.
    pub fn look_at(&mut self, eye: DVec3, target: DVec3) {
        let to = (target - eye).as_vec3().normalize();
        self.look_from(eye, to.x.atan2(-to.z), to.y.asin(), 50.);
    }

    /// Height of the ground, or of a lake.
    pub fn ground_at(&self, x: f64, z: f64) -> f64 {
        let land = &self.drive.land;
        land.height_at(x, z, &[]).max(land.lake_at(x, z))
    }

    fn middle(&self) -> DVec2 {
        let b = &self.drive.land.bounds;
        DVec2::new(b.x0 + b.x1, b.z0 + b.z1) / 2.
    }

    /// Looks at a place the way Atlas did, by its number in the list of places.
    pub fn visit(&mut self, place: usize) -> bool {
        let Some(p) = self.drive.land.data.places.get(place) else { return false };
        let at = DVec2::new(p.x, p.z);
        let (yaw, lift, pitch) = match p.name.as_str() {
            "Manali" => (0.13, 225., -0.22),
            "Kullu" => (0.18, 235., -0.25),
            "Rohtang La" => (-0.42, 195., -0.23),
            "Kaza" => (-0.80, 295., -0.27),
            "Malana" => (-2.8, 245., -0.28),
            "Delhi" => (0.05, 1400., -0.7),
            _ => {
                let to = self.middle() - at;
                (if to.length() > 17_500. { to.x.atan2(-to.y) as f32 } else { 0. }, 265., -0.28)
            }
        };
        self.look_from(DVec3::new(at.x, self.ground_at(at.x, at.y) + lift, at.y), yaw, pitch, 57.);
        true
    }

    /// The place on a number key.
    pub fn spot(&self, spot: usize) -> Option<usize> {
        let name = SPOTS.get(spot)?;
        self.drive.land.data.places.iter().position(|p| p.name.eq_ignore_ascii_case(name))
    }

    /// The snowy ridge northwest of Manali, looking towards the rising sun.
    /// Only the camera moves. Returning to the truck keeps the light and season.
    pub fn winter_ridge(&mut self) {
        let Some(place) = self.spot(0) else { return };
        let manali = &self.drive.land.data.places[place];
        let (x, z) = (manali.x - 850., manali.z - 570.);
        self.hour = 6.78;
        self.sky = Sky::WINTER;
        self.showers.wave_off();
        self.study = Study::Land;
        self.things_shown = true;
        self.look_from(DVec3::new(x, self.ground_at(x, z) + 27., z), 1.05, -0.20, 57.);
    }

    /// View the nearest bus bay without moving the player.
    pub fn bus_stop(&mut self) {
        let eye = self.fly.as_ref().map_or(self.camera.eye, |fly| fly.eye);
        let shelters = world::sites_of(&self.drive.land).all.iter().filter(|s| s.kind == world::SiteKind::Shelter);
        let Some(site) = shelters.min_by(|a,b| {
            let distance = |x:f64,z:f64| (x-eye.x).hypot(z-eye.z);
            distance(a.x,a.z).total_cmp(&distance(b.x,b.z))
        }) else { return };
        let at = DVec3::new(site.x, site.y, site.z);
        let front = DVec3::new(site.hx, 0., site.hz);
        let along = DVec3::new(site.hz, 0., -site.hx);
        let mut camera = at + front * 2.65 + along * 11.35;
        camera.y = (at.y + 5.8).max(self.ground_at(camera.x, camera.z) + 1.9);
        self.look_at(camera, at + front * 2.10 + along * 1.45 + DVec3::Y * 1.25);
    }

    /// Low above the Beas, upstream of Manali.
    pub fn river(&mut self) {
        self.look_from(DVec3::new(-250., 403., -19642.), -0.53, -0.13, 63.);
        self.flying().speed = 25.;
    }

    pub fn overview(&mut self) {
        let at = self.middle();
        self.look_from(DVec3::new(at.x, 42_500., at.y), 0., -1.569, 76.);
    }

    pub fn jump(&mut self, x: f64, z: f64) {
        let yaw = self.flying().yaw;
        self.look_from(DVec3::new(x, self.ground_at(x, z) + 350., z), yaw, -0.36, 57.);
    }

    /// Atlas's flight from Kullu to Manali. `u` runs from 0 to 1.
    pub fn fly_valley(&mut self, u: f64) {
        let land = self.drive.land.clone();
        let place = |name: &str| land.data.places.iter().find(|p| p.name == name);
        let (Some(a), Some(b)) = (place("Kullu"), place("Manali")) else { return };
        let road = &land.data.roads[a.road];
        let sample = |u: f64| {
            let x = a.sample as f64 + u.clamp(0., 1.) * (b.sample as f64 - a.sample as f64);
            let i = (x.max(0.) as usize).min(road.x.len() - 2);
            let at = |i: usize| DVec2::new(road.x[i], road.z[i]);
            at(i).lerp(at(i + 1), x - i as f64)
        };
        // Several bends together, so that the view does not swing with every kink of the road.
        let track = |u: f64| (-4i32..=4).map(|i| sample(u + f64::from(i) * 0.004) * f64::from(5 - i.abs())).sum::<DVec2>() / 25.;
        let height = |p: DVec2| f64::from(self.ground.map.height(p));
        let p = track(u);
        let way = track(u + 0.085) - track(u - 0.04);
        let lift = (height(track(u - 0.016)) + height(track(u + 0.016)) + 2. * height(p)) * 0.25;
        self.look_from(DVec3::new(p.x, lift + 195., p.y), way.x.atan2(-way.y) as f32, -0.29, 57.);
    }

    pub fn bookmark(&self) -> Bookmark {
        let fly = self.fly.clone().unwrap_or_else(|| Fly::new(self.camera.eye, self.camera.forward));
        Bookmark { fly, hour: self.hour, sky: self.sky }
    }

    pub fn recall(&mut self, b: &Bookmark) {
        (self.fly, self.hour, self.sky) = (Some(b.fly.clone()), b.hour, b.sky);
    }

    pub fn glide(&mut self, wish: Wish, dt: f32) {
        if let Some(fly) = &mut self.fly {
            fly.update(wish, dt, &self.drive.land);
        }
    }

    /// Tells the other drivers about the player and the camera, and has the picture follow them. Gives what can be seen, and
    /// how much time has passed since the last picture. `near` is the view that they mind, `from` where the picture is taken.
    fn mind_traffic(&mut self, near: View, from: DVec3, aspect: f32) -> (Gaze, f32) {
        let View { eye, forward, fov } = near;
        let up = (fov.to_radians() / 2.).tan();
        // From the middle of the picture to its corners, and a little more for a camera that turns.
        let edge = f64::from((up.hypot(up * aspect)).atan() + 0.12).cos();
        let v = |p: DVec3| world::Vec3 { x: p.x, y: p.y, z: p.z };
        let gaze = Gaze { eye: v(eye), forward: v(forward.as_dvec3()), edge };
        let flying = self.fly.is_some();
        let wet = (1. - self.drive.weather.grip() as f32).max(0.2 * self.sky.wet) / 0.45;
        let slippery = ((self.drive.at().y * REAL_HEIGHT - f64::from(self.sky.snow)) / 300.).clamp(0., 0.7).max(wet.min(0.9).into()) as f32;
        self.drive.attend(self.hour, slippery, flying.then_some((eye.x, eye.z)), gaze);
        self.drive.others(from, &mut self.cars);
        let own = (!flying).then(|| self.drive.shown().0);
        let dt = (self.time - self.drawn).clamp(0., 0.1) as f32;
        self.drawn = self.time;
        self.traffic.follow(&self.cars, &Watch { eye: from, own, cuts: self.drive.cuts, now: self.time, dt }, &mut self.dust);
        (gaze, dt)
    }

    /// Water on the road, from rain or because the player wants it there.
    fn wet(&self) -> f32 {
        self.sky.wet.max(self.drive.weather.wet as f32)
    }

    /// Lets the weather go on, with whatever falls out of it.
    fn mind_weather(&mut self, eye: DVec3, forward: Vec3, dt: f32) {
        let flying = self.fly.is_some();
        let land = self.drive.land.clone();
        let at = self.drive.at();
        self.drive.weather.altitude = at.y * REAL_HEIGHT;
        self.drive.weather.sheltered = RoadNet::new(&land).nearest(at.x, at.z, 9., Some(at.y)).is_some_and(|on| {
            let road = &land.roads[on.road];
            road.built[((on.s / ROAD_STEP) as usize).min(road.count - 1)] == world::Built::Tunnel
        });
        let sky = self.sky;
        self.showers.blow(&mut self.drive.weather, life::Wish { rain: sky.rain, clouds: sky.clouds, wind: sky.wind, snow: sky.snow }, eye, dt);
        self.drive.sim.feel = life::feel(&self.drive.weather, sky.wet, sky.snow);
        let now = self.drive.weather.now;
        let dry = self.drive.weather.sheltered && !flying;
        self.dust.open += (f32::from(!dry) - self.dust.open) * (1. - (-6. * dt).exp());
        let height = |x: f64, z: f64| land.height_at(x, z, &[]).max(land.lake_at(x, z));
        self.dust.splash(now.rain as f32, eye, forward, height, dt);
        if let Some(stroke) = self.dust.lightning.update(now.thunder as f32, now.fog as f32, eye, height, dt) {
            self.thunder.push((self.time + f64::from(stroke.far / life::SOUND), stroke.at, stroke.far));
        }
        let time = self.time;
        self.rolling = self.thunder.iter().position(|t| t.0 <= time).map(|k| self.thunder.swap_remove(k)).map(|t| (t.1, t.2));
    }

    fn mind_birds(&mut self, eye: DVec3, gaze: Option<Gaze>, dt: f32, ready: bool) {
        let cars: &[Car] = if self.traffic_shown { &self.cars } else { &[] };
        let around = Around { eye, gaze, flying: self.fly.is_some(), cars, hour: self.hour, snow: self.sky.snow, thunder: self.rolling.is_some_and(|t| t.1 < 900.), dt };
        self.flocks.follow(&self.drive, &around, ready);
        self.flocks.show(&mut self.birds);
    }

    /// Looks at the nearest birds from a little way off. False if there are none.
    pub fn bird_watch(&mut self) -> bool {
        let eye = self.fly.as_ref().map_or(self.camera.eye, |f| f.eye);
        let Some((at, count)) = self.flocks.nearest(eye) else { return false };
        let back = (eye - at).as_vec3().with_y(0.).normalize_or(Vec3::Z).as_dvec3() * (6. + count as f64 * 0.2);
        // High enough to see over the edge of a roof.
        let mut from = at + back + DVec3::Y * back.length() * 0.6;
        from.y = from.y.max(self.ground_at(from.x, from.z) + 1.6);
        self.look_at(from, at);
        true
    }

    /// Birds and walkers around, and those in the picture.
    pub fn living(&self) -> ([usize; 2], [usize; 2]) {
        let walkers = self.life.walkers.iter().filter(|w| w.here).count();
        ([self.flocks.birds.count().0, self.birds.seen()], [walkers, self.life.seen()])
    }

    /// Shows these birds instead of those that live here, for pictures.
    pub fn pose_birds(&mut self, birds: &[sim::birds::Shown]) {
        self.flocks.shown = false;
        self.birds.birds.clear();
        self.birds.birds.extend(birds.iter().map(life::figure));
    }

    pub fn draw(&mut self, target: &wgpu::TextureView, size: [u32; 2], dt: f64) {
        let (at, turn, _) = self.drive.shown();
        let View { eye, forward, fov } = self.view();
        let focus = if self.fly.is_some() { eye } else { at };
        // Seen from the air at first, everything already goes on around the truck, so that it is there on arrival.
        let away = self.opening.is_some() || self.aside.is_some();
        let near = if away { self.behind() } else { View { eye, forward, fov } };
        let anchor = away.then_some(near.eye);
        (self.things.anchor, self.town.anchor) = (anchor, anchor);
        let (gaze, passed) = self.mind_traffic(near, eye, size[0] as f32 / size[1] as f32);
        self.mind_weather(near.eye, near.forward, passed);
        // Birds that are posed for a picture hold still.
        if self.flocks.shown {
            self.mind_birds(near.eye, Some(gaze), passed, false);
        }
        life::show(&self.drive, &mut self.life, &mut self.dust, &mut self.knocks, passed);
        self.hearths.shown = self.guests_shown;
        self.hearths.show(&self.drive, &mut self.people, &mut self.traffic.hoses, &mut self.town.lamps, &mut self.dust, near.eye, self.hour, passed);
        let shade = {
            let sun = caster_at(self.hour, &self.night(eye));
            self.shader.update(&self.renderer, focus, sun, false)
        };
        // Fog lies on the lowest ground around.
        let map = &self.ground.map;
        let floor = (0..121).map(|i| map.height(DVec2::new(near.eye.x + f64::from(i % 11 - 5) * 220., near.eye.z + f64::from(i / 11 - 5) * 220.))).fold(f32::MAX, f32::min) + 44.;
        self.deck = if (self.deck - floor).abs() > 150. { floor } else { self.deck + (floor - self.deck) * (dt as f32 * 0.8).min(1.) };
        let sky = self.sky;
        let dark = ((-0.1 - sun_at(self.hour).y) / 0.2).clamp(0., 1.);
        let weather = &self.drive.weather;
        let now = weather.now;
        // The mountains show themselves at first. Whatever the weather is comes in on the way down.
        let hidden = self.opening.as_ref().map_or(1., |o| o.down() as f32);
        let clear = |usual: f32, most: f32| usual.min(most) + (usual - usual.min(most)) * hidden;
        let air = Air {
            cloud: clear(sky.clouds.max(now.cloud as f32), 0.38),
            rain: now.rain as f32,
            snow: now.snow as f32,
            dust: clear(now.dust as f32, 0.),
            fog: clear(now.fog as f32, 0.),
            haze: clear(sky.haze + self.nightly.fog * dark * 0.7, 0.32),
            wind: sky.wind.max(now.wind as f32),
            wet: self.wet(),
            // At night cold air gathers on the floor of the valley.
            veil: clear((sky.mist * 0.35).max(now.veil as f32) + self.nightly.fog * dark * 0.55, 0.07),
            deck: self.deck,
            // Snow below the usual line has fallen lately, and lies on everything.
            fresh: ((3700. - sky.snow) / 500.).clamp(0., 1.).max(weather.fresh as f32),
            freeze: sky.snow / world::REAL_HEIGHT as f32,
            ..Air::default()
        };
        let shining = self.drive.cabin.shining();
        self.under += (f32::from(self.drive.weather.sheltered) - self.under) * (1. - (-3. * dt as f32).exp());
        let day = sun_at(self.hour).y;
        let jumped = eye.distance(self.seen_from.0) > 60. || (self.hour - self.seen_from.1).abs() > 0.25;
        self.seen_from = (eye, self.hour);
        let gain = self.pupil.look(self.renderer.seen(), ((0.1 - day) / 0.16).clamp(0., 1.), dt as f32, jumped);
        let light = self.lighting;
        let look = &mut self.renderer.core.settings.look;
        (look.contrast, look.saturation, look.warmth) = (light.contrast, light.saturation, light.warmth);
        let state = FrameState {
            camera: Camera { eye, forward, fov, ..Default::default() },
            focus,
            time: self.time,
            dt: dt as f32,
            hour: self.hour,
            air,
            headlamps: (shining.low > 0.004).then(|| Headlamps {
                at: at + (turn * Vec3::new(0., 0.45, 2.05)).as_dvec3(),
                toward: turn * Vec3::new(0., -0.05, 1.).normalize(),
                // By day the sun outshines them.
                power: shining.low * (1.15 - day * 4.).clamp(0.12, 1.).max(self.under),
                high: shining.high,
            }),
            exposure: 1.32 * light.exposure.exp2() * if light.adapts { gain } else { 1. },
            ambient: light.ambient,
            night: self.night(eye),
            flash: self.dust.lightning.flash,
            shade,
            bores: if self.tunnels_shown { self.bores.around(eye) } else { Default::default() },
        };
        self.bores.gaps(&state.bores, &mut self.ground.gaps);
        self.ground.snow_line = self.sky.snow;
        self.ground.study = self.study;
        let mut layers: Vec<&mut dyn Layer> = vec![&mut self.truck];
        if self.things_shown && self.study == Study::Land {
            if self.traffic_shown {
                layers.push(&mut self.traffic);
                self.distant.hour = self.hour;
                layers.push(&mut self.distant);
            }
            if self.life_shown {
                layers.push(&mut self.life);
                layers.push(&mut self.people);
            }
            layers.push(&mut self.birds);
            layers.push(&mut self.town);
            layers.push(&mut self.things);
        }
        if self.tunnels_shown {
            layers.push(&mut self.bores);
        }
        layers.push(&mut self.ground);
        layers.push(&mut self.dust);
        self.renderer.render(&state, &mut layers, target, size);
    }
}

/// Whether everybody drives with their lamps on.
fn by_lamplight(hour: f32) -> bool {
    !(6.4..18.2).contains(&hour)
}

/// The road between two places, from where the truck stands.
pub fn pilot(stage: &Stage, to: &str, pace: f32) -> Option<Pilot> {
    let at = stage.drive.at();
    Pilot::new(&stage.drive.land, (at.x, at.z), place_of(&stage.drive.land, to)?, pace)
}
