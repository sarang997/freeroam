//! Whatever stands on the ground: trees, boulders, houses, bridges, walls. It comes tile by tile from the same place as the
//! solids of physics, so that everything that is seen can be hit, and the other way round.
mod blocks;

use crate::core::{Core, Family, Instance, InstanceField, Kind, Lamps, Layer, Level, Paint, Span, View, VERTEX};
use bytemuck::{Pod, Zeroable};
use glam::{DVec2, DVec3};
use scenery::flora::{boulder_of, build_boulders, build_plants, form_of, model_of, shape_of, Blocks, FloraPictures, Format, Model, SHAPES};
use scenery::{Mesh, Vertex};
use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use wgpu as w;
use world::{dryness_at, homes_on, make_ground_tile, plants_on, Land, Plant, PLANT_STRIDE, TILE};

type Key = (i32, i32);

/// What stands on one square of land, ready for the card.
struct Batch {
    plants: Vec<Instance>,
    blocks: Vec<Instance>,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Card {
    page: f32,
    across: f32,
    radius: f32,
    low: f32,
    high: f32,
    aspect: f32,
    conifer: f32,
    pad: f32,
}

/// Metres to which boulders, bushes, near trees and roadworks are kept.
const REACH: f64 = 1150.;
/// Trees and homes are also kept in larger squares, surveyed more coarsely, which reach much farther. They are the same
/// trees in the same places. The colour of the ground stands in for the ones that are farther still.
const WOODS: f64 = 256.;
const WOODS_STEP: f64 = 4.;
/// Where one kind of square takes over the trees from the other.
const HANDOVER: [f32; 2] = [420., 540.];
/// Each tree has a distance of its own in this range at which it is gone.
const LAST: [f32; 2] = [1500., 4200.];
/// Squares that are being made at once, and that may arrive with one frame.
const BUSY: usize = 6;
const ARRIVE: usize = 6;

/// One size of squares around the eye.
struct Ring {
    size: f64,
    reach: f64,
    /// Steps from the eye's own square, nearest first.
    steps: Vec<Key>,
    /// Where each one's plants and blocks are kept.
    here: HashMap<Key, [Option<u32>; 2]>,
    busy: Vec<Key>,
    make: fn(&Land, Key) -> Batch,
}

impl Ring {
    fn new(size: f64, reach: f64, make: fn(&Land, Key) -> Batch) -> Self {
        let far = (reach / size).ceil() as i32;
        let mut steps: Vec<Key> = (-far..=far).flat_map(|z| (-far..=far).map(move |x| (x, z))).filter(|(x, z)| f64::from(x * x + z * z).sqrt() * size < reach + size * 0.7).collect();
        steps.sort_by_key(|(x, z)| x * x + z * z);
        Self { size, reach, steps, here: HashMap::new(), busy: vec![], make }
    }

    fn middle(&self, eye: DVec3) -> Key {
        ((eye.x / self.size).floor() as i32, (eye.z / self.size).floor() as i32)
    }

    fn missing(&self, eye: DVec3) -> impl Iterator<Item = Key> + '_ {
        let middle = self.middle(eye);
        self.steps.iter().map(move |k| (k.0 + middle.0, k.1 + middle.1)).filter(|k| !self.here.contains_key(k) && !self.busy.contains(k))
    }

    /// Takes out what is too far away now.
    fn passed(&mut self, eye: DVec3) -> Vec<[Option<u32>; 2]> {
        let (middle, most) = (self.middle(eye), self.reach + self.size * 2.);
        let gone: Vec<Key> = self.here.keys().filter(|k| f64::from((k.0 - middle.0).pow(2) + (k.1 - middle.1).pow(2)).sqrt() * self.size > most).copied().collect();
        gone.iter().filter_map(|k| self.here.remove(k)).collect()
    }
}

pub struct LandLayer {
    /// Around where things are kept, if that is not the eye.
    pub anchor: Option<DVec3>,
    land: Arc<Land>,
    plants: InstanceField,
    /// The same trees far away, as pictures.
    woods: InstanceField,
    blocks: InstanceField,
    skins: w::BindGroup,
    stone: w::BindGroup,
    leaf: w::RenderPipeline,
    card: w::RenderPipeline,
    woodland: w::RenderPipeline,
    rock: w::RenderPipeline,
    block: w::RenderPipeline,
    shade_leaf: w::RenderPipeline,
    shade_card: w::RenderPipeline,
    shade_solid: w::RenderPipeline,
    shade_block: w::RenderPipeline,
    threads: rayon::ThreadPool,
    /// Tiles with everything, and squares of woods.
    rings: [Ring; 2],
    outbox: Sender<(usize, Key, Batch)>,
    inbox: Receiver<(usize, Key, Batch)>,
}

/// Four Atlas silhouettes. The channels encode branch occlusion, relief
/// and snow-catching surfaces, premultiplied by coverage.
fn crowns(core: &Core) -> w::TextureView {
    use crate::core::{array_texture, Mips};
    let file = include_bytes!("../../../../assets/materials/conifers.png");
    let mut reader = png::Decoder::new(&file[..]).read_info().expect("Atlas conifers");
    let mut texels = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut texels).expect("packed branches");
    assert_eq!(info.color_type, png::ColorType::Rgba);
    let picture = scenery::Picture { width: info.width, height: info.height, layers: 1, srgb: false, texels };
    array_texture(&core.device, &core.queue, "Atlas conifers", &picture, Mips::Average)
}

pub(crate) fn block_texture(core: &Core, label: &str, blocks: &Blocks) -> w::TextureView {
    use w::util::{DeviceExt, TextureDataOrder};
    let texture = core.device.create_texture_with_data(
        &core.queue,
        &w::TextureDescriptor {
            label: Some(label),
            size: w::Extent3d { width: blocks.width, height: blocks.height, depth_or_array_layers: blocks.layers },
            mip_level_count: blocks.levels.len() as u32,
            sample_count: 1,
            dimension: w::TextureDimension::D2,
            format: match blocks.format {
                Format::Bc7Srgb => w::TextureFormat::Bc7RgbaUnormSrgb,
                Format::Bc5 => w::TextureFormat::Bc5RgUnorm,
            },
            usage: w::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        },
        TextureDataOrder::MipMajor,
        &blocks.levels.concat(),
    );
    texture.create_view(&w::TextureViewDescriptor { dimension: Some(w::TextureViewDimension::D2Array), ..Default::default() })
}

fn batch_of(land: &Land, key: Key) -> Batch {
    let tile = make_ground_tile(land, key.0, key.1, &[]);
    let corner = DVec2::new(key.0.into(), key.1.into()) * TILE;
    Batch { plants: plants_of(&tile.things.plants, corner, |_| true), blocks: blocks::items_of(&tile.things.items, corner) }
}

/// Trees and homes on a large square.
fn woods_of(land: &Land, key: Key) -> Batch {
    let corner = DVec2::new(key.0.into(), key.1.into()) * WOODS;
    let survey = land.survey(corner.x, corner.y, WOODS_STEP, (WOODS / WOODS_STEP) as usize + 1, WOODS_STEP, &[]);
    let (mut homes, mut grown) = (Vec::new(), Vec::new());
    // Trees keep clear of the houses next door too.
    homes_on(land, corner.x - 16., corner.y - 16., WOODS + 32., &mut homes);
    plants_on(land, &survey, corner.x, corner.y, WOODS, &homes, &mut grown);
    homes.retain(|h| h.x >= corner.x && h.x < corner.x + WOODS && h.z >= corner.y && h.z < corner.y + WOODS);
    Batch { plants: plants_of(&grown, corner, |k| !matches!(k, Plant::Boulder | Plant::Shrub)), blocks: blocks::homes_of(land, &homes, corner) }
}

fn plants_of(rows: &[f32], corner: DVec2, which: impl Fn(Plant) -> bool) -> Vec<Instance> {
    let mut plants = Vec::with_capacity(rows.len() / PLANT_STRIDE);
    for p in rows.chunks_exact(PLANT_STRIDE).filter(|p| which(Plant::from_f32(p[5]))) {
        let (height, half, luck) = (p[3], p[4], f64::from(p[7]));
        let kind = Plant::from_f32(p[5]);
        let family = if kind == Plant::Boulder {
            SHAPES + boulder_of(luck)
        } else {
            shape_of(model_of(kind as usize, luck), luck, dryness_at(p[0].into(), p[2].into()))
        };
        plants.push(Instance {
            at: [(f64::from(p[0]) - corner.x) as f32, p[1], (f64::from(p[2]) - corner.y) as f32],
            family: family as u32,
            scale: height,
            data: [half.to_bits(), p[6].to_bits(), p[7].to_bits()],
        });
    }
    plants
}

impl LandLayer {
    /// `cache` keeps the pictures of plants, which take a while to paint.
    pub fn new(core: &Core, land: Arc<Land>, scans: &w::TextureView, cache: &std::path::Path) -> Self {
        let plants = build_plants();
        let pictures = FloraPictures::load_or_make(cache, &plants);
        let cards: Vec<Card> = pictures
            .cards
            .iter()
            .enumerate()
            .map(|(s, c)| Card { page: c.page as f32, across: c.across as f32, radius: c.radius, low: c.low, high: c.high, aspect: form_of(s).0.aspect(), conifer: u8::from(matches!(form_of(s).0, Model::Pine | Model::Cedar | Model::Fir)) as f32, pad: 0. })
            .collect();
        let mut meshes: Vec<Mesh> = plants.iter().flat_map(|p| [p.near.clone(), p.middle.clone()]).collect();
        meshes.push(Mesh {
            vertices: [[-1., -1.], [1., -1.], [1., 1.], [-1., 1.]].map(|[x, y]| Vertex::new([x, y, 0.], [0., 0., 1.], [0.; 2], [255; 4], 0)).to_vec(),
            indices: vec![0, 1, 2, 0, 2, 3],
        });
        let boulders = build_boulders();
        meshes.extend(boulders.iter().flat_map(|b| [b.near.clone(), b.middle.clone()]));
        let mut field = InstanceField::new(core, "plants", 200_000, &meshes, |shapes| {
            let card = shapes[plants.len() * 2];
            let trees = (0..plants.len()).map(|s| Family {
                centre: 0.5,
                radius: 0.5f32.hypot(form_of(s).0.aspect()) * 1.1,
                levels: vec![Level { shape: shapes[s * 2], until: 3.25 }, Level { shape: shapes[s * 2 + 1], until: 9.0 }, // Trees go on until the woods take over.
                    Level { shape: card, until: if form_of(s).0 == Model::Shrub { 78. } else { 1e6 } }],
                casts: [Some(1), Some(1), Some(2)],
            });
            let stones = (0..boulders.len()).map(|b| Family {
                centre: 0.3,
                radius: 1.6,
                levels: vec![Level { shape: shapes[plants.len() * 2 + 1 + b * 2], until: 14. }, Level { shape: shapes[plants.len() * 2 + 2 + b * 2], until: 130. }],
                casts: [Some(1), Some(1), None],
            });
            trees.chain(stones).collect()
        });
        field.span = Span { far: HANDOVER, transition: [0.38, 0.08], ..Span::default() };
        let mut woods = InstanceField::new(core, "woods", 1_800_000, &meshes[plants.len() * 2..=plants.len() * 2], |shapes| {
            let of = |s: usize| Family { centre: 0.5, radius: 0.5f32.hypot(form_of(s).0.aspect()) * 1.1, levels: vec![Level { shape: shapes[0], until: 1e6 }], casts: [None; 3] };
            (0..plants.len()).map(of).collect()
        });
        woods.span = Span { near: HANDOVER, last: LAST, ..Span::default() };
        let mut blocks = InstanceField::new(core, "blocks", 140_000, &blocks::meshes(), blocks::families);
        // Closer by, buildings are those of the town layer.
        blocks.span = Span { near: crate::town::MIDDLE, spares: blocks::ITEMS, casts_from: (crate::town::NEAR[0] + crate::town::NEAR[1]) / 2., ..Span::default() };

        let d = &core.device;
        let texture = |binding| w::BindGroupLayoutEntry {
            binding,
            visibility: w::ShaderStages::FRAGMENT,
            ty: w::BindingType::Texture { sample_type: w::TextureSampleType::Float { filterable: true }, view_dimension: w::TextureViewDimension::D2Array, multisampled: false },
            count: None,
        };
        let mut entries: Vec<_> = (0..6).map(texture).collect();
        entries.push(w::BindGroupLayoutEntry {
            binding: 6,
            visibility: w::ShaderStages::VERTEX,
            ty: w::BindingType::Buffer { ty: w::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        });
        entries.push(texture(7));
        let layout = d.create_bind_group_layout(&w::BindGroupLayoutDescriptor { label: Some("plants"), entries: &entries });
        let table = d.create_buffer(&w::BufferDescriptor { label: Some("cards"), size: size_of_val(&cards[..]) as u64, usage: w::BufferUsages::STORAGE | w::BufferUsages::COPY_DST, mapped_at_creation: false });
        core.queue.write_buffer(&table, 0, bytemuck::cast_slice(&cards));
        let views: Vec<_> = [&pictures.leaves, &pictures.far].iter().flat_map(|s| [&s.colour, &s.lean, &s.light]).map(|b| block_texture(core, "plants", b)).collect();
        let mut bound: Vec<_> = views.iter().enumerate().map(|(i, v)| w::BindGroupEntry { binding: i as u32, resource: w::BindingResource::TextureView(v) }).collect();
        bound.push(w::BindGroupEntry { binding: 6, resource: table.as_entire_binding() });
        let atlas = crowns(core);
        bound.push(w::BindGroupEntry { binding: 7, resource: w::BindingResource::TextureView(&atlas) });
        let skins = d.create_bind_group(&w::BindGroupDescriptor { label: Some("plants"), layout: &layout, entries: &bound });
        let stone_layout = d.create_bind_group_layout(&w::BindGroupLayoutDescriptor { label: Some("stone"), entries: &[texture(0)] });
        let stone = d.create_bind_group(&w::BindGroupDescriptor { label: Some("stone"), layout: &stone_layout, entries: &[w::BindGroupEntry { binding: 0, resource: w::BindingResource::TextureView(scans) }] });

        let shared = include_str!("../core/instances.wgsl");
        let green = core.shader("plants", &[shared, include_str!("plants.wgsl")]);
        let solid = core.shader("solids", &[shared, &blocks::palette(), include_str!("../ground/road.wgsl"), include_str!("solids.wgsl")]);
        let make = |shader, layout, field: &InstanceField, kind, vertex, fragment, cull| core.pipeline(&Paint { groups: &[layout, &field.layout], buffers: &[VERTEX], vertex, fragment, cull, ..Paint::new(vertex, shader, kind) });
        let back = Some(w::Face::Back);
        let (outbox, inbox) = channel();
        Self {
            leaf: make(&green, &layout, &field, Kind::Cutout, "leaf_vertex", Some("leaf_fragment"), None),
            card: make(&green, &layout, &field, Kind::Cutout, "card_vertex", Some("card_fragment"), None),
            woodland: make(&green, &layout, &woods, Kind::Cutout, "woodland_vertex", Some("woodland_fragment"), None),
            shade_leaf: make(&green, &layout, &field, Kind::Shadow, "leaf_vertex", Some("leaf_shadow"), None),
            shade_card: make(&green, &layout, &field, Kind::Shadow, "card_shadow_vertex", Some("card_shadow"), None),
            rock: make(&solid, &stone_layout, &field, Kind::Opaque, "rock_vertex", Some("rock_fragment"), back),
            shade_solid: make(&solid, &stone_layout, &field, Kind::Shadow, "rock_vertex", None, back),
            block: make(&solid, &stone_layout, &blocks, Kind::Opaque, "block_vertex", Some("block_fragment"), back),
            shade_block: make(&solid, &stone_layout, &blocks, Kind::Shadow, "block_vertex", None, back),
            land,
            anchor: None,
            plants: field,
            woods,
            blocks,
            skins,
            stone,
            threads: rayon::ThreadPoolBuilder::new().num_threads(2).thread_name(|i| format!("things {i}")).build().expect("threads for things"),
            rings: [Ring::new(TILE, REACH, batch_of), Ring::new(WOODS, LAST[1].into(), woods_of)],
            outbox,
            inbox,
        }
    }

    /// Near plants, blocks and far trees.
    pub fn resident(&self) -> (u32, u32, u32) {
        (self.plants.resident, self.blocks.resident, self.woods.resident)
    }

    fn store(&mut self, core: &Core, ring: usize, key: Key, batch: &Batch) {
        let size = self.rings[ring].size;
        let corner = DVec3::new(f64::from(key.0) * size, 0., f64::from(key.1) * size);
        let trees = if ring == 0 { &mut self.plants } else { &mut self.woods };
        let kept = [trees.add(&core.queue, corner, &batch.plants), self.blocks.add(&core.queue, corner, &batch.blocks)];
        self.rings[ring].here.insert(key, kept);
    }

    fn forget(&mut self, eye: DVec3) {
        for (ring, trees) in self.rings.iter_mut().zip([&mut self.plants, &mut self.woods]) {
            for [plants, blocks] in ring.passed(eye) {
                plants.into_iter().for_each(|slot| trees.remove(slot));
                blocks.into_iter().for_each(|slot| self.blocks.remove(slot));
            }
        }
    }

    /// Whether what arrives from now on fades in.
    fn soften(&mut self, soft: bool) {
        for field in [&mut self.plants, &mut self.woods, &mut self.blocks] {
            field.span.soft = soft;
        }
    }

    /// Everything around a place at once, for the first frame and after a jump.
    pub fn settle(&mut self, core: &Core, eye: DVec3) {
        use rayon::prelude::*;
        self.forget(eye);
        self.soften(false);
        for ring in 0..self.rings.len() {
            let missing: Vec<Key> = self.rings[ring].missing(eye).collect();
            let (land, make) = (&self.land, self.rings[ring].make);
            let made: Vec<Batch> = missing.par_iter().map(|k| make(land, *k)).collect();
            for (key, batch) in missing.into_iter().zip(&made) {
                self.store(core, ring, key, batch);
            }
        }
        self.soften(true);
    }
}

impl Layer for LandLayer {
    fn prepare(&mut self, core: &Core, view: &View, _: &mut Lamps) {
        for _ in 0..ARRIVE {
            let Ok((ring, key, batch)) = self.inbox.try_recv() else { break };
            self.rings[ring].busy.retain(|k| *k != key);
            if !self.rings[ring].here.contains_key(&key) {
                self.store(core, ring, key, &batch);
            }
        }
        let eye = self.anchor.unwrap_or(view.camera.eye);
        self.forget(eye);
        for (n, ring) in self.rings.iter_mut().enumerate() {
            let missing: Vec<Key> = ring.missing(eye).take(BUSY.saturating_sub(ring.busy.len())).collect();
            for key in missing {
                ring.busy.push(key);
                let (land, outbox, make) = (self.land.clone(), self.outbox.clone(), ring.make);
                self.threads.spawn(move || {
                    let _ = outbox.send((n, key, make(&land, key)));
                });
            }
        }
        self.plants.reach = core.settings.detail;
        self.plants.prepare(core, view);
        self.woods.reach = core.settings.detail;
        self.woods.prepare(core, view);
        self.blocks.prepare(core, view);
    }

    fn compute(&self, pass: &mut w::ComputePass) {
        self.plants.compute(pass);
        self.woods.compute(pass);
        self.blocks.compute(pass);
    }

    fn cast(&self, pass: &mut w::RenderPass, cascade: usize) {
        let view = cascade + 1;
        self.plants.bind(pass);
        pass.set_bind_group(1, &self.skins, &[]);
        pass.set_pipeline(&self.shade_leaf);
        self.plants.draw_all(pass, view, |f, l| f < SHAPES && l < 2);
        pass.set_pipeline(&self.shade_card);
        self.plants.draw_all(pass, view, |f, l| f < SHAPES && l == 2);
        pass.set_bind_group(1, &self.stone, &[]);
        pass.set_pipeline(&self.shade_solid);
        self.plants.draw_all(pass, view, |f, _| f >= SHAPES);
        self.blocks.bind(pass);
        pass.set_pipeline(&self.shade_block);
        self.blocks.draw_all(pass, view, |_, _| true);
    }

    fn draw(&self, pass: &mut w::RenderPass) {
        self.blocks.bind(pass);
        pass.set_bind_group(1, &self.stone, &[]);
        pass.set_pipeline(&self.block);
        self.blocks.draw_all(pass, 0, |_, _| true);
        self.plants.bind(pass);
        pass.set_pipeline(&self.rock);
        self.plants.draw_all(pass, 0, |f, _| f >= SHAPES);
        pass.set_bind_group(1, &self.skins, &[]);
        pass.set_pipeline(&self.leaf);
        self.plants.draw_all(pass, 0, |f, l| f < SHAPES && l < 2);
        pass.set_pipeline(&self.card);
        self.plants.draw_all(pass, 0, |f, l| f < SHAPES && l == 2);
        pass.set_pipeline(&self.woodland);
        self.woods.bind(pass);
        self.woods.draw_all(pass, 0, |_, _| true);
    }
}
