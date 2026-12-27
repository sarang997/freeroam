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
        let scene = Scene { drive: &self.drive, cars: &self.cars, eye, forward: turn * Vec3::Z, flying: fly.is_some(), hour: self.hour, wind: self.wind, snow: 3900., rain: 0., wet: 0., handbrake, happenings: &[], thunder: None, birds: None, moved: 0, dt: 1. / 60. };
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
        self.drive.cabin.update(1. / 60., false, 0., input.steer as f32, input.throttle > 0.);
        self.listen(None, input.handbrake);
    }

    /// Average level since a second, counted in seconds from the start.
    fn level(&self, from: f32, to: f32) -> f32 {
        let part = &self.heard[(from * RATE as f32) as usize * 2..(to * RATE as f32) as usize * 2];
        (part.iter().map(|v| v * v).sum::<f32>() / part.len() as f32).sqrt()
    }

    /// The same below about 90 Hz, where engines are and birds are not.
    fn rumble(&self, from: f32, to: f32) -> f32 {
        let part = &self.heard[(from * RATE as f32) as usize * 2..(to * RATE as f32) as usize * 2];
        let (mut low, mut sum) = ([0f32; 3], 0.);
        for v in part.iter().step_by(2) {
            let mut v = *v;
            for l in &mut low {
                *l += (v - *l) * 0.012;
                v = *l;
            }
            sum += v * v;
        }
        (sum * 2. / part.len() as f32).sqrt()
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
    assert!(peak <= 1.0 && most < 70);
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

#[test]
fn an_engine_that_is_off_leaves_the_country_to_be_heard() {
    use crate::input::Action;
    let mut ear = Ear::new(place("Marhi"), 7., false);
    (0..180).for_each(|_| ear.tick(STILL));
    ear.drive.cabin.work(Action::Engine);
    (0..480).for_each(|_| ear.tick(STILL));
    let stood = ear.drive.at();
    // The pedal does nothing now.
    (0..120).for_each(|_| ear.tick(ControlInput { handbrake: false, ..PEDAL }));
    assert!(ear.drive.at().distance(stood) < 0.05, "it stays where it is");
    ear.drive.cabin.work(Action::Engine);
    (0..240).for_each(|_| ear.tick(STILL));
    ear.save("key");
    let (idle, off, crank, again) = (ear.rumble(1.5, 3.), ear.rumble(6., 11.), ear.rumble(13.2, 13.8), ear.rumble(15.5, 16.9));
    let country = ear.level(6., 11.);
    println!("idling {idle:.4}, off {off:.4}, starter {crank:.4}, idling again {again:.4}, the country {country:.4}");
    assert!(off < idle * 0.5 && (0.005..0.08).contains(&country) && crank > off * 2. && (0.7..1.4).contains(&(again / idle)));
    (0..180).for_each(|_| ear.tick(PEDAL));
    assert!(ear.drive.at().distance(stood) > 2., "and drives again");
}

#[test]
fn a_truck_rolls_without_its_engine_and_brakes_and_then_stays() {
    use crate::input::Action;
    let mut ear = Ear::new(place("Kullu"), 12., false);
    (0..170).for_each(|_| ear.tick(PEDAL));
    let fast = ear.drive.speed();
    ear.drive.cabin.work(Action::Engine);
    (0..60).for_each(|_| ear.tick(ControlInput { handbrake: false, ..STILL }));
    assert!(ear.drive.speed() > fast * 0.5 && !ear.drive.parked, "it rolls on: {fast} and then {}", ear.drive.speed());
    // The brake must not turn into reverse.
    (0..600).for_each(|_| ear.tick(ControlInput { brake: 1., handbrake: false, ..STILL }));
    assert!(ear.drive.parked && ear.drive.speed().abs() < 0.05 && !ear.drive.braking().1);
}

#[test]
fn a_gravel_track_has_tread_noise_without_splashing() {
    let mut ear = Ear::new(place("Malana"), 12., false);
    let (mut gravel, mut water) = (0, 0);
    for _ in 0..300 {
        let throttle = if ear.drive.speed() < 5.5 { 0.6 } else { 0. };
        ear.tick(ControlInput { throttle, handbrake: false, ..STILL });
        for wheel in &ear.drive.truck().wheels {
            gravel += usize::from(wheel.contact && wheel.surface == world::Surface::Gravel);
            water += usize::from(wheel.contact && wheel.surface == world::Surface::Water);
        }
    }
    ear.save("gravel");
    println!("{gravel} gravel contacts, {water} in water, level {:.3}", ear.level(1., 5.));
    assert!(gravel > 600 && water == 0);
    assert!((0.01..0.2).contains(&ear.level(1., 5.)));
}

#[test]
fn a_muddy_road_is_heard_as_earth() {
    let land = Land::load(include_bytes!("../../../../assets/himachal.world")).unwrap();
    // The longest soft stretch of any track.
    let mut best = (0, (0., 0.));
    for road in &land.roads {
        let mut run = 0;
        for i in 0..road.count {
            let soft = road.kind[i] == world::RoadKind::Track && world::value_noise(road.x[i] * 0.03, road.z[i] * 0.03, 411) > 0.8;
            run = if soft { run + 1 } else { 0 };
            if run > best.0 {
                best = (run, (road.x[i - run / 2], road.z[i - run / 2]));
            }
        }
    }
    let mut ear = Ear::new(best.1, 12., false);
    let mut on_mud = 0;
    for _ in 0..300 {
        let throttle = if ear.drive.speed() < 5.5 { 0.6 } else { 0. };
        ear.tick(ControlInput { throttle, handbrake: false, ..STILL });
        on_mud += ear.drive.truck().wheels.iter().filter(|w| w.surface == world::Surface::Mud).count();
    }
    ear.save("mud");
    println!("{} samples of soft road, {:.0} % of the drive on mud, level {:.3}", best.0, on_mud as f32 / 12., ear.level(1., 5.));
    assert!(on_mud > 300);
}

#[test]
fn traffic_is_heard_going_past_the_roadside() {
    let mut ear = {
        // Half way between two towns.
        let (a, b) = (place("Kullu"), place("Manali"));
        Ear::new(((a.0 + b.0) / 2., (a.1 + b.1) / 2.), 17., true)
    };
    ear.drive.cabin.work(crate::input::Action::Engine);
    // The truck stands in its lane and keeps others waiting, so the listener stands farther along, beside the road.
    let eye = {
        let (land, at) = (ear.drive.land.clone(), ear.drive.at());
        let net = RoadNet::new(&land);
        let on = net.nearest(at.x, at.z, 30., None).unwrap();
        let line = &land.roads[on.road];
        let i = (on.s / ROAD_STEP) as usize + 60;
        DVec3::new(line.x[i] + f64::from(line.hz[i]) * 7., land.smooth_at(line.x[i], line.z[i]) + 1.7, line.z[i] - f64::from(line.hx[i]) * 7.)
    };
    let (mut most, mut near, mut far) = (0, vec![], vec![]);
    for k in 0..60 * 60 {
        ear.drive.advance(1. / 60., || (STILL, false));
        ear.drive.cabin.update(1. / 60., false, 0., 0., false);
        ear.listen(Some(eye), false);
        most = most.max(ear.band.desk.busy());
        let closest = ear.cars.iter().filter(|c| c.here && c.speed.abs() > 5.).map(|c| c.at.distance(eye)).fold(f64::MAX, f64::min);
        if k > 300 && k % 15 == 14 {
            let level = ear.level((k - 14) as f32 / 60., (k + 1) as f32 / 60.);
            if closest < 9. {
                near.push(level);
            } else if closest > 60. {
                far.push(level);
            }
        }
    }
    ear.save("roadside");
    let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len().max(1) as f32;
    let peak = ear.heard.iter().fold(0f32, |m, v| m.max(v.abs()));
    println!("beside {:.3} ({}), nobody near {:.3} ({}), peak {peak:.2}, {} went past, {most} voices", mean(&near), near.len(), mean(&far), far.len(), ear.band.traffic.passes());
    assert!(ear.band.traffic.passes() > 2 && mean(&near) > mean(&far) * 1.5 && peak <= 1. && most < 70);
}

#[test]
fn rocks_sheep_wings_rain_and_thunder_are_heard() {
    use sim::birds::{BirdKind, Birds, Event, What};
    use sim::{Happening, HappeningKind};
    let (x, z) = place("Marhi");
    let mut ear = Ear::new((x, z), 11., false);
    ear.drive.cabin.work(crate::input::Action::Engine);
    for _ in 0..180 {
        ear.tick(STILL);
    }
    let (at, turn, _) = ear.drive.shown();
    let eye = at + DVec3::Y * 2.;
    let near = eye + DVec3::X * 9.;
    // The loudest moment within a second and a half after something happened, or of the place itself.
    let mut try_out = |happenings: &[Happening], thunder: Option<(DVec3, f32)>, birds: Option<&Birds>, rain: f32| {
        ear.heard.clear();
        for k in 0..90 {
            let first = k == 0;
            let scene = Scene { drive: &ear.drive, cars: &[], eye, forward: turn * Vec3::Z, flying: true, hour: 11., wind: 0., snow: 3900., rain, wet: rain, handbrake: true, happenings: if first { happenings } else { &[] }, thunder: thunder.filter(|_| first), birds: birds.filter(|_| first), moved: 0, dt: 1. / 60. };
            ear.band.play(&scene, 0.8);
            ear.mix();
        }
        assert!(ear.heard.iter().all(|v| v.is_finite() && v.abs() <= 1.));
        (0..14).map(|k| ear.level(k as f32 * 0.1, k as f32 * 0.1 + 0.1)).fold(0., f32::max)
    };
    let quiet = (0..3).map(|_| try_out(&[], None, None, 0.)).last().unwrap();
    let rain = (0..3).map(|_| try_out(&[], None, None, 0.8)).last().unwrap();
    // It stops, and the place is quiet again.
    (0..3).for_each(|_| {
        try_out(&[], None, None, 0.);
    });
    let one = |kind| [Happening { kind, x: near.x, y: near.y, z: near.z, strength: 1. }];
    for kind in [HappeningKind::Rockfall, HappeningKind::Rock, HappeningKind::Sheep, HappeningKind::Dog] {
        let loud = try_out(&one(kind), None, None, 0.);
        assert!(loud > quiet * 1.15, "{kind:?}: {loud} against {quiet}");
    }
    let mut birds = Birds::new(ear_land(), 1);
    birds.events.push(Event { kind: BirdKind::Pigeon, at: eye + DVec3::X * 3., what: What::Wings(12) });
    let wings = try_out(&[], None, Some(&birds), 0.);
    let thunder = try_out(&[], Some((eye + DVec3::new(300., 400., 0.), 500.)), None, 0.);
    println!("quiet {quiet:.4}, wings {wings:.4}, thunder {thunder:.4}, rain {rain:.4}");
    assert!(wings > quiet * 1.1 && thunder > quiet * 1.5 && rain > quiet * 1.2);
}

fn ear_land() -> Arc<Land> {
    Arc::new(Land::load(include_bytes!("../../../../assets/himachal.world")).unwrap())
}

#[test]
fn a_dhaba_is_heard_from_its_tables_and_not_from_down_the_road() {
    let land = Arc::new(Land::load(include_bytes!("../../../../assets/himachal.world")).unwrap().enliven());
    let e = world::establishments_of(&land).iter().find(|e| e.kind == world::EstablishmentKind::Restaurant).unwrap().clone();
    let mut ear = Ear::new((e.x, e.z), 13., false);
    ear.drive = Drive::new(land, (e.x, e.z), 1);
    ear.drive.cabin.work(crate::input::Action::Engine);
    ear.drive.hour = 13.;
    ear.drive.open_road(13.);
    ear.drive.enliven(5, 13.);
    // Vehicles are left out, so that only the place is heard. Seconds after the first two are counted.
    let from = |ear: &mut Ear, u: f64, v: f64, hosts: bool| {
        let p = e.world(u, 1.4, v);
        let eye = DVec3::new(p.x, p.y, p.z);
        let side = if hosts { None } else { ear.drive.wayside.take() };
        ear.heard.clear();
        let mut stirred = 0;
        for _ in 0..12 * 60 {
            if hosts {
                ear.drive.advance(1. / 60., || (STILL, false));
            }
            let scene = Scene { drive: &ear.drive, cars: &[], eye, forward: Vec3::Z, flying: true, hour: 13., wind: 0., snow: 3900., rain: 0., wet: 0., handbrake: true, happenings: &[], thunder: None, birds: None, moved: 0, dt: 1. / 60. };
            ear.band.play(&scene, 0.8);
            if let Some(side) = &mut ear.drive.wayside {
                stirred += side.hospitality.stirs.0.len();
                side.hospitality.stirs.0.clear();
            }
            ear.mix();
        }
        ear.drive.wayside = side.or(ear.drive.wayside.take());
        assert!(ear.heard.iter().all(|v| v.is_finite() && v.abs() <= 1.));
        (ear.level(2., 12.), stirred)
    };
    let (without, _) = from(&mut ear, 0., 2.5, false);
    let (table, stirred) = from(&mut ear, 0., 2.5, true);
    ear.save("dhaba");
    let (road, _) = from(&mut ear, 95., 6., true);
    println!("[measured] at a table {table:.4}, the same without anybody {without:.4}, 95 m away {road:.4}, {stirred} sounds of things");
    assert!(table > without * 1.2, "{table} against {without}");
    assert!(table < 0.12, "a dhaba is a calm place: {table}");
    assert!(road < table);
}
