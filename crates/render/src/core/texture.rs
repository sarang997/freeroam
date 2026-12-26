//! Pictures on their way to the graphics card, with smaller copies that are right for what they hold.
use rayon::prelude::*;
use scenery::Picture;
use wgpu as w;

/// How the smaller copies of a picture are made.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mips {
    None,
    /// Averages. Colours are averaged as light.
    Average,
    /// The same, with alpha widened so that this share of texels stays above a cut at the value given: leaves would
    /// thin out with distance otherwise.
    Cutout(f32),
}

fn to_linear(v: u8) -> f32 {
    let c = v as f32 / 255.;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn to_srgb(c: f32) -> u8 {
    let c = c.clamp(0., 1.);
    let v = if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1. / 2.4) - 0.055
    };
    (v * 255. + 0.5) as u8
}

/// Share of texels whose alpha, multiplied by `k`, passes the cut.
fn coverage(texels: &[[f32; 4]], cut: f32, k: f32) -> f32 {
    texels.iter().filter(|t| t[3] * k >= cut).count() as f32 / texels.len().max(1) as f32
}

/// Every level of one layer, largest first.
pub fn mip_chain(texels: &[u8], width: u32, height: u32, srgb: bool, mips: Mips) -> Vec<Vec<u8>> {
    let mut out = vec![texels.to_vec()];
    if mips == Mips::None {
        return out;
    }
    let table: Vec<f32> = (0..=255u8)
        .map(|v| if srgb { to_linear(v) } else { v as f32 / 255. })
        .collect();
    let mut level: Vec<[f32; 4]> = texels
        .chunks_exact(4)
        .map(|t| {
            [
                table[t[0] as usize],
                table[t[1] as usize],
                table[t[2] as usize],
                t[3] as f32 / 255.,
            ]
        })
        .collect();
    let (mut w, mut h) = (width as usize, height as usize);
    let wanted = match mips {
        Mips::Cutout(cut) => coverage(&level, cut, 1.),
        _ => 0.,
    };
    while w > 1 || h > 1 {
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        let mut next = vec![[0f32; 4]; nw * nh];
        for y in 0..nh {
            for x in 0..nw {
                let mut sum = [0f32; 4];
                let mut weight = 0.;
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let t = level[(y * 2 + dy).min(h - 1) * w + (x * 2 + dx).min(w - 1)];
                    // Colour under transparent texels must not bleed into leaves.
                    let k = if matches!(mips, Mips::Cutout(_)) {
                        t[3] + 1e-4
                    } else {
                        1.
                    };
                    for c in 0..3 {
                        sum[c] += t[c] * k;
                    }
                    sum[3] += t[3];
                    weight += k;
                }
                next[y * nw + x] = [
                    sum[0] / weight,
                    sum[1] / weight,
                    sum[2] / weight,
                    sum[3] / 4.,
                ];
            }
        }
        let mut k = 1.;
        if let Mips::Cutout(cut) = mips {
            let (mut lo, mut hi) = (0.25, 8.);
            for _ in 0..12 {
                k = (lo + hi) * 0.5;
                if coverage(&next, cut, k) > wanted {
                    hi = k;
                } else {
                    lo = k;
                }
            }
        }
        out.push(
            next.iter()
                .flat_map(|t| {
                    let c = |v: f32| {
                        if srgb {
                            to_srgb(v)
                        } else {
                            (v.clamp(0., 1.) * 255. + 0.5) as u8
                        }
                    };
                    [
                        c(t[0]),
                        c(t[1]),
                        c(t[2]),
                        ((t[3] * k).min(1.) * 255. + 0.5) as u8,
                    ]
                })
                .collect(),
        );
        level = next;
        (w, h) = (nw, nh);
    }
    out
}

/// Puts a picture with all its layers on the card. The view is always an array, even with a single layer.
pub fn array_texture(
    device: &w::Device,
    queue: &w::Queue,
    label: &str,
    picture: &Picture,
    mips: Mips,
) -> w::TextureView {
    let bytes = (picture.width * picture.height * 4) as usize;
    assert_eq!(
        picture.texels.len(),
        bytes * picture.layers as usize,
        "{label}: size of the picture"
    );
    let layers: Vec<Vec<Vec<u8>>> = picture
        .texels
        .par_chunks(bytes)
        .map(|t| mip_chain(t, picture.width, picture.height, picture.srgb, mips))
        .collect();
    let texture = device.create_texture(&w::TextureDescriptor {
        label: Some(label),
        size: w::Extent3d {
            width: picture.width,
            height: picture.height,
            depth_or_array_layers: picture.layers,
        },
        mip_level_count: layers[0].len() as u32,
        sample_count: 1,
        dimension: w::TextureDimension::D2,
        format: if picture.srgb {
            w::TextureFormat::Rgba8UnormSrgb
        } else {
            w::TextureFormat::Rgba8Unorm
        },
        usage: w::TextureUsages::TEXTURE_BINDING | w::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for (layer, levels) in layers.iter().enumerate() {
        for (level, data) in levels.iter().enumerate() {
            let (width, height) = (
                (picture.width >> level).max(1),
                (picture.height >> level).max(1),
            );
            queue.write_texture(
                w::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: level as u32,
                    origin: w::Origin3d {
                        x: 0,
                        y: 0,
                        z: layer as u32,
                    },
                    aspect: w::TextureAspect::All,
                },
                data,
                w::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(width * 4),
                    rows_per_image: None,
                },
                w::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
        }
    }
    texture.create_view(&w::TextureViewDescriptor {
        dimension: Some(w::TextureViewDimension::D2Array),
        ..Default::default()
    })
}

/// An empty texture that its owner fills layer by layer with `write_texture`.
pub fn data_texture(
    device: &w::Device,
    label: &str,
    format: w::TextureFormat,
    size: [u32; 3],
    levels: u32,
) -> (w::Texture, w::TextureView) {
    let texture = device.create_texture(&w::TextureDescriptor {
        label: Some(label),
        size: w::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: size[2],
        },
        mip_level_count: levels,
        sample_count: 1,
        dimension: w::TextureDimension::D2,
        format,
        usage: w::TextureUsages::TEXTURE_BINDING | w::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let view = texture.create_view(&w::TextureViewDescriptor {
        dimension: Some(w::TextureViewDimension::D2Array),
        ..Default::default()
    });
    (texture, view)
}

/// A picture of plain numbers with one level, for shaders that ask for that level.
pub(super) fn data_picture(core: &super::Core, label: &str, format: wgpu::TextureFormat, size: [usize; 2], texels: &[u8]) -> wgpu::TextureView {
    use wgpu::util::DeviceExt;
    core.device
        .create_texture_with_data(
            &core.queue,
            &wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: size[0] as u32, height: size[1] as u32, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            texels,
        )
        .create_view(&Default::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_is_averaged_and_not_bytes() {
        let texels = [[0, 0, 0, 255], [255, 255, 255, 255]].concat().repeat(2);
        let colour = mip_chain(&texels, 2, 2, true, Mips::Average);
        assert_eq!(colour.len(), 2);
        assert_eq!(colour[1], [188, 188, 188, 255]);
        assert_eq!(mip_chain(&texels, 2, 2, false, Mips::Average)[1][0], 128);
    }

    #[test]
    fn leaves_do_not_thin_out() {
        let n = 128usize;
        // Ragged shapes with soft edges, as leaves are drawn. Hard ones average to a few equal values at first, and no
        // cut can tell those apart.
        let mut texels = super::super::noise::flat(n);
        for t in texels.chunks_exact_mut(4) {
            t[3] = ((t[1] as i32 - 145) * 24 + 128).clamp(0, 255) as u8;
        }
        let share = |t: &[u8]| {
            t.chunks_exact(4).filter(|t| t[3] >= 128).count() as f32 / (t.len() / 4) as f32
        };
        let levels = mip_chain(&texels, n as u32, n as u32, true, Mips::Cutout(0.5));
        let first = share(&levels[0]);
        for level in &levels[1..4] {
            assert!((share(level) - first).abs() < 0.03, "{first} {}", share(level));
        }
        // Without the correction they do.
        let plain = mip_chain(&texels, n as u32, n as u32, true, Mips::Average);
        assert!(first - share(&plain[3]) > 0.03, "{first} {}", share(&plain[3]));
    }
}
