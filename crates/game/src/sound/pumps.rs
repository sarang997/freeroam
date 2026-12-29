//! One spatial voice follows the closest active pump, even at a busy station.
use super::{country::Source, happen::play, Scene};
use audio::{bank::Name, mixer::Desk};
use glam::DVec3;

#[derive(Default)]
pub struct Pumps {
    motor: Source,
    nozzle: Option<DVec3>,
}

impl Pumps {
    pub fn update(&mut self, desk: &mut Desk, scene: &Scene) {
        let mut nearest = 32.;
        let mut active = None;
        let mut nozzle = None;
        if let Some(flow) = &scene.drive.flow {
            let at = |id: usize, lane: usize| {
                let a = scene.drive.land.stations[id];
                let p = a.at(0., a.lane(lane) + 2.);
                DVec3::new(p.x, p.y + 1., p.z)
            };
            if let Some(s) = flow.fuel.sale.filter(|s| !s.done && s.filled > 0.) {
                let p = at(s.station, s.lane);
                nozzle = Some(p);
                if p.distance(scene.eye) < nearest {
                    nearest = p.distance(scene.eye);
                    active = Some(p);
                }
            }
            for s in flow.vehicles.iter().filter_map(|v| v.service).filter(|s| s.connected()) {
                let p = at(s.id, s.lane);
                let distance = p.distance(scene.eye);
                if distance < nearest {
                    nearest = distance;
                    active = Some(p);
                }
            }
        }
        if self.nozzle.is_some() != nozzle.is_some() {
            if let Some(at) = self.nozzle.or(nozzle) {
                play(desk, scene, Name::Handbrake, at, 2., 0.12, 1.55);
            }
        }
        self.nozzle = nozzle;
        if let Some(at) = active {
            self.motor.place(at, ((32. - nearest) / 12.).min(1.) as f32);
        } else {
            self.motor.quiet();
        }
        self.motor.follow(desk, Name::Pump, 3., 0.095);
    }
}
