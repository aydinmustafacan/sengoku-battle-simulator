//! egui screens: main menu, battle HUD, tutorial, and labelled UI targets
//! (used by input scripts to click widgets by name).
pub mod menu;
pub mod tutorial;
pub mod ui;
pub mod uitarget;

pub use menu::MenuPlugin;
pub use tutorial::TutorialPlugin;
pub use ui::UiPlugin;
