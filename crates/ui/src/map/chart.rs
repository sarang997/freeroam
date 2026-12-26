//! Draws the land, its roads and its names.

use super::names::{place_names, Box, Name};
use super::relief::{Patch, Relief};
use super::way::Way;
use crate::icons;
use crate::theme::*;
use egui::emath::GuiRounding;
use egui::{pos2, vec2, Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke, Vec2};
use std::collections::HashMap;
use std::sync::Arc;
use world::{Land, PlaceData, PlaceKind, REAL_HEIGHT, RIVER_STEP, ROAD_STEP};

/// The middle of the picture in world coordinates, and the metres that one point stands for.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct View {
    pub x: f64,
    pub z: f64,
    pub scale: f64,
}

/// What the map is seen through.
#[derive(Clone, Copy, Debug)]
pub enum Window {
    Sheet(Rect),
    /// A round glass. Whatever lies outside is cut off, because egui itself can only cut along straight lines.
    Glass { centre: Pos2, radius: f32 },
}

/// Turns places in the world into places on the screen.
#[derive(Clone, Copy, Debug)]
pub struct Sight {
    pub view: View,
    /// Where the middle of the view is on the screen.
    pub middle: Pos2,
    /// Radians that the picture is turned, clockwise.
    pub turn: f64,
    pub window: Window,
}

impl Sight {
    pub fn sheet(view: View, rect: Rect) -> Self {
        Self { view, middle: rect.center(), turn: 0.0, window: Window::Sheet(rect) }
    }

    pub fn at(&self, x: f64, z: f64) -> Pos2 {
        let (dx, dz) = ((x - self.view.x) / self.view.scale, (z - self.view.z) / self.view.scale);
        let (s, c) = self.turn.sin_cos();
        self.middle + vec2((dx * c - dz * s) as f32, (dx * s + dz * c) as f32)
    }

    pub fn back(&self, p: Pos2) -> (f64, f64) {
        let d = p - self.middle;
        let (s, c) = self.turn.sin_cos();
        let (dx, dz) = (d.x as f64 * c + d.y as f64 * s, -d.x as f64 * s + d.y as f64 * c);
        (self.view.x + dx * self.view.scale, self.view.z + dz * self.view.scale)
    }

    /// The rectangle of the world that is surely all that can be seen.
    fn seen(&self) -> [f64; 4] {
        let reach = match self.window {
            Window::Sheet(rect) => {
                let far = |p: Pos2| (p - self.middle).length();
                if self.turn == 0.0 {
                    let (a, b) = (self.back(rect.min), self.back(rect.max));
                    return [a.0, a.1, b.0, b.1];
                }
                far(rect.min).max(far(rect.max)).max(far(rect.left_bottom())).max(far(rect.right_top()))
            }
            Window::Glass { centre, radius } => (centre - self.middle).length() + radius,
        } as f64 * self.view.scale;
        [self.view.x - reach, self.view.z - reach, self.view.x + reach, self.view.z + reach]
    }

    /// Hands over the parts of a line that lie inside the window.
    fn cut(&self, line: Vec<Pos2>, mut out: impl FnMut(Vec<Pos2>)) {
        let Window::Glass { centre, radius } = self.window else { return out(line) };
        let mut part: Vec<Pos2> = Vec::new();
        for pair in line.windows(2) {
            let Some((a, b, whole)) = inside_circle(pair[0], pair[1], centre, radius) else {
                if part.len() > 1 {
                    out(std::mem::take(&mut part));
                }
                part.clear();
                continue;
            };
            if part.is_empty() {
                part.push(a);
            }
            part.push(b);
            if !whole {
                out(std::mem::take(&mut part));
            }
        }
        if part.len() > 1 {
            out(part);
        }
    }
}

/// The part of a line between two points that lies inside a circle, and whether it still goes on at its end.
fn inside_circle(a: Pos2, b: Pos2, centre: Pos2, r: f32) -> Option<(Pos2, Pos2, bool)> {
    let (d, f) = (b - a, a - centre);
    let (qa, qb, qc) = (d.length_sq(), 2.0 * f.dot(d), f.length_sq() - r * r);
    if qa < 1e-9 {
        return (qc <= 0.0).then_some((a, b, true));
    }
    let under = qb * qb - 4.0 * qa * qc;
    if under <= 0.0 {
        return None;
    }
    let root = under.sqrt();
    let (from, to) = (((-qb - root) / (2.0 * qa)).max(0.0), ((-qb + root) / (2.0 * qa)).min(1.0));
    (from < to).then(|| (a + d * from, a + d * to, to >= 1.0))
}

/// Part of a road or river, with the rectangle around it.
struct Piece {
    line: usize,
    from: usize,
    to: usize,
    kind: usize,
    half: f64,
    bounds: [f64; 4],
}

/// Samples of road in a piece.
const PIECE: usize = 72;

/// Width in points at a middling scale, and colour, of each kind of road, widest first. Marigold is kept for the way.
pub struct Road {
    pub name: &'static str,
    pub wide: f32,
    pub fill: Color32,
    pub dashed: bool,
}
pub const ROADS: [Road; 6] = [
    Road { name: "Expressway", wide: 5.0, fill: Color32::from_rgb(255, 255, 252), dashed: false },
    Road { name: "Four lanes", wide: 4.2, fill: Color32::from_rgb(246, 246, 240), dashed: false },
    Road { name: "Highway", wide: 3.2, fill: Color32::from_rgb(232, 233, 225), dashed: false },
    Road { name: "Hill road", wide: 2.5, fill: Color32::from_rgb(208, 212, 203), dashed: false },
    Road { name: "Rough road", wide: 2.0, fill: Color32::from_rgb(172, 176, 164), dashed: false },
    Road { name: "Track", wide: 1.4, fill: Color32::from_rgb(214, 210, 190), dashed: true },
];
const EDGE: Color32 = Color32::from_rgb(16, 24, 24);
const RIVER: Color32 = Color32::from_rgb(108, 176, 200);
const PAPER: Color32 = Color32::from_rgb(58, 68, 60);

/// How the names of each kind of place are written, and the scale at which they first appear.
struct Style {
    size: f32,
    heavy: bool,
    dot: f32,
    from: f64,
    rank: f64,
    ink: Color32,
}

fn style(kind: PlaceKind) -> Style {
    let mild = Color32::from_rgb(214, 221, 214);
    match kind {
        PlaceKind::City => Style { size: 17.0, heavy: true, dot: 4.5, from: 999.0, rank: 0.0, ink: SNOW },
        PlaceKind::Pass => Style { size: 14.0, heavy: true, dot: 5.0, from: 70.0, rank: 1.0, ink: SNOW },
        PlaceKind::Town => Style { size: 15.0, heavy: true, dot: 3.8, from: 70.0, rank: 2.0, ink: SNOW },
        PlaceKind::Sight => Style { size: 13.0, heavy: false, dot: 3.2, from: 30.0, rank: 3.0, ink: Color32::from_rgb(190, 214, 198) },
        PlaceKind::Village => Style { size: 13.0, heavy: false, dot: 2.8, from: 24.0, rank: 4.0, ink: mild },
    }
}
/// The ends and corners of the journey, which come before all others.
const FIRST: [&str; 4] = ["Delhi", "Chandigarh", "Shimla", "Manali"];
/// Towns that everyone looks for, which keep their names at any scale.
const KNOWN: [&str; 12] = ["Manali", "Kaza", "Kullu", "Mandi", "Dharamshala", "Keylong", "Rohtang La", "Kunzum La", "Baralacha La", "Jalori Pass", "Rampur", "Kasol"];

fn around(x: &[f64], z: &[f64], from: usize, to: usize) -> [f64; 4] {
    let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for i in from..=to {
        b = [b[0].min(x[i]), b[1].min(z[i]), b[2].max(x[i]), b[3].max(z[i])];
    }
    b
}

/// Real altitude of a place, as a map would give it.
pub fn altitude_of(land: &Land, p: &PlaceData) -> i64 {
    (land.roads[p.road].y[p.sample] * REAL_HEIGHT / 10.0).round() as i64 * 10
}

struct Written {
    place: usize,
    room: Option<Box>,
    name: Arc<egui::Galley>,
    note: Option<Arc<egui::Galley>>,
}

/// Names as they fit at one scale, in points from the corner of the world.
#[derive(Default)]
struct Names {
    scale: f64,
    chosen: Option<usize>,
    list: Vec<Written>,
}

pub struct Chart {
    land: Arc<Land>,
    /// Pieces of road in the order of the roads, and pieces of rivers.
    roads: Vec<Piece>,
    rivers: Vec<Piece>,
    names: Names,
    galleys: HashMap<usize, (Arc<egui::Galley>, Option<Arc<egui::Galley>>)>,
    pixels: f32,
}

impl Chart {
    pub fn new(land: Arc<Land>) -> Self {
        let mut roads = Vec::new();
        for (number, road) in land.roads.iter().enumerate() {
            let mut i = 0;
            while i + 1 < road.count {
                let kind = road.kind[i];
                let mut j = i + 1;
                while j + 1 < road.count && j - i < PIECE && road.kind[j] == kind {
                    j += 1;
                }
                roads.push(Piece { line: number, from: i, to: j, kind: kind as usize, half: 0.0, bounds: around(&road.x, &road.z, i, j) });
                i = j;
            }
        }
        let mut rivers = Vec::new();
        for (number, river) in land.data.rivers.iter().enumerate() {
            for i in (0..river.x.len().saturating_sub(1)).step_by(40) {
                let to = (i + 40).min(river.x.len() - 1);
                rivers.push(Piece { line: number, from: i, to, kind: 0, half: river.half[(i + to) / 2] as f64, bounds: around(&river.x, &river.z, i, to) });
            }
        }
        Self { land, roads, rivers, names: Names::default(), galleys: HashMap::new(), pixels: 0.0 }
    }

    /// The view that shows the whole land in a window.
    pub fn whole(&self, size: Vec2) -> View {
        let b = self.land.bounds;
        View { x: (b.x0 + b.x1) / 2.0, z: (b.z0 + b.z1) / 2.0, scale: ((b.x1 - b.x0) / size.x as f64).max((b.z1 - b.z0) / size.y as f64) }
    }

    /// Draws the land, its rivers and its roads.
    pub fn ground(&self, painter: &Painter, sight: &Sight, relief: &Relief) {
        let scale = sight.view.scale;
        match sight.window {
            Window::Sheet(rect) => {
                painter.rect_filled(rect, 0.0, PAPER);
                let mut lay = |p: &Patch| {
                    let place = Rect::from_min_max(sight.at(p.x0, p.z0), sight.at(p.x1, p.z1));
                    if place.intersects(rect) {
                        painter.image(p.texture.id(), place, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                    }
                };
                let pixel = scale / painter.pixels_per_point() as f64;
                // From afar the fine picture would flicker, because several of its pixels fall on one of the screen's.
                if let Some(small) = relief.small.as_ref().filter(|_| pixel > relief.step * 1.7 || relief.tiles.is_empty()) {
                    lay(small);
                } else {
                    relief.tiles.iter().for_each(&mut lay);
                }
                if let Some(close) = relief.close.as_ref().filter(|p| scale < relief.step * 1.2 && (p.x1 - p.x0) / (p.texture.size()[0] as f64) < relief.step * 0.9) {
                    lay(close);
                }
            }
            Window::Glass { centre, radius } => {
                painter.circle_filled(centre, radius, PAPER);
                if let Some(p) = &relief.inset {
                    let mut mesh = Mesh::with_texture(p.texture.id());
                    let uv = |at: Pos2| {
                        let (x, z) = sight.back(at);
                        pos2((((x - p.x0) / (p.x1 - p.x0)) as f32).clamp(0.0, 1.0), (((z - p.z0) / (p.z1 - p.z0)) as f32).clamp(0.0, 1.0))
                    };
                    let mut add = |at: Pos2| mesh.vertices.push(egui::epaint::Vertex { pos: at, uv: uv(at), color: Color32::WHITE });
                    add(centre);
                    const AROUND: u32 = 48;
                    for k in 0..AROUND {
                        add(centre + radius * Vec2::angled(k as f32 / AROUND as f32 * std::f32::consts::TAU));
                    }
                    for k in 0..AROUND {
                        mesh.add_triangle(0, 1 + k, 1 + (k + 1) % AROUND);
                    }
                    painter.add(mesh);
                }
            }
        }
        let seen = sight.seen();
        let inside = |p: &&Piece| p.bounds[2] > seen[0] && p.bounds[0] < seen[2] && p.bounds[3] > seen[1] && p.bounds[1] < seen[3];

        // Rivers, and streams only from close by.
        for p in self.rivers.iter().filter(inside) {
            let small = p.half < 4.5;
            if small && scale > 26.0 {
                continue;
            }
            let river = &self.land.data.rivers[p.line];
            let least = if small { 0.8 } else if p.half < 8.0 { 1.1 } else if p.half < 14.0 { 1.7 } else { 2.4 };
            let wide = (p.half * 2.0 / scale).max(least) as f32;
            let line = trace(sight, &river.x, &river.z, p.from, p.to, RIVER_STEP);
            sight.cut(line, |part| {
                painter.line(part, Stroke::new(wide, RIVER));
            });
        }

        // Close up, roads are as wide as they are. From afar they are as wide as they matter.
        let zoom = Self::zoom(scale);
        let mut runs: Vec<(usize, Vec<Pos2>)> = Vec::new();
        let mut last: Option<(usize, usize, usize)> = None;
        for p in self.roads.iter().filter(inside) {
            if ROADS[p.kind].dashed && scale > 45.0 {
                continue;
            }
            let road = &self.land.roads[p.line];
            let mut line = trace(sight, &road.x, &road.z, p.from, p.to, ROAD_STEP);
            // Neighbouring pieces of one kind become one line, so that no joint shows.
            if last == Some((p.line, p.from, p.kind)) {
                if let Some((_, run)) = runs.last_mut() {
                    run.pop();
                    run.append(&mut line);
                }
            } else {
                runs.push((p.kind, line));
            }
            last = Some((p.line, p.to, p.kind));
        }
        let mut lines: Vec<(usize, Vec<Pos2>)> = Vec::with_capacity(runs.len());
        for (kind, run) in runs {
            sight.cut(run, |part| lines.push((kind, part)));
        }
        lines.sort_by_key(|l| std::cmp::Reverse(l.0));
        for (kind, line) in &lines {
            if !ROADS[*kind].dashed {
                painter.line(line.clone(), Stroke::new(ROADS[*kind].wide * zoom + 1.8, EDGE));
            }
        }
        for (kind, line) in lines {
            let Road { wide, fill, dashed, .. } = ROADS[kind];
            if dashed {
                painter.extend(Shape::dashed_line(&line, Stroke::new(wide * zoom, fill), 4.0 * zoom, 3.0 * zoom + 1.0));
            } else {
                painter.line(line, Stroke::new(wide * zoom, fill));
            }
        }
    }

    fn zoom(scale: f64) -> f32 {
        (1.45 - (scale / 6.0).log2() * 0.24).clamp(0.5, 1.7) as f32
    }

    /// The way ahead, and what has been driven of it more faintly.
    pub fn trail(&self, painter: &Painter, sight: &Sight, way: &Way, at: f64) {
        let scale = sight.view.scale;
        let skip = ((scale * 1.4 / ROAD_STEP) as usize).max(1);
        // Stretches that are nowhere near the picture are passed over.
        let stretch = PIECE.max(skip);
        let edge = stretch as f64 * ROAD_STEP;
        let seen = sight.seen();
        let here = way.leg_at(at);
        // No wider than this, or the arms of a hairpin would run into one another.
        let wide = (4.0 * Self::zoom(scale) + 1.0).min(5.2);
        for ahead in [false, true] {
            let mut lines: Vec<Vec<Pos2>> = vec![Vec::new()];
            for (k, leg) in way.legs.iter().enumerate() {
                let road = &self.land.roads[leg.road];
                let n = leg.to.abs_diff(leg.from);
                let mark = match k.cmp(&here) {
                    std::cmp::Ordering::Less => n,
                    std::cmp::Ordering::Greater => 0,
                    std::cmp::Ordering::Equal => (((at - way.start_of(k)) / ROAD_STEP).round().max(0.0) as usize).min(n),
                };
                let (a, b) = if ahead { (mark, n) } else { (0, mark) };
                let sample = |i: usize| if leg.to > leg.from { leg.from + i } else { leg.from - i };
                let mut i = a;
                while i < b {
                    let j = sample(i);
                    let last = (i + stretch).min(b);
                    let (x, z) = (road.x[j], road.z[j]);
                    if x < seen[0] - edge || x > seen[2] + edge || z < seen[1] - edge || z > seen[3] + edge {
                        if lines.last().is_some_and(|l| !l.is_empty()) {
                            lines.push(Vec::new());
                        }
                    } else if let Some(line) = lines.last_mut() {
                        // Side roads begin at the edge of a wide road, so the line is drawn on from its middle.
                        line.extend((i..last).step_by(skip).chain([last]).map(|q| sight.at(road.x[sample(q)], road.z[sample(q)])));
                    }
                    i = last;
                }
            }
            let mut parts = Vec::new();
            for mut line in lines {
                line.dedup_by(|a, b| a.distance_sq(*b) < 0.04);
                if line.len() > 1 {
                    sight.cut(line, |part| parts.push(part));
                }
            }
            for part in &parts {
                painter.line(part.clone(), Stroke::new(wide + 2.4, EDGE));
            }
            for part in parts {
                painter.line(part, Stroke::new(wide, if ahead { MARIGOLD } else { mix(MARIGOLD, EDGE, 0.62) }));
            }
        }
    }

    /// The place whose dot or name is at a point of the screen.
    pub fn place_at(&self, sight: &Sight, p: Pos2) -> Option<usize> {
        let places = &self.land.data.places;
        let near = self
            .names
            .list
            .iter()
            .filter(|w| w.room.is_some())
            .map(|w| (sight.at(places[w.place].x, places[w.place].z).distance(p), w.place))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, place)) = near.filter(|(d, _)| *d < 14.0) {
            return Some(place);
        }
        let origin = sight.at(0.0, 0.0);
        self.names.list.iter().find(|w| w.room.is_some_and(|b| room(&b, origin).expand2(vec2(3.0, 2.0)).contains(p))).map(|w| w.place)
    }

    /// Writes the names that fit. They are placed for the whole land at once, so that none jumps while the map is
    /// dragged. `avoid` is covered by something else.
    pub fn write(&mut self, painter: &Painter, sight: &Sight, chosen: Option<usize>, hovered: Option<usize>, avoid: &[Rect]) {
        let Window::Sheet(rect) = sight.window else { return };
        let scale = sight.view.scale;
        let places = &self.land.data.places;
        if self.pixels != painter.pixels_per_point() {
            self.pixels = painter.pixels_per_point();
            self.galleys.clear();
            self.names.scale = 0.0;
        }
        if self.names.scale != scale || self.names.chosen != chosen {
            let mut wanted: Vec<(f64, usize)> = Vec::new();
            for (n, p) in places.iter().enumerate() {
                let known = KNOWN.contains(&p.name.as_str());
                let s = style(p.kind);
                if Some(n) == chosen {
                    wanted.push((-2.0, n));
                } else if FIRST.contains(&p.name.as_str()) {
                    wanted.push((-1.0, n));
                } else if known {
                    wanted.push((0.5, n));
                } else if scale <= s.from {
                    wanted.push((s.rank, n));
                }
            }
            wanted.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut list: Vec<Written> = Vec::with_capacity(wanted.len());
            let mut sized = Vec::with_capacity(wanted.len());
            for (_, n) in wanted {
                let p = &places[n];
                let s = style(p.kind);
                let (name, note) = self
                    .galleys
                    .entry(n)
                    .or_insert_with(|| {
                        let font = if s.heavy { strong(s.size) } else { body(s.size) };
                        let note = (p.kind == PlaceKind::Pass).then(|| painter.layout_no_wrap(format!("{} m", thousands(altitude_of(&self.land, p))), figure(13.0), s.ink));
                        (painter.layout_no_wrap(p.name.clone(), font, s.ink), note)
                    })
                    .clone();
                let size = name.size() + note.as_ref().map_or(Vec2::ZERO, |g| vec2(0.0, g.size().y - 3.0));
                sized.push(Name { x: p.x / scale, y: p.z / scale, width: size.x as f64 + 4.0, height: size.y as f64, dot: s.dot as f64 });
                list.push(Written { place: n, room: None, name, note });
            }
            for (w, room) in list.iter_mut().zip(place_names(&sized)) {
                w.room = room;
            }
            self.names = Names { scale, chosen, list };
        }
        let origin = sight.at(0.0, 0.0);
        let page = rect.expand(4.0);
        for w in &self.names.list {
            let p = &places[w.place];
            let at = sight.at(p.x, p.z);
            if !page.expand(200.0).contains(at) {
                continue;
            }
            let s = style(p.kind);
            let place = w.room.map(|b| room(&b, origin));
            // A name that would be cut off by the edge of the map, or lie under something, is left out.
            let place = place.filter(|r| rect.shrink(6.0).contains_rect(*r) && !avoid.iter().any(|a| a.expand(6.0).intersects(*r)));
            let r = if w.room.is_some() { s.dot } else { 1.8 };
            let ink = if Some(w.place) == hovered || Some(w.place) == chosen { MARIGOLD } else { s.ink };
            if rect.contains(at) && !avoid.iter().any(|a| a.contains(at)) {
                match p.kind {
                    PlaceKind::Pass if w.room.is_some() => {
                        let tip = |k: f32| vec![at + vec2(0.0, -r * 1.15 * k), at + vec2(r * 1.2 * k, r * 0.9 * k), at + vec2(-r * 1.2 * k, r * 0.9 * k)];
                        painter.add(Shape::convex_polygon(tip(1.45), EDGE, Stroke::NONE));
                        painter.add(Shape::convex_polygon(tip(1.0), ink, Stroke::NONE));
                    }
                    PlaceKind::City => {
                        painter.rect_filled(Rect::from_center_size(at, Vec2::splat(r * 2.0 + 3.0)), 1.5, EDGE);
                        painter.rect_filled(Rect::from_center_size(at, Vec2::splat(r * 2.0 - 0.5)), 1.0, ink);
                    }
                    _ => {
                        painter.circle_filled(at, r + 1.5, EDGE);
                        painter.circle_filled(at, r, ink);
                    }
                }
            }
            let Some(place) = place else { continue };
            // Names on the left of their dot end beside it.
            let right = place.max.x <= at.x;
            let put = |g: &Arc<egui::Galley>, y: f32| {
                let x = if right { place.max.x - 2.0 - g.size().x } else { place.min.x + 2.0 };
                halo(painter, pos2(x, y), g, ink);
            };
            put(&w.name, place.min.y);
            if let Some(note) = &w.note {
                put(note, place.min.y + w.name.size().y - 3.0);
            }
        }
        if let Some(n) = chosen {
            let foot = sight.at(places[n].x, places[n].z);
            if rect.contains(foot) {
                icons::pin(painter, foot);
            }
        }
    }
}

fn room(b: &Box, origin: Pos2) -> Rect {
    Rect::from_min_max(origin + vec2(b.x0 as f32, b.y0 as f32), origin + vec2(b.x1 as f32, b.y1 as f32))
}

/// Letters with a dark rim, which can be read on snow and on forest.
pub fn halo(painter: &Painter, at: Pos2, galley: &Arc<egui::Galley>, ink: Color32) {
    let at = at.round_to_pixels(painter.pixels_per_point());
    for (dx, dy) in [(-1.3, 0.0), (1.3, 0.0), (0.0, -1.3), (0.0, 1.3), (-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        painter.galley_with_override_text_color(at + vec2(dx, dy), galley.clone(), faint(EDGE, 0.62));
    }
    painter.galley_with_override_text_color(at, galley.clone(), ink);
}

/// The points of a line that make a difference at this scale.
fn trace(sight: &Sight, x: &[f64], z: &[f64], from: usize, to: usize, step: f64) -> Vec<Pos2> {
    let skip = ((sight.view.scale * 1.6 / step) as usize).max(1);
    (from..to).step_by(skip).chain([to]).map(|i| sight.at(x[i], z[i])).collect()
}

/// Real altitude of the highest point that is still ahead.
pub fn highest(land: &Land, way: &Way, at: f64) -> i64 {
    let mut top = 0f64;
    for (k, leg) in way.legs.iter().enumerate().skip(way.leg_at(at)) {
        let y = &land.roads[leg.road].y;
        let from = if k == way.leg_at(at) { way.sample_at(at).1 } else { leg.from };
        for &v in &y[from.min(leg.to)..=from.max(leg.to)] {
            top = top.max(v);
        }
    }
    (top * REAL_HEIGHT / 10.0).round() as i64 * 10
}
