//! Street lamps, windows and headlamps. They are sorted into a grid seen from above, so that a place on the ground only
//! looks at the few lamps that reach it, however many there are in town.
use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Vec3};
use wgpu as w;

/// Most lamps that are lit at once. Those nearest to the player win.
pub const MOST: usize = 320;
/// Squares along one side of the grid, and metres along one side of a square.
pub const GRID: usize = 40;
pub const CELL: f32 = 8.;
/// Lamps that a square has room for.
const ROOM: usize = 7;

/// A lamp in world coordinates.
#[derive(Clone, Copy, Debug)]
pub struct Lamp {
    pub at: DVec3,
    /// Linear colour times strength.
    pub colour: Vec3,
    /// Metres at which its light has died away.
    pub reach: f32,
    /// Direction of the beam, or zero for a lamp that shines all around.
    pub toward: Vec3,
    /// How narrow a beam is. The player's own have 4.2.
    pub edge: f32,
}

impl Lamp {
    /// The lenses themselves stay bright. Only a little light reaches the
    /// tarmac, in a short broad cone behind the vehicle.
    pub fn tail(at: DVec3, forward: Vec3, power: f32) -> Self {
        Self { at, colour: Vec3::new(0.25, 0.011, 0.004) * power, reach: 3.4, toward: -forward, edge: 0.85 }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default, Pod, Zeroable)]
struct Packed {
    at: [f32; 3],
    reach: f32,
    colour: [f32; 3],
    edge: f32,
    toward: [f32; 3],
    beam: f32,
}

/// Fill it anew in every frame.
#[derive(Default)]
pub struct Lamps {
    pub list: Vec<Lamp>,
    order: Vec<(f32, u32)>,
}

impl Lamps {
    pub fn push(&mut self, lamp: Lamp) {
        self.list.push(lamp);
    }
    pub fn clear(&mut self) {
        self.list.clear();
    }
}

pub(super) struct LightGrid {
    pub lamps: w::Buffer,
    pub cells: w::Buffer,
    packed: Vec<Packed>,
    /// A count and seven numbers in halves of a word.
    grid: Vec<[u16; ROOM + 1]>,
}

impl LightGrid {
    pub fn new(d: &w::Device) -> Self {
        let buffer = |label, size: usize| {
            d.create_buffer(&w::BufferDescriptor {
                label: Some(label),
                size: size as u64,
                usage: w::BufferUsages::STORAGE | w::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        Self {
            lamps: buffer("lamps", MOST * std::mem::size_of::<Packed>()),
            cells: buffer("lamp grid", GRID * GRID * (ROOM + 1) * 2),
            packed: Vec::with_capacity(MOST),
            grid: vec![[0; ROOM + 1]; GRID * GRID],
        }
    }

    /// Sorts the lamps around the focus. Returns the corner of the grid measured from the eye, and how many are lit.
    pub fn sort(&mut self, lamps: &mut Lamps, eye: DVec3, focus: DVec3) -> ([f32; 2], usize) {
        let half = (GRID as f64 * CELL as f64) * 0.5;
        // Whole squares, so that lamps do not flicker between them.
        let snap = |v: f64| (v / CELL as f64).round() * CELL as f64 - half;
        let corner = DVec3::new(snap(focus.x), 0., snap(focus.z));
        lamps.order.clear();
        for (i, lamp) in lamps.list.iter().enumerate() {
            let away = (lamp.at - focus).length() as f32 - lamp.reach;
            if away < half as f32 && lamp.colour.max_element() > 1e-3 {
                lamps.order.push((away, i as u32));
            }
        }
        lamps.order.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        lamps.order.truncate(MOST);
        self.packed.clear();
        self.grid.fill([0; ROOM + 1]);
        for &(_, i) in &lamps.order {
            let lamp = &lamps.list[i as usize];
            let number = self.packed.len() as u16;
            let (x, z) = (
                (lamp.at.x - corner.x) as f32,
                (lamp.at.z - corner.z) as f32,
            );
            let range = |v: f32| {
                let lo = ((v - lamp.reach) / CELL).floor().max(0.) as usize;
                let hi = ((v + lamp.reach) / CELL).floor().min(GRID as f32 - 1.);
                lo..=if hi < 0. { 0 } else { hi as usize }
            };
            if x + lamp.reach < 0. || z + lamp.reach < 0. {
                continue;
            }
            for j in range(z) {
                for i in range(x) {
                    let to = Vec3::new((i as f32 + 0.5) * CELL - x, 0., (j as f32 + 0.5) * CELL - z);
                    // Nothing behind a beam sees it.
                    if lamp.toward != Vec3::ZERO && to.dot(lamp.toward) < -CELL * 0.71 {
                        continue;
                    }
                    let nearest = Vec3::new(
                        x.clamp(i as f32 * CELL, (i + 1) as f32 * CELL) - x,
                        0.,
                        z.clamp(j as f32 * CELL, (j + 1) as f32 * CELL) - z,
                    );
                    if nearest.length_squared() > lamp.reach * lamp.reach {
                        continue;
                    }
                    let cell = &mut self.grid[j * GRID + i];
                    let n = cell[0] as usize;
                    if n < ROOM {
                        cell[n + 1] = number;
                        cell[0] += 1;
                    }
                }
            }
            let beam = lamp.toward.length_squared() > 0.;
            self.packed.push(Packed {
                at: (lamp.at - eye).as_vec3().to_array(),
                reach: lamp.reach,
                colour: lamp.colour.to_array(),
                edge: lamp.edge,
                toward: lamp.toward.normalize_or_zero().to_array(),
                beam: beam as u8 as f32,
            });
        }
        (
            [(corner.x - eye.x) as f32, (corner.z - eye.z) as f32],
            self.packed.len(),
        )
    }

    pub fn upload(&self, queue: &w::Queue) {
        if self.packed.is_empty() {
            return;
        }
        queue.write_buffer(&self.lamps, 0, bytemuck::cast_slice(&self.packed));
        queue.write_buffer(&self.cells, 0, bytemuck::cast_slice(&self.grid));
    }
}
