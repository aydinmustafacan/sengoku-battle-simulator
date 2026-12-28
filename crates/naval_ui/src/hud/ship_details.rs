//! Details of the first selected ship: state, morale breakdown and orders.
use super::{doing, spirit_color, tiredness, BAD, POOR};
use bevy_egui::egui::{self, Color32, RichText};
use game_core::feedback::CommandFeedback;
use game_ui::uitarget::{track, UiExt};
use naval_core::{Arm, Formation, NavalCommand, ShipId};
use naval_session::{NavalSession, Selection};

/// Returns what to confirm if the player gave an order.
pub fn show(ctx: &egui::Context, session: &mut NavalSession, selection: &Selection, bottom: f32) -> Option<CommandFeedback> {
    let &id = selection.ships.first()?;
    let mut answer = None;
    let title = format!("{}  ", session.battle.ships[id as usize].name);
    egui::Window::new(title)
        .id(egui::Id::new("ship details"))
        .anchor(egui::Align2::LEFT_BOTTOM, [8.0, bottom])
        .resizable(false)
        .collapsible(true)
        .default_width(280.0)
        .show(ctx, |ui| {
            state(ui, session, id);
            let s = &session.battle.ships[id as usize];
            if !session.replay && s.side == session.player && s.active() {
                ui.separator();
                answer = orders(ui, session, &selection.ships, id);
            }
        });
    answer
}

fn state(ui: &mut egui::Ui, session: &NavalSession, id: ShipId) {
    let b = &session.battle;
    let (s, def) = (&b.ships[id as usize], b.def_of(id));
    let kind = if s.flagship { format!("{}, flagship", def.name) } else { def.name.clone() };
    ui.label(RichText::new(format!("{kind} - {}", doing(b, s))).italics());
    if !s.queue.is_empty() {
        ui.label(format!("Orders queued: {}", s.queue.len()));
    }
    let fit = |arm: Arm| b.men[s.men.start as usize..s.men.end as usize].iter().filter(|m| m.fit() && m.arm == arm).count();
    ui.label(format!("Men {}/{}: {} bows, {} guns, {} blades", s.crew, s.crew_max, fit(Arm::Bow), fit(Arm::Gun), fit(Arm::Blade)));
    ui.label(format!("Kills {}   prizes {}", s.kills, s.prizes));
    if s.boarded() {
        let [own, foes] = [s.aboard[s.side as usize], s.aboard[1 - s.side as usize]];
        ui.colored_label(BAD, format!("On her deck: {own} of ours against {foes}"));
    }
    ui.label(format!("Hull {:.0}%   oars {:.0}%   speed {:.1} m/s", s.hull / s.hull_max * 100.0, s.oars * 100.0, s.way.length()));
    ui.label(format!("Rowers {:.0}/{:.0}, {} ({:.0}%)", s.rowers, s.rowers_max, tiredness(s.stamina), s.stamina * 100.0));
    if s.fire > 0.0 {
        ui.colored_label(if s.fire > 0.25 { BAD } else { POOR }, format!("Fire {:.0}%", s.fire * 100.0));
    }
    ui.label(format!("{:.0} m of water, she needs {:.1}", b.sea.depth_at(s.pos), b.deck_of(id).draught));
    ui.separator();
    ui.label(RichText::new(format!("Morale: {} ({:.0})", s.spirit.label(), s.morale)).color(spirit_color(s)).strong());
    for (why, v) in &s.morale_breakdown {
        let color = if *v >= 0.0 { Color32::LIGHT_GREEN } else { Color32::from_rgb(255, 140, 120) };
        ui.label(RichText::new(format!("{v:+5.0}  {why}")).monospace().small().color(color));
    }
}

fn orders(ui: &mut egui::Ui, session: &mut NavalSession, ships: &[ShipId], first: ShipId) -> Option<CommandFeedback> {
    use NavalCommand::*;
    let mut answer = None;
    let s = session.battle.ships[first as usize].clone();
    ui.horizontal_wrapped(|ui| {
        if ui.tbutton("Halt (H)").clicked() {
            answer = session.issue_all(ships.iter().map(|&ship| Halt { ship }), CommandFeedback::Halt);
        }
        if ui.tbutton(if s.row_hard { "Row easy (R)" } else { "Row hard (R)" }).clicked() {
            answer = session.toggle(ships, |s| s.row_hard, |ship, on| SetRowHard { ship, on });
        }
        if ui.tbutton(if s.sail { "Lower sail (T)" } else { "Set sail (T)" }).clicked() {
            answer = session.toggle(ships, |s| s.sail, |ship, on| SetSail { ship, on });
        }
        if ui.tbutton(if s.fire_at_will { "Hold fire (F)" } else { "Fire at will (F)" }).clicked() {
            answer = session.toggle(ships, |s| s.fire_at_will, |ship, on| FireAtWill { ship, on });
        }
        if ui.tbutton(if s.fire_arrows { "Plain arrows (V)" } else { "Fire arrows (V)" }).clicked() {
            answer = session.toggle(ships, |s| s.fire_arrows, |ship, on| FireArrows { ship, on });
        }
        let tied: Vec<ShipId> = ships.iter().copied().filter(|&s| session.battle.grappled(s)).collect();
        if !tied.is_empty() && ui.tbutton("Cut loose (C)").clicked() {
            answer = session.issue_all(tied.into_iter().map(|ship| CutLoose { ship }), CommandFeedback::StanceChanged);
        }
        if s.flagship {
            let ready = s.drum_cooldown <= 0.0;
            let text = if ready { "Drum (G)".to_string() } else { format!("Drum ({:.0}s)", s.drum_cooldown) };
            let drum = ui.add_enabled(ready, egui::Button::new(text)).on_hover_text("Heartens the crews around the flagship.");
            track(&drum, "Drum");
            if drum.clicked() {
                answer = session.issue_all([Drum { ship: first }], CommandFeedback::Rally);
            }
        }
    });
    if ships.len() > 1 {
        let combo = egui::ComboBox::from_label("Formation (L)").selected_text(session.formation.label()).show_ui(ui, |ui| {
            for f in Formation::ALL {
                ui.tselectable_value(&mut session.formation, f, f.label());
            }
        });
        track(&combo.response, "Formation");
    }
    answer
}
