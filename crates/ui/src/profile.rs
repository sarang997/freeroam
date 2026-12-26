//! How a road climbs, as a line. Start card and route map share it.

use crate::theme::*;
use egui::{pos2, Mesh, Painter, Pos2, Rect, Stroke};

/// Draws the ground under a row of points as a solid that fades toward its foot.
pub fn ridge(painter: &Painter, points: &[Pos2], foot: f32, ink: egui::Color32, strength: f32) {
    let mut mesh = Mesh::default();
    for (k, p) in points.iter().enumerate() {
        mesh.colored_vertex(*p, faint(ink, strength));
        mesh.colored_vertex(pos2(p.x, foot), faint(ink, strength * 0.12));
        if k > 0 {
            let n = 2 * k as u32;
            mesh.add_triangle(n - 2, n - 1, n);
            mesh.add_triangle(n, n - 1, n + 1);
        }
    }
    painter.add(mesh);
}

/// The altitudes along a way, with what has been driven of it in a quieter tone. `heights` are real metres at even
/// spacing and `done` is a share of the whole.
pub fn climb(painter: &Painter, rect: Rect, heights: &[f32], done: f32) {
    if heights.len() < 2 {
        return;
    }
    let (low, high) = heights.iter().fold((f32::MAX, f32::MIN), |(a, b), &h| (a.min(h), b.max(h)));
    // A level road must not look like a mountain.
    let high = high.max(low + 400.0);
    let last = (heights.len() - 1) as f32;
    let at = |k: usize| pos2(rect.min.x + k as f32 / last * rect.width(), rect.max.y - 5.0 - (heights[k] - low) / (high - low) * (rect.height() - 12.0));
    let points: Vec<Pos2> = (0..heights.len()).map(at).collect();
    let mark = ((done * last) as usize).min(heights.len() - 1);
    ridge(painter, &points[mark..], rect.max.y, SNOW, 0.26);
    ridge(painter, &points[..=mark], rect.max.y, SNOW, 0.1);
    painter.line(points[..=mark].to_vec(), Stroke::new(1.4, faint(SNOW, 0.4)));
    painter.line(points[mark..].to_vec(), Stroke::new(1.6, SNOW));
    let here = points[mark];
    painter.line_segment([here, pos2(here.x, rect.max.y)], Stroke::new(1.2, MARIGOLD));
    painter.circle_filled(here, 4.0, MARIGOLD);
}
