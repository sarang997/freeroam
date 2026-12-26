//! One short message at a time, near the top of the screen.

use crate::theme::*;
use egui::{pos2, vec2, Align2, Painter, Rect};

const SECONDS: f64 = 4.0;

#[derive(Default)]
pub struct Toast {
    text: String,
    until: f64,
    shown: f32,
}

impl Toast {
    pub fn say(&mut self, message: &str, now: f64) {
        self.text.clear();
        self.text.push_str(message);
        self.until = now + SECONDS;
    }

    /// `top` is the middle of the upper edge that is free.
    pub fn show(&mut self, painter: &Painter, top: egui::Pos2, now: f64, dt: f32) -> Option<Rect> {
        let on = now < self.until;
        self.shown = ease(self.shown, if on { 1.0 } else { 0.0 }, 12.0, dt);
        if self.shown < 0.02 {
            return None;
        }
        let mut p = painter.clone();
        p.multiply_opacity(self.shown);
        let galley = p.layout_no_wrap(self.text.clone(), body(16.0), SNOW);
        let size = galley.size() + vec2(32.0, 16.0);
        let rect = Align2::CENTER_TOP.anchor_size(pos2(top.x, top.y - 6.0 * (1.0 - self.shown)), size);
        panel(&p, rect);
        p.galley(rect.min + vec2(16.0, 8.0), galley, SNOW);
        Some(rect)
    }
}
