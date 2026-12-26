//! Callsigns floating over the other trucks.

use crate::model::Label;
use crate::theme::*;
use egui::{pos2, vec2, Align2, CornerRadius, Painter, Rect};

const RANGE: f32 = 180.0;

/// Draws the callsigns that are in range, except where they would lie on something in `taken`.
pub fn show(painter: &Painter, screen: Rect, labels: &[Label], taken: &[Rect]) {
    for label in labels {
        let at = pos2(label.at[0], label.at[1]);
        if label.distance > RANGE || !screen.expand(40.0).contains(at) {
            continue;
        }
        let size = 15.0 * (14.0 / label.distance.max(1.0)).clamp(0.74, 1.0);
        let galley = painter.layout_no_wrap(label.text.clone(), strong(size), SNOW);
        let rect = Align2::CENTER_BOTTOM.anchor_size(at, galley.size() + vec2(18.0, 8.0));
        if taken.iter().any(|t| t.expand(4.0).intersects(rect)) {
            continue;
        }
        painter.rect_filled(rect, 5.0, faint(SLATE, 0.72));
        let foot = Rect::from_min_max(pos2(rect.min.x, rect.max.y - 3.0), rect.max);
        painter.rect_filled(foot, CornerRadius { nw: 0, ne: 0, sw: 5, se: 5 }, TRUCKS[label.slot % TRUCKS.len()]);
        painter.galley(rect.min + vec2(9.0, 3.0), galley, SNOW);
    }
}
