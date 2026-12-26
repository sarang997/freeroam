//! The curtain while the world is made, and what is shown when nothing can be drawn or driven any more.

use crate::cards::Out;
use crate::model::UiAction;
use crate::script::{hindi, Scribe};
use crate::theme::*;
use crate::widgets::*;
use egui::{pos2, vec2, Align2, Area, Context, Id, Order, Rect};

/// Covers the picture. `shown` runs from 0 to 1.
pub fn curtain(ctx: &Context, scribe: &mut Scribe, what: &str, share: Option<f32>, shown: f32, now: f64) {
    let screen = ctx.screen_rect();
    let mut painter = ctx.layer_painter(egui::LayerId::new(Order::Foreground, Id::new("curtain")));
    painter.multiply_opacity(shown);
    painter.rect_filled(screen, 0.0, SLATE);
    let c = screen.center() - vec2(0.0, 24.0);
    mark(&painter, Rect::from_center_size(c - vec2(0.0, 66.0), vec2(54.0, 54.0)), MARIGOLD);
    painter.text(c + vec2(0.0, 4.0), Align2::CENTER_CENTER, what, strong(24.0), SNOW);
    if let Some(name) = what.strip_prefix("On the way to ").and_then(hindi) {
        let wide = scribe.width(ctx, name, 19.0);
        scribe.line(&painter, pos2(c.x - wide / 2.0, c.y + 40.0), name, 19.0, MIST);
    }
    // The road ahead: dashes that fill as the work gets done, or pass by when nobody knows how long it takes.
    const DASHES: usize = 18;
    let (wide, y) = (252.0, c.y + 78.0);
    let each = wide / DASHES as f32;
    for k in 0..DASHES {
        let lit = match share {
            Some(s) => (s.clamp(0.0, 1.0) * DASHES as f32 - k as f32).clamp(0.0, 1.0),
            None => (1.0 - ((now * 9.0) as f32 % (DASHES as f32 + 6.0) - k as f32).abs() / 3.0).max(0.0),
        };
        let x = c.x - wide / 2.0 + k as f32 * each;
        painter.rect_filled(Rect::from_min_size(pos2(x + 1.5, y), vec2(each - 4.0, 3.0)), 1.0, faint(SNOW, 0.18 + 0.82 * lit));
    }
}

/// Shown when no graphics start, or when they are lost in the middle of a drive.
pub fn fault(ctx: &Context, title: &str, detail: &str, out: &mut Out) {
    let screen = ctx.screen_rect();
    let painter = ctx.layer_painter(egui::LayerId::new(Order::Middle, Id::new("fault plate")));
    painter.rect_filled(screen, 0.0, SLATE);
    let wide = (screen.width() * 0.72).min(620.0);
    Area::new(Id::new("fault")).order(Order::Foreground).fade_in(false).anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0)).show(ctx, |ui| {
        ui.set_width(wide);
        let (rect, _) = ui.allocate_exact_size(vec2(wide, 48.0), egui::Sense::hover());
        mark(ui.painter(), Rect::from_min_size(rect.min, vec2(36.0, 36.0)), MARIGOLD);
        ui.add_space(6.0);
        tell(ui, title, 32.0, SNOW);
        tell(ui, "Try again first. If it keeps happening, install the latest macOS update, or restart the computer.", 16.0, MIST);
        ui.add_space(10.0);
        egui::Frame::NONE.fill(egui::Color32::from_black_alpha(90)).corner_radius(7).inner_margin(12).show(ui, |ui| {
            ui.set_width(wide - 24.0);
            egui::ScrollArea::vertical().max_height(150.0).show(ui, |ui| {
                ui.add(egui::Label::new(egui::RichText::new(detail).font(egui::FontId::monospace(13.0)).color(SNOW)).wrap().selectable(true));
            });
        });
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            let retry = Button::new("Try again", Kind::Main).width(130.0).show(ui);
            if ui.memory(|m| m.focused().is_none()) {
                retry.request_focus();
            }
            if retry.clicked() {
                out.act(UiAction::Retry);
            }
            if Button::new("Quit", Kind::Quiet).width(90.0).show(ui).clicked() {
                out.act(UiAction::Quit);
            }
        });
    });
}
