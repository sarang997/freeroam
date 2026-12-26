//! Desktop shell. The simulation and the offscreen renderer never depend on a window.
mod panel;
use crate::{Gpu, Renderer, Scene, Target, Terrain, World};
use anyhow::{Context, Result};
use panel::Panel;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use switchback_native::terrain::Atlas;
use wgpu as w;
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    window::{Window, WindowId},
};

pub fn run(
    world: World,
    terrain: Terrain,
    scene: Scene,
    atlas: Atlas,
    full_hd: bool,
) -> Result<()> {
    let event_loop = EventLoop::new()?;
    let mut app = Viewer {
        world,
        terrain,
        scene,
        full_hd,
        uploads: Some(atlas),
        desktop: None,
        error: None,
        hidden: false,
        focused: true,
        next: Instant::now(),
    };
    event_loop.run_app(&mut app)?;
    if let Some(e) = app.error {
        return Err(e);
    }
    Ok(())
}
struct Viewer {
    world: World,
    terrain: Terrain,
    scene: Scene,
    full_hd: bool,
    uploads: Option<Atlas>,
    desktop: Option<Desktop>,
    error: Option<anyhow::Error>,
    hidden: bool,
    focused: bool,
    next: Instant,
}
impl ApplicationHandler for Viewer {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.desktop.is_some() {
            return;
        }
        let Some(uploads) = self.uploads.take() else {
            return;
        };
        match Desktop::new(
            event_loop,
            &self.world,
            &self.terrain,
            uploads,
            self.full_hd,
        ) {
            Ok(d) => self.desktop = Some(d),
            Err(e) => {
                self.error = Some(e);
                event_loop.exit();
            }
        }
    }
    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let Some(d) = &mut self.desktop else {
            return;
        };
        // Isolate the opt-in benchmark from incidental camera input.
        // Closing the window or pressing Escape still cancels the run.
        if d.profile {
            if matches!(&event, WindowEvent::KeyboardInput{event,..}
                if event.logical_key==winit::keyboard::NamedKey::Escape)
            {
                el.exit();
                return;
            }
        } else {
            let _ = d.input.on_window_event(&d.window, &event);
        }
        match event {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::Focused(f) => {
                self.focused = f;
                self.next = Instant::now();
            }
            WindowEvent::Occluded(b) => {
                self.hidden = b;
                self.next = Instant::now();
            }
            WindowEvent::Resized(_) => d.resize(),
            WindowEvent::RedrawRequested if !self.hidden => {
                if d.smoke.is_some() && d.frames == 180 {
                    eprintln!(
                        "Smoke: {} frames, last GPU reading {:?}, {}x{}",
                        d.frames,
                        d.renderer.latest(),
                        d.target.w,
                        d.target.h
                    );
                    el.exit();
                    return;
                }
                match d.frame(&self.world, &self.terrain, &mut self.scene) {
                    Err(w::SurfaceError::Lost | w::SurfaceError::Outdated) => d.resize(),
                    Err(w::SurfaceError::OutOfMemory) => {
                        self.error = Some(anyhow::anyhow!("GPU surface out of memory"));
                        el.exit();
                    }
                    Ok(()) if d.profile => {
                        if let Some(report) = &mut d.report {
                            report.observe(self.focused);
                            if d.panel.flight.is_none() {
                                report.finish(&d.target);
                                el.exit();
                            }
                        } else if d.frames >= 60 {
                            d.panel.flight = Some(0.);
                            d.report = Some(crate::lab::FlightReport::start());
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if self.hidden {
            el.set_control_flow(ControlFlow::Wait);
            return;
        }
        if let Some(d) = &self.desktop {
            let now = Instant::now();
            if now >= self.next {
                d.window.request_redraw();
                let interval =
                    Duration::from_secs_f64(1. / if self.focused || d.profile { 60. } else { 8. });
                self.next += interval;
                if self.next < now {
                    self.next = now + interval;
                }
            }
            el.set_control_flow(ControlFlow::WaitUntil(self.next));
        }
    }
}

struct Desktop {
    window: Arc<Window>,
    surface: w::Surface<'static>,
    config: w::SurfaceConfiguration,
    g: Gpu,
    renderer: Renderer,
    target: Target,
    input: egui_winit::State,
    ui: egui_wgpu::Renderer,
    texture: egui::TextureId,
    panel: Panel,
    last: Instant,
    smoke: Option<std::path::PathBuf>,
    frames: usize,
    profile: bool,
    report: Option<crate::lab::FlightReport>,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Resolution {
    Hd,
    Standard,
    FullHd,
    Native,
}
impl Resolution {
    fn size(self, width: u32, height: u32) -> (u32, u32) {
        let budget: f32 = match self {
            Self::FullHd => return (1920, 1080),
            Self::Native => return (width, height),
            Self::Standard => 1440000.,
            Self::Hd => 921600.,
        };
        let k = (budget / (width as f32 * height as f32)).sqrt().min(1.);
        (
            (width as f32 * k).round().max(1.) as u32,
            (height as f32 * k).round().max(1.) as u32,
        )
    }
}
impl Desktop {
    fn new(
        el: &ActiveEventLoop,
        world: &World,
        t: &Terrain,
        atlas: Atlas,
        full_hd: bool,
    ) -> Result<Self> {
        let window = Arc::new(
            el.create_window(
                Window::default_attributes()
                    .with_title("Switchback   /   Himalayan Atlas")
                    .with_inner_size(LogicalSize::new(1240, 760))
                    .with_min_inner_size(LogicalSize::new(800, 560)),
            )?,
        );
        let instance = crate::render::instance();
        let surface = instance.create_surface(window.clone())?;
        let g = Gpu::new(&instance, Some(&surface))?;
        let size = window.inner_size();
        let mut config = surface
            .get_default_config(&g.adapter, size.width.max(1), size.height.max(1))
            .context("Metal surface format")?;
        config.format = surface
            .get_capabilities(&g.adapter)
            .formats
            .into_iter()
            .find(|f| !f.is_srgb())
            .context("non-sRGB surface")?;
        config.present_mode = w::PresentMode::Fifo;
        let smoke = std::env::var_os("SWITCHBACK_SMOKE_DIR").map(std::path::PathBuf::from);
        if let Some(folder) = &smoke {
            std::fs::create_dir_all(folder)?;
            config.usage |= w::TextureUsages::COPY_SRC;
        }
        surface.configure(&g.device, &config);

        let ctx = egui::Context::default();
        let input = egui_winit::State::new(
            ctx.clone(),
            egui::ViewportId::ROOT,
            window.as_ref(),
            Some(window.scale_factor() as f32),
            None,
            None,
        );
        let mut ui = egui_wgpu::Renderer::new(&g.device, config.format, None, 1, false);
        let mut panel = Panel::new(&ctx, world, t, &atlas);
        let profile = smoke.is_none() && std::env::var_os("SWITCHBACK_PROFILE_FLIGHT").is_some();
        if profile {
            window.set_title("Switchback   /   Full valley benchmark   ·   Esc to cancel");
        }
        if full_hd {
            panel.resolution = Resolution::FullHd;
        }
        let renderer = Renderer::new(&g, atlas);
        let (w, h) = panel.resolution.size(config.width, config.height);
        let target = Target::new(&g.device, w, h);
        let texture =
            ui.register_native_texture(&g.device, &target.for_display(), w::FilterMode::Linear);

        Ok(Self {
            window,
            surface,
            config,
            g,
            renderer,
            target,
            input,
            ui,
            texture,
            panel,
            last: Instant::now(),
            profile,
            report: None,
            smoke,
            frames: 0,
        })
    }
    fn resize(&mut self) {
        let size = self.window.inner_size();
        if size.width == 0 || size.height == 0 {
            return;
        }
        self.config.width = size.width;
        self.config.height = size.height;
        self.surface.configure(&self.g.device, &self.config);
    }
    fn frame(
        &mut self,
        world: &World,
        t: &Terrain,
        scene: &mut Scene,
    ) -> Result<(), w::SurfaceError> {
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f32();
        self.last = now;
        let g = &self.g;
        let surface = self.surface.get_current_texture()?;
        let (w, h) = self
            .panel
            .resolution
            .size(self.config.width, self.config.height);
        if (w, h) != (self.target.w, self.target.h) {
            self.target = Target::new(&g.device, w, h);
            self.ui.update_egui_texture_from_wgpu_texture(
                &g.device,
                &self.target.for_display(),
                w::FilterMode::Linear,
                self.texture,
            );
        }
        let ctx = self.input.egui_ctx().clone();
        let mut raw = self.input.take_egui_input(&self.window);
        self.frames += 1;
        if self.smoke.is_some() {
            use egui::Key::*;
            for &(frame, key) in &[
                (15, M),
                (42, Escape),
                (43, I),
                (45, L),
                (70, F4),
                (85, F3),
                (100, F3),
                (130, P),
                (158, P),
                (165, Num9),
                (101, F),
            ] {
                if self.frames == frame || self.frames == frame + 1 {
                    raw.events.push(egui::Event::Key {
                        key,
                        physical_key: Some(key),
                        pressed: self.frames == frame,
                        repeat: false,
                        modifiers: Default::default(),
                    });
                }
            }
        }
        let info = panel::Info {
            texture: self.texture,
            dt,
            chip: &g.name,
            size: (w, h),
            gpu: self.renderer.latest(),
            patches: self.renderer.selection.patches.len(),
            culled: self.renderer.selection.culled,
        };
        let output = ctx.run(raw, |ctx| self.panel.show(ctx, world, t, scene, &info));
        self.input
            .handle_platform_output(&self.window, output.platform_output);
        let screen = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [self.config.width, self.config.height],
            pixels_per_point: output.pixels_per_point,
        };
        let jobs = ctx.tessellate(output.shapes, output.pixels_per_point);
        for (id, delta) in &output.textures_delta.set {
            self.ui.update_texture(&g.device, &g.queue, *id, delta);
        }
        let mut enc = g.encoder();
        let start = Instant::now();
        self.renderer.draw(g, t, scene, &self.target, &mut enc);
        self.panel.encode_ms = start.elapsed().as_secs_f32() * 1000.;
        let extra = self
            .ui
            .update_buffers(&g.device, &g.queue, &mut enc, &jobs, &screen);
        if !extra.is_empty() {
            g.queue.submit(extra);
        }
        let view = surface.texture.create_view(&Default::default());
        {
            let pass = enc.begin_render_pass(&w::RenderPassDescriptor {
                label: Some("native overlay"),
                color_attachments: &[Some(w::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: w::Operations {
                        load: w::LoadOp::Clear(w::Color::BLACK),
                        store: w::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            self.ui.render(&mut pass.forget_lifetime(), &jobs, &screen);
        }
        self.renderer.submit(g, enc);
        if let Some(path) = &self.smoke {
            if [10, 36, 67, 81, 97, 151, 175].contains(&self.frames) {
                if let Err(e) = crate::lab::save(
                    g,
                    &surface.texture,
                    path.join(format!("frame-{}.png", self.frames)),
                ) {
                    eprintln!("{e}");
                }
            }
        }
        surface.present();
        for id in &output.textures_delta.free {
            self.ui.free_texture(id);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::Resolution;
    #[test]
    fn full_hd_stays_exact_on_resize() {
        for (w, h) in [(2880, 1800), (800, 600), (2560, 1080)] {
            assert_eq!(Resolution::FullHd.size(w, h), (1920, 1080));
            assert_eq!(Resolution::Native.size(w, h), (w, h));
        }
        assert_eq!(Resolution::Standard.size(1920, 1080), (1600, 900));
    }
}
