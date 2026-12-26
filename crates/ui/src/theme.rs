//! Colours, letters and the few shapes that everything else is made of.
//!
//! Slate for the panels, snow for what is said, mist for what is said quietly, and marigold for the one thing on each
//! screen that matters now. Marigold is also the cap of the kilometre stones that stand beside every Indian highway.

use egui::epaint::text::{FontInsert, FontPriority, InsertFontFamily};
use egui::{pos2, vec2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Painter, Pos2, Rect, Shadow, Stroke, StrokeKind};
use rustybuzz::ttf_parser;
use std::sync::{Arc, OnceLock};

/// What panels are made of. They let a little of the picture through.
pub const SLATE: Color32 = Color32::from_rgb(17, 23, 25);
pub const SNOW: Color32 = Color32::from_rgb(243, 245, 240);
pub const MIST: Color32 = Color32::from_rgb(172, 183, 180);
pub const MARIGOLD: Color32 = Color32::from_rgb(247, 183, 49);
/// Letters on marigold and on stone.
pub const SOOT: Color32 = Color32::from_rgb(24, 22, 16);
/// White paint on stone.
pub const LIME: Color32 = Color32::from_rgb(236, 236, 228);
/// Paint of the trucks, by slot, as the game has it.
pub const TRUCKS: [Color32; 4] = [Color32::from_rgb(0x23, 0x59, 0x5b), Color32::from_rgb(0x9c, 0x3f, 0x27), Color32::from_rgb(0xc0, 0x8a, 0x2c), Color32::from_rgb(0xb9, 0xb3, 0xa2)];

/// Metres of air between the edge of the window and anything on it, in points.
pub const MARGIN: f32 = 24.0;
pub const RADIUS: f32 = 10.0;

const STRONG: &str = "strong";
const FIGURE: &str = "figure";

/// Running text.
pub fn body(size: f32) -> FontId {
    FontId::proportional(size)
}

/// Names and headings.
pub fn strong(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(STRONG.into()))
}

/// Numbers, keys and names on the map. Narrow, with digits that are all as wide as each other.
pub fn figure(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FIGURE.into()))
}

/// A share of a colour, for lines and fills that let the picture through.
pub fn faint(colour: Color32, share: f32) -> Color32 {
    colour.gamma_multiply(share)
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |p: u8, q: u8| (p as f32 + (q as f32 - p as f32) * t.clamp(0.0, 1.0)).round() as u8;
    Color32::from_rgba_premultiplied(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()), f(a.a(), b.a()))
}

/// A font file that stays in memory for as long as the game runs, because several faces and the shaper read from it.
struct File {
    bytes: &'static [u8],
}

fn open(path: &str) -> Option<File> {
    std::fs::read(path).ok().map(|bytes| File { bytes: Box::leak(bytes.into_boxed_slice()) })
}

/// Number of the face with a PostScript name in a collection.
fn face(file: &File, name: &str) -> Option<u32> {
    let count = ttf_parser::fonts_in_collection(file.bytes).unwrap_or(1);
    (0..count).find(|&i| {
        ttf_parser::Face::parse(file.bytes, i).is_ok_and(|f| f.names().into_iter().any(|n| n.name_id == ttf_parser::name_id::POST_SCRIPT_NAME && n.to_string().is_some_and(|s| s == name)))
    })
}

/// The font that Hindi is written in, if this machine has it.
pub struct Script {
    pub bytes: &'static [u8],
    pub index: u32,
}

struct Library {
    text: Option<File>,
    narrow: Option<File>,
    hindi: Option<Script>,
}

fn library() -> &'static Library {
    static LIBRARY: OnceLock<Library> = OnceLock::new();
    LIBRARY.get_or_init(|| {
        let hindi = open("/System/Library/Fonts/Kohinoor.ttc").and_then(|f| face(&f, "KohinoorDevanagari-Medium").map(|index| Script { bytes: f.bytes, index }));
        Library { text: open("/System/Library/Fonts/Avenir Next.ttc"), narrow: open("/System/Library/Fonts/Avenir Next Condensed.ttc"), hindi }
    })
}

pub fn hindi_script() -> Option<&'static Script> {
    library().hindi.as_ref()
}

/// Loads the letters. Where a file is missing, those that come with egui stand in.
pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let mut families: Vec<(FontFamily, Option<String>)> = Vec::new();
    let Library { text, narrow, hindi } = library();
    let mut add = |family: FontFamily, file: &Option<File>, name: &str| {
        let key = file.as_ref().and_then(|f| face(f, name).map(|index| (f, index))).map(|(f, index)| {
            let mut data = FontData::from_static(f.bytes);
            data.index = index;
            fonts.font_data.insert(name.into(), Arc::new(data));
            name.to_owned()
        });
        families.push((family, key));
    };
    add(FontFamily::Proportional, text, "AvenirNext-Medium");
    add(FontFamily::Name(STRONG.into()), text, "AvenirNext-DemiBold");
    add(FontFamily::Name(FIGURE.into()), narrow, "AvenirNextCondensed-DemiBold");
    let spare = fonts.families[&FontFamily::Proportional].clone();
    for (family, key) in families {
        let mut list: Vec<String> = key.into_iter().collect();
        list.extend(spare.iter().cloned());
        fonts.families.insert(family, list);
    }
    ctx.set_fonts(fonts);
    if let Some(Script { bytes, index }) = hindi {
        let mut data = FontData::from_static(bytes);
        data.index = *index;
        let families = [FontFamily::Proportional, FontFamily::Name(STRONG.into()), FontFamily::Name(FIGURE.into())];
        ctx.add_font(FontInsert::new("hindi", data, families.into_iter().map(|family| InsertFontFamily { family, priority: FontPriority::Lowest }).collect()));
    }
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = vec2(8.0, 6.0);
        style.interaction.selectable_labels = false;
        style.spacing.scroll = egui::style::ScrollStyle { bar_width: 5.0, floating_width: 3.0, ..egui::style::ScrollStyle::floating() };
        let v = &mut style.visuals;
        *v = egui::Visuals::dark();
        v.override_text_color = None;
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, SNOW);
        v.widgets.inactive.fg_stroke = Stroke::new(1.0, SNOW);
        v.selection.bg_fill = faint(MARIGOLD, 0.35);
        v.selection.stroke = Stroke::new(1.0, SNOW);
        v.text_cursor.stroke = Stroke::new(2.0, MARIGOLD);
        v.extreme_bg_color = Color32::TRANSPARENT;
        v.clip_rect_margin = 0.0;
    });
}

/// How solid a panel is. Text stays readable over snow in full sun.
pub const SOLID: f32 = 0.86;

/// The plate behind everything that is read more than a glance at a time.
pub fn panel(painter: &Painter, rect: Rect) {
    panel_with(painter, rect, SOLID, RADIUS);
}

pub fn panel_with(painter: &Painter, rect: Rect, solid: f32, radius: f32) {
    let shadow = Shadow { offset: [0, 4], blur: 22, spread: 0, color: Color32::from_black_alpha(70) };
    painter.add(shadow.as_shape(rect, CornerRadius::same(radius as u8)));
    painter.rect(rect, radius, faint(SLATE, solid), Stroke::new(1.0, faint(SNOW, 0.09)), StrokeKind::Inside);
}

/// Darkens the picture softly behind something that stands on it without a plate.
pub fn shade(painter: &Painter, rect: Rect, strength: f32) {
    // Rings of a rounded blot, dark in the middle and gone at the rim.
    const RINGS: [(f32, f32); 5] = [(0.35, 0.92), (0.55, 0.68), (0.74, 0.36), (0.88, 0.13), (1.0, 0.0)];
    const AROUND: usize = 28;
    let mut mesh = egui::Mesh::default();
    let tone = |share: f32| Color32::from_black_alpha((strength * share * 255.0) as u8);
    let (centre, half) = (rect.center(), rect.size() * 0.5);
    mesh.colored_vertex(centre, tone(1.0));
    for (r, share) in RINGS {
        for k in 0..AROUND {
            let a = k as f32 / AROUND as f32 * std::f32::consts::TAU;
            // Between an ellipse and a rectangle, so that the corners of a line of text are covered as well.
            let (c, s) = (a.cos(), a.sin());
            let square = (c.abs().powf(3.0) + s.abs().powf(3.0)).powf(-1.0 / 3.0);
            mesh.colored_vertex(centre + vec2(c * half.x, s * half.y) * r * square, tone(share));
        }
    }
    let n = AROUND as u32;
    for k in 0..n {
        let next = (k + 1) % n;
        mesh.add_triangle(0, 1 + k, 1 + next);
        for ring in 1..RINGS.len() as u32 {
            let (a, b) = (1 + (ring - 1) * n, 1 + ring * n);
            mesh.add_triangle(a + k, b + k, b + next);
            mesh.add_triangle(a + k, b + next, a + next);
        }
    }
    painter.add(mesh);
}

/// Text straight on the picture, with a thin shadow under it.
pub fn over(painter: &Painter, at: Pos2, anchor: egui::Align2, text: &str, font: FontId, colour: Color32) -> Rect {
    let galley = painter.layout_no_wrap(text.to_owned(), font, colour);
    let rect = anchor.anchor_size(at, galley.size());
    painter.galley_with_override_text_color(rect.min + vec2(0.0, 1.0), galley.clone(), Color32::from_black_alpha(150));
    painter.galley(rect.min, galley, colour);
    rect
}

/// A kilometre stone: a marigold cap, whitewash below it, and the distance painted on.
pub fn milestone(painter: &Painter, rect: Rect, figures: &str) {
    let round = (rect.width() * 0.42) as u8;
    let whole = CornerRadius { nw: round, ne: round, sw: 2, se: 2 };
    let cap = Rect::from_min_max(rect.min, pos2(rect.max.x, rect.min.y + rect.height() * 0.36));
    painter.rect_filled(rect, whole, LIME);
    painter.rect_filled(cap, CornerRadius { nw: round, ne: round, sw: 0, se: 0 }, MARIGOLD);
    let size = rect.height() * if figures.len() > 3 { 0.4 } else { 0.46 };
    let middle = pos2(rect.center().x, (cap.max.y + rect.max.y) * 0.5 + 0.5);
    painter.text(middle, egui::Align2::CENTER_CENTER, figures, figure(size), SOOT);
}

/// The road with two hairpins that the game is named after.
pub fn mark(painter: &Painter, rect: Rect, colour: Color32) {
    let at = |x: f32, y: f32| rect.min + rect.size() * vec2(x, y);
    let mut line: Vec<Pos2> = vec![at(0.08, 0.92), at(0.62, 0.92)];
    let bend = |line: &mut Vec<Pos2>, y: f32, x: f32, side: f32| {
        for k in 0..=10 {
            let a = -std::f32::consts::FRAC_PI_2 + k as f32 / 10.0 * std::f32::consts::PI;
            line.push(at(x + side * a.cos() * 0.21, y - a.sin() * 0.21));
        }
    };
    bend(&mut line, 0.71, 0.7, 1.0);
    bend(&mut line, 0.29, 0.3, -1.0);
    line.push(at(0.92, 0.08));
    painter.line(line, Stroke::new(rect.width() * 0.13, colour));
}

/// Moves a value toward another at a pace that does not depend on the frame rate.
pub fn ease(from: f32, to: f32, rate: f32, dt: f32) -> f32 {
    let next = to + (from - to) * (-rate * dt).exp();
    if (next - to).abs() < 1e-4 { to } else { next }
}

/// Puts the edges of a plate on whole pixels.
pub fn snap(painter: &Painter, rect: Rect) -> Rect {
    use egui::emath::GuiRounding;
    rect.round_to_pixels(painter.pixels_per_point())
}

/// Whole numbers with commas between the thousands.
pub fn thousands(v: i64) -> String {
    let digits = v.unsigned_abs().to_string();
    let mut out = String::with_capacity(digits.len() + 3);
    if v < 0 {
        out.push('-');
    }
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}
