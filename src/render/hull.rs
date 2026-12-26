//! Shared once-subdivided icosahedron. Edge midpoints must share indices:
//! the vertex shader uses the index as a stable deformation seed.
use glam::Vec3;
use std::collections::HashMap;
pub fn mesh() -> (Vec<[f32; 3]>, Vec<u16>) {
    let phi = (1. + 5_f32.sqrt()) * 0.5;
    let mut points: Vec<Vec3> = [
        [-1., phi, 0.],
        [1., phi, 0.],
        [-1., -phi, 0.],
        [1., -phi, 0.],
        [0., -1., phi],
        [0., 1., phi],
        [0., -1., -phi],
        [0., 1., -phi],
        [phi, 0., -1.],
        [phi, 0., 1.],
        [-phi, 0., -1.],
        [-phi, 0., 1.],
    ]
    .into_iter()
    .map(|p| Vec3::from(p).normalize())
    .collect();
    let faces = [
        [0, 11, 5],
        [0, 5, 1],
        [0, 1, 7],
        [0, 7, 10],
        [0, 10, 11],
        [1, 5, 9],
        [5, 11, 4],
        [11, 10, 2],
        [10, 7, 6],
        [7, 1, 8],
        [3, 9, 4],
        [3, 4, 2],
        [3, 2, 6],
        [3, 6, 8],
        [3, 8, 9],
        [4, 9, 5],
        [2, 4, 11],
        [6, 2, 10],
        [8, 6, 7],
        [9, 8, 1],
    ];
    let mut edges = HashMap::new();
    let mut midpoint = |a: u16, b: u16| {
        *edges.entry((a.min(b), a.max(b))).or_insert_with(|| {
            points.push((points[a as usize] + points[b as usize]).normalize());
            (points.len() - 1) as u16
        })
    };
    let mut triangles = Vec::with_capacity(240);
    for [a, b, c] in faces {
        let (x, y, z) = (midpoint(a, b), midpoint(b, c), midpoint(c, a));
        triangles.extend([a, x, z, x, b, y, z, y, c, x, y, z]);
    }
    (
        points.into_iter().map(|v| v.to_array()).collect(),
        triangles,
    )
}

#[test]
fn boulder_mesh_is_closed() {
    let (points, indices) = mesh();
    assert_eq!(points.len(), 42);
    let mut edges = HashMap::new();
    for t in indices.chunks_exact(3) {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            assert!((a as usize) < points.len() && a != b);
            *edges.entry((a.min(b), a.max(b))).or_insert(0) += 1;
        }
    }
    assert_eq!(edges.len(), 120);
    assert!(edges.values().all(|&count| count == 2));
}
