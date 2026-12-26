use world::{tunnels_of, OpenTunnel, Survey};

use crate::{golden, land, list, num, off, sum, sum_f32};

#[test]
fn surveys_match_at_every_grain() {
    let land = land();
    let file = golden("land-survey.json");
    let open: Vec<OpenTunnel> = tunnels_of(&land.roads);
    let mut s = Survey::default();
    let (mut worst, mut differ) = (0.0_f64, Vec::new());
    for case in list(&file["cases"]) {
        let get = |key: &str| num(&case[key]);
        let tunnels: &[OpenTunnel] = if case["open"] == true { &open } else { &[] };
        land.survey_into(&mut s, get("x"), get("z"), get("step"), get("side") as usize, get("grain"), tunnels);
        let name = format!("{} at {} m", case["name"], get("grain"));
        let (step, first) = (num(&case["height"]["step"]) as usize, num(&case["height"]["first"]) as usize);
        for (n, v) in list(&case["height"]["values"]).iter().enumerate() {
            worst = worst.max(off(f64::from(s.height[first + n * step]), num(v)));
        }
        let sums = [
            ("height", sum_f32(&s.height)),
            ("slope", sum_f32(&s.slope)),
            ("gap", sum_f32(&s.gap)),
            ("aside", sum_f32(&s.aside)),
            ("along", sum_f32(&s.along)),
            ("road", sum(s.road.iter().map(|&v| i32::from(v) as u32))),
            ("shore", sum_f32(&s.shore)),
            ("bank", sum_f32(&s.bank)),
            ("terraced", sum_f32(&s.terraced)),
            ("water", sum_f32(&s.water)),
        ];
        for (field, sum) in sums {
            if case["sums"][field].as_u64() != Some(sum) {
                differ.push(format!("{name}: {field}"));
            }
        }
    }
    assert!(worst < 0.001, "heights are up to {worst} m off");
    assert!(differ.is_empty(), "worst height {worst}, {} lists differ in their last bits: {differ:#?}", differ.len());
}

#[test]
fn look_ups_match() {
    let land = land();
    let file = golden("land-survey.json");
    for look in list(&file["looks"]) {
        let v: Vec<f64> = list(look).iter().map(num).collect();
        let (x, z) = (v[0], v[1]);
        let near = |what: &str, a: f64, b: f64| assert!(off(a, b) < 1e-9, "{what} at {x}, {z}: {a}, not {b}");
        let y = land.smooth_at(x, z);
        near("smooth_at", y, v[2]);
        assert_eq!(f64::from(land.cover_at(x, z) as u8), v[3], "cover_at {x}, {z}");
        assert_eq!(f64::from(land.ragged_cover(x, z) as u8), v[4], "ragged_cover {x}, {z}");
        near("settled", land.settled(x, z), v[5]);
        assert_eq!(f64::from(land.use_at(x, z, y, v[7]) as u8), v[6], "use_at {x}, {z}");
        near("road_gap", land.road_gap(x, z, 40.0), v[8]);
        near("river_gap", land.river_gap(x, z, 14.0), v[9]);
        near("lake_at", land.lake_at(x, z), v[10]);
        if v[11] > -1e9 {
            near("height_at", land.height_at(x, z, &[]), v[11]);
        }
    }
}
