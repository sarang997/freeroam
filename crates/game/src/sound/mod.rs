//! Everything that can be heard. It only listens: nothing in the simulation depends on it. All the work that takes time
//! happens on the audio thread, and a picture costs only a handful of wishes.
mod country;
mod dhabas;
mod pumps;
mod happen;
mod traffic;
mod truck;

use crate::drive::Drive;
use audio::mixer::Desk;
use audio::output::Output;
use country::Country;
use glam::{DVec3, Vec3};
use dhabas::Dhabas;
use happen::Happen;
use render::traffic::Car;
use sim::birds::Birds;
use sim::Happening;
use traffic::Traffic;
use truck::TruckVoice;
use world::{Built, Land, RoadNet, ROAD_STEP};

/// What there is to hear in one picture.
pub struct Scene<'a> {
    pub drive: &'a Drive,
    pub cars: &'a [Car],
    pub eye: DVec3,
    pub forward: Vec3,
    /// Whether the listener flies about on their own, instead of riding along.
    pub flying: bool,
    pub hour: f32,
    /// 0 to 1, and the real metres above which snow lies.
    pub wind: f32,
    pub snow: f32,
    /// How hard it rains, 0 to 1, and how much water lies on the road.
    pub rain: f32,
    pub wet: f32,
    pub handbrake: bool,
    /// What happened since the last picture, thunder that arrives now and how far it came, and the birds around.
    pub happenings: &'a [Happening],
    pub thunder: Option<(DVec3, f32)>,
    pub birds: Option<&'a Birds>,
    /// Goes up whenever the truck has been put somewhere.
    pub moved: u32,
    pub dt: f32,
}

fn clamp01(v: f32) -> f32 {
    v.clamp(0., 1.)
}

/// Share of the way that is covered in `dt` seconds.
fn damp(rate: f32, dt: f32) -> f32 {
    1. - (-rate * dt).exp()
}

/// How far hills stand between two places, from 0 in plain sight to 1 well behind a ridge.
fn shelter(land: &Land, a: DVec3, b: DVec3) -> f32 {
    let deepest = [0.2, 0.4, 0.6, 0.8].map(|t| {
        let p = a.lerp(b, t);
        land.smooth_at(p.x, p.z) - p.y
    });
    clamp01(deepest.into_iter().fold(0., f64::max) as f32 / 8.)
}

/// All the voices at one desk.
struct Band {
    desk: Desk,
    truck: Option<TruckVoice>,
    traffic: Traffic,
    country: Country,
    happen: Happen,
    dhabas: Dhabas,
    pumps: pumps::Pumps,
    inside: f32,
    looked: f32,
    tunnel: bool,
}

impl Band {
    fn new(desk: Desk) -> Self {
        Self { desk, truck: None, traffic: Traffic::default(), country: Country::default(), happen: Happen::default(), dhabas: Dhabas::default(), pumps: pumps::Pumps::default(), inside: 0., looked: 0., tunnel: false }
    }

    fn play(&mut self, scene: &Scene, volume: f32) {
        let Self { desk, .. } = self;
        desk.volume(volume);
        let truck = scene.drive.shown().0;
        // A camera on its own hears the truck from where it stands.
        let drift = if scene.flying { Vec3::ZERO } else { scene.drive.velocity() };
        desk.listen(scene.eye, scene.forward, drift);
        self.looked -= scene.dt;
        if self.looked < 0. {
            self.looked = 0.2;
            let net = RoadNet::new(&scene.drive.land);
            self.tunnel = !scene.flying
                && net.nearest(truck.x, truck.z, 9., Some(truck.y)).is_some_and(|on| {
                    let road = &scene.drive.land.roads[on.road];
                    road.built[((on.s / ROAD_STEP) as usize).min(road.count - 1)] == Built::Tunnel
                });
        }
        self.inside += (f32::from(self.tunnel) - self.inside) * damp(4., scene.dt);
        desk.inside(if self.inside < 0.004 { 0. } else { self.inside });
        desk.calm(scene.drive.cabin.calm);
        if let Some(voice) = self.truck.get_or_insert_with(|| TruckVoice::new(desk)).update(desk, scene) {
            // The free camera left the truck, or came back to it.
            voice.stop(desk);
            self.truck = None;
        }
        self.traffic.update(desk, scene);
        self.country.update(desk, scene, self.inside);
        self.happen.update(desk, scene);
        self.dhabas.update(desk, scene);
        self.pumps.update(desk, scene);
        desk.publish();
    }
}

pub struct Sound {
    output: Output,
    band: Option<Band>,
}

impl Sound {
    /// Makes the sounds and opens the device on another thread. Until that is done there is silence.
    pub fn open() -> Self {
        Self { output: Output::open(), band: None }
    }

    /// Whether a device has been opened.
    pub fn playing(&self) -> bool {
        self.band.is_some()
    }

    /// `volume` runs from 0 to 1.
    pub fn update(&mut self, scene: &Scene, volume: f32) {
        if let Some(desk) = self.output.desk() {
            self.band = Some(Band::new(desk));
        }
        if let Some(band) = &mut self.band {
            band.play(scene, volume);
        }
    }

    /// Silence while the game stands still. The voices stay where they are, and come back with the next `update`.
    pub fn pause(&mut self) {
        if let Some(desk) = self.output.desk() {
            self.band = Some(Band::new(desk));
        }
        if let Some(band) = &mut self.band {
            band.desk.volume(0.);
            band.desk.publish();
        }
    }
}

/// Listens without a loudspeaker, one picture after another, for films.
pub struct Recorder {
    band: Band,
    mixer: audio::mixer::Mixer,
}

impl Recorder {
    pub const RATE: usize = 48_000;

    pub fn new(library: std::sync::Arc<audio::library::Library>) -> Self {
        let (desk, mixer) = audio::mixer::desk(library, Self::RATE as u32);
        Self { band: Band::new(desk), mixer }
    }

    /// What is heard during one picture of sixty in a second, left and right by turns.
    pub fn hear(&mut self, scene: &Scene, out: &mut [f32]) {
        self.band.play(scene, 0.85);
        self.mixer.render(out, 2);
    }
}

#[cfg(test)]
mod tests;
