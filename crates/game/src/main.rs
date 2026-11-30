//! Sengoku Battle Simulator: the playable game (2D and 3D views).
mod audio;
mod cli;
mod bridge;
mod input;
mod menu;
mod meshes;
mod render2d;
mod render3d;
mod record;
mod script;
mod state;
mod terrain_tex;
mod tutorial;
mod uitarget;
mod ui;

use bevy::prelude::*;
use bevy::window::PresentMode;
use bevy_egui::{EguiGlobalSettings, EguiPlugin, PrimaryEguiContext};
use state::{AppState, Content, ViewMode};

fn main() {
    let exit = App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Sengoku Battle Simulator".into(),
                resolution: (1600.0, 900.0).into(),
                present_mode: PresentMode::AutoVsync,
                ..default()
            }),
            ..default()
        }))
        .add_plugins(EguiPlugin::default())
        .add_plugins(bevy::diagnostic::FrameTimeDiagnosticsPlugin::default())
        .insert_resource(EguiGlobalSettings { auto_create_primary_context: false, ..default() })
        .init_state::<AppState>()
        .init_state::<ViewMode>()
        .enable_state_scoped_entities::<AppState>()
        .insert_resource(Content::load())
        .insert_resource(ClearColor(Color::srgb(0.08, 0.08, 0.1)))
        .add_plugins((
            bridge::BridgePlugin,
            input::InputPlugin,
            render2d::Render2dPlugin,
            render3d::Render3dPlugin,
            ui::UiPlugin,
            menu::MenuPlugin,
            audio::AudioFxPlugin,
            tutorial::TutorialPlugin,
            cli::CliPlugin,
            script::ScriptPlugin,
            record::RecordPlugin,
        ))
        .add_systems(PreStartup, spawn_ui_camera)
        .run();
    // Propagate the exit code (input scripts exit with 1 when a check fails).
    if let AppExit::Error(code) = exit {
        std::process::exit(code.get() as i32);
    }
}

/// A persistent overlay camera that owns the egui context; it renders only
/// the UI (an unused render layer), on top of whichever view is active.
fn spawn_ui_camera(mut commands: Commands) {
    commands.spawn((
        Camera2d,
        Camera { order: 100, clear_color: ClearColorConfig::None, ..default() },
        bevy::render::view::RenderLayers::layer(31),
        PrimaryEguiContext,
    ));
}
