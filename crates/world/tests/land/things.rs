use serde_json::Value;
use world::*;

use crate::{golden, land, list, num, off, sum, sum_f32};

/// `HighwayDhaba` as `highway-dhaba`: how the original writes the kinds that are enums here.
fn word(kind: impl std::fmt::Debug) -> String {
    let mut out = String::new();
    for c in format!("{kind:?}").chars() {
        if c.is_uppercase() && !out.is_empty() {
            out.push('-');
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}

/// Compares a row of numbers and returns how far the worst is off.
fn worst(what: &str, got: &[f64], want: &[Value]) -> f64 {
    assert_eq!(got.len(), want.len(), "{what}");
    let gap = got.iter().zip(want).fold(0.0_f64, |gap, (&a, b)| gap.max(off(a, num(b))));
    assert!(gap < 2e-4, "{what}: {got:?}, not {want:?}");
    gap
}

fn letters(text: &str) -> u64 {
    sum(text.encode_utf16().map(u32::from))
}

#[test]
fn noise_and_climate_match() {
    for (k, want) in list(&golden("land-things.json")["noise"]).iter().enumerate() {
        let n = k as i32;
        let luck = |salt| hash2(n, salt, 98);
        let (x, z) = ((luck(1) - 0.5) * 60000.0, (luck(2) - 0.5) * 60000.0);
        let f = field_at(x, z);
        let got = [
            x,
            z,
            hash2(x.floor() as i32, z.floor() as i32, n),
            value_noise(x * 0.31, z * 0.31, n),
            dryness_at(x, z),
            snowiness(600.0, luck(3) * 1.6, luck(4), x, z),
            drift_beside(x, z, 780.0, f64::from(n) * 37.0),
            f64::from(f.crop as u8),
            f.tint,
            f.edge,
            f.row,
        ];
        // The numbers of the file are read with an error in the last bit.
        assert!(got.iter().zip(list(want)).all(|(&a, b)| off(a, num(b)) <= 1e-11), "{got:?}, not {want}");
    }
}

#[test]
fn roads_match() {
    let file = golden("land-things.json");
    for (r, want) in land().roads.iter().zip(list(&file["roads"])) {
        assert_eq!((r.id.as_str(), r.count as u64), (want["id"].as_str().unwrap(), want["count"].as_u64().unwrap()));
        let sums = [&r.median, &r.paved, &r.level, &r.hx, &r.hz, &r.bend, &r.bank, &r.steep, &r.fall_left, &r.fall_right, &r.lay, &r.drift].map(|v| sum_f32(v));
        assert_eq!(sums.to_vec(), list(&want["sums"]).iter().map(|v| v.as_u64().unwrap()).collect::<Vec<_>>(), "{}", r.id);
        assert_eq!(r.lays.len(), list(&want["lays"]).len());
        for (lay, want) in r.lays.iter().zip(list(&want["lays"])) {
            let got = serde_json::json!([lay.from, lay.mid, lay.to, lay.side, lay.wide, word(lay.use_), lay.seed]);
            assert!(list(&got).iter().zip(list(want)).all(|(a, b)| a == b || a.is_number() && num(a) == num(b)), "{got}, not {want}");
        }
    }
}

#[test]
fn tiles_match() {
    let land = land();
    let file = golden("land-things.json");
    let open = tunnels_of(&land.roads);
    let mut gap = 0.0_f64;
    let mut differ = Vec::new();
    for want in list(&file["tiles"]) {
        let (tx, tz) = (num(&want["tx"]) as i32, num(&want["tz"]) as i32);
        let t = make_ground_tile(land, tx, tz, if want["open"] == true { &open } else { &[] });
        let at = |what: &str| format!("{what} of tile {tx}, {tz}");
        let things = &t.things;
        for (what, got) in [("heights", sum_f32(&t.heights)), ("surfaces", sum(t.surfaces.iter().map(|&v| u32::from(v)))), ("water", sum_f32(&t.water))] {
            if want[what].as_u64() != Some(got) {
                differ.push(at(what));
            }
        }
        // Plants grow in a way of their own here. See the tests about them below.
        let mut rows = |what: &str, got: Vec<(String, Vec<f64>)>| {
            let want = list(&want[what]);
            assert_eq!(got.len(), want.len(), "{}", at(what));
            for ((kind, numbers), want) in got.iter().zip(want) {
                let mut want = list(want);
                if !kind.is_empty() {
                    assert_eq!(kind.as_str(), want[0], "{}", at(what));
                    want = &want[1..];
                }
                gap = gap.max(worst(&at(what), numbers, want));
            }
        };
        let yes = |v: bool| f64::from(u8::from(v));
        let home = |h: &Home| (String::new(), vec![h.x, h.y, h.z, h.hx, h.hz, h.wide, h.deep, f64::from(h.floors), h.foot, f64::from(h.style as u8), f64::from(h.seed), yes(h.shop)]);
        rows("homes", things.homes.iter().map(home).collect());
        let item = |i: &Item| (word(i.kind), vec![i.x, i.y, i.z, i.hx, i.hz, i.climb, i.wide, i.tall, i.long, i.tint, i.road as f64, i.sample as f64]);
        rows("items", things.items.iter().map(item).collect());
        let post = |p: &Post| {
            let next = p.next.map_or(f64::NEG_INFINITY, |n| n.x);
            (word(p.kind), vec![p.x, p.y, p.z, p.hx, p.hz, p.tall, f64::from(p.to_road), f64::from(p.seed), p.road as f64, p.sample as f64, yes(p.steel), yes(p.lit), next])
        };
        rows("posts", things.street.posts.iter().map(post).collect());
        rows("models", things.street.models.iter().map(|m| (m.model.name().to_owned(), vec![m.x, m.y, m.z, m.fx, m.fz, f64::from(m.tint)])).collect());
        assert_eq!(things.street.sites.len() as f64, num(&want["sites"]));
        let boxes = &things.boxes;
        let names: Vec<String> = boxes.iter().map(|b| format!("{}:{}", b.id, b.surface as u8)).collect();
        assert_eq!((boxes.len() as f64, Some(letters(&names.join(",")))), (num(&want["boxes"][0]), want["boxes"][1].as_u64()), "{}", at("boxes"));
        let total = |f: &dyn Fn(&BoxProp) -> f64| boxes.iter().map(f).sum::<f64>();
        let facing = |b: &BoxProp| b.facing.map_or(0.0, |f| f.x - 2.0 * f.z);
        let got = [total(&|b| b.position.x), total(&|b| b.position.y), total(&|b| b.position.z), total(&|b| b.half.x), total(&|b| b.half.y), total(&|b| b.half.z), total(&|b| b.pitch), total(&facing)];
        gap = gap.max(worst(&at("boxes"), &got, &list(&want["boxes"])[2..]));
    }
    println!("worst number of a tile is {gap} off");
    assert!(differ.is_empty(), "these differ in their last bits: {differ:#?}");
}

#[test]
fn stands_match() {
    let land = land();
    for want in list(&golden("land-things.json")["stands"]) {
        let v: Vec<f64> = list(want).iter().map(num).collect();
        let mut homes = Vec::new();
        homes_on(land, v[0] - 16.0, v[1] - 16.0, 288.0, &mut homes);
        assert_eq!(homes.len() as f64, v[2]);
    }
}

/// All that grows on a square, one row for each plant.
fn grown(x: f64, z: f64, side: f64) -> Vec<Vec<f32>> {
    let land = land();
    let (mut homes, mut plants) = (Vec::new(), Vec::new());
    homes_on(land, x - 16.0, z - 16.0, side + 32.0, &mut homes);
    plants_on(land, &land.survey(x, z, 4.0, (side / 4.0) as usize + 1, 4.0, &[]), x, z, side, &homes, &mut plants);
    plants.chunks_exact(PLANT_STRIDE).map(<[f32]>::to_vec).collect()
}

/// The corner of the square on which a place lies.
fn square(name: &str) -> (f64, f64) {
    let p = land().data.places.iter().find(|p| p.name == name).unwrap();
    ((p.x / 256.0).floor() * 256.0, (p.z / 256.0).floor() * 256.0)
}

#[test]
fn plants_are_the_same_whoever_asks() {
    for name in ["Kullu", "Naggar", "Narkanda"] {
        let (x, z) = square(name);
        let sorted = |mut v: Vec<Vec<f32>>| {
            v.sort_by(|a, b| a.partial_cmp(b).unwrap());
            v
        };
        let whole = sorted(grown(x, z, 256.0));
        let parts = sorted([(0.0, 0.0), (128.0, 0.0), (0.0, 128.0), (128.0, 128.0)].into_iter().flat_map(|(a, b)| grown(x + a, z + b, 128.0)).collect());
        // Where two squares meet, each looks at the last sample of its own survey.
        let known: std::collections::HashSet<Vec<u32>> = parts.iter().map(|p| p.iter().map(|v| v.to_bits()).collect()).collect();
        let strange = whole.iter().filter(|p| !known.contains(&p.iter().map(|v| v.to_bits()).collect::<Vec<_>>())).count();
        println!("{name}: {} plants, {strange} differ, {} in parts", whole.len(), parts.len());
        assert!(whole.len() > 150 && strange * 200 < whole.len() && whole.len().abs_diff(parts.len()) * 200 < whole.len(), "{name}");
    }
}

#[test]
fn orchards_are_no_grid_and_woods_have_all_ages() {
    let (mut apples, mut woods) = (Vec::new(), Vec::new());
    for name in ["Kullu", "Naggar", "Manali", "Patlikuhal"] {
        let (x, z) = square(name);
        for (a, b) in (-3..=3).flat_map(|a| (-3..=3).map(move |b| (a, b))) {
            for p in grown(x + f64::from(a) * 256.0, z + f64::from(b) * 256.0, 256.0) {
                match Plant::from_f32(p[5]) {
                    Plant::Apple => apples.push(p),
                    Plant::Cedar => woods.push(f64::from(p[3])),
                    _ => {}
                }
            }
        }
    }
    // Trees on a lattice all sit at the same phase of it.
    let order = |axis: usize, step: f64| {
        let (s, c) = apples.iter().map(|p| (f64::from(p[axis]) / step * std::f64::consts::TAU).sin_cos()).fold((0.0, 0.0), |a, b| (a.0 + b.0, a.1 + b.1));
        s.hypot(c) / apples.len() as f64
    };
    let most = [0, 2].into_iter().flat_map(|axis| (30..100).map(move |k| (axis, f64::from(k) * 0.1))).map(|(axis, step)| order(axis, step)).fold(0.0, f64::max);
    let bloom = apples.iter().filter(|p| f64::from(p[7]) < BLOSSOM).count() as f64 / apples.len() as f64;
    woods.sort_by(f64::total_cmp);
    let at = |q: f64| woods[(q * woods.len() as f64) as usize];
    println!("{} apple trees, order {most:.3}, {:.0} % in blossom. {} cedars of {:.0} to {:.0} m", apples.len(), bloom * 100.0, woods.len(), at(0.05), at(0.95));
    assert!(apples.len() > 1000 && most < 0.12 && (0.04..0.3).contains(&bloom));
    assert!(at(0.05) < 7.0 && at(0.95) > 15.0);
}

#[test]
fn sites_match() {
    let file = golden("land-things.json");
    let (all, want) = (&sites_of(land()).all, list(&file["sites"]));
    assert_eq!(all.len(), want.len());
    for (n, (s, want)) in all.iter().zip(want).enumerate() {
        assert_eq!(word(s.kind).as_str(), want[0], "site {n}");
        let road = s.road.map_or(-1.0, |r| r as f64);
        worst("site", &[s.x, s.y, s.z, s.hx, s.hz, s.radius, s.foot, f64::from(s.seed), road, s.sample as f64, f64::from(s.side)], &list(want)[1..]);
    }
}
