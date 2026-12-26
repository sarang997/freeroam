//! Draws houses, skins and signs with a small software renderer, to look at without a graphics card.
//! Run: cargo run --release -p scenery --example town_preview -- skins signs houses
use scenery::signs::{paint, size_of};
use scenery::town::skins::{paint_skins, SKINS, SKIN_SIDE};
use std::path::Path;
use world::{Sign, SignLook, SignMark, SignRow, SignTone};

fn save(name: &str, width: usize, height: usize, rgb: &[u8]) {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/preview");
    std::fs::create_dir_all(&folder).unwrap();
    let file = std::fs::File::create(folder.join(format!("town-{name}.png"))).unwrap();
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width as u32, height as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header().unwrap().write_image_data(rgb).unwrap();
}

/// Copies a picture into a larger one, `by` times smaller.
fn paste(to: &mut [u8], wide: usize, at: [usize; 2], from: &[u8], w: usize, h: usize, by: usize) {
    for y in 0..h / by {
        for x in 0..w / by {
            for c in 0..3 {
                let sum: usize = (0..by * by).map(|k| from[((y * by + k / by) * w + x * by + k % by) * 4 + c] as usize).sum();
                to[((at[1] + y) * wide + at[0] + x) * 3 + c] = (sum / (by * by)) as u8;
            }
        }
    }
}

fn skins() {
    let start = std::time::Instant::now();
    let skins = paint_skins();
    println!("{SKINS} skins in {:.0} ms", start.elapsed().as_secs_f64() * 1e3);
    let (side, cell) = (SKIN_SIDE, SKIN_SIDE / 2);
    for (name, picture) in [("skins", &skins.colour), ("surfaces", &skins.surface)] {
        for page in 0..SKINS.div_ceil(20) {
            let mut out = vec![0; cell * 5 * cell * 4 * 3];
            for k in page * 20..((page + 1) * 20).min(SKINS) {
                let from = &picture.texels[k * side * side * 4..(k + 1) * side * side * 4];
                paste(&mut out, cell * 5, [k % 5 * cell, k % 20 / 5 * cell], from, side, side, 2);
            }
            save(&format!("{name}-{page}"), cell * 5, cell * 4, &out);
        }
    }
}

fn some_signs() -> Vec<Sign> {
    let row = |text: &str, km: Option<f64>, arrow: Option<i32>| SignRow { text: text.into(), km, arrow };
    let sign = |look, tone, mark, rows: Vec<SignRow>, number, wide: f64, tall: f64| Sign {
        look, tone, mark, number, x: 0., y: 0., z: 0., fx: 0., fz: 1., wide, tall, up: 1.6, struts: vec![], solid: false,
        key: format!("{look:?}{number}{}", rows.first().map_or("", |r| &r.text)), rows, road: 0, sample: 0, way: 1,
    };
    use SignLook::*;
    vec![
        sign(Route, SignTone::Green, SignMark::None, vec![row("Manali", Some(12.), Some(0)), row("Kullu", Some(28.), Some(2)), row("Delhi", Some(540.), Some(-2))], 0, 3.4, 1.7),
        sign(Route, SignTone::Blue, SignMark::None, vec![row("Rohtang La", Some(51.), None), row("Keylong", Some(115.), None)], 0, 3.4, 1.7),
        sign(Place, SignTone::Blue, SignMark::None, vec![row("Manali", None, None)], 2050, 2.5, 1.25),
        sign(Place, SignTone::White, SignMark::None, vec![row("Jagatsukh", None, None)], 1935, 2.5, 1.25),
        sign(Summit, SignTone::Yellow, SignMark::None, vec![row("Rohtang La", None, None)], 3978, 2.8, 1.62),
        sign(Tunnel, SignTone::Blue, SignMark::None, vec![row("Atal Tunnel", Some(8.8), None)], 0, 2.6, 1.3),
        sign(Notice, SignTone::Yellow, SignMark::None, vec![row("The mountain has time.", None, None), row("Take some too", None, None)], 0, 2.4, 1.2),
        sign(Notice, SignTone::Yellow, SignMark::Horn, vec![row("Sound horn", None, None)], 0, 1.2, 0.6),
        sign(Notice, SignTone::Yellow, SignMark::None, vec![row("Use low gear", None, None), row("Steep road for 4 km", None, None)], 0, 2., 1.),
        sign(Stone, SignTone::Yellow, SignMark::None, vec![row("Manali", Some(34.), None)], 21, 0.5, 0.8),
        sign(Stone, SignTone::Green, SignMark::None, vec![row("Kaza", Some(9.), None)], 505, 0.5, 0.8),
        sign(Hairpin, SignTone::Yellow, SignMark::Left, vec![row("7 / 12", None, None)], 0, 0.9, 1.1),
        sign(Hairpin, SignTone::Yellow, SignMark::Right, vec![], 0, 0.9, 0.9),
        sign(Limit, SignTone::White, SignMark::None, vec![], 40, 0.9, 0.9),
        sign(Warning, SignTone::White, SignMark::Left, vec![], 0, 1., 0.9),
        sign(Warning, SignTone::White, SignMark::SteepUp, vec![], 12, 1., 0.9),
        sign(Warning, SignTone::White, SignMark::Rocks, vec![], 1, 1., 0.9),
        sign(Warning, SignTone::White, SignMark::Bridge, vec![], 2, 1., 0.9),
        sign(Warning, SignTone::White, SignMark::School, vec![], 3, 1., 0.9),
        sign(Warning, SignTone::White, SignMark::Cattle, vec![], 4, 1., 0.9),
    ]
}

fn signs() {
    let (wide, tall) = (1600, 1500);
    let mut out = vec![90; wide * tall * 3];
    let (mut x, mut y, mut high) = (10, 10, 0);
    for s in some_signs() {
        let start = std::time::Instant::now();
        let p = paint(&s);
        let (w, h) = size_of(&s);
        if x + w + 10 > wide {
            (x, y, high) = (10, y + high + 10, 0);
        }
        paste(&mut out, wide, [x, y], &p.texels, w, h, 1);
        println!("{:?} {w}x{h} in {:.2} ms", s.look, start.elapsed().as_secs_f64() * 1e3);
        (x, high) = (x + w + 10, high.max(h));
    }
    save("signs", wide, tall, &out);
}

fn main() {
    let wanted: Vec<String> = std::env::args().skip(1).collect();
    let all = wanted.is_empty();
    let want = |name: &str| all || wanted.iter().any(|w| w == name);
    if want("skins") {
        skins();
    }
    if want("signs") {
        signs();
    }
}
