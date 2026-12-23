//! Things drawn over the battlefield that don't take clicks away from it:
//! battle log, hover tooltip, selection box and mode hints.
use super::{fatigue_label, HudState};
use bevy_egui::egui;
use game_core::input::DragState;
use game_core::session::{BattleSession, Selection, SimClock};
use sim_core::Phase;

pub(super) fn battle_log(ctx: &egui::Context, session: &BattleSession) {
    egui::Window::new("Battle log")
        .anchor(egui::Align2::LEFT_TOP, [8.0, 40.0])
        .resizable(false)
        .collapsible(true)
        .default_open(true)
        .default_width(300.0)
        .show(ctx, |ui| {
            for l in session.log.iter().rev().take(7) {
                let col = if l.good { egui::Color32::from_rgb(170, 230, 170) } else { egui::Color32::from_rgb(255, 160, 140) };
                ui.label(egui::RichText::new(format!("[{:02}:{:02}] {}", (l.time / 60.0) as u32, (l.time % 60.0) as u32, l.text)).small().color(col));
            }
        });
}

pub(super) fn hover_tooltip(ctx: &egui::Context, session: &BattleSession, selection: &Selection, drag: &DragState) {
    let player = session.player;
    if let (Some(h), Some(pos)) = (selection.hovered, ctx.pointer_hover_pos()) {
        if drag.box_rect.is_none() {
            let u = &session.battle.units[h as usize];
            let def = &session.battle.defs.defs[u.def];
            egui::Area::new(egui::Id::new("hover"))
                .fixed_pos(pos + egui::vec2(18.0, 10.0))
                .interactable(false)
                .show(ctx, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        let side = if u.side == player { "" } else { "Enemy " };
                        ui.label(egui::RichText::new(format!("{side}{}", u.name)).strong());
                        ui.label(format!("{} men - {} - {}", u.alive, u.morale_state.label(), fatigue_label(u.fatigue)));
                        ui.label(def.class.label());
                        if u.side != player && !selection.units.is_empty() {
                            ui.label(egui::RichText::new("Right-click to attack, double-click to charge").small().italics());
                        }
                    });
                });
        }
    }
}

pub(super) fn selection_box(ctx: &egui::Context, drag: &DragState) {
    if let Some((a, b)) = drag.box_rect {
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("box")));
        let r = egui::Rect::from_two_pos(egui::pos2(a.x, a.y), egui::pos2(b.x, b.y));
        painter.rect_filled(r, 0.0, egui::Color32::from_rgba_unmultiplied(255, 230, 120, 25));
        painter.rect_stroke(r, 0.0, egui::Stroke::new(1.5, egui::Color32::from_rgb(255, 230, 120)), egui::StrokeKind::Middle);
    }
}

pub(super) fn hints(ctx: &egui::Context, session: &BattleSession, clock: &SimClock, hs: &HudState, drag: &DragState) {
    if session.battle.phase == Phase::Deployment && !session.replay {
        egui::Area::new(egui::Id::new("deployhint")).anchor(egui::Align2::CENTER_TOP, [0.0, 44.0]).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.label(egui::RichText::new("Deployment: select units and right-click or right-drag inside the yellow zone to place them. Press Start Battle when ready.").strong());
            });
        });
    }
    if clock.paused && session.battle.phase == Phase::Battle && !hs.pause_menu {
        egui::Area::new(egui::Id::new("paused")).anchor(egui::Align2::CENTER_TOP, [0.0, 44.0]).show(ctx, |ui| {
            ui.label(egui::RichText::new("PAUSED - you can still give orders").size(20.0).strong().color(egui::Color32::YELLOW));
        });
    }
    if drag.run_toggle {
        egui::Area::new(egui::Id::new("runmode")).anchor(egui::Align2::CENTER_TOP, [0.0, 70.0]).show(ctx, |ui| {
            ui.label(egui::RichText::new("RUN MODE (R)").strong().color(egui::Color32::from_rgb(255, 180, 80)));
        });
    }
}
