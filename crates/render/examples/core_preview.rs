//! Draws a plain test scene at several hours, to judge light, shadows, sky and film without any of the game.
use glam::{DVec3, Vec2, Vec3};
use render::*;
use scenery::{Mesh, Vertex};
use std::path::Path;

fn ball(n: usize) -> Mesh {
    let mut m = Mesh::default();
    for j in 0..=n {
        for i in 0..=n * 2 {
            let (a, b) = (
                i as f32 / (n * 2) as f32 * std::f32::consts::TAU,
                j as f32 / n as f32 * std::f32::consts::PI,
            );
            let p = Vec3::new(a.cos() * b.sin(), b.cos(), -a.sin() * b.sin());
            m.vertices.push(Vertex::new(
                p.to_array(),
                p.to_array(),
                [0., 0.],
                [255; 4],
                0,
            ));
        }
    }
    let row = (n * 2 + 1) as u32;
    for j in 0..n as u32 {
        for i in 0..row - 1 {
            let k = j * row + i;
            m.indices
                .extend([k, k + row, k + 1, k + 1, k + row, k + row + 1]);
        }
    }
    m
}

struct Test {
    field: InstanceField,
    ground: wgpu::RenderPipeline,
    solid: wgpu::RenderPipeline,
    shadow: wgpu::RenderPipeline,
    empty: wgpu::BindGroup,
}

const SHADER: &str = r#"
struct Out { @builtin(position) clip: vec4f, @location(0) rel: vec3f, @location(1) normal: vec3f, @location(2) @interpolate(flat) look: u32, @location(3) @interpolate(flat) fade: f32 }
@vertex fn vertex(@location(0) p: vec3f, @location(1) n: vec4f, @builtin(instance_index) i: u32) -> Out {
    let d = drawn(i);
    let rel = d.rel + p * vec3f(1., f32(d.it.b) / 100., 1.) * d.it.scale;
    return Out(f.clip_from_rel * vec4f(rel, 1.), rel, normalize(n.xyz * vec3f(1., 100. / f32(d.it.b), 1.)), d.it.a, d.fade);
}
@fragment fn fragment(v: Out) -> @location(0) vec4f {
    if faded(v.fade, v.clip.xy) { discard; }
    var s = surface(v.rel, normalize(v.normal), vec3f(0.45, 0.42, 0.38), f32(v.look % 8u) / 7. * 0.9 + 0.08);
    if v.look >= 8u { s.metal = 1.; s.albedo = vec3f(0.9, 0.7, 0.45); }
    return finish(lit(s), v.rel);
}
struct Floor { @builtin(position) clip: vec4f, @location(0) rel: vec3f }
@vertex fn floor_vertex(@builtin(vertex_index) i: u32) -> Floor {
    let q = array<vec2f, 6>(vec2f(-1., -1.), vec2f(-1., 1.), vec2f(1., -1.), vec2f(1., -1.), vec2f(-1., 1.), vec2f(1., 1.))[i];
    let rel = vec3f(q.x * 9000., -f.eye.y, q.y * 9000.);
    return Floor(f.clip_from_rel * vec4f(rel, 1.), rel);
}
@fragment fn floor_fragment(v: Floor) -> @location(0) vec4f {
    let w = wrapped(v.rel);
    let n = noise(w.xz / 64.);
    let m = noise(w.xz / 8.);
    let albedo = mix(vec3f(0.09, 0.13, 0.04), vec3f(0.22, 0.17, 0.11), smoothstep(0.4, 0.6, n.x)) * (0.7 + 0.6 * m.y);
    return finish(lit(surface(v.rel, vec3f(0., 1., 0.), albedo, 0.9)), v.rel);
}
"#;

impl Test {
    fn new(core: &Core) -> Self {
        let field = InstanceField::new(core, "balls", 4096, &[ball(24), ball(8)], |s| {
            vec![Family {
                centre: 0.,
                radius: 4.,
                levels: vec![
                    Level { shape: s[0], until: 60. },
                    Level { shape: s[1], until: 900. },
                ],
                casts: [Some(0), Some(1), Some(1)],
            }]
        });
        let shader = core.shader(
            "test",
            &[include_str!("../src/core/instances.wgsl"), SHADER],
        );
        let make = |kind| {
            core.pipeline(&Paint {
                groups: &[&core.empty_layout, &field.layout],
                buffers: &[VERTEX],
                ..Paint::new("test", &shader, kind)
            })
        };
        Self {
            ground: core.pipeline(&Paint {
                vertex: "floor_vertex",
                fragment: Some("floor_fragment"),
                ..Paint::new("floor", &shader, Kind::Opaque)
            }),
            solid: make(Kind::Opaque),
            shadow: make(Kind::Shadow),
            empty: core.empty.clone(),
            field,
        }
    }
}

impl Layer for Test {
    fn prepare(&mut self, core: &Core, view: &View, lamps: &mut Lamps) {
        self.field.prepare(core, view);
        if view.night > 0.2 {
            for i in 0..14 {
                lamps.push(Lamp {
                    at: view.focus + DVec3::new((i % 2) as f64 * 14. - 7., 6., -12. * i as f64),
                    colour: Vec3::new(1., 0.62, 0.28) * 9.,
                    reach: 22.,
                    toward: Vec3::ZERO,
                    edge: 0.,
                });
            }
        }
    }
    fn compute(&self, pass: &mut wgpu::ComputePass) {
        self.field.compute(pass);
    }
    fn cast(&self, pass: &mut wgpu::RenderPass, cascade: usize) {
        pass.set_pipeline(&self.shadow);
        pass.set_bind_group(1, &self.empty, &[]);
        self.field.bind(pass);
        self.field.draw_all(pass, 1 + cascade, |_, _| true);
    }
    fn draw(&self, pass: &mut wgpu::RenderPass) {
        pass.set_pipeline(&self.solid);
        pass.set_bind_group(1, &self.empty, &[]);
        self.field.bind(pass);
        self.field.draw_all(pass, 0, |_, _| true);
        pass.set_pipeline(&self.ground);
        pass.draw(0..6, 0..1);
    }
}

fn main() -> anyhow::Result<()> {
    let gpu = Gpu::new(&Gpu::instance(), None)?;
    let handle = Gpu {
        adapter: gpu.adapter.clone(),
        device: gpu.device.clone(),
        queue: gpu.queue.clone(),
        name: gpu.name.clone(),
    };
    let mut r = Renderer::new(gpu, CAPTURE, Settings::default())?;
    r.measure_every(1);
    let mut test = Test::new(&r.core);
    let mut weather = air::AirLayer::new(&r.core);
    let mut spray = air::WheelSpray::default();
    let at = DVec3::new(21_000., 0., -34_000.);
    let mut things = vec![];
    for i in 0..16u32 {
        things.push(Instance {
            at: [(i % 8) as f32 * 2.6 - 9., 1., -10. - (i / 8) as f32 * 4.],
            family: 0,
            scale: 1.,
            data: [i, 100, 0],
        });
    }
    for i in 0..500u32 {
        let q = Vec2::new((i * 7919 % 1000) as f32 - 500., -((i * 104_729 % 1000) as f32) - 30.);
        things.push(Instance {
            at: [q.x, 3., q.y],
            family: 0,
            scale: 1. + (i % 3) as f32,
            data: [i % 6, 380, 0],
        });
    }
    test.field.add(&r.core.queue, at, &things);
    let shot = Capture::new(&handle.device, [1600, 900]);
    if std::env::args().any(|a| a == "bench") {
        // Frames follow each other as fast as they can, so that the card runs at its full clock.
        let state = |i: u64| FrameState {
            camera: Camera {
                eye: at + DVec3::new(0., 2.6, 4.),
                forward: Vec3::new(0.12, 0.07, -1.).normalize(),
                ..Default::default()
            },
            focus: at,
            time: i as f64 / 60.,
            dt: 1. / 60.,
            hour: 10.,
            air: Air { cloud: 0.5, ..Default::default() },
            ..Default::default()
        };
        let big = Capture::new(&handle.device, [1920, 1080]);
        let mut rows: Vec<PassTimes> = vec![];
        let mut start = std::time::Instant::now();
        for i in 0..900 {
            if i == 100 {
                handle.device.poll(wgpu::Maintain::Wait);
                start = std::time::Instant::now();
            }
            r.render(&state(i), &mut [&mut test], &big.view, big.size);
            if i % 3 == 0 {
                let q = handle.queue.submit([]);
                handle.device.poll(wgpu::Maintain::WaitForSubmissionIndex(q));
            }
            if let Some(t) = r.times() {
                if i > 100 && rows.last().is_none_or(|l| l.frame != t.frame) {
                    rows.push(t);
                }
            }
        }
        handle.device.poll(wgpu::Maintain::Wait);
        let wall = start.elapsed().as_secs_f64() * 1000. / 800.;
        let median = |f: &dyn Fn(&PassTimes) -> f32| {
            let mut v: Vec<f32> = rows.iter().map(f).collect();
            v.sort_by(f32::total_cmp);
            v[v.len() / 2]
        };
        print!("wall {wall:.2} total {:.2}", median(&|t| t.total));
        for (k, name) in PASSES.iter().enumerate() {
            print!(" {name} {:.2}", median(&|t| t.passes[k]));
        }
        println!(" ({} readings)", rows.len());
        return Ok(());
    }
    let looks = [
        ("noon", 12.5, Air::default()),
        ("cumulus", 9.5, Air { cloud: 0.5, ..Default::default() }),
        ("dusk", 18.1, Air { cloud: 0.45, ..Default::default() }),
        ("rain", 14., Air { cloud: 0.95, rain: 0.6, wet: 1., ..Default::default() }),
        ("night", 21.5, Air::default()),
        ("snow", 11., Air { cloud: 0.9, snow: 0.5, wind: 0.5, fresh: 1., ..Default::default() }),
        ("dust", 16.5, Air { cloud: 0.2, dust: 0.25, wind: 0.8, ..Default::default() }),
    ];
    for (name, hour, air) in looks {
        let camera = Camera {
            eye: at + DVec3::new(0., 2.6, 4.),
            forward: Vec3::new(if name == "dusk" { -0.9 } else { 0.12 }, 0.07, -1.).normalize(),
            ..Default::default()
        };
        for i in 0..50 {
            let state = FrameState {
                camera,
                focus: at,
                time: i as f64 / 60.,
                dt: 1. / 60.,
                hour,
                air,
                ..Default::default()
            };
            if air.dust > 0. || air.rain > 0. {
                let wheel = |k: usize| air::SprayWheel {
                    contact: true,
                    surface: if air.rain > 0. { world::Surface::WetTarmac } else { world::Surface::Gravel },
                    slide: 1.5,
                    at: at + DVec3::new(-6. + (k % 2) as f64 * 1.6 + i as f64 * 0.2, 0., -7. - (k / 2) as f64 * 2.7),
                };
                weather.spray(&mut spray, &[0, 1, 2, 3].map(wheel), Vec3::new(12., 0., 0.), 1. / 60.);
            }
            weather.splash(air.rain, camera.eye, camera.forward, |_, _| 0., 1. / 60.);
            if air.rain > 0. {
                let flash = if i == 20 { 1000. } else { 0. };
                weather.lightning.update(flash, 0., camera.eye, |_, _| 0., 1. / 60.);
            }
            r.render(&state, &mut [&mut test, &mut weather], &shot.view, shot.size);
            handle.device.poll(wgpu::Maintain::Wait);
        }
        shot.save(&handle, Path::new(&format!("out/preview/core_{name}.png")))?;
        println!("{name}: {:?}", r.times());
    }
    Ok(())
}
