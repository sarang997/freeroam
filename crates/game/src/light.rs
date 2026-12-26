//! The eye that gets used to light and dark, and what the player prefers to see.

/// What the sliders of the Landscape panel say. The defaults are how the game is meant to look.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lighting {
    /// Whether the eye gets used to the light by itself.
    pub adapts: bool,
    /// In stops: 1 is twice as bright.
    pub exposure: f32,
    /// Multiplies light that does not come straight from the sun.
    pub ambient: f32,
    pub contrast: f32,
    pub saturation: f32,
    /// From -1, cold, to 1, warm.
    pub warmth: f32,
}

/// The same for the night.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Nightly {
    pub stars: f32,
    pub milky_way: f32,
    /// Brightness of the moon and its light.
    pub moon: f32,
    /// Age of the moon: 0 is new and 0.5 full.
    pub phase: f32,
    /// Mist that gathers on valley floors.
    pub fog: f32,
}

impl Default for Nightly {
    fn default() -> Self {
        Self { stars: 1., milky_way: 1., moon: 1., phase: 0.34, fog: 0.35 }
    }
}

pub const STARS: (f32, f32) = (0., 2.5);
pub const MOON: (f32, f32) = (0., 2.);
pub const SHARE_OF: (f32, f32) = (0., 1.);

/// How far each slider goes.
pub const EXPOSURE: (f32, f32) = (-2., 2.);
pub const AMBIENT: (f32, f32) = (0.3, 2.5);
pub const CONTRAST: (f32, f32) = (0.7, 1.4);
pub const SATURATION: (f32, f32) = (0., 1.8);
pub const WARMTH: (f32, f32) = (-1., 1.);

impl Default for Lighting {
    fn default() -> Self {
        Self { adapts: true, exposure: 0., ambient: 1., contrast: 1., saturation: 1., warmth: 0. }
    }
}

/// The brightness of the ground that the eye is content with, by day and by night.
const KEY: [f32; 2] = [0.19, 0.036];
/// It makes up for this share of a difference, so that shade still looks like shade.
const SHARE: f32 = 0.42;
const LEAST: [f32; 2] = [0.88, 0.6];
const MOST: [f32; 2] = [1.75, 1.45];
/// Shares of the way in a second: into the dark as in the original game, and faster into the light.
const OPENING: f32 = 1.6;
const CLOSING: f32 = 2.8;

pub struct Eye {
    gain: f32,
    /// Seconds for which it hurries, because the picture has jumped.
    hurry: f32,
}

impl Default for Eye {
    fn default() -> Self {
        Self { gain: 1., hurry: 0.6 }
    }
}

impl Eye {
    pub fn wants(seen: f32, night: f32) -> f32 {
        let between = |v: [f32; 2]| v[0] + (v[1] - v[0]) * night;
        (between(KEY) / seen.max(1e-4)).powf(SHARE).clamp(between(LEAST), between(MOST))
    }

    /// `seen` is how bright the ground looks to an eye that is not used to anything.
    pub fn look(&mut self, seen: Option<f32>, night: f32, dt: f32, jumped: bool) -> f32 {
        if jumped {
            self.hurry = 0.6;
        }
        if let Some(seen) = seen {
            let wanted = Self::wants(seen, night);
            let rate = if self.hurry > 0. {
                14.
            } else if wanted > self.gain {
                OPENING
            } else {
                CLOSING
            };
            self.gain *= (wanted / self.gain).powf(1. - (-rate * dt.max(0.)).exp());
            self.hurry -= dt;
        }
        self.gain
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_eye_opens_in_the_dark_and_closes_faster_without_leaping() {
        let mut eye = Eye { gain: 1., hurry: 0. };
        let run = |eye: &mut Eye, seen: f32| {
            let mut frames = 0;
            while (eye.gain / Eye::wants(seen, 0.) - 1.).abs() > 0.05 {
                let before = eye.gain;
                eye.look(Some(seen), 0., 1. / 60., false);
                assert!((eye.gain / before - 1.).abs() < 0.04, "a leap");
                frames += 1;
                assert!(frames < 600);
            }
            frames
        };
        let into_dark = run(&mut eye, 0.05);
        assert!(eye.gain > 1.5);
        let into_light = run(&mut eye, 0.35);
        assert!(into_light < into_dark && (60..240).contains(&into_dark), "{into_dark} {into_light}");
    }

    #[test]
    fn shade_stays_darker_than_sun_and_night_darker_than_day() {
        for pair in [0.02f32, 0.05, 0.1, 0.2, 0.4, 0.8].windows(2) {
            assert!(pair[0] * Eye::wants(pair[0], 0.) < pair[1] * Eye::wants(pair[1], 0.));
        }
        assert!(Eye::wants(0.02, 1.) < Eye::wants(0.02, 0.));
        assert!(Eye::wants(0., 0.) <= MOST[0] && Eye::wants(1e9, 0.) >= LEAST[0]);
    }

    #[test]
    fn it_gets_used_to_another_place_at_once_and_waits_for_a_reading() {
        let mut eye = Eye::default();
        assert_eq!(eye.look(None, 0., 1. / 60., true), 1.);
        for _ in 0..30 {
            eye.look(Some(0.05), 0., 1. / 60., false);
        }
        assert!((eye.gain / Eye::wants(0.05, 0.) - 1.).abs() < 0.02);
    }
}
