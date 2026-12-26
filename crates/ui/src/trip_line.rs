//! Says where on the journey the truck is: the next places in real kilometres, the real altitude, the hour and how warm
//! it is. With a destination, it says what to do next instead.

use crate::icons;
use crate::map::way::{advice, distance, lasting, reach, Guide, Side};
use crate::model::{TripState, WeatherState};
use crate::theme::*;
use egui::{pos2, vec2, Align2, Painter, Rect};
use std::sync::Arc;
use world::{js_round, Land, RoadNet, RoadSample, ROAD_STEP};

/// Seconds between readings.
const EVERY: f64 = 0.4;

pub fn clock(hour: f32) -> String {
    let minutes = (hour * 60.0).floor() as i32;
    let minutes = minutes.rem_euclid(24 * 60);
    format!("{}:{:02}", minutes / 60, minutes % 60)
}

/// A place ahead, and the real kilometres to it. No distance means that the truck is in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Ahead {
    pub name: String,
    pub km: Option<f64>,
}

/// Knows which places lie along every road.
pub struct Places {
    land: Arc<Land>,
    /// Numbers of the places on each road, in the order of its samples.
    along: Vec<Vec<usize>>,
}

impl Places {
    pub fn new(land: Arc<Land>) -> Self {
        let places = &land.data.places;
        let mut along = vec![Vec::new(); land.roads.len()];
        for (number, p) in places.iter().enumerate() {
            along[p.road].push(number);
        }
        for list in &mut along {
            list.sort_by_key(|&n| places[n].sample);
        }
        Self { land, along }
    }

    /// The place that the truck is in, or the next ones on this road, nearest first.
    pub fn ahead(&self, at: &TripState) -> Vec<Ahead> {
        let land = &self.land;
        let all = &land.data.places;
        let Some(on) = RoadNet::new(land).nearest(at.x, at.z, 60.0, Some(at.y)) else { return Vec::new() };
        let places = &self.along[on.road];
        let here = on.s / ROAD_STEP;
        let line = &land.roads[on.road];
        let i = (js_round(here).max(0.0) as usize).min(line.count - 1);
        let ahead = at.yaw.sin() * line.hx[i] as f64 + at.yaw.cos() * line.hz[i] as f64 >= 0.0;
        let km_here = line.km[i] as f64;
        let mut out: Vec<Ahead> = Vec::new();
        // A town belongs to one road, but other roads start in the middle of it.
        let inside = places
            .iter()
            .copied()
            .find(|&n| (all[n].sample as f64 - here).abs() * ROAD_STEP < reach(all[n].kind))
            .or_else(|| (0..all.len()).find(|&n| (all[n].x - at.x).hypot(all[n].z - at.z) < reach(all[n].kind)));
        if let Some(n) = inside {
            out.push(Ahead { name: all[n].name.clone(), km: None });
        }
        let mut next: Vec<usize> = places.iter().copied().filter(|&n| Some(n) != inside && if ahead { all[n].sample as f64 > here } else { (all[n].sample as f64) < here }).collect();
        if !ahead {
            next.reverse();
        }
        out.extend(next.iter().take(2).map(|&n| Ahead { name: all[n].name.clone(), km: Some((line.km[all[n].sample] as f64 - km_here).abs()) }));
        if out.is_empty() {
            // Past the last place on this road, whatever lies nearest to the junction at its end.
            let join = if ahead { line.end } else { line.start };
            if let Some(RoadSample { road, sample }) = join {
                let km = &land.roads[road].km;
                let from = (line.km[if ahead { line.count - 1 } else { 0 }] as f64 - km_here).abs();
                let far = |n: usize| (km[all[n].sample] as f64 - km[sample] as f64).abs();
                let nearest = self.along[road].iter().copied().min_by(|&a, &b| far(a).total_cmp(&far(b)));
                out.extend(nearest.map(|n| Ahead { name: all[n].name.clone(), km: Some(from + far(n)) }));
            }
        }
        out
    }
}

/// How the turn ahead is drawn.
#[derive(Clone, Copy, PartialEq)]
enum Sign {
    Turn(Side),
    Round,
    Straight,
}

#[derive(Default)]
struct Reading {
    /// Distance for the stone.
    stone: String,
    title: String,
    /// What comes after that, said more quietly.
    after: String,
    sign: Option<Sign>,
    /// Whether the turn is close enough to act on.
    now: bool,
    altitude: String,
    clock: String,
    warmth: String,
}

#[derive(Default)]
pub struct TripLine {
    due: f64,
    reading: Reading,
    width: f32,
}

impl TripLine {
    pub fn reset(&mut self) {
        self.due = 0.0;
    }

    fn read(&mut self, now: f64, places: Option<&Places>, guide: Option<&Guide>, trip: &TripState, weather: &WeatherState) {
        if now < self.due && now > self.due - EVERY * 2.0 {
            return;
        }
        self.due = now + EVERY;
        let r = &mut self.reading;
        r.altitude = format!("{} m", thousands((weather.altitude / 10.0).round() as i64 * 10));
        r.clock = clock(weather.hour);
        r.warmth = format!("{:.0} °C", if weather.warmth.abs() < 0.5 { 0.0 } else { weather.warmth });
        (r.stone, r.title, r.after, r.sign, r.now) = (String::new(), String::new(), String::new(), None, false);
        let whole = |km: f64| format!("{}", js_round(km).max(1.0));
        if let Some((guide, to)) = guide.and_then(|g| g.destination().map(|to| (g, to))) {
            r.title = advice(guide);
            if let Some(left) = guide.left() {
                r.stone = whole(left.km);
                r.after = format!("{} {}, {}", to.name, distance(left.km), lasting(left.seconds));
            }
            r.sign = Some(match guide.turn() {
                _ if guide.wrong => Sign::Round,
                Some((turn, _)) => Sign::Turn(turn.side),
                None => Sign::Straight,
            });
            r.now = guide.wrong || guide.turn().is_some_and(|(_, metres)| metres < 160.0);
        } else if let Some(places) = places {
            let ahead = places.ahead(trip);
            if let Some(first) = ahead.first() {
                r.title.clone_from(&first.name);
                r.stone = first.km.map_or("0".into(), whole);
            }
            if let Some(Ahead { name, km: Some(km) }) = ahead.get(1) {
                r.after = format!("{name} {} km", whole(*km));
            }
        }
    }

    /// Draws the line at the top of the screen. `most` is the width that is free for it.
    #[allow(clippy::too_many_arguments)]
    pub fn show(&mut self, painter: &Painter, top: egui::Pos2, most: f32, places: Option<&Places>, guide: Option<&Guide>, trip: &TripState, weather: &WeatherState, now: f64, dt: f32) -> Rect {
        self.read(now, places, guide, trip, weather);
        let r = &self.reading;
        let has_stone = !r.stone.is_empty();
        let title = painter.layout_no_wrap(r.title.clone(), strong(18.0), SNOW);
        let quiet = |t: &str| painter.layout_no_wrap(t.to_owned(), body(14.0), MIST);
        // The second line gives up its least important part first when there is little room.
        let mut parts = vec![quiet(&r.altitude), quiet(&r.clock), quiet(&r.warmth)];
        if !r.after.is_empty() {
            parts.insert(0, quiet(&r.after));
        }
        const GAP: f32 = 16.0;
        const ICON: f32 = 22.0;
        let lead = 12.0 + if has_stone { 38.0 + 12.0 } else { 4.0 };
        let trail = if r.sign.is_some() { 34.0 + 26.0 } else { 18.0 };
        let measure = |parts: &[Arc<egui::Galley>]| parts.iter().map(|g| g.size().x).sum::<f32>() + GAP * (parts.len() - 1) as f32 + ICON;
        while parts.len() > 2 && lead + trail + measure(&parts) > most {
            parts.remove(if r.sign.is_some() { 1 } else { 0 });
        }
        let line = measure(&parts);
        let wanted = lead + title.size().x.max(line).max(180.0) + trail;
        // It grows and shrinks calmly, but never cuts off its own words.
        self.width = if self.width == 0.0 || self.width < wanted { wanted } else { ease(self.width, wanted, 6.0, dt) };
        let rect = snap(painter, Align2::CENTER_TOP.anchor_size(top, vec2(self.width, 58.0)));
        panel(painter, rect);
        if has_stone {
            milestone(painter, Rect::from_min_size(rect.min + vec2(12.0, 9.0), vec2(38.0, 40.0)), &r.stone);
        }
        let x = rect.min.x + lead;
        painter.galley(pos2(x, rect.min.y + 20.0 - title.size().y / 2.0), title, SNOW);
        let y = rect.min.y + 41.0;
        let mut at = x;
        let last = parts.len() - 1;
        for (k, part) in parts.into_iter().enumerate() {
            if k == last {
                icons::weather(painter, Rect::from_center_size(pos2(at + 8.0, y), vec2(17.0, 17.0)), weather, MIST);
                at += ICON;
            }
            let size = part.size();
            painter.galley(pos2(at, y - size.y / 2.0), part, MIST);
            at += size.x + GAP;
        }
        if let Some(sign) = r.sign {
            let place = Rect::from_center_size(pos2(rect.max.x - 33.0, rect.center().y), vec2(36.0, 36.0));
            let ink = if r.now { MARIGOLD } else { SNOW };
            match sign {
                Sign::Turn(side) => icons::turn(painter, place, side, ink),
                Sign::Round => icons::turn_round(painter, place, ink),
                Sign::Straight => icons::turn(painter, place, Side::StraightOn, ink),
            }
        }
        rect
    }
}
