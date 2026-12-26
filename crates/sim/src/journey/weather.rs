//! The sky over the journey, and what it does to the roads.
use std::f64::consts::PI;

use world::himachal::climate::{dryness_at, snowiness, REAL_HEIGHT};
use world::noise::{hash2, smoothstep, value_noise};
use world::surfaces::Surface;

/// What the sky is doing at one place. All values run from 0 to 1 unless they say otherwise.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Weather {
    pub cloud: f64,
    pub rain: f64,
    pub snow: f64,
    /// Dust and smoke that always hang over the plains.
    pub haze: f64,
    /// Mist on the ground, which hides everything beyond a few dozen metres.
    pub fog: f64,
    /// A dust storm on the plains.
    pub dust: f64,
    pub wind: f64,
    /// How near a thunderstorm is.
    pub thunder: f64,
    /// Degrees Celsius.
    pub warmth: f64,
    /// Middle of the layer of cloud that clings to the hills, in real metres above the sea, and how thick it is.
    pub deck: f64,
    pub veil: f64,
}

pub const fn fair_weather() -> Weather {
    Weather { cloud: 0.1, rain: 0.0, snow: 0.0, haze: 0.4, fog: 0.0, dust: 0.0, wind: 0.3, thunder: 0.0, warmth: 20.0, deck: 2200.0, veil: 0.0 }
}

impl Default for Weather {
    fn default() -> Self {
        fair_weather()
    }
}

/// The parts of the weather that are held as they are, for photographs and tests.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HeldWeather {
    pub cloud: Option<f64>,
    pub rain: Option<f64>,
    pub snow: Option<f64>,
    pub haze: Option<f64>,
    pub fog: Option<f64>,
    pub dust: Option<f64>,
    pub wind: Option<f64>,
    pub thunder: Option<f64>,
    pub warmth: Option<f64>,
    pub deck: Option<f64>,
    pub veil: Option<f64>,
}

impl HeldWeather {
    fn over(&self, w: Weather) -> Weather {
        Weather {
            cloud: self.cloud.unwrap_or(w.cloud),
            rain: self.rain.unwrap_or(w.rain),
            snow: self.snow.unwrap_or(w.snow),
            haze: self.haze.unwrap_or(w.haze),
            fog: self.fog.unwrap_or(w.fog),
            dust: self.dust.unwrap_or(w.dust),
            wind: self.wind.unwrap_or(w.wind),
            thunder: self.thunder.unwrap_or(w.thunder),
            warmth: self.warmth.unwrap_or(w.warmth),
            deck: self.deck.unwrap_or(w.deck),
            veil: self.veil.unwrap_or(w.veil),
        }
    }
}

/// Degrees that the air cools for each real metre of height.
const LAPSE: f64 = 0.0063;
/// Spring at the level of the sea, as the average of day and night.
const SPRING: f64 = 26.0;

fn bump(from: f64, up: f64, down: f64, to: f64, x: f64) -> f64 {
    smoothstep(from, up, x) * smoothstep(to, down, x)
}

/// The weather at a place and time. It depends on nothing else, so that everyone on the same journey has the same sky.
/// `hours` counts from the first midnight. Showers drift east with the wind, build up over the hills in the afternoon, and
/// hardly ever reach the high desert behind the mountains.
pub fn forecast(seed: i32, x: f64, y: f64, z: f64, hours: f64) -> Weather {
    let real = y * REAL_HEIGHT;
    let hour = hours.rem_euclid(24.0);
    let plains = 1.0 - smoothstep(330.0, 720.0, real);
    let high = smoothstep(2700.0, 3500.0, real);
    let dry = dryness_at(x, z);
    let afternoon = bump(11.0, 14.5, 18.5, 21.5, hour);
    let front = value_noise(x / 8200.0 - hours * 0.2, z / 8200.0 + hours * 0.06, seed) * 0.6 + value_noise(x / 3300.0 - hours * 0.46, z / 3300.0 + hours * 0.12, seed + 1) * 0.4;
    // Spread evenly from 0 to 1, so that the shares below are shares of the time.
    let u = smoothstep(0.17, 0.83, front);
    let share = (0.1 + (1.0 - plains) * (0.15 + 0.13 * afternoon) + high * 0.08) * (1.0 - dry * 0.62);
    let falling = smoothstep(1.0 - share, 1.0 - share * 0.4, u);
    let cloud = (0.05 + 0.13 * value_noise(hours * 0.7, x / 5000.0, seed + 4)).max(smoothstep(1.0 - share * 2.7, 1.0 - share * 0.9, u));

    let warmth = SPRING - real * LAPSE + 5.5 * (((hour - 14.5) / 12.0) * PI).cos() * (1.0 - 0.45 * cloud) - 5.5 * falling - 2.0 * cloud;
    let cold = smoothstep(2.8, 0.2, warmth);
    let rain = falling * (1.0 - cold);
    let snow = falling * cold;
    let thunder = rain * smoothstep(0.35, 0.8, rain) * (0.35 + 0.65 * afternoon);

    let gale = value_noise(x / 5200.0 - hours * 0.42, z / 5200.0, seed + 2);
    let dust = plains * smoothstep(0.62, 0.8, gale) * bump(10.0, 12.5, 18.0, 20.5, hour) * (1.0 - falling);
    let wind = (0.12 + 0.24 * value_noise(hours * 1.3, z / 3000.0, seed + 3) + 0.26 * high + 0.6 * dust + falling * (0.25 + 0.3 * high)).min(1.0);
    let morning = bump(1.5, 4.0, 7.2, 9.6, hour) * smoothstep(0.28, 0.55, value_noise((hours / 24.0).floor() * 7.3, z / 6500.0, seed + 5));
    let haze = (plains * (0.5 + 0.18 * value_noise(hours * 0.4, x / 6000.0, seed + 6)) + (1.0 - plains) * (1.0 - high) * 0.2 + dust * 0.4).min(1.0);

    // Cloud lies along the hillsides after rain, and roads that climb go into it and out of the top.
    let deck = 1750.0 + 1050.0 * value_noise(x / 5200.0 - hours * 0.12, z / 5200.0, seed + 7) + high * 900.0;
    let veil = (1.0 - plains) * (1.0 - dry) * smoothstep(0.32, 0.8, cloud) * smoothstep(0.3, 0.62, value_noise(x / 2600.0, z / 2600.0 - hours * 0.3, seed + 8));
    let fog = (plains * morning * (1.0 - falling)).max(0.72 * veil * smoothstep(260.0, 90.0, (real - deck).abs()));
    Weather { cloud, rain, snow, haze, fog, dust, wind, thunder, warmth, deck, veil }
}

/// Pattern of ice and mud on the roads. It repeats every 1,024 m, and shaders can work it out too.
const HARMONIC: f64 = (2.0 * PI) / 1024.0;
pub fn patches(x: f64, z: f64) -> f64 {
    let k = HARMONIC;
    (x * k * 23.0 + (z * k * 11.0).sin() * 2.0).sin() * (z * k * 29.0 + (x * k * 9.0).sin() * 2.0).sin()
}
/// Value of the pattern above which a patch begins, for a share of 0 to 1 of the road.
pub fn patch_edge(share: f64) -> f64 {
    1.0 - share * 1.15
}

/// Hours that pass on the journey for each hour at the wheel.
pub const PACE: f64 = 12.0;

/// What the weather has done to the ground, as far as tyres can feel it. A copy goes to the physics world in every tick.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RoadFeel {
    pub wet: f64,
    pub fresh: f64,
    pub freeze: f64,
    pub melt: f64,
    pub ice: f64,
    pub sheltered: bool,
}

impl RoadFeel {
    /// What the wheels feel where a surface has been rained or snowed on. The place is in world coordinates.
    pub fn feel(&self, surface: Surface, x: f64, z: f64, y: f64) -> Surface {
        if self.sheltered {
            return surface;
        }
        let real = y * REAL_HEIGHT;
        let white = self.fresh * smoothstep(self.freeze - 140.0, self.freeze + 140.0, real);
        match surface {
            Surface::Tarmac | Surface::Gravel | Surface::Soil => {
                if white > 0.62 {
                    return Surface::Snow;
                }
                if white > 0.24 {
                    return Surface::Slush;
                }
                // Snow beside the road melts across it by day and freezes at night.
                let banks = if real > 3150.0 { smoothstep(3300.0, 3750.0, snowiness(y, 0.1, 0.0, x, z)) } else { 0.0 };
                if self.ice * banks > 0.2 && patches(x, z) > patch_edge(self.ice * banks * 0.5) {
                    return Surface::Ice;
                }
                if self.melt * banks > 0.2 && patches(x + 37.0, z + 11.0) > patch_edge(self.melt * banks * 0.34) {
                    return Surface::Slush;
                }
                if surface == Surface::Tarmac {
                    return if self.wet.max(self.melt * banks) > 0.3 { Surface::WetTarmac } else { surface };
                }
                if self.wet > 0.35 && patches(x + 71.0, z) > patch_edge(self.wet * 0.62) { Surface::Mud } else { surface }
            }
            Surface::Grass | Surface::Rock if white > 0.4 => Surface::Snow,
            _ => surface,
        }
    }
}

/// The hour, the weather around the truck, and what it has done to the roads.
#[derive(Clone, Debug)]
pub struct JourneyWeather {
    pub now: Weather,
    /// Hours since the first midnight.
    pub hours: f64,
    pub seed: i32,
    /// Water on the roads, and snow that has fallen lately, from 0 to 1.
    pub wet: f64,
    pub fresh: f64,
    /// Real metres above which it lies.
    pub freeze: f64,
    /// Meltwater running off the snow beside the road by day, and how much of it has frozen by night.
    pub melt: f64,
    pub ice: f64,
    /// True while the truck is inside a tunnel.
    pub sheltered: bool,
    /// Weather that is held as it is, for photographs and tests.
    pub held: Option<HeldWeather>,
    /// Real height of the truck, kept for whoever needs it.
    pub altitude: f64,
    began: bool,
}

impl JourneyWeather {
    pub fn new(seed: i32, hour: f64) -> Self {
        Self { now: fair_weather(), hours: hour, seed, wet: 0.0, fresh: 0.0, freeze: 4000.0, melt: 0.0, ice: 0.0, sheltered: false, held: None, altitude: 0.0, began: false }
    }

    pub fn hour(&self) -> f64 {
        self.hours.rem_euclid(24.0)
    }

    /// Forgets the state of the roads, for a start somewhere else.
    pub fn reset(&mut self) {
        self.began = false;
    }

    /// Lets time pass for a truck at a place in the world.
    pub fn advance(&mut self, dt: f64, x: f64, y: f64, z: f64) {
        self.hours += (dt * PACE) / 3600.0;
        let mut now = forecast(self.seed, x, y, z, self.hours);
        if let Some(held) = &self.held {
            now = held.over(now);
        }
        self.now = now;
        let real = y * REAL_HEIGHT;
        let day = bump(5.5, 9.0, 16.0, 19.5, self.hour());
        let lying = real + (now.warmth - 1.4) / LAPSE;
        let (wet, fresh) = (smoothstep(0.02, 0.3, now.rain), smoothstep(0.05, 0.5, now.snow));
        if !self.began {
            self.began = true;
            (self.wet, self.fresh, self.freeze) = (wet, fresh, lying);
        }
        let toward = |from: f64, to: f64, seconds: f64| from + (to - from) * (1.0 - (-dt / seconds).exp());
        // Showers wet a road within a minute. It takes far longer to dry, and longest without the sun.
        self.wet = toward(self.wet, wet, if wet > self.wet { 14.0 } else { 190.0 - 110.0 * day * (1.0 - now.cloud) });
        self.fresh = toward(self.fresh, fresh, if fresh > self.fresh { 38.0 } else if now.warmth > 2.0 { 60.0 } else { 420.0 });
        self.freeze = toward(self.freeze, lying, 50.0);
        let thaw = smoothstep(-1.5, 2.5, now.warmth);
        self.melt = toward(self.melt, thaw * 0.75, 60.0);
        self.ice = toward(self.ice, (1.0 - smoothstep(-2.4, 0.4, now.warmth)) * (1.0 - 0.7 * day), 60.0);
    }

    /// Grip that drivers reckon with, as a share of a dry road.
    pub fn grip(&self) -> f64 {
        let height = if self.freeze > 0.0 { self.altitude } else { 0.0 };
        1.0 - 0.2 * self.wet - 0.34 * self.fresh * if self.now.warmth < 3.0 { 1.0 } else { 0.0 } - 0.16 * self.ice * smoothstep(2900.0, 3500.0, height)
    }

    /// What tyres have to know, to be handed to the physics world.
    pub fn road_feel(&self) -> RoadFeel {
        RoadFeel { wet: self.wet, fresh: self.fresh, freeze: self.freeze, melt: self.melt, ice: self.ice, sheltered: self.sheltered }
    }

    /// See [`RoadFeel::feel`].
    pub fn feel(&self, surface: Surface, x: f64, z: f64, y: f64) -> Surface {
        self.road_feel().feel(surface, x, z, y)
    }
}

/// A different sky for every journey.
pub fn seed_of(n: i32) -> i32 {
    (hash2(n, 17, 971) * 60000.0).floor() as i32
}
