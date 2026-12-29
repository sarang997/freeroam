//! A hand-painted long distance goods carrier with a separate cab and
//! a bowed, roped-down tarpaulin over a timber cargo bed.
use super::*;
const RED: Mat = solid(0xad2b19);
const BLUE: Mat = solid(0x116d8a);
const WOOD: Mat = solid(0x984319);
const GREEN: Mat = solid(0x00614c);

pub(super) fn build(m: &mut Builder, body:Body) {
    m.skirts(Goods, 1.165, -3.715, 3.715, 0.55, 1.147, DARK);
    m.block(v(0., 1.177, -1.185), v(2.39, 0.16, 5.197), WOOD);
    if body==Tanker { tank(m); } else if body==Parcel {
        box_body(m);
    } else {
        canvas(m);
    }
    chassis(m);
    m.shell(
        &[
            [1.13, 1.174, 1.48, 3.798, 0.083],
            [1.755, 1.174, 1.48, 3.798, 0.083],
            [2.633, 1.14, 1.48, 3.701, 0.1],
            [2.785, 1.08, 1.51, 3.645, 0.13],
        ],
        PAINT,
    );
    m.block(v(0., 1.012, 3.32), v(2.30, 0.439, 0.962), PAINT);
    m.block(v(0., 0.641, 3.75), v(2.39, 0.312, 0.105), BLUE);
    m.block(v(0., 2.73, 2.64), v(2.397, 0.126, 2.31), RED);
    m.block(v(0., 2.976, 3.492), v(2.293, 0.401, 0.387), BLUE);
    m.end(
        v(0., 2.976, 3.692),
        2.194,
        0.336,
        Mat(0xffffff, 130 | (12 << 16), 41),
    );
    m.end(v(0., 2.743, 3.807), 2.341, 0.091, sign(48));
    m.end(v(0., 2.152, 3.805), 2.23, 0.897, BLACK);
    for s in SIDES {
        m.end(
            v(s * 0.543, 2.168, 3.814),
            1.018,
            0.746,
            window(if s < 0. { 59 } else { 56 }),
        );
        m.end(v(s * 0.543, 1.826, 3.818), 1.007, 0.098, sign(50));
        m.side(v(1.182 * s, 2.167, 2.506), 1.978, 0.804, BLACK);
        m.side(
            v(1.19 * s, 2.167, 2.506),
            1.82,
            0.709,
            window(if s < 0. { 59 } else { 56 }),
        );
        m.side(v(1.192 * s, 1.492, 2.506), 1.984, 0.385, sign(37));
        m.side(v(1.196 * s, 1.218, 2.558), 2.16, 0.096, sign(49));
        m.end(v(0.873 * s, 1.225, 3.811), 0.474, 0.859, WHITE);
        m.end(v(0.873 * s, 1.407, 3.82), 0.426, 0.40, sign(53));
        m.end(v(0.873 * s, 0.988, 3.822), 0.424, 0.323, BLACK);
        m.end(v(0.873 * s, 1.02, 3.83), 0.336, 0.166, FRONT);
        m.end(v(0.873 * s, 0.888, 3.831), 0.305, 0.059, AMBER);
        m.end(v(0.824 * s, 0.636, 3.809), 0.657, 0.226, sign(52));
        if m.fine {
            m.bar(
                v(s * 0.54 - 0.299, 1.88, 3.84),
                v(s * 0.54 + 0.337, 2.073, 3.84),
                0.026,
                BLACK,
            );
            m.block(v(s * 1.168, 2.157, 2.811), v(0.082, 0.783, 0.048), STEEL);
            m.block(v(s * 0.92, 3.204, 3.445), v(0.108, 0.072, 0.12), AMBER);
            for j in 0..6 {
                let x = s * (0.17 + 0.168 * j as f32);
                m.block(
                    v(x, 2.63 - 0.114 * (1. - x * x), 3.853),
                    Vec3::splat(0.094),
                    if j % 2 == 0 { GOLD } else { RED },
                );
            }
        }
    }
    m.end(v(0., 1.215, 3.816), 1.205, 0.853, CHROME);
    m.end(v(0., 1.215, 3.821), 1.13, 0.754, BLACK);
    for j in 0..7 {
        m.end(v(0., 0.916 + 0.10 * j as f32, 3.827), 1.055, 0.032, STEEL);
    }
    m.end(v(0., 1.254, 3.839), 0.412, 0.116, sign(51));
    m.plate(3.825, 0.64, true);
    m.mirrors(1.17, 2.12, 3.47, true);
    m.block(v(0., 0.958, -3.721), v(2.33, 0.414, 0.144), BLUE);
    m.block(v(0., 0.627, -3.745), v(2.32, 0.111, 0.111), GOLD);
    m.end(
        v(0., 1.852, -3.782),
        2.291,
        1.139,
        if body==Parcel { WHITE } else { GOLD },
    );
    m.end(v(0., 2.285, -3.794), 2.196, 0.191, sign(51));
    for s in SIDES {
        m.end(
            v(0.566 * s, 1.889, -3.8),
            1.087,
            0.471,
            sign(if s > 0. { 38 } else { 39 }),
        );
        m.end(v(0.908 * s, 0.986, -3.802), 0.335, 0.154, REAR);
        m.end(v(0.79 * s, 0.986, -3.813), 0.085, 0.12, REVERSE);
        m.end(v(1.093 * s, 0.986, -3.813), 0.091, 0.154, AMBER);
        m.end(
            v(0.519 * s, 0.964, -3.811),
            0.332,
            0.178,
            sign(if s > 0. { 44 } else { 54 }),
        );
    }
    m.end(v(0., 1.487, -3.799), 2.193, 0.218, sign(40));
    m.plate(-3.81, 0.946, true);
}

fn canvas(m: &mut Builder) {
    m.block(v(0., 1.829, -1.183), v(2.288, 1.184, 5.18), RED);
    m.shell(
        &[
            [2.42, 1.165, -3.767, 1.398, 0.081],
            [2.66, 1.186, -3.77, 1.37, 0.111],
            [3.058, 0.941, -3.63, 1.26, 0.148],
            [3.211, 0.408, -3.574, 1.204, 0.179],
        ],
        solid(0x36545b),
    );
    for s in SIDES {
        let side = |y, z| v(s * 1.16, y, z);
        m.side(side(1.84, -1.176), 5.178, 1.084, WOOD);
        m.side(side(1.23, -1.176), 5.178, 0.075, GOLD);
        for i in 0..6 {
            let z = 0.962 - i as f32 * 0.853;
            m.side(
                v(s * 1.17, 1.852, z),
                0.794,
                1.025,
                if i % 2 == 0 { BLUE } else { GREEN },
            );
            m.side(v(s * 1.176, 1.85, z), 0.722, 0.85, RED);
            m.side(v(s * 1.18, 1.85, z), 0.707, 0.417, sign(52 + i % 4));
            for y in [1.47, 2.224] {
                m.side(v(s * 1.187, y, z), 0.74, 0.098, sign(48 + i % 4));
            }
            if m.fine {
                let tie = solid(0xc4a06a);
                let a = v(s * 1.192, 2.663, z - 0.254);
                let b = v(s * 0.95, 3.072, z);
                let c = v(s * 0.409, 3.223, z);
                m.bar(v(s * 1.208, 2.345, z - 0.4), a, 0.027, tie);
                m.bar(a, b, 0.027, tie);
                m.bar(b, c, 0.027, tie);
                m.bar(c, v(0., 3.223, z), 0.027, tie);
                m.block(v(1.178 * s, 1.854, z - 0.404), v(0.048, 1.22, 0.048), GOLD);
            }
        }
        m.side(v(s * 1.2, 2.41, -1.185), 5.18, 0.07, BLUE);
        m.block(v(1.14 * s, 0.664, -0.071), v(0.09, 0.133, 2.48), GOLD);
        for z in [-3.53, -1., 0.89, 3.39] {
            m.side(v(1.199 * s, 1.216, z), 0.111, 0.063, AMBER);
        }
    }

    // The ropes continue down the back of the load.
    if m.fine {
        for s in SIDES {
            let tie = solid(0xdbb779);
            let knot = v(s * 0.49, 2.66, -3.798);
            m.bar(v(s * 0.97, 2.42, -3.804), knot, 0.031, tie);
            m.bar(knot, v(-s * 0.32, 3.20, -3.617), 0.031, tie);
        }
    }
}

fn box_body(m: &mut Builder) {
    // A refrigerated produce carrier with ribbed alloy walls, a cab-top
    // condenser and twin locking doors rather than a tarp over the load.
    let silver = solid(0xbcc6c6);
    m.block(v(0., 2.21, -1.18), v(2.302, 1.993, 5.18), WHITE);
    m.block(v(0., 2.998, 1.677), v(1.526, 0.362, 0.52), WHITE);
    m.end(v(0., 3.009, 1.942), 1.368, 0.23, DARK);
    for s in SIDES {
        for y in [1.312, 3.118] {
            m.side(v(s * 1.174, y, -1.18), 5.194, 0.116, PAINT);
        }
        for z in [-3.708, 1.338] {
            m.side(v(s * 1.162, 2.21, z), 0.12, 1.989, STEEL);
        }
        m.side(v(s * 1.177, 2.213, -1.18), 4.937, 0.66, PAINT);
        m.side(v(s * 1.182, 2.204, -1.18), 2.709, 0.47, sign(37));
        m.side(v(s * 1.178, 1.729, -1.18), 4.913, 0.087, GOLD);
        m.end(v(s * 0.565, 2.836, -3.782), 1.1, 0.55, sign(53));
        if m.fine {
            for i in 0..18 {
                let z = -3.53 + i as f32 * 0.274;
                m.side(v(s * 1.157, 2.196, z), 0.035, 1.807, silver);
            }
            for x in [0.065, 1.065] {
                m.block(v(s * x, 2.209, -3.822), v(0.041, 1.897, 0.045), STEEL);
                for y in [1.37, 2.44, 3.092] {
                    m.end(v(s * x, y, -3.852), 0.079, 0.11, CHROME);
                }
            }
            for j in 0..3 {
                m.end(
                    v(s * 0.367, 2.941 + 0.07 * j as f32, 1.948),
                    0.575,
                    0.019,
                    silver,
                );
            }
        }
    }
}

fn chassis(m: &mut Builder) {
    for s in SIDES {
        // Rubber mudflaps, reflective bands, tool lockers and a pair of
        // steel side guards between axles. Keep the wheel arches clear.
        m.block(v(s * 0.909, 0.535, -2.773), v(0.563, 0.709, 0.05), BLACK);
        m.end(v(s * 0.909, 0.25, -2.811), 0.493, 0.057, WHITE);
        m.block(v(s * 0.926, 0.792, -0.25), v(0.386, 0.584, 1.85), STEEL);
        if !m.fine {
            continue;
        }
        m.end(v(s * 0.91, 0.424, -2.81), 0.43, 0.19, sign(52));
        for z in [-1.1, 0.546] {
            m.block(v(s * 1.136, 0.752, z), v(0.058, 0.68, 0.071), DARK);
        }
        m.block(v(s * 1.18, 0.472, -0.069), v(0.063, 0.079, 2.523), CHROME);
        // Cab grab rail, latch, steps and front bumper reflectors.
        m.side(v(s * 1.203, 1.531, 1.757), 0.224, 0.072, CHROME);
        m.bar(
            v(s * 1.207, 1.2, 1.532),
            v(s * 1.207, 2.22, 1.532),
            0.035,
            CHROME,
        );
        for y in [0.422, 0.623] {
            m.block(v(s * 1.089, y, 2.96), v(0.20, 0.052, 0.50), CHROME);
        }
        m.end(v(s * 1.08, 0.678, 3.818), 0.083, 0.125, AMBER);
        for i in 0..4 {
            let x = s * (0.75 + 0.116 * i as f32);
            m.bar(
                v(x, 0.53, 3.786),
                v(x + s * 0.027, 0.284 + 0.045 * (i % 2) as f32, 3.755),
                0.049,
                BLACK,
            );
        }
    }
}

fn tank(m: &mut Builder) {
    let n = if m.fine { 24 } else { 12 };
    for i in 0..n {
        let ring = |j: i32, z: f32| {
            let (y, x) = (j as f32 * std::f32::consts::TAU / n as f32).sin_cos();
            v(x * 1.1, 2.16 + y * 0.92, z)
        };
        let normal = ring(i, 0.) - v(0., 2.16, 0.);
        let mat = if normal.y.abs() < 0.24 {
            PAINT
        } else if normal.y < -0.62 {
            STEEL
        } else {
            WHITE
        };
        let corners = [ring(i, -3.66), ring(i + 1, -3.66), ring(i + 1, 1.23), ring(i, 1.23)];
        m.face(corners, normal, mat);
        for z in [-3.66, 1.23] {
            let c = v(0., 2.16, z);
            m.face([ring(i, z), ring(i + 1, z), c, c], v(0., 0., z), WHITE);
            // Each sector is one triangle, so omit the repeated corner.
            m.mesh.indices.truncate(m.mesh.indices.len() - 3);
        }
        if m.fine {
            for z in [-3.48, -1.22, 1.04] {
                m.bar(ring(i, z), ring(i + 1, z), 0.05, CHROME);
            }
        }
    }
    m.end(v(0., 2.14, -3.69), 1.08, 0.41, RED);
    m.end(v(0., 2.14, -3.71), 0.91, 0.13, WHITE);
    for z in [-2.45, 0.] {
        m.block(v(0., 3.11, z), v(0.59, 0.11, 0.54), STEEL);
    }
    if m.fine {
        for x in [0.43, 0.81] {
            m.bar(v(x, 1., -3.78), v(x, 3.1, -3.78), 0.042, STEEL);
        }
        for i in 0..7 {
            let y = 1.18 + i as f32 * 0.28;
            m.bar(v(0.43, y, -3.78), v(0.81, y, -3.78), 0.037, STEEL);
        }
    }
}
