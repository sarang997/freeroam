//! The menu behind Esc, which holds the game still, and the list of keys in it.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Page {
    Menu,
    Controls,
}

type Keys = &'static [(&'static str, &'static str)];

/// Every key that a player needs, in the two columns of the page.
const CONTROLS: [&[(&str, Keys)]; 2] = [
    &[
        ("DRIVING", &[
            ("W  S", "Throttle, brake and reverse"),
            ("A  D", "Steer"),
            ("Space", "Handbrake"),
            ("E", "Start or stop the engine"),
            ("Z", "Low range 4x4, for steep ground"),
            ("R", "Hold to put the truck back on the road"),
            ("T", "Horn"),
        ]),
        ("LAMPS", &[("L", "Headlamps"), ("K", "High beam"), ("<  >", "Indicators"), ("/", "Hazard lamps")]),
        ("CAMERA", &[("Drag", "Look around"), ("Scroll", "Zoom"), ("C", "Change the camera"), ("F", "Free camera, and back to the truck")]),
    ],
    &[
        ("FREE CAMERA", &[("W A S D", "Fly"), ("Q  E", "Down and up"), ("Shift", "Faster"), ("Scroll", "Change the speed"), ("B  R", "Save a view, return to it")]),
        ("PLACES", &[
            ("M", "Map, to start from anywhere"),
            ("1 - 8", "Fly to a town, pass or lake"),
            ("F9", "Next dhaba"),
            ("F10", "Next petrol pump"),
        ]),
        ("GAME", &[
            ("Esc", "Pause, or close what is open"),
            ("F2", "Light and weather"),
            ("[  ]", "Time of day"),
            ("N", "Sound on or off"),
            ("H", "Hide the panels"),
            ("P", "Full HD or 900p"),
            ("F11", "Full screen"),
        ]),
    ],
];

impl Panel {
    /// Whether the game stands still behind the menu.
    pub fn paused(&self) -> bool {
        self.pause.is_some()
    }

    pub(super) fn halt(&mut self) {
        self.flight = None;
        self.pause = Some(Page::Menu);
    }

    /// One step back: from the keys to the menu, and from there to the road.
    pub(super) fn back(&mut self) {
        self.pause = if self.pause == Some(Page::Controls) { Some(Page::Menu) } else { None };
    }

    pub(super) fn menu(&mut self, ctx: &e::Context, stage: &Stage) {
        let Some(page) = self.pause else { return };
        let screen = ctx.screen_rect();
        // It comes in while the view draws back.
        let there = stage.aside().map_or(1., |k| (k as f32 * 2.2).min(1.));
        let id = e::Id::new("pause");
        let (area, frame) = match page {
            Page::Menu => (e::Modal::default_area(id).anchor(Align2::LEFT_CENTER, [(screen.width() * 0.075).max(28.), 0.]), e::Frame::NONE),
            Page::Controls => (e::Modal::default_area(id.with("keys")), glass().corner_radius(18).inner_margin(26)),
        };
        // What lies behind it hears nothing of the mouse.
        e::Modal::new(id).area(area).frame(frame).backdrop_color(C::from_black_alpha((if page == Page::Menu { 26. } else { 90. } * there) as u8)).show(ctx, |ui| {
            ui.set_opacity(there);
            match page {
                Page::Menu => self.choose(ui, screen),
                Page::Controls => self.keys(ui, screen),
            }
        });
    }

    fn choose(&mut self, ui: &mut e::Ui, screen: e::Rect) {
        const WIDE: f32 = 270.;
        const HIGH: f32 = 54.;
        let (all, _) = ui.allocate_exact_size(vec2(WIDE, 290.), e::Sense::hover());
        // The picture is darker on this side only, so that the truck shows on the other.
        let mut shade = e::Mesh::default();
        for (x, dark) in [(screen.left(), 175), (screen.left() + screen.width() * 0.52, 0)] {
            for y in [screen.top(), screen.bottom()] {
                shade.colored_vertex(pos2(x, y), C::from_rgba_unmultiplied(6, 13, 17, dark));
            }
        }
        shade.add_triangle(0, 1, 2);
        shade.add_triangle(1, 2, 3);
        ui.painter().with_clip_rect(screen).add(shade);
        start::letters(ui, pos2(all.center().x, all.top() + 34.), "PAUSED", 50., 11., C::WHITE);
        let place = |n: f32| e::Rect::from_min_size(pos2(all.left(), all.top() + 100. + n * (HIGH + 16.)), vec2(WIDE, HIGH));
        if start::pill(ui, place(0.), "Resume", true) {
            self.pause = None;
        }
        if start::pill(ui, place(1.), "Controls", false) {
            self.pause = Some(Page::Controls);
        }
        start::letters(ui, pos2(all.center().x, place(1.).bottom() + 32.), "Esc to resume", 14., 0.4, TEXT);
    }

    fn keys(&mut self, ui: &mut e::Ui, screen: e::Rect) {
        ui.set_width(700.);
        ui.label(R::new("Controls").size(30.));
        // A small window scrolls.
        let room = (screen.height() - 230.).max(120.);
        e::ScrollArea::vertical().max_height(room).show(ui, |ui| {
            ui.columns(2, |sides| {
                for (ui, groups) in sides.iter_mut().zip(CONTROLS) {
                    for (title, keys) in groups {
                        ui.add_space(6.);
                        ui.label(tag(title));
                        e::Grid::new(*title).num_columns(2).min_col_width(74.).spacing([12., 5.]).show(ui, |ui| {
                            for (key, what) in *keys {
                                ui.label(R::new(*key).monospace().size(13.).color(MINT));
                                ui.label(R::new(*what).size(13.));
                                ui.end_row();
                            }
                        });
                    }
                }
            });
        });
        ui.add_space(12.);
        let (all, _) = ui.allocate_exact_size(vec2(700., 46.), e::Sense::hover());
        let place = |n: f32| e::Rect::from_min_size(all.min + vec2(n * 176., 0.), vec2(160., 46.));
        if start::pill(ui, place(0.), "Resume", true) {
            self.pause = None;
        }
        if start::pill(ui, place(1.), "Back", false) {
            self.back();
        }
    }
}
