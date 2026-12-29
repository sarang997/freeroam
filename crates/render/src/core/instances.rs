//! Thousands of things that share a few shapes: trees, stones, posts, cows. The processor only says which patches of land
//! are near. The graphics card chooses each thing and its level of detail, and draws without being told how many.
use super::{Core, View, CASCADES};
use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Vec4};
use scenery::{Mesh, Vertex};
use wgpu::{self as w, util::DeviceExt};

/// Pictures that things are chosen for: the frame, and every shadow map.
const VIEWS: usize = 1 + CASCADES;
/// Patches that can be resident at once. Twelve bits of an instance name its family and twenty its patch.
const PATCHES: usize = 4096;
const GROUP: u32 = 64;

/// One thing. `at` is measured from the corner of its patch.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct Instance {
    pub at: [f32; 3],
    /// Its family. The field adds the patch.
    pub family: u32,
    pub scale: f32,
    /// Free for the layer: turn, tint, sway.
    pub data: [u32; 3],
}

/// Part of a buffer that holds many meshes.
#[derive(Clone, Copy, Debug, Default)]
pub struct Shape {
    pub first: u32,
    pub count: u32,
    pub base: i32,
}

#[derive(Clone, Copy, Debug)]
pub struct Level {
    pub shape: Shape,
    /// Metres at which a thing of scale 1 changes to the next level.
    pub until: f32,
}

#[derive(Clone, Debug)]
pub struct Family {
    /// Height of its middle above its foot, and the ball around it, at scale 1.
    pub centre: f32,
    pub radius: f32,
    /// One to four, finest first. Past the last one nothing is drawn.
    pub levels: Vec<Level>,
    /// Which level casts into each shadow map.
    pub casts: [Option<u8>; CASCADES],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct PackedFamily {
    centre: f32,
    radius: f32,
    first: u32,
    levels: u32,
    until: [f32; 4],
    shadow: [f32; 4],
}
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Group {
    first: u32,
    count: u32,
    views: u32,
    pad: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Args {
    indices: u32,
    count: u32,
    first_index: u32,
    base: i32,
    first: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Setup {
    planes: [[[f32; 4]; 5]; VIEWS],
    reach: f32,
    levels: u32,
    transition: [f32; 2],
    near: [f32; 2],
    far: [f32; 2],
    last: [f32; 2],
    /// Number of the first family that `near` leaves alone, and metres from which shadows are cast.
    odd: [f32; 2],
}

struct Patch {
    /// Seconds since it came.
    age: f32,
    corner: DVec3,
    lo: DVec3,
    hi: DVec3,
    first: u32,
    count: u32,
    /// How many of each family it holds.
    kinds: Vec<(u32, u32)>,
}

pub struct InstanceField {
    pub vertices: w::Buffer,
    pub indices: w::Buffer,
    families: Vec<Family>,
    /// Number of the first level of each family.
    starts: Vec<u32>,
    levels: usize,
    patches: Vec<Option<Patch>>,
    /// Gaps in the instance buffer, by where they start.
    gaps: Vec<(u32, u32)>,
    capacity: u32,
    field: w::Buffer,
    corners: w::Buffer,
    family_table: w::Buffer,
    setup: w::Buffer,
    groups: w::Buffer,
    args: w::Buffer,
    chosen: w::Buffer,
    chosen_room: u32,
    pipeline: w::ComputePipeline,
    cull_layout: w::BindGroupLayout,
    cull_group: w::BindGroup,
    pub layout: w::BindGroupLayout,
    pub group: w::BindGroup,
    // Kept from frame to frame, to be filled again.
    list: Vec<Group>,
    offsets: Vec<[f32; 4]>,
    draws: Vec<Args>,
    /// Most of each family that each view may see.
    bounds: Vec<[u32; VIEWS]>,
    /// Multiplies every distance at which detail changes.
    pub reach: f32,
    pub resident: u32,
    pub span: Span,
}

/// Seconds in which a new patch appears.
const APPEAR: f32 = 0.7;

/// Metres from the eye at which things come and go, whatever their size.
#[derive(Clone, Copy, Debug)]
pub struct Span {
    /// Where they come in, from nothing to all of them.
    pub near: [f32; 2],
    /// Where they go.
    pub far: [f32; 2],
    /// Range in which each thing has a distance of its own at which it is gone, or 0. It is drawn from the third number of its data.
    pub last: [f32; 2],
    /// Families from this number on are there from the start, whatever `near` says.
    pub spares: u32,
    /// Metres nearer than which the others cast no shadows, because something finer does.
    pub casts_from: f32,
    /// Whether new patches fade in instead of being there at once.
    pub soft: bool,
    /// Fraction of each level over which two meshes share coverage,
    /// and stable per-instance variation (requires a seed in data[2]).
    pub transition: [f32; 2],
}

impl Default for Span {
    fn default() -> Self {
        Self { near: [-2., -1.], far: [1e8, 2e8], last: [0.; 2], spares: 4096, casts_from: 0., soft: false, transition: [0.12, 0.] }
    }
}

/// Puts meshes into one pair of buffers.
pub fn pool(device: &w::Device, label: &str, meshes: &[Mesh]) -> (w::Buffer, w::Buffer, Vec<Shape>) {
    let mut vertices: Vec<Vertex> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    let shapes = meshes
        .iter()
        .map(|m| {
            let s = Shape {
                first: indices.len() as u32,
                count: m.indices.len() as u32,
                base: vertices.len() as i32,
            };
            vertices.extend_from_slice(&m.vertices);
            indices.extend_from_slice(&m.indices);
            s
        })
        .collect();
    let make = |contents: &[u8], usage| {
        device.create_buffer_init(&w::util::BufferInitDescriptor {
            label: Some(label),
            contents,
            usage,
        })
    };
    (
        make(bytemuck::cast_slice(&vertices), w::BufferUsages::VERTEX),
        make(bytemuck::cast_slice(&indices), w::BufferUsages::INDEX),
        shapes,
    )
}

impl InstanceField {
    /// `families` is called with the place of each mesh in the shared buffers.
    pub fn new(
        core: &Core,
        label: &str,
        capacity: u32,
        meshes: &[Mesh],
        families: impl FnOnce(&[Shape]) -> Vec<Family>,
    ) -> Self {
        let d = &core.device;
        let (vertices, indices, shapes) = pool(d, label, meshes);
        let families = families(&shapes);
        assert!(!families.is_empty() && families.len() < 4096);
        let mut starts = Vec::with_capacity(families.len());
        let mut levels = 0u32;
        let table: Vec<PackedFamily> = families
            .iter()
            .map(|f| {
                assert!((1..=4).contains(&f.levels.len()), "{label}: levels");
                starts.push(levels);
                let first = levels;
                levels += f.levels.len() as u32;
                PackedFamily {
                    centre: f.centre,
                    radius: f.radius,
                    first,
                    levels: f.levels.len() as u32,
                    until: std::array::from_fn(|i| f.levels.get(i).map_or(0., |l| l.until)),
                    shadow: std::array::from_fn(|i| {
                        f.casts.get(i).copied().flatten().map_or(-1., |l| l as f32)
                    }),
                }
            })
            .collect();
        let buffer = |label: &str, size: u64, usage| {
            d.create_buffer(&w::BufferDescriptor {
                label: Some(label),
                size,
                usage: usage | w::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let storage = w::BufferUsages::STORAGE;
        let family_table = d.create_buffer_init(&w::util::BufferInitDescriptor {
            label: Some("families"),
            contents: bytemuck::cast_slice(&table),
            usage: storage,
        });
        let entry = |binding, read_only: Option<bool>, visibility| w::BindGroupLayoutEntry {
            binding,
            visibility,
            count: None,
            ty: w::BindingType::Buffer {
                ty: match read_only {
                    Some(read_only) => w::BufferBindingType::Storage { read_only },
                    None => w::BufferBindingType::Uniform,
                },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
        };
        let c = w::ShaderStages::COMPUTE;
        let cull_layout = d.create_bind_group_layout(&w::BindGroupLayoutDescriptor {
            label: Some("cull"),
            entries: &[
                entry(0, None, c),
                entry(1, Some(true), c),
                entry(2, Some(true), c),
                entry(3, Some(true), c),
                entry(4, Some(true), c),
                entry(5, Some(false), c),
                entry(6, Some(false), c),
            ],
        });
        let module = d.create_shader_module(w::include_wgsl!("cull.wgsl"));
        let pipeline = d.create_compute_pipeline(&w::ComputePipelineDescriptor {
            label: Some("cull"),
            layout: Some(&d.create_pipeline_layout(&w::PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: &[&cull_layout],
                push_constant_ranges: &[],
            })),
            module: &module,
            entry_point: Some("choose"),
            compilation_options: Default::default(),
            cache: None,
        });
        let v = w::ShaderStages::VERTEX_FRAGMENT;
        let layout = Self::layout(d, v);
        let field = buffer(label, capacity as u64 * 32, storage);
        let corners = buffer("patch corners", PATCHES as u64 * 16, storage);
        let setup = buffer(
            "cull setup",
            std::mem::size_of::<Setup>() as u64,
            w::BufferUsages::UNIFORM,
        );
        let args = buffer(
            "draws",
            (levels as usize * VIEWS * std::mem::size_of::<Args>()) as u64,
            storage | w::BufferUsages::INDIRECT,
        );
        let groups = buffer("cull groups", 16 * 1024, storage);
        // Enough for most of them, because making it larger later costs a frame.
        let chosen_room = capacity.next_power_of_two().max(1 << 16);
        let chosen = buffer("chosen", chosen_room as u64 * 8, storage);
        let (cull_group, group) = Self::groups(
            d,
            [&cull_layout, &layout],
            [&setup, &groups, &field, &corners, &family_table, &args, &chosen],
        );
        Self {
            vertices,
            indices,
            bounds: vec![[0; VIEWS]; families.len()],
            draws: vec![Args::zeroed(); levels as usize * VIEWS],
            families,
            starts,
            levels: levels as usize,
            patches: (0..PATCHES).map(|_| None).collect(),
            gaps: vec![(0, capacity)],
            capacity,
            field,
            corners,
            family_table,
            setup,
            groups,
            args,
            chosen,
            chosen_room,
            pipeline,
            cull_layout,
            cull_group,
            layout,
            group,
            list: Vec::with_capacity(4096),
            offsets: vec![[0.; 4]; PATCHES],
            reach: 1.,
            resident: 0,
            span: Span::default(),
        }
    }

    fn layout(d: &w::Device, visibility: w::ShaderStages) -> w::BindGroupLayout {
        let entries: [_; 3] = std::array::from_fn(|i| w::BindGroupLayoutEntry {
            binding: i as u32,
            visibility,
            count: None,
            ty: w::BindingType::Buffer {
                ty: w::BufferBindingType::Storage { read_only: true },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
        });
        d.create_bind_group_layout(&w::BindGroupLayoutDescriptor {
            label: Some("instances"),
            entries: &entries,
        })
    }

    fn groups(
        d: &w::Device,
        [cull, draw]: [&w::BindGroupLayout; 2],
        [setup, groups, field, corners, table, args, chosen]: [&w::Buffer; 7],
    ) -> (w::BindGroup, w::BindGroup) {
        let bind = |layout, buffers: &[&w::Buffer]| {
            let entries: Vec<_> = buffers
                .iter()
                .enumerate()
                .map(|(i, b)| w::BindGroupEntry {
                    binding: i as u32,
                    resource: b.as_entire_binding(),
                })
                .collect();
            d.create_bind_group(&w::BindGroupDescriptor {
                label: Some("instances"),
                layout,
                entries: &entries,
            })
        };
        (
            bind(cull, &[setup, groups, field, corners, table, args, chosen]),
            bind(draw, &[field, chosen, corners]),
        )
    }

    /// Makes a patch resident. Returns its number, or nothing when there is no room.
    pub fn add(&mut self, queue: &w::Queue, corner: DVec3, things: &[Instance]) -> Option<u32> {
        let slot = self.patches.iter().position(Option::is_none)?;
        let need = things.len() as u32;
        let mut first = 0;
        if need > 0 {
            let gap = self.gaps.iter().position(|g| g.1 >= need)?;
            first = self.gaps[gap].0;
            self.gaps[gap].0 += need;
            self.gaps[gap].1 -= need;
            if self.gaps[gap].1 == 0 {
                self.gaps.remove(gap);
            }
        }
        let mut kinds: Vec<(u32, u32)> = Vec::new();
        let (mut lo, mut hi) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
        let packed: Vec<Instance> = things
            .iter()
            .map(|t| {
                debug_assert!((t.family as usize) < self.families.len());
                match kinds.iter_mut().find(|k| k.0 == t.family) {
                    Some(k) => k.1 += 1,
                    None => kinds.push((t.family, 1)),
                }
                let f = &self.families[t.family as usize];
                let at = corner + DVec3::from(t.at.map(f64::from));
                let r = ((f.radius + f.centre.abs()) * t.scale) as f64;
                lo = lo.min(at - r);
                hi = hi.max(at + r);
                Instance {
                    family: t.family | (slot as u32) << 12,
                    ..*t
                }
            })
            .collect();
        if need > 0 {
            queue.write_buffer(&self.field, first as u64 * 32, bytemuck::cast_slice(&packed));
        }
        self.resident += need;
        self.patches[slot] = Some(Patch {
            age: if self.span.soft { 0. } else { APPEAR },
            corner,
            lo,
            hi,
            first,
            count: need,
            kinds,
        });
        Some(slot as u32)
    }

    pub fn remove(&mut self, slot: u32) {
        let Some(p) = self.patches[slot as usize].take() else {
            return;
        };
        self.resident -= p.count;
        if p.count == 0 {
            return;
        }
        let at = self.gaps.partition_point(|g| g.0 < p.first);
        self.gaps.insert(at, (p.first, p.count));
        // Neighbouring gaps become one.
        for i in [at, at.wrapping_sub(1)] {
            if i < self.gaps.len() && i + 1 < self.gaps.len() {
                let (a, b) = (self.gaps[i], self.gaps[i + 1]);
                if a.0 + a.1 == b.0 {
                    self.gaps[i].1 += b.1;
                    self.gaps.remove(i + 1);
                }
            }
        }
        debug_assert!(self.gaps.iter().all(|g| g.0 + g.1 <= self.capacity));
    }

    /// Tells the card which patches to look through. Call it in `Layer::prepare`.
    pub fn prepare(&mut self, core: &Core, view: &View) {
        self.list.clear();
        for b in &mut self.bounds {
            *b = [0; VIEWS];
        }
        for (slot, patch) in self.patches.iter_mut().enumerate() {
            let Some(p) = patch else { continue };
            p.age += view.dt;
            if p.count == 0 {
                continue;
            }
            let mut views = u32::from(view.sees(p.lo, p.hi));
            for c in 0..CASCADES {
                if view.fresh[c] && view.casts(c, p.lo, p.hi) {
                    views |= 2 << c;
                }
            }
            if views == 0 {
                continue;
            }
            self.offsets[slot] = view.rel(p.corner).extend((p.age / APPEAR).min(1.)).to_array();
            for &(family, n) in &p.kinds {
                for (v, bound) in self.bounds[family as usize].iter_mut().enumerate() {
                    if views >> v & 1 == 1 {
                        *bound += n;
                    }
                }
            }
            for k in 0..p.count.div_ceil(GROUP) {
                self.list.push(Group {
                    first: p.first + k * GROUP,
                    count: GROUP.min(p.count - k * GROUP),
                    views,
                    pad: 0,
                });
            }
        }
        let mut room = 0;
        for v in 0..VIEWS {
            for (i, family) in self.families.iter().enumerate() {
                for (l, level) in family.levels.iter().enumerate() {
                    let used = v == 0 || family.casts[v - 1] == Some(l as u8);
                    self.draws[v * self.levels + self.starts[i] as usize + l] = Args {
                        indices: level.shape.count,
                        count: 0,
                        first_index: level.shape.first,
                        base: level.shape.base,
                        first: room,
                    };
                    if used {
                        room += self.bounds[i][v];
                    }
                }
            }
        }
        let d = &core.device;
        let list_bytes = (self.list.len() * 16) as u64;
        if room > self.chosen_room || list_bytes > self.groups.size() {
            let grown = |label, size: u64| {
                d.create_buffer(&w::BufferDescriptor {
                    label: Some(label),
                    size,
                    usage: w::BufferUsages::STORAGE | w::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                })
            };
            if room > self.chosen_room {
                self.chosen_room = room.next_power_of_two();
                self.chosen = grown("chosen", self.chosen_room as u64 * 8);
            }
            if list_bytes > self.groups.size() {
                self.groups = grown("cull groups", list_bytes.next_power_of_two());
            }
            (self.cull_group, self.group) = Self::groups(
                d,
                [&self.cull_layout, &self.layout],
                [
                    &self.setup,
                    &self.groups,
                    &self.field,
                    &self.corners,
                    &self.family_table,
                    &self.args,
                    &self.chosen,
                ],
            );
        }
        let q = &core.queue;
        q.write_buffer(&self.args, 0, bytemuck::cast_slice(&self.draws));
        if self.list.is_empty() {
            return;
        }
        let flat = |p: &[Vec4; 5]| p.map(|v| v.to_array());
        let mut planes = [[[0.; 4]; 5]; VIEWS];
        planes[0] = flat(&view.planes);
        for c in 0..CASCADES {
            planes[c + 1] = flat(&view.cascades[c]);
        }
        q.write_buffer(
            &self.setup,
            0,
            bytemuck::bytes_of(&Setup {
                planes,
                // Detail follows pixels, not metres. 1 is 1080 lines at 56 degrees.
                reach: self.reach * (0.000_985 / view.pixel).clamp(0.5, 2.5),
                levels: self.levels as u32,
                transition: self.span.transition,
                near: self.span.near,
                far: self.span.far,
                last: self.span.last,
                odd: [self.span.spares as f32, self.span.casts_from],
            }),
        );
        q.write_buffer(&self.groups, 0, bytemuck::cast_slice(&self.list));
        q.write_buffer(&self.corners, 0, bytemuck::cast_slice(&self.offsets));
    }

    pub fn compute(&self, pass: &mut w::ComputePass) {
        if self.list.is_empty() {
            return;
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.cull_group, &[]);
        // A pass takes at most 65,535 groups in one direction, far above what is ever resident.
        pass.dispatch_workgroups(self.list.len() as u32, 1, 1);
    }

    /// Binds the shared buffers. Call it before `draw`.
    pub fn bind(&self, pass: &mut w::RenderPass) {
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_index_buffer(self.indices.slice(..), w::IndexFormat::Uint32);
        pass.set_bind_group(2, &self.group, &[]);
    }

    /// Draws one level of a family. `view` is 0 for the picture and 1 + n for a shadow map.
    pub fn draw(&self, pass: &mut w::RenderPass, view: usize, family: usize, level: usize) {
        let casts = view == 0 || self.families[family].casts[view - 1] == Some(level as u8);
        if self.bounds[family][view] == 0 || !casts {
            return;
        }
        let k = view * self.levels + self.starts[family] as usize + level;
        pass.draw_indexed_indirect(&self.args, (k * std::mem::size_of::<Args>()) as u64);
    }

    /// The same for every level of every family that `which` accepts.
    pub fn draw_all(&self, pass: &mut w::RenderPass, view: usize, which: impl Fn(usize, usize) -> bool) {
        for (i, f) in self.families.iter().enumerate() {
            for l in 0..f.levels.len() {
                if which(i, l) {
                    self.draw(pass, view, i, l);
                }
            }
        }
    }

    pub fn families(&self) -> &[Family] {
        &self.families
    }
}

/// How the corners of a [`Vertex`] reach a shader.
pub const VERTEX: w::VertexBufferLayout = w::VertexBufferLayout {
    array_stride: 32,
    step_mode: w::VertexStepMode::Vertex,
    attributes: &w::vertex_attr_array![0 => Float32x3, 1 => Snorm8x4, 2 => Float32x2, 3 => Unorm8x4, 4 => Uint32],
};
