//! Windows opened on demand: AI debug, retreat confirmation, pause menu.
use super::HudState;
use crate::uitarget::UiExt;
use bevy_egui::egui;
use game_core::session::{BattleSession, SimClock};
use game_session::Commanders;

pub(super) fn ai_debug(ctx: &egui::Context, session: &mut BattleSession, commanders: &Commanders) {
    egui::Window::new("AI commander (`)").anchor(egui::Align2::RIGHT_TOP, [-8.0, 40.0]).show(ctx, |ui| {
        match commanders {
            Commanders::Live { enemy, .. } => {
                ui.label(format!("Difficulty: {}  Plan: {}", enemy.cfg.difficulty.label(), enemy.plan.label()));
                for t in enemy.thoughts.iter().rev() {
                    ui.label(egui::RichText::new(t).small().monospace());
                }
            }
            Commanders::Replay(_) => {
                ui.label("Replay: orders come from the recording");
            }
        }
        ui.tcheckbox(&mut session.fog_of_war, "Fog of war for you");
    });
}

pub(super) fn confirm_retreat(ctx: &egui::Context, session: &mut BattleSession, hs: &mut HudState) {
    egui::Window::new("Retreat?").anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).collapsible(false).resizable(false).show(ctx, |ui| {
        ui.label("Sound the retreat and concede the battle?");
        ui.horizontal(|ui| {
            if ui.tbutton("Retreat").clicked() {
                let player = session.player;
                let winner = Some(1 - player);
                let name = session.battle.setup.armies[player as usize].name.clone();
                session.battle.finish(winner, format!("{name} retreated from the field"));
                hs.confirm_retreat = false;
            }
            if ui.tbutton("Fight on").clicked() {
                hs.confirm_retreat = false;
            }
        });
    });
}

/// True when the player quits to the menu.
pub(super) fn pause_menu(ctx: &egui::Context, clock: &mut SimClock, hs: &mut HudState) -> bool {
    let mut quit = false;
    egui::Window::new("Paused").anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).collapsible(false).resizable(false).show(ctx, |ui| {
        ui.vertical_centered(|ui| {
            if ui.tbutton(egui::RichText::new("Resume").size(18.0)).clicked() {
                hs.pause_menu = false;
                clock.paused = false;
            }
            if ui.tbutton(egui::RichText::new("Quit to menu").size(18.0)).clicked() {
                hs.pause_menu = false;
                clock.paused = false;
                quit = true;
            }
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(
                    "Left-click / drag: select   Right-click: move / attack   Right-drag: form line\n\
                 Double right-click or R: run/charge   H: halt   F: fire at will   G: general's rally\n\
                 Ctrl+1-9: set group, 1-9: select group, Ctrl+A: select all\n\
                 WASD/arrows: pan   wheel: zoom   Q/E or middle-drag: rotate (3D)\n\
                 Space: pause   +/-: speed   Tab: 2D/3D   `: AI debug",
                )
                .small(),
            );
        });
    });
    quit
}
