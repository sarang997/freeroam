//! Everyone else on the road: the same as in the original at first, and then well behaved for as long as anyone looks.
use serde_json::Value;
use sim::{ControlInput, Journey, JourneyOptions, Mode, RoadRobot, RoadUser, Supply, NEUTRAL_INPUT};
use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, OnceLock};
use world::{Built, Land, PlaceData, RoadNet, RoadSample, SpawnPad, ROAD_STEP};

const PARKED: ControlInput = ControlInput { handbrake: true, ..NEUTRAL_INPUT };

fn land() -> Arc<Land> {
    static LAND: OnceLock<Arc<Land>> = OnceLock::new();
    LAND.get_or_init(|| Arc::new(Land::load(include_bytes!("../../../assets/himachal.world")).unwrap())).clone()
}

fn place(land: &Land, name: &str) -> PlaceData {
    land.data.places.iter().find(|p| p.name == name).unwrap().clone()
}

fn journey(land: &Arc<Land>, pad: SpawnPad, hour: f64, seed: i32) -> Journey {
    Journey::new(land.clone(), pad, JourneyOptions { hour, seed, supply: Supply::Here })
}

/// A place to stand and watch from, clear of the lanes.
fn verge(land: &Land, road: usize, i: usize) -> SpawnPad {
    let r = &land.roads[road];
    let (hx, hz) = (f64::from(r.hx[i]), f64::from(r.hz[i]));
    let out = f64::from(r.level[i]) + 2.5;
    SpawnPad { x: r.x[i] + hz * out, z: r.z[i] - hx * out, yaw: hx.atan2(hz) }
}

/// Metres left of the middle of its road, for someone facing the way it drives.
fn left(land: &Land, v: &RoadUser) -> f64 {
    let r = &land.roads[v.road];
    let i = ((v.along / ROAD_STEP).round() as usize).min(r.count - 1);
    ((v.being.x - r.x[i]) * f64::from(r.hz[i]) - (v.being.z - r.z[i]) * f64::from(r.hx[i])) * v.way()
}

/// Whether two vehicles in their lanes stand in each other. A little is allowed for bends, where boxes are not quite straight.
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

fn number(v: &Value) -> f64 {
    v.as_f64().unwrap()
}

#[test]
fn starts_and_drives_on_as_in_the_original() {
    let land = land();
    let golden: Value = serde_json::from_str(include_str!("golden/journey-traffic.json")).unwrap();
    for scene in golden.as_array().unwrap() {
        let name = scene["name"].as_str().unwrap();
        let pad = SpawnPad { x: number(&scene["pad"][0]), z: number(&scene["pad"][1]), yaw: number(&scene["pad"][2]) };
        let mut j = journey(&land, pad, number(&scene["hour"]), scene["seed"].as_i64().unwrap() as i32);
        let check = |j: &Journey, cars: &Value, when: &str, slack: f64| {
            let here: Vec<&RoadUser> = j.flow.vehicles.iter().filter(|v| v.here).collect();
            let cars = cars.as_array().unwrap();
            assert_eq!(here.len(), cars.len(), "{name} {when}");
            let mut worst = 0f64;
            for (v, c) in here.iter().zip(cars) {
                let same = [v.index as f64, v.road as f64, v.way(), v.lane as f64, f64::from(u8::from(v.broken)), v.stretch as f64, f64::from(v.mode() as u8)];
                let then = [0, 1, 2, 4, 7, 9, 10].map(|k| number(&c[k]));
                assert_eq!(same, then, "{name} {when}: {}", v.kind.name);
                let at = [v.along, v.out, v.position.x + j.sim.origin.0, v.position.y, v.position.z + j.sim.origin.1];
                let then = [3, 5, 12, 13, 14].map(|k| number(&c[k]));
                worst = at.iter().zip(then).fold(worst, |w, (a, b)| w.max((a - b).abs()));
            }
            println!("{name} {when}: {} vehicles, at most {worst:.2e} m off", here.len());
            assert!(worst < slack, "{name} {when}: {worst} m off");
        };
        check(&j, &scene["cars"], "at first", 1e-3);
        // From there on drivers steer and brake more gently than in the original, and get elsewhere little by little. The
        // port was compared for ten seconds, and agreed, before that was changed.
        for _ in 0..60 {
            j.step(PARKED, false);
        }
        check(&j, &scene["later"][0]["cars"], "after 1 s", 2.5);
    }
}

/// Follows a route for two minutes. Nobody may overlap for more than a moment, wait for ever, or drive on the right without passing someone.
fn flows(start: &str, goal: &str, least: f64) {
    let land = land();
    let net = RoadNet::new(&land);
    let sample = |name| {
        let p = place(&land, name);
        RoadSample { road: p.road, sample: p.sample }
    };
    let legs = net.route(sample(start), sample(goal)).unwrap();
    let pad = net.pad(legs[0].road, legs[0].from, if legs[0].to > legs[0].from { 1 } else { -1 });
    let mut j = journey(&land, pad, 11., 100);
    let mut robot = RoadRobot::new(land.clone(), legs);
    let mut still: HashMap<usize, f64> = HashMap::new();
    let (mut jammed, mut overlapping, mut touched) = (BTreeSet::new(), BTreeSet::new(), 0.);
    let (mut wrong, mut right, mut here, mut looks, mut passed) = (0, 0, 0, 0, BTreeSet::new());
    for t in 0..60 * 120 {
        if robot.finished() {
            break;
        }
        let input = robot.drive(&j.sim, Some(&j.flow));
        j.step(input, false);
        if t % 6 != 0 {
            continue;
        }
        let on: Vec<&RoadUser> = j.flow.vehicles.iter().filter(|v| v.here && v.mode() == Mode::Lane).collect();
        looks += 1;
        here += on.len();
        for v in &on {
            assert!(v.position.x.is_finite() && v.position.y.is_finite());
            let since = still.entry(v.index).or_default();
            *since = if v.speed() < 0.3 && !v.broken && v.halt.is_none() { *since + 0.1 } else { 0. };
            if *since > 40. {
                jammed.insert(format!("{} on {}#{:.0}", v.kind.name, land.data.roads[v.road].id, v.along / ROAD_STEP));
            }
            if v.passing {
                passed.insert(v.index);
            }
            if v.turn.is_some() || v.passing || v.speed() < 1. {
                continue;
            }
            if left(&land, v) > 0. {
                right += 1;
            } else {
                wrong += 1;
            }
        }
        for (i, a) in on.iter().enumerate() {
            for b in &on[i + 1..] {
                if touching(a, b) {
                    touched += 0.1;
                    overlapping.insert(format!("{} and {} on {}#{:.0} after {} s", a.kind.name, b.kind.name, land.data.roads[a.road].id, a.along / ROAD_STEP, t / 60));
                }
            }
        }
    }
    let share = f64::from(wrong) / f64::from(wrong + right);
    println!("{start}: {:.0} vehicles around, {:.1} km driven, {:.1} % on the wrong side while not passing, {} went past somebody", here as f64 / f64::from(looks), robot.travelled / 1000., share * 100., passed.len());
    // In about one drive of fifteen a corner brushes another while somebody merges. Which one it is hangs on the least change.
    println!("{start}: {touched:.1} s touching {overlapping:?}");
    assert!(touched < 2., "{touched} {overlapping:?}");
    assert!(jammed.is_empty(), "{jammed:?}");
    assert!(here as f64 / f64::from(looks) > least);
    assert!(share < 0.04, "{share}");
    assert!(robot.travelled > 400., "{}", robot.travelled);
}

#[test]
fn flows_through_the_plains() {
    flows("Karnal", "Ambala", 12.);
}
#[test]
fn flows_through_the_first_hills() {
    flows("Shimla", "Narkanda", 12.);
}
#[test]
fn flows_through_the_kullu_valley() {
    flows("Bhuntar", "Manali", 12.);
}
#[test]
fn flows_from_kullu_to_manali() {
    flows("Kullu", "Manali", 12.);
}

#[test]
fn waits_behind_a_parked_truck_and_then_goes_round_it() {
    let land = land();
    let p = place(&land, "Kullu");
    // A straight piece of highway with a good view, a little way out of town.
    let line = &land.roads[p.road];
    let bent = |i: usize| (i - 30..=i + 30).map(|k| f64::from(line.bend[k]).abs()).sum::<f64>();
    let at = (p.sample - 700..p.sample - 60).min_by(|a, b| bent(*a).total_cmp(&bent(*b))).unwrap();
    let mut j = journey(&land, RoadNet::new(&land).pad(p.road, at, 1), 11., 100);
    let own = at as f64 * ROAD_STEP;
    let (mut waiting, mut past, mut behind) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
    let (mut knocked, mut closest) = (0, f64::INFINITY);
    for _ in 0..60 * 100 {
        j.step(PARKED, false);
        for v in &j.flow.vehicles {
            if !v.here || v.road != p.road || v.dir != 1 {
                behind.remove(&v.index);
                continue;
            }
            let gap = own - v.along - v.kind.length / 2. - 2.05;
            if v.mode() == Mode::Loose {
                knocked += 1;
            } else if gap > 0. && gap < 60. {
                behind.insert(v.index);
            }
            if gap > 0. && gap < 14. && v.speed() < 0.5 {
                waiting.insert(v.index);
                closest = closest.min(gap);
            }
            if v.along > own + 12. && behind.remove(&v.index) {
                past.insert(v.index);
            }
        }
    }
    println!("{} waited, {} went round, the nearest stopped {closest:.1} m away", waiting.len(), past.len());
    assert!(knocked == 0 && past.len() > 1 && !waiting.is_empty() && closest > 0.8);
    let p = j.truck().position(&j.sim.physics);
    assert!((p.x + j.sim.origin.0 - line.x[at]).hypot(p.z + j.sim.origin.1 - line.z[at]) < 6.);
}

#[test]
fn makes_room_for_a_horn() {
    let land = land();
    let net = RoadNet::new(&land);
    let (a, b) = (place(&land, "Karnal"), place(&land, "Ambala"));
    let legs = net.route(RoadSample { road: a.road, sample: a.sample }, RoadSample { road: b.road, sample: b.sample }).unwrap();
    let mut j = journey(&land, net.pad(legs[0].road, legs[0].from, 1), 11., 100);
    let mut robot = RoadRobot::new(land.clone(), legs);
    let mut made = [0; 2];
    for horn in [false, true] {
        for _ in 0..60 * 40 {
            let polite = |j: &Journey| j.flow.vehicles.iter().filter(|v| v.polite > 0.).count();
            let before = polite(&j);
            let input = robot.drive(&j.sim, Some(&j.flow));
            j.step(input, horn);
            made[usize::from(horn)] += polite(&j).saturating_sub(before);
        }
    }
    println!("{made:?} made room without and with a horn");
    assert!(made[1] > 0 && made[1] > made[0]);
}

#[test]
fn turns_off_at_junctions_without_a_jump() {
    let land = land();
    let p = place(&land, "Bhuntar");
    let mut j = journey(&land, verge(&land, p.road, p.sample + 12), 11., 100);
    let mut last: HashMap<usize, (usize, f64, f64)> = HashMap::new();
    let (mut turned, mut furthest) = (0, 0f64);
    for _ in 0..60 * 150 {
        j.step(PARKED, false);
        for v in &j.flow.vehicles {
            if !v.here || v.mode() != Mode::Lane {
                last.remove(&v.index);
                continue;
            }
            if let Some((road, x, z)) = last.insert(v.index, (v.road, v.being.x, v.being.z)) {
                turned += usize::from(road != v.road);
                let moved = (v.being.x - x).hypot(v.being.z - z);
                // Someone much further away was taken off the road and put on it again.
                if moved < 60. {
                    furthest = furthest.max(moved - v.speed() / 60.);
                }
            }
        }
    }
    println!("{turned} turned off, and none moved more than {furthest:.2} m at once");
    assert!(turned > 1 && furthest < 0.6);
}

#[test]
fn thins_out_at_night() {
    let land = land();
    let count = |name: &str, hour: f64| {
        let p = place(&land, name);
        let mut j = journey(&land, verge(&land, p.road, p.sample), hour, 100);
        (0..60 * 20).map(|_| {
            j.step(PARKED, false);
            j.flow.active() as f64
        }).sum::<f64>() / 1200.
    };
    let n = [("Karnal", 13.), ("Karnal", 2.), ("Marhi", 13.), ("Marhi", 2.)].map(|(p, h)| count(p, h));
    println!("Karnal and Marhi, by day and by night: {n:.1?}");
    assert!(n[1] < n[0] * 0.55 && n[2] > 1. && n[3] < n[2] * 0.4);
}

/// Tyres have to stand on the ground that is drawn and driven on, all the way along the valley.
#[test]
fn wheels_touch_the_road() {
    let land = land();
    let p = place(&land, "Kullu");
    let mut j = journey(&land, verge(&land, p.road, p.sample), 11., 7);
    let (mut worst, mut sum, mut count) = (0f64, 0., 0);
    for t in 0..60 * 40 {
        j.step(PARKED, false);
        if t % 30 != 0 {
            continue;
        }
        // Bridges carry the road high above the ground that is asked here.
        let open = |v: &RoadUser| (-3..=3).all(|k| land.roads[v.road].built.get(((v.along / ROAD_STEP) as i64 + k).max(0) as usize) == Some(&Built::Open));
        for v in j.flow.vehicles.iter().filter(|v| v.here && v.mode() == Mode::Lane && open(v) && v.position.x.abs() < 180. && v.position.z.abs() < 180.) {
            let up = v.position.y - j.sim.map.height_at(v.position.x, v.position.z);
            worst = if up.abs() > worst.abs() { up } else { worst };
            sum += up.abs();
            count += 1;
        }
    }
    println!("{count} looks, {:.3} m off on average, {worst:.3} m at worst", sum / f64::from(count));
    assert!(count > 50 && sum / f64::from(count) < 0.03 && worst.abs() < 0.2);
}

/// Which way a vehicle points, in radians.
fn yaw(v: &RoadUser) -> f64 {
    let q = v.rotation;
    (2. * (q.x * q.z + q.w * q.y)).atan2(1. - 2. * (q.x * q.x + q.y * q.y))
}

/// Nobody is thrown about: not by a change of lane, a corner, or the end of the road. The original reached 26 m/s².
#[test]
fn steers_like_something_heavy() {
    let land = land();
    let work = ["Karnal", "Shimla", "Kullu", "Manali", "Marhi", "Mandi"].map(|name| {
        let land = land.clone();
        std::thread::spawn(move || {
            let p = place(&land, name);
            let mut j = journey(&land, verge(&land, p.road, p.sample), 11., 7);
            let mut last = vec![(0., f64::NAN, 0); j.flow.vehicles.len()];
            let (mut side, mut twitch) = (vec![], vec![]);
            for _ in 0..60 * 120 {
                j.step(PARKED, false);
                for (v, last) in j.flow.vehicles.iter().zip(&mut last) {
                    let (before, rate, jumps) = *last;
                    let now = yaw(v);
                    let turned = (now - before).sin().atan2((now - before).cos()) * 60.;
                    let same = v.here && v.mode() == Mode::Lane && jumps == v.jumps;
                    if same && f64::is_finite(rate) {
                        side.push((turned * v.speed()).abs());
                        twitch.push((turned - rate).abs() * 60.);
                    }
                    *last = (now, if same { turned } else { f64::NAN }, v.jumps);
                }
            }
            side.sort_by(f64::total_cmp);
            twitch.sort_by(f64::total_cmp);
            let at = |v: &[f64], part: f64| v[(v.len() as f64 * part) as usize];
            (name, [at(&side, 0.999), at(&side, 1. - 1e-9), at(&twitch, 0.999), at(&twitch, 1. - 1e-9)])
        })
    });
    for w in work {
        let (name, [side, most, twitch, worst]) = w.join().unwrap();
        println!("{name}: side force {side:.1} m/s2, at most {most:.1}; turns change by {twitch:.1} rad/s2, at most {worst:.1}");
        assert!(side < 4.2 && most < 6.5 && twitch < 6. && worst < 20., "{name}");
    }
}

/// After a blow a vehicle steers back into its lane, and does not glide there.
#[test]
fn drives_on_after_a_blow() {
    let land = land();
    let p = place(&land, "Marhi");
    let mut j = journey(&land, verge(&land, p.road, p.sample), 11., 7);
    let mut hit = None;
    let (mut glided, mut back) = (0f64, false);
    for _ in 0..60 * 90 {
        j.step(PARKED, false);
        let at = j.truck().position(&j.sim.physics);
        match hit {
            None => {
                let near = |v: &RoadUser| (12. ..30.).contains(&(v.position.x - at.x).hypot(v.position.z - at.z));
                let Some(k) = j.flow.vehicles.iter().position(|v| v.here && v.mode() == Mode::Lane && v.speed() > 5. && v.kind.length < 6. && near(v)) else { continue };
                let v = &mut j.flow.vehicles[k];
                v.enter(&mut j.sim.physics, Mode::Loose);
                v.read(&j.sim.physics);
                let mut state = v.state;
                // Turned aside by the blow.
                state[14] += 2.;
                state[18] += 0.9;
                v.restore(&mut j.sim.physics, &state);
                hit = Some((k, None));
            }
            Some((k, start)) => {
                let v = &j.flow.vehicles[k];
                let here = (v.position.x + j.sim.origin.0, v.position.z + j.sim.origin.1);
                match (v.mode(), start) {
                    (Mode::Return, None) => hit = Some((k, Some(here))),
                    (Mode::Return, Some((x, z))) => glided = glided.max((here.0 - x).hypot(here.1 - z)),
                    (Mode::Lane, Some(_)) if v.speed() > 4. => {
                        back = true;
                        break;
                    }
                    _ => {}
                }
            }
        }
    }
    println!("after {hit:?} it glided {glided:.2} m");
    assert!(back && glided < 0.6, "{back} {glided}");
}
