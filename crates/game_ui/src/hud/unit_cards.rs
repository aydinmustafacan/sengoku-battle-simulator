//! Bottom strip: one card per unit; click selects, double-click looks there.
use super::{c32, fatigue_label, View};
use crate::portraits::Portraits;
use crate::theme::{icon, Icons, GOLD, PARCHMENT, WELL};
use crate::uitarget::track;
use bevy_egui::egui;
use game_core::feedback::CommandFeedback;
use game_core::session::{BattleSession, Selection};
use game_core::state::morale_color;
use game_core::symbols::Symbol;
use sim_core::{Battle, Pace, UnitId};

/// What the unit's feet are doing, brighter the faster they go.
fn pace_label(b: &Battle, unit: UnitId) -> (&'static str, egui::Color32) {
    let u = &b.units[unit as usize];
    match b.pace(unit) {
        _ if u.is_routing() => ("Fleeing", egui::Color32::from_rgb(255, 140, 120)),
        Pace::Running if b.def_of(unit).class.is_cavalry() => ("Galloping", egui::Color32::from_rgb(255, 180, 80)),
        Pace::Running => ("Running", egui::Color32::from_rgb(255, 180, 80)),
        Pace::Cantering => ("Cantering", egui::Color32::from_rgb(240, 210, 110)),
        Pace::Trotting => ("Trotting", egui::Color32::from_rgb(210, 225, 135)),
        Pace::Walking => ("Walking", egui::Color32::from_rgb(170, 230, 170)),
        Pace::Standing if u.in_melee => ("Fighting", PARCHMENT),
        Pace::Standing => ("Standing", egui::Color32::GRAY),
    }
}

/// Returns what to confirm if the player clicked a card.
pub(super) fn show(
    root: &mut egui::Ui,
    session: &BattleSession,
    selection: &mut Selection,
    view: &mut View,
    icons: Option<&Icons>,
    portraits: Option<&Portraits>,
) -> Option<CommandFeedback> {
    let mut answer = None;
    egui::Panel::bottom("cards").show(root, |ui| {
        egui::ScrollArea::horizontal().show(ui, |ui| {
            ui.horizontal_top(|ui| {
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
                            ui.set_width(136.0);
                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                if let Some(p) = portraits {
                                    p.show(ui, u.side, def, 46.0, u.alive > 0);
                                }
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    ui.add(egui::Label::new(egui::RichText::new(&u.name).small().strong()).truncate());
                                    ui.horizontal(|ui| {
                                        if let Some(icons) = icons {
                                            let color = if u.alive == 0 { egui::Color32::DARK_GRAY } else { PARCHMENT };
                                            icon(ui, icons, Symbol::of(def), 14.0, color);
                                        }
                                        ui.label(egui::RichText::new(format!("{}/{}", u.alive, u.initial)).small());
                                    });
                                    let morale_f = (u.morale / 60.0).clamp(0.0, 1.0);
                                    ui.add(
                                        egui::ProgressBar::new(morale_f)
                                            .desired_width(80.0)
                                            .desired_height(5.0)
                                            .fill(c32(morale_color(u.morale_state))),
                                    );
                                    let small = |text: String| egui::Label::new(egui::RichText::new(text).small()).truncate();
                                    if u.alive == 0 {
                                        ui.add(small("Destroyed".into()));
                                        ui.add(small(String::new()));
                                        ui.add(small(String::new()));
                                        return;
                                    }
                                    ui.add(small(u.morale_state.label().into()));
                                    let (pace, color) = pace_label(&session.battle, id);
                                    ui.add(egui::Label::new(egui::RichText::new(pace).small().color(color)).truncate());
                                    let ammo = def.missile.as_ref().map(|m| {
                                        let total = (m.ammo * u.initial).max(1);
                                        format!(" | ammo {:.0}%", session.battle.unit_ammo(id as usize) as f32 / total as f32 * 100.0)
                                    });
                                    ui.add(small(format!("{}{}", fatigue_label(u.fatigue), ammo.unwrap_or_default())));
                                });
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
