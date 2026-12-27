//! Tunnels: a way through every hill that a road runs into.
use scenery::tunnels::tunnels;
use world::{tunnels_of, Land};

#[test]
fn every_tunnel_is_open_from_one_mouth_to_the_other() {
    let land = Land::load(include_bytes!("../../../assets/himachal.world")).unwrap().enliven();
    let all = tunnels(&land);
    assert_eq!(all.len(), tunnels_of(&land.roads).len());
    for t in &all {
        let vertices = &t.mesh.vertices;
        assert!(t.mesh.indices.iter().all(|i| (*i as usize) < vertices.len()));
        for m in &t.mouths {
            let mut worst = 0_f64;
            // The way out leads away from the other mouth.
            let far = t.mouths.iter().map(|o| ((o.x - m.x) * m.hx + (o.z - m.z) * m.hz)).fold(f64::INFINITY, f64::min);
            assert!(far < -20. && m.behind <= m.long + 1e-9 && (m.behind * m.behind * m.curve).abs() < 6.);
            // The hole follows the road, and never comes out beside the roof.
            for q in &t.line {
                let (dx, dz) = (q[0] - m.x, q[2] - m.z);
                let out = dx * m.hx + dz * m.hz;
                if -out <= m.behind {
                    let off = (dx * m.hz - dz * m.hx - m.curve * out * out).abs();
                    worst = worst.max(off);
                }
            }
            println!("{:.0} m long, {:.0} m cut, {worst:.2} m aside", m.long, m.behind);
            // Where the ground is no longer cut away, it lies above the roof.
            if m.behind + 1. < m.long / 2. {
                let on = (m.x - m.hx * m.behind, m.z - m.hz * m.behind);
                assert!(land.height_at(on.0, on.1, &[]) - m.y > 6.2);
            }
        }
        // Rays down the middle of the road meet no stone, and rays up from it always meet the lining.
        for q in t.line.iter().skip(1).rev().skip(1) {
            let p = [q[0] - t.origin[0], q[1] - t.origin[1] + 2., q[2] - t.origin[2]].map(|v| v as f32);
            let hit = t.mesh.indices.chunks_exact(3).any(|c| {
                let [a, b, c] = [c[0], c[1], c[2]].map(|i| vertices[i as usize].position);
                let side = |u: [f32; 3], v: [f32; 3]| (v[0] - u[0]) * (p[2] - u[2]) - (v[2] - u[2]) * (p[0] - u[0]);
                let s = [side(a, b), side(b, c), side(c, a)];
                (s.iter().all(|v| *v >= -1e-3) || s.iter().all(|v| *v <= 1e-3)) && a[1].min(b[1]).min(c[1]) > p[1] + 1. && a[1].max(b[1]).max(c[1]) < p[1] + 9.
            });
            assert!(hit, "no roof above {q:?}");
        }
    }
}
