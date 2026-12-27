//! What can be heard of the country around: wind, rivers, insects, birds, towns and temples.
use super::happen::voice;
use super::{clamp01, shelter, Scene};
use audio::bank::{Name, SoundId};
use audio::mixer::{Bus, Desk, Held, Hit, Spot, Strip, SIDES};
use glam::DVec3;
use world::{dryness_at, line_of, sample_of, sites_of, smoothstep, Cover, PlaceKind, SiteKind, REAL_HEIGHT};

/// Metres that rivers, places and buildings are looked for.
const WATER_REACH: f64 = 230.;
const STREAM_REACH: f64 = 120.;
const SITE_REACH: f64 = 420.;
/// Half the width in metres from which a stream counts as a river.
const RIVER: f32 = 5.;

fn smooth(a: f32, b: f32, v: f32) -> f32 {
    smoothstep(a.into(), b.into(), v.into()) as f32
}

/// 1 between two hours of the day, with soft edges.
fn during(hour: f32, from: f32, to: f32, soft: f32) -> f32 {
    smooth(from - soft, from + soft * 0.5, hour) * smooth(to + soft, to - soft * 0.5, hour)
}

/// A loop that only runs while it can be heard.
#[derive(Default)]
struct Bed(Option<Held>);

impl Bed {
    fn set(&mut self, desk: &mut Desk, name: Name, strip: Strip, gain: f32, rate: f32) {
        if gain > 0.004 {
            if self.0.is_none() {
                self.0 = desk.looped(name, strip);
            }
            if let Some(held) = &mut self.0 {
                desk.set(held, gain, rate, 0.5);
            }
        } else if let Some(held) = self.0.take() {
            desk.stop(held, 1.5);
        }
    }
}

/// A loop with a place, which slides to wherever it is wanted next.
#[derive(Default)]
pub(super) struct Source {
    at: DVec3,
    gain: f32,
    spot: Option<Spot>,
    bed: Bed,
}

impl Source {
    /// Slides to where it is wanted, or goes there at once if that is far off.
    pub(super) fn place(&mut self, at: DVec3, gain: f32) {
        let far = self.at.distance(at) > 70. || self.gain == 0.;
        self.at = self.at.lerp(at, if far { 1. } else { 0.45 });
        self.gain = gain;
    }

    /// Fades from where it is.
    pub(super) fn quiet(&mut self) {
        self.gain = 0.;
    }

    pub(super) fn follow(&mut self, desk: &mut Desk, name: Name, near: f32, share: f32) {
        let gain = self.gain * share;
        if gain > 0.004 {
            if self.spot.is_none() {
                self.spot = desk.spot(Bus::Nature, near, 0.12, self.at, 0.);
            }
            if let Some(spot) = &self.spot {
                desk.shift(spot, self.at, 0.);
                self.bed.set(desk, name, spot.strip, gain, 1.);
            }
        } else if let Some(spot) = self.spot.take() {
            self.bed.set(desk, name, spot.strip, 0., 1.);
            desk.leave(spot, 6.);
        }
    }
}

/// What it is like somewhere.
#[derive(Clone, Copy, Default)]
struct Here {
    forest: f32,
    settled: f32,
    fields: f32,
    plains: f32,
    dry: f32,
    real: f32,
    size: f32,
    /// 1 near the ground, and 0 for a camera high above it.
    low: f32,
}

impl Here {
    fn ease(&mut self, to: &Self, k: f32) {
        for (v, to) in [
            (&mut self.forest, to.forest), (&mut self.settled, to.settled), (&mut self.fields, to.fields), (&mut self.plains, to.plains), (&mut self.dry, to.dry), (&mut self.real, to.real), (&mut self.size, to.size), (&mut self.low, to.low),
        ] {
            *v += (to - *v) * k;
        }
    }
}

/// When each of those that speak up now and then does so next.
#[derive(Default)]
struct Due {
    bird: f64,
    rooster: f64,
    dog: f64,
    cow: f64,
    cooker: f64,
    bell: f64,
    horn: f64,
    puja: f64,
}

#[derive(Default)]
pub struct Country {
    begun: bool,
    looked: f32,
    turn: usize,
    time: f32,
    pieces: Vec<u32>,
    here: Here,
    found: Here,
    /// Metres to the nearest town or village.
    away: f64,
    temple: Option<DVec3>,
    monastery: Option<DVec3>,
    wind: [Bed; 2],
    gale: [Bed; 2],
    night: Bed,
    /// Rain in both ears, on the roof of the truck, and under the tyres.
    rain: [Bed; 2],
    roof: Bed,
    hiss: Bed,
    crickets: Bed,
    day: Bed,
    town: Bed,
    river: Source,
    stream: Source,
    bazaar: Source,
    hearth: Source,
    due: Due,
}

impl Country {
    pub fn update(&mut self, desk: &mut Desk, scene: &Scene, inside: f32) {
        let dt = scene.dt;
        self.time = (self.time + dt) % 10_000.;
        self.looked -= dt;
        let first = !self.begun;
        if first {
            let now = desk.now();
            for due in [&mut self.due.bird, &mut self.due.rooster, &mut self.due.dog, &mut self.due.cow, &mut self.due.cooker, &mut self.due.bell, &mut self.due.horn, &mut self.due.puja] {
                *due = now + f64::from(desk.between(1., 9.));
            }
            (0..4).for_each(|k| self.look(k, scene));
            self.begun = true;
        } else if self.looked < 0. {
            // One kind of thing at a time, so that no single picture has to find them all.
            self.looked = 0.15;
            self.turn = (self.turn + 1) % 4;
            self.look(self.turn, scene);
        }
        let found = self.found;
        self.here.ease(&found, if first { 1. } else { 1. - (-dt / 1.6).exp() });

        let (here, hour) = (self.here, scene.hour);
        let night = 1. - during(hour, 5.8, 19.2, 0.8);
        // Cooler with height, at night, and wherever snow lies low.
        let warmth = 31. - here.real * 0.0062 - 6. * night - ((4000. - scene.snow) / 200.).clamp(0., 12.);
        // Two slow swells that never quite repeat, on top of what the weather asks for.
        let swell = 0.72 + 0.2 * (self.time * 0.21).sin() + 0.16 * (self.time * 0.073 + 2.).sin();
        // Everything out there comes forward once the engine is off, and the wind should not drown it.
        let calm = scene.drive.cabin.calm;
        let blow = scene.wind * swell * (1. - 0.3 * calm);
        let high = smooth(2300., 3900., here.real);
        let howl = smooth(0.34, 0.95, scene.wind * (0.72 + 0.45 * high)) * swell;
        for (i, side) in SIDES.into_iter().enumerate() {
            let k = i as f32;
            self.wind[i].set(desk, Name::PineWind, side, (0.012 + blow * (0.03 + 0.065 * here.forest + 0.025 * high)) * (1. - 0.06 * k), 0.86 + 0.2 * scene.wind + k * 0.03);
            self.gale[i].set(desk, Name::Gale, side, 0.058 * howl * (1. - 0.08 * k), 0.9 + 0.22 * blow + k * 0.02);
        }

        // Insects need warmth. At night they are everywhere but in the high desert.
        let rain = scene.rain * (1. - inside);
        for (i, side) in SIDES.into_iter().enumerate() {
            let k = i as f32;
            self.rain[i].set(desk, Name::RainGround, side, if rain > 0.01 { 0.04 + 0.32 * rain.powf(0.8) } else { 0. }, 0.94 + 0.1 * rain + k * 0.015);
        }
        let pace = scene.drive.speed().abs();
        self.roof.set(desk, Name::RainRoof, SIDES[0], if scene.flying || rain < 0.02 { 0. } else { 0.03 + 0.2 * rain }, 0.95 + 0.1 * rain);
        // Tyres tear water off a wet road, the faster the louder.
        self.hiss.set(desk, Name::WetRoad, SIDES[1], if scene.flying || scene.wet < 0.05 { 0. } else { 0.32 * scene.wet * smooth(1., 18., pace) * (1. - inside) }, 0.8 + 0.014 * pace);
        // Insects stop for rain.
        let warm = (1. - smooth(0.05, 0.4, scene.rain)) * smooth(9., 18., warmth) * (1. - smooth(0.5, 0.9, scene.wind)) * here.low;
        let [side, other] = SIDES;
        self.night.set(desk, Name::NightInsects, side, 0.34 * night * warm * (1. - here.plains * 0.75) * (0.45 + 0.55 * here.forest) * (1. - here.settled * 0.5), 1.);
        self.crickets.set(desk, Name::FieldCrickets, other, 0.22 * night.max(0.5 * during(hour, 17.8, 21., 1.)) * warm * here.plains * (0.35 + 0.65 * here.fields) * (1. - here.settled * 0.7), 1.);
        self.day.set(desk, Name::Crickets, other, 0.065 * (1. - night) * warm * (1. - here.plains) * (1. - here.forest * 0.6) * (1. - here.settled), 1.);
        let busy = during(hour, 7.5, 21., 1.6);
        self.town.set(desk, Name::TownMurmur, side, smooth(0.02, 0.5, here.settled) * here.size * here.low * (0.035 + 0.14 * busy), 1.);
        // Leave space for the tyres when driving beside a river. The bank
        // comes back into focus when we pull over or leave the truck.
        let bank = if scene.flying { 1. } else { 1. - 0.4 * smooth(1., 10., scene.drive.speed().abs()) };
        self.river.follow(desk, Name::BigRiver, 11., 0.21 * bank);
        self.stream.follow(desk, Name::Creek, 5., 0.23 * bank);
        self.bazaar.follow(desk, Name::Bazaar, 16., during(hour, 9., 20.5, 1.2));
        self.hearth.follow(desk, Name::Kitchen, 5., during(hour, 6., 23., 1.));
        if inside < 0.5 {
            self.call(desk, scene, night, warm, warmth);
        }
    }

    /// Finds out about one side of the place: 0 the land, 1 water, 2 towns, 3 buildings.
    fn look(&mut self, what: usize, scene: &Scene) {
        let (land, eye) = (&scene.drive.land, scene.eye);
        let found = &mut self.found;
        match what {
            0 => {
                let (mut trees, mut fields) = (0., 0.);
                for n in 0..9 {
                    let far = if n == 0 { 0. } else if n % 2 == 1 { 26. } else { 58. };
                    let angle = f64::from(n) * 0.785;
                    match land.cover_at(eye.x + angle.sin() * far, eye.z + angle.cos() * far) {
                        Cover::Trees | Cover::Orchard => trees += 1. / 9.,
                        Cover::Crops | Cover::Grass => fields += 1. / 9.,
                        _ => {}
                    }
                }
                found.real = (eye.y * REAL_HEIGHT) as f32;
                found.dry = dryness_at(eye.x, eye.z) as f32;
                found.plains = 1. - smooth(330., 720., found.real);
                found.forest = trees * (1. - found.dry * 0.8);
                found.fields = fields;
                // A camera high above the trees does not hear them.
                let up = (eye.y - land.smooth_at(eye.x, eye.z)) as f32;
                found.low = 1. - smooth(40., 260., up);
                found.forest *= found.low;
            }
            1 => self.look_for_water(scene),
            2 => {
                let near = |p: &&world::PlaceData| (p.x - eye.x).hypot(p.z - eye.z);
                let nearest = land.data.places.iter().filter(|p| !matches!(p.kind, PlaceKind::Pass | PlaceKind::Sight)).min_by(|a, b| near(a).total_cmp(&near(b)));
                self.away = nearest.as_ref().map_or(f64::MAX, near);
                found.settled = land.settled(eye.x, eye.z).max(0.) as f32;
                let kind = nearest.map_or(PlaceKind::Village, |p| p.kind);
                found.size = match kind {
                    PlaceKind::City => 1.,
                    PlaceKind::Town => 0.75,
                    _ => 0.32,
                };
                match nearest {
                    Some(p) if kind != PlaceKind::Village && self.away < 260. => {
                        let gain = if kind == PlaceKind::City { 0.34 } else { 0.27 } * smoothstep(260., 150., self.away) as f32;
                        self.bazaar.place(DVec3::new(p.x, land.smooth_at(p.x, p.z) + 2., p.z), gain);
                    }
                    _ => self.bazaar.gain = 0.,
                }
            }
            _ => {
                (self.temple, self.monastery) = (None, None);
                let (mut temple, mut monastery, mut hearth, mut kitchen) = (SITE_REACH, SITE_REACH, 75., None);
                for site in sites_of(land).within(eye.x - SITE_REACH, eye.z - SITE_REACH, eye.x + SITE_REACH, eye.z + SITE_REACH) {
                    if world::establishment_at(land, site).is_some() {
                        // Those that are alive make their own noise.
                        continue;
                    }
                    let at = DVec3::new(site.x, site.y, site.z);
                    let (d, least, place) = match site.kind {
                        SiteKind::Monastery => (at.distance(eye), &mut monastery, &mut self.monastery),
                        SiteKind::Pagoda | SiteKind::Shrine => (at.distance(eye), &mut temple, &mut self.temple),
                        SiteKind::Dhaba | SiteKind::HighwayDhaba | SiteKind::Stall => (at.distance(eye), &mut hearth, &mut kitchen),
                        _ => continue,
                    };
                    if d < *least {
                        (*least, *place) = (d, Some(at));
                    }
                }
                match kitchen {
                    Some(at) => self.hearth.place(at + DVec3::Y, 0.5 * smoothstep(75., 45., hearth) as f32),
                    None => self.hearth.gain = 0.,
                }
            }
        }
    }

    fn look_for_water(&mut self, scene: &Scene) {
        let (land, eye) = (&scene.drive.land, scene.eye);
        land.river_index.within(eye.x - WATER_REACH, eye.z - WATER_REACH, eye.x + WATER_REACH, eye.z + WATER_REACH, &mut self.pieces);
        let mut found: [(f64, Option<(usize, usize)>); 2] = [(WATER_REACH, None), (STREAM_REACH, None)];
        for &piece in &self.pieces {
            let (l, i) = (line_of(piece), sample_of(piece));
            let line = &land.rivers()[l];
            let gap = DVec3::new(line.x[i] - eye.x, (line.level[i] - eye.y) * 1.2, line.z[i] - eye.z).length() - f64::from(line.half[i]);
            let best = &mut found[usize::from(line.half[i] < RIVER)];
            if gap < best.0 {
                *best = (gap, Some((l, i)));
            }
        }
        for (k, (gap, piece)) in found.into_iter().enumerate() {
            let source = if k == 0 { &mut self.river } else { &mut self.stream };
            let Some((l, i)) = piece else {
                source.gain = 0.;
                continue;
            };
            let line = &land.rivers()[l];
            let half = f64::from(line.half[i]);
            // It is heard from its nearer bank, and steep water is louder than flat water.
            let (dx, dz) = (eye.x - line.x[i], eye.z - line.z[i]);
            let out = (half / dx.hypot(dz).max(1.)).min(1.);
            let j = (i + 4).min(line.x.len() - 1);
            let fall = ((line.level[i] - line.level[j]).abs() / ((j - i) as f64 * 16.).max(1.)) as f32;
            let (loud, reach) = if k == 0 {
                (0.8 * (0.3 + 0.7 * (half as f32 / 16.).min(1.)) * (0.3 + 0.7 * smooth(0.002, 0.03, fall)), WATER_REACH)
            } else {
                (0.6 * (0.35 + 0.65 * smooth(0.004, 0.05, fall)), STREAM_REACH)
            };
            source.place(DVec3::new(line.x[i] + dx * out, line.level[i], line.z[i] + dz * out), loud * smoothstep(reach, reach * 0.6, gap) as f32);
        }
    }

    /// Everything that speaks up now and then.
    fn call(&mut self, desk: &mut Desk, scene: &Scene, night: f32, warm: f32, warmth: f32) {
        let (here, hour, now) = (self.here, scene.hour, desk.now());
        let dawn = during(hour, 4.8, 7.6, 0.7);
        let prayer = dawn.max(during(hour, 17.4, 19.8, 0.7));
        let village = self.away < 420.;
        let due = |due: &mut f64, desk: &mut Desk, a: f32, b: f32| {
            let is = now > *due;
            if is {
                *due = now + f64::from(desk.between(a, b));
            }
            is
        };
        let d = &mut self.due;
        // Birds sing most at dawn, and hardly at all on a frozen pass.
        let lively = ((1. - night) * (0.55 + 0.45 * dawn) * smooth(-6., 6., warmth) + night * 0.16 * warm).max(0.05).powf(0.8) * (1. + 0.7 * scene.drive.cabin.calm) * (1. - 0.8 * scene.rain);
        if due(&mut d.bird, desk, 2.4 / lively, 8.5 / lively) {
            bird(desk, scene, &here, night > 0.6);
        }
        if due(&mut d.rooster, desk, 4., 15.) && village && dawn > 0.3 && here.real < 3900. {
            around(desk, scene, Name::Rooster, [40., 190.], 1.5, 16., 0.34);
        }
        if due(&mut d.dog, desk, 7., 32.) && (village || here.settled > 0.1) && night > 0.4 {
            let name = if here.real > 2600. || desk.luck() < 0.25 { Name::ShepherdDog } else { Name::StreetDog };
            around(desk, scene, name, [50., 220.], 1., 16., 0.23);
        }
        if due(&mut d.cow, desk, 12., 50.) && village && night < 0.5 && here.real < 3400. {
            let name = if desk.luck() < 0.45 { Name::Cow } else { Name::CowBell };
            around(desk, scene, name, [30., 110.], 1., 8., 0.3);
        }
        let meal = during(hour, 7., 9.5, 1.).max(during(hour, 12., 14., 1.)).max(during(hour, 18.5, 21., 1.));
        if due(&mut d.cooker, desk, 16., 60.) && here.settled > 0.1 && meal > 0.3 {
            around(desk, scene, Name::Cooker, [18., 60.], 2., 6., 0.26);
        }
        if due(&mut d.bell, desk, 9. / (0.35 + prayer), 34. / (0.35 + prayer)) {
            if let (Some(at), true) = (self.temple, night < 0.95) {
                let name = if desk.luck() < 0.6 { Name::ShrineBell } else { Name::TempleBell };
                there(desk, scene, name, at + DVec3::Y * 3., 14., 0.5);
            } else if village && here.dry < 0.5 && here.plains < 0.5 && prayer > 0.35 {
                around(desk, scene, Name::TempleBell, [70., 200.], 4., 20., 0.4);
            }
        }
        if let Some(at) = self.monastery {
            if due(&mut d.horn, desk, 16., 38.) && prayer > 0.3 {
                there(desk, scene, Name::LongHorns, at + DVec3::Y * 9., 40., 0.75);
            }
            if due(&mut d.puja, desk, 11., 30.) && night < 0.7 {
                there(desk, scene, Name::Puja, at + DVec3::Y * 4., 18., 0.4);
            }
        }
    }
}

/// Which birds there are depends on the country: woods, plains or the high desert.
fn bird(desk: &mut Desk, scene: &Scene, here: &Here, night: bool) {
    let roll = desk.luck();
    let mut sing = |name, reach, lift, near, gain| {
        // Those that are really there speak for themselves.
        let seen = scene.birds.is_some_and(|b| b.flocks.iter().any(|f| voice(f.kind).is_some_and(|v| v.0 == name && name != Name::Chirps)));
        if !seen {
            around(desk, scene, name, reach, lift, near, gain);
        }
    };
    if night {
        if here.forest > 0.25 && here.real < 3300. {
            sing(Name::Owl, [40., 140.], 9., 20., 0.3);
        }
    } else if here.dry > 0.45 || here.real > 3500. {
        if roll < 0.62 {
            sing(Name::Chough, [30., 150.], 28., 22., 0.32);
        }
    } else if here.plains > 0.5 {
        match roll {
            r if r < 0.3 => sing(Name::Crow, [20., 110.], 9., 12., 0.34),
            r if r < 0.44 => sing(Name::Koel, [50., 170.], 10., 26., 0.32),
            r if r < 0.66 => sing(Name::Parakeet, [15., 90.], 14., 14., 0.24),
            r if r < 0.94 => sing(Name::Chirps, [8., 32.], 5., 13., 0.24),
            _ => sing(Name::Kite, [40., 120.], 50., 28., 0.32),
        }
    } else {
        // Small birds stay in the woods.
        let woods = (roll * 97.).fract() < 0.3 + here.forest;
        match roll {
            r if r < 0.52 && woods => sing(Name::Chirps, [9., 34.], 7., 14., 0.26),
            r if r < 0.68 && woods => sing(Name::Thrush, [18., 60.], 6., 14., 0.2),
            r if r < 0.68 => {}
            r if r < 0.8 && here.real < 2700. => sing(Name::Barbet, [60., 190.], 12., 14., 0.42),
            r if r < 0.89 && here.real < 3100. => sing(Name::Cuckoo, [60., 210.], 12., 14., 0.36),
            r if r < 0.95 => sing(Name::Kite, [45., 130.], 45., 14., 0.32),
            _ => sing(Name::Crow, [45., 130.], 45., 14., 0.32),
        }
    }
}

/// Plays something from anywhere around the listener, a little above the ground.
fn around(desk: &mut Desk, scene: &Scene, name: Name, reach: [f32; 2], lift: f64, near: f32, gain: f32) {
    let (angle, far) = (f64::from(desk.luck()) * std::f64::consts::TAU, f64::from(desk.between(reach[0], reach[1])));
    let (x, z) = (scene.eye.x + angle.sin() * far, scene.eye.z + angle.cos() * far);
    there(desk, scene, name, DVec3::new(x, scene.drive.land.smooth_at(x, z) + lift, z), near, gain);
}

fn there(desk: &mut Desk, scene: &Scene, name: Name, at: DVec3, near: f32, gain: f32) {
    let hidden = clamp01(shelter(&scene.drive.land, scene.eye, at) * 0.7);
    let sound: SoundId = desk.take(name);
    let hit = Hit::new(gain * desk.between(0.75, 1.), desk.between(0.94, 1.06));
    desk.once_at(sound, Bus::Nature, at, near, hit, 0.65, hidden);
}
