//! Drives the road without a window, always in the same way, takes pictures and measures.
use crate::fly::Wish;
use crate::input::{Action, Input};
use crate::stage::{pilot, Stage};
use render::{Capture, Gpu, PassTimes, Settings, CAPTURE, PASSES};
use std::path::Path;
use std::time::Instant;

pub struct Tour {
    pub from: String,
    pub to: String,
    pub hour: f32,
    /// Seconds of driving.
    pub seconds: f32,
    /// Seconds between pictures, or 0 for none.
    pub every: f32,
    pub size: [u32; 2],
    /// Flies up the valley with the free camera instead of following the truck.
    pub air: bool,
    /// Leaves out all other vehicles, to see what they cost.
    pub empty: bool,
    /// Draws them only half of the time, and compares.
    pub compare: bool,
    /// Folder for 40 pictures that follow closely on each other, to see what jumps. Empty for none.
    pub burst: String,
    /// Frames for which the free camera rises before it flies on.
    pub climb: u32,
}

fn share(v: &mut [f32], part: f32) -> f32 {
    v.sort_by(f32::total_cmp);
    v.get(((v.len() as f32 * part) as usize).min(v.len().saturating_sub(1))).copied().unwrap_or(0.)
}

pub fn run(tour: &Tour) -> anyhow::Result<()> {
    let gpu = Gpu::new(&Gpu::instance(), None)?;
    let handle = Gpu { adapter: gpu.adapter.clone(), device: gpu.device.clone(), queue: gpu.queue.clone(), name: gpu.name.clone() };
    let start = Instant::now();
    let mut stage = Stage::new(gpu, CAPTURE, Settings::default(), &tour.from, &tour.to, tour.hour)?;
    println!("ready after {:.1} s on {}", start.elapsed().as_secs_f32(), handle.name);
    if tour.empty {
        stage.drive.flow = None;
    }
    stage.renderer.measure_every(1);
    let mut pilot = pilot(&stage, &tour.to, 14.).ok_or_else(|| anyhow::anyhow!("no road leads there"))?;
    let shot = Capture::new(&handle.device, tour.size);
    let (mut work, mut whole, mut rows): (Vec<f32>, Vec<f32>, Vec<PassTimes>) = Default::default();
    if tour.air {
        stage.toggle_fly();
    }
    let mut missing = 0;
    if tour.air {
        for spot in 0..8 {
            anyhow::ensure!(stage.spot(spot).is_some_and(|p| stage.visit(p)), "place {spot} is not on the map");
        }
        stage.toggle_fly();
        stage.toggle_fly();
    }
    let ticks = (tour.seconds * 60.) as u32;
    // Milliseconds of graphics and of drawing, without vehicles and with them. A few frames after a change belong to neither.
    let mut sides: [[Vec<f32>; 2]; 2] = Default::default();
    const BLOCK: u32 = 40;
    let mut last = Instant::now();
    let mut held = std::collections::VecDeque::new();
    // Vehicles that came or went, and the nearest that could be seen doing so.
    let (mut before, mut changes, mut nearest, mut most, mut crowd) = (vec![], 0, f64::MAX, 0, 0);
    for tick in 0..ticks {
        if pilot.left() < 30. {
            break;
        }
        stage.traffic_shown = !tour.compare || (tick / BLOCK) % 2 == 1;
        let begun = Instant::now();
        stage.follow_road(&mut pilot);
        if tour.air {
            // High up the valley, and then a look at far places, which have to be made from nothing.
            if [1420, 1900, 2380].contains(&tick) {
                let place = stage.spot([1, 4, 6][(tick as usize - 1420) / 480]).unwrap_or(0);
                stage.visit(place);
            }
            let (go, pitch) = match tick {
                t if t < tour.climb => (glam::Vec3::new(0., 1., 0.3), -0.0008),
                0..1420 => (glam::Vec3::new(0., 0.12, 1.), 0.),
                _ => (glam::Vec3::Z * 0.1, 0.),
            };
            stage.glide(Wish { go, yaw: 0., pitch, boost: tick < tour.climb || (700..1420).contains(&tick) }, 1. / 60.);
        }
        stage.draw(&shot.view, shot.size, 1. / 60.);
        let spent = begun.elapsed().as_secs_f32() * 1000.;
        let cars = stage.cars().to_vec();
        let (all, seen) = stage.vehicles();
        (most, crowd) = (most.max(seen), crowd + all);
        for (a, b) in before.iter().zip(&cars) {
            let (a, b): (&render::traffic::Car, &render::traffic::Car) = (a, b);
            if a.here != b.here || a.jumps != b.jumps {
                changes += 1;
                for c in [a, b].into_iter().filter(|c| c.here) {
                    if let Some(d) = stage.visible(c.at) {
                        nearest = nearest.min(d);
                    }
                }
            }
        }
        before = cars;
        work.push(spent);
        missing = missing.max(stage.missing());
        // Two frames may be under way, as with a real screen.
        held.push_back(handle.queue.submit([]));
        if held.len() > 2 {
            if let Some(q) = held.pop_front() {
                handle.device.poll(wgpu::Maintain::WaitForSubmissionIndex(q));
            }
        }
        whole.push(last.elapsed().as_secs_f32() * 1000.);
        if let Some(t) = stage.renderer.times() {
            if rows.last().is_none_or(|l| l.frame != t.frame) {
                rows.push(t);
                if tour.compare && tick > 80 && tick % BLOCK > 12 {
                    sides[(tick / BLOCK) as usize % 2][0].push(t.total);
                    sides[(tick / BLOCK) as usize % 2][1].push(spent);
                }
            }
        }
        if !tour.burst.is_empty() && (400..560).contains(&tick) && tick % 4 == 0 {
            shot.save(&handle, &Path::new(&tour.burst).join(format!("{tick}.png")))?;
        }
        if tour.every > 0. && tick % ((tour.every * 60.) as u32).max(1) == 40 {
            let name = format!("out/preview/drive_{:03}.png", tick / 60);
            shot.save(&handle, Path::new(&name))?;
            let p = stage.fly.as_ref().map_or(stage.drive.at(), |f| f.eye);
            println!("{name}: {:.0} km/h at {:.0} {:.0} {:.0}", stage.drive.speed() * 3.6, p.x, p.y, p.z);
        }
        last = Instant::now();
    }
    // The first frames compile and warm up.
    let skip = 60.min(work.len());
    let (work, whole) = (&mut work[skip..], &mut whole[skip..]);
    println!("{} frames at {:?}, {:.0} m left, at most {missing} sheets late, {:?} plants, blocks and far trees", work.len(), tour.size, pilot.left(), stage.standing());
    println!("{:.0} vehicles around, at most {most} in the picture; {changes} came or went, nearest in view {}", crowd as f32 / ticks as f32, if nearest < f64::MAX { format!("{nearest:.0} m") } else { "none".into() });
    println!("frame     p50 {:.2}  p95 {:.2}  p99 {:.2}  worst {:.2} ms", share(whole, 0.5), share(whole, 0.95), share(whole, 0.99), share(whole, 1.));
    println!("processor p50 {:.2}  p95 {:.2}  p99 {:.2}  worst {:.2} ms", share(work, 0.5), share(work, 0.95), share(work, 0.99), share(work, 1.));
    let mut total: Vec<f32> = rows.iter().map(|t| t.total).collect();
    print!("graphics  p50 {:.2}  p95 {:.2} ms ", share(&mut total, 0.5), share(&mut total, 0.95));
    for (k, name) in PASSES.iter().enumerate() {
        let mut v: Vec<f32> = rows.iter().map(|t| t.passes[k]).collect();
        print!(" {name} {:.2}", share(&mut v, 0.5));
    }
    println!();
    if tour.compare {
        for (what, k) in [("graphics ", 0), ("processor", 1)] {
            let [without, with] = [0, 1].map(|s| share(&mut sides[s][k].clone(), 0.5));
            println!("{what} {without:.2} ms without vehicles drawn, {with:.2} with: {:+.2}", with - without);
        }
    }
    Ok(())
}

/// Pictures of the vehicles from close by: one of each kind, from in front and from behind.
pub fn portraits(from: &str, to: &str, hour: f32) -> anyhow::Result<()> {
    let gpu = Gpu::new(&Gpu::instance(), None)?;
    let handle = Gpu { adapter: gpu.adapter.clone(), device: gpu.device.clone(), queue: gpu.queue.clone(), name: gpu.name.clone() };
    let mut stage = Stage::new(gpu, CAPTURE, Settings::default(), from, to, hour)?;
    let shot = Capture::new(&handle.device, [1280, 720]);
    let mut input = Input::default();
    input.press(winit::keyboard::KeyCode::Space, false);
    let mut settle = |stage: &mut Stage, frames: u32, aim: &dyn Fn(&mut Stage)| {
        for _ in 0..frames {
            stage.advance(1. / 60., &mut input);
            aim(stage);
            stage.draw(&shot.view, shot.size, 1. / 60.);
            handle.device.poll(wgpu::Maintain::Wait);
        }
    };
    settle(&mut stage, 120, &|_| {});
    for (kind, name) in ["bus", "lorry", "jeep", "car", "pickup", "bike"].into_iter().enumerate() {
        for (side, view) in [(1f32, "front"), (-1., "back")] {
            let at = stage.drive.at();
            let near = |c: &(usize, &render::traffic::Car)| c.1.at.distance_squared(at);
            let Some(who) = stage.cars().iter().enumerate().filter(|(_, c)| c.here && c.name == kind && c.speed > 3.).min_by(|a, b| near(a).total_cmp(&near(b))).map(|c| c.0) else {
                println!("no {name} drives here");
                continue;
            };
            settle(&mut stage, 90, &|stage| {
                let car = stage.cars()[who];
                let long = car.size[2] * 0.5 + 3.2;
                let from = car.at + (car.turn * glam::Vec3::new(car.size[0] + 1.3, car.size[1] * 0.45 + 0.7, side * long)).as_dvec3();
                stage.look_at(from, car.at + glam::DVec3::Y * f64::from(car.size[1]) * 0.42);
            });
            let file = format!("out/preview/ride_{name}_{view}.png");
            shot.save(&handle, Path::new(&file))?;
            let c = stage.cars()[who];
            println!("{file}: {:.0} km/h, {:.1} m/s2, signal {:?}", c.speed * 3.6, c.acceleration, c.signal);
        }
    }
    Ok(())
}

/// The same places at the same hours every time, to compare how they look. Nobody else is on the road.
const LOOKS: [(&str, &str, f32); 20] = [
    ("kullu_town", "Kullu", 10.),
    ("kullu_town_late", "Kullu", 16.6),
    ("manali_town", "Manali", 9.),
    ("kasol_shade", "Kasol", 7.6),
    ("narkanda_forest", "Narkanda", 14.),
    ("marhi_noon", "Marhi", 12.),
    ("kaza_desert", "Kaza", 13.),
    ("delhi_plains", "Delhi", 11.),
    ("valley_0630", "Patlikuhal", 6.5),
    ("valley_0900", "Patlikuhal", 9.),
    ("valley_1230", "Patlikuhal", 12.5),
    ("valley_1730", "Patlikuhal", 17.5),
    ("valley_1840", "Patlikuhal", 18.67),
    ("valley_2200", "Patlikuhal", 22.),
    ("night_kullu", "Kullu", 22.),
    ("ridges_0900", "^Rohtang La", 9.),
    ("ridges_1730", "^Rohtang La", 17.5),
    ("ridges_2200", "^Rohtang La", 22.),
    ("air_kullu", "^Kullu", 10.),
    ("winter_sunrise", "*", 0.),
];

/// Takes each of `LOOKS`, or only those whose names contain one of the words in `only`. `^` looks from the air, and `*` is the winter preset.
pub fn looks(folder: &str, only: &str) -> anyhow::Result<()> {
    let gpu = Gpu::new(&Gpu::instance(), None)?;
    let handle = Gpu { adapter: gpu.adapter.clone(), device: gpu.device.clone(), queue: gpu.queue.clone(), name: gpu.name.clone() };
    let mut stage = Stage::new(gpu, CAPTURE, Settings::default(), "Kullu", "Manali", 10.)?;
    stage.traffic_shown = false;
    let shot = Capture::new(&handle.device, [1600, 900]);
    let mut input = Input::default();
    input.press(winit::keyboard::KeyCode::Space, false);
    for (name, place, hour) in LOOKS.into_iter().filter(|l| only.split(',').any(|o| l.0.contains(o))) {
        stage.hour = hour;
        let bare = place.trim_start_matches('^');
        if place == "*" {
            stage.winter_ridge();
        } else {
            let (x, z) = crate::stage::place_of(&stage.drive.land, bare).ok_or_else(|| anyhow::anyhow!("there is no place called {bare}"))?;
            anyhow::ensure!(stage.set_off(x, z), "no road to {bare}");
            stage.drive.flow = None;
            if bare != place {
                let k = stage.drive.land.data.places.iter().position(|p| p.name == bare).unwrap_or(0);
                stage.visit(k);
            }
        }
        // Long enough for the ground to arrive and the eye to get used to the light.
        for _ in 0..150 {
            stage.advance(1. / 60., &mut input);
            stage.draw(&shot.view, shot.size, 1. / 60.);
            handle.device.poll(wgpu::Maintain::Wait);
        }
        shot.save(&handle, &Path::new(folder).join(format!("{name}.png")))?;
        println!("{name}: the ground looks {:.3} bright", stage.renderer.seen().unwrap_or(0.));
    }
    Ok(())
}

/// Night views: name, place, hour, clouds, and real metres above which snow lies. `^` looks from the air,
/// `~` up at the Milky Way and `*` at the moon.
const NIGHTS: [(&str, &str, f32, f32, f32); 18] = [
    ("manali_clear", "^Manali", 22., 0.15, 3900.),
    ("manali_cloudy", "^Manali", 22., 0.85, 3900.),
    ("malana_clear", "^Malana", 22., 0.15, 3900.),
    ("malana_cloudy", "^Malana", 22., 0.85, 3900.),
    ("chandratal_clear", "^Chandratal", 22., 0.15, 3900.),
    ("chandratal_cloudy", "^Chandratal", 22., 0.85, 3900.),
    ("kullu_valley", "^Kullu", 22., 0.38, 3900.),
    ("manali_winter", "^Manali", 22., 0.15, 1860.),
    ("chandratal_late", "^Chandratal", 3.5, 0.15, 3900.),
    ("drive_manali", "Manali", 22., 0.15, 3900.),
    ("drive_winter", "Manali", 22., 0.15, 1860.),
    ("drive_spiti", "Kaza", 22., 0.15, 3900.),
    ("sky_kaza", "~Kaza", 22., 0.15, 3900.),
    ("sky_late", "~Chandratal", 3.5, 0.15, 3900.),
    ("sky_manali", "~Manali", 22., 0.38, 3900.),
    ("moon_kaza", "*Kaza", 22., 0.38, 3900.),
    ("dusk_kullu", "^Kullu", 19.1, 0.38, 3900.),
    ("day_kullu", "^Kullu", 10., 0.38, 3900.),
];

/// Views of houses, in the same way. `%` looks from low above the roofs, and `=` from the eyes of somebody on the road,
/// toward the houses beside it.
const TOWNS: [(&str, &str, f32, f32, f32); 22] = [
    ("manali_street", "=Manali", 10., 0.3, 3900.),
    ("manali_drive", "Manali", 10., 0.3, 3900.),
    ("manali_low", "%Manali", 10., 0.3, 3900.),
    ("manali_air", "^Manali", 10., 0.3, 3900.),
    ("malana_low", "%Malana", 10., 0.3, 3900.),
    ("malana_air", "^Malana", 10., 0.3, 3900.),
    ("naggar_street", "=Naggar", 10., 0.3, 3900.),
    ("naggar_low", "%Naggar", 10., 0.3, 3900.),
    ("kullu_street", "=Kullu", 10., 0.3, 3900.),
    ("kullu_low", "%Kullu", 10., 0.3, 3900.),
    ("kaza_street", "=Kaza", 10., 0.3, 4900.),
    ("kaza_low", "%Kaza", 10., 0.3, 4900.),
    ("shimla_low", "%Shimla", 10., 0.3, 3900.),
    ("rural_low", "%Jagatsukh", 10., 0.3, 3900.),
    ("night_manali_street", "=Manali", 21., 0.15, 3900.),
    ("night_manali_low", "%Manali", 21., 0.15, 3900.),
    ("night_malana_low", "%Malana", 21., 0.15, 3900.),
    ("night_kaza_low", "%Kaza", 21., 0.15, 4900.),
    ("winter_manali_low", "%Manali", 10., 0.3, 1700.),
    ("winter_naggar_street", "=Naggar", 10., 0.3, 1500.),
    ("rain_naggar_street", "=Naggar", 10., 0.95, 3900.),
    ("rain_manali_low", "%Manali", 10., 0.95, 3900.),
];

pub fn towns(folder: &str, only: &str, time: bool) -> anyhow::Result<()> {
    views(&TOWNS, folder, only, time)
}

/// Takes each of `NIGHTS` whose name contains one of the words in `only`, or measures it at 900 and 1080 lines instead.
pub fn nights(folder: &str, only: &str, time: bool) -> anyhow::Result<()> {
    views(&NIGHTS, folder, only, time)
}

fn views(list: &[(&str, &str, f32, f32, f32)], folder: &str, only: &str, time: bool) -> anyhow::Result<()> {
    let gpu = Gpu::new(&Gpu::instance(), None)?;
    let handle = Gpu { adapter: gpu.adapter.clone(), device: gpu.device.clone(), queue: gpu.queue.clone(), name: gpu.name.clone() };
    let mut stage = Stage::new(gpu, CAPTURE, Settings::default(), "Kullu", "Manali", 22.)?;
    stage.renderer.measure_every(1);
    let shots = [[1600, 900], [1920, 1080]].map(|size| Capture::new(&handle.device, size));
    let mut input = Input::default();
    input.press(winit::keyboard::KeyCode::Space, false);
    for (name, place, hour, clouds, snow) in list.iter().copied().filter(|l| only.split(',').any(|o| l.0.contains(o))) {
        stage.hour = hour;
        stage.sky = crate::stage::Sky { clouds, snow, wet: if name.starts_with("rain") { 0.9 } else { 0. }, ..crate::stage::Sky::VALLEY };
        let bare = place.trim_start_matches(['^', '~', '*', '%', '=']);
        let (x, z) = crate::stage::place_of(&stage.drive.land, bare).ok_or_else(|| anyhow::anyhow!("there is no place called {bare}"))?;
        anyhow::ensure!(stage.set_off(x, z), "no road to {bare}");
        if place.starts_with(['~', '*']) {
            let eye = glam::DVec3::new(x, stage.ground_at(x, z) + 90., z);
            let toward = if place.starts_with('*') { render::Moon::at(hour, &Default::default()).toward } else { glam::Vec3::new(0.6, 0.35, -0.75) };
            stage.look_at(eye, eye + toward.as_dvec3());
        } else if place.starts_with('%') {
            // From across the slope below, so that house stands above house.
            let land = stage.drive.land.clone();
            let lie = |d: f64| glam::DVec2::new(land.smooth_at(x - d, z) - land.smooth_at(x + d, z), land.smooth_at(x, z - d) - land.smooth_at(x, z + d)).normalize_or(glam::DVec2::Y);
            let away = glam::DVec2::from_angle(0.6).rotate(lie(60.)) * 95.;
            let target = glam::DVec3::new(x, stage.ground_at(x, z) + 2., z);
            let (ex, ez) = (x + away.x, z + away.y);
            stage.look_at(glam::DVec3::new(ex, (stage.ground_at(ex, ez) + 14.).max(target.y + 30.), ez), target);
        } else if place.starts_with('=') {
            let (at, turn) = (stage.drive.at(), stage.drive.turn());
            let ahead = (turn * glam::Vec3::Z).as_dvec3();
            let eye = at + glam::DVec3::Y * 1.9 + ahead * 5.;
            stage.look_at(eye, eye + ahead + glam::DVec3::new(ahead.z, 0.16, -ahead.x) * 0.5);
        } else if bare != place {
            let k = stage.drive.land.data.places.iter().position(|p| p.name == bare).unwrap_or(0);
            stage.visit(k);
        }
        let mut row = format!("{name:18}");
        for shot in if time { &shots[..] } else { &shots[..1] } {
            let (mut totals, mut clouds) = (vec![], vec![]);
            for frame in 0..if time { 240 } else { 170 } {
                stage.advance(1. / 60., &mut input);
                stage.draw(&shot.view, shot.size, 1. / 60.);
                handle.device.poll(wgpu::Maintain::Wait);
                if let Some(t) = stage.renderer.times().filter(|_| frame > 90) {
                    totals.push(t.total);
                    clouds.push(t.passes[2]);
                }
            }
            row += &format!("  {}p {:.2} ms (clouds {:.2})", shot.size[1], share(&mut totals, 0.5), share(&mut clouds, 0.5));
        }
        if time {
            println!("{row}");
        } else {
            shots[0].save(&handle, &Path::new(folder).join(format!("{name}.png")))?;
        }
    }
    Ok(())
}

/// Pictures of the truck's lamps and of what the dashboard says about them: name, place, hour, radians that the camera
/// is swung round the truck, and the switches that are worked.
const LAMPS: [(&str, &str, f32, f32, &[Action]); 11] = [
    ("low", "Marhi", 21., 0., &[]),
    ("high", "Marhi", 21., 0., &[Action::HighBeam]),
    ("off", "Marhi", 21., 0., &[Action::Headlamps]),
    ("low_front", "Marhi", 21., 2.6, &[]),
    ("high_front", "Marhi", 21., 2.6, &[Action::HighBeam]),
    ("left", "Kullu", 21., 0.5, &[Action::Left]),
    ("right_front", "Kullu", 19., 2.5, &[Action::Right]),
    ("hazard_day", "Kullu", 15., 2.6, &[Action::Hazard, Action::Headlamps]),
    ("plain_day", "Kullu", 15., 2.6, &[]),
    ("parked", "Marhi", 17.6, 0.9, &[Action::Engine]),
    ("parked_night", "Marhi", 21., 0.6, &[Action::Engine]),
];

pub fn lamps(folder: &str, only: &str) -> anyhow::Result<()> {
    use crate::overlay::Overlay;
    use crate::panel::Info;
    std::fs::create_dir_all(folder)?;
    let gpu = Gpu::new(&Gpu::instance(), None)?;
    let handle = Gpu { adapter: gpu.adapter.clone(), device: gpu.device.clone(), queue: gpu.queue.clone(), name: gpu.name.clone() };
    let mut stage = Stage::new(gpu, CAPTURE, Settings::default(), "Marhi", "Manali", 21.)?;
    let shot = Capture::new(&handle.device, [1440, 810]);
    let mut overlay = Overlay::new(&handle, CAPTURE, &stage);
    let mut input = Input::default();
    input.press(winit::keyboard::KeyCode::Space, false);
    for (name, place, hour, yaw, switches) in LAMPS.into_iter().filter(|l| only.split(',').any(|o| l.0.contains(o))) {
        stage.hour = hour;
        let (x, z) = crate::stage::place_of(&stage.drive.land, place).ok_or_else(|| anyhow::anyhow!("there is no place called {place}"))?;
        anyhow::ensure!(stage.set_off(x, z), "no road to {place}");
        stage.drive.flow = None;
        stage.camera.turn(yaw, 0.);
        let mut frame = |stage: &mut Stage| {
            stage.advance(1. / 60., &mut input);
            let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440., 810.))), ..Default::default() };
            overlay.frame(&handle, stage, raw, &shot.view, &Info { dt: 1. / 60., chip: &handle.name, size: shot.size, low_range: false });
            handle.device.poll(wgpu::Maintain::Wait);
        };
        (0..30).for_each(|_| frame(&mut stage));
        for &switch in switches {
            anyhow::ensure!(stage.drive.cabin.work(switch), "{switch:?} is no switch");
        }
        (0..320).for_each(|_| frame(&mut stage));
        while stage.drive.cabin.signal.is_some() && stage.drive.cabin.shining().amber.into_iter().fold(0., f32::max) < 0.95 {
            frame(&mut stage);
        }
        shot.save(&handle, &Path::new(folder).join(format!("{name}.png")))?;
    }
    Ok(())
}

/// Presses the buttons of the panels by name, checks what they do, and takes a picture after each.
pub fn panels(from: &str, to: &str, hour: f32) -> anyhow::Result<()> {
    use crate::overlay::Overlay;
    use crate::panel::Info;
    use render::ground::Study;
    use egui::{Event, Id, PointerButton, Rect};
    use winit::keyboard::KeyCode as K;
    let gpu = Gpu::new(&Gpu::instance(), None)?;
    let handle = Gpu { adapter: gpu.adapter.clone(), device: gpu.device.clone(), queue: gpu.queue.clone(), name: gpu.name.clone() };
    let mut stage = Stage::new(gpu, CAPTURE, Settings::default(), from, to, hour)?;
    stage.renderer.measure_every(1);
    let shot = Capture::new(&handle.device, [1440, 810]);
    let mut overlay = Overlay::new(&handle, CAPTURE, &stage);
    let mut spent = Vec::new();
    let mut slowest = 0f32;
    let mut run = |overlay: &mut Overlay, stage: &mut Stage, events: Vec<Event>| {
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440., 810.))), events, ..Default::default() };
        let begun = Instant::now();
        let moved = stage.moved;
        overlay.frame(&handle, stage, raw, &shot.view, &Info { dt: 1. / 60., chip: &handle.name, size: shot.size, low_range: false });
        let ms = begun.elapsed().as_secs_f32() * 1000. - overlay.panel.encode_ms;
        if stage.moved != moved {
            slowest = slowest.max(ms);
        } else {
            spent.push(ms);
        }
        handle.device.poll(wgpu::Maintain::Wait);
    };
    enum Do {
        Press(&'static str),
        Key(K),
        Type(&'static str),
    }
    use Do::{Key, Press, Type};
    let steps: [(&str, &[Do], u32); 21] = [
        ("drive", &[], 40),
        ("light", &[Press("Light   F2"), Press("Stats   I")], 60),
        ("picture", &[Press("Exposure"), Press("Ambient light"), Press("Contrast"), Press("Saturation"), Press("Warmth"), Press("Automatic eye")], 40),
        ("reset", &[Press("Reset picture")], 90),
        ("night", &[Press("Night"), Press("Stars"), Press("Milky Way"), Press("Moonlight"), Press("Moon phase"), Press("Night fog")], 90),
        ("night_reset", &[Press("Reset night")], 90),
        ("mist", &[Press("Mist"), Press("Dawn"), Press("Fly   F")], 120),
        ("winter", &[Press("Winter"), Press("Noon"), Key(K::Digit2)], 260),
        ("lod", &[Press("Valley"), Press("LOD"), Key(K::Digit1)], 260),
        ("wire", &[Key(K::F3)], 40),
        ("relief", &[Press("Relief")], 40),
        ("map", &[Press("Land"), Press("Full HD"), Key(K::Escape), Press("Map   M")], 30),
        ("search", &[Press("Fly there"), Press("search"), Type("kas")], 30),
        ("found", &[Press("Kasol")], 260),
        ("river", &[Key(K::Digit9)], 260),
        ("whole", &[Key(K::KeyO)], 260),
        ("flight", &[Key(K::KeyV)], 400),
        ("garage", &[Key(K::KeyV), Key(K::KeyM), Press("Mustard"), Press("Drive from there")], 30),
        ("kasol", &[Press("Kasol")], 90),
        ("anywhere", &[Key(K::KeyM), Press("chart")], 90),
        ("hidden", &[Key(K::KeyN), Key(K::KeyH)], 60),
    ];
    for (name, doing, frames) in steps {
        for d in doing {
            match d {
                Press(what) => {
                    let find = |overlay: &Overlay| overlay.ctx.data(|d| d.get_temp::<Rect>(Id::new(*what))).ok_or_else(|| anyhow::anyhow!("there is no {what}"));
                    let mut rect = find(&overlay)?;
                    // A panel that scrolls may hide it.
                    if let Some(window) = overlay.ctx.data(|d| d.get_temp::<Rect>(Id::new((*what, "window")))).filter(|w| !w.contains(rect.center())) {
                        let delta = egui::vec2(0., window.center().y - rect.center().y);
                        run(&mut overlay, &mut stage, vec![Event::PointerMoved(window.center())]);
                        run(&mut overlay, &mut stage, vec![Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta, modifiers: Default::default() }]);
                        for _ in 0..40 {
                            run(&mut overlay, &mut stage, vec![]);
                        }
                        rect = find(&overlay)?;
                        anyhow::ensure!(window.contains(rect.center()), "{what} stays out of sight");
                    }
                    let pos = rect.center();
                    let button = |pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
                    run(&mut overlay, &mut stage, vec![Event::PointerMoved(pos)]);
                    run(&mut overlay, &mut stage, vec![button(true)]);
                    run(&mut overlay, &mut stage, vec![button(false)]);
                }
                Key(K::KeyF) => {
                    stage.toggle_fly();
                }
                Key(key) => anyhow::ensure!(overlay.panel.key(*key, &mut stage), "{key:?} does nothing"),
                Type(text) => {
                    anyhow::ensure!(overlay.ctx.wants_keyboard_input(), "nobody listens to the keys");
                    run(&mut overlay, &mut stage, vec![Event::Text((*text).into())]);
                }
            }
            run(&mut overlay, &mut stage, vec![]);
        }
        anyhow::ensure!(name == "search" || !overlay.ctx.wants_keyboard_input(), "the search field still takes the keys after {name}");
        for _ in 0..frames {
            stage.advance(1. / 60., &mut Input::default());
            stage.glide(Wish::default(), 1. / 60.);
            run(&mut overlay, &mut stage, vec![]);
        }
        shot.save(&handle, Path::new(&format!("out/preview/panel_{name}.png")))?;
        let eye = stage.fly.as_ref().map(|f| f.eye.as_ivec3());
        let study = match name {
            "lod" => Study::Levels,
            "wire" => Study::Wire,
            "relief" => Study::Relief,
            _ => Study::Land,
        };
        anyhow::ensure!(stage.study == study, "{name} shows {:?}", stage.study);
        let (now, usual) = (stage.lighting, crate::light::Lighting::default());
        if name == "picture" {
            let changed = now.exposure != usual.exposure && now.ambient != usual.ambient && now.contrast != usual.contrast && now.saturation != usual.saturation && now.warmth != usual.warmth && !now.adapts;
            anyhow::ensure!(changed, "a slider did nothing: {now:?}");
        } else {
            anyhow::ensure!(now == usual, "the picture stays changed after {name}");
        }
        let (n, usual) = (stage.nightly, crate::light::Nightly::default());
        if name == "night" {
            anyhow::ensure!(n.stars != usual.stars && n.milky_way != usual.milky_way && n.moon != usual.moon && n.phase != usual.phase && n.fog != usual.fog, "a night slider did nothing: {n:?}");
        } else {
            anyhow::ensure!(n == usual, "the night stays changed after {name}");
        }
        if let "kasol" | "anywhere" = name {
            anyhow::ensure!(stage.fly.is_none() && stage.chosen == 3 && stage.truck_stands(), "the truck did not set off from {name}");
        }
        println!("{name}: hour {:.1}, {:?}, {:?}, eye {eye:?}, graphics {:.1} ms", stage.hour, stage.study, stage.sky, stage.renderer.times().map_or(0., |t| t.total));
    }
    println!("setting off somewhere else took {slowest:.0} ms at most");
    println!("panels cost p50 {:.2}  p99 {:.2} ms of processor", share(&mut spent, 0.5), share(&mut spent, 0.99));
    Ok(())
}
