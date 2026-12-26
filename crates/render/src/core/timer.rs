//! How long each pass takes on the graphics card. One reading at a time, and never a wait.
use super::Gpu;
use std::sync::mpsc::{self, Receiver};
use wgpu as w;

/// Passes that are told apart.
pub const PASSES: [&str; 6] = ["cull", "shadows", "clouds", "scene", "bloom", "finish"];
pub const CULL: usize = 0;
pub const SHADOWS: usize = 1;
pub const CLOUDS: usize = 2;
pub const SCENE: usize = 3;
pub const BLOOM: usize = 4;
pub const FINISH: usize = 5;
const COUNT: u32 = PASSES.len() as u32 * 2;

/// Milliseconds in one frame. A pass counts from its first corner to its last pixel. The card works on the corners of
/// one pass while it still paints another, so passes overlap, and only `total` says what the whole frame took.
#[derive(Clone, Copy, Debug, Default)]
pub struct PassTimes {
    pub frame: u64,
    pub passes: [f32; PASSES.len()],
    pub total: f32,
}

enum Stage {
    Idle,
    Measuring,
    /// Metal may still show older counters in the command buffer that writes new ones, so reading waits for its end.
    Drawn(Receiver<()>),
    /// The copy is in the frame that is being recorded.
    Copied,
    Reading(Receiver<bool>),
}

pub struct Timer {
    query: w::QuerySet,
    resolve: w::Buffer,
    staging: w::Buffer,
    stage: Stage,
    used: [bool; PASSES.len()],
    frame: u64,
    period: f32,
    /// End of the last frame that was read. A pass with nothing to do keeps its older stamps.
    seen: u64,
    pub every: u64,
    pub latest: Option<PassTimes>,
}

impl Timer {
    pub fn new(g: &Gpu) -> Option<Self> {
        let d = &g.device;
        if !d.features().contains(w::Features::TIMESTAMP_QUERY) {
            return None;
        }
        let buffer = |usage| {
            d.create_buffer(&w::BufferDescriptor {
                label: Some("pass times"),
                size: COUNT as u64 * 8,
                usage,
                mapped_at_creation: false,
            })
        };
        Some(Self {
            query: d.create_query_set(&w::QuerySetDescriptor {
                label: Some("pass times"),
                ty: w::QueryType::Timestamp,
                count: COUNT,
            }),
            resolve: buffer(w::BufferUsages::QUERY_RESOLVE | w::BufferUsages::COPY_SRC),
            staging: buffer(w::BufferUsages::COPY_DST | w::BufferUsages::MAP_READ),
            stage: Stage::Idle,
            used: [false; PASSES.len()],
            frame: 0,
            period: g.queue.get_timestamp_period(),
            seen: 0,
            every: 6,
            latest: None,
        })
    }

    /// Call it before the first pass of a frame.
    pub fn begin(&mut self, device: &w::Device, frame: u64, enc: &mut w::CommandEncoder) {
        match &self.stage {
            Stage::Reading(done) => {
                let _ = device.poll(w::Maintain::Poll);
                if let Ok(good) = done.try_recv() {
                    if good {
                        self.latest = Some(self.read());
                        self.staging.unmap();
                    }
                    self.stage = Stage::Idle;
                }
            }
            Stage::Drawn(done) => {
                let _ = device.poll(w::Maintain::Poll);
                if done.try_recv().is_ok() {
                    enc.resolve_query_set(&self.query, 0..COUNT, &self.resolve, 0);
                    enc.copy_buffer_to_buffer(
                        &self.resolve,
                        0,
                        &self.staging,
                        0,
                        COUNT as u64 * 8,
                    );
                    self.stage = Stage::Copied;
                }
                return;
            }
            _ => {}
        }
        if matches!(self.stage, Stage::Idle) && frame % self.every == 0 {
            self.stage = Stage::Measuring;
            self.used = [false; PASSES.len()];
            self.frame = frame;
        }
    }

    fn read(&mut self) -> PassTimes {
        let data = self.staging.slice(..).get_mapped_range();
        let stamps: &[u64] = bytemuck::cast_slice(&data);
        let mut out = PassTimes {
            frame: self.frame,
            ..Default::default()
        };
        let (mut first, mut last) = (u64::MAX, 0);
        for (i, used) in self.used.iter().enumerate() {
            let (a, b) = (stamps[i * 2], stamps[i * 2 + 1]);
            if *used && b > a && a >= self.seen {
                out.passes[i] = (b - a) as f32 * self.period / 1e6;
                first = first.min(a);
                last = last.max(b);
            }
        }
        if last > first {
            self.seen = last;
            out.total = (last - first) as f32 * self.period / 1e6;
        }
        out
    }

    /// Slots for the start and end of a pass. A pass that is made of several gives `first` and `last`.
    pub fn stamp(
        &mut self,
        pass: usize,
        first: bool,
        last: bool,
    ) -> Option<w::RenderPassTimestampWrites<'_>> {
        if !matches!(self.stage, Stage::Measuring) || !(first || last) {
            return None;
        }
        self.used[pass] = true;
        let i = pass as u32 * 2;
        Some(w::RenderPassTimestampWrites {
            query_set: &self.query,
            beginning_of_pass_write_index: first.then_some(i),
            end_of_pass_write_index: last.then_some(i + 1),
        })
    }

    /// Call it once the frame has been submitted.
    pub fn submitted(&mut self, queue: &w::Queue) {
        match &self.stage {
            Stage::Measuring => {
                let (tx, rx) = mpsc::channel();
                queue.on_submitted_work_done(move || {
                    let _ = tx.send(());
                });
                self.stage = Stage::Drawn(rx);
            }
            Stage::Copied => {
                let (tx, rx) = mpsc::channel();
                self.staging
                    .slice(..)
                    .map_async(w::MapMode::Read, move |r| {
                        let _ = tx.send(r.is_ok());
                    });
                self.stage = Stage::Reading(rx);
            }
            _ => {}
        }
    }
}
