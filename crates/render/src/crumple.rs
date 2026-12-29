//! A door skin may be only two triangles, with separate trim and glass.
//! Give long panels enough shared edges to bend together. Build once per
//! model. Intact vehicles still draw the original, much smaller index range.
use glam::Vec3;
use scenery::{Mesh, Vertex};
use std::collections::HashMap;

pub fn panels(source: &Mesh) -> Mesh {
    let mut mesh = Mesh {
        vertices: source.vertices.clone(),
        indices: Vec::new(),
    };
    let mut midpoints = HashMap::new();
    let mut pending = Vec::new();
    let (lo, hi) = source.bounds();
    let spacing = if hi[2] - lo[2] > 6. { 0.38 } else { 0.22 };
    for t in source.indices.chunks_exact(3) {
        pending.push([t[0], t[1], t[2]]);
        while let Some(tri) = pending.pop() {
            let p = tri.map(|i| Vec3::from(mesh.vertices[i as usize].position));
            let lengths = [0, 1, 2].map(|i| p[i].distance_squared(p[(i + 1) % 3]));
            let i = if lengths[0] >= lengths[1] && lengths[0] >= lengths[2] {
                0
            } else if lengths[1] >= lengths[2] {
                1
            } else {
                2
            };
            if lengths[i] <= spacing * spacing {
                mesh.indices.extend(tri);
                continue;
            }
            let (a, b, c) = (tri[i], tri[(i + 1) % 3], tri[(i + 2) % 3]);
            let mid = *midpoints.entry((a.min(b), a.max(b))).or_insert_with(|| {
                let x = mesh.vertices[a as usize];
                let y = mesh.vertices[b as usize];
                let id = mesh.vertices.len() as u32;
                mesh.vertices.push(Vertex {
                    position: std::array::from_fn(|i| (x.position[i] + y.position[i]) * 0.5),
                    uv: std::array::from_fn(|i| (x.uv[i] + y.uv[i]) * 0.5),
                    colour: std::array::from_fn(|i| {
                        ((u16::from(x.colour[i]) + u16::from(y.colour[i])) / 2) as u8
                    }),
                    normal: if x.normal == y.normal {
                        x.normal
                    } else {
                        scenery::mesh::pack_normal(std::array::from_fn(|i| {
                            x.normal[i] as f32 + y.normal[i] as f32
                        }))
                    },
                    material: x.material,
                });
                id
            });
            pending.extend([[a, mid, c], [mid, b, c]]);
        }
    }
    mesh
}
