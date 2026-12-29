//! Atlas's panels over the picture: title, buttons, guide, map, light and air, and the frame inspector.
mod fuel;
mod pause;
mod start;
use crate::cabin::{Cabin, Engine};
use crate::choices::Choices;
use crate::light::{self, Lighting, Nightly};
use crate::stage::{Bookmark, Sky, Stage, TRUCKS};
use egui::{self as e, pos2, vec2, Align2, Color32 as C, RichText as R};
use glam::DVec2;
use render::ground::Study;
use winit::keyboard::KeyCode;
use world::{Cover, Land};

const INK: C = C::from_rgb(19, 30, 35);
const TEXT: C = C::from_rgb(244, 239, 217);
const GOLD: C = C::from_rgb(255, 196, 107);
const DIM: C = C::from_rgb(159, 190, 187);
const MINT: C = C::from_rgb(105, 213, 181);
/// Seconds that the flight from Kullu to Manali takes.
const FLIGHT: f64 = 85.;
const FRAMES: usize = 120;

/// Lines that the picture has at most. The panels are always as sharp as the screen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Resolution {
    Hd,
    Standard,
    FullHd,
    Native,
}

impl Resolution {
    /// Lines drawn for each line of a window that is `height` pixels high.
    pub fn scale(self, height: u32) -> f32 {
        let lines = match self {
            Self::Hd => 720.,
            Self::Standard => 900.,
            Self::FullHd => 1080.,
            Self::Native => return 1.,
        };
        (lines / height.max(1) as f32).min(1.)
    }
}

pub struct Info<'a> {
    pub dt: f32,
    pub chip: &'a str,
    /// Pixels of the window.
    pub size: [u32; 2],
    pub low_range: bool,
}

pub struct Panel {
    pub resolution: Resolution,
    pub encode_ms: f32,
    light: bool,
    map: bool,
    stats: bool,
    hidden: bool,
    /// The menu that holds the game still, while it is open.
    pause: Option<pause::Page>,
    search: String,
    /// Whether a place on the map puts the truck there, rather than the free camera.
    driving: bool,
    /// Where the truck goes with the next picture, so that this one can say so.
    going: Option<(f64, f64, String)>,
    notice: Option<(String, f32)>,
    pub choices: Choices,
    chart: e::TextureHandle,
    /// How far the flight up the valley has come, from 0 to 1.
    pub flight: Option<f64>,
    bookmark: Option<Bookmark>,
    mean: f32,
    elapsed: f32,
    samples: u32,
    frames: [f32; FRAMES],
    count: usize,
}

fn tag(label: &str) -> R {
    R::new(label).color(GOLD).monospace().size(12.)
}
fn small(label: &str) -> R {
    R::new(label).size(12.).color(DIM)
}
fn glass() -> e::Frame {
    e::Frame::new().fill(C::from_rgba_unmultiplied(14, 26, 31, 233)).inner_margin(13).corner_radius(10).stroke(e::Stroke::new(1., C::from_white_alpha(26)))
}
/// The small lamps of a dashboard: indicators, dipped and high beam. Dark ones keep their place.
fn telltales(ui: &mut e::Ui, cabin: &Cabin) {
    const SIZE: f32 = 18.;
    let (area, _) = ui.allocate_exact_size(e::vec2(SIZE * 5.2, SIZE), e::Sense::hover());
    let paint = ui.painter();
    let shine = cabin.shining();
    let unlit = C::from_rgb(58, 74, 79);
    let mix = |to: C, k: f32| unlit.lerp_to_gamma(to, k.clamp(0., 1.));
    let middle = |x: f32| e::pos2(area.left() + SIZE * x, area.center().y);
    let green = C::from_rgb(84, 226, 120);
    for (x, way, k) in [(0.5, -1., shine.amber[0]), (4.7, 1., shine.amber[1])] {
        let c = middle(x);
        let at = |a: f32, b: f32| c + e::vec2(a * way, b);
        paint.add(e::Shape::convex_polygon(vec![at(7.5, 0.), at(0., -7.), at(0., 7.)], mix(green, k), e::Stroke::NONE));
        paint.rect_filled(e::Rect::from_two_pos(at(0.5, -3.), at(-6., 3.)), 0., mix(green, k));
    }
    // Rays of dipped beam fall, those of high beam run level.
    for (x, fall, k, colour) in [(1.95, 3.5, shine.low, green), (3.3, 0., shine.high, C::from_rgb(86, 158, 255))] {
        let (c, colour) = (middle(x), mix(colour, k));
        let bowl = (0..=10).map(|i| (i as f32 / 10. - 0.5) * std::f32::consts::PI).map(|a| c + e::vec2(1. + a.cos() * 7., a.sin() * 6.)).collect();
        paint.add(e::Shape::convex_polygon(bowl, colour, e::Stroke::NONE));
        for y in [-4.5, 0., 4.5] {
            paint.line_segment([c + e::vec2(-1.5, y - fall * 0.3), c + e::vec2(-8.5, y + fall * 0.7)], e::Stroke::new(1.6, colour));
        }
    }
}

fn button(ui: &mut e::Ui, name: &str, on: bool) -> bool {
    let r = ui.add(e::Button::new(R::new(name).size(13.).color(if on { INK } else { TEXT })).fill(if on { GOLD } else { C::from_rgb(44, 63, 69) }).corner_radius(6.));
    // Lets a test press it by its name.
    let window = ui.clip_rect();
    ui.data_mut(|d| {
        d.insert_temp(e::Id::new(name), r.rect);
        d.insert_temp(e::Id::new((name, "window")), window);
    });
    r.clicked()
}

fn slider(ui: &mut e::Ui, value: &mut f32, range: std::ops::RangeInclusive<f32>, name: &str) {
    let there = ui.add(e::Slider::new(value, range).text(name));
    // Lets a test press the first part of its rail.
    let rail = e::Rect::from_min_size(there.rect.min, vec2(50., there.rect.height()));
    let window = ui.clip_rect();
    ui.data_mut(|d| {
        d.insert_temp(e::Id::new(name), rail);
        d.insert_temp(e::Id::new((name, "window")), window);
    });
}

/// What people call the moon at an age from 0 to 1.
fn moon_name(phase: f32) -> &'static str {
    const NAMES: [&str; 8] = ["New moon", "Waxing crescent", "First quarter", "Waxing gibbous", "Full moon", "Waning gibbous", "Last quarter", "Waning crescent"];
    NAMES[(phase * 8. + 0.5) as usize % 8]
}

impl Panel {
    pub fn new(ctx: &e::Context, land: &Land) -> Self {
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
        Self {
            resolution: Resolution::Standard,
            encode_ms: 0.,
            light: false,
            map: false,
            stats: false,
            hidden: false,
            pause: None,
            search: String::new(),
            driving: true,
            going: None,
            notice: None,
            choices: Choices::default(),
            chart: ctx.load_texture("Relief map", chart(land), Default::default()),
            flight: None,
            bookmark: None,
            mean: 0.,
            elapsed: 0.,
            samples: 0,
            frames: [0.; FRAMES],
            count: 0,
        }
    }

    /// Takes a key that belongs to the panels or to the places on the map. Returns false for one that drives or flies.
    pub fn key(&mut self, key: KeyCode, stage: &mut Stage) -> bool {
        use KeyCode::*;
        const PLACES: [KeyCode; 8] = [Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8];
        if stage.opening.is_some() {
            match key {
                Enter | NumpadEnter | Space => stage.start(),
                KeyN => self.mute(),
                F11 => return false,
                _ => {}
            }
            return true;
        }
        if self.paused() {
            match key {
                Escape => self.back(),
                // The window still changes its size.
                F11 => return false,
                _ => {}
            }
            return true;
        }
        let study = |stage: &mut Stage, to| stage.study = if stage.study == to { Study::Land } else { to };
        match key {
            // Whatever is open closes first.
            Escape if self.map || self.light || self.stats || self.flight.is_some() => {
                (self.map, self.light, self.stats) = (false, false, false);
                self.flight = None;
            }
            Escape => self.halt(),
            KeyH => self.hidden = !self.hidden,
            KeyM => (self.map, self.hidden) = (!self.map, false),
            // While driving, L is the switch of the headlamps.
            KeyL if stage.fly.is_none() => return false,
            KeyL | F2 => (self.light, self.hidden) = (!self.light, false),
            KeyI | F1 => (self.stats, self.hidden) = (!self.stats, false),
            KeyP => self.resolution = if self.resolution == Resolution::FullHd { Resolution::Standard } else { Resolution::FullHd },
            F3 => study(stage, Study::Wire),
            F4 => study(stage, Study::Levels),
            KeyV => {
                self.toggle_flight();
                self.map = false;
            }
            KeyN => self.mute(),
            KeyB => self.bookmark = Some(stage.bookmark()),
            // While driving, R puts the truck back on the road.
            KeyR if stage.fly.is_some() => self.recall(stage),
            Digit0 => self.leave(|| stage.winter_ridge()),
            Digit9 => self.leave(|| stage.river()),
            F6 => self.leave(|| stage.bus_stop()),
            F7 => self.leave(|| {
                stage.bird_watch();
            }),
            F10 => self.leave(|| stage.next_station()),
            F9 => self.leave(|| {
                stage.next_dhaba();
            }),
            F8 => {
                stage.drive.slide();
            }
            KeyO | Home => self.leave(|| stage.overview()),
            _ => match PLACES.iter().position(|k| *k == key).and_then(|k| stage.spot(k)) {
                Some(place) => self.leave(|| {
                    stage.visit(place);
                }),
                None => return false,
            },
        }
        true
    }

    /// Goes somewhere else, which ends the flight and closes the map.
    fn leave(&mut self, go: impl FnOnce()) {
        self.flight = None;
        self.map = false;
        go();
    }

    fn recall(&mut self, stage: &mut Stage) {
        if let Some(b) = &self.bookmark {
            stage.recall(b);
            self.flight = None;
        }
    }

    fn mute(&mut self) {
        let c = &mut self.choices;
        c.muted = !c.muted;
        if !c.muted && c.volume == 0. {
            c.volume = 0.5;
        }
    }

    /// Takes the truck or the camera to a place on the map.
    fn travel(&mut self, stage: &mut Stage, x: f64, z: f64, place: Option<usize>) {
        if self.driving {
            let name = place.map_or("the road there".into(), |k| stage.drive.land.data.places[k].name.clone());
            self.leave(|| {});
            self.going = Some((x, z, name));
        } else {
            self.leave(|| match place {
                Some(place) => {
                    stage.visit(place);
                }
                None => stage.jump(x, z),
            });
        }
    }

    /// Says something in the middle of the picture for a while.
    fn say(&mut self, ctx: &e::Context, dt: f32) {
        let text = match (&self.going, &mut self.notice) {
            (Some((_, _, name)), _) => format!("Taking the truck to {name}…"),
            (None, Some((text, left))) => {
                *left -= dt;
                let text = text.clone();
                if *left <= 0. {
                    self.notice = None;
                }
                text
            }
            _ => return,
        };
        e::Area::new("notice".into()).anchor(Align2::CENTER_CENTER, [0., 0.]).show(ctx, |ui| glass().show(ui, |ui| ui.label(R::new(text).size(18.))));
    }

    fn toggle_flight(&mut self) {
        self.flight = if self.flight.is_some() { None } else { Some(0.) };
    }

    pub fn show(&mut self, ctx: &e::Context, stage: &mut Stage, info: &Info) {
        stage.lighting = self.choices.lighting;
        stage.nightly = self.choices.nightly;
        self.elapsed += info.dt;
        self.samples += 1;
        if self.elapsed >= 0.45 {
            self.mean = self.elapsed / self.samples as f32;
            (self.elapsed, self.samples) = (0., 0);
        }
        // The last picture said where to.
        if let Some((x, z, _)) = self.going.take() {
            if !stage.set_off(x, z) {
                self.notice = Some(("There is no road anywhere near that place".into(), 3.));
            }
        }
        self.frames[self.count % FRAMES] = info.dt * 1000.;
        self.count += 1;
        if let Some(u) = &mut self.flight {
            *u = (*u + f64::from(info.dt.min(0.08)) / FLIGHT).min(1.);
            stage.fly_valley(*u);
            if *u >= 1. {
                self.flight = None;
            }
        }
        if let Some(opening) = &stage.opening {
            if start::show(ctx, opening) {
                stage.start();
            }
            return;
        }
        self.say(ctx, info.dt);
        if self.pause.is_some() {
            self.menu(ctx, stage);
            return;
        }
        if stage.aside().is_some() {
            return;
        }
        // Somebody presses the pedal of a truck whose engine is off.
        if stage.fly.is_none() && stage.drive.flow.as_ref().is_none_or(|f| f.fuel.nearby.is_none()) && stage.drive.truck().fuel.litres > 0. && stage.drive.cabin.asked < 1.5 && stage.drive.cabin.engine == Engine::Off {
            e::Area::new("asleep".into()).anchor(Align2::CENTER_BOTTOM, [0., -96.]).show(ctx, |ui| glass().show(ui, |ui| ui.label("The engine is off. Press E to start it.")));
        }
        if stage.fly.is_none() && stage.drive.labours() {
            e::Area::new("labours".into()).anchor(Align2::CENTER_BOTTOM, [0., -96.]).show(ctx, |ui| glass().show(ui, |ui| ui.label("Steep ground. Press Z for low range 4x4.")));
        }
        if self.hidden {
            return;
        }
        if stage.fly.is_none() && !self.map { fuel::show(ctx,stage); }
        self.title(ctx, stage);
        self.navigation(ctx, stage);
        if self.map {
            self.places(ctx, stage);
            return;
        }
        e::Area::new("guide".into()).movable(false).anchor(Align2::LEFT_BOTTOM, [18., -17.]).show(ctx, |ui| {
            glass().show(ui, |ui| ui.horizontal(|ui| self.guide(ui, stage, info)));
        });
        if self.light {
            self.lighting(ctx, stage);
        }
        if self.stats {
            self.diagnostics(ctx, stage, info);
        }
    }

    fn eye(stage: &Stage) -> glam::DVec3 {
        stage.fly.as_ref().map_or(stage.camera.eye, |f| f.eye)
    }

    fn title(&self, ctx: &e::Context, stage: &Stage) {
        let eye = Self::eye(stage);
        let away = |p: &world::PlaceData| (p.x - eye.x).hypot(p.z - eye.z);
        let nearest = stage.drive.land.data.places.iter().min_by(|a, b| away(a).total_cmp(&away(b)));
        let name = nearest.filter(|p| away(p) < 5000.).map_or("Himachal", |p| &p.name);
        let minutes = (stage.hour * 60.).round() as u32 % 1440;
        e::Area::new("title".into()).movable(false).anchor(Align2::LEFT_TOP, [18., 18.]).show(ctx, |ui| {
            glass().show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(tag("FREEROAM"));
                    ui.separator();
                    ui.label(R::new(name).size(18.).strong());
                    ui.label(small(&format!("  {:02}:{:02}", minutes / 60, minutes % 60)));
                });
            });
        });
    }

    fn navigation(&mut self, ctx: &e::Context, stage: &mut Stage) {
        e::Area::new("navigation".into()).movable(false).anchor(Align2::RIGHT_TOP, [-18., 18.]).show(ctx, |ui| {
            glass().show(ui, |ui| {
                ui.horizontal(|ui| {
                    if button(ui, "Map   M", self.map) {
                        self.map = !self.map;
                    }
                    if button(ui, "Light   F2", self.light) {
                        self.light = !self.light;
                    }
                    if button(ui, if stage.fly.is_some() { "Truck   F" } else { "Fly   F" }, false) {
                        self.flight = None;
                        stage.toggle_fly();
                    }
                    if button(ui, if self.flight.is_some() { "Stop   V" } else { "Flight   V" }, self.flight.is_some()) {
                        self.toggle_flight();
                    }
                    if button(ui, if self.choices.muted { "Muted   N" } else { "Sound   N" }, false) {
                        self.mute();
                    }
                    if button(ui, "Stats   I", self.stats) {
                        self.stats = !self.stats;
                    }
                    if button(ui, "Menu   Esc", false) {
                        self.halt();
                    }
                });
            });
        });
    }

    fn guide(&self, ui: &mut e::Ui, stage: &Stage, info: &Info) {
        if let Some(fly) = &stage.fly {
            let height = fly.eye.y - stage.ground_at(fly.eye.x, fly.eye.z);
            ui.label(R::new(format!("{height:.0} m")).color(MINT).monospace());
            ui.label(small("above ground"));
            ui.separator();
            if let Some(u) = self.flight {
                ui.label(tag(&format!("KULLU  →  MANALI   {:.0}%", u * 100.)));
            } else {
                ui.label(small("Drag to look    WASD fly    Q / E height    Shift boost    Scroll speed    F truck"));
                ui.label(tag(&format!("{:.0} m/s", fly.speed)));
            }
        } else {
            let gear = match stage.drive.truck().current_gear() {
                g if g < 0 => "R".to_owned(),
                0 => "N".to_owned(),
                g => g.to_string(),
            };
            ui.label(R::new(format!("{:>3.0} km/h", stage.drive.speed().abs() * 3.6)).color(MINT).monospace().size(17.));
            let cabin = &stage.drive.cabin;
            match cabin.engine {
                Engine::Running => ui.label(tag(&format!("GEAR {gear}{}", if info.low_range { "  LOW" } else { "" }))),
                Engine::Cranking => ui.label(tag("STARTING")),
                Engine::Off => ui.label(tag("ENGINE OFF")),
            };
            let tank = &stage.drive.truck().fuel;
            ui.label(R::new(format!("{:.1} L", tank.litres)).monospace().color(if tank.share()<0.15 { GOLD } else { TEXT }))
                .on_hover_text(format!("{}   {:.0}% of {:.0} L", tank.grade.name(), tank.share()*100., tank.capacity));
            telltales(ui, cabin);
            ui.separator();
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.;
                if stage.drive.parked {
                    ui.label(small("E start the engine    Drag to look around    Scroll to zoom    F fly    F10 fuel"));
                    ui.label(small("L headlamps    K high beam    /  hazard lamps    C camera    [  ]  time of day"));
                    return;
                }
                ui.label(small("WASD drive    Space handbrake    Z low range    R hold to recover    T horn    C camera    F fly    F7 birds    F8 rockfall    F9 dhabas    F10 fuel"));
                ui.label(small("E engine off    L headlamps    K high beam    <  >  indicators    /  hazard lamps"));
            });
        }
        ui.separator();
        ui.label(small("H hide    Esc menu"));
    }

    fn places(&mut self, ctx: &e::Context, stage: &mut Stage) {
        let land = stage.drive.land.clone();
        let b = &land.bounds;
        let (corner, extent) = (DVec2::new(b.x0, b.z0), DVec2::new(b.x1 - b.x0, b.z1 - b.z0));
        e::Window::new("Explore Himachal").frame(glass()).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0., 0.]).show(ctx, |ui| {
            let h = (ctx.screen_rect().height() - 266.).clamp(245., 490.);
            ui.horizontal_top(|ui| {
                let size = vec2(h * (extent.x / extent.y) as f32, h);
                let response = ui.add(e::Image::new((self.chart.id(), size)).sense(e::Sense::click()));
                let rect = response.rect;
                ui.data_mut(|d| d.insert_temp(e::Id::new("chart"), rect));
                let to_screen = |x: f64, z: f64| {
                    let uv = ((DVec2::new(x, z) - corner) / extent).as_vec2();
                    rect.min + vec2(uv.x, uv.y) * size
                };
                let paint = ui.painter().with_clip_rect(rect);
                for a in &land.stations {
                    let p = to_screen(a.x,a.z);
                    paint.circle_filled(p, 3.7, INK);
                    paint.circle_filled(p, 2.4, MINT);
                }
                for name in ["Kaza", "Manali", "Delhi", "Shimla", "Chandigarh", "Kullu", "Keylong", "Aut"] {
                    let Some(place) = land.data.places.iter().find(|p| p.name.eq_ignore_ascii_case(name)) else { continue };
                    let p = to_screen(place.x, place.z);
                    paint.circle_filled(p, 2.3, GOLD);
                    let left = p.x < rect.center().x + 25.;
                    let (align, p) = if left { (Align2::LEFT_CENTER, p + vec2(5., 0.)) } else { (Align2::RIGHT_CENTER, p - vec2(5., 0.)) };
                    paint.text(p + vec2(1., 1.), align, name, e::FontId::proportional(11.), C::BLACK);
                    paint.text(p, align, name, e::FontId::proportional(11.), TEXT);
                }
                // The truck, and the free camera with the way it looks.
                let truck = stage.drive.at();
                paint.circle_filled(to_screen(truck.x, truck.z), 4., C::from_rgb(224, 74, 52));
                let eye = Self::eye(stage);
                let here = to_screen(eye.x, eye.z);
                let forward = stage.fly.as_ref().map_or(stage.camera.forward, |f| f.forward());
                let facing = vec2(forward.x, forward.z).normalized();
                paint.circle_stroke(here, 6., (2., MINT));
                paint.line_segment([here, here + facing * 16.], (2., MINT));
                if response.clicked() {
                    if let Some(p) = response.interact_pointer_pos() {
                        let v = (p - rect.min) / size;
                        let at = corner + extent * DVec2::new(v.x.into(), v.y.into());
                        self.travel(stage, at.x, at.y, None);
                    }
                }
                ui.vertical(|ui| {
                    ui.set_width(235.);
                    ui.label(tag("YOUR TRUCK"));
                    ui.horizontal(|ui| {
                        for (k, (name, [r, g, b])) in TRUCKS.into_iter().enumerate() {
                            let chosen = self.choices.truck == k;
                            let (rect, seen) = ui.allocate_exact_size(vec2(39., 26.), e::Sense::click());
                            ui.painter().rect(rect, 6., C::from_rgb(r, g, b), e::Stroke::new(2., if chosen { TEXT } else { C::from_white_alpha(30) }), e::StrokeKind::Inside);
                            ui.data_mut(|d| d.insert_temp(e::Id::new(name), rect));
                            if seen.on_hover_text(name).clicked() {
                                self.choices.truck = k;
                                stage.choose(k);
                            }
                        }
                    });
                    ui.label(tag(&format!("{} PLACES TO START OR VISIT", land.data.places.len())));
                    ui.horizontal(|ui| {
                        for (name, driving) in [("Drive from there", true), ("Fly there", false)] {
                            if button(ui, name, self.driving == driving) {
                                self.driving = driving;
                            }
                        }
                    });
                    let field = ui.add(e::TextEdit::singleline(&mut self.search).hint_text("Search by name").desired_width(229.));
                    ui.data_mut(|d| d.insert_temp(e::Id::new("search"), field.rect));
                    let query = self.search.trim().to_lowercase();
                    e::ScrollArea::vertical().max_height((h - 214.).max(60.)).auto_shrink([false, false]).show(ui, |ui| {
                        for (id, p) in land.data.places.iter().enumerate().filter(|(_, p)| p.name.to_lowercase().contains(&query)) {
                            let row = ui.selectable_label(false, format!("{}   ·   {}", p.name, p.kind.name()));
                            ui.data_mut(|d| d.insert_temp(e::Id::new(&p.name), row.rect));
                            if row.clicked() {
                                self.travel(stage, p.x, p.z, Some(id));
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        if button(ui, "Overview", false) {
                            self.leave(|| stage.overview());
                        }
                        if button(ui, "Close", false) {
                            self.map = false;
                        }
                    });
                });
            });
            ui.label(small("Click a place or anywhere on the map   /   The dot is the truck   /   Roads © OpenStreetMap contributors"));
            ui.label(small("Copernicus DEM · DLR / Airbus / EU / ESA    Land cover · ESA WorldCover 2021"));
        });
    }

    fn lighting(&mut self, ctx: &e::Context, stage: &mut Stage) {
        e::Window::new("Landscape").anchor(Align2::RIGHT_TOP, [-18., 92.]).frame(glass()).resizable(false).show(ctx, |ui| {
            ui.set_width(266.);
            let room = ctx.screen_rect().height() - 202.;
            e::ScrollArea::vertical().min_scrolled_height(room).max_height(room).show(ui, |ui| {
                if button(ui, "Winter sunrise · Manali    0", false) {
                    self.leave(|| stage.winter_ridge());
                }
                ui.label(tag("LIGHT & AIR"));
                ui.horizontal(|ui| {
                    for (name, sky) in [("Clear", Sky::CLEAR), ("Valley", Sky::VALLEY), ("Mist", Sky::MIST), ("Rain", Sky::RAIN), ("Winter", Sky::WINTER)] {
                        if button(ui, name, stage.sky == sky) {
                            stage.sky = sky;
                            stage.showers.wave_off();
                        }
                    }
                });
                if stage.showers.here && button(ui, "A shower is passing    Stop it", false) {
                    stage.showers.wave_off();
                }
                ui.horizontal(|ui| {
                    for (name, hour) in [("Dawn", 6.5), ("Noon", 12.), ("Dusk", 17.6), ("Night", 22.)] {
                        if button(ui, name, (stage.hour - hour).abs() < 0.025) {
                            stage.hour = hour;
                        }
                    }
                });
                ui.add(e::Slider::new(&mut stage.hour, 0.0..=24.).text("Hour"));
                let sky = &mut stage.sky;
                ui.add(e::Slider::new(&mut sky.haze, 0.0..=1.).text("Haze"));
                ui.add(e::Slider::new(&mut sky.mist, 0.0..=1.).text("Valley fog"));
                let mut chosen = ui.add(e::Slider::new(&mut sky.clouds, 0.0..=1.).text("Clouds")).changed();
                chosen |= ui.add(e::Slider::new(&mut sky.wind, 0.0..=1.).text("Wind")).changed();
                chosen |= ui.add(e::Slider::new(&mut sky.rain, 0.0..=1.).text("Rain or snow")).changed();
                if chosen {
                    stage.showers.wave_off();
                }
                ui.add(e::Slider::new(&mut sky.wet, 0.0..=1.).text("Wet ground"));
                ui.add(e::Slider::new(&mut sky.snow, 1200.0..=6600.).text("Snow m"));
                ui.checkbox(&mut stage.showers.pass, "Passing showers");
                ui.separator();
                ui.label(tag("LIFE"));
                ui.checkbox(&mut stage.flocks.shown, "Birds");
                ui.checkbox(&mut stage.life_shown, "Animals, people and rocks");
                ui.horizontal(|ui| {
                    if button(ui, "Nearest birds   F7", false) {
                        self.leave(|| {
                            stage.bird_watch();
                        });
                    }
                    if button(ui, "Fuel   F10", false) {
                        self.leave(|| stage.next_station());
                    }
                    if button(ui, "Next dhaba   F9", false) {
                        self.leave(|| {
                            stage.next_dhaba();
                        });
                    }
                    if button(ui, "Rockfall   F8", false) {
                        stage.drive.slide();
                    }
                });
                ui.separator();
                ui.label(tag("PICTURE"));
                let l = &mut self.choices.lighting;
                ui.horizontal(|ui| {
                    if button(ui, "Automatic eye", l.adapts) {
                        l.adapts = !l.adapts;
                    }
                    if button(ui, "Reset picture", false) {
                        *l = Lighting::default();
                    }
                });
                for (value, (least, most), name) in [
                    (&mut l.exposure, light::EXPOSURE, "Exposure"),
                    (&mut l.ambient, light::AMBIENT, "Ambient light"),
                    (&mut l.contrast, light::CONTRAST, "Contrast"),
                    (&mut l.saturation, light::SATURATION, "Saturation"),
                    (&mut l.warmth, light::WARMTH, "Warmth"),
                ] {
                    slider(ui, value, least..=most, name);
                }
                stage.lighting = *l;
                ui.separator();
                ui.label(tag("NIGHT"));
                let n = &mut self.choices.nightly;
                for (value, (least, most), name) in [
                    (&mut n.stars, light::STARS, "Stars"),
                    (&mut n.milky_way, light::STARS, "Milky Way"),
                    (&mut n.moon, light::MOON, "Moonlight"),
                    (&mut n.phase, light::SHARE_OF, "Moon phase"),
                    (&mut n.fog, light::SHARE_OF, "Night fog"),
                ] {
                    slider(ui, value, least..=most, name);
                }
                ui.label(small(moon_name(n.phase)));
                if button(ui, "Reset night", false) {
                    *n = Nightly::default();
                }
                stage.nightly = *n;
                ui.separator();
                ui.label(tag("SOUND"));
                if ui.add(e::Slider::new(&mut self.choices.volume, 0.0..=1.).text("Volume")).changed() {
                    self.choices.muted = self.choices.volume == 0.;
                }
                ui.separator();
                ui.label(tag("RENDERER"));
                ui.horizontal_wrapped(|ui| {
                    for (to, name) in [(Study::Land, "Land"), (Study::Relief, "Relief"), (Study::Levels, "LOD"), (Study::Wire, "Wire")] {
                        if button(ui, name, stage.study == to) {
                            stage.study = to;
                        }
                    }
                });
                ui.checkbox(&mut stage.things_shown, "Trees and houses");
                ui.add(e::Slider::new(&mut stage.renderer.core.settings.detail, 1.0..=1.6).text("Detail"));
                if let Some(fly) = &mut stage.fly {
                    ui.add(e::Slider::new(&mut fly.fov, 30.0..=92.).text("Lens °"));
                }
                ui.horizontal(|ui| {
                    for (name, to) in [("720p", Resolution::Hd), ("900p", Resolution::Standard), ("Full HD", Resolution::FullHd), ("Native", Resolution::Native)] {
                        if button(ui, name, self.resolution == to) {
                            self.resolution = to;
                        }
                    }
                });
                ui.label(small("P   ·   Changes between Full HD and 900p."));
                ui.horizontal(|ui| {
                    if button(ui, "Save view   B", false) {
                        self.bookmark = Some(stage.bookmark());
                    }
                    if button(ui, "Recall   R", false) {
                        self.recall(stage);
                    }
                });
                if button(ui, "Beas river    9", false) {
                    self.leave(|| stage.river());
                }
                if button(ui, "Whole map    O", false) {
                    self.leave(|| stage.overview());
                }
            });
        });
    }

    fn diagnostics(&self, ctx: &e::Context, stage: &Stage, info: &Info) {
        e::Window::new("Frame inspector").default_pos(pos2(18., 96.)).frame(glass()).resizable(false).show(ctx, |ui| {
            ui.label(tag(&format!("{}   /   METAL", info.chip.to_uppercase())));
            let fps = if self.mean > 0. { 1. / self.mean } else { 0. };
            let scale = stage.renderer.core.settings.scale;
            let [across, down] = info.size.map(|v| (v as f32 * scale) as u32);
            ui.monospace(format!("{across} × {down}    {fps:.0} fps"));
            self.graph(ui);
            let n = self.count.min(FRAMES);
            let mut sorted = self.frames;
            sorted[..n].sort_unstable_by(f32::total_cmp);
            let p95 = sorted[n * 95 / 100];
            let gpu = stage.renderer.times().map_or("—".into(), |t| format!("{:.2} ms", t.total));
            let (drawn, culled) = stage.patches();
            let (plants, blocks, woods) = stage.standing();
            ui.monospace(format!(
                "Frame mean   {:>7.2} ms\nFrame p95    {p95:>7.2} ms\nScene GPU    {gpu:>10}\nCPU encode   {:>7.2} ms\n\
                 Drawn tiles  {drawn:>7}\nCulled nodes {culled:>7}\nGround tris  {:>7}k\nTrees kept   {:>7}k\nHouses etc.  {blocks:>7}",
                self.mean * 1000.,
                self.encode_ms,
                drawn * 2 * 64 * 64 / 1000,
                (plants + woods) / 1000,
            ));
            ui.label(small("GPU excludes these panels and presentation."));
            let p = Self::eye(stage);
            ui.label(tag(&format!("X {:.0}     Y {:.0}     Z {:.0}", p.x, p.y, p.z)));
        });
    }

    fn graph(&self, ui: &mut e::Ui) {
        let (rect, _) = ui.allocate_exact_size(vec2(237., 48.), e::Sense::hover());
        let painter = ui.painter();
        painter.rect_filled(rect, 4., C::from_rgb(10, 18, 24));
        for i in 0..FRAMES {
            let ms = self.frames[(self.count + i) % FRAMES];
            let a = rect.left_bottom() + vec2(1. + i as f32 * 1.96, 0.);
            painter.line_segment([a, a - vec2(0., ms.min(48.))], (1.25, if ms < 19. { MINT } else { GOLD }));
        }
    }
}

/// The whole land from above, one point for every 64 m, with its rivers, lakes and roads.
fn chart(land: &Land) -> e::ColorImage {
    let d = &land.data;
    let (across, down) = (d.width, d.height);
    let mut map = e::ColorImage::new([across, down], INK);
    let height = |i: usize, j: usize| d.heights[j.min(down - 1) * across + i.min(across - 1)];
    for j in 0..down {
        for i in 0..across {
            let y = (height(i, j) / 1170.).clamp(0., 1.);
            // Light from the north-west, as on printed maps.
            let slope = height(i + 1, j) - height(i.saturating_sub(1), j) + height(i, j + 1) - height(i, j.saturating_sub(1));
            let sun = (slope / 128.).clamp(-1., 1.) * 44.;
            let mix = |a: f32, b: f32| (a + (b - a) * y * y + sun).clamp(0., 255.) as u8;
            let (x, z) = (d.x0 + i as f64 * 64., d.z0 + j as f64 * 64.);
            let wet = land.cover_at(x, z) == Cover::Water || land.lake_at(x, z) > -1e6;
            map[(i, j)] = if wet { MINT } else { C::from_rgb(mix(29., 210.), mix(69., 192.), mix(67., 154.)) };
        }
    }
    let mut trace = |x: &[f64], z: &[f64], colour: C| {
        for (x, z) in x.iter().zip(z) {
            let (i, j) = (((x - d.x0) / 64.).round() as usize, ((z - d.z0) / 64.).round() as usize);
            if i < across && j < down {
                map[(i, j)] = colour;
            }
        }
    };
    d.rivers.iter().for_each(|r| trace(&r.x, &r.z, MINT));
    d.roads.iter().for_each(|r| trace(&r.x, &r.z, GOLD));
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_never_has_more_lines_than_the_window() {
        assert_eq!(Resolution::FullHd.scale(2160), 0.5);
        assert_eq!(Resolution::FullHd.scale(900), 1.);
        assert_eq!(Resolution::Native.scale(4320), 1.);
    }
}
