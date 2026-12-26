//! Small drawings made of lines, so that they are as sharp as the letters beside them.

use crate::map::way::Side;
use crate::model::WeatherState;
use crate::theme::*;
use egui::{pos2, vec2, Color32, Painter, Pos2, Rect, Shape, Stroke, Vec2};
use std::f32::consts::{PI, TAU};

fn arc(centre: Pos2, r: f32, from: f32, to: f32) -> Vec<Pos2> {
    let n = ((to - from).abs() * r).clamp(6.0, 40.0) as usize;
    (0..=n).map(|k| centre + r * Vec2::angled(from + (to - from) * k as f32 / n as f32)).collect()
}

/// A line with an arrow head, turning to a side. It fills `rect`.
pub fn turn(painter: &Painter, rect: Rect, side: Side, ink: Color32) {
    let w = rect.width();
    let pen = Stroke::new(w * 0.13, ink);
    let (angle, flip) = match side {
        Side::StraightOn => (0.0, 1.0),
        Side::KeepLeft => (0.6, 1.0),
        Side::Left => (1.45, 1.0),
        Side::SharpLeft => (2.4, 1.0),
        Side::KeepRight => (0.6, -1.0),
        Side::Right => (1.45, -1.0),
        Side::SharpRight => (2.4, -1.0),
    };
    // Up from the bottom, round a bend, and out along the new direction. Drawn for a left turn and mirrored.
    let shift = f32::sin(angle) * 0.2;
    let foot = vec2(shift, 0.42);
    let knee = vec2(shift, if angle > 2.0 { -0.1 } else { 0.06 });
    let r = 0.2;
    let mut line = vec![foot, knee];
    let centre = knee - vec2(r, 0.0);
    for k in 1..=10 {
        let a = angle * k as f32 / 10.0;
        line.push(centre + r * vec2(a.cos(), -a.sin()));
    }
    let away = vec2(-angle.sin(), -angle.cos());
    let last = line[line.len() - 1];
    let reach = if angle == 0.0 { 0.24 } else { 0.17 };
    let tip = last + away * (reach + 0.17);
    line.push(last + away * reach);
    let at = |p: Vec2| rect.center() + vec2(p.x * flip, p.y) * w;
    painter.line(line.iter().map(|&p| at(p)).collect(), pen);
    let across = vec2(away.y, -away.x);
    let back = tip - away * 0.26;
    painter.add(Shape::convex_polygon(vec![at(tip), at(back + across * 0.2), at(back - across * 0.2)], ink, Stroke::NONE));
}

/// Turn round.
pub fn turn_round(painter: &Painter, rect: Rect, ink: Color32) {
    let w = rect.width();
    let pen = Stroke::new(w * 0.13, ink);
    let c = rect.center();
    let mut line = vec![c + vec2(0.24, 0.42) * w, c + vec2(0.24, -0.1) * w];
    line.extend(arc(c + vec2(0.02, -0.12) * w, 0.22 * w, 0.0, -PI));
    line.push(c + vec2(-0.2, 0.14) * w);
    painter.line(line, pen);
    painter.add(Shape::convex_polygon(vec![c + vec2(-0.2, 0.4) * w, c + vec2(-0.4, 0.12) * w, c + vec2(0.0, 0.12) * w], ink, Stroke::NONE));
}

fn cloud(painter: &Painter, c: Pos2, s: f32, ink: Color32) {
    painter.circle_filled(c + vec2(-0.2, 0.08) * s, 0.17 * s, ink);
    painter.circle_filled(c + vec2(0.05, -0.06) * s, 0.24 * s, ink);
    painter.circle_filled(c + vec2(0.27, 0.09) * s, 0.16 * s, ink);
    painter.rect_filled(Rect::from_min_max(c + vec2(-0.2, 0.05) * s, c + vec2(0.27, 0.25) * s), 0.0, ink);
}

/// What the sky does, in one sign, and in a word.
pub fn sky(weather: &WeatherState) -> &'static str {
    let w = weather;
    let night = !(5.5..19.0).contains(&w.hour);
    match () {
        _ if w.thunder > 0.35 => "Thunder",
        _ if w.snow > 0.12 => "Snow",
        _ if w.rain > 0.12 => "Rain",
        _ if w.dust > 0.3 => "Dust",
        _ if w.fog > 0.35 => "Fog",
        _ if w.cloud > 0.55 => "Cloud",
        _ if night => "Clear night",
        _ => "Sun",
    }
}

pub fn weather(painter: &Painter, rect: Rect, now: &WeatherState, ink: Color32) {
    let s = rect.width();
    let c = rect.center();
    let pen = Stroke::new((s * 0.085).max(1.2), ink);
    let falls = |n: i32, long: f32| {
        for k in 0..n {
            let x = (k as f32 - (n - 1) as f32 / 2.0) * 0.2;
            painter.line_segment([c + vec2(x + 0.05, 0.27) * s, c + vec2(x - long * 0.3 + 0.05, 0.27 + long) * s], pen);
        }
    };
    match sky(now) {
        "Sun" => {
            painter.circle_filled(c, 0.2 * s, ink);
            for k in 0..8 {
                let d = Vec2::angled(k as f32 / 8.0 * TAU);
                painter.line_segment([c + d * 0.31 * s, c + d * 0.45 * s], pen);
            }
        }
        "Clear night" => {
            let mut line = arc(c, 0.36 * s, -0.35 * PI, 1.15 * PI);
            let inner = arc(c + vec2(0.17, -0.14) * s, 0.3 * s, 0.93 * PI, -0.12 * PI);
            line.extend(inner);
            painter.add(Shape::closed_line(line, pen));
        }
        "Cloud" => cloud(painter, c, s, ink),
        "Rain" => {
            cloud(painter, c - vec2(0.0, 0.12) * s, s, ink);
            falls(3, 0.2);
        }
        "Thunder" => {
            cloud(painter, c - vec2(0.0, 0.12) * s, s, ink);
            painter.line(vec![c + vec2(0.1, 0.18) * s, c + vec2(-0.04, 0.32) * s, c + vec2(0.08, 0.32) * s, c + vec2(-0.05, 0.48) * s], pen);
        }
        "Snow" => {
            cloud(painter, c - vec2(0.0, 0.12) * s, s, ink);
            for (x, y) in [(-0.18, 0.28), (0.04, 0.4), (0.24, 0.28)] {
                painter.circle_filled(c + vec2(x, y) * s, 0.06 * s, ink);
            }
        }
        _ => {
            for (k, half) in [0.3, 0.42, 0.36, 0.24].into_iter().enumerate() {
                let y = (k as f32 - 1.5) * 0.2;
                painter.line_segment([c + vec2(-half, y) * s, c + vec2(half, y) * s], pen);
            }
        }
    }
}

/// The brake lamp of every dashboard.
pub fn handbrake(painter: &Painter, c: Pos2, r: f32, ink: Color32) {
    let pen = Stroke::new(1.6, ink);
    painter.circle_stroke(c, r * 0.72, pen);
    painter.line(arc(c, r * 1.12, 0.72 * PI, 1.28 * PI), pen);
    painter.line(arc(c, r * 1.12, -0.28 * PI, 0.28 * PI), pen);
    painter.text(c + vec2(0.0, 0.3), egui::Align2::CENTER_CENTER, "P", figure(r * 1.05), ink);
}

/// The truck from behind or from its side, leaning as it does.
pub fn lean(painter: &Painter, c: Pos2, size: f32, angle: f32, side_on: bool, ink: Color32) {
    let rot = egui::emath::Rot2::from_angle(angle);
    let at = |x: f32, y: f32| c + rot * (vec2(x, y) * size);
    let body: &[(f32, f32)] = if side_on {
        &[(-0.5, 0.12), (-0.5, -0.3), (0.14, -0.3), (0.24, -0.06), (0.5, -0.02), (0.5, 0.12)]
    } else {
        &[(-0.32, 0.12), (-0.32, -0.08), (-0.24, -0.34), (0.24, -0.34), (0.32, -0.08), (0.32, 0.12)]
    };
    painter.add(Shape::closed_line(body.iter().map(|&(x, y)| at(x, y)).collect(), Stroke::new(1.6, ink)));
    if side_on {
        painter.circle_filled(at(-0.28, 0.16), size * 0.12, ink);
        painter.circle_filled(at(0.28, 0.16), size * 0.12, ink);
    } else {
        painter.line_segment([at(-0.24, 0.12), at(-0.24, 0.27)], Stroke::new(size * 0.13, ink));
        painter.line_segment([at(0.24, 0.12), at(0.24, 0.27)], Stroke::new(size * 0.13, ink));
    }
}

pub fn chevron(painter: &Painter, c: Pos2, r: f32, angle: f32, ink: Color32) {
    let rot = egui::emath::Rot2::from_angle(angle);
    painter.line(vec![c + rot * vec2(-0.4 * r, -0.8 * r), c + rot * vec2(0.4 * r, 0.0), c + rot * vec2(-0.4 * r, 0.8 * r)], Stroke::new(1.8, ink));
}

pub fn cross(painter: &Painter, c: Pos2, r: f32, ink: Color32) {
    painter.line_segment([c - vec2(r, r), c + vec2(r, r)], Stroke::new(1.8, ink));
    painter.line_segment([c - vec2(r, -r), c + vec2(r, -r)], Stroke::new(1.8, ink));
}

pub fn lens(painter: &Painter, c: Pos2, r: f32, ink: Color32) {
    painter.circle_stroke(c - vec2(r * 0.2, r * 0.2), r * 0.62, Stroke::new(1.7, ink));
    painter.line_segment([c + vec2(r * 0.28, r * 0.28), c + vec2(r * 0.85, r * 0.85)], Stroke::new(1.9, ink));
}

/// North, as an arrow that a compass would have.
pub fn north(painter: &Painter, c: Pos2, r: f32, turn: f32) {
    let rot = egui::emath::Rot2::from_angle(turn);
    let at = |x: f32, y: f32| c + rot * (vec2(x, y) * r);
    painter.add(Shape::convex_polygon(vec![at(0.0, -1.0), at(0.42, 0.62), at(0.0, 0.34)], SNOW, Stroke::NONE));
    painter.add(Shape::convex_polygon(vec![at(0.0, -1.0), at(0.0, 0.34), at(-0.42, 0.62)], faint(SNOW, 0.45), Stroke::NONE));
}

/// A truck on a map, seen from above. `turn` 0 points up.
pub fn traveller(painter: &Painter, c: Pos2, size: f32, turn: f32) {
    let rot = egui::emath::Rot2::from_angle(turn);
    let at = |x: f32, y: f32| c + rot * (vec2(x, y) * size);
    let points = [at(0.0, -1.0), at(0.74, 0.8), at(0.0, 0.42), at(-0.74, 0.8)];
    let edge = Stroke::new(size * 0.3, SOOT);
    painter.add(Shape::closed_line(points.to_vec(), edge));
    painter.add(Shape::convex_polygon(vec![points[0], points[1], points[2]], MARIGOLD, Stroke::NONE));
    painter.add(Shape::convex_polygon(vec![points[0], points[2], points[3]], MARIGOLD, Stroke::NONE));
}

/// A pin that stands on a place.
pub fn pin(painter: &Painter, foot: Pos2) {
    let c = foot - vec2(0.0, 21.0);
    let mut line = vec![foot];
    line.extend(arc(c, 10.0, 0.82 * PI, 2.18 * PI));
    painter.add(Shape::convex_polygon(line, MARIGOLD, Stroke::new(1.6, SOOT)));
    painter.circle_filled(c, 3.6, SOOT);
}

pub fn dot(painter: &Painter, at: Pos2, colour: Color32) {
    painter.rect(Rect::from_center_size(at, vec2(13.0, 13.0)), 3.0, colour, Stroke::new(1.4, SNOW), egui::StrokeKind::Inside);
}

pub fn tick(painter: &Painter, c: Pos2, r: f32, ink: Color32) {
    painter.line(vec![pos2(c.x - r * 0.8, c.y + r * 0.05), pos2(c.x - r * 0.2, c.y + r * 0.65), pos2(c.x + r * 0.85, c.y - r * 0.6)], Stroke::new(1.9, ink));
}
