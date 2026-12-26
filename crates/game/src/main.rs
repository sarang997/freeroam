//! Switchback: a drive through Himachal. `switchback` opens the window, `switchback tour` drives by itself and measures.
mod cabin;
mod camera;
mod choices;
mod drive;
mod fly;
mod input;
mod light;
mod overlay;
mod panel;
mod sound;
mod stage;
mod tour;
mod window;

pub struct Options {
    from: String,
    to: String,
    hour: f32,
    /// Lets the test driver drive until a key is pressed.
    watch: bool,
    winter_ridge: bool,
    /// Closes the window after so many seconds and tells how even the pictures were. 0 keeps it open.
    seconds: f32,
    /// Instead of what the player chose.
    volume: Option<f32>,
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let text = |name: &str, usual: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned().unwrap_or_else(|| usual.to_owned());
    let number = |name: &str, usual: &str| text(name, usual).parse::<f32>().map_err(|_| anyhow::anyhow!("{name} needs a number"));
    let (from, to, hour) = (text("--from", "Kullu"), text("--to", "Manali"), number("--hour", "9.3")?);
    if args.first().is_some_and(|a| a == "tour") {
        let size = [number("--width", "1920")? as u32, number("--height", "1080")? as u32];
        return tour::run(&tour::Tour { from, to, hour, seconds: number("--seconds", "40")?, every: number("--every", "0")?, size, compare: args.iter().any(|a| a == "--compare"), empty: args.iter().any(|a| a == "--empty"), air: args.iter().any(|a| a == "--air"), burst: text("--burst", ""), climb: number("--climb", "300")? as u32 });
    }
    if args.first().is_some_and(|a| a == "portraits") {
        return tour::portraits(&from, &to, hour);
    }
    if args.first().is_some_and(|a| a == "panels") {
        return tour::panels(&from, &to, hour);
    }
    if args.first().is_some_and(|a| a == "lamps") {
        return tour::lamps(&text("--folder", "out/lamps/now"), &text("--only", ""));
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
    window::run(Options { from, to, hour, watch: args.iter().any(|a| a == "--watch"), winter_ridge: args.iter().any(|a| a == "--winter-ridge"), seconds: number("--seconds", "0")?, volume: number("--volume", "-1").ok().filter(|v| *v >= 0.) })
}
