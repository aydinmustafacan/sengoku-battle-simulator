//! Details of the first selected unit: stats, morale breakdown and orders.
use super::{c32, fatigue_label};
use crate::uitarget::{track, UiExt};
use bevy_egui::egui;
use game_core::feedback::CommandFeedback;
use game_core::session::{BattleSession, Selection};
use game_core::state::morale_color;
use sim_core::*;

/// Returns what to confirm if the player gave an order.
pub(super) fn show(ctx: &egui::Context, session: &mut BattleSession, selection: &Selection, bottom: f32) -> Option<CommandFeedback> {
    let &id = selection.units.first()?;
    let mut answer = None;
    let u = session.battle.units[id as usize].clone();
    let def = session.battle.defs.defs[u.def].clone();
    egui::Window::new(format!("{}  ", u.name))
        .id(egui::Id::new("details"))
        .anchor(egui::Align2::LEFT_BOTTOM, [8.0, bottom])
        .resizable(false)
        .collapsible(true)
        .default_width(270.0)
        .show(ctx, |ui| {
            ui.label(egui::RichText::new(format!("{} - {}", def.class.label(), order_label(&session.battle, &u))).italics());
            if !u.queue.is_empty() {
                ui.label(format!("Orders queued: {}", u.queue.len()));
            }
            ui.label(format!("Soldiers {}/{}   kills {}", u.alive, u.initial, u.kills));
            ui.label(format!(
                "Fatigue: {} ({:.0}%)   combat x{:.2}",
                fatigue_label(u.fatigue),
                u.fatigue * 100.0,
                fatigue_combat(u.fatigue)
            ));
            if let Some(m) = &def.missile {
                ui.label(format!(
                    "Ammo {}   range {:.0} m   fire at will: {}",
                    session.battle.unit_ammo(id as usize),
                    m.range,
                    if u.fire_at_will { "on" } else { "off" }
                ));
            }
            if let Some(e) = &def.engine {
                let left: u32 = u.engines.iter().map(|g| g.ammo).sum();
                ui.label(format!("{} engines   {left} shots left   range {:.0} to {:.0} m", u.engines.len(), e.min_range, e.range));
            }
            ui.label(format!(
                "Attack {:.0}  Defence {:.0}  Armour {:.0}  Charge {:.0}",
                def.melee_attack, def.melee_defence, def.armour, def.charge_bonus
            ));
            for t in def.traits() {
                ui.label(t);
            }
            ui.label(format!(
                "Terrain: {}  height {:.0} m",
                session.battle.terrain.label_at(u.centroid),
                session.battle.terrain.height_at(u.centroid)
            ));
            ui.separator();
            ui.label(
                egui::RichText::new(format!("Morale: {} ({:.0})", u.morale_state.label(), u.morale))
                    .color(c32(morale_color(u.morale_state)))
                    .strong(),
            );
            for (why, v) in &u.morale_breakdown {
                let col = if *v >= 0.0 { egui::Color32::LIGHT_GREEN } else { egui::Color32::from_rgb(255, 140, 120) };
                ui.label(egui::RichText::new(format!("{v:+5.0}  {why}")).monospace().small().color(col));
            }
            if !session.replay && u.side == session.player && u.is_active() {
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    let sel = selection.units.clone();
                    if ui.tbutton("Halt (H)").clicked() {
                        answer = session.issue_all(sel.iter().map(|&unit| Command::Halt { unit }), CommandFeedback::Halt);
                    }
                    let horse = def.class.is_cavalry();
                    if horse {
                        for (gait, label, walk) in [(Gait::Trot, "Trot (T)", "Walk (T)"), (Gait::Canter, "Canter (C)", "Walk (C)")] {
                            let on = u.gait == gait;
                            if ui.tbutton(if on { walk } else { label }).clicked() {
                                let gait = if on { Gait::Walk } else { gait };
                                // Not those on foot, who would be told to walk.
                                let orders: Vec<_> = sel
                                    .iter()
                                    .filter(|&&unit| session.battle.def_of(unit).class.is_cavalry())
                                    .map(|&unit| Command::SetGait { unit, gait })
                                    .collect();
                                answer = session.issue_all(orders, CommandFeedback::StanceChanged);
                            }
                        }
                    }
                    let runs = u.gait == Gait::Gallop;
                    let run = if horse { "Gallop (R)" } else { "Run (R)" };
                    if ui.tbutton(if runs { "Walk (R)" } else { run }).clicked() {
                        let orders = sel.iter().map(|&unit| Command::SetRun { unit, run: !runs });
                        answer = session.issue_all(orders, CommandFeedback::StanceChanged);
                    }
                    if def.missile.is_some() && ui.tbutton(if u.fire_at_will { "Hold fire (F)" } else { "Fire at will (F)" }).clicked() {
                        let orders = sel.iter().map(|&unit| Command::FireAtWill { unit, on: !u.fire_at_will });
                        answer = session.issue_all(orders, CommandFeedback::StanceChanged);
                    }
                    if u.is_general {
                        let ready = u.rally_cooldown <= 0.0;
                        let rally = ui.add_enabled(
                            ready,
                            egui::Button::new(if ready { "Rally! (G)".to_string() } else { format!("Rally ({:.0}s)", u.rally_cooldown) }),
                        );
                        track(&rally, "Rally");
                        if rally.clicked() {
                            answer = session.issue_all([Command::Rally { unit: id }], CommandFeedback::Rally);
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Frontage:");
                    let mut change = 0i32;
                    if ui.tbutton("narrower").clicked() {
                        change = -1;
                    }
                    if ui.tbutton("wider").clicked() {
                        change = 1;
                    }
                    if change != 0 {
                        let files = ((u.files as i32) + change * (u.files as i32 / 5).max(2)).clamp(1, u.alive as i32) as u32;
                        let order = Command::Move { unit: id, dest: u.anchor, facing: Some(u.facing), files: Some(files), run: false };
                        answer = session.issue_all([order], CommandFeedback::FormationChanged);
                    }
                });
            }
        });
    answer
}

fn order_label(b: &Battle, u: &Unit) -> String {
    if u.is_routing() {
        return "Fleeing".into();
    }
    if u.in_melee {
        return "Fighting in melee".into();
    }
    match &u.order {
        Order::Idle => {
            if u.missile_target.is_some() {
                "Shooting".into()
            } else if u.braced {
                "Holding (braced)".into()
            } else {
                "Holding".into()
            }
        }
        Order::Move { .. } => match u.gait {
            Gait::Walk => "Marching",
            Gait::Trot => "Trotting",
            Gait::Canter => "Cantering",
            Gait::Gallop if b.def_of(u.id).class.is_cavalry() => "Galloping",
            Gait::Gallop => "Running",
        }
        .into(),
        Order::Attack { target, run } => format!("{} {}", if *run { "Charging" } else { "Attacking" }, b.units[*target as usize].name),
        Order::Assault { piece, .. } => {
            let kind = b.terrain.castle.as_ref().map(|c| c.pieces[*piece as usize].kind);
            let def = b.def_of(u.id);
            let what = kind.map_or("castle", PieceKind::label).to_lowercase();
            match () {
                _ if def.engine.is_some() => format!("Bombarding the {what}"),
                _ if def.missile.as_ref().is_some_and(|m| m.kind == MissileKind::Arrow) => format!("Shooting fire at the {what}"),
                _ if kind == Some(PieceKind::Gate) => "Ramming the gate".into(),
                _ if kind == Some(PieceKind::Barricade) => "Breaking the barricade".into(),
                _ => format!("Setting fire to the {what}"),
            }
        }
        Order::Flee => "Fleeing".into(),
    }
}
