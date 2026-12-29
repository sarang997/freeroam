//! The name of the game over the mountains, and the button that starts it. The menu uses its letters and buttons too.
use super::*;
use crate::opening::Opening;

/// Letters that can be read over a bright sky as well as over a dark slope.
pub(super) fn letters(ui: &e::Ui, middle: e::Pos2, text: &str, size: f32, apart: f32, colour: C) {
    let line = |colour: C| {
        let mut job = e::text::LayoutJob::default();
        job.append(text, 0., e::TextFormat { font_id: e::FontId::proportional(size), extra_letter_spacing: apart, color: colour, ..Default::default() });
        ui.fonts(|f| f.layout_job(job))
    };
    let shade = line(INK.gamma_multiply(0.16 * f32::from(colour.a()) / 255.));
    let corner = middle - shade.size() / 2.;
    let soft = (size * 0.03).max(1.2);
    for k in 0..12 {
        let way = e::Vec2::angled(k as f32 / 12. * std::f32::consts::TAU);
        ui.painter().galley(corner + way * soft + vec2(0., soft * 0.6), shade.clone(), INK);
    }
    ui.painter().galley(corner, line(colour), colour);
}

/// A big round button, golden for what most people want. It lights up and grows a little under the mouse.
pub(super) fn pill(ui: &e::Ui, area: e::Rect, name: &str, golden: bool) -> bool {
    let touch = ui.interact(area, e::Id::new(("pill", name)), e::Sense::click()).on_hover_cursor(e::CursorIcon::PointingHand);
    // Lets a test press it by its name.
    let window = ui.ctx().screen_rect();
    ui.data_mut(|d| {
        d.insert_temp(e::Id::new(name), area);
        d.insert_temp(e::Id::new((name, "window")), window);
    });
    let lit = ui.ctx().animate_bool_with_time(touch.id, touch.hovered(), 0.14);
    let grown = area.expand2(vec2(5., 2.) * lit).expand(if touch.is_pointer_button_down_on() { -2. } else { 0. });
    let round = grown.height() / 2.;
    let mix = |a: C, b: C| a.lerp_to_gamma(b, lit);
    let (fill, edge, ink) = match golden {
        true => (mix(GOLD, C::from_rgb(255, 219, 156)), C::from_white_alpha(90), INK),
        false => (mix(C::from_rgba_unmultiplied(14, 26, 31, 165), C::from_rgba_unmultiplied(58, 84, 91, 225)), mix(C::from_white_alpha(64), C::from_white_alpha(200)), TEXT),
    };
    let paint = ui.painter();
    paint.add(e::Shadow { offset: [0, 4], blur: 18, spread: 0, color: C::from_black_alpha(90) }.as_shape(grown, round));
    paint.rect(grown, round, fill, e::Stroke::new(1.2, edge), e::StrokeKind::Inside);
    // The letters of the font are light, so they are drawn twice for more weight.
    for x in [-0.25, 0.25] {
        paint.text(grown.center() + vec2(x, 0.), Align2::CENTER_CENTER, name, e::FontId::proportional(grown.height() * 0.41), ink);
    }
    touch.clicked()
}

/// True when the button is pressed.
pub(super) fn show(ctx: &e::Context, opening: &Opening) -> bool {
    // Everything has gone before the view gets anywhere.
    let there = 1. - (opening.down() as f32 / 0.05).min(1.);
    if there <= 0. {
        return false;
    }
    let screen = ctx.screen_rect();
    let mut pressed = false;
    e::Area::new("opening".into()).movable(false).interactable(opening.waits()).fixed_pos(screen.min).show(ctx, |ui| {
        ui.set_opacity(there);
        ui.set_clip_rect(screen);
        let size = (screen.width() * 0.075).clamp(34., 120.);
        let at = |down: f32| pos2(screen.center().x, screen.top() + screen.height() * down);
        letters(ui, at(0.17), "FREEROAM", size, size * 0.22, C::WHITE);
        letters(ui, at(0.17) + vec2(0., size * 0.86), "HIMACHAL", size * 0.32, size * 0.17, C::WHITE);
        let place = e::Rect::from_center_size(at(0.80), vec2(200., 54.));
        pressed = pill(ui, place, "Start", true);
        letters(ui, place.center_bottom() + vec2(0., 20.), "or press Enter", 14., 0.4, TEXT);
    });
    pressed
}
