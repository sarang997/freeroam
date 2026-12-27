//! Compact Volvo-style mountain coach on the existing two-axle bus chassis.
use super::*;

pub(super) fn build(m: &mut Builder) {
    let ivory = solid(0xf6f6f1);
    let teal = solid(0x27bec2);
    m.skirts(Express, 1.22, -4.67, 4.67, 0.39, 1.14, ivory);
    m.shell(
        &[
            [1.14, 1.219, -4.79, 4.79, 0.135],
            [1.51, 1.221, -4.79, 4.79, 0.13],
            [2.87, 1.213, -4.755, 4.49, 0.13],
            [3.06, 1.134, -4.69, 4.31, 0.18],
            [3.14, 0.99, -4.48, 4.13, 0.15],
        ],
        ivory,
    );
    // Flush roof AC housing, separated from the curved cap.
    m.block(v(0., 3.20, -0.55), v(1.68, 0.15, 3.32), ivory);
    for s in SIDES {
        let at = |y, z| v(s * 1.226, y, z);
        m.side(at(2.186, -0.09), 9.14, 1.38, BLACK);
        for k in 0..9 {
            let z = 3.98 - k as f32 * 1.015;
            let pane = if k == 0 && s < 0. {
                59
            } else if k < 2 {
                56
            } else {
                [61, 62, 63, 56][k % 4]
            };
            m.side(v(s * 1.233, 2.20, z), 0.988, 1.18, window(pane));
            if m.fine && k > 1 {
                m.side(v(s * 1.237, 2.2, z - 0.43), 0.102, 1.15, solid(0x544459));
                m.side(v(s * 1.236, 2.74, z), 0.986, 0.092, DARK);
            }
        }
        // Wraparound two-colour mountain livery. Climbs across the last window.
        for (i, (z0, y0, z1, y1)) in [
            (-4.63, 2.51, -3.25, 1.21),
            (-3.25, 1.21, -1.25, 0.87),
            (-1.25, 0.87, 1.30, 1.31),
            (1.30, 1.31, 4.62, 1.36),
        ]
        .into_iter()
        .enumerate()
        {
            for (h, w, mat) in [(0., 0.216, PAINT), (-0.187, 0.063, teal)] {
                let p = |y: f32, z, d: f32| v(s * 1.242, y + h + d, z);
                m.face(
                    [
                        p(y0, z0, -w / 2.),
                        p(y1, z1, -w / 2.),
                        p(y1, z1, w / 2.),
                        p(y0, z0, w / 2.),
                    ],
                    Vec3::X * s,
                    mat,
                );
            }
            if i < 3 {
                m.side(v(s * 1.226, 0.488, z0 + 0.24), 0.13, 0.05, AMBER);
            }
        }
        m.side(v(s * 1.227, 2.94, -0.22), 8.77, 0.087, PAINT);
        m.side(v(s * 1.239, 1.72, 0.12), 2.38, 0.259, sign(34));
        if m.fine {
            for i in 0..4 {
                let z = -1.8 + 1.2 * i as f32;
                m.side(at(0.779, z), 0.021, 0.705, STEEL);
                if i < 3 {
                    m.side(at(1.051, z + 0.59), 0.191, 0.058, BLACK);
                }
            }
            for i in 0..6 {
                m.side(at(0.57 + i as f32 * 0.103, -3.91), 1.17, 0.047, DARK);
            }
            for i in 0..8 {
                m.side(
                    v(s * 0.85, 3.207, -1.94 + i as f32 * 0.39),
                    0.25,
                    0.071,
                    STEEL,
                );
            }
        }
        m.bar(
            v(s * 1.04, 2.74, 4.49),
            v(s * 1.396, 2.59, 4.79),
            0.078,
            PAINT,
        );
        m.block(v(s * 1.396, 2.339, 4.79), v(0.165, 0.522, 0.127), PAINT);
        m.end_mirror(v(s * 1.396, 2.339, 4.72), 0.45);
    }
    // Passenger door lines up with the stop's boarding point.
    m.side(v(1.25, 1.486, 3.49), 0.79, 2.128, BLACK);
    for z in [3.306, 3.675] {
        m.side(v(1.258, 1.56, z), 0.335, 1.81, window(56));
    }
    for s in SIDES {
        let end = |x, y, d: f32| v(x, y, s * (4.80 + d));
        m.block(end(0., 0.765, -0.20), v(2.395, 0.765, 0.389), ivory);
        m.end(end(0., 0.663, 0.), 1.46, 0.39, DARK);
        m.plate(s * 4.811, 0.68, true);
        if m.fine {
            m.end(end(0., 0.436, 0.004), 2.31, 0.066, PAINT);
            for x in [-0.93, 0.93] {
                m.end(end(x, 0.579, 0.003), 0.341, 0.109, DARK);
                m.end(
                    end(x, 0.58, 0.008),
                    0.221,
                    0.055,
                    if s > 0. { FRONT } else { REAR },
                );
            }
            for y in [0.546, 0.621, 0.696, 0.771] {
                m.end(end(0., y, 0.007), 1.373, 0.019, STEEL);
            }
        }
        for x in [-0.94, 0.94] {
            m.end(end(x, 0.904, 0.), 0.438, 0.415, BLACK);
            m.end(
                end(x, 0.935, 0.01),
                0.378,
                0.143,
                if s > 0. { FRONT } else { REAR },
            );
            m.end(end(x, 0.819, 0.014), 0.345, 0.054, AMBER);
            if s < 0. {
                m.end(end(x, 1.497, 0.01), 0.137, 0.832, REAR);
                m.end(end(x, 1.203, 0.016), 0.118, 0.134, REVERSE);
            }
        }
    }
    // Raked panoramic windscreen and narrow destination band.
    let front = |y: f32| 4.806 - (y - 1.51).max(0.) * 0.218;
    let pane = |m: &mut Builder, w: f32, lo: f32, hi: f32, off: f32, mat: Mat| {
        let p = |x, y| v(x, y, front(y) + off);
        m.face([p(-w, lo), p(w, lo), p(w, hi), p(-w, hi)], Vec3::Z, mat);
    };
    pane(m, 1.10, 1.15, 2.85, 0., BLACK);
    pane(m, 1.061, 1.37, 2.51, 0.017, window(57));
    pane(m, 0.915, 2.55, 2.79, 0.021, sign(43));
    m.end(v(0., 1.247, 4.836), 0.654, 0.128, sign(60));
    m.end(v(0., 2.172, -4.802), 2.13, 1.18, BLACK);
    m.end(v(0., 2.217, -4.812), 2.028, 0.838, window(56));
    m.end(v(0., 1.704, -4.817), 0.657, 0.137, sign(60));
    m.end(v(0., 1.344, -4.801), 1.507, 0.358, PAINT);
    if m.fine {
        for i in 0..4 {
            m.end(v(0., 1.226 + i as f32 * 0.077, -4.81), 1.43, 0.029, DARK);
        }
        for s in SIDES {
            m.bar(
                v(s * 0.432 - 0.401, 1.427, 4.846),
                v(s * 0.432 + 0.26, 1.663, 4.81),
                0.027,
                BLACK,
            );
        }
    }
}
