//! The timed run in the valley: its start, its countdown, its gates and its result.

use crate::cards::{frame, Out};
use crate::icons;
use crate::model::{DriveMode, ExpeditionState, Model, RunPhase, RunResult, UiAction};
use crate::theme::*;
use crate::widgets::*;
use egui::{pos2, vec2, Align2, Area, Context, Id, Order, Painter, Pos2, Rect, Sense};

const TICK_RATE: u64 = 60;

/// Minutes and seconds, with tenths where they matter.
pub fn format_time(ticks: u64, tenths: bool) -> String {
    let total = ticks * 10 / TICK_RATE;
    let (minutes, rest) = (total / 600, total % 600);
    if tenths { format!("{minutes}:{:02}.{}", rest / 10, rest % 10) } else { format!("{minutes}:{:02}", rest / 10) }
}

pub fn plural(n: u32, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn list(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [most @ .., last] => format!("{} and {last}", most.join(", ")),
    }
}

/// What the button of the run would do, and what there is to know about it.
struct Standing {
    act: Option<(&'static str, UiAction)>,
    note: String,
}

fn standing(model: &Model) -> Standing {
    let run = &model.expedition;
    let own = model.lobby.own;
    let name = |slot: usize| model.lobby.roster.iter().find(|r| r.slot == slot).map_or_else(|| format!("Driver {}", slot + 1), |r| r.callsign.clone());
    let shared = model.lobby.roster.len() > 1;
    let ready = run.ready.contains(&own);
    let mine = run.roster.iter().find(|d| d.slot == own);
    match (run.phase, mine) {
        (RunPhase::Lobby, _) => {
            let waiting: Vec<String> = model.lobby.roster.iter().filter(|r| r.slot != own && !run.ready.contains(&r.slot)).map(|r| name(r.slot)).collect();
            let others: Vec<String> = run.ready.iter().filter(|s| **s != own).map(|s| name(*s)).collect();
            let label = if !shared { "Start a timed run" } else if ready { "Not ready after all" } else { "Ready for a timed run" };
            let note = if ready && !waiting.is_empty() {
                format!("Waiting for {}", list(&waiting))
            } else if !others.is_empty() {
                format!("{} {} ready", list(&others), if others.len() == 1 { "is" } else { "are" })
            } else {
                String::new()
            };
            Standing { act: Some((label, UiAction::Ready(!ready))), note }
        }
        (_, None) => Standing { act: None, note: "You are helping. The next run includes you.".into() },
        (_, Some(d)) if d.finish.is_some() => {
            let behind: Vec<String> = run.roster.iter().filter(|d| d.finish.is_none()).map(|d| name(d.slot)).collect();
            Standing { act: None, note: format!("You are at the top. Waiting for {}", list(&behind)) }
        }
        _ => Standing { act: None, note: String::new() },
    }
}

#[derive(Default)]
pub struct ExpeditionPanel {
    /// Start tick of the run whose result has been put away.
    dismissed: Option<u64>,
    go_until: f64,
    counted: u64,
    pulse: f32,
}

impl ExpeditionPanel {
    /// The result that is waiting to be read, if there is one.
    pub fn result<'a>(&self, model: &'a Model) -> Option<&'a RunResult> {
        let run = &model.expedition;
        run.result.as_ref().filter(|_| run.phase == RunPhase::Lobby && self.dismissed != Some(run.start))
    }

    pub fn dismiss(&mut self, model: &Model) {
        self.dismissed = Some(model.expedition.start);
    }

    /// Enter: ready to go, or not after all.
    pub fn press(&self, model: &Model, out: &mut Out) {
        if model.mode == DriveMode::Valley && model.expedition.phase == RunPhase::Lobby {
            out.act(UiAction::Ready(!model.expedition.ready.contains(&model.lobby.own)));
        }
    }

    /// Time and next gate, at the top of the screen where journeys have their trip line.
    pub fn line(&self, painter: &Painter, top: Pos2, model: &Model) -> Option<Rect> {
        let run = &model.expedition;
        if run.checkpoints == 0 {
            return None;
        }
        let gate = next_gate(run);
        let running = run.phase == RunPhase::Running;
        let own = run.roster.iter().find(|d| d.slot == model.lobby.own);
        let time = running.then(|| painter.layout_no_wrap(format_time(own.and_then(|d| d.finish).unwrap_or(run.tick.saturating_sub(run.start)), false), figure(26.0), SNOW));
        let words = painter.layout_no_wrap(gate, strong(16.0), SNOW);
        let recoveries: u32 = run.roster.iter().map(|d| d.recoveries).sum();
        let note = (running && recoveries > 0).then(|| painter.layout_no_wrap(plural(recoveries, "recovery", "recoveries"), body(14.0), MIST));
        let mut wide = 32.0 + words.size().x;
        for g in [&time, &note].into_iter().flatten() {
            wide += g.size().x + 16.0;
        }
        let rect = snap(painter, Align2::CENTER_TOP.anchor_size(top, vec2(wide, 44.0)));
        panel(painter, rect);
        let mut x = rect.min.x + 16.0;
        for g in [time, Some(words), note].into_iter().flatten() {
            let size = g.size();
            painter.galley(pos2(x, rect.center().y - size.y / 2.0), g, SNOW);
            x += size.x + 16.0;
        }
        Some(rect)
    }

    /// The offer to start a run, in the upper right corner under the roster.
    pub fn offer(&self, painter: &Painter, corner: Pos2, model: &Model) -> Option<Rect> {
        if model.mode != DriveMode::Valley || self.result(model).is_some() {
            return None;
        }
        let Standing { act, note } = standing(model);
        let words = act.map(|(label, _)| painter.layout_no_wrap(label.to_owned(), body(15.0), SNOW));
        let note = (!note.is_empty()).then(|| painter.layout(note, body(14.0), MIST, 208.0));
        let key = cap_size(painter, "Enter").x;
        let tall = words.as_ref().map_or(0.0, |_| 24.0) + note.as_ref().map_or(0.0, |g| g.size().y) + if words.is_some() && note.is_some() { 4.0 } else { 0.0 };
        if tall == 0.0 {
            return None;
        }
        let wide = words.as_ref().map_or(0.0, |g| g.size().x + key + 10.0).max(note.as_ref().map_or(0.0, |g| g.size().x)) + 28.0;
        let rect = Align2::RIGHT_TOP.anchor_size(corner, vec2(wide.max(120.0), tall + 20.0));
        panel(painter, rect);
        let mut y = rect.min.y + 10.0;
        if let Some(g) = words {
            let x = cap(painter, pos2(rect.min.x + 14.0, y + 12.0), "Enter", SNOW);
            painter.galley(pos2(x + 10.0, y + 12.0 - g.size().y / 2.0), g, SNOW);
            y += 28.0;
        }
        if let Some(g) = note {
            painter.galley(pos2(rect.min.x + 14.0, y), g, MIST);
        }
        Some(rect)
    }

    /// The last seconds before the start.
    pub fn count(&mut self, painter: &Painter, screen: Rect, model: &Model, now: f64, dt: f32) -> Option<Rect> {
        let run = &model.expedition;
        let text = if run.phase == RunPhase::Countdown && run.roster.iter().any(|d| d.slot == model.lobby.own) {
            let left = run.start.saturating_sub(run.tick).div_ceil(TICK_RATE).max(1);
            if left != self.counted {
                self.counted = left;
                self.pulse = 1.0;
            }
            self.go_until = now + 1.1;
            left.to_string()
        } else if now < self.go_until {
            if self.counted != 0 {
                self.counted = 0;
                self.pulse = 1.0;
            }
            "Go".to_owned()
        } else {
            return None;
        };
        self.pulse = ease(self.pulse, 0.0, 7.0, dt);
        let at = pos2(screen.center().x, screen.min.y + screen.height() * 0.32);
        shade(painter, Rect::from_center_size(at, vec2(320.0, 260.0)), 0.42);
        let ink = if text == "Go" { MARIGOLD } else { SNOW };
        Some(over(painter, at, Align2::CENTER_CENTER, &text, figure((140.0 + 18.0 * self.pulse).round()), ink))
    }

    pub fn outcome(&mut self, ctx: &Context, model: &Model, out: &mut Out) -> Option<Rect> {
        let result = self.result(model)?;
        let run = &model.expedition;
        let ready = run.ready.contains(&model.lobby.own);
        let shown = ctx.animate_bool_with_time(Id::new(("result", run.start)), true, 0.25);
        let mut close = false;
        let inner = Area::new(Id::new("result")).order(Order::Middle).fade_in(false).anchor(Align2::CENTER_CENTER, vec2(0.0, -10.0)).show(ctx, |ui| {
            ui.set_opacity(shown);
            frame().show(ui, |ui| {
                const WIDE: f32 = 340.0;
                ui.set_width(WIDE);
                ui.spacing_mut().item_spacing.y = 0.0;
                say(ui, "Summit reached", strong(22.0), SNOW);
                say(ui, &format_time(result.ticks, true), figure(72.0), MARIGOLD);
                let recoveries = if result.recoveries == 0 { "No recoveries".to_owned() } else { plural(result.recoveries, "recovery", "recoveries") };
                say(ui, &recoveries, body(15.0), MIST);
                if result.drivers.len() > 1 {
                    ui.add_space(12.0);
                    let mut order: Vec<_> = result.drivers.iter().collect();
                    order.sort_by_key(|d| d.finish.unwrap_or(u64::MAX));
                    for d in order {
                        rule(ui);
                        let (rect, _) = ui.allocate_exact_size(vec2(WIDE, 32.0), Sense::hover());
                        icons::dot(ui.painter(), rect.left_center() + vec2(7.0, 0.0), TRUCKS[d.slot % TRUCKS.len()]);
                        ui.painter().text(rect.left_center() + vec2(24.0, 0.0), Align2::LEFT_CENTER, &d.callsign, body(15.0), SNOW);
                        ui.painter().text(rect.right_center(), Align2::RIGHT_CENTER, format_time(d.finish.unwrap_or(0), true), figure(17.0), SNOW);
                    }
                }
                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    let again = Button::new(if ready { "Not ready after all" } else { "Drive it again" }, Kind::Main).key("Enter").width(204.0).show(ui);
                    if again.clicked() {
                        out.act(UiAction::Ready(!ready));
                    }
                    close = Button::new("Keep exploring", Kind::Quiet).width(128.0).show(ui).clicked();
                });
            })
        });
        if close {
            self.dismiss(model);
        }
        Some(inner.inner.response.rect)
    }
}

fn next_gate(run: &ExpeditionState) -> String {
    if run.checkpoint >= run.checkpoints {
        return "Top of the trail".into();
    }
    let metres = (run.gate_metres / 5.0).round() as i64 * 5;
    if !run.gate_name.is_empty() {
        return format!("{} in {} m", run.gate_name, thousands(metres));
    }
    let gate = format!("{} of {} in {} m", run.checkpoint + 1, run.checkpoints, thousands(metres));
    if run.laps > 0 { format!("Lap {}, gate {gate}", run.laps + 1) } else { format!("Gate {gate}") }
}
