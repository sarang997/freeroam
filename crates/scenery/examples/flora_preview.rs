//! Draws every plant, vehicle and creature to `out/preview/`, to be looked at.
use rayon::prelude::*;
use scenery::flora::raster::{Film, Seen, View};
use scenery::flora::space::{add, dot, unit};
use scenery::flora::*;
use std::path::PathBuf;
use std::time::Instant;

fn folder() -> PathBuf {
    let root = std::env::var("PREVIEW").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../out/preview")));
    std::fs::create_dir_all(&root).expect("a folder for the pictures");
    root
}

fn step(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// Three bytes a pixel.
fn save(name: &str, width: usize, height: usize, rgb: &[u8]) {
    let file = std::fs::File::create(folder().join(name)).expect("a file for the picture");
    let mut e = png::Encoder::new(std::io::BufWriter::new(file), width as u32, height as u32);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().and_then(|mut w| w.write_image_data(rgb)).expect("a written picture");
}

/// Layers side by side over a checked ground.
fn sheet(name: &str, s: &Sheet, level: usize, layers: &[usize], across: usize, alpha: bool) {
    let (side, tall) = ((s.width as usize >> level).max(1), (s.height as usize >> level).max(1));
    let down = layers.len().div_ceil(across);
    let mut rgb = vec![0; across * side * down * tall * 3];
    for (n, layer) in layers.iter().enumerate() {
        for y in 0..tall {
            for x in 0..side {
                let t = &s.levels[level][((layer * tall + y) * side + x) * 4..][..4];
                let back = if (x * 8 / side + y * 8 / side) % 2 == 0 { 150. } else { 175. };
                let a = if alpha { ((f32::from(t[3]) / 255. - 0.5) * 2. + 0.5).clamp(0., 1.) } else { 1. };
                let o = ((n / across * tall + y) * across * side + n % across * side + x) * 3;
                for k in 0..3 {
                    rgb[o + k] = (f32::from(t[k]) * a + back * (1. - a)) as u8;
                }
            }
        }
    }
    save(name, across * side, down * tall, &rgb);
}

/// A picture that is lit by a low sun from the left and a blue sky, and averaged down.
struct Stage {
    film: Film,
    fine: usize,
}

const SUN: [f32; 3] = [-0.52, 0.58, 0.63];

impl Stage {
    fn new(width: usize, height: usize) -> Self {
        let fine = 3;
        Self { film: Film::new(width * fine, height * fine), fine }
    }
    /// Seen from `turn` and `rise`, with `metres` from top to bottom around a middle.
    fn view(&self, turn: f32, rise: f32, middle: [f32; 3], metres: f32) -> View {
        let scale = self.film.height as f32 / metres;
        View::from(turn, rise, middle, [scale, scale])
    }
    fn light(&self, s: &Seen, view: &View) -> [f32; 3] {
        // The sun stays over the left shoulder of whoever looks.
        let sun = unit(add(add(view.right.map(|v| v * SUN[0]), [0., 1., 0.], SUN[1]), view.back, SUN[2]));
        let toward = dot(s.normal, sun);
        let shade = step(0.15, 0.75, s.open);
        let direct = toward.max(0.) * shade * 2.7;
        let through = (-toward * 0.6 + 0.4).max(0.) * s.through * shade * 1.5;
        let sky = (0.5 + 0.5 * s.normal[1]) * s.open;
        let bounce = (0.5 - 0.5 * s.normal[1]) * s.open;
        let half = unit(add(sun, view.back, 1.));
        let power = 2. / s.rough.max(0.08).powi(4);
        let gloss = dot(s.normal, half).max(0.).powf(power) * (power + 2.) / 8. * 0.02 * direct;
        std::array::from_fn(|k| {
            let warm = [1., 0.93, 0.82][k];
            let base = s.colour[k];
            base * (direct * warm + through * warm * [1., 1.1, 0.5][k] + sky * [0.42, 0.55, 0.78][k] + bounce * [0.2, 0.19, 0.16][k]) + gloss * warm * (1. - s.metal) + base * s.glow
        })
    }
    /// Three bytes a pixel, over a pale sky.
    fn print(&self, view: &View) -> Vec<u8> {
        let (w, h) = (self.film.width / self.fine, self.film.height / self.fine);
        let mut out = vec![0; w * h * 3];
        for y in 0..h {
            for x in 0..w {
                let mut sum = [0f32; 3];
                for k in 0..self.fine * self.fine {
                    let o = (y * self.fine + k / self.fine) * self.film.width + x * self.fine + k % self.fine;
                    let sky = 0.42 - 0.12 * y as f32 / h as f32;
                    let c = if self.film.depth[o] > f32::NEG_INFINITY { self.light(&self.film.seen[o], view) } else { [sky * 0.9, sky, sky * 1.12] };
                    for i in 0..3 {
                        sum[i] += c[i] / (self.fine * self.fine) as f32;
                    }
                }
                for i in 0..3 {
                    // A film curve, as the game will have one.
                    let v = sum[i];
                    let v = (v * (2.51 * v + 0.03) / (v * (2.43 * v + 0.59) + 0.14)).clamp(0., 1.);
                    out[(y * w + x) * 3 + i] = (v.powf(1. / 2.2) * 255.) as u8;
                }
            }
        }
        out
    }
}

/// Puts pictures of one size side by side.
fn wall(name: &str, tiles: &[Vec<u8>], w: usize, h: usize, across: usize) {
    let down = tiles.len().div_ceil(across);
    let mut rgb = vec![90; across * w * down * h * 3];
    for (n, tile) in tiles.iter().enumerate() {
        for y in 0..h {
            let o = ((n / across * h + y) * across * w + n % across * w) * 3;
            rgb[o..o + w * 3].copy_from_slice(&tile[y * w * 3..(y + 1) * w * 3]);
        }
    }
    save(name, across * w, down * h, &rgb);
}

/// Every form of one kind: in full from two sides and from above, and in brief.
fn plant(model: Model, plants: &[Plant], sheets: &Sheets) {
    let aspect = model.aspect();
    let (w, h) = (((aspect * 2.7).max(0.55) * 460.) as usize, 460);
    let tiles: Vec<Vec<u8>> = (0..model.forms())
        .flat_map(|f| {
            let p = &plants[model.first() + f];
            [(&p.near, 0.3, 0.05), (&p.near, 1.9, 0.6), (&p.middle, 0.3, 0.05)]
        })
        .collect::<Vec<_>>()
        .par_iter()
        .map(|(mesh, turn, rise)| {
            let mut stage = Stage::new(w, h);
            let view = stage.view(*turn, *rise, [0., 0.5, 0.], 1.12);
            draw_plant(&mut stage.film, &view, mesh, aspect, sheets);
            stage.print(&view)
        })
        .collect();
    let count: Vec<_> = (0..model.forms()).map(|f| &plants[model.first() + f]).map(|p| (p.near.indices.len() / 3, p.middle.indices.len() / 3)).collect();
    println!("{model:?}: {count:?}");
    wall(&format!("plant_{model:?}.png").to_lowercase(), &tiles, w, h, if w > 500 { 3 } else { 6 });
}

fn main() {
    let wanted: Vec<String> = std::env::args().skip(1).collect();
    let want = |name: &str| wanted.is_empty() || wanted.iter().any(|w| w == name);
    let start = Instant::now();
    let sheets = paint_sheets();
    println!("sheets: {:.0} ms", start.elapsed().as_secs_f64() * 1e3);
    if want("sheets") {
        let all: Vec<usize> = (0..LAYERS).collect();
        for (i, part) in all.chunks(6).enumerate() {
            sheet(&format!("sheet{i}.png"), &sheets.colour, 0, part, 3, true);
        }
        sheet("shapes.png", &sheets.shape, 0, &all, 7, false);
        for level in [2, 4] {
            sheet(&format!("small{level}.png"), &sheets.colour, level, &all, 7, true);
        }
    }
    let start = Instant::now();
    let plants = build_plants();
    println!("shapes: {:.0} ms", start.elapsed().as_secs_f64() * 1e3);
    for model in Model::ALL {
        if want(&format!("{model:?}").to_lowercase()) || want("plants") {
            plant(model, &plants, &sheets);
        }
    }
    if want("far") {
        let start = Instant::now();
        let (cards, far) = draw_far(&plants, &sheets);
        println!("far: {:.0} ms, {} pages", start.elapsed().as_secs_f64() * 1e3, far.colour.layers);
        let pages: Vec<usize> = [0, 3, 6, 9].iter().chain(&[11, 17]).map(|&s| cards[s].page as usize).collect();
        sheet("far.png", &far.colour, 0, &pages, 3, true);
        sheet("far_shape.png", &far.shape, 0, &pages[..3], 3, false);
        sheet("far_small.png", &far.colour, 3, &(0..far.colour.layers as usize).collect::<Vec<_>>(), 10, true);
        let start = Instant::now();
        let all = FloraPictures::make(&plants);
        let bytes: usize = [&all.leaves, &all.far].iter().flat_map(|s| [&s.colour, &s.lean, &s.light]).flat_map(|b| b.levels.iter().map(Vec::len)).sum();
        println!("all pictures: {:.0} ms, {} KB", start.elapsed().as_secs_f64() * 1e3, bytes >> 10);
    }
}
