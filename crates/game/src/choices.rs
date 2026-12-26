//! What the player chose last time, kept in a small text file.
use crate::light::{self, Lighting};
use std::path::Path;

pub const FILE: &str = "out/cache/choices.txt";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Choices {
    /// 0 to 1.
    pub volume: f32,
    pub muted: bool,
    /// Number of the truck in the garage.
    pub truck: usize,
    pub lighting: Lighting,
}

impl Default for Choices {
    fn default() -> Self {
        Self { volume: 0.8, muted: false, truck: 0, lighting: Lighting::default() }
    }
}

impl Choices {
    pub fn loud(&self) -> f32 {
        if self.muted { 0. } else { self.volume }
    }

    /// Anything odd in the text counts as nothing.
    fn read(text: &str) -> Self {
        let mut it = Self::default();
        let within = |value: &str, usual: f32, (least, most): (f32, f32)| value.parse().ok().filter(|v: &f32| v.is_finite()).unwrap_or(usual).clamp(least, most);
        for (key, value) in text.lines().filter_map(|l| l.split_once(' ')) {
            match key {
                "volume" => it.volume = within(value, it.volume, (0., 1.)),
                "muted" => it.muted = value == "true",
                "truck" => it.truck = value.parse().ok().filter(|t| *t < crate::stage::TRUCKS.len()).unwrap_or(0),
                "adapts" => it.lighting.adapts = value != "false",
                "exposure" => it.lighting.exposure = within(value, 0., light::EXPOSURE),
                "ambient" => it.lighting.ambient = within(value, 1., light::AMBIENT),
                "contrast" => it.lighting.contrast = within(value, 1., light::CONTRAST),
                "saturation" => it.lighting.saturation = within(value, 1., light::SATURATION),
                "warmth" => it.lighting.warmth = within(value, 0., light::WARMTH),
                _ => {}
            }
        }
        it
    }

    fn write(&self) -> String {
        let l = &self.lighting;
        format!("volume {}\nmuted {}\ntruck {}\nadapts {}\nexposure {}\nambient {}\ncontrast {}\nsaturation {}\nwarmth {}\n", self.volume, self.muted, self.truck, l.adapts, l.exposure, l.ambient, l.contrast, l.saturation, l.warmth)
    }

    pub fn load(file: &Path) -> Self {
        std::fs::read_to_string(file).map_or_else(|_| Self::default(), |t| Self::read(&t))
    }

    /// Losing it is no harm, so nobody hears of it.
    pub fn save(&self, file: &Path) {
        if let Some(folder) = file.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        let _ = std::fs::write(file, self.write());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_come_back_and_odd_ones_do_not() {
        let mine = Choices { volume: 0.35, muted: true, truck: 2, lighting: Lighting { adapts: false, exposure: -0.5, ambient: 1.4, contrast: 0.9, saturation: 1.2, warmth: 0.3 } };
        assert_eq!(Choices::read(&mine.write()), mine);
        assert_eq!(Choices::read("volume NaN\ntruck 99\ncontrast inf\nwhat\n"), Choices::default());
    }
}
