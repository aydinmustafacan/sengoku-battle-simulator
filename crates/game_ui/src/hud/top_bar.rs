//! Top bar: clock and speed, conditions, balance of power, view switch, menu.
use super::{c32, HudState, View};
use crate::uitarget::UiExt;
use bevy_egui::egui;
use game_core::session::{BattleSession, SimClock};
use game_core::state::ViewMode;
use sim_core::Command;
use sim_core::Phase;

pub(super) fn show(
    root: &mut egui::Ui,
    session: &mut BattleSession,
    clock: &mut SimClock,
    hs: &mut HudState,
    view: &mut View,
    fps: Option<f64>,
) {
    let player = session.player;
    let phase = session.battle.phase;
    egui::Panel::top("top").show(root, |ui| {
        ui.horizontal(|ui| {
            let t = session.battle.time_s();
            ui.tlabel(egui::RichText::new(&session.title).strong().size(16.0));
            ui.separator();
            ui.label(egui::RichText::new(format!("{:02}:{:02}", (t / 60.0) as u32, (t % 60.0) as u32)).monospace().size(16.0));
            ui.separator();
            if phase == Phase::Deployment {
                ui.label(egui::RichText::new("DEPLOYMENT").color(egui::Color32::YELLOW).strong());
                if !session.replay && ui.tbutton(egui::RichText::new("Start Battle").strong()).clicked() {
                    session.issue(Command::StartBattle);
                }
            } else {
                if ui.tselectable(clock.paused, "Pause").clicked() {
                    clock.paused = !clock.paused;
                }
                for s in [0.5f32, 1.0, 2.0, 4.0] {
                    if ui.tselectable(!clock.paused && (clock.speed - s).abs() < 0.01, format!("x{s}")).clicked() {
                        clock.speed = s;
                        clock.paused = false;
                    }
                }
            }
            ui.separator();
            ui.tlabel(format!("{} / {}", session.battle.setup.weather.label(), session.battle.setup.time_of_day.label()));
            ui.separator();
            // Balance of power (only what the player can see of the enemy).
            let mine = session.battle.side_strength(player);
            let theirs: f32 = session
                .battle
                .units
                .iter()
                .filter(|u| u.side != player && u.is_active() && session.unit_visible(u.id))
                .map(|u| u.alive as f32 * session.battle.defs.defs[u.def].power())
                .sum();
            let frac = if mine + theirs > 0.0 { mine / (mine + theirs) } else { 0.5 };
            ui.label("Balance");
            ui.add(egui::ProgressBar::new(frac).desired_width(160.0).fill(c32(session.side_color(player))));
            ui.separator();
            let label = match view.mode.get() {
                ViewMode::TwoD => "Switch to 3D (Tab)",
                ViewMode::ThreeD => "Switch to 2D (Tab)",
            };
            if ui.tbutton(label).clicked() {
                view.switch();
            }
            if session.replay {
                ui.tcheckbox(&mut session.fog_of_war, "Fog of war");
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(fps) = fps {
                    ui.label(egui::RichText::new(format!("{fps:.0} fps")).small().weak());
                }
                if ui.tbutton("Menu (Esc)").clicked() {
                    hs.pause_menu = true;
                    clock.paused = true;
                }
                if !session.replay && phase == Phase::Battle && ui.tbutton("Retreat").clicked() {
                    hs.confirm_retreat = true;
                }
            });
        });
    });
}
