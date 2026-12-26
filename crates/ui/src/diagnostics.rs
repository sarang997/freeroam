//! What each frame costs, on F3. A hidden panel costs nothing.

use crate::model::{Diagnostics, Model};
use crate::theme::*;
use egui::{pos2, vec2, Align2, Mesh, Painter, Pos2, Rect, Stroke};

/// Milliseconds at the top of the graph, and the most that a frame may take at 60 a second.
const TOP: f32 = 33.4;
const GOAL: f32 = 16.7;
const COLUMN: f32 = 264.0;
const LINE: f32 = 16.0;
const PAD: f32 = 14.0;
const GRAPH: f32 = 58.0;

struct Pen<'a> {
    painter: &'a Painter,
    at: Pos2,
    left: f32,
}

impl Pen<'_> {
    fn text(&self, x: f32, anchor: Align2, text: &str, ink: egui::Color32) {
        self.painter.text(pos2(x, self.at.y + LINE / 2.0), anchor, text, figure(13.0), ink);
    }

    fn row(&mut self, name: &str, value: &str) {
        self.text(self.left, Align2::LEFT_CENTER, name, MIST);
        self.text(self.left + COLUMN, Align2::RIGHT_CENTER, value, SNOW);
        self.at.y += LINE;
    }

    fn gap(&mut self) {
        self.at.y += 7.0;
    }
}

fn size(bytes: u64) -> String {
    let mb = bytes as f64 / 1_048_576.0;
    if mb >= 1000.0 { format!("{:.2} GB", mb / 1024.0) } else { format!("{mb:.0} MB") }
}

fn count(n: u64) -> String {
    match n {
        0..=9_999 => thousands(n as i64),
        10_000..=999_999 => format!("{}k", n / 1000),
        _ => format!("{:.2}M", n as f64 / 1e6),
    }
}

/// Draws the panel with its upper left corner at `at`, in two columns where it would not fit in one.
pub fn show(painter: &Painter, at: Pos2, room: f32, model: &Model) -> Rect {
    let d = &model.diagnostics;
    let first = 22.0 + GRAPH + 10.0 + d.passes.len().max(1) as f32 * LINE + 7.0;
    let second = facts(d).len() as f32 * LINE + 7.0 + 5.0 * LINE + d.net.map_or(0.0, |_| 7.0 + 5.0 * LINE) + if d.server.is_empty() { 0.0 } else { LINE };
    let one = first + second + PAD * 2.0 <= room;
    let tall = if one { first + second } else { first.max(second) } + PAD * 2.0;
    let wide = if one { COLUMN } else { COLUMN * 2.0 + 24.0 } + PAD * 2.0;
    let rect = Rect::from_min_size(at, vec2(wide, tall));
    panel(painter, rect);
    let mut pen = Pen { painter, at: rect.min + vec2(PAD, PAD), left: rect.min.x + PAD };

    let fps = if d.mean_ms > 0.0 { 1000.0 / d.mean_ms } else { 0.0 };
    painter.text(pen.at + vec2(0.0, 8.0), Align2::LEFT_CENTER, format!("{fps:.0} fps"), figure(20.0), SNOW);
    painter.text(pen.at + vec2(COLUMN, 9.0), Align2::RIGHT_CENTER, format!("{:.1} ms, p95 {:.1} ms, cpu {:.1} ms", d.mean_ms, d.p95_ms, d.cpu_ms), figure(13.0), MIST);
    pen.at.y += 22.0;
    graph(painter, Rect::from_min_size(pen.at, vec2(COLUMN, GRAPH)), &d.frames);
    pen.at.y += GRAPH + 10.0;

    let most = d.passes.iter().map(|p| p.1).fold(4.0, f32::max);
    for (name, ms) in &d.passes {
        pen.text(pen.left, Align2::LEFT_CENTER, name, MIST);
        let bar = Rect::from_min_size(pos2(pen.left + 92.0, pen.at.y + LINE / 2.0 - 2.5), vec2(120.0 * ms / most, 5.0));
        painter.rect_filled(bar, 1.0, faint(SNOW, 0.75));
        pen.text(pen.left + COLUMN, Align2::RIGHT_CENTER, &format!("{ms:.2} ms"), SNOW);
        pen.at.y += LINE;
    }
    if d.passes.is_empty() {
        pen.row("Graphics passes", "not measured");
    }
    pen.gap();
    if !one {
        pen.left += COLUMN + 24.0;
        pen.at = pos2(pen.left, rect.min.y + PAD);
    }
    for (name, value) in facts(d) {
        pen.row(name, &value);
    }
    pen.gap();

    let columns = [96.0, 158.0, 214.0, COLUMN];
    pen.text(pen.left, Align2::LEFT_CENTER, "Wheel", MIST);
    for (x, name) in columns.into_iter().zip(["Ground", "Spring", "Load", "Slip"]) {
        pen.text(pen.left + x, if x == columns[0] { Align2::LEFT_CENTER } else { Align2::RIGHT_CENTER }, name, MIST);
    }
    pen.at.y += LINE;
    for (name, w) in ["Front left", "Front right", "Rear left", "Rear right"].into_iter().zip(&d.wheels) {
        pen.text(pen.left, Align2::LEFT_CENTER, name, MIST);
        pen.text(pen.left + 60.0, Align2::LEFT_CENTER, w.surface.unwrap_or("airborne"), SNOW);
        pen.text(pen.left + columns[1], Align2::RIGHT_CENTER, &format!("{:.0} cm", w.compression * 100.0), SNOW);
        pen.text(pen.left + columns[2], Align2::RIGHT_CENTER, &format!("{:.1} kN", w.load / 1000.0), SNOW);
        // 1 is the peak of the grip curve. Beyond it the tyre is sliding.
        pen.text(pen.left + columns[3], Align2::RIGHT_CENTER, &format!("{:.2}", w.slip), if w.slip > 1.0 { MARIGOLD } else { SNOW });
        pen.at.y += LINE;
    }
    if let Some(n) = d.net {
        pen.gap();
        pen.row("Round trip", &format!("{:.0} ms", n.round_trip));
        pen.row("Snapshot age", &format!("{:.0} ms", n.snapshot_age * 1000.0));
        pen.row("Queued to send", &format!("{} bytes", n.queued_bytes));
        pen.row("Correction p95", &format!("{:.3} m, {:.3} m near others", n.correction, n.event_correction));
        pen.row("Late inputs", &format!("{} of {} snapshots, margin {}", n.late, n.snapshots, n.margin));
    }
    if !d.server.is_empty() {
        pen.row("Server", &d.server);
    }
    rect
}

fn facts(d: &Diagnostics) -> [(&'static str, String); 9] {
    [
        ("Graphics", d.backend.clone()),
        ("Drawn, window", format!("{} × {}, {} × {}", d.drawn[0], d.drawn[1], d.window[0], d.window[1])),
        ("Draw calls, triangles", format!("{}, {}", thousands(d.draws as i64), count(d.triangles))),
        ("Tiles", format!("{} shown, {} loaded, {} pending", d.tiles_shown, d.tiles_loaded, d.tiles_pending)),
        ("Memory", format!("{} graphics, {} process", size(d.gpu_bytes), size(d.ram_bytes))),
        ("Vehicles", thousands(d.vehicles as i64)),
        ("Physics", format!("{:.0} per second, tick {}", d.physics_hz, thousands(d.tick as i64))),
        ("Dropped time", format!("{:.2} s", d.dropped_seconds)),
        ("Frames over 50 ms", thousands(d.stalls as i64)),
    ]
}

/// The newest frames as bars, with a line at the pace of 60 a second.
fn graph(painter: &Painter, rect: Rect, frames: &[f32]) {
    painter.rect_filled(rect, 3.0, egui::Color32::from_black_alpha(90));
    let bars = (rect.width() / 2.0) as usize;
    let mut mesh = Mesh::default();
    let newest = &frames[frames.len().saturating_sub(bars)..];
    for (k, ms) in newest.iter().rev().enumerate() {
        let x = rect.max.x - (k + 1) as f32 * 2.0;
        let tall = (ms / TOP).min(1.0) * rect.height();
        let ink = if *ms > GOAL * 1.12 { MARIGOLD } else { faint(SNOW, 0.72) };
        mesh.add_colored_rect(Rect::from_min_max(pos2(x, rect.max.y - tall), pos2(x + 1.4, rect.max.y)), ink);
    }
    painter.add(mesh);
    let y = rect.max.y - GOAL / TOP * rect.height();
    painter.hline(rect.x_range(), y, Stroke::new(1.0, faint(SNOW, 0.5)));
}
