//! Where and when to set off.

use crate::cards::{card, dusk, first, frame, hints, wordmark, Out, INNER};
use crate::map::chart::altitude_of;
use crate::model::{DriveMode, Model, UiAction};
use crate::profile::ridge;
use crate::script::{hindi, Scribe};
use crate::theme::*;
use crate::trip_line::clock;
use crate::widgets::*;
use crate::Screen;
use egui::{pos2, vec2, Align2, Area, Context, Id, Order, Pos2, Rect, Sense, Stroke, Ui, WidgetInfo, WidgetType};
use std::f32::consts::PI;
use world::Land;

/// Good places to set off from, by the part of the country they are in.
pub const STARTS: [(&str, &[&str]); 5] = [
    ("The plains", &["Delhi", "Panipat", "Ambala", "Chandigarh"]),
    ("The first hills", &["Kiratpur Sahib", "Shimla", "Narkanda", "Mandi", "Dharamshala"]),
    ("Kullu valley", &["Jalori Pass", "Kullu", "Kasol", "Manali"]),
    ("High passes", &["Marhi", "Rohtang La", "Kunzum La", "Baralacha La"]),
    ("Lahaul, Spiti and Kinnaur", &["Keylong", "Kaza", "Key Monastery", "Nako", "Kalpa"]),
];
pub const HOURS: [(f32, &str); 6] = [(6.0, "Dawn"), (8.0, "Morning"), (13.0, "Midday"), (17.0, "Late afternoon"), (19.0, "Dusk"), (22.0, "Night")];

struct Place {
    name: String,
    region: &'static str,
    /// Real metres above the sea, if the land is known.
    height: Option<i64>,
}

pub struct JourneyCard {
    places: Vec<Place>,
    chosen: usize,
    hour: f32,
    mode: DriveMode,
    /// What the truck last set off from.
    from: (String, f32),
    listing: bool,
    /// Whether the truck has left the place where it was set down.
    pub moved: bool,
}

impl Default for JourneyCard {
    fn default() -> Self {
        let places = STARTS.iter().flat_map(|(region, names)| names.iter().map(|n| Place { name: (*n).into(), region, height: None })).collect();
        Self { places, chosen: 0, hour: 8.0, mode: DriveMode::Journey, from: (String::new(), 8.0), listing: false, moved: false }
    }
}

impl JourneyCard {
    pub fn know(&mut self, land: &Land) {
        for p in &mut self.places {
            p.height = land.data.places.iter().find(|q| q.name == p.name).map(|q| altitude_of(land, q));
        }
    }

    /// Takes over where the truck stands and what time it is.
    pub fn open(&mut self, model: &Model) {
        let hour = model.weather.hour.round() % 24.0;
        self.mode = model.mode;
        self.hour = hour;
        self.listing = false;
        if model.from.is_empty() {
            return;
        }
        if !self.places.iter().any(|p| p.name == model.from) {
            self.places.retain(|p| !p.region.is_empty());
            self.places.insert(0, Place { name: model.from.clone(), region: "", height: Some((model.weather.altitude / 10.0).round() as i64 * 10) });
        }
        self.chosen = self.places.iter().position(|p| p.name == model.from).unwrap_or(0);
        self.from = (model.from.clone(), hour);
    }

    /// True once the player has asked to be somewhere else, or at another time of day.
    fn elsewhere(&self, model: &Model) -> bool {
        self.moved || self.mode != model.mode || (self.mode == DriveMode::Journey && (self.places[self.chosen].name != self.from.0 || self.hour != self.from.1))
    }

    /// Closes the list of towns. Returns false when it was not open.
    pub fn back(&mut self) -> bool {
        std::mem::take(&mut self.listing)
    }

    pub fn show(&mut self, ctx: &Context, model: &Model, scribe: &mut Scribe, shown: f32, fresh: bool, out: &mut Out) -> Vec<Rect> {
        dusk(ctx, 0.42 * shown);
        let screen = ctx.screen_rect();
        let tight = screen.height() < 640.0;
        let gap = if tight { 8.0 } else { 14.0 };
        let elsewhere = self.elsewhere(model);
        let (_, rect) = card(ctx, "start", shown, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            wordmark(ui);
            ui.add_space(gap + 4.0);
            if let Some(i) = choice(ui, "World", &["Himachal journey", "The valley"], self.mode as usize, INNER) {
                self.mode = [DriveMode::Journey, DriveMode::Valley][i];
                self.listing = false;
            }
            ui.add_space(gap);
            match self.mode {
                DriveMode::Journey => self.journey(ui, scribe, gap),
                DriveMode::Valley => self.valley(ui, model, out),
            }
            ui.add_space(gap + 4.0);
            let label = match (elsewhere, self.mode) {
                (false, _) => "Drive".to_owned(),
                (true, DriveMode::Journey) => format!("Go to {}", self.places[self.chosen].name),
                (true, DriveMode::Valley) => "Go to the valley".to_owned(),
            };
            let go = Button::new(&label, Kind::Main).key("Enter").width(INNER).height(44.0).show(ui);
            first(ui, &go, fresh);
            if go.clicked() {
                if elsewhere {
                    let place = if self.mode == DriveMode::Journey { self.places[self.chosen].name.clone() } else { String::new() };
                    self.from = (place.clone(), self.hour);
                    out.act(UiAction::Start { mode: self.mode, place, hour: self.hour });
                } else {
                    out.act(UiAction::Drive);
                }
                self.moved = true;
                out.go(Screen::Drive);
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let names = [("Keys", Screen::Keys), ("Settings", Screen::Settings), ("Map credits", Screen::Credits)];
                let widths: Vec<f32> = names.iter().map(|(n, _)| ui.painter().layout_no_wrap((*n).to_owned(), body(14.0), SNOW).size().x + 20.0).collect();
                ui.add_space(-10.0);
                for ((name, screen), w) in names.into_iter().zip(widths) {
                    if Button::new(name, Kind::Bare).width(w).height(28.0).show(ui).clicked() {
                        out.go(screen);
                    }
                }
            });
        });
        let mut rects = vec![rect];
        if self.listing && self.mode == DriveMode::Journey {
            rects.push(self.list(ctx, rect, shown));
        }
        if screen.width() > 1000.0 {
            let journey: &[(&str, &str)] = &[("W A S D", "Drive"), ("Space", "Handbrake"), ("N", "Map"), ("Esc", "Menu")];
            hints(&ctx.layer_painter(egui::LayerId::background()), screen, screen.max.y - MARGIN - 12.0, journey, shown);
        }
        rects
    }

    fn journey(&mut self, ui: &mut Ui, scribe: &mut Scribe, gap: f32) {
        say(ui, "Set off from", body(14.0), MIST);
        // The name is a button that opens the list of towns.
        let (rect, response) = ui.allocate_exact_size(vec2(INNER, 38.0), Sense::click());
        let place = &self.places[self.chosen];
        response.widget_info(|| WidgetInfo::labeled(WidgetType::ComboBox, true, &place.name));
        let painter = ui.painter().clone();
        let galley = painter.layout_no_wrap(place.name.clone(), strong(29.0), if response.hovered() { MARIGOLD } else { SNOW });
        let end = rect.min.x + galley.size().x;
        painter.galley(pos2(rect.min.x, rect.center().y - galley.size().y / 2.0), galley, SNOW);
        crate::cards::chevron_down(ui, pos2(end + 18.0, rect.center().y + 3.0), self.listing);
        if response.has_focus() {
            ring(&painter, Rect::from_min_max(rect.min, pos2(end + 30.0, rect.max.y)), 6.0);
        }
        if response.clicked() {
            self.listing = !self.listing;
        }
        let (rect, _) = ui.allocate_exact_size(vec2(INNER, 22.0), Sense::hover());
        let mut x = rect.min.x;
        if let Some(name) = hindi(&place.name) {
            let wide = scribe.line(&painter, pos2(x, rect.center().y + 5.0), name, 16.0, SNOW);
            x += if wide > 0.0 { wide + 14.0 } else { 0.0 };
        }
        painter.text(pos2(x, rect.center().y), Align2::LEFT_CENTER, place.region, body(14.0), MIST);
        if let Some(h) = place.height {
            painter.text(rect.right_center(), Align2::RIGHT_CENTER, format!("{} m", thousands(h)), figure(17.0), SNOW);
        }
        ui.add_space(gap * 0.5);
        self.heights(ui);
        ui.add_space(gap);
        self.day(ui);
    }

    /// Every town that a journey can start from, by how high it lies. Arrow keys go from one to the next.
    fn heights(&mut self, ui: &mut Ui) {
        let (rect, response) = ui.allocate_exact_size(vec2(INNER, 96.0), Sense::click_and_drag());
        response.widget_info(|| WidgetInfo::labeled(WidgetType::Slider, true, "Towns by height"));
        let painter = ui.painter().clone();
        let most = 5000.0;
        let n = self.places.len();
        // A little air between one part of the country and the next.
        let mut at = Vec::with_capacity(n);
        let mut x = 0.0;
        for (i, p) in self.places.iter().enumerate() {
            if i > 0 {
                x += if self.places[i - 1].region == p.region { 1.0 } else { 1.45 };
            }
            at.push(x);
        }
        let inner = rect.shrink2(vec2(7.0, 0.0));
        let foot = rect.max.y - 1.0;
        let points: Vec<Pos2> = at.iter().zip(&self.places).map(|(a, p)| pos2(inner.min.x + a / x * inner.width(), foot - 8.0 - p.height.unwrap_or(0) as f32 / most * (rect.height() - 18.0))).collect();
        let mut line = vec![pos2(rect.min.x, points[0].y)];
        line.extend(&points);
        line.push(pos2(rect.max.x, points[n - 1].y));
        ridge(&painter, &line, foot, SNOW, 0.24);
        painter.line(line, Stroke::new(1.5, faint(SNOW, 0.62)));

        let nearest = |p: Pos2| (0..n).min_by(|&a, &b| (points[a].x - p.x).abs().total_cmp(&(points[b].x - p.x).abs())).unwrap_or(0);
        let over = response.hover_pos().map(nearest);
        for (i, p) in points.iter().enumerate() {
            if i != self.chosen {
                painter.circle_filled(*p, if over == Some(i) { 4.5 } else { 2.6 }, SNOW);
            }
        }
        // The chosen one slides from peak to peak.
        let id = response.id;
        let here = pos2(ui.ctx().animate_value_with_time(id.with("x"), points[self.chosen].x, 0.16), ui.ctx().animate_value_with_time(id.with("y"), points[self.chosen].y, 0.16));
        painter.line_segment([here, pos2(here.x, foot)], Stroke::new(1.6, MARIGOLD));
        painter.circle_filled(here, 5.5, MARIGOLD);
        if response.has_focus() {
            painter.circle_stroke(here, 9.5, Stroke::new(2.0, MARIGOLD));
        }
        if let Some(i) = over.filter(|i| *i != self.chosen) {
            let galley = painter.layout_no_wrap(self.places[i].name.clone(), strong(13.0), SNOW);
            let size = galley.size() + vec2(14.0, 6.0);
            let x = points[i].x.clamp(rect.min.x + size.x / 2.0, rect.max.x - size.x / 2.0);
            let above = points[i].y - 10.0 - size.y > rect.min.y - 20.0;
            let tag = Rect::from_center_size(pos2(x, if above { points[i].y - 10.0 - size.y / 2.0 } else { points[i].y + 12.0 + size.y / 2.0 }), size);
            painter.rect(tag, 5.0, SLATE, Stroke::new(1.0, faint(SNOW, 0.2)), egui::StrokeKind::Inside);
            painter.galley(tag.min + vec2(7.0, 3.0), galley, SNOW);
        }
        if response.clicked() || response.dragged() {
            if let Some(p) = response.interact_pointer_pos() {
                self.chosen = nearest(p);
            }
        }
        self.chosen = (self.chosen as i32 + arrows(ui, &response)).clamp(0, n as i32 - 1) as usize;
    }

    /// The hours to choose from, on the path of the sun.
    fn day(&mut self, ui: &mut Ui) {
        let mut hours: Vec<(f32, &str)> = HOURS.to_vec();
        if !HOURS.iter().any(|(h, _)| *h == self.from.1) {
            hours.push((self.from.1, "Now"));
            hours.sort_by(|a, b| a.0.total_cmp(&b.0));
        }
        let now = hours.iter().position(|(h, _)| *h == self.hour).unwrap_or(0);
        let (rect, _) = ui.allocate_exact_size(vec2(INNER, 22.0), Sense::hover());
        ui.painter().text(rect.left_center(), Align2::LEFT_CENTER, hours[now].1, strong(16.0), SNOW);
        ui.painter().text(rect.right_center(), Align2::RIGHT_CENTER, clock(self.hour), figure(17.0), SNOW);
        let (rect, response) = ui.allocate_exact_size(vec2(INNER, 50.0), Sense::click_and_drag());
        response.widget_info(|| WidgetInfo::labeled(WidgetType::Slider, true, "Time of day"));
        let painter = ui.painter().clone();
        let inner = rect.shrink2(vec2(7.0, 0.0));
        let horizon = rect.min.y + rect.height() * 0.62;
        let path = |h: f32| pos2(inner.min.x + h / 24.0 * inner.width(), horizon - ((h - 6.0) / 24.0 * 2.0 * PI).sin() * rect.height() * if (6.0..18.0).contains(&h) { 0.46 } else { 0.26 });
        let arc = |from: f32, to: f32| (0..=24).map(|k| path(from + (to - from) * k as f32 / 24.0)).collect::<Vec<_>>();
        painter.hline(rect.x_range(), horizon, Stroke::new(1.0, faint(SNOW, 0.2)));
        ridge(&painter, &arc(6.0, 18.0), horizon, SNOW, 0.13);
        painter.line(arc(0.0, 6.0), Stroke::new(1.3, faint(SNOW, 0.26)));
        painter.line(arc(6.0, 18.0), Stroke::new(1.5, faint(SNOW, 0.62)));
        painter.line(arc(18.0, 24.0), Stroke::new(1.3, faint(SNOW, 0.26)));
        for (i, (h, _)) in hours.iter().enumerate() {
            if i != now {
                painter.circle_filled(path(*h), 2.6, SNOW);
            }
        }
        let at = path(ui.ctx().animate_value_with_time(response.id.with("h"), self.hour, 0.2));
        painter.circle_filled(at, 7.0, MARIGOLD);
        if response.has_focus() {
            painter.circle_stroke(at, 11.0, Stroke::new(2.0, MARIGOLD));
        }
        let mut next = now as i32 + arrows(ui, &response);
        if response.clicked() || response.dragged() {
            if let Some(p) = response.interact_pointer_pos() {
                let near = (0..hours.len()).min_by(|&a, &b| (path(hours[a].0).x - p.x).abs().total_cmp(&(path(hours[b].0).x - p.x).abs()));
                next = near.unwrap_or(now) as i32;
            }
        }
        self.hour = hours[next.clamp(0, hours.len() as i32 - 1) as usize].0;
    }

    fn valley(&mut self, ui: &mut Ui, model: &Model, out: &mut Out) {
        tell(ui, "One valley, a creek to ford and a trail to the top. Practise alone, or share it with up to three friends and race the clock.", 15.0, SNOW);
        ui.add_space(12.0);
        if model.lobby.available || model.mode != DriveMode::Valley {
            let friends = Button::new("Drive with friends", Kind::Quiet).enabled(model.lobby.available).width(INNER).show(ui);
            if friends.clicked() {
                out.go(Screen::Friends);
            }
        }
    }

    /// All towns by name, beside the card.
    fn list(&mut self, ctx: &Context, card: Rect, shown: f32) -> Rect {
        const COLUMN: f32 = 158.0;
        const ROW: f32 = 27.0;
        let mut pick = None;
        let inner = Area::new(Id::new("towns")).order(Order::Middle).fade_in(true).fixed_pos(pos2(card.max.x + 10.0, card.min.y)).constrain_to(ctx.screen_rect().shrink(MARGIN - 8.0)).show(ctx, |ui| {
            ui.set_opacity(shown);
            let mut plate = frame();
            plate.inner_margin = egui::Margin::same(12);
            plate.show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                    for part in [0..3, 3..5] {
                        ui.vertical(|ui| {
                            ui.set_width(COLUMN);
                            for (k, (region, names)) in STARTS[part].iter().enumerate() {
                                if k > 0 {
                                    ui.add_space(8.0);
                                }
                                let (rect, _) = ui.allocate_exact_size(vec2(COLUMN, 22.0), Sense::hover());
                                ui.painter().text(rect.left_center() + vec2(8.0, 0.0), Align2::LEFT_CENTER, region, body(13.0), MIST);
                                for name in *names {
                                    let Some(i) = self.places.iter().position(|p| p.name == *name) else { continue };
                                    let (rect, response) = line(ui, name, ROW, i == self.chosen);
                                    ui.painter().text(rect.left_center() + vec2(8.0, 0.0), Align2::LEFT_CENTER, name, strong(14.5), SNOW);
                                    if let Some(h) = self.places[i].height {
                                        ui.painter().text(rect.right_center() - vec2(8.0, 0.0), Align2::RIGHT_CENTER, thousands(h), figure(14.0), MIST);
                                    }
                                    if response.clicked() {
                                        pick = Some(i);
                                    }
                                }
                            }
                        });
                    }
                });
            })
        });
        if let Some(i) = pick {
            self.chosen = i;
            self.listing = false;
        }
        inner.inner.response.rect
    }
}
