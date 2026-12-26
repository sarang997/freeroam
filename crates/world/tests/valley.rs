//! The maps that do not move, against the values that the original gives. See tools/golden/truck-world.mjs.
use serde_json::Value;
use world::{get_map, get_valley, terrain_checksum, through_tunnel, wild, GameMap, StaticProp, Surface};

fn golden(name: &str) -> Value {
    let path = format!("{}/tests/golden/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn sum(words: impl IntoIterator<Item = u32>) -> u64 {
    u64::from(words.into_iter().fold(0x811c_9dc5_u32, |h, v| (h ^ v).wrapping_mul(0x0100_0193)))
}

fn sum_of_doubles<'a>(values: impl IntoIterator<Item = &'a f64>) -> u64 {
    // Minus zero is a different pattern of bits, and JavaScript keeps it too.
    sum(values.into_iter().flat_map(|v| [v.to_bits() as u32, (v.to_bits() >> 32) as u32]))
}

/// serde_json may read the last digit of a number wrongly. Lists that must match to the bit are compared by their sums.
const READ: f64 = 1e-12;

fn close(a: f64, b: &Value, within: f64, what: &str) {
    let b = b.as_f64().unwrap();
    assert!((a - b).abs() <= within, "{what}: {a} and not {b}");
}

fn numbers_of(prop: &StaticProp) -> [f64; 9] {
    let p = prop.position();
    let (radius, yaw, height, half) = match prop {
        StaticProp::Box(b) => (0.0, 0.0, 0.0, b.half),
        StaticProp::Log(l) => (l.radius, 0.0, 0.0, world::Vec3::ZERO),
        StaticProp::Tree(t) => (t.radius, t.yaw, t.height, world::Vec3::ZERO),
        StaticProp::Rock(r) => (r.radius, r.yaw, 0.0, world::Vec3::ZERO),
    };
    [p.x, p.y, p.z, radius, yaw, height, half.x, half.y, half.z]
}

/// What both maps have in common. `within` is how far heights and places may be off.
fn compare(map: &GameMap, want: &Value, within: f64) {
    assert_eq!(map.version, want["version"].as_u64().unwrap() as u32);
    assert_eq!(i64::from(map.seed), want["seed"].as_i64().unwrap());
    for at in want["asked"].as_array().unwrap() {
        let (x, z) = (at[0].as_f64().unwrap(), at[1].as_f64().unwrap());
        close(map.height_at(x, z), &at[2], within, "height");
        assert_eq!(map.surface_at(x, z) as u64, at[3].as_u64().unwrap(), "surface at {x}, {z}");
        let water = map.water_level_at(x, z);
        match at[4].as_f64() {
            Some(level) => assert!((water - level).abs() < 1e-12),
            None => assert_eq!(water, f64::NEG_INFINITY),
        }
    }
    let props = &want["props"];
    assert_eq!(map.props.len() as u64, props["count"].as_u64().unwrap());
    let count = |is: fn(&StaticProp) -> bool| map.props.iter().filter(|p| is(p)).count() as u64;
    assert_eq!(count(|p| matches!(p, StaticProp::Box(_))), props["boxes"].as_u64().unwrap());
    assert_eq!(count(|p| matches!(p, StaticProp::Log(_))), props["logs"].as_u64().unwrap());
    assert_eq!(count(|p| matches!(p, StaticProp::Tree(_))), props["trees"].as_u64().unwrap());
    assert_eq!(count(|p| matches!(p, StaticProp::Rock(_))), props["rocks"].as_u64().unwrap());
    let ids = map.props.iter().map(StaticProp::id).collect::<Vec<_>>().join(" ");
    assert_eq!(sum(ids.bytes().map(u32::from)), props["ids"].as_u64().unwrap());
    let step = map.props.len().div_ceil(60);
    for (prop, want) in map.props.iter().step_by(step).zip(props["some"].as_array().unwrap()) {
        assert_eq!(prop.id(), want[0].as_str().unwrap());
        let p = prop.position();
        close(p.x, &want[1], within, prop.id());
        close(p.y, &want[2], within, prop.id());
        close(p.z, &want[3], within, prop.id());
    }
    let gates = want["checkpoints"].as_array().unwrap();
    assert_eq!(map.checkpoints.len(), gates.len());
    for (gate, want) in map.checkpoints.iter().zip(gates) {
        assert_eq!(gate.name.as_deref(), want[0].as_str());
        for (v, k) in [(gate.x, 1), (gate.z, 2), (gate.radius, 3), (gate.yaw, 4)] {
            close(v, &want[k], 1e-12, "checkpoint");
        }
    }
    for (barrel, want) in map.barrels.iter().zip(want["barrels"].as_array().unwrap()) {
        assert_eq!(barrel.id, want[0].as_str().unwrap());
        for (v, k) in [(barrel.position.x, 1), (barrel.position.y, 2), (barrel.position.z, 3), (barrel.mass, 4)] {
            close(v, &want[k], within, "barrel");
        }
    }
    for (pad, want) in map.spawns.iter().zip(want["spawns"].as_array().unwrap()) {
        assert_eq!([pad.x, pad.z, pad.yaw], [0, 1, 2].map(|k| want[k].as_f64().unwrap()));
    }
}

/// The valley uses no function that machines round differently, so it must match to the last bit.
#[test]
fn the_valley_is_the_same_to_the_last_bit() {
    let want = golden("truck-valley.json");
    let valley = get_valley();
    let map = &valley.map;
    compare(map, &want, READ);
    assert_eq!(terrain_checksum(map), want["checksum"].as_str().unwrap());
    assert_eq!(sum(map.heights.iter().map(|v| v.to_bits())), want["heights"].as_u64().unwrap());
    assert_eq!(sum(valley.ground.surfaces.iter().map(|&v| u32::from(v))), want["surfaces"].as_u64().unwrap());
    assert_eq!(sum(valley.ground.trail_distance.iter().map(|v| v.to_bits())), want["trailDistance"].as_u64().unwrap());
    let creek = &valley.ground.creek;
    for (k, list) in [&creek.z, &creek.level, &creek.half].into_iter().enumerate() {
        assert_eq!(sum_of_doubles(list), want["creek"][k].as_u64().unwrap());
    }
    let numbers: Vec<f64> = map.props.iter().flat_map(numbers_of).collect();
    assert_eq!(sum_of_doubles(&numbers), want["props"]["sum"].as_u64().unwrap());
}

#[test]
fn its_roads_are_the_same() {
    let want = golden("truck-valley.json");
    let map = get_map("valley").unwrap();
    let highway = map.highway.as_ref().unwrap();
    for (trail, want) in map.trails.iter().chain([&highway.road]).zip(want["trails"].as_array().unwrap()) {
        assert_eq!(trail.name, want["name"].as_str().unwrap());
        assert_eq!(trail.count as u64, want["count"].as_u64().unwrap());
        assert_eq!(trail.length, want["length"].as_f64().unwrap());
        for (list, key) in [(&trail.x, "x"), (&trail.y, "y"), (&trail.z, "z"), (&trail.half, "half")] {
            assert_eq!(sum_of_doubles(list), want[key].as_u64().unwrap(), "{} of {}", key, trail.name);
        }
    }
    let want = &want["highway"];
    assert_eq!(highway.lane, want["lane"].as_f64().unwrap());
    assert_eq!(highway.crossing as u64, want["crossing"].as_u64().unwrap());
    for k in 0..2 {
        assert_eq!(highway.portals[k] as u64, want["portals"][k].as_u64().unwrap());
        assert_eq!(highway.bridge[k] as u64, want["bridge"][k].as_u64().unwrap());
    }
}

#[test]
fn the_same_things_stand_beside_the_highway() {
    let want = golden("truck-valley.json");
    let map = get_map("valley").unwrap();
    let models = map.roadside.iter().map(|p| p.model.name()).collect::<Vec<_>>().join(" ");
    assert_eq!(models, want["roadside"]["models"].as_str().unwrap());
    let numbers: Vec<f64> = map.roadside.iter().flat_map(|p| [p.x, p.y, p.z, p.fx, p.fz, f64::from(p.tint)]).collect();
    assert_eq!(sum_of_doubles(&numbers), want["roadside"]["sum"].as_u64().unwrap());
}

#[test]
fn the_tunnel_carries_trucks_to_its_other_mouth() {
    let want = golden("truck-valley.json");
    let map = get_map("valley").unwrap();
    let mut carried = 0;
    for at in want["tunnel"].as_array().unwrap() {
        let [x, z, vx] = [0, 1, 2].map(|k| at[k].as_f64().unwrap());
        let shift = through_tunnel(map.highway.as_ref().unwrap(), x, z, vx);
        assert_eq!(shift.is_some(), at[3].is_array(), "at {x}, {z} moving {vx}");
        if let Some(s) = shift {
            carried += 1;
            for (v, k) in [(s.x, 0), (s.y, 1), (s.z, 2)] {
                close(v, &at[3][k], READ, "shift");
            }
        }
    }
    assert!(carried > 0);
}

#[test]
fn the_land_beyond_the_map_is_the_same() {
    for at in golden("truck-valley.json")["wild"].as_array().unwrap() {
        close(wild(at[0].as_f64().unwrap(), at[1].as_f64().unwrap()), &at[2], READ, "wild land");
    }
}

/// The creek here follows a sine, and the last bit of a sine depends on the machine.
#[test]
fn the_proving_ground_is_the_same() {
    let want = golden("truck-proving.json");
    let map = get_map("proving-ground").unwrap();
    compare(&map, &want, 1e-6);
    let some = want["some"].as_array().unwrap();
    let mut worst = 0.0_f64;
    for (h, want) in map.heights.iter().step_by(97).zip(some) {
        worst = worst.max((f64::from(*h) - want.as_f64().unwrap()).abs());
    }
    assert!(worst < 1e-6, "heights differ by up to {worst} m");
    println!("proving ground: checksum {} here, {} in the original, heights within {worst:e} m", terrain_checksum(&map), want["checksum"]);
}

#[test]
fn maps_are_built_once_and_unknown_names_give_none() {
    assert!(std::sync::Arc::ptr_eq(&get_map("valley").unwrap(), &get_map("valley").unwrap()));
    assert!(get_map("nowhere").is_none());
    assert_eq!(get_map("proving-ground").unwrap().surface_at(60.0, 0.0), Surface::Mud);
}
