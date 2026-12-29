//! Drivers with a mind of their own: they overtake, squeeze through and hurry, and still nobody drives into anybody.
use sim::{ControlInput, Journey, JourneyOptions, Mode, RoadRobot, RoadUser, Supply, VehicleName, NEUTRAL_INPUT};
use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, OnceLock};
use world::{Land, RoadKind, RoadNet, RoadSample, SpawnPad, ROAD_STEP};

const PARKED: ControlInput = ControlInput { handbrake: true, ..NEUTRAL_INPUT };

fn land() -> Arc<Land> {
    static LAND: OnceLock<Arc<Land>> = OnceLock::new();
    LAND.get_or_init(|| Arc::new(Land::load(include_bytes!("../../../assets/himachal.world")).unwrap())).clone()
}

/// Stands beside the road at a place, clear of the lanes, among drivers of all kinds.
fn beside(land: &Arc<Land>, name: &str, hour: f64, seed: i32) -> Journey {
    let p = land.data.places.iter().find(|p| p.name == name).unwrap();
    let net = RoadNet::new(land);
    // On ground that is nearly level and far from every road, or the truck rolls back among the others.
    let spot = (1..60).flat_map(|k| [(1., 0.), (0., 1.), (-1., 0.), (0., -1.)].map(|(dx, dz)| (p.x + dx * f64::from(k) * 4., p.z + dz * f64::from(k) * 4.))).find(|&(x, z)| {
        let h = |a: f64, b: f64| land.height_at(x + a, z + b, &[]);
        net.nearest(x, z, 24., None).is_none_or(|on| on.distance > 20.) && (h(3., 0.) - h(-3., 0.)).abs() < 1.5 && (h(0., 3.) - h(0., -3.)).abs() < 1.5
    });
    let (x, z) = spot.expect("level ground");
    let pad = SpawnPad { x, z, yaw: 0. };
    let mut j = Journey::new(land.clone(), pad, JourneyOptions { hour, seed, supply: Supply::Here });
    j.flow.varied_drivers = true;
    j.flow.settle(&mut j.sim, pad.x, pad.z);
    j
}

/// Whether two vehicles stand in each other. A little is allowed for bends, where boxes are not quite straight.
fn touching(a: &RoadUser, b: &RoadUser) -> bool {
    let (dx, dz) = (b.being.x - a.being.x, b.being.z - a.being.z);
    if dx.abs() > 14. || dz.abs() > 14. || (a.being.y - b.being.y).abs() > 3. {
        return false;
    }
    let facing = |v: &RoadUser| {
        let q = v.rotation;
        (2. * (q.x * q.z + q.w * q.y), 1. - 2. * (q.x * q.x + q.y * q.y))
    };
    let (f, g) = (facing(a), facing(b));
    let reach = |h: (f64, f64), v: &RoadUser, n: (f64, f64)| (h.0 * n.0 + h.1 * n.1).abs() * (v.kind.length / 2. - 0.15) + (h.1 * n.0 - h.0 * n.1).abs() * (v.kind.width / 2. - 0.08);
    [f, g, (f.1, -f.0), (g.1, -g.0)].into_iter().all(|n| (dx * n.0 + dz * n.1).abs() <= reach(f, a, n) + reach(g, b, n))
}

#[derive(Default, Debug)]
struct Seen {
    minutes: f64,
    overtakes: usize,
    honks: u32,
    stamped: usize,
    wrong: f64,
    speeds: Vec<f64>,
    /// The same for the wild alone.
    wild: Vec<f64>,
    side: Vec<f64>,
    jammed: BTreeSet<String>,
    touched: BTreeSet<String>,
    touching: f64,
    /// Metres moved sideways by those who stood still.
    slid: f64,
}

type Before = (u32, u32, f64, f64, (f64, f64));

fn watch(name: &'static str, seed: i32, seconds: usize, grip: f64) -> Seen {
    let land = land();
    let mut j = beside(&land, name, 11., seed);
    j.flow.grip = grip;
    let mut out = Seen::default();
    let mut still: HashMap<usize, f64> = HashMap::new();
    let mut order: HashMap<(usize, usize), (f64, u32)> = HashMap::new();
    // Jumps, horns, speed, the way it points and where it is.
    let mut last: HashMap<usize, Before> = HashMap::new();
    for t in 0..60 * seconds {
        j.step(PARKED, false);
        j.flow.grip = grip;
        for v in j.flow.vehicles.iter().filter(|v| v.here && v.mode() == Mode::Lane) {
            let q = v.rotation;
            let yaw = (2. * (q.x * q.z + q.w * q.y)).atan2(1. - 2. * (q.x * q.x + q.y * q.y));
            let at = (v.position.x + j.sim.origin.0, v.position.z + j.sim.origin.1);
            let now = (v.jumps, v.honks, v.speed(), yaw, at);
            if let Some((jumps, honks, speed, before, (x, z))) = last.insert(v.index, now) {
                if jumps == v.jumps {
                    out.honks += v.honks.saturating_sub(honks);
                    // Wheels roll forward or back, and never sideways.
                    let (dx, dz) = (at.0 - x, at.1 - z);
                    out.slid += if v.speed() < 0.3 { ((dx * yaw.cos() - dz * yaw.sin()).abs() - (dx * yaw.sin() + dz * yaw.cos()).abs() * 0.4).max(0.) } else { 0. };
                    out.stamped += usize::from((v.speed() - speed) * 60. < -6.);
                    out.side.push(((yaw - before).sin().atan2((yaw - before).cos()) * 60. * v.speed()).abs());
                }
            }
        }
        if t % 6 != 0 {
            continue;
        }
        let on: Vec<&RoadUser> = j.flow.vehicles.iter().filter(|v| v.here && v.mode() == Mode::Lane).collect();
        for v in &on {
            let line = &land.roads[v.road];
            let i = ((v.along / ROAD_STEP).round() as usize).min(line.count - 1);
            out.minutes += 0.1 / 60.;
            if v.turn.is_none() && v.speed() > 1. && v.out < -0.2 && line.kind[i] >= RoadKind::Highway {
                out.wrong += 0.1 / 60.;
            }
            if matches!(v.name, VehicleName::Car | VehicleName::Jeep | VehicleName::Bike) && line.kind[i] == RoadKind::Highway && v.speed() > 1. {
                out.speeds.push(v.speed() * 3.6);
                if v.nature.name == "wild" {
                    out.wild.push(v.speed() * 3.6);
                }
            }
            let since = still.entry(v.index).or_default();
            *since = if v.speed() < 0.3 && !v.broken && v.halt.is_none() { *since + 0.1 } else { 0. };
            if *since > 45. {
                out.jammed.insert(format!("{} on {}#{:.0} out {:.1} passing {}", v.kind.name, land.data.roads[v.road].id, v.along / ROAD_STEP, v.out, v.passing));
            }
        }
        for (i, a) in on.iter().enumerate() {
            for b in &on[i + 1..] {
                if touching(a, b) {
                    out.touching += 0.1;
                    out.touched.insert(format!("{name}/{seed}: {} ({:.1} m/s, {:.1} left, passing {}, way {}) and {} ({:.1} m/s, {:.1} left, passing {}, way {}) on {}#{:.0} at {:.0} s", a.kind.name, a.speed(), a.out, a.passing, a.dir, b.kind.name, b.speed(), b.out, b.passing, b.dir, land.data.roads[a.road].id, a.along / ROAD_STEP, t as f64 / 60.));
                }
                if a.road != b.road || a.dir != b.dir || land.roads[a.road].kind[((a.along / ROAD_STEP) as usize).min(land.roads[a.road].count - 1)] < RoadKind::Highway {
                    continue;
                }
                // Who is in front, and whether that has changed since the last look.
                let ahead = (a.along - b.along) * a.way();
                let stamp = a.jumps.wrapping_mul(31).wrapping_add(b.jumps);
                if let Some((before, then)) = order.insert((a.index, b.index), (ahead, stamp)) {
                    if then == stamp && before * ahead < 0. && ahead.abs() < 9. && !a.broken && !b.broken && a.speed().min(b.speed()) > 1. {
                        out.overtakes += 1;
                    }
                }
            }
        }
    }
    out.speeds.sort_by(f64::total_cmp);
    out.wild.sort_by(f64::total_cmp);
    out.side.sort_by(f64::total_cmp);
    out
}

const PLACES: [(&str, i32); 8] = [("Kullu", 100), ("Kullu", 7), ("Manali", 100), ("Shimla", 100), ("Mandi", 100), ("Marhi", 100), ("Bhuntar", 3), ("Narkanda", 5)];

/// Watches the roads at several places at once, and prints what was seen.
fn survey(places: &[(&'static str, i32)], grip: f64) -> Vec<(String, Seen)> {
    let work: Vec<_> = places
        .iter()
        .map(|&(name, seed)| (format!("{name}/{seed}"), std::thread::spawn(move || watch(name, seed, 300, grip))))
        .collect();
    let mut out = vec![];
    for (name, w) in work {
        let s = w.join().unwrap();
        let at = |v: &[f64], part: f64| if v.is_empty() { 0. } else { v[((v.len() as f64 * part) as usize).min(v.len() - 1)] };
        println!(
            "{name}: {:.0} vehicle minutes, {} overtakes ({:.2} a minute each), {:.2} horns a minute each, {:.1} % on the wrong side, {} ticks of hard braking, highway p10 {:.0} p50 {:.0} p90 {:.0} p99 {:.0} km/h, wild p50 {:.0} p90 {:.0} most {:.0}, side force p999 {:.1} most {:.1}, {} jammed, {:.1} s touching, {:.1} m slid",
            s.minutes, s.overtakes, s.overtakes as f64 / s.minutes, f64::from(s.honks) / s.minutes, s.wrong / s.minutes * 100., s.stamped,
            at(&s.speeds, 0.1), at(&s.speeds, 0.5), at(&s.speeds, 0.9), at(&s.speeds, 0.99), at(&s.wild, 0.5), at(&s.wild, 0.9), at(&s.wild, 1.), at(&s.side, 0.999), at(&s.side, 1.), s.jammed.len(), s.touching, s.slid
        );
        s.jammed.iter().take(3).for_each(|t| println!("   jam {t}"));
        s.touched.iter().take(3).for_each(|t| println!("   touch {t}"));
        out.push((name, s));
    }
    out
}

#[test]
fn hurried_drivers_overtake_and_nobody_is_stuck() {
    let seen = survey(&PLACES, 1.);
    for (name, s) in &seen {
        // Only corners of long vehicles brush each other for a moment, at junctions and in hairpins.
        assert!(s.overtakes > 20 && s.touching < 12., "{name}: {} overtakes, {:.1} s touching", s.overtakes, s.touching);
        assert!(s.side[(s.side.len() as f64 * 0.999) as usize] < 5.6, "{name}");
        // Those in a hurry are well ahead of the rest.
        if let (Some(half), Some(fast)) = (s.speeds.get(s.speeds.len() / 2), s.speeds.get(s.speeds.len() * 99 / 100)) {
            assert!(*fast > half * 1.4, "{name}: {half:.0} and {fast:.0} km/h");
        }
    }
    assert!(seen.iter().map(|(_, s)| s.jammed.len()).sum::<usize>() < 3);
    assert!(seen.iter().map(|(_, s)| s.slid).sum::<f64>() < 15.);
}

#[test]
fn rain_calms_them_down() {
    let places = [("Kullu", 7), ("Bhuntar", 3)];
    let sum = |seen: &[(String, Seen)]| seen.iter().fold((0, 0.), |sum, (_, s)| (sum.0 + s.overtakes, sum.1 + s.speeds[s.speeds.len() * 9 / 10]));
    let (dry, wet) = (sum(&survey(&places, 1.)), sum(&survey(&places, 0.6)));
    assert!(wet.0 < dry.0 && wet.1 < dry.1 * 0.9, "{dry:?} {wet:?}");
}

/// Whether a stone from the hillside has hit a vehicle, which is nobody's fault.
fn under_a_rock(j: &Journey, u: &RoadUser) -> bool {
    let physics = &j.sim.physics;
    physics.bodies[u.body].colliders().iter().any(|&c| {
        physics.narrow_phase.contact_pairs_with(c).filter(|pair| pair.has_any_active_contact).any(|pair| {
            let other = if pair.collider1 == c { pair.collider2 } else { pair.collider1 };
            physics.colliders[other].collision_groups().memberships.bits() == sim::group::BARREL
        })
    })
}

/// Drives a truck from Kullu toward Manali at a pace, and counts who goes past it and who runs into it.
fn among_them(pace: f64, seed: i32) -> (usize, usize, f64) {
    let land = land();
    let net = RoadNet::new(&land);
    let sample = |name| land.data.places.iter().find(|p| p.name == name).map(|p| RoadSample { road: p.road, sample: p.sample }).unwrap();
    let legs = net.route(sample("Kullu"), sample("Manali")).unwrap();
    let pad = net.pad(legs[0].road, legs[0].from, if legs[0].to > legs[0].from { 1 } else { -1 });
    let mut j = Journey::new(land.clone(), pad, JourneyOptions { hour: 11., seed, supply: Supply::Here });
    j.flow.varied_drivers = true;
    j.flow.settle(&mut j.sim, pad.x, pad.z);
    let mut robot = RoadRobot::with(land.clone(), legs, pace, 3.4);
    let mut behind: HashMap<usize, u32> = HashMap::new();
    let (mut past, mut struck, mut backed) = (0, BTreeSet::new(), 0);
    let mut known = BTreeSet::new();
    for _ in 0..60 * 240 {
        let input = robot.drive(&j.sim, Some(&j.flow));
        j.step(input, false);
        let p = j.truck().position(&j.sim.physics);
        let Some(on) = net.nearest(p.x + j.sim.origin.0, p.z + j.sim.origin.1, 14., None) else { continue };
        let v = j.truck().linvel(&j.sim.physics);
        let line = &land.roads[on.road];
        let i = ((on.s / ROAD_STEP) as usize).min(line.count - 1);
        let q = j.truck().rotation(&j.sim.physics);
        let facing = v.x * 2. * (q.x * q.z + q.w * q.y) + v.z * (1. - 2. * (q.x * q.x + q.y * q.y));
        backed = if facing < -0.3 { 180 } else { (backed - 1).max(0) };
        let backs = backed > 0;
        let way = if v.x * f64::from(line.hx[i]) + v.z * f64::from(line.hz[i]) < 0. { -1. } else { 1. };
        for u in j.flow.vehicles.iter().filter(|u| u.here) {
            // This driver backs out of a tight spot without looking.
            if u.mode() == Mode::Loose && !known.contains(&(u.index, u.jumps)) {
                known.insert((u.index, u.jumps));
                if backs || under_a_rock(&j, u) {
                    continue;
                }
                struck.insert((u.index, u.jumps));
            }
            if u.road != on.road || u.way() != way {
                continue;
            }
            let ahead = (u.along - on.s) * way;
            if (-40. ..-5.).contains(&ahead) {
                behind.insert(u.index, u.jumps);
            } else if (5. ..60.).contains(&ahead) && behind.remove(&u.index) == Some(u.jumps) {
                past += 1;
            }
        }
    }
    (past, struck.len(), robot.travelled)
}

#[test]
fn a_slow_truck_is_overtaken_and_not_run_into() {
    let work: Vec<_> = [(6., 100), (6., 7), (9., 3), (14., 100), (6., 1), (8., 2), (11., 5), (14., 9)].into_iter().map(|(pace, seed)| (pace, std::thread::spawn(move || among_them(pace, seed)))).collect();
    let (mut all, mut hit) = (0, 0);
    for (pace, w) in work {
        let (past, struck, far) = w.join().unwrap();
        println!("at {:.0} km/h over {far:.0} m: {past} went past, {struck} ran into something", pace * 3.6);
        hit += struck;
        all += past;
    }
    assert!(all > 10 && hit == 0, "{all} {hit}");
}

#[test]
#[ignore]
fn wide_survey() {
    let (mut minutes, mut overtakes, mut jams, mut touching, mut slid) = (0., 0, 0, 0., 0.);
    let mut total = |s: &Seen| {
        minutes += s.minutes;
        overtakes += s.overtakes;
        jams += s.jammed.len();
        touching += s.touching;
        slid += s.slid;
    };
    for seeds in [[1, 2, 3], [11, 12, 13], [21, 22, 23]] {
        let places: Vec<_> = seeds.into_iter().flat_map(|s| [("Kullu", s), ("Manali", s), ("Bhuntar", s), ("Mandi", s)]).collect();
        survey(&places, 1.).iter().for_each(|(_, s)| total(s));
    }
    println!("ALL {minutes:.0} vehicle minutes, {overtakes} overtakes, {jams} jammed, {touching:.1} s touching, {slid:.0} m slid");
}

/// What those behind a truck did after it had driven along and then stopped in its lane.
#[derive(Default, Debug)]
struct Behind {
    came: usize,
    passed: usize,
    /// Metres that each of them rolled back at a time.
    back: Vec<f64>,
    struck: usize,
    longest: f64,
}

fn stops_in_the_lane(name: &'static str, seed: i32) -> Behind {
    let land = land();
    let net = RoadNet::new(&land);
    let p = land.data.places.iter().find(|p| p.name == name).unwrap();
    let count = land.roads[p.road].count;
    let (from, to) = (p.sample + 30, (p.sample + 400).min(count - 10));
    let pad = net.pad(p.road, from, 1);
    let mut j = Journey::new(land.clone(), pad, JourneyOptions { hour: 11., seed, supply: Supply::Here });
    j.flow.varied_drivers = true;
    j.flow.settle(&mut j.sim, pad.x, pad.z);
    let mut robot = RoadRobot::with(land.clone(), vec![world::Leg { road: p.road, from, to }], 9., 3.4);
    for _ in 0..60 * 14 {
        let input = robot.drive(&j.sim, Some(&j.flow));
        j.step(input, false);
    }
    let mut seen = Behind::default();
    let mut last: HashMap<usize, (f64, u32, usize)> = HashMap::new();
    let mut rolls: HashMap<usize, (f64, u32)> = HashMap::new();
    let mut stood: HashMap<(usize, u32), f64> = HashMap::new();
    let mut gone = BTreeSet::new();
    for t in 0..60 * 150 {
        j.step(ControlInput { brake: 1., handbrake: t > 60, ..NEUTRAL_INPUT }, false);
        let q = j.truck().position(&j.sim.physics);
        let Some(on) = net.nearest(q.x + j.sim.origin.0, q.z + j.sim.origin.1, 14., None) else { continue };
        for v in j.flow.vehicles.iter().filter(|v| v.here && v.road == on.road && v.dir == 1) {
            let id = (v.index, v.jumps);
            let short = on.s - v.along;
            if v.mode() == Mode::Loose && short.abs() < 25. && gone.insert((v.index + 1000, v.jumps)) {
                seen.struck += 1;
            }
            if (0. ..40.).contains(&short) {
                let stood = stood.entry(id).or_default();
                *stood += 1. / 60.;
                seen.longest = seen.longest.max(*stood);
            } else if (-40. ..-6.).contains(&short) && stood.contains_key(&id) && gone.insert(id) {
                seen.passed += 1;
            }
            if let Some(&(along, jumps, road)) = last.get(&v.index) {
                let moved = v.along - along;
                if (jumps, road) == (v.jumps, v.road) && moved < -0.001 && (2. ..24.).contains(&short) {
                    let roll = rolls.entry(v.index).or_insert((0., t));
                    if t - roll.1 > 60 {
                        seen.back.push(std::mem::take(&mut roll.0));
                    }
                    *roll = (roll.0 - moved, t);
                }
            }
            last.insert(v.index, (v.along, v.jumps, v.road));
        }
    }
    seen.came = stood.len();
    seen.back.extend(rolls.values().map(|r| r.0));
    seen.back.retain(|m| *m > 0.1);
    seen
}

#[test]
fn a_truck_that_stops_is_driven_round_without_backing_up() {
    let places = [("Kullu", 7), ("Bhuntar", 3), ("Gurahan", 7), ("Solan", 7), ("Manali", 5), ("Mandi", 7)];
    let work: Vec<_> = places.into_iter().map(|(name, seed)| (name, std::thread::spawn(move || stops_in_the_lane(name, seed)))).collect();
    let (mut came, mut passed, mut back, mut struck, mut longest) = (0, 0, 0, 0, 0f64);
    for (name, w) in work {
        let s = w.join().unwrap();
        println!("{name}: {s:.1?}");
        longest = longest.max(s.longest);
        (came, passed, back, struck) = (came + s.came, passed + s.passed, back + s.back.len(), struck + s.struck);
    }
    assert!(passed * 2 > came && back * 6 <= came && struck == 0 && longest < 100., "{came} came, {passed} passed, {back} rolled back, {struck} ran into it, {longest:.0} s");
}

#[test]
fn whoever_is_cut_up_brakes_as_hard_as_tyres_can_and_no_harder() {
    let land = land();
    let net = RoadNet::new(&land);
    let mut tried = 0;
    for (name, seed) in [("Kullu", 7), ("Gurahan", 3), ("Mandi", 5), ("Solan", 4)] {
        let p = land.data.places.iter().find(|p| p.name == name).unwrap();
        // Metres in front of them, and the truck's speed as a share of theirs.
        for (gap, share) in [(3., 1.), (6., 0.6), (4., 0.), (25., 0.)] {
            let pad = net.pad(p.road, p.sample + 60, 1);
            let mut j = Journey::new(land.clone(), pad, JourneyOptions { hour: 11., seed, supply: Supply::Here });
            j.flow.varied_drivers = true;
            j.flow.settle(&mut j.sim, pad.x, pad.z);
            for _ in 0..240 {
                j.step(PARKED, false);
            }
            let q = j.truck().position(&j.sim.physics);
            let free = |v: &&RoadUser| v.here && v.mode() == Mode::Lane && v.speed() > 8. && v.turn.is_none() && v.halt.is_none() && !v.passing && (v.position.x - q.x).hypot(v.position.z - q.z) < 170.;
            let Some(v) = j.flow.vehicles.iter().find(free) else { continue };
            let (k, jumps, speed) = (v.index, v.jumps, v.speed());
            let line = &land.roads[v.road];
            let s = v.along + v.way() * (gap + v.kind.length / 2. + 2.05);
            let i = (s / ROAD_STEP).round() as usize;
            if i < 5 || i + 5 > line.count {
                continue;
            }
            let mut at = net.pad(v.road, i, v.dir);
            let (hx, hz, off) = (f64::from(line.hx[i]), f64::from(line.hz[i]), s - i as f64 * ROAD_STEP);
            (at.x, at.z) = (at.x + off * hx - j.sim.origin.0, at.z + off * hz - j.sim.origin.1);
            let pace = speed * share * v.way();
            let sim::SimWorld { trucks, map, physics, .. } = &mut j.sim;
            trucks[0].reset(map, physics, at, 0);
            let body = trucks[0].body;
            physics.body_mut(body).set_linvel(sim::rapier::na::Vector3::new((hx * pace) as f32, 0., (hz * pace) as f32), true);
            let (mut before, mut least, mut slowest) = (speed, speed, speed);
            for _ in 0..180 {
                j.step(ControlInput { throttle: if share > 0. { 0.5 } else { 0. }, handbrake: share == 0., ..NEUTRAL_INPUT }, false);
                let v = &j.flow.vehicles[k];
                if v.jumps != jumps || v.mode() == Mode::Loose {
                    // Nobody can stop within four metres. That is a crash, and physics takes over.
                    assert!(gap < 5. && share == 0. || v.jumps != jumps, "{name}: ran into a truck {gap} m ahead");
                    break;
                }
                assert!((before - v.speed()) * 60. < 8., "{name}: {:.0} m/s² behind a truck {gap} m ahead", (before - v.speed()) * 60.);
                before = v.speed();
                least = least.min(before);
                let l = j.truck().linvel(&j.sim.physics);
                slowest = slowest.min(l.x.hypot(l.z));
            }
            assert!(share < 1. || least > slowest * 0.7, "{name}: slowed from {speed:.1} to {least:.1} m/s for somebody who never drove below {slowest:.1}");
            tried += 1;
        }
    }
    assert!(tried > 9, "{tried}");
}

#[test]
fn rush_hour_builds_moving_queues_without_a_player_blockade() {
    let land = land();
    let mut sampled = [0; 2];
    let mut following = [0; 2];
    for (k, hour) in [13., 9.].into_iter().enumerate() {
        for town in ["Kullu", "Bhuntar", "Manali"] {
            let mut j = beside(&land, town, hour, 7);
            j.flow.set_traffic_hour(hour);
            let p = &land.data.places.iter().find(|p| p.name == town).unwrap();
            j.flow.focus = Some((p.x, p.z));
            j.flow.settle(&mut j.sim, p.x, p.z);
            let mut held = vec![0; j.flow.vehicles.len()];
            for t in 0..120 * 60 {
                j.step(PARKED, false);
                if t % 60 != 0 {
                    continue;
                }
                assert!(j.flow.active() <= j.flow.vehicles.len());
                for v in j.flow.vehicles.iter().filter(|v| v.here && !v.broken && v.halt.is_none()) {
                    sampled[k] += 1;
                    held[v.index] = if v.speed() < 0.25 { held[v.index] + 1 } else { 0 };
                    assert!(held[v.index] < 60, "stuck in {town} at {hour}");
                    if !(1.0..10.).contains(&v.speed()) || v.passing {
                        continue;
                    }
                    let behind = j
                        .flow
                        .vehicles
                        .iter()
                        .filter(|o| {
                            o.here
                                && o.road == v.road
                                && o.dir == v.dir
                                && !o.passing
                                && ((o.out - v.out).abs() < 1.1)
                                && (0.1..42.).contains(&((v.along - o.along) * v.way()))
                                && o.speed() < 11.
                        })
                        .count();
                    if behind >= 2 {
                        following[k] += 1;
                    }
                }
            }
        }
    }
    println!("vehicle seconds {sampled:?}, moving queues of three or more {following:?}");
    assert!(sampled[1] > sampled[0] && following[1] > following[0]);
}
