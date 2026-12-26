use super::{Resolution, Scene, Terrain, World};
use egui::{self as e, pos2, vec2, Align2, Color32 as C, Key as K, RichText as R};
use glam::{Vec2, Vec3, Vec3Swizzles};
use switchback_native::scene::{Camera, View};
use switchback_native::terrain::Atlas;
const INK: C = C::from_rgb(19, 30, 35);
const TEXT: C = C::from_rgb(244, 239, 217);
const GOLD: C = C::from_rgb(255, 196, 107);
const DIM: C = C::from_rgb(159, 190, 187);
const MINT: C = C::from_rgb(105, 213, 181);
const SPOTS: [&str; 8] = [
    "Manali",
    "Rohtang La",
    "Kullu",
    "Malana",
    "Kaza",
    "Jalori Pass",
    "Chandratal",
    "Delhi",
];

pub struct Info<'a> {
    pub texture: e::TextureId,
    pub dt: f32,
    pub chip: &'a str,
    pub size: (u32, u32),
    pub gpu: Option<(u64, f32)>,
    pub patches: usize,
    pub culled: usize,
}
pub struct Panel {
    pub(super) resolution: Resolution,
    pub encode_ms: f32,
    inspector: bool,
    atlas: bool,
    stats: bool,
    hidden: bool,
    search: String,
    chart: e::TextureHandle,
    pub(super) flight: Option<f32>,
    bookmark: Option<Scene>,
    mean: f32,
    elapsed: f32,
    samples: u32,
    frames: [f32; 120],
    idx: usize,
}
fn tag(label: &str) -> R {
    R::new(label).color(GOLD).monospace().size(12.)
}
fn small(label: &str) -> R {
    R::new(label).size(12.).color(DIM)
}
fn glass() -> e::Frame {
    e::Frame::new()
        .fill(C::from_rgba_unmultiplied(14, 26, 31, 233))
        .inner_margin(13)
        .corner_radius(10)
        .stroke(e::Stroke::new(1., C::from_white_alpha(26)))
}
fn button(ui: &mut e::Ui, name: &str, on: bool) -> bool {
    ui.add(
        e::Button::new(R::new(name).size(13.).color(if on { INK } else { TEXT }))
            .fill(if on { GOLD } else { C::from_rgb(44, 63, 69) })
            .corner_radius(6.),
    )
    .clicked()
}
impl Panel {
    pub fn new(ctx: &e::Context, w: &World, t: &Terrain, a: &Atlas) -> Self {
        ctx.style_mut(|s| {
            s.visuals = e::Visuals::dark();
            s.visuals.window_fill = INK;
            s.visuals.override_text_color = Some(TEXT);
            s.visuals.selection.bg_fill = C::from_rgb(50, 103, 95);
            s.visuals.widgets.active.bg_fill = GOLD;
            s.spacing.item_spacing = vec2(7., 8.);
            s.spacing.button_padding = vec2(10., 6.);
            s.spacing.slider_width = 128.;
            s.animation_time = 0.10;
        });
        let chart = ctx.load_texture("Relief map", chart(w, t, a), Default::default());
        Self {
            resolution: Resolution::Standard,
            encode_ms: 0.,
            inspector: false,
            atlas: false,
            stats: false,
            hidden: false,
            search: String::new(),
            chart,
            flight: None,
            bookmark: None,
            mean: 0.,
            elapsed: 0.,
            samples: 0,
            frames: [0.; 120],
            idx: 0,
        }
    }
    pub fn show(&mut self, ctx: &e::Context, w: &World, t: &Terrain, s: &mut Scene, info: &Info) {
        let dt = info.dt.min(0.08);
        self.elapsed += info.dt;
        self.samples += 1;
        if self.elapsed >= 0.45 {
            self.mean = self.elapsed / self.samples as f32;
            self.elapsed = 0.;
            self.samples = 0;
        }
        self.frames[self.idx % 120] = info.dt * 1000.;
        self.idx = self.idx.wrapping_add(1);
        s.seconds += dt * s.wind;
        self.input(ctx, w, t, s, dt);
        if let Some(u) = &mut self.flight {
            *u = (*u + dt / 85.).min(1.);
            switchback_native::scene::fly_valley(s, w, t, *u);
            if *u >= 1. {
                self.flight = None;
            }
        }
        let rect = ctx.screen_rect();
        let painter = ctx.layer_painter(e::LayerId::background());
        let size = vec2(info.size.0 as f32, info.size.1 as f32);
        let scale = (rect.width() / size.x).min(rect.height() / size.y);
        painter.rect_filled(rect, 0., C::BLACK);
        painter.image(
            info.texture,
            e::Rect::from_center_size(rect.center(), size * scale),
            e::Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
            C::WHITE,
        );
        if self.hidden {
            return;
        }
        let at = s.camera.pos.xz();
        let nearest = w
            .places
            .iter()
            .min_by(|a, b| {
                a.at.distance_squared(at)
                    .total_cmp(&b.at.distance_squared(at))
            })
            .unwrap();
        e::Area::new("title".into())
            .movable(false)
            .anchor(Align2::LEFT_TOP, [18., 18.])
            .show(ctx, |ui| {
                glass().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(tag("SWITCHBACK   /   02"));
                        ui.separator();
                        ui.label(
                            R::new(if at.distance(nearest.at) > 5000. {
                                "Himachal"
                            } else {
                                &nearest.name
                            })
                            .size(18.)
                            .strong(),
                        );
                        ui.label(small(&format!(
                            "  {:02}:{:02}",
                            (s.hour * 60.).round() as u32 / 60,
                            (s.hour * 60.).round() as u32 % 60
                        )));
                    });
                });
            });
        e::Area::new("navigation".into())
            .movable(false)
            .anchor(Align2::RIGHT_TOP, [-18., 18.])
            .show(ctx, |ui| {
                glass().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if button(ui, "Map   M", self.atlas) {
                            self.atlas = !self.atlas;
                        }
                        if button(ui, "Light   L", self.inspector) {
                            self.inspector = !self.inspector;
                        }
                        if button(
                            ui,
                            if self.flight.is_some() {
                                "Stop   F"
                            } else {
                                "Flight   F"
                            },
                            self.flight.is_some(),
                        ) {
                            self.toggle_flight();
                        }
                        if button(ui, "Stats   I", self.stats) {
                            self.stats = !self.stats;
                        }
                    });
                });
            });
        if !self.atlas {
            e::Area::new("guide".into())
                .movable(false)
                .anchor(Align2::LEFT_BOTTOM, [18., -17.])
                .show(ctx, |ui| {
                    glass().show(ui, |ui| {
                        ui.horizontal(|ui| self.guide(ui, s.camera, t.height(at)));
                    });
                });
        }
        if self.inspector && !self.atlas {
            self.lighting(ctx, s, t);
        }
        if self.stats && !self.atlas {
            self.diagnostics(ctx, s, info);
        }
        if self.atlas {
            self.places(ctx, w, t, s);
        }
    }
    fn guide(&self, ui: &mut e::Ui, camera: Camera, ground: f32) {
        let height = camera.pos.y - ground;
        ui.label(R::new(format!("{height:.0} m")).color(MINT).monospace());
        ui.label(small("above ground"));
        ui.separator();
        if let Some(u) = self.flight {
            ui.label(tag(&format!("KULLU  →  MANALI   {:.0}%", u * 100.)));
        } else {
            ui.label(small(
                "Drag to look    WASD fly    Q / E height    Shift boost    Scroll speed",
            ));
            ui.label(tag(&format!("{:.0} m/s", camera.speed)));
        }
        ui.separator();
        ui.label(small("H hide"));
    }
    fn toggle_flight(&mut self) {
        self.flight = if self.flight.is_some() {
            None
        } else {
            Some(0.)
        };
    }
    fn input(&mut self, ctx: &e::Context, w: &World, t: &Terrain, s: &mut Scene, dt: f32) {
        if ctx.input(|i| i.key_pressed(K::Escape)) {
            if self.hidden {
                self.hidden = false;
            } else {
                self.atlas = false;
                self.inspector = false;
                self.stats = false;
                self.flight = None;
            }
            ctx.memory_mut(|m| m.stop_text_input());
        }
        if ctx.wants_keyboard_input() {
            return;
        }
        let over_ui = ctx.is_pointer_over_area();
        ctx.input(|i| {
            let key = |k| i.key_pressed(k);
            if key(K::P) {
                self.resolution = if self.resolution == Resolution::FullHd {
                    Resolution::Standard
                } else {
                    Resolution::FullHd
                };
            }
            if key(K::H) {
                self.hidden = !self.hidden;
            }
            if key(K::M) {
                self.atlas = !self.atlas;
                self.hidden = false;
            }
            if key(K::F2) || key(K::L) {
                self.inspector = !self.inspector;
                self.hidden = false;
            }
            if key(K::F1) || key(K::I) {
                self.stats = !self.stats;
                self.hidden = false;
            }
            if key(K::F3) {
                s.view = if s.view == View::Wire {
                    View::Landscape
                } else {
                    View::Wire
                };
            }
            if key(K::F4) {
                s.view = if s.view == View::Levels {
                    View::Landscape
                } else {
                    View::Levels
                };
            }
            if key(K::F) {
                self.toggle_flight();
                self.atlas = false;
            }
            if key(K::B) {
                self.bookmark = Some(s.clone());
            }
            if key(K::R) {
                if let Some(b) = &self.bookmark {
                    *s = b.clone();
                    self.flight = None;
                }
            }
            if key(K::Num9) {
                s.river(t);
                self.flight = None;
                self.atlas = false;
            }
            if key(K::Home) || key(K::O) {
                s.aerial(t);
                self.flight = None;
            }
            for (j, k) in [
                K::Num1,
                K::Num2,
                K::Num3,
                K::Num4,
                K::Num5,
                K::Num6,
                K::Num7,
                K::Num8,
            ]
            .iter()
            .enumerate()
            {
                if key(*k) {
                    if let Some(id) = w.find(SPOTS[j]) {
                        self.go(w, t, s, id);
                    }
                }
            }
            let axis = |a, b| i.key_down(a) as i32 as f32 - i.key_down(b) as i32 as f32;
            let movement = Vec3::new(axis(K::D, K::A), axis(K::E, K::Q), axis(K::W, K::S));
            let drag = if !over_ui && i.pointer.primary_down() {
                i.pointer.delta()
            } else {
                e::Vec2::ZERO
            };
            let yaw = axis(K::ArrowRight, K::ArrowLeft) * dt * 1.3 + drag.x * 0.004;
            let pitch = axis(K::ArrowUp, K::ArrowDown) * dt * 1.1 - drag.y * 0.004;
            let c = &mut s.camera;
            if !over_ui {
                c.speed = (c.speed * (i.smooth_scroll_delta.y * 0.006).exp()).clamp(3., 1800.);
            }
            if movement != Vec3::ZERO || yaw != 0. || pitch != 0. {
                self.flight = None;
                c.yaw += yaw;
                c.pitch += pitch;
                c.constrain(t);
                c.fly(
                    movement.normalize_or_zero(),
                    dt * if i.modifiers.shift { 5. } else { 1. },
                    t,
                );
            }
        });
    }
    fn go(&mut self, w: &World, t: &Terrain, s: &mut Scene, id: usize) {
        self.flight = None;
        s.visit(w, t, id);
        s.camera.fov = 57.;
        self.atlas = false;
    }
    fn places(&mut self, ctx: &e::Context, w: &World, t: &Terrain, s: &mut Scene) {
        e::Window::new("Explore Himachal")
            .frame(glass())
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0., 0.])
            .show(ctx, |ui| {
                let h = (ctx.screen_rect().height() - 266.).clamp(245., 490.);
                ui.horizontal_top(|ui| {
                    let size = vec2(h * t.extent().x / t.extent().y, h);
                    let response =
                        ui.add(e::Image::new((self.chart.id(), size)).sense(e::Sense::click()));
                    let rect = response.rect;
                    let to_screen = |at: Vec2| {
                        let uv = (at - t.origin) / t.extent();
                        rect.min + vec2(uv.x, uv.y) * size
                    };
                    let paint = ui.painter();
                    for name in [
                        "Kaza",
                        "Manali",
                        "Delhi",
                        "Shimla",
                        "Chandigarh",
                        "Kullu",
                        "Keylong",
                        "Aut",
                    ] {
                        if let Some(i) = w.find(name) {
                            let p = to_screen(w.places[i].at);
                            paint.circle_filled(p, 2.3, GOLD);
                            let align = if p.x < rect.center().x + 25. {
                                Align2::LEFT_CENTER
                            } else {
                                Align2::RIGHT_CENTER
                            };
                            let p = p + vec2(
                                if align == Align2::LEFT_CENTER {
                                    5.
                                } else {
                                    -5.
                                },
                                0.,
                            );
                            paint.text(
                                p + vec2(1., 1.),
                                align,
                                name,
                                e::FontId::proportional(11.),
                                C::BLACK,
                            );
                            paint.text(p, align, name, e::FontId::proportional(11.), TEXT);
                        }
                    }
                    let here = to_screen(s.camera.pos.xz());
                    paint.circle_stroke(here, 6., (2., MINT));
                    let facing = vec2(s.camera.yaw.sin(), -s.camera.yaw.cos());
                    paint.line_segment([here, here + facing * 16.], (2., MINT));
                    if let Some(p) = response.interact_pointer_pos() {
                        let v = (p - rect.min) / size;
                        self.flight = None;
                        s.jump(t, t.origin + t.extent() * Vec2::new(v.x, v.y));
                        self.atlas = false;
                    }
                    ui.vertical(|ui| {
                        ui.set_width(235.);
                        ui.label(tag(&format!("{} DESTINATIONS", w.places.len())));
                        ui.add(
                            e::TextEdit::singleline(&mut self.search)
                                .hint_text("Search by name")
                                .desired_width(229.),
                        );
                        let query = self.search.trim().to_lowercase();
                        e::ScrollArea::vertical()
                            .max_height(h - 110.)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                for (id, p) in w.places.iter().enumerate() {
                                    if !query.is_empty() && !p.name.to_lowercase().contains(&query)
                                    {
                                        continue;
                                    }
                                    if ui
                                        .selectable_label(
                                            s.place == id,
                                            format!("{}   ·   {}", p.name, p.kind),
                                        )
                                        .clicked()
                                    {
                                        self.go(w, t, s, id);
                                    }
                                }
                            });
                        ui.horizontal(|ui| {
                            if button(ui, "Overview", false) {
                                self.flight = None;
                                s.aerial(t);
                                self.atlas = false;
                            }
                            if button(ui, "Close", false) {
                                self.atlas = false;
                            }
                        });
                    });
                });
                ui.label(small(
                    "Click anywhere to fly there   /   Roads © OpenStreetMap contributors",
                ));
                ui.label(small(
                    "Copernicus DEM · DLR / Airbus / EU / ESA    Land cover · ESA WorldCover 2021",
                ));
            });
    }
    fn lighting(&mut self, ctx: &e::Context, s: &mut Scene, t: &Terrain) {
        e::Window::new("Landscape")
            .anchor(Align2::RIGHT_TOP, [-18., 92.])
            .frame(glass())
            .resizable(false)
            .show(ctx, |ui| {
                ui.set_width(266.);
                e::ScrollArea::vertical()
                    .max_height(ctx.screen_rect().height() - 202.)
                    .show(ui, |ui| {
                        ui.label(tag("LIGHT & AIR"));
                        ui.horizontal(|ui| {
                            use switchback_native::scene::Weather::*;
                            for (name, weather) in [
                                ("Clear", Clear),
                                ("Valley", Valley),
                                ("Mist", Mist),
                                ("Winter", Winter),
                            ] {
                                if button(ui, name, false) {
                                    s.weather(weather);
                                }
                            }
                        });
                        ui.horizontal(|ui| {
                            for (name, hour) in
                                [("Dawn", 6.5), ("Noon", 12.), ("Dusk", 17.6), ("Night", 22.)]
                            {
                                if button(ui, name, (s.hour - hour).abs() < 0.025) {
                                    s.hour = hour;
                                }
                            }
                        });
                        ui.add(e::Slider::new(&mut s.hour, 0.0..=24.0).text("Hour"));
                        ui.add(e::Slider::new(&mut s.haze, 0.0..=3.).text("Haze"));
                        ui.add(e::Slider::new(&mut s.mist, 0.0..=1.).text("Valley fog"));
                        ui.add(e::Slider::new(&mut s.clouds, 0.0..=1.).text("Clouds"));
                        ui.add(e::Slider::new(&mut s.wind, 0.0..=6.).text("Drift"));
                        ui.add(e::Slider::new(&mut s.snow, 1200.0..=6600.).text("Snow m"));
                        ui.separator();
                        ui.label(tag("RENDERER"));
                        ui.horizontal_wrapped(|ui| {
                            for (v, name) in [
                                (View::Landscape, "Land"),
                                (View::Relief, "Relief"),
                                (View::Levels, "LOD"),
                                (View::Wire, "Wire"),
                            ] {
                                if button(ui, name, s.view == v) {
                                    s.view = v;
                                }
                            }
                        });
                        ui.checkbox(&mut s.trees, "Nearby conifers");
                        ui.add(e::Slider::new(&mut s.quality, 1.0..=1.6).text("Detail"));
                        ui.add(e::Slider::new(&mut s.camera.fov, 30.0..=92.).text("Lens °"));
                        ui.horizontal(|ui| {
                            for (name, preset) in [
                                ("720p", Resolution::Hd),
                                ("900p", Resolution::Standard),
                                ("Full HD", Resolution::FullHd),
                                ("Native", Resolution::Native),
                            ] {
                                if button(ui, name, self.resolution == preset) {
                                    self.resolution = preset;
                                }
                            }
                        });
                        ui.label(small("P   ·   Full HD locks 1920 × 1080 at 16:9."));
                        ui.horizontal(|ui| {
                            if button(ui, "Save view   B", false) {
                                self.bookmark = Some(s.clone());
                            }
                            if button(ui, "Recall   R", false) {
                                if let Some(b) = &self.bookmark {
                                    *s = b.clone();
                                    self.flight = None;
                                }
                            }
                        });
                        if button(ui, "Beas river    9", false) {
                            self.flight = None;
                            s.river(t);
                        }
                        if button(ui, "Whole map    O", false) {
                            self.flight = None;
                            s.aerial(t);
                        }
                    });
            });
    }
    fn diagnostics(&self, ctx: &e::Context, s: &Scene, info: &Info) {
        e::Window::new("Frame inspector")
            .default_pos(pos2(18., 96.))
            .frame(glass())
            .resizable(false)
            .show(ctx, |ui| {
                ui.label(tag(&format!("{}   /   METAL", info.chip.to_uppercase())));
                let fps = if self.mean > 0. { 1. / self.mean } else { 0. };
                ui.monospace(format!("{} × {}    {fps:.0} fps", info.size.0, info.size.1));
                self.frame_graph(ui);

                let mut sorted = self.frames;
                let n = self.idx.min(sorted.len());
                sorted[..n].sort_unstable_by(f32::total_cmp);
                let p95 = sorted[n * 95 / 100];
                let gpu = info
                    .gpu
                    .map(|(_, v)| format!("{v:.2} ms"))
                    .unwrap_or_else(|| "—".into());
                let grid = switchback_native::lod::GRID as usize;
                ui.monospace(format!(
                    "Frame mean   {:>7.2} ms\nFrame p95    {p95:>7.2} ms\n\
                     Scene GPU    {gpu:>10}\nCPU encode   {:>7.2} ms\n\
                     Drawn tiles  {:>7}\nCulled nodes {:>7}\nGround tris  {:>7}k",
                    self.mean * 1000.,
                    self.encode_ms,
                    info.patches,
                    info.culled,
                    info.patches * 2 * grid * grid / 1000
                ));
                ui.label(small("GPU excludes overlay and presentation."));
                let pos = s.camera.pos;
                ui.label(tag(&format!(
                    "X {:.0}     Y {:.0}     Z {:.0}",
                    pos.x, pos.y, pos.z
                )));
            });
    }

    fn frame_graph(&self, ui: &mut e::Ui) {
        let (rect, _) = ui.allocate_exact_size(vec2(237., 48.), e::Sense::hover());
        let painter = ui.painter();
        painter.rect_filled(rect, 4., C::from_rgb(10, 18, 24));
        for i in 0..self.frames.len() {
            let ms = self.frames[(self.idx + i) % self.frames.len()];
            let a = rect.left_bottom() + vec2(1. + i as f32 * 1.96, 0.);
            let colour = if ms < 19. { MINT } else { GOLD };
            painter.line_segment([a, a - vec2(0., ms.min(48.))], (1.25, colour));
        }
    }
}

fn chart(w: &World, t: &Terrain, a: &Atlas) -> e::ColorImage {
    let mut map = e::ColorImage::new([w.width, w.height], INK);
    for j in 0..w.height {
        for i in 0..w.width {
            let k = j * 4 * t.dims[0] + i * 4;
            let y = (t.heights[k] / 1170.).clamp(0., 1.);
            let sun = (a.light[k][0] as f32 * 0.004 - 0.5) * 0.4;
            let c = Vec3::new(29., 69., 67.).lerp(Vec3::new(210., 192., 154.), y * y)
                + Vec3::splat(sun * 220.);
            map[(i, j)] = if a.field[k][2].to_f32() > 0.25 {
                MINT
            } else {
                C::from_rgb(c.x as u8, c.y as u8, c.z as u8)
            };
        }
    }
    for road in &w.roads {
        for (&x, &z) in road.x.iter().zip(&road.z) {
            let p = ((Vec2::new(x, z) - w.origin) / 64.).round().as_uvec2();
            if p.x < w.width as u32 && p.y < w.height as u32 {
                map[(p.x as usize, p.y as usize)] = GOLD;
            }
        }
    }
    map
}
