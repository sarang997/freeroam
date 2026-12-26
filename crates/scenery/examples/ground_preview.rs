//! Saves pictures of the ground into `out/preview/`, to look at while working on it.
//!
//!     cargo run --release -p scenery --example ground_preview -- detail [name]
//!     cargo run --release -p scenery --example ground_preview -- tiles [place]
//!     cargo run --release -p scenery --example ground_preview -- time
use rayon::prelude::*;
use scenery::ground::detail::{bake_layer, to_linear, to_srgb, Detail, DetailLayer};
use scenery::ground::tile_maker::{size_of, TileImage, TileMaker, CORNERS, LEVELS, NOWHERE, TEXELS};
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

pub fn save(name: &str, width: usize, height: usize, rgb: &[u8]) {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/preview");
    std::fs::create_dir_all(&folder).unwrap();
    let file = std::fs::File::create(folder.join(name)).unwrap();
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width as u32, height as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.write_header().unwrap().write_image_data(rgb).unwrap();
}

/// A material in evening sun, repeated so that seams and patterns show. `size` texels are drawn from `from` on.
fn lit(layer: &DetailLayer, n: usize, size: usize, every: usize) -> Vec<u8> {
    // Snow would be white all over at the exposure that suits a road.
    let exposure = if layer.mean[1] > 0.6 { 0.4 } else { 0.85 };
    let sun = [0.62f32, 0.55, -0.56];
    let mut out = Vec::with_capacity(size * size * 3);
    for y in 0..size {
        for x in 0..size {
            let mut sum = [0f32; 3];
            for j in 0..every {
                for i in 0..every {
                    let k = ((y * every + j) % n * n + (x * every + i) % n) * 4;
                    let (a, b) = (layer.feel[k] as f32 / 127.5 - 1., layer.feel[k + 1] as f32 / 127.5 - 1.);
                    let up = (1. - a * a - b * b).max(0.).sqrt();
                    let open = layer.feel[k + 3] as f32 / 255.;
                    let light = (a * sun[0] + up * sun[1] + b * sun[2]).max(0.) * 2.4 * (0.35 + 0.65 * open) + 0.62 * open * (0.6 + 0.4 * up);
                    for c in 0..3 {
                        sum[c] += to_linear(layer.look[k + c]) * light;
                    }
                }
            }
            out.extend(sum.map(|v| to_srgb(v * exposure / (every * every) as f32)));
        }
    }
    out
}

fn details(only: Option<&str>) {
    let n = 1024;
    let began = Instant::now();
    let took: Vec<_> = Detail::ALL
        .into_par_iter()
        .filter(|d| only.is_none_or(|o| format!("{d:?}").to_lowercase().contains(&o.to_lowercase())))
        .map(|d| {
            let began = Instant::now();
            let layer = bake_layer(d, n);
            let took = began.elapsed().as_millis();
            // Close up on the left, and three repeats across on the right.
            let (near, far) = (lit(&layer, n, 768, 1), lit(&layer, n, 768, 4));
            let mut both = Vec::with_capacity(768 * 768 * 6);
            for y in 0..768 {
                both.extend_from_slice(&near[y * 768 * 3..][..768 * 3]);
                both.extend_from_slice(&far[y * 768 * 3..][..768 * 3]);
            }
            save(&format!("detail-{:02}-{d:?}.png", d as u8), 1536, 768, &both);
            (d, took, layer.mean.map(|v| (v * 1000.).round() / 1000.), layer.rough, layer.relief)
        })
        .collect();
    for (d, ms, mean, rough, relief) in took {
        println!("{d:?}: {ms} ms, colour {mean:?}, roughness {rough:.2}, relief {:.1} mm", relief * 1000.);
    }
    println!("all in {} ms", began.elapsed().as_millis());
}

fn maker() -> TileMaker {
    let file = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/himachal.world")).unwrap();
    TileMaker::new(Arc::new(world::Land::load(&file).unwrap()))
}

/// Places that between them show plains, towns, forest, rivers, high passes and desert.
const SPOTS: [&str; 7] = ["Karnal", "Shimla", "Aut", "Manali", "Marhi", "Kunzum La", "Kaza"];

fn spot(land: &world::Land, name: &str) -> (f64, f64) {
    land.data.places.iter().find(|p| p.name.contains(name)).map(|p| (p.x, p.z)).unwrap_or_else(|| panic!("no place called {name}"))
}

/// The four pictures of a sheet: lit colour, shares of ground, what the loose ground is like, and roads.
fn drawn(t: &TileImage) -> Vec<u8> {
    let n = TEXELS;
    let mut rows = vec![0u8; n * 2 * n * 2 * 3];
    let mut put = |x: usize, y: usize, c: [u8; 3]| rows[(y * n * 2 + x) * 3..][..3].copy_from_slice(&c);
    let sun = [0.55f32, 0.6, -0.58];
    for j in 0..n {
        for i in 0..n {
            let k = j * n + i;
            let s = t.slope[k];
            let part = |shift: u32| (s >> shift & 1023) as f32 / 1023.;
            let (x, z, open) = (part(0) * 2. - 1., part(10) * 2. - 1., part(20));
            let y = (1. - x * x - z * z).max(0.).sqrt();
            let light = (x * sun[0] + y * sun[1] + z * sun[2]).max(0.) * 1.5 + 0.45 * open;
            let c = t.colour[k];
            // Snow lies above about 3,000 m in this preview.
            let snow = ((c[3] as f32 / 255. * 4000. + 1500. - 3000.) / 200.).clamp(0., 1.);
            let wet = ((t.water[k] as f32 - 100.) / 80.).clamp(0., 1.);
            let base = [0.16, 0.24, 0.25];
            put(i, j, std::array::from_fn(|q| {
                let v = to_linear(c[q]);
                let v = v + (0.8 - v) * snow;
                let v = if wet > 0. { v + (base[q] - v) * (0.35 + 0.65 * wet) } else { v };
                to_srgb(v * light)
            }));
            let k = j / 2 * CORNERS + i / 2;
            let [rock, stones, soil, litter] = t.ground[k].map(|v| v as f32);
            // Rock blue, stones grey, soil brown, needles red, grass green.
            let grass = (255. - rock - stones - soil - litter).max(0.);
            put(n + i, j, [(stones * 0.6 + soil * 0.6 + litter * 0.8 + grass * 0.2) as u8, (stones * 0.6 + soil * 0.4 + grass * 0.7 + litter * 0.1) as u8, (rock + stones * 0.6 + soil * 0.1 + grass * 0.1) as u8]);
            let kinds = t.kinds[k];
            put(i, n + j, [kinds[0], kinds[1] / 2 + kinds[2] / 2, kinds[3]]);
            if let Some(road) = &t.road {
                let [aside, along, gap, code] = road[j * n + i].map(|v| v.to_f32());
                if gap < NOWHERE {
                    put(n + i, n + j, [(aside * 12. + 128.) as u8, (along * 7. + 128.) as u8, ((1. - gap / 8.).clamp(0., 1.) * 160.) as u8 + (code as u32 % 8) as u8 * 12]);
                }
            }
        }
    }
    rows
}

fn tiles(only: Option<&str>) {
    let maker = maker();
    let spots: Vec<&str> = only.map_or(SPOTS.to_vec(), |o| vec![o]);
    spots.par_iter().for_each(|name| {
        let (x, z) = spot(&maker.land, name);
        for level in [0, 2, 4, 6] {
            let size = size_of(level + 1);
            let t = maker.make(level, (x / size).floor() as i32, (z / size).floor() as i32);
            save(&format!("tile-{}-{level}.png", name.to_lowercase().replace(' ', "-")), TEXELS * 2, TEXELS * 2, &drawn(&t));
        }
    });
}

/// How long one core takes for a sheet.
fn time() {
    let began = Instant::now();
    let maker = maker();
    println!("world ready in {} ms", began.elapsed().as_millis());
    for level in 0..LEVELS {
        let mut took: Vec<f64> = SPOTS
            .iter()
            .flat_map(|name| {
                let (x, z) = spot(&maker.land, name);
                let size = size_of(level + 1);
                let (tx, tz) = ((x / size).floor() as i32, (z / size).floor() as i32);
                let maker = &maker;
                [(0, 0), (1, 0), (0, 1), (-1, -1)].map(move |(i, j)| {
                    let began = Instant::now();
                    std::hint::black_box(maker.make(level, tx + i, tz + j));
                    began.elapsed().as_secs_f64() * 1000.
                })
            })
            .collect();
        took.sort_by(f64::total_cmp);
        println!("level {level}: {:.1} ms typical, {:.1} least, {:.1} most", took[took.len() / 2], took[0], took[took.len() - 1]);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let second = args.get(1).map(String::as_str);
    match args.first().map(String::as_str) {
        Some("detail") => details(second),
        Some("tiles") => tiles(second),
        Some("time") => time(),
        _ => eprintln!("what to draw: detail [name], tiles [place] or time"),
    }
}
