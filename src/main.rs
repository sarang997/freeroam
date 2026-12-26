use anyhow::{bail, ensure, Context, Result};
use std::{path::PathBuf, time::Instant};
use switchback_native::{
    render::{self, Gpu, Renderer, Target},
    scene::{Scene, View, Weather},
    terrain::Terrain,
    world::World,
};
mod lab;
mod viewer;

fn main() -> Result<()> {
    let start = Instant::now();
    let mut args = std::env::args().skip(1);
    let mut capture = None;
    let mut bench = None;
    let mut place = None;
    let mut time = None;
    let mut mode = View::Landscape;
    let mut weather = Weather::Valley;
    let mut full_hd = false;
    let mut river = false;
    let mut overview = false;
    let mut size = (1600, 900);
    while let Some(flag) = args.next() {
        let mut next = || {
            args.next()
                .with_context(|| format!("missing value for {flag}"))
        };
        match flag.as_str() {
            "--capture" => capture = Some(PathBuf::from(next()?)),
            "--bench" => bench = Some(next()?.parse::<usize>()?),
            "--place" => place = Some(next()?),
            "--hour" => time = Some(next()?.parse::<f32>()?),
            "--weather" => {
                weather = match next()?.as_str() {
                    "clear" => Weather::Clear,
                    "valley" => Weather::Valley,
                    "mist" => Weather::Mist,
                    "winter" => Weather::Winter,
                    _ => bail!("unknown weather"),
                }
            }
            "--full-hd" => full_hd = true,
            "--river" => river = true,
            "--overview" => overview = true,
            "--view" => {
                mode = match next()?.as_str() {
                    "land" => View::Landscape,
                    "relief" => View::Relief,
                    "lod" => View::Levels,
                    "wire" => View::Wire,
                    _ => bail!("unknown view"),
                }
            }
            "--size" => {
                let arg = next()?;
                let (x, y) = arg.split_once('x').context("expected WxH")?;
                size = (x.parse::<u32>()?, y.parse::<u32>()?);
            }
            "--help" | "-h" => {
                println!("switchback-native [--place NAME] [--hour 0..24] [--weather clear|valley|mist|winter] [--overview] [--river] [--full-hd] [--view land|relief|lod|wire]\nOffscreen: --capture FILE.png or --bench FRAMES [--size 1600x900]");
                return Ok(());
            }
            _ => bail!("unknown option {flag}"),
        }
    }
    ensure!(
        (64..=4096).contains(&size.0) && (64..=4096).contains(&size.1),
        "invalid image size"
    );
    ensure!(
        capture.is_none() || bench.is_none(),
        "use --capture or --bench"
    );
    if full_hd {
        size = (1920, 1080);
    }
    let world = World::load(include_bytes!("../assets/himachal.world"))?;
    eprintln!(
        "Decoded v{} in {:.0?} / {} locations / {} roads / {} rivers / {} lakes",
        world.version,
        start.elapsed(),
        world.places.len(),
        world.roads.len(),
        world.rivers.len(),
        world.lakes.len()
    );
    let (terrain, atlas) = Terrain::build(&world);
    eprintln!(
        "Survey ready in {:.0?} / {:?} / map heights {:.1}–{:.1} m",
        start.elapsed(),
        terrain.dims,
        terrain.range.0,
        terrain.range.1
    );
    let mut scene = Scene::new(&world, &terrain);
    scene.weather(weather);
    if let Some(p) = place {
        scene.visit(&world, &terrain, world.find(&p).context("place not found")?);
    }
    if let Some(h) = time {
        ensure!((0.0..=24.).contains(&h), "invalid hour");
        scene.hour = h;
    }
    if river {
        scene.river(&terrain);
    }
    if overview {
        scene.aerial(&terrain);
    }
    scene.view = mode;
    if capture.is_some() || bench.is_some() {
        let gpu = Gpu::new(&render::instance(), None)?;
        let mut renderer = Renderer::new(&gpu, atlas);
        let target = Target::new(&gpu.device, size.0, size.1);
        if let Some(path) = capture {
            lab::capture(&gpu, &mut renderer, &terrain, &scene, &target, path)?;
        }
        if let Some(n) = bench {
            lab::benchmark(
                &gpu,
                &mut renderer,
                &terrain,
                &mut scene,
                &target,
                &world,
                n,
            )?;
        }
        return Ok(());
    }
    viewer::run(world, terrain, scene, atlas, full_hd)
}
