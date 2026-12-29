//! Draws the picture and the panels over it, for the window and for tests.
use crate::panel::{Info, Panel};
use crate::stage::Stage;
use egui_wgpu::{Renderer, ScreenDescriptor};
use render::Gpu;
use std::time::Instant;
use wgpu as w;

pub struct Overlay {
    pub ctx: egui::Context,
    pub panel: Panel,
    painter: Renderer,
}

impl Overlay {
    pub fn new(gpu: &Gpu, format: w::TextureFormat, stage: &Stage) -> Self {
        let ctx = egui::Context::default();
        let panel = Panel::new(&ctx, &stage.drive.land);
        Self { ctx, panel, painter: Renderer::new(&gpu.device, format, None, 1, false) }
    }

    /// One frame. `raw` is what the hands did since the last one.
    pub fn frame(&mut self, gpu: &Gpu, stage: &mut Stage, raw: egui::RawInput, view: &w::TextureView, info: &Info) -> egui::PlatformOutput {
        let output = self.ctx.run(raw, |ctx| self.panel.show(ctx, stage, info));
        stage.renderer.core.settings.scale = self.panel.resolution.scale(info.size[1]);
        let begun = Instant::now();
        stage.stand_aside(self.panel.paused(), info.dt.min(0.1).into());
        // Nothing but the view itself moves behind the menu, nor before it is back at the truck.
        let dt = if self.panel.paused() || stage.aside().is_some() { 0. } else { info.dt.min(0.1) };
        stage.draw(view, info.size, dt.into());
        self.panel.encode_ms = begun.elapsed().as_secs_f32() * 1000.;

        let screen = ScreenDescriptor { size_in_pixels: info.size, pixels_per_point: output.pixels_per_point };
        let jobs = self.ctx.tessellate(output.shapes, output.pixels_per_point);
        for (id, delta) in &output.textures_delta.set {
            self.painter.update_texture(&gpu.device, &gpu.queue, *id, delta);
        }
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        let mut lists = self.painter.update_buffers(&gpu.device, &gpu.queue, &mut enc, &jobs, &screen);
        {
            let pass = enc.begin_render_pass(&w::RenderPassDescriptor {
                label: Some("panels"),
                color_attachments: &[Some(w::RenderPassColorAttachment { view, resolve_target: None, ops: w::Operations { load: w::LoadOp::Load, store: w::StoreOp::Store } })],
                ..Default::default()
            });
            self.painter.render(&mut pass.forget_lifetime(), &jobs, &screen);
        }
        lists.push(enc.finish());
        gpu.queue.submit(lists);
        for id in &output.textures_delta.free {
            self.painter.free_texture(id);
        }
        output.platform_output
    }
}
