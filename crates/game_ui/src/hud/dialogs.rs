//! Windows opened on demand: AI debug, retreat confirmation, pause menu.
use super::HudState;
use crate::uitarget::UiExt;
use ai::AiCommander;
use bevy::prelude::ResMut;
use bevy_egui::egui;
use game_audio::AudioSettings;
use game_core::graphics::Graphics;
use game_core::session::{BattleSession, SimClock};
use game_session::Commanders;

pub(super) fn ai_debug(ctx: &egui::Context, session: &mut BattleSession, commanders: &Commanders) {
    egui::Window::new("AI commander (`)").anchor(egui::Align2::RIGHT_TOP, [-8.0, 40.0]).show(ctx, |ui| {
        match commanders {
            Commanders::Live { enemy, .. } => {
                ui.label(format!("{} {} general", enemy.cfg.difficulty.label(), enemy.cfg.personality.label()));
                ui.label(format!("Plan: {}", enemy.plan.label()));
                if let Some(m) = &enemy.manoeuvre {
                    ui.label(format!("Manoeuvre: {}", m.label()));
                }
                let mut scores = enemy.scores.clone();
                scores.sort_by(|a, b| b.1.total_cmp(&a.1));
                for (plan, score) in scores {
                    ui.label(egui::RichText::new(format!("{score:>6.2}  {}", plan.label())).small().monospace());
                }
                ui.label(format!("Armies: theirs {}, yours {}", enemy.kinds.0.label(), enemy.kinds.1.label()));
                influence_map(ui, enemy);
                ui.separator();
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

/// Who holds the field, as the AI sees it: its side blue, the enemy's red.
fn influence_map(ui: &mut egui::Ui, ai: &AiCommander) {
    let Some(size) = ai.influence.size() else { return };
    let scale = 220.0 / size.x;
    let (area, _) = ui.allocate_exact_size(egui::vec2(220.0, size.y * scale), egui::Sense::hover());
    let paint = ui.painter_at(area);
    paint.rect_filled(area, 0.0, egui::Color32::from_gray(30));
    let cell = egui::Vec2::splat(ai.influence.cell() * scale);
    for (p, control) in ai.influence.cells().filter(|c| c.1.abs() > 0.02) {
        let strength = (control.abs() * 200.0) as u8;
        let colour = if control > 0.0 {
            egui::Color32::from_rgba_unmultiplied(80, 130, 255, strength)
        } else {
            egui::Color32::from_rgba_unmultiplied(255, 80, 60, strength)
        };
        // North is up, as on the battle map.
        let at = area.left_bottom() + egui::vec2(p.x, -p.y) * scale;
        paint.rect_filled(egui::Rect::from_center_size(at, cell), 0.0, colour);
    }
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
pub(super) fn pause_menu(
    ctx: &egui::Context,
    clock: &mut SimClock,
    hs: &mut HudState,
    audio: &mut AudioSettings,
    graphics: &mut ResMut<Graphics>,
) -> bool {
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
            ui.separator();
            crate::sound::volumes(ui, audio);
            ui.separator();
            crate::theme::graphics_settings(ui, graphics);
            ui.separator();
            ui.label(
                egui::RichText::new(
                    "Left-click / drag: select   Right-click: move / attack   Right-drag: form line\n\
                 Double right-click or R: run/charge   H: halt   F: fire at will   G: general's rally\n\
                 Ctrl+1-9: set group, 1-9: select group, Ctrl+A: select all\n\
                 WASD/arrows: pan   wheel: zoom   Q/E or middle-drag: rotate (3D)\n\
                 Ctrl+right-click or drag: queue the order   hold Space: show where units are headed\n\
                 B: pause   +/-: speed   Tab: 2D/3D   `: AI debug",
                )
                .small(),
            );
        });
    });
    quit
}
