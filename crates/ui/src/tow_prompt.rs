//! Who is asking for a winch, who is attached, and which key does what about it.

use crate::hud::prompt;
use crate::model::TowState;
use crate::theme::*;
use egui::{Painter, Pos2, Rect};

/// Why something about a tow happened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TowCode {
    Attached,
    Released,
    Declined,
    Cancelled,
    Unanswered,
    Far,
    Blocked,
    Busy,
    Cooldown,
    Obstructed,
    Stretched,
    Moved,
    Lost,
}

/// What to tell a driver about a tow that they are part of. `mine` says that this driver did it, and `towed` that this
/// truck is the one on the hook. `reach` is the metres that a cable reaches.
pub fn describe_notice(code: TowCode, partner: &str, mine: bool, towed: bool, reach: u32) -> String {
    match code {
        TowCode::Attached => format!("Winch attached to {partner}"),
        TowCode::Released if mine => "You released the winch".into(),
        TowCode::Released => format!("{partner} released the winch"),
        TowCode::Declined if mine => "You declined the winch".into(),
        TowCode::Declined => format!("{partner} declined the winch"),
        TowCode::Cancelled if mine => "You cancelled the request".into(),
        TowCode::Cancelled => format!("{partner} cancelled the request"),
        TowCode::Unanswered if towed => format!("{partner} did not answer"),
        TowCode::Unanswered => format!("The request from {partner} ran out"),
        TowCode::Far => format!("Get within {reach} m of {partner} first"),
        TowCode::Blocked => format!("Something is in the way between you and {partner}"),
        TowCode::Busy => "The winch is already in use".into(),
        // Both are told, but only one of them declined.
        TowCode::Cooldown if towed => format!("{partner} just declined. Give them a moment"),
        TowCode::Cooldown => format!("{partner} asked again, right after you declined"),
        TowCode::Obstructed => "The winch let go because something blocked the cable".into(),
        TowCode::Stretched => "The winch let go because you were too far apart".into(),
        TowCode::Moved => "The winch let go because a truck was recovered".into(),
        TowCode::Lost => format!("{partner} lost connection, so the winch is off"),
    }
}

#[derive(Default)]
pub struct TowPrompt {
    shown: f32,
    last: TowState,
    tension: f32,
}

impl TowPrompt {
    pub fn show(&mut self, painter: &Painter, foot: Pos2, state: &TowState, dt: f32) -> Option<Rect> {
        let on = *state != TowState::None;
        self.shown = ease(self.shown, if on { 1.0 } else { 0.0 }, 10.0, dt);
        if on && self.last != *state {
            self.last.clone_from(state);
        }
        if self.shown < 0.02 {
            return None;
        }
        let mut p = painter.clone();
        p.multiply_opacity(self.shown);
        let (title, keys, share): (String, &[(&str, &str)], Option<f32>) = match &self.last {
            TowState::None => return None,
            TowState::CanBePulled { partner } => (format!("{partner} can pull you out"), &[("G", "Ask to attach a winch")], None),
            TowState::CanPull { partner } => (format!("{partner} is stuck"), &[("G", "Ask to attach a winch")], None),
            TowState::Asked { partner } => (format!("{partner} asks for a winch"), &[("G", "Attach"), ("X", "Decline")], None),
            TowState::Waiting { partner } => (format!("Waiting for {partner} to accept"), &[("X", "Cancel")], None),
            TowState::Attached { partner, length, tension } => {
                self.tension = ease(self.tension, *tension, 12.0, dt);
                (format!("Winch attached to {partner}, {length:.0} m"), &[("X", "Release")], Some(self.tension))
            }
        };
        Some(prompt(&p, foot, Some(&title), keys, share))
    }
}
