//! What is heard once, as it happens: rocks, animals, people, thunder and birds.
use super::{clamp01, shelter, Scene};
use audio::bank::Name;
use audio::mixer::{Bus, Desk, Hit};
use glam::DVec3;
use sim::birds::{BirdKind, What};
use sim::HappeningKind;

/// Sounds to choose from, how near they are at their loudest, how far they carry, how loud they are, how far their pitch
/// strays, and seconds between two of them.
struct Event {
    names: &'static [Name],
    near: f32,
    reach: f32,
    gain: f32,
    spread: f32,
    gap: f64,
}

const fn event(names: &'static [Name], near: f32, reach: f32, gain: f32, spread: f32, gap: f64) -> Event {
    Event { names, near, reach, gain, spread, gap }
}

/// In the order of `HappeningKind`.
const EVENTS: [Event; 15] = [
    event(&[], 0., 0., 0., 0., 0.),
    event(&[Name::Rockfall], 30., 600., 0.95, 0.12, 1.2),
    event(&[Name::RockHit], 9., 240., 0.8, 0.22, 0.06),
    event(&[Name::Splash], 6., 130., 0.6, 0.2, 0.08),
    event(&[Name::Sheep], 5., 150., 0.42, 0.11, 0.25),
    event(&[Name::Goat], 5., 150., 0.38, 0.1, 0.3),
    event(&[Name::Cow], 7., 200., 0.5, 0.12, 1.4),
    event(&[Name::Yak], 5., 120., 0.5, 0.12, 0.9),
    event(&[Name::Mule], 8., 260., 0.5, 0.1, 6.),
    event(&[Name::StreetDog, Name::ShepherdDog], 8., 260., 0.45, 0.1, 0.5),
    event(&[Name::Monkey], 6., 160., 0.4, 0.12, 0.4),
    event(&[Name::CowBell, Name::MuleBell], 5., 120., 0.32, 0.12, 0.35),
    event(&[Name::Hooves], 4., 70., 0.36, 0.12, 0.2),
    event(&[Name::Shout], 8., 220., 0.5, 0.07, 0.8),
    event(&[Name::Whistle], 10., 320., 0.36, 0.06, 1.6),
];

#[derive(Default)]
pub struct Happen {
    /// When each kind may be heard again, then calls, alarms and wings of birds.
    next: [f64; EVENTS.len() + 3],
}

impl Happen {
    pub fn update(&mut self, desk: &mut Desk, scene: &Scene) {
        for h in scene.happenings {
            let e = &EVENTS[h.kind as usize];
            let at = DVec3::new(h.x, h.y, h.z);
            let far = at.distance(scene.eye) as f32;
            let strength = clamp01(h.strength as f32);
            if e.names.is_empty() || far > e.reach || strength <= 0.02 || !self.free(desk, h.kind as usize, e.gap) {
                continue;
            }
            // Bigger rocks sound lower as well as louder.
            let deep = if matches!(h.kind, HappeningKind::Rock | HappeningKind::Rockfall) { 1.22 - 0.34 * strength } else { 1. };
            let name = e.names[(desk.luck() * e.names.len() as f32) as usize % e.names.len()];
            let rate = deep * desk.between(1. - e.spread, 1. + e.spread);
            play(desk, scene, name, at, e.near, e.gain * (0.35 + 0.65 * strength) * clamp01((e.reach - far) / (e.reach * 0.3)), rate);
        }
        if let Some((at, far)) = scene.thunder {
            // It loses its edge on the way, and is placed closer than it is so that it does not get lost.
            let close = far < 1300.;
            let to = (at - scene.eye).normalize_or(DVec3::Y);
            let place = scene.eye + to * f64::from(45. + far * 0.09) + DVec3::Y * 15.;
            let gain = (0.2 + 0.75 / (1. + (far / 750.).powf(1.5))).min(1.) * if close { 0.9 } else { 0.5 };
            let sound = desk.take(if close { Name::ThunderNear } else { Name::ThunderFar });
            let hit = Hit::new(gain, desk.between(0.9, 1.04));
            desk.once_at(sound, Bus::World, place, 60. + far * 0.1, hit, 0.6, clamp01((far - 350.) / 2600.) * 0.55);
        }
        let Some(birds) = scene.birds else { return };
        for e in &birds.events {
            let far = e.at.distance(scene.eye) as f32;
            let n = e.kind.nature();
            // Whoever travels hears it over the engine only when it is close.
            match e.what {
                What::Call | What::Alarm => {
                    let Some((name, near, gain, rate)) = voice(e.kind) else { continue };
                    let alarm = e.what == What::Alarm;
                    if far < near * 14. && self.free(desk, EVENTS.len() + usize::from(alarm), if alarm { 0.3 } else { 0.8 }) {
                        let rate = rate * desk.between(0.94, 1.06) * if alarm { 1.08 } else { 1. };
                        play(desk, scene, name, e.at, near, gain * if alarm { 1.25 } else { 1. }, rate);
                    }
                }
                What::Wings(count) => {
                    if far < 90. && self.free(desk, EVENTS.len() + 2, 0.09) {
                        // Small wings whirr, and large ones beat.
                        let gain = (0.07 + 0.03 * (count as f32).sqrt()) * (0.6 + n.span).min(1.3);
                        let rate = (0.62 / (n.span + 0.2)).clamp(0.55, 1.5) * desk.between(0.92, 1.08);
                        play(desk, scene, Name::Wings, e.at, 4., gain, rate);
                    }
                }
            }
        }
    }

    /// Whether a kind may be heard now. If so, the next one has to wait.
    fn free(&mut self, desk: &Desk, kind: usize, gap: f64) -> bool {
        let now = desk.now();
        let free = now >= self.next[kind];
        if free {
            self.next[kind] = now + gap;
        }
        free
    }
}

/// How a kind of bird calls: which sound, how near it is at its loudest, how loud and how high.
pub fn voice(kind: BirdKind) -> Option<(Name, f32, f32, f32)> {
    Some(match kind {
        BirdKind::Sparrow => (Name::Chirps, 7., 0.2, 0.86),
        BirdKind::Parakeet => (Name::Parakeet, 12., 0.24, 1.),
        BirdKind::Crow => (Name::Crow, 13., 0.32, 1.),
        BirdKind::Chough => (Name::Chough, 18., 0.32, 1.),
        BirdKind::Kite => (Name::Kite, 26., 0.32, 1.),
        BirdKind::Pigeon | BirdKind::Vulture | BirdKind::Egret => return None,
    })
}

pub(super) fn play(desk: &mut Desk, scene: &Scene, name: Name, at: DVec3, near: f32, gain: f32, rate: f32) {
    let far = at.distance(scene.eye) as f32;
    let hidden = clamp01(shelter(&scene.drive.land, scene.eye, at) * 0.7);
    let sound = desk.take(name);
    let hit = Hit::new(gain * desk.between(0.8, 1.), rate).after(if far > 25. { far / crate::life::SOUND } else { 0. });
    desk.once_at(sound, Bus::Nature, at, near, hit, 0.55, hidden);
}
