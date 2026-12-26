//! What the player reads and presses.
//!
//! The game fills a [`Model`] before each frame and passes it to [`Ui::show`], which draws everything that lies over the
//! picture and returns what the player asked for:
//!
//! ```no_run
//! # let ctx = egui::Context::default();
//! # let land: Option<std::sync::Arc<world::Land>> = None;
//! let mut ui = ui::Ui::new(&ctx);
//! let mut model = ui::Model::default();
//! if let Some(land) = land {
//!     ui.set_land(&ctx, land);
//! }
//! # let raw = egui::RawInput::default();
//! ctx.begin_pass(raw);
//! model.hud.speed = 12.5;
//! for action in ui.show(&ctx, &model) {
//!     match action {
//!         ui::UiAction::Start { place, hour, .. } => println!("set off from {place} at {hour}"),
//!         ui::UiAction::Quit => return,
//!         _ => {}
//!     }
//! }
//! let output = ctx.end_pass();
//! ```
//!
//! The interface listens to Esc, N, V, M, G, X, Enter and F3 itself. Everything else belongs to the truck, as long as
//! [`Ui::drives`] says so.

mod cards;
pub mod controls;
mod diagnostics;
mod expedition_panel;
mod hud;
mod icons;
mod journey_card;
mod labels;
mod lobby;
pub mod map;
mod model;
mod profile;
mod recovery_screen;
mod script;
pub mod theme;
mod toast;
mod tow_prompt;
mod trip_line;
mod widgets;

pub use cards::CREDITS;
pub use expedition_panel::format_time;
pub use journey_card::{HOURS, STARTS};
pub use lobby::MAX_CALLSIGN;
pub use model::*;
pub use tow_prompt::{describe_notice, TowCode};
pub use trip_line::{Ahead, Places};

use cards::{pressed, Out};
use egui::{pos2, vec2, Context, Id, Key, LayerId, Order, Rect};
use map::chart::Chart;
use map::inset::Inset;
use map::relief::Relief;
use map::route_map::{search_id, Chosen, RouteMap, Table};
use map::way::{Fix, Guide, GuideEvent};
use std::sync::Arc;
use theme::*;
use world::{Land, PlaceData, RoadNet, ROAD_STEP};

/// What is on the screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Screen {
    /// Where and when to set off.
    #[default]
    Start,
    /// Only the picture and the instruments.
    Drive,
    Map,
    Pause,
    Settings,
    Keys,
    Friends,
    Credits,
}

/// Seconds between looks at where the truck is on its way.
const EVERY: f64 = 0.25;
/// Seconds for which somebody who has just set off is told about the map and the menu.
const WELCOME: f64 = 9.0;

/// Everything that is known about the land that is being driven through.
struct Atlas {
    land: Arc<Land>,
    places: Places,
    chart: Chart,
    relief: Relief,
    guide: Guide,
}

pub struct Ui {
    screen: Screen,
    /// Screens to go back to, the last one first.
    back: Vec<Screen>,
    /// True in the first frame of a screen.
    fresh: bool,
    /// How far the present screen has come in, and how much of the instruments is seen.
    shown: f32,
    instruments: f32,
    curtain: f32,
    behind: (String, Option<f32>),
    atlas: Option<Atlas>,
    small_map: bool,
    diagnostics: bool,
    welcome: Option<f64>,
    due: f64,
    moves: Option<u32>,
    muted: Option<bool>,
    hud: hud::Hud,
    trip: trip_line::TripLine,
    toast: toast::Toast,
    tow: tow_prompt::TowPrompt,
    start: journey_card::JourneyCard,
    lobby: lobby::Lobby,
    run: expedition_panel::ExpeditionPanel,
    route_map: RouteMap,
    inset: Inset,
    scribe: script::Scribe,
    plates: Vec<Rect>,
}

impl Ui {
    /// Loads the letters and sets the style of a context that nobody else draws with.
    pub fn new(ctx: &Context) -> Self {
        install(ctx);
        Self {
            screen: Screen::Start,
            back: Vec::new(),
            fresh: true,
            shown: 0.0,
            instruments: 0.0,
            curtain: 1.0,
            behind: (String::new(), None),
            atlas: None,
            small_map: true,
            diagnostics: false,
            welcome: None,
            due: 0.0,
            moves: None,
            muted: None,
            hud: hud::Hud::default(),
            trip: trip_line::TripLine::default(),
            toast: toast::Toast::default(),
            tow: tow_prompt::TowPrompt::default(),
            start: journey_card::JourneyCard::default(),
            lobby: lobby::Lobby::default(),
            run: expedition_panel::ExpeditionPanel::default(),
            route_map: RouteMap::default(),
            inset: Inset::default(),
            scribe: script::Scribe::default(),
            plates: Vec::new(),
        }
    }

    /// Hands over the land of the journey. The relief of its map is painted in the background from now on.
    pub fn set_land(&mut self, ctx: &Context, land: Arc<Land>) {
        self.start.know(&land);
        self.route_map.know(&land);
        let mut relief = Relief::default();
        relief.start(land.clone(), ctx);
        self.atlas = Some(Atlas { places: Places::new(land.clone()), chart: Chart::new(land.clone()), relief, guide: Guide::new(land.clone()), land });
        self.inset.moved();
        self.trip.reset();
    }

    pub fn screen(&self) -> Screen {
        self.screen
    }

    /// Whether the keys that steer the truck should reach it. Keep track of which keys are held at all times, because W on
    /// the start card already drives.
    pub fn drives(&self) -> bool {
        self.screen == Screen::Drive
    }

    /// Whether the truck should roll to a stop by itself, because the driver is looking at something else.
    pub fn resting(&self) -> bool {
        !matches!(self.screen, Screen::Drive | Screen::Start)
    }

    /// Whether the pointer is needed for something other than looking around.
    pub fn wants_pointer(&self, model: &Model) -> bool {
        self.screen != Screen::Drive || self.run.result(model).is_some() || self.lobby.urgent(model) || model.phase != Phase::Ready
    }

    /// Whether [`Model::diagnostics`] has to be filled for this frame.
    pub fn wants_diagnostics(&self) -> bool {
        self.diagnostics
    }

    /// Whether the route map covers the whole picture, so that nothing under it has to be drawn.
    pub fn covers(&self) -> bool {
        self.screen == Screen::Map && self.shown > 0.99
    }

    pub fn small_map(&self) -> bool {
        self.small_map
    }

    pub fn set_small_map(&mut self, on: bool) {
        self.small_map = on;
    }

    pub fn callsign(&self) -> &str {
        &self.lobby.callsign
    }

    /// What the player was called last time, and where they drove.
    pub fn remember(&mut self, callsign: &str, address: &str) {
        self.lobby.callsign = callsign.chars().take(MAX_CALLSIGN).collect();
        self.lobby.address = address.to_owned();
    }

    /// Shows a short message.
    pub fn say(&mut self, ctx: &Context, message: &str) {
        self.toast.say(message, ctx.input(|i| i.time));
    }

    /// Brings up a screen.
    pub fn open(&mut self, ctx: &Context, model: &Model, screen: Screen) {
        self.turn_to(ctx, model, screen);
    }

    pub fn destination(&self) -> Option<&PlaceData> {
        self.atlas.as_ref()?.guide.destination()
    }

    /// The upper left and lower right corners of everything that was drawn on a plate in the last frame.
    pub fn plates(&self) -> &[Rect] {
        &self.plates
    }

    /// Makes a place the destination, or gives up the one there is.
    pub fn set_destination(&mut self, ctx: &Context, model: &Model, name: Option<&str>) {
        let place = self.atlas.as_ref().and_then(|a| a.land.data.places.iter().find(|p| Some(p.name.as_str()) == name).cloned());
        self.choose(ctx, model, place);
    }

    fn choose(&mut self, ctx: &Context, model: &Model, place: Option<PlaceData>) {
        let Some(atlas) = &mut self.atlas else { return };
        let name = place.as_ref().map(|p| p.name.clone());
        atlas.guide.choose(place);
        if let (Some(name), Some(trip)) = (name, &model.trip) {
            if atlas.guide.follow(&fix(&atlas.land, trip), 0.0) == Some(GuideEvent::Arrived) {
                self.toast.say(&format!("You are in {name}"), ctx.input(|i| i.time));
            }
        }
        self.trip.reset();
    }

    fn turn_to(&mut self, ctx: &Context, model: &Model, screen: Screen) {
        if screen == self.screen {
            return;
        }
        if screen == Screen::Drive {
            self.back.clear();
        } else if let Some(at) = self.back.iter().position(|s| *s == screen) {
            self.back.truncate(at);
        } else {
            self.back.push(self.screen);
        }
        match screen {
            Screen::Start if self.screen != Screen::Keys && self.screen != Screen::Settings && self.screen != Screen::Credits && self.screen != Screen::Map => self.start.open(model),
            Screen::Map => {
                if let Some(trip) = &model.trip {
                    if self.screen != Screen::Credits {
                        self.route_map.open(trip);
                    }
                }
            }
            Screen::Drive if self.welcome.is_none() => self.welcome = Some(ctx.input(|i| i.time) + WELCOME),
            _ => {}
        }
        self.screen = screen;
        self.fresh = true;
        self.shown = 0.0;
        ctx.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });
    }

    fn from(&self) -> Screen {
        self.back.last().copied().unwrap_or(Screen::Drive)
    }

    /// Follows the truck along its way.
    fn follow(&mut self, ctx: &Context, model: &Model, now: f64, out: &mut Out) {
        let Some(trip) = &model.trip else { return };
        if self.moves != Some(trip.moves) {
            // It was set down somewhere else, so the way there starts anew.
            if self.moves.is_some() {
                let to = self.destination().cloned();
                self.choose(ctx, model, to);
            }
            self.moves = Some(trip.moves);
            self.inset.moved();
            self.trip.reset();
        }
        if now < self.due && now > self.due - 2.0 * EVERY {
            return;
        }
        self.due = now + EVERY;
        let Some(atlas) = &mut self.atlas else { return };
        let Some(to) = atlas.guide.destination().map(|p| p.name.clone()) else { return };
        match atlas.guide.follow(&fix(&atlas.land, trip), EVERY) {
            Some(GuideEvent::Arrived) => {
                out.say = Some(format!("You have arrived in {to}"));
                out.act(UiAction::SetDestination(None));
                self.trip.reset();
            }
            Some(GuideEvent::NewWay) => out.say = Some("New route".into()),
            None => {}
        }
    }

    fn keys(&mut self, ctx: &Context, model: &Model, out: &mut Out) {
        if pressed(ctx, Key::F3) {
            self.diagnostics = !self.diagnostics;
        }
        let typing = lobby::typing(ctx) || ctx.memory(|m| m.has_focus(search_id()));
        if pressed(ctx, Key::Escape) {
            match self.screen {
                Screen::Drive if self.run.result(model).is_some() => self.run.dismiss(model),
                Screen::Drive => out.go(Screen::Pause),
                Screen::Start if self.start.back() => {}
                Screen::Start => {
                    out.act(UiAction::Drive);
                    out.go(Screen::Drive);
                }
                _ => out.go(self.from()),
            }
        }
        if typing {
            return;
        }
        if pressed(ctx, Key::M) {
            out.act(UiAction::SetMuted(!model.settings.muted));
        }
        let mapped = self.atlas.is_some() && model.trip.is_some();
        if mapped && matches!(self.screen, Screen::Drive | Screen::Start | Screen::Pause) && pressed(ctx, Key::N) {
            out.go(Screen::Map);
        }
        match self.screen {
            Screen::Drive => {
                if mapped && pressed(ctx, Key::V) {
                    self.small_map = !self.small_map;
                    out.say = Some(if self.small_map { "Small map on" } else { "Small map off" }.into());
                }
                if ctx.memory(|m| m.focused().is_none()) && pressed(ctx, Key::Enter) {
                    self.run.press(model, out);
                }
                if model.tow != TowState::None || model.mode == DriveMode::Valley {
                    if pressed(ctx, Key::G) {
                        out.act(UiAction::Tow);
                    }
                    if pressed(ctx, Key::X) {
                        out.act(UiAction::Release);
                    }
                }
            }
            // Whoever just wants to drive does not have to read the card.
            Screen::Start if ctx.input(|i| i.key_pressed(Key::W) || i.key_pressed(Key::S)) => {
                self.start.moved = true;
                out.act(UiAction::Drive);
                out.go(Screen::Drive);
            }
            _ => {}
        }
    }

    /// Draws everything, and returns what the player asked for. Call it once in every frame.
    pub fn show(&mut self, ctx: &Context, model: &Model) -> Vec<UiAction> {
        let (now, dt) = ctx.input(|i| (i.time, i.stable_dt.min(0.1)));
        let mut out = Out::default();
        self.plates.clear();
        if let Phase::Fault { title, detail } = &model.phase {
            recovery_screen::fault(ctx, title, detail, &mut out);
            return out.actions;
        }
        if let Some(atlas) = &mut self.atlas {
            atlas.relief.collect(ctx);
        }
        if let Phase::Loading { what, share } = &model.phase {
            self.behind.0.clone_from(what);
            self.behind.1 = *share;
            self.curtain = 1.0;
        } else {
            self.curtain = ease(self.curtain, 0.0, 6.0, dt);
            if self.fresh && self.screen == Screen::Start && self.back.is_empty() && self.shown == 0.0 {
                self.start.open(model);
            }
            self.follow(ctx, model, now, &mut out);
            self.lobby.watch(model, self.screen, &mut out);
            if !self.lobby.urgent(model) {
                self.keys(ctx, model, &mut out);
            }
            if self.muted.is_some_and(|m| m != model.settings.muted) {
                out.say = Some(if model.settings.muted { "Sound off" } else { "Sound on" }.into());
            }
            self.muted = Some(model.settings.muted);
            if out.go.is_none() {
                self.draw(ctx, model, now, dt, &mut out);
            }
        }
        if self.curtain > 0.01 {
            let share = if model.phase == Phase::Ready { Some(1.0) } else { self.behind.1 };
            recovery_screen::curtain(ctx, &mut self.scribe, &self.behind.0, share, self.curtain, now);
        }
        if let Some(text) = &out.say {
            self.toast.say(text, now);
        }
        if let Some(screen) = out.go {
            if screen != self.screen {
                self.turn_to(ctx, model, screen);
                out.actions.push(UiAction::Opened(screen));
                // The screen that was asked for appears in this very frame.
                let mut more = Out::default();
                self.draw(ctx, model, now, dt, &mut more);
            }
        }
        out.actions
    }

    fn draw(&mut self, ctx: &Context, model: &Model, now: f64, dt: f32, out: &mut Out) {
        self.shown = ease(self.shown, 1.0, 11.0, dt);
        let (shown, fresh, from) = (self.shown, self.fresh, self.from());
        self.fresh = false;
        let driving = self.screen == Screen::Drive;
        self.instruments = if driving { ease(self.instruments, 1.0, 9.0, dt) } else { 0.0 };
        match self.screen {
            Screen::Drive => self.drive(ctx, model, now, dt, out),
            Screen::Start => {
                let plates = self.start.show(ctx, model, &mut self.scribe, shown, fresh, out);
                self.plates.extend(plates);
            }
            Screen::Pause => self.plates.push(cards::pause(ctx, model, shown, fresh, out)),
            Screen::Settings => self.plates.push(cards::settings(ctx, model, shown, fresh, from, out)),
            Screen::Keys => self.plates.push(cards::keys(ctx, model, shown, from, out)),
            Screen::Credits => self.plates.push(cards::credits(ctx, shown, from, out)),
            Screen::Friends => {
                let plate = self.lobby.show(ctx, model, shown, fresh, from, out);
                self.plates.push(plate);
            }
            Screen::Map => self.map(ctx, model, now, dt, fresh, from, out),
        }
        if !driving {
            let painter = ctx.layer_painter(LayerId::new(Order::Foreground, Id::new("toast")));
            let screen = ctx.screen_rect();
            self.toast.show(&painter, pos2(screen.center().x, screen.min.y + MARGIN), now, dt);
        }
        if let Some(rect) = self.lobby.overlay(ctx, model, out) {
            self.plates.push(rect);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn map(&mut self, ctx: &Context, model: &Model, now: f64, dt: f32, fresh: bool, from: Screen, out: &mut Out) {
        let (Some(atlas), Some(trip)) = (&mut self.atlas, &model.trip) else {
            out.go(from);
            return;
        };
        let table = Table { land: &atlas.land, chart: &mut atlas.chart, relief: &mut atlas.relief, guide: &atlas.guide, trip };
        let Some(chosen) = self.route_map.show(ctx, table, self.shown, fresh, from, now, dt, out) else { return };
        out.actions.extend(chosen.action(&atlas.land, &atlas.guide));
        let place = match chosen {
            Chosen::Place(n) => Some(atlas.land.data.places[n].clone()),
            Chosen::Nothing => None,
            Chosen::Travel => {
                self.start.moved = true;
                out.go(Screen::Drive);
                None
            }
        };
        self.choose(ctx, model, place);
        if let (Chosen::Place(_), Some(atlas)) = (chosen, &self.atlas) {
            self.route_map.show_way(&atlas.land, &atlas.guide, trip);
        }
    }

    /// The instruments, and everything else that can be read while driving.
    fn drive(&mut self, ctx: &Context, model: &Model, now: f64, dt: f32, out: &mut Out) {
        let screen = ctx.screen_rect();
        let mut painter = ctx.layer_painter(LayerId::new(Order::Background, Id::new("instruments")));
        painter.multiply_opacity(self.instruments);
        let painter = &painter;
        let top = pos2(screen.center().x, screen.min.y + MARGIN - 6.0);
        let plates = &mut self.plates;
        let cluster = self.hud.show(painter, screen, &model.hud, dt);
        plates.push(cluster);

        let line = match (&model.trip, &mut self.atlas) {
            (Some(trip), atlas) => {
                let (places, guide) = atlas.as_ref().map_or((None, None), |a| (Some(&a.places), Some(&a.guide)));
                Some(self.trip.show(painter, top, screen.width() - 2.0 * MARGIN, places, guide, trip, &model.weather, now, dt))
            }
            _ => self.run.line(painter, top, model),
        };
        plates.extend(line);
        let under = line.map_or(top.y, |r| r.max.y + 10.0);

        // Whatever does not fit beside the line at the top goes under it.
        let beside = |x: f32| if line.is_some_and(|r| r.min.x < x || r.max.x > screen.max.x - x + screen.min.x) { under } else { screen.min.y + MARGIN - 6.0 };
        let mut corner = pos2(screen.max.x - MARGIN, beside(300.0));
        for part in [lobby::roster(painter, corner, model)] {
            if let Some(rect) = part {
                corner.y = rect.max.y + 10.0;
                plates.push(rect);
            }
        }
        let offer = self.run.offer(painter, corner, model);
        plates.extend(offer);

        let mut measured = None;
        if self.diagnostics {
            let at = pos2(screen.min.x + MARGIN, beside(330.0));
            let rect = diagnostics::show(painter, at, screen.max.y - MARGIN - at.y, model);
            plates.push(rect);
            measured = Some(rect);
        }

        if let (true, Some(atlas), Some(trip)) = (self.small_map, &mut self.atlas, &model.trip) {
            let radius = if screen.height() < 660.0 { 68.0 } else { 84.0 };
            let centre = pos2(screen.min.x + MARGIN + radius + 2.0, screen.max.y - MARGIN - radius - 2.0);
            let place = Rect::from_center_size(centre, vec2(radius, radius) * 2.0).expand(10.0);
            if measured.is_none_or(|m: Rect| !m.intersects(place)) {
                let way = atlas.guide.way.clone();
                let way = way.as_deref().map(|w| (w, atlas.guide.at));
                plates.push(self.inset.show(painter, centre, radius, &atlas.land, &atlas.chart, &mut atlas.relief, way, trip, now, dt));
            }
        }

        // Prompts stack along the lower edge, clear of the truck and of the instruments.
        let mut foot = pos2(screen.center().x, screen.max.y - MARGIN);
        if foot.x + 175.0 > cluster.min.x {
            foot.y = cluster.min.y - 8.0;
        }
        if let Some(rect) = self.tow.show(painter, foot, &model.tow, dt) {
            foot.y = rect.min.y - 8.0;
            plates.push(rect);
        }
        plates.extend(self.hud.recovery(painter, foot, &model.hud, dt));

        plates.extend(self.toast.show(painter, pos2(screen.center().x, under), now, dt));
        if let Some(until) = self.welcome.filter(|t| *t > now) {
            if corner.y < under + 1.0 && offer.is_none() && self.run.result(model).is_none() {
                let list: &[(&str, &str)] = if model.trip.is_some() { &[("N", "Map"), ("Esc", "Menu")] } else { &[("Esc", "Menu")] };
                cards::hints(painter, screen, screen.min.y + MARGIN + 8.0 + if beside(200.0) > screen.min.y + MARGIN { under } else { 0.0 }, list, ((until - now) as f32).min(1.0));
            }
        }
        labels::show(painter, screen, &model.labels, plates);
        if self.run.result(model).is_none() {
            self.run.count(painter, screen, model, now, dt);
        }
        let outcome = self.run.outcome(ctx, model, out);
        self.plates.extend(outcome);
    }
}

/// Where the truck is, and which way along the road it faces.
fn fix(land: &Land, trip: &TripState) -> Fix {
    let net = RoadNet::new(land);
    let on = net.nearest(trip.x, trip.z, 45.0, Some(trip.y)).or_else(|| net.nearest(trip.x, trip.z, 220.0, None));
    let up = on.is_none_or(|on| {
        let line = &land.roads[on.road];
        let i = ((on.s / ROAD_STEP).round().max(0.0) as usize).min(line.count - 1);
        trip.yaw.sin() * line.hx[i] as f64 + trip.yaw.cos() * line.hz[i] as f64 >= 0.0
    });
    Fix { on, up }
}
