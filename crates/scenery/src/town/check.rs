//! What every shape made here has to hold to.
use crate::mesh::Mesh;

/// No holes in the numbers, no triangle without an area, and every face looks to where its corners say.
pub fn sound(mesh: &Mesh, name: &str) {
    assert_eq!(mesh.indices.len() % 3, 0, "{name}");
    for v in &mesh.vertices {
        assert!(v.position.iter().chain(&v.uv).all(|c| c.is_finite()), "{name}: {v:?}");
        let l = v.normal[..3].iter().map(|n| (*n as f32).powi(2)).sum::<f32>().sqrt();
        assert!((l - 127.).abs() < 2., "{name}: a normal is {l} long");
    }
    let mut wrong = 0;
    for t in mesh.indices.chunks_exact(3) {
        let [a, b, c] = [t[0], t[1], t[2]].map(|k| mesh.vertices[k as usize]);
        let [e, f] = [b, c].map(|q| [0, 1, 2].map(|k| q.position[k] - a.position[k]));
        let n = [e[1] * f[2] - e[2] * f[1], e[2] * f[0] - e[0] * f[2], e[0] * f[1] - e[1] * f[0]];
        assert!(n.iter().map(|v| v * v).sum::<f32>() > 0., "{name}: a triangle has no area");
        let along: f32 = [a, b, c].iter().map(|v| (0..3).map(|k| n[k] * v.normal[k] as f32).sum::<f32>()).sum();
        wrong += (along < 0.) as usize;
    }
    assert_eq!(wrong, 0, "{name}: triangles of {} are wound the wrong way", mesh.indices.len() / 3);
}
