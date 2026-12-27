//! Small hatch, upright shared taxi and long-roof touring MPV.
use super::*;

pub(super) fn build(m: &mut Builder, body: Body) {
    let taxi = body == Taxi;
    let small = body == Compact;
    // Belt, roof and glass rake are independent of the running gear.
    let (x, l, sill, belt, top, rear, nose, overhang) = match body {
        Compact => (0.80, 1.82, 0.65, 0.90, 1.408, -1.70, 0.95, 0.54),
        Taxi => (0.89, 2.13, 0.805, 1.13, 1.81, -2.075, 0.85, 0.26),
        _ => (0.89, 2.15, 0.805, 1.045, 1.756, -2.075, 1.26, 0.90),
    };
    let lower = if small { 0.20 } else { 0.265 };
    let front = if taxi { l - 0.08 } else { l - 0.26 };
    let rx = x - if taxi { 0.055 } else { 0.125 };
    let roof_back = rear
        + if taxi {
            0.035
        } else if small {
            0.23
        } else {
            0.29
        };
    let roof_front = nose - overhang;
    m.skirts(body, x, -l + 0.13, l - 0.13, lower, sill, PAINT);
    for s in SIDES {
        // The ends wrap around the corners into the wheel arch panels.
        let outer = l - 0.13;
        let shoulder = x - 0.13;
        let lo = lower + 0.049;
        for (a, b, material) in [(lower - 0.022, lo, DARK), (lo, sill, PAINT)] {
            let start = |y| v(s * x, y, outer);
            let end = |y| v(s * shoulder, y, l);
            let bend = |y| v(s * (x - 0.043), y, l - 0.04);
            for z in SIDES {
                let mirror = |p: Vec3| p * v(1., 1., z);
                for (u, t) in [(start(a), bend(a)), (bend(a), end(a))] {
                    m.face(
                        [
                            mirror(u),
                            mirror(t),
                            mirror(t.with_y(b)),
                            mirror(u.with_y(b)),
                        ],
                        v(s, 0., z),
                        material,
                    );
                }
            }
            m.end(v(0., (a + b) * 0.5, l * s), 2. * shoulder, b - a, material);
        }
        m.block(
            v(0., lower + 0.035, s * (l - 0.076)),
            v(2. * shoulder, 0.061, 0.139),
            DARK,
        );
        m.side(v(s * (x + 0.003), lower + 0.051, 0.), 1.67, 0.092, DARK);
    }
    m.shell(
        &[
            [sill, x, -l, l, 0.13],
            [sill + 0.038, x - 0.006, -l + 0.008, l - 0.026, 0.122],
            [belt - 0.066, x - 0.002, -l + 0.031, front, 0.106],
            [belt - 0.037, x - 0.005, -l + 0.045, front - 0.057, 0.102],
            [belt, x - 0.014, rear, nose, 0.065],
        ],
        PAINT,
    );
    let u = x - 0.014;
    m.shell(
        &[
            [belt, u, rear, nose, 0.065],
            [top, rx, roof_back, roof_front, 0.10],
        ],
        PAINT,
    );
    m.shell(
        &[
            [top, rx + 0.005, roof_back - 0.02, roof_front + 0.035, 0.11],
            [
                top + 0.043,
                rx - 0.032,
                roof_back + 0.024,
                roof_front - 0.01,
                0.11,
            ],
            [
                top + 0.065,
                rx - 0.14,
                roof_back + 0.13,
                roof_front - 0.15,
                0.105,
            ],
        ],
        PAINT,
    );
    // Glazing follows the rake of the greenhouse. Inset gaskets and
    // separate quarter lights preserve the proportions at distance.
    for s in SIDES {
        let f = s > 0.;
        let z0 = if f { nose } else { rear };
        let z1 = if f { roof_front } else { roof_back };
        let win = |t: f32, side: f32, d: f32| {
            v(
                side * (u - 0.084 + (rx - u - 0.036) * t),
                belt + (top - belt) * t,
                z0 + (z1 - z0) * t + s * d,
            )
        };
        for (d, a, b, mat) in [
            (0.006, 0.025, 0.976, DARK),
            (0.011, 0.08, 0.91, window(if f { 58 } else { 56 })),
        ] {
            let w = if d < 0.01 { 1. } else { 0.971 };
            m.face(
                [
                    win(a, -s * w, d),
                    win(a, s * w, d),
                    win(b, s * w, d),
                    win(b, -s * w, d),
                ],
                Vec3::Z * s,
                mat,
            );
        }
        if m.fine {
            for q in [-0.88, 0.04] {
                m.bar(
                    win(0.11, q, 0.025),
                    win(0.19, q + 0.71, 0.025),
                    0.016,
                    BLACK,
                );
                if !f {
                    break;
                }
            }
        }
        let side =
            |t: f32, z: f32, d: f32| v(s * (u + (rx - u) * t + d), belt + (top - belt) * t, z);
        let div = if small { -0.22 } else { -0.11 };
        let pillar = if small { -1.105 } else { -1.135 };
        for (a, b, c, d, pane) in [
            (rear + 0.095, roof_back + 0.128, pillar, pillar - 0.05, 56),
            (
                pillar + 0.046,
                pillar - 0.004,
                div,
                div - 0.038,
                if small { 56 } else { 61 },
            ),
            (
                div + 0.058,
                div + 0.042,
                nose - 0.113,
                roof_front - 0.109,
                59,
            ),
        ] {
            for (offset, k, finish) in [(0.005, 0., BLACK), (0.011, 0.04, window(pane))] {
                let lo = 0.046 + k;
                let hi = 0.954 - k;
                let l0 = side(lo, a + (b - a) * lo + k, offset);
                let l1 = side(hi, b - k * 0.1 + k, offset);
                let r0 = side(lo, c + (d - c) * lo - k, offset);
                let r1 = side(hi, d - k, offset);
                m.face([l0, r0, r1, l1], Vec3::X * s, finish);
            }
        }
        let at = |y, z| v(s * (x + 0.008), y, z);
        if taxi {
            m.side(at(0.94, 0.), 3.94, 0.071, GOLD);
            m.side(at(0.882, 0.), 3.94, 0.022, solid(0x884329));
        }
        if m.fine {
            for z in [div, pillar] {
                m.block(
                    at(belt - 0.104, z + 0.173),
                    v(0.033, 0.042, 0.179),
                    if taxi { DARK } else { CHROME },
                );
            }
            for z in [div, nose - 0.16, pillar] {
                let start = if z == div { lower + 0.1 } else { sill };
                m.side(
                    at((belt + start) * 0.5, z),
                    0.014,
                    belt - start - 0.03,
                    STEEL,
                );
            }
            m.block(
                at(lower + 0.07, 0.),
                v(0.045, 0.036, 1.69),
                if taxi { STEEL } else { CHROME },
            );
            m.side(at(sill + 0.051, 1.48), 0.094, 0.034, AMBER);
            // Two short creases catch the sky along the edges of the bonnet.
            m.bar(
                v(s * (x - 0.184), belt + 0.004, nose),
                v(s * (x - 0.209), belt - 0.033, front - 0.057),
                0.012,
                PAINT,
            );
            // Door returns follow the cuts around the wheel wells.
            for dir in SIDES {
                let z = if dir < 0. { pillar } else { nose - 0.16 };
                let foot = if small { 0.753 } else { 0.805 };
                let a = at(sill, z);
                let b = at(sill - 0.14, foot * dir);
                let c = at(lower + 0.12, foot * dir);
                for (a, b) in [(a, b), (b, c)] {
                    m.panel((a + b) * 0.5, -Vec3::Z * s * 0.012, a - b, STEEL);
                }
            }
            if !small {
                for z in [roof_back + 0.26, roof_front - 0.18] {
                    m.block(
                        v(s * (rx - 0.115), top + 0.09, z),
                        v(0.062, 0.081, 0.11),
                        DARK,
                    );
                }
                m.block(
                    v(
                        s * (rx - 0.115),
                        top + 0.137,
                        (roof_back + roof_front) * 0.5,
                    ),
                    v(0.051, 0.035, roof_front - roof_back - 0.25),
                    STEEL,
                );
            }
        }
    }
    m.mirrors(x, belt + 0.046, nose - 0.241, false);
    if m.fine {
        // Swage line over the wheel arches and tinted rocker trim.
        for s in SIDES {
            let h = if taxi { 0.46 } else { lower + 0.16 };
            let trim = if taxi { DARK } else { STEEL };
            m.side(
                v(s * (x + 0.006), h, 0.),
                if small { 1.64 } else { 1.715 },
                if taxi { 0.097 } else { 0.048 },
                trim,
            );
            m.side(v(s * (x + 0.009), h + 0.013, 0.), 1.62, 0.009, CHROME);
            let z = if small { 1.52 } else { 1.82 };
            m.bar(
                v(s * (x - 0.002), belt - 0.054, -z),
                v(s * (x - 0.002), belt - 0.054, z),
                0.011,
                PAINT,
            );
        }
    }
    let bumper = lower + 0.15;
    // Bumper intake and inset driving lights.
    m.end(v(0., bumper, l + 0.003), x * 1.04, 0.155, BLACK);
    if taxi {
        m.plate(l + 0.014, bumper, true);
    }
    for s in SIDES {
        m.end(v(s * x * 0.70, bumper, l + 0.005), 0.178, 0.136, DARK);
        m.end(v(s * x * 0.70, bumper, l + 0.01), 0.104, 0.065, CHROME);
    }
    let y = sill - 0.086;
    if taxi {
        // Tall bonnet, split vertical grille, squared-off lamp surrounds.
        m.block(v(0., 0.86, l - 0.026), v(1.43, 0.386, 0.092), PAINT);
        m.end(v(0., 0.86, l + 0.024), 0.762, 0.31, BLACK);
        for i in -3..=3 {
            m.end(v(i as f32 * 0.102, 0.86, l + 0.031), 0.044, 0.30, CHROME);
        }
        for s in SIDES {
            m.end(v(s * 0.56, 0.86, l + 0.026), 0.335, 0.253, DARK);
            m.end(v(s * 0.55, 0.869, l + 0.031), 0.244, 0.174, FRONT);
            m.end(v(s * 0.695, 0.869, l + 0.031), 0.052, 0.174, AMBER);
        }
        m.end(v(0., 0.626, l + 0.01), 0.76, 0.087, DARK);
    } else {
        let w = if small { 0.307 } else { 0.42 };
        let bottom = if small { y - 0.09 } else { lower + 0.055 };
        let top = y + 0.065;
        let grille = |y, scale| v(w * scale, y, l + 0.007);
        let lo = grille(bottom, if small { 0.72 } else { 1.21 });
        let hi = grille(top, 1.);
        let reflect = |p: Vec3| p * v(-1., 1., 1.);
        m.face([reflect(lo), lo, hi, reflect(hi)], Vec3::Z, BLACK);
        for i in 0..if small { 2 } else { 6 } {
            let h = top - 0.019 - i as f32 * 0.066;
            let half = lo.lerp(hi, (h - bottom) / (top - bottom)).x;
            m.end(
                v(0., h, l + 0.012),
                half * 1.925,
                if i == 0 { 0.031 } else { 0.017 },
                if i < 2 { CHROME } else { STEEL },
            );
        }
        for s in SIDES {
            let head = |h: f32, d: f32| {
                let a = w - 0.01;
                let b = x - 0.131;
                [
                    v(s * a, y - 0.071 + h, l + d),
                    v(s * b, y - 0.031 + h, l + d),
                    v(s * b, sill + 0.038 - h, l + d - 0.017),
                    v(s * a, y + 0.065 - h, l + d),
                ]
            };
            m.face(head(0., 0.009), Vec3::Z, BLACK);
            m.face(head(0.014, 0.015), Vec3::Z, FRONT);
            m.end(v(s * (x - 0.169), y + 0.003, l + 0.02), 0.052, 0.060, AMBER);
            if m.fine {
                m.bar(
                    v(s * w, top, l + 0.021),
                    v(s * (x - 0.13), sill + 0.039, l + 0.01),
                    0.018,
                    CHROME,
                );
                m.bar(
                    v(s * w, bottom, l + 0.015),
                    v(s * w, top, l + 0.015),
                    0.013,
                    STEEL,
                );
            }
        }
        // The plate sits on top of the lower grille.
        m.plate(l + 0.023, bumper, false);
    }
    let badge = if taxi { 0.86 } else { y };
    m.end(v(0., badge, l + 0.037), 0.105, 0.069, CHROME);
    m.end(v(0., badge, l + 0.041), 0.073, 0.041, DARK);
    // Tailgate, spoiler lip, plate recess and wrap-around lights.
    m.block(
        v(0., top - 0.008, roof_back - 0.057),
        v(rx * 1.97, 0.045, 0.166),
        PAINT,
    );
    m.end(v(0., top - 0.008, roof_back - 0.144), 0.355, 0.025, REAR);
    m.block(
        v(0., sill - 0.047, -l - 0.01),
        v(0.78, 0.044, 0.024),
        if taxi { DARK } else { CHROME },
    );
    m.plate(-l - 0.011, sill - 0.168, taxi);
    for s in SIDES {
        let w = if taxi {
            0.141
        } else if small {
            0.192
        } else {
            0.305
        };
        let h = if taxi {
            0.41
        } else if small {
            0.274
        } else {
            0.204
        };
        let at = |dy, z| v(s * (x - w * 0.5 - 0.055), sill - 0.081 + dy, -l - z);
        m.block(at(0., -0.015), v(w, h, 0.079), solid(0x83151f));
        m.end(at(0.012, 0.028), w * 0.94, h * 0.80, REAR);
        m.end(at(0.008, 0.033), w * 0.98, 0.036, REVERSE);
        m.end(at(-0.04, 0.033), w * 0.91, 0.047, AMBER);
    }
    if m.fine {
        m.end(v(0., sill - 0.043, -l - 0.026), 0.113, 0.06, DARK);
        m.end(v(0., sill - 0.043, -l - 0.029), 0.083, 0.034, CHROME);
        for s in SIDES {
            // Wrap the rear lamps around the back corners.
            let w = if taxi {
                0.18
            } else if small {
                0.09
            } else {
                0.225
            };
            let y = sill - 0.089;
            let a = v(s * (x - 0.127), y, -l - 0.024);
            let b = v(s * (x + 0.008), y, -l + 0.122);
            let corner = v(s * (x - 0.028), y, -l + 0.021);
            let c = b + Vec3::Z * w;
            for (from, to) in [(a, corner), (corner, b), (b, c)] {
                m.panel((from + to) * 0.5, (to - from) * (-s), Vec3::Y * 0.155, REAR);
            }
            m.end(v(s * 0.453, lower + 0.031, -l - 0.006), 0.14, 0.028, REAR);
            if !small && !taxi {
                m.bar(
                    v(s * 0.715, sill + 0.019, -l + 0.012),
                    v(s * 0.717, belt - 0.041, -l + 0.015),
                    0.077,
                    REAR,
                );
                m.bar(
                    v(s * 0.725, belt - 0.041, -l + 0.015),
                    v(s * 0.629, top - 0.13, roof_back - 0.10),
                    0.056,
                    solid(0xb52420),
                );
            }
            if small {
                m.side(v(s * (x + 0.008), sill + 0.039, -1.357), 0.125, 0.09, REAR);
            }
        }
        m.end(v(0., lower + 0.118, -l - 0.005), 1.115, 0.049, DARK);
    }
    if taxi {
        // Luggage basket sits at the level of the shared canvas bundles.
        for s in SIDES {
            for z in [-1.66, -0.52, -0.04] {
                m.block(v(s * 0.70, 1.997, z), v(0.04, 0.216, 0.054), DARK);
                if s > 0. {
                    m.block(v(0., 2.094, z), v(1.46, 0.036, 0.038), STEEL);
                }
            }
            m.block(v(s * 0.70, 2.108, -0.85), v(0.048, 0.045, 1.77), DARK);
        }
        m.block(v(-0.11, 1.09, -2.155), v(0.25, 0.32, 0.17), DARK);
        if m.fine {
            m.block(v(0.462, 0.964, -2.143), v(0.17, 0.054, 0.076), DARK);
        }
        m.block(v(0., 1.997, 0.34), v(0.474, 0.17, 0.158), GOLD);
        m.end(v(0., 1.997, 0.424), 0.46, 0.145, sign(35));
        m.end(v(0.41, 1.39, -2.092), 0.37, 0.119, sign(46));
    }
}
