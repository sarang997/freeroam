//! Shoots a short film in the game: one day on the road from Kullu to Chandratal. Every shot is a real drive, with the
//! traffic, the weather and the sounds of the game. Pictures go to `ffmpeg`, and sounds to a file beside them.
use crate::input::Action;
use crate::sound::Recorder;
use crate::stage::{place_of, pilot, Sky, Stage};
use glam::{DVec3, Vec3};
use render::{Capture, Gpu, Settings, CAPTURE};
use sim::{ControlInput, GroupName};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;
use world::{Land, RoadNet, ROAD_STEP};

/// Where the camera is, what it looks at, and degrees from the top of the picture to its bottom.
type Aim = (DVec3, DVec3, f32);

/// What a camera can go by.
struct Cue<'a> {
    /// The share of the shot that has passed. `s` starts and ends softly.
    u: f64,
    s: f64,
    /// The truck, and where its nose points on the level.
    at: DVec3,
    nose: DVec3,
    land: &'a Land,
    road: usize,
    sample: usize,
    way: f64,
    /// Where the hill comes down.
    fall: DVec3,
}

impl Cue<'_> {
    /// Beside the truck: metres to its right, up and ahead.
    fn by(&self, right: f64, up: f64, ahead: f64) -> DVec3 {
        self.at + self.nose.cross(DVec3::Y) * right + DVec3::Y * up + self.nose * ahead
    }

    /// Beside the road: metres on from where the truck was put, to the right, and above the road.
    fn road(&self, on: f64, right: f64, up: f64) -> DVec3 {
        let r = &self.land.roads[self.road];
        let i = ((self.sample as f64 + self.way * on / ROAD_STEP).max(0.) as usize).min(r.count - 1);
        let (hx, hz) = (f64::from(r.hx[i]) * self.way, f64::from(r.hz[i]) * self.way);
        DVec3::new(r.x[i] - hz * right, r.y[i] + up, r.z[i] + hx * right)
    }

    /// A place in the world, some metres above the ground.
    fn over(&self, x: f64, z: f64, up: f64) -> DVec3 {
        DVec3::new(x, self.land.height_at(x, z, &[]).max(self.land.lake_at(x, z)) + up, z)
    }

    /// Round the truck: radians from its nose to the right, metres away and up.
    fn round(&self, angle: f64, away: f64, up: f64) -> DVec3 {
        self.by(angle.sin() * away, up, angle.cos() * away)
    }
}

fn mix(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

#[derive(Clone, Copy, PartialEq)]
enum Act {
    Drive,
    /// Stands with the engine off, which is started after so many seconds.
    Wake(f64),
    /// Drives, stops after so many seconds and switches the engine off later.
    Rest(f64, f64),
    /// Stands with everything off.
    Sleep,
    /// Waits for a company that comes from so many metres ahead.
    Meet(GroupName, f64),
    /// Waits before a hill that comes down, at the first steep place from there on.
    Rocks,
    /// The shot begins when somebody is about to go past the truck.
    Passed,
}

struct Shot {
    name: &'static str,
    /// Road, sample, and 1 along the road or -1 back.
    start: (&'static str, usize, i32),
    to: &'static str,
    pace: f32,
    hour: (f32, f32),
    sky: Sky,
    /// Seconds in the film, and before it begins.
    long: f64,
    lead: f64,
    /// 1 for life, less for slower.
    rate: f64,
    act: Act,
    cam: fn(&Cue) -> Aim,
}

const CLEAR: Sky = Sky { clouds: 0.3, haze: 0.6, mist: 0.1, snow: 3900., wind: 0.25, wet: 0., rain: 0. };
const DAWN: Sky = Sky { clouds: 0.35, haze: 0.9, mist: 0.5, snow: 3700., wind: 0.2, wet: 0., rain: 0. };
const STORM: Sky = Sky { clouds: 0.95, haze: 0.85, mist: 0.45, snow: 3900., wind: 0.8, wet: 0.5, rain: 1. };
const BLIZZARD: Sky = Sky { clouds: 0.85, haze: 0.8, mist: 0.3, snow: 3300., wind: 0.7, wet: 0., rain: 0.75 };
const DESERT: Sky = Sky { clouds: 0.3, haze: 0.45, mist: 0., snow: 4900., wind: 0.3, wet: 0., rain: 0. };
const NIGHT: Sky = Sky { clouds: 0.06, haze: 0.25, mist: 0., snow: 4900., wind: 0.1, wet: 0., rain: 0. };

const SHOTS: [Shot; 20] = [
    Shot { name: "01_key", start: ("naggar", 762, 1), to: "Manali", pace: 9., hour: (5.42, 5.47), sky: DAWN, long: 9., lead: 6., rate: 1., act: Act::Wake(4.2),
        cam: |c| (c.round(mix(0.6, 0.45, c.s), mix(7.6, 5.8, c.s), mix(1.4, 1.0, c.s)), c.by(0., 0.45, 0.3), 42.) },
    Shot { name: "02_leave", start: ("naggar", 806, 1), to: "Manali", pace: 11., hour: (5.7, 5.72), sky: DAWN, long: 6., lead: 3., rate: 1., act: Act::Drive,
        cam: |c| (c.by(mix(0., 1., c.s), mix(2.2, 5.5, c.s), mix(-7., -13., c.s)), c.by(0., 0.6, 9.), 50.) },
    Shot { name: "03_sunrise", start: ("trunk", 14702, 1), to: "Manali", pace: 14., hour: (5.95, 7.15), sky: DAWN, long: 9., lead: 4., rate: 1., act: Act::Drive,
        cam: |c| (c.over(mix(-900., -780., c.u), mix(-16300., -16800., c.u), 190.), c.over(-500., -19300., 175.), 48.) },
    Shot { name: "04_valley", start: ("trunk", 14330, 1), to: "Manali", pace: 19., hour: (8.1, 8.1), sky: CLEAR, long: 6., lead: 6., rate: 1., act: Act::Drive,
        cam: |c| (c.by(mix(-3.4, -2.6, c.s), mix(1.3, 1.0, c.s), mix(5.5, 7.5, c.s)), c.by(0.2, 0.5, 0.), 48.) },
    Shot { name: "05_street", start: ("trunk", 15270, 1), to: "Manali", pace: 9., hour: (9.2, 9.2), sky: CLEAR, long: 5.5, lead: 3., rate: 1., act: Act::Drive,
        cam: |c| (c.by(1.2, 2.3, -7.), c.by(0., 0.9, 9.), 56.) },
    Shot { name: "06_river", start: ("trunk", 14900, 1), to: "Manali", pace: 17., hour: (10., 10.), sky: CLEAR, long: 6.5, lead: 5., rate: 1., act: Act::Drive,
        cam: |c| (c.by(mix(22., 30., c.s), mix(6., 13., c.s), mix(28., 20., c.s)), c.by(0., 0.5, 2.), 46.) },
    Shot { name: "07_traffic", start: ("trunk", 14330, 1), to: "Manali", pace: 6.5, hour: (11., 11.), sky: CLEAR, long: 7., lead: 6., rate: 1., act: Act::Passed,
        cam: |c| (c.by(-1.9, 1.7, 8.5), c.by(1.1, 0.8, -4.), 56.) },
    Shot { name: "08_hairpins", start: ("rohtang", 700, 1), to: "Rohtang La", pace: 13., hour: (12.2, 12.2), sky: CLEAR, long: 7., lead: 4., rate: 1., act: Act::Drive,
        cam: |c| (c.by(0., 95., -30.).lerp(c.by(30., 45., -45.), c.s), c.by(0., 0., 4.), 46.) },
    Shot { name: "09_flock", start: ("rohtang", 860, 1), to: "Rohtang La", pace: 9., hour: (13., 13.), sky: CLEAR, long: 7., lead: 5., rate: 1., act: Act::Meet(GroupName::Flock, 17.),
        cam: |c| (c.by(mix(5.5, 4., c.s), mix(3.2, 2.4, c.s), mix(21., 18., c.s)), c.by(-1.5, 0.3, 7.), 48.) },
    Shot { name: "10_storm", start: ("rohtang", 1010, 1), to: "Rohtang La", pace: 12., hour: (15., 15.), sky: STORM, long: 7., lead: 9., rate: 1., act: Act::Drive,
        cam: |c| (c.by(0.5, 2.5, -7.5), c.by(0., 0.9, 9.), 58.) },
    Shot { name: "11_rocks", start: ("rohtang", 3987, 1), to: "Rohtang La", pace: 11., hour: (15.4, 15.4), sky: Sky { snow: 5200., ..STORM }, long: 6.5, lead: 2.6, rate: 1., act: Act::Rocks,
        cam: |c| {
            let on = (c.fall - c.at).with_y(0.).normalize();
            (c.fall + on * mix(12., 10., c.s) + DVec3::Y * 2.6, c.fall.lerp(c.at, 0.3) + DVec3::Y * mix(3., 1.2, c.s), 50.)
        } },
    Shot { name: "12_wheel", start: ("rohtang", 1230, 1), to: "Rohtang La", pace: 12., hour: (15.8, 15.8), sky: STORM, long: 4., lead: 6., rate: 0.6, act: Act::Drive,
        cam: |c| (c.by(-2.2, 0.3, -3.4), c.by(-0.4, 0.3, 2.), 50.) },
    Shot { name: "13_snow", start: ("rohtang", 1400, 1), to: "Koksar", pace: 11., hour: (16., 16.), sky: BLIZZARD, long: 7., lead: 5., rate: 1., act: Act::Drive,
        cam: |c| (c.by(mix(-2.6, -1.5, c.s), mix(1.2, 1.9, c.s), mix(6.5, 9.5, c.s)), c.by(0., 0.6, 0.), 48.) },
    Shot { name: "14_bridge", start: ("rohtang", 1748, 1), to: "Koksar", pace: 14., hour: (16.7, 16.7), sky: CLEAR, long: 8., lead: 5., rate: 1., act: Act::Drive,
        cam: |c| (c.by(mix(38., 60., c.s), mix(-6., 24., c.s), mix(26., -10., c.s)), c.by(0., -4., 6.), 50.) },
    Shot { name: "15_pass", start: ("rohtang", 3700, 1), to: "Batal", pace: 15., hour: (17.5, 17.5), sky: DESERT, long: 5.5, lead: 3., rate: 0.8, act: Act::Drive,
        cam: |c| (c.road(62., 2.8, 0.5), c.by(0., 0.6, 0.), 36.) },
    Shot { name: "16_desert", start: ("chandratal", 60, 1), to: "Chandratal", pace: 13., hour: (17.8, 17.9), sky: DESERT, long: 8., lead: 4., rate: 1., act: Act::Drive,
        cam: |c| (c.by(mix(6., 45., c.s), mix(3., 50., c.s), mix(-12., -75., c.s)), c.by(0., 1., 12.), 50.) },
    Shot { name: "17_dusk", start: ("chandratal", 210, 1), to: "Chandratal", pace: 12., hour: (18.75, 18.8), sky: DESERT, long: 6., lead: 4., rate: 1., act: Act::Drive,
        cam: |c| (c.by(mix(-5., -3., c.s), 1.1, mix(9., 12., c.s)), c.by(0., 0.7, 0.), 46.) },
    Shot { name: "18_arrive", start: ("chandratal", 350, 1), to: "Chandratal", pace: 8., hour: (19.2, 19.25), sky: NIGHT, long: 8., lead: 9., rate: 1., act: Act::Rest(1.0, 2.8),
        cam: |c| (c.by(mix(5., 7., c.s), mix(2.2, 3.2, c.s), mix(-8., -10., c.s)), c.by(0., 0.8, 14.), 50.) },
    Shot { name: "19_stars", start: ("chandratal", 388, 1), to: "Chandratal", pace: 8., hour: (24.3, 25.9), sky: NIGHT, long: 13., lead: 7., rate: 1., act: Act::Sleep,
        cam: |c| {
            let sky = DVec3::new(0.6, 0., -0.75).normalize();
            (c.at - sky * 8.5 + sky.cross(DVec3::Y) * 1.8 + DVec3::Y * 0.7, c.at + sky * 10. + DVec3::Y * mix(3.6, 6.4, c.s), 68.)
        } },
    Shot { name: "03b_blossom", start: ("naggar", 1150, 1), to: "Manali", pace: 10., hour: (7.6, 7.6), sky: CLEAR, long: 5., lead: 4., rate: 1., act: Act::Drive,
        cam: |c| (c.by(-2., mix(1.4, 1.9, c.s), 7.), c.by(0., 0.9, 0.), 48.) },
];

const STILL: ControlInput = ControlInput { throttle: 0., brake: 0., steer: 0., handbrake: true, low_range: false };

/// Shoots every shot whose name contains one of the words in `only`, or takes three pictures of each.
pub fn shoot(folder: &str, only: &str, size: [u32; 2], stills: bool) -> anyhow::Result<()> {
    std::fs::create_dir_all(folder)?;
    let folder = Path::new(folder);
    let gpu = Gpu::new(&Gpu::instance(), None)?;
    let handle = Gpu { adapter: gpu.adapter.clone(), device: gpu.device.clone(), queue: gpu.queue.clone(), name: gpu.name.clone() };
    let mut stage = Stage::new(gpu, CAPTURE, Settings::default(), "Kullu", "Manali", 10.)?;
    let library = Arc::new(audio::library::Library::make());
    let film = Capture::new(&handle.device, size);
    for shot in SHOTS.iter().filter(|s| only.split(',').any(|o| s.name.contains(o))) {
        take(&mut stage, &handle, &film, shot, folder, stills, library.clone())?;
    }
    Ok(())
}

fn take(stage: &mut Stage, handle: &Gpu, film: &Capture, shot: &Shot, folder: &Path, stills: bool, library: Arc<audio::library::Library>) -> anyhow::Result<()> {
    let land = stage.drive.land.clone();
    let (id, sample, way) = shot.start;
    let road = land.data.roads.iter().position(|r| r.id == id).ok_or_else(|| anyhow::anyhow!("there is no road called {id}"))?;
    let line = &land.roads[road];
    let sample = sample.min(line.count - 1);
    (stage.hour, stage.sky) = (shot.hour.0, shot.sky);
    anyhow::ensure!(stage.set_off_facing(line.x[sample], line.z[sample], way), "no road for {}", shot.name);
    let mut fall = DVec3::ZERO;
    if shot.act == Act::Rocks {
        // One that comes down close enough to be seen together with the truck.
        for i in (sample..line.count).step_by(5) {
            if !stage.set_off_facing(line.x[i], line.z[i], way) || !stage.drive.slide() {
                continue;
            }
            let Some(slide) = stage.drive.wayside.as_ref().and_then(|w| w.rockfall.slide) else { continue };
            let r = &land.roads[slide.road];
            fall = DVec3::new(r.x[slide.sample], r.y[slide.sample], r.z[slide.sample]);
            if fall.distance(stage.drive.at()) < 46. {
                println!("the hill comes down before {i}");
                break;
            }
        }
        anyhow::ensure!(fall != DVec3::ZERO, "no steep hill for {}", shot.name);
    }
    let mut pilot = pilot(stage, shot.to, shot.pace).ok_or_else(|| anyhow::anyhow!("no road to {}", shot.to))?;
    // Eyes that have been in the dark for a while.
    let late = shot.hour.0 > 22.;
    stage.lighting.exposure = if late { 0.75 } else { 0. };
    stage.nightly.milky_way = crate::light::Nightly::default().milky_way * if late { 1.35 } else { 1. };
    let parked = matches!(shot.act, Act::Wake(_) | Act::Sleep);
    if parked {
        stage.drive.cabin.work(Action::Engine);
        stage.drive.cabin.since = 30.;
    }
    anyhow::ensure!(place_of(&land, shot.to).is_some(), "there is no place called {}", shot.to);
    if let Act::Meet(group, far) = shot.act {
        let at = stage.drive.at();
        let on = RoadNet::new(&land).nearest(at.x, at.z, 14., Some(at.y)).ok_or_else(|| anyhow::anyhow!("the truck is not on a road"))?;
        let drive = &mut stage.drive;
        let placed = drive.wayside.as_mut().and_then(|w| w.wayfarers.place(&drive.sim, group, on.road, on.s + f64::from(way) * far, -way, None));
        anyhow::ensure!(placed.is_some(), "no room for them in {}", shot.name);
    }

    let mut ears = Recorder::new(library);
    let mut heard: Vec<f32> = vec![];
    let mut piece = vec![0.; Recorder::RATE / 60 * 2];
    let mut projector = None;
    if !stills {
        let [w, h] = film.size;
        let mut child = Command::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{w}x{h}"), "-r", "60", "-i", "-", "-vf", "scale=out_color_matrix=bt709:out_range=tv", "-c:v", "hevc_videotoolbox", "-b:v", "70M", "-pix_fmt", "yuv420p", "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-tag:v", "hvc1"])
            .arg(folder.join(format!("{}.mov", shot.name)))
            .stdin(Stdio::piped())
            .spawn()?;
        let input = child.stdin.take().ok_or_else(|| anyhow::anyhow!("ffmpeg does not listen"))?;
        projector = Some((child, input));
    }

    let (lead, frames) = ((shot.lead * 60.) as i64, (shot.long * 60.) as i64);
    let (_, turn, _) = stage.drive.shown();
    let mut nose = (turn * Vec3::Z).with_y(0.).normalize();
    let mut height = stage.drive.at().y;
    let mut frame = -lead;
    let mut waited = 0;
    while frame < frames {
        // Holds the beginning until there is somebody to see.
        if frame == -60 && shot.act == Act::Passed && waited < 60 * 400 && !passed_soon(stage) {
            waited += 1;
            frame -= 1;
        } else if frame == -60 && waited > 0 {
            println!("{}: somebody passes after {} s", shot.name, waited / 60);
        }
        let t = frame.max(0) as f64 / 60.;
        let u = t / shot.long;
        stage.hour = shot.hour.0 + (shot.hour.1 - shot.hour.0) * u as f32;
        let now = frame as f64 / 60.;
        let mut hands = if parked || matches!(shot.act, Act::Meet(..) | Act::Rocks) { STILL } else { pilot.steer(&stage.drive) };
        match shot.act {
            Act::Wake(when) if frame == (when * 60.) as i64 => {
                stage.drive.cabin.work(Action::Engine);
            }
            Act::Rest(stop, off) => {
                if now > stop {
                    hands = ControlInput { throttle: 0., brake: 0.45, handbrake: now > stop + 1.5, ..hands };
                }
                if frame == (off * 60.) as i64 {
                    stage.drive.cabin.work(Action::Engine);
                }
            }
            _ => {}
        }
        let dt = shot.rate / 60.;
        stage.roll(dt, hands);
        let (at, turn, _) = stage.drive.shown();
        let follow = 1. - (-3.2 * dt as f32).exp();
        nose = nose.lerp((turn * Vec3::Z).with_y(0.).normalize(), follow).normalize();
        // The camera does not shake with the springs.
        height += (at.y - height) * (1. - (-7. * dt).exp());
        let cue = Cue { u, s: u * u * (3. - 2. * u), at: DVec3::new(at.x, height, at.z), nose: nose.as_dvec3(), land: &land, road, sample, way: way.into(), fall };
        let (mut eye, target, fov) = (shot.cam)(&cue);
        eye.y = eye.y.max(stage.ground_at(eye.x, eye.z) + 0.35);
        stage.look_at(eye, target);
        stage.flying().fov = fov;
        // Has the land around a camera far from the truck ready.
        if frame == -lead && waited == 0 {
            stage.camera.eye = eye;
            stage.settle();
            stage.look_at(eye, target);
            stage.flying().fov = fov;
        }
        // Nobody sees the wait.
        if frame == -61 && waited % 8 != 0 {
            frame += 1;
            continue;
        }
        stage.draw(&film.view, film.size, dt);
        ears.hear(&stage.scene(hands.handbrake, 1. / 60.), &mut piece);
        // Sounds start half a second early and end late, so that shots can flow into each other.
        if frame >= -30 {
            heard.extend_from_slice(&piece);
        }
        if frame < 0 {
            handle.device.poll(wgpu::Maintain::Wait);
        } else if let Some((_, input)) = &mut projector {
            input.write_all(&film.read(&handle.device, &handle.queue)?)?;
        } else {
            handle.device.poll(wgpu::Maintain::Wait);
            if let Some(k) = [2, frames / 2, frames - 1].iter().position(|&f| f == frame) {
                film.save(handle, &folder.join(format!("{}_{k}.png", shot.name)))?;
            }
        }
        frame += 1;
    }
    if let Some((mut child, input)) = projector {
        drop(input);
        anyhow::ensure!(child.wait()?.success(), "ffmpeg could not keep {}", shot.name);
        save_sound(&folder.join(format!("{}.wav", shot.name)), &heard)?;
    }
    println!("{}: {:.0} km/h at the end, {} vehicles in the picture", shot.name, stage.drive.speed() * 3.6, stage.vehicles().1);
    Ok(())
}

/// Whether a driver close behind the truck has begun to go past it.
fn passed_soon(stage: &Stage) -> bool {
    let (at, nose) = (stage.drive.at(), (stage.drive.turn() * Vec3::Z).as_dvec3());
    stage.drive.flow.as_ref().is_some_and(|f| f.vehicles.iter().any(|v| {
        let to = stage.drive.to_world(v.position) - at;
        v.here && v.passing && v.name as usize != 5 && v.speed() > 6. && to.length() < 30. && (-28.0..-6.0).contains(&to.dot(nose))
    }))
}

/// Two channels of 32 bit numbers.
fn save_sound(path: &Path, heard: &[f32]) -> anyhow::Result<()> {
    let (rate, bytes) = (Recorder::RATE as u32, heard.len() as u32 * 4);
    let mut out = b"RIFF".to_vec();
    out.extend((36 + bytes).to_le_bytes());
    out.extend(b"WAVEfmt \x10\0\0\0\x03\0\x02\0");
    out.extend(rate.to_le_bytes());
    out.extend((rate * 8).to_le_bytes());
    out.extend(b"\x08\0\x20\0data");
    out.extend(bytes.to_le_bytes());
    out.extend(heard.iter().flat_map(|v| v.to_le_bytes()));
    Ok(std::fs::write(path, out)?)
}
