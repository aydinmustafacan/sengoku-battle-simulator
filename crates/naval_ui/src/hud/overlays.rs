//! Hover tooltip, hints of what to do now, and the retreat.
use super::doing;
use bevy_egui::egui;
use game_core::session::SimClock;
use game_ui::common::HudState;
use game_ui::uitarget::UiExt;
use naval_core::Phase;
use naval_session::{DragState, NavalSession, Selection};

pub fn tooltip(ctx: &egui::Context, session: &NavalSession, selection: &Selection, drag: &DragState) {
    let (Some(id), Some(pos), None) = (selection.hovered, ctx.pointer_hover_pos(), drag.box_rect) else { return };
    if ctx.egui_wants_pointer_input() {
        return;
    }
    let b = &session.battle;
    let s = &b.ships[id as usize];
    let foe = s.side != session.player;
    egui::Area::new(egui::Id::new("hover")).fixed_pos(pos + egui::vec2(18.0, 10.0)).interactable(false).show(ctx, |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            let whose = if foe { "Enemy " } else { "" };
            let flagship = if s.flagship { ", flagship" } else { "" };
            ui.label(egui::RichText::new(format!("{whose}{} {}{flagship}", b.def_of(id).name, s.name)).strong());
            ui.label(format!("{} men - {} - hull {:.0}%", s.crew, s.spirit.label(), s.hull / s.hull_max * 100.0));
            if !foe {
                ui.label(doing(b, s));
            } else if !selection.ships.is_empty() && !session.replay {
                ui.label(egui::RichText::new("Right-click to shoot at her, double-click to board").small().italics());
            }
        });
    });
}

pub fn hints(ctx: &egui::Context, session: &NavalSession, clock: &SimClock, hs: &HudState) {
    let note = |id: &str, add: &dyn Fn(&mut egui::Ui)| {
        egui::Area::new(egui::Id::new(id)).anchor(egui::Align2::CENTER_TOP, [0.0, 44.0]).interactable(false).show(ctx, add);
    };
    if session.battle.phase == Phase::Deployment && !session.replay {
        note("deployhint", &|ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                let text = "Deployment: select ships and right-click or right-drag inside the yellow zone. Press Start Battle when ready.";
                ui.label(egui::RichText::new(text).strong());
            });
        });
    }
    if clock.paused && session.battle.phase == Phase::Battle && !hs.pause_menu {
        note("paused", &|ui| {
            let text = "PAUSED - you can still give orders";
            ui.label(egui::RichText::new(text).size(20.0).strong().color(egui::Color32::YELLOW));
        });
    }
}

pub fn confirm_retreat(ctx: &egui::Context, session: &mut NavalSession, hs: &mut HudState) {
    let window = egui::Window::new("Retreat?").anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).collapsible(false).resizable(false);
    window.show(ctx, |ui| {
        ui.label("Break off and leave the water to the enemy?");
        ui.horizontal(|ui| {
            if ui.tbutton("Retreat").clicked() {
                let player = session.player;
                let reason = format!("{} has withdrawn", session.battle.setup.fleets[player as usize].name);
                session.battle.finish(Some(1 - player), reason);
                hs.confirm_retreat = false;
            }
            if ui.tbutton("Fight on").clicked() {
                hs.confirm_retreat = false;
            }
        });
    });
}
