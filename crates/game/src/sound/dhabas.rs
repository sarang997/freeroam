//! What a dhaba sounds like: a flame and quiet talk that are always there, and now and then a glass, a chair or a laugh.
//! The nearest one is heard, up to a stone's throw away.
use super::country::Source;
use super::happen::play;
use super::{clamp01, Scene};
use audio::bank::Name;
use audio::mixer::Desk;
use glam::DVec3;
use sim::Stir;

/// Metres at which the last of it is lost.
const REACH: f32 = 70.;
/// Which sound, how near it is at its loudest, how far it carries, how loud it is, and seconds between two of them.
const fn of(stir: Stir) -> (Name, f32, f32, f32, f64) {
    match stir {
        Stir::Chair => (Name::ChairLegs, 2.5, 32., 0.2, 1.2),
        Stir::Crockery => (Name::Crockery, 2.5, 45., 0.24, 0.7),
        Stir::Glass => (Name::TeaGlass, 2., 30., 0.2, 0.8),
        Stir::Laugh => (Name::Laugh, 3., 55., 0.24, 7.),
        Stir::Door => (Name::CarDoor, 4., 90., 0.42, 0.25),
        Stir::EngineStart => (Name::Starter, 5., 120., 0.4, 0.5),
        Stir::EngineStop => (Name::EngineStop, 5., 80., 0.36, 0.5),
    }
}

#[derive(Default)]
pub struct Dhabas {
    talk: Source,
    stove: Source,
    /// When each kind of sound may be heard again.
    next: [f64; 7],
    /// When a pan or a plate in the kitchen is due.
    pan: f64,
}

impl Dhabas {
    pub fn update(&mut self, desk: &mut Desk, scene: &Scene) {
        let Some(side) = &scene.drive.wayside else { return };
        let host = &side.hospitality;
        let near = host.nearest(scene.eye.x, scene.eye.z).filter(|(h, far)| h.awake && *far < f64::from(REACH));
        let (mut talk, mut stove) = (0., 0.);
        if let Some((house, far)) = near {
            let e = &house.e;
            let at = |u: f64, up: f64, v: f64| {
                let p = e.world(u, up, v);
                DVec3::new(p.x, p.y, p.z)
            };
            let close = clamp01((REACH - far as f32) / 30.);
            let mood = host.houses.iter().position(|h| h.e.id == e.id).map(|k| (k, host.mood(k)));
            if let Some((k, mood)) = mood {
                let [u, up, v] = e.kettle;
                let kettle = at(u, up, v);
                stove = if mood.cooking { close } else { close * 0.35 * f32::from(mood.guests > 0) };
                self.stove.place(kettle, stove);
                // Voices come from where most of those who talk sit.
                let (mut sum, mut n) = (DVec3::ZERO, 0.);
                for p in host.people.iter().filter(|p| p.here && p.doing == sim::Activity::Talk && (p.at.x - e.x).hypot(p.at.z - e.z) < 40.) {
                    sum += DVec3::new(p.at.x, p.at.y + 1.2, p.at.z);
                    n += 1.;
                }
                if n > 0. {
                    talk = close * (0.35 + 0.14 * n as f32).min(1.);
                    self.talk.place(sum / n, talk);
                }
                let now = desk.now();
                if mood.cooking && now > self.pan {
                    // The kitchen, at its own unhurried pace.
                    if self.pan > 0. {
                        let name = if desk.luck() < 0.6 { Name::Crockery } else { Name::TeaGlass };
                        play(desk, scene, name, kettle, 2.5, 0.13, 0.85 + 0.2 * (k as f32 * 0.4).fract());
                    }
                    self.pan = now + f64::from(desk.between(3.5, 11.));
                }
            }
        }
        if talk == 0. {
            self.talk.quiet();
        }
        if stove == 0. {
            self.stove.quiet();
        }
        self.stove.follow(desk, Name::Stove, 3., 0.2);
        self.talk.follow(desk, Name::Murmur, 4.5, 0.3);
        for (stir, p, strength) in &host.stirs.0 {
            let (name, near, reach, gain, gap) = of(*stir);
            let at = DVec3::new(p.x, p.y + 0.8, p.z);
            let far = at.distance(scene.eye) as f32;
            let next = &mut self.next[*stir as usize];
            if far > reach || desk.now() < *next {
                continue;
            }
            *next = desk.now() + gap;
            let rate = desk.between(0.92, 1.08);
            play(desk, scene, name, at, near, gain * (0.4 + 0.6 * *strength as f32) * clamp01((reach - far) / (reach * 0.35)), rate);
        }
    }
}
