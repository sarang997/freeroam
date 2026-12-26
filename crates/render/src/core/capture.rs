//! Pictures without a window, for tests, screenshots and benchmarks.
use super::Gpu;
use anyhow::{Context, Result};
use std::path::Path;
use wgpu as w;

pub const CAPTURE: w::TextureFormat = w::TextureFormat::Rgba8Unorm;

pub struct Capture {
    pub size: [u32; 2],
    texture: w::Texture,
    pub view: w::TextureView,
}

impl Capture {
    pub fn new(d: &w::Device, size: [u32; 2]) -> Self {
        let texture = d.create_texture(&w::TextureDescriptor {
            label: Some("capture"),
            size: w::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: w::TextureDimension::D2,
            format: CAPTURE,
            usage: w::TextureUsages::RENDER_ATTACHMENT | w::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        Self {
            size,
            view: texture.create_view(&Default::default()),
            texture,
        }
    }

    /// Waits for the card and returns four bytes for each pixel.
    pub fn read(&self, d: &w::Device, q: &w::Queue) -> Result<Vec<u8>> {
        let [width, height] = self.size;
        let row = (width * 4).next_multiple_of(256);
        let buffer = d.create_buffer(&w::BufferDescriptor {
            label: Some("capture"),
            size: (row * height) as u64,
            usage: w::BufferUsages::COPY_DST | w::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = d.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            self.texture.as_image_copy(),
            w::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: w::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            self.texture.size(),
        );
        q.submit([enc.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        buffer.slice(..).map_async(w::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        d.poll(w::Maintain::Wait);
        rx.recv().context("the card never answered")??;
        let data = buffer.slice(..).get_mapped_range();
        Ok(data
            .chunks(row as usize)
            .flat_map(|r| &r[..width as usize * 4])
            .copied()
            .collect())
    }

    pub fn save(&self, g: &Gpu, path: &Path) -> Result<()> {
        let texels = self.read(&g.device, &g.queue)?;
        save_png(path, self.size, &texels)
    }
}

pub fn save_png(path: &Path, size: [u32; 2], texels: &[u8]) -> Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let mut png = png::Encoder::new(file, size[0], size[1]);
    png.set_color(png::ColorType::Rgba);
    png.set_depth(png::BitDepth::Eight);
    png.write_header()?.write_image_data(texels)?;
    Ok(())
}
