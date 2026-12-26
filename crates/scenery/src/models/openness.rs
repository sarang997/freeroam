//! How open each corner of a model is to the sky. It is worked out once by `examples/bake_openness.rs`, which throws
//! rays from every corner, and kept in `assets/openness.bin`: one byte a vertex.
use crate::Mesh;
use rayon::prelude::*;

/// For each mesh: the length of its name in one byte, its name, the number of its corners in four, and a byte for each.
pub const OPENNESS: &[u8] = include_bytes!("../../assets/openness.bin");

/// Puts the kept openness into the alpha of a mesh's colours. A mesh that is not in the file, or has changed, stays open.
pub(super) fn fill(group: &str, name: &str, mesh: &mut Mesh) {
    let wanted = format!("{group}/{name}");
    let mut rest = OPENNESS;
    while let Some((&length, after)) = rest.split_first() {
        let (key, after) = after.split_at(usize::from(length));
        let (count, after) = after.split_at(4);
        let count = u32::from_le_bytes([count[0], count[1], count[2], count[3]]) as usize;
        let (values, after) = after.split_at(count);
        if key == wanted.as_bytes() && count == mesh.vertices.len() {
            mesh.vertices.iter_mut().zip(values).for_each(|(v, open)| v.colour[3] = *open);
            return;
        }
        rest = after;
    }
}

/// Rays from each corner.
const RAYS: usize = 96;

/// Share of the light from all around that reaches each corner of a mesh. Whatever is closer than `reach` metres blocks
/// it, the nearer the more. `ground` is the height of the ground under the model, if it stands on any: under it is dark.
pub fn bake_openness(mesh: &Mesh, reach: f32, ground: Option<f32>) -> Vec<u8> {
    let tree = Tree::new(mesh);
    let (low, high) = mesh.bounds();
    mesh.vertices
        .par_iter()
        .map(|v| {
            let n = super::fine_normal(v.normal);
            let from: V3 = std::array::from_fn(|k| v.position[k] + n[k] * 0.006);
            let helper = if n[1].abs() < 0.9 { [0., 1., 0.] } else { [1., 0., 0.] };
            let a = unit(cross(helper, n));
            let b = cross(n, a);
            let mut open = 0.;
            for i in 0..RAYS {
                let share = (i as f32 + 0.5) / RAYS as f32;
                let (r, up) = (share.sqrt(), (1. - share).sqrt());
                let (sin, cos) = (i as f32 * 2.399_963).sin_cos();
                let ray: V3 = std::array::from_fn(|k| a[k] * r * cos + b[k] * r * sin + n[k] * up);
                let mut hit = tree.hit(from, ray, reach);
                if let Some(y) = ground.filter(|_| ray[1] < -1e-3) {
                    let t = ((y - from[1]) / ray[1]).max(0.);
                    let [x, z] = [from[0] + ray[0] * t, from[2] + ray[2] * t];
                    if x > low[0] && x < high[0] && z > low[2] && z < high[2] {
                        // Light that comes from the ground under something is weak however far away it is.
                        hit = hit.min(t * 0.5);
                    }
                }
                let far = (hit / reach).min(1.);
                open += far * far * (3. - 2. * far);
            }
            (open / RAYS as f32 * 255.).round() as u8
        })
        .collect()
}

type V3 = [f32; 3];
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn unit(a: V3) -> V3 {
    let l = dot(a, a).sqrt().max(1e-9);
    a.map(|v| v / l)
}

/// Boxes within boxes around the triangles of a mesh.
struct Tree {
    boxes: Vec<Node>,
    triangles: Vec<[V3; 3]>,
}
struct Node {
    low: V3,
    high: V3,
    /// The first child, whose neighbour is the second, or the first triangle.
    first: usize,
    /// Triangles, or 0 for a box that holds boxes.
    count: usize,
}

impl Tree {
    fn new(mesh: &Mesh) -> Self {
        let mut triangles: Vec<[V3; 3]> = mesh.indices.chunks_exact(3).map(|t| [0, 1, 2].map(|k| mesh.vertices[t[k] as usize].position)).collect();
        let mut boxes = vec![Node { low: [0.; 3], high: [0.; 3], first: 0, count: triangles.len() }];
        let mut waiting = vec![0];
        while let Some(at) = waiting.pop() {
            let (first, count) = (boxes[at].first, boxes[at].count);
            let own = &mut triangles[first..first + count];
            let (mut low, mut high) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
            for p in own.iter().flatten() {
                low = std::array::from_fn(|k| low[k].min(p[k]));
                high = std::array::from_fn(|k| high[k].max(p[k]));
            }
            (boxes[at].low, boxes[at].high) = (low, high);
            if count <= 4 {
                continue;
            }
            let size = sub(high, low);
            let axis = (0..3).max_by(|&a, &b| size[a].total_cmp(&size[b])).unwrap_or(0);
            let half = count / 2;
            own.select_nth_unstable_by(half, |a, b| (a[0][axis] + a[1][axis] + a[2][axis]).total_cmp(&(b[0][axis] + b[1][axis] + b[2][axis])));
            let child = boxes.len();
            for (first, count) in [(first, half), (first + half, count - half)] {
                boxes.push(Node { low, high, first, count });
            }
            (boxes[at].first, boxes[at].count) = (child, 0);
            waiting.extend([child, child + 1]);
        }
        Self { boxes, triangles }
    }

    /// Metres to the first thing in the way, or `reach`.
    fn hit(&self, from: V3, ray: V3, reach: f32) -> f32 {
        let inverse = ray.map(|v| 1. / if v.abs() < 1e-9 { 1e-9 } else { v });
        let mut nearest = reach;
        let mut waiting = [0usize; 64];
        let mut left = 1;
        while left > 0 {
            left -= 1;
            let node = &self.boxes[waiting[left]];
            let (mut enter, mut leave) = (0f32, nearest);
            for k in 0..3 {
                let (a, b) = ((node.low[k] - from[k]) * inverse[k], (node.high[k] - from[k]) * inverse[k]);
                enter = enter.max(a.min(b));
                leave = leave.min(a.max(b));
            }
            if enter > leave {
                continue;
            }
            if node.count == 0 {
                waiting[left] = node.first;
                waiting[left + 1] = node.first + 1;
                left += 2;
                continue;
            }
            for [a, b, c] in &self.triangles[node.first..node.first + node.count] {
                let (e, f) = (sub(*b, *a), sub(*c, *a));
                let p = cross(ray, f);
                let det = dot(e, p);
                if det.abs() < 1e-10 {
                    continue;
                }
                let s = sub(from, *a);
                let u = dot(s, p) / det;
                let q = cross(s, e);
                let v = dot(ray, q) / det;
                let t = dot(f, q) / det;
                if u >= 0. && v >= 0. && u + v <= 1. && t > 1e-4 {
                    nearest = nearest.min(t);
                }
            }
        }
        nearest
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Vertex;

    #[test]
    fn a_corner_under_a_roof_is_dark() {
        let up = super::super::pack_fine_normal([0., 1., 0.]);
        let v = |x: f32, y: f32, z: f32| Vertex { position: [x, y, z], normal: up, ..Vertex::default() };
        // A roof half a metre above one of two lone corners.
        let mesh = Mesh { vertices: vec![v(0., 0., 0.), v(9., 0., 0.), v(-2., 0.5, -2.), v(2., 0.5, -2.), v(-2., 0.5, 2.), v(2., 0.5, 2.)], indices: vec![2, 4, 3, 3, 4, 5] };
        let open = bake_openness(&mesh, 2., None);
        assert!(open[0] < 100 && open[1] > 250, "{open:?}");
    }
}
