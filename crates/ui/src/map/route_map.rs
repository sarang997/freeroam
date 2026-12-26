//! The map of the whole journey: where to go, the way there, and what it is like.

use super::chart::{altitude_of, highest, Chart, Sight, View, ROADS};
use super::relief::{Purpose, Relief};
use super::way::{advice, distance, lasting, Guide, Way};
use crate::cards::{pressed, Out, CREDITS};
use crate::icons;
use crate::model::{TripState, UiAction};
use crate::profile::climb;
use crate::theme::*;
use crate::widgets::*;
use crate::Screen;
use egui::{pos2, vec2, Align2, Area, Context, CursorIcon, Id, Key, Order, Painter, Pos2, Rect, Sense, Stroke, Ui};
use std::sync::Arc;
use world::{Land, PlaceKind, REAL_HEIGHT};

/// Metres to a point: the closest look, and the one that the map opens with.
const CLOSEST: f64 = 2.6;
const OPENING: f64 = 13.0;
const KINDS: [(PlaceKind, &str); 5] = [(PlaceKind::City, "Cities"), (PlaceKind::Town, "Towns"), (PlaceKind::Pass, "Passes"), (PlaceKind::Sight, "Sights"), (PlaceKind::Village, "Villages")];

/// What a way is like, worked out when it changes and not in every frame.
struct Told {
    way: Arc<Way>,
    /// Real metres above the sea at even spacing.
    heights: Vec<f32>,
    by: String,
}

#[derive(Default)]
pub struct RouteMap {
    view: View,
    /// Where the view is going, if it is on its way somewhere.
    goal: Option<View>,
    query: String,
    searching: bool,
    glide: f32,
    told: Option<Told>,
    /// Places by kind and name, for the list.
    order: Vec<usize>,
    /// View that the close look was asked for, and since when the present one has stood still.
    asked: Option<(View, egui::Vec2)>,
    still: (View, f64),
    size: egui::Vec2,
    panel: f32,
}

pub fn search_id() -> Id {
    Id::new("where to")
}

/// Everything that the map is drawn from.
pub struct Table<'a> {
    pub land: &'a Arc<Land>,
    pub chart: &'a mut Chart,
    pub relief: &'a mut Relief,
    pub guide: &'a Guide,
    pub trip: &'a TripState,
}

/// What the player did on the map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chosen {
    Place(usize),
    Nothing,
    /// Start from the destination.
    Travel,
}

impl RouteMap {
    pub fn know(&mut self, land: &Land) {
        let places = &land.data.places;
        let mut order: Vec<usize> = (0..places.len()).collect();
        let rank = |k: PlaceKind| KINDS.iter().position(|(q, _)| *q == k);
        order.sort_by(|&a, &b| rank(places[a].kind).cmp(&rank(places[b].kind)).then_with(|| places[a].name.cmp(&places[b].name)));
        self.order = order;
    }

    /// Opens on the truck.
    pub fn open(&mut self, trip: &TripState) {
        self.view = View { x: trip.x, z: trip.z, scale: OPENING };
        self.goal = None;
        self.query.clear();
        self.searching = false;
    }

    /// Keeps the middle of the picture on the land, and the scale within reason.
    fn settle(&self, chart: &Chart, land: &Land, v: View) -> View {
        let b = land.bounds;
        View { x: v.x.clamp(b.x0, b.x1), z: v.z.clamp(b.z0, b.z1), scale: v.scale.clamp(CLOSEST, (chart.whole(self.size).scale * 1.12).max(CLOSEST)) }
    }

    /// Glides to a view.
    fn go(&mut self, to: View) {
        self.goal = Some(to);
    }

    /// The part of the map that no panel covers, as a shift of its middle.
    fn shift(&self) -> f64 {
        self.panel as f64 / 2.0
    }

    /// A view that shows a rectangle of the world beside the panel.
    fn fit(&self, x0: f64, z0: f64, x1: f64, z1: f64) -> View {
        let (w, h) = ((self.size.x - self.panel - 150.0).max(120.0) as f64, (self.size.y - 150.0).max(120.0) as f64);
        let scale = ((x1 - x0) / w).max((z1 - z0) / h).max(4.0);
        View { x: (x0 + x1) / 2.0 - self.shift() * scale, z: (z0 + z1) / 2.0, scale }
    }

    fn centre(&mut self, trip: &TripState) {
        let scale = self.view.scale.min(OPENING);
        self.go(View { x: trip.x - self.shift() * scale, z: trip.z, scale });
    }

    /// Shows the whole way to the destination.
    pub fn show_way(&mut self, land: &Land, guide: &Guide, trip: &TripState) {
        let mut b = [trip.x, trip.z, trip.x, trip.z];
        if let Some(way) = &guide.way {
            for leg in &way.legs {
                let r = &land.roads[leg.road];
                for i in (leg.from.min(leg.to)..=leg.from.max(leg.to)).step_by(8) {
                    b = [b[0].min(r.x[i]), b[1].min(r.z[i]), b[2].max(r.x[i]), b[3].max(r.z[i])];
                }
            }
        } else if let Some(p) = guide.destination() {
            b = [b[0].min(p.x), b[1].min(p.z), b[2].max(p.x), b[3].max(p.z)];
        }
        let to = self.fit(b[0], b[1], b[2], b[3]);
        self.go(to);
    }

    /// Zooms about a point of the map that stays where it is.
    fn zoom(&mut self, table: &Table, by: f64, about: Option<Pos2>, rect: Rect) {
        let from = self.goal.take().unwrap_or(self.view);
        let about = about.unwrap_or(rect.center() + vec2(self.panel / 2.0, 0.0));
        let (x, z) = Sight::sheet(from, rect).back(about);
        let scale = self.settle(table.chart, table.land, View { scale: from.scale * by, ..from }).scale;
        let d = about - rect.center();
        let to = View { x: x - d.x as f64 * scale, z: z - d.y as f64 * scale, scale };
        let to = self.settle(table.chart, table.land, to);
        self.go(to);
    }

    pub fn show(&mut self, ctx: &Context, mut table: Table, shown: f32, fresh: bool, from: Screen, now: f64, dt: f32, out: &mut Out) -> Option<Chosen> {
        let rect = ctx.screen_rect();
        self.size = rect.size();
        self.panel = if rect.width() < 1000.0 { 292.0 } else { 324.0 } + MARGIN;
        let mut chosen = None;
        let typing = ctx.memory(|m| m.has_focus(search_id()));
        if fresh {
            // The truck opens the map in the middle of what can be seen of it.
            self.view.x -= self.shift() * self.view.scale;
        }
        let layer = egui::LayerId::new(Order::Background, Id::new("map"));
        Area::new(Id::new("map")).order(Order::Background).fixed_pos(rect.min).fade_in(false).constrain(false).show(ctx, |ui| {
            ui.set_opacity(shown);
            let response = ui.allocate_rect(rect, Sense::click_and_drag());
            response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Other, true, "Map of the roads from Delhi to the high Himalaya. Arrow keys move it, plus and minus zoom."));
            self.handle(ui, &response, &mut table, typing, rect, dt, &mut chosen);
            self.draw(ui.painter(), &mut table, response.hover_pos(), rect, now, ui);
        });
        let _ = layer;
        self.panel(ctx, &mut table, shown, from, rect, out, &mut chosen);
        self.tools(ctx, &table, shown, rect, out);
        if !typing && (pressed(ctx, Key::N)) {
            out.go(from);
        }
        chosen
    }

    #[allow(clippy::too_many_arguments)]
    fn handle(&mut self, ui: &Ui, response: &egui::Response, table: &mut Table, typing: bool, rect: Rect, dt: f32, chosen: &mut Option<Chosen>) {
        let ctx = ui.ctx();
        // Glide to where the view was sent.
        if let Some(goal) = self.goal {
            let t = 1.0 - (-9.0 * dt as f64).exp();
            let v = &mut self.view;
            v.scale *= (goal.scale / v.scale).powf(t);
            v.x += (goal.x - v.x) * t;
            v.z += (goal.z - v.z) * t;
            if (goal.scale / v.scale - 1.0).abs() < 0.002 && ((goal.x - v.x).abs() + (goal.z - v.z).abs()) / v.scale < 0.4 {
                self.view = goal;
                self.goal = None;
            }
        }
        if response.dragged() {
            let d = response.drag_delta();
            self.goal = None;
            let v = View { x: self.view.x - d.x as f64 * self.view.scale, z: self.view.z - d.y as f64 * self.view.scale, ..self.view };
            self.view = self.settle(table.chart, table.land, v);
            ctx.set_cursor_icon(CursorIcon::Grabbing);
        }
        if let Some(p) = response.hover_pos() {
            let (scroll, pinch) = ctx.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            if scroll != 0.0 || pinch != 1.0 {
                let by = (-scroll.clamp(-80.0, 80.0) as f64 * 0.0042).exp() / pinch as f64;
                let to = self.goal.take().unwrap_or(self.view);
                self.view = to;
                self.zoom(table, by, Some(p), rect);
                // Under the fingers there must be no lag.
                if let Some(goal) = self.goal.take() {
                    self.view = goal;
                }
            }
            let place = table.chart.place_at(&Sight::sheet(self.view, rect), p);
            if place.is_some() && !response.dragged() {
                ctx.set_cursor_icon(CursorIcon::PointingHand);
            }
            if response.double_clicked() {
                self.zoom(table, 0.5, Some(p), rect);
            } else if response.clicked() {
                ui.memory_mut(|m| m.stop_text_input());
                if let Some(place) = place {
                    *chosen = Some(Chosen::Place(place));
                    self.searching = false;
                    self.query.clear();
                }
            }
        }
        if typing {
            return;
        }
        for key in [Key::Plus, Key::Equals] {
            if ctx.input(|i| i.key_pressed(key)) {
                self.zoom(table, 1.0 / 1.35, None, rect);
            }
        }
        if ctx.input(|i| i.key_pressed(Key::Minus)) {
            self.zoom(table, 1.35, None, rect);
        }
        if pressed(ctx, Key::Home) {
            self.centre(table.trip);
        }
        if pressed(ctx, Key::End) || pressed(ctx, Key::Num0) {
            let b = table.land.bounds;
            let to = self.fit(b.x0, b.z0, b.x1, b.z1);
            self.go(to);
        }
        // Arrow keys move the map unless they are needed to go from one button to the next.
        if ui.memory(|m| m.focused().is_none_or(|id| id == response.id)) {
            let held = |k: Key| ctx.input(|i| i.key_down(k)) as i32;
            let (x, z) = (held(Key::ArrowRight) - held(Key::ArrowLeft), held(Key::ArrowDown) - held(Key::ArrowUp));
            if x == 0 && z == 0 {
                self.glide = 0.0;
            } else {
                self.glide = (self.glide + dt * 4.0).min(1.0);
                let by = (260.0 + 620.0 * self.glide as f64) * dt as f64 * self.view.scale;
                self.goal = None;
                let v = View { x: self.view.x + x as f64 * by, z: self.view.z + z as f64 * by, ..self.view };
                self.view = self.settle(table.chart, table.land, v);
            }
        }
    }

    fn draw(&mut self, painter: &Painter, table: &mut Table, pointer: Option<Pos2>, rect: Rect, now: f64, ui: &Ui) {
        let sight = Sight::sheet(self.view, rect);
        // Once the view rests, the part of the land in it is painted as finely as the screen can show it.
        if self.still.0 != self.view {
            self.still = (self.view, now);
        }
        let fresh = self.asked.is_some_and(|(v, size)| v == self.view && size == rect.size());
        if !fresh && now - self.still.1 > 0.12 && self.view.scale < table.relief.step * 1.1 {
            let grain = 1.0 / (painter.pixels_per_point() as f64).min(1.6);
            let step = self.view.scale * grain;
            table.relief.ask(Purpose::Close, self.view.x, self.view.z, step, (rect.width() as f64 / grain * 1.12) as usize, (rect.height() as f64 / grain * 1.12) as usize);
            self.asked = Some((self.view, rect.size()));
        }
        table.chart.ground(painter, &sight, table.relief);
        if let Some(way) = &table.guide.way {
            table.chart.trail(painter, &sight, way, table.guide.at);
        }
        let places = &table.land.data.places;
        let to = table.guide.destination().and_then(|p| places.iter().position(|q| q.name == p.name));
        let hovered = pointer.and_then(|p| table.chart.place_at(&sight, p));
        let covered = [self.panel_rect(rect), Self::tool_rect(rect), Rect::from_min_max(pos2(rect.max.x - 70.0, rect.min.y), pos2(rect.max.x, rect.min.y + 80.0))];
        table.chart.write(painter, &sight, to, hovered, &covered);
        let at = sight.at(table.trip.x, table.trip.z);
        if rect.contains(at) {
            let pulse = (now * 1.6).sin() as f32 * 1.5;
            painter.circle_filled(at, 19.0 + pulse, faint(MARIGOLD, 0.22));
            icons::traveller(painter, at, 11.0, (std::f64::consts::PI - table.trip.yaw) as f32);
        }
        let _ = ui;
        icons::north(painter, pos2(rect.max.x - 38.0, rect.min.y + 42.0), 16.0, 0.0);
    }

    fn panel_rect(&self, rect: Rect) -> Rect {
        Rect::from_min_max(rect.min + vec2(MARGIN - 8.0, MARGIN - 8.0), pos2(rect.min.x + self.panel - 8.0, rect.max.y - MARGIN + 8.0))
    }

    fn tool_rect(rect: Rect) -> Rect {
        Rect::from_min_max(rect.max - vec2(370.0, 92.0), rect.max)
    }

    #[allow(clippy::too_many_arguments)]
    fn panel(&mut self, ctx: &Context, table: &mut Table, shown: f32, from: Screen, rect: Rect, out: &mut Out, chosen: &mut Option<Chosen>) {
        let place = self.panel_rect(rect);
        Area::new(Id::new("map panel")).order(Order::Middle).fixed_pos(place.min).fade_in(false).show(ctx, |ui| {
            ui.set_opacity(shown);
            let _ = ui.allocate_rect(place, Sense::click_and_drag());
            panel_with(ui.painter(), place, SOLID + 0.02, 12.0);
            let inner = place.shrink(18.0);
            let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::top_down(egui::Align::Min)));
            let ui = &mut ui;
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let (head, _) = ui.allocate_exact_size(vec2(inner.width() - 82.0, 30.0), Sense::hover());
                ui.painter().text(head.left_center(), Align2::LEFT_CENTER, "Route map", strong(22.0), SNOW);
                if Button::new("Close", Kind::Bare).key("N").width(82.0).height(30.0).show(ui).clicked() {
                    out.go(from);
                }
            });
            ui.add_space(12.0);
            let hint = table.guide.destination().map_or("Where to?".to_owned(), |p| p.name.clone());
            let search = field(ui, search_id(), &mut self.query, &hint, 40, inner.width());
            icons::lens(ui.painter(), search.rect.right_center() - vec2(4.0, 0.0), 8.0, MIST);
            if search.gained_focus() || search.changed() {
                self.searching = true;
            }
            let listing = self.searching || table.guide.destination().is_none();
            ui.add_space(12.0);
            // The legend stands at the foot, where there is room for it.
            let legend = if rect.height() > 640.0 { 88.0 } else { 0.0 };
            let body = Rect::from_min_max(ui.cursor().min, pos2(inner.max.x, inner.max.y - legend));
            let mut upper = ui.new_child(egui::UiBuilder::new().max_rect(body).layout(egui::Layout::top_down(egui::Align::Min)));
            if listing {
                self.list(&mut upper, table, search.lost_focus(), chosen);
            } else {
                self.facts(&mut upper, table, body, out, from, chosen);
            }
            if legend > 0.0 {
                roads(ui.painter(), Rect::from_min_max(pos2(inner.min.x, inner.max.y - legend + 14.0), inner.max));
            }
        });
    }

    /// Places whose name has the letters that were typed.
    fn list(&mut self, ui: &mut Ui, table: &Table, left: bool, chosen: &mut Option<Chosen>) {
        let places = &table.land.data.places;
        let query = self.query.trim().to_lowercase();
        let mut found: Vec<usize> = self.order.iter().copied().filter(|&n| query.is_empty() || places[n].name.to_lowercase().contains(&query)).collect();
        if !query.is_empty() {
            // Names that begin with it come first.
            found.sort_by_key(|&n| !places[n].name.to_lowercase().starts_with(&query));
        }
        if left && ui.input(|i| i.key_pressed(Key::Enter)) {
            if let Some(&n) = found.first() {
                *chosen = Some(Chosen::Place(n));
                self.searching = false;
                self.query.clear();
            }
        }
        if found.is_empty() {
            tell(ui, "No place on this map has that name.", 15.0, MIST);
            return;
        }
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.set_width(ui.available_width() - 6.0);
            let mut last = None;
            for n in found {
                let p = &places[n];
                if query.is_empty() && last != Some(p.kind) {
                    let title = KINDS.iter().find(|(k, _)| *k == p.kind).map_or("", |(_, t)| t);
                    if last.is_some() {
                        ui.add_space(8.0);
                    }
                    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
                    ui.painter().text(rect.left_center(), Align2::LEFT_CENTER, title, crate::theme::body(13.5), MIST);
                    last = Some(p.kind);
                }
                let (rect, response) = line(ui, &p.name, 28.0, false);
                if ui.is_rect_visible(rect) {
                    ui.painter().text(rect.left_center() + vec2(8.0, 0.0), Align2::LEFT_CENTER, &p.name, strong(15.0), SNOW);
                    ui.painter().text(rect.right_center() - vec2(8.0, 0.0), Align2::RIGHT_CENTER, format!("{} m", thousands(altitude_of(table.land, p))), figure(14.0), MIST);
                }
                if response.clicked() {
                    *chosen = Some(Chosen::Place(n));
                    self.searching = false;
                    self.query.clear();
                }
            }
        });
    }

    /// What the chosen way is like.
    fn facts(&mut self, ui: &mut Ui, table: &Table, room: Rect, out: &mut Out, from: Screen, chosen: &mut Option<Chosen>) {
        let (guide, land) = (table.guide, table.land);
        let Some(to) = guide.destination() else { return };
        let wide = room.width();
        if let Some(way) = &guide.way {
            if self.told.as_ref().is_none_or(|t| !Arc::ptr_eq(&t.way, way)) {
                self.told = Some(tell_of(land, way));
            }
        }
        let acts = 36.0 * 2.0 + 8.0 + 34.0;
        ui.horizontal(|ui| {
            ui.set_height(28.0);
            ui.spacing_mut().item_spacing.x = 10.0;
            say(ui, &to.name, strong(22.0), SNOW);
        });
        say(ui, &format!("{} m above the sea", thousands(altitude_of(land, to))), body(14.0), MIST);
        ui.add_space(12.0);
        if let (Some(way), Some(told)) = (&guide.way, self.told.as_ref()) {
            let left = way.left(guide.at);
            let (rect, _) = ui.allocate_exact_size(vec2(wide, 44.0), Sense::hover());
            let facts = [(distance(left.km), "to drive"), (lasting(left.seconds), "at the wheel"), (format!("{} m", thousands(highest(land, way, guide.at))), "highest point")];
            for (k, (value, name)) in facts.iter().enumerate() {
                let x = rect.min.x + wide * [0.0, 0.32, 0.67][k];
                ui.painter().text(pos2(x, rect.min.y + 12.0), Align2::LEFT_CENTER, value, figure(20.0), SNOW);
                ui.painter().text(pos2(x, rect.min.y + 33.0), Align2::LEFT_CENTER, name, body(13.0), MIST);
            }
            ui.add_space(8.0);
            let (rect, _) = ui.allocate_exact_size(vec2(wide, 72.0), Sense::hover());
            climb(ui.painter(), rect, &told.heights, (guide.at / way.metres.max(1.0)) as f32);
            ui.add_space(10.0);
            if !told.by.is_empty() {
                tell(ui, &told.by, 14.0, MIST);
                ui.add_space(8.0);
            }
            // As many turns as there is room for.
            let turns = way.turns.iter().filter(|t| t.at > guide.at - 30.0);
            for t in turns {
                if ui.cursor().min.y + 30.0 > room.max.y - acts - 10.0 {
                    break;
                }
                let (rect, _) = ui.allocate_exact_size(vec2(wide, 30.0), Sense::hover());
                icons::turn(ui.painter(), Rect::from_center_size(rect.left_center() + vec2(11.0, 0.0), vec2(22.0, 22.0)), t.side, SNOW);
                let km = left.km - way.left(t.at.max(0.0)).km;
                let far = ui.painter().text(rect.right_center(), Align2::RIGHT_CENTER, distance(km.max(0.0)), figure(15.0), MIST);
                let words = format!("{} to {}", t.side.words(), t.toward);
                fitted(ui.painter(), rect.left_center() + vec2(32.0, 0.0), far.min.x - rect.min.x - 40.0, &words, 15.0);
            }
        } else {
            tell(ui, &if guide.way.is_none() { "No road leads there from here.".to_owned() } else { advice(guide) }, 15.0, MIST);
        }
        let foot = Rect::from_min_max(pos2(room.min.x, room.max.y - acts), room.max);
        let mut low = ui.new_child(egui::UiBuilder::new().max_rect(foot).layout(egui::Layout::top_down(egui::Align::Min)));
        low.spacing_mut().item_spacing.y = 6.0;
        if Button::new("Drive there", Kind::Main).width(wide).show(&mut low).clicked() {
            out.go(if from == Screen::Start || from == Screen::Pause { Screen::Drive } else { from });
        }
        if Button::new(&format!("Start from {}", to.name), Kind::Quiet).width(wide).show(&mut low).clicked() {
            *chosen = Some(Chosen::Travel);
        }
        if Button::new("Clear the route", Kind::Bare).width(wide).height(30.0).show(&mut low).clicked() {
            *chosen = Some(Chosen::Nothing);
        }
    }

    fn tools(&mut self, ctx: &Context, table: &Table, shown: f32, rect: Rect, out: &mut Out) {
        Area::new(Id::new("map tools")).order(Order::Middle).anchor(Align2::RIGHT_BOTTOM, vec2(-MARGIN + 8.0, -MARGIN + 8.0)).fade_in(false).show(ctx, |ui| {
            ui.set_opacity(shown);
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            let painter = ui.painter().clone();
            // Scale.
            let step = [50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0, 10_000.0].into_iter().find(|m| m / self.view.scale > 60.0).unwrap_or(10_000.0);
            let wide = (step / self.view.scale) as f32;
            let (line, _) = ui.allocate_exact_size(vec2(330.0, 18.0), Sense::hover());
            let end = line.right_center() - vec2(4.0, 0.0);
            let bar = [end - vec2(wide, 0.0), end];
            painter.line_segment([bar[0], bar[1]], Stroke::new(4.0, faint(SLATE, 0.8)));
            painter.line_segment([bar[0], bar[1]], Stroke::new(2.0, SNOW));
            let words = painter.layout_no_wrap(if step < 1000.0 { format!("{step:.0} m") } else { format!("{:.0} km", step / 1000.0) }, figure(14.0), SNOW);
            super::chart::halo(&painter, bar[0] - vec2(words.size().x + 8.0, words.size().y / 2.0), &words, SNOW);
            ui.horizontal(|ui| {
                let mut tool = |label: &str, key: Option<&str>, width: f32| {
                    let mut b = Button::new(label, Kind::Quiet).width(width);
                    b.key = key;
                    let (rect, _) = (egui::Rect::from_min_size(ui.cursor().min, vec2(width, 36.0)), ());
                    ui.painter().rect_filled(rect, 7.0, faint(SLATE, SOLID));
                    b.show(ui).clicked()
                };
                if tool("+", None, 38.0) {
                    self.zoom(table, 1.0 / 1.6, None, rect);
                }
                if tool("−", None, 38.0) {
                    self.zoom(table, 1.6, None, rect);
                }
                if tool("My truck", None, 96.0) {
                    self.centre(table.trip);
                }
                if tool("Whole journey", None, 134.0) {
                    let b = table.land.bounds;
                    let to = self.fit(b.x0, b.z0, b.x1, b.z1);
                    self.go(to);
                }
            });
        });
        // Whoever made the map is named on it.
        let short = CREDITS[0].split_once("© ").and_then(|(_, rest)| rest.split_once(',')).map_or("", |(who, _)| who);
        Area::new(Id::new("map credit")).order(Order::Middle).anchor(Align2::RIGHT_TOP, vec2(-70.0, MARGIN - 8.0)).fade_in(false).show(ctx, |ui| {
            ui.set_opacity(shown);
            let words = ui.painter().layout_no_wrap(format!("© {short} and others"), body(12.5), SNOW);
            let (rect, response) = ui.allocate_exact_size(words.size() + vec2(14.0, 6.0), Sense::click());
            ui.painter().rect_filled(rect, 5.0, faint(SLATE, if response.hovered() { SOLID } else { 0.6 }));
            if response.has_focus() {
                ring(ui.painter(), rect, 5.0);
            }
            ui.painter().galley(rect.min + vec2(7.0, 3.0), words, SNOW);
            if response.clicked() {
                out.go(Screen::Credits);
            }
        });
    }
}

/// Words that are made smaller rather than cut off.
fn fitted(painter: &Painter, at: Pos2, most: f32, text: &str, size: f32) {
    let mut font = body(size);
    let mut galley = painter.layout_no_wrap(text.to_owned(), font.clone(), SNOW);
    if galley.size().x > most {
        font.size = (size * most / galley.size().x).max(11.0);
        galley = painter.layout_no_wrap(text.to_owned(), font, SNOW);
    }
    painter.galley(at - vec2(0.0, galley.size().y / 2.0), galley, SNOW);
}

fn tell_of(land: &Land, way: &Arc<Way>) -> Told {
    const SAMPLES: usize = 160;
    let heights = (0..SAMPLES)
        .map(|k| {
            let (road, sample) = way.sample_at(way.metres * k as f64 / (SAMPLES - 1) as f64);
            (land.roads[road].y[sample] * REAL_HEIGHT) as f32
        })
        .collect();
    let places = &land.data.places;
    let towns: Vec<&str> = way.passes.iter().filter(|p| p.at > 200.0 && places[p.place].name != way.to.name && places[p.place].kind != PlaceKind::Village).map(|p| places[p.place].name.as_str()).collect();
    // At most five names, spread over the whole way.
    const MOST: usize = 5;
    let few: Vec<&str> = if towns.len() <= MOST { towns } else { (0..MOST).map(|i| towns[(i * (towns.len() - 1) + (MOST - 1) / 2) / (MOST - 1)]).collect() };
    let by = if few.is_empty() { String::new() } else { format!("By {}", few.join(", ")) };
    Told { way: way.clone(), heights, by }
}

/// Kinds of road, as the map draws them.
fn roads(painter: &Painter, rect: Rect) {
    painter.hline(rect.x_range(), rect.min.y - 10.0, Stroke::new(1.0, faint(SNOW, 0.1)));
    for (k, road) in ROADS.iter().enumerate() {
        let at = rect.min + vec2((k % 2) as f32 * rect.width() * 0.5, 11.0 + (k / 2) as f32 * 24.0);
        let ends = [at, at + vec2(26.0, 0.0)];
        if road.dashed {
            painter.extend(egui::Shape::dashed_line(&ends, Stroke::new(road.wide + 0.4, road.fill), 5.0, 4.0));
        } else {
            painter.line_segment(ends, Stroke::new(road.wide, road.fill));
        }
        painter.text(at + vec2(36.0, 0.0), Align2::LEFT_CENTER, road.name, body(13.5), MIST);
    }
}

impl Chosen {
    /// What the game has to know about it.
    pub fn action(self, land: &Land, guide: &Guide) -> Option<UiAction> {
        match self {
            Chosen::Place(n) => Some(UiAction::SetDestination(Some(land.data.places[n].name.clone()))),
            Chosen::Nothing => Some(UiAction::SetDestination(None)),
            Chosen::Travel => guide.destination().map(|p| UiAction::TravelTo { place: p.name.clone() }),
        }
    }
}
