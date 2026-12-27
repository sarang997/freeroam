//! Green and ivory local service. The near-side entrance is aligned with
//! the boarding target in stops.rs, 3.35 metres ahead of the axle midpoint.
use super::*;
pub(super) fn build(m: &mut Builder) {
    m.skirts(LocalBus, 1.222, -4.71, 4.71, 0.445, 1.14, PAINT);
    m.shell(
        &[
            [1.14, 1.222, -4.80, 4.8, 0.115],
            [2.69, 1.22, -4.80, 4.76, 0.115],
            [2.89, 1.18, -4.76, 4.72, 0.15],
            [3.01, 1.09, -4.63, 4.59, 0.16],
            [3.065, 0.9, -4.5, 4.45, 0.16],
        ],
        WHITE,
    );
    for s in SIDES {
        let at = |height, z| v(1.23 * s, height, z);
        m.side(at(1.24, 0.), 9.37, 0.209, PAINT);
        m.side(at(1.376, 0.), 9.36, 0.04, GOLD);
        m.side(at(2.785, 0.), 9.29, 0.13, PAINT);
        m.side(at(2.035, 0.), 9.36, 1.08, DARK);
        for k in 0..10 {
            let z = 4.22 - k as f32 * 0.94;
            if s > 0. && k == 1 {
                continue;
            }
            let face = |y| v(s * 1.237, y, z);
            m.side(
                face(2.035),
                0.86,
                0.942,
                window(match k {
                    0 if s < 0. => 59,
                    0 | 3 | 7 => 56,
                    1 | 5 | 8 => 62,
                    2 | 6 => 61,
                    _ => 63,
                }),
            );
            if m.fine {
                m.side(v(s * 1.242, 2.31, z), 0.875, 0.045, STEEL);
                m.side(v(s * 1.243, 1.76, z), 0.87, 0.022, CHROME);
                m.side(v(s * 1.241, 1.945, z - 0.084), 0.027, 0.715, STEEL);
            }
        }
        m.side(v(1.237 * s, 1.235, 0.0), 1.77, 0.207, sign(36));
        if m.fine {
            for z in [-4.41, -1.47, 0., 1.47, 4.4] {
                m.side(at(0.814, z), 0.107, 0.048, AMBER);
                m.side(v(s * 1.236, 2.803, z), 0.087, 0.041, AMBER);
            }
            for z in [-1.23, 0., 1.23] {
                m.side(at(0.79, z), 1.19, 0.598, DARK);
                m.side(v(s * 1.234, 0.79, z), 1.16, 0.57, PAINT);
                m.side(v(s * 1.24, 0.988, z), 0.165, 0.045, CHROME);
            }
        }
        // Roof luggage rails.
        m.block(v(s * 0.956, 3.231, -2.16), v(0.043, 0.038, 3.87), STEEL);
        for i in (0..6).step_by(if m.fine { 1 } else { 5 }) {
            m.block(
                v(s * 0.956, 3.137, -4. + i as f32 * 0.734),
                v(0.026, 0.206, 0.026),
                STEEL,
            );
        }
        m.block(
            v(0., 3.231, -2.16 + s * 1.918),
            v(1.917, 0.039, 0.034),
            STEEL,
        );
    }
    for s in SIDES {
        let z = 3.35 + s * 0.207;
        m.side(v(1.25, 1.48, z), 0.412, 2.07, BLACK);
        m.side(v(1.254, 1.48, z), 0.38, 2., PAINT);
        m.side(v(1.26, 1.86, z), 0.302, 1.07, window(56));
    }
    m.block(v(1.24, 0.415, 3.35), v(0.117, 0.052, 0.88), STEEL);
    for s in SIDES {
        let z = 4.8 * s;
        let at = |x, y, off| v(x, y, z + s * off);
        m.block(at(0., 0.795, -0.05), v(2.29, 0.697, 0.118), PAINT);
        m.block(at(0., 0.51, 0.006), v(2.377, 0.158, 0.085), STEEL);
        m.end(at(0., 0.61, 0.036), 2.26, 0.042, CHROME);
        m.plate(s * 4.858, 0.511, true);
        for x in [-0.91, 0.91] {
            m.end(at(x, 0.874, 0.011), 0.412, 0.314, BLACK);
            m.end(
                at(x, 0.886, 0.018),
                0.357,
                0.181,
                if s > 0. { FRONT } else { REAR },
            );
            m.end(at(x, 0.746, 0.02), 0.318, 0.053, AMBER);
            if s < 0. {
                m.end(at(x * 0.88, 0.886, 0.025), 0.12, 0.1, REVERSE);
            }
            m.end(
                at(x, 2.695, 0.005),
                0.18,
                0.046,
                if s > 0. { AMBER } else { REAR },
            );
        }
        m.end(at(0., 1.99, 0.006), 2.213, 1.199, DARK);
        m.end(
            at(0., 1.99, 0.01),
            2.117,
            1.109,
            window(if s > 0. { 57 } else { 56 }),
        );
        m.end(
            at(0., 2.727, 0.011),
            1.517,
            0.238,
            sign(if s > 0. { 32 } else { 47 }),
        );
        if s > 0. {
            m.end(at(0., 1.99, 0.018), 0.043, 1.19, STEEL);
            m.end(at(0., 0.861, 0.015), 1.24, 0.417, DARK);
            for k in 0..5 {
                m.end(at(0., 0.70 + 0.08 * k as f32, 0.023), 1.18, 0.026, CHROME);
            }
            m.end(at(0., 1.236, 0.015), 1.005, 0.191, sign(33));
            if m.fine {
                for x in [-0.56, 0.56] {
                    m.bar(
                        at(x - 0.278, 1.428, 0.027),
                        at(x + 0.29, 1.77, 0.027),
                        0.023,
                        BLACK,
                    );
                }
            }
        } else {
            m.end(at(0., 1.24, 0.014), 1.684, 0.226, sign(34));
            m.end(at(0., 0.845, 0.019), 1.063, 0.209, sign(45));
            if m.fine {
                for x in [0.716, 1.033] {
                    m.block(at(x, 1.95, 0.11), v(0.032, 2.43, 0.032), STEEL);
                }
                for i in 0..9 {
                    m.block(
                        at(0.875, 0.845 + i as f32 * 0.28, 0.113),
                        v(0.319, 0.03, 0.03),
                        STEEL,
                    );
                }
            }
        }
    }
    m.mirrors(1.218, 2.051, 4.55, true);
}
