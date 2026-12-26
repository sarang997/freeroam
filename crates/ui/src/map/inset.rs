//! A small round map of the road just ahead. The truck stays where it is on the glass, facing up, and the land turns
//! under it.

use super::chart::{Chart, Sight, View, Window};
use super::relief::{Purpose, Relief};
use super::way::Way;
use crate::icons;
use crate::model::TripState;
use crate::theme::*;
use egui::{pos2, vec2, Align2, Painter, Pos2, Rect, Stroke};
use std::f64::consts::PI;
use world::{Land, RoadNet, ROAD_STEP};

/// Points below the middle at which the truck stands, so that more of the road ahead is seen.
const LOW: f32 = 28.0;
/// Metres to a point on each kind of road, widest first. Bends need a closer look.
const SCALES: [f64; 6] = [6.4, 5.6, 3.6, 2.6, 2.4, 2.2];
/// Seconds between looks at which road the truck is on.
const EVERY: f64 = 0.4;

#[derive(Default)]
pub struct Inset {
    scale: f64,
    wanted: f64,
    due: f64,
    /// Middle and scale of the relief that was asked for last.
    asked: View,
}

impl Inset {
    /// The land under the glass is somewhere else now.
    pub fn moved(&mut self) {
        self.due = 0.0;
        self.scale = 0.0;
        self.asked = View::default();
    }

    #[allow(clippy::too_many_arguments)]
    pub fn show(&mut self, painter: &Painter, centre: Pos2, radius: f32, land: &Land, chart: &Chart, relief: &mut Relief, way: Option<(&Way, f64)>, trip: &TripState, now: f64, dt: f32) -> Rect {
        if now >= self.due || self.scale == 0.0 {
            self.due = now + EVERY;
            if let Some(on) = RoadNet::new(land).nearest(trip.x, trip.z, 40.0, Some(trip.y)) {
                let road = &land.roads[on.road];
                self.wanted = SCALES[road.kind[((on.s / ROAD_STEP).round() as usize).min(road.count - 1)] as usize];
            } else if self.wanted == 0.0 {
                self.wanted = 3.0;
            }
        }
        // It zooms slowly from one kind of road to the next.
        self.scale = if self.scale == 0.0 { self.wanted } else { ease(self.scale as f32, self.wanted as f32, 1.4, dt) as f64 };

        // The relief reaches some way past the rim, and is painted again before the truck gets to its edge.
        let reach = (radius + LOW) as f64;
        let away = (trip.x - self.asked.x).hypot(trip.z - self.asked.z);
        if away > 70.0 * self.asked.scale || (self.asked.scale / self.wanted.max(0.1) - 1.0).abs() > 0.2 {
            self.asked = View { x: trip.x, z: trip.z, scale: self.wanted };
            let side = ((reach + 80.0) * 2.0) as usize;
            relief.ask(Purpose::Inset, trip.x, trip.z, self.wanted, side, side);
        }

        let turn = trip.yaw - PI;
        let sight = Sight { view: View { x: trip.x, z: trip.z, scale: self.scale }, middle: centre + vec2(0.0, LOW), turn, window: Window::Glass { centre, radius } };
        painter.circle_filled(centre + vec2(0.0, 3.0), radius + 5.0, faint(egui::Color32::BLACK, 0.28));
        chart.ground(painter, &sight, relief);
        if let Some((way, at)) = way {
            chart.trail(painter, &sight, way, at);
        }
        painter.circle_stroke(centre, radius + 1.0, Stroke::new(5.0, SLATE));
        painter.circle_stroke(centre, radius - 1.4, Stroke::new(1.0, faint(SNOW, 0.28)));
        // North rides on the rim.
        let north = centre + (radius + 1.0) * vec2((turn - PI / 2.0).cos() as f32, (turn - PI / 2.0).sin() as f32);
        painter.circle_filled(north, 9.5, SLATE);
        painter.text(north + vec2(0.0, 0.5), Align2::CENTER_CENTER, "N", figure(14.0), SNOW);
        icons::traveller(painter, pos2(centre.x, centre.y + LOW), 9.5, 0.0);
        Rect::from_center_size(centre, vec2(radius * 2.0 + 20.0, radius * 2.0 + 20.0))
    }
}
