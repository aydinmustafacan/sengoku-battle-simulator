//! The naval battle's page in the menu, its HUD and its results. The only one
//! of the naval crates for the screen that knows the AI: it picks the admirals.
mod hud;
mod lessons;
mod menu;
mod results;
mod start;

use bevy::prelude::*;
use game_core::state::AppState;

pub struct NavalUiPlugin;

impl Plugin for NavalUiPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((hud::NavalHudPlugin, lessons::LessonsPlugin, menu::NavalMenuPlugin, results::NavalResultsPlugin))
            .add_systems(Update, start::quick_start.run_if(in_state(AppState::Menu)));
    }
}
