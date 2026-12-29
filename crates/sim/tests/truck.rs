//! How the truck pulls, stops, turns and climbs, on ground that is made for each test.
use sim::{ControlInput, SimWorld, NEUTRAL_INPUT};
use std::f64::consts::PI;
use world::{value_noise, GameMap, GroundLookup, SpawnPad, Surface};

const SIZE: f64 = 1600.;
const CELLS: usize = 800;

/// A square of one kind of ground, as high as `height` says.
fn field(surface: Surface, height: impl Fn(f64, f64) -> f64) -> SimWorld {
    let cell = SIZE / CELLS as f64;
    let at = |i: usize| i as f64 * cell - SIZE / 2.;
    let heights = (0..=CELLS).flat_map(|j| (0..=CELLS).map(move |i| (i, j))).map(|(i, j)| height(at(i), at(j)) as f32).collect();
    let ground = GroundLookup::Window { surfaces: vec![surface as u8; CELLS * CELLS], water: vec![f32::NEG_INFINITY; CELLS * CELLS] };
    SimWorld::new(GameMap { id: "field".into(), size: SIZE, cell_size: cell, cells: CELLS, heights, ground, ..GameMap::default() })
}

fn start(sim: &mut SimWorld, x: f64, z: f64, yaw: f64) {
    sim.add_truck("a", Some(SpawnPad { x, z, yaw }));
    for _ in 0..60 {
        sim.step(&[("a", ControlInput { handbrake: true, ..NEUTRAL_INPUT })]);
    }
}

fn speed(sim: &SimWorld) -> f64 {
    sim.trucks[0].forward_speed(&sim.physics)
}

/// Seconds to each of some speeds in km/h with the pedal down on a slope of `grade`, and the speed after 45 s.
fn sprint(surface: Surface, grade: f64) -> (Vec<Option<f64>>, f64) {
    let mut sim = field(surface, |_, z| 500. + z * grade);
    start(&mut sim, 0., -760., 0.);
    let marks = [40., 60., 80., 100.];
    let mut times = vec![None; marks.len()];
    let mut last = 0.;
    for t in 0..60 * 45 {
        sim.step(&[("a", ControlInput { throttle: 1., ..NEUTRAL_INPUT })]);
        if sim.trucks[0].position(&sim.physics).z > 760. {
            break;
        }
        last = speed(&sim) * 3.6;
        for (m, time) in marks.iter().zip(&mut times) {
            if last >= *m && time.is_none() {
                *time = Some(f64::from(t) / 60.);
            }
        }
    }
    (times, last)
}

/// Metres climbed along the slope in ten seconds from a standstill, on ground with bumps of some height.
fn climb(surface: Surface, grade: f64, bumps: f64, low_range: bool) -> f64 {
    let mut sim = field(surface, |x, z| 500. + z * grade + (value_noise(x * 0.33, z * 0.33, 5) - 0.5) * 2. * bumps);
    start(&mut sim, 0., -300., 0.);
    let from = sim.trucks[0].position(&sim.physics);
    for _ in 0..600 {
        sim.step(&[("a", ControlInput { throttle: 1., low_range, ..NEUTRAL_INPUT })]);
    }
    let p = sim.trucks[0].position(&sim.physics);
    (p.z - from.z) * (1. + grade * grade).sqrt()
}

/// Passing needs a run-up. A steep grade should keep the truck below 60.
#[test]
fn pulls_like_a_diesel_among_the_others() {
    for (grade, forty, top) in [(0., 4.2..5.1, 116. ..125.), (0.05, 5. ..6., 88. ..100.), (0.08, 5.8..6.8, 71. ..80.), (0.12, 7. ..8.5, 44. ..52.)] {
        let (times, last) = sprint(Surface::Tarmac, grade);
        println!("tarmac, {:.0} % up: 40/60/80/100 km/h after {times:.1?} s, {last:.0} km/h in the end", grade * 100.);
        assert!(times[0].is_some_and(|t| forty.contains(&t)) && top.contains(&last), "{grade}: {times:?} {last}");
        if grade == 0. {
            assert!((8. ..9.).contains(&times[1].unwrap()));
            assert!((13. ..14.6).contains(&times[2].unwrap()));
            assert!((22. ..26.).contains(&times[3].unwrap()));
        } else if grade >= 0.12 {
            assert!(times[1].is_none());
        } else {
            assert!((10. ..16.).contains(&times[1].unwrap()));
        }
    }
}

#[test]
fn low_range_climbs_what_high_range_cannot() {
    let at = |surface, degrees: f64, bumps, low| climb(surface, (degrees * PI / 180.).tan(), bumps, low);
    for (surface, bumps, degrees) in [(Surface::Grass, 0.3, 30.), (Surface::Soil, 0.3, 30.), (Surface::Gravel, 0.2, 30.), (Surface::Rock, 0.4, 35.), (Surface::Snow, 0.1, 20.), (Surface::Mud, 0.1, 25.)] {
        let (high, low) = (at(surface, degrees, bumps, false), at(surface, degrees, bumps, true));
        println!("{} at {degrees}°: {high:.0} m up in ten seconds, and {low:.0} m in low range", surface.properties().name);
        assert!(low > 15. && low > high * 1.4, "{surface:?} {high} {low}");
    }
    // Nothing on wheels goes up these.
    for (surface, degrees) in [(Surface::Grass, 40.), (Surface::Snow, 28.), (Surface::Mud, 33.)] {
        assert!(at(surface, degrees, 0.1, true) < 0., "{surface:?}");
    }
}

#[test]
fn low_range_holds_on_a_slope_and_walks_down_it() {
    for grade in [0.2, 0.35, 0.5] {
        let run = |grade: f64, way: f64, before: usize| {
            let mut sim = field(Surface::Grass, |_, z| 500. + z * grade);
            start(&mut sim, 0., 0., if way > 0. { 0. } else { PI });
            let low = ControlInput { low_range: true, ..NEUTRAL_INPUT };
            for _ in 0..before {
                sim.step(&[("a", ControlInput { throttle: 1., ..low })]);
            }
            // Long enough to roll to a stop.
            for _ in 0..240 {
                sim.step(&[("a", low)]);
            }
            let from = sim.trucks[0].position(&sim.physics);
            for _ in 0..600 {
                sim.step(&[("a", low)]);
            }
            let p = sim.trucks[0].position(&sim.physics);
            (from.z - p.z, speed(&sim))
        };
        let (rolled, _) = run(grade, 1., 180);
        let (_, pace) = run(grade, -1., 90);
        println!("{:.0} %: {rolled:.2} m back in ten seconds, {:.1} km/h down", grade * 100., pace * 3.6);
        assert!(rolled.abs() < 0.3 && (0. ..4.).contains(&pace), "{grade}: {rolled} {pace}");
    }
}

#[test]
fn turns_nearly_as_tightly_in_low_range() {
    let circle = |low_range| {
        let mut sim = field(Surface::Grass, |_, _| 0.);
        start(&mut sim, 0., 0., 0.);
        let (mut least, mut most) = (f64::MAX, f64::MIN);
        for t in 0..60 * 40 {
            let throttle = if speed(&sim) < 2. { 0.5 } else { 0. };
            sim.step(&[("a", ControlInput { throttle, steer: 1., low_range, ..NEUTRAL_INPUT })]);
            if t > 300 {
                let x = sim.trucks[0].position(&sim.physics).x;
                (least, most) = (least.min(x), most.max(x));
            }
        }
        most - least
    };
    let (high, low) = (circle(false), circle(true));
    println!("circles of {high:.1} m, and {low:.1} m in low range");
    assert!(high < 11. && low < high * 1.35, "{high} {low}");
}

/// Climbs the hillside beside a place for two minutes, on the line that somebody with eyes would take. Gives metres risen,
/// the steepest nose in degrees while it moved up, and whether it rolled over.
fn hillside(land: &std::sync::Arc<world::Land>, name: &str, low_range: bool) -> (f64, f64, bool) {
    use sim::{Journey, JourneyOptions, Supply};
    use world::{Cover, Vec3};
    let p = land.data.places.iter().find(|p| p.name == name).unwrap();
    let height = |x: f64, z: f64| land.height_at(x, z, &[]);
    let slope_at = |x: f64, z: f64| ((height(x + 6., z) - height(x - 6., z)) / 12., (height(x, z + 6.) - height(x, z - 6.)) / 12.);
    let wild = |x: f64, z: f64| {
        let (gx, gz) = slope_at(x, z);
        matches!(land.use_at(x, z, height(x, z), gx.hypot(gz)), Cover::Trees | Cover::Grass | Cover::Shrub | Cover::Bare | Cover::Orchard)
    };
    // The nearest hillside that begins gently.
    let spot = (6..200).flat_map(|k| (0..12).map(move |a| (f64::from(k) * 8., f64::from(a) * PI / 6.))).map(|(r, a)| (p.x + r * a.sin(), p.z + r * a.cos())).find(|&(x, z)| {
        let (gx, gz) = slope_at(x, z);
        let g = gx.hypot(gz);
        (0.12..0.35).contains(&g) && wild(x, z) && wild(x + gx / g * 30., z + gz / g * 30.) && land.road_gap(x, z, 30.) > 12. && height(x + gx / g * 90., z + gz / g * 90.) - height(x, z) > 25.
    });
    let (x, z) = spot.expect("a hillside");
    let (gx, gz) = slope_at(x, z);
    let mut j = Journey::new(land.clone(), SpawnPad { x, z, yaw: gx.atan2(gz) }, JourneyOptions { hour: 11., seed: 1, supply: Supply::Here });
    let base = height(x, z);
    let (mut best, mut back, mut still, mut rolled, mut steepest) = (0f64, 0, 0, false, 0f64);
    let (mut goal, mut side) = (gx.atan2(gz), 1.);
    for t in 0..60 * 120 {
        let q = j.truck().rotation(&j.sim.physics);
        let yaw = (2. * (q.x * q.z + q.w * q.y)).atan2(1. - 2. * (q.x * q.x + q.y * q.y));
        let at = j.truck().position(&j.sim.physics);
        let v = j.truck().forward_speed(&j.sim.physics);
        if t % 12 == 0 {
            let (wx, wz) = (at.x + j.sim.origin.0, at.z + j.sim.origin.1);
            let look = |a: f64| {
                let (sin, cos) = a.sin_cos();
                let rise = |d: f64| height(wx + sin * d, wz + cos * d) - height(wx, wz);
                let grade = rise(9.) / 9.;
                let worst = [2., 4., 6., 8.].into_iter().fold(0f64, |w, d| w.max((rise(d + 1.5) - rise(d)) / 1.5));
                let n = (1. + grade * grade).sqrt();
                let clear = [-1., 0., 1.].into_iter().fold(14f64, |c, s| c.min(j.sim.cast_static(Vec3::new(at.x + cos * s, at.y + 0.7, at.z - sin * s), Vec3::new(sin / n, grade / n, cos / n), 14.)));
                let turn = (a - yaw).sin().atan2((a - yaw).cos()).abs();
                grade.min(0.45) - (worst - 0.6).max(0.) * 1.5 - (12. - clear).max(0.) * 0.12 - turn * 0.14
            };
            let options = (-14..=14).map(|k| yaw + f64::from(k) * 0.12);
            goal = options.map(|a| (look(a), a)).max_by(|a, b| a.0.total_cmp(&b.0)).unwrap().1;
        }
        let off = (goal - yaw).sin().atan2((goal - yaw).cos());
        let nose = (2. * (q.y * q.z - q.w * q.x)).asin().abs() * 180. / PI;
        still = if v.abs() < 0.25 && back == 0 { still + 1 } else { 0 };
        if still > 90 {
            (back, side, still) = (130, -side, 0);
        }
        back = (back - 1).max(0);
        let input = if back > 0 { ControlInput { brake: 0.6, steer: side, low_range, ..NEUTRAL_INPUT } } else { ControlInput { throttle: if v > 5. { 0.2 } else { 1. }, steer: (off * 2.).clamp(-1., 1.), low_range, ..NEUTRAL_INPUT } };
        j.step(input, false);
        best = best.max(at.y - base);
        if v > 0.8 && t > 120 && best < at.y - base + 0.3 {
            steepest = steepest.max(nose);
        }
        rolled |= t > 60 && j.truck().uprightness(&j.sim.physics) < 0.2;
    }
    (best, steepest, rolled)
}

#[test]
fn low_range_gets_up_real_hillsides() {
    let land = std::sync::Arc::new(world::Land::load(include_bytes!("../../../assets/himachal.world")).unwrap());
    let names = ["Kullu", "Manali", "Naggar", "Marhi", "Mandi", "Shimla", "Bhuntar"];
    let work: Vec<_> = names.into_iter().map(|n| { let land = land.clone(); (n, std::thread::spawn(move || hillside(&land, n, true))) }).collect();
    let mut all = 0.;
    for (n, w) in work {
        let (rise, nose, rolled) = w.join().unwrap();
        println!("{n}: {rise:.0} m up, {nose:.0}° at the steepest{}", if rolled { ", and over" } else { "" });
        all += rise;
    }
    assert!(all > 200., "{all}");
}
