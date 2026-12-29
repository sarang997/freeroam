//! Buildings close enough to have doors and windows. Beyond them the boxes of the land layer take over.
//!
//! Two rings of tiles lie around the eye. The inner one holds shells with real openings, and windows, railings and tanks
//! as instances of one kit. The outer one holds the same buildings with painted windows. Every building gives way as a
//! whole, pixel by pixel, so that nothing jumps. Tiles are made in the background and arrive a few at a time.
use crate::core::{Core, Family, Instance, InstanceField, Kind, Lamp, Lamps, Layer, Level, Paint, Span, View, VERTEX};
use crate::land::block_texture;
use bytemuck::{Pod, Zeroable};
use glam::DVec3;
use scenery::town::houses::{build, streets, Finish};
use scenery::town::inns;
use scenery::town::kit::{kit, Piece, Unit};
use scenery::town::mesh::MeshMaker;
use scenery::town::pictures::TownPictures;
use std::collections::HashMap;
use std::ops::Range;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use wgpu as w;
use world::{homes_on, Building, Land};

type Key = (i32, i32);

/// Metres over which shells give way to painted walls, and those to boxes.
pub const NEAR: [f32; 2] = [92., 116.];
pub const MIDDLE: [f32; 2] = [370., 440.];
const SIZES: [f64; 2] = [64., 128.];
/// Tiles that may be there at once. Every one has a place in the tables on the card.
const SLOTS: usize = 384;
/// Buildings on one tile at most.
const HOUSES: usize = 256;
const BUSY: usize = 4;
const ARRIVE: usize = 2;
/// Bytes after which no other tile arrives in the same picture.
const LOAD: usize = 1 << 20;

/// One tile, ready for the card.
struct Made {
    vertices: Vec<scenery::Vertex>,
    indices: Vec<u32>,
    solid: u32,
    /// Middle of the ground floor of each building from the corner of the tile, and the seed of its doings.
    houses: Vec<[f32; 4]>,
    pieces: Vec<Instance>,
    /// The box around its shells, from the corner.
    bounds: [DVec3; 2],
}

struct Tile {
    slot: usize,
    vertices: w::Buffer,
    indices: w::Buffer,
    solid: Range<u32>,
    cut: Range<u32>,
    corner: DVec3,
    lo: DVec3,
    hi: DVec3,
    pieces: Option<u32>,
    /// Seconds since it came.
    age: f32,
    /// Whether it is seen in the picture and in each shadow map, and whether some of its buildings are giving way.
    views: u32,
    mixed: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Place {
    /// From the eye to the corner, and how much of it is there yet.
    corner: [f32; 4],
    /// Metres over which its buildings come, and over which they go.
    span: [f32; 4],
}

pub struct TownLayer {
    /// Lamps that hang outside, for whoever knows which are lit.
    pub lamps: Vec<Lamp>,
    /// Around where tiles are kept, if that is not the eye.
    pub anchor: Option<DVec3>,
    land: Arc<Land>,
    skins: w::BindGroup,
    tables: w::BindGroup,
    houses: w::Buffer,
    places: w::Buffer,
    kit: InstanceField,
    shell: [w::RenderPipeline; 2],
    fence: w::RenderPipeline,
    shade: w::RenderPipeline,
    unit: w::RenderPipeline,
    unit_cut: w::RenderPipeline,
    shade_unit: w::RenderPipeline,
    tiles: [HashMap<Key, Option<Tile>>; 2],
    busy: Vec<(usize, Key)>,
    free: Vec<usize>,
    threads: rayon::ThreadPool,
    outbox: Sender<(usize, Key, Made)>,
    inbox: Receiver<(usize, Key, Made)>,
    now: Vec<Place>,
}

/// Units whose lean version is a picture with holes.
fn is_cut(family: usize, level: usize) -> bool {
    level == 1 && matches!(Unit::ALL[family], Unit::RailIron | Unit::RailWood)
}

fn make(land: &Land, ring: usize, key: Key) -> Made {
    let size = SIZES[ring];
    let (x0, z0) = (f64::from(key.0) * size, f64::from(key.1) * size);
    let mut homes = Vec::new();
    homes_on(land, x0, z0, size, &mut homes);
    homes.truncate(HOUSES);
    let mut made = Made { vertices: vec![], indices: vec![], solid: 0, houses: vec![], pieces: vec![], bounds: [DVec3::INFINITY, DVec3::NEG_INFINITY] };
    let posts = world::street_on(land, x0, z0, size, &[]).posts;
    let inns: Vec<&world::Establishment> = world::establishments_of(land).iter().filter(|e| e.x >= x0 && e.x < x0 + size && e.z >= z0 && e.z < z0 + size).collect();
    let stations: Vec<_> = land.stations.iter().filter(|a| a.x >= x0 && a.x < x0 + size && a.z >= z0 && a.z < z0 + size).collect();
    homes.truncate(HOUSES - inns.len() - stations.len());
    if homes.is_empty() && posts.is_empty() && inns.is_empty() && stations.is_empty() {
        return made;
    }
    let finish = if ring == 0 { Finish::Near } else { Finish::Middle };
    // Ground as the picture shows it, on a grid that covers the steps of houses at the edge too.
    const MARGIN: f64 = 16.;
    let step = [2., 4.][ring];
    let side = ((size + MARGIN * 2.) / step) as usize + 1;
    let survey = land.survey(x0 - MARGIN, z0 - MARGIN, step, side, step, &[]);
    let ground = |x: f64, z: f64| {
        let most = side as f64 - 1.001;
        let (u, v) = (((x - x0 + MARGIN) / step).clamp(0., most), ((z - z0 + MARGIN) / step).clamp(0., most));
        let (i, j) = (u as usize, v as usize);
        let (a, b) = (u - i as f64, v - j as f64);
        let at = |i: usize, j: usize| f64::from(survey.height[j * side + i]);
        (at(i, j) * (1. - a) + at(i + 1, j) * a) * (1. - b) + (at(i, j + 1) * (1. - a) + at(i + 1, j + 1) * a) * b
    };
    let mut maker = MeshMaker::new(size);
    let mut pieces: Vec<Piece> = Vec::new();
    for (n, h) in homes.iter().enumerate() {
        let plan = Building::new(land, h);
        build(&plan, [x0, z0], n as u8, finish, &ground, &mut maker, &mut pieces);
        streets::surround(&plan.surroundings(land), [x0, z0], n as u8, finish, &ground, &mut maker);
        made.houses.push([(h.x - x0) as f32, h.y as f32, (h.z - z0) as f32, (h.seed & 0xffff) as f32 / 65536.]);
    }
    for e in inns {
        // Their decks reach farther than the grid does.
        let under = |x: f64, z: f64| if (x - x0 - size / 2.).abs().max((z - z0 - size / 2.).abs()) < size / 2. + MARGIN - step { ground(x, z) } else { land.height_at(x, z, &[]) };
        inns::build(e, [x0, z0], made.houses.len() as u8, finish, &under, &mut maker, &mut pieces);
        made.houses.push([(e.x - x0) as f32, e.y as f32, (e.z - z0) as f32, hours(e) + (e.seed & 0xff) as f32 / 256.]);
    }
    for a in stations {
        scenery::town::stations::build(a,[x0,z0], made.houses.len() as u8,ring==0,&mut maker);
        made.houses.push([(a.x-x0) as f32,a.y as f32,(a.z-z0) as f32,0.5]);
    }
    let before = made.houses.len();
    for (n, p) in posts.iter().enumerate().take(HOUSES - before) {
        streets::pole(p, [x0, z0], (before + n) as u8, finish, &mut maker);
        made.houses.push([(p.x - x0) as f32, p.y as f32, (p.z - z0) as f32, 0.5]);
    }
    let built = maker.done();
    (made.vertices, made.indices, made.solid) = (built.mesh.vertices, built.mesh.indices, built.solid);
    for v in &made.vertices {
        let p = DVec3::from(v.position.map(f64::from));
        made.bounds = [made.bounds[0].min(p), made.bounds[1].max(p)];
    }
    // Pieces are laid out as instances are.
    made.pieces = bytemuck::cast_slice(&pieces).to_vec();
    made
}

impl TownLayer {
    /// `cache` keeps the skins, which take a while to paint.
    pub fn new(core: &Core, land: Arc<Land>, cache: &std::path::Path) -> Self {
        let d = &core.device;
        let pictures = TownPictures::load_or_make(cache);
        let views = [&pictures.colour, &pictures.lean, &pictures.light].map(|b| block_texture(core, "town", b));
        let texture = |binding| w::BindGroupLayoutEntry {
            binding,
            visibility: w::ShaderStages::FRAGMENT,
            ty: w::BindingType::Texture { sample_type: w::TextureSampleType::Float { filterable: true }, view_dimension: w::TextureViewDimension::D2Array, multisampled: false },
            count: None,
        };
        let sharp = d.create_sampler(&w::SamplerDescriptor {
            label: Some("town"),
            address_mode_u: w::AddressMode::Repeat,
            address_mode_v: w::AddressMode::Repeat,
            mag_filter: w::FilterMode::Linear,
            min_filter: w::FilterMode::Linear,
            mipmap_filter: w::FilterMode::Linear,
            anisotropy_clamp: 4,
            ..Default::default()
        });
        let mut entries: Vec<_> = (0..3).map(texture).collect();
        entries.push(w::BindGroupLayoutEntry { binding: 3, visibility: w::ShaderStages::FRAGMENT, ty: w::BindingType::Sampler(w::SamplerBindingType::Filtering), count: None });
        let layout = d.create_bind_group_layout(&w::BindGroupLayoutDescriptor { label: Some("town"), entries: &entries });
        let mut bound: Vec<_> = views.iter().enumerate().map(|(i, v)| w::BindGroupEntry { binding: i as u32, resource: w::BindingResource::TextureView(v) }).collect();
        bound.push(w::BindGroupEntry { binding: 3, resource: w::BindingResource::Sampler(&sharp) });
        let skins = d.create_bind_group(&w::BindGroupDescriptor { label: Some("town"), layout: &layout, entries: &bound });

        let table = |binding| w::BindGroupLayoutEntry { binding, visibility: w::ShaderStages::VERTEX, ty: w::BindingType::Buffer { ty: w::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None }, count: None };
        let table_layout = d.create_bind_group_layout(&w::BindGroupLayoutDescriptor { label: Some("town tables"), entries: &[table(0), table(1)] });
        let buffer = |label, size| d.create_buffer(&w::BufferDescriptor { label: Some(label), size, usage: w::BufferUsages::STORAGE | w::BufferUsages::COPY_DST, mapped_at_creation: false });
        let houses = buffer("town houses", (SLOTS * HOUSES * 16) as u64);
        let places = buffer("town places", (SLOTS * size_of::<Place>()) as u64);
        let tables = d.create_bind_group(&w::BindGroupDescriptor { label: Some("town tables"), layout: &table_layout, entries: &[w::BindGroupEntry { binding: 0, resource: houses.as_entire_binding() }, w::BindGroupEntry { binding: 1, resource: places.as_entire_binding() }] });

        let models = kit();
        let meshes: Vec<_> = models.iter().flat_map(|m| [m.fine.clone(), m.lean.clone()]).collect();
        let mut field = InstanceField::new(core, "town kit", 120_000, &meshes, |shapes| {
            models
                .iter()
                .enumerate()
                .map(|(k, m)| {
                    let (lo, hi) = m.fine.bounds();
                    // Pieces are stretched, so the ball around them has room to spare.
                    let radius = (0..3).map(|a| lo[a].abs().max(hi[a].abs())).map(|v| v * v).sum::<f32>().sqrt() * 1.35;
                    let small = radius < 1.1;
                    Family { centre: 0., radius, levels: vec![Level { shape: shapes[k * 2], until: if small { 26. } else { 36. } }, Level { shape: shapes[k * 2 + 1], until: if small { 70. } else { 1e4 } }], casts: [Some(1), None, None] }
                })
                .collect()
        });
        field.span = Span { far: NEAR, soft: true, ..Span::default() };

        let shader = core.shader("town", &[include_str!("town.wgsl"), include_str!("shells.wgsl")]);
        let shader_kit = core.shader("town kit", &[include_str!("../core/instances.wgsl"), include_str!("town.wgsl"), include_str!("kit.wgsl")]);
        let back = Some(w::Face::Back);
        let shells = |kind, fragment, cull| core.pipeline(&Paint { groups: &[&layout, &table_layout], buffers: &[VERTEX], fragment, cull, ..Paint::new("town", &shader, kind) });
        let units = |kind, fragment, cull| core.pipeline(&Paint { groups: &[&layout, &field.layout], buffers: &[VERTEX], fragment, cull, ..Paint::new("town kit", &shader_kit, kind) });
        let (outbox, inbox) = channel();
        Self {
            lamps: vec![],
            shell: [shells(Kind::Opaque, Some("whole"), back), shells(Kind::Opaque, Some("mixed"), back)],
            fence: shells(Kind::Cutout, Some("fence"), back),
            shade: shells(Kind::Shadow, None, back),
            unit: units(Kind::Opaque, Some("whole"), back),
            unit_cut: units(Kind::Cutout, Some("fence"), back),
            shade_unit: units(Kind::Shadow, None, back),
            land,
            anchor: None,
            skins,
            tables,
            houses,
            places,
            kit: field,
            tiles: Default::default(),
            busy: vec![],
            free: (0..SLOTS).rev().collect(),
            threads: rayon::ThreadPoolBuilder::new().num_threads(2).thread_name(|i| format!("town {i}")).build().expect("threads for towns"),
            outbox,
            inbox,
            now: vec![Zeroable::zeroed(); SLOTS],
        }
    }

    /// Triangles of shells, units, and tiles that are there.
    pub fn resident(&self) -> (u32, u32, usize) {
        let all = || self.tiles.iter().flat_map(|t| t.values().flatten());
        (all().map(|t| t.cut.end / 3).sum(), self.kit.resident, all().count())
    }

    /// Metres from the eye to the middle of a tile at which it has to be there.
    fn reach(ring: usize) -> f64 {
        f64::from([NEAR, MIDDLE][ring][1]) + SIZES[ring] * 0.71 + 18.
    }

    fn missing(&self, eye: DVec3) -> Vec<(usize, Key)> {
        let mut out = Vec::new();
        for ring in 0..2 {
            let size = SIZES[ring];
            let far = (Self::reach(ring) / size).ceil() as i32;
            let (i, j) = ((eye.x / size).floor() as i32, (eye.z / size).floor() as i32);
            let mut wanted: Vec<(f64, Key)> = (-far..=far)
                .flat_map(|b| (-far..=far).map(move |a| (i + a, j + b)))
                .map(|k| (((f64::from(k.0) + 0.5) * size - eye.x).hypot((f64::from(k.1) + 0.5) * size - eye.z), k))
                .filter(|(d, k)| *d < Self::reach(ring) && !self.tiles[ring].contains_key(k) && !self.busy.contains(&(ring, *k)))
                // From high up nobody sees more than the boxes. The hill may rise as steeply as it is wide.
                .filter(|(d, k)| {
                    let ground = self.land.smooth_at((f64::from(k.0) + 0.5) * size, (f64::from(k.1) + 0.5) * size);
                    d.hypot(((eye.y - ground).abs() - size * 0.5).max(0.)) < Self::reach(ring)
                })
                .collect();
            wanted.sort_by(|a, b| a.0.total_cmp(&b.0));
            out.extend(wanted.into_iter().map(|(_, k)| (ring, k)));
        }
        out
    }

    fn store(&mut self, core: &Core, ring: usize, key: Key, made: Made, soft: bool) {
        let size = SIZES[ring];
        let corner = DVec3::new(f64::from(key.0) * size, 0., f64::from(key.1) * size);
        if made.indices.is_empty() {
            self.tiles[ring].insert(key, None);
            return;
        }
        // With no place left the boxes stay. It is asked for again when others have gone.
        let Some(slot) = self.free.pop() else { return };
        use w::util::DeviceExt;
        let buffer = |label, contents: &[u8], usage| core.device.create_buffer_init(&w::util::BufferInitDescriptor { label: Some(label), contents, usage });
        let [lo, hi] = made.bounds;
        core.queue.write_buffer(&self.houses, (slot * HOUSES * 16) as u64, bytemuck::cast_slice(&made.houses));
        self.kit.span.soft = soft;
        let tile = Tile {
            slot,
            vertices: buffer("town shells", bytemuck::cast_slice(&made.vertices), w::BufferUsages::VERTEX),
            indices: buffer("town shells", bytemuck::cast_slice(&made.indices), w::BufferUsages::INDEX),
            solid: 0..made.solid,
            cut: made.solid..made.indices.len() as u32,
            corner,
            lo: corner + lo,
            hi: corner + hi,
            pieces: if made.pieces.is_empty() { None } else { self.kit.add(&core.queue, corner, &made.pieces) },
            age: if soft { 0. } else { 9. },
            views: 0,
            mixed: false,
        };
        self.tiles[ring].insert(key, Some(tile));
    }

    fn forget(&mut self, eye: DVec3) {
        for ring in 0..2 {
            let size = SIZES[ring];
            let most = Self::reach(ring) + size;
            let (kit, free) = (&mut self.kit, &mut self.free);
            self.tiles[ring].retain(|k, tile| {
                let stays = ((f64::from(k.0) + 0.5) * size - eye.x).hypot((f64::from(k.1) + 0.5) * size - eye.z) < most;
                if let (false, Some(t)) = (stays, tile) {
                    free.push(t.slot);
                    t.pieces.into_iter().for_each(|p| kit.remove(p));
                }
                stays
            });
        }
    }

    /// Everything around a place at once, for the first frame and after a jump.
    pub fn settle(&mut self, core: &Core, eye: DVec3) {
        use rayon::prelude::*;
        self.forget(eye);
        let missing = self.missing(eye);
        let land = &self.land;
        let made: Vec<Made> = missing.par_iter().map(|&(ring, key)| make(land, ring, key)).collect();
        for ((ring, key), made) in missing.into_iter().zip(made) {
            self.store(core, ring, key, made, false);
        }
    }

    fn shells<'a>(&'a self, pass: &mut w::RenderPass, view: usize, which: impl Fn(&Tile) -> bool, range: impl Fn(&'a Tile) -> Range<u32>) {
        for t in self.tiles.iter().flat_map(|t| t.values().flatten()) {
            let range = range(t);
            if t.views >> view & 1 == 0 || range.is_empty() || !which(t) {
                continue;
            }
            pass.set_vertex_buffer(0, t.vertices.slice(..));
            pass.set_index_buffer(t.indices.slice(..), w::IndexFormat::Uint32);
            pass.draw_indexed(range, 0, t.slot as u32..t.slot as u32 + 1);
        }
    }
}

/// Opening hours in quarters of an hour, as one number for the shader.
fn hours(e: &world::Establishment) -> f32 {
    let h = e.kind.habits();
    ((h.opens * 4.).round() + (h.closes * 4.).round() * 128.) as f32
}

impl Layer for TownLayer {
    fn prepare(&mut self, core: &Core, view: &View, lamps: &mut Lamps) {
        self.lamps.iter().for_each(|l| lamps.push(*l));
        let mut load = 0;
        for _ in 0..ARRIVE {
            if load > LOAD {
                break;
            }
            let Ok((ring, key, made)) = self.inbox.try_recv() else { break };
            load += made.vertices.len() * size_of::<scenery::Vertex>() + made.indices.len() * 4 + made.pieces.len() * size_of::<Instance>();
            self.busy.retain(|b| *b != (ring, key));
            if !self.tiles[ring].contains_key(&key) {
                self.store(core, ring, key, made, true);
            }
        }
        let eye = view.camera.eye;
        let middle = self.anchor.unwrap_or(eye);
        self.forget(middle);
        if self.busy.len() < BUSY {
            for (ring, key) in self.missing(middle).into_iter().take(BUSY - self.busy.len()) {
                self.busy.push((ring, key));
                let (land, outbox) = (self.land.clone(), self.outbox.clone());
                self.threads.spawn(move || {
                    let _ = outbox.send((ring, key, make(&land, ring, key)));
                });
            }
        }
        for (ring, tiles) in self.tiles.iter_mut().enumerate() {
            let span = [[-2., -1., NEAR[0], NEAR[1]], [NEAR[0], NEAR[1], MIDDLE[0], MIDDLE[1]]][ring];
            for t in tiles.values_mut().flatten() {
                t.age += view.dt;
                // Distances to the middles of its buildings lie between these.
                let (lo, hi) = (view.rel(t.lo), view.rel(t.hi));
                let nearest = lo.max(-hi).max(glam::Vec3::ZERO).length();
                let farthest = lo.abs().max(hi.abs()).length();
                let come = (t.age / 0.7).min(1.);
                t.mixed = farthest > span[2] || nearest < span[1] || come < 1.;
                t.views = 0;
                if nearest < span[3] && farthest > span[0] {
                    t.views = u32::from(view.sees(t.lo, t.hi));
                    // Shadows of buildings farther off are those of their boxes.
                    if ring == 0 {
                        for c in 0..crate::core::CASCADES {
                            if view.fresh[c] && view.casts(c, t.lo, t.hi) {
                                t.views |= 2 << c;
                            }
                        }
                    }
                }
                self.now[t.slot] = Place { corner: view.rel(t.corner).extend(come).to_array(), span };
            }
        }
        core.queue.write_buffer(&self.places, 0, bytemuck::cast_slice(&self.now));
        self.kit.reach = core.settings.detail;
        self.kit.prepare(core, view);
    }

    fn compute(&self, pass: &mut w::ComputePass) {
        self.kit.compute(pass);
    }

    fn cast(&self, pass: &mut w::RenderPass, cascade: usize) {
        pass.set_bind_group(1, &self.skins, &[]);
        pass.set_bind_group(2, &self.tables, &[]);
        pass.set_pipeline(&self.shade);
        self.shells(pass, cascade + 1, |_| true, |t| t.solid.clone());
        self.kit.bind(pass);
        pass.set_pipeline(&self.shade_unit);
        self.kit.draw_all(pass, cascade + 1, |f, l| !is_cut(f, l));
    }

    fn draw(&self, pass: &mut w::RenderPass) {
        pass.set_bind_group(1, &self.skins, &[]);
        pass.set_bind_group(2, &self.tables, &[]);
        for mixed in [false, true] {
            pass.set_pipeline(&self.shell[usize::from(mixed)]);
            self.shells(pass, 0, |t| t.mixed == mixed, |t| t.solid.clone());
        }
        pass.set_pipeline(&self.fence);
        self.shells(pass, 0, |_| true, |t| t.cut.clone());
        self.kit.bind(pass);
        pass.set_pipeline(&self.unit);
        self.kit.draw_all(pass, 0, |f, l| !is_cut(f, l));
        pass.set_pipeline(&self.unit_cut);
        self.kit.draw_all(pass, 0, is_cut);
    }
}
