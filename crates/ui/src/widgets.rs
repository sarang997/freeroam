//! Buttons, sliders and the other things that can be pressed. All of them can be reached with Tab and worked with
//! Space, Enter and the arrow keys.

use crate::theme::*;
use egui::{pos2, vec2, Align2, Color32, EventFilter, Key, Painter, Pos2, Rect, Response, Sense, Stroke, StrokeKind, TextEdit, Ui, Vec2, WidgetInfo, WidgetType};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The one thing to do next. At most one on a screen.
    Main,
    Quiet,
    /// Only words, until the pointer is over them.
    Bare,
}

/// The ring around whatever the keyboard is on.
pub fn ring(painter: &Painter, rect: Rect, radius: f32) {
    painter.rect_stroke(rect.expand(3.0), radius + 3.0, Stroke::new(2.0, MARIGOLD), StrokeKind::Inside);
}

fn named(response: &Response, kind: WidgetType, name: &str) {
    response.widget_info(|| WidgetInfo::labeled(kind, response.enabled(), name));
}

/// Size of a key cap for some letters.
pub fn cap_size(painter: &Painter, key: &str) -> Vec2 {
    let w = painter.layout_no_wrap(key.to_owned(), figure(13.0), SNOW).size().x;
    vec2((w + 11.0).max(20.0), 20.0)
}

/// A key as it looks on the keyboard. Returns where it ends.
pub fn cap(painter: &Painter, left: Pos2, key: &str, ink: Color32) -> f32 {
    let size = cap_size(painter, key);
    let rect = Rect::from_min_size(pos2(left.x, left.y - size.y / 2.0), size);
    painter.rect(rect, 4.0, faint(ink, 0.1), Stroke::new(1.0, faint(ink, 0.42)), StrokeKind::Inside);
    painter.text(rect.center() + vec2(0.0, 0.5), Align2::CENTER_CENTER, key, figure(13.0), ink);
    rect.max.x
}

pub struct Button<'a> {
    pub label: &'a str,
    pub key: Option<&'a str>,
    pub kind: Kind,
    /// Takes the whole width when nothing is given.
    pub width: Option<f32>,
    pub height: f32,
    pub enabled: bool,
}

impl<'a> Button<'a> {
    pub fn new(label: &'a str, kind: Kind) -> Self {
        Self { label, key: None, kind, width: None, height: 36.0, enabled: true }
    }

    pub fn key(mut self, key: &'a str) -> Self {
        self.key = Some(key);
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    pub fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Width that the words need.
    pub fn natural(&self, painter: &Painter) -> f32 {
        let text = painter.layout_no_wrap(self.label.to_owned(), strong(15.0), SNOW).size().x;
        text + 28.0 + self.key.map_or(0.0, |k| cap_size(painter, k).x + 10.0)
    }

    pub fn show(self, ui: &mut Ui) -> Response {
        let width = self.width.unwrap_or_else(|| ui.available_width());
        let sense = if self.enabled { Sense::click() } else { Sense::hover() };
        let (rect, response) = ui.allocate_exact_size(vec2(width, self.height), sense);
        named(&response, WidgetType::Button, self.label);
        let warm = ui.ctx().animate_bool_with_time(response.id.with("warm"), response.hovered() && self.enabled, 0.12);
        let pressed = if response.is_pointer_button_down_on() { 1.0 } else { 0.0 };
        let (fill, ink) = match self.kind {
            Kind::Main if self.enabled => (mix(mix(MARIGOLD, Color32::WHITE, warm * 0.22), SOOT, pressed * 0.12), SOOT),
            Kind::Main => (faint(SNOW, 0.12), MIST),
            Kind::Quiet => (faint(SNOW, 0.09 + 0.08 * warm - 0.03 * pressed), if self.enabled { SNOW } else { MIST }),
            Kind::Bare => (faint(SNOW, 0.09 * warm), mix(MIST, SNOW, warm)),
        };
        let painter = ui.painter();
        painter.rect_filled(rect, 7.0, fill);
        if response.has_focus() {
            ring(painter, rect, 7.0);
        }
        let font = if self.kind == Kind::Bare { body(14.0) } else { strong(15.0) };
        match self.key {
            None => {
                painter.text(rect.center(), Align2::CENTER_CENTER, self.label, font, ink);
            }
            Some(key) if self.width.is_none() || width > self.natural(painter) + 40.0 => {
                // On a wide button the words start at the left and the key stands at the right.
                painter.text(pos2(rect.min.x + 14.0, rect.center().y), Align2::LEFT_CENTER, self.label, font, ink);
                let size = cap_size(painter, key);
                cap(painter, pos2(rect.max.x - 10.0 - size.x, rect.center().y), key, ink);
            }
            Some(key) => {
                let galley = painter.layout_no_wrap(self.label.to_owned(), font, ink);
                let whole = galley.size().x + 10.0 + cap_size(painter, key).x;
                let x = rect.center().x - whole / 2.0;
                let w = galley.size().x;
                painter.galley(pos2(x, rect.center().y - galley.size().y / 2.0), galley, ink);
                cap(painter, pos2(x + w + 10.0, rect.center().y), key, ink);
            }
        }
        response
    }
}

/// One line of words.
pub fn say(ui: &mut Ui, text: &str, font: egui::FontId, colour: Color32) -> Response {
    ui.add(egui::Label::new(egui::RichText::new(text).font(font).color(colour)).selectable(false))
}

/// Several lines of words.
pub fn tell(ui: &mut Ui, text: &str, size: f32, colour: Color32) -> Response {
    ui.add(egui::Label::new(egui::RichText::new(text).font(body(size)).color(colour).line_height(Some(size * 1.42))).selectable(false).wrap())
}

pub fn rule(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, faint(SNOW, 0.1));
}

/// One of a few, side by side. Returns the one that was chosen just now.
pub fn choice(ui: &mut Ui, id: &str, names: &[&str], chosen: usize, width: f32) -> Option<usize> {
    let (rect, response) = ui.allocate_exact_size(vec2(width, 32.0), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::Default);
    named(&response, WidgetType::RadioButton, names.get(chosen).copied().unwrap_or(id));
    let each = width / names.len() as f32;
    let slide = ui.ctx().animate_value_with_time(response.id.with("slide"), chosen as f32, 0.14);
    let painter = ui.painter();
    painter.rect_filled(rect, 7.0, faint(SNOW, 0.08));
    let thumb = Rect::from_min_size(rect.min + vec2(slide * each, 0.0), vec2(each, rect.height())).shrink(3.0);
    painter.rect_filled(thumb, 5.0, faint(SNOW, 0.2));
    if response.has_focus() {
        ring(painter, rect, 7.0);
    }
    let over = response.hover_pos().map(|p| (((p.x - rect.min.x) / each) as usize).min(names.len() - 1));
    for (i, name) in names.iter().enumerate() {
        let at = pos2(rect.min.x + (i as f32 + 0.5) * each, rect.center().y);
        let ink = if i == chosen || over == Some(i) { SNOW } else { MIST };
        painter.text(at, Align2::CENTER_CENTER, name, if i == chosen { strong(14.0) } else { body(14.0) }, ink);
    }
    if response.clicked() {
        if let Some(p) = response.interact_pointer_pos() {
            let i = (((p.x - rect.min.x) / each) as usize).min(names.len() - 1);
            return (i != chosen).then_some(i);
        }
        // Space and Enter go round.
        return Some((chosen + 1) % names.len());
    }
    let step = arrows(ui, &response);
    let next = (chosen as i32 + step).clamp(0, names.len() as i32 - 1) as usize;
    (step != 0 && next != chosen).then_some(next)
}

/// How many times the left and right arrows were pressed for something that has the keyboard.
pub fn arrows(ui: &Ui, response: &Response) -> i32 {
    if !response.has_focus() {
        return 0;
    }
    ui.memory_mut(|m| m.set_focus_lock_filter(response.id, EventFilter { horizontal_arrows: true, ..Default::default() }));
    ui.input(|i| i.num_presses(Key::ArrowRight) as i32 - i.num_presses(Key::ArrowLeft) as i32)
}

/// A value on a line. `step` is what one press of an arrow key adds. Returns the new value.
pub fn slider(ui: &mut Ui, name: &str, value: f32, range: (f32, f32), step: f32, width: f32) -> Option<f32> {
    let (rect, response) = ui.allocate_exact_size(vec2(width, 28.0), Sense::click_and_drag());
    named(&response, WidgetType::Slider, name);
    let (from, to) = range;
    let track = Rect::from_min_max(pos2(rect.min.x + 8.0, rect.center().y - 1.5), pos2(rect.max.x - 8.0, rect.center().y + 1.5));
    let share = ((value - from) / (to - from)).clamp(0.0, 1.0);
    let knob = pos2(track.min.x + share * track.width(), track.center().y);
    let warm = ui.ctx().animate_bool_with_time(response.id.with("warm"), response.hovered() || response.dragged(), 0.12);
    let painter = ui.painter();
    painter.rect_filled(track, 1.5, faint(SNOW, 0.2));
    painter.rect_filled(Rect::from_min_max(track.min, pos2(knob.x, track.max.y)), 1.5, SNOW);
    painter.circle_filled(knob, 7.0 + warm, SNOW);
    if response.has_focus() {
        painter.circle_stroke(knob, 11.0, Stroke::new(2.0, MARIGOLD));
    }
    let snap = |v: f32| ((v / step).round() * step).clamp(from, to);
    let next = match response.interact_pointer_pos() {
        Some(p) if response.dragged() || response.clicked() => snap(from + (p.x - track.min.x) / track.width() * (to - from)),
        _ => snap(value + arrows(ui, &response) as f32 * step),
    };
    ((next - value).abs() > step * 0.25).then_some(next)
}

/// On or off. Returns true when it was pressed.
pub fn switch(ui: &mut Ui, name: &str, on: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(40.0, 24.0), Sense::click());
    named(&response, WidgetType::Checkbox, name);
    let t = ui.ctx().animate_bool_with_time(response.id.with("on"), on, 0.14);
    let painter = ui.painter();
    painter.rect_filled(rect, 12.0, mix(faint(SNOW, 0.2), MARIGOLD, t));
    painter.circle_filled(pos2(rect.min.x + 12.0 + t * 16.0, rect.center().y), 8.5, mix(SNOW, SOOT, t));
    if response.has_focus() {
        ring(painter, rect, 12.0);
    }
    response.clicked()
}

/// A line to type on.
pub fn field(ui: &mut Ui, id: egui::Id, text: &mut String, hint: &str, most: usize, width: f32) -> Response {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 38.0), Sense::hover());
    let lit = ui.memory(|m| m.has_focus(id));
    let line = if lit { Stroke::new(2.0, MARIGOLD) } else { Stroke::new(1.0, faint(SNOW, 0.28)) };
    ui.painter().rect(rect, 7.0, faint(Color32::BLACK, 0.28), line, StrokeKind::Inside);
    let edit = TextEdit::singleline(text).id(id).frame(false).font(body(16.0)).text_color(SNOW).char_limit(most).hint_text(egui::RichText::new(hint).font(body(16.0)).color(faint(MIST, 0.8)));
    ui.put(rect.shrink2(vec2(12.0, 0.0)), edit.vertical_align(egui::Align::Center).desired_width(rect.width() - 24.0))
}

/// A line of a list, lit while the pointer or the keyboard is on it.
pub fn line(ui: &mut Ui, name: &str, height: f32, chosen: bool) -> (Rect, Response) {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    named(&response, WidgetType::SelectableLabel, name);
    let warm = ui.ctx().animate_bool_with_time(response.id.with("warm"), response.hovered(), 0.1);
    let painter = ui.painter();
    if chosen || warm > 0.0 {
        painter.rect_filled(rect, 6.0, faint(SNOW, if chosen { 0.14 } else { 0.08 * warm }));
    }
    if response.has_focus() {
        painter.rect_stroke(rect, 6.0, Stroke::new(2.0, MARIGOLD), StrokeKind::Inside);
    }
    (rect, response)
}
