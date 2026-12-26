//! A sliding, world-aligned tyre mask. Sample it on the terrain itself, so
//! tracks follow its triangles through LOD changes and never float over it.
use crate::{air::SprayWheel, Core};
use glam::{DVec2, IVec2};
use wgpu as w;
use world::Surface;

const SIDE: usize = 640;
const SCALE: f64 = 12.;
const N: i32 = SIDE as i32;
const HALF: i32 = N / 2;

fn pressure(surface: Surface, slide: f32) -> u8 {
    match surface {
        Surface::Mud | Surface::Bog | Surface::Snow | Surface::Slush => 132,
        Surface::Gravel | Surface::Sand | Surface::Soil => 84,
        Surface::Grass => 56,
        Surface::Tarmac => (95. * ((slide.abs() - 3.) / 6.).clamp(0., 1.)) as u8,
        _ => 0,
    }
}

struct Print {
    pixels: Vec<u8>,
    centre: IVec2,
    previous: [Option<DVec2>; 4],
    min: IVec2,
    max: IVec2,
    fade: f32,
    active: bool,
}

impl Default for Print {
    fn default() -> Self {
        Self {
            pixels: vec![0; SIDE * SIDE],
            centre: IVec2::ZERO,
            previous: [None; 4],
            min: IVec2::splat(N),
            max: IVec2::ZERO,
            fade: 0.,
            active: false,
        }
    }
}

impl Print {
    fn full(&mut self) {
        self.min = IVec2::ZERO;
        self.max = IVec2::splat(N);
    }

    fn shift(&mut self, delta: IVec2) {
        self.centre += delta;
        if !self.active {
            return;
        }
        if delta.abs().max_element() >= N {
            self.pixels.fill(0);
            self.full();
            self.active = false;
            return;
        }
        let dx = delta.x.unsigned_abs() as usize;
        let dy = delta.y.unsigned_abs() as usize * SIDE;
        let len = self.pixels.len();
        if delta.y >= 0 {
            self.pixels.copy_within(dy.., 0);
            self.pixels[len - dy..].fill(0);
        } else {
            self.pixels.copy_within(..len - dy, dy);
            self.pixels[..dy].fill(0);
        }
        for row in self.pixels.chunks_exact_mut(SIDE) {
            if delta.x >= 0 {
                row.copy_within(dx.., 0);
                row[SIDE - dx..].fill(0);
            } else {
                row.copy_within(..SIDE - dx, dx);
                row[..dx].fill(0);
            }
        }
        self.full();
    }

    fn stamp(&mut self, point: DVec2, value: u8) {
        let p = point - self.centre.as_dvec2() + HALF as f64;
        let at = p.round().as_ivec2();
        if at.min_element() < 2 || at.max_element() >= N - 2 {
            return;
        }
        self.min = self.min.min(at - 2);
        self.max = self.max.max(at + 3);
        for y in at.y - 2..=at.y + 2 {
            for x in at.x - 2..=at.x + 2 {
                let d = (DVec2::new(x as f64, y as f64) - p).length();
                let ink = ((2.25 - d).clamp(0., 1.) * value as f64) as u8;
                let pixel = &mut self.pixels[y as usize * SIDE + x as usize];
                *pixel = (*pixel).max(ink);
            }
        }
        self.active = true;
    }

    fn update(&mut self, wheels: &[SprayWheel; 4], dt: f32) {
        let focus = wheels.iter().find(|w| w.contact);
        if let Some(w) = focus {
            let delta = (DVec2::new(w.at.x, w.at.z) * SCALE).round().as_ivec2() - self.centre;
            if delta.abs().max_element() > 96 {
                self.shift(delta);
            }
        }
        if self.active {
            self.fade += dt;
            if self.fade >= 0.5 {
                self.fade %= 0.5;
                let mut left = 0;
                for p in &mut self.pixels {
                    *p = p.saturating_sub(3);
                    left |= *p;
                }
                self.active = left != 0;
                self.full();
            }
        }
        for (i, w) in wheels.iter().enumerate() {
            let ink = pressure(w.surface, w.slide);
            if !w.contact || ink == 0 {
                self.previous[i] = None;
                continue;
            }
            let end = DVec2::new(w.at.x, w.at.z) * SCALE;
            let Some(start) = self.previous[i] else {
                self.previous[i] = Some(end);
                continue;
            };
            let distance = end.distance(start);
            if distance < 0.7 {
                continue;
            }
            self.previous[i] = Some(end);
            if distance > 4. * SCALE {
                continue;
            }
            let steps = distance.ceil() as usize;
            for k in 1..=steps {
                self.stamp(start.lerp(end, k as f64 / steps as f64), ink);
            }
        }
    }
}

pub struct Tracks {
    texture: w::Texture,
    mask: Print,
}

impl Tracks {
    pub(super) fn new(core: &Core) -> (Self, w::TextureView) {
        let texture = core.device.create_texture(&w::TextureDescriptor {
            label: Some("tyre impressions"),
            size: w::Extent3d {
                width: N as u32,
                height: N as u32,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: w::TextureDimension::D2,
            format: w::TextureFormat::R8Unorm,
            usage: w::TextureUsages::TEXTURE_BINDING | w::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&w::TextureViewDescriptor {
            dimension: Some(w::TextureViewDimension::D2Array),
            ..Default::default()
        });
        (
            Self {
                texture,
                mask: Print::default(),
            },
            view,
        )
    }

    pub fn reset(&mut self) {
        self.mask.pixels.fill(0);
        self.mask.previous.fill(None);
        self.mask.active = false;
        self.mask.full();
    }

    pub fn follow(&mut self, wheels: &[SprayWheel; 4], dt: f32) {
        self.mask.update(wheels, dt);
    }

    pub(super) fn upload(&mut self, core: &Core, eye: DVec2) -> [f32; 4] {
        let m = &mut self.mask;
        if !m.active {
            return [0.; 4];
        }
        let span = m.max - m.min;
        if span.x > 0 {
            core.queue.write_texture(
                w::TexelCopyTextureInfo {
                    texture: &self.texture,
                    mip_level: 0,
                    origin: w::Origin3d {
                        x: m.min.x as u32,
                        y: m.min.y as u32,
                        z: 0,
                    },
                    aspect: w::TextureAspect::All,
                },
                &m.pixels,
                w::TexelCopyBufferLayout {
                    offset: (m.min.y * N + m.min.x) as u64,
                    bytes_per_row: Some(N as u32),
                    rows_per_image: None,
                },
                w::Extent3d {
                    width: span.x as u32,
                    height: span.y as u32,
                    depth_or_array_layers: 1,
                },
            );
            m.min = IVec2::splat(N);
            m.max = IVec2::ZERO;
        }
        let centre = (m.centre.as_dvec2() / SCALE - eye).as_vec2();
        [
            centre.x,
            centre.y,
            (SCALE / SIDE as f64) as f32,
            (HALF as f32 + 0.5) / N as f32,
        ]
    }
}

#[test]
fn prints_stay_in_world_space_and_never_bridge_a_jump() {
    let mut m = Print::default();
    let mut wheels = [SprayWheel {
        at: glam::DVec3::ZERO,
        contact: true,
        surface: Surface::Gravel,
        slide: 0.,
    }; 4];
    m.update(&wheels, 0.1);
    wheels[0].at.x = 1.;
    m.update(&wheels, 0.1);
    m.shift(IVec2::new(-90, 29));
    assert!(m.pixels[(HALF - 29) as usize * SIDE + (HALF + 96) as usize] > 0);
    wheels[0].at.x = 7.;
    m.update(&wheels, 0.1);
    assert_eq!(
        m.pixels[(HALF - 29) as usize * SIDE + (HALF + 135) as usize],
        0
    );
    assert_eq!(pressure(Surface::Tarmac, 0.), 0);
    assert_eq!(pressure(Surface::Water, 8.), 0);
    for _ in 0..50 {
        m.update(&wheels, 0.5);
    }
    assert!(!m.active);
}
