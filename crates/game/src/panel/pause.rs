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

    pub(super) fn menu(&mut self, ctx: &e::Context) {
        let Some(page) = self.pause else { return };
        // Its backdrop also keeps the mouse from what lies behind.
        e::Modal::new("pause".into()).frame(glass().inner_margin(22)).backdrop_color(C::from_black_alpha(120)).show(ctx, |ui| match page {
            Page::Menu => {
                ui.set_width(230.);
                ui.vertical_centered_justified(|ui| {
                    ui.label(R::new("Paused").size(24.).strong());
                    ui.add_space(6.);
                    if button(ui, "Resume", true) {
                        self.pause = None;
                    }
                    if button(ui, "Controls", false) {
                        self.pause = Some(Page::Controls);
                    }
                    ui.add_space(2.);
                    ui.label(small("Esc to resume"));
                });
            }
            Page::Controls => {
                ui.set_width(700.);
                ui.label(R::new("Controls").size(24.).strong());
                // A small window scrolls.
                let room = (ctx.screen_rect().height() - 190.).max(120.);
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
                ui.add_space(6.);
                ui.horizontal(|ui| {
                    if button(ui, "Back   Esc", false) {
                        self.back();
                    }
                    if button(ui, "Resume", true) {
                        self.pause = None;
                    }
                });
            }
        });
    }
}
