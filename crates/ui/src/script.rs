//! Hindi, as it is painted on kilometre stones.
//!
//! egui sets one letter after another, which breaks Devanagari: some vowels stand before the consonant that they follow,
//! and many consonants join. Names are shaped properly here and painted into small textures, once each.

use crate::theme::hindi_script;
use ab_glyph_rasterizer::{point, Point, Rasterizer};
use egui::emath::GuiRounding;
use egui::{Color32, ColorImage, Context, Painter, Pos2, Rect, TextureHandle, TextureOptions, Vec2};
use rustybuzz::ttf_parser::{GlyphId, OutlineBuilder};
use rustybuzz::{Face, UnicodeBuffer};
use std::collections::HashMap;

/// Towns that a journey can start from, as their boards have them.
const NAMES: &[(&str, &str)] = &[
    ("Ambala", "अंबाला"), ("Banjar", "बंजार"), ("Baralacha La", "बारालाचा दर्रा"), ("Chandigarh", "चंडीगढ़"), ("Chandratal", "चंद्रताल"),
    ("Delhi", "दिल्ली"), ("Dharamshala", "धर्मशाला"), ("Jalori Pass", "जलोड़ी दर्रा"), ("Kalpa", "कल्पा"), ("Kasol", "कसोल"),
    ("Kaza", "काज़ा"), ("Key Monastery", "की गोंपा"), ("Keylong", "केलांग"), ("Kiratpur Sahib", "कीरतपुर साहिब"), ("Kullu", "कुल्लू"),
    ("Kunzum La", "कुंजुम दर्रा"), ("Manali", "मनाली"), ("Mandi", "मंडी"), ("Marhi", "मढ़ी"), ("McLeod Ganj", "मैक्लोडगंज"), ("Nako", "नाको"),
    ("Narkanda", "नारकंडा"), ("Panipat", "पानीपत"), ("Rampur", "रामपुर"), ("Rohtang La", "रोहतांग दर्रा"), ("Shimla", "शिमला"), ("Solan", "सोलन"),
];

/// A name in Hindi, or nothing where it is not known.
pub fn hindi(name: &str) -> Option<&'static str> {
    NAMES.iter().find(|(english, _)| *english == name).map(|(_, hindi)| *hindi)
}

/// Whether a text has letters that egui would set wrongly.
pub fn needs_shaping(text: &str) -> bool {
    text.chars().any(|c| ('\u{0900}'..='\u{097f}').contains(&c))
}

struct Written {
    texture: TextureHandle,
    /// In points, from the start of the line at its base.
    rect: Rect,
    advance: f32,
}

/// Names that were painted before.
#[derive(Default)]
pub struct Scribe {
    written: HashMap<(String, u32), Option<Written>>,
}

impl Scribe {
    fn written(&mut self, ctx: &Context, text: &str, size: f32) -> Option<&Written> {
        let scale = ctx.pixels_per_point();
        let key = (text.to_owned(), (size * scale * 4.0) as u32);
        self.written.entry(key).or_insert_with(|| write(ctx, text, size, scale)).as_ref()
    }

    /// How wide a line will be.
    pub fn width(&mut self, ctx: &Context, text: &str, size: f32) -> f32 {
        self.written(ctx, text, size).map_or(0.0, |w| w.advance)
    }

    /// Writes a line with its base at `at`, and returns how wide it is. Nothing appears without a font for it.
    pub fn line(&mut self, painter: &Painter, at: Pos2, text: &str, size: f32, ink: Color32) -> f32 {
        let Some(w) = self.written(painter.ctx(), text, size) else { return 0.0 };
        let snap = at.round_to_pixels(painter.pixels_per_point());
        painter.image(w.texture.id(), w.rect.translate(snap.to_vec2()), Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), ink);
        w.advance
    }
}

/// Traces outlines into a picture of how much of each pixel is covered.
struct Trace<'a> {
    into: &'a mut Rasterizer,
    scale: f32,
    origin: (f32, f32),
    first: Point,
    last: Point,
}

impl Trace<'_> {
    fn at(&self, x: f32, y: f32) -> Point {
        point(self.origin.0 + x * self.scale, self.origin.1 - y * self.scale)
    }
}

impl OutlineBuilder for Trace<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.first = self.at(x, y);
        self.last = self.first;
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let p = self.at(x, y);
        self.into.draw_line(self.last, p);
        self.last = p;
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (c, p) = (self.at(x1, y1), self.at(x, y));
        self.into.draw_quad(self.last, c, p);
        self.last = p;
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (c, d, p) = (self.at(x1, y1), self.at(x2, y2), self.at(x, y));
        self.into.draw_cubic(self.last, c, d, p);
        self.last = p;
    }

    fn close(&mut self) {
        if self.last != self.first {
            self.into.draw_line(self.last, self.first);
        }
        self.last = self.first;
    }
}

fn write(ctx: &Context, text: &str, size: f32, pixels: f32) -> Option<Written> {
    let script = hindi_script()?;
    let face = Face::from_slice(script.bytes, script.index)?;
    let mut buffer = UnicodeBuffer::new();
    buffer.push_str(text);
    buffer.guess_segment_properties();
    let glyphs = rustybuzz::shape(&face, &[], buffer);
    let scale = size * pixels / face.units_per_em() as f32;
    let advance: i32 = glyphs.glyph_positions().iter().map(|p| p.x_advance).sum();
    // Marks reach above and below the line, and a little past its ends.
    let edge = 2.0 + size * pixels * 0.2;
    let (up, down) = (size * pixels * 1.15, size * pixels * 0.55);
    let (w, h) = ((advance as f32 * scale + edge * 2.0).ceil() as usize, (up + down).ceil() as usize);
    let mut into = Rasterizer::new(w, h);
    let mut pen = 0;
    for (info, p) in glyphs.glyph_infos().iter().zip(glyphs.glyph_positions()) {
        let origin = (edge + (pen + p.x_offset) as f32 * scale, up - p.y_offset as f32 * scale);
        let mut trace = Trace { into: &mut into, scale, origin, first: point(0.0, 0.0), last: point(0.0, 0.0) };
        face.outline_glyph(GlyphId(info.glyph_id as u16), &mut trace);
        pen += p.x_advance;
    }
    let mut image = ColorImage::new([w, h], Color32::TRANSPARENT);
    into.for_each_pixel(|i, cover| image.pixels[i] = Color32::from_white_alpha((cover.clamp(0.0, 1.0) * 255.0) as u8));
    let texture = ctx.load_texture(format!("hindi {text}"), image, TextureOptions::LINEAR);
    let rect = Rect::from_min_size(egui::pos2(-edge, -up) / pixels, Vec2::new(w as f32, h as f32) / pixels);
    Some(Written { texture, rect, advance: advance as f32 * scale / pixels })
}
