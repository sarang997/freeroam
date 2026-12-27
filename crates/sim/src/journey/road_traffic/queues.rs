//! Traffic building up and clearing on the valley roads.
use super::*;

impl RoadTraffic {
    /// Demand in settled valleys peaks at school/office hours and late afternoon.
    /// Population refresh samples it twice a second. No change to the fixed pool.
    pub fn set_traffic_hour(&mut self, hour: f64) {
        let peak = |mid: f64, span: f64| {
            let t = (1. - ((hour - mid) / span).abs()).max(0.);
            t * t * (3. - 2. * t)
        };
        self.peak = peak(9., 2.5).max(peak(17.5, 3.));
    }

    pub(super) fn extra_demand(&self, x: f64, z: f64) -> f64 {
        if self.peak == 0. {
            return 0.;
        }
        let town = clamp(self.scene.land.settled(x, z) + 0.65, 0., 1.);
        self.peak * town * 0.32
    }

    // Traffic often reaches a valley in groups. Let some lorries and buses
    // arrive with a following car, still at the distant edge of the active area.
    pub(super) fn follower(
        &mut self,
        sim: &mut SimWorld,
        lead: usize,
        i: usize,
        (x, z): (f64, f64),
        range: std::ops::RangeInclusive<f64>,
    ) {
        let lead = &self.vehicles[lead];
        if lead.broken {
            return;
        }
        let (road, way, pace) = (lead.road, lead.dir, lead.speed());
        let line = &self.scene.land.roads[road];
        if line.kind[i] > RoadKind::Hill || self.active() >= self.wanted {
            return;
        }
        let Some(j) = i
            .checked_add_signed(-8 * way as isize)
            .filter(|&j| j >= 4 && j + 5 < line.count)
        else {
            return;
        };
        let d = hypot(line.x[j] - x, line.z[j] - z);
        if !range.contains(&d)
            || line.kind[i] != line.kind[j]
            || line.built[j] != Built::Open
            || self.scene.crossings.stretch_at(road, i as f64 * ROAD_STEP)
                != self.scene.crossings.stretch_at(road, j as f64 * ROAD_STEP)
            || self.gaze.is_some_and(|g| {
                *range.start() >= HIDDEN
                    && d < FAINT
                    && !g.misses(&self.scene.land, line.x[j], line.y[j], line.z[j])
            })
        {
            return;
        }
        self.luck += 1;
        let name = if hash2(self.luck, road as i32, 990) < 0.65 {
            VehicleName::Car
        } else {
            VehicleName::Jeep
        };
        // Clamp the arrival speed to the moving group. In particular a
        // sports car should not appear at full speed behind a loaded lorry.
        if let Some(k) = self.spawn(sim, road, j, name, Some(way)) {
            let v = &mut self.vehicles[k];
            v.set(f::V, v.speed().min(pace + 1.5));
            self.scene.note(v);
        }
    }
}

// As a queue begins to roll, drivers notice the vehicle in front pulling
// away before a full cruising gap has opened. Keep the normal braking curve
// for closing gaps, junctions and oncoming traffic. Grip scales the assist.
pub(super) fn departure(
    v: &RoadUser,
    o: &Being,
    gap: f64,
    speed: f64,
    lead: f64,
    grip: f64,
) -> f64 {
    if speed >= 4.5
        || lead <= speed + 0.12
        || gap <= 1.55
        || gap > 10.
        || o.fixed
        || o.road != v.road as i32
        || v.passing
        || v.turn.is_some()
        || v.halt.is_some()
        || !(o.guest || o.user.is_some() && o.way == v.dir)
    {
        return 0.;
    }
    let opening = clamp((lead - speed - 0.12) / 0.8, 0., 1.);
    let clearance = clamp((gap - 1.55) / 0.6, 0., 1.);
    opening * clearance * (1. - speed / 4.5) * grip * (0.62 + 0.15 * v.nature.eager)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Journey, JourneyOptions, Supply};

    #[test]
    fn queue_restarts_from_the_front() {
        let land = Arc::new(
            Land::load(include_bytes!("../../../../../assets/himachal.world"))
                .unwrap()
                .enliven(),
        );
        let road = land
            .data
            .roads
            .iter()
            .position(|r| r.id == "trunk")
            .unwrap();
        let pad = RoadNet::new(&land).pad(road, 14374, 1);
        let mut j = Journey::new(
            land.clone(),
            pad,
            JourneyOptions {
                hour: 9.,
                seed: 5,
                supply: Supply::Here,
            },
        );
        let flow = &mut j.flow;
        flow.clear(&mut j.sim);
        let line = &land.roads[road];
        let base = 14374. * ROAD_STEP;
        let scene = &mut flow.scene;
        let mut cars: Vec<_> = flow
            .vehicles
            .iter_mut()
            .filter(|v| v.name == VehicleName::Car)
            .take(6)
            .collect();
        for (n, v) in cars.iter_mut().enumerate() {
            v.road = road;
            v.dir = 1;
            v.along = base - n as f64 * (v.kind.length + 2.1);
            v.stretch = scene.crossings.stretch_at(road, v.along);
            v.lane = 0;
            v.out = ROAD_SHAPES[line.kind[14374] as usize].lanes[0];
            v.nature = Nature::choose(v.name, 0.5);
            v.set(f::V, 0.);
            v.mull = 30.;
            v.here = true;
        }
        let mut starts = [0; 6];
        for frame in 1..=60 * 16 {
            scene.beings.clear();
            for v in &mut cars {
                scene.note(v);
                scene.beings.push(v.being);
            }
            for (i, v) in cars.iter_mut().enumerate() {
                scene.steer(v);
                if starts[i] == 0 && v.speed() > 0.5 {
                    starts[i] = frame;
                }
            }
            for pair in cars.windows(2) {
                assert!(pair[0].along - pair[1].along > pair[1].kind.length + 1.0);
            }
        }
        println!("six car restart times {:?}", starts.map(|f| f as f64 / 60.));
        assert!(starts.windows(2).all(|w| w[0] < w[1]));
        assert!((180..300).contains(&starts[5]));
    }
}
