//! Bottom strip: one card per unit; click selects, double-click looks there.
use super::{c32, fatigue_label, View};
use crate::theme::{icon, Icons, GOLD, PARCHMENT, WELL};
use crate::uitarget::track;
use bevy_egui::egui;
use game_core::feedback::CommandFeedback;
use game_core::session::{BattleSession, Selection};
use game_core::state::morale_color;
use game_core::symbols::Symbol;
use sim_core::UnitId;

/// Returns what to confirm if the player clicked a card.
pub(super) fn show(
    root: &mut egui::Ui,
    session: &BattleSession,
    selection: &mut Selection,
    view: &mut View,
    icons: Option<&Icons>,
) -> Option<CommandFeedback> {
    let mut answer = None;
    egui::Panel::bottom("cards").show(root, |ui| {
        egui::ScrollArea::horizontal().show(ui, |ui| {
            ui.horizontal(|ui| {
                let ids: Vec<UnitId> = session.battle.units.iter().filter(|u| u.side == session.player).map(|u| u.id).collect();
                for id in ids {
                    let u = &session.battle.units[id as usize];
                    let def = &session.battle.defs.defs[u.def];
                    let selected = selection.units.contains(&id);
                    let frame = egui::Frame::group(ui.style())
                        .fill(if selected { egui::Color32::from_rgb(92, 34, 24) } else { WELL })
                        .stroke(egui::Stroke::new(
                            if selected { 2.0 } else { 1.0 },
                            if selected {
                                GOLD
                            } else if u.alive == 0 {
                                egui::Color32::DARK_GRAY
                            } else {
                                c32(morale_color(u.morale_state))
                            },
                        ));
                    let resp = frame
                        .show(ui, |ui| {
                            ui.set_width(118.0);
                            ui.vertical(|ui| {
                                ui.label(egui::RichText::new(&u.name).small().strong());
                                ui.horizontal(|ui| {
                                    if let Some(icons) = icons {
                                        let color = if u.alive == 0 { egui::Color32::DARK_GRAY } else { PARCHMENT };
                                        icon(ui, icons, Symbol::of(def), 22.0, color);
                                    }
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 2.0;
                                        ui.label(egui::RichText::new(format!("{}/{}", u.alive, u.initial)).small());
                                        let morale_f = (u.morale / 60.0).clamp(0.0, 1.0);
                                        ui.add(
                                            egui::ProgressBar::new(morale_f)
                                                .desired_width(84.0)
                                                .desired_height(6.0)
                                                .fill(c32(morale_color(u.morale_state))),
                                        );
                                    });
                                });
                                let mut extra = fatigue_label(u.fatigue).to_string();
                                if let Some(m) = &def.missile {
                                    let total = (m.ammo * u.initial).max(1);
                                    extra +=
                                        &format!(" | ammo {:.0}%", session.battle.unit_ammo(id as usize) as f32 / total as f32 * 100.0);
                                }
                                ui.label(
                                    egui::RichText::new(if u.alive == 0 {
                                        "Destroyed".to_string()
                                    } else {
                                        format!("{} | {extra}", u.morale_state.label())
                                    })
                                    .small(),
                                );
                            });
                        })
                        .response
                        .interact(egui::Sense::click());
                    track(&resp, &u.name);
                    if resp.clicked() && u.alive > 0 {
                        if ui.input(|i| i.modifiers.shift) {
                            selection.toggle(id);
                        } else {
                            selection.units = vec![id];
                        }
                        answer = selection.units.contains(&id).then_some(CommandFeedback::UnitSelected(id));
                    }
                    if resp.double_clicked() {
                        let c = session.battle.units[id as usize].centroid;
                        view.look_at(c);
                    }
                }
            });
        });
    });
    answer
}
