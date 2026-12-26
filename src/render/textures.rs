use super::{w, Atlas, Gpu};
use rayon::prelude::*;
use w::util::DeviceExt;

// Deterministic periodic value noise. Packed octaves with a full mip chain
// keep small details stable at grazing angles.
fn lattice(x: u32, z: u32, n: u32) -> f32 {
    let mut k = (z % n * n + x % n)
        .wrapping_mul(747796405)
        .wrapping_add(2891336453);
    k = ((k >> ((k >> 28) + 4)) ^ k).wrapping_mul(277803737);
    ((k >> 22) ^ k) as f32 / u32::MAX as f32
}
fn value(x: f32, z: f32, n: u32) -> f32 {
    let i = x as u32;
    let j = z as u32;
    let ease = |t: f32| t * t * (3. - 2. * t);
    let (a, b) = (ease(x.fract()), ease(z.fract()));
    let row = |j| lattice(i, j, n) * (1. - a) + lattice(i + 1, j, n) * a;
    row(j) * (1. - b) + row(j + 1) * b
}
fn detail() -> Vec<u8> {
    let dim = 512;
    let level: Vec<[u8; 4]> = (0..dim * dim)
        .into_par_iter()
        .map(|i| {
            let (x, z) = ((i % dim) as f32 / 512., (i / dim) as f32 / 512.);
            let mut f = 0.;
            for l in 0..7 {
                let n = 8 << l;
                f += (value(x * n as f32, z * n as f32, n) - 0.5) * 0.59_f32.powi(l);
            }
            [
                (128. + f * 155.) as u8,
                (value(x * 72., z * 72., 72) * 255.) as u8,
                (value(x * 35., z * 35., 35) * 255.) as u8,
                255,
            ]
        })
        .collect();
    mip_chain(level, dim, dim, 10)
}

/// Each level follows the previous one in the upload buffer. The offline
/// tree baker stores zero RGB on transparent pixels for coverage filtering.
fn mip_chain(mut level: Vec<[u8; 4]>, mut w: usize, mut h: usize, count: usize) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(w * h * 4 * 4 / 3 + 16);
    for l in 0..count {
        bytes.extend_from_slice(bytemuck::cast_slice(&level));
        if l + 1 == count {
            break;
        }
        let stride = w;
        w /= 2;
        h /= 2;
        level = (0..w * h)
            .map(|i| {
                let a = 2 * ((i / w) * stride + i % w);
                std::array::from_fn(|c| {
                    let sum = [a, a + 1, a + stride, a + stride + 1]
                        .iter()
                        .map(|&p| level[p][c] as u32)
                        .sum::<u32>();
                    ((sum + 2) / 4) as u8
                })
            })
            .collect();
    }
    bytes
}
fn material(bytes: &[u8], w: usize, h: usize, levels: usize) -> Vec<u8> {
    let mut input = png::Decoder::new(bytes)
        .read_info()
        .expect("embedded material");
    let mut texels = vec![[0u8; 4]; w * h];
    let frame = input
        .next_frame(bytemuck::cast_slice_mut(&mut texels))
        .expect("packed material");
    assert_eq!(
        (
            frame.width as usize,
            frame.height as usize,
            frame.color_type
        ),
        (w, h, png::ColorType::Rgba)
    );
    mip_chain(texels, w, h, levels)
}
pub fn bind(g: &Gpu, t: &Atlas, uniform: &w::Buffer) -> (w::BindGroupLayout, w::BindGroup) {
    let d = &g.device;
    let texture = |label, format, dims: [usize; 2], levels, bytes: &[u8]| {
        d.create_texture_with_data(
            &g.queue,
            &w::TextureDescriptor {
                label: Some(label),
                dimension: w::TextureDimension::D2,
                size: w::Extent3d {
                    width: dims[0] as u32,
                    height: dims[1] as u32,
                    depth_or_array_layers: 1,
                },
                mip_level_count: levels,
                sample_count: 1,
                format,
                usage: w::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            Default::default(),
            bytes,
        )
        .create_view(&Default::default())
    };
    let noise = texture(
        "noise",
        w::TextureFormat::Rgba8Unorm,
        [512, 512],
        10,
        &detail(),
    );
    let scans = [
        (
            "cliff",
            include_bytes!("../../assets/materials/cliff_side.png").as_slice(),
        ),
        (
            "alpine",
            include_bytes!("../../assets/materials/aerial_rocks_02.png").as_slice(),
        ),
        (
            "meadow",
            include_bytes!("../../assets/materials/aerial_grass_rock.png").as_slice(),
        ),
        (
            "conifers",
            include_bytes!("../../assets/materials/conifers.png").as_slice(),
        ),
        (
            "riverbed",
            include_bytes!("../../assets/materials/river_small_rocks.png").as_slice(),
        ),
    ];
    let maps: Vec<_> = scans
        .par_iter()
        .map(|&(name, data)| {
            let (width, levels) = if name == "conifers" {
                (2048, 8)
            } else {
                (1024, 11)
            };
            texture(
                name,
                w::TextureFormat::Rgba8Unorm,
                [width, 1024],
                levels as u32,
                &material(data, width, 1024, levels),
            )
        })
        .collect();
    let flow = texture(
        "river velocities",
        w::TextureFormat::Rg8Unorm,
        t.dims,
        1,
        bytemuck::cast_slice(&t.flow),
    );
    let sampler = |a| {
        d.create_sampler(&w::SamplerDescriptor {
            address_mode_u: a,
            address_mode_v: a,
            min_filter: w::FilterMode::Linear,
            mag_filter: w::FilterMode::Linear,
            mipmap_filter: w::FilterMode::Linear,
            ..Default::default()
        })
    };
    let clamp = sampler(w::AddressMode::ClampToEdge);
    let [earth, normals] = atlas(g, t, &clamp);
    let repeat = sampler(w::AddressMode::Repeat);
    let entries: [_; 12] = std::array::from_fn(|i| w::BindGroupLayoutEntry {
        binding: i as u32,
        visibility: w::ShaderStages::VERTEX_FRAGMENT,
        count: None,
        ty: match i {
            0 => w::BindingType::Buffer {
                ty: w::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            1..=3 | 6..=11 => w::BindingType::Texture {
                sample_type: w::TextureSampleType::Float { filterable: true },
                view_dimension: w::TextureViewDimension::D2,
                multisampled: false,
            },
            _ => w::BindingType::Sampler(w::SamplerBindingType::Filtering),
        },
    });
    let layout = d.create_bind_group_layout(&w::BindGroupLayoutDescriptor {
        label: Some("world atlas"),
        entries: &entries,
    });
    let resources = [
        uniform.as_entire_binding(),
        w::BindingResource::TextureView(&earth),
        w::BindingResource::TextureView(&normals),
        w::BindingResource::TextureView(&noise),
        w::BindingResource::Sampler(&clamp),
        w::BindingResource::Sampler(&repeat),
        w::BindingResource::TextureView(&maps[0]),
        w::BindingResource::TextureView(&maps[1]),
        w::BindingResource::TextureView(&maps[2]),
        w::BindingResource::TextureView(&maps[3]),
        w::BindingResource::TextureView(&flow),
        w::BindingResource::TextureView(&maps[4]),
    ];
    let entries: Vec<_> = resources
        .into_iter()
        .enumerate()
        .map(|(i, resource)| w::BindGroupEntry {
            binding: i as u32,
            resource,
        })
        .collect();
    let group = d.create_bind_group(&w::BindGroupDescriptor {
        label: None,
        layout: &layout,
        entries: &entries,
    });
    (layout, group)
}

/// Keep vertex displacement at survey resolution. Fragment shading can
/// sample a coarser level to avoid shimmering on distant slopes.
fn atlas(g: &Gpu, t: &Atlas, sampler: &w::Sampler) -> [w::TextureView; 2] {
    let d = &g.device;
    let size = w::Extent3d {
        width: t.dims[0] as u32,
        height: t.dims[1] as u32,
        depth_or_array_layers: 1,
    };
    let levels = 5.min(size.width.min(size.height).ilog2() + 1);
    let make = |label, format, bytes: &[u8], bpp| {
        let tex = d.create_texture(&w::TextureDescriptor {
            label: Some(label),
            size,
            format,
            dimension: w::TextureDimension::D2,
            mip_level_count: levels,
            sample_count: 1,
            usage: w::TextureUsages::TEXTURE_BINDING
                | w::TextureUsages::STORAGE_BINDING
                | w::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        g.queue.write_texture(
            tex.as_image_copy(),
            bytes,
            w::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(size.width * bpp),
                rows_per_image: None,
            },
            size,
        );
        tex
    };
    let field = make(
        "elevation and cover",
        w::TextureFormat::Rgba16Float,
        bytemuck::cast_slice(&t.field),
        8u32,
    );
    let light = make(
        "slope and solar horizons",
        w::TextureFormat::Rgba8Unorm,
        bytemuck::cast_slice(&t.light),
        4u32,
    );
    let module = d.create_shader_module(w::include_wgsl!("atlas.wgsl"));
    let pipeline = d.create_compute_pipeline(&w::ComputePipelineDescriptor {
        label: Some("atlas mip chain"),
        module: &module,
        layout: None,
        entry_point: Some("reduce"),
        compilation_options: Default::default(),
        cache: None,
    });
    let layout = pipeline.get_bind_group_layout(0);
    let mut enc = g.encoder();
    for level in 1..levels {
        let view = |tex: &w::Texture, i| {
            tex.create_view(&w::TextureViewDescriptor {
                base_mip_level: i,
                mip_level_count: Some(1),
                ..Default::default()
            })
        };
        let views = [
            view(&field, level - 1),
            view(&light, level - 1),
            view(&field, level),
            view(&light, level),
        ];
        let entries: [_; 5] = std::array::from_fn(|i| w::BindGroupEntry {
            binding: i as u32,
            resource: if i < 4 {
                w::BindingResource::TextureView(&views[i])
            } else {
                w::BindingResource::Sampler(sampler)
            },
        });
        let bind = d.create_bind_group(&w::BindGroupDescriptor {
            label: None,
            layout: &layout,
            entries: &entries,
        });
        let mut pass = enc.begin_compute_pass(&Default::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &bind, &[]);
        pass.dispatch_workgroups(
            (size.width >> level).div_ceil(8),
            (size.height >> level).div_ceil(8),
            1,
        );
    }
    g.queue.submit(Some(enc.finish()));
    [field, light].map(|tex| tex.create_view(&Default::default()))
}
