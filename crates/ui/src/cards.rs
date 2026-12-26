//! The cards on the left: menu, settings, keys and map credits. They share one place and one shape with the start card.

use crate::controls::{Control, DRIVING, LOOKING, TOGETHER, TRAVELLING};
use crate::icons;
use crate::model::{DriveMode, Model, Quality, RunPhase, UiAction};
use crate::theme::*;
use crate::widgets::*;
use crate::Screen;
use egui::{pos2, vec2, Align2, Area, Context, CornerRadius, Frame, Id, Key, Margin, Mesh, Order, Rect, Sense, Shadow, Stroke, Ui};

/// What came of drawing a screen.
#[derive(Default)]
pub struct Out {
    pub actions: Vec<UiAction>,
    pub go: Option<Screen>,
    pub say: Option<String>,
}

impl Out {
    pub fn act(&mut self, action: UiAction) {
        self.actions.push(action);
    }

    pub fn go(&mut self, screen: Screen) {
        self.go = Some(screen);
    }
}

/// Width of the words on a card.
pub const INNER: f32 = 344.0;
const PAD: f32 = 20.0;

/// Darkens the left side of the picture, where the cards are.
pub fn dusk(ctx: &Context, strength: f32) {
    let screen = ctx.screen_rect();
    let mut mesh = Mesh::default();
    let far = (INNER + PAD * 2.0 + MARGIN) * 2.1;
    for (k, share) in [1.0, 0.86, 0.55, 0.24, 0.07, 0.0].into_iter().enumerate() {
        let x = screen.min.x + far * k as f32 / 5.0;
        let ink = egui::Color32::from_black_alpha((strength * share * 255.0) as u8);
        mesh.colored_vertex(pos2(x, screen.min.y), ink);
        mesh.colored_vertex(pos2(x, screen.max.y), ink);
        if k > 0 {
            let n = 2 * k as u32;
            mesh.add_triangle(n - 2, n - 1, n);
            mesh.add_triangle(n, n - 1, n + 1);
        }
    }
    ctx.layer_painter(egui::LayerId::background()).add(mesh);
}

pub fn frame() -> Frame {
    Frame::NONE
        .fill(faint(SLATE, SOLID + 0.02))
        .stroke(Stroke::new(1.0, faint(SNOW, 0.09)))
        .corner_radius(CornerRadius::same(12))
        .shadow(Shadow { offset: [0, 6], blur: 30, spread: 0, color: egui::Color32::from_black_alpha(80) })
        .inner_margin(Margin::same(PAD as i8))
}

/// A card on the left. `shown` runs from 0 to 1 while it comes in.
pub fn card<R>(ctx: &Context, id: &str, shown: f32, add: impl FnOnce(&mut Ui) -> R) -> (R, Rect) {
    let screen = ctx.screen_rect();
    let inner = Area::new(Id::new(id))
        .order(Order::Middle)
        .fade_in(false)
        .constrain(false)
        .anchor(Align2::LEFT_CENTER, vec2(MARGIN - 14.0 * (1.0 - shown), 0.0))
        .show(ctx, |ui| {
            ui.set_opacity(shown);
            frame().show(ui, |ui| {
                ui.set_width(INNER);
                let most = screen.height() - 2.0 * MARGIN - 2.0 * PAD;
                egui::ScrollArea::vertical().max_height(most).show(ui, |ui| add(ui)).inner
            })
        });
    let framed = inner.inner;
    (framed.inner, framed.response.rect)
}

/// Heading of a card that leads back to the one before.
pub fn heading(ui: &mut Ui, title: &str, back: Option<(&str, &mut bool)>) {
    ui.horizontal(|ui| {
        ui.set_height(30.0);
        let (rect, _) = ui.allocate_exact_size(vec2(INNER - if back.is_some() { 74.0 } else { 0.0 }, 30.0), Sense::hover());
        ui.painter().text(rect.left_center(), Align2::LEFT_CENTER, title, strong(22.0), SNOW);
        if let Some((key, pressed)) = back {
            ui.spacing_mut().item_spacing.x = 0.0;
            *pressed |= Button::new("Back", Kind::Bare).key(key).width(74.0).height(30.0).show(ui).clicked();
        }
    });
    ui.add_space(8.0);
}

/// Gives the keyboard to the first thing on a card that has just come up.
pub fn first(ui: &Ui, response: &egui::Response, fresh: bool) {
    if fresh {
        ui.memory_mut(|m| m.request_focus(response.id));
    }
}

fn entry(ui: &mut Ui, name: &str, key: Option<&str>) -> egui::Response {
    let (rect, response) = line(ui, name, 38.0, false);
    let painter = ui.painter();
    painter.text(rect.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, name, strong(16.0), SNOW);
    if let Some(key) = key {
        let size = cap_size(painter, key);
        cap(painter, pos2(rect.max.x - 10.0 - size.x, rect.center().y), key, MIST);
    }
    response
}

/// The menu that Esc brings up.
pub fn pause(ctx: &Context, model: &Model, shown: f32, fresh: bool, out: &mut Out) -> Rect {
    dusk(ctx, 0.5 * shown);
    card(ctx, "pause", shown, |ui| {
        heading(ui, "Paused", None);
        ui.spacing_mut().item_spacing.y = 2.0;
        let resume = entry(ui, "Keep driving", Some("Esc"));
        first(ui, &resume, fresh);
        if resume.clicked() {
            out.go(Screen::Drive);
        }
        if model.trip.is_some() && entry(ui, "Route map", Some("N")).clicked() {
            out.go(Screen::Map);
        }
        if entry(ui, "Start somewhere else", None).clicked() {
            out.go(Screen::Start);
        }
        if model.lobby.available && entry(ui, "Drive with friends", None).clicked() {
            out.go(Screen::Friends);
        }
        let run = &model.expedition;
        if run.phase != RunPhase::Lobby && run.roster.iter().any(|d| d.slot == model.lobby.own && d.finish.is_none()) && entry(ui, "Leave this run", None).clicked() {
            out.act(UiAction::Withdraw);
            out.go(Screen::Drive);
        }
        if entry(ui, "Settings", None).clicked() {
            out.go(Screen::Settings);
        }
        if entry(ui, "Keys", None).clicked() {
            out.go(Screen::Keys);
        }
        ui.add_space(6.0);
        rule(ui);
        ui.add_space(6.0);
        if entry(ui, "Quit", None).clicked() {
            out.act(UiAction::Quit);
        }
    })
    .1
}

const LEVELS: [&str; 3] = ["Low", "Medium", "High"];

fn level(q: Quality) -> usize {
    q as usize
}

fn quality(i: usize) -> Quality {
    [Quality::Low, Quality::Medium, Quality::High][i]
}

pub fn settings(ctx: &Context, model: &Model, shown: f32, fresh: bool, from: Screen, out: &mut Out) -> Rect {
    dusk(ctx, 0.5 * shown);
    let now = model.settings;
    const CONTROL: f32 = 196.0;
    let row = |ui: &mut Ui, name: &str, value: Option<String>, add: &mut dyn FnMut(&mut Ui)| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let (rect, _) = ui.allocate_exact_size(vec2(INNER - CONTROL, 34.0), Sense::hover());
            let painter = ui.painter();
            painter.text(rect.left_center(), Align2::LEFT_CENTER, name, body(15.0), SNOW);
            if let Some(value) = value {
                painter.text(rect.right_center() - vec2(12.0, 0.0), Align2::RIGHT_CENTER, value, figure(15.0), MIST);
            }
            add(ui);
        });
    };
    let percent = |v: f32| Some(format!("{:.0}%", v * 100.0));
    card(ctx, "settings", shown, |ui| {
        let mut back = false;
        heading(ui, "Settings", Some(("Esc", &mut back)));
        if back {
            out.go(from);
        }
        ui.spacing_mut().item_spacing.y = 4.0;
        row(ui, "Picture", None, &mut |ui| {
            if let Some(i) = choice(ui, "Picture", &LEVELS, level(now.quality), CONTROL) {
                out.act(UiAction::SetQuality(quality(i)));
            }
        });
        row(ui, "Shadows", None, &mut |ui| {
            if let Some(i) = choice(ui, "Shadows", &LEVELS, level(now.shadows), CONTROL) {
                out.act(UiAction::SetShadows(quality(i)));
            }
        });
        row(ui, "Resolution", percent(now.resolution), &mut |ui| {
            if let Some(v) = slider(ui, "Resolution", now.resolution, (0.5, 1.0), 0.05, CONTROL) {
                out.act(UiAction::SetResolution(v));
            }
        });
        row(ui, "Traffic", percent(now.traffic), &mut |ui| {
            if let Some(v) = slider(ui, "Traffic", now.traffic, (0.0, 1.5), 0.1, CONTROL) {
                out.act(UiAction::SetTraffic(v));
            }
        });
        ui.add_space(4.0);
        rule(ui);
        ui.add_space(4.0);
        row(ui, "Volume", percent(now.volume), &mut |ui| {
            if let Some(v) = slider(ui, "Volume", now.volume, (0.0, 1.0), 0.05, CONTROL) {
                out.act(UiAction::SetVolume(v));
            }
        });
        let mut toggle = |ui: &mut Ui, name: &str, on: bool| {
            let mut pressed = false;
            row(ui, name, None, &mut |ui| {
                ui.add_space(CONTROL - 40.0);
                pressed = switch(ui, name, on);
            });
            pressed
        };
        if toggle(ui, "Sound", !now.muted) {
            out.act(UiAction::SetMuted(!now.muted));
        }
        if toggle(ui, "Full screen", now.fullscreen) {
            out.act(UiAction::SetFullscreen(!now.fullscreen));
        }
    })
    .1
}

pub fn keys(ctx: &Context, model: &Model, shown: f32, from: Screen, out: &mut Out) -> Rect {
    dusk(ctx, 0.5 * shown);
    card(ctx, "keys", shown, |ui| {
        let mut back = false;
        heading(ui, "Keys", Some(("Esc", &mut back)));
        if back {
            out.go(from);
        }
        let extra: &[Control] = if model.mode == DriveMode::Journey { &TRAVELLING } else { &TOGETHER };
        for (keys, does) in DRIVING.iter().chain(extra).chain(&LOOKING) {
            let (rect, _) = ui.allocate_exact_size(vec2(INNER, 25.0), Sense::hover());
            let mut x = rect.min.x;
            for key in keys.split(' ') {
                x = cap(ui.painter(), pos2(x, rect.center().y), key, SNOW) + 5.0;
            }
            ui.painter().text(pos2(rect.min.x + 84.0, rect.center().y), Align2::LEFT_CENTER, does, body(15.0), SNOW);
        }
    })
    .1
}

/// Who made the maps that this world was built from. The last two notices are worded as their owners ask.
pub const CREDITS: [&str; 3] = [
    "Roads, rivers and towns © OpenStreetMap contributors, under the Open Database Licence.",
    "Heights © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018 provided under COPERNICUS by the European Union and ESA; all rights reserved.",
    "Land cover © ESA WorldCover project 2021 / Contains modified Copernicus Sentinel data (2021) processed by ESA WorldCover consortium, under CC BY 4.0.",
];

pub fn credits(ctx: &Context, shown: f32, from: Screen, out: &mut Out) -> Rect {
    dusk(ctx, 0.5 * shown);
    card(ctx, "credits", shown, |ui| {
        let mut back = false;
        heading(ui, "Map credits", Some(("Esc", &mut back)));
        if back {
            out.go(from);
        }
        for credit in CREDITS {
            tell(ui, credit, 14.0, SNOW);
            ui.add_space(8.0);
        }
    })
    .1
}

/// A question or a notice in the middle of the screen. The number of the button that was pressed comes back.
pub fn notice(ctx: &Context, id: &str, title: &str, detail: &str, buttons: &[(&str, Option<&str>)]) -> (Option<usize>, Rect) {
    let shown = ctx.animate_bool_with_time(Id::new((id, "shown")), true, 0.2);
    let wide = 380f32.min(ctx.screen_rect().width() - 80.0);
    let inner = Area::new(Id::new(id)).order(Order::Foreground).fade_in(false).anchor(Align2::CENTER_CENTER, vec2(0.0, -20.0)).show(ctx, |ui| {
        ui.set_opacity(shown);
        frame().show(ui, |ui| {
            ui.set_width(wide);
            tell(ui, title, 22.0, SNOW);
            ui.add_space(2.0);
            tell(ui, detail, 15.0, MIST);
            let mut pressed = None;
            if !buttons.is_empty() {
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    for (i, (label, key)) in buttons.iter().enumerate() {
                        let mut b = Button::new(label, if i == 0 && buttons.len() > 1 { Kind::Main } else { Kind::Quiet });
                        b.key = *key;
                        let width = b.natural(ui.painter());
                        if b.width(width).show(ui).clicked() {
                            pressed = Some(i);
                        }
                    }
                });
            }
            pressed
        })
    });
    (inner.inner.inner, inner.inner.response.rect)
}

/// A line of keys along the right side, for somebody who has just arrived. `y` is its middle.
pub fn hints(painter: &egui::Painter, screen: Rect, y: f32, list: &[(&str, &str)], strength: f32) {
    if strength < 0.02 {
        return;
    }
    let mut p = painter.clone();
    p.multiply_opacity(strength);
    let words: Vec<_> = list.iter().map(|(_, does)| p.layout_no_wrap((*does).to_owned(), body(14.0), SNOW)).collect();
    let wide: f32 = list.iter().zip(&words).map(|((keys, _), w)| keys.split(' ').map(|k| cap_size(&p, k).x + 4.0).sum::<f32>() + 4.0 + w.size().x).sum::<f32>() + 20.0 * (list.len() - 1) as f32;
    let mut x = screen.max.x - MARGIN - wide;
    shade(&p, Rect::from_min_max(pos2(x - 50.0, y - 40.0), pos2(screen.max.x + 40.0, y + 40.0)), 0.5);
    for ((keys, _), w) in list.iter().zip(words) {
        for key in keys.split(' ') {
            x = cap(&p, pos2(x, y), key, SNOW) + 4.0;
        }
        let size = w.size();
        p.galley(pos2(x + 4.0, y - size.y / 2.0), w, SNOW);
        x += 4.0 + size.x + 20.0;
    }
}

/// Whether a key without Shift, Command and the like was pressed just now. It is taken away from everything else.
pub fn pressed(ctx: &Context, key: Key) -> bool {
    ctx.input_mut(|i| {
        let mut hit = false;
        i.events.retain(|e| {
            let this = matches!(e, egui::Event::Key { key: k, pressed: true, repeat: false, modifiers, .. } if *k == key && !modifiers.any());
            hit |= this;
            !this
        });
        hit
    })
}

/// The name of the game with its road.
pub fn wordmark(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(INNER, 32.0), Sense::hover());
    mark(ui.painter(), Rect::from_min_size(rect.min + vec2(0.0, 2.0), vec2(28.0, 28.0)), MARIGOLD);
    ui.painter().text(rect.min + vec2(40.0, 16.0), Align2::LEFT_CENTER, "Switchback", strong(28.0), SNOW);
}

pub fn chevron_down(ui: &Ui, at: egui::Pos2, open: bool) {
    icons::chevron(ui.painter(), at, 7.0, if open { -std::f32::consts::FRAC_PI_2 } else { std::f32::consts::FRAC_PI_2 }, SNOW);
}
