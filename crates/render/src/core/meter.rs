//! How bright the picture is, read back from the smallest bloom picture. It adds no pass, and never waits.
use glam::Vec3;
use std::sync::mpsc::{self, Receiver};
use wgpu as w;

/// Frames between one reading and the next.
const EVERY: u64 = 4;

enum Stage {
    Idle,
    Copied,
    Reading(Receiver<bool>),
}

pub struct Meter {
    /// The buffer, bytes in a row of it, and the size of the picture.
    paper: Option<(w::Buffer, u32, [u32; 2])>,
    stage: Stage,
    /// By how much the player's eye had brightened the picture that is being read.
    gain: f32,
    /// Light on the ground as an eye sees it that has not got used to anything.
    pub latest: Option<f32>,
}

impl Meter {
    pub fn new() -> Self {
        Self { paper: None, stage: Stage::Idle, gain: 1., latest: None }
    }

    /// Call it when the size of the picture has changed.
    pub fn resize(&mut self, d: &w::Device, size: [u32; 2]) {
        let row = (size[0] * 8).next_multiple_of(w::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = d.create_buffer(&w::BufferDescriptor {
            label: Some("light meter"),
            size: u64::from(row * size[1]),
            usage: w::BufferUsages::COPY_DST | w::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        self.paper = Some((buffer, row, size));
        self.stage = Stage::Idle;
    }

    /// Call it while the frame is recorded, after the bloom.
    pub fn copy(&mut self, d: &w::Device, enc: &mut w::CommandEncoder, from: &w::Texture, frame: u64, gain: f32) {
        let Some((buffer, row, size)) = &self.paper else { return };
        if let Stage::Reading(done) = &self.stage {
            let _ = d.poll(w::Maintain::Poll);
            let Ok(good) = done.try_recv() else { return };
            if good {
                let halves: Vec<half::f16> = bytemuck::pod_collect_to_vec(&buffer.slice(..).get_mapped_range());
                buffer.unmap();
                let texel = |x: u32, y: u32| {
                    let k = (y * row / 2 + x * 4) as usize;
                    Vec3::new(halves[k].to_f32(), halves[k + 1].to_f32(), halves[k + 2].to_f32())
                };
                self.latest = average(*size, texel).map(|v| v / self.gain);
            }
            self.stage = Stage::Idle;
        }
        if matches!(self.stage, Stage::Idle) && frame % EVERY == 0 {
            enc.copy_texture_to_buffer(
                from.as_image_copy(),
                w::TexelCopyBufferInfo {
                    buffer,
                    layout: w::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(*row), rows_per_image: None },
                },
                from.size(),
            );
            self.gain = gain.max(1e-3);
            self.stage = Stage::Copied;
        }
    }

    /// Call it once the frame has been submitted.
    pub fn submitted(&mut self) {
        if let (Stage::Copied, Some((buffer, ..))) = (&self.stage, &self.paper) {
            let (tx, rx) = mpsc::channel();
            buffer.slice(..).map_async(w::MapMode::Read, move |r| {
                let _ = tx.send(r.is_ok());
            });
            self.stage = Stage::Reading(rx);
        }
    }
}

/// The middle brightness of the lower part of a picture, where the ground is. Lamps and the sun hardly count, because it
/// is brightness as eyes judge it that is averaged.
fn average(size: [u32; 2], texel: impl Fn(u32, u32) -> Vec3) -> Option<f32> {
    let (mut sum, mut total) = (0., 0.);
    for y in 0..size[1] {
        let down = (y as f32 + 0.5) / size[1] as f32;
        let weight = ((down - 0.28) / 0.25).clamp(0., 1.);
        for x in 0..size[0] {
            let light = texel(x, y).dot(Vec3::new(0.2126, 0.7152, 0.0722));
            if light.is_finite() {
                sum += (light.max(0.) + 1e-4).ln() * weight;
                total += weight;
            }
        }
    }
    (total > 0.).then(|| (sum / total).exp())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_meter_reads_the_ground_and_not_the_sky_or_a_lamp() {
        let sky = |_, y| if y < 4 { Vec3::splat(9.) } else { Vec3::splat(0.2) };
        assert!((average([25, 16], sky).unwrap() - 0.2).abs() < 0.01);
        let lamp = |x, y| if (x, y) == (3, 12) { Vec3::splat(20.) } else { Vec3::splat(0.2) };
        assert!((average([25, 16], lamp).unwrap() - 0.2).abs() < 0.01);
        assert_eq!(average([2, 2], |_, _| Vec3::NAN), None);
    }
}
