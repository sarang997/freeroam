//! Pictures of the land between Kullu and Manali, and what they cost.
use glam::{DVec2, DVec3, Vec3};
use render::{ground::GroundLayer, land::LandLayer, truck::{Pose, TruckLayer}, *};
use std::{path::Path, sync::Arc, time::Instant};

fn main() -> anyhow::Result<()> {
    let gpu = Gpu::new(&Gpu::instance(), None)?;
    let handle = Gpu { adapter: gpu.adapter.clone(), device: gpu.device.clone(), queue: gpu.queue.clone(), name: gpu.name.clone() };
    let mut r = Renderer::new(gpu, CAPTURE, Settings::default())?;
    r.measure_every(1);
    let land = Arc::new(world::Land::load(include_bytes!("../../../assets/himachal.world"))?);
    let t = Instant::now();
    let mut ground = GroundLayer::new(&r.core, land.clone());
    println!("world map {:?}", t.elapsed());
    let t = Instant::now();
    let mut things = LandLayer::new(&r.core, land.clone(), &ground.scans, Path::new("out/cache/plants.bin"));
    let mut truck = TruckLayer::new(&r.core)?;
    println!("things {:?}", t.elapsed());
    let net = world::RoadNet::new(&land);
    let shot = Capture::new(&handle.device, [1600, 900]);
    // Place, metres above the road, turn from the way of the road, hour.
    let views = [("kullu", -1372., -13992., 2.6, 0., 9.5), ("naggar", -649., -16882., 2.6, 0., 16.6), ("manali", -170., -19266., 2.6, std::f64::consts::PI, 11.), ("above", -649., -16882., 260., 0.4, 9.), ("mid", -1000., -15500., 2.6, 0.2, 7.6)];
    for (name, x, z, up, turn, hour) in views {
        let on = net.nearest(x, z, 900., None).expect("a road");
        let spot = net.spot(on.road, on.s, -1.5);
        let yaw = spot.hx.atan2(spot.hz) + turn;
        let eye = DVec3::new(spot.x, spot.y + up, spot.z);
        let t = Instant::now();
        ground.settle(&r.core, eye);
        things.settle(&r.core, eye);
        let ahead = net.spot(on.road, on.s, -1.5);
        let way = if (yaw - spot.hx.atan2(spot.hz)).cos() < 0. { -1. } else { 1. };
        truck.pose = Some(Pose {
            at: DVec3::new(ahead.x + spot.hx * 7.5 * way, ahead.y + 0.62, ahead.z + spot.hz * 7.5 * way),
            turn: glam::Quat::from_rotation_y((spot.hx * way).atan2(spot.hz * way) as f32 + 0.25),
            wheels: [[0.; 3]; 4],
            places: [[0.81, 1.3], [-0.81, 1.3], [0.81, -1.3], [-0.81, -1.3]],
            braking: false,
            reversing: false,
            low: 0.,
            high: 0.,
            amber: [0.; 2],
            dust: 0.35,
            dents: [[0.; 4]; 2],
            paint: Vec3::new(0.42, 0.05, 0.03),
        });
        let settled = t.elapsed();
        let sun = sun_at(hour);
        let middle = DVec2::new((eye.x / 64.).round(), (eye.z / 64.).round()) * 64.;
        let t = Instant::now();
        for (layer, step) in [(0, 12.), (1, 64.)] {
            r.write_shade(layer, &ground.map.shade(middle, step, [sun, sun]));
        }
        let shaded = t.elapsed();
        let mut state = FrameState {
            camera: Camera { eye, forward: Vec3::new(yaw.sin() as f32, if up > 50. { -0.12 } else { 0.02 }, yaw.cos() as f32).normalize(), ..Default::default() },
            focus: eye,
            dt: 1. / 60.,
            hour,
            air: Air { cloud: 0.35, ..Default::default() },
            shade: Shade { middle: [middle; 2], step: [12., 64.], phase: 0. },
            ..Default::default()
        };
        for i in 0..70 {
            state.time = i as f64 / 60.;
            r.render(&state, &mut [&mut ground, &mut things, &mut truck], &shot.view, shot.size);
            handle.device.poll(wgpu::Maintain::Wait);
        }
        shot.save(&handle, Path::new(&format!("out/preview/land_{name}.png")))?;
        println!("{name}: road kind {} at {:.0} m; sheets {settled:?} {:?}; shade {shaded:?}; {:?}", land.roads[on.road].data.kind[0] as u32, spot.y, (ground.resident(), things.resident()), r.times().map(|t| (t.total, t.passes)));
    }
    Ok(())
}
