use super::*;
use std::sync::OnceLock;

fn land() -> Arc<Land> {
    static LAND: OnceLock<Arc<Land>> = OnceLock::new();
    LAND.get_or_init(|| Arc::new(Land::load(include_bytes!("../../../../assets/himachal.world")).unwrap().enliven())).clone()
}

const QUIET: Senses = Senses { eye: DVec3::ZERO, gaze: None, drift: Vec3::ZERO, hour: 10., wind: 0.2, clouds: 0.2, wet: 0., snow: 3900., vehicles: &[], noises: &[], perch: None };

fn eye(name: &str) -> DVec3 {
    let land = land();
    let p = land.data.places.iter().find(|p| p.name == name).unwrap();
    DVec3::new(p.x, land.smooth_at(p.x, p.z) + 4., p.z)
}

fn run(birds: &mut Birds, s: &Senses, seconds: f32) {
    for _ in 0..(seconds / STEP) as usize {
        birds.update(s, STEP + 1e-5);
    }
}

/// A single flock on the best place of a kind around, and nobody else.
fn alone(kind: BirdKind, count: usize, at: HauntKind, near: &str) -> (Birds, Haunt, DVec3) {
    let mut birds = Birds::new(land(), 5);
    let eye = eye(near);
    birds.haunts.follow(eye, true);
    birds.eye = Some(eye);
    birds.arriving = false;
    let haunt = *birds.haunts.all().filter(|h| h.kind == at).min_by(|a, b| a.at.distance(eye).total_cmp(&b.at.distance(eye))).unwrap();
    let mut f = Flock::new(1, kind, count, haunt.at, Luck::new(9));
    f.visit(haunt, at.ground(), &birds.haunts);
    f.settle();
    f.left = 500.;
    f.trust = 0.4;
    f.hunger = 0.9;
    birds.flocks.push(f);
    birds.remember();
    // Nobody else comes.
    birds.asks = 1e9;
    (birds, haunt, haunt.at)
}

#[test]
fn country_is_found_lived_in_and_everybody_has_room() {
    for (place, expected) in [("Kullu", BirdKind::Sparrow), ("Delhi", BirdKind::Pigeon), ("Rohtang La", BirdKind::Chough)] {
        let mut birds = Birds::new(land(), 3);
        let eye = eye(place);
        birds.settle(&Senses { eye, ..QUIET });
        let kinds: Vec<_> = birds.flocks.iter().map(|f| (f.kind, f.birds.len(), f.haunt().map(|h| h.kind))).collect();
        println!("{place}: {:?} birds in {} squares: {kinds:?}", birds.count(), birds.haunts.len());
        assert!(birds.count().0 > 25 && birds.count().0 <= MOST_BIRDS, "{place}");
        assert!(kinds.iter().any(|k| k.0 == expected), "{place}");
        for f in birds.flocks.iter().filter(|f| f.haunt().is_some_and(|h| matches!(h.kind, HauntKind::Wire | HauntKind::Field))) {
            let room = f64::from(f.kind.nature().room);
            let tight = f.birds.iter().enumerate().flat_map(|(i, a)| f.birds[..i].iter().map(move |b| a.at.distance(b.at))).filter(|d| *d < room * 0.4).count();
            assert!(tight <= f.birds.len() / 4, "{place}: {:?} sit on top of each other: {tight}", f.kind);
        }
    }
}

#[test]
fn nobody_is_ever_run_over() {
    for kind in [BirdKind::Sparrow, BirdKind::Crow, BirdKind::Pigeon] {
        for speed in [6., 15., 28.] {
            let (mut birds, _, at) = alone(kind, 14, HauntKind::Verge, "Kullu");
            let (mut nearest, mut left) = (f64::MAX, f64::MAX);
            let mut t = -7.;
            while t < 2. {
                let truck = Vehicle { at: at + DVec3::new(0., 0.6, speed * t), velocity: Vec3::Z * speed as f32, running: true };
                birds.update(&Senses { eye: at + DVec3::Y * 3., vehicles: &[truck], ..QUIET }, STEP + 1e-5);
                for b in &birds.flocks[0].birds {
                    let off = b.at - truck.at;
                    if off.x.abs() < 1.1 && off.y.abs() < 1.6 {
                        nearest = nearest.min(off.z.abs());
                    }
                }
                if left == f64::MAX && birds.flocks[0].aloft() > 0.9 {
                    left = -t * speed;
                }
                t += f64::from(STEP);
            }
            println!("{kind:?} at {speed} m/s: all gone with {left:.0} m to spare, never nearer than {nearest:.1} m ahead");
            assert!(nearest > 2.3, "{kind:?} at {speed} m/s was hit");
            assert!(left > 3. && left < 95., "{kind:?} at {speed}: {left}");
        }
    }
}

#[test]
fn fear_runs_through_a_flock_like_a_wave() {
    let (mut birds, _, _) = alone(BirdKind::Sparrow, 24, HauntKind::Wire, "Kullu");
    let eye = birds.eye.unwrap();
    // Only the first bird sees anything.
    birds.flocks[0].birds[0].fear = 1.2;
    let mut fled = vec![];
    for step in 0..120 {
        birds.update(&Senses { eye, ..QUIET }, STEP + 1e-5);
        fled.push(birds.flocks[0].birds.iter().filter(|b| !b.sits()).count());
        if step == 2 {
            assert!(fled[2] < 8, "they all knew at once: {fled:?}");
        }
    }
    println!("{fled:?}");
    assert!(fled.iter().max().unwrap() >= &22);
}

#[test]
fn a_horn_scares_them_and_a_silent_truck_does_not() {
    let (mut birds, _, at) = alone(BirdKind::Pigeon, 16, HauntKind::Field, "Kullu");
    let eye = at + DVec3::Y * 3.;
    let mut truck = Vehicle { at: at + DVec3::X * 7., velocity: Vec3::ZERO, running: false };
    run(&mut birds, &Senses { eye, vehicles: &[truck], ..QUIET }, 6.);
    assert_eq!(birds.count().1, 0, "a parked truck is no danger");
    birds.update(&Senses { eye, vehicles: &[truck], noises: &[Noise { at: truck.at, loud: 1. }], ..QUIET }, STEP + 1e-5);
    run(&mut birds, &Senses { eye, vehicles: &[truck], ..QUIET }, 2.);
    assert!(birds.flocks[0].aloft() > 0.9);
    // They remember it, and come down somewhere else.
    truck.running = true;
    birds.flocks[0].hunger = 0.9;
    let landed = (0..60).any(|_| {
        run(&mut birds, &Senses { eye, vehicles: &[truck], ..QUIET }, 1.);
        birds.flocks[0].birds.iter().filter(|b| b.sits()).count() >= 12
    });
    assert!(landed, "most come down within a minute");
    let to = birds.flocks[0].haunt().expect("a new place").at;
    println!("they went {:.0} m away, {:?}", to.distance(at), birds.flocks[0].haunt().unwrap().kind);
    assert!(to.distance(at) > 15.);
}

#[test]
fn they_sleep_in_trees_and_get_up_with_the_sun() {
    let (mut birds, _, _) = alone(BirdKind::Crow, 6, HauntKind::Field, "Kullu");
    let eye = birds.eye.unwrap();
    run(&mut birds, &Senses { eye, hour: 20., ..QUIET }, 60.);
    let haunt = birds.flocks[0].haunt().unwrap();
    assert!(!haunt.kind.ground() && birds.count().1 == 0, "{:?} {:?}", haunt.kind, birds.count());
    birds.flocks[0].left = 0.;
    let mut moved = false;
    for _ in 0..60 {
        run(&mut birds, &Senses { eye, hour: 7., ..QUIET }, 2.);
        moved |= birds.count().1 > 0;
    }
    assert!(moved);
}

#[test]
fn crows_drive_a_kite_away() {
    let (mut birds, _, at) = alone(BirdKind::Crow, 6, HauntKind::Tree, "Kullu");
    let eye = birds.eye.unwrap();
    let mut kite = Flock::new(2, BirdKind::Kite, 1, at + DVec3::new(40., 40., 0.), Luck::new(3));
    kite.mood = Mood::Soar { around: at + DVec3::X * 20., reach: 22., spin: 1., top: at.y + 45. };
    kite.left = 100.;
    kite.spite = 1e9;
    birds.flocks.push(kite);
    birds.flocks[0].spite = 0.;
    birds.remember();
    let (mut chased, mut nearest) = (false, f64::MAX);
    for _ in 0..30 * 16 {
        birds.update(&Senses { eye, ..QUIET }, STEP + 1e-5);
        chased |= birds.flocks[0].mood == Mood::Chase { flock: 2 };
        nearest = nearest.min(birds.flocks[0].birds.iter().map(|b| b.at.distance(birds.flocks[1].birds[0].at)).fold(f64::MAX, f64::min));
    }
    println!("nearest {nearest:.1} m");
    assert!(chased && nearest < 14. && nearest > 0.2);
}

#[test]
fn a_flock_in_the_air_stays_one_flock_and_clear_of_the_ground() {
    for kind in [BirdKind::Pigeon, BirdKind::Chough, BirdKind::Egret, BirdKind::Parakeet] {
        let (mut birds, _, at) = alone(kind, 14, HauntKind::Tree, "Kullu");
        let f = &mut birds.flocks[0];
        f.birds.iter_mut().for_each(|b| b.fear = 1.2);
        let (mut widest, mut lowest, mut close, mut worst) = (0f64, f64::MAX, f64::MAX, 0f32);
        for step in 0..30 * 40 {
            birds.update(&Senses { eye: at, ..QUIET }, STEP + 1e-5);
            let f = &birds.flocks[0];
            let middle = f.middle();
            if step > 150 && f.aloft() == 1. {
                for (i, b) in f.birds.iter().enumerate() {
                    widest = widest.max(b.at.distance(middle));
                    lowest = lowest.min(b.at.y - land().smooth_at(b.at.x, b.at.z));
                    close = f.birds[..i].iter().map(|o| o.at.distance(b.at)).fold(close, f64::min);
                    worst = worst.max(b.velocity.length());
                    assert!(b.at.is_finite());
                }
            }
        }
        println!("{kind:?}: at most {widest:.0} m from the middle, {lowest:.1} m above ground, {close:.2} m apart, {worst:.0} m/s");
        assert!(widest < 75. && lowest > 0.5 && worst <= kind.nature().pace[2] + 0.1);
    }
}

#[test]
fn a_silent_truck_becomes_a_perch_until_it_starts() {
    let (mut birds, _, at) = alone(BirdKind::Sparrow, 9, HauntKind::Verge, "Kullu");
    let roof = (at + DVec3::new(0., 1.7, -1.), at + DVec3::new(0., 1.7, 1.));
    let truck = Haunt { id: (i32::MAX, 0, 0), kind: HauntKind::Truck, at: at + DVec3::Y * 1.7, shape: haunts::Shape::Line(roof.0, roof.1, 0.), food: 0.8 };
    let Birds { flocks, haunts, .. } = &mut birds;
    flocks[0].visit(truck, false, haunts);
    run(&mut birds, &Senses { eye: at, perch: Some(roof), ..QUIET }, 8.);
    assert_eq!(birds.count().1, 0);
    run(&mut birds, &Senses { eye: at, perch: None, vehicles: &[Vehicle { at, velocity: Vec3::ZERO, running: true }], ..QUIET }, 2.);
    assert!(birds.flocks[0].aloft() > 0.9, "{}", birds.flocks[0].aloft());
}

#[test]
fn a_day_among_them_costs_next_to_nothing() {
    let mut birds = Birds::new(land(), 11);
    let eye = eye("Kullu");
    let s = Senses { eye, ..QUIET };
    let begun = std::time::Instant::now();
    birds.haunts.follow(eye, true);
    println!("{:.1} ms a square", begun.elapsed().as_secs_f64() * 1e3 / birds.haunts.len() as f64);
    birds.settle(&s);
    let begun = std::time::Instant::now();
    run(&mut birds, &s, 60.);
    let each = begun.elapsed().as_secs_f64() * 1e6 / 1800.;
    println!("{:?} birds, {each:.0} microseconds a step", birds.count());
    assert!(each < 1500.);
    let mut up = 0.;
    for minute in 0..10 {
        run(&mut birds, &s, 30.);
        let (all, flying) = birds.count();
        up += flying as f32 / all as f32 / 10.;
        println!("{minute}: {:?}", birds.flocks.iter().map(|f| format!("{:?} {} {:.1} {:?}", f.kind, f.birds.len(), f.aloft(), match f.mood { Mood::Visit { haunt, .. } => format!("{:?} {:.0} m", haunt.kind, haunt.at.distance(f.middle())), Mood::Wheel { .. } => "wheel".into(), Mood::Soar { .. } => "soar".into(), Mood::Chase { .. } => "chase".into() })).collect::<Vec<_>>());
    }
    println!("in the air {up:.2}");
    assert!((0.08..0.6).contains(&up));
}
