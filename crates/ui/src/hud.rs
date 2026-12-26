//! Speed, gear, revs and range, how the truck leans, and the keys that help when it is stuck.

use crate::icons;
use crate::model::{Gear, HudState};
use crate::theme::*;
use crate::widgets::{cap, cap_size};
use egui::{pos2, vec2, Align2, Color32, Painter, Rect, Vec2};

/// Seconds of trouble before help is offered.
const STUCK_SECONDS: f32 = 2.5;
/// The revs are drawn like the dashes down the middle of a road.
const DASHES: usize = 20;
/// Radians from which it is worth knowing how far the truck leans.
const LEANS: f32 = 0.14;
const STEEP: f32 = 0.5;

#[derive(Default)]
pub struct Hud {
    trouble: f32,
    revs: f32,
    /// How much of the leaning trucks is shown.
    tilt: f32,
    /// Degrees that are shown, which change seldom enough to be read.
    recovery: f32,
}

impl Hud {
    /// Draws the instruments in the lower right corner, and returns where they are.
    pub fn show(&mut self, painter: &Painter, screen: Rect, state: &HudState, dt: f32) -> Rect {
        let kmh = (state.speed.max(0.0) * 3.6).round() as i32;
        let tipped = state.uprightness < 0.35;
        self.trouble = if tipped || (kmh < 2 && state.spinning) { self.trouble + dt } else { 0.0 };
        self.revs = ease(self.revs, (state.rpm / state.redline).clamp(0.0, 1.0), 14.0, dt);

        let small = screen.height() < 660.0;
        let big = if small { 62.0 } else { 78.0 };
        let corner = screen.max - vec2(MARGIN + 4.0, MARGIN - 2.0);
        shade(painter, Rect::from_min_max(corner - vec2(290.0, big + 96.0), corner + vec2(110.0, 70.0)), 0.5);

        // Gear, range, brake and ground, from the right.
        let row = corner.y - 11.0;
        let mut x = corner.x;
        let mut plate = |text: &str, lit: bool, least: f32| {
            let galley = painter.layout_no_wrap(text.to_owned(), figure(17.0), if lit { SOOT } else { SNOW });
            let size = vec2((galley.size().x + 14.0).max(least), 24.0);
            let rect = Rect::from_min_size(pos2(x - size.x, row - size.y / 2.0), size);
            painter.rect(rect, 5.0, if lit { MARIGOLD } else { Color32::from_black_alpha(70) }, egui::Stroke::new(1.2, if lit { MARIGOLD } else { faint(SNOW, 0.6) }), egui::StrokeKind::Inside);
            painter.galley(rect.center() - galley.size() / 2.0 + vec2(0.0, 0.5), galley, SNOW);
            x = rect.min.x - 8.0;
        };
        let gear = match state.gear {
            Gear::Reverse => "R".to_owned(),
            Gear::Neutral => "N".to_owned(),
            Gear::Drive(n) => format!("D{n}"),
        };
        plate(&gear, state.gear == Gear::Reverse, 34.0);
        plate(if state.low_range { "4L" } else { "4H" }, state.low_range, 34.0);
        if state.handbrake {
            icons::handbrake(painter, pos2(x - 12.0, row), 11.0, MARIGOLD);
            x -= 34.0;
        }
        // The transfer case only changes at low speed, so say what it is waiting for.
        let waiting = state.low_requested != state.low_range;
        let words = match (waiting, state.low_requested) {
            (true, true) => "Slow down for low range",
            (true, false) => "Slow down for high range",
            _ => state.surface,
        };
        if !words.is_empty() {
            let mut text = words.to_owned();
            text[..1].make_ascii_uppercase();
            let ink = if waiting { MARIGOLD } else { SNOW };
            x = over(painter, pos2(x - 4.0, row), Align2::RIGHT_CENTER, &text, body(15.0), ink).min.x;
        }
        let left = x;

        // Revs.
        let revs_y = row - 23.0;
        let wide = 176.0;
        let each = wide / DASHES as f32;
        for k in 0..DASHES {
            let from = corner.x - wide + k as f32 * each;
            let lit = (self.revs * DASHES as f32 - k as f32).clamp(0.0, 1.0);
            let ink = if k >= DASHES - 3 { MARIGOLD } else { SNOW };
            let rect = Rect::from_min_size(pos2(from + 1.0, revs_y - 1.5), vec2(each - 3.0, 3.0));
            painter.rect_filled(rect.translate(vec2(0.0, 1.0)), 1.0, Color32::from_black_alpha(90));
            painter.rect_filled(rect, 1.0, faint(ink, 0.28 + 0.72 * lit));
        }

        // Speed.
        let foot = revs_y - 3.0;
        let unit = over(painter, pos2(corner.x, foot - big * 0.2), Align2::RIGHT_BOTTOM, "km/h", body(16.0), SNOW);
        let number = over(painter, pos2(unit.min.x - 6.0, foot + big * 0.06), Align2::RIGHT_BOTTOM, &kmh.to_string(), figure(big), SNOW);

        // How it leans, once that matters.
        let most = state.pitch.abs().max(state.roll.abs());
        self.tilt = ease(self.tilt, if state.low_range || most > LEANS { 1.0 } else { 0.0 }, 5.0, dt);
        let mut top = number.min.y + big * 0.16;
        if self.tilt > 0.01 {
            let mut p = painter.clone();
            p.multiply_opacity(self.tilt);
            let y = number.min.y + 8.0;
            for (k, (angle, side_on)) in [(state.pitch, true), (state.roll, false)].into_iter().enumerate() {
                let c = pos2(corner.x - 150.0 + k as f32 * 82.0, y);
                let ink = if angle.abs() > STEEP { MARIGOLD } else { SNOW };
                icons::lean(&p, c + vec2(0.0, 1.0), 32.0, if side_on { -angle } else { angle }, side_on, Color32::from_black_alpha(120));
                icons::lean(&p, c, 32.0, if side_on { -angle } else { angle }, side_on, ink);
                over(&p, c + vec2(22.0, 0.0), Align2::LEFT_CENTER, &format!("{:.0}°", angle.to_degrees().abs()), figure(18.0), ink);
            }
            top = y - 18.0;
        }
        Rect::from_min_max(pos2(left.min(number.min.x).min(corner.x - wide), top), corner)
    }

    /// Offers a recovery, or shows how far one has got. `foot` is the middle of the lower edge that is free, and the
    /// upper edge of what was drawn comes back.
    pub fn recovery(&mut self, painter: &Painter, foot: egui::Pos2, state: &HudState, dt: f32) -> Option<Rect> {
        let wanted = state.recover > 0.0 || self.trouble >= STUCK_SECONDS;
        self.recovery = ease(self.recovery, if wanted { 1.0 } else { 0.0 }, 10.0, dt);
        if self.recovery < 0.02 {
            return None;
        }
        let mut p = painter.clone();
        p.multiply_opacity(self.recovery);
        Some(prompt(&p, foot, None, &[("R", "Hold to recover")], Some(state.recover)))
    }
}

/// A line about something that can be done now, with the keys that do it. `share` fills the bar under it.
pub fn prompt(painter: &Painter, foot: egui::Pos2, title: Option<&str>, keys: &[(&str, &str)], share: Option<f32>) -> Rect {
    let title = title.map(|t| painter.layout_no_wrap(t.to_owned(), strong(16.0), SNOW));
    let words: Vec<_> = keys.iter().map(|(_, does)| painter.layout_no_wrap((*does).to_owned(), body(15.0), SNOW)).collect();
    let line: f32 = keys.iter().zip(&words).map(|((key, _), w)| cap_size(painter, key).x + 8.0 + w.size().x).sum::<f32>() + 22.0 * (keys.len().max(1) - 1) as f32;
    let wide = line.max(title.as_ref().map_or(0.0, |t| t.size().x)) + 36.0;
    let tall = 42.0 + title.as_ref().map_or(0.0, |_| 24.0) + if share.is_some() { 6.0 } else { 0.0 };
    let rect = Rect::from_min_size(pos2(foot.x - wide / 2.0, foot.y - tall), Vec2::new(wide, tall));
    panel(painter, rect);
    let mut y = rect.min.y + 21.0;
    if let Some(t) = title {
        painter.galley(pos2(rect.center().x - t.size().x / 2.0, y - t.size().y / 2.0 + 1.0), t, SNOW);
        y += 25.0;
    }
    let mut x = rect.center().x - line / 2.0;
    for ((key, _), w) in keys.iter().zip(words) {
        x = cap(painter, pos2(x, y), key, SNOW) + 8.0;
        let size = w.size();
        painter.galley(pos2(x, y - size.y / 2.0), w, SNOW);
        x += size.x + 22.0;
    }
    if let Some(share) = share {
        let bar = Rect::from_min_max(pos2(rect.min.x + 18.0, rect.max.y - 10.0), pos2(rect.max.x - 18.0, rect.max.y - 7.0));
        painter.rect_filled(bar, 1.5, faint(SNOW, 0.18));
        painter.rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * share.clamp(0.0, 1.0), 3.0)), 1.5, MARIGOLD);
    }
    rect
}
