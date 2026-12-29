//! What lies under a tyre.

use crate::physics::Physics;
use rapier3d::prelude::{ColliderHandle, InteractionGroups, QueryFilter, RigidBodyHandle};
use world::{BoxProp, GameMap, StaticProp, Surface, SurfaceId, Vec3};

/// Collision groups. Everything collides with everything, but tyres only probe solid objects.
pub mod group {
    pub const TERRAIN: u32 = 1;
    pub const PROP: u32 = 2;
    pub const TREE: u32 = 4;
    pub const TRUCK: u32 = 8;
    pub const BARREL: u32 = 16;
    pub const TRAFFIC: u32 = 32;
    pub const WRECK: u32 = 64;
    pub const DRIVEN: u32 = 128;
    pub const ALL: u32 = 0xffff;
}

/// Membership and filter for Rapier.
pub const fn groups(membership: u32, filter: u32) -> InteractionGroups {
    use rapier3d::geometry::Group;
    InteractionGroups::new(Group::from_bits_retain(membership), Group::from_bits_retain(filter))
}

const PROBE_GROUPS: InteractionGroups = groups(group::ALL, group::PROP | group::TRUCK | group::BARREL);
/// Metres above the start of a probe up to which ground still counts. Whatever is buried deeper is pushed out by its body.
const BURIED: f64 = 0.6;

/// How a collider says what its surface is. Colliders that say nothing are rock.
pub const fn surface_tag(surface: SurfaceId) -> u128 {
    surface as u128 + 1
}

#[derive(Clone, Copy, Debug)]
pub struct GroundHit {
    /// Distance along the ray, or infinity.
    pub distance: f64,
    pub nx: f64,
    pub ny: f64,
    pub nz: f64,
    /// None when the terrain was hit.
    pub collider: Option<ColliderHandle>,
}

impl GroundHit {
    pub const NOTHING: Self = Self { distance: f64::INFINITY, nx: 0.0, ny: 1.0, nz: 0.0, collider: None };
}

/// Finds what lies under a tyre. Terrain is solved directly from the height grid, which is far
/// cheaper than a physics ray and exactly matches the collider. Rays are used only near objects.
#[derive(Clone, Debug)]
pub struct GroundQuery {
    /// One byte per metre cell, set where a tyre could touch a static prop.
    occupied: Vec<u8>,
    size: i64,
    movable: Vec<RigidBodyHandle>,
}

impl GroundQuery {
    pub fn new(map: &GameMap) -> Self {
        let size = map.size.ceil() as i64;
        let mut query = Self { occupied: vec![0; (size * size) as usize], size, movable: Vec::new() };
        for prop in &map.props {
            match prop {
                StaticProp::Log(log) => query.fill(log.position.x, log.position.z, log.half_length + 1.2, log.radius + 1.2),
                StaticProp::Box(it) => query.mark_box(it, 0.0, 0.0),
                _ => {}
            }
        }
        query
    }

    /// Notes where a tyre could touch something other than the ground, forgetting what was there before. `(dx, dz)` is added
    /// to the position of every box.
    pub fn mark<'a>(&mut self, boxes: impl IntoIterator<Item = &'a BoxProp>, dx: f64, dz: f64) {
        self.occupied.fill(0);
        for it in boxes {
            self.mark_box(it, dx, dz);
        }
    }

    fn mark_box(&mut self, it: &BoxProp, dx: f64, dz: f64) {
        let (sin, cos) = it.facing.map_or((0.0, 1.0), |f| (f.x.abs(), f.z.abs()));
        self.fill(it.position.x + dx, it.position.z + dz, it.half.x * cos + it.half.z * sin + 1.2, it.half.z * cos + it.half.x * sin + 1.2);
    }

    pub fn add_movable(&mut self, body: RigidBodyHandle) {
        self.movable.push(body);
    }

    pub fn remove_movable(&mut self, body: RigidBodyHandle) {
        if let Some(i) = self.movable.iter().position(|b| *b == body) {
            self.movable.remove(i);
        }
    }

    /// Whether anything other than terrain could be under a tyre here.
    pub fn near(&self, physics: &Physics, x: f64, y: f64, z: f64, own: RigidBodyHandle) -> bool {
        let ix = (x + self.size as f64 / 2.0).floor() as i64;
        let iz = (z + self.size as f64 / 2.0).floor() as i64;
        if ix >= 0 && iz >= 0 && ix < self.size && iz < self.size && self.occupied[(iz * self.size + ix) as usize] != 0 {
            return true;
        }
        self.movable.iter().any(|&handle| {
            if handle == own {
                return false;
            }
            let body = physics.body(handle);
            let p = body.translation();
            body.is_enabled() && (f64::from(p.x) - x).abs() < 3.2 && (f64::from(p.z) - z).abs() < 3.2 && (f64::from(p.y) - y).abs() < 3.0
        })
    }

    /// Casts from `o` along unit `d`, which must point broadly downward for terrain to register.
    #[allow(clippy::too_many_arguments)]
    pub fn cast(&self, map: &GameMap, physics: &Physics, o: Vec3, d: Vec3, reach: f64, objects: bool, own: RigidBodyHandle) -> GroundHit {
        let mut out = if d.y < -0.2 { cast_terrain(map, o, d, reach) } else { GroundHit::NOTHING };
        if !objects {
            return out;
        }
        let filter = QueryFilter::new().exclude_sensors().groups(PROBE_GROUPS).exclude_rigid_body(own);
        if let Some(hit) = physics.cast_ray_and_get_normal(o, d, reach, filter) {
            // A ray that starts inside something is beside it, not on top of it.
            if hit.time_of_impact > 0.02 && hit.time_of_impact < out.distance {
                out = GroundHit { distance: hit.time_of_impact, nx: hit.normal.x, ny: hit.normal.y, nz: hit.normal.z, collider: Some(hit.collider) };
            }
        }
        out
    }

    fn fill(&mut self, x: f64, z: f64, hx: f64, hz: f64) {
        let half = self.size as f64 / 2.0;
        let last = self.size - 1;
        let span = |v: f64, h: f64| (((v - h + half).floor() as i64).max(0), ((v + h + half).floor() as i64).min(last));
        let ((x0, x1), (z0, z1)) = (span(x, hx), span(z, hz));
        if x0 > x1 {
            return;
        }
        for iz in z0..=z1 {
            self.occupied[(iz * self.size + x0) as usize..=(iz * self.size + x1) as usize].fill(1);
        }
    }
}

fn cast_terrain(map: &GameMap, o: Vec3, d: Vec3, reach: f64) -> GroundHit {
    let (cells, cell_size, half) = (map.cells, map.cell_size, map.size / 2.0);
    let heights = &map.heights[..];
    let stride = cells + 1;
    let last = cells as f64 - 1.0;
    let mut t = 0.0_f64;
    let mut shift = 0.0_f64;
    let mut approach_rate = 0.0;
    let mut gradient_x = 0.0;
    let mut gradient_z = 0.0;
    // Each pass intersects the ray with the plane of the triangle it currently points at.
    for _ in 0..4 {
        let gx = (o.x + d.x * t + half) / cell_size;
        let gz = (o.z + d.z * t + half) / cell_size;
        let ix = gx.floor().max(0.0).min(last);
        let iz = gz.floor().max(0.0).min(last);
        let fx = gx - ix;
        let fz = gz - iz;
        let k = iz as usize * stride + ix as usize;
        let h10 = f64::from(heights[k + 1]);
        let h01 = f64::from(heights[k + stride]);
        let y;
        if fx + fz <= 1.0 {
            let h00 = f64::from(heights[k]);
            gradient_x = h10 - h00;
            gradient_z = h01 - h00;
            y = h00 + gradient_x * fx + gradient_z * fz;
        } else {
            let h11 = f64::from(heights[k + stride + 1]);
            gradient_x = h11 - h01;
            gradient_z = h11 - h10;
            y = h11 - gradient_x * (1.0 - fx) - gradient_z * (1.0 - fz);
        }
        gradient_x /= cell_size;
        gradient_z /= cell_size;
        let gap = o.y + d.y * t - y;
        approach_rate = gradient_x * d.x + gradient_z * d.z - d.y;
        // A ray that runs along a slope, like those of a truck on its side, must not be sent to the next mountain.
        shift = (t + gap / approach_rate.max(0.1)).max(-BURIED).min(reach + 1.0) - t;
        t += shift;
        if shift.abs() < 1e-5 {
            break;
        }
    }
    // Out of reach, far above the hub, hardly facing the wheel, or without a clear answer: nothing that a tyre could stand on.
    if t > reach || t <= -BURIED || approach_rate < 0.2 || shift.abs() > 0.3 {
        return GroundHit::NOTHING;
    }
    let size = (gradient_x * gradient_x + 1.0 + gradient_z * gradient_z).sqrt();
    GroundHit { distance: t, nx: -gradient_x / size, ny: 1.0 / size, nz: -gradient_z / size, collider: None }
}

/// The surface of a collider, from its tag.
pub fn surface_of_collider(physics: &Physics, collider: ColliderHandle) -> SurfaceId {
    match physics.collider(collider).user_data {
        0 => Surface::Rock,
        tag => Surface::from_u8((tag - 1) as u8),
    }
}
