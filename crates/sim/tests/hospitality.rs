//! Places beside the road: who parks where, who sits where, and whether everybody gets home again.
use sim::{Activity, ControlInput, Hospitality, Journey, JourneyOptions, RoadUser, Stage, Stir, Supply, NEUTRAL_INPUT};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, OnceLock};
use world::{establishments_of, Establishment, EstablishmentKind, Land, SpawnPad};

const PARKED: ControlInput = ControlInput { handbrake: true, ..NEUTRAL_INPUT };
const MINUTE: usize = 3600;
/// Where a vehicle keeps the angle to its lane.
const DRIFT: usize = 6;

fn land() -> Arc<Land> {
    static LAND: OnceLock<Arc<Land>> = OnceLock::new();
    LAND.get_or_init(|| Arc::new(Land::load(include_bytes!("../../../assets/himachal.world")).unwrap().enliven())).clone()
}

struct Day {
    j: Journey,
    h: Hospitality,
    e: Establishment,
    hour: f64,
    rain: f64,
    spent: std::time::Duration,
    longest: std::time::Duration,
    steps: u32,
}

impl Day {
    /// Somebody watches a place from the hill behind it.
    fn at(kind: EstablishmentKind, hour: f64, rain: f64, seed: i32) -> Self {
        let land = land();
        let e = establishments_of(&land).iter().find(|e| e.kind == kind).unwrap().clone();
        let p = e.world(0., 0., -90.);
        let mut j = Journey::new(land.clone(), SpawnPad { x: p.x, z: p.z, yaw: 0. }, JourneyOptions { hour, seed, supply: Supply::Here });
        j.flow.varied_drivers = true;
        j.flow.focus = Some((e.x, e.z));
        j.flow.bustle = 1.;
        let mut h = Hospitality::new(land, &mut j.flow, seed);
        j.flow.settle(&mut j.sim, e.x, e.z);
        let begun = std::time::Instant::now();
        h.settle(&mut j.sim, &mut j.flow, hour, rain, 0.);
        println!("[measured] filling the places around takes {:.0} us", begun.elapsed().as_secs_f64() * 1e6);
        Self { j, h, e, hour, rain, spent: Default::default(), longest: Default::default(), steps: 0 }
    }

    fn step(&mut self) {
        self.j.step(PARKED, false);
        self.j.flow.bustle = 1.;
        let begun = std::time::Instant::now();
        self.h.step(&mut self.j.sim, &mut self.j.flow, self.hour, self.rain, 0.);
        self.spent += begun.elapsed();
        self.longest = self.longest.max(begun.elapsed());
        self.steps += 1;
    }

    fn place(&self) -> usize {
        self.h.houses.iter().position(|h| h.e.id == self.e.id).unwrap()
    }

    fn parked(&self) -> impl Iterator<Item = &RoadUser> {
        self.j.flow.vehicles.iter().filter(|v| v.here && v.parked())
    }
}

/// How deep two vehicles stand in each other, by their boxes along the road.
fn overlap(a: &RoadUser, b: &RoadUser) -> bool {
    a.being.road == b.being.road && (a.being.s - b.being.s).abs() < a.being.half_length + b.being.half_length - 0.1 && (a.being.aside - b.being.aside).abs() < a.being.half_width + b.being.half_width - 0.05
}

#[derive(Default)]
struct Told {
    arrivals: usize,
    nose_in: usize,
    reversing: bool,
    departures: usize,
    askew: f64,
    short: f64,
    seen: BTreeMap<String, usize>,
    stirs: BTreeMap<String, usize>,
    most: usize,
    served: usize,
    parties: usize,
    stuck: Vec<String>,
}

/// Lives through some minutes, and checks in every tick what must never happen.
fn watch(d: &mut Day, minutes: usize) -> Told {
    let mut t = Told::default();
    let k = d.place();
    let mut before: BTreeSet<usize> = d.parked().map(|v| v.index).collect();
    let mut old: BTreeSet<usize> = BTreeSet::new();
    let mut slow: BTreeMap<usize, usize> = BTreeMap::new();
    for n in 0..minutes * MINUTE {
        d.step();
        let e = &d.e;
        // One vehicle for each berth, and one berth for each vehicle.
        let mut held = BTreeSet::new();
        for id in d.j.flow.vehicles.iter().filter(|v| v.here).filter_map(|v| v.berth()) {
            assert!(held.insert(id), "two drivers have reserved berth {id}");
        }
        let now: BTreeSet<usize> = d.parked().map(|v| v.index).collect();
        for &v in now.difference(&before) {
            let v = &d.j.flow.vehicles[v];
            let halt = v.halt.unwrap();
            t.arrivals += 1;
            if halt.out > e.paved + 7.0 {
                t.nose_in += 1;
                assert!(v.being.hx * e.hx + v.being.hz * e.hz < -0.98, "park facing the retaining wall");
            }
            t.askew = t.askew.max(f64::from(v.state[DRIFT]).abs());
            t.short = t.short.max((halt.out - v.out).abs()).max((halt.s - v.along).abs());
            let near = v.out - v.being.half_width;
            assert!(near > e.paved - 0.05, "a parked {:?} stands {:.2} m on the tarmac", v.name, e.paved - near);
        }
        t.departures += before.difference(&now).count();
        before = now;
        for a in d.parked() {
            for b in d.j.flow.vehicles.iter().filter(|b| b.here && b.index != a.index) {
                assert!(!overlap(a, b), "{:?} and {:?} stand in each other after {} s", a.name, b.name, n / 60);
            }
        }
        // Whoever has been let go must find a gap.
        for v in d.j.flow.vehicles.iter().filter(|v| v.here) {
            if v.berth().is_some() && v.out > e.paved + 5. && v.shunt < -0.5 {
                t.reversing = true;
            }
            let leaving = v.berth().is_some() && !v.parked() && v.speed() < 0.05;
            let s = slow.entry(v.index).or_default();
            *s = if leaving { *s + 1 } else { 0 };
            if *s == 75 * 60 {
                let near: Vec<String> = d.j.flow.vehicles.iter().filter(|o| o.here && o.road == v.road && (o.along - v.along).abs() < 60.).map(|o| format!("{:?} way {} at {:+.1} out {:.1} v {:.1} wait {:.0} halt {}", o.name, o.dir, (o.along - v.along) * v.way(), o.out, o.speed(), o.waiting(), o.halt.is_some())).collect();
                t.stuck.push(format!("{} min: {:?} {near:#?} walkers {:?}", n / MINUTE, v.name, d.j.flow.walkers.iter().map(|w| ((w.s - v.along) * v.way(), w.aside * v.way())).collect::<Vec<_>>()));
            }
        }
        // Nobody shares a chair.
        let mut chairs = BTreeSet::new();
        for p in d.h.people.iter().filter(|p| p.here) {
            if let Some(n) = p.nook {
                assert!(chairs.insert(n), "two people at nook {n}");
            }
            assert!(p.at.x.is_finite() && p.at.y.is_finite() && (p.at.x - p.was.x).hypot(p.at.z - p.was.z) < 0.4 || n < 2 || p.was == p.at, "somebody leaps {:.2} m while they {:?}", (p.at.x - p.was.x).hypot(p.at.z - p.was.z), p.doing);
            *t.seen.entry(format!("{:?}", p.doing)).or_default() += 1;
        }
        t.most = t.most.max(d.h.guests(k));
        assert!(d.h.guests(k) <= e.nooks.len() + 6);
        for (s, _, _) in d.h.stirs.0.drain(..) {
            *t.stirs.entry(format!("{s:?}")).or_default() += 1;
        }
        let slots: BTreeSet<usize> = (0..d.h.parties.len()).filter(|&s| d.h.parties[s].as_ref().is_some_and(|p| p.served)).collect();
        t.served += slots.difference(&old).count();
        old = slots;
        t.parties = d.h.parties.iter().flatten().filter(|p| p.stage != Stage::Away).count();
    }
    t
}

fn lively(kind: EstablishmentKind, hour: f64) -> Told {
    let mut d = Day::at(kind, hour, 0., 5);
    let first = d.h.guests(d.place());
    let t = watch(&mut d, 14);
    println!("[measured] {kind:?}: {:.1} us of each step go to the guests, at most {:.0} us", d.spent.as_secs_f64() * 1e6 / f64::from(d.steps), d.longest.as_secs_f64() * 1e6);
    println!("{kind:?}: {first} guests at first, at most {}, {} vehicles came and {} went, {} parties served, off by {:.2} m and {:.3} rad\n  did {:?}\n  heard {:?}", t.most, t.arrivals, t.departures, t.served, t.short, t.askew, t.seen, t.stirs);
    assert!(t.stuck.is_empty(), "{:?}", t.stuck);
    assert!(t.short < 1.6 && t.askew < 0.15);
    assert!(first > 0 && t.departures > 0 && t.served > 0);
    for what in [Activity::WalkTo, Activity::Drink, Activity::Talk, Activity::Work, Activity::Wait] {
        assert!(t.seen.contains_key(&format!("{what:?}")), "nobody ever does {what:?}");
    }
    t
}

#[test]
fn a_tea_stall_lives() {
    lively(EstablishmentKind::ChaiStall, 8.);
}

#[test]
fn a_dhaba_lives() {
    lively(EstablishmentKind::Dhaba, 13.);
}

#[test]
fn a_restaurant_lives() {
    let t = lively(EstablishmentKind::Restaurant, 13.);
    assert!(t.arrivals > 0, "no one ever turns in");
    assert!(t.nose_in > 0 && t.reversing, "exercise both halves of a parking manoeuvre");
}

#[test]
fn a_riverside_place_lives() {
    lively(EstablishmentKind::Riverside, 17.);
}

#[test]
fn nights_are_quiet_and_rain_drives_people_under_a_roof() {
    let count = |kind, hour, rain| (1..6).map(|seed| { let d = Day::at(kind, hour, rain, seed); d.h.guests(d.place()) }).sum::<usize>();
    let noon = count(EstablishmentKind::Dhaba, 13.2, 0.);
    let night = count(EstablishmentKind::Dhaba, 3., 0.);
    let late = count(EstablishmentKind::Restaurant, 1., 0.);
    println!("dhaba {noon} at noon and {night} at three, restaurant {late} at one");
    assert!(night == 0 && noon > 40 && late > 0 && late * 2 < noon * 2);
    let d = Day::at(EstablishmentKind::Dhaba, 13.2, 0.9, 3);
    assert!(d.h.people.iter().filter(|p| p.here && !p.role.is_staff()).all(|p| p.nook.is_none_or(|n| d.e.nooks[n].covered)));
}

#[test]
fn the_same_day_is_the_same_twice_and_a_place_that_is_far_away_sleeps() {
    let run = || {
        let mut d = Day::at(EstablishmentKind::Dhaba, 12.5, 0., 9);
        for _ in 0..2 * MINUTE { d.step() }
        d.h.people.iter().map(|p| (p.here, p.at.x.to_bits(), p.at.z.to_bits(), p.doing)).collect::<Vec<_>>()
    };
    assert_eq!(run(), run());
    let mut d = Day::at(EstablishmentKind::Dhaba, 12.5, 0., 9);
    assert!(d.h.people.iter().any(|p| p.here));
    d.j.flow.focus = Some((d.e.x + 900., d.e.z));
    for _ in 0..70 { d.step() }
    assert!(d.h.people.iter().all(|p| !p.here) && d.h.houses.iter().all(|h| !h.awake || h.e.id != d.e.id));
}

#[test]
fn engines_start_and_stop_with_their_drivers() {
    let mut d = Day::at(EstablishmentKind::Restaurant, 13., 0., 21);
    let t = watch(&mut d, 8);
    let heard = |s: Stir| t.stirs.get(&format!("{s:?}")).copied().unwrap_or(0);
    assert!(heard(Stir::EngineStart) > 0 && heard(Stir::Door) > 1, "{:?}", t.stirs);
}

/// A group asks to leave at once while through traffic continues. The two
/// wings can work independently, but neighbours must never back into each other.
#[test]
fn a_full_car_park_empties_without_double_booking_the_aisle() {
    let mut d = Day::at(EstablishmentKind::Restaurant, 3., 0., 5);
    let bays: Vec<_> =
        d.j.flow
            .berths()
            .iter_mut()
            .filter(|b| b.place == d.e.id && matches!(b.layout, world::ParkingLayout::Row { .. }))
            .map(|b| {
                b.draw = [0., 0., 1., 1., 1., 0.];
                b.id
            })
            .collect();
    assert_eq!(bays.len(), 10);
    let mut drivers = vec![];
    for id in bays {
        let driver = d.j.flow.park(&mut d.j.sim, id, 0.5).expect("one car per bay");
        assert!(d.j.flow.park(&mut d.j.sim, id, 0.5).is_none());
        drivers.push(driver);
    }
    for b in d.j.flow.berths() {
        b.draw = [0.; 6];
    }
    for &i in &drivers {
        d.j.flow.release(i);
    }
    let mut reversed = BTreeSet::new();
    let mut together = false;
    for _ in 0..2 * MINUTE {
        d.j.step(PARKED, false);
        let mut wings = BTreeSet::new();
        for &i in &drivers {
            let v = &d.j.flow.vehicles[i];
            if v.berth().is_some() && v.shunt < -0.01 {
                reversed.insert(i);
                assert!(wings.insert(v.along > d.e.s()), "two reversing in one row");
            }
        }
        together |= wings.len() == 2;
        if drivers.iter().all(|&i| d.j.flow.vehicles[i].berth().is_none()) {
            break;
        }
    }
    assert!(together);
    assert_eq!(reversed.len(), drivers.len());
    for i in drivers {
        assert!(d.j.flow.vehicles[i].berth().is_none(), "driver {i} stranded");
    }
}

#[test]
fn the_player_can_take_a_bay_before_the_place_fills() {
    let mut d = Day::at(EstablishmentKind::Restaurant, 3., 0., 7);
    let [u, _, v, _] = d.e.parking_walls[1];
    let p = d.e.world(u, 0., v + 3.15);
    d.j.travel(SpawnPad { x: p.x, z: p.z, yaw: (-d.e.hx).atan2(-d.e.hz) }, None);
    for _ in 0..90 {
        d.j.step(PARKED, false);
    }
    let bays: Vec<_> =
        d.j.flow
            .berths()
            .iter_mut()
            .filter(|b| b.place == d.e.id)
            .map(|b| {
                b.draw = [0., 0., 0., 1., 0., 0.];
                b.id
            })
            .collect();
    assert!(d.j.flow.park(&mut d.j.sim, bays[1], 0.5).is_none());
    assert!(d.j.flow.park(&mut d.j.sim, bays[2], 0.5).is_some(), "leave the adjacent bay usable");
}

/// Reuse the surveyed shoulder for an independent destination with its own
/// schedule. No hospitality ticks or guest logic are needed for manoeuvres.
#[test]
fn independent_parking_yields_to_a_pedestrian_then_clears() {
    let mut d = Day::at(EstablishmentKind::Restaurant, 3., 0., 7);
    let place = 0x7000_0001;
    let e = &d.e;
    d.j.flow.berths().retain(|b| b.place != e.id);
    let others = d.j.flow.berths().len();
    d.j.flow.register_parking(place, e.road, e.side, &e.spaces);
    d.j.flow.register_parking(place, e.road, e.side, &e.spaces);
    assert_eq!(d.j.flow.berths().len(), others + e.spaces.len());
    let b = d.j.flow.berths().iter_mut().find(|b| b.place == place).unwrap();
    b.draw = [0., 0., 0., 1., 0., 0.];
    let id = b.id;
    let k = d.j.flow.park(&mut d.j.sim, id, 0.3).unwrap();
    let car = d.j.flow.vehicles[k].being;
    let mut person = sim::Being::new(None);
    person.x = car.x - 3.4 * car.hx;
    person.z = car.z - 3.4 * car.hz;
    person.y = car.y;
    person.half_width = 0.3;
    person.half_length = 0.35;
    d.j.flow.release(k);
    for _ in 0..12 * 60 {
        d.j.flow.walkers.push(person);
        d.j.step(PARKED, false);
    }
    let waiting = &d.j.flow.vehicles[k];
    assert_eq!(waiting.berth(), Some(id));
    assert!(waiting.out > e.paved + 8.5 && waiting.shunt == 0.);
    for _ in 0..MINUTE {
        d.j.step(PARKED, false);
        if d.j.flow.vehicles[k].berth().is_none() {
            return;
        }
    }
    panic!("driver did not resume after the pedestrian cleared the bay");
}
