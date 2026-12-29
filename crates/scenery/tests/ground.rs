//! The ground compared with the original, and with itself where its pieces meet.
use rayon::prelude::*;
use scenery::ground::painter::{paint, Brush};
use scenery::ground::tile_maker::{size_of, TileImage, TileMaker, ALONG, COARSE_SIDES, CORNERS, FINE_SIDES, GRID, LEVELS, NOWHERE, NO_LINES, ROAD_LEVELS, TEXELS};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

fn here(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(path)
}

fn maker() -> &'static TileMaker {
    static MAKER: OnceLock<TileMaker> = OnceLock::new();
    // Every test calls this before it hands out work. Were all workers to wait here, none would be left to make it.
    MAKER.get_or_init(|| TileMaker::new(Arc::new(world::Land::load(&std::fs::read(here("../../assets/himachal.world")).unwrap()).unwrap())))
}

fn golden(name: &str) -> Value {
    serde_json::from_slice(&std::fs::read(here("tests/golden").join(name)).unwrap()).unwrap()
}

/// FNV-1a over whole numbers, as `sum` in land-common.mjs.
fn sum(values: impl IntoIterator<Item = u32>) -> u32 {
    values.into_iter().fold(0x811c_9dc5, |h, v| (h ^ v).wrapping_mul(0x0100_0193))
}

fn bytes(texels: &[[u8; 4]]) -> impl Iterator<Item = u32> + '_ {
    texels.iter().flatten().map(|v| u32::from(*v))
}

fn numbers(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(|v| v.as_f64().unwrap_or(f64::NAN)).collect()
}

/// Groups of `N` numbers.
fn groups<const N: usize>(v: &Value) -> Vec<[f64; N]> {
    numbers(v).chunks_exact(N).map(|c| c.try_into().unwrap()).collect()
}

fn whole(v: &Value) -> i64 {
    v.as_i64().unwrap()
}

fn part(v: u32, shift: u32) -> f64 {
    f64::from(v >> shift & 1023) / 1023.0
}

#[test]
fn tiles_equal_the_original() {
    maker();
    let golden = golden("ground-tiles.json");
    golden["tiles"].as_array().unwrap().par_iter().for_each(|g| {
        let level = whole(&g["level"]) as usize;
        let t = maker().make(level, whole(&g["tx"]) as i32, whole(&g["tz"]) as i32);
        let name = format!("{} {level}", g["name"]);
        // These were 32 bits wide before they were written down, and reading them as 64 may miss by the last digit.
        let narrow = |v: &Value| groups::<4>(v)[0].map(|v| v as f32);
        assert_eq!((t.low, t.high), (narrow(&g["low"]), narrow(&g["high"])), "{name}");
        assert_eq!(i64::from(sum(t.heights.iter().flatten().map(|h| h.to_bits()))), whole(&g["heights"]), "heights of {name}");
        // The original also paints the road on the ground below a bridge.
        let land = &maker().land;
        let step = size_of(level + 1) / GRID as f64 / 2.0;
        let s = land.survey(whole(&g["tx"]) as f64 * size_of(level + 1), whole(&g["tz"]) as f64 * size_of(level + 1), step, TEXELS, step, &[]);
        let below = |k: usize| level < ROAD_LEVELS && s.under_bridge(land, k);
        let bridged = (0..TEXELS * TEXELS).any(below);
        // Orchards are green from afar, where the original has them white with blossom.
        let orchard = |k: usize| {
            let at = s.place(k);
            land.use_at(at.x, at.z, s.height[k].into(), s.slope[k].into()) == world::Cover::Orchard
        };
        let planted = (0..TEXELS * TEXELS).any(orchard);
        // Level 3 has its roads drawn in detail now, which changes the colour below them.
        if level != 3 {
            for (k, c) in groups(&g["someColour"]).into_iter().enumerate().filter(|(k, _)| !below(k * 331) && !orchard(k * 331)) {
                assert_eq!(t.colour[k * 331].map(f64::from), c, "colour of {name} at {k}");
            }
            assert!(bridged || planted || i64::from(sum(bytes(&t.colour[..TEXELS * TEXELS]))) == whole(&g["colour"]), "colour of {name}");
        }
        for (k, s) in groups::<4>(&g["shape"]).into_iter().enumerate() {
            let k = k * 331;
            let near = |a: f64, b: f64, what: &str| assert!((a - b).abs() <= 1.3, "{what} of {name} at {k}: {a} {b}");
            near((part(t.slope[k], 0) * 2.0 - 1.0) * 127.0 + 127.5, s[0], "slope x");
            near((part(t.slope[k], 10) * 2.0 - 1.0) * 127.0 + 127.5, s[1], "slope z");
            near(part(t.slope[k], 20) * 255.0, s[2], "sky");
            assert_eq!(f64::from(t.water[k]), s[3], "water of {name} at {k}");
        }
        for (k, c) in groups(&g["ground"]).into_iter().enumerate() {
            let k = k * 83;
            let (i, j) = (k % CORNERS, k / CORNERS);
            // The original averages what lies at an edge without its neighbours.
            // It has no soft hollows where springs wet a track either.
            let sprung = t.kinds[k][3] > 0;
            if i > 0 && j > 0 && i < GRID && j < GRID && level != 3 && !sprung && !bridged {
                assert_eq!(t.ground[k].map(f64::from), c, "ground of {name} at {k}");
            }
        }
        assert!(level >= 3 || t.road.is_some() == g["road"].is_array(), "roads of {name}");
        if let (Some(ours), Value::Array(_)) = (&t.road, &g["road"]) {
            for (k, c) in groups::<4>(&g["road"]).into_iter().enumerate().filter(|(k, _)| !below(k * 331)) {
                let [aside, along, gap, code] = ours[k * 331].map(|v| v.to_f64());
                let [a, b, c, d] = c.map(|v| half::f16::from_bits(v as u16).to_f64());
                assert_eq!((aside, gap), (a, c), "road of {name} at {k}");
                if gap < f64::from(NOWHERE) {
                    let turns = (along - b) / ALONG;
                    // The original counts from the start of the road, so its half floats are up to half a step off.
                    let step = f64::from(b.abs().max(1.0).log2().floor() as i32 - 10).exp2();
                    assert!((turns - turns.round()).abs() * ALONG < 0.04 + step / 2.0, "along of {name} at {k}: {along} {b}");
                    let code = code as u32;
                    assert_eq!(f64::from(code % NO_LINES) + if code & NO_LINES > 0 { 0.25 } else { 0.0 }, d, "kind of {name} at {k}");
                }
            }
        }
    });
    golden["looks"].as_array().unwrap().iter().for_each(|g| {
        let land = &maker().land;
        let at = |v: &Value| whole(v) as f64 * 64.0 - 1.0;
        let p = paint(land, &land.survey(at(&g["tx"]), at(&g["tz"]), 1.0, 66, 1.0, &[]), Brush { far: 0.0, lines: false, growing: true });
        let growth = p.growth.unwrap();
        for (k, v) in numbers(&g["someGrowth"]).into_iter().enumerate() {
            assert_eq!(f64::from(growth[k * 29]), v, "growth of {} at {k}", g["name"]);
        }
        let sums = [sum(bytes(&p.colour)), sum(bytes(&p.ground)), sum(growth.iter().map(|v| u32::from(*v)))];
        assert_eq!(sums.map(i64::from), ["colour", "ground", "growth"].map(|n| whole(&g[n])), "{}", g["name"]);
    });
}

/// The texels along one side of a picture.
fn side<T: Copy>(texels: &[T], n: usize, which: usize) -> Vec<T> {
    (0..n).map(|i| texels[[i * n, i * n + n - 1, i, (n - 1) * n + i][which]]).collect()
}

#[test]
fn neighbours_agree_where_they_meet() {
    let mut maker = TileMaker::new(maker().land.clone());
    maker.joined = true;
    let maker = &maker;
    let spots: Vec<_> = ["Aut", "Marhi", "Kaza"].iter().map(|n| maker.land.data.places.iter().find(|p| p.name.contains(n)).unwrap()).collect();
    (0..LEVELS).into_par_iter().for_each(|level| {
        for p in &spots {
        let size = size_of(level + 1);
        let (tx, tz) = ((p.x / size).floor() as i32, (p.z / size).floor() as i32);
        let t = maker.make(level, tx, tz);
        for (other, ours, theirs) in [(maker.make(level, tx + 1, tz), 1, 0), (maker.make(level, tx, tz + 1), 3, 2)] {
            assert_eq!(side(&t.heights, CORNERS, ours), side(&other.heights, CORNERS, theirs), "heights at level {level}");
            // Every size of every picture.
            let mut start = 0;
            for n in FINE_SIDES {
                assert_eq!(side(&t.colour[start..], n, ours), side(&other.colour[start..], n, theirs), "colour at level {level}, {n} wide");
                assert_eq!(side(&t.slope[start..], n, ours), side(&other.slope[start..], n, theirs), "slope at level {level}, {n} wide");
                assert_eq!(side(&t.water[start..], n, ours), side(&other.water[start..], n, theirs), "water at level {level}, {n} wide");
                start += n * n;
            }
            let mut start = 0;
            for n in COARSE_SIDES {
                assert_eq!(side(&t.ground[start..], n, ours), side(&other.ground[start..], n, theirs), "ground at level {level}, {n} wide");
                assert_eq!(side(&t.kinds[start..], n, ours), side(&other.kinds[start..], n, theirs), "kinds at level {level}, {n} wide");
                start += n * n;
            }
            if let (Some(a), Some(b)) = (&t.road, &other.road) {
                assert_eq!(side(a, TEXELS, ours), side(b, TEXELS, theirs), "road at level {level}");
            }
        }
        // Where the next coarser tile lies on the same corner it has the height that this one leans toward.
        if level + 1 < LEVELS {
            let above = maker.make(level + 1, tx.div_euclid(2), tz.div_euclid(2));
            let (di, dj) = (tx.rem_euclid(2) as usize * SHARED, tz.rem_euclid(2) as usize * SHARED);
            const SHARED: usize = GRID / 2;
            for j in 0..=SHARED {
                for i in 0..=SHARED {
                    assert_eq!(t.heights[j * 2 * CORNERS + i * 2][1], above.heights[(j + dj) * CORNERS + i + di][0], "level {level} at {i} {j}");
                }
            }
        }
        }
    });
}

fn sound(t: &TileImage) {
    assert!(t.heights.iter().flatten().all(|h| h.is_finite() && h.abs() < 5000.0));
    assert!(t.low.iter().zip(&t.high).all(|(l, h)| l <= h));
    if let Some(road) = &t.road {
        assert!(road.iter().flatten().all(|v| v.is_finite()));
    }
}

#[test]
fn every_kind_of_place_gives_sound_numbers() {
    maker();
    let maker = maker();
    let b = maker.land.bounds;
    (0..64u32).into_par_iter().for_each(|k| {
        let level = k as usize % LEVELS;
        let size = size_of(level + 1);
        let at = |salt: f64, from: f64, to: f64| ((from + (f64::from(k) * salt).fract() * (to - from)) / size).floor() as i32;
        let t = maker.make(level, at(0.618_034, b.x0, b.x1), at(0.754_878, b.z0, b.z1));
        sound(&t);
        assert!(t.road.is_none() || level < ROAD_LEVELS);
    });
    // Beyond the edge of the world too.
    sound(&maker.make(7, 40, -90));
}

/// The deck of a bridge carries the road, so the ground below must not show it a second time.
#[test]
fn no_road_is_painted_under_a_bridge() {
    let land = &maker().land;
    let (mut high, mut ends) = (0, 0);
    for r in &land.roads {
        for i in (1..r.count - 1).filter(|&i| r.built[i] == world::Built::Bridge) {
            let (level, size) = (0, size_of(1));
            let s = land.survey(r.x[i], r.z[i], 1.0, 1, 1.0, &[]);
            let drop = r.y[i] - f64::from(s.height[0]);
            assert_eq!(s.under_bridge(land, 0), drop > 0.9 && s.gap[0] < world::FAR as f32, "{i}");
            // A few of them as whole tiles.
            if drop > 15.0 && i % 7 == 0 {
                let (tx, tz) = ((r.x[i] / size).floor(), (r.z[i] / size).floor());
                let road = maker().make(level, tx as i32, tz as i32).road;
                let at = |v: f64, t: f64| (((v / size - t) * TEXELS as f64) as usize).min(TEXELS - 1);
                let gap = road.map_or(NOWHERE, |road| road[at(r.z[i], tz) * TEXELS + at(r.x[i], tx)][2].to_f32());
                assert_eq!(gap, NOWHERE, "{i}");
                high += 1;
            }
        }
        // Where the road reaches a bridge it is painted right up to it.
        for i in (1..r.count).filter(|&i| r.built[i] == world::Built::Bridge && r.built[i - 1] == world::Built::Open) {
            let s = land.survey(r.x[i - 1], r.z[i - 1], 1.0, 1, 1.0, &[]);
            ends += usize::from(!s.under_bridge(land, 0) && s.gap[0] < 0.0);
        }
    }
    assert!(high > 10 && ends > 90, "{high} {ends}");
}
