//! Optional loads share the vehicle's transform and fade. Built once, in
//! metres measured from the axles, and batched with the other traffic parts.
use glam::Vec3;
use scenery::{Mesh, Vertex};

pub(super) fn block(mesh: &mut Mesh, at: [f32; 3], size: [f32; 3], colour: u32) {
    let paint = [(colour >> 16) as u8, (colour >> 8) as u8, colour as u8, 240];
    for side in [1., -1.] {
        for (n, x, y) in [
            (Vec3::X, Vec3::Y, Vec3::Z),
            (Vec3::Y, Vec3::Z, Vec3::X),
            (Vec3::Z, Vec3::X, Vec3::Y),
        ] {
            let k = mesh.vertices.len() as u32;
            for (a, b) in [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)] {
                let p = Vec3::from(at) + (side * n + a * x + side * b * y) * Vec3::from(size) * 0.5;
                mesh.vertices.push(Vertex::new(
                    p.to_array(),
                    (side * n).to_array(),
                    [0.; 2],
                    paint,
                    205 | (5 << 16),
                ));
            }
            mesh.indices.extend([k, k + 1, k + 2, k, k + 2, k + 3]);
        }
    }
}

fn bundle(m: &mut Mesh, x: f32, y: f32, z: f32, w: f32, h: f32, l: f32, fabric: u32) {
    block(m, [x, y + h * 0.47, z], [w, h * 0.94, l], fabric);
    block(
        m,
        [x, y + h * 0.94, z],
        [w * 0.92, h * 0.12, l * 0.91],
        fabric,
    );
    for side in [-0.31, 0.31] {
        block(
            m,
            [x + w * side, y + 0.5 * h, z],
            [0.045, h + 0.018, l + 0.018],
            0x433328,
        );
    }
}

pub(super) fn loads() -> [Mesh; 3] {
    let [mut roof, mut jeep, mut pickup] = std::array::from_fn(|_| Mesh::default());
    for x in [-0.48, 0.44] {
        bundle(
            &mut roof,
            x,
            3.07,
            -2.85,
            0.82,
            0.45,
            1.35,
            if x < 0. { 0x8a543b } else { 0x496368 },
        );
        bundle(&mut roof, x, 3.07, -1.65, 0.77, 0.37, 0.89, 0xb39b73);
    }
    bundle(&mut jeep, 0., 2.11, -0.83, 1.06, 0.31, 0.86, 0x697062);
    for i in 0..3 {
        for x in [-0.37, 0.37] {
            let z = -1.91 + i as f32 * 0.54;
            let h = if i == 1 || x < 0. { 1.89 } else { 1.64 };
            // Stacked fruit crates with recessed slats.
            block(
                &mut pickup,
                [x, (1.31 + h) * 0.5, z],
                [0.65, h - 1.31, 0.485],
                0x884a28,
            );
            for k in 0..((h - 1.31) * 10.) as i32 {
                block(
                    &mut pickup,
                    [x, 1.38 + k as f32 * 0.105, z],
                    [0.675, 0.074, 0.5],
                    0xd39955,
                );
            }
            for dx in [-0.29, 0.29] {
                block(
                    &mut pickup,
                    [x + dx, (1.31 + h) * 0.5, z],
                    [0.047, h - 1.31, 0.51],
                    0xac6936,
                );
            }
        }
    }
    [roof, jeep, pickup]
}
