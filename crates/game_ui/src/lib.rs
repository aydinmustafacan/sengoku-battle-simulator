//! egui screens: main menu, battle HUD, tutorial, and labelled UI targets
//! (used by input scripts to click widgets by name).
pub mod hud;
pub mod menu;
mod portraits;
mod sound;
mod theme;
pub mod tutorial;
pub mod uitarget;

pub use hud::HudPlugin;
pub use menu::MenuPlugin;
pub use theme::ThemePlugin;
pub use tutorial::TutorialPlugin;

use bevy_egui::egui;

/// Full-viewport root `Ui` for hosting panels: since egui 0.36 panels are shown
/// inside a `Ui` rather than directly on the `Context`.
pub(crate) fn root_ui(ctx: &egui::Context) -> egui::Ui {
    egui::Ui::new(
        ctx.clone(),
        "viewport".into(),
        egui::UiBuilder::new().layer_id(egui::LayerId::background()).max_rect(ctx.viewport_rect()),
    )
}
