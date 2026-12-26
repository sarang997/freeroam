//! Sharing a drive: the card to host or join one, the roster beside the picture, and every message about it.

use crate::cards::{card, dusk, first, heading, notice, Out, INNER};
use crate::icons;
use crate::model::{ExpeditionState, JoinFailure, LobbyPhase, Model, RosterEntry, RunPhase, UiAction};
use crate::theme::*;
use crate::widgets::*;
use crate::Screen;
use egui::{pos2, vec2, Align2, Context, Id, Painter, Rect, Sense};

/// The longest callsign that the server takes.
pub const MAX_CALLSIGN: usize = 16;

struct Refusal {
    title: &'static str,
    detail: &'static str,
    retry: bool,
}

fn refusal(reason: JoinFailure) -> Refusal {
    let say = |title, detail, retry| Refusal { title, detail, retry };
    match reason {
        JoinFailure::Full => say("This drive is full", "All four seats are taken. Ask your friends to tell you when one opens up.", true),
        JoinFailure::Ended => say("This drive has ended", "Everyone left, so the address no longer works. You can start a new drive and invite them back.", false),
        JoinFailure::Invite => say("This address does not work", "Part of it may be missing. Ask for it to be sent again.", false),
        JoinFailure::Version => say("The versions differ", "Your game and the drive are different versions. Update both, then join again.", false),
        JoinFailure::Busy => say("No room for another drive", "The server is running as many drives as it can. Try again in a few minutes.", true),
        JoinFailure::Offline => say("The server is not answering", "Check the address and your connection. You can still practise alone.", true),
    }
}

fn callsign_id() -> Id {
    Id::new("callsign")
}

fn address_id() -> Id {
    Id::new("address")
}

/// Whether the keyboard is writing in one of the fields.
pub fn typing(ctx: &Context) -> bool {
    ctx.memory(|m| m.has_focus(callsign_id()) || m.has_focus(address_id()))
}

#[derive(Default)]
pub struct Lobby {
    pub callsign: String,
    pub address: String,
    /// The last thing that was asked for, to try it again.
    asked: Option<UiAction>,
    before: LobbyPhase,
    /// Whether the player has put the refusal away.
    dismissed: bool,
    roster: Vec<RosterEntry>,
}

impl Lobby {
    /// Notices what changed since the last frame, and says so.
    pub fn watch(&mut self, model: &Model, screen: Screen, out: &mut Out) {
        let phase = &model.lobby.phase;
        if *phase != self.before {
            match (&self.before, phase) {
                (LobbyPhase::Reconnecting { .. }, LobbyPhase::Reconnecting { .. }) => {}
                (LobbyPhase::Reconnecting { .. }, LobbyPhase::Shared { .. }) => out.say = Some("Back in the drive".into()),
                (LobbyPhase::Reconnecting { .. }, LobbyPhase::Solo) => out.say = Some("The connection was lost, so you are driving alone again".into()),
                (LobbyPhase::Shared { .. }, LobbyPhase::Solo) => out.say = Some("You left the drive".into()),
                (_, LobbyPhase::Shared { .. }) if screen == Screen::Friends => out.say = Some("Give the address to your friends".into()),
                _ => {}
            }
            self.dismissed = false;
            self.before.clone_from(phase);
        }
        let roster = &model.lobby.roster;
        if *roster != self.roster {
            if !self.roster.is_empty() && !roster.is_empty() {
                let missing = |all: &[RosterEntry], r: &RosterEntry| !all.iter().any(|q| q.slot == r.slot);
                if let Some(r) = roster.iter().find(|r| missing(&self.roster, r)) {
                    out.say = Some(format!("{} joined", r.callsign));
                } else if let Some(r) = self.roster.iter().find(|r| missing(roster, r)) {
                    out.say = Some(format!("{} left", r.callsign));
                }
            }
            self.roster.clone_from(roster);
        }
    }

    fn ask(&mut self, action: UiAction, out: &mut Out) {
        self.asked = Some(action.clone());
        self.dismissed = false;
        out.act(action);
    }

    pub fn show(&mut self, ctx: &Context, model: &Model, shown: f32, fresh: bool, from: Screen, out: &mut Out) -> Rect {
        dusk(ctx, 0.5 * shown);
        card(ctx, "friends", shown, |ui| {
            let mut back = false;
            heading(ui, "Drive with friends", Some(("Esc", &mut back)));
            if back {
                out.go(from);
            }
            if let LobbyPhase::Shared { address } = &model.lobby.phase {
                say(ui, "Your friends join at", body(14.0), MIST);
                say(ui, address, figure(24.0), SNOW);
                ui.add_space(6.0);
                let copy = Button::new("Copy the address", Kind::Main).width(INNER).show(ui);
                first(ui, &copy, fresh);
                if copy.clicked() {
                    ui.ctx().copy_text(address.clone());
                    out.say = Some("Address copied".into());
                }
                ui.add_space(12.0);
                for r in &model.lobby.roster {
                    let (rect, _) = ui.allocate_exact_size(vec2(INNER, 26.0), Sense::hover());
                    driver(ui.painter(), rect, r, model.lobby.own, "");
                }
                ui.add_space(10.0);
                if Button::new("Leave this drive", Kind::Quiet).width(INNER).show(ui).clicked() {
                    out.act(UiAction::Leave);
                    out.go(Screen::Drive);
                }
                return;
            }
            let busy = model.lobby.phase == LobbyPhase::Connecting;
            say(ui, "Callsign", body(14.0), MIST);
            let name = field(ui, callsign_id(), &mut self.callsign, "Shown over your truck", MAX_CALLSIGN, INNER);
            first(ui, &name, fresh);
            ui.add_space(10.0);
            let host = Button::new(if busy { "Connecting" } else { "Host a drive" }, Kind::Main).enabled(!busy).width(INNER).height(42.0).show(ui);
            if host.clicked() {
                self.ask(UiAction::Host { callsign: self.callsign.trim().to_owned() }, out);
            }
            ui.add_space(12.0);
            rule(ui);
            ui.add_space(10.0);
            say(ui, "Or join one", body(14.0), MIST);
            let mut join = false;
            ui.horizontal(|ui| {
                let line = field(ui, address_id(), &mut self.address, "Address of the drive", 80, INNER - 88.0);
                join |= line.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                join |= Button::new("Join", Kind::Quiet).enabled(!busy && !self.address.trim().is_empty()).width(80.0).height(38.0).show(ui).clicked();
            });
            if join && !busy && !self.address.trim().is_empty() {
                self.ask(UiAction::Join { callsign: self.callsign.trim().to_owned(), address: self.address.trim().to_owned() }, out);
            }
        })
        .1
    }

    /// Whether something about the connection has to be read before anything else.
    pub fn urgent(&self, model: &Model) -> bool {
        match model.lobby.phase {
            LobbyPhase::Reconnecting { .. } => true,
            LobbyPhase::Refused(_) => !self.dismissed,
            _ => false,
        }
    }

    pub fn overlay(&mut self, ctx: &Context, model: &Model, out: &mut Out) -> Option<Rect> {
        if !self.urgent(model) {
            return None;
        }
        match model.lobby.phase {
            LobbyPhase::Reconnecting { seconds } => {
                let detail = format!("Your truck is waiting. Trying again for {seconds} s.");
                let (pressed, rect) = notice(ctx, "reconnecting", "Connection lost", &detail, &[("Drive alone", None)]);
                if pressed.is_some() {
                    out.act(UiAction::Leave);
                }
                Some(rect)
            }
            LobbyPhase::Refused(reason) => {
                let Refusal { title, detail, retry } = refusal(reason);
                let asked = self.asked.clone().filter(|_| retry);
                let buttons: &[(&str, Option<&str>)] = if asked.is_some() { &[("Try again", None), ("Drive alone", None)] } else { &[("Drive alone", None)] };
                let (pressed, rect) = notice(ctx, "refused", title, detail, buttons);
                match (pressed, asked) {
                    (Some(0), Some(action)) => self.ask(action, out),
                    (Some(_), _) => {
                        self.dismissed = true;
                        out.act(UiAction::Leave);
                    }
                    _ => {}
                }
                Some(rect)
            }
            _ => None,
        }
    }
}

/// One line of the roster: paint, callsign, and how the driver stands in the timed run.
fn driver(painter: &Painter, rect: Rect, r: &RosterEntry, own: usize, status: &str) {
    icons::dot(painter, rect.left_center() + vec2(7.0, 0.0), TRUCKS[r.slot % TRUCKS.len()]);
    let mut name = r.callsign.clone();
    if r.slot == own {
        name.push_str(" (you)");
    } else if !r.connected {
        name.push_str(" (reconnecting)");
    }
    painter.text(rect.left_center() + vec2(22.0, 0.0), Align2::LEFT_CENTER, name, body(15.0), SNOW);
    painter.text(rect.right_center(), Align2::RIGHT_CENTER, status, body(13.5), MIST);
}

/// Who else is in the drive, in the upper right corner.
pub fn roster(painter: &Painter, corner: egui::Pos2, model: &Model) -> Option<Rect> {
    let list = &model.lobby.roster;
    if list.is_empty() || !matches!(model.lobby.phase, LobbyPhase::Shared { .. } | LobbyPhase::Reconnecting { .. }) {
        return None;
    }
    let run = &model.expedition;
    let rect = Align2::RIGHT_TOP.anchor_size(corner, vec2(236.0, 16.0 + 25.0 * list.len() as f32));
    panel(painter, rect);
    for (i, r) in list.iter().enumerate() {
        let line = Rect::from_min_size(pos2(rect.min.x + 14.0, rect.min.y + 8.0 + 25.0 * i as f32), vec2(rect.width() - 28.0, 25.0));
        driver(painter, line, r, model.lobby.own, &standing(run, r.slot));
    }
    Some(rect)
}

fn standing(run: &ExpeditionState, slot: usize) -> String {
    if run.phase == RunPhase::Lobby {
        return if run.ready.contains(&slot) { "ready".into() } else { String::new() };
    }
    match run.roster.iter().find(|d| d.slot == slot) {
        None => "helping".into(),
        Some(d) if d.finish.is_some() => "at the top".into(),
        Some(d) => format!("{} of {}", d.checkpoint, run.checkpoints),
    }
}
