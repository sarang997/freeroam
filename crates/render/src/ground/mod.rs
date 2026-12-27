//! The land. Atlas's levels of detail over one source of heights: sheets made near the player from the same survey that
//! physics uses, and a map of the whole world beyond them.
mod far;
mod lod;
mod sheets;
mod tracks;

use crate::core::{array_texture, Core, Kind, Lamps, Layer, Mips, Paint, View};
use bytemuck::{Pod, Zeroable};
use glam::{DVec2, DVec3};
use rayon::prelude::*;
use scenery::Picture;
use sheets::SheetStore;
use std::collections::HashMap;
use std::sync::Arc;
use wgpu as w;
use world::Land;

pub use far::FarMap;
use lod::{Key, SHEET_LEVELS};

/// Patches that all pictures of one frame may draw together.
const PATCHES: usize = 4096;
const VIEWS: usize = 1 + crate::core::CASCADES;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Patch {
    /// Corner measured from the eye, metres across, level.
    corner: [f32; 2],
    width: f32,
    level: u32,
    /// Sheet and road sheet or −1, and the first cell of the patch in its sheet or in the far map.
    sheet: i32,
    road: i32,
    first: [i32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Setup {
    /// Corner of the far map from the eye, texels to a metre.
    far: [f32; 4],
    /// Start and end of the morph, metres above the highest ground, detail.
    morph: [f32; 4],
    /// Size of the far map. Real metres above which snow lies. Which study is shown.
    size: [f32; 4],
    tracks: [f32; 4],
}

/// Writes one layer of one size of a picture.
fn upload(queue: &w::Queue, texture: &w::Texture, layer: u32, mip: u32, size: [u32; 2], texel: u32, bytes: &[u8]) {
    queue.write_texture(
        w::TexelCopyTextureInfo { texture, mip_level: mip, origin: w::Origin3d { x: 0, y: 0, z: layer }, aspect: w::TextureAspect::All },
        bytes,
        w::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(size[0] * texel), rows_per_image: None },
        w::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
    );
}

/// Atlas's scans: slopes in red and green, height in blue, hollows in alpha.
fn scans(core: &Core) -> w::TextureView {
    let files: [&[u8]; 4] = [
        include_bytes!("../../../../assets/materials/aerial_grass_rock.png"),
        include_bytes!("../../../../assets/materials/aerial_rocks_02.png"),
        include_bytes!("../../../../assets/materials/cliff_side.png"),
        include_bytes!("../../../../assets/materials/river_small_rocks.png"),
    ];
    let texels: Vec<Vec<u8>> = files
        .into_par_iter()
        .map(|file| {
            let mut reader = png::Decoder::new(file).read_info().expect("a material of this program");
            let mut out = vec![0; reader.output_buffer_size()];
            reader.next_frame(&mut out).expect("a material of this program");
            out
        })
        .collect();
    let picture = Picture { width: 1024, height: 1024, layers: 4, srgb: false, texels: texels.concat() };
    array_texture(&core.device, &core.queue, "scans", &picture, Mips::Average)
}

pub struct GroundLayer {
    pub map: Arc<FarMap>,
    pub tracks: tracks::Tracks,
    /// Atlas's scanned materials, for whatever else is made of stone.
    pub scans: w::TextureView,
    sheets: SheetStore,
    setup: w::Buffer,
    patches: w::Buffer,
    corners: w::Buffer,
    group: w::BindGroup,
    near: w::RenderPipeline,
    /// For patches that a tunnel is cut into.
    open: w::RenderPipeline,
    far: w::RenderPipeline,
    shadow: w::RenderPipeline,
    /// Lowest and highest point of every patch that reads the far map.
    spans: HashMap<Key, (f32, f32)>,
    chosen: Vec<Key>,
    packed: Vec<Patch>,
    /// For each picture: first patch, first one with a tunnel in it, first one of the far map, and the end.
    ranges: [[u32; 4]; VIEWS],
    /// Boxes around the ground that has to go for tunnels to be open.
    pub gaps: Vec<[DVec3; 2]>,
    /// Real metres above the sea from which snow lies.
    pub snow_line: f32,
    pub study: Study,
}

/// Ways to look at the ground itself instead of the landscape.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Study {
    #[default]
    Land,
    /// Bare shape, coloured by height.
    Relief,
    /// A colour for each level of detail.
    Levels,
    Wire,
}

impl GroundLayer {
    pub fn new(core: &Core, land: Arc<Land>) -> Self {
        let (map, views) = FarMap::new(core, &land);
        let sheets = SheetStore::new(core, land);
        let d = &core.device;
        let buffer = |label, size, usage| d.create_buffer(&w::BufferDescriptor { label: Some(label), size, usage: usage | w::BufferUsages::COPY_DST, mapped_at_creation: false });
        let setup = buffer("ground setup", size_of::<Setup>() as u64, w::BufferUsages::UNIFORM);
        let patches = buffer("ground patches", (PATCHES * size_of::<Patch>()) as u64, w::BufferUsages::VERTEX);
        let list = lod::indices();
        let corners = buffer("ground corners", list.len() as u64 * 2, w::BufferUsages::INDEX);
        core.queue.write_buffer(&corners, 0, bytemuck::cast_slice(&list));

        let scans = scans(core);
        let (tracks, mask) = tracks::Tracks::new(core);
        let s = &sheets.views;
        // Heights and roads hold numbers that must not be blended by the card.
        let textures = [&s.heights, &s.roads, &views.height, &s.colour, &s.slope, &s.water, &s.ground, &s.kinds, &views.shape, &views.colour, &views.ground, &scans, &mask];
        let mut entries = vec![w::BindGroupLayoutEntry {
            binding: 0,
            visibility: w::ShaderStages::VERTEX_FRAGMENT,
            ty: w::BindingType::Buffer { ty: w::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        }];
        let mut bound = vec![w::BindGroupEntry { binding: 0, resource: setup.as_entire_binding() }];
        for (i, view) in textures.into_iter().enumerate() {
            let binding = i as u32 + 1;
            entries.push(w::BindGroupLayoutEntry {
                binding,
                visibility: if i == 0 || i == 2 { w::ShaderStages::VERTEX } else { w::ShaderStages::FRAGMENT },
                ty: w::BindingType::Texture { sample_type: w::TextureSampleType::Float { filterable: i > 2 }, view_dimension: w::TextureViewDimension::D2Array, multisampled: false },
                count: None,
            });
            bound.push(w::BindGroupEntry { binding, resource: w::BindingResource::TextureView(view) });
        }
        let layout = d.create_bind_group_layout(&w::BindGroupLayoutDescriptor { label: Some("ground"), entries: &entries });
        let group = d.create_bind_group(&w::BindGroupDescriptor { label: Some("ground"), layout: &layout, entries: &bound });

        let shader = core.shader("ground", &[include_str!("road.wgsl"), include_str!("ground.wgsl")]);
        let attributes = w::vertex_attr_array![0 => Float32x3, 1 => Uint32, 2 => Sint32x4];
        let buffers = [w::VertexBufferLayout { array_stride: size_of::<Patch>() as u64, step_mode: w::VertexStepMode::Instance, attributes: &attributes }];
        let make = |kind, fragment| core.pipeline(&Paint { groups: &[&layout], buffers: &buffers, fragment, ..Paint::new("ground", &shader, kind) });
        let end = map.corner + DVec2::new((map.across - 1) as f64, (map.down - 1) as f64) * far::STEP;
        let spans = (SHEET_LEVELS..lod::LEVELS)
            .flat_map(|level| {
                let width = lod::width_of(level);
                let (a, b) = ((map.corner / width).floor().as_ivec2(), (end / width).ceil().as_ivec2());
                (a.y..b.y).flat_map(move |z| (a.x..b.x).map(move |x| (level as u8, x, z)))
            })
            .collect::<Vec<Key>>()
            .into_par_iter()
            .map(|k| (k, map.range(DVec2::new(k.1.into(), k.2.into()) * lod::width_of(k.0.into()), lod::width_of(k.0.into()))))
            .collect();
        Self {
            spans,
            tracks,
            map: Arc::new(map),
            near: make(Kind::Opaque, Some("near_fragment")),
            open: make(Kind::Opaque, Some("open_fragment")),
            far: make(Kind::Opaque, Some("far_fragment")),
            shadow: make(Kind::Shadow, None),
            scans,
            sheets,
            setup,
            patches,
            corners,
            group,
            chosen: Vec::with_capacity(1024),
            packed: Vec::with_capacity(PATCHES),
            ranges: [[0; 4]; VIEWS],
            gaps: vec![],
            snow_line: 3900.,
            study: Study::Land,
        }
    }

    fn choose(&mut self, eye: DVec3, detail: f32) {
        let hi = self.map.corner + DVec2::new((self.map.across - 1) as f64, (self.map.down - 1) as f64) * far::STEP;
        let eye = lod::Eye { at: DVec2::new(eye.x, eye.z), above: (eye.y - f64::from(self.map.highest)).max(0.), detail: detail.into() };
        lod::select(&eye, self.map.corner, hi, &mut self.sheets, &mut self.chosen);
    }

    /// Makes all the ground around a place before returning, for the first frame and after a jump.
    pub fn settle(&mut self, core: &Core, eye: DVec3) {
        // Each round can only ask for the next finer level.
        for _ in 0..SHEET_LEVELS + 1 {
            self.sheets.begin();
            self.choose(eye, core.settings.detail);
            self.sheets.make_all(core);
        }
    }

    /// Patches in the picture, and patches that were left out because nobody looks at them.
    pub fn drawn(&self) -> (usize, usize) {
        let n = (self.ranges[0][3] - self.ranges[0][0]) as usize;
        (n, self.chosen.len().saturating_sub(n))
    }

    /// Sheets on the card, and those still being made.
    pub fn resident(&self) -> (usize, usize) {
        self.sheets.count()
    }

    fn box_of(&self, (level, x, z): Key) -> (DVec3, DVec3) {
        let width = lod::width_of(level.into());
        let corner = DVec2::new(x.into(), z.into()) * width;
        let (low, high) = self.sheets.range((level, x, z)).or_else(|| self.spans.get(&(level, x, z)).copied()).unwrap_or((0., self.map.highest));
        (DVec3::new(corner.x, f64::from(low) - 1., corner.y), DVec3::new(corner.x + width, f64::from(high) + 1., corner.y + width))
    }
}

impl Layer for GroundLayer {
    fn prepare(&mut self, core: &Core, view: &View, _: &mut Lamps) {
        self.sheets.begin();
        self.sheets.receive(core);
        self.choose(view.camera.eye, core.settings.detail);
        self.sheets.ask();

        let eye = DVec2::new(view.camera.eye.x, view.camera.eye.z);
        // Whole patches first, then those with a tunnel in them, then those of the far map.
        let turn = |k: &Key, lo: &DVec3, hi: &DVec3| match usize::from(k.0) < SHEET_LEVELS {
            true => usize::from(self.gaps.iter().any(|g| g[0].cmple(*hi).all() && g[1].cmpge(*lo).all())),
            false => 2,
        };
        let boxes: Vec<(Key, DVec3, DVec3, usize)> = self.chosen.iter().map(|k| (*k, self.box_of(*k))).map(|(k, (lo, hi))| (k, lo, hi, turn(&k, &lo, &hi))).collect();
        self.packed.clear();
        for v in 0..VIEWS {
            let first = self.packed.len() as u32;
            let mut ends = [first; 3];
            for (now, end) in ends.iter_mut().enumerate() {
                let sheeted = now < 2;
                for (key, lo, hi, turn) in &boxes {
                    let (level, x, z) = *key;
                    if *turn != now || self.packed.len() == PATCHES {
                        continue;
                    }
                    // Shadow maps reach 260 m, where only fine sheets lie.
                    if !(if v == 0 { view.sees(*lo, *hi) } else { sheeted && view.fresh[v - 1] && view.casts(v - 1, *lo, *hi) }) {
                        continue;
                    }
                    let width = lod::width_of(level.into());
                    let corner = DVec2::new(x.into(), z.into()) * width;
                    let grid = lod::GRID as i32;
                    let (sheet, road, first) = if sheeted {
                        let (sheet, road) = self.sheets.slots(*key);
                        (sheet, road, [(x & 1) * grid, (z & 1) * grid])
                    } else {
                        let at = (corner - self.map.corner) / far::STEP;
                        (-1, -1, [at.x as i32, at.y as i32])
                    };
                    self.packed.push(Patch { corner: (corner - eye).as_vec2().to_array(), width: width as f32, level: level.into(), sheet, road, first });
                }
                *end = self.packed.len() as u32;
            }
            self.ranges[v] = [first, ends[0], ends[1], ends[2]];
        }
        core.queue.write_buffer(&self.patches, 0, bytemuck::cast_slice(&self.packed));
        let corner = (self.map.corner - eye).as_vec2();
        let setup = Setup {
            tracks: self.tracks.upload(core, eye),
            far: [corner.x, corner.y, 1. / far::STEP as f32, 0.],
            morph: [lod::MORPH_START, lod::MORPH_END, (view.camera.eye.y as f32 - self.map.highest).max(0.), core.settings.detail],
            size: [self.map.across as f32, self.map.down as f32, self.snow_line, self.study as u8 as f32],
        };
        core.queue.write_buffer(&self.setup, 0, bytemuck::bytes_of(&setup));
    }

    fn cast(&self, pass: &mut w::RenderPass, cascade: usize) {
        let [first, _, _, end] = self.ranges[cascade + 1];
        self.paint(pass, &self.shadow, first..end);
    }

    fn draw(&self, pass: &mut w::RenderPass) {
        let [first, open, middle, end] = self.ranges[0];
        self.paint(pass, &self.near, first..open);
        self.paint(pass, &self.open, open..middle);
        self.paint(pass, &self.far, middle..end);
    }
}

impl GroundLayer {
    fn paint(&self, pass: &mut w::RenderPass, pipeline: &w::RenderPipeline, patches: std::ops::Range<u32>) {
        if patches.is_empty() {
            return;
        }
        pass.set_pipeline(pipeline);
        pass.set_bind_group(1, &self.group, &[]);
        pass.set_vertex_buffer(0, self.patches.slice(..));
        pass.set_index_buffer(self.corners.slice(..), w::IndexFormat::Uint16);
        pass.draw_indexed(0..(lod::GRID + 2).pow(2) * 6, 0, patches);
    }
}
