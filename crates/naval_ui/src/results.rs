//! What became of every ship, after the battle.
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiPrimaryContextPass};
use game_core::state::AppState;
use game_ui::root_ui;
use game_ui::theme::{heading, outcome, ThemeSet};
use game_ui::uitarget::UiExt;
use naval_core::Fate;
use naval_session::{save_replay, start_replay, NavalSession};
use std::path::PathBuf;

pub struct NavalResultsPlugin;

impl Plugin for NavalResultsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Saved>()
            .add_systems(OnEnter(AppState::NavalResults), |mut commands: Commands, mut saved: ResMut<Saved>| {
                *saved = Saved::default();
                commands.spawn((Camera2d, DespawnOnExit(AppState::NavalResults)));
            })
            .add_systems(EguiPrimaryContextPass, show.after(ThemeSet).run_if(in_state(AppState::NavalResults)));
    }
}

/// The replay saved from this screen, or why it could not be.
#[derive(Resource, Default)]
struct Saved(Option<Result<PathBuf, String>>);

fn fate_label(fate: Fate, own: u8) -> &'static str {
    match fate {
        Fate::Afloat => "Afloat",
        Fate::Sinking(_) | Fate::Sunk => "Sunk",
        Fate::Taken(by) if by == own => "Retaken",
        Fate::Taken(_) => "Taken",
        Fate::Adrift => "Adrift",
        Fate::Escaped => "Fled",
    }
}

fn show(
    mut contexts: EguiContexts,
    session: Res<NavalSession>,
    mut saved: ResMut<Saved>,
    mut commands: Commands,
    mut next: ResMut<NextState<AppState>>,
) {
    let Ok(ctx) = contexts.ctx_mut() else { return };
    let b = &session.battle;
    let Some(r) = &b.result else {
        next.set(AppState::Menu);
        return;
    };
    egui::CentralPanel::default().show(&mut root_ui(ctx), |ui| {
        ui.vertical_centered(|ui| {
            outcome(ui, r.winner, session.player);
            ui.label(egui::RichText::new(&session.title).size(18.0));
            let s = b.time_s() as u32;
            ui.tlabel(format!("{} - battle lasted {}:{:02}", r.reason, s / 60, s % 60));
        });
        ui.separator();
        ui.columns(2, |cols| {
            for (side, ui) in cols.iter_mut().enumerate() {
                heading(ui, &b.setup.fleets[side].name);
                let own = || r.ships.iter().filter(|s| b.ships[s.ship as usize].side as usize == side);
                let lost = own().filter(|s| !matches!(s.fate, Fate::Afloat | Fate::Escaped)).count();
                let (left, men) = own().fold((0, 0), |n, s| (n.0 + s.crew, n.1 + s.crew_max));
                ui.label(format!("{} ships, {lost} lost | {men} fighting men, {} lost", own().count(), men - left));
                egui::Grid::new(("ships", side)).striped(true).num_columns(6).show(ui, |ui| {
                    for column in ["Ship", "Type", "Men", "Kills", "Prizes", "Fate"] {
                        ui.strong(column);
                    }
                    ui.end_row();
                    for s in own() {
                        let ship = &b.ships[s.ship as usize];
                        ui.label(if ship.flagship { format!("{} (flagship)", ship.name) } else { ship.name.clone() });
                        ui.label(&b.def_of(s.ship).name);
                        ui.label(format!("{}/{}", s.crew, s.crew_max));
                        ui.label(s.kills.to_string());
                        ui.label(s.prizes.to_string());
                        ui.label(fate_label(s.fate, side as u8));
                        ui.end_row();
                    }
                });
            }
        });
        ui.separator();
        ui.horizontal(|ui| {
            if !session.replay {
                if ui.tbutton(egui::RichText::new("Save replay").size(16.0)).clicked() {
                    saved.0 = Some(save_replay(&session).map_err(|e| e.to_string()));
                }
                match &saved.0 {
                    Some(Ok(path)) => {
                        ui.label(format!("Saved {}", path.display()));
                        if ui.tbutton("Watch replay").clicked() {
                            match start_replay(&mut commands, path) {
                                Ok(()) => next.set(AppState::NavalBattle),
                                Err(e) => saved.0 = Some(Err(e)),
                            }
                        }
                    }
                    Some(Err(e)) => drop(ui.colored_label(egui::Color32::YELLOW, e)),
                    None => {}
                }
            }
            if ui.tbutton(egui::RichText::new("Back to menu").size(16.0)).clicked() {
                next.set(AppState::Menu);
            }
        });
    });
}
