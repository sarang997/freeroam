//! Drives the road without a window, always in the same way, takes pictures and measures.
use crate::fly::Wish;
use crate::input::{Action, Input};
use crate::stage::{pilot, Sky, Stage};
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
    /// How hard it rains all the way.
    pub rain: f32,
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
    if tour.rain > 0. {
        stage.sky = crate::stage::Sky { rain: tour.rain, ..crate::stage::Sky::RAIN };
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
const LOOKS: [(&str, &str, f32); 30] = [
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
    ("grove_naggar", "^Naggar", 10.),
    ("grove_patlikuhal", "^Patlikuhal", 9.),
    ("grove_manali", "^Manali", 17.3),
    ("grove_narkanda", "^Narkanda", 11.),
    ("bridge_koksar", "=rohtang 1768 45", 11.0),
    ("bridge_koksar_far", "=rohtang 1768 330", 11.0),
    ("bridge_aut", "=trunk 12655 40", 11.0),
    ("bridge_solan", "=shimla 2218 45", 11.0),
    ("bridge_khab", "=kinnaur 6974 45", 11.0),
    ("bridge_karcham", "=kinnaur 3914 40", 11.0),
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
        } else if let Some(spot) = place.strip_prefix('=') {
            // A bridge from the side: its road, the sample in its middle, and how many metres away.
            let mut parts = spot.split(' ');
            let land = stage.drive.land.clone();
            let id = parts.next().unwrap_or_default();
            let (i, away) = (parts.next().unwrap_or_default().parse::<usize>()?, parts.next().unwrap_or_default().parse::<f64>()?);
            let l = land.data.roads.iter().position(|r| r.id == id).ok_or_else(|| anyhow::anyhow!("there is no road called {id}"))?;
            let r = &land.roads[l];
            anyhow::ensure!(stage.set_off(r.x[i], r.z[i]), "no road at {spot}");
            stage.drive.flow = None;
            let (hx, hz) = (f64::from(r.hx[i]), f64::from(r.hz[i]));
            // From the side where the ground is lower.
            let eye = [1., -1.].map(|side| glam::DVec2::new(r.x[i] + hz * away * side - hx * away * 0.5, r.z[i] - hx * away * side - hz * away * 0.5));
            let eye = if stage.ground_at(eye[0].x, eye[0].y) < stage.ground_at(eye[1].x, eye[1].y) { eye[0] } else { eye[1] };
            let y = (r.y[i] + 6. + away * 0.12).max(stage.ground_at(eye.x, eye.y) + 5.);
            stage.look_at(glam::DVec3::new(eye.x, y, eye.y), glam::DVec3::new(r.x[i], r.y[i] - 14., r.z[i]));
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
const TOWNS: [(&str, &str, f32, f32, f32); 25] = [
    ("grove_winter", "^Kullu", 17.2, 0.4, 1700.),
    ("grove_low", "%Patlikuhal", 10., 0.3, 3900.),
    ("grove_deep", "%Narkanda", 11., 0.3, 3900.),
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

/// Views of what lives and happens beside the road: name, place, hour, how hard it rains, and what there is to see.
const ALIVE: [(&str, &str, f32, f32, Sight); 20] = [
    ("sheet_small", "Kullu", 10., 0., Sight::Sheet(0)),
    ("sheet_large", "Kullu", 10., 0., Sight::Sheet(4)),
    ("birds_kullu", "Kullu", 8., 0., Sight::Birds),
    ("birds_jagatsukh", "Jagatsukh", 16.5, 0., Sight::Birds),
    ("birds_kaza", "Kaza", 10., 0., Sight::Birds),
    ("flock", "Naggar", 10., 0., Sight::Group(sim::GroupName::Flock)),
    ("cattle", "Naggar", 10., 0., Sight::Group(sim::GroupName::Cattle)),
    ("yaks", "Kaza", 10., 0., Sight::Group(sim::GroupName::Yaks)),
    ("mules", "Marhi", 10., 0., Sight::Group(sim::GroupName::Mules)),
    ("monkeys", "Naggar", 10., 0., Sight::Group(sim::GroupName::Monkeys)),
    ("people", "Naggar", 10., 0., Sight::Group(sim::GroupName::People)),
    ("rockfall", "Marhi", 10., 0., Sight::Rocks),
    ("rain_day", "Naggar", 11., 0.7, Sight::Drive),
    ("rain_storm", "Marhi", 15., 1., Sight::Drive),
    ("rain_night", "Manali", 21., 0.7, Sight::Drive),
    ("rain_flock", "Naggar", 11., 0.5, Sight::Group(sim::GroupName::Flock)),
    ("dry_pass", "Rohtang La", 11., 0., Sight::Drive),
    ("snowfall", "Rohtang La", 11., 0.7, Sight::Drive),
    ("overtaking", "Kullu", 16.6, 0., Sight::Overtaking),
    ("overtaking_hills", "Naggar", 11., 0., Sight::Overtaking),
];

#[derive(Clone, Copy, PartialEq)]
enum Sight {
    /// Four kinds of birds from this one on, in the air above and on the ground below.
    Sheet(usize),
    Birds,
    Group(sim::GroupName),
    Rocks,
    Drive,
    /// Somebody goes past somebody else.
    Overtaking,
}

pub fn alive(folder: &str, only: &str) -> anyhow::Result<()> {
    std::fs::create_dir_all(folder)?;
    let gpu = Gpu::new(&Gpu::instance(), None)?;
    let handle = Gpu { adapter: gpu.adapter.clone(), device: gpu.device.clone(), queue: gpu.queue.clone(), name: gpu.name.clone() };
    let mut stage = Stage::new(gpu, CAPTURE, Settings::default(), "Marhi", "Manali", 10.)?;
    let shot = Capture::new(&handle.device, [1440, 810]);
    let mut input = Input::default();
    input.press(winit::keyboard::KeyCode::Space, false);
    for (name, place, hour, rain, sight) in ALIVE.into_iter().filter(|l| only.split(',').any(|o| l.0.contains(o))) {
        stage.hour = hour;
        stage.sky = if rain > 0. { crate::stage::Sky { rain, ..crate::stage::Sky::RAIN } } else { crate::stage::Sky::VALLEY };
        stage.flocks.shown = true;
        let (x, z) = crate::stage::place_of(&stage.drive.land, place).ok_or_else(|| anyhow::anyhow!("there is no place called {place}"))?;
        anyhow::ensure!(stage.set_off(x, z), "no road to {place}");
        let mut run = |stage: &mut Stage, frames: usize, drawn: usize| {
            for k in 0..frames {
                stage.advance(1. / 60., &mut input);
                // The picture settles during the last ones.
                if frames - k <= drawn {
                    stage.draw(&shot.view, shot.size, 1. / 60.);
                    handle.device.poll(wgpu::Maintain::Wait);
                }
            }
        };
        match sight {
            Sight::Sheet(first) => {
                let at = stage.drive.at();
                let land = stage.drive.land.clone();
                let floor = |x: f64, z: f64| land.height_at(x, z, &[]);
                let wide = if first == 0 { 0.62 } else { 2.3 };
                let z = at.z + 9.;
                let mut birds = vec![];
                for (k, kind) in sim::birds::BirdKind::ALL.into_iter().skip(first).take(4).enumerate() {
                    let x = at.x + (k as f64 - 1.5) * wide;
                    for (row, stands) in [(0, 1.), (1, 0.), (2, 0.)] {
                        let at = glam::DVec3::new(x, floor(x, z) + [0., 0.75, 1.4][row] * wide, z);
                        birds.push(sim::birds::Shown { kind, at, turn: glam::Quat::from_rotation_y(0.8), beat: [0., 1.4, 4.6][row], effort: 1. - stands, spread: 1. - stands, peck: if k == 1 { 1. - f32::from(stands < 1.) } else { 0. }, stands, flare: 0., there: 1., luck: 0.4 });
                    }
                }
                let eye = glam::DVec3::new(at.x, floor(at.x, z) + wide * 1.3, z + wide * 3.7);
                stage.pose_birds(&birds);
                stage.look_at(eye, glam::DVec3::new(at.x, floor(at.x, z) + wide * 0.75, z));
                run(&mut stage, 40, 40);
            }
            Sight::Birds => {
                run(&mut stage, 300, 60);
                anyhow::ensure!(stage.bird_watch(), "no birds near {place}");
                run(&mut stage, 45, 45);
            }
            Sight::Group(group) => {
                let at = stage.drive.at();
                let land = stage.drive.land.clone();
                let on = world::RoadNet::new(&land).nearest(at.x, at.z, 14., Some(at.y)).ok_or_else(|| anyhow::anyhow!("the truck is not on a road"))?;
                let line = &land.roads[on.road];
                let i = ((on.s / world::ROAD_STEP) as usize).min(line.count - 1);
                let nose = stage.drive.turn() * glam::Vec3::Z;
                let way = if nose.x * line.hx[i] + nose.z * line.hz[i] < 0. { -1 } else { 1 };
                let drive = &mut stage.drive;
                let placed = drive.wayside.as_mut().and_then(|w| [24., 34., 46., 60.].into_iter().find_map(|far| w.wayfarers.place(&drive.sim, group, on.road, on.s + f64::from(way) * far, way, None)));
                anyhow::ensure!(placed.is_some(), "no room for {name}");
                run(&mut stage, 200, 60);
                shot.save(&handle, &Path::new(folder).join(format!("{name}_cab.png")))?;
                // From close by, on the side of the truck.
                let side = stage.drive.wayside.as_ref().expect("walkers were just placed");
                let spots: Vec<_> = side.wayfarers.companies[placed.unwrap_or(0)].members.iter().map(|&m| stage.drive.to_world(side.wayfarers.walkers[m].at)).collect();
                let middle = spots.iter().sum::<glam::DVec3>() / spots.len() as f64;
                let nearest = spots.iter().copied().min_by(|a, b| a.distance(at).total_cmp(&b.distance(at))).unwrap_or(middle);
                let mut eye = nearest + (at - middle).with_y(0.).normalize() * 5.5;
                eye.y = stage.ground_at(eye.x, eye.z) + 1.7;
                stage.look_at(eye, nearest + glam::DVec3::Y * 0.6);
                run(&mut stage, 50, 50);
            }
            Sight::Rocks => {
                // The next steep stretch on from there.
                let at = stage.drive.at();
                let land = stage.drive.land.clone();
                let on = world::RoadNet::new(&land).nearest(at.x, at.z, 14., Some(at.y)).ok_or_else(|| anyhow::anyhow!("the truck is not on a road"))?;
                let line = &land.roads[on.road];
                let steep = (0..line.count).step_by(60).any(|i| stage.set_off(line.x[i], line.z[i]) && stage.drive.slide());
                anyhow::ensure!(steep, "no steep hill near {place}");
                // From the valley side and a little higher, as it comes down and once it lies there.
                let slide = stage.drive.wayside.as_ref().and_then(|w| w.rockfall.slide).expect("it has just begun");
                let line = &stage.drive.land.roads[slide.road];
                let i = slide.sample;
                let at = glam::DVec3::new(line.x[i], line.y[i], line.z[i]);
                let eye = at + glam::DVec3::new(slide.dx, 0., slide.dz) * 15. + glam::DVec3::new(-slide.dz, 0., slide.dx) * 9. + glam::DVec3::Y * 9.;
                stage.look_at(eye, at + glam::DVec3::Y * 4.);
                for (part, frames) in [("start", 75), ("falling", 90), ("landing", 90)] {
                    run(&mut stage, frames, 60);
                    shot.save(&handle, &Path::new(folder).join(format!("{name}_{part}.png")))?;
                }
                run(&mut stage, 400, 60);
            }
            Sight::Drive => run(&mut stage, 420, 180),
            Sight::Overtaking => {
                // From behind and above, and the camera stays where it is.
                let mut seen = None;
                for _ in 0..60 * 180 {
                    run(&mut stage, 1, 0);
                    let Some(flow) = &stage.drive.flow else { break };
                    let at = stage.drive.at();
                    seen = flow.vehicles.iter().position(|v| {
                        let slow = |o: &sim::RoadUser| o.here && o.road == v.road && o.dir == v.dir && !o.passing && (3.0..14.0).contains(&((o.along - v.along) * f64::from(v.dir)));
                        v.here && v.passing && v.out < 0.6 && v.speed() > 5. && stage.drive.to_world(v.position).distance(at) < 260. && flow.vehicles.iter().any(slow)
                    });
                    if seen.is_some() {
                        break;
                    }
                }
                let k = seen.ok_or_else(|| anyhow::anyhow!("nobody overtook near {place}"))?;
                let v = &stage.drive.flow.as_ref().expect("somebody was just seen").vehicles[k];
                let (at, q, nature) = (stage.drive.to_world(v.position), v.rotation, v.nature.name);
                let nose = glam::DVec3::new(f64::from(2. * (q.x * q.z + q.w * q.y)), 0., f64::from(1. - 2. * (q.x * q.x + q.y * q.y))).normalize();
                let mut eye = at - nose * 15.;
                eye.y = stage.ground_at(eye.x, eye.z).max(at.y - 1.) + 4.5;
                stage.look_at(eye, at + nose * 9.);
                for (part, frames) in [("a", 24), ("b", 45), ("c", 45)] {
                    run(&mut stage, frames, 24);
                    shot.save(&handle, &Path::new(folder).join(format!("{name}_{part}.png")))?;
                }
                println!("a {nature} driver overtakes");
            }
        }
        let ([birds, flying], [walkers, seen]) = stage.living();
        println!("{name}: {birds} birds, {flying} in the picture; {walkers} walkers, {seen} in the picture");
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
    let steps: [(&str, &[Do], u32); 26] = [
        ("drive", &[], 40),
        ("paused", &[Key(K::Escape), Key(K::KeyM), Key(K::Digit1)], 150),
        ("controls", &[Press("Controls")], 40),
        ("back", &[Key(K::Escape)], 10),
        ("resumed", &[Key(K::Escape)], 130),
        ("menu", &[Press("Menu   Esc"), Press("Resume")], 130),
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
        anyhow::ensure!(overlay.panel.paused() == matches!(name, "paused" | "controls" | "back"), "the menu is wrong after {name}");
        let still = |stage: &Stage| (stage.drive.shown().0, stage.cars().iter().map(|c| c.at).collect::<Vec<_>>());
        let before = still(&stage);
        for _ in 0..frames {
            if !overlay.panel.paused() && stage.aside().is_none() {
                stage.advance(1. / 60., &mut Input::default());
                stage.glide(Wish::default(), 1. / 60.);
            }
            run(&mut overlay, &mut stage, vec![]);
        }
        let away = stage.view().eye.distance(stage.drive.at());
        match name {
            "paused" | "controls" | "back" => {
                anyhow::ensure!(still(&stage) == before, "something moves behind the menu");
                anyhow::ensure!(stage.fly.is_none(), "a key reached the game behind the menu");
                anyhow::ensure!(away > 45., "the view is only {away:.0} m from the truck after {name}");
            }
            "resumed" | "menu" => anyhow::ensure!(stage.aside().is_none() && away < 12. && still(&stage) != before, "the game does not go on after {name}"),
            _ => {}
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

/// Views of a roadside place: its name, where the camera stands and where it looks (`u`, height and `v` of the layout).
const INN_VIEWS: [(&str, [f64; 3], [f64; 3]); 3] = [("road", [-17., 2.6, 11.5], [0., 1.4, -1.]), ("near", [-6.5, 1.75, 6.4], [1., 1.2, -1.5]), ("table", [5.6, 1.7, 5.2], [-1.6, 0.9, 0.])];

/// Pictures of the roadside places by day and by night, after life there has gone on for a while.
pub fn dhabas(folder: &str, only: &str, hours: &[f32], minutes: f32) -> anyhow::Result<()> {
    std::fs::create_dir_all(folder)?;
    let gpu = Gpu::new(&Gpu::instance(), None)?;
    let handle = Gpu { adapter: gpu.adapter.clone(), device: gpu.device.clone(), queue: gpu.queue.clone(), name: gpu.name.clone() };
    let mut stage = Stage::new(gpu, CAPTURE, Settings::default(), "Kullu", "Manali", 10.)?;
    let shot = Capture::new(&handle.device, [1600, 900]);
    let mut input = Input::default();
    input.press(winit::keyboard::KeyCode::Space, false);
    let land = stage.drive.land.clone();
    for e in world::establishments_of(&land) {
        let short = format!("{:?}", e.kind).to_lowercase();
        if !only.split(',').any(|o| short.contains(o)) {
            continue;
        }
        for &hour in hours {
            stage.hour = hour;
            anyhow::ensure!(stage.call_at(e), "no road to {}", e.name);
            let place = |[u, up, v]: [f64; 3]| {
                let p = e.world(u, up + e.stand(u, v), v);
                glam::DVec3::new(p.x, p.y, p.z)
            };
            let mut views: Vec<_> = INN_VIEWS.to_vec();
            if e.spaces.iter().any(|p| matches!(p.layout, world::ParkingLayout::Row {..})) {
                views.push(("forecourt", [-46., 6.7, 12.], [-24., 1.1, -1.]));
                views.push(("site", [6., 32., 38.], [0., 0., 1.]));
            }
            if e.kind == world::EstablishmentKind::ChaiStall {
                // The road comes close to it.
                views[0].1 = [-17., 2.4, 1.6];
                views[1].1 = [-5.6, 1.65, 3.9];
            }
            if let Some(d) = e.deck {
                views.push(("deck", [d.gate + 1.5, 1.75, d.v[0] - 1.2], [-3.5, 0.8, d.v[1] - 1.5]));
                views.push(("river", [11., 1.2, d.v[1] + 5.], [-1., 0.6, d.v[1] - 3.]));
            }
            for _ in 0..(minutes * 3600.) as usize {
                stage.advance(1. / 60., &mut input);
            }
            let mut shots: Vec<_> = views.into_iter().map(|(name, eye, target)| (name.to_owned(), place(eye), place(target))).collect();
            // And a few of those who are there, from as close as somebody at the next table.
            if let Some(side) = &stage.drive.wayside {
                let near = |p: &sim::Somebody| (p.at.x - e.x).hypot(p.at.z - e.z);
                let mut there: Vec<_> = side.hospitality.people.iter().filter(|p| p.here && near(p) < 30.).collect();
                there.sort_by(|a, b| near(a).total_cmp(&near(b)));
                shots.extend(there.iter().step_by((there.len() / 4).max(1)).take(4).enumerate().map(|(k, p)| {
                    let at = glam::DVec3::new(p.at.x, p.at.y + if p.seated > 0.5 { 1. } else { 1.25 }, p.at.z);
                    let turn = p.yaw + 0.5;
                    (format!("who{k}"), at + glam::DVec3::new(turn.sin() * 2.1, 0.35, turn.cos() * 2.1), at)
                }));
            }
            for (k, (name, eye, target)) in shots.into_iter().enumerate() {
                stage.look_at(eye, target);
                for _ in 0..if k == 0 { 420 } else if name.starts_with("who") { 3 } else { 45 } {
                    stage.advance(1. / 60., &mut input);
                    stage.draw(&shot.view, shot.size, 1. / 60.);
                    handle.device.poll(wgpu::Maintain::Wait);
                }
                shot.save(&handle, &Path::new(folder).join(format!("{short}_{hour:04.1}_{name}.png")))?;
            }
            println!("{} at {hour}: {:?}", e.name, stage.vehicles());
        }
    }
    Ok(())
}

/// One visit from the moment a vehicle turns toward a place until it is gone, in a picture every few seconds.
pub fn visit(folder: &str, only: &str, hour: f32) -> anyhow::Result<()> {
    std::fs::create_dir_all(folder)?;
    let gpu = Gpu::new(&Gpu::instance(), None)?;
    let handle = Gpu { adapter: gpu.adapter.clone(), device: gpu.device.clone(), queue: gpu.queue.clone(), name: gpu.name.clone() };
    let mut stage = Stage::new(gpu, CAPTURE, Settings::default(), "Kullu", "Manali", 10.)?;
    let shot = Capture::new(&handle.device, [1280, 720]);
    let mut input = Input::default();
    input.press(winit::keyboard::KeyCode::Space, false);
    stage.hour = hour;
    anyhow::ensure!(stage.dhaba(only), "there is no dhaba called {only}");
    let land = stage.drive.land.clone();
    let at = stage.drive.at();
    let e = world::establishments_of(&land).iter().min_by(|a, b| (a.x - at.x).hypot(a.z - at.z).total_cmp(&(b.x - at.x).hypot(b.z - at.z))).unwrap();
    let place = |[u, up, v]: [f64; 3]| {
        let p = e.world(u, up + e.stand(u, v), v);
        glam::DVec3::new(p.x, p.y, p.z)
    };
    // Whoever is on the way to a space when nobody has pulled in yet.
    let coming = |stage: &Stage| {
        let flow = stage.drive.flow.as_ref()?;
        flow.vehicles.iter().zip(stage.cars()).position(|(v, car)| v.here && v.berth().is_some() && !v.parked() && (car.at.x - e.x).hypot(car.at.z - e.z) < 75.)
    };
    let mut waited = 0;
    let who = loop {
        if let Some(k) = coming(&stage) {
            break k;
        }
        waited += 1;
        anyhow::ensure!(waited < 20 * 3600, "nobody came for twenty minutes");
        stage.advance(1. / 60., &mut input);
        stage.look_at(place([-3., 3.2, 17.]), place([3., 1., 2.]));
        if waited % 12 == 0 {
            stage.draw(&shot.view, shot.size, 0.1);
            handle.device.poll(wgpu::Maintain::Wait);
        }
    };
    println!("{} s until vehicle {who} comes to {}", waited / 60, e.name);
    let (mut n, mut parked, mut after) = (0, 0, 0);
    for tick in 0..14 * 3600 {
        stage.advance(1. / 60., &mut input);
        let car = stage.cars()[who];
        let flow = stage.drive.flow.as_ref().unwrap();
        let v = &flow.vehicles[who];
        let still = v.silent();
        parked += i32::from(still);
        // Closer pictures while something goes on, and few while they sit and eat.
        let every = if still && parked > 40 * 60 { 40 * 60 } else { 180 };
        if v.berth().is_none() {
            after += 1;
        }
        if tick % 3 == 0 || tick % every == 0 {
            // From the road side, a little behind it.
            let ahead = car.turn * glam::Vec3::Z;
            let from = car.at + (ahead * -9. + glam::Vec3::new(-ahead.z, 0., ahead.x) * 5.5 + glam::Vec3::Y * 2.6).as_dvec3();
            stage.look_at(from, car.at + glam::DVec3::Y * 0.9);
            stage.draw(&shot.view, shot.size, 0.05);
            handle.device.poll(wgpu::Maintain::Wait);
        }
        if tick % every == 0 {
            shot.save(&handle, &Path::new(folder).join(format!("{n:02}.png")))?;
            println!("{n:02}: {:.0} s, {:.1} m/s, signals {:?}, {}", tick as f32 / 60., car.speed, car.signal, if still { "engine off" } else { "engine on" });
            n += 1;
        }
        if after > 6 * 60 {
            break;
        }
    }
    Ok(())
}

/// What the life at each place costs, with everybody there and without them by turns, in the same view.
pub fn dhaba_times(only: &str, yard: bool) -> anyhow::Result<()> {
    let gpu = Gpu::new(&Gpu::instance(), None)?;
    let handle = Gpu { adapter: gpu.adapter.clone(), device: gpu.device.clone(), queue: gpu.queue.clone(), name: gpu.name.clone() };
    let mut stage = Stage::new(gpu, CAPTURE, Settings::default(), "Kullu", "Manali", 10.)?;
    stage.renderer.measure_every(1);
    let shot = Capture::new(&handle.device, [1920, 1080]);
    let mut input = Input::default();
    input.press(winit::keyboard::KeyCode::Space, false);
    let land = stage.drive.land.clone();
    println!("graphics and processor, middle of 200 pictures each at 1080p: without anybody, with everybody, the difference");
    for e in world::establishments_of(&land) {
        let short = format!("{:?}", e.kind).to_lowercase();
        if !only.split(',').any(|o| short.contains(o)) {
            continue;
        }
        for hour in [13., 19.3] {
            stage.hour = hour;
            anyhow::ensure!(stage.call_at(e), "no road to {}", e.name);
            let place = |[u, up, v]: [f64; 3]| {
                let p = e.world(u, up + e.stand(u, v), v);
                glam::DVec3::new(p.x, p.y, p.z)
            };
            if yard {
                stage.look_at(place([6., 32., 38.]), place([0., 0., 1.]));
            } else {
                stage.look_at(place([-7.5, 1.9, 7.]), place([1., 1.2, -0.5]));
            }
            let mut spent: [[Vec<f32>; 2]; 2] = Default::default();
            for frame in 0..500 + 90 {
                // Blocks of 50 pictures. The first few of each still show what was asked before.
                let with = frame / 50 % 2;
                stage.guests_shown = with == 1;
                stage.advance(1. / 60., &mut input);
                let begun = std::time::Instant::now();
                stage.draw(&shot.view, shot.size, 1. / 60.);
                let own = begun.elapsed().as_secs_f32() * 1000.;
                handle.device.poll(wgpu::Maintain::Wait);
                if frame >= 100 && frame % 50 > 8 {
                    if let Some(t) = stage.renderer.times() {
                        spent[with][0].push(t.total);
                    }
                    spent[with][1].push(own);
                }
            }
            stage.guests_shown = true;
            let people = stage.drive.wayside.as_ref().map_or(0, |w| w.hospitality.people.iter().filter(|p| p.here && (p.at.x - e.x).hypot(p.at.z - e.z) < 60.).count());
            let [off, on] = spent.map(|s| s.map(|mut v| share(&mut v, 0.5)));
            println!("{:11} {hour:4.1} h {people:2} people   graphics {:5.2} {:5.2} {:+.2} ms   processor {:4.2} {:4.2} {:+.2} ms", short, off[0], on[0], on[0] - off[0], off[1], on[1], on[1] - off[1]);
        }
    }
    Ok(())
}

/// Every tunnel: its mouths from the road, from above and from inside, and the truck deep within. `only` picks tunnels by
/// number. With `time` each view is measured with its tunnel and without.
pub fn tunnels(folder: &str, only: &str, hour: f32, time: bool) -> anyhow::Result<()> {
    let gpu = Gpu::new(&Gpu::instance(), None)?;
    let handle = Gpu { adapter: gpu.adapter.clone(), device: gpu.device.clone(), queue: gpu.queue.clone(), name: gpu.name.clone() };
    let mut stage = Stage::new(gpu, CAPTURE, Settings::default(), "Kullu", "Manali", hour)?;
    stage.renderer.measure_every(1);
    let shot = Capture::new(&handle.device, if time { [1920, 1080] } else { [1280, 720] });
    let mut input = Input::default();
    let list = render::bores::tunnels(&stage.drive.land.clone());
    for (k, t) in list.iter().enumerate().filter(|(k, _)| only.is_empty() || only.split(',').any(|o| o.parse() == Ok(*k))) {
        for (e, m) in t.mouths.iter().enumerate() {
            let (at, out) = (glam::DVec3::new(m.x, m.y, m.z), glam::DVec3::new(m.hx, 0., m.hz));
            let left = glam::DVec3::new(m.hz, 0., -m.hx);
            let up = glam::DVec3::Y;
            anyhow::ensure!(stage.set_off(m.x + m.hx * 30., m.z + m.hz * 30.), "no road to tunnel {k}");
            let middle = glam::DVec3::from(t.line[t.line.len() / 2]);
            let views = [
                ("road", at + out * 38. + left * 2. + up * 2.4, at + up * 3.),
                ("above", at + out * 30. - left * 34. + up * 34., at - out * 4.),
                ("inside", at - out * 26. + left * 2. + up * 2.2, at + out * 30. + up * 2.),
                ("deep", middle + left * 2. + up * 2.2, at + up * 2.2),
            ];
            for (name, eye, target) in views.into_iter().take(if e == 0 { 4 } else { 3 }) {
                stage.look_at(eye, target);
                let mut row = format!("tunnel {k}{} {name:7}", ["a", "b"][e]);
                for shown in if time { &[false, true][..] } else { &[true][..] } {
                    stage.tunnels_shown = *shown;
                    let mut totals = vec![];
                    for frame in 0..if time { 150 } else { 70 } {
                        stage.advance(1. / 60., &mut input);
                        stage.draw(&shot.view, shot.size, 1. / 60.);
                        handle.device.poll(wgpu::Maintain::Wait);
                        totals.extend(stage.renderer.times().filter(|_| frame > 50).map(|t| t.total));
                    }
                    row += &format!("  {} {:.2} ms", if *shown { "open" } else { "shut" }, share(&mut totals, 0.5));
                }
                if time {
                    println!("{row}");
                } else {
                    shot.save(&handle, &Path::new(folder).join(format!("{k}{}_{name}.png", ["a", "b"][e])))?;
                }
            }
        }
    }
    Ok(())
}

/// Drives the truck through every tunnel, as a player sees it, and measures.
pub fn through(folder: &str, only: &str, hour: f32) -> anyhow::Result<()> {
    let gpu = Gpu::new(&Gpu::instance(), None)?;
    let handle = Gpu { adapter: gpu.adapter.clone(), device: gpu.device.clone(), queue: gpu.queue.clone(), name: gpu.name.clone() };
    let mut stage = Stage::new(gpu, CAPTURE, Settings::default(), "Kullu", "Manali", hour)?;
    stage.renderer.measure_every(1);
    let shot = Capture::new(&handle.device, [1920, 1080]);
    let list = render::bores::tunnels(&stage.drive.land.clone());
    for (k, t) in list.iter().enumerate().filter(|(k, _)| only.is_empty() || only.split(',').any(|o| o.parse() == Ok(*k))) {
        let [a, b] = t.mouths;
        let [from, to] = [a, b].map(|m| (m.x + m.hx * 50., m.z + m.hz * 50.));
        anyhow::ensure!(stage.set_off_facing(from.0, from.1, 1), "no road to tunnel {k}");
        // Nobody else is in the way, so that each drive takes as long.
        stage.drive.flow = None;
        let mut pilot = crate::drive::Pilot::new(&stage.drive.land.clone(), from, to, 22.).ok_or_else(|| anyhow::anyhow!("no way through tunnel {k}"))?;
        let (mut open, mut under, mut taken, mut low) = (vec![], vec![], 0, f64::INFINITY);
        let mut tick = 0;
        while pilot.left() > 12. && tick < 5400 {
            tick += 1;
            stage.follow_road(&mut pilot);
            let at = stage.drive.at();
            anyhow::ensure!(tick < 300 || stage.drive.speed() > 1., "the truck got stuck in tunnel {k}, {:.0} m before its end", pilot.left());
            let inside = stage.drive.weather.sheltered;
            let road = t.line.iter().min_by(|p, q| (p[0] - at.x).hypot(p[2] - at.z).total_cmp(&(q[0] - at.x).hypot(q[2] - at.z))).map_or(0., |p| p[1]);
            if inside {
                low = low.min((at.y - road).min(3. - (at.y - road)));
            }
            stage.draw(&shot.view, shot.size, 1. / 60.);
            handle.device.poll(wgpu::Maintain::Wait);
            if let Some(times) = stage.renderer.times().filter(|_| tick > 60) {
                if times.total > 30. {
                    println!("  slow: {:.0} ms at {:.1} s, {:?}", times.total, tick as f32 / 60., times.passes.map(|p| p.round()));
                }
                if inside { under.push(times.total) } else { open.push(times.total) }
            }
            if !folder.is_empty() && tick % 75 == 0 && taken < 8 {
                shot.save(&handle, &Path::new(folder).join(format!("{k}_{taken}.png")))?;
                taken += 1;
            }
        }
        anyhow::ensure!(low > 0., "the truck left the road in tunnel {k}");
        println!("tunnel {k}: {:.0} m, through in {:.0} s, graphics outside {:.2} ms, inside {:.2} ms, most {:.2} ms", a.long, tick as f32 / 60., share(&mut open, 0.5), share(&mut under, 0.5), share(&mut open, 1.).max(share(&mut under, 1.)));
    }
    Ok(())
}

/// A repeatable forecourt view, first at opening and then during a delivery.
pub fn stations(folder: &str, hour: f32) -> anyhow::Result<()> {
    let gpu = Gpu::new(&Gpu::instance(), None)?;
    let handle = Gpu { adapter: gpu.adapter.clone(), device: gpu.device.clone(), queue: gpu.queue.clone(), name: gpu.name.clone() };
    let mut stage = Stage::new(gpu, CAPTURE, Settings::default(), "Kullu", "Manali", hour)?;
    stage.next_station();
    stage.renderer.measure_every(1);
    let here = stage.drive.at();
    let (id, &a) = stage.drive.land.stations.iter().enumerate().min_by_key(|(_, a)| (a.x - here.x).hypot(a.z - here.z) as u32).unwrap();
    println!("Forecourt {id} {a:?}");
    let shot = Capture::new(&handle.device, [1920, 1080]);
    std::fs::create_dir_all(folder)?;
    let at = |u, d, h| {
        let p = a.at(u, d);
        glam::DVec3::new(p.x, p.y + h, p.z)
    };
    for (name, ticks, eye) in [("approach", 150, at(-16., -10., 6.)), ("delivery", 3600, at(13., -3., 3.)), ("turnout", 135, at(-12., -31., 23.))] {
        let mut times = Vec::new();
        for i in 0..ticks {
            stage.roll(1. / 60., sim::ControlInput { handbrake: true, ..sim::NEUTRAL_INPUT });
            if ticks - i <= 135 {
                stage.look_at(eye, at(0., 8., 2.1));
                stage.draw(&shot.view, shot.size, 1. / 60.);
                handle.device.poll(wgpu::Maintain::Wait);
                if ticks - i <= 90 {
                    times.extend(stage.renderer.times().map(|t| t.total));
                }
            }
        }
        println!("{name} scene GPU p50 {:.2} ms p95 {:.2} ms", share(&mut times, 0.5), share(&mut times, 0.95));
        shot.save(&handle, &Path::new(folder).join(format!("{name}.png")))?;
    }
    // Park in a free lane and click through a real sale in the driving HUD.
    use egui::{Event, PointerButton};
    // Customers can arrive from either end. Wait until the bay actually clears.
    let vacant = |stage: &Stage| !stage.drive.flow.as_ref().unwrap().vehicles.iter().any(|v| {
        let (u, d) = a.local(v.being.x, v.being.z);
        v.here && (d - a.lane(1)).abs() < 2.5 && u.abs() < 5. + v.kind.length * 0.5
    });
    for _ in 0..60 * 120 {
        if vacant(&stage) { break; }
        stage.roll(1. / 60., sim::ControlInput { handbrake: true, ..sim::NEUTRAL_INPUT });
    }
    anyhow::ensure!(vacant(&stage), "pump lane still occupied");
    let p = a.at(0., a.lane(1));
    let sim::SimWorld { trucks, map, physics, origin, .. } = &mut stage.drive.sim;
    trucks[0].place_at(map, physics, world::SpawnPad { x: p.x - origin.0, z: p.z - origin.1, yaw: a.hx.atan2(a.hz) });
    stage.drive.cabin.engine = crate::cabin::Engine::Off;
    for _ in 0..120 {
        stage.roll(1. / 60., sim::NEUTRAL_INPUT);
    }
    stage.toggle_fly();
    let mut overlay = crate::overlay::Overlay::new(&handle, CAPTURE, &stage);
    let mut frame = |events| {
        stage.roll(1. / 60., sim::NEUTRAL_INPUT);
        let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920., 1080.))), events, ..Default::default() };
        overlay.frame(&handle, &mut stage, raw, &shot.view, &crate::panel::Info { dt: 1. / 60., chip: &handle.name, size: shot.size, low_range: false });
        handle.device.poll(wgpu::Maintain::Wait);
        overlay.ctx.data(|d| d.get_temp::<egui::Rect>(egui::Id::new("10 L")))
    };
    for _ in 0..45 {
        frame(vec![]);
    }
    shot.save(&handle, &Path::new(folder).join("pump.png"))?;
    let pos = frame(vec![]).ok_or_else(|| anyhow::anyhow!("no pump controls"))?.center();
    frame(vec![Event::PointerMoved(pos)]);
    for pressed in [true, false] {
        frame(vec![Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() }]);
    }
    for (name, ticks) in [("filling", 320), ("receipt", 370)] {
        for _ in 0..ticks {
            stage.roll(1. / 60., sim::NEUTRAL_INPUT);
        }
        let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920., 1080.))), ..Default::default() };
        for _ in 0..6 {
            overlay.frame(
                &handle,
                &mut stage,
                raw.clone(),
                &shot.view,
                &crate::panel::Info { dt: 1. / 60., chip: &handle.name, size: shot.size, low_range: false },
            );
            handle.device.poll(wgpu::Maintain::Wait);
        }
        shot.save(&handle, &Path::new(folder).join(format!("{name}.png")))?;
    }
    anyhow::ensure!(stage.drive.flow.as_ref().and_then(|f| f.fuel.sale).is_some_and(|s| s.done && (s.filled - 10.).abs() < 0.001), "sale not completed");
    Ok(())
}

/// Reproduce a departure after letting the real traffic simulation run at the pumps.
/// --hide-traffic toggles drawing only. Keep the same vehicles, controls and collisions.
pub fn departure(hour: f32, wait: f32, hide: bool) -> anyhow::Result<()> {
    let gpu = Gpu::new(&Gpu::instance(), None)?;
    let device = gpu.device.clone();
    let mut stage = Stage::new(gpu, CAPTURE, Settings::default(), "Kullu", "Manali", hour)?;
    stage.next_station();
    stage.traffic_shown = !hide;
    stage.renderer.measure_every(1);
    let here = stage.drive.at();
    let land = stage.drive.land.clone();
    let a = *land.stations.iter().min_by_key(|a| (a.x - here.x).hypot(a.z - here.z) as u32).unwrap();
    let shot = Capture::new(&device, [1920, 1080]);
    let p = a.at(0., a.lane(1));
    let sim::SimWorld { trucks, map, physics, origin, .. } = &mut stage.drive.sim;
    trucks[0].place_at(map, physics, world::SpawnPad { x: p.x - origin.0, z: p.z - origin.1, yaw: a.hx.atan2(a.hz) });
    stage.drive.cabin.engine = crate::cabin::Engine::Off;
    let dt = 1. / 60.;
    for _ in 0..(wait * 60.) as usize {
        stage.roll(dt, sim::NEUTRAL_INPUT);
    }
    let net = world::RoadNet::new(&land);
    let mut frames = Vec::new();
    let mut gpu = Vec::new();
    let mut cpu = Vec::new();
    let mut sim = Vec::new();
    let mut last = None;
    let mut previous = None;
    for i in 0..1020 {
        if i == 120 {
            stage.drive.cabin.engine = crate::cabin::Engine::Running;
        }
        let at = stage.drive.at();
        let (u, d) = a.local(at.x, at.z);
        let forward = u + 6. + 0.4 * stage.drive.speed() as f64;
        let t = ((forward - 6.) / 27.).clamp(0., 1.);
        let edge = a.paved + a.lane(1);
        let target = net.spot(a.road, a.s + forward * f64::from(a.way), f64::from(a.way) * (edge + (1.85 - edge) * t * t * (3. - 2. * t)));
        let aim = stage.drive.turn().inverse() * glam::Vec3::new((target.x - at.x) as f32, 0., (target.z - at.z) as f32);
        let steer = (5.3 * aim.x / aim.length_squared().max(1.)).atan() / 0.53;
        let throttle = ((if u < 28. { 6.5 } else { 13. }) - stage.drive.speed()).clamp(0., 1.);
        let start = Instant::now();
        stage.roll(dt, sim::ControlInput { throttle: throttle.into(), steer: steer.clamp(-1., 1.).into(), ..sim::NEUTRAL_INPUT });
        sim.push(start.elapsed().as_secs_f32() * 1000.);
        stage.draw(&shot.view, shot.size, dt);
        cpu.push(start.elapsed().as_secs_f32() * 1000.);
        let index = stage.renderer.core.queue.submit([]);
        if let Some(old) = previous.replace(index) {
            device.poll(wgpu::Maintain::WaitForSubmissionIndex(old));
        }
        frames.push(start.elapsed().as_secs_f32() * 1000.);
        if let Some(times) = stage.renderer.times().filter(|s| Some(s.frame) != last) {
            last = Some(times.frame);
            gpu.push(times.total);
        }
        if i % 60 == 59 {
            println!(
                "t {} u {u:.1} d {d:.1} speed {:.1} cars {:?} frame {:.2}/{:.2}/{:.2} gpu {:.2}/{:.2} cpu {:.2}/{:.2} sim {:.2}/{:.2} late {}",
                i / 60,
                stage.drive.speed(),
                stage.vehicles(),
                share(&mut frames, 0.5),
                share(&mut frames, 0.95),
                share(&mut frames, 1.),
                share(&mut gpu, 0.5),
                share(&mut gpu, 0.95),
                share(&mut cpu, 0.95),
                share(&mut cpu, 1.),
                share(&mut sim, 0.95),
                share(&mut sim, 1.),
                stage.missing()
            );
            frames.clear();
            gpu.clear();
            cpu.clear();
            sim.clear();
        }
    }
    Ok(())
}

/// The first picture and the way down from it, as a player sees them. Presses the button, and makes sure that the keys do
/// nothing before that, that the scenery is there on arrival, and that the truck can then be driven.
pub fn opening(folder: &str, from: &str, to: &str, hour: f32) -> anyhow::Result<()> {
    use crate::overlay::Overlay;
    use crate::panel::Info;
    use egui::{Event, Id, PointerButton, Rect};
    use winit::keyboard::KeyCode as K;
    std::fs::create_dir_all(folder)?;
    let gpu = Gpu::new(&Gpu::instance(), None)?;
    let handle = Gpu { adapter: gpu.adapter.clone(), device: gpu.device.clone(), queue: gpu.queue.clone(), name: gpu.name.clone() };
    let mut stage = Stage::new(gpu, CAPTURE, Settings::default(), from, to, hour)?;
    stage.renderer.measure_every(1);
    stage.showers.pass = true;
    // The worst weather that is to come over the truck, which nobody may notice.
    let (p, seed, hours) = (stage.drive.at(), stage.drive.weather.seed, stage.drive.weather.hours);
    let rain = |h: f64| sim::forecast(seed, p.x, p.y, p.z, h).rain;
    let worst = (0..2400).map(|k| hours + f64::from(k) * 0.1).max_by(|a, b| rain(*a).total_cmp(&rain(*b))).unwrap_or(hours);
    println!("the forecast is {:.2} of rain", rain(worst));
    stage.drive.weather.hours = worst;
    stage.showers.wave_off();
    stage.open();
    let shot = Capture::new(&handle.device, [1440, 810]);
    let mut overlay = Overlay::new(&handle, CAPTURE, &stage);
    let mut input = Input::default();
    let mut wettest = 0f64;
    let (mut most, mut graphics, mut slow) = (0, vec![], vec![]);
    let mut run = |overlay: &mut Overlay, stage: &mut Stage, input: &mut Input, events: Vec<Event>| {
        let begun = Instant::now();
        stage.advance(1. / 60., input);
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440., 810.))), events, ..Default::default() };
        overlay.frame(&handle, stage, raw, &shot.view, &Info { dt: 1. / 60., chip: &handle.name, size: shot.size, low_range: false });
        slow.push(begun.elapsed().as_secs_f32() * 1000.);
        handle.device.poll(wgpu::Maintain::Wait);
        graphics.extend(stage.renderer.times().map(|t| t.total));
        most = most.max(stage.missing());
        wettest = wettest.max(stage.drive.weather.now.rain).max(stage.drive.weather.wet);
    };
    let save = |name: &str| shot.save(&handle, Path::new(&format!("{folder}/{name}.png")));
    let at = stage.drive.at();
    for key in [K::Escape, K::KeyM, K::KeyF, K::KeyW, K::Digit1] {
        anyhow::ensure!(overlay.panel.key(key, &mut stage), "{key:?} gets past the first picture");
    }
    for frame in 0..240 {
        run(&mut overlay, &mut stage, &mut input, vec![]);
        if frame == 60 {
            save("0_title")?;
        }
    }
    anyhow::ensure!(stage.opening.as_ref().is_some_and(|o| o.waits()) && !overlay.panel.paused(), "the first picture does not wait");
    let rect = overlay.ctx.data(|d| d.get_temp::<Rect>(Id::new("Start"))).ok_or_else(|| anyhow::anyhow!("there is no button"))?;
    let button = |pressed| Event::PointerButton { pos: rect.center(), button: PointerButton::Primary, pressed, modifiers: Default::default() };
    for event in [Event::PointerMoved(rect.center()), button(true), button(false)] {
        run(&mut overlay, &mut stage, &mut input, vec![event]);
    }
    anyhow::ensure!(stage.opening.as_ref().is_some_and(|o| !o.waits()), "the button does nothing");
    let mut frames = 0;
    let mut before = stage.view();
    while stage.opening.is_some() {
        run(&mut overlay, &mut stage, &mut input, vec![]);
        frames += 1;
        if frames % 39 == 0 {
            save(&format!("1_down_{:02}", frames / 39))?;
            println!("{:.1} s: {:.0} m from the truck, {} sheets of ground missing, pictures take {:.1} ms", f64::from(frames) / 60., stage.view().eye.distance(at), stage.missing(), stage.renderer.times().map_or(0., |t| t.total));
        }
        anyhow::ensure!(frames < 600, "the view never arrives");
        if stage.opening.is_some() {
            before = stage.view();
        }
    }
    let now = stage.view();
    println!("arrived after {frames} pictures: the last step is {:.3} m and {:.4} radians, {} sheets of ground missing", now.eye.distance(before.eye), now.forward.angle_between(before.forward), stage.missing());
    anyhow::ensure!(now.eye.distance(before.eye) < 0.1 && now.forward.angle_between(before.forward) < 0.01, "the view jumps on arrival");
    save("2_arrived")?;
    for _ in 0..90 {
        run(&mut overlay, &mut stage, &mut input, vec![]);
    }
    save("3_settled")?;
    anyhow::ensure!(stage.drive.at().distance(at) < 0.5, "the truck moved {:.1} m by itself", stage.drive.at().distance(at));
    anyhow::ensure!(!overlay.panel.key(K::KeyW, &mut stage), "the pedal does not reach the truck");
    input.press(K::KeyW, false);
    for _ in 0..180 {
        run(&mut overlay, &mut stage, &mut input, vec![]);
    }
    anyhow::ensure!(stage.drive.at().distance(at) > 3., "the truck does not drive");
    save("4_driving")?;
    // Once more with the keys: Enter starts, a second press goes straight to the truck, and it can also back away.
    input = Input::default();
    for _ in 0..240 {
        input.press(K::Space, false);
        run(&mut overlay, &mut stage, &mut input, vec![]);
    }
    input.clear();
    stage.open();
    let at = stage.drive.at();
    for _ in 0..20 {
        run(&mut overlay, &mut stage, &mut input, vec![]);
    }
    overlay.panel.key(K::Enter, &mut stage);
    for _ in 0..60 {
        run(&mut overlay, &mut stage, &mut input, vec![]);
    }
    anyhow::ensure!(stage.opening.as_ref().is_some_and(|o| !o.waits()), "Enter does not start");
    overlay.panel.key(K::Enter, &mut stage);
    anyhow::ensure!(stage.opening.is_none(), "a second press does not skip the way down");
    for _ in 0..60 {
        run(&mut overlay, &mut stage, &mut input, vec![]);
    }
    save("5_skipped")?;
    anyhow::ensure!(stage.drive.at().distance(at) < 0.3, "the truck rolls away");
    input.press(K::KeyS, false);
    for _ in 0..180 {
        run(&mut overlay, &mut stage, &mut input, vec![]);
    }
    anyhow::ensure!(stage.drive.at().distance(at) > 2., "the truck does not back away");
    // Pausing at speed in the rain, and going on as if nothing had happened.
    input.clear();
    input.press(K::KeyW, false);
    stage.sky = Sky::RAIN;
    let mut wait = |stage: &mut Stage, overlay: &mut Overlay, frames: u32| {
        for _ in 0..frames {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440., 810.))), ..Default::default() };
            if !overlay.panel.paused() && stage.aside().is_none() {
                stage.advance(1. / 60., &mut input);
            }
            overlay.frame(&handle, stage, raw, &shot.view, &Info { dt: 1. / 60., chip: &handle.name, size: shot.size, low_range: false });
            handle.device.poll(wgpu::Maintain::Wait);
        }
    };
    wait(&mut stage, &mut overlay, 420);
    let (speed, view) = (stage.drive.speed(), stage.view());
    save("6_rain")?;
    overlay.panel.key(K::Escape, &mut stage);
    for k in 0..4 {
        wait(&mut stage, &mut overlay, 30);
        save(&format!("7_paused_{k}"))?;
    }
    overlay.panel.key(K::Escape, &mut stage);
    let mut frames = 0;
    let mut last = stage.view();
    while stage.aside().is_some() {
        last = stage.view();
        wait(&mut stage, &mut overlay, 1);
        frames += 1;
        anyhow::ensure!(frames < 200, "the view does not come back");
    }
    println!("paused at {:.0} km/h and back after {frames} pictures at {:.0} km/h, {:.3} m from where the view was", speed * 3.6, stage.drive.speed() * 3.6, stage.view().eye.distance(view.eye));
    anyhow::ensure!(stage.drive.speed() == speed && speed > 5. && stage.view().eye.distance(view.eye) < 0.01 && last.eye.distance(view.eye) < 0.2, "the menu changes the drive");
    save("8_back")?;
    anyhow::ensure!(wettest == 0., "it rains at the start");
    println!("at most {most} sheets missing. Graphics p50 {:.1} p99 {:.1} ms, processor p50 {:.1} p99 {:.1} ms", share(&mut graphics, 0.5), share(&mut graphics, 0.99), share(&mut slow, 0.5), share(&mut slow, 0.99));
    Ok(())
}
