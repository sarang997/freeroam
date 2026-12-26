//! The graphics card, and the formats that everything agrees on.
use anyhow::{Context, Result};
use wgpu as w;

/// Light in the scene, linear and unbounded.
pub const HDR: w::TextureFormat = w::TextureFormat::Rgba16Float;
/// Reversed: 1 at the near plane, 0 at the horizon.
pub const DEPTH: w::TextureFormat = w::TextureFormat::Depth32Float;
pub const SHADOW: w::TextureFormat = w::TextureFormat::Depth32Float;
/// Samples a pixel. Tile memory makes four cheap on Apple's chips, and they are never written out.
pub const SAMPLES: u32 = 4;

pub struct Gpu {
    pub adapter: w::Adapter,
    pub device: w::Device,
    pub queue: w::Queue,
    pub name: String,
}

impl Gpu {
    pub fn instance() -> w::Instance {
        w::Instance::new(&w::InstanceDescriptor {
            backends: w::Backends::METAL,
            ..Default::default()
        })
    }

    pub fn new(instance: &w::Instance, surface: Option<&w::Surface>) -> Result<Self> {
        let adapter = pollster::block_on(instance.request_adapter(&w::RequestAdapterOptions {
            power_preference: w::PowerPreference::HighPerformance,
            compatible_surface: surface,
            ..Default::default()
        }))
        .context("no Metal adapter")?;
        let needed = w::Features::INDIRECT_FIRST_INSTANCE | w::Features::DEPTH_CLIP_CONTROL;
        let wanted = w::Features::TIMESTAMP_QUERY
            | w::Features::RG11B10UFLOAT_RENDERABLE
            | w::Features::TEXTURE_COMPRESSION_BC
            | w::Features::POLYGON_MODE_LINE;
        anyhow::ensure!(
            adapter.features().contains(needed),
            "this graphics card lacks {:?}",
            needed - adapter.features()
        );
        let limits = adapter.limits();
        let (device, queue) = pollster::block_on(adapter.request_device(
            &w::DeviceDescriptor {
                label: Some("switchback"),
                required_features: needed | (adapter.features() & wanted),
                required_limits: w::Limits {
                    max_buffer_size: limits.max_buffer_size.min(1 << 30),
                    max_storage_buffer_binding_size: limits
                        .max_storage_buffer_binding_size
                        .min(1 << 30),
                    max_texture_array_layers: limits.max_texture_array_layers.min(2048),
                    max_sampled_textures_per_shader_stage: limits
                        .max_sampled_textures_per_shader_stage
                        .min(32),
                    max_storage_buffers_per_shader_stage: limits
                        .max_storage_buffers_per_shader_stage
                        .min(12),
                    ..Default::default()
                },
                ..Default::default()
            },
            None,
        ))?;
        let name = adapter.get_info().name;
        Ok(Self {
            adapter,
            device,
            queue,
            name,
        })
    }
}
