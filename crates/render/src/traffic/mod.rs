//! Everyone else on the road. Each kind of vehicle and wheel is drawn in one go, however many there are.
mod cargo;
mod fleet;
mod distant;
mod ride;
mod stops;

pub use distant::DistantLayer;
pub use ride::{Car, Ride, Wheels, WHEELS};

use crate::air::{AirLayer, Dice};
use crate::core::{array_texture, pool, Core, Kind, Lamp, Lamps, Layer, Mips, Paint, Shape, View, CASCADES, VERTEX};
use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Mat4, Vec3};
use ride::BIKE;
use scenery::models::Props;
use wgpu as w;

/// Metres from the camera at which the simple models take over, how much nearer they give way again, and the seconds
/// that either takes. Blending by distance would show both for as long as somebody stays there.
const SIMPLE: f32 = 50.;
const SLACK: f32 = 5.;
const CHANGE: f32 = 0.25;
/// Beyond these, wheels are part of the shadow, and too small to be seen.
const WHEEL_SHADOWS: f32 = 60.;
const WHEELS_SEEN: f32 = 280.;
/// Seconds that a vehicle takes to come or go.
const FADE: f32 = 0.7;
const VIEWS: usize = 1 + CASCADES;
/// Six kinds of vehicles and three of wheels, each in two levels of detail.
const SHAPES: usize = 18;
const LOADS: usize = SHAPES + fleet::COUNT;
const PARTS: usize = 4096;
const GLARES: usize = 512;

/// A body or a wheel.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Part {
    /// Rows that take a place on the model to where it is, measured from the eye.
    rows: [[f32; 4]; 3],
    /// Colour and dirt.
    paint: [f32; 4],
    /// Headlamps, stop lamps, indicators on the left and right.
    lamps: [f32; 4],
    /// Share of the pixels that are drawn, as in `instances.wgsl`, and 1 for wheels.
    more: [f32; 4],
    dents: [[f32; 4]; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Glare {
    at: [f32; 3],
    size: f32,
    tone: [f32; 4],
}

/// How the frame that comes looks at the traffic.
#[derive(Clone, Copy, Debug)]
pub struct Watch {
    pub eye: DVec3,
    /// The player's truck, if the camera looks at it. Nobody is drawn in between.
    pub own: Option<DVec3>,
    /// Goes up when everything was put somewhere at once, which nobody should see fading in.
    pub cuts: u32,
    /// Seconds since the start, and since the last frame.
    pub now: f64,
    pub dt: f32,
}

pub struct TrafficLayer {
    vertices: w::Buffer,
    indices: w::Buffer,
    shapes: Vec<Shape>,
    damaged: [usize; LOADS],
    parts: w::Buffer,
    glares: w::Buffer,
    group: w::BindGroup,
    glare_group: w::BindGroup,
    solid: w::RenderPipeline,
    fading: w::RenderPipeline,
    shadow: w::RenderPipeline,
    glare: w::RenderPipeline,
    parking: fleet::parking::Parking,
    stops: Vec<stops::Stop>,
    /// Connections in world metres. Only nearby, attached lines use instances.
    pub hoses: Vec<(DVec3, DVec3, f32)>,
    hose_shape: usize,
    rides: Vec<Ride>,
    gone: Vec<Ride>,
    dice: Dice,
    cuts: u32,
    /// For each view, what to draw: shape, whether it fades, and which parts.
    draws: [Vec<(usize, bool, std::ops::Range<u32>)>; VIEWS],
    glare_count: u32,
    // Kept from frame to frame, to be filled again.
    sorted: Vec<(usize, Part)>,
    packed: Vec<Part>,
    shining: Vec<Glare>,
    circuits: Vec<[f32; 4]>,
    /// Vehicles in the picture.
    pub seen: usize,
}

impl TrafficLayer {
    pub fn new(core: &Core, land: &world::Land) -> anyhow::Result<Self> {
        let props = Props::load()?;
        let mut meshes: Vec<_> = props.shapes[..SHAPES / 2].iter().flat_map(|d| [d.high.clone(), d.low.clone()]).collect();
        meshes.extend(fleet::meshes());
        meshes.extend(cargo::loads());
        meshes.extend(stops::meshes(&props));
        let damaged = std::array::from_fn(|i| {
            if i % 2 != 0 || (12..SHAPES).contains(&i) { return i; }
            let shape = meshes.len();
            meshes.push(crate::crumple::panels(&meshes[i]));
            shape
        });
        let hose_shape = meshes.len();
        let mut section = scenery::Mesh::default();
        cargo::block(&mut section, [0.; 3], [1.; 3], 0x192128);
        meshes.push(section);
        let (vertices, indices, shapes) = pool(&core.device, "traffic", &meshes);
        let atlas = array_texture(&core.device, &core.queue, "traffic atlas", &props.atlas, Mips::Average);
        let signs = array_texture(&core.device, &core.queue, "fleet paint", &fleet::atlas()?, Mips::Average);
        let d = &core.device;
        let buffer = |label, size: usize| d.create_buffer(&w::BufferDescriptor { label: Some(label), size: size as u64, usage: w::BufferUsages::STORAGE | w::BufferUsages::COPY_DST, mapped_at_creation: false });
        let parts = buffer("traffic parts", PARTS * size_of::<Part>());
        let glares = buffer("traffic glares", GLARES * size_of::<Glare>());
        let storage = w::BindGroupLayoutEntry {
            binding: 0,
            visibility: w::ShaderStages::VERTEX_FRAGMENT,
            ty: w::BindingType::Buffer { ty: w::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        };
        let picture = w::BindGroupLayoutEntry {
            binding: 1,
            visibility: w::ShaderStages::FRAGMENT,
            ty: w::BindingType::Texture { sample_type: w::TextureSampleType::Float { filterable: true }, view_dimension: w::TextureViewDimension::D2Array, multisampled: false },
            count: None,
        };
        let layout = d.create_bind_group_layout(&w::BindGroupLayoutDescriptor { label: Some("traffic"), entries: &[storage, picture, w::BindGroupLayoutEntry { binding: 2, ..picture }] });
        let glare_layout = d.create_bind_group_layout(&w::BindGroupLayoutDescriptor { label: Some("traffic glare"), entries: &[storage] });
        let group = d.create_bind_group(&w::BindGroupDescriptor {
            label: Some("traffic"),
            layout: &layout,
            entries: &[w::BindGroupEntry { binding: 0, resource: parts.as_entire_binding() }, w::BindGroupEntry { binding: 1, resource: w::BindingResource::TextureView(&atlas) }, w::BindGroupEntry { binding: 2, resource: w::BindingResource::TextureView(&signs) }],
        });
        let glare_group = d.create_bind_group(&w::BindGroupDescriptor { label: Some("traffic glare"), layout: &glare_layout, entries: &[w::BindGroupEntry { binding: 0, resource: glares.as_entire_binding() }] });
        let shader = core.shader("traffic", &[include_str!("../crumple.wgsl"), include_str!("traffic.wgsl")]);
        let make = |kind, fragment| core.pipeline(&Paint { groups: &[&layout], buffers: &[VERTEX], fragment, ..Paint::new("traffic", &shader, kind) });
        let shine = core.shader("traffic glare", &[include_str!("glare.wgsl")]);
        let glare = core.pipeline(&Paint { groups: &[&glare_layout], cull: None, ..Paint::new("traffic glare", &shine, Kind::Add) });
        Ok(Self {
            parking: fleet::parking::Parking::new(land),
            stops: stops::all(land),
            hose_shape,
            hoses: Vec::new(),
            solid: make(Kind::Opaque, Some("fragment")),
            fading: make(Kind::Opaque, Some("fading_fragment")),
            shadow: make(Kind::Shadow, None),
            glare,
            vertices,
            indices,
            shapes,
            damaged,
            parts,
            glares,
            group,
            glare_group,
            rides: vec![],
            gone: vec![],
            dice: Dice::new(77),
            cuts: 0,
            draws: Default::default(),
            glare_count: 0,
            sorted: vec![],
            packed: vec![],
            shining: vec![],
            circuits: vec![],
            seen: 0,
        })
    }

    /// Follows the simulation by one frame.
    pub fn follow(&mut self, cars: &[Car], watch: &Watch, air: &mut AirLayer) {
        let Watch { eye, own, cuts, now, dt } = *watch;
        for (i, car) in cars.iter().enumerate().skip(self.rides.len()) {
            let n = cars[..i].iter().filter(|c| c.name == car.name).count();
            self.rides.push(Ride::new(i, n, car.name));
        }
        self.rides.truncate(cars.len());
        let cut = std::mem::replace(&mut self.cuts, cuts) != cuts;
        self.parking.follow(watch, cut);
        for stop in &mut self.stops { stop.follow(watch, cars, cut); }
        if cut {
            self.gone.clear();
        }
        let step = dt / FADE;
        for (ride, car) in self.rides.iter_mut().zip(cars) {
            let was = ride.car;
            if was.here && !cut && ride.there > 0. && (!car.here || car.jumps != was.jumps) {
                self.gone.push(ride.clone());
            }
            if !car.here {
                ride.car.here = false;
                continue;
            }
            let jumped = ride.follow(car, now, dt);
            ride.there = if cut || (jumped && was.here && was.at.distance_squared(car.at) < 16.) { 1. } else { (ride.there + step).min(1.) };
            let far = car.at.distance(eye) as f32;
            let simple = far > if ride.simple > 0.5 { SIMPLE - SLACK } else { SIMPLE };
            let change = if simple { dt } else { -dt } / CHANGE;
            ride.simple = if cut || jumped { f32::from(simple) } else { (ride.simple + change).clamp(0., 1.) };
            let clear = !own.is_some_and(|own| ride.hides(eye, own));
            ride.clear = (ride.clear + if clear { dt * 5. } else { -dt * 7. }).clamp(0., 1.);
            if car.at.distance_squared(eye) < 110. * 110. {
                ride.exhale(air, &mut self.dice, eye, dt);
            }
        }
        for ride in &mut self.gone {
            ride.there -= step;
            ride.coast(dt);
        }
        self.gone.retain(|r| r.there > 0.);
    }

    fn sort(&mut self, view: &View, lamps: &mut Lamps) {
        let eye = view.camera.eye;
        self.packed.clear();
        self.shining.clear();
        self.seen = 0;
        // Lamps are lit at dusk, and in fog.
        let dim = view.night.max((view.air.veil * 2.2).min(0.75));
        self.circuits.clear();
        for ride in self.rides.iter_mut().chain(&mut self.gone).filter(|r| r.car.here) {
            let lit = ride.lamps(view.time, dim);
            self.circuits.push(lit);
            shine(ride, view, dim, lamps, &mut self.shining);
        }
        for v in 0..VIEWS {
            self.draws[v].clear();
            self.sorted.clear();
            if v > 0 && !view.fresh[v - 1] {
                continue;
            }
            let moving = self.rides.iter().chain(&self.gone).filter(|r| r.car.here).zip(&self.circuits);
            let parked = self.parking.visible().map(|r| (r, &[0.; 4]));
            for (ride, lamps) in moving.chain(parked) {
                let car = &ride.car;
                let reach = f64::from(car.size[2]) * 0.6 + 0.3;
                let (lo, hi) = (car.at - DVec3::new(reach, 0.8, reach), car.at + DVec3::new(reach, f64::from(car.size[1]) + 0.8, reach));
                let seen = if v == 0 { view.sees(lo, hi) } else { view.casts(v - 1, lo, hi) };
                if !seen || (v > 0 && ride.there < 0.5) {
                    continue;
                }
                let far = (car.at - eye).length() as f32;
                let share = ride.there * ride.clear;
                // Detail changes by share as well: one gives way in the pixels that the other takes.
                let t = ride.simple;
                let mut levels = [(0, 0.); 2];
                let levels: &[(usize, f32)] = if v > 0 {
                    &[(1, 1.)]
                } else if share < 1. {
                    levels[0] = (usize::from(t > 0.5), share);
                    &levels[..1]
                } else if t <= 0. {
                    &[(0, 1.)]
                } else if t >= 1. {
                    &[(1, 1.)]
                } else {
                    levels = [(0, 1. - t), (1, -t)];
                    &levels
                };
                if v == 0 {
                    if share <= 0.01 {
                        continue;
                    }
                    self.seen += 1;
                }
                let base = ride.base(eye);
                let body = ride.body(base);
                let wheels = &WHEELS[car.name];
                let frame = if car.name == BIKE { body } else { base };
                for &(level, fade) in levels {
                    let part = |m: Mat4, wheel: f32| {
                        let r = m.transpose();
                        Part { rows: [r.x_axis.to_array(), r.y_axis.to_array(), r.z_axis.to_array()], paint: ride.paint.extend(ride.dirt).to_array(), lamps: *lamps, dents: if wheel == 0. { car.dents } else { [[0.; 4]; 2] }, more: [fade, wheel, car.name as f32, (ride.trim + 8 * u32::from(car.boarding.is_some()) + 16 * ride.plate + 256 * u32::from(ride.reversing())) as f32] }
                    };
                    let shape = ride.variant.map_or(car.name * 2, fleet::Body::mesh);
                    let shape = if car.dents[0][3] != 0. { self.damaged[shape + level] } else { shape + level };
                    self.sorted.push((shape, part(body, 0.)));
                    if ride.trim < 3 && (v == 0 || far < WHEEL_SHADOWS) {
                        let load = match car.name { 0 if ride.variant != Some(fleet::Body::Express) => Some(0), 2 if ride.variant != Some(fleet::Body::Tourer) => Some(1), 4 => Some(2), _ => None };
                        if let Some(n) = load {
                            self.sorted.push((LOADS + n, part(body, 0.)));
                        }
                    }
                    if far < if v == 0 { WHEELS_SEEN } else { WHEEL_SHADOWS } {
                        if ride.variant == Some(fleet::Body::Taxi) {
                            // Tailgate spare shares the wheel mesh but rides on the springs.
                            let spare = Mat4::from_scale_rotation_translation(
                                Vec3::splat(wheels.scale),
                                glam::Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
                                Vec3::new(-0.11, 1.115, -2.217),
                            );
                            self.sorted.push((wheels.shape * 2 + level, part(body * spare, 1.)));
                        }
                        self.sorted.extend((0..wheels.places.len()).map(|k| (wheels.shape * 2 + level, part(frame * ride.wheel(k), 1.))));
                    }
                }
            }
            for stop in &self.stops { stop.draw(view, v, &mut self.sorted); }
            if v == 0 {
                for &(a, b, width) in &self.hoses {
                    let (from, to) = (view.rel(a), view.rel(b));
                    if from.length_squared() > 55.*55. { continue }
                    let mut start = from;
                    for step in 1..=8 {
                        let t = step as f32 / 8.;
                        let end = from.lerp(to, t) - Vec3::Y * (1.56 * t * (1.-t));
                        let d = end - start;
                        let turn = glam::Quat::from_rotation_arc(Vec3::Z, d.normalize_or(Vec3::Z));
                        let m = Mat4::from_scale_rotation_translation(Vec3::new(width, width, d.length()+0.012), turn, (start+end)*0.5).transpose();
                        self.sorted.push((self.hose_shape, Part {
                            rows: [m.x_axis.to_array(), m.y_axis.to_array(), m.z_axis.to_array()],
                            paint: [0.1; 4], lamps: [0.; 4], more: [1., 0., 0., 0.], dents: [[0.; 4]; 2],
                        }));
                        start = end;
                    }
                }
            }
            self.sorted.truncate(PARTS - self.packed.len());
            let key = |(shape, part): &(usize, Part)| (*shape, part.more[0] < 1.);
            self.sorted.sort_unstable_by_key(key);
            for group in self.sorted.chunk_by(|a, b| key(a) == key(b)) {
                let first = self.packed.len() as u32;
                self.packed.extend(group.iter().map(|(_, part)| *part));
                let (shape, fades) = key(&group[0]);
                self.draws[v].push((shape, fades && v == 0, first..self.packed.len() as u32));
            }
        }
        self.shining.truncate(GLARES);
        self.glare_count = self.shining.len() as u32;
    }
}

/// What the lamps of a vehicle throw on the road, and how they dazzle.
fn shine(ride: &Ride, view: &View, dim: f32, lamps: &mut Lamps, glares: &mut Vec<Glare>) {
    let car = &ride.car;
    let power = ride.lit() * ride.there;
    if power < 0.05 || car.struck {
        return;
    }
    let bike = car.name == BIKE;
    let forward = car.turn * Vec3::Z;
    let [width, _, length] = car.size;
    let gaze = view.rel(car.at);
    let far = gaze.length();
    let to_focus = (car.at - view.focus).length() as f32;
    // By day the sun outshines them on the road.
    if to_focus < 170. && dim > 0.05 {
        let power = power.min(dim) * dim;
        let nose = car.at + (car.turn * Vec3::new(0., 0.75, length * 0.5 + 0.1)).as_dvec3();
        let near = ((170. - to_focus) / 50.).min(1.);
        lamps.push(Lamp { at: nose, colour: Vec3::new(1., 0.87, 0.68) * power * near * if bike { 0.5 } else { 0.8 }, reach: if bike { 24. } else { 36. }, toward: (forward - Vec3::Y * 0.05).normalize(), edge: if bike { 7. } else { 4.8 } });
        if ride.braking && to_focus < 70. {
            let tail = car.at + (car.turn * Vec3::new(0., 0.8, -length * 0.5 - 0.15)).as_dvec3();
            lamps.push(Lamp::tail(tail, forward, power * if bike { 0.5 } else { 1. }));
        }
    }
    // Lamps shine one way, so at a glance from the side there is little to see.
    let toward = -gaze.dot(forward);
    let facing = toward.abs() / far.max(0.1);
    let ahead = toward > 0.;
    let bright = power * if ahead { 0.25 + 1.15 * facing.powi(6) } else { (if ride.braking { 0.46 } else { 0.22 }) * (0.3 + 0.7 * facing) };
    let high = [0.95, 0.95, 0.86, 0.72, 0.76, 0.85][car.name];
    let lens = ride.variant.map(|model| (ride.body(ride.base(view.camera.eye)), model.lens(ahead)));
    for side in if bike { &[0.][..] } else { &[1., -1.] } {
        let at = if let Some((body, p)) = lens {
            body.transform_point3(Vec3::new(p.x * side, p.y, p.z))
        } else {
            gaze + car.turn * Vec3::new(side * width * 0.36, high, length * if ahead { 0.5 } else { -0.5 })
        };
        let tone = if ahead { [1., 0.86, 0.62, bright] } else { [1., 0.09, 0.05, bright] };
        glares.push(Glare { at: at.to_array(), size: if ahead { 1. } else { 0.4 }, tone });
    }
}

impl Layer for TrafficLayer {
    fn prepare(&mut self, core: &Core, view: &View, lamps: &mut Lamps) {
        self.sort(view, lamps);
        core.queue.write_buffer(&self.parts, 0, bytemuck::cast_slice(&self.packed));
        core.queue.write_buffer(&self.glares, 0, bytemuck::cast_slice(&self.shining));
    }

    fn cast(&self, pass: &mut w::RenderPass, cascade: usize) {
        self.paint(pass, cascade + 1);
    }

    fn draw(&self, pass: &mut w::RenderPass) {
        self.paint(pass, 0);
    }

    fn blend(&self, pass: &mut w::RenderPass) {
        if self.glare_count > 0 {
            pass.set_pipeline(&self.glare);
            pass.set_bind_group(1, &self.glare_group, &[]);
            pass.draw(0..6, 0..self.glare_count);
        }
    }
}

impl TrafficLayer {
    fn paint(&self, pass: &mut w::RenderPass, view: usize) {
        if self.draws[view].is_empty() {
            return;
        }
        pass.set_bind_group(1, &self.group, &[]);
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_index_buffer(self.indices.slice(..), w::IndexFormat::Uint32);
        for fades in [false, true] {
            let mut list = self.draws[view].iter().filter(|d| d.1 == fades).peekable();
            if list.peek().is_none() {
                continue;
            }
            pass.set_pipeline(if view > 0 { &self.shadow } else if fades { &self.fading } else { &self.solid });
            for (shape, _, parts) in list {
                let s = self.shapes[*shape];
                pass.draw_indexed(s.first..s.first + s.count, s.base, parts.clone());
            }
        }
    }
}
