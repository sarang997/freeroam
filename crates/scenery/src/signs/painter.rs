//! Paints what the boards show, in English and Hindi.
use super::canvas::{Align, Canvas, Colour, Weight};
use super::hindi::hindi;
use crate::mesh::Picture;
use world::{Sign, SignLook, SignMark, SignTone};

const INK: Colour = [21, 22, 26];
const RED: Colour = [196, 22, 28];
const WHITE: Colour = [255, 255, 255];
const PAPER: Colour = [246, 244, 236];

/// Colours of the boards, as they are painted.
pub const fn tone_of(tone: SignTone) -> Colour {
    match tone {
        SignTone::Green => [11, 107, 60],
        SignTone::Blue => [18, 73, 154],
        SignTone::White => [236, 234, 226],
        SignTone::Yellow => [244, 189, 22],
        SignTone::Orange => [232, 116, 28],
    }
}

/// Whether a sign is cut to a shape instead of being a plain board.
pub const fn is_cut(look: SignLook) -> bool {
    matches!(look, SignLook::Warning | SignLook::Limit)
}

/// Pixels of the picture for a sign. Whoever drives past sees a board about as large as this on a Full HD screen. Widths
/// are whole sixteens, so that smaller copies stay sharp at their edges.
pub fn size_of(sign: &Sign) -> (usize, usize) {
    let tall = if sign.look == SignLook::Stone || is_cut(sign.look) {
        192
    } else if sign.tall > 2.2 {
        320
    } else {
        256
    };
    let wide = (tall as f64 * sign.wide / sign.tall / 16.).round().max(4.) as usize * 16;
    (wide.min(1024), tall)
}

/// Paints a sign. Safe on any thread.
pub fn paint(sign: &Sign) -> Picture {
    let (width, height) = size_of(sign);
    let mut p = Painter { c: Canvas::new(width, height), wide: 100. * sign.wide / sign.tall };
    // Everything is measured in hundredths of the height of the board.
    p.c.scale(width as f64 / p.wide, height as f64 / 100.);
    match sign.look {
        SignLook::Route => p.route(sign),
        SignLook::Place => p.place(sign),
        SignLook::Summit => p.summit(sign),
        SignLook::Stone => p.stone(sign),
        SignLook::Tunnel => p.tunnel(sign),
        SignLook::Notice => p.notice(sign),
        SignLook::Hairpin => p.hairpin(sign),
        SignLook::Warning => p.warning(sign),
        SignLook::Limit => p.limit(sign),
    }
    let mut texels = p.c.texels();
    weather(&mut texels, width, sign);
    Picture { width: width as u32, height: height as u32, layers: 1, srgb: true, texels }
}

/// Dust, faded paint and a little rust where the bolts are. No two boards are alike, and all of them can be read.
fn weather(texels: &mut [u8], width: usize, sign: &Sign) {
    let height = texels.len() / 4 / width;
    let seed = sign.key.bytes().fold(7_i32, |h, b| h.wrapping_mul(31).wrapping_add(b as i32));
    let old = if sign.look == SignLook::Stone { 1.6 } else { 0.45 + world::hash2(seed, 1, 931) * 0.55 };
    let k = 6. / height as f64;
    for (n, t) in texels.chunks_exact_mut(4).enumerate() {
        let (x, y) = ((n % width) as f64 * k, (n / width) as f64 * k);
        let cloud = world::value_noise(x * 0.8, y * 0.8, seed) * 0.6 + world::value_noise(x * 3.1, y * 3.1, seed + 1) * 0.4;
        let run = world::value_noise(x * 9., y * 0.5, seed + 2);
        let grain = world::hash2(n as i32, 5, seed);
        // Dust gathers low on the board, and rain draws it out in streaks.
        let dust = (((cloud - 0.45) * 0.5).max(0.) + ((run - 0.62) * 0.5).max(0.) + (y / 6. - 0.8).max(0.) * 0.35) * old;
        for (v, d) in t.iter_mut().zip([150., 138., 118.]) {
            let c = *v as f64 * (0.975 + grain * 0.04);
            *v = (c + (d - c) * dust.min(0.5)).clamp(0., 255.) as u8;
        }
    }
}

struct Painter {
    c: Canvas,
    wide: f64,
}

impl Painter {
    #[allow(clippy::too_many_arguments)]
    fn text(&self, words: &str, x: f64, y: f64, size: f64, most: f64, ink: Colour, align: Align, weight: Weight) -> f64 {
        self.c.ink(ink);
        self.c.text(words, [x, y], size, most, align, weight)
    }

    /// Words in the middle of the board.
    fn middle(&self, words: &str, y: f64, size: f64, most: f64, ink: Colour, weight: Weight) {
        self.text(words, self.wide / 2., y, size, most, ink, Align::Centre, weight);
    }

    fn board(&self, tone: SignTone, line: Colour, thick: f64) {
        self.c.ink(tone_of(tone));
        self.c.fill_rect(0., 0., self.wide, 100.);
        self.c.ink(line);
        self.c.line_width(thick);
        self.c.round_rect(2.8, 2.8, self.wide - 5.6, 94.4, 5.);
        self.c.stroke();
    }

    /// An arrow around (x, y), turned by eighths to the left. Turns keep a stem that comes from below.
    fn arrow(&self, x: f64, y: f64, size: f64, eighths: i32, ink: Colour) {
        let c = &self.c;
        let (sn, cs) = (eighths as f64 * std::f64::consts::FRAC_PI_4).sin_cos();
        let reach = size * 0.48;
        let (cx, cy) = if eighths == 0 { (x, y) } else { (x + sn * reach * 0.32, y + reach * 0.12) };
        // Left of the reader is a smaller x.
        let (tx, ty) = (cx - sn * reach, cy - cs * reach);
        c.ink(ink);
        c.line_width(size * 0.17);
        c.butt(true);
        c.begin();
        c.move_to(cx, y + reach);
        c.line_to(cx, cy);
        c.line_to(tx + sn * size * 0.12, ty + cs * size * 0.12);
        c.stroke();
        c.butt(false);
        let (px, py) = (cs * size * 0.27, -sn * size * 0.27);
        c.begin();
        c.move_to(tx - sn * size * 0.13, ty - cs * size * 0.13);
        c.line_to(tx + sn * size * 0.26 + px, ty + cs * size * 0.26 + py);
        c.line_to(tx + sn * size * 0.26 - px, ty + cs * size * 0.26 - py);
        c.close();
        c.fill();
    }

    fn route(&self, Sign { tone, rows, .. }: &Sign) {
        let ink = if *tone == SignTone::White { INK } else { WHITE };
        self.board(*tone, ink, 1.7);
        let wide = self.wide;
        let high = (88. / rows.len() as f64).min(40.);
        let top = (100. - high * rows.len() as f64) / 2.;
        let size = high * 0.68;
        for (n, row) in rows.iter().enumerate() {
            let y = top + high * (n as f64 + 0.5);
            let (mut from, mut to) = (8., wide - 8.);
            if let Some(arrow) = row.arrow {
                let room = (size * 1.05).min(26.);
                let right = arrow < 0;
                self.arrow(if right { to - room / 2. } else { from + room / 2. }, y, room, arrow, ink);
                if right {
                    to -= room + 5.;
                } else {
                    from += room + 5.;
                }
            }
            if let Some(km) = row.km {
                to -= self.text(&number(km), to, y + size * 0.36, size, wide * 0.3, ink, Align::Right, Weight::Bold) + 6.;
            }
            let other = if rows.len() < 3 { hindi(&row.text) } else { "" };
            let pair = !other.is_empty();
            self.text(&row.text, from, y + size * if pair { 0.18 } else { 0.36 }, if pair { size * 0.86 } else { size }, to - from, ink, Align::Left, Weight::Bold);
            self.text(other, from, y + size * 0.62, size * 0.42, to - from, ink, Align::Left, Weight::Medium);
            if n > 0 && rows[n - 1].arrow != row.arrow {
                self.c.ink(ink);
                self.c.fill_rect(6., top + high * n as f64 - 0.5, wide - 12., 0.9);
            }
        }
    }

    fn place(&self, Sign { tone, rows, number, .. }: &Sign) {
        let ink = if *tone == SignTone::White { INK } else { WHITE };
        self.board(*tone, ink, 1.7);
        let most = self.wide - 18.;
        let name = &rows[0].text;
        let other = hindi(name);
        let pair = !other.is_empty();
        self.middle(other, 37., 31., most, ink, Weight::Bold);
        self.middle(name, if pair { 70. } else { 56. }, if pair { 33. } else { 42. }, most, ink, Weight::Bold);
        self.middle(&format!("ऊँचाई  {} m", metres(*number)), 90., 14., most, ink, Weight::Medium);
    }

    fn summit(&self, Sign { tone, rows, number, .. }: &Sign) {
        self.board(*tone, INK, 2.4);
        let most = self.wide - 16.;
        let name = &rows[0].text;
        self.middle(name, 35., 29., most, INK, Weight::Heavy);
        self.middle(hindi(name), 60., 21., most, INK, Weight::Bold);
        let feet = world::js_round(*number as f64 * 3.28084) as i32;
        self.middle(&format!("{} m  ·  {} ft", metres(*number), metres(feet)), 87., 20., most, INK, Weight::Bold);
    }

    fn stone(&self, Sign { tone, rows, number, .. }: &Sign) {
        let wide = self.wide;
        self.c.ink([239, 237, 228]);
        self.c.fill_rect(0., 0., wide, 100.);
        self.c.ink(tone_of(*tone));
        self.c.fill_rect(0., 0., wide, 38.);
        let ink = if *tone == SignTone::Green { WHITE } else { INK };
        self.middle(&number.to_string(), 31., 21., wide - 20., ink, Weight::Bold);
        let row = &rows[0];
        let other = hindi(&row.text);
        self.middle(if other.is_empty() { &row.text } else { other }, 54., 13., wide - 8., INK, Weight::Bold);
        self.middle(&row.text, 67., 12.5, wide - 8., INK, Weight::Bold);
        self.middle(&self::number(row.km.unwrap_or(0.)), 94., 28., wide - 10., INK, Weight::Heavy);
    }

    fn tunnel(&self, Sign { tone, rows, .. }: &Sign) {
        self.board(*tone, WHITE, 1.7);
        let c = &self.c;
        c.ink(WHITE);
        c.round_rect(9., 22., 50., 56., 5.);
        c.fill();
        c.ink(tone_of(*tone));
        c.begin();
        c.move_to(17., 50.);
        c.arc(34., 50., 17., std::f64::consts::PI, std::f64::consts::TAU);
        c.line_to(51., 72.);
        c.line_to(17., 72.);
        c.fill();
        c.ink(WHITE);
        c.begin();
        for (k, [x, y]) in [[33., 50.], [35., 50.], [39., 72.], [29., 72.]].into_iter().enumerate() {
            if k == 0 { c.move_to(x, y) } else { c.line_to(x, y) }
        }
        c.fill();
        let row = &rows[0];
        let km = row.km.unwrap_or(0.);
        let long = if km < 1. { format!("Length {} m", world::js_round(km * 1000.)) } else { format!("Length {} km", number(km)) };
        let most = self.wide - 75.;
        self.text(&row.text, 67., 38., 23., most, WHITE, Align::Left, Weight::Bold);
        self.text(&long, 67., 62., 18., most, WHITE, Align::Left, Weight::Medium);
        self.text("बत्ती जलाएँ · Lamps on", 67., 83., 13.5, most, WHITE, Align::Left, Weight::Medium);
    }

    fn notice(&self, Sign { tone, rows, mark, .. }: &Sign) {
        self.board(*tone, INK, 2.4);
        let most = self.wide - 16.;
        let first = &rows[0].text;
        let other = hindi(first);
        if *mark == SignMark::Horn {
            self.middle(other, 45., 34., most, INK, Weight::Bold);
            self.middle(first, 82., 30., most, INK, Weight::Heavy);
        } else if !other.is_empty() {
            self.middle(other, 33., 21., most, INK, Weight::Bold);
            self.middle(first, 62., 27., most, INK, Weight::Heavy);
            self.middle(rows.get(1).map_or("", |r| &r.text), 86., 17., most, INK, Weight::Medium);
        } else {
            for (n, row) in rows.iter().enumerate() {
                self.middle(&row.text, 43. + n as f64 * 35., 25., most - 2., INK, Weight::Heavy);
            }
        }
    }

    fn hairpin(&self, Sign { tone, rows, mark, .. }: &Sign) {
        self.board(*tone, INK, 3.);
        let c = &self.c;
        let numbered = !rows.is_empty();
        let (middle, size) = (self.wide / 2., if numbered { 0.62 } else { 0.86 });
        let way = if *mark == SignMark::Left { 1. } else { -1. };
        let at = |x: f64, y: f64| [middle + x * way * size, if numbered { 6. } else { 8. } + y * size];
        let go = |[x, y]: [f64; 2], first: bool| if first { c.move_to(x, y) } else { c.line_to(x, y) };
        c.ink(INK);
        c.line_width(12. * size);
        c.butt(true);
        c.begin();
        go(at(20., 90.), true);
        go(at(20., 36.), false);
        c.curve_to(at(20., 0.), at(-20., 0.), at(-20., 36.));
        go(at(-20., 56.), false);
        c.stroke();
        c.butt(false);
        c.begin();
        go(at(-20., 84.), true);
        go(at(-37., 54.), false);
        go(at(-3., 54.), false);
        c.fill();
        if numbered {
            self.middle(&rows[0].text, 91., 26., self.wide - 12., INK, Weight::Heavy);
        }
    }

    fn warning(&self, Sign { mark, number, .. }: &Sign) {
        let (c, wide) = (&self.c, self.wide);
        let x = wide / 2.;
        // The metal is cut to a triangle, so its colour may go on beyond the edge.
        c.ink(RED);
        c.fill_rect(0., 0., wide, 100.);
        let inset = 7.6;
        c.ink(PAPER);
        c.line_width(3.);
        c.begin();
        c.move_to(x, 5. + inset * 2. + 2.);
        c.line_to(wide - 4. - inset * 1.72 - 2., 94. - inset - 1.);
        c.line_to(4. + inset * 1.72 + 2., 94. - inset - 1.);
        c.close();
        c.fill();
        c.begin();
        c.move_to(x, 5. + inset * 2. + 2.);
        c.line_to(wide - 4. - inset * 1.72 - 2., 94. - inset - 1.);
        c.line_to(4. + inset * 1.72 + 2., 94. - inset - 1.);
        c.close();
        c.stroke();
        c.ink(INK);
        self.symbol(*mark, x, *number);
    }

    /// Pictures in the middle of a triangle, whose floor is at 80 and whose tip is above (x, 28).
    fn symbol(&self, mark: SignMark, x: f64, number: i32) {
        let c = &self.c;
        let trace = |points: &[[f64; 2]]| {
            c.begin();
            for (n, [px, py]) in points.iter().enumerate() {
                if n == 0 { c.move_to(x + px, *py) } else { c.line_to(x + px, *py) }
            }
        };
        let area = |points: &[[f64; 2]]| {
            trace(points);
            c.fill();
        };
        let line = |points: &[[f64; 2]]| {
            trace(points);
            c.stroke();
        };
        let spot = |px: f64, py: f64, r: f64| {
            c.circle(x + px, py, r);
            c.fill();
        };
        match mark {
            SignMark::Left | SignMark::Right => {
                let s = if mark == SignMark::Left { 1. } else { -1. };
                c.line_width(6.5);
                c.butt(true);
                line(&[[8. * s, 79.], [8. * s, 60.], [-3. * s, 51.]]);
                c.butt(false);
                area(&[[-14. * s, 42.], [2. * s, 43.5], [-8. * s, 57.]]);
            }
            SignMark::SteepUp | SignMark::SteepDown => {
                let s = if mark == SignMark::SteepUp { 1. } else { -1. };
                area(&[[-24. * s, 79.], [24. * s, 79.], [24. * s, 60.]]);
                self.middle(&format!("{number}%"), 60., 15., 30., INK, Weight::Heavy);
            }
            SignMark::Rocks => {
                area(&[[-24., 79.], [-24., 58.], [-15., 56.], [-11., 66.], [-4., 69.], [2., 79.]]);
                for [px, py, r] in [[2., 50., 4.], [9., 62., 5.], [16., 74., 4.4], [-5., 57., 2.8]] {
                    spot(px, py, r);
                }
            }
            SignMark::Bridge => {
                c.line_width(4.5);
                for s in [1., -1.] {
                    line(&[[14. * s, 80.], [6. * s, 71.], [6. * s, 56.], [12. * s, 48.]]);
                }
            }
            SignMark::School => {
                for [px, k] in [[-8., 1.], [9., 0.86]] {
                    spot(px, 80. - 31. * k, 4.4 * k);
                    area(&[[px - 5. * k, 80. - 25. * k], [px + 5. * k, 80. - 25. * k], [px + 7. * k, 80. - 11. * k], [px - 7. * k, 80. - 11. * k]]);
                    c.line_width(3. * k);
                    line(&[[px - 3. * k, 80. - 11. * k], [px - 4. * k, 79.]]);
                    line(&[[px + 3. * k, 80. - 11. * k], [px + 5. * k, 79.]]);
                    line(&[[px - 5. * k, 80. - 23. * k], [px - 9. * k, 80. - 15. * k]]);
                    line(&[[px + 5. * k, 80. - 23. * k], [px + 9. * k, 80. - 16. * k]]);
                }
            }
            SignMark::Cattle => {
                area(&[[-19., 57.], [12., 56.], [16., 50.], [15., 46.], [18., 50.], [21., 50.], [24., 46.], [23., 52.], [25., 57.], [22., 60.], [16., 62.], [13., 69.], [2., 70.], [-1., 72.], [-6., 72.], [-7., 69.], [-17., 69.]]);
                c.line_width(3.2);
                for px in [-15., -10., 7., 11.] {
                    line(&[[px, 67.], [px, 79.]]);
                }
                c.line_width(1.8);
                line(&[[-19., 58.], [-22., 70.]]);
            }
            _ => {}
        }
    }

    fn limit(&self, Sign { number, .. }: &Sign) {
        let (c, x) = (&self.c, self.wide / 2.);
        c.ink(RED);
        c.fill_rect(0., 0., self.wide, 100.);
        c.ink(PAPER);
        c.circle(x, 50., 36.5);
        c.fill();
        self.middle(&number.to_string(), 66., 45., 58., INK, Weight::Heavy);
    }
}

/// A number as JavaScript writes it: whole where it is whole.
fn number(v: f64) -> String {
    format!("{v}")
}

/// 3978 as "3,978".
fn metres(v: i32) -> String {
    let digits = v.to_string();
    let mut out = String::new();
    for (n, d) in digits.chars().enumerate() {
        if n > 0 && (digits.len() - n) % 3 == 0 {
            out.push(',');
        }
        out.push(d);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_thousands_with_a_comma() {
        assert_eq!(metres(3978), "3,978");
        assert_eq!(metres(415), "415");
        assert_eq!(metres(13050), "13,050");
        assert_eq!(number(12.), "12");
        assert_eq!(number(8.8), "8.8");
    }
}
