//! Views from the air: the mountains that the game begins with, until the player starts, and the way down to the truck.
//! And how the picture draws back from the truck while the game is paused.
use glam::{DVec3, Vec3};

/// Where a picture is taken from: the eye, where it looks, and degrees from its top to its bottom.
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub eye: DVec3,
    pub forward: Vec3,
    pub fov: f32,
}

/// A place in the air that looks at the truck, and sways gently so that the picture lives.
#[derive(Clone, Copy)]
struct Perch {
    /// Metres behind the truck and above it.
    back: f64,
    up: f64,
    /// Radians that it looks east of north, that the picture is turned from there, and that it looks down.
    east: f64,
    aside: f64,
    down: f64,
    fov: f32,
    /// Radians that it goes round the truck to either side, and once in how many seconds. Metres that it rises and falls.
    swing: f64,
    round: f64,
    bob: f64,
}

/// The mountains around the truck, from the south.
const MOUNTAINS: Perch = Perch { back: 1500., up: 480., east: 0.175, aside: 0., down: 0.095, fov: 52., swing: 0.24, round: 64., bob: 28. };
/// The truck on its road, beside the menu.
const ROADSIDE: Perch = Perch { back: 74., up: 40., east: 0., aside: -0.13, down: 0., fov: 50., swing: 0.16, round: 44., bob: 3. };
/// Metres that stay between them and the hills below.
const CLEAR: [f64; 2] = [200., 16.];
/// Seconds that the way down from the mountains takes, and those out to the menu and back again.
pub const DIVE: f64 = 6.5;
const OUT: f64 = 1.7;
const BACK: f64 = 1.3;
/// How much steeper than its ends the way down may get in the middle, in radians. The first that clears the hills is taken.
const ARCS: [f64; 6] = [0.12, 0.3, 0.5, 0.7, 0.9, 1.05];

fn smooth(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn turned(from: Vec3, to: Vec3, t: f64) -> Vec3 {
    let turn = glam::Quat::from_rotation_arc(from, to);
    (glam::Quat::IDENTITY.slerp(turn, t as f32) * from).normalize()
}

/// Metres that have to be left free below the way, so far from the truck.
fn room(away: f64) -> f64 {
    (away * 0.35 - 1.).clamp(0., 45.)
}

impl Perch {
    fn view(&self, at: DVec3, time: f64) -> View {
        let turn = time / self.round * std::f64::consts::TAU;
        let level = |a: f64| DVec3::new(a.sin(), 0., -a.cos());
        let east = self.east + self.swing * turn.sin();
        let look = level(east + self.aside);
        View { eye: at - level(east) * self.back + DVec3::Y * (self.up + self.bob * (turn * 1.4).sin()), forward: (look * self.down.cos() - DVec3::Y * self.down.sin()).as_vec3(), fov: self.fov }
    }

    /// Everywhere that it sways to.
    fn sway(&self, at: DVec3) -> impl Iterator<Item = DVec3> + '_ {
        (0..40).map(move |k| self.view(at, f64::from(k) / 40. * self.round).eye - DVec3::Y * self.bob * 2.)
    }

    /// The way from there to the truck's own camera, at `s` from 0 to 1.
    fn way(&self, time: f64, at: DVec3, behind: View, s: f64, arc: f64) -> View {
        let high = self.view(at, time);
        let aim = at + DVec3::Y * 1.2;
        let (a, b) = (high.eye - aim, behind.eye - aim);
        // Every second brings the truck closer by the same share.
        let away = a.length().powf(1. - s) * b.length().powf(s);
        let steep = |v: DVec3| v.y.atan2(v.x.hypot(v.z));
        let (from, to) = (a.x.atan2(a.z), b.x.atan2(b.z));
        let half = std::f64::consts::PI;
        let turn = from + ((to - from + half).rem_euclid(half * 2.) - half) * s;
        let rise = steep(a) + (steep(b) - steep(a)) * s + arc * (s * half).sin().powi(2);
        let eye = aim + DVec3::new(turn.sin() * rise.cos(), rise.sin(), turn.cos() * rise.cos()) * away;
        let toward = (aim - eye).as_vec3().normalize();
        let forward = turned(turned(high.forward, toward, smooth(0., 0.4, s)), behind.forward, smooth(0.7, 1., s));
        View { eye, forward, fov: high.fov + (behind.fov - high.fov) * s as f32 }
    }

    /// The least steep way that clears the hills.
    fn arc(&self, time: f64, at: DVec3, behind: View, ground: impl Fn(f64, f64) -> f64) -> f64 {
        let clears = |arc: f64| {
            (0..=100).all(|k| {
                let eye = self.way(time, at, behind, f64::from(k) / 100., arc).eye;
                eye.y - ground(eye.x, eye.z) >= room(eye.distance(at))
            })
        };
        ARCS.into_iter().find(|a| clears(*a)).unwrap_or(ARCS[ARCS.len() - 1])
    }
}

pub struct Opening {
    perch: Perch,
    time: f64,
    /// Seconds since the player started, and how steep the way down is.
    dive: Option<(f64, f64)>,
}

impl Opening {
    /// `ground` gives the height of the land. `at` is where the truck stands.
    pub fn new(at: DVec3, ground: impl Fn(f64, f64) -> f64) -> Self {
        let mut perch = MOUNTAINS;
        let short = perch.sway(at).map(|eye| ground(eye.x, eye.z) + CLEAR[0] - eye.y).fold(0., f64::max);
        perch.up += short;
        // Higher up than usual it looks farther down, so that the truck's valley stays in the picture.
        perch.down += (perch.up.atan2(perch.back) - MOUNTAINS.up.atan2(perch.back)) * 0.8;
        Self { perch, time: 0., dive: None }
    }

    /// The player has pressed the button.
    pub fn start(&mut self, at: DVec3, behind: View, ground: impl Fn(f64, f64) -> f64) {
        if self.waits() {
            self.dive = Some((0., self.perch.arc(self.time, at, behind, ground)));
        }
    }

    pub fn waits(&self) -> bool {
        self.dive.is_none()
    }

    /// False once the view has come down.
    pub fn advance(&mut self, dt: f64) -> bool {
        // The swaying dies down while the view gathers speed.
        self.time += dt * self.dive.map_or(1., |(t, _)| 1. - smooth(0., 1.6, t));
        self.dive.as_mut().is_none_or(|(t, _)| {
            *t += dt;
            *t < DIVE
        })
    }

    /// How far the view has come down, from 0 to 1.
    pub fn down(&self) -> f64 {
        self.dive.map_or(0., |(t, _)| smooth(0., DIVE, t))
    }

    pub fn view(&self, at: DVec3, behind: View) -> View {
        match self.dive {
            Some((_, arc)) => self.perch.way(self.time, at, behind, self.down(), arc),
            None => self.perch.view(at, self.time),
        }
    }
}

/// The view that draws back from the truck while the game is paused.
pub struct Aside {
    perch: Perch,
    time: f64,
    arc: f64,
    /// How far it has drawn back, from 0 to 1.
    gone: f64,
}

impl Aside {
    pub fn new(at: DVec3, behind: View, ground: impl Fn(f64, f64) -> f64) -> Self {
        let back = f64::from(behind.forward.x.atan2(-behind.forward.z));
        let clears = |perch: &Perch| {
            perch.sway(at).all(|eye| {
                // Nor may a hill stand between it and the truck.
                let seen = (1..10).map(|k| eye.lerp(at, f64::from(k) / 10.)).all(|p| p.y > ground(p.x, p.z));
                eye.y - ground(eye.x, eye.z) > CLEAR[1] && seen
            })
        };
        // Straight back if it can. Beside a slope it goes round to the open side, and only then steeply up.
        let sides = [0., 0.45, -0.45, 0.9, -0.9, 1.35, -1.35];
        let places = (0..5).flat_map(|k| sides.map(move |side| Perch { east: back + side, up: ROADSIDE.up + f64::from(k) * 12., back: ROADSIDE.back * 0.86f64.powi(k), ..ROADSIDE }));
        let level = |mut perch: Perch| {
            perch.down = perch.up.atan2(perch.back) - 0.06;
            (perch, perch.arc(0., at, behind, &ground))
        };
        let mut best: Option<(Perch, f64)> = None;
        for (perch, arc) in places.filter(clears).map(level) {
            if best.is_none_or(|b| arc < b.1) {
                best = Some((perch, arc));
            }
            if arc <= ARCS[1] {
                break;
            }
        }
        // Between walls it only rises above the truck a little.
        let (perch, arc) = best.filter(|b| b.1 <= ARCS[2]).unwrap_or_else(|| level(Perch { up: 40., back: 17., east: back, swing: 0.05, bob: 1., ..ROADSIDE }));
        Self { perch, time: 0., arc, gone: 0. }
    }

    /// False once it is back at the truck. It can turn round anywhere.
    pub fn advance(&mut self, away: bool, dt: f64) -> bool {
        self.time += dt;
        self.gone = (self.gone + if away { dt / OUT } else { -dt / BACK }).clamp(0., 1.);
        away || self.gone > 0.
    }

    pub fn gone(&self) -> f64 {
        smooth(0., 1., self.gone)
    }

    pub fn view(&self, at: DVec3, behind: View) -> View {
        self.perch.way(self.time, at, behind, 1. - self.gone(), self.arc)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use world::Land;

    fn behind(at: DVec3, turn: f64, ground: impl Fn(f64, f64) -> f64) -> View {
        let ahead = DVec3::new(turn.sin(), 0., -turn.cos());
        let mut eye = at - ahead * 7. + DVec3::Y * 3.;
        // As the truck's camera does.
        eye.y = eye.y.max(ground(eye.x, eye.z) + 0.5);
        View { eye, forward: (at + ahead * 4. + DVec3::Y * 1.2 - eye).as_vec3().normalize(), fov: 56. }
    }

    #[test]
    fn the_way_down_starts_and_ends_without_a_jump_and_stays_above_the_land() {
        let land = Land::load(include_bytes!("../../../assets/himachal.world")).unwrap();
        let ground = |x: f64, z: f64| land.height_at(x, z, &[]).max(land.lake_at(x, z));
        for place in ["Kullu", "Manali", "Kasol", "Rohtang La", "Kaza", "Shimla", "Delhi"] {
            let p = land.data.places.iter().find(|p| p.name == place).unwrap();
            let at = DVec3::new(p.x, ground(p.x, p.z) + 0.8, p.z);
            for turn in [0.24, 1.6, 3.1, -1.5] {
                let truck = behind(at, turn, ground);
                let mut it = Opening::new(at, ground);
                for _ in 0..20 * 60 {
                    assert!(it.advance(1. / 60.));
                    let eye = it.view(at, truck).eye;
                    assert!(eye.y - ground(eye.x, eye.z) > CLEAR[0] * 0.9, "{place} waits too low");
                }
                let mut last = it.view(at, truck);
                it.start(at, truck, ground);
                assert!(it.view(at, truck).eye.distance(last.eye) < 0.5, "{place} jumps at the start");
                let mut frames = 0;
                while it.advance(1. / 60.) {
                    let now = it.view(at, truck);
                    let high = now.eye.y - ground(now.eye.x, now.eye.z);
                    assert!(high > 0.45, "{place} facing {turn}: {high:.1} m above the ground at {:.2}", it.down());
                    assert!(now.forward.angle_between(last.forward) < 0.06, "{place} facing {turn} swings round at {:.2}", it.down());
                    assert!(now.eye.distance(last.eye) < last.eye.distance(at) * 0.05 + 0.1, "{place} leaps at {:.2}", it.down());
                    (last, frames) = (now, frames + 1);
                }
                assert!((380..400).contains(&frames));
                assert!(last.eye.distance(truck.eye) < 0.05 && last.forward.angle_between(truck.forward) < 0.01 && (last.fov - truck.fov).abs() < 0.1, "{place} does not end behind the truck");
            }
        }
    }

    #[test]
    fn the_view_draws_back_for_the_menu_and_returns_to_where_it_was() {
        let land = Land::load(include_bytes!("../../../assets/himachal.world")).unwrap();
        let ground = |x: f64, z: f64| land.height_at(x, z, &[]).max(land.lake_at(x, z));
        for place in ["Kullu", "Manali", "Kasol", "Rohtang La", "Kaza", "Shimla", "Delhi"] {
            let p = land.data.places.iter().find(|p| p.name == place).unwrap();
            let at = DVec3::new(p.x, ground(p.x, p.z) + 0.8, p.z);
            for turn in [0.24, 1.6, 3.1, -1.5] {
                let truck = behind(at, turn, ground);
                let mut it = Aside::new(at, truck, ground);
                assert!(it.view(at, truck).eye.distance(truck.eye) < 0.05, "{place} jumps when the menu opens");
                let mut last = it.view(at, truck);
                let mut step = |it: &Aside| {
                    let now = it.view(at, truck);
                    assert!(now.eye.y - ground(now.eye.x, now.eye.z) > 0.45, "{place} facing {turn} goes under the ground");
                    assert!(now.eye.distance(last.eye) < last.eye.distance(at) * 0.09 + 0.1 && now.forward.angle_between(last.forward) < 0.08, "{place} facing {turn} leaps at {:.2}: {:.3} of the way, {:.3} radians, arc {}", it.gone, now.eye.distance(last.eye) / last.eye.distance(at), now.forward.angle_between(last.forward), it.arc);
                    last = now;
                };
                // Out, half of the way back, out again after all, and home.
                for (away, seconds) in [(true, 30.), (false, 0.6), (true, 2.)] {
                    for _ in 0..(seconds * 60.) as u32 {
                        assert!(it.advance(away, 1. / 60.));
                        step(&it);
                    }
                }
                assert!(it.view(at, truck).eye.distance(at) > 40.);
                while it.advance(false, 1. / 60.) {
                    step(&it);
                }
                let now = it.view(at, truck);
                assert!(now.eye.distance(truck.eye) < 0.05 && now.forward.angle_between(truck.forward) < 0.01, "{place} does not come back");
            }
        }
    }
}
