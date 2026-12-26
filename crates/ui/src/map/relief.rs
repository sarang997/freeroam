//! Paints the land from above, lit from the north-west, on threads of its own.
//!
//! The whole land is painted once. Close up that picture would be blurred, so the part in view is painted again as
//! finely as the screen can show it, as soon as the view rests. The small map gets its pictures in the same way.

use egui::{Color32, ColorImage, Context, TextureHandle, TextureOptions};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use world::{dryness_at, smoothstep, snow_cover, snowiness, Cover, Land, COARSE, FINE, REAL_HEIGHT};

/// Pixels along one cell of the coarse grid, in the picture of the whole land.
const FINER: usize = 3;
/// Pixels along a side of the tiles that it is cut into, so that no frame has to hand over all of it.
const TILE: usize = 1024;
/// Real altitude above which snow lies on the map.
const SNOW_LINE: f64 = 4000.0;
/// Metres of the game between contour lines, which are 500 real metres.
const CONTOUR: f64 = 100.0;
/// Metres over which a slope is measured, at the least.
const SPAN: f64 = 14.0;

type Tone = [f64; 3];
/// Colours of open ground by real altitude, from the plains to the ice.
const GROUND: [(f64, Tone); 8] = [
    (200.0, [73.0, 82.0, 62.0]),
    (500.0, [70.0, 84.0, 62.0]),
    (1000.0, [67.0, 86.0, 62.0]),
    (2000.0, [73.0, 90.0, 66.0]),
    (2900.0, [98.0, 101.0, 76.0]),
    (3600.0, [121.0, 113.0, 90.0]),
    (4600.0, [146.0, 137.0, 119.0]),
    (6000.0, [176.0, 172.0, 162.0]),
];
const WOODS: Tone = [38.0, 66.0, 52.0];
const DESERT: Tone = [138.0, 116.0, 86.0];
const TOWN: Tone = [134.0, 116.0, 104.0];
const SNOW: Tone = [226.0, 232.0, 236.0];
const WATER: Tone = [66.0, 126.0, 148.0];
const SHADE: Tone = [12.0, 20.0, 34.0];
const SUN: Tone = [238.0, 228.0, 198.0];

fn toward(tone: &mut Tone, to: Tone, share: f64) {
    for c in 0..3 {
        tone[c] += (to[c] - tone[c]) * share;
    }
}

/// Everything that a stroke of paint depends on.
pub struct Brush {
    land: Arc<Land>,
    /// Heights of the coarse grid, averaged over a wide square. Ground below them lies in a valley.
    broad: Vec<f32>,
}

impl Brush {
    pub fn new(land: Arc<Land>) -> Self {
        let (w, h) = (land.data.width, land.data.height);
        let mut broad = land.data.heights.clone();
        // Twice along each direction is close to a soft round average.
        for _ in 0..2 {
            broad = average(&broad, w, h, 9);
        }
        Self { land, broad }
    }

    /// Something of the coarse grid, blended between its samples.
    fn blend(&self, x: f64, z: f64, at: impl Fn(usize) -> f64) -> f64 {
        let d = &self.land.data;
        let u = ((x - d.x0) / COARSE).clamp(0.0, d.width as f64 - 1.001);
        let v = ((z - d.z0) / COARSE).clamp(0.0, d.height as f64 - 1.001);
        let (i, j) = (u as usize, v as usize);
        let (f, g) = (u - i as f64, v - j as f64);
        let k = j * d.width + i;
        (at(k) * (1.0 - f) + at(k + 1) * f) * (1.0 - g) + (at(k + d.width) * (1.0 - f) + at(k + d.width + 1) * f) * g
    }

    fn colour(&self, x: f64, z: f64, step: f64, y: f64, sx: f64, sz: f64, line: bool) -> Color32 {
        let d = &self.land.data;
        let real = y * REAL_HEIGHT;
        let g = GROUND.iter().position(|(a, _)| *a >= real).unwrap_or(GROUND.len() - 1).max(1);
        let ((low, from), (high, to)) = (GROUND[g - 1], GROUND[g]);
        let mut tone = from;
        toward(&mut tone, to, ((real - low) / (high - low)).clamp(0.0, 1.0));
        let dry = dryness_at(x, z);
        toward(&mut tone, DESERT, dry * 0.6 * smoothstep(2200.0, 3000.0, real));
        let share = |test: fn(u8) -> bool| self.blend(x, z, |k| f64::from(u8::from(test(d.land[k]))));
        toward(&mut tone, WOODS, share(|c| c == Cover::Trees as u8 || c == Cover::Orchard as u8) * 0.78 * (1.0 - dry * 0.6));
        toward(&mut tone, TOWN, share(|c| c == Cover::Built as u8) * 0.7);
        let slope = (sx * sx + sz * sz).sqrt();
        let north = if slope > 0.01 { sz / slope * (slope * 1.6).min(1.0) } else { 0.0 };
        let snow = snow_cover(snowiness(y, slope, north, x, z), SNOW_LINE);
        toward(&mut tone, SNOW, snow * 0.9);
        // Light from the north-west, and a little from the west, so that ridges that run toward the light show as well.
        let steep = 1.0 / (1.0 + 2.6 * slope * slope).sqrt();
        let lit = (0.62 + 1.6 * (0.42 * sx + 0.42 * sz)) * steep;
        let side = (0.62 + 1.6 * 0.6 * sx) * steep;
        let light = lit * 0.75 + side * 0.25 - 0.62;
        if light < 0.0 {
            toward(&mut tone, SHADE, (-light * 1.5).min(0.8) * (1.0 - snow * 0.3));
        } else {
            toward(&mut tone, SUN, (light * 0.95).min(0.55));
        }
        // Air lies in the valleys.
        let deep = (self.blend(x, z, |k| self.broad[k] as f64) - y) * REAL_HEIGHT;
        toward(&mut tone, SHADE, (deep / 1500.0).clamp(0.0, 0.34));
        toward(&mut tone, SUN, (-deep / 5200.0).clamp(0.0, 0.16));
        if line {
            toward(&mut tone, SHADE, 0.2);
        }
        // Lakes are stored on the fine grid.
        if step < 200.0 && self.land.lake_at((x / FINE).round() * FINE, (z / FINE).round() * FINE) > -1e6 {
            tone = WATER;
        }
        Color32::from_rgb(tone[0] as u8, tone[1] as u8, tone[2] as u8)
    }

    /// Paints `w` by `h` pixels that are `step` metres apart, from the middle of the first one at `x0`, `z0`.
    pub fn paint(&self, x0: f64, z0: f64, step: f64, w: usize, h: usize) -> ColorImage {
        let mut pixels = vec![Color32::BLACK; w * h];
        let threads = std::thread::available_parallelism().map_or(2, |n| n.get() / 2).clamp(1, 4).min(h.div_ceil(64));
        let rows = h.div_ceil(threads);
        std::thread::scope(|s| {
            for (n, part) in pixels.chunks_mut(rows * w).enumerate() {
                s.spawn(move || self.rows(part, x0, z0 + (n * rows) as f64 * step, step, w));
            }
        });
        ColorImage { size: [w, h], pixels }
    }

    fn rows(&self, out: &mut [Color32], x0: f64, z0: f64, step: f64, w: usize) {
        let h = out.len() / w;
        // Heights with a border, wide enough to measure slopes over a fair distance.
        let edge = (SPAN / step).ceil().max(1.0) as usize;
        let (gw, gh) = (w + edge * 2, h + edge * 2);
        let b = self.land.bounds;
        let mut ground = vec![0f64; gw * gh];
        for (k, y) in ground.iter_mut().enumerate() {
            let x = x0 + ((k % gw) as f64 - edge as f64) * step;
            let z = z0 + ((k / gw) as f64 - edge as f64) * step;
            *y = self.land.smooth_at(x.clamp(b.x0, b.x1), z.clamp(b.z0, b.z1));
        }
        let far = 2.0 * edge as f64 * step;
        for (k, pixel) in out.iter_mut().enumerate() {
            let (i, j) = (k % w, k / w);
            let c = (j + edge) * gw + i + edge;
            let y = ground[c];
            let sx = (ground[c + edge] - ground[c - edge]) / far;
            let sz = (ground[c + edge * gw] - ground[c - edge * gw]) / far;
            let band = (y / CONTOUR).floor();
            let line = band != (ground[c + 1] / CONTOUR).floor() || band != (ground[c + gw] / CONTOUR).floor();
            *pixel = self.colour(x0 + i as f64 * step, z0 + j as f64 * step, step, y, sx, sz, line);
        }
    }
}

/// The average over a square of `2 * r + 1` samples a side.
fn average(from: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let run = |n: usize, get: &dyn Fn(usize) -> f32, put: &mut dyn FnMut(usize, f32)| {
        let at = |i: isize| get(i.clamp(0, n as isize - 1) as usize) as f64;
        let mut sum: f64 = (-(r as isize)..=r as isize).map(at).sum();
        for i in 0..n {
            put(i, (sum / (2 * r + 1) as f64) as f32);
            sum += at((i + r + 1) as isize) - at(i as isize - r as isize);
        }
    };
    let mut wide = vec![0f32; w * h];
    for j in 0..h {
        run(w, &|i| from[j * w + i], &mut |i, v| wide[j * w + i] = v);
    }
    let mut out = vec![0f32; w * h];
    for i in 0..w {
        run(h, &|j| wide[j * w + i], &mut |j, v| out[j * w + i] = v);
    }
    out
}

/// A picture of part of the land, on the graphics card.
#[derive(Clone)]
pub struct Patch {
    pub texture: TextureHandle,
    /// The land that it shows, from the outer edges of its pixels.
    pub x0: f64,
    pub z0: f64,
    pub x1: f64,
    pub z1: f64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Purpose {
    /// Tile of the whole land, and the same land small enough to be looked at from afar.
    Tile,
    Small,
    /// Close look at a part of the route map.
    Close,
    Inset,
}

struct Job {
    purpose: Purpose,
    x0: f64,
    z0: f64,
    step: f64,
    w: usize,
    h: usize,
}

struct Painted {
    job: Job,
    image: ColorImage,
}

/// All pictures of the land that there are so far.
#[derive(Default)]
pub struct Relief {
    pub tiles: Vec<Patch>,
    pub small: Option<Patch>,
    pub close: Option<Patch>,
    pub inset: Option<Patch>,
    /// Metres to a pixel of the whole picture.
    pub step: f64,
    desk: Option<(Sender<Job>, Receiver<Painted>)>,
    /// What is being painted, so that nothing is asked for twice.
    waiting: [bool; 2],
}

impl Relief {
    /// Has the whole land painted. Roads and names can be read without it.
    pub fn start(&mut self, land: Arc<Land>, ctx: &Context) {
        let step = COARSE / FINER as f64;
        *self = Self { step, ..Self::default() };
        let (jobs, inbox) = channel::<Job>();
        let (outbox, done) = channel::<Painted>();
        let ctx = ctx.clone();
        let (x0, z0) = (land.bounds.x0, land.bounds.z0);
        let (w, h) = ((land.data.width - 1) * FINER + 1, (land.data.height - 1) * FINER + 1);
        std::thread::Builder::new()
            .name("relief".into())
            .spawn(move || {
                let brush = Brush::new(land);
                while let Ok(job) = inbox.recv() {
                    let image = brush.paint(job.x0, job.z0, job.step, job.w, job.h);
                    if outbox.send(Painted { job, image }).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
            })
            .map(|_| ())
            .unwrap_or_else(|e| eprintln!("The map has no relief, because its thread did not start: {e}"));
        let order = |purpose, x0, z0, step, w, h| {
            let _ = jobs.send(Job { purpose, x0, z0, step, w, h });
        };
        order(Purpose::Small, x0, z0, COARSE, w.div_ceil(FINER), h.div_ceil(FINER));
        // Tiles share their outermost pixels, so that no seam shows between them.
        for top in (0..h - 1).step_by(TILE - 1) {
            for left in (0..w - 1).step_by(TILE - 1) {
                order(Purpose::Tile, x0 + left as f64 * step, z0 + top as f64 * step, step, TILE.min(w - left), TILE.min(h - top));
            }
        }
        self.desk = Some((jobs, done));
    }

    /// Asks for a picture of `w` by `h` pixels around a place, unless one of its kind is being painted.
    pub fn ask(&mut self, purpose: Purpose, x: f64, z: f64, step: f64, w: usize, h: usize) {
        let slot = usize::from(purpose == Purpose::Inset);
        let Some((jobs, _)) = &self.desk else { return };
        if self.waiting[slot] {
            return;
        }
        let (x0, z0) = (x - (w - 1) as f64 / 2.0 * step, z - (h - 1) as f64 / 2.0 * step);
        self.waiting[slot] = jobs.send(Job { purpose, x0, z0, step, w, h }).is_ok();
    }

    /// Hands at most one finished picture to the graphics card. Returns true when there was one.
    pub fn collect(&mut self, ctx: &Context) -> bool {
        let Some(Painted { job, image }) = self.desk.as_ref().and_then(|(_, done)| done.try_recv().ok()) else { return false };
        let half = job.step / 2.0;
        let patch = Patch {
            texture: ctx.load_texture(format!("relief {:?}", job.purpose), image, TextureOptions::LINEAR),
            x0: job.x0 - half,
            z0: job.z0 - half,
            x1: job.x0 + (job.w as f64 - 0.5) * job.step,
            z1: job.z0 + (job.h as f64 - 0.5) * job.step,
        };
        match job.purpose {
            Purpose::Tile => self.tiles.push(patch),
            Purpose::Small => self.small = Some(patch),
            Purpose::Close => {
                self.close = Some(patch);
                self.waiting[0] = false;
            }
            Purpose::Inset => {
                self.inset = Some(patch);
                self.waiting[1] = false;
            }
        }
        true
    }
}
