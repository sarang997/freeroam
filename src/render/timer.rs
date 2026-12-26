use super::{w, Gpu};
use std::sync::mpsc::{self, Receiver};
/// One outstanding readback, skipped while busy. Never wait for the GPU in the viewer.
pub struct Timer {
    query: w::QuerySet,
    resolve: w::Buffer,
    staging: w::Buffer,
    finished: Option<Receiver<()>>,
    resolving: bool,
    pending: Option<Receiver<bool>>,
    pub latest: Option<(u64, f32)>,
    active: bool,
    tick: u64,
    pub every: u64,
}
impl Timer {
    pub fn new(g: &Gpu) -> Option<Self> {
        let d = &g.device;
        if !d.features().contains(w::Features::TIMESTAMP_QUERY) {
            return None;
        }
        let query = d.create_query_set(&w::QuerySetDescriptor {
            label: Some("scene time"),
            ty: w::QueryType::Timestamp,
            count: 2,
        });
        let make = |usage| {
            d.create_buffer(&w::BufferDescriptor {
                label: None,
                usage,
                size: 16,
                mapped_at_creation: false,
            })
        };
        Some(Self {
            query,
            resolve: make(w::BufferUsages::QUERY_RESOLVE | w::BufferUsages::COPY_SRC),
            staging: make(w::BufferUsages::COPY_DST | w::BufferUsages::MAP_READ),
            finished: None,
            resolving: false,
            pending: None,
            latest: None,
            active: false,
            tick: 0,
            every: 8,
        })
    }
    pub fn begin(&mut self, g: &Gpu) -> Option<w::RenderPassTimestampWrites<'_>> {
        if let Some(rx) = &self.pending {
            g.device.poll(w::Maintain::Poll);
            if let Ok(success) = rx.try_recv() {
                if success {
                    let data = self.staging.slice(..).get_mapped_range();
                    let stamp: &[u64] = bytemuck::cast_slice(&data);
                    if stamp[1] > stamp[0] {
                        let ms = (stamp[1] - stamp[0]) as f32 * g.queue.get_timestamp_period()
                            / 1_000_000.;
                        self.latest = Some((self.tick, ms));
                    }
                    drop(data);
                    self.staging.unmap();
                }
                self.pending = None;
            }
        }
        // Metal can still expose the previous end-of-fragment counter if it
        // is resolved in the same command buffer. Wait for completion via
        // a callback, then resolve on a later submission without blocking.
        self.resolving = false;
        if let Some(rx) = &self.finished {
            g.device.poll(w::Maintain::Poll);
            if rx.try_recv().is_ok() {
                self.finished = None;
                self.resolving = true;
            }
        }
        self.active = !self.resolving
            && self.finished.is_none()
            && self.pending.is_none()
            && self.tick % self.every == 0;
        self.tick += 1;
        self.active.then_some(w::RenderPassTimestampWrites {
            query_set: &self.query,
            beginning_of_pass_write_index: Some(0),
            end_of_pass_write_index: Some(1),
        })
    }
    pub fn resolve(&self, enc: &mut w::CommandEncoder) {
        if self.resolving {
            enc.resolve_query_set(&self.query, 0..2, &self.resolve, 0);
            enc.copy_buffer_to_buffer(&self.resolve, 0, &self.staging, 0, 16);
        }
    }
    pub fn read(&mut self, queue: &w::Queue) {
        if self.active {
            let (tx, rx) = mpsc::channel();
            queue.on_submitted_work_done(move || {
                let _ = tx.send(());
            });
            self.finished = Some(rx);
        }
        if self.resolving {
            let (tx, rx) = mpsc::channel();
            self.staging
                .slice(..)
                .map_async(w::MapMode::Read, move |r| {
                    let _ = tx.send(r.is_ok());
                });
            self.pending = Some(rx);
        }
    }
}
