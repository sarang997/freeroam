//! The window, its keys and its mouse.
use crate::input::{Action, Input};
use crate::choices::Choices;
use crate::overlay::Overlay;
use crate::panel::Info;
use crate::sound::Sound;
use crate::stage::{pilot, Stage};
use crate::{drive::Pilot, kept_in, Options};
use anyhow::{Context, Result};
use render::{Gpu, Settings};
use std::sync::Arc;
use std::time::Instant;
use wgpu as w;
use winit::application::ApplicationHandler;
use winit::event::{DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Fullscreen, Window, WindowId};

/// Radians to a pixel of the mouse, and the farthest that one message may turn the view.
const TURN: f32 = 0.0032;
const MOST: f64 = 160.;

struct Shown {
    window: Arc<Window>,
    surface: w::Surface<'static>,
    config: w::SurfaceConfiguration,
    gpu: Gpu,
    stage: Stage,
    overlay: Overlay,
    hands: egui_winit::State,
    pilot: Option<Pilot>,
    sound: Sound,
    /// What is in the file.
    kept: Choices,
    last: Instant,
    begun: Instant,
    /// Milliseconds between pictures and spent on each, while they are being counted.
    counted: Option<[Vec<f32>; 2]>,
    profile: Option<Profile>,
}

// Bounded, opt-in telemetry for long drives. No extra GPU readback or per-frame output
// in the frame loop. Reuse the inspector's asynchronous GPU samples.
#[derive(Default)]
struct Profile {
    elapsed: f64,
    count: u32,
    slow: u32,
    worst: f64,
    advance: f32,
    acquire: f32,
    encode: f32,
    gpu: f32,
    pending: usize,
}

impl Profile {
    fn record(&mut self, dt:f64, advance:f32, acquire:f32, encode:f32, stage:&Stage) {
        self.elapsed += dt;
        self.count += 1;
        self.slow += u32::from(dt > 0.020);
        self.worst = self.worst.max(dt * 1000.);
        self.advance = self.advance.max(advance);
        self.acquire = self.acquire.max(acquire);
        self.encode = self.encode.max(encode);
        self.pending = self.pending.max(stage.missing());
        if let Some(t) = stage.renderer.times() { self.gpu = self.gpu.max(t.total); }
        if self.elapsed >= 1. {
            let p = stage.drive.at();
            let (active, visible) = stage.vehicles();
            println!("drive x={:.0} z={:.0} fps={:.1} over20={} max_ms={:.2} advance_max={:.2} acquire_max={:.2} encode_max={:.2} gpu_sample_max={:.2} pending_max={} cars={active} visible={visible}",
                p.x, p.z, f64::from(self.count)/self.elapsed, self.slow, self.worst, self.advance,
                self.acquire, self.encode, self.gpu, self.pending);
            *self = Self::default();
        }
    }
}

struct App {
    options: Options,
    input: Input,
    looking: bool,
    shown: Option<Shown>,
    error: Option<anyhow::Error>,
}

pub fn run(options: Options) -> Result<()> {
    let events = EventLoop::new()?;
    events.set_control_flow(ControlFlow::Poll);
    let mut app = App { options, input: Input::default(), looking: false, shown: None, error: None };
    events.run_app(&mut app)?;
    app.error.map_or(Ok(()), Err)
}

impl Shown {
    fn new(events: &ActiveEventLoop, options: &Options) -> Result<Self> {
        let size = winit::dpi::LogicalSize::new(1440., 810.);
        let window = Arc::new(events.create_window(Window::default_attributes().with_title("Freeroam: making the valley…").with_inner_size(size))?);
        let instance = Gpu::instance();
        let surface = instance.create_surface(window.clone())?;
        let gpu = Gpu::new(&instance, Some(&surface))?;
        let size = window.inner_size();
        let mut config = surface.get_default_config(&gpu.adapter, size.width.max(1), size.height.max(1)).context("the window has no surface")?;
        config.format = surface.get_capabilities(&gpu.adapter).formats.into_iter().find(|f| !f.is_srgb()).context("the window has no plain format")?;
        config.present_mode = w::PresentMode::Fifo;
        config.desired_maximum_frame_latency = 2;
        surface.configure(&gpu.device, &config);
        let handle = Gpu { adapter: gpu.adapter.clone(), device: gpu.device.clone(), queue: gpu.queue.clone(), name: gpu.name.clone() };
        // The sounds are made while the land is.
        let sound = Sound::open();
        let mut stage = Stage::new(gpu, config.format, Settings::default(), &options.from, &options.to, options.hour)?;
        if options.winter_ridge { stage.winter_ridge(); }
        if let Some(which) = &options.dhaba {
            anyhow::ensure!(stage.dhaba(which), "there is no dhaba called {which}");
        }
        let pilot = if options.watch { pilot(&stage, &options.to, 14.) } else { None };
        stage.showers.pass = true;
        // Everybody sets off on a dry day. Showers may come after ten minutes.
        stage.showers.wave_off();
        // Other weather each time.
        stage.drive.weather.hours += std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0., |t| (t.as_secs() % 2400) as f64 * 0.1);
        if options.opening {
            stage.open();
        }
        window.set_title("Freeroam");
        let mut overlay = Overlay::new(&handle, config.format, &stage);
        let mut kept = Choices::load(&kept_in("choices.txt"));
        if let Some(volume) = options.volume {
            (kept.volume, kept.muted) = (volume, volume == 0.);
        }
        overlay.panel.choices = kept;
        stage.choose(kept.truck);
        let hands = egui_winit::State::new(overlay.ctx.clone(), egui::ViewportId::ROOT, window.as_ref(), Some(window.scale_factor() as f32), None, None);
        Ok(Self { window, surface, config, gpu: handle, stage, overlay, hands, pilot, sound, kept, last: Instant::now(), begun: Instant::now(), profile: options.profile.then(Profile::default), counted: (options.seconds > 0.).then(Default::default) })
    }

    fn fit(&mut self) {
        let size = self.window.inner_size();
        self.config.width = size.width.max(1);
        self.config.height = size.height.max(1);
        self.surface.configure(&self.gpu.device, &self.config);
    }

    fn report(&mut self) {
        let Some([between, spent]) = &mut self.counted else { return };
        for (name, times) in [("between pictures", between), ("working and waiting for one", spent)] {
            if times.is_empty() {
                continue;
            }
            times.sort_unstable_by(f32::total_cmp);
            let at = |share: f32| times[((times.len() - 1) as f32 * share) as usize];
            let late = times.iter().filter(|t| **t > 20.).count() as f32 / times.len() as f32 * 100.;
            let mean = times.iter().sum::<f32>() / times.len() as f32;
            println!("{name}: {} pictures, mean {mean:.2} ({:.1} a second), p50 {:.2}, p95 {:.2}, p99 {:.2} ms, {late:.1} % over 20 ms", times.len(), 1000. / mean, at(0.5), at(0.95), at(0.99));
        }
        let size = [self.config.width, self.config.height];
        println!("window {} x {}, picture scale {:.2}, sound {}", size[0], size[1], self.stage.renderer.core.settings.scale, if self.sound.playing() { "playing" } else { "off" });
    }

    fn frame(&mut self, input: &mut Input) -> Result<()> {
        let dt = self.last.elapsed().as_secs_f64();
        self.last = Instant::now();
        input.flying = self.stage.fly.is_some();
        // Touching the controls takes over from the test driver.
        if input.used {
            self.pilot = None;
        }
        let paused = self.overlay.panel.paused();
        if self.stage.opening.is_some() {
            // Nobody drives yet.
            input.clear();
            // Nor does anybody press the button of a run that is timed.
            if self.counted.is_some() && self.begun.elapsed().as_secs_f32() > 6. {
                self.stage.start();
            }
        }
        if paused {
            // A pedal that was held when the menu opened is not still down when it closes.
            input.clear();
        } else if self.stage.aside().is_none() {
            match &mut self.pilot {
                Some(p) if p.left() > 30. => self.stage.follow_road(p),
                _ => self.stage.advance(dt.min(0.25), input),
            }
        }
        let wish = input.wish(dt.min(0.1) as f32);
        if wish.go != glam::Vec3::ZERO || wish.yaw != 0. || wish.pitch != 0. {
            self.overlay.panel.flight = None;
        }
        self.stage.glide(wish, dt.min(0.1) as f32);
        let advance = self.profile.as_ref().map(|_| self.last.elapsed().as_secs_f32() * 1000.);
        let picture = match self.surface.get_current_texture() {
            Ok(p) => p,
            Err(w::SurfaceError::Outdated | w::SurfaceError::Lost) => {
                self.fit();
                return Ok(());
            }
            Err(w::SurfaceError::Timeout) => return Ok(()),
            Err(e) => return Err(e.into()),
        };
        let acquired = self.profile.as_ref().map(|_| self.last.elapsed().as_secs_f32() * 1000.);
        let view = picture.texture.create_view(&Default::default());
        let raw = self.hands.take_egui_input(&self.window);
        let moved = self.stage.moved;
        let info = Info { dt: dt as f32, chip: &self.gpu.name, size: [self.config.width, self.config.height], low_range: input.low_range };
        let output = self.overlay.frame(&self.gpu, &mut self.stage, raw, &view, &info);
        self.hands.handle_platform_output(&self.window, output);
        if self.stage.moved != moved {
            // Loading a new place takes a moment, which must not count as driving.
            (self.pilot, self.last) = (None, Instant::now());
            input.clear();
        }
        let choices = self.overlay.panel.choices;
        if paused || self.stage.aside().is_some() {
            self.sound.pause();
        } else {
            self.sound.update(&self.stage.scene(input.handbrake(), dt.min(0.1) as f32), choices.loud());
        }
        // A slider that is being dragged is only written down once it is let go.
        if choices != self.kept && !self.overlay.ctx.is_using_pointer() {
            self.kept = choices;
            choices.save(&kept_in("choices.txt"));
        }
        // The first pictures still fill caches.
        if let (Some([between, spent]), true) = (&mut self.counted, self.begun.elapsed().as_secs_f32() > 3.) {
            between.push(dt as f32 * 1000.);
            spent.push(self.last.elapsed().as_secs_f32() * 1000.);
        }
        if let (Some(profile), Some(a), Some(b)) = (&mut self.profile, advance, acquired) {
            if moved == self.stage.moved && self.begun.elapsed().as_secs_f32() > 3. {
                profile.record(dt, a, b - a, self.overlay.panel.encode_ms, &self.stage);
            }
        }
        self.window.pre_present_notify();
        picture.present();
        Ok(())
    }
}

impl App {
    fn key(&mut self, key: KeyCode, repeat: bool) {
        let Some(shown) = &mut self.shown else { return };
        let ctx = &shown.overlay.ctx;
        if ctx.wants_keyboard_input() {
            // Somebody types into the search field.
            if key == KeyCode::Escape {
                ctx.memory_mut(|m| m.stop_text_input());
                shown.overlay.panel.key(key, &mut shown.stage);
            }
            return;
        }
        if ctx.input(|i| i.modifiers.mac_cmd) {
            return;
        }
        if let (KeyCode::BracketLeft | KeyCode::BracketRight, false) = (key, shown.overlay.panel.paused() || shown.stage.opening.is_some()) {
            let by = if key == KeyCode::BracketLeft { -0.25 } else { 0.25 };
            shown.stage.hour = (shown.stage.hour + by).rem_euclid(24.);
            return;
        }
        if !repeat && shown.overlay.panel.key(key, &mut shown.stage) {
            return;
        }
        match self.input.press(key, repeat) {
            Some(action) if shown.stage.drive.cabin.work(action) => {}
            Some(Action::Camera) if !self.input.flying => shown.stage.camera.cycle(),
            Some(Action::Fly) => {
                self.input.clear();
                shown.overlay.panel.flight = None;
                self.input.flying = shown.stage.toggle_fly();
            }
            Some(Action::Fullscreen) => {
                let full = shown.window.fullscreen().is_none().then_some(Fullscreen::Borderless(None));
                shown.window.set_fullscreen(full);
            }
            _ => {}
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.shown.is_some() {
            return;
        }
        match Shown::new(events, &self.options) {
            Ok(shown) => self.shown = Some(shown),
            Err(e) => {
                self.error = Some(e);
                events.exit();
            }
        }
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        // The panels hear of everything but keys, which are theirs only while somebody types.
        let mut over = false;
        if let Some(shown) = &mut self.shown {
            let typing = shown.overlay.ctx.wants_keyboard_input();
            let pressed = matches!(&event, WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed);
            if typing || !pressed {
                let _ = shown.hands.on_window_event(&shown.window, &event);
            }
            over = shown.overlay.ctx.is_pointer_over_area();
        }
        match event {
            WindowEvent::CloseRequested => events.exit(),
            WindowEvent::Focused(false) => {
                self.input.clear();
                self.looking = false;
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(key) = event.physical_key {
                    match event.state {
                        ElementState::Pressed => self.key(key, event.repeat),
                        ElementState::Released => self.input.release(key),
                    }
                }
            }
            WindowEvent::MouseInput { state, button: MouseButton::Left | MouseButton::Right, .. } => self.looking = state == ElementState::Pressed && !over,
            WindowEvent::MouseWheel { delta, .. } if !over && self.shown.as_ref().is_some_and(|s| s.stage.opening.is_none()) => {
                let by = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y * 40.,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32,
                };
                if let Some(shown) = &mut self.shown {
                    let by = by.clamp(-120., 120.);
                    match &mut shown.stage.fly {
                        Some(f) => f.faster((by * 0.006).exp()),
                        None => shown.stage.camera.zoom_by((-by * 0.0012).exp()),
                    }
                }
            }
            WindowEvent::Resized(_) => {
                if let Some(shown) = &mut self.shown {
                    shown.fit();
                }
            }
            WindowEvent::RedrawRequested => {
                if let Some(shown) = &mut self.shown {
                    if let Err(e) = shown.frame(&mut self.input) {
                        self.error = Some(e);
                        events.exit();
                    }
                    if self.options.seconds > 0. && shown.begun.elapsed().as_secs_f32() > self.options.seconds {
                        shown.report();
                        events.exit();
                    }
                }
            }
            _ => {}
        }
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if let (DeviceEvent::MouseMotion { delta: (x, y) }, true, Some(shown)) = (event, self.looking, &mut self.shown) {
            if shown.overlay.panel.paused() || shown.stage.opening.is_some() {
                return;
            }
            shown.overlay.panel.flight = None;
            let (x, y) = (x.clamp(-MOST, MOST) as f32 * TURN, y.clamp(-MOST, MOST) as f32 * TURN);
            match &mut shown.stage.fly {
                Some(f) => f.turn(x, -y),
                None => shown.stage.camera.turn(-x, y),
            }
        }
    }

    fn about_to_wait(&mut self, _: &ActiveEventLoop) {
        if let Some(shown) = &self.shown {
            shown.window.request_redraw();
        }
    }
}
