//! What the player chose last time, kept in a small text file.
use std::path::Path;

pub const FILE: &str = "out/cache/choices.txt";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Choices {
    /// 0 to 1.
    pub volume: f32,
    pub muted: bool,
    /// Number of the truck in the garage.
    pub truck: usize,
}

impl Default for Choices {
    fn default() -> Self {
        Self { volume: 0.8, muted: false, truck: 0 }
    }
}

impl Choices {
    pub fn loud(&self) -> f32 {
        if self.muted { 0. } else { self.volume }
    }

    /// Anything odd in the text counts as nothing.
    fn read(text: &str) -> Self {
        let mut it = Self::default();
        for (key, value) in text.lines().filter_map(|l| l.split_once(' ')) {
            match key {
                "volume" => it.volume = value.parse().ok().filter(|v: &f32| v.is_finite()).unwrap_or(it.volume).clamp(0., 1.),
                "muted" => it.muted = value == "true",
                "truck" => it.truck = value.parse().ok().filter(|t| *t < crate::stage::TRUCKS.len()).unwrap_or(0),
                _ => {}
            }
        }
        it
    }

    fn write(&self) -> String {
        format!("volume {}\nmuted {}\ntruck {}\n", self.volume, self.muted, self.truck)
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
        let mine = Choices { volume: 0.35, muted: true, truck: 2 };
        assert_eq!(Choices::read(&mine.write()), mine);
        assert_eq!(Choices::read("volume NaN\ntruck 99\nwhat\n"), Choices::default());
    }
}
