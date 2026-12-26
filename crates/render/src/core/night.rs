//! The night sky: where moon and stars stand, a list of stars, and pictures of the Milky Way and the moon.
//! Everything that is slow is worked out once at the start.
use super::{
    data_picture,
    noise::layered,
    pipeline::{Kind, Paint},
    Core,
};
use bytemuck::{Pod, Zeroable};
use glam::{Mat3, Vec3, Vec4};
use rayon::prelude::*;
use std::f32::consts::{PI, TAU};
use wgpu::{self as w, util::DeviceExt};

/// Between the ecliptic and the equator.
const LEAN: f32 = 23.44 * PI / 180.;
/// The sun's place on the ecliptic. It stands as high as in early spring, but the Milky Way is up in the evening: early
/// September, when the rains have washed the air.
const SEASON: f32 = 162.2 * PI / 180.;

/// What can be chosen about the night. 1 is how it is meant to look.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Night {
    pub stars: f32,
    pub milky_way: f32,
    pub moon: f32,
    /// Age of the moon: 0 is new, 0.5 full, and 1 new again.
    pub phase: f32,
    /// Lamps of towns nearby that brighten the sky, 0 to 1.
    pub glow: f32,
    /// How thin the air is, from 0 on the plains to 1 on the high passes.
    pub height: f32,
}

impl Default for Night {
    fn default() -> Self {
        Self { stars: 1., milky_way: 1., moon: 1., phase: 0.34, glow: 0., height: 0.5 }
    }
}

/// Places on the sky by right ascension and declination, for one hour of the day.
fn turn_at(hour: f32) -> Mat3 {
    let sun = on_ecliptic(SEASON).0;
    let time = sun + super::daylight::hour_angle(hour);
    let (ss, cs) = time.sin_cos();
    let (sl, cl) = super::daylight::LATITUDE.sin_cos();
    // East is +X, up is +Y and north is -Z.
    Mat3::from_cols(Vec3::new(-ss, cs * cl, cs * sl), Vec3::new(cs, ss * cl, ss * sl), Vec3::new(0., sl, -cl))
}

/// Right ascension and declination.
fn on_ecliptic(along: f32) -> (f32, f32) {
    ((along.sin() * LEAN.cos()).atan2(along.cos()), (LEAN.sin() * along.sin()).asin())
}

fn toward(right: f32, up: f32) -> Vec3 {
    Vec3::new(up.cos() * right.cos(), up.cos() * right.sin(), up.sin())
}

#[derive(Clone, Copy, Debug)]
pub struct Moon {
    pub toward: Vec3,
    /// Its light on the land: 1 in the usual phase and high up, 0 when it is down or new.
    pub light: f32,
}

impl Moon {
    pub fn at(hour: f32, night: &Night) -> Self {
        let (right, up) = on_ecliptic(SEASON + night.phase * TAU);
        let toward = turn_at(hour) * toward(right, up);
        let lit = (1. - (night.phase * TAU).cos()) / 2.;
        let risen = (toward.y / 0.2).clamp(0., 1.);
        Self { toward, light: (lit / 0.77).powf(0.8) * risen * risen * (3. - 2. * risen) * night.moon }
    }
}

/// Names help to find mistakes: right ascension in hours, declination in degrees, magnitude, and colour index.
const BRIGHT: &[(f32, f32, f32, f32)] = &[
    (6.75, -16.7, -1.46, 0.0),  // Sirius
    (6.4, -52.7, -0.74, 0.15),  // Canopus
    (14.26, 19.2, -0.05, 1.23), // Arcturus
    (18.62, 38.8, 0.03, 0.0),   // Vega
    (5.28, 46.0, 0.08, 0.8),    // Capella
    (5.24, -8.2, 0.13, -0.03),  // Rigel
    (7.65, 5.2, 0.34, 0.42),    // Procyon
    (5.92, 7.4, 0.5, 1.85),     // Betelgeuse
    (19.85, 8.9, 0.76, 0.22),   // Altair
    (4.6, 16.5, 0.86, 1.54),    // Aldebaran
    (16.49, -26.4, 0.96, 1.83), // Antares
    (13.42, -11.2, 0.97, -0.23), // Spica
    (7.76, 28.0, 1.14, 1.0),    // Pollux
    (22.96, -29.6, 1.16, 0.09), // Fomalhaut
    (20.69, 45.3, 1.25, 0.09),  // Deneb
    (10.14, 12.0, 1.35, -0.11), // Regulus
    (7.58, 31.9, 1.58, 0.03),   // Castor
    (5.42, 6.3, 1.64, -0.22),   // Orion
    (5.6, -1.2, 1.69, -0.18),
    (5.68, -1.9, 1.77, -0.21),
    (5.53, -0.3, 2.23, -0.22),
    (5.8, -9.7, 2.06, -0.17),
    (5.59, -5.9, 2.77, -0.24),
    (11.06, 61.75, 1.79, 1.07), // The Plough
    (11.03, 56.4, 2.37, -0.02),
    (11.9, 53.7, 2.44, 0.0),
    (12.26, 57.0, 3.31, 0.08),
    (12.9, 56.0, 1.77, -0.02),
    (13.4, 54.9, 2.27, 0.02),
    (13.79, 49.3, 1.86, -0.19),
    (0.68, 56.5, 2.23, 1.17), // Cassiopeia
    (0.15, 59.1, 2.27, 0.34),
    (0.95, 60.7, 2.47, -0.15),
    (1.43, 60.2, 2.68, 0.13),
    (1.91, 63.7, 3.38, -0.15),
    (2.53, 89.3, 1.98, 0.6), // Polaris and the Little Bear
    (14.85, 74.2, 2.08, 1.47),
    (15.35, 71.8, 3.05, 0.05),
    (20.37, 40.3, 2.2, 0.68), // Cygnus
    (20.77, 34.0, 2.48, 1.03),
    (19.75, 45.1, 2.87, -0.03),
    (19.51, 28.0, 3.08, 1.13),
    (18.83, 33.4, 3.45, 0.0), // Lyra
    (18.98, 32.7, 3.24, -0.05),
    (19.77, 10.6, 2.72, 1.52), // Aquila
    (19.92, 6.4, 3.71, 0.86),
    (23.06, 15.2, 2.49, -0.04), // Pegasus and Andromeda
    (23.08, 28.1, 2.42, 1.67),
    (0.22, 15.2, 2.83, -0.23),
    (0.14, 29.1, 2.06, -0.11),
    (1.16, 35.6, 2.05, 1.58),
    (2.06, 42.3, 2.1, 1.37),
    (3.41, 49.9, 1.79, 0.48), // Perseus
    (3.14, 41.0, 2.12, -0.05),
    (18.4, -34.4, 1.85, -0.03), // Sagittarius
    (18.92, -26.3, 2.05, -0.22),
    (19.04, -29.9, 2.59, 0.08),
    (18.35, -29.8, 2.7, 1.38),
    (18.47, -25.4, 2.81, 1.04),
    (17.56, -37.1, 1.62, -0.22), // Scorpius
    (17.62, -43.0, 1.86, 0.4),
    (16.84, -34.3, 2.29, 1.15),
    (16.01, -22.6, 2.32, -0.12),
    (16.09, -19.8, 2.62, -0.07),
    (3.79, 24.1, 2.87, -0.09), // Pleiades
    (3.82, 24.05, 3.63, -0.08),
    (3.75, 24.1, 3.7, -0.11),
    (3.76, 24.37, 3.87, -0.07),
    (3.77, 23.95, 4.18, -0.06),
    (15.58, 26.7, 2.23, -0.02), // Alphecca
    (17.58, 12.6, 2.08, 0.15),  // Rasalhague
    (17.94, 51.5, 2.23, 1.52),  // Eltanin
    (2.12, 23.5, 2.0, 1.15),    // Hamal
    (5.63, 21.1, 3.0, -0.19),
    (5.44, 28.6, 1.65, -0.13),
];

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Star {
    toward: [f32; 3],
    /// Light, where 1 is a star of the fourth magnitude.
    light: f32,
    colour: [f32; 3],
    luck: f32,
}

/// Evenly spread numbers from 0 to 1, always the same.
struct Dice(u64);
impl Dice {
    fn roll(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 40) as f32 / 16_777_216.
    }
}

/// Eyes see little colour in stars, so the tints are weak.
fn tint(index: f32) -> [f32; 3] {
    let t = ((index + 0.3) / 2.).clamp(0., 1.);
    let (blue, white, amber) = (Vec3::new(0.74, 0.85, 1.12), Vec3::new(1., 0.98, 0.95), Vec3::new(1.14, 0.88, 0.66));
    (if t < 0.3 { blue.lerp(white, t / 0.3) } else { white.lerp(amber, (t - 0.3) / 0.7) }).to_array()
}

/// Rows of the matrix that turns right ascension and declination into places along the Milky Way.
fn galaxy() -> Mat3 {
    let d = PI / 180.;
    let north = toward(192.859 * d, 27.128 * d);
    let middle = toward(266.405 * d, -28.936 * d);
    let middle = (middle - north * north.dot(middle)).normalize();
    Mat3::from_cols(middle, north.cross(middle), north).transpose()
}

const BAND: [usize; 2] = [2048, 384];
/// Radians on either side of the middle that the picture of the band covers.
const HALF: f32 = 32. * PI / 180.;

/// Light of the Milky Way, and its tint, by longitude and latitude.
fn milky(long: f32, lat: f32) -> (f32, Vec3) {
    let d = PI / 180.;
    let p = [lat.cos() * long.cos(), lat.cos() * long.sin(), lat.sin()].map(|v| v + 2.);
    let cloud = |size: f32, seed: u32, octaves: u32| layered(p.map(|v| v * size), 64, seed, octaves) * 2.;
    let hump = |at: f32, wide: f32| {
        let off = (long - at * d + PI).rem_euclid(TAU) - PI;
        (-(off / (wide * d)).powi(2)).exp()
    };
    let bulge = hump(0., 28.);
    // The middle line wanders a little.
    let b = lat / d + cloud(1.5, 71, 2) * 4.;
    let wide = 6.5 + 3.5 * bulge + cloud(2.5, 72, 3) * 3.;
    let along = 0.44 + 0.6 * hump(0., 55.) + 0.3 * hump(76., 24.) + 0.12 * hump(-70., 25.) + 0.1 * hump(125., 30.);
    let body = (-(b / wide).powi(2)).exp() * 0.78 + (-(b / (wide * 1.8)).powi(2)).exp() * 0.22;
    let patches = (0.8 + cloud(5., 73, 6) * 0.75).max(0.15);
    // Dust in front of it splits the band from the Swan to the Archer.
    let lane = (-((b - 1.2) / 3.4).powi(2)).exp() * (0.3 + 0.7 * hump(28., 48.));
    let dust = (lane * (0.72 + cloud(7., 74, 6) * 1.7)).clamp(0., 0.9);
    let threads = (1. - (cloud(9., 75, 3) * 2.2).abs()).clamp(0., 1.).powi(2) * 0.3 * body;
    let light = body * along * patches * (1. - dust) * (1. - threads);
    let warm = (bulge * 0.9 + dust * 0.3).clamp(0., 1.);
    (light, Vec3::new(0.78, 0.88, 1.08).lerp(Vec3::new(1.12, 0.94, 0.76), warm))
}

fn band() -> (Vec<u8>, Vec<f32>) {
    let rows: Vec<([u8; 4], f32)> = (0..BAND[0] * BAND[1])
        .into_par_iter()
        .map(|k| {
            let long = ((k % BAND[0]) as f32 + 0.5) / BAND[0] as f32 * TAU - PI;
            let up = ((k / BAND[0]) as f32 + 0.5) / BAND[1] as f32 * 2. - 1.;
            let edge = ((1. - up.abs()) / 0.25).clamp(0., 1.);
            let (light, tint) = milky(long, up * HALF);
            let light = light * edge * edge * (3. - 2. * edge);
            // Steps of a byte would show in such faint light, so it is stored as its root.
            let c = (tint * light).map(|v| (v.max(0.) / 1.3).sqrt().min(1.) * 255. + 0.5);
            ([c.x as u8, c.y as u8, c.z as u8, 255], light)
        })
        .collect();
    (rows.iter().flat_map(|r| r.0).collect(), rows.iter().map(|r| r.1).collect())
}

fn stars(dense: &[f32]) -> Vec<Star> {
    let mut dice = Dice(20_240_905);
    let light = |magnitude: f32| 10f32.powf(0.4 * (4. - magnitude));
    let mut out: Vec<Star> = BRIGHT
        .iter()
        .enumerate()
        .map(|(i, &(right, up, magnitude, index))| Star { toward: toward(right * PI / 12., up * PI / 180.).to_array(), light: light(magnitude), colour: tint(index), luck: i as f32 * 0.618 % 1. })
        .collect();
    // With each magnitude there are about three times as many.
    let faint = |least: f32, most: f32, dice: &mut Dice| {
        let (a, b) = (10f32.powf(0.5 * least), 10f32.powf(0.5 * most));
        (a + (b - a) * dice.roll()).log10() / 0.5
    };
    for _ in 0..24_000 {
        let (up, right) = (dice.roll() * 2. - 1., dice.roll() * TAU);
        let magnitude = faint(2.6, 6.9, &mut dice);
        let index = (dice.roll() + dice.roll()) * 0.95 - 0.25;
        out.push(Star { toward: toward(right, up.asin()).to_array(), light: light(magnitude), colour: tint(index), luck: dice.roll() });
    }
    let home = galaxy().transpose();
    let mut left = 14_000;
    while left > 0 {
        let (x, y) = (dice.roll(), dice.roll());
        let k = (y * BAND[1] as f32) as usize * BAND[0] + (x * BAND[0] as f32) as usize;
        if dice.roll() > dense[k] * 1.3 {
            continue;
        }
        let place = home * toward(x * TAU - PI, (y * 2. - 1.) * HALF);
        let magnitude = faint(5.2, 7.4, &mut dice);
        out.push(Star { toward: place.to_array(), light: light(magnitude), colour: tint(dice.roll() * 1.3 - 0.2), luck: dice.roll() });
        left -= 1;
    }
    out
}

const FACE: usize = 192;

/// The near side of the moon, from straight in front: seas, bright craters and their rays.
fn moon_face() -> Vec<u8> {
    let d = PI / 180.;
    let on = |long: f32, lat: f32| Vec3::new((lat * d).cos() * (long * d).sin(), (lat * d).sin(), (lat * d).cos() * (long * d).cos());
    let seas = [(-16., 33., 19.), (18., 28., 11.), (31., 8., 14.), (59., 17., 7.), (51., -8., 11.), (35., -15., 6.), (-17., -21., 11.), (-39., -24., 7.), (-55., 20., 19.), (-46., 0., 15.), (-23., -9., 8.), (4., 13., 6.), (-28., 56., 8.), (-4., 57., 8.), (22., 56., 8.)].map(|(a, b, r): (f32, f32, f32)| (on(a, b), r * d));
    let craters = [(-11., -43., 2.6, 60.), (-20., 10., 2.2, 16.), (-38., 8., 1.4, 10.), (-47., 24., 1.6, 8.), (61., -9., 2.2, 12.), (39., 47., 2., 14.)].map(|(a, b, r, far): (f32, f32, f32, f32)| (on(a, b), r * d, far * d));
    (0..FACE * FACE)
        .into_par_iter()
        .map(|k| {
            let at = |v: usize| (v as f32 + 0.5) / FACE as f32 * 2. - 1.;
            let (x, y) = (at(k % FACE), -at(k / FACE));
            let p = Vec3::new(x, y, (1. - x * x - y * y).max(0.).sqrt()).normalize();
            let rough = |size: f32, seed| layered(((p + 2.) * size).to_array(), 64, seed, 5) * 2.;
            let sea = seas.iter().map(|(c, r)| 1. - ((p.angle_between(*c) + rough(5., 81) * 0.1 - r) / 0.06 + 0.5).clamp(0., 1.)).fold(0., f32::max);
            let mut tone = 0.86 + rough(9., 82) * 0.22 - sea * (0.4 + rough(4., 83) * 0.15);
            for (c, r, far) in craters {
                let off = p.angle_between(c);
                let side = c.any_orthonormal_vector();
                let round = (p - c).dot(side).atan2((p - c).dot(c.cross(side)));
                let streak = layered([round * 5. + 20., 0.5, r * 90.], 64, 84, 3) * 2.;
                tone += (1. - off / r).max(0.) * 0.35 + (1. - off / far).max(0.).powi(2) * (streak * 1.3 + 0.12).clamp(0., 0.35);
            }
            (tone.clamp(0.2, 1.) * 255.) as u8
        })
        .collect()
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Heaven {
    /// Equatorial axes in the world, and the strengths of stars, Milky Way and moon.
    axes: [Vec4; 3],
    /// Rows that turn a direction into one along the Milky Way; town glow, twinkling, share of night.
    galaxy: [Vec4; 3],
    /// Toward the moon, and its light.
    moon: Vec4,
}

pub(super) struct NightSky {
    pub layout: w::BindGroupLayout,
    pub group: w::BindGroup,
    heaven: w::Buffer,
    stars: w::RenderPipeline,
    count: u32,
    shown: bool,
}

/// What dims the stars from below.
pub struct Veils {
    pub haze: f32,
    pub time: f64,
}

impl NightSky {
    pub fn new(core: &Core) -> Self {
        let d = &core.device;
        let (picture, dense) = band();
        let list = stars(&dense);
        let band = data_picture(core, "milky way", w::TextureFormat::Rgba8Unorm, BAND, &picture);
        let face = data_picture(core, "moon", w::TextureFormat::R8Unorm, [FACE, FACE], &moon_face());
        let heaven = d.create_buffer(&w::BufferDescriptor { label: Some("night"), size: std::mem::size_of::<Heaven>() as u64, usage: w::BufferUsages::UNIFORM | w::BufferUsages::COPY_DST, mapped_at_creation: false });
        let buffer = d.create_buffer_init(&w::util::BufferInitDescriptor { label: Some("stars"), contents: bytemuck::cast_slice(&list), usage: w::BufferUsages::STORAGE });
        let both = w::ShaderStages::VERTEX_FRAGMENT;
        let entry = |binding, ty| w::BindGroupLayoutEntry { binding, visibility: both, ty, count: None };
        let room = |ty| w::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None };
        let texture = w::BindingType::Texture { sample_type: w::TextureSampleType::Float { filterable: true }, view_dimension: w::TextureViewDimension::D2, multisampled: false };
        let layout = d.create_bind_group_layout(&w::BindGroupLayoutDescriptor { label: Some("night"), entries: &[entry(0, room(w::BufferBindingType::Uniform)), entry(1, texture), entry(2, texture), entry(3, room(w::BufferBindingType::Storage { read_only: true }))] });
        let group = d.create_bind_group(&w::BindGroupDescriptor {
            label: Some("night"),
            layout: &layout,
            entries: &[
                w::BindGroupEntry { binding: 0, resource: heaven.as_entire_binding() },
                w::BindGroupEntry { binding: 1, resource: w::BindingResource::TextureView(&band) },
                w::BindGroupEntry { binding: 2, resource: w::BindingResource::TextureView(&face) },
                w::BindGroupEntry { binding: 3, resource: buffer.as_entire_binding() },
            ],
        });
        let module = core.shader("stars", &[include_str!("night.wgsl"), include_str!("stars.wgsl")]);
        let stars = core.pipeline(&Paint { groups: &[&layout], cull: None, topology: w::PrimitiveTopology::TriangleStrip, ..Paint::new("stars", &module, Kind::Add) });
        Self { layout, group, heaven, stars, count: list.len() as u32, shown: false }
    }

    pub fn prepare(&mut self, queue: &w::Queue, hour: f32, sun: f32, night: &Night, veils: &Veils) {
        let ease = |a: f32, b: f32, v: f32| {
            let t = ((v - a) / (b - a)).clamp(0., 1.);
            t * t * (3. - 2. * t)
        };
        let moon = Moon::at(hour, night);
        // The brightest come out first.
        let dark = ease(-0.05, -0.3, sun);
        self.shown = dark > 0. && night.stars + night.milky_way > 0.;
        let clear = (0.72 + 0.5 * night.height) * (1. - 0.2 * veils.haze);
        let washed = moon.light.min(1.5);
        let turn = turn_at(hour);
        let rows = (galaxy() * turn.transpose()).transpose();
        let out = Heaven {
            axes: [
                turn.x_axis.extend(night.stars * dark * clear * (1. - 0.2 * washed) * (1. - 0.38 * night.glow)),
                turn.y_axis.extend(night.milky_way * dark * dark * clear * (1. - 0.42 * washed) * (1. - 0.65 * night.glow)),
                turn.z_axis.extend(night.moon.min(1.6) * dark.max(ease(0.02, -0.08, sun))),
            ],
            galaxy: [rows.x_axis.extend(night.glow * dark), rows.y_axis.extend(veils.time.rem_euclid(512.) as f32), rows.z_axis.extend(dark)],
            moon: moon.toward.extend(moon.light),
        };
        queue.write_buffer(&self.heaven, 0, bytemuck::bytes_of(&out));
    }

    /// After the sky, into the same pass.
    pub fn draw(&self, pass: &mut w::RenderPass) {
        if self.shown {
            pass.set_pipeline(&self.stars);
            pass.set_bind_group(1, &self.group, &[]);
            pass.draw(0..4, 0..self.count);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::sun_at;

    #[test]
    fn sun_moon_and_stars_share_one_sky() {
        for hour in [0., 5., 9.3, 12.4, 18., 22.] {
            let (right, up) = on_ecliptic(SEASON);
            assert!((turn_at(hour) * toward(right, up)).distance(sun_at(hour)) < 0.01, "{hour}");
            // The pole star never moves, and stands as high as the place lies north.
            let pole = turn_at(hour) * toward(0., PI / 2.);
            assert!((pole.y - super::super::daylight::LATITUDE.sin()).abs() < 1e-4 && pole.z < 0.);
            assert!((turn_at(hour).determinant() - 1.).abs() < 1e-4);
        }
    }

    #[test]
    #[ignore = "writes the picture of the band, to look at it"]
    fn paint_the_band() {
        crate::core::save_png(std::path::Path::new("../../out/preview/milky_way.png"), [BAND[0] as u32, BAND[1] as u32], &band().0).unwrap();
    }

    #[test]
    fn a_full_moon_stands_opposite_the_sun_and_a_new_one_gives_no_light() {
        let at = |phase, hour| Moon::at(hour, &Night { phase, ..Default::default() });
        assert!(at(0.5, 0.4).toward.dot(sun_at(0.4)) < -0.99 && at(0.5, 0.4).light > 1.);
        assert!(at(0.5, 12.4).light == 0.);
        assert!((0..24).all(|h| at(0., h as f32).light < 1e-3));
        assert!(at(0.34, 22.).light > 0.8 && at(0.34, 4.).light < 0.05);
    }

    #[test]
    fn the_milky_way_is_uneven_and_brightest_toward_the_archer() {
        let mean = |long: f32| (0..60).map(|i| milky((long + i as f32 * 0.4) * PI / 180., 0.05).0).sum::<f32>() / 60.;
        // The far side is kept brighter than it is, because evenings show that part.
        let ratio = mean(-12.) / mean(168.);
        assert!(ratio > 1.25, "{ratio}");
        assert!(milky(0.3, 0.9).0 < 0.02);
        assert!((galaxy() * toward(266.405 * PI / 180., -28.936 * PI / 180.)).x > 0.999);
    }
}
