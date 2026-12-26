//! A small drawing surface for boards, on top of Core Graphics and Core Text. Colours are sRGB and y runs down.
use core_foundation::attributed_string::CFMutableAttributedString;
use core_foundation::base::{CFRange, TCFType};
use core_foundation::string::CFString;
use core_graphics::base::kCGImageAlphaPremultipliedLast;
use core_graphics::color_space::{kCGColorSpaceSRGB, CGColorSpace};
use core_graphics::context::{CGContext, CGLineCap, CGLineJoin};
use core_graphics::geometry::{CGAffineTransform, CGPoint, CGRect, CGSize};
use core_text::font::{new_from_name, CTFont};
use core_text::line::CTLine;
use core_text::string_attributes::{kCTFontAttributeName, kCTForegroundColorFromContextAttributeName};
use std::cell::RefCell;
use std::collections::HashMap;

pub type Colour = [u8; 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Centre,
    Right,
}

/// How heavy letters are. Boards on roads use the last two.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Weight {
    Medium,
    Bold,
    Heavy,
}

thread_local! {
    /// Fonts are slow to find, and each thread keeps its own.
    static FONTS: RefCell<HashMap<(bool, Weight), CTFont>> = RefCell::default();
}

const LATIN: [&str; 3] = ["HelveticaNeue-Medium", "HelveticaNeue-Bold", "HelveticaNeue-Bold"];
const HINDI: [&str; 3] = ["KohinoorDevanagari-Medium", "KohinoorDevanagari-Semibold", "KohinoorDevanagari-Bold"];

fn font(hindi: bool, weight: Weight, size: f64) -> CTFont {
    FONTS.with_borrow_mut(|fonts| {
        let base = fonts.entry((hindi, weight)).or_insert_with(|| {
            let names = if hindi { HINDI } else { LATIN };
            // Every Mac has Helvetica, and Core Text itself finds letters that a font lacks.
            new_from_name(names[weight as usize], 100.).or_else(|()| new_from_name("Helvetica-Bold", 100.)).expect("no font for boards")
        });
        base.clone_with_font_size(size)
    })
}

fn is_hindi(c: char) -> bool {
    ('\u{900}'..='\u{97f}').contains(&c) || c == '\u{200d}' || c == '\u{200c}'
}

pub struct Canvas {
    context: CGContext,
    pub width: usize,
    pub height: usize,
}

impl Canvas {
    pub fn new(width: usize, height: usize) -> Self {
        // SAFETY: the name is a constant of the system.
        let space = CGColorSpace::create_with_name(unsafe { kCGColorSpaceSRGB }).expect("sRGB is always there");
        let context = CGContext::create_bitmap_context(None, width, height, 8, width * 4, &space, kCGImageAlphaPremultipliedLast);
        context.set_should_antialias(true);
        context.set_allows_font_smoothing(false);
        context.set_should_smooth_fonts(false);
        // Subpixel positions keep the gaps between letters even.
        context.set_allows_font_subpixel_positioning(true);
        context.set_should_subpixel_position_fonts(true);
        context.translate(0., height as f64);
        context.scale(1., -1.);
        context.set_line_join(CGLineJoin::CGLineJoinRound);
        context.set_line_cap(CGLineCap::CGLineCapRound);
        Self { context, width, height }
    }

    pub fn save(&self) {
        self.context.save();
    }
    pub fn restore(&self) {
        self.context.restore();
    }
    pub fn translate(&self, x: f64, y: f64) {
        self.context.translate(x, y);
    }
    pub fn scale(&self, x: f64, y: f64) {
        self.context.scale(x, y);
    }
    pub fn clip(&self, x: f64, y: f64, w: f64, h: f64) {
        self.context.clip_to_rect(rect(x, y, w, h));
    }

    /// Colour of whatever is filled or drawn next.
    pub fn ink(&self, [r, g, b]: Colour) {
        let [r, g, b] = [r, g, b].map(|v| v as f64 / 255.);
        self.context.set_rgb_fill_color(r, g, b, 1.);
        self.context.set_rgb_stroke_color(r, g, b, 1.);
    }
    pub fn line_width(&self, w: f64) {
        self.context.set_line_width(w);
    }
    pub fn butt(&self, flat: bool) {
        self.context.set_line_cap(if flat { CGLineCap::CGLineCapButt } else { CGLineCap::CGLineCapRound });
    }

    pub fn fill_rect(&self, x: f64, y: f64, w: f64, h: f64) {
        self.context.fill_rect(rect(x, y, w, h));
    }

    pub fn begin(&self) {
        self.context.begin_path();
    }
    pub fn move_to(&self, x: f64, y: f64) {
        self.context.move_to_point(x, y);
    }
    pub fn line_to(&self, x: f64, y: f64) {
        self.context.add_line_to_point(x, y);
    }
    pub fn curve_to(&self, a: [f64; 2], b: [f64; 2], to: [f64; 2]) {
        self.context.add_curve_to_point(a[0], a[1], b[0], b[1], to[0], to[1]);
    }
    pub fn close(&self) {
        self.context.close_path();
    }
    pub fn fill(&self) {
        self.context.fill_path();
    }
    pub fn stroke(&self) {
        self.context.stroke_path();
    }

    /// Goes on along a circle, clockwise as seen on the board where `to` is more than `from`. Angles start from +x.
    pub fn arc(&self, x: f64, y: f64, r: f64, from: f64, to: f64) {
        const STEPS: usize = 48;
        for k in 0..=STEPS {
            let (sn, cs) = (from + (to - from) * k as f64 / STEPS as f64).sin_cos();
            self.line_to(x + cs * r, y + sn * r);
        }
    }

    pub fn circle(&self, x: f64, y: f64, r: f64) {
        self.begin();
        self.move_to(x + r, y);
        self.arc(x, y, r, 0., std::f64::consts::TAU);
        self.close();
    }

    pub fn round_rect(&self, x: f64, y: f64, w: f64, h: f64, r: f64) {
        use std::f64::consts::{FRAC_PI_2, PI};
        let r = r.min(w / 2.).min(h / 2.);
        self.begin();
        self.move_to(x + r, y);
        self.arc(x + w - r, y + r, r, -FRAC_PI_2, 0.);
        self.arc(x + w - r, y + h - r, r, 0., FRAC_PI_2);
        self.arc(x + r, y + h - r, r, FRAC_PI_2, PI);
        self.arc(x + r, y + r, r, PI, PI + FRAC_PI_2);
        self.close();
    }

    /// Words of a given height on the line at `y`, made smaller where they would grow wider than `most`. Returns their width.
    pub fn text(&self, words: &str, [x, y]: [f64; 2], size: f64, most: f64, align: Align, weight: Weight) -> f64 {
        if words.is_empty() {
            return 0.;
        }
        let mut line = shaped(words, size, weight);
        let mut width = line.get_typographic_bounds().width;
        if width > most {
            line = shaped(words, size * most / width, weight);
            width = line.get_typographic_bounds().width;
        }
        let left = match align {
            Align::Left => x,
            Align::Centre => x - width / 2.,
            Align::Right => x - width,
        };
        self.context.set_text_matrix(&CGAffineTransform::new(1., 0., 0., -1., 0., 0.));
        self.context.set_text_position(left, y);
        line.draw(&self.context);
        width.min(most)
    }

    /// Red, green, blue and alpha, row by row from the top. Colours are not multiplied by alpha.
    pub fn texels(&mut self) -> Vec<u8> {
        let row = self.context.bytes_per_row();
        let (width, height) = (self.width, self.height);
        let data = self.context.data();
        let mut out = Vec::with_capacity(width * height * 4);
        for y in 0..height {
            out.extend_from_slice(&data[y * row..y * row + width * 4]);
        }
        for t in out.chunks_exact_mut(4) {
            let a = t[3] as u32;
            if a > 0 && a < 255 {
                for v in &mut t[..3] {
                    *v = ((*v as u32 * 255 + a / 2) / a).min(255) as u8;
                }
            }
        }
        out
    }
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> CGRect {
    CGRect::new(&CGPoint::new(x, y), &CGSize::new(w, h))
}

/// Sets words in one line. Hindi and Latin letters each get a font of their own, so that both have the same weight.
fn shaped(words: &str, size: f64, weight: Weight) -> CTLine {
    let mut text = CFMutableAttributedString::new();
    text.replace_str(&CFString::new(words), CFRange::init(0, 0));
    let (latin, hindi) = (font(false, weight, size), font(true, weight, size));
    // Core Foundation counts in UTF-16.
    let mut from = 0;
    let mut run = 0;
    let mut now = None;
    let mut set = |from: isize, run: isize, is: Option<bool>| {
        if run > 0 {
            // SAFETY: the names are constants of the system.
            unsafe {
                text.set_attribute(CFRange::init(from, run), kCTFontAttributeName, if is == Some(true) { &hindi } else { &latin });
                text.set_attribute(CFRange::init(from, run), kCTForegroundColorFromContextAttributeName, &core_foundation::boolean::CFBoolean::true_value());
            }
        }
    };
    for c in words.chars() {
        // Spaces belong to whatever comes before them.
        let is = if c == ' ' { now.unwrap_or(false) } else { is_hindi(c) };
        if now.is_some_and(|n| n != is) {
            set(from, run, now);
            (from, run) = (from + run, 0);
        }
        now = Some(is);
        run += c.len_utf16() as isize;
    }
    set(from, run, now);
    CTLine::new_with_attributed_string(text.as_concrete_TypeRef() as _)
}
