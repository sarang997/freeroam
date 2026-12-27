//! Static yard details are baked into the surrounding town mesh. No per-frame props.
use super::*;

impl Inn<'_> {
    pub(super) fn forecourt(&mut self) {
        let stone = paint(Skin::RUBBLE, [152, 144, 127]);
        let cap = paint(Skin::CONCRETE, [184, 178, 163]);
        let soot = paint(Skin::CONCRETE, [63, 60, 54]);
        let ochre = paint(Skin::CONCRETE, [226, 166, 55]);
        let chalk = paint(Skin::CONCRETE, [221, 213, 177]);
        let rows = &self.e.parking_walls;
        for [u, y, v] in Establishment::parking_lamps(rows) {
            let pole = v - 1.25;
            self.m
                .cube([u, y - 1.63, pole], [0.11, 3.64, 0.11], POLE, WALLS);
            self.m
                .cube([u, y + 0.15, pole + 0.6], [0.10, 0.10, 1.3], POLE, OPEN);
            self.m.cube([u, y + 0.10, v], [0.62, 0.12, 0.34], SOOT, ALL);
            self.m.glow = Glow::Dusk;
            self.m.cube(
                [u, y, v],
                [0.54, 0.08, 0.27],
                paint(Skin::METAL, [255, 226, 172]),
                ALL,
            );
            self.m.glow = Glow::None;
        }
        for (i, &[u, y, v, pitch]) in rows.iter().enumerate() {
            let a = u - pitch / 2.;
            let b = u + pitch / 2.;
            let start = i == 0 || a - rows[i - 1][0] > pitch;
            let end = i + 1 == rows.len() || rows[i + 1][0] - b > pitch;
            // Shallow stepped dry stone facing with a pale coping stone.
            self.block(
                [a, b],
                [y - 0.32, y + 0.58],
                [v - 0.21, v + 0.21],
                stone,
                OPEN,
            );
            self.block(
                [a, b],
                [y + 0.58, y + 0.68],
                [v - 0.25, v + 0.25],
                cap,
                OPEN,
            );
            if start || end {
                let x = if start { a + 0.21 } else { b - 0.21 };
                self.block(
                    [x - 0.2, x + 0.2],
                    [y + 0.68, y + 0.97],
                    [v - 0.2, v + 0.2],
                    stone,
                    OPEN,
                );
                self.block(
                    [x - 0.23, x + 0.23],
                    [y + 0.97, y + 1.04],
                    [v - 0.23, v + 0.23],
                    cap,
                    OPEN,
                );
            }
            if !self.near {
                continue;
            }
            // Interrupted paint and sun-faded wheel stops, with room to walk between cars.
            let stop = v + 1.19;
            let h = self.under(u, stop);
            for j in 0..5 {
                let x = u - 0.78 + j as f64 * 0.312;
                self.block(
                    [x, x + 0.312],
                    [h - 0.09, h + 0.13],
                    [stop - 0.09, stop + 0.09],
                    if j % 2 == 0 { ochre } else { soot },
                    OPEN,
                );
            }
            for x in [a, b] {
                if x == a && !start {
                    continue;
                }
                for j in 0..3 {
                    let z = v + 0.55 + j as f64 * 1.92;
                    let len = 1.89 - 0.23 * self.luck(370 + i as i32 * 3 + j);
                    self.stripe(x, z, 0.082, len, chalk);
                }
                self.stripe(x, v + 6.3, 0.46, 0.085, chalk);
            }
            // Dark runoff channel and iron grate along the foot of the wall.
            self.stripe(u, v + 0.32, pitch, 0.21, soot);
            for j in 0..5 {
                self.stripe(u - 0.21 + j as f64 * 0.1, v + 0.29, 0.05, 0.27, POLE);
            }
            if start {
                self.parking_sign(a + 0.22, y, v);
            }
        }
    }

    fn stripe(&mut self, x: f64, z: f64, w: f64, d: f64, look: Paint) {
        let p = |u, v| [u, self.under(u, v) + 0.026, v];
        let (a, b) = (x - w / 2., x + w / 2.);
        self.m.quad(
            [p(a, z + d), p(b, z + d), p(b, z), p(a, z)],
            [0., d, w, 0.],
            look,
        );
    }

    fn parking_sign(&mut self, x: f64, y: f64, z: f64) {
        let white = paint(Skin::METAL, [242, 236, 211]);
        let blue = paint(Skin::METAL, [29, 75, 135]);
        self.m
            .cube([x, y + 1.69, z], [0.065, 1.32, 0.065], POLE, WALLS);
        self.m
            .cube([x, y + 2.34, z], [0.83, 0.93, 0.065], white, ALL);
        self.m
            .cube([x, y + 2.34, z + 0.036], [0.76, 0.86, 0.018], blue, F);
        for (dx, dy, w, h) in [
            (-0.16, 0., 0.105, 0.61),
            (0.04, 0.26, 0.30, 0.09),
            (0.04, -0.035, 0.30, 0.09),
            (0.15, 0.115, 0.10, 0.215),
        ] {
            self.m
                .cube([x + dx, y + 2.34 + dy, z + 0.05], [w, h, 0.01], white, F);
        }
    }
}
