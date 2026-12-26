//! Repeatable offscreen tools. Only these paths explicitly wait for GPU completion.
use super::*;
use switchback_native::scene::fly_valley;
use wgpu as w;

pub fn capture(
    g: &Gpu,
    r: &mut Renderer,
    t: &Terrain,
    s: &Scene,
    target: &Target,
    path: PathBuf,
) -> Result<()> {
    let mut enc = g.encoder();
    r.draw(g, t, s, target, &mut enc);
    r.submit(g, enc);
    save(g, &target.color, path.clone())?;
    eprintln!(
        "{} / {} visible patches / {} culled",
        path.display(),
        r.selection.patches.len(),
        r.selection.culled
    );
    Ok(())
}

/// Synchronous screenshot for explicit captures and the window smoke test only.
pub fn save(g: &Gpu, texture: &w::Texture, path: PathBuf) -> Result<()> {
    let mut enc = g.encoder();
    let stride = (texture.width() * 4).div_ceil(256) * 256;
    let buffer = g.device.create_buffer(&w::BufferDescriptor {
        label: None,
        size: stride as u64 * texture.height() as u64,
        usage: w::BufferUsages::COPY_DST | w::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    enc.copy_texture_to_buffer(
        texture.as_image_copy(),
        w::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: w::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(stride),
                rows_per_image: None,
            },
        },
        texture.size(),
    );
    g.queue.submit([enc.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    buffer.slice(..).map_async(w::MapMode::Read, move |status| {
        let _ = tx.send(status);
    });
    g.device.poll(w::Maintain::Wait);
    rx.recv()??;
    let bytes = buffer.slice(..).get_mapped_range();
    let mut raw: Vec<_> = bytes
        .chunks(stride as usize)
        .flat_map(|row| row[..(texture.width() * 4) as usize].iter().copied())
        .collect();
    if texture.format() == w::TextureFormat::Bgra8Unorm {
        for p in raw.chunks_exact_mut(4) {
            p.swap(0, 2);
        }
    }
    let mut enc = png::Encoder::new(
        std::io::BufWriter::new(std::fs::File::create(&path)?),
        texture.width(),
        texture.height(),
    );
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()?.write_image_data(&raw)?;
    Ok(())
}

pub fn benchmark(
    g: &Gpu,
    r: &mut Renderer,
    t: &Terrain,
    s: &mut Scene,
    target: &Target,
    w: &World,
    n: usize,
) -> Result<()> {
    ensure!((60..=50000).contains(&n), "choose 60–50000 frames");
    if let Some(q) = r.timer.as_mut() {
        q.every = 1;
    }
    let (mut gpu, mut cpu, mut counts) = (Vec::new(), Vec::new(), Vec::new());
    let mut recent = 0;
    let mut start = Instant::now();
    for i in 0..n + 60 {
        if i == 60 {
            g.device.poll(w::Maintain::Wait);
            start = Instant::now();
        }
        let before = Instant::now();
        fly_valley(s, w, t, i.saturating_sub(60) as f32 / (n - 1) as f32);
        s.seconds = i as f32 / 60.;
        let mut enc = g.encoder();
        r.draw(g, t, s, target, &mut enc);
        r.submit(g, enc);
        if i >= 60 {
            cpu.push(before.elapsed().as_secs_f32() * 1000.);
            counts.push(r.selection.patches.len() as f32);
            if let Some((id, ms)) = r.latest() {
                if id != recent && i > 62 {
                    recent = id;
                    gpu.push(ms);
                }
            }
        }
        if i % 3 == 2 {
            g.device.poll(w::Maintain::Wait);
        }
    }
    g.device.poll(w::Maintain::Wait);
    println!(
        "{}x{} / {n} frames / {:.2} ms per offscreen frame (wall, batches of 3)",
        target.w,
        target.h,
        start.elapsed().as_secs_f64() * 1000. / n as f64
    );
    for (name, mut set) in [
        ("encode + submit ms", cpu),
        ("GPU pass ms", gpu),
        ("visible patches", counts),
    ] {
        set.sort_by(f32::total_cmp);
        let n = set.len();
        if n == 0 {
            println!("{name}: unavailable");
            continue;
        }
        println!(
            "{name} ({n} samples) p50 {:.3} p95 {:.3} max {:.3}",
            set[n / 2],
            set[n * 95 / 100],
            set[n - 1]
        );
    }
    Ok(())
}

/// Intervals between successful desktop frames, including overlay and surface
/// backpressure. This measures application pacing, not display scanout.
pub struct FlightReport {
    last: Instant,
    intervals: Vec<f32>,
    background: usize,
}

impl FlightReport {
    pub fn start() -> Self {
        Self {
            last: Instant::now(),
            intervals: Vec::with_capacity(5400),
            background: 0,
        }
    }

    pub fn observe(&mut self, focused: bool) {
        let now = Instant::now();
        self.intervals.push((now - self.last).as_secs_f32() * 1000.);
        self.last = now;
        self.background += usize::from(!focused);
    }

    pub fn finish(&mut self, target: &Target) {
        let samples = &mut self.intervals;
        samples.sort_unstable_by(f32::total_cmp);
        let n = samples.len();
        if n == 0 {
            return;
        }
        let fps = 1000. * n as f32 / samples.iter().sum::<f32>();
        println!(
            "{}x{} / {n} intervals / {fps:.2} fps / {} unfocused",
            target.w, target.h, self.background
        );
        println!("window frame interval ms p50 {:.3} p95 {:.3} p99 {:.3} max {:.3} / over 25 ms {} / over 50 ms {}",
            samples[n / 2], samples[n * 95 / 100], samples[n * 99 / 100], samples[n - 1],
            samples.iter().filter(|&&v| v > 25.).count(),
            samples.iter().filter(|&&v| v > 50.).count());
    }
}
