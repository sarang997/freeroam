use super::*;

pub(super) fn show(ctx: &e::Context, stage: &mut Stage) {
    let t = stage.drive.truck().fuel;
    let at = stage.drive.at();
    let off = stage.drive.cabin.engine == Engine::Off;
    let velocity = stage.drive.velocity();
    let stopped = velocity.x.hypot(velocity.z) < 0.24;
    let Some(flow) = &mut stage.drive.flow else { return };
    let net = &mut flow.fuel;
    let site = stage
        .drive
        .land
        .stations
        .iter()
        .enumerate()
        .find(|(_, a)| (at.x - a.x).abs().max((at.z - a.z).abs()) < 78. && (at.y - a.y).abs() < 8.);
    if site.is_none() && t.litres > 0. {
        return;
    }
    e::Area::new("forecourt".into()).movable(false).anchor(Align2::CENTER_BOTTOM, [0., -105.]).show(ctx, |ui| {
        glass().show(ui, |ui| {
            let Some((id, a)) = site else {
                ui.label(tag("Tank empty    Hold R for roadside assistance and 5 L"));
                return;
            };
            let (u, d) = a.local(at.x, at.z);
            let stock = &net.stock[id];
            let reserve = stock.bins[t.grade as usize];
            let price = t.grade.price();
            let pump = net.nearby.filter(|p| p.0 == id);
            ui.horizontal(|ui| {
                ui.label(tag("SHIKHAR"));
                if let Some((_, lane)) = pump {
                    ui.label(small(&format!("Pump {}", lane + 1)));
                }
                ui.label(small(&format!("{}   Rs {:.2}/L", t.grade.name(), price)));
                ui.label(small(&format!("Stock  {:.0} / {:.0} L", reserve.litres, reserve.capacity)));
            });
            if let Some(s) = net.sale {
                let label = if s.done {
                    "Receipt"
                } else if s.elapsed < 1.8 {
                    "Connecting"
                } else {
                    "Filling"
                };
                ui.label(R::new(format!("{label}    {:.2} L    Rs {:.2}", s.filled, s.filled * price)).monospace().color(MINT));
                if s.done {
                    if s.filled + 0.01 < s.requested {
                        ui.label(small("Station ran dry during this fill."));
                    }
                    ui.horizontal(|ui| {
                        ui.label(small("Press E to restart"));
                        if button(ui, "Another fill", false) {
                            net.request(0.);
                        }
                    });
                } else {
                    ui.horizontal(|ui| {
                        ui.add(e::ProgressBar::new((s.filled / s.requested) as f32).desired_width(188.).fill(MINT));
                        if button(ui, "Stop filling", false) {
                            net.request(0.);
                        }
                    });
                }
                return;
            }
            if t.litres == 0. {
                ui.label(tag("Empty    Hold R for 5 L and recovery"));
            }
            if let Some(order) = stock.order() {
                let status = flow
                    .vehicles
                    .iter()
                    .filter_map(|v| v.service)
                    .find(|s| s.id == id && s.order.is_some())
                    .map_or("requested", |s| if s.elapsed > 0. { "unloading" } else { "on the way" });
                let text = if let Some(load) = stock.outstanding {
                    format!("{} tanker {status}   {:.0} L left", order.name(), load.cargo)
                } else {
                    format!("{} tanker {status}", order.name())
                };
                ui.label(small(&text));
            }
            if pump.is_none() {
                let guide = if d > 1. && u.abs() < 14. {
                    "Line up beside a dispenser inside the white lines"
                } else {
                    "Pull in and stop beside a free pump"
                };
                ui.label(small(guide));
            } else if !off || !stopped {
                ui.label(tag("Stop and press E to switch off the engine"));
            } else if reserve.litres <= 0. {
                ui.label(tag("Out of stock    Press E to leave"));
            } else if t.space() < 0.01 {
                ui.label(tag("Tank full    Press E to leave"));
            } else {
                ui.horizontal(|ui| {
                    for (label, litres) in [("Rs 500", 500. / price), ("10 L", 10.), ("Full tank", t.space())] {
                        if litres <= t.space() && button(ui, label, label == "Full tank") {
                            net.request(litres);
                        }
                    }
                });
            }
        })
    });
}
