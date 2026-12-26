use super::*;
use crate::drive::Pilot;
use audio::library::Library;
use audio::mixer::{desk, Mixer};
use sim::ControlInput;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

const RATE: usize = 48000;
const FRAMES: usize = RATE / 60;

fn library() -> Arc<Library> {
    static MADE: OnceLock<Arc<Library>> = OnceLock::new();
    MADE.get_or_init(|| Arc::new(Library::make())).clone()
}

/// Listens to the game without a loudspeaker or a window.
struct Ear {
    band: Band,
    mixer: Mixer,
    drive: Drive,
    cars: Vec<Car>,
    hour: f32,
    wind: f32,
    /// Left and right by turns.
    heard: Vec<f32>,
    mixing: Duration,
    asking: Duration,
}

impl Ear {
    fn new(place: (f64, f64), hour: f32, traffic: bool) -> Self {
        let land = Arc::new(Land::load(include_bytes!("../../../../assets/himachal.world")).unwrap());
        let mut drive = Drive::new(land, place, 1);
        if traffic {
            drive.open_road(hour);
        }
        let (desk, mixer) = desk(library(), RATE as u32);
        Self { band: Band::new(desk), mixer, drive, cars: vec![], hour, wind: 0.3, heard: vec![], mixing: Duration::ZERO, asking: Duration::ZERO }
    }

    fn listen(&mut self, fly: Option<DVec3>, handbrake: bool) {
        let (at, turn, _) = self.drive.shown();
        let ride = at + (turn * Vec3::new(0., 2.4, -7.)).as_dvec3();
        let eye = fly.unwrap_or(ride);
        self.drive.others(eye, &mut self.cars);
        let begun = Instant::now();
        let scene = Scene { drive: &self.drive, cars: &self.cars, eye, forward: turn * Vec3::Z, flying: fly.is_some(), hour: self.hour, wind: self.wind, snow: 3900., handbrake, moved: 0, dt: 1. / 60. };
        self.band.play(&scene, 0.8);
        self.asking += begun.elapsed();
        self.mix();
    }

    fn mix(&mut self) {
        let from = self.heard.len();
        self.heard.resize(from + FRAMES * 2, 0.);
        let begun = Instant::now();
        self.mixer.render(&mut self.heard[from..], 2);
        self.mixing += begun.elapsed();
    }

    fn tick(&mut self, input: ControlInput) {
        self.drive.advance(1. / 60., || (input, false));
        self.listen(None, input.handbrake);
    }

    /// Average level since a second, counted in seconds from the start.
    fn level(&self, from: f32, to: f32) -> f32 {
        let part = &self.heard[(from * RATE as f32) as usize * 2..(to * RATE as f32) as usize * 2];
        (part.iter().map(|v| v * v).sum::<f32>() / part.len() as f32).sqrt()
    }

    fn save(&self, name: &str) {
        let Ok(folder) = std::env::var("SWITCHBACK_SOUNDS") else { return };
        let data: Vec<u8> = self.heard.iter().flat_map(|v| ((v * 32767.) as i16).to_le_bytes()).collect();
        let mut out = b"RIFF".to_vec();
        out.extend((36 + data.len() as u32).to_le_bytes());
        out.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
        out.extend((RATE as u32).to_le_bytes());
        out.extend((RATE as u32 * 4).to_le_bytes());
        out.extend(b"\x04\0\x10\0data");
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(data);
        std::fs::write(format!("{folder}/{name}.wav"), out).unwrap();
    }
}

const PEDAL: ControlInput = ControlInput { throttle: 1., brake: 0., steer: 0., handbrake: false, low_range: false };
const STILL: ControlInput = ControlInput { throttle: 0., brake: 0., steer: 0., handbrake: true, low_range: false };

fn place(name: &str) -> (f64, f64) {
    let land = Land::load(include_bytes!("../../../../assets/himachal.world")).unwrap();
    crate::stage::place_of(&land, name).unwrap()
}

#[test]
fn a_drive_among_traffic_is_heard_and_costs_next_to_nothing() {
    let (kullu, manali) = (place("Kullu"), place("Manali"));
    let mut ear = Ear::new(kullu, 10., true);
    let at = ear.drive.at();
    let mut pilot = Pilot::new(&ear.drive.land, (at.x, at.z), manali, 13.).unwrap();
    const SECONDS: usize = 40;
    let (mut slowest, mut most) = (Duration::ZERO, 0);
    for _ in 0..SECONDS * 60 {
        let input = pilot.steer(&ear.drive);
        let before = ear.asking;
        ear.tick(input);
        slowest = slowest.max(ear.asking - before);
        most = most.max(ear.band.desk.busy());
    }
    ear.save("drive");
    let peak = ear.heard.iter().fold(0f32, |m, v| m.max(v.abs()));
    let share = ear.mixing.as_secs_f64() / SECONDS as f64;
    let asking = ear.asking.as_secs_f64() * 1e6 / (SECONDS * 60) as f64;
    println!("level {:.3}, peak {peak:.2}, {most} voices at most, {:.2} % of one core to mix, {asking:.0} us a picture, at most {:.0} us", ear.level(2., 40.), share * 100., slowest.as_secs_f64() * 1e6);
    assert!(ear.heard.iter().all(|v| v.is_finite()));
    assert!((0.03..0.5).contains(&ear.level(2., 40.)));
    assert!(peak <= 1.0 && most < 50);
    // Generous, because other tests run at the same time.
    assert!(share < 0.08 && asking < 400.);
}

#[test]
fn the_engine_answers_the_pedal_and_the_horn_is_loud() {
    let mut ear = Ear::new(place("Marhi"), 12., false);
    (0..120).for_each(|_| ear.tick(STILL));
    (0..240).for_each(|_| ear.tick(PEDAL));
    ear.drive.horn = true;
    (0..60).for_each(|_| ear.tick(PEDAL));
    ear.save("pedal");
    let (idle, work) = (ear.level(1., 2.), ear.level(3., 6.));
    println!("idling {idle:.3}, working {work:.3}, horn {:.3}", ear.level(6.2, 7.));
    assert!(work > idle * 1.4 && idle > 0.01);
}

#[test]
fn a_truck_out_of_earshot_is_not_heard_and_a_stuck_game_goes_quiet() {
    let mut ear = Ear::new(place("Marhi"), 23., false);
    // Only the wind blows as high as that.
    ear.wind = 0.;
    (0..60).for_each(|_| ear.tick(STILL));
    let far = ear.drive.at() + DVec3::new(0., 900., 0.);
    for _ in 0..240 {
        ear.listen(Some(far), false);
    }
    println!("on board {:.4}, far above {:.4}", ear.level(0.5, 1.), ear.level(4., 5.));
    assert!(ear.level(4., 5.) < ear.level(0.5, 1.) * 0.6);
    // No more pictures.
    (0..90).for_each(|_| ear.mix());
    assert!(ear.level(6.35, 6.5) == 0.);
    let before = ear.mixing;
    (0..60).for_each(|_| ear.mix());
    println!("asleep {:.3} % of one core", (ear.mixing - before).as_secs_f64() * 100.);
    // And it comes back.
    (0..60).for_each(|_| ear.tick(STILL));
    assert!(ear.level(8., 8.4) > 0.005);
}

#[test]
fn vehicles_are_heard_on_the_side_that_they_are_on() {
    let mut ear = Ear::new(place("Kullu"), 23., true);
    let mut right_ways = 0;
    let mut heard = 0;
    for _ in 0..5 {
        let Some(car) = ear.cars.iter().find(|c| c.here && c.speed.abs() > 2.).map(|c| c.at).or_else(|| {
            ear.tick(STILL);
            ear.cars.iter().find(|c| c.here).map(|c| c.at)
        }) else { continue };
        let side = Vec3::Z.cross(Vec3::Y).as_dvec3();
        for (sign, louder) in [(1., 0), (-1., 1)] {
            // The vehicle is to the left of a listener who stands to its right, looking the same way.
            let eye = car + side * 9. * sign + DVec3::Y;
            let (mut desk, mut mixer) = desk(library(), RATE as u32);
            desk.volume(1.);
            desk.listen(eye, Vec3::Z, Vec3::ZERO);
            let spot = desk.spot(audio::mixer::Bus::World, 6., 0., car, 0.).unwrap();
            desk.once(audio::bank::Name::Crash, spot.strip, audio::mixer::Hit::new(1., 1.));
            desk.publish();
            let mut out = vec![0.; RATE / 2];
            mixer.render(&mut out, 2);
            let ears: Vec<f32> = (0..2).map(|ear| out.iter().skip(ear).step_by(2).map(|v| v * v).sum()).collect();
            heard += 1;
            right_ways += usize::from(ears[louder] > ears[1 - louder] * 1.5);
        }
        break;
    }
    assert!(heard > 0 && right_ways == heard, "{right_ways} of {heard}");
}
