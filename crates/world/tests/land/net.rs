use world::*;

use crate::{golden, land, list, num, off, sum};

fn letters(text: &str) -> u64 {
    sum(text.encode_utf16().map(u32::from))
}

#[test]
fn signs_match_on_every_road() {
    let land = land();
    let file = golden("land-net.json");
    let book = sign_book(land);
    for (n, want) in list(&file["few"]).iter().enumerate() {
        let s = &book.on(9)[n];
        assert_eq!((s.key.as_str(), s.sample as f64, f64::from(s.way)), (want[3].as_str().unwrap(), num(&want[4]), num(&want[5])), "sign {n}: {s:?}");
    }
    let one = |n: usize| {
        let want = &list(&file["signs"])[n];
        let all = book.on(n);
        let id = &land.roads[n].id;
        assert_eq!(all.len() as f64, num(&want[0]), "signs of {id}");
        let keys: Vec<&str> = all.iter().map(|s| s.key.as_str()).collect();
        assert_eq!(Some(letters(&keys.join("\n"))), want[1].as_u64(), "words of {id}");
        let whole = all.iter().flat_map(|s| [s.sample as i32, s.way, i32::from(s.solid), s.struts.len() as i32, s.number]);
        assert_eq!(Some(sum(whole.map(|v| v as u32))), want[2].as_u64(), "places of {id}");
        let total = |f: fn(&Sign) -> f64| all.iter().map(f).sum::<f64>();
        let sums = [total(|s| s.x), total(|s| s.y), total(|s| s.z), total(|s| s.fx), total(|s| s.up), total(|s| s.wide * 3.0 + s.tall), total(|s| s.struts.iter().flatten().sum())];
        for (k, got) in sums.into_iter().enumerate() {
            assert!(off(got, num(&want[3 + k])) < 1e-4, "sum {k} of {id}: {got}, not {}", want[3 + k]);
        }
    };
    // Roads are found side by side, as the game does.
    std::thread::scope(|s| {
        for part in 0..4 {
            s.spawn(move || (part..land.roads.len()).step_by(4).for_each(one));
        }
    });
    for want in list(&file["inside"]) {
        let v: Vec<f64> = list(want).iter().map(num).collect();
        let found = book.within(v[0] - 200.0, v[1] - 200.0, v[0] + 264.0, v[1] + 264.0);
        assert_eq!([found.len() as f64, sum(found.iter().flat_map(|s| [s.road as u32, s.sample as u32])) as f64], v[2..]);
    }
}

#[test]
fn bends_and_junctions_match() {
    let land = land();
    let file = golden("land-net.json");
    for (r, want) in land.roads.iter().zip(list(&file["bends"])) {
        let all = bends_of(r);
        let got = sum(all.iter().flat_map(|b| [b.from as u32, b.to as u32, b.number, b.of]));
        assert_eq!((all.len() as f64, Some(got)), (num(&want[0]), want[1].as_u64()), "bends of {}", r.id);
    }
    let net = RoadNet::new(land);
    let stretches: Vec<[usize; 5]> = net.stretches().iter().map(|s| [s.road, s.from, s.to, s.a, s.b]).collect();
    assert_eq!(serde_json::json!(stretches), file["stretches"]);
    assert_eq!(serde_json::json!(net.nodes()), file["nodes"]);
    let tunnels: Vec<[usize; 3]> = tunnels_of(&land.roads).iter().map(|t| [t.road, t.from, t.to]).collect();
    assert_eq!(serde_json::json!(tunnels), file["tunnels"]);
    let ways = (0..net.stretches().len()).flat_map(|n| [(n, 1), (n, -1)]);
    let arms: Vec<Vec<[i64; 4]>> = ways.map(|(n, way)| arms_at(net, n, way).iter().map(|a| [a.stretch as i64, a.sample as i64, i64::from(a.way), i64::from(a.arrow)]).collect()).collect();
    assert_eq!(serde_json::json!(arms), file["arms"]);
}

#[test]
fn ways_and_places_on_roads_match() {
    let land = land();
    let file = golden("land-net.json");
    let net = RoadNet::new(land);
    for want in list(&file["routes"]) {
        let at = |k: usize| RoadSample { road: num(&want[k]) as usize, sample: num(&want[k + 1]) as usize };
        let legs = net.route(at(0), at(2)).map(|legs| legs.iter().map(|g| [g.road, g.from, g.to]).collect::<Vec<_>>());
        assert_eq!(serde_json::json!(legs), want[4], "from {:?} to {:?}", at(0), at(2));
    }
    for want in list(&file["near"]) {
        let same = |what: &str, got: &[f64], want: &[serde_json::Value]| {
            assert!(got.len() == want.len() && got.iter().zip(want).all(|(&a, b)| off(a, num(b)) < 1e-9), "{what}: {got:?}, not {want:?}");
        };
        let (road, s, way) = (num(&want["road"]) as usize, num(&want["s"]), num(&want["way"]) as i32);
        let p = net.spot(road, s, num(&want["aside"]));
        same("spot", &[p.x, p.y, p.z, p.hx, p.hz, p.bank], list(&want["spot"]));
        let pad = net.pad(road, (s / 4.0) as usize, way);
        same("pad", &[pad.x, pad.z, pad.yaw], list(&want["pad"]));
        let from = &want["from"];
        match net.nearest(num(&from[0]), num(&from[1]), 25.0, from[2].as_f64()) {
            Some(on) => same("nearest", &[on.road as f64, on.s, on.aside, on.distance], list(&want["on"])),
            None => assert!(want["on"].is_null()),
        }
    }
}

#[test]
fn the_world_file_packs_back_to_the_same_bytes() {
    let file = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/himachal.world")).unwrap();
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut flate2::read::GzDecoder::new(&file[..]), &mut bytes).unwrap();
    assert!(encode_world(&decode_world(&bytes).unwrap()) == bytes, "packing changes the file");
    // A torn file is an error and not a crash.
    for n in [0, 5, 1000, 700_000, bytes.len() / 2, bytes.len() - 1] {
        assert!(decode_world(&bytes[..n]).is_err(), "{n} bytes are taken for a world");
    }
}
