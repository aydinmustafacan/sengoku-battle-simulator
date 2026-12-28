//! Top bar: clock and speed, conditions, balance of power, view switch, menu.
use super::{c32, HudState, View};
use crate::theme::{title, GOLD};
use crate::uitarget::UiExt;
use bevy_egui::egui;
use game_core::session::{BattleSession, SimClock};
use game_core::state::ViewMode;
use sim_core::Command;
use sim_core::Phase;
use sim_core::TICK_HZ;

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
            ui.tlabel(title(ui, &session.title, 17.0).color(GOLD));
            ui.separator();
            show_clock(ui, session);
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
            let setup = &session.battle.setup;
            let season = setup.map.season;
            ui.tlabel(season.label());
            ui.tlabel(format!("{} / {}", season.weather_label(setup.weather), setup.time_of_day.label()));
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
            // Each army's role is on its own end of the bar.
            let role = |side: u8| match session.battle.setup.attacker {
                Some(a) if a == side => "Attacker",
                Some(_) => "Defender",
                None => "",
            };
            ui.label("Balance");
            ui.tlabel(role(player));
            ui.add(egui::ProgressBar::new(frac).desired_width(160.0).fill(c32(session.side_color(player))));
            ui.label(role(1 - player));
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
                if ui.tbutton("Photo (P)").on_hover_text("Stop the battle and take pictures of it.").clicked() {
                    view.take_photos(clock);
                }
                if !session.replay && phase == Phase::Battle && ui.tbutton("Retreat").clicked() {
                    hs.confirm_retreat = true;
                }
            });
        });
    });
}

/// The time left, or the time since the start if there is no limit.
fn show_clock(ui: &mut egui::Ui, session: &BattleSession) {
    let b = &session.battle;
    let clock = |ticks: u64| {
        let s = ticks / TICK_HZ as u64;
        format!("{:02}:{:02}", s / 60, s % 60)
    };
    let Some(left) = b.ticks_left() else {
        ui.label(egui::RichText::new(clock(b.tick)).monospace().size(16.0));
        return;
    };
    let mut text = egui::RichText::new(format!("{} left", clock(left))).monospace().size(16.0);
    if left <= 60 * TICK_HZ as u64 {
        text = text.color(egui::Color32::from_rgb(230, 80, 60));
    } else if left <= 300 * TICK_HZ as u64 {
        text = text.color(egui::Color32::YELLOW);
    }
    let r = ui.label(text);
    if let Some(a) = b.setup.attacker {
        let (attacker, defender) = (&b.setup.armies[a as usize].name, &b.setup.armies[1 - a as usize].name);
        r.on_hover_text(if b.terrain.castle.is_some() {
            let hold = sim_core::HOLD_S / 60.0;
            format!("{attacker} must rout {defender} or hold the castle's highest storey for {hold:.0} minutes before the time is up, or {defender} wins.")
        } else {
            format!("{attacker} must destroy 80% of {defender} before the time is up, or {defender} wins.")
        });
    }
}
