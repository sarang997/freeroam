//! The colours and strengths of everything that shines, for one hour and one kind of weather.
use super::{Moon, Night};
use glam::{Vec3, Vec4};

pub(super) const LATITUDE: f32 = 31.4 * std::f32::consts::PI / 180.;
/// The sun stands a little north of the equator in early spring.
const TILT: f32 = 7. * std::f32::consts::PI / 180.;
/// Clocks in India run ahead of the sun in Himachal.
const NOON: f32 = 12.4;
/// The sun is lower than this when the moon takes over.
const SUNSET: f32 = 0.01;

/// How far the sky has turned since the sun stood in the south.
pub(super) fn hour_angle(hour: f32) -> f32 {
    (hour - NOON) / 12. * std::f32::consts::PI
}

/// Direction toward the sun. East is +X and north is −Z.
pub fn sun_at(hour: f32) -> Vec3 {
    let h = hour_angle(hour);
    let east = -TILT.cos() * h.sin();
    let north = LATITUDE.cos() * TILT.sin() - LATITUDE.sin() * TILT.cos() * h.cos();
    let up = LATITUDE.sin() * TILT.sin() + LATITUDE.cos() * TILT.cos() * h.cos();
    Vec3::new(east, up, -north)
}

/// Direction toward whatever throws shadows. It never lies below the horizon.
pub fn caster_at(hour: f32, night: &Night) -> Vec3 {
    let sun = sun_at(hour);
    if sun.y >= SUNSET {
        return sun;
    }
    let mut moon = Moon::at(hour, night).toward;
    moon.y = moon.y.max(0.05);
    moon.normalize()
}

/// What the sky is doing, from 0 to 1 unless it says otherwise. A copy of the simulation's weather as the renderer needs it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Air {
    pub cloud: f32,
    pub rain: f32,
    pub snow: f32,
    pub haze: f32,
    pub fog: f32,
    pub dust: f32,
    pub wind: f32,
    /// Height of the cloud that clings to hillsides in game metres, and how thick it is.
    pub deck: f32,
    pub veil: f32,
    /// Water, fallen snow, meltwater and ice on the ground.
    pub wet: f32,
    pub fresh: f32,
    pub melt: f32,
    pub ice: f32,
    /// Game metres above which fallen snow lies.
    pub freeze: f32,
}

impl Default for Air {
    fn default() -> Self {
        Self {
            cloud: 0.25,
            rain: 0.,
            snow: 0.,
            haze: 0.2,
            fog: 0.,
            dust: 0.,
            wind: 0.3,
            deck: 440.,
            veil: 0.,
            wet: 0.,
            fresh: 0.,
            melt: 0.,
            ice: 0.,
            freeze: 800.,
        }
    }
}

type Keys = [(f32, Vec4)];
const fn v(x: f32, y: f32, z: f32, w: f32) -> Vec4 {
    Vec4::new(x, y, z, w)
}
// Light by the sine of the height of the sun. Colours are linear. The fourth number is a strength.
const SUN: &Keys = &[
    // It has faded to nothing by the time the moon takes over, so that shadows never jump.
    (0.01, v(1., 0.34, 0.12, 0.)),
    (0.04, v(1., 0.42, 0.16, 1.2)),
    (0.08, v(1., 0.53, 0.24, 2.9)),
    (0.2, v(1., 0.65, 0.33, 5.)),
    (0.32, v(1., 0.79, 0.55, 5.3)),
    (0.45, v(1., 0.87, 0.69, 5.6)),
    (0.9, v(1., 0.93, 0.82, 6.2)),
];
const TOP: &Keys = &[
    (-0.3, v(0.0003, 0.0012, 0.0043, 0.)),
    (-0.12, v(0.012, 0.022, 0.058, 0.)),
    (0., v(0.07, 0.115, 0.24, 0.)),
    (0.1, v(0.1, 0.19, 0.39, 0.)),
    (0.35, v(0.075, 0.205, 0.47, 0.)),
    (0.9, v(0.06, 0.19, 0.5, 0.)),
];
const EDGE: &Keys = &[
    (-0.3, v(0.0011, 0.0042, 0.0115, 0.)),
    (-0.12, v(0.045, 0.045, 0.075, 0.)),
    (-0.03, v(0.27, 0.16, 0.13, 0.)),
    (0.05, v(0.66, 0.39, 0.24, 0.)),
    (0.18, v(0.76, 0.56, 0.38, 0.)),
    (0.3, v(0.66, 0.63, 0.58, 0.)),
    (0.45, v(0.56, 0.65, 0.7, 0.)),
    (0.9, v(0.54, 0.66, 0.74, 0.)),
];
const SHADE: &Keys = &[
    (-0.3, v(0.24, 0.37, 0.66, 0.42)),
    (-0.1, v(0.3, 0.37, 0.62, 0.66)),
    (0., v(0.44, 0.46, 0.62, 0.95)),
    (0.12, v(0.4, 0.56, 0.78, 1.75)),
    (0.45, v(0.45, 0.61, 0.79, 2.3)),
    (0.9, v(0.46, 0.61, 0.81, 2.45)),
];
/// The same three over fresh snow, whose shade is bluer than that of any other ground.
const SUN_ON_SNOW: &Keys = &[
    (0.01, v(1., 0.34, 0.12, 0.)),
    (0.04, v(1., 0.44, 0.18, 1.1)),
    (0.08, v(1., 0.55, 0.27, 2.6)),
    (0.2, v(1., 0.74, 0.47, 4.4)),
    (0.45, v(1., 0.87, 0.69, 5.6)),
    (0.9, v(1., 0.93, 0.82, 6.2)),
];
const EDGE_ON_SNOW: &Keys = &[
    (-0.3, v(0.0011, 0.0042, 0.0115, 0.)),
    (-0.12, v(0.045, 0.045, 0.075, 0.)),
    (-0.03, v(0.27, 0.16, 0.13, 0.)),
    (0.05, v(0.62, 0.4, 0.25, 0.)),
    (0.18, v(0.68, 0.59, 0.48, 0.)),
    (0.45, v(0.56, 0.65, 0.7, 0.)),
    (0.9, v(0.54, 0.66, 0.74, 0.)),
];
const SHADE_ON_SNOW: &Keys = &[
    (-0.3, v(0.2, 0.31, 0.6, 0.34)),
    (-0.1, v(0.24, 0.33, 0.6, 0.52)),
    (0., v(0.42, 0.45, 0.62, 0.7)),
    (0.12, v(0.29, 0.51, 1., 1.65)),
    (0.45, v(0.44, 0.59, 0.84, 2.25)),
    (0.9, v(0.43, 0.59, 0.86, 2.4)),
];
/// How far the eye opens up.
const EXPOSURE: &Keys = &[
    (-0.3, v(2.6, 0., 0., 0.)),
    (-0.08, v(2., 0., 0., 0.)),
    (0.05, v(1.3, 0., 0., 0.)),
    (0.25, v(1.05, 0., 0., 0.)),
    (0.9, v(0.92, 0., 0., 0.)),
];

fn look(keys: &Keys, at: f32) -> Vec4 {
    let k = keys[1..keys.len() - 1]
        .iter()
        .take_while(|(h, _)| at > *h)
        .count();
    let ((a, x), (b, y)) = (keys[k], keys[k + 1]);
    x.lerp(y, ((at - a) / (b - a)).clamp(0., 1.))
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Daylight {
    pub sun: Vec3,
    /// Direction toward whatever casts shadows: the sun, or the moon at night.
    pub caster: Vec3,
    pub sun_colour: Vec3,
    pub sun_strength: f32,
    pub top: Vec3,
    pub edge: Vec3,
    pub shade: Vec3,
    pub shade_strength: f32,
    pub bounce: Vec3,
    /// Light around the sun in the sky.
    pub glow: Vec3,
    pub exposure: f32,
    pub night: f32,
}

impl Daylight {
    /// `flash` is how brightly lightning shows at this moment.
    pub fn at(hour: f32, air: &Air, flash: f32, night: &Night) -> Self {
        let sun = sun_at(hour);
        let h = sun.y;
        // Thick air hides the sun as well as any cloud.
        let thick = (air.fog * 1.1 + air.dust * 0.75 + air.snow * 0.5).min(1.);
        let grey = overcast(air.cloud).max(thick);
        let day = if h > -0.05 { 1. } else { 0.04 };
        let dull = (0.2 + 0.8 * ((h + 0.1) * 2.2).clamp(0., 1.)) * day;
        let s = look(SUN, h).lerp(look(SUN_ON_SNOW, h), air.fresh);
        let mut out = Self {
            sun,
            caster: sun,
            sun_colour: s.truncate(),
            sun_strength: s.w * (1. - grey * 0.94),
            top: look(TOP, h)
                .truncate()
                .lerp(Vec3::new(0.36, 0.4, 0.45) * dull, grey * 0.88),
            edge: look(EDGE, h)
                .lerp(look(EDGE_ON_SNOW, h), air.fresh)
                .truncate()
                .lerp(Vec3::new(0.5, 0.53, 0.56) * dull, grey * 0.8),
            ..Default::default()
        };
        let s = look(SHADE, h).lerp(look(SHADE_ON_SNOW, h), air.fresh);
        out.shade = s.truncate().lerp(Vec3::new(0.62, 0.66, 0.72), grey * 0.7);
        out.shade_strength = s.w * (1. + grey * 0.35);
        // Light that comes back up from sunlit land is warm.
        out.bounce = (out.sun_colour * 0.5).lerp(out.shade, 0.35) * 0.62;
        out.exposure = look(EXPOSURE, h).x;
        // Inside fog or dust there is one colour wherever one looks.
        out.top = out.top.lerp(out.edge, (thick * 1.05).min(1.));
        if air.dust > 0. {
            let brown = (air.dust * 1.15).min(1.);
            let sand = Vec3::new(0.62, 0.4, 0.2) * dull;
            out.top = out.top.lerp(sand, brown);
            out.edge = out.edge.lerp(sand, brown);
            out.shade = out.shade.lerp(Vec3::new(0.8, 0.6, 0.38), brown * 0.7);
            out.sun_colour = out.sun_colour.lerp(Vec3::new(1., 0.5, 0.2), brown);
        }
        out.night = ((0.1 - h) / 0.16).clamp(0., 1.);
        if h > -0.1 {
            out.glow = out.sun_colour
                * (1. - air.cloud * 0.8)
                * (1. - (air.fog * 1.2 + air.dust * 0.7).min(1.))
                * ((h + 0.1) * 6.).min(1.);
        }
        if h < SUNSET {
            let moon = Moon::at(hour, night).light;
            let share = ((SUNSET - h) / 0.12).clamp(0., 1.);
            out.caster = caster_at(hour, night);
            out.sun_colour = Vec3::new(0.56, 0.72, 1.);
            out.sun_strength = 0.34 * moon * share * (1. - grey * 0.9);
            // What the sun left behind fades, and the land gives back moonlight.
            let bounce = (out.sun_colour * 0.5 * moon.min(1.)).lerp(out.shade, 0.35) * 0.62;
            out.bounce = out.bounce.lerp(bounce, share);
            // The moon lights the air as well, most of all where there is much of it.
            let air = Vec3::new(0.3, 0.66, 1.) * moon * share * (1. - grey * 0.6);
            out.top += air * 0.0005;
            out.edge += air * 0.0105;
        }
        if flash > 0. {
            out.shade = out.shade.lerp(Vec3::new(0.75, 0.82, 1.), flash.min(1.));
            out.shade_strength += flash * 2.2;
            let white = Vec3::new(0.5, 0.56, 0.72);
            out.top += white * flash * 0.55;
            out.edge += white * flash * 0.7;
        }
        out
    }
}

/// Scattered clouds leave the sun alone. Only a closed cover takes it away.
fn overcast(cloud: f32) -> f32 {
    let t = ((cloud - 0.35) / 0.6).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sun_rises_in_the_east_and_stands_in_the_south_at_noon() {
        assert!(sun_at(8.).x > 0.5 && sun_at(17.).x < -0.5);
        let noon = sun_at(NOON);
        assert!(noon.z > 0. && noon.y > 0.85 && noon.x.abs() < 1e-3);
        assert!(sun_at(0.).y < -0.5);
        assert!((sun_at(10.).length() - 1.).abs() < 1e-5);
    }

    #[test]
    fn light_changes_smoothly_through_the_day() {
        let air = Air::default();
        let mut last = Daylight::at(0., &air, 0., &Night::default());
        for i in 1..=2400 {
            let d = Daylight::at(i as f32 / 100., &air, 0., &Night::default());
            assert!((d.exposure - last.exposure).abs() < 0.03);
            assert!((d.edge - last.edge).abs().max_element() < 0.03);
            assert!((d.sun_strength - last.sun_strength).abs() < 0.15);
            assert!(d.top.is_finite() && d.shade_strength > 0.);
            last = d;
        }
    }
}
