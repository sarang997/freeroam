//! Freeroam: a drive through Himachal. `freeroam` opens the window, `freeroam tour` drives by itself and measures,
//! and `freeroam film` shoots a short film.
mod cabin;
mod camera;
mod choices;
mod drive;
mod film;
mod fly;
mod input;
mod life;
mod light;
mod opening;
mod overlay;
mod panel;
mod sound;
mod stage;
mod tour;
mod window;

use std::path::{Path, PathBuf};

pub struct Options {
    from: String,
    to: String,
    hour: f32,
    /// Lets the test driver drive until a key is pressed.
    watch: bool,
    profile: bool,
    winter_ridge: bool,
    /// Begins with the mountains from the air and a button.
    opening: bool,
    /// Starts beside a dhaba instead: its number, or part of its name.
    dhaba: Option<String>,
    /// Closes the window after so many seconds and tells how even the pictures were. 0 keeps it open.
    seconds: f32,
    /// Instead of what the player chose.
    volume: Option<f32>,
}

/// Where a file goes that the game keeps between drives. An app from the Finder starts at the root of the disk, where it
/// may not write, so it has a folder in the Library.
pub fn kept_in(name: &str) -> PathBuf {
    let bundled = std::env::current_exe().is_ok_and(|exe| exe.ancestors().any(|p| p.extension().is_some_and(|e| e == "app")));
    let home = std::env::var_os("HOME").filter(|_| bundled);
    home.map_or_else(|| PathBuf::from("out/cache"), |home| Path::new(&home).join("Library/Application Support/Freeroam")).join(name)
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let text = |name: &str, usual: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned().unwrap_or_else(|| usual.to_owned());
    let number = |name: &str, usual: &str| text(name, usual).parse::<f32>().map_err(|_| anyhow::anyhow!("{name} needs a number"));
    let (from, to, hour) = (text("--from", "Kullu"), text("--to", "Manali"), number("--hour", "9.3")?);
    if args.first().is_some_and(|a| a == "departure") {
        return tour::departure(hour, number("--wait", "120")?, args.iter().any(|a| a == "--hide-traffic"));
    }
    if args.first().is_some_and(|a| a == "stations") {
        return tour::stations(&text("--folder", "out/stations"), hour);
    }
    if args.first().is_some_and(|a| a == "tour") {
        let size = [number("--width", "1920")? as u32, number("--height", "1080")? as u32];
        return tour::run(&tour::Tour { from, to, hour, seconds: number("--seconds", "40")?, every: number("--every", "0")?, size, compare: args.iter().any(|a| a == "--compare"), empty: args.iter().any(|a| a == "--empty"), air: args.iter().any(|a| a == "--air"), burst: text("--burst", ""), climb: number("--climb", "300")? as u32, rain: number("--rain", "0")? });
    }
    if args.first().is_some_and(|a| a == "portraits") {
        return tour::portraits(&from, &to, hour);
    }
    if args.first().is_some_and(|a| a == "panels") {
        return tour::panels(&from, &to, hour);
    }
    if args.first().is_some_and(|a| a == "opening") {
        return tour::opening(&text("--folder", "out/opening"), &from, &to, hour);
    }
    if args.first().is_some_and(|a| a == "lamps") {
        return tour::lamps(&text("--folder", "out/lamps/now"), &text("--only", ""));
    }
    if args.first().is_some_and(|a| a == "alive") {
        return tour::alive(&text("--folder", "out/alive/now"), &text("--only", ""));
    }
    if args.first().is_some_and(|a| a == "looks") {
        return tour::looks(&text("--folder", "out/looks/now"), &text("--only", ""));
    }
    if args.first().is_some_and(|a| a == "towns") {
        return tour::towns(&text("--folder", "out/towns/now"), &text("--only", ""), args.iter().any(|a| a == "--time"));
    }
    if args.first().is_some_and(|a| a == "nights") {
        return tour::nights(&text("--folder", "out/nights/now"), &text("--only", ""), args.iter().any(|a| a == "--time"));
    }
    if args.first().is_some_and(|a| a == "tunnels") {
        if args.iter().any(|a| a == "--drive") {
            return tour::through(&text("--folder", ""), &text("--only", ""), hour);
        }
        return tour::tunnels(&text("--folder", "out/tunnels/now"), &text("--only", ""), hour, args.iter().any(|a| a == "--time"));
    }
    if args.first().is_some_and(|a| a == "visit") {
        return tour::visit(&text("--folder", "out/dhabas/visit"), &text("--dhaba", "restaurant"), hour);
    }
    if args.first().is_some_and(|a| a == "dhabas") && args.iter().any(|a| a == "--time") {
        return tour::dhaba_times(&text("--only", ""), args.iter().any(|a| a == "--yard"));
    }
    if args.first().is_some_and(|a| a == "dhabas") {
        let hours: Vec<f32> = text("--hours", "13,20.5").split(',').filter_map(|h| h.parse().ok()).collect();
        return tour::dhabas(&text("--folder", "out/dhabas/now"), &text("--only", ""), &hours, number("--minutes", "0")?);
    }
    if args.first().is_some_and(|a| a == "film") {
        let size = [number("--width", "2560")? as u32, number("--height", "1440")? as u32];
        return film::shoot(&text("--folder", "out/film"), &text("--only", ""), size, args.iter().any(|a| a == "--stills"));
    }
    // Runs that measure or show something particular go straight to the road.
    let has = |name: &str| args.iter().any(|a| a == name);
    let opening = has("--opening") || !["--no-opening", "--seconds", "--watch", "--profile", "--winter-ridge", "--dhaba"].into_iter().any(has);
    window::run(Options { from, to, hour, opening, profile: args.iter().any(|a| a == "--profile"), watch: args.iter().any(|a| a == "--watch"), dhaba: Some(text("--dhaba", "")).filter(|d| !d.is_empty()), winter_ridge: args.iter().any(|a| a == "--winter-ridge"), seconds: number("--seconds", "0")?, volume: number("--volume", "-1").ok().filter(|v| *v >= 0.) })
}
