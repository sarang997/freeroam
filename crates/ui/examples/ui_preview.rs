//! Draws every screen into pictures in `out/preview/`, over backgrounds as dark and as bright as the game gets.
//!
//! `cargo run --release -p ui --example ui_preview [name…] [--size 1280x800] [--pixels 2] [--over dusk|day|snow|file.png]`
//! `cargo run --release -p ui --example ui_preview -- --bench` measures what a frame costs instead.

#[path = "../tests/common/mod.rs"]
mod common;

use common::{land, scenes, Runner};
use egui::{Color32, ColorImage, Context, LayerId, Mesh, Pos2, Rect, TextureHandle, TextureOptions};
use std::path::{Path, PathBuf};
use std::time::Instant;

struct Press {
    device: wgpu::Device,
    queue: wgpu::Queue,
}

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

impl Press {
    fn new() -> Self {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor { backends: wgpu::Backends::METAL, ..Default::default() });
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).expect("a graphics card");
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default(), None)).expect("a device");
        Self { device, queue }
    }

    fn print(&self, runner: &mut Runner, output: egui::FullOutput, to: &Path) {
        let Self { device, queue } = self;
        let (w, h) = ((runner.size.x * runner.pixels) as u32, (runner.size.y * runner.pixels) as u32);
        let mut renderer = egui_wgpu::Renderer::new(device, FORMAT, None, 1, false);
        let textures = std::mem::take(&mut runner.textures);
        for (id, delta) in &textures.set {
            if !textures.free.contains(id) {
                renderer.update_texture(device, queue, *id, delta);
            }
        }
        let jobs = runner.ctx.tessellate(output.shapes, runner.pixels);
        let size = wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 };
        let target = device.create_texture(&wgpu::TextureDescriptor { label: None, size, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: FORMAT, usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC, view_formats: &[] });
        let row = (w * 4).next_multiple_of(256);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: (row * h) as u64, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
        let screen = egui_wgpu::ScreenDescriptor { size_in_pixels: [w, h], pixels_per_point: runner.pixels };
        let mut encoder = device.create_command_encoder(&Default::default());
        let more = renderer.update_buffers(device, queue, &mut encoder, &jobs, &screen);
        {
            let view = target.create_view(&Default::default());
            let attachment = wgpu::RenderPassColorAttachment { view: &view, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor { color_attachments: &[Some(attachment)], ..Default::default() }).forget_lifetime();
            renderer.render(&mut pass, &jobs, &screen);
        }
        encoder.copy_texture_to_buffer(target.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &buffer, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None } }, size);
        queue.submit(more.into_iter().chain([encoder.finish()]));
        buffer.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("the picture can be read"));
        device.poll(wgpu::Maintain::Wait);
        let data = buffer.slice(..).get_mapped_range();
        let pixels: Vec<u8> = data.chunks(row as usize).flat_map(|r| &r[..w as usize * 4]).copied().collect();
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(to).expect("the picture can be written")), w, h);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        encoder.write_header().and_then(|mut p| p.write_image_data(&pixels)).expect("the picture can be written");
    }
}

fn picture(path: &Path) -> Option<ColorImage> {
    let mut decoder = png::Decoder::new(std::fs::File::open(path).ok()?);
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let mut bytes = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut bytes).ok()?;
    let size = [info.width as usize, info.height as usize];
    Some(match info.color_type {
        png::ColorType::Rgba => ColorImage::from_rgba_unmultiplied(size, &bytes[..info.buffer_size()]),
        png::ColorType::Rgb => ColorImage::from_rgb(size, &bytes[..info.buffer_size()]),
        _ => return None,
    })
}

/// A sky over a ridge over a valley floor, in the colours of an hour.
fn backdrop(ctx: &Context, bands: [Color32; 4]) {
    let screen = ctx.screen_rect();
    let painter = ctx.layer_painter(LayerId::background());
    let mut mesh = Mesh::default();
    for (k, (y, c)) in [(0.0, bands[0]), (0.46, bands[1]), (0.461, bands[2]), (1.0, bands[3])].into_iter().enumerate() {
        for x in [screen.min.x, screen.max.x] {
            mesh.colored_vertex(Pos2::new(x, screen.min.y + y * screen.height()), c);
        }
        if k > 0 {
            let n = 2 * k as u32;
            mesh.add_triangle(n - 2, n - 1, n);
            mesh.add_triangle(n, n - 1, n + 1);
        }
    }
    painter.add(mesh);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let after = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).cloned();
    let size = after("--size").and_then(|s| s.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))).unwrap_or((1280.0, 800.0));
    let pixels: f32 = after("--pixels").and_then(|p| p.parse().ok()).unwrap_or(1.0);
    let over = after("--over").unwrap_or_else(|| "dusk".into());
    let land = land();
    if args.iter().any(|a| a == "--bench") {
        return bench(land.as_ref(), size);
    }
    let mut skip = false;
    let names: Vec<&String> = args
        .iter()
        .filter(|a| {
            let value = std::mem::replace(&mut skip, a.starts_with("--"));
            !value && !a.starts_with("--")
        })
        .collect();
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../out/preview");
    std::fs::create_dir_all(&folder).expect("a folder for the pictures");
    let press = Press::new();
    let photo = picture(Path::new(&over));
    for scene in scenes(land.as_ref()) {
        if !names.is_empty() && !names.iter().any(|n| scene.name == n.as_str() || (n.ends_with('*') && scene.name.starts_with(n.trim_end_matches('*')))) {
            continue;
        }
        let name = scene.name;
        let mapped = name.starts_with("map") || name.starts_with("drive") || name.starts_with("diag");
        let mut runner = Runner::play(scene, land.as_ref(), size, pixels);
        if mapped {
            runner.wait_for_relief(if name.starts_with("map") { 2.0 } else { 1.2 });
        }
        let texture: Option<TextureHandle> = photo.clone().map(|p| runner.ctx.load_texture("photo", p, TextureOptions::LINEAR));
        let output = runner.frame(vec![], |ctx| match (&texture, over.as_str()) {
            (Some(t), _) => {
                // As if it filled the window, cut where it is too long.
                let screen = ctx.screen_rect();
                let (w, h) = (t.size()[0] as f32, t.size()[1] as f32);
                let k = (screen.width() / w).max(screen.height() / h);
                ctx.layer_painter(LayerId::background()).image(t.id(), Rect::from_center_size(screen.center(), egui::vec2(w * k, h * k)), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
            }
            (_, "snow") => backdrop(ctx, [Color32::from_rgb(150, 188, 226), Color32::from_rgb(226, 236, 244), Color32::from_rgb(238, 242, 246), Color32::from_rgb(222, 228, 234)]),
            (_, "day") => backdrop(ctx, [Color32::from_rgb(74, 128, 190), Color32::from_rgb(176, 206, 224), Color32::from_rgb(98, 124, 84), Color32::from_rgb(140, 132, 108)]),
            _ => backdrop(ctx, [Color32::from_rgb(24, 32, 56), Color32::from_rgb(122, 92, 88), Color32::from_rgb(28, 38, 36), Color32::from_rgb(20, 22, 20)]),
        });
        let file = folder.join(format!("{name}-{}x{}.png", size.0, size.1));
        press.print(&mut runner, output, &file);
        println!("{}", file.canonicalize().unwrap_or(file).display());
    }
}

/// What a frame costs on the processor, once everything has come to rest.
fn bench(land: Option<&std::sync::Arc<world::Land>>, size: (f32, f32)) {
    const FRAMES: usize = 1200;
    println!("{:<20} {:>9} {:>9} {:>9} {:>9}", "screen", "layout", "to mesh", "vertices", "draws");
    for scene in scenes(land) {
        let name = scene.name;
        let mut runner = Runner::play(scene, land, size, 2.0);
        if land.is_some() {
            runner.wait_for_relief(1.0);
        }
        let (mut layout, mut mesh, mut vertices, mut draws) = (0.0, 0.0, 0, 0);
        for k in 0..FRAMES {
            // A truck that moves makes the instruments and the small map work.
            runner.model.hud.speed += ((k % 7) as f32 - 3.0) * 0.1;
            if let Some(trip) = &mut runner.model.trip {
                trip.x += 0.1;
                trip.yaw += 0.002;
            }
            let began = Instant::now();
            let out = runner.frame(vec![], |_| {});
            layout += began.elapsed().as_secs_f64();
            let began = Instant::now();
            let jobs = runner.ctx.tessellate(out.shapes, runner.pixels);
            mesh += began.elapsed().as_secs_f64();
            draws = jobs.len();
            vertices = jobs.iter().map(|j| if let egui::epaint::Primitive::Mesh(m) = &j.primitive { m.vertices.len() } else { 0 }).sum();
        }
        println!("{name:<20} {:>6.0} µs {:>6.0} µs {vertices:>9} {draws:>9}", layout / FRAMES as f64 * 1e6, mesh / FRAMES as f64 * 1e6);
    }
}
